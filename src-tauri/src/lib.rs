//! Application : icône de notification, réglages et démarrage des fonctions.
//! Aucune fenêtre au repos, donc aucun processus WebView2.

mod config_store;
mod desktop;
mod disk;
mod engine;
mod i18n;
mod index;
mod pins;
mod settings;
mod tools;
mod tray;

use tauri::{Manager, RunEvent, WindowEvent};
use tauri_plugin_autostart::MacosLauncher;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Appelé par le désinstallateur : remettre les réglages Windows modifiés.
    if std::env::args().any(|argument| argument == "--restore-windows-settings") {
        engine::restore_windows_settings();
        return;
    }
    let mut context = tauri::generate_context!();
    // Un build de développement a ses propres réglages et sa propre instance :
    // les essais ne touchent pas à l'application installée.
    if cfg!(debug_assertions) {
        context.config_mut().identifier.push_str(".dev");
    }
    let app = tauri::Builder::default()
        // Sans cela, tao s'abonne à l'entrée brute quand notre fenêtre a le
        // focus, et le hook clavier peut alors ne plus rien recevoir.
        .device_event_filter(tauri::DeviceEventFilter::Always)
        // Doit rester le premier : un second lancement ouvre les réglages.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            settings::open(app);
        }))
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
        .setup(|app| {
            let path = app.path().app_config_dir()?.join("config.json");
            let first_run = !path.exists();
            let state = settings::AppState::load(path);
            let open_window = state.config().general.open_window_on_start;
            app.manage(state);
            app.manage(disk::DiskState::default());
            tray::build(app.handle())?;
            tools::start(app.handle());
            if first_run {
                settings::persist(app.handle());
            }
            // Au premier lancement, la fenêtre s'affiche pour montrer où est l'application.
            if first_run || open_window {
                settings::open(app.handle());
            }
            Ok(())
        })
        .build(context)
        .expect("impossible de démarrer little-box");

    app.run(|_app, event| {
        // Fermer la dernière fenêtre ne doit pas quitter ; « Quitter » fournit un code.
        if let RunEvent::ExitRequested {
            code: None, api, ..
        } = event
        {
            api.prevent_exit();
        }
    });
}
