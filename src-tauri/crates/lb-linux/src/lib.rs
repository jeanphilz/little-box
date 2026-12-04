//! Intégration Linux de little-box : presse-papiers, raccourcis, fichiers,
//! applications, processus et services. Même interface que `lb-win`.
//!
//! Tout ce qui touche aux fenêtres passe par X11, y compris sous Wayland, où
//! XWayland en donne une partie. Les fonctions clavier ne sont pas portées.
#![cfg(target_os = "linux")]

mod apps;
mod desktop;
mod files;
mod memory;
mod session;
mod x11;

pub use apps::{Application, applications, user_folders};
pub use desktop::{
    Content, Desktop, DesktopEvent, DesktopListener, DesktopSettings, Picture, Shortcut,
    activate_window, cursor_area, key_chars, open_target, paste_into, reveal,
};
pub use files::{Drive, drives, recycle};
pub use memory::{
    busy_pids, close_windows, control_services, file_description, listing, memory_status, own_mark,
    resume, running_apps, running_services, suspend, wait_for_exit,
};
pub use session::{is_wayland, own_command, own_program};
