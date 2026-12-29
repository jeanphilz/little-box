//! Time spent in each application, counted only while its widget is on the
//! desktop. A small local file, that nothing sends.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use lb_core::usage::Day;
use serde::Serialize;
use tauri::AppHandle;

use crate::desktop;

static TODAY: Mutex<Option<(PathBuf, Day)>> = Mutex::new(None);
/// The widget is on the desktop.
static WANTED: AtomicBool = AtomicBool::new(false);
static COUNTING: AtomicBool = AtomicBool::new(false);

/// Between two looks at the application in front.
const LOOK: Duration = Duration::from_secs(5);
/// Without a key nor a move of the mouse, nobody is there any more.
const AWAY: Duration = Duration::from_secs(3 * 60);
const SAVE_EVERY: Duration = Duration::from_secs(60);

fn lock() -> MutexGuard<'static, Option<(PathBuf, Day)>> {
    TODAY.lock().unwrap_or_else(PoisonError::into_inner)
}

fn today() -> String {
    let now = desktop::local_time();
    format!("{:04}-{:02}-{:02}", now.year, now.month, now.day)
}

/// Starts or stops counting. `folder`: that of the settings.
pub fn count(folder: &Path, wanted: bool) {
    WANTED.store(wanted, Ordering::Release);
    if !wanted {
        // Without its widget nothing is counted, and nothing is kept.
        *lock() = None;
        let _ = std::fs::remove_file(folder.join("usage.json"));
        return;
    }
    {
        let mut held = lock();
        if held.is_none() {
            let file = folder.join("usage.json");
            let day = std::fs::read(&file)
                .ok()
                .and_then(|bytes| serde_json::from_slice(&bytes).ok())
                .unwrap_or_default();
            *held = Some((file, day));
        }
    }
    if !COUNTING.swap(true, Ordering::AcqRel) {
        std::thread::spawn(run);
    }
}

fn save() {
    if let Some((file, day)) = &*lock()
        && let Ok(bytes) = serde_json::to_vec(day)
    {
        let _ = std::fs::write(file, bytes);
    }
}

fn run() {
    let (mut saved, mut last) = (Instant::now(), Instant::now());
    while WANTED.load(Ordering::Acquire) {
        std::thread::sleep(LOOK);
        if !WANTED.load(Ordering::Acquire) {
            break;
        }
        // Not the time that the computer slept.
        let spent = last.elapsed().min(LOOK * 2).as_secs();
        last = Instant::now();
        // A film fills the screen, and nobody touches anything.
        if desktop::idle() > AWAY && !desktop::is_fullscreen() {
            continue;
        }
        if let Some(program) = desktop::active_program()
            && let Some((_, day)) = &mut *lock()
        {
            day.add(&today(), &program, spent);
        }
        if saved.elapsed() >= SAVE_EVERY {
            saved = Instant::now();
            save();
        }
    }
    save();
    COUNTING.store(false, Ordering::Release);
    // Wanted again in the meantime.
    if WANTED.load(Ordering::Acquire) && !COUNTING.swap(true, Ordering::AcqRel) {
        std::thread::spawn(run);
    }
}

#[derive(Serialize)]
pub struct App {
    /// What `launcher_icon` draws.
    path: String,
    name: String,
    seconds: u64,
}

#[derive(Default, Serialize)]
pub struct Usage {
    total: u64,
    apps: Vec<App>,
}

/// As many columns as the widest tile has.
const SHOWN: usize = 5;

#[tauri::command]
pub async fn usage_today(app: AppHandle) -> Usage {
    let read = || {
        let (total, top) = {
            let mut held = lock();
            let Some((_, day)) = &mut *held else {
                return Usage::default();
            };
            day.turn(&today());
            (day.total(), day.top(SHOWN))
        };
        let apps = top
            .into_iter()
            .map(|(path, seconds)| App {
                name: desktop::file_description(&path).unwrap_or_else(|| {
                    let stem = Path::new(&path).file_stem().unwrap_or_default();
                    stem.to_string_lossy().into_owned()
                }),
                path,
                seconds,
            })
            .collect();
        Usage { total, apps }
    };
    let usage: Usage = tauri::async_runtime::spawn_blocking(read)
        .await
        .unwrap_or_default();
    crate::tools::allow_timed_icons(&app, usage.apps.iter().map(|app| app.path.clone()));
    usage
}
