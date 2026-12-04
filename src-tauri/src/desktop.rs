//! Presse-papiers, raccourcis, fichiers, processus et services, propres à la
//! plateforme.

#[cfg(windows)]
mod platform {
    use std::collections::HashSet;
    use std::ffi::OsStr;
    use std::io;
    use std::process::Command;

    use lb_core::memory::{self, App, Mark, ServiceGroup};

    pub use lb_win::{
        Content, Desktop, DesktopEvent, DesktopSettings, Picture, Shortcut, busy_pids,
        close_windows, control_services, cursor_area, drives, file_description, lower,
        memory_status, open_target, own_mark, paste_into, pick_folder, priority, recycle,
        restore_priority, resume, reveal, running_services, suspend, wait_for_exit,
    };

    /// Services que le profil mémoire peut arrêter.
    pub const SERVICES: &[ServiceGroup] = memory::WINDOWS_SERVICES;

    /// Applications à proposer, et tous les processus vivants.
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

    /// Commande qui lance un autre little-box, avec ces arguments.
    pub fn own_command<S: AsRef<OsStr>>(arguments: &[S]) -> io::Result<Command> {
        let mut command = Command::new(std::env::current_exe()?);
        command.args(arguments);
        Ok(command)
    }
}

#[cfg(target_os = "linux")]
mod platform {
    use lb_core::memory::{self, ServiceGroup};

    pub use lb_linux::{
        Content, Desktop, DesktopEvent, DesktopSettings, Picture, Shortcut, busy_pids,
        close_windows, control_services, cursor_area, drives, file_description, listing,
        memory_status, open_target, own_command, own_mark, paste_into, resume, reveal,
        running_services, suspend, wait_for_exit,
    };
    pub use lb_linux::{activate_window, applications, is_wayland, own_program, user_folders};

    pub const SERVICES: &[ServiceGroup] = memory::LINUX_SERVICES;

    pub fn recycle(path: &std::path::Path, _owner: isize) -> Result<(), String> {
        lb_linux::recycle(path)
    }

    // Pas de mode efficacité : une priorité baissée ne se remonte pas sans
    // droits particuliers.
    pub fn priority(_mark: memory::Mark) -> Option<u32> {
        None
    }
    pub fn lower(_mark: memory::Mark) -> bool {
        false
    }
    pub fn restore_priority(_mark: memory::Mark, _priority: u32) -> bool {
        false
    }
}

pub use platform::*;
