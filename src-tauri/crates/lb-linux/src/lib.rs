//! Linux integration for little-box: clipboard, shortcuts, files, applications,
//! processes and services. Same interface as `lb-win`.
//!
//! Everything that deals with windows goes through X11, including on Wayland,
//! where XWayland provides part of it. Keyboard features are not ported.
#![cfg(target_os = "linux")]

mod apps;
mod awake;
mod batteries;
mod controls;
mod deskicons;
mod desktop;
mod files;
mod foreground;
mod hyprland;
mod inject;
mod keyboard;
mod layout;
mod media;
mod memory;
mod picker;
mod portal_shortcuts;
mod region;
mod session;
mod single_instance;
mod x11;

pub use apps::{Application, application_icon, applications, user_folders};
pub use awake::Awake;
pub use batteries::{batteries, battery_saver, computer_battery};
pub use controls::{SoundWatch, computer_sound, connected, radios, set_radio, wifi};
pub use deskicons::{desktop_icons, desktop_icons_mark};
pub use desktop::{
    Content, Desktop, DesktopEvent, DesktopListener, DesktopSettings, OpenWindow, Picture,
    Shortcut, activate_window, active_window, buttons_down, clipboard_text,
    configure_wayland_popup, cursor_area, focus_window, open_target, open_windows, paste_into,
    places_popups, resize_wayland_popup, reveal,
};
pub use files::{Drive, drives, recycle};
pub use foreground::{active_program, idle, is_fullscreen, is_maximized_at};
pub use keyboard::{Engine, KeyReport, Listener, Options};
pub use layout::{Layout, evdev_to_scancode, key_chars, layouts, scancode_to_evdev};
pub use media::{media_command, media_cover, media_raise, media_seek, media_volume, now_playing};
pub use memory::{
    busy_pids, close_windows, control_services, file_description, knows_foreground, listing, lower,
    memory_status, own_mark, priority, processor_time, restore_priority, resume, running_apps,
    running_services, suspend, wait_for_exit,
};
pub use picker::pick_color;
pub use portal_shortcuts::available as portal_shortcuts_available;
pub use region::{fahrenheit, hour24, wallpaper, week_start};
pub use session::{is_wayland, local_time, own_command, own_program, session_command};
pub use single_instance::{AcquireOutcome, SingleInstance};
