//! The screen saver: the capsule grows until it fills its screen, with the hour,
//! what plays or a picture. Only started by hand. Nothing is left once it closes.

use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use lb_core::config::Config;
use lb_core::widgets::Area;
use serde::Serialize;
use tauri::ipc::Response;
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder, WindowEvent,
};

use crate::settings::AppState;
use crate::{capsule, desktop, engine, tiles};

const WINDOW: &str = "saver";
/// Between two looks at the level of the sound.
const FRAME: Duration = Duration::from_millis(33);

/// How it was asked for.
#[derive(Debug, Clone, Copy, Default)]
struct Start {
    /// Where the capsule was, in pixels of the page of the saver.
    from: Option<Area>,
    lyrics: bool,
}

static START: Mutex<Start> = Mutex::new(Start {
    from: None,
    lyrics: false,
});
/// The screen stays on while it is shown.
static KEEP: Mutex<Option<engine::Inner>> = Mutex::new(None);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// From the capsule, that is at `rect` on its page. Asynchronous: a window cannot
/// be created from the thread that answers.
#[tauri::command]
pub async fn saver_open(window: WebviewWindow, rect: Area, lyrics: bool) -> Result<(), String> {
    if window.label() != capsule::WINDOW {
        return Ok(());
    }
    let app = window.app_handle();
    if app.get_webview_window(WINDOW).is_some() {
        return Ok(());
    }
    let monitor = window
        .current_monitor()
        .ok()
        .flatten()
        .ok_or("no screen for the saver")?;
    let (corner, size) = (*monitor.position(), *monitor.size());
    let scale = monitor.scale_factor();
    let from = window.outer_position().ok().map(|at| {
        let [left, top, width, height] = rect;
        [
            f64::from(at.x - corner.x) / scale + left,
            f64::from(at.y - corner.y) / scale + top,
            width,
            height,
        ]
    });
    *lock(&START) = Start { from, lyrics };
    open(app, corner, size).map_err(|error| error.to_string())
}

fn open(
    app: &AppHandle,
    corner: PhysicalPosition<i32>,
    size: PhysicalSize<u32>,
) -> tauri::Result<()> {
    let window = WebviewWindowBuilder::new(app, WINDOW, WebviewUrl::App("saver.html".into()))
        .title("little-box")
        .decorations(false)
        .skip_taskbar(true)
        .always_on_top(true)
        .resizable(false)
        .shadow(false)
        .transparent(true)
        // Shown by the page once it is drawn.
        .visible(false)
        .build()?;
    window.set_position(corner)?;
    window.set_size(size)?;
    window.on_window_event(|event| {
        if matches!(event, WindowEvent::Destroyed) {
            *lock(&KEEP) = None;
        }
    });
    Ok(())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SaverState {
    config: Config,
    language: &'static str,
    os: &'static str,
    hour24: bool,
    saving: bool,
    from: Option<Area>,
    lyrics: bool,
}

#[tauri::command]
pub async fn saver_state(app: AppHandle) -> SaverState {
    let read = || (desktop::hour24(), desktop::battery_saver());
    let (hour24, saving) = tauri::async_runtime::spawn_blocking(read)
        .await
        .unwrap_or((true, false));
    let config = app.state::<AppState>().config();
    let Start { from, lyrics } = *lock(&START);
    SaverState {
        language: crate::i18n::language(&config),
        config,
        os: if cfg!(windows) { "windows" } else { "linux" },
        hour24,
        saving,
        from,
        lyrics,
    }
}

/// The page is drawn. `level`: it wants the level of the sound.
#[tauri::command]
pub fn saver_ready(window: WebviewWindow, level: bool) {
    if window.label() != WINDOW {
        return;
    }
    let _ = window.show();
    #[cfg(target_os = "linux")]
    let _ = window.set_fullscreen(true);
    let _ = window.set_focus();
    let mut keep = engine::Inner::new();
    if let Err(error) = keep.set(true, true) {
        eprintln!("Screen saver: {error}");
    }
    *lock(&KEEP) = Some(keep);
    if level {
        let app = window.app_handle().clone();
        std::thread::spawn(move || {
            desktop::follow_peak(FRAME, |peak| {
                app.get_webview_window(WINDOW).is_some()
                    && app.emit_to(WINDOW, "saver-level", peak).is_ok()
            });
        });
    }
}

#[tauri::command]
pub fn saver_close(window: WebviewWindow) {
    if window.label() == WINDOW {
        let _ = window.destroy();
    }
}

/// One picture of the folder of the photo widget, else the wallpaper. Empty when
/// there is neither: the page has its own colours.
#[tauri::command]
pub async fn saver_picture(state: tauri::State<'_, AppState>, at: usize) -> Result<Response, ()> {
    let folder = state.config().widgets.photos;
    let read = move || {
        let photo = tiles::photo(&folder, at);
        if !photo.is_empty() {
            return photo;
        }
        desktop::wallpaper()
            .filter(|path| tiles::is_light(Path::new(path)))
            .and_then(|path| std::fs::read(path).ok())
            .unwrap_or_default()
    };
    let bytes = tauri::async_runtime::spawn_blocking(read).await;
    Ok(Response::new(bytes.unwrap_or_default()))
}
