//! Presse-papiers, raccourcis, fichiers, processus et services, propres à la
//! plateforme.

#[cfg(windows)]
pub use lb_win::{
    Content, Desktop, DesktopEvent, DesktopSettings, Picture, Shortcut, cursor_area, drives,
    open_target, paste_into, pick_folder, recycle, reveal,
};
#[cfg(windows)]
pub use lb_win::{
    busy_pids, close_windows, control_services, file_description, lower, memory_status, own_mark,
    priority, processes, restore_priority, resume, running_services, suspend, system_folders,
    wait_for_exit,
};
/// Services que le profil mémoire peut arrêter.
#[cfg(windows)]
pub const SERVICES: &[lb_core::memory::ServiceGroup] = lb_core::memory::WINDOWS_SERVICES;

#[cfg(not(windows))]
mod platform {
    #[derive(Clone, Copy, PartialEq, Eq)]
    pub enum Shortcut {
        Clipboard,
        Launcher,
    }

    pub enum DesktopEvent {
        Copied {
            text: String,
            files: Vec<String>,
            picture: Option<Picture>,
        },
        Shortcut {
            shortcut: Shortcut,
            window: isize,
        },
    }

    pub enum Picture {
        Png(Vec<u8>),
        Dib(Vec<u8>),
    }

    pub enum Content<'a> {
        Text(&'a str),
        Files(&'a [String]),
        Image { png: &'a [u8], dib: &'a [u8] },
    }

    #[derive(Default)]
    pub struct DesktopSettings {
        pub clipboard: Option<Vec<u32>>,
        pub launcher: Option<Vec<u32>>,
        pub images: bool,
    }

    pub struct Desktop;

    impl Desktop {
        pub fn start(_listener: Box<dyn Fn(DesktopEvent) + Send>) -> Result<Self, String> {
            Err("unsupported platform".into())
        }

        pub fn configure(&self, _settings: &DesktopSettings) -> Vec<Shortcut> {
            Vec::new()
        }

        pub fn copy(&self, _content: Content<'_>) -> bool {
            false
        }

        pub fn window(&self) -> isize {
            0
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

    pub struct Drive {
        pub path: String,
        pub label: String,
        pub total: u64,
        pub free: u64,
    }

    pub fn drives() -> Vec<Drive> {
        Vec::new()
    }

    pub fn pick_folder(_owner: isize) -> Option<std::path::PathBuf> {
        None
    }

    pub fn recycle(_path: &std::path::Path, _owner: isize) -> Result<(), String> {
        Err("unsupported platform".into())
    }

    use lb_core::memory::{Mark, Process, ServiceGroup};

    pub const SERVICES: &[ServiceGroup] = &[];

    pub fn processes() -> Vec<Process> {
        Vec::new()
    }
    pub fn memory_status() -> (u64, u64) {
        (0, 0)
    }
    pub fn suspend(_mark: Mark) -> bool {
        false
    }
    pub fn resume(_mark: Mark) -> bool {
        false
    }
    pub fn priority(_mark: Mark) -> Option<u32> {
        None
    }
    pub fn lower(_mark: Mark) -> bool {
        false
    }
    pub fn restore_priority(_mark: Mark, _priority: u32) -> bool {
        false
    }
    pub fn close_windows(_marks: &[Mark]) -> usize {
        0
    }
    pub fn busy_pids() -> Vec<u32> {
        Vec::new()
    }
    pub fn system_folders() -> Vec<String> {
        Vec::new()
    }
    pub fn own_mark() -> Mark {
        Mark {
            pid: std::process::id(),
            started: 0,
        }
    }
    pub fn wait_for_exit(_mark: Mark) {}
    pub fn running_services<'a>(_names: &[&'a str]) -> Vec<&'a str> {
        Vec::new()
    }
    pub fn control_services(_stop: bool, _names: &[&str]) -> Result<(), String> {
        Err("unsupported platform".into())
    }
    pub fn file_description(_path: &str) -> Option<String> {
        None
    }
}

#[cfg(not(windows))]
pub use platform::*;
