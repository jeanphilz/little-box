//! A small player above the windows: the song, and its buttons. Its window only
//! exists while something plays.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use lb_core::config::Config;
use lb_core::media::Playing;
use serde::Serialize;
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
    WindowEvent,
};

use crate::settings::{self, AppState};
use crate::{desktop, gate, tools, widgets};

pub const WINDOW: &str = "player";

/// In pixels of the page, its shadow included.
const ROOM: (f64, f64) = (316.0, 72.0);
const EVERY: Duration = Duration::from_millis(1500);
/// Paused for this long, it leaves.
const PAUSED: Duration = Duration::from_secs(60);

static WANTED: AtomicBool = AtomicBool::new(false);
static WATCHING: AtomicBool = AtomicBool::new(false);
static NOW: Mutex<Option<Playing>> = Mutex::new(None);
/// Where the hand left it, not saved yet.
static MOVED: Mutex<Option<(i32, i32, Instant)>> = Mutex::new(None);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Follows the settings.
pub fn configure(app: &AppHandle) {
    let config = gate::effective(&app.state::<AppState>().config()).widgets;
    let wanted = config.enabled
        && config.player.enabled
        && widgets::is_supported()
        && !widgets::is_sold(app, "widgets.music");
    WANTED.store(wanted, Ordering::Release);
    if let Some(window) = app.get_webview_window(WINDOW) {
        let _ = window.emit_to(WINDOW, "player-changed", ());
    }
    if wanted && !WATCHING.swap(true, Ordering::AcqRel) {
        let app = app.clone();
        std::thread::spawn(move || watch(&app));
    }
}

fn watch(app: &AppHandle) {
    let mut played = Instant::now();
    while WANTED.load(Ordering::Acquire) {
        if let Some(now) = tools::players(|| desktop::now_playing(None)) {
            if now.as_ref().is_some_and(|now| now.playing) {
                played = Instant::now();
            }
            let shown = now.is_some() && played.elapsed() < PAUSED && !desktop::is_fullscreen();
            let new = {
                let mut held = lock(&NOW);
                let new = *held != now;
                *held = now;
                new
            };
            match app.get_webview_window(WINDOW) {
                Some(window) if !shown => {
                    let _ = window.destroy();
                }
                Some(window) if new => {
                    let _ = window.emit_to(WINDOW, "player-changed", ());
                }
                None if shown => {
                    if let Err(error) = open(app) {
                        eprintln!("Player: {error}");
                    }
                }
                _ => {}
            }
        }
        keep_place(app);
        std::thread::sleep(EVERY);
    }
    if let Some(window) = app.get_webview_window(WINDOW) {
        let _ = window.destroy();
    }
    WATCHING.store(false, Ordering::Release);
    // Wanted again in the meantime.
    if WANTED.load(Ordering::Acquire) {
        configure(app);
    }
}

/// Once the hand has let go.
fn keep_place(app: &AppHandle) {
    let settled = lock(&MOVED).take_if(|(_, _, at)| at.elapsed() > Duration::from_millis(700));
    if let Some((x, y, _)) = settled
        && app.state::<AppState>().config().widgets.player.place != Some((x, y))
    {
        settings::change(app, |config| config.widgets.player.place = Some((x, y)));
    }
}

fn open(app: &AppHandle) -> tauri::Result<()> {
    let window = WebviewWindowBuilder::new(app, WINDOW, WebviewUrl::App("player.html".into()))
        .title("little-box player")
        .decorations(false)
        .skip_taskbar(true)
        .always_on_top(true)
        .focused(false)
        .focusable(false)
        .resizable(false)
        .shadow(false)
        .transparent(true)
        .inner_size(ROOM.0, ROOM.1)
        // Shown by the page once it is drawn.
        .visible(false)
        .build()?;
    let place = app.state::<AppState>().config().widgets.player.place;
    let known = place.filter(|&(x, y)| {
        // Its screen may be gone.
        let middle = (x + 80, y + 30);
        app.available_monitors()
            .unwrap_or_default()
            .iter()
            .any(|monitor| {
                let (corner, size) = (monitor.position(), monitor.size());
                (corner.x..corner.x + size.width as i32).contains(&middle.0)
                    && (corner.y..corner.y + size.height as i32).contains(&middle.1)
            })
    });
    let place = known.or_else(|| {
        // Above the taskbar, on the right.
        let ((left, top, width, height), scale) = widgets::free_area(app)?;
        let far = |room: f64| ((room + 8.0) * scale) as i32;
        Some((
            left + width as i32 - far(ROOM.0),
            top + height as i32 - far(ROOM.1),
        ))
    });
    if let Some((x, y)) = place {
        let _ = window.set_position(PhysicalPosition::new(x, y));
    }
    window.on_window_event(|event| {
        if let WindowEvent::Moved(place) = event
            && DRAGGED.load(Ordering::Acquire)
        {
            *lock(&MOVED) = Some((place.x, place.y, Instant::now()));
        }
    });
    Ok(())
}

/// Moved by the hand at least once: the other moves are ours.
static DRAGGED: AtomicBool = AtomicBool::new(false);

#[derive(Serialize)]
pub struct PlayerState {
    config: Config,
    language: &'static str,
    os: &'static str,
    playing: Option<Playing>,
}

#[tauri::command]
pub fn player_state(app: AppHandle) -> PlayerState {
    let config = app.state::<AppState>().config();
    PlayerState {
        language: crate::i18n::language(&config),
        config,
        os: if cfg!(windows) { "windows" } else { "linux" },
        playing: lock(&NOW).clone(),
    }
}

/// The page is drawn.
#[tauri::command]
pub fn player_ready(window: WebviewWindow) {
    if window.label() == WINDOW {
        let _ = window.show();
    }
}

#[tauri::command]
pub fn player_drag(window: WebviewWindow) {
    if window.label() == WINDOW {
        DRAGGED.store(true, Ordering::Release);
        let _ = window.start_dragging();
    }
}

/// Its close button: the same as its switch in the settings.
#[tauri::command]
pub async fn player_close(app: AppHandle) {
    settings::change(&app, |config| config.widgets.player.enabled = false);
}
