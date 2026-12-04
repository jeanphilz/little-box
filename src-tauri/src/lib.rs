//! Application : icône de notification, réglages et démarrage des fonctions.
//! Aucune fenêtre au repos, donc aucun processus WebView2.

mod config_store;
mod desktop;
mod disk;
mod engine;
mod i18n;
mod index;
mod memory;
mod pins;
mod settings;
mod tools;
mod tray;

use tauri::{Manager, RunEvent, WindowEvent};
use tauri_plugin_autostart::MacosLauncher;

/// Fenêtre demandée sur la ligne de commande : c'est ce que lancent les
/// raccourcis créés dans le système, sous Wayland.
fn requested_popup(arguments: &[String]) -> Option<&'static str> {
    arguments
        .iter()
        .find_map(|argument| match argument.as_str() {
            "--clipboard" => Some(tools::CLIPBOARD),
            "--launcher" => Some(tools::LAUNCHER),
            _ => None,
        })
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Appelé par le désinstallateur : remettre les réglages Windows modifiés.
    if std::env::args().any(|argument| argument == "--restore-windows-settings") {
        engine::restore_windows_settings();
        return;
    }
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    // Surveillance des applications en pause (voir `memory`).
    if arguments.first().is_some_and(|first| first == "--watch") {
        memory::watch(&arguments[1..]);
        return;
    }
    let mut context = tauri::generate_context!();
    // Un build de développement a ses propres réglages et sa propre instance :
    // les essais ne touchent pas à l'application installée.
    if cfg!(debug_assertions) {
        context.config_mut().identifier.push_str(".dev");
    }
    // Appelé par le désinstallateur : ne rien laisser en pause.
    if arguments
        .iter()
        .any(|argument| argument == "--resume-paused")
    {
        if let Some(folder) = std::env::var_os("APPDATA") {
            let folder = std::path::PathBuf::from(folder).join(&context.config().identifier);
            memory::recover(&memory::journal_path(&folder));
        }
        return;
    }
    let popup = requested_popup(&arguments);
    let builder = tauri::Builder::default()
        // Sans cela, tao s'abonne à l'entrée brute quand notre fenêtre a le
        // focus, et le hook clavier peut alors ne plus rien recevoir.
        .device_event_filter(tauri::DeviceEventFilter::Always)
        // Doit rester le premier : un second lancement ouvre les réglages, ou
        // la fenêtre qu'il demande.
        .plugin(tauri_plugin_single_instance::init(
            |app, args, _cwd| match requested_popup(&args) {
                Some(label) => tools::request(app, label),
                None => settings::open(app),
            },
        ))
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            None,
        ))
        .invoke_handler(tauri::generate_handler![
            settings::get_state,
            settings::save_config,
            settings::set_autostart,
            settings::preview_variants,
            settings::set_key_capture,
            settings::key_chars,
            settings::keyboard_layouts,
            settings::running_apps,
            settings::windows_settings,
            settings::set_windows_setting,
            settings::preview_sound,
            settings::save_custom_sound,
            tools::popup_state,
            tools::popup_ready,
            tools::popup_close,
            tools::launcher_resize,
            tools::clip_list,
            tools::clip_image,
            tools::clip_paste,
            tools::clip_pin,
            tools::clip_remove,
            tools::clip_clear,
            tools::launcher_search,
            tools::launcher_open,
            tools::launcher_web,
            tools::launcher_copy,
            tools::clear_history,
            disk::disk_drives,
            disk::disk_pick,
            disk::disk_scan,
            disk::disk_cancel,
            disk::disk_view,
            disk::disk_reveal,
            disk::disk_trash,
            memory::memory_state,
            memory::memory_app,
            memory::memory_resume_all,
            memory::memory_profile,
            memory::memory_restart_services,
        ])
        .on_window_event(|window, event| {
            if window.label() != settings::WINDOW {
                return;
            }
            let app = window.app_handle();
            match event {
                // Selon le réglage, fermer la fenêtre quitte tout.
                WindowEvent::CloseRequested { .. }
                    if app
                        .state::<settings::AppState>()
                        .config()
                        .general
                        .quit_on_close =>
                {
                    app.exit(0);
                }
                // Fenêtre fermée : le test du clavier s'arrête et l'analyse du
                // disque libère sa mémoire.
                WindowEvent::Destroyed => {
                    settings::capture_keys(app, false);
                    disk::release(app);
                }
                _ => {}
            }
        })
        .setup(move |app| {
            let folder = app.path().app_config_dir()?;
            let path = folder.join("config.json");
            let first_run = !path.exists();
            let state = settings::AppState::load(path);
            let open_window = state.config().general.open_window_on_start;
            app.manage(state);
            app.manage(disk::DiskState::default());
            app.manage(memory::MemoryState::load(memory::journal_path(&folder)));
            tray::build(app.handle())?;
            tools::start(app.handle());
            if first_run {
                settings::persist(app.handle());
            }
            if let Some(label) = popup {
                tools::request(app.handle(), label);
            }
            // Au premier lancement, la fenêtre s'affiche pour montrer où est l'application.
            if first_run || (open_window && popup.is_none()) {
                settings::open(app.handle());
            }
            Ok(())
        });
    // Choix d'un dossier à analyser.
    #[cfg(target_os = "linux")]
    let builder = builder.plugin(tauri_plugin_dialog::init());
    let app = builder
        .build(context)
        .expect("impossible de démarrer little-box");

    app.run(|app, event| {
        match event {
            // Fermer la dernière fenêtre ne doit pas quitter ; « Quitter »
            // fournit un code.
            RunEvent::ExitRequested {
                code: None, api, ..
            } => api.prevent_exit(),
            // Rien ne reste en pause quand little-box n'est plus là.
            RunEvent::Exit => {
                if let Some(state) = app.try_state::<memory::MemoryState>() {
                    state.release_all();
                }
            }
            _ => {}
        }
    });
}
