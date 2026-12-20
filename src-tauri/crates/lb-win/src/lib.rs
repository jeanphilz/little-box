//! Keyboard features on Windows: accents, remapping, sounds and keyboard test.
//!
//! The hook thread (keyboard, mouse, timer, injection) has a callback that must
//! stay minimal; the accent popup, the key display (only while it is enabled)
//! and the sounds each have their own thread.
#![cfg(windows)]

mod audio;
mod awake;
mod caret;
mod desktop;
mod files;
mod foreground;
mod hook;
mod icons;
mod inject;
mod layout;
mod memory;
mod overlay;
mod popup;
mod process;
mod winsettings;

pub use awake::Awake;
pub use desktop::{
    Content, Desktop, DesktopEvent, DesktopListener, DesktopSettings, Picture, Shortcut,
    cursor_area, open_target, paste_into, reveal,
};
pub use files::{Drive, drives, pick_folder, recycle};
pub use foreground::{RunningApp, running_apps};
pub use hook::{Engine, KeyReport, Listener, Options};
pub use icons::icon_png;
pub use layout::{Layout, key_chars, layouts};
pub use memory::{
    busy_pids, close_windows, control_services, file_description, lower, memory_status, own_mark,
    priority, processes, restore_priority, resume, running_services, suspend, system_folders,
    wait_for_exit,
};
pub use process::is_running;
pub use winsettings::{SettingState, WindowsSetting};
