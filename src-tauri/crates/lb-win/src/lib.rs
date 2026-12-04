//! Fonctions clavier sous Windows : accents, remappage, sons et test.
//!
//! Trois threads : celui du hook (clavier, souris, minuteur, injection), dont le
//! rappel doit rester minimal, celui de la fenêtre des accents (position et
//! dessin) et celui du son.
#![cfg(windows)]

mod audio;
mod caret;
mod desktop;
mod files;
mod foreground;
mod hook;
mod inject;
mod layout;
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
pub use process::is_running;
pub use winsettings::{SettingState, WindowsSetting};
