//! Application: notification icon, settings and startup of the features.
//! No window at rest, hence no WebView2 process.

mod activation;
mod capsule;
mod config_store;
mod desktop;
mod disk;
mod engine;
mod gate;
mod habits;
mod i18n;
mod index;
mod memory;
mod moving;
mod picker;
mod pins;
mod playing;
mod saver;
mod settings;
mod status;
mod tiles;
mod tools;
mod tray;
mod usage;
mod widgets;

use tauri::{Manager, RunEvent, WindowEvent};
use tauri_plugin_autostart::MacosLauncher;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EarlyCliAction {
    Help,
    Version,
}

/// CLI flags that print information and exit immediately without starting the
/// application or forwarding to an existing instance.
fn early_cli_action(arguments: &[String]) -> Option<EarlyCliAction> {
    for argument in arguments {
        match argument.as_str() {
            "-h" | "--help" => return Some(EarlyCliAction::Help),
            "-V" | "--version" => return Some(EarlyCliAction::Version),
            "--" => break,
            _ => {}
        }
    }
    None
}

fn help_text() -> String {
    format!(
        concat!(
            "little-box {}\n",
            "Lightweight keyboard toolbox\n",
            "\n",
            "Usage: little-box [OPTIONS]\n",
            "\n",
            "Options:\n",
            "  --show             Open the settings window\n",
            "  --clipboard        Open the clipboard history popup\n",
            "  --launcher         Open the quick launcher popup\n",
            "  --color            Pick a colour on the screen\n",
            "  --resume-paused    Resume applications paused by the Memory module and exit\n",
            "  -h, --help         Print help information and exit\n",
            "  -V, --version      Print version information and exit\n",
        ),
        env!("CARGO_PKG_VERSION")
    )
}

fn version_text() -> String {
    format!("little-box {}", env!("CARGO_PKG_VERSION"))
}

fn show_requested(arguments: &[String]) -> bool {
    arguments.iter().any(|argument| argument == "--show")
}

/// Window requested on the command line: this is what the shortcuts created in
/// the system run, on Wayland.
fn requested_popup(arguments: &[String]) -> Option<&'static str> {
    arguments
        .iter()
        .find_map(|argument| match argument.as_str() {
            "--clipboard" => Some(tools::CLIPBOARD),
            "--launcher" => Some(tools::LAUNCHER),
            _ => None,
        })
}

fn handle_second_instance(app: &tauri::AppHandle, args: &[String]) {
    if picker::requested(args) {
        picker::request(app);
        return;
    }
    match requested_popup(args) {
        Some(label) => tools::request(app, label),
        None => {
            moving::note_second(app, args);
            settings::open(app);
        }
    }
}

/// Configuration folder without Tauri's full runtime: for `--resume-paused`
/// (e.g. from an uninstaller hook), and before the first window.
fn resume_config_folder(identifier: &str) -> Option<std::path::PathBuf> {
    #[cfg(windows)]
    {
        std::env::var_os("APPDATA")
            .filter(|v| !v.is_empty())
            .map(|folder| std::path::PathBuf::from(folder).join(identifier))
    }
    #[cfg(target_os = "linux")]
    {
        if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) {
            return Some(std::path::PathBuf::from(xdg).join(identifier));
        }
        std::env::var_os("HOME")
            .filter(|v| !v.is_empty())
            .map(|home| {
                std::path::PathBuf::from(home)
                    .join(".config")
                    .join(identifier)
            })
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = identifier;
        None
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    // Watchdog for the paused applications (see `memory`).
    if arguments.first().is_some_and(|first| first == "--watch") {
        memory::watch(&arguments[1..]);
        return;
    }
    // Handle --help/-h and --version/-V before Tauri startup and before
    // single-instance forwarding, so they always print to stdout and exit 0.
    if let Some(action) = early_cli_action(&arguments) {
        match action {
            EarlyCliAction::Help => print!("{}", help_text()),
            EarlyCliAction::Version => println!("{}", version_text()),
        }
        return;
    }
    // Called by the uninstaller: restore the Windows settings that were changed.
    if arguments
        .iter()
        .any(|argument| argument == "--restore-windows-settings")
    {
        engine::restore_windows_settings();
        return;
    }
    let mut context = tauri::generate_context!();
    // A development build has its own settings and its own instance: testing
    // does not touch the installed application.
    if cfg!(debug_assertions) {
        context.config_mut().identifier.push_str(".dev");
    }
    // Called by the uninstaller: leave nothing paused.
    if arguments
        .iter()
        .any(|argument| argument == "--resume-paused")
    {
        if let Some(folder) = resume_config_folder(&context.config().identifier) {
            memory::recover(&memory::journal_path(&folder));
        }
        return;
    }
    // On Linux, acquire an exclusive flock + Unix domain socket before Tauri
    // starts so sessions without a D-Bus session bus still enforce a single
    // instance, and secondary launches exit before D-Bus forwarding can
    // double-fire.
    #[cfg(target_os = "linux")]
    let mut linux_instance =
        match lb_linux::SingleInstance::acquire(&context.config().identifier, &arguments) {
            Ok(lb_linux::AcquireOutcome::Primary(guard)) => Some(guard),
            Ok(lb_linux::AcquireOutcome::Secondary { .. }) => return,
            Err(error) => {
                eprintln!("single-instance lock failed: {error}");
                None
            }
        };

    #[cfg(target_os = "linux")]
    widgets::choose_backend(resume_config_folder(&context.config().identifier));

    let popup = requested_popup(&arguments);
    let show_settings = show_requested(&arguments);
    let builder = tauri::Builder::default()
        // Without this, tao subscribes to raw input when our window has focus,
        // and the keyboard hook may then stop receiving anything.
        .device_event_filter(tauri::DeviceEventFilter::Always)
        // Must remain the first one: a second launch opens the settings, or the
        // window it asks for.
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            handle_second_instance(app, &args);
        }))
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            None,
        ))
        .plugin(tauri_plugin_updater::Builder::new().build())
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
            tools::launcher_icon,
            tools::launcher_open,
            tools::launcher_web,
            tools::launcher_copy,
            tools::launcher_everything,
            tools::everything_found,
            tools::launcher_drives,
            tools::launcher_home,
            tools::launcher_apps,
            tools::media_now,
            tools::media_picture,
            tools::media_command,
            tools::media_seek,
            tools::media_volume,
            tools::media_lyrics,
            tools::media_lyrics_on,
            tools::media_open,
            tools::launcher_forget,
            tools::launcher_window,
            tools::launcher_session,
            tools::launcher_page,
            tools::launcher_module,
            tools::launcher_radio,
            tools::launcher_radios,
            tools::launcher_connected,
            tools::launcher_sound,
            tools::launcher_paste,
            tools::launcher_snippet,
            tools::launcher_address,
            tools::launcher_link,
            tools::snippet_preview,
            widgets::widgets_state,
            widgets::widgets_screens,
            widgets::widgets_restart,
            widgets::widgets_missing,
            widgets::widgets_place,
            widgets::widgets_hits,
            widgets::widgets_hold,
            widgets::widgets_save,
            widgets::widgets_open,
            widgets::widgets_weather,
            widgets::widgets_cities,
            widgets::widgets_offer,
            widgets::widgets_buy,
            widgets::computer_batteries,
            tiles::computer_load,
            tiles::computer_wifi,
            tiles::timer_state,
            tiles::timer_do,
            tiles::widgets_photo,
            usage::usage_today,
            capsule::capsule_state,
            capsule::capsule_shown,
            capsule::capsule_answer,
            capsule::capsule_app_icon,
            capsule::capsule_app_open,
            saver::saver_open,
            saver::saver_state,
            saver::saver_ready,
            saver::saver_close,
            saver::saver_picture,
            tools::snippet_trying,
            tools::clear_history,
            picker::color_pick,
            picker::color_copy,
            picker::color_state,
            picker::color_window,
            picker::color_forget,
            disk::disk_drives,
            disk::disk_pick,
            disk::disk_scan,
            disk::disk_cancel,
            disk::disk_forget,
            disk::disk_view,
            disk::disk_reveal,
            disk::disk_trash,
            memory::memory_state,
            memory::memory_app,
            memory::memory_resume_all,
            memory::memory_profile,
            memory::memory_restart_services,
            activation::activation_view,
            activation::activation_buy,
            activation::activation_send,
            activation::activation_check,
            activation::activation_forget,
            status::status_view,
            status::modules_view,
            status::news_seen,
            status::accept_terms,
            status::decline_terms,
            status::record_feature,
            status::retry_status,
            status::install_update,
            status::open_download,
            status::check_update,
            moving::store_move,
            moving::store_copy_opened,
            moving::store_move_cancel,
        ])
        .on_window_event(|window, event| {
            let app = window.app_handle();
            if window.label() == status::WINDOW {
                if let WindowEvent::CloseRequested { api, .. } = event
                    && status::is_required(app)
                {
                    api.prevent_close();
                }
                return;
            }
            if window.label() != settings::WINDOW {
                return;
            }
            match event {
                // Depending on the setting, closing the window quits everything.
                WindowEvent::CloseRequested { .. }
                    if app
                        .state::<settings::AppState>()
                        .config()
                        .general
                        .quit_on_close =>
                {
                    app.exit(0);
                }
                // Window closed: the keyboard test stops and the disk scan frees
                // its memory.
                WindowEvent::Destroyed => {
                    tools::snippet_trying(false);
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
            // Read first: a required update known from last time holds the
            // features back from the start.
            let status = status::StatusState::load(folder.join("status.json"), first_run);
            gate::init(status.blocks(), status.hidden());
            let updated = status.reopens();
            app.manage(status);
            app.manage(activation::ActivationState::load(
                folder.join("activation.json"),
            ));
            let state = settings::AppState::load(path);
            let open_window = state.config().general.open_window_on_start;
            app.manage(state);
            app.manage(disk::DiskState::default());
            app.manage(memory::MemoryState::load(memory::journal_path(&folder)));
            tray::build(app.handle())?;
            tools::start(app.handle());
            widgets::start(app.handle());
            #[cfg(target_os = "linux")]
            if let Some(guard) = linux_instance.take() {
                let handle = app.handle().clone();
                guard.start_listener(move |args| handle_second_instance(&handle, &args));
                app.manage(guard);
            }
            if first_run {
                app.state::<settings::AppState>().offer_tour();
                settings::persist(app.handle());
            }
            if let Some(label) = popup {
                tools::request(app.handle(), label);
            }
            // On first launch, the window is shown to reveal where the app is.
            if gate::suspended() {
                status::open(app.handle());
            } else if first_run || updated || ((open_window || show_settings) && popup.is_none()) {
                settings::open(app.handle());
            }
            status::start(app.handle());
            Ok(())
        });
    // Choosing a folder to scan.
    #[cfg(target_os = "linux")]
    let builder = builder.plugin(tauri_plugin_dialog::init());
    let app = builder
        .build(context)
        .expect("failed to start the little-box app");

    app.run(|app, event| {
        match event {
            // Closing the last window must not quit; "Quit" provides an exit
            // code.
            RunEvent::ExitRequested {
                code: None, api, ..
            } => api.prevent_exit(),
            // Nothing stays paused once little-box is gone.
            RunEvent::Exit => {
                #[cfg(target_os = "linux")]
                if let Some(guard) = app.try_state::<lb_linux::SingleInstance>() {
                    guard.shutdown();
                }
                if let Some(state) = app.try_state::<memory::MemoryState>() {
                    state.release_all();
                }
                capsule::release();
            }
            _ => {}
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requested_popup_parses_cli_flags() {
        assert_eq!(requested_popup(&[]), None);
        assert_eq!(requested_popup(&["--unknown".into()]), None);
        assert_eq!(
            requested_popup(&["--clipboard".into()]),
            Some(tools::CLIPBOARD)
        );
        assert_eq!(
            requested_popup(&["--other".into(), "--launcher".into()]),
            Some(tools::LAUNCHER)
        );
        assert_eq!(
            requested_popup(&["--launcher".into(), "--clipboard".into()]),
            Some(tools::LAUNCHER)
        );
    }

    #[test]
    fn early_cli_action_parses_help_and_version_flags() {
        assert_eq!(early_cli_action(&[]), None);
        assert_eq!(early_cli_action(&["--show".into()]), None);
        assert_eq!(
            early_cli_action(&["--help".into()]),
            Some(EarlyCliAction::Help)
        );
        assert_eq!(early_cli_action(&["-h".into()]), Some(EarlyCliAction::Help));
        assert_eq!(
            early_cli_action(&["--version".into()]),
            Some(EarlyCliAction::Version)
        );
        assert_eq!(
            early_cli_action(&["-V".into()]),
            Some(EarlyCliAction::Version)
        );
        assert_eq!(
            early_cli_action(&["--show".into(), "--help".into()]),
            Some(EarlyCliAction::Help)
        );
        assert_eq!(early_cli_action(&["--".into(), "--help".into()]), None);

        let help = help_text();
        for flag in [
            "--show",
            "--clipboard",
            "--launcher",
            "--color",
            "--resume-paused",
            "-h, --help",
            "-V, --version",
        ] {
            assert!(help.contains(flag), "help text missing {flag}");
        }
        assert_eq!(
            version_text(),
            format!("little-box {}", env!("CARGO_PKG_VERSION"))
        );
        assert!(show_requested(&["--show".into()]));
        assert!(!show_requested(&["--launcher".into()]));
    }
}
