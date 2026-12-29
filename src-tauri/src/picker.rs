//! "Colour picker" module: the colour of a point of the screen, copied in the
//! chosen notation.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use lb_core::colors::{self, Rgb};
use lb_core::config::Config;
use serde::Serialize;
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
};

use crate::settings::{self, AppState};
use crate::{desktop, gate, tools};

const MODULE: &str = "colorpicker";
/// The small window that shows the colour just taken, and the ones before.
const WINDOW: &str = "color";
const SIZE: (f64, f64) = (296.0, 306.0);
/// Between the point that was taken and this window.
const ASIDE: f64 = 14.0;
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
        if let Err(error) = show(app) {
            eprintln!("Colour picker: {error}");
        }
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

/// Next to the pointer, without taking the keyboard from what the user does.
/// Never on the thread of the interface.
fn show(app: &AppHandle) -> tauri::Result<()> {
    if let Some(window) = app.get_webview_window(WINDOW) {
        place(app, &window);
        return window.emit("color-picked", ());
    }
    let window = WebviewWindowBuilder::new(app, WINDOW, WebviewUrl::App("color.html".into()))
        .title("little-box")
        .decorations(false)
        .skip_taskbar(true)
        .always_on_top(true)
        .focused(false)
        .focusable(false)
        .resizable(false)
        .shadow(false)
        .transparent(true)
        .inner_size(SIZE.0, SIZE.1)
        // Shown by the page once it is drawn.
        .visible(false)
        .build()?;
    place(app, &window);
    Ok(())
}

/// Down to the right of the pointer, or on its other side near an edge.
fn place(app: &AppHandle, window: &WebviewWindow) {
    let Ok(at) = app.cursor_position() else {
        return;
    };
    let Some(screen) = app.monitor_from_point(at.x, at.y).ok().flatten() else {
        return;
    };
    let (corner, size, scale) = (screen.position(), screen.size(), screen.scale_factor());
    let beside = |at: f64, start: i32, length: u32, wanted: f64| {
        let (start, wanted, aside) = (f64::from(start), wanted * scale, ASIDE * scale);
        let end = start + f64::from(length);
        let after = at + aside;
        let found = if after + wanted <= end {
            after
        } else {
            at - aside - wanted
        };
        found.min(end - wanted).max(start).round() as i32
    };
    let _ = window.set_position(PhysicalPosition::new(
        beside(at.x, corner.x, size.width, SIZE.0),
        beside(at.y, corner.y, size.height, SIZE.1),
    ));
}

#[derive(Serialize)]
pub struct ColorState {
    config: Config,
    language: &'static str,
}

#[tauri::command]
pub async fn color_state(app: AppHandle) -> ColorState {
    let config = app.state::<AppState>().config();
    ColorState {
        language: crate::i18n::language(&config),
        config,
    }
}

/// Drawn, or no longer wanted.
#[tauri::command]
pub fn color_window(window: WebviewWindow, shown: bool) {
    if window.label() != WINDOW {
        return;
    }
    let _ = if shown {
        window.show()
    } else {
        window.destroy()
    };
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
