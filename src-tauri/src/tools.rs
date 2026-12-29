//! Clipboard and launcher: history, shortcuts, windows and commands.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use lb_core::clipboard::{History, Item};
use lb_core::config::Config;
use lb_core::controls::{Access, Connected, Link, Radio, Radios, Sound};
use lb_core::lyrics::{self, Lyrics};
use lb_core::media::Playing;
use lb_core::picture;
use lb_core::search;
use lb_core::shortcut::Combo;
use lb_core::snippets::{self, Case};
use serde::Serialize;
use tauri::{
    AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, PhysicalSize, State, WebviewUrl,
    WebviewWindow, WebviewWindowBuilder, WindowEvent, ipc,
};

use crate::desktop::{self, Content, Desktop, DesktopEvent, DesktopSettings, Picture, Shortcut};
use crate::gate;
use crate::habits::Habits;
use crate::index::{AppEntry, Found, Index, Sources};
use crate::pins;
use crate::settings::AppState;

pub const CLIPBOARD: &str = "clipboard";
pub const LAUNCHER: &str = "launcher";
/// Not a window: the name of its shortcut in the settings.
const COLOR: &str = "colorPicker";

const LAUNCHER_WIDTH: f64 = 640.0;
/// Search bar alone, then with its results.
const LAUNCHER_COMPACT: f64 = 64.0;
const LAUNCHER_HEIGHT: f64 = 500.0;
/// Transparent margin around the floating windows, where their shadow and their
/// bounce are drawn (`is-glass` in popup.css). Windows only.
const GLASS_MARGIN: f64 = 40.0;
/// Time a floating window has to leave the screen: a little more than `lb-leave`
/// in popup.css.
const LEAVING: Duration = Duration::from_millis(190);
/// Results of each kind.
const MAX_ENTRIES: usize = 8;
const MAX_OTHERS: usize = 4;
/// Windows given to the page, which shows those of a same program together.
const MAX_WINDOWS: usize = 40;
const MAX_CLIPS: usize = 60;

#[derive(Default)]
pub struct Tools {
    /// Configuration folder, for the pinned items.
    folder: PathBuf,
    desktop: Option<Desktop>,
    history: Mutex<History>,
    /// Window active when the shortcut was pressed, to paste into it.
    target: Mutex<isize>,
    index: Index,
    habits: Habits,
    /// The launcher is the bar shown at startup.
    bar: AtomicBool,
    /// Held while a window is looked for then created: two threads would create
    /// it twice.
    opening: Mutex<()>,
    /// Windows that are leaving the screen, each with its turn: one that is asked
    /// for again meanwhile stays.
    leaving: Mutex<HashMap<&'static str, u64>>,
    turns: AtomicU64,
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
        habits: Habits::load(&folder),
        folder,
        desktop,
        history: Mutex::new(History::restore(restored)),
        ..Default::default()
    });
    let config = app.state::<AppState>().config();
    configure(app, &config);
    let config = gate::effective(&config);
    if config.launcher.enabled && !config.launcher.minimized {
        show_bar(app);
    } else {
        warm_up(app, &config);
    }
}

/// Loads the hidden launcher in advance, if the settings ask for it.
fn warm_up(app: &AppHandle, config: &Config) {
    if !config.launcher.enabled || !config.launcher.keep_ready {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        let Some(tools) = app.try_state::<Tools>() else {
            return;
        };
        let _opening = lock(&tools.opening);
        if gate::suspended() || app.get_webview_window(LAUNCHER).is_some() {
            return;
        }
        refresh_index(&app, &tools);
        if let Err(error) = open(&app, LAUNCHER, Mode::Warm) {
            eprintln!("Launcher: {error}");
        }
    });
}

/// Search bar shown at startup: it stays until Escape or until a search result
/// is opened.
fn show_bar(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        if let Some(tools) = app.try_state::<Tools>() {
            refresh_index(&app, &tools);
        }
        if let Err(error) = open(&app, LAUNCHER, Mode::Bar) {
            eprintln!("Launcher bar: {error}");
        }
    });
}

/// Applies the settings. No lock is held during the call to the desktop.
pub fn configure(app: &AppHandle, config: &Config) {
    let Some(tools) = app.try_state::<Tools>() else {
        return;
    };
    let config = &gate::effective(config);
    lock(&tools.history).trim(config.clipboard.max_items as usize);
    // A launcher kept ready reads the settings each time it is shown; it only
    // goes away with its option.
    let kept = config.launcher.enabled && config.launcher.keep_ready;
    if !kept
        && let Some(window) = app.get_webview_window(LAUNCHER)
        && !window.is_visible().unwrap_or(true)
    {
        let _ = window.destroy();
    }
    warm_up(app, config);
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
        color: config
            .color_picker
            .enabled
            .then(|| config.color_picker.hotkey.clone()),
        images: config.clipboard.images,
    };
    let refused_by_windows = desktop.configure(&settings);

    // The keyboard hook sees shortcuts before Windows does: it takes them all,
    // except those that Windows keeps no matter what.
    let combos: Vec<(usize, Combo)> = [
        (Shortcut::Clipboard, &settings.clipboard),
        (Shortcut::Launcher, &settings.launcher),
        (Shortcut::Color, &settings.color),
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
        Shortcut::Color => COLOR,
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

/// Puts a text in the clipboard.
pub fn copy_text(app: &AppHandle, text: &str) -> bool {
    app.try_state::<Tools>().is_some_and(|tools| {
        tools
            .desktop
            .as_ref()
            .is_some_and(|desktop| desktop.copy(Content::Text(text)))
    })
}

/// Closes the floating windows, shown or kept ready.
pub fn close_all(app: &AppHandle) {
    let tools = app.try_state::<Tools>();
    // Not while one of them is being created.
    let _opening = tools.as_ref().map(|tools| lock(&tools.opening));
    for label in [CLIPBOARD, LAUNCHER] {
        if let Some(window) = app.get_webview_window(label) {
            let _ = window.destroy();
        }
    }
}

fn on_event(app: &AppHandle, event: DesktopEvent) {
    // Nothing is recorded or opened while suspended.
    if gate::suspended() {
        return;
    }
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
        DesktopEvent::Shortcut {
            shortcut: Shortcut::Color,
            ..
        } => crate::picker::start(app),
        DesktopEvent::Shortcut { shortcut, window } => toggle(app, label(shortcut), window),
    }
}

/// Request from the command line: ignored if the feature is turned off.
pub fn request(app: &AppHandle, label: &'static str) {
    if gate::suspended() {
        crate::status::open(app);
        return;
    }
    let config = gate::effective(&app.state::<AppState>().config());
    let enabled = if label == CLIPBOARD {
        config.clipboard.enabled
    } else {
        config.launcher.enabled
    };
    if enabled {
        toggle(app, label, desktop::active_window());
    }
}

/// Opens the requested window; if already there, it closes, or takes the focus
/// back if it had lost it.
pub fn toggle(app: &AppHandle, label: &'static str, target: isize) {
    let app = app.clone();
    // Creating a window from an event handler can freeze Windows.
    std::thread::spawn(move || {
        let tools = app.try_state::<Tools>();
        let _opening = tools.as_ref().map(|tools| lock(&tools.opening));
        if gate::suspended() {
            return;
        }
        // A panel of the taskbar is closed before our window opens. What is
        // pasted then goes to the program behind it.
        #[cfg(windows)]
        let target = desktop::dismiss_shell_panel().unwrap_or(target);
        if let Some(window) = app.get_webview_window(label) {
            let leaving = tools
                .as_ref()
                .is_some_and(|tools| lock(&tools.leaving).remove(label).is_some());
            if leaving || !window.is_visible().unwrap_or(true) {
                // Kept ready, or still on its way out: the page shows it once it
                // is reset.
                if let Some(tools) = app.try_state::<Tools>() {
                    // Its own window can still be the active one.
                    if !window.is_focused().unwrap_or(false) {
                        *lock(&tools.target) = target;
                    }
                    if label == LAUNCHER {
                        refresh_index(&app, &tools);
                    }
                }
                let _ = window.set_ignore_cursor_events(false);
                let _ = place(&window, label);
                let _ = window.emit_to(label, "popup-open", ());
            } else if window.is_focused().unwrap_or(true) {
                leave(&app, label, true);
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
        if let Err(error) = open(&app, label, Mode::Popup) {
            eprintln!("Window {label}: {error}");
        }
    });
}

/// Drive in the settings of the launcher.
#[derive(Serialize)]
pub struct SearchPlace {
    path: String,
    label: String,
    internal: bool,
    on: bool,
}

#[cfg(windows)]
fn search_places(launcher: &lb_core::config::LauncherConfig) -> Vec<SearchPlace> {
    let system = std::env::var("SystemDrive").unwrap_or_default() + "\\";
    desktop::places()
        .into_iter()
        .map(|place| SearchPlace {
            on: launcher.searches_drive(
                &place.path,
                place.internal,
                place.path.eq_ignore_ascii_case(&system),
            ),
            path: place.path,
            label: place.label,
            internal: place.internal,
        })
        .collect()
}

#[cfg(not(windows))]
fn search_places(_launcher: &lb_core::config::LauncherConfig) -> Vec<SearchPlace> {
    Vec::new()
}

#[derive(Serialize)]
pub struct SearchPlaces {
    drives: Vec<SearchPlace>,
    /// There are too many files: some cannot be found.
    full: bool,
}

/// What the launcher searches, for its settings.
#[tauri::command]
pub async fn launcher_drives(app: AppHandle) -> SearchPlaces {
    SearchPlaces {
        drives: search_places(&app.state::<AppState>().config().launcher),
        full: app.state::<Tools>().index.is_full(),
    }
}

fn refresh_index(app: &AppHandle, tools: &Tools) {
    let launcher = app.state::<AppState>().config().launcher;
    let mut drives = search_places(&launcher);
    // One that is slow to answer comes after the others.
    drives.sort_by_key(|place| !place.internal);
    let sources = Sources {
        drives: drives
            .into_iter()
            .filter(|place| place.on)
            .map(|place| place.path)
            .collect(),
        folders: launcher.folders,
    };
    let handle = app.clone();
    tools.index.refresh(sources, move || {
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    /// Closes when it loses focus.
    Popup,
    /// Startup bar, which stays open.
    Bar,
    /// Launcher loaded in advance: stays hidden until it is asked for.
    Warm,
}

/// Margin around a floating window. The startup bar has none: it stays on
/// screen, and a transparent margin would catch the clicks meant for what is
/// below.
fn margin(label: &str, bar: bool) -> f64 {
    if cfg!(windows) && !(label == LAUNCHER && bar) {
        GLASS_MARGIN
    } else {
        0.0
    }
}

fn is_bar(app: &AppHandle) -> bool {
    app.try_state::<Tools>()
        .is_some_and(|tools| tools.bar.load(Ordering::Relaxed))
}

fn open(app: &AppHandle, label: &'static str, mode: Mode) -> tauri::Result<()> {
    let bar = mode == Mode::Bar;
    if label == LAUNCHER
        && let Some(tools) = app.try_state::<Tools>()
    {
        tools.bar.store(bar, Ordering::Relaxed);
    }
    let around = margin(label, bar);
    let glass = around > 0.0;
    let mut address = format!("popup.html?view={label}");
    if bar {
        address.push_str("&bar=1");
    }
    if glass {
        address.push_str("&glass=1");
    }
    if mode == Mode::Warm {
        address.push_str("&warm=1");
    }
    let url = WebviewUrl::App(address.into());
    let (init_w, init_h) = if label == CLIPBOARD {
        (380.0 + 2.0 * around, 480.0 + 2.0 * around)
    } else {
        (
            LAUNCHER_WIDTH + 2.0 * around,
            LAUNCHER_COMPACT + 2.0 * around,
        )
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
        .shadow(!glass)
        .transparent(glass)
        // Shown by the page once ready: no white flash.
        .visible(false);
    if label == LAUNCHER {
        builder = builder
            .min_inner_size(init_w, init_h)
            .max_inner_size(init_w, LAUNCHER_HEIGHT + 2.0 * around);
    }
    let window = builder.build()?;
    let _ = place(&window, label)?;
    let handle = window.clone();
    window.on_window_event(move |event| {
        if !bar
            && matches!(event, WindowEvent::Focused(false))
            && handle.is_visible().unwrap_or(false)
        {
            close(handle.app_handle(), label);
        }
    });
    Ok(())
}

/// Computes target `(x, y, width, height)` for a popup within `area`.
fn popup_geometry(
    label: &str,
    area: (i32, i32, i32, i32, i32, i32),
    scale: f64,
    margin: f64,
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
    let around = (margin * scale) as i32;
    let (x, y) = (x - around, y - around);
    let (width, height) = (width + 2 * around, height + 2 * around);
    (x, y, width as u32, height as u32)
}

/// Clipboard near the pointer; launcher in the upper third of the screen.
fn place(window: &WebviewWindow, label: &str) -> tauri::Result<(i32, i32, u32, u32)> {
    let area = desktop::cursor_area();
    let (_, _, left, top, _, _) = area;
    // Move to the right screen first, to know its scale.
    window.set_position(PhysicalPosition::new(left, top))?;
    let scale = window.scale_factor()?;
    let (x, y, width, height) = popup_geometry(
        label,
        area,
        scale,
        margin(label, is_bar(window.app_handle())),
    );
    window.set_size(PhysicalSize::new(width, height))?;
    window.set_position(PhysicalPosition::new(x, y))?;
    Ok((x, y, width, height))
}

/// Both the settings and Windows want animations. Elsewhere the floating windows
/// are not transparent: the system closes them its own way.
fn animated(config: &Config) -> bool {
    #[cfg(windows)]
    let wanted = desktop::animations_enabled();
    #[cfg(not(windows))]
    let wanted = false;
    wanted && config.general.animations
}

/// Closes a floating window, because something else was opened or chosen.
fn close(app: &AppHandle, label: &'static str) {
    leave(app, label, false);
}

pub fn close_launcher(app: &AppHandle) {
    close(app, LAUNCHER);
}

/// The page plays its way out, then the window goes. `back`: the window used
/// before takes the keyboard back at once, nothing typed is lost meanwhile.
fn leave(app: &AppHandle, label: &'static str, back: bool) {
    let Some(window) = app.get_webview_window(label) else {
        return;
    };
    let Some(tools) = app.try_state::<Tools>() else {
        return finish(app, label);
    };
    if margin(label, is_bar(app)) == 0.0
        || !window.is_visible().unwrap_or(false)
        || !animated(&app.state::<AppState>().config())
    {
        return finish(app, label);
    }
    let turn = tools.turns.fetch_add(1, Ordering::Relaxed);
    {
        let mut leaving = lock(&tools.leaving);
        if leaving.contains_key(label) {
            return;
        }
        leaving.insert(label, turn);
    }
    let _ = window.set_ignore_cursor_events(true);
    let _ = window.emit_to(label, "popup-leave", ());
    if back && window.is_focused().unwrap_or(false) {
        let target = *lock(&tools.target);
        desktop::focus_window(target);
    }
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(LEAVING);
        let Some(tools) = app.try_state::<Tools>() else {
            return;
        };
        let _opening = lock(&tools.opening);
        let mut leaving = lock(&tools.leaving);
        if leaving.get(label) != Some(&turn) {
            return;
        }
        leaving.remove(label);
        drop(leaving);
        finish(&app, label);
    });
}

/// Takes a floating window away; the launcher is only hidden if it is kept ready.
fn finish(app: &AppHandle, label: &str) {
    let Some(window) = app.get_webview_window(label) else {
        return;
    };
    let launcher = app.state::<AppState>().config().launcher;
    if label == LAUNCHER && launcher.enabled && launcher.keep_ready && !is_bar(app) {
        let _ = window.hide();
        let _ = window.set_ignore_cursor_events(false);
        let _ = window.emit_to(LAUNCHER, "launcher-closed", ());
    } else {
        let _ = window.destroy();
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PopupState {
    config: Config,
    /// Modules turned off from the administration.
    hidden: Vec<String>,
    language: &'static str,
}

#[tauri::command]
pub fn popup_state(state: State<'_, AppState>) -> PopupState {
    let config = state.config();
    PopupState {
        language: crate::i18n::language(&config),
        hidden: gate::hidden(),
        config,
    }
}

/// The launcher bar follows the height of its results.
#[tauri::command]
pub fn launcher_resize(window: WebviewWindow, height: f64) {
    if window.label() == LAUNCHER && height.is_finite() {
        let around = 2.0 * margin(LAUNCHER, is_bar(window.app_handle()));
        let width = LAUNCHER_WIDTH + around;
        let height = height.clamp(LAUNCHER_COMPACT + around, LAUNCHER_HEIGHT + around);
        let _ = window.set_size(LogicalSize::new(width, height));
        #[cfg(target_os = "linux")]
        if desktop::is_wayland() {
            desktop::resize_wayland_popup(
                &title(window.label()),
                width.round() as u32,
                height.round() as u32,
            );
        }
    }
}

#[tauri::command]
pub fn popup_ready(window: WebviewWindow) {
    let _ = window.show();
    #[cfg(target_os = "linux")]
    if desktop::is_wayland() {
        let area = desktop::cursor_area();
        // On Wayland, compositor coordinates (hyprctl/swaymsg) are already in logical pixels.
        let (x, y, width, height) = popup_geometry(window.label(), area, 1.0, 0.0);
        let _ = window.set_focus();
        desktop::configure_wayland_popup(&title(window.label()), x, y, width, height);
        return;
    }
    focus(&window);
}

#[tauri::command]
pub fn popup_close(window: WebviewWindow) {
    let label = if window.label() == CLIPBOARD {
        CLIPBOARD
    } else {
        LAUNCHER
    };
    leave(window.app_handle(), label, true);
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
    // The launcher searches the history too.
    close(&app, LAUNCHER);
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

/// Text found among the snippets.
#[derive(Serialize)]
pub struct Text {
    /// Position of the snippet.
    id: u64,
    title: String,
    detail: String,
    score: i32,
}

#[derive(Serialize)]
pub struct Window {
    id: isize,
    title: String,
    path: String,
    /// Its application, when it is among the results.
    app: Option<String>,
    score: i32,
}

/// An item of the clipboard history.
#[derive(Serialize)]
pub struct Clip {
    id: u64,
    /// Empty for an image.
    title: String,
    copied_at: u64,
    /// Name of the first file, for its icon; empty for a text.
    file: String,
    /// Its size, for an image.
    image: Option<(u32, u32)>,
    score: i32,
}

#[derive(Default, Serialize)]
pub struct Results {
    calculation: Option<String>,
    entries: Vec<Found>,
    windows: Vec<Window>,
    clips: Vec<Clip>,
    snippets: Vec<Text>,
    indexing: bool,
}

/// Beginning of a text, on one line.
fn one_line(text: &str) -> String {
    let start: String = text.chars().take(300).collect();
    let line = start.split_whitespace().collect::<Vec<_>>().join(" ");
    line.chars().take(120).collect()
}

/// Best first, and no more than `limit`.
fn keep_best<T>(mut list: Vec<T>, limit: usize, score: impl Fn(&T) -> i32) -> Vec<T> {
    list.sort_by_key(|item| std::cmp::Reverse(score(item)));
    list.truncate(limit);
    list
}

/// What the application found opens, to know its windows.
#[cfg(windows)]
fn target_of(tools: &Tools, app: &str) -> Option<String> {
    app.to_lowercase()
        .ends_with(".lnk")
        .then(|| tools.index.target(app, desktop::shortcut_target))
        .flatten()
}

/// The windows do not give their program there.
#[cfg(target_os = "linux")]
fn target_of(_tools: &Tools, _app: &str) -> Option<String> {
    None
}

/// Windows whose title matches, and those of the applications found.
fn search_windows(tools: &Tools, terms: &[String], entries: &[Found]) -> Vec<Window> {
    let open = desktop::open_windows();
    tools
        .index
        .allow(open.iter().map(|window| window.path.clone()));
    let apps: Vec<(&Found, Option<String>)> = entries
        .iter()
        .filter(|entry| entry.kind == "app" && !open.is_empty())
        .map(|entry| (entry, target_of(tools, &entry.path)))
        .collect();
    let found = open
        .into_iter()
        .filter_map(|window| {
            let program = window.path.rsplit('\\').next().unwrap_or_default();
            let name = search::fold(&format!("{} {program}", window.title));
            let score = search::score(&name, terms, search::Reach::Close);
            let app = apps.iter().find(|(entry, target)| {
                lb_core::apps::is_program(&entry.path, target.as_deref(), &window.path)
            });
            // An application adds 500 to its own score.
            let of_app = app.map(|(entry, _)| entry.score - 500);
            Some(Window {
                score: score.max(of_app)?,
                app: app.map(|(entry, _)| entry.path.clone()),
                id: window.id,
                title: window.title,
                path: window.path,
            })
        })
        .collect();
    keep_best(found, MAX_WINDOWS, |window: &Window| window.score)
}

fn search_clips(tools: &Tools, terms: &[String], limit: usize) -> Vec<Clip> {
    lock(&tools.history)
        .items()
        .iter()
        // An image has no word to be found with: only in the whole history.
        .filter(|item| terms.is_empty() || item.image.is_none())
        .filter_map(|item| {
            let names: Vec<&str> = item
                .files
                .iter()
                .map(|path| path.rsplit(['\\', '/']).next().unwrap_or(path))
                .collect();
            // The beginning is enough: some items are very long.
            let start: String = if names.is_empty() {
                item.text.chars().take(2_000).collect()
            } else {
                names.join(", ")
            };
            let score = search::score(&search::fold(&start), terms, search::Reach::Exact)?;
            Some(Clip {
                id: item.id,
                title: one_line(&start),
                copied_at: item.copied_at,
                file: names.first().copied().unwrap_or_default().to_string(),
                image: item.image.as_ref().map(|image| (image.width, image.height)),
                score,
            })
        })
        // Most recent first, as in the history.
        .take(limit)
        .collect()
}

fn search_snippets(config: &Config, terms: &[String], limit: usize) -> Vec<Text> {
    search_snippets_with(
        config,
        terms,
        limit,
        desktop::local_time(),
        snippets::current_date_pattern(),
        desktop::clipboard_text,
    )
}

fn search_snippets_with(
    config: &Config,
    terms: &[String],
    limit: usize,
    now: snippets::Now,
    date_pattern: &str,
    mut clipboard_text: impl FnMut() -> Option<String>,
) -> Vec<Text> {
    let mut cached_clipboard: Option<Option<String>> = None;
    let found = config
        .snippets
        .items
        .iter()
        .enumerate()
        .filter_map(|(index, snippet)| {
            let raw = one_line(&snippet.text);
            let base = one_line(
                &snippets::expand(&snippet.text, Case::AsWritten, now, date_pattern, None).text,
            );
            let all = format!("{} {} {raw} {base}", snippet.abbreviation, snippet.label);
            let score = search::score(&search::fold(&all), terms, search::Reach::Close)?;
            // Only read the clipboard lazily for matched snippets that actually reference it.
            let preview = if snippets::wants_clipboard(&snippet.text) {
                let clip = cached_clipboard
                    .get_or_insert_with(&mut clipboard_text)
                    .as_deref();
                one_line(
                    &snippets::expand(&snippet.text, Case::AsWritten, now, date_pattern, clip).text,
                )
            } else {
                base
            };
            Some(Text {
                id: index as u64,
                title: if snippet.label.is_empty() {
                    preview.clone()
                } else {
                    snippet.label.clone()
                },
                detail: format!("{}  →  {preview}", snippet.abbreviation),
                score,
            })
        })
        .collect();
    keep_best(found, limit, |snippet: &Text| snippet.score)
}

/// `scope`: only this kind of result (`files`, `windows`, `clipboard`,
/// `snippets`, `calculator`), with more of them. An empty search in a scope
/// lists what there is.
#[tauri::command]
pub async fn launcher_search(app: AppHandle, query: String, scope: Option<String>) -> Results {
    let tools = app.state::<Tools>();
    let config = app.state::<AppState>().config();
    let scope = scope.as_deref();
    let wanted = |plugin: &str| match scope {
        Some(scope) => scope == plugin,
        None => !config
            .launcher
            .disabled_plugins
            .iter()
            .any(|id| id == plugin),
    };
    let terms = search::terms(&query);
    if terms.is_empty() && scope.is_none() {
        return Results::default();
    }
    let (most, others) = if scope.is_some() {
        (30, 30)
    } else {
        (MAX_ENTRIES, MAX_OTHERS)
    };
    let habits: HashMap<String, i32> = if config.launcher.learn {
        tools.habits.bonus()
    } else {
        HashMap::new()
    };
    let entries = if wanted("files") {
        tools.index.search(&query, most, |path| {
            habits.get(path).copied().unwrap_or_default()
        })
    } else {
        Vec::new()
    };
    Results {
        calculation: wanted("calculator")
            .then(|| lb_core::calc::evaluate(&query))
            .flatten(),
        windows: if wanted("windows") {
            search_windows(&tools, &terms, &entries)
        } else {
            Vec::new()
        },
        clips: if wanted("clipboard") && config.clipboard.enabled {
            search_clips(
                &tools,
                &terms,
                if scope.is_some() { MAX_CLIPS } else { others },
            )
        } else {
            Vec::new()
        },
        snippets: if wanted("snippets") {
            search_snippets(&config, &terms, others)
        } else {
            Vec::new()
        },
        entries,
        indexing: tools.index.is_building(),
    }
}

/// Files of the whole computer, given by Everything. Asked by the page after the
/// other results: going through every name takes a moment.
#[tauri::command]
pub async fn launcher_everything(app: AppHandle, query: String, scoped: bool) -> Vec<Found> {
    let launcher = app.state::<AppState>().config().launcher;
    let wanted = launcher.everything
        && (scoped || !launcher.disabled_plugins.iter().any(|id| id == "files"));
    if !wanted {
        return Vec::new();
    }
    tauri::async_runtime::spawn_blocking(move || everything(&query, scoped))
        .await
        .unwrap_or_default()
}

#[cfg(windows)]
fn everything(query: &str, scoped: bool) -> Vec<Found> {
    use lb_core::everything::{is_noise, is_syntax, query as quoted};

    const PATIENCE: std::time::Duration = std::time::Duration::from_millis(1500);
    let found = |file: desktop::FoundFile, score| {
        let name = file.path.rsplit('\\').next().unwrap_or_default();
        Found {
            kind: if file.folder { "folder" } else { "file" },
            // A disk has nothing after its last "\".
            name: if name.is_empty() { &file.path } else { name }.to_string(),
            score,
            path: file.path,
        }
    };
    if scoped && is_syntax(query) {
        // Its own syntax: its own order.
        return desktop::everything_search(query.trim(), 50, PATIENCE)
            .into_iter()
            .zip((0..).map(|rank| 500 - rank))
            .map(|(file, score)| found(file, score))
            .collect();
    }
    let Some(asked) = quoted(query) else {
        return Vec::new();
    };
    let terms = search::terms(query);
    let list = desktop::everything_search(&asked, 3000, PATIENCE)
        .into_iter()
        .filter(|file| scoped || !is_noise(&file.path))
        .filter_map(|file| {
            let name = search::fold(file.path.rsplit('\\').next().unwrap_or_default());
            let score = search::score_file(&name, &file.path, &terms)?;
            Some(found(file, score))
        })
        .collect();
    if scoped {
        return keep_best(list, 30, |file: &Found| file.score);
    }
    // The same name everywhere ("README.md") would hide the rest.
    let mut names: HashMap<String, usize> = HashMap::new();
    let mut best = keep_best(list, usize::MAX, |file: &Found| file.score);
    best.retain(|file| {
        let seen = names.entry(file.name.to_lowercase()).or_default();
        *seen += 1;
        *seen <= 3
    });
    best.truncate(MAX_ENTRIES);
    best
}

#[cfg(target_os = "linux")]
fn everything(_query: &str, _scoped: bool) -> Vec<Found> {
    Vec::new()
}

/// Everything runs: the settings say so.
#[tauri::command]
pub fn everything_found() -> bool {
    #[cfg(windows)]
    return desktop::everything_runs();
    #[cfg(target_os = "linux")]
    false
}

#[derive(Serialize)]
pub struct Place {
    /// Known folder, whose name the page translates.
    id: &'static str,
    path: PathBuf,
}

/// What the bar offers before anything is typed.
#[derive(Serialize)]
pub struct Home {
    folders: Vec<Place>,
    /// Applications opened the most, then others to fill the row.
    apps: Vec<AppEntry>,
}

/// Applications on the first screen of the launcher.
const HOME_APPS: usize = 5;

#[tauri::command]
pub async fn launcher_home(app: AppHandle) -> Home {
    let tools = app.state::<Tools>();
    let known = app.path();
    let folders = [
        ("desktop", known.desktop_dir()),
        ("documents", known.document_dir()),
        ("downloads", known.download_dir()),
        ("pictures", known.picture_dir()),
        ("music", known.audio_dir()),
        ("videos", known.video_dir()),
    ]
    .into_iter()
    .filter_map(|(id, path)| {
        let path = path.ok().filter(|path| path.is_dir())?;
        Some(Place { id, path })
    })
    .collect();
    let mut all = tools.index.apps();
    let often = if app.state::<AppState>().config().launcher.learn {
        tools.habits.favourites(50)
    } else {
        Vec::new()
    };
    // Without habits yet: the applications that everyone knows.
    all.sort_by_key(|entry| {
        let used = often.iter().position(|path| *path == entry.path);
        (used.unwrap_or(usize::MAX), lb_core::apps::rank(&entry.name))
    });
    all.truncate(HOME_APPS);
    Home { folders, apps: all }
}

/// Every application with its group.
#[tauri::command]
pub async fn launcher_apps(app: AppHandle) -> Vec<AppEntry> {
    app.state::<Tools>().index.apps()
}

/// One question at a time to the players: a program that does not answer must
/// not pile up threads, since the page asks every second.
static PLAYERS: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Runs `ask` outside of the interface, or fails if another one still runs.
async fn with_players<T: Send + 'static>(
    ask: impl FnOnce() -> T + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(move || players(ask).ok_or_else(|| "busy".to_string()))
        .await
        .map_err(|error| error.to_string())?
}

/// The same, from a thread that may block. `None`: another question still runs.
pub fn players<T>(ask: impl FnOnce() -> T) -> Option<T> {
    let _one = match PLAYERS.try_lock() {
        Ok(guard) => guard,
        Err(std::sync::TryLockError::Poisoned(guard)) => guard.into_inner(),
        Err(std::sync::TryLockError::WouldBlock) => return None,
    };
    Some(ask())
}

/// Music or video being played, for the home screen of the launcher.
#[tauri::command]
pub async fn media_now(
    window: WebviewWindow,
    last: Option<String>,
) -> Result<Option<Playing>, String> {
    // The option is that of the launcher, not of the widget.
    if window.label() == LAUNCHER && !window.state::<AppState>().config().launcher.media {
        return Ok(None);
    }
    with_players(move || desktop::now_playing(last.as_deref())).await
}

/// Its picture, or the icon of the program that plays it. Empty without either.
#[tauri::command]
pub async fn media_picture(
    source: String,
    icon: Option<String>,
    cover: bool,
) -> Result<ipc::Response, String> {
    with_players(move || {
        let picture = if cover {
            desktop::media_cover(&source)
        } else {
            icon.and_then(|path| desktop::application_icon(&path))
        };
        ipc::Response::new(picture.unwrap_or_default())
    })
    .await
}

/// `command`: an id of `lb_core::media::Command`. `source`: the program, or
/// nothing for the one that plays.
#[tauri::command]
pub async fn media_command(source: Option<String>, command: String) -> bool {
    let Some(command) = lb_core::media::Command::parse(&command) else {
        return false;
    };
    let send = move || desktop::media_command(source.as_deref(), command);
    let sent = tauri::async_runtime::spawn_blocking(send).await;
    sent.unwrap_or(false)
}

/// Shows the program that plays: its open window, else the program itself.
#[tauri::command]
pub async fn media_open(
    handle: AppHandle,
    source: String,
    app: String,
    title: String,
    icon: Option<String>,
) -> bool {
    let open = move || {
        #[cfg(target_os = "linux")]
        if desktop::media_raise(&source) {
            return true;
        }
        let window = desktop::open_windows()
            .into_iter()
            .map(|window| {
                let file = window.path.rsplit('\\').next().unwrap_or_default();
                let program = file.rsplit_once('.').map_or(file, |(stem, _)| stem);
                let rank =
                    lb_core::media::window_rank(&window.title, program, &source, &app, &title);
                (rank, window.id)
            })
            .filter(|(rank, _)| *rank > 0)
            // The first of the best: the most recently used one.
            .reduce(|best, other| if other.0 > best.0 { other } else { best });
        match (window, icon) {
            (Some((_, id)), _) => desktop::focus_window(id),
            (None, Some(entry)) => desktop::open_target(&entry),
            _ => false,
        }
    };
    let done = tauri::async_runtime::spawn_blocking(open).await;
    // After: only the program in front may choose the next one.
    close(&handle, LAUNCHER);
    done.unwrap_or(false)
}

/// Goes to this position, in milliseconds.
#[tauri::command]
pub async fn media_seek(source: String, position: u64) -> bool {
    let send = move || desktop::media_seek(&source, position);
    let sent = tauri::async_runtime::spawn_blocking(send).await;
    sent.unwrap_or(false)
}

/// Volume of the program that plays, from 0 to 1, after having changed it to
/// `level`. Nothing if it has no volume of its own.
#[tauri::command]
pub async fn media_volume(
    source: Option<String>,
    program: Option<String>,
    level: Option<f32>,
) -> Option<f32> {
    let ask = move || {
        let (source, program) = match (source, program) {
            (Some(source), Some(program)) => (source, program),
            _ => desktop::now_playing(None).map(|media| (media.source, media.app))?,
        };
        desktop::media_volume(&source, &program, level.filter(|level| level.is_finite()))
    };
    tauri::async_runtime::spawn_blocking(ask)
        .await
        .ok()
        .flatten()
}

/// Wi-Fi and Bluetooth: whether they are on.
#[tauri::command]
pub async fn launcher_radios() -> Radios {
    tauri::async_runtime::spawn_blocking(desktop::radios)
        .await
        .unwrap_or_default()
}

/// `false` if the system refused.
#[tauri::command]
pub async fn launcher_radio(radio: String, on: bool) -> bool {
    let Some(radio) = Radio::parse(&radio) else {
        return false;
    };
    tauri::async_runtime::spawn_blocking(move || desktop::set_radio(radio, on))
        .await
        .unwrap_or(false)
}

/// Name of the network and of a device that are connected.
#[tauri::command]
pub async fn launcher_connected() -> Connected {
    tauri::async_runtime::spawn_blocking(desktop::connected)
        .await
        .unwrap_or_default()
}

/// Whether `launcher_links` would make the system ask something first.
#[tauri::command]
pub async fn launcher_links_access(radio: String) -> Option<Access> {
    let radio = Radio::parse(&radio)?;
    tauri::async_runtime::spawn_blocking(move || desktop::links_access(radio))
        .await
        .ok()
}

/// Networks in reach, or paired devices.
#[tauri::command]
pub async fn launcher_links(radio: String) -> Vec<Link> {
    let Some(radio) = Radio::parse(&radio) else {
        return Vec::new();
    };
    tauri::async_runtime::spawn_blocking(move || desktop::links(radio))
        .await
        .unwrap_or_default()
}

/// Connects or leaves one of them, looked for again among those in reach.
#[tauri::command]
pub async fn launcher_radio_link(radio: String, id: String, on: bool) -> bool {
    let Some(radio) = Radio::parse(&radio) else {
        return false;
    };
    let run = move || {
        let links = desktop::links(radio);
        let link = links.iter().find(|link| link.id == id && link.ready);
        link.is_some_and(|link| desktop::set_link(radio, link, on))
    };
    tauri::async_runtime::spawn_blocking(run)
        .await
        .unwrap_or(false)
}

/// The panel of the system, which asks for the passwords and pairs the devices.
#[tauri::command]
pub async fn launcher_link_settings(app: AppHandle, radio: String) -> bool {
    let Some(radio) = Radio::parse(&radio) else {
        return false;
    };
    close(&app, LAUNCHER);
    tauri::async_runtime::spawn_blocking(move || open_link_settings(radio))
        .await
        .unwrap_or(false)
}

#[cfg(windows)]
fn open_link_settings(radio: Radio) -> bool {
    desktop::open_target(match radio {
        Radio::Wifi => "ms-availablenetworks:",
        Radio::Bluetooth => "ms-settings:bluetooth",
    })
}

#[cfg(target_os = "linux")]
fn open_link_settings(radio: Radio) -> bool {
    let names: &[&str] = match radio {
        Radio::Wifi => &["gnome-wifi-panel", "kcm_networkmanagement"],
        Radio::Bluetooth => &["gnome-bluetooth-panel", "kcm_bluetooth"],
    };
    crate::widgets::installed(names)
        .or_else(|| crate::widgets::installed(&["org.gnome.settings", "systemsettings"]))
        .is_some_and(|path| desktop::open_target(&path))
}

/// Volume of the computer, after `command` (see `lb_core::controls::change`).
#[tauri::command]
pub async fn launcher_sound(command: String, level: Option<f32>) -> Option<Sound> {
    let ask =
        move || desktop::computer_sound(|sound| lb_core::controls::change(sound, &command, level));
    tauri::async_runtime::spawn_blocking(ask)
        .await
        .ok()
        .flatten()
}

/// The user agrees, or no longer does, to send the titles to find the lyrics.
#[tauri::command]
pub async fn media_lyrics_on(app: AppHandle, on: bool) {
    crate::settings::change(&app, |config| config.launcher.lyrics = on);
}

/// Answers already received: a title is only sent once.
static LYRICS: Mutex<Vec<(String, Option<Lyrics>)>> = Mutex::new(Vec::new());
const MAX_LYRICS: usize = 20;
/// The service asked to wait until then.
static QUIET: Mutex<Option<Instant>> = Mutex::new(None);

/// Lyrics of a title, from lrclib.net. Only once the user has agreed: this is
/// the only thing of the launcher that leaves the computer.
#[tauri::command]
pub async fn media_lyrics(
    app: AppHandle,
    title: String,
    artist: String,
    duration: u64,
) -> Result<Option<Lyrics>, String> {
    if !app.state::<AppState>().config().launcher.lyrics {
        return Err("off".into());
    }
    let read = move || {
        let (title, artist) = lyrics::tidy(&title, &artist);
        if title.is_empty() {
            return Ok(None);
        }
        let key = format!("{title}\n{artist}\n{}", duration / 1000);
        let known = lock(&LYRICS)
            .iter()
            .find(|(other, _)| *other == key)
            .map(|(_, found)| found.clone());
        if let Some(found) = known {
            return Ok(found);
        }
        if lock(&QUIET).is_some_and(|until| Instant::now() < until) {
            return Err("busy".to_string());
        }
        let answer = crate::status::client()
            .and_then(|client| {
                client
                    .get(lyrics::address(&title, &artist))
                    // The service asks for the address of the program.
                    .header(
                        reqwest::header::USER_AGENT,
                        concat!(
                            "little-box/",
                            env!("CARGO_PKG_VERSION"),
                            " (https://little-box.site)"
                        ),
                    )
                    .send()
            })
            .map_err(|error| error.to_string())?;
        if matches!(answer.status().as_u16(), 429 | 503) {
            let wait = answer
                .headers()
                .get(reqwest::header::RETRY_AFTER)
                .and_then(|value| value.to_str().ok()?.parse().ok())
                .unwrap_or(60_u64);
            *lock(&QUIET) = Some(Instant::now() + Duration::from_secs(wait.clamp(1, 3600) + 5));
            return Err("busy".to_string());
        }
        let records: Vec<lyrics::Record> = answer
            .error_for_status()
            .and_then(|answer| answer.json())
            .map_err(|error| error.to_string())?;
        let found = lyrics::choose(&records, &artist, duration);
        let mut known = lock(&LYRICS);
        known.push((key, found.clone()));
        if known.len() > MAX_LYRICS {
            known.remove(0);
        }
        Ok(found)
    };
    tauri::async_runtime::spawn_blocking(read)
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
pub fn launcher_forget(tools: State<'_, Tools>) {
    tools.habits.forget();
}

/// Brings an open window to the front.
#[tauri::command]
pub fn launcher_window(app: AppHandle, id: isize) -> bool {
    // Before closing: only the program in front may choose the next one.
    let done = desktop::focus_window(id);
    close(&app, LAUNCHER);
    done
}

/// Lock, sleep, restart… The page asks to confirm those that lose something.
#[tauri::command]
pub async fn launcher_session(app: AppHandle, id: String) -> bool {
    close(&app, LAUNCHER);
    tauri::async_runtime::spawn_blocking(move || desktop::session_command(&id))
        .await
        .unwrap_or(false)
}

/// Opens the settings on a page.
#[tauri::command]
pub fn launcher_page(app: AppHandle, page: String) {
    close(&app, LAUNCHER);
    crate::settings::open_page(&app, &page);
}

/// Switches a module on or off. The launcher stays: it says what has changed.
#[tauri::command]
pub async fn launcher_module(app: AppHandle, module: String) -> Result<(), String> {
    if module == "widgets" && !crate::widgets::allowed(&app) {
        // To be bought: its page says it.
        launcher_page(app, module);
        return Ok(());
    }
    let flip = |value: &mut bool| *value = !*value;
    crate::settings::change(&app, |config| match module.as_str() {
        "accents" => flip(&mut config.accents.enabled),
        "remap" => flip(&mut config.remap.enabled),
        "keydisplay" => flip(&mut config.key_display.enabled),
        "snippets" => flip(&mut config.snippets.enabled),
        "hotcoffee" => flip(&mut config.hot_coffee.enabled),
        "widgets" => flip(&mut config.widgets.enabled),
        _ => {}
    });
    match app.state::<AppState>().awake.last_error() {
        Some(error) if module == "hotcoffee" => Err(error),
        _ => Ok(()),
    }
}

/// Pastes a text into the previous window.
fn paste_text(app: &AppHandle, text: &str) -> Result<(), String> {
    let tools = app.state::<Tools>();
    let target = *lock(&tools.target);
    let desktop = tools.desktop.as_ref().ok_or("unavailable")?;
    if !desktop.copy(Content::Text(text)) {
        return Err("clipboard busy".into());
    }
    desktop::paste_into(target);
    close(app, LAUNCHER);
    Ok(())
}

#[tauri::command]
pub async fn launcher_paste(app: AppHandle, text: String) -> Result<(), String> {
    paste_text(&app, &text)
}

/// Text of a snippet, its date and clipboard filled in.
fn expanded(text: &str) -> String {
    let clipboard = snippets::wants_clipboard(text)
        .then(desktop::clipboard_text)
        .flatten();
    snippets::expand(
        text,
        Case::AsWritten,
        desktop::local_time(),
        snippets::current_date_pattern(),
        clipboard.as_deref(),
    )
    .text
}

#[tauri::command]
pub async fn launcher_snippet(app: AppHandle, id: usize) -> Result<(), String> {
    let items = app.state::<AppState>().config().snippets.items;
    let snippet = items.get(id).ok_or("missing")?;
    paste_text(&app, &expanded(&snippet.text))
}

/// What a snippet will type, for the settings page.
#[tauri::command]
pub async fn snippet_preview(text: String) -> String {
    expanded(&text)
}

/// The try-out field of the settings page has the focus, or lost it.
#[tauri::command]
pub fn snippet_trying(active: bool) {
    snippets::TRYING.store(active, Ordering::Relaxed);
}

/// Icon of an application row: PNG (Windows) or PNG/SVG file (Linux).
/// Lets the memory page ask for the icons of the programs it lists.
pub fn allow_icons(app: &AppHandle, programs: impl Iterator<Item = String>) {
    if let Some(tools) = app.try_state::<Tools>() {
        tools.index.allow_measured(programs);
    }
}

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
pub async fn launcher_open(app: AppHandle, path: String, reveal: bool) -> bool {
    let done = if reveal {
        desktop::reveal(&path)
    } else {
        desktop::open_target(&path)
    };
    close(&app, LAUNCHER);
    if done && !reveal && app.state::<AppState>().config().launcher.learn {
        app.state::<Tools>().habits.record(&path);
    }
    done
}

/// Opens a web address (or a Windows settings page) typed or built by the page.
#[tauri::command]
pub async fn launcher_address(app: AppHandle, address: String) -> bool {
    let allowed = ["https://", "http://", "ms-settings:"];
    let done =
        allowed.iter().any(|start| address.starts_with(start)) && desktop::open_target(&address);
    close(&app, LAUNCHER);
    done
}

/// Searches a site of the quick links.
#[tauri::command]
pub async fn launcher_link(app: AppHandle, keyword: String, query: String) -> bool {
    let links = app.state::<AppState>().config().launcher.links;
    let done = links
        .iter()
        .find(|link| link.keyword == keyword)
        .is_some_and(|link| {
            desktop::open_target(&lb_core::websearch::url("custom", &link.url, &query))
        });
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
    leave(&app, LAUNCHER, true);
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
        let (x, y, w, h) = popup_geometry(CLIPBOARD, area, 1.0, 0.0);
        assert_eq!((w, h), (380, 480));
        assert_eq!((x, y), (1920 - 380, 1080 - 480));
    }

    #[test]
    fn the_margin_does_not_move_the_launcher() {
        let area = (100, 100, 0, 0, 1920, 1080);
        let (x, y, w, h) = popup_geometry(LAUNCHER, area, 1.5, 0.0);
        let around = (GLASS_MARGIN * 1.5) as i32;
        assert_eq!(
            popup_geometry(LAUNCHER, area, 1.5, GLASS_MARGIN),
            (
                x - around,
                y - around,
                w + 2 * around as u32,
                h + 2 * around as u32
            )
        );
    }

    #[test]
    fn long_texts_are_shown_on_one_line() {
        assert_eq!(one_line("  a\n\n b\tc "), "a b c");
        assert_eq!(one_line(&"x".repeat(500)).len(), 120);
    }

    #[test]
    fn popup_geometry_places_launcher_in_upper_third_at_compact_height() {
        let area = (100, 100, 0, 0, 1920, 1080);
        let (x, y, w, h) = popup_geometry(LAUNCHER, area, 1.0, 0.0);
        assert_eq!(w, LAUNCHER_WIDTH as u32);
        assert_eq!(h, LAUNCHER_COMPACT as u32);
        assert_eq!(x, (1920 - LAUNCHER_WIDTH as i32) / 2);
        assert_eq!(y, (1080 - LAUNCHER_HEIGHT as i32) / 3);
    }

    #[test]
    fn search_snippets_expands_placeholders_in_preview() {
        let mut config = Config::default();
        config.snippets.items = vec![
            snippets::Snippet {
                abbreviation: ";e2e".into(),
                label: "Date test".into(),
                text: "EXPANDED_OK {date} {time}".into(),
            },
            snippets::Snippet {
                abbreviation: ";clip".into(),
                label: String::new(),
                text: "Link: {clipboard}".into(),
            },
        ];
        let now = snippets::Now {
            year: 2026,
            month: 12,
            day: 25,
            hour: 14,
            minute: 30,
            second: 0,
        };
        let mut clipboard_reads = 0;

        let date_hits = search_snippets_with(
            &config,
            &search::terms(";e2e"),
            10,
            now,
            "YYYY-MM-DD",
            || {
                clipboard_reads += 1;
                Some("https://example.com".into())
            },
        );
        assert_eq!(date_hits.len(), 1);
        assert_eq!(date_hits[0].title, "Date test");
        assert_eq!(date_hits[0].detail, ";e2e  →  EXPANDED_OK 2026-12-25 14:30");
        assert_eq!(clipboard_reads, 0);

        let clip_hits = search_snippets_with(
            &config,
            &search::terms(";clip"),
            10,
            now,
            "YYYY-MM-DD",
            || {
                clipboard_reads += 1;
                Some("https://example.com".into())
            },
        );
        assert_eq!(clip_hits.len(), 1);
        assert_eq!(clip_hits[0].title, "Link: https://example.com");
        assert_eq!(clip_hits[0].detail, ";clip  →  Link: https://example.com");
        assert_eq!(clipboard_reads, 1);
    }
}
