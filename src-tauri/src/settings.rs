//! État partagé, commandes et fenêtre des réglages.

use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};

use lb_core::accents::{LANGUAGES, VariantTable};
use lb_core::config::{Config, Theme};
use lb_core::shortcut::Combo;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_autostart::ManagerExt;

use crate::engine::{self, KeyReport, Keyboard, Listener};
use crate::{config_store, i18n, tray};

pub const WINDOW: &str = "settings";
/// Version affichée : numéro sémantique suivi de la date (jjmmaa).
const VERSION_LABEL: &str = "0.1.0.031226";

/// `None` : suivre le système.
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
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl AppState {
    pub fn load(path: PathBuf) -> Self {
        let config = config_store::load(&path);
        let keyboard = Keyboard::start(config.clone());
        if let (Ok(keyboard), Some(samples)) = (&keyboard, config_store::load_sound(&path)) {
            keyboard.set_custom_sound(samples);
        }
        Self {
            path,
            config: Mutex::new(config),
            keyboard,
        }
    }

    pub fn config(&self) -> Config {
        lock(&self.config).clone()
    }

    /// Confie des raccourcis au hook clavier. Faux s'il n'a pas démarré.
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

/// Applique puis enregistre de nouveaux réglages.
pub fn update(app: &AppHandle, config: Config) -> Result<Config, String> {
    let state = app.state::<AppState>();
    let config = config.sanitized();
    *lock(&state.config) = config.clone();
    if let Ok(keyboard) = &state.keyboard {
        keyboard.set_config(config.clone());
    }
    tray::refresh(app, &config);
    crate::tools::configure(app, &config);
    app.set_theme(window_theme(config.general.theme));
    if let Some(window) = app.get_webview_window(WINDOW) {
        let _ = window.set_title(i18n::strings(&config).title);
    }
    config_store::save(&state.path, &config).map_err(|error| error.to_string())?;
    Ok(config)
}

pub fn persist(app: &AppHandle) {
    let config = app.state::<AppState>().config();
    if let Err(error) = update(app, config) {
        eprintln!("{error}");
    }
}

/// Modification venue du menu : prévient aussi la fenêtre si elle est ouverte.
pub fn change(app: &AppHandle, change: impl FnOnce(&mut Config)) {
    let mut config = app.state::<AppState>().config();
    change(&mut config);
    if let Err(error) = update(app, config) {
        eprintln!("{error}");
    }
    let _ = app.emit("config-changed", ());
}

/// Ouvre la fenêtre, ou la ramène au premier plan.
pub fn open(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(WINDOW) {
        let _ = window.unminimize();
        let _ = window.set_focus();
        return;
    }
    // Créer la fenêtre depuis un gestionnaire d'événement peut bloquer Windows.
    let app = app.clone();
    std::thread::spawn(move || {
        let config = app.state::<AppState>().config();
        let built = WebviewWindowBuilder::new(&app, WINDOW, WebviewUrl::App("index.html".into()))
            .title(i18n::strings(&config).title)
            .theme(window_theme(config.general.theme))
            .inner_size(1060.0, 720.0)
            .min_inner_size(380.0, 420.0)
            .center()
            .build();
        if let Err(error) = built {
            eprintln!("Fenêtre des réglages : {error}");
        }
    });
}

/// Ce qui change d'un système à l'autre, pour la page.
#[derive(Serialize)]
pub struct Platform {
    os: &'static str,
    wayland: bool,
    /// Commande à donner à un raccourci créé dans le système.
    command: String,
}

#[cfg(windows)]
fn platform() -> Platform {
    Platform {
        os: "windows",
        wayland: false,
        command: String::new(),
    }
}

#[cfg(target_os = "linux")]
fn platform() -> Platform {
    let command = crate::desktop::own_program()
        .map(|path| path.to_string_lossy().into_owned())
        .unwrap_or_else(|_| "little-box".into());
    Platform {
        os: "linux",
        wayland: crate::desktop::is_wayland(),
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
    /// Langue de l'interface, une fois « auto » résolu.
    language: &'static str,
    accent_languages: Vec<&'static str>,
    autostart: bool,
    sounds: Vec<&'static str>,
    custom_sound: bool,
    version: &'static str,
    error: Option<String>,
    /// Raccourcis impossibles à prendre.
    refused: Vec<&'static str>,
    /// Raccourcis pris à Windows.
    overridden: Vec<&'static str>,
    quick_accent: bool,
}

#[derive(Serialize)]
pub struct Saved {
    config: Config,
    language: &'static str,
    refused: Vec<&'static str>,
    overridden: Vec<&'static str>,
}

#[tauri::command]
pub fn get_state(app: AppHandle, state: State<'_, AppState>) -> SettingsState {
    let config = state.config();
    SettingsState {
        platform: platform(),
        language: i18n::language(&config),
        config,
        accent_languages: LANGUAGES.iter().map(|l| l.id).collect(),
        autostart: app.autolaunch().is_enabled().unwrap_or(false),
        sounds: lb_core::sounds::ids().collect(),
        custom_sound: config_store::load_sound(&state.path).is_some(),
        version: VERSION_LABEL,
        // Sous Linux, l'absence du hook clavier n'est pas une panne.
        error: state
            .keyboard
            .as_ref()
            .err()
            .filter(|_| cfg!(windows))
            .cloned(),
        refused: crate::tools::refused(&app),
        overridden: crate::tools::overridden(&app),
        quick_accent: engine::quick_accent_running(),
    }
}

#[tauri::command]
pub fn save_config(app: AppHandle, config: Config) -> Result<Saved, String> {
    let config = update(&app, config)?;
    Ok(Saved {
        language: i18n::language(&config),
        config,
        refused: crate::tools::refused(&app),
        overridden: crate::tools::overridden(&app),
    })
}

/// Variantes proposées pour une lettre, pour l'aperçu.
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

/// Active ou arrête le test du clavier : les touches sont envoyées à la page.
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

/// Caractères gravés sur les touches, selon la disposition active.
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

/// Dispositions de clavier installées.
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

/// Programmes ouverts, à proposer dans les listes d'exclusion.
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

/// Réglages de Windows que little-box sait couper.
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

/// Enregistre le son importé, déjà découpé et converti par la page.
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
    let autolaunch = app.autolaunch();
    let result = if enabled {
        autolaunch.enable()
    } else {
        autolaunch.disable()
    };
    result.map_err(|error| error.to_string())
}
