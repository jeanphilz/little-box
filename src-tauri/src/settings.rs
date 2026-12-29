//! Shared state, commands and settings window.

use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};

use lb_core::accents::{LANGUAGES, VariantTable};
use lb_core::config::{Config, Theme};
use lb_core::shortcut::Combo;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_autostart::ManagerExt;

use crate::engine::{self, KeyReport, Keyboard, Listener};
use crate::{config_store, gate, i18n, tray};

pub const WINDOW: &str = "settings";
/// Displayed version: semantic number followed by the date and hour (ddmmyyhh).
const VERSION_LABEL: &str = "1.2.0.26122908";

/// `None`: follow the system.
fn window_theme(theme: Theme) -> Option<tauri::Theme> {
    match theme {
        Theme::Auto => None,
        Theme::Light => Some(tauri::Theme::Light),
        Theme::Dark => Some(tauri::Theme::Dark),
    }
}

pub struct AppState {
    path: PathBuf,
    config: Mutex<Config>,
    keyboard: Result<Keyboard, String>,
    pub(crate) awake: engine::Awake,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl AppState {
    pub fn load(path: PathBuf) -> Self {
        let mut config = config_store::load(&path);
        lb_core::snippets::set_language(i18n::language(&config));
        let active = gate::effective(&config);
        let keyboard = Keyboard::start(active.clone());
        if let (Ok(keyboard), Some(samples)) = (&keyboard, config_store::load_sound(&path)) {
            keyboard.set_custom_sound(samples);
        }
        let awake = engine::Awake::new();
        if awake.apply(&active.hot_coffee).is_err() {
            config.hot_coffee.enabled = false;
        }
        Self {
            path,
            config: Mutex::new(config),
            keyboard,
            awake,
        }
    }

    /// Where the settings are kept.
    pub fn folder(&self) -> Option<&std::path::Path> {
        self.path.parent()
    }

    pub fn config(&self) -> Config {
        lock(&self.config).clone()
    }

    /// First launch: the settings window will show the getting started tour.
    pub fn offer_tour(&self) {
        lock(&self.config).general.show_tour = true;
    }

    pub fn has_keyboard(&self) -> bool {
        self.keyboard.is_ok()
    }

    /// `Some`: the capsule answers to the keys of the volume, instead of Windows.
    #[cfg(windows)]
    pub fn set_volume_keys(
        &self,
        listener: Option<Box<dyn Fn(lb_core::controls::VolumeKey) -> bool + Send>>,
    ) {
        if let Ok(keyboard) = &self.keyboard {
            keyboard.set_volume_keys(listener);
        }
    }

    /// Hands shortcuts over to the keyboard hook. False if it did not start.
    pub fn set_shortcuts(&self, window: isize, combos: Vec<(usize, Combo)>) -> bool {
        match &self.keyboard {
            Ok(keyboard) => {
                keyboard.set_shortcuts(window, combos);
                true
            }
            Err(_) => false,
        }
    }
}

/// Applies then saves new settings.
pub fn update(app: &AppHandle, config: Config) -> Result<Config, String> {
    let state = app.state::<AppState>();
    let previous = state.config();
    let mut config = config.sanitized();
    if state
        .awake
        .apply(&gate::effective(&config).hot_coffee)
        .is_err()
    {
        config.hot_coffee.enabled = false;
    }
    lb_core::snippets::set_language(i18n::language(&config));
    *lock(&state.config) = config.clone();
    if let Ok(keyboard) = &state.keyboard {
        keyboard.set_config(gate::effective(&config));
    }
    tray::refresh(app, &config);
    crate::tools::configure(app, &config);
    crate::widgets::configure(app);
    app.set_theme(window_theme(config.general.theme));
    if let Some(window) = app.get_webview_window(WINDOW) {
        let _ = window.set_title(i18n::strings(&config).title);
    }
    config_store::save(&state.path, &config).map_err(|error| error.to_string())?;
    crate::status::note_enabled(app, &previous, &config);
    Ok(config)
}

/// Hands the features the settings again, after a suspension starts or ends.
/// Nothing is saved.
pub fn follow(app: &AppHandle) {
    let state = app.state::<AppState>();
    let config = state.config();
    let active = gate::effective(&config);
    if let Err(error) = state.awake.apply(&active.hot_coffee) {
        eprintln!("Hot Coffee: {error}");
    }
    if let Ok(keyboard) = &state.keyboard {
        keyboard.set_config(active);
    }
    tray::refresh(app, &config);
    crate::tools::configure(app, &config);
    crate::widgets::configure(app);
}

pub fn persist(app: &AppHandle) {
    let config = app.state::<AppState>().config();
    if let Err(error) = update(app, config) {
        eprintln!("{error}");
    }
}

/// Change coming from the menu: also notifies the window if it is open.
pub fn change(app: &AppHandle, change: impl FnOnce(&mut Config)) {
    let mut config = app.state::<AppState>().config();
    change(&mut config);
    if let Err(error) = update(app, config) {
        eprintln!("{error}");
    }
    let _ = app.emit("config-changed", ());
}

/// Opens the window, or brings it back to the front.
pub fn open(app: &AppHandle) {
    open_page(app, "");
}

/// Same, on the page of a module.
pub fn open_page(app: &AppHandle, page: &str) {
    if gate::suspended() {
        crate::status::open(app);
        return;
    }
    crate::status::refresh(app);
    // Only the name of a page: it goes into an address.
    let page: String = page
        .chars()
        .filter(char::is_ascii_lowercase)
        .take(20)
        .collect();
    if let Some(window) = app.get_webview_window(WINDOW) {
        let _ = window.unminimize();
        let _ = window.set_focus();
        if !page.is_empty() {
            let _ = window.emit_to(WINDOW, "open-page", page);
        }
        return;
    }
    // Creating the window from an event handler can freeze Windows.
    let app = app.clone();
    std::thread::spawn(move || {
        let config = app.state::<AppState>().config();
        let address = if page.is_empty() {
            "index.html".to_string()
        } else {
            format!("index.html?page={page}")
        };
        let built = WebviewWindowBuilder::new(&app, WINDOW, WebviewUrl::App(address.into()))
            .title(i18n::strings(&config).title)
            .theme(window_theme(config.general.theme))
            .inner_size(1060.0, 720.0)
            .min_inner_size(380.0, 420.0)
            // The page draws its own title bar (src/titlebar.ts).
            .decorations(false)
            .shadow(true)
            // Build hidden first so tao sets the Wayland CSD titlebar before
            // GTK realizes the window (avoids gtk_window_set_titlebar warning).
            .visible(false)
            .center()
            .build();
        match built {
            // A required update arrived while it was being created.
            Ok(window) if gate::suspended() => {
                let _ = window.destroy();
            }
            Ok(window) => {
                let _ = window.show();
                let _ = window.set_focus();
            }
            Err(error) => eprintln!("Settings window: {error}"),
        }
    });
}

/// What differs from one system to another, for the page.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Platform {
    os: &'static str,
    wayland: bool,
    keyboard_engine: bool,
    portal_shortcuts: bool,
    /// Whether little-box can detect foreground windows and close windows in this session.
    window_control: bool,
    /// Command to give to a shortcut created in the system.
    command: String,
}

#[cfg(windows)]
fn platform(keyboard_engine: bool) -> Platform {
    Platform {
        os: "windows",
        wayland: false,
        keyboard_engine,
        portal_shortcuts: false,
        window_control: true,
        command: String::new(),
    }
}

#[cfg(target_os = "linux")]
fn platform(keyboard_engine: bool) -> Platform {
    let command = crate::desktop::own_program()
        .map(|path| path.to_string_lossy().into_owned())
        .unwrap_or_else(|_| "little-box".into());
    let wayland = crate::desktop::is_wayland();
    Platform {
        os: "linux",
        wayland,
        keyboard_engine,
        portal_shortcuts: wayland && crate::desktop::portal_shortcuts_available(),
        window_control: crate::desktop::knows_foreground(),
        command: if command.contains(' ') {
            format!("\"{command}\"")
        } else {
            command
        },
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsState {
    platform: Platform,
    config: Config,
    /// Interface language, once "auto" is resolved.
    language: &'static str,
    accent_languages: Vec<&'static str>,
    autostart: bool,
    sounds: Vec<&'static str>,
    custom_sound: bool,
    version: &'static str,
    error: Option<String>,
    /// Failure reason if Hot Coffee could not acquire an inhibit lock.
    hot_coffee_error: Option<String>,
    /// Shortcuts that could not be taken.
    refused: Vec<&'static str>,
    /// Shortcuts taken over from Windows.
    overridden: Vec<&'static str>,
    quick_accent: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Saved {
    config: Config,
    language: &'static str,
    refused: Vec<&'static str>,
    overridden: Vec<&'static str>,
    hot_coffee_error: Option<String>,
}

#[tauri::command]
pub fn get_state(app: AppHandle, state: State<'_, AppState>) -> SettingsState {
    let config = state.config();
    SettingsState {
        platform: platform(state.has_keyboard()),
        language: i18n::language(&config),
        config,
        accent_languages: LANGUAGES.iter().map(|l| l.id).collect(),
        autostart: if engine::is_packaged() {
            engine::package_startup()
        } else {
            app.autolaunch().is_enabled().unwrap_or(false)
        },
        sounds: lb_core::sounds::ids().collect(),
        custom_sound: config_store::load_sound(&state.path).is_some(),
        version: VERSION_LABEL,
        // On Linux, the missing keyboard hook is not a failure.
        error: state
            .keyboard
            .as_ref()
            .err()
            .filter(|_| cfg!(windows))
            .cloned(),
        hot_coffee_error: state.awake.last_error(),
        refused: crate::tools::refused(&app),
        overridden: crate::tools::overridden(&app),
        quick_accent: engine::quick_accent_running(),
    }
}

#[tauri::command]
pub fn save_config(app: AppHandle, config: Config) -> Result<Saved, String> {
    let config = update(&app, config)?;
    let hot_coffee_error = app.state::<AppState>().awake.last_error();
    Ok(Saved {
        language: i18n::language(&config),
        config,
        refused: crate::tools::refused(&app),
        overridden: crate::tools::overridden(&app),
        hot_coffee_error,
    })
}

/// Variants offered for a letter, for the preview.
#[tauri::command]
pub fn preview_variants(letter: char, languages: Vec<String>) -> Vec<char> {
    VariantTable::new(&languages)
        .get(letter)
        .map(<[char]>::to_vec)
        .unwrap_or_default()
}

#[derive(Clone, Serialize)]
struct Key {
    key: u32,
    pressed: bool,
    time: u32,
}

/// Starts or stops the keyboard test: keys are sent to the page.
pub fn capture_keys(app: &AppHandle, active: bool) {
    let Ok(keyboard) = &app.state::<AppState>().keyboard else {
        return;
    };
    let listener = active.then(|| {
        let app = app.clone();
        Box::new(move |report: KeyReport| {
            let key = Key {
                key: report.key,
                pressed: report.pressed,
                time: report.time,
            };
            let _ = app.emit_to(WINDOW, "key", key);
        }) as Listener
    });
    keyboard.set_capture(listener);
}

#[tauri::command]
pub fn set_key_capture(app: AppHandle, active: bool) {
    capture_keys(&app, active);
}

/// Characters printed on the keys, according to the active layout.
#[tauri::command]
pub fn key_chars(ids: Vec<u32>) -> Vec<(u32, char)> {
    engine::key_chars(&ids)
}

#[derive(Serialize)]
pub struct Layout {
    id: String,
    locale: String,
    sample: String,
}

/// Installed keyboard layouts.
#[tauri::command]
pub fn keyboard_layouts() -> Vec<Layout> {
    engine::layouts()
        .into_iter()
        .map(|(id, locale, sample)| Layout { id, locale, sample })
        .collect()
}

#[derive(Serialize)]
pub struct RunningApp {
    exe: String,
    title: String,
}

/// Open programs, to offer in the exclusion lists.
#[tauri::command]
pub async fn running_apps() -> Vec<RunningApp> {
    engine::running_apps()
        .into_iter()
        .map(|(exe, title)| RunningApp { exe, title })
        .collect()
}

#[derive(Serialize)]
pub struct WindowsSetting {
    id: &'static str,
    off: bool,
    held: bool,
}

/// Windows settings that little-box knows how to turn off.
#[tauri::command]
pub fn windows_settings() -> Vec<WindowsSetting> {
    engine::windows_settings()
        .into_iter()
        .map(|(id, off, held)| WindowsSetting { id, off, held })
        .collect()
}

#[tauri::command]
pub fn set_windows_setting(id: String, off: bool) -> Result<Vec<WindowsSetting>, String> {
    engine::set_windows_setting(&id, off)?;
    Ok(windows_settings())
}

#[tauri::command]
pub fn preview_sound(state: State<'_, AppState>, sound: String, volume: u32) {
    if let Ok(keyboard) = &state.keyboard {
        keyboard.preview_sound(&sound, volume);
    }
}

/// Saves the imported sound, already trimmed and converted by the page.
#[tauri::command]
pub fn save_custom_sound(state: State<'_, AppState>, samples: Vec<i16>) -> Result<(), String> {
    if samples.is_empty() || samples.len() > lb_core::sounds::MAX_CUSTOM_SAMPLES {
        return Err("invalid length".into());
    }
    config_store::save_sound(&state.path, &samples).map_err(|error| error.to_string())?;
    if let Ok(keyboard) = &state.keyboard {
        keyboard.set_custom_sound(samples);
    }
    Ok(())
}

#[tauri::command]
pub fn set_autostart(app: AppHandle, enabled: bool) -> Result<(), String> {
    if engine::is_packaged() {
        let decided = engine::set_package_startup(enabled)?;
        if decided != enabled {
            // Turned off in Windows: only the user can go back on it, there.
            crate::desktop::open_target("ms-settings:startupapps");
            return Err("Windows".into());
        }
        return Ok(());
    }
    let autolaunch = app.autolaunch();
    let result = if enabled {
        autolaunch.enable()
    } else {
        autolaunch.disable()
    };
    result.map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_theme_maps_all_variants() {
        assert_eq!(window_theme(Theme::Auto), None);
        assert_eq!(window_theme(Theme::Light), Some(tauri::Theme::Light));
        assert_eq!(window_theme(Theme::Dark), Some(tauri::Theme::Dark));
    }
}
