//! Linux integration for little-box: clipboard, shortcuts, files, applications,
//! processes and services. Same interface as `lb-win`.
//!
//! Everything that deals with windows goes through X11, including on Wayland,
//! where XWayland provides part of it. Keyboard features are not ported.
#![cfg(target_os = "linux")]

mod apps;
mod awake;
mod desktop;
mod files;
mod memory;
mod portal_shortcuts;
mod session;
mod x11;

pub use apps::{Application, applications, user_folders};
pub use awake::Awake;
pub use desktop::{
    Content, Desktop, DesktopEvent, DesktopListener, DesktopSettings, Picture, Shortcut,
    activate_window, cursor_area, key_chars, open_target, paste_into, reveal,
};
pub use files::{Drive, drives, recycle};
pub use memory::{
    busy_pids, close_windows, control_services, file_description, listing, memory_status, own_mark,
    resume, running_apps, running_services, suspend, wait_for_exit,
};
pub use portal_shortcuts::available as portal_shortcuts_available;
pub use session::{is_wayland, own_command, own_program};
