//! Keyboard features on Windows: accents, remapping, sounds and keyboard test.
//!
//! Three threads: the hook thread (keyboard, mouse, timer, injection), whose
//! callback must stay minimal, the accent popup thread (position and drawing)
//! and the sound thread.
#![cfg(windows)]

mod audio;
mod caret;
mod desktop;
mod files;
mod foreground;
mod hook;
mod inject;
mod layout;
mod memory;
mod popup;
mod process;
mod winsettings;

pub use desktop::{
    Content, Desktop, DesktopEvent, DesktopListener, DesktopSettings, Picture, Shortcut,
    cursor_area, open_target, paste_into, reveal,
};
pub use files::{Drive, drives, pick_folder, recycle};
pub use foreground::{RunningApp, running_apps};
pub use hook::{Engine, KeyReport, Listener, Options};
pub use layout::{Layout, key_chars, layouts};
pub use memory::{
    busy_pids, close_windows, control_services, file_description, lower, memory_status, own_mark,
    priority, processes, restore_priority, resume, running_services, suspend, system_folders,
    wait_for_exit,
};
pub use process::is_running;
pub use winsettings::{SettingState, WindowsSetting};
