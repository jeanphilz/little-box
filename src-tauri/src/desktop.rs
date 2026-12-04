//! Presse-papiers, raccourcis et ouverture de fichiers, propres à la plateforme.

#[cfg(windows)]
pub use lb_win::{
    Desktop, DesktopEvent, DesktopSettings, Shortcut, cursor_area, open_target, paste_into, reveal,
};

#[cfg(not(windows))]
mod platform {
    #[derive(Clone, Copy, PartialEq, Eq)]
    pub enum Shortcut {
        Clipboard,
        Launcher,
    }

    pub enum DesktopEvent {
        Copied { text: String, files: Vec<String> },
        Shortcut { shortcut: Shortcut, window: isize },
    }

    #[derive(Default)]
    pub struct DesktopSettings {
        pub clipboard: Option<Vec<u32>>,
        pub launcher: Option<Vec<u32>>,
    }

    pub struct Desktop;

    impl Desktop {
        pub fn start(_listener: Box<dyn Fn(DesktopEvent) + Send>) -> Result<Self, String> {
            Err("unsupported platform".into())
        }

        pub fn configure(&self, _settings: &DesktopSettings) -> Vec<Shortcut> {
            Vec::new()
        }

        pub fn copy(&self, _text: &str, _files: &[String]) -> bool {
            false
        }
    }

    pub fn cursor_area() -> (i32, i32, i32, i32, i32, i32) {
        (0, 0, 0, 0, 1280, 720)
    }

    pub fn open_target(_target: &str) -> bool {
        false
    }

    pub fn paste_into(_window: isize) {}

    pub fn reveal(_path: &str) -> bool {
        false
    }
}

#[cfg(not(windows))]
pub use platform::*;
