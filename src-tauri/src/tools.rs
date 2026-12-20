//! Clipboard and launcher: history, shortcuts, windows and commands.

use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};

use lb_core::clipboard::{History, Item};
use lb_core::config::Config;
use lb_core::picture;
use lb_core::shortcut::Combo;
use serde::Serialize;
use tauri::{
    AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, PhysicalSize, State, WebviewUrl,
    WebviewWindow, WebviewWindowBuilder, WindowEvent, ipc,
};

use crate::desktop::{self, Content, Desktop, DesktopEvent, DesktopSettings, Picture, Shortcut};
use crate::index::{Entry, Index};
use crate::pins;
use crate::settings::AppState;

pub const CLIPBOARD: &str = "clipboard";
pub const LAUNCHER: &str = "launcher";

const LAUNCHER_WIDTH: f64 = 640.0;
/// Search bar alone, then with its results.
const LAUNCHER_COMPACT: f64 = 64.0;
const LAUNCHER_HEIGHT: f64 = 440.0;

#[derive(Default)]
pub struct Tools {
    /// Configuration folder, for the pinned items.
    folder: PathBuf,
    desktop: Option<Desktop>,
    history: Mutex<History>,
    /// Window active when the shortcut was pressed, to paste into it.
    target: Mutex<isize>,
    index: Index,
    /// Shortcuts that could not be taken.
    refused: Mutex<Vec<&'static str>>,
    /// Shortcuts that Windows keeps for itself and that the hook takes from it.
    overridden: Mutex<Vec<&'static str>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Only pinned items survive a restart.
fn save_pins(tools: &Tools) {
    let pinned = lock(&tools.history).pinned();
    if let Err(error) = pins::save(&tools.folder, &pinned) {
        eprintln!("Pinned items: {error}");
    }
}

pub fn start(app: &AppHandle) {
    let folder = app.path().app_config_dir().unwrap_or_default();
    let restored = pins::load(&folder);
    let handle = app.clone();
    let desktop = Desktop::start(Box::new(move |event| on_event(&handle, event)))
        .inspect_err(|error| eprintln!("Shortcuts: {error}"))
        .ok();
    app.manage(Tools {
        folder,
        desktop,
        history: Mutex::new(History::restore(restored)),
        ..Default::default()
    });
    let config = app.state::<AppState>().config();
    configure(app, &config);
    if config.launcher.enabled && !config.launcher.minimized {
        show_bar(app);
    }
}

/// Search bar shown at startup: it stays until Escape or until a search result
/// is opened.
fn show_bar(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        if let Some(tools) = app.try_state::<Tools>() {
            refresh_index(&app, &tools);
        }
        if let Err(error) = open(&app, LAUNCHER, true) {
            eprintln!("Launcher bar: {error}");
        }
    });
}

/// Applies the settings. No lock is held during the call to the desktop.
pub fn configure(app: &AppHandle, config: &Config) {
    let Some(tools) = app.try_state::<Tools>() else {
        return;
    };
    lock(&tools.history).trim(config.clipboard.max_items as usize);
    let Some(desktop) = &tools.desktop else {
        return;
    };
    let settings = DesktopSettings {
        clipboard: config
            .clipboard
            .enabled
            .then(|| config.clipboard.hotkey.clone()),
        launcher: config
            .launcher
            .enabled
            .then(|| config.launcher.hotkey.clone()),
        images: config.clipboard.images,
    };
    let refused_by_windows = desktop.configure(&settings);

    // The keyboard hook sees shortcuts before Windows does: it takes them all,
    // except those that Windows keeps no matter what.
    let combos: Vec<(usize, Combo)> = [
        (Shortcut::Clipboard, &settings.clipboard),
        (Shortcut::Launcher, &settings.launcher),
    ]
    .into_iter()
    .filter_map(|(shortcut, ids)| {
        let combo = Combo::parse(ids.as_ref()?)?;
        (!combo.is_reserved()).then_some((shortcut as usize, combo))
    })
    .collect();
    let hooked: Vec<usize> = combos.iter().map(|(action, _)| *action).collect();
    let hooking = app
        .state::<AppState>()
        .set_shortcuts(desktop.window(), combos);

    let (mut refused, mut overridden) = (Vec::new(), Vec::new());
    for shortcut in refused_by_windows {
        let name = label(shortcut);
        if hooking && hooked.contains(&(shortcut as usize)) {
            overridden.push(name);
        } else {
            refused.push(name);
        }
    }
    #[cfg(target_os = "linux")]
    for shortcut in desktop.overridden() {
        let name = label(shortcut);
        if !overridden.contains(&name) {
            overridden.push(name);
        }
    }
    *lock(&tools.refused) = refused;
    *lock(&tools.overridden) = overridden;
}

fn label(shortcut: Shortcut) -> &'static str {
    match shortcut {
        Shortcut::Clipboard => CLIPBOARD,
        Shortcut::Launcher => LAUNCHER,
    }
}

pub fn refused(app: &AppHandle) -> Vec<&'static str> {
    app.try_state::<Tools>()
        .map(|tools| lock(&tools.refused).clone())
        .unwrap_or_default()
}

pub fn overridden(app: &AppHandle) -> Vec<&'static str> {
    app.try_state::<Tools>()
        .map(|tools| lock(&tools.overridden).clone())
        .unwrap_or_default()
}

/// Copied image, as PNG and of reasonable size.
fn to_png(copied: Picture) -> Option<picture::Png> {
    let png = match copied {
        Picture::Png(data) => {
            let (width, height) = picture::png_size(&data)?;
            picture::Png {
                data,
                width,
                height,
            }
        }
        Picture::Dib(dib) => picture::dib_to_png(&dib)?,
    };
    (png.data.len() <= picture::MAX_PNG).then_some(png)
}

fn on_event(app: &AppHandle, event: DesktopEvent) {
    let Some(tools) = app.try_state::<Tools>() else {
        return;
    };
    match event {
        DesktopEvent::Copied {
            text,
            files,
            picture,
        } => {
            let max = app.state::<AppState>().config().clipboard.max_items as usize;
            match picture {
                None => lock(&tools.history).push(text, files, max),
                Some(copied) => {
                    let Some(png) = to_png(copied) else { return };
                    lock(&tools.history).push_image(png.data, png.width, png.height, max);
                }
            }
            let _ = app.emit_to(CLIPBOARD, "history-changed", ());
        }
        DesktopEvent::Shortcut { shortcut, window } => toggle(app, label(shortcut), window),
    }
}

/// Request from the command line: ignored if the feature is turned off.
pub fn request(app: &AppHandle, label: &'static str) {
    let config = app.state::<AppState>().config();
    let enabled = if label == CLIPBOARD {
        config.clipboard.enabled
    } else {
        config.launcher.enabled
    };
    if enabled {
        let target = if label == CLIPBOARD {
            desktop::active_window()
        } else {
            0
        };
        toggle(app, label, target);
    }
}

/// Opens the requested window; if already there, it closes, or takes the focus
/// back if it had lost it.
pub fn toggle(app: &AppHandle, label: &'static str, target: isize) {
    let app = app.clone();
    // Creating a window from an event handler can freeze Windows.
    std::thread::spawn(move || {
        if let Some(window) = app.get_webview_window(label) {
            if window.is_focused().unwrap_or(true) {
                let _ = window.destroy();
            } else {
                focus(&window);
            }
            return;
        }
        if let Some(tools) = app.try_state::<Tools>() {
            *lock(&tools.target) = target;
            if label == LAUNCHER {
                refresh_index(&app, &tools);
            }
        }
        if let Err(error) = open(&app, label, false) {
            eprintln!("Window {label}: {error}");
        }
    });
}

fn refresh_index(app: &AppHandle, tools: &Tools) {
    let folders = app.state::<AppState>().config().launcher.folders;
    let handle = app.clone();
    tools.index.refresh(&folders, move || {
        let _ = handle.emit_to(LAUNCHER, "index-ready", ());
    });
}

/// Title never displayed: on X11, it is used to find the window again.
fn title(label: &str) -> String {
    format!("little-box {label}")
}

fn focus(window: &WebviewWindow) {
    let _ = window.set_focus();
    // The window manager often denies the keyboard to a window opened by a
    // shortcut: so we ask for it.
    #[cfg(target_os = "linux")]
    desktop::activate_window(&title(window.label()));
}

/// `bar`: startup bar, which stays open when it loses focus.
fn open(app: &AppHandle, label: &'static str, bar: bool) -> tauri::Result<()> {
    let mode = if bar { "&bar=1" } else { "" };
    let url = WebviewUrl::App(format!("popup.html?view={label}{mode}").into());
    let (init_w, init_h) = if label == CLIPBOARD {
        (380.0, 480.0)
    } else {
        (LAUNCHER_WIDTH, LAUNCHER_COMPACT)
    };
    let mut builder = WebviewWindowBuilder::new(app, label, url)
        .title(title(label))
        .decorations(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .inner_size(init_w, init_h)
        // Clipboard is fixed-size (min == max hints tiling Wayland compositors
        // to float it automatically). Launcher stays resizable on Linux so
        // programmatic height updates work, bounded to its min/max height.
        .resizable(cfg!(target_os = "linux") && label == LAUNCHER)
        .shadow(true)
        // Shown by the page once ready: no white flash.
        .visible(false);
    if label == LAUNCHER {
        builder = builder
            .min_inner_size(LAUNCHER_WIDTH, LAUNCHER_COMPACT)
            .max_inner_size(LAUNCHER_WIDTH, LAUNCHER_HEIGHT);
    }
    let window = builder.build()?;
    let _ = place(&window, label)?;
    let handle = window.clone();
    window.on_window_event(move |event| {
        if !bar
            && matches!(event, WindowEvent::Focused(false))
            && handle.is_visible().unwrap_or(false)
        {
            let _ = handle.destroy();
        }
    });
    Ok(())
}

/// Computes target `(x, y, width, height)` for a popup within `area`.
fn popup_geometry(
    label: &str,
    area: (i32, i32, i32, i32, i32, i32),
    scale: f64,
) -> (i32, i32, u32, u32) {
    let (x, y, left, top, right, bottom) = area;
    let (width, height) = if label == CLIPBOARD {
        (380.0, 480.0)
    } else {
        (LAUNCHER_WIDTH, LAUNCHER_HEIGHT)
    };
    let width = ((width * scale) as i32).min(right - left).max(1);
    let height = ((height * scale) as i32).min(bottom - top).max(1);
    let (x, y) = if label == CLIPBOARD {
        (
            x.min(right - width).max(left),
            y.min(bottom - height).max(top),
        )
    } else {
        (
            left + (right - left - width) / 2,
            top + (bottom - top - height) / 3,
        )
    };
    // The launcher is placed for its expanded size, but opens as a bar.
    let height = if label == LAUNCHER {
        ((LAUNCHER_COMPACT * scale) as i32).max(1)
    } else {
        height
    };
    (x, y, width as u32, height as u32)
}

/// Clipboard near the pointer; launcher in the upper third of the screen.
fn place(window: &WebviewWindow, label: &str) -> tauri::Result<(i32, i32, u32, u32)> {
    let area = desktop::cursor_area();
    let (_, _, left, top, _, _) = area;
    // Move to the right screen first, to know its scale.
    window.set_position(PhysicalPosition::new(left, top))?;
    let scale = window.scale_factor()?;
    let (x, y, width, height) = popup_geometry(label, area, scale);
    window.set_size(PhysicalSize::new(width, height))?;
    window.set_position(PhysicalPosition::new(x, y))?;
    Ok((x, y, width, height))
}

fn close(app: &AppHandle, label: &str) {
    if let Some(window) = app.get_webview_window(label) {
        let _ = window.destroy();
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PopupState {
    config: Config,
    language: &'static str,
}

#[tauri::command]
pub fn popup_state(state: State<'_, AppState>) -> PopupState {
    let config = state.config();
    PopupState {
        language: crate::i18n::language(&config),
        config,
    }
}

/// The launcher bar follows the height of its results.
#[tauri::command]
pub fn launcher_resize(window: WebviewWindow, height: f64) {
    if window.label() == LAUNCHER && height.is_finite() {
        let height = height.clamp(LAUNCHER_COMPACT, LAUNCHER_HEIGHT);
        let _ = window.set_size(LogicalSize::new(LAUNCHER_WIDTH, height));
    }
}

#[tauri::command]
pub fn popup_ready(window: WebviewWindow) {
    let _ = window.show();
    #[cfg(target_os = "linux")]
    if desktop::is_wayland() {
        let area = desktop::cursor_area();
        // On Wayland, compositor coordinates (hyprctl/swaymsg) are already in logical pixels.
        let (x, y, width, height) = popup_geometry(window.label(), area, 1.0);
        let _ = window.set_focus();
        desktop::configure_wayland_popup(&title(window.label()), x, y, width, height);
        return;
    }
    focus(&window);
}

#[tauri::command]
pub fn popup_close(window: WebviewWindow) {
    let _ = window.destroy();
}

#[tauri::command]
pub fn clip_list(tools: State<'_, Tools>) -> Vec<Item> {
    lock(&tools.history).items().to_vec()
}

/// Puts the item on the clipboard, then pastes it into the previous window.
#[tauri::command]
pub async fn clip_paste(app: AppHandle, id: u64) -> Result<(), String> {
    let tools = app.state::<Tools>();
    let item = lock(&tools.history).get(id).cloned().ok_or("missing")?;
    let target = *lock(&tools.target);
    let desktop = tools.desktop.as_ref().ok_or("unavailable")?;
    let copied = match &item.image {
        Some(image) => {
            #[cfg(windows)]
            let dib = picture::png_to_dib(&image.png).ok_or("unreadable image")?;
            #[cfg(not(windows))]
            let dib: Vec<u8> = Vec::new();
            desktop.copy(Content::Image {
                png: &image.png,
                dib: &dib,
            })
        }
        None if item.files.is_empty() => desktop.copy(Content::Text(&item.text)),
        None => desktop.copy(Content::Files(&item.files)),
    };
    if !copied {
        return Err("clipboard busy".into());
    }
    // The window must still have focus to give it back to the previous one.
    desktop::paste_into(target);
    close(&app, CLIPBOARD);
    Ok(())
}

/// PNG of a history image, for its thumbnail.
#[tauri::command]
pub fn clip_image(tools: State<'_, Tools>, id: u64) -> Result<ipc::Response, String> {
    let history = lock(&tools.history);
    let image = history
        .get(id)
        .and_then(|item| item.image.as_ref())
        .ok_or("missing")?;
    Ok(ipc::Response::new(image.png.to_vec()))
}

#[tauri::command]
pub fn clip_pin(tools: State<'_, Tools>, id: u64) -> Vec<Item> {
    lock(&tools.history).toggle_pin(id);
    save_pins(&tools);
    clip_list(tools)
}

#[tauri::command]
pub fn clip_remove(tools: State<'_, Tools>, id: u64) -> Vec<Item> {
    lock(&tools.history).remove(id);
    save_pins(&tools);
    clip_list(tools)
}

#[tauri::command]
pub fn clip_clear(tools: State<'_, Tools>) -> Vec<Item> {
    lock(&tools.history).clear();
    clip_list(tools)
}

#[derive(Serialize)]
pub struct Results {
    calculation: Option<String>,
    entries: Vec<Entry>,
    indexing: bool,
}

#[tauri::command]
pub async fn launcher_search(app: AppHandle, query: String) -> Results {
    let tools = app.state::<Tools>();
    Results {
        calculation: lb_core::calc::evaluate(&query),
        entries: tools.index.search(&query, 8),
        indexing: tools.index.is_building(),
    }
}

/// Icon of an application row: PNG (Windows) or PNG/SVG file (Linux).
#[tauri::command]
pub async fn launcher_icon(app: AppHandle, path: String) -> Result<ipc::Response, String> {
    let index = app.state::<Tools>().index.clone();
    tauri::async_runtime::spawn_blocking(move || {
        index
            .icon(&path, desktop::application_icon)
            .map(|icon| ipc::Response::new(icon.to_vec()))
            .ok_or_else(|| "no icon".to_string())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub fn launcher_open(app: AppHandle, path: String, reveal: bool) -> bool {
    let done = if reveal {
        desktop::reveal(&path)
    } else {
        desktop::open_target(&path)
    };
    close(&app, LAUNCHER);
    done
}

#[tauri::command]
pub fn launcher_web(app: AppHandle, query: String) -> bool {
    let launcher = app.state::<AppState>().config().launcher;
    let address = lb_core::websearch::url(&launcher.search_engine, &launcher.search_url, &query);
    let done = desktop::open_target(&address);
    close(&app, LAUNCHER);
    done
}

/// Copies a calculation result.
#[tauri::command]
pub fn launcher_copy(app: AppHandle, text: String) {
    if let Some(desktop) = &app.state::<Tools>().desktop {
        desktop.copy(Content::Text(&text));
    }
    close(&app, LAUNCHER);
}

#[tauri::command]
pub fn clear_history(app: AppHandle) {
    clip_clear(app.state::<Tools>());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn popup_geometry_clamps_clipboard_inside_work_area() {
        let area = (1900, 1050, 0, 32, 1920, 1080);
        let (x, y, w, h) = popup_geometry(CLIPBOARD, area, 1.0);
        assert_eq!((w, h), (380, 480));
        assert_eq!((x, y), (1920 - 380, 1080 - 480));
    }

    #[test]
    fn popup_geometry_places_launcher_in_upper_third_at_compact_height() {
        let area = (100, 100, 0, 0, 1920, 1080);
        let (x, y, w, h) = popup_geometry(LAUNCHER, area, 1.0);
        assert_eq!(w, LAUNCHER_WIDTH as u32);
        assert_eq!(h, LAUNCHER_COMPACT as u32);
        assert_eq!(x, (1920 - LAUNCHER_WIDTH as i32) / 2);
        assert_eq!(y, (1080 - LAUNCHER_HEIGHT as i32) / 3);
    }
}
