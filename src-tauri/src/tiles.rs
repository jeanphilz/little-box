//! What the widgets read from the computer: the timer, the pictures of a folder
//! and how busy the processor, the memory and the disk are.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use lb_core::controls::Wifi;
use lb_core::timer::{Action, Timer};
use serde::Serialize;
use tauri::ipc::Response;
use tauri::{AppHandle, Emitter};

use crate::desktop;
use crate::settings::AppState;

/// The timer, and the number of times that it was changed.
static TIMER: Mutex<(Option<Timer>, u64)> = Mutex::new((None, 0));

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_millis() as u64)
}

#[tauri::command]
pub fn timer_state() -> Timer {
    lock(&TIMER).0.unwrap_or_default()
}

#[tauri::command]
pub async fn timer_do(app: AppHandle, action: Action) -> Timer {
    let (timer, turn) = {
        let mut held = lock(&TIMER);
        let mut timer = held.0.unwrap_or_default();
        timer.apply(action, now());
        held.0 = Some(timer);
        held.1 += 1;
        (timer, held.1)
    };
    let _ = app.emit("timer-changed", timer);
    if timer.left(now()).is_some() {
        std::thread::spawn(move || wait(&app, turn));
    }
    timer
}

/// Until it rings, or is changed. Read again often: the computer may sleep.
fn wait(app: &AppHandle, turn: u64) {
    loop {
        let left = {
            let mut held = lock(&TIMER);
            if held.1 != turn {
                return;
            }
            let Some(timer) = &mut held.0 else { return };
            let Some(left) = timer.left(now()) else {
                return;
            };
            if left == 0 {
                timer.apply(Action::Reset, now());
                let timer = *timer;
                drop(held);
                let _ = app.emit("timer-changed", timer);
                let _ = app.emit("timer-done", ());
                return;
            }
            left
        };
        std::thread::sleep(Duration::from_millis(left.min(2_000)));
    }
}

/// Pictures that the page can show.
const PICTURES: [&str; 8] = ["jpg", "jpeg", "png", "webp", "gif", "avif", "bmp", "svg"];
/// Beyond, a picture is left aside.
const HEAVIEST: u64 = 60 * 1024 * 1024;

fn pictures(folder: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| is_light(path))
        .filter(|path| {
            path.extension()
                .and_then(|extension| extension.to_str())
                .is_some_and(|extension| {
                    PICTURES.contains(&extension.to_ascii_lowercase().as_str())
                })
        })
        .collect();
    found.sort();
    found
}

/// Not too heavy to be shown.
pub fn is_light(path: &Path) -> bool {
    std::fs::metadata(path).is_ok_and(|data| data.is_file() && data.len() <= HEAVIEST)
}

/// The last picture is followed by the first. Empty without a folder, or when it
/// has no picture.
pub fn photo(folder: &str, at: usize) -> Vec<u8> {
    if folder.is_empty() {
        return Vec::new();
    }
    let found = pictures(Path::new(folder));
    match found.len() {
        0 => Vec::new(),
        count => std::fs::read(&found[at % count]).unwrap_or_default(),
    }
}

/// One picture of the folder chosen for the widget.
#[tauri::command]
pub async fn widgets_photo(state: tauri::State<'_, AppState>, at: usize) -> Result<Response, ()> {
    let folder = state.config().widgets.photos;
    let bytes = tauri::async_runtime::spawn_blocking(move || photo(&folder, at))
        .await
        .unwrap_or_default();
    Ok(Response::new(bytes))
}

/// In hundredths, from 0 to 100.
#[derive(Clone, Copy, Default, Serialize)]
pub struct Load {
    processor: u32,
    memory: u32,
    disk: u32,
}

fn share(used: u64, total: u64) -> u32 {
    if total == 0 {
        return 0;
    }
    (used as f64 * 100.0 / total as f64)
        .round()
        .clamp(0.0, 100.0) as u32
}

/// The disk hardly changes, and reading it wakes it up.
const DISK: Duration = Duration::from_secs(120);

/// The drive of the system.
fn disk() -> u32 {
    static LAST: Mutex<Option<(Instant, u32)>> = Mutex::new(None);
    let mut last = lock(&LAST);
    if let Some((read, used)) = *last
        && read.elapsed() < DISK
    {
        return used;
    }
    let system = if cfg!(windows) {
        std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into()) + "\\"
    } else {
        "/".into()
    };
    let used = desktop::drives()
        .into_iter()
        .find(|drive| drive.path.eq_ignore_ascii_case(&system))
        .map_or(0, |drive| share(drive.total - drive.free, drive.total));
    *last = Some((Instant::now(), used));
    used
}

/// Nothing on a computer without Wi-Fi.
#[tauri::command]
pub async fn computer_wifi() -> Option<Wifi> {
    tauri::async_runtime::spawn_blocking(desktop::wifi)
        .await
        .ok()
        .flatten()
}

/// The processor since the last question.
#[tauri::command]
pub async fn computer_load() -> Load {
    static LAST: Mutex<(u64, u64)> = Mutex::new((0, 0));
    let read = || {
        let (busy, total) = desktop::processor_time();
        let before = std::mem::replace(&mut *lock(&LAST), (busy, total));
        let (memory, free) = desktop::memory_status();
        Load {
            processor: share(
                busy.saturating_sub(before.0),
                total.saturating_sub(before.1),
            ),
            memory: share(memory.saturating_sub(free), memory),
            disk: disk(),
        }
    };
    tauri::async_runtime::spawn_blocking(read)
        .await
        .unwrap_or_default()
}
