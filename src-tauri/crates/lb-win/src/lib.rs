//! Keyboard features on Windows: accents, remapping, sounds and keyboard test.
//!
//! The hook thread (keyboard, mouse, timer, injection) has a callback that must
//! stay minimal; the accent popup, the key display (only while it is enabled)
//! and the sounds each have their own thread.
#![cfg(windows)]

mod audio;
mod awake;
mod batteries;
mod brightness;
mod caret;
mod deskicons;
mod desktop;
mod everything;
mod files;
mod focus;
mod foreground;
mod hook;
mod icons;
mod inject;
mod layout;
mod links;
mod media;
mod memory;
mod notices;
mod overlay;
mod package;
mod picker;
mod pinned;
mod popup;
mod process;
mod radios;
mod region;
mod session;
mod shop;
mod volume;
mod winsettings;

pub use awake::Awake;
pub use batteries::{batteries, battery_saver, computer_battery};
pub use brightness::BrightnessWatch;
pub use deskicons::{desktop_icons, desktop_icons_mark};
pub use desktop::{
    Content, Desktop, DesktopEvent, DesktopListener, DesktopSettings, Picture, Shortcut,
    app_called, buttons_down, clipboard_text, cursor_area, open_target, paste_into, reveal,
    shortcut_target, store_apps, wallpaper,
};
pub use everything::{FoundFile, everything_runs, everything_search};
pub use files::{Drive, Place, drives, pick_folder, places, recycle, user_folders};
pub use focus::dismiss_shell_panel;
pub use foreground::{
    OpenWindow, RunningApp, is_app_in_front, is_fullscreen, is_maximized_at, open_windows,
    running_apps,
};
pub use foreground::{active_program, idle};
pub use hook::{Engine, KeyReport, Listener, Options, VolumeListener};
pub use icons::icon_png;
pub use layout::{Layout, key_chars, layouts};
pub use links::{connected, wifi};
pub use media::{media_command, media_cover, media_seek, now_playing};
pub use memory::{
    busy_pids, close_windows, control_services, file_description, lower, memory_status, own_mark,
    priority, processes, processor_time, restore_priority, resume, running_services, suspend,
    system_folders, wait_for_exit,
};
pub use notices::{Answer, NoticeEvent, NoticeWatch, hide_level_panel};
pub use package::{is_packaged, package_version, set_startup, startup_enabled};
pub use picker::pick_color;
pub use pinned::{PinnedEvent, let_clicks_through, pin_to_desktop};
pub use popup::animations_enabled;
pub use process::is_running;
pub use radios::{radios, set_radio};
pub use region::{fahrenheit, hour24, week_start};
pub use session::{focus_window, local_time, session_command};
pub use shop::{buy, owns, price};
pub use volume::{SoundWatch, computer_sound, media_volume};
pub use winsettings::{SettingState, WindowsSetting};
