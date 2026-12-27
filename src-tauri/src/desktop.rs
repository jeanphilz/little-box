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
        Content, Desktop, DesktopEvent, DesktopSettings, FoundFile, Picture, Shortcut,
        animations_enabled, batteries, busy_pids, buy, clipboard_text, close_windows,
        computer_sound, control_services, cursor_area, dismiss_shell_panel, drives,
        everything_runs, everything_search, fahrenheit, file_description, focus_window, local_time,
        lower, media_command, media_cover, media_seek, media_volume, memory_status, now_playing,
        open_target, open_windows, own_mark, owns, paste_into, pick_folder, pin_to_desktop, places,
        price, priority, radios, recycle, restore_priority, resume, reveal, running_services,
        session_command, set_radio, store_apps, suspend, user_folders, wait_for_exit, week_start,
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
        Content, Desktop, DesktopEvent, DesktopSettings, Picture, Shortcut, busy_pids,
        close_windows, computer_sound, control_services, cursor_area, drives, file_description,
        knows_foreground, listing, lower, media_command, media_cover, media_raise, media_seek,
        media_volume, memory_status, now_playing, open_target, own_command, own_mark, paste_into,
        priority, radios, restore_priority, resume, reveal, running_services, set_radio, suspend,
        wait_for_exit,
    };
    pub use lb_linux::{
        activate_window, active_window, application_icon, applications, clipboard_text,
        configure_wayland_popup, focus_window, is_wayland, local_time, open_windows, own_program,
        portal_shortcuts_available, resize_wayland_popup, session_command, user_folders,
    };

    pub const SERVICES: &[ServiceGroup] = memory::LINUX_SERVICES;

    /// The widgets are only on Windows for now.
    pub fn batteries() -> Vec<lb_core::widgets::Battery> {
        Vec::new()
    }

    pub fn week_start() -> u32 {
        1
    }

    pub fn fahrenheit() -> bool {
        false
    }

    pub fn pin_to_desktop(_window: isize, _moved: Box<dyn Fn() + Send + Sync>) -> bool {
        false
    }

    pub fn store_apps() -> Vec<(String, String)> {
        Vec::new()
    }

    pub fn owns(_offer: &'static str) -> Result<bool, String> {
        Ok(false)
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
