//! Clipboard, shortcuts, files, processes and services, specific to the
//! platform.

#[cfg(windows)]
mod platform {
    use std::collections::HashSet;
    use std::ffi::OsStr;
    use std::io;
    use std::process::Command;

    use lb_core::memory::{self, App, Mark, ServiceGroup};

    pub use lb_win::{
        BrightnessWatch, Content, Desktop, DesktopEvent, DesktopSettings, FoundFile, NoticeWatch,
        Picture, PinnedEvent, Shortcut, SoundWatch, active_program, animations_enabled, app_called,
        batteries, battery_saver, busy_pids, buttons_down, buy, clipboard_text, close_windows,
        computer_battery, computer_sound, connected, control_services, cursor_area, desktop_icons,
        desktop_icons_mark, dismiss_shell_panel, drives, everything_runs, everything_search,
        fahrenheit, file_description, focus_window, hide_level_panel, hour24, idle,
        is_app_in_front, is_fullscreen, is_maximized_at, let_clicks_through, local_time, lower,
        media_command, media_cover, media_seek, media_volume, memory_status, now_playing,
        open_target, open_windows, own_mark, owns, package_version, paste_into, pick_color,
        pick_folder, pin_to_desktop, places, price, priority, processor_time, radios, recycle,
        restore_priority, resume, reveal, running_services, session_command, set_radio,
        shortcut_target, store_apps, suspend, user_folders, wait_for_exit, wallpaper, week_start,
        wifi,
    };

    /// Services that the memory profile can stop.
    pub const SERVICES: &[ServiceGroup] = memory::WINDOWS_SERVICES;

    /// Applications to offer, and all live processes.
    pub fn listing() -> (Vec<App>, HashSet<Mark>) {
        let processes = lb_win::processes();
        let apps = memory::apps(&processes, &lb_win::system_folders(), std::process::id());
        let alive = processes
            .iter()
            .map(|p| Mark {
                pid: p.pid,
                started: p.started,
            })
            .collect();
        (apps, alive)
    }

    /// Icon (PNG) of an application entry of the launcher.
    pub fn application_icon(path: &str) -> Option<Vec<u8>> {
        lb_win::icon_png(path)
    }

    /// Command that starts another little-box, with these arguments.
    pub fn own_command<S: AsRef<OsStr>>(arguments: &[S]) -> io::Result<Command> {
        let mut command = Command::new(std::env::current_exe()?);
        command.args(arguments);
        Ok(command)
    }

    pub fn active_window() -> isize {
        0
    }
}

#[cfg(target_os = "linux")]
mod platform {
    use lb_core::memory::{self, ServiceGroup};

    pub use lb_linux::{
        Content, Desktop, DesktopEvent, DesktopSettings, Picture, Shortcut, SoundWatch,
        active_program, batteries, battery_saver, busy_pids, buttons_down, close_windows,
        computer_battery, computer_sound, connected, control_services, cursor_area, desktop_icons,
        desktop_icons_mark, drives, fahrenheit, file_description, hour24, idle, is_fullscreen,
        is_maximized_at, knows_foreground, listing, lower, media_command, media_cover, media_raise,
        media_seek, media_volume, memory_status, now_playing, open_target, own_command, own_mark,
        paste_into, pick_color, priority, processor_time, radios, restore_priority, resume, reveal,
        running_services, set_radio, suspend, wait_for_exit, wallpaper, week_start, wifi,
    };
    pub use lb_linux::{
        activate_window, active_window, application_icon, applications, clipboard_text,
        configure_wayland_popup, focus_window, is_wayland, local_time, open_windows, own_program,
        places_popups, portal_shortcuts_available, resize_wayland_popup, session_command,
        user_folders,
    };

    pub const SERVICES: &[ServiceGroup] = memory::LINUX_SERVICES;

    /// Not asked for: the widgets are always still on Linux.
    pub fn is_app_in_front() -> bool {
        false
    }

    pub fn owns(_offer: &'static str) -> Result<bool, String> {
        Ok(false)
    }

    pub fn package_version(_family: &str) -> Option<String> {
        None
    }

    pub fn price(_offer: &'static str) -> Result<Option<String>, String> {
        Ok(None)
    }

    pub fn buy(_offer: &'static str, _window: isize) -> Result<bool, String> {
        Ok(false)
    }

    pub fn recycle(path: &std::path::Path, _owner: isize) -> Result<(), String> {
        lb_linux::recycle(path)
    }
}

pub use platform::*;
