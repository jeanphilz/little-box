//! "Colour picker" module: the colour of a point of the screen, copied in the
//! chosen notation.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use lb_core::colors::{self, Rgb};
use tauri::{AppHandle, Manager, WebviewWindow};

use crate::settings::{self, AppState};
use crate::{desktop, gate, tools};

const MODULE: &str = "colorpicker";
/// A window that closes or shrinks is still in the picture for this long.
const AWAY: Duration = Duration::from_millis(320);

/// One at a time.
static PICKING: AtomicBool = AtomicBool::new(false);

pub fn requested(arguments: &[String]) -> bool {
    arguments.iter().any(|argument| argument == "--color")
}

/// Request from the command line: this is what a shortcut created in the system
/// runs, on Wayland.
pub fn request(app: &AppHandle) {
    if gate::suspended() {
        crate::status::open(app);
    } else {
        start(app);
    }
}

/// Lets the user point at a colour, without waiting for it.
pub fn start(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        if let Err(error) = pick(&app) {
            eprintln!("Colour picker: {error}");
        }
    });
}

fn pick(app: &AppHandle) -> Result<(), String> {
    if gate::suspended() || gate::is_hidden(MODULE) || PICKING.swap(true, Ordering::AcqRel) {
        return Ok(());
    }
    struct Done;
    impl Drop for Done {
        fn drop(&mut self) {
            PICKING.store(false, Ordering::Release);
        }
    }
    let _done = Done;
    let format = app.state::<AppState>().config().color_picker.format;
    let picked = |color: Rgb| {
        tools::copy_text(app, &colors::text(color, format));
        settings::change(app, |config| {
            colors::remember(&mut config.color_picker.recent, color);
        });
    };
    #[cfg(windows)]
    desktop::pick_color(move |color| colors::text(color, format), picked)
        .map_err(|error| error.to_string())?;
    #[cfg(target_os = "linux")]
    if let Some(color) = desktop::pick_color()? {
        picked(color);
    }
    Ok(())
}

/// The window that asks leaves the screen meanwhile: the launcher closes, the
/// settings come back.
#[tauri::command]
pub async fn color_pick(app: AppHandle, window: WebviewWindow) -> Result<(), String> {
    let settings = window.label() == settings::WINDOW;
    if settings {
        let _ = window.minimize();
    } else {
        tools::close_launcher(&app);
    }
    let work = move || {
        std::thread::sleep(AWAY);
        let done = pick(&app);
        if settings {
            let _ = window.unminimize();
            let _ = window.set_focus();
        }
        done
    };
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|error| error.to_string())?
}

/// Copies a colour of the list again, in the chosen notation.
#[tauri::command]
pub fn color_copy(app: AppHandle, text: String) -> bool {
    tools::copy_text(&app, &text)
}

#[tauri::command]
pub async fn color_forget(app: AppHandle) {
    settings::change(&app, |config| config.color_picker.recent.clear());
}
