//! Presse-papiers et lanceur : historique, raccourcis, fenêtres et commandes.

use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};

use lb_core::clipboard::{History, Item};
use lb_core::config::Config;
use serde::Serialize;
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, State, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder, WindowEvent,
};

use crate::desktop::{self, Desktop, DesktopEvent, DesktopSettings, Shortcut};
use crate::index::{Entry, Index};
use crate::settings::AppState;

pub const CLIPBOARD: &str = "clipboard";
pub const LAUNCHER: &str = "launcher";

#[derive(Default)]
pub struct Tools {
    pins: PathBuf,
    desktop: Option<Desktop>,
    history: Mutex<History>,
    /// Fenêtre active au moment du raccourci, pour y coller.
    target: Mutex<isize>,
    index: Index,
    /// Raccourcis refusés par Windows.
    refused: Mutex<Vec<&'static str>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Seuls les éléments épinglés survivent à un redémarrage.
fn save_pins(tools: &Tools) {
    let pinned = lock(&tools.history).pinned();
    let result = serde_json::to_vec(&pinned)
        .map_err(std::io::Error::from)
        .and_then(|bytes| std::fs::write(&tools.pins, bytes));
    if let Err(error) = result {
        eprintln!("Éléments épinglés : {error}");
    }
}

pub fn start(app: &AppHandle) {
    let pins = app
        .path()
        .app_config_dir()
        .map(|dir| dir.join("pinned-clips.json"))
        .unwrap_or_default();
    let restored: Vec<Item> = std::fs::read(&pins)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    let handle = app.clone();
    let desktop = Desktop::start(Box::new(move |event| on_event(&handle, event)))
        .inspect_err(|error| eprintln!("Raccourcis : {error}"))
        .ok();
    app.manage(Tools {
        pins,
        desktop,
        history: Mutex::new(History::restore(restored)),
        ..Default::default()
    });
    configure(app, &app.state::<AppState>().config());
}

/// Applique les réglages. Aucun verrou n'est tenu pendant l'appel au bureau.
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
    };
    let refused = desktop
        .configure(&settings)
        .into_iter()
        .map(|shortcut| match shortcut {
            Shortcut::Clipboard => CLIPBOARD,
            Shortcut::Launcher => LAUNCHER,
        })
        .collect();
    *lock(&tools.refused) = refused;
}

pub fn refused(app: &AppHandle) -> Vec<&'static str> {
    app.try_state::<Tools>()
        .map(|tools| lock(&tools.refused).clone())
        .unwrap_or_default()
}

fn on_event(app: &AppHandle, event: DesktopEvent) {
    let Some(tools) = app.try_state::<Tools>() else {
        return;
    };
    match event {
        DesktopEvent::Copied { text, files } => {
            let max = app.state::<AppState>().config().clipboard.max_items;
            lock(&tools.history).push(text, files, max as usize);
            let _ = app.emit_to(CLIPBOARD, "history-changed", ());
        }
        DesktopEvent::Shortcut { shortcut, window } => {
            let label = match shortcut {
                Shortcut::Clipboard => CLIPBOARD,
                Shortcut::Launcher => LAUNCHER,
            };
            toggle(app, label, window);
        }
    }
}

/// Ouvre la fenêtre demandée, ou la ferme si elle est déjà là.
pub fn toggle(app: &AppHandle, label: &'static str, target: isize) {
    let app = app.clone();
    // Créer une fenêtre depuis un gestionnaire d'événement peut bloquer Windows.
    std::thread::spawn(move || {
        if let Some(window) = app.get_webview_window(label) {
            let _ = window.destroy();
            return;
        }
        if let Some(tools) = app.try_state::<Tools>() {
            *lock(&tools.target) = target;
            if label == LAUNCHER {
                refresh_index(&app, &tools);
            }
        }
        if let Err(error) = open(&app, label) {
            eprintln!("Fenêtre {label} : {error}");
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

fn open(app: &AppHandle, label: &'static str) -> tauri::Result<()> {
    let url = WebviewUrl::App(format!("popup.html?view={label}").into());
    let window = WebviewWindowBuilder::new(app, label, url)
        .title("little-box")
        .decorations(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .shadow(true)
        // Affichée par la page une fois prête : pas d'éclair blanc.
        .visible(false)
        .build()?;
    place(&window, label)?;
    let handle = window.clone();
    window.on_window_event(move |event| {
        if matches!(event, WindowEvent::Focused(false)) && handle.is_visible().unwrap_or(false) {
            let _ = handle.destroy();
        }
    });
    Ok(())
}

/// Presse-papiers près du pointeur ; lanceur au tiers supérieur de l'écran.
fn place(window: &WebviewWindow, label: &str) -> tauri::Result<()> {
    let (x, y, left, top, right, bottom) = desktop::cursor_area();
    // Déplacer d'abord sur le bon écran pour connaître son échelle.
    window.set_position(PhysicalPosition::new(left, top))?;
    let scale = window.scale_factor()?;
    let (width, height) = if label == CLIPBOARD {
        (380.0, 480.0)
    } else {
        (640.0, 440.0)
    };
    let width = ((width * scale) as i32).min(right - left);
    let height = ((height * scale) as i32).min(bottom - top);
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
    window.set_size(PhysicalSize::new(width as u32, height as u32))?;
    window.set_position(PhysicalPosition::new(x, y))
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

#[tauri::command]
pub fn popup_ready(window: WebviewWindow) {
    let _ = window.show();
    let _ = window.set_focus();
}

#[tauri::command]
pub fn popup_close(window: WebviewWindow) {
    let _ = window.destroy();
}

#[tauri::command]
pub fn clip_list(tools: State<'_, Tools>) -> Vec<Item> {
    lock(&tools.history).items().to_vec()
}

/// Place l'élément dans le presse-papiers puis le colle dans la fenêtre d'avant.
#[tauri::command]
pub async fn clip_paste(app: AppHandle, id: u64) -> Result<(), String> {
    let tools = app.state::<Tools>();
    let item = lock(&tools.history).get(id).cloned().ok_or("missing")?;
    let target = *lock(&tools.target);
    let desktop = tools.desktop.as_ref().ok_or("unavailable")?;
    if !desktop.copy(&item.text, &item.files) {
        return Err("clipboard busy".into());
    }
    // La fenêtre doit encore avoir le focus pour le rendre à la précédente.
    desktop::paste_into(target);
    close(&app, CLIPBOARD);
    Ok(())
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
    // Encodage strict : la saisie ne peut pas changer l'adresse.
    let encoded: String = query
        .bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' => {
                (byte as char).to_string()
            }
            other => format!("%{other:02X}"),
        })
        .collect();
    let done = desktop::open_target(&format!("https://www.google.com/search?q={encoded}"));
    close(&app, LAUNCHER);
    done
}

/// Copie un résultat de calcul.
#[tauri::command]
pub fn launcher_copy(app: AppHandle, text: String) {
    if let Some(desktop) = &app.state::<Tools>().desktop {
        desktop.copy(&text, &[]);
    }
    close(&app, LAUNCHER);
}

#[tauri::command]
pub fn clear_history(app: AppHandle) {
    clip_clear(app.state::<Tools>());
}
