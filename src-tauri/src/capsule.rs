//! The capsule of activities: a small window in a corner of the screen, that only
//! exists while it has something to show. Everything is read on this computer.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use lb_core::capsule::{CapsuleConfig, Corner, News, Watch, is_partial, partial_name};
use lb_core::config::Config;
use lb_core::timer::Timer;
use lb_core::widgets::Area;
use serde::Serialize;
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder,
};

use crate::settings::AppState;
use crate::{desktop, gate, tiles, tools, widgets};

pub const WINDOW: &str = "capsule";

/// Room for the open list, in pixels of the page.
const ROOM: (f64, f64) = (372.0, 470.0);
/// Between two looks at what changes at once, then at the rest.
const LOOK: Duration = Duration::from_secs(1);
const SLOWLY: u32 = 4;
/// Later than this, the computer was asleep.
const LATE: Duration = Duration::from_secs(10);
/// With nothing left to show, the window gives its memory back.
const REST: Duration = Duration::from_secs(45);

/// The capsule is wanted: the thread that watches goes on.
static WANTED: AtomicBool = AtomicBool::new(false);
static WATCHING: AtomicBool = AtomicBool::new(false);
static OPENING: Mutex<()> = Mutex::new(());
/// Where the capsule is on its page: the rest lets the clicks through.
static HIT: Mutex<Option<Area>> = Mutex::new(None);
static HELD: Mutex<Held> = Mutex::new(Held {
    news: Vec::new(),
    downloads: Vec::new(),
    music: None,
    full: false,
    still: false,
    saving: false,
    resting: None,
});

struct Held {
    /// Not told yet.
    news: Vec<News>,
    downloads: Vec<Download>,
    music: Option<Song>,
    /// An application is in full screen: the capsule leaves.
    full: bool,
    /// An application covers the screen: nothing moves for long.
    still: bool,
    saving: bool,
    /// Since when the page shows nothing.
    resting: Option<Instant>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
struct Download {
    /// Empty when the browser hides it.
    name: String,
    size: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
struct Song {
    source: String,
    title: String,
    artist: String,
    playing: bool,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn config(app: &AppHandle) -> CapsuleConfig {
    gate::effective(&app.state::<AppState>().config())
        .widgets
        .capsule
}

/// Follows the settings.
pub fn configure(app: &AppHandle) {
    let effective = gate::effective(&app.state::<AppState>().config()).widgets;
    let wanted = effective.enabled
        && effective.capsule.enabled
        && widgets::is_supported()
        && !widgets::is_sold(app, "widgets.capsule");
    WANTED.store(wanted, Ordering::Release);
    let app = app.clone();
    std::thread::spawn(move || {
        if !wanted {
            let _opening = lock(&OPENING);
            if let Some(window) = app.get_webview_window(WINDOW) {
                let _ = window.destroy();
            }
            return;
        }
        if !WATCHING.swap(true, Ordering::AcqRel) {
            let app = app.clone();
            std::thread::spawn(move || watch(&app));
        }
        if let Some(window) = app.get_webview_window(WINDOW) {
            place(&app, &window);
        }
        changed(&app);
    });
}

/// Something to show, or to stop showing: the window is there for it.
fn changed(app: &AppHandle) {
    let stays = config(app).stays;
    let needed = {
        let held = lock(&HELD);
        !held.full
            && (stays
                || !held.news.is_empty()
                || !held.downloads.is_empty()
                || timing(app).is_some())
    };
    if app.get_webview_window(WINDOW).is_none() {
        if !needed || !WANTED.load(Ordering::Acquire) {
            return;
        }
        let _opening = lock(&OPENING);
        if app.get_webview_window(WINDOW).is_none()
            && let Err(error) = open(app)
        {
            eprintln!("Capsule: {error}");
        }
        return;
    }
    let _ = app.emit_to(WINDOW, "capsule-changed", ());
}

fn open(app: &AppHandle) -> tauri::Result<()> {
    *lock(&HIT) = None;
    lock(&HELD).resting = None;
    let window = WebviewWindowBuilder::new(app, WINDOW, WebviewUrl::App("capsule.html".into()))
        .title("little-box capsule")
        .decorations(false)
        .skip_taskbar(true)
        .focused(false)
        .focusable(false)
        .resizable(false)
        .shadow(false)
        .transparent(true)
        .inner_size(ROOM.0, ROOM.1)
        // Shown by the page once it has something to draw.
        .visible(false)
        .build()?;
    place(app, &window);
    #[cfg(windows)]
    follow_pointer(window);
    Ok(())
}

/// Height of a title bar: above the windows, their buttons stay within reach.
const TITLE_BAR: f64 = 38.0;

/// In its corner of the screen of the widgets, above or below the windows.
fn place(app: &AppHandle, window: &WebviewWindow) {
    let config = config(app);
    let Some((free, scale)) = widgets::free_area(app) else {
        return;
    };
    let (left, top, width, height) = free;
    let size = PhysicalSize::new(
        ((ROOM.0 * scale) as u32).min(width),
        ((ROOM.1 * scale) as u32).min(height),
    );
    let right = left + (width - size.width) as i32;
    let bottom = top + (height - size.height) as i32;
    let bar = if config.front {
        (TITLE_BAR * scale) as i32
    } else {
        0
    };
    let corner = match config.corner {
        Corner::TopLeft => (left, top + bar),
        Corner::TopRight => (right, top + bar),
        Corner::BottomLeft => (left, bottom),
        Corner::BottomRight => (right, bottom),
    };
    let _ = window.set_position(PhysicalPosition::new(corner.0, corner.1));
    let _ = window.set_size(size);
    if config.front {
        let _ = window.set_always_on_bottom(false);
        let _ = window.set_always_on_top(true);
    } else {
        let _ = window.set_always_on_top(false);
        let _ = window.set_always_on_bottom(true);
    }
}

/// The window is larger than the capsule: beside it, clicks go through.
#[cfg(windows)]
fn follow_pointer(window: WebviewWindow) {
    std::thread::spawn(move || {
        let app = window.app_handle().clone();
        let Ok(handle) = window.hwnd().map(|handle| handle.0 as isize) else {
            return;
        };
        let mut last = (0, 0);
        let mut moved = Instant::now();
        while app.get_webview_window(WINDOW).is_some() {
            let (x, y, ..) = desktop::cursor_area();
            if (x, y) != last {
                last = (x, y);
                moved = Instant::now();
            }
            let away = lock(&HIT).map_or(f64::INFINITY, |rect| {
                let (Ok(corner), Ok(scale)) = (window.outer_position(), window.scale_factor())
                else {
                    return f64::INFINITY;
                };
                let at = [(x, corner.x), (y, corner.y)]
                    .map(|(pointer, corner)| f64::from(pointer - corner) / scale);
                lb_core::widgets::away(&[rect], at[0], at[1])
            });
            desktop::let_clicks_through(handle, away > 0.0);
            let wait = if away.is_finite() {
                lb_core::widgets::pointer_wait(away, moved.elapsed().as_millis() as u64)
            } else {
                200
            };
            std::thread::sleep(Duration::from_millis(wait));
        }
    });
}

/// The timer, once it was started.
fn timing(app: &AppHandle) -> Option<Timer> {
    let timer = tiles::timer_state();
    let on = timer.since.is_some() || timer.kept > 0;
    (on && config(app).tells("timer")).then_some(timer)
}

fn watch(app: &AppHandle) {
    let mut seen = Watch::default();
    let mut downloads = app.path().download_dir().ok().map(Folder::new);
    let mut shots = app
        .path()
        .picture_dir()
        .ok()
        .map(|pictures| Folder::new(pictures.join("Screenshots")));
    let mut turn = 0u32;
    let mut before = SystemTime::now();
    let mut timer = None;
    while WANTED.load(Ordering::Acquire) {
        let now = SystemTime::now();
        if now
            .duration_since(before)
            .map_or(true, |gap| gap > LOOK + LATE)
        {
            seen.forget();
        }
        before = now;
        let config = config(app);
        let mut news = Vec::new();
        news.extend(
            seen.power(
                desktop::computer_battery().map(|battery| (battery.level, battery.charging)),
            ),
        );
        let full = desktop::is_fullscreen();
        let mut new = {
            let held = lock(&HELD);
            held.full != full
        };
        if turn.is_multiple_of(SLOWLY) && !full {
            let links = desktop::connected();
            let mut devices: Vec<(String, Option<u8>)> = desktop::batteries()
                .into_iter()
                .filter(|battery| !battery.name.is_empty())
                .map(|battery| (battery.name, Some(battery.level)))
                .collect();
            if let Some(name) = links.bluetooth
                && !devices.iter().any(|(known, _)| *known == name)
            {
                devices.push((name, None));
            }
            news.extend(seen.devices(devices));
            news.extend(seen.wifi(links.wifi));
            let saving = desktop::battery_saver();
            let mut held = lock(&HELD);
            new |= held.saving != saving;
            held.saving = saving;
        }
        if let Some(folder) = &mut shots {
            for name in folder.arrived() {
                news.push(News::Shot { name });
            }
        }
        let mut coming = Vec::new();
        if let Some(folder) = &mut downloads {
            for name in folder.arrived() {
                if folder.finished {
                    news.push(News::Downloaded { name });
                }
            }
            if config.tells("download") {
                coming = folder.coming();
            }
        }
        if turn.is_multiple_of(2) && !full {
            let song = if config.tells("music") {
                match tools::players(|| desktop::now_playing(None)) {
                    Some(playing) => playing.map(|now| Song {
                        source: now.source,
                        title: now.title,
                        artist: now.artist,
                        playing: now.playing,
                    }),
                    // The players are already being asked.
                    None => lock(&HELD).music.clone(),
                }
            } else {
                None
            };
            let mut held = lock(&HELD);
            if held.music != song {
                let other = match (&held.music, &song) {
                    (Some(was), Some(is)) => was.title != is.title || (is.playing && !was.playing),
                    (None, Some(is)) => is.playing,
                    _ => false,
                };
                if other && turn > 1 {
                    news.push(News::Music);
                }
                held.music = song;
                new = true;
            }
        }
        news.retain(|news| config.tells(news.activity()));
        let known = timing(app);
        new |= std::mem::replace(&mut timer, known) != known;
        let still = !full && widgets::covers(app);
        let rested = {
            let mut held = lock(&HELD);
            new |= !news.is_empty() || held.downloads != coming || held.still != still;
            held.full = full;
            held.still = still;
            held.downloads = coming;
            // Over a film or a game, only what cannot wait would be worth it: nothing is told.
            if !full {
                held.news.extend(news);
            }
            held.resting.is_some_and(|since| since.elapsed() > REST)
        };
        if new {
            changed(app);
        } else if rested && let Some(window) = app.get_webview_window(WINDOW) {
            let _opening = lock(&OPENING);
            let _ = window.destroy();
            lock(&HELD).resting = None;
        }
        turn = turn.wrapping_add(1);
        std::thread::sleep(LOOK);
    }
    WATCHING.store(false, Ordering::Release);
    // Wanted again in the meantime.
    if WANTED.load(Ordering::Acquire) {
        configure(app);
    }
}

/// A folder where files arrive. It is only read again when it changes.
struct Folder {
    path: PathBuf,
    changed: Option<SystemTime>,
    known: Option<HashSet<String>>,
    partial: Vec<String>,
    /// An unfinished file has just gone: what arrived was downloaded.
    finished: bool,
}

impl Folder {
    fn new(path: PathBuf) -> Self {
        Self {
            path,
            changed: None,
            known: None,
            partial: Vec::new(),
            finished: false,
        }
    }

    /// Names of the files that were not there last time.
    fn arrived(&mut self) -> Vec<String> {
        let changed = std::fs::metadata(&self.path)
            .and_then(|data| data.modified())
            .ok();
        if changed == self.changed && self.known.is_some() {
            return Vec::new();
        }
        self.changed = changed;
        let names: HashSet<String> = std::fs::read_dir(&self.path)
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        let partial: Vec<String> = names
            .iter()
            .filter(|name| is_partial(name))
            .cloned()
            .collect();
        self.finished = self.partial.iter().any(|name| !partial.contains(name));
        self.partial = partial;
        let new = self.known.as_ref().map_or_else(Vec::new, |known| {
            names
                .difference(known)
                .filter(|name| !is_partial(name) && is_whole(&self.path.join(name)))
                .cloned()
                .collect()
        });
        self.known = Some(names);
        new
    }

    fn coming(&self) -> Vec<Download> {
        self.partial
            .iter()
            .map(|name| Download {
                name: partial_name(name).to_string(),
                size: std::fs::metadata(self.path.join(name)).map_or(0, |data| data.len()),
            })
            .collect()
    }
}

/// Browsers first keep the place with an empty file.
fn is_whole(path: &Path) -> bool {
    std::fs::metadata(path).is_ok_and(|data| data.is_file() && data.len() > 0)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CapsuleState {
    config: Config,
    language: &'static str,
    os: &'static str,
    /// Told once: they are not in the next answer.
    news: Vec<News>,
    timer: Option<Timer>,
    downloads: Vec<Download>,
    music: Option<Song>,
    hour24: bool,
    full: bool,
    still: bool,
    saving: bool,
}

#[tauri::command]
pub async fn capsule_state(app: AppHandle) -> CapsuleState {
    let hour24 = tauri::async_runtime::spawn_blocking(desktop::hour24)
        .await
        .unwrap_or(true);
    let config = app.state::<AppState>().config();
    let timer = timing(&app);
    let mut held = lock(&HELD);
    CapsuleState {
        language: crate::i18n::language(&config),
        config,
        os: if cfg!(windows) { "windows" } else { "linux" },
        news: std::mem::take(&mut held.news),
        timer,
        downloads: held.downloads.clone(),
        music: held.music.clone(),
        hour24,
        full: held.full,
        still: held.still,
        saving: held.saving,
    }
}

/// Where the capsule is on its page; nothing once it has left.
#[tauri::command]
pub fn capsule_shown(window: WebviewWindow, rect: Option<Area>) {
    if window.label() != WINDOW {
        return;
    }
    *lock(&HIT) = rect;
    lock(&HELD).resting = rect.is_none().then(Instant::now);
    #[cfg(target_os = "linux")]
    widgets::shape(&window, rect.as_slice());
    let seen = window.is_visible().unwrap_or(false);
    if rect.is_some() && !seen {
        let _ = window.show();
    } else if rect.is_none() && seen {
        let _ = window.hide();
    }
}
