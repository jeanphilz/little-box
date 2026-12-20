//! Platform-specific functions.

use std::sync::{Mutex, PoisonError};

use lb_core::config::Config;
use lb_core::shortcut::Combo;

#[cfg(windows)]
use lb_win::Awake as Inner;

#[cfg(target_os = "linux")]
use lb_linux::Awake as Inner;

struct AwakeState {
    inner: Inner,
    last_error: Option<String>,
}

/// Hot Coffee: keeps the computer awake while it is on.
pub struct Awake(Mutex<AwakeState>);

impl Awake {
    pub fn new() -> Self {
        Self(Mutex::new(AwakeState {
            inner: Inner::new(),
            last_error: None,
        }))
    }

    pub fn apply(&self, config: &lb_core::config::HotCoffeeConfig) -> Result<(), String> {
        let mut guard = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let result = guard.inner.set(config.enabled, config.keep_display);
        guard.last_error = result.as_ref().err().cloned();
        result
    }

    pub fn last_error(&self) -> Option<String> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .last_error
            .clone()
    }
}

#[cfg(windows)]
mod platform {
    use super::{Combo, Config};
    pub use lb_win::{KeyReport, Listener, key_chars};

    /// PowerToys Quick Accent reacts to the same long press as our accents.
    pub fn quick_accent_running() -> bool {
        lb_win::is_running("PowerToys.PowerAccent.exe")
    }

    /// (id, turned off in Windows, turned off by us).
    pub fn windows_settings() -> Vec<(&'static str, bool, bool)> {
        lb_win::WindowsSetting::ALL
            .into_iter()
            .map(|setting| {
                let state = setting.state();
                (setting.id(), state.off, state.held)
            })
            .collect()
    }

    pub fn set_windows_setting(id: &str, off: bool) -> Result<(), String> {
        let setting = lb_win::WindowsSetting::from_id(id).ok_or("unknown setting")?;
        let done = if off {
            setting.turn_off()
        } else {
            setting.restore()
        };
        done.map_err(|error| error.to_string())
    }

    pub fn restore_windows_settings() {
        lb_win::WindowsSetting::restore_all();
    }

    /// (id, language, first letters) of the installed layouts.
    pub fn layouts() -> Vec<(String, String, String)> {
        lb_win::layouts()
            .into_iter()
            .map(|l| (l.id, l.locale, l.sample))
            .collect()
    }

    /// (executable, title) of the open programs.
    pub fn running_apps() -> Vec<(String, String)> {
        lb_win::running_apps()
            .into_iter()
            .map(|app| (app.exe, app.title))
            .collect()
    }

    pub struct Keyboard(lb_win::Engine);

    impl Keyboard {
        pub fn start(config: Config) -> Result<Self, String> {
            // Debug builds only: lets an automated demo type into the hook.
            let options = lb_win::Options {
                accept_injected: cfg!(debug_assertions)
                    && std::env::var_os("LITTLE_BOX_ACCEPT_INJECTED").is_some(),
            };
            lb_win::Engine::start(config, options)
                .map(Self)
                .map_err(|error| error.to_string())
        }

        pub fn set_config(&self, config: Config) {
            self.0.set_config(config);
        }

        pub fn set_capture(&self, listener: Option<Listener>) {
            self.0.set_capture(listener);
        }

        pub fn preview_sound(&self, sound: &str, volume: u32) {
            self.0.preview_sound(sound, volume);
        }

        pub fn set_custom_sound(&self, samples: Vec<i16>) {
            self.0.set_custom_sound(samples);
        }

        pub fn set_shortcuts(&self, window: isize, combos: Vec<(usize, Combo)>) {
            self.0.set_shortcuts(window, combos);
        }
    }
}

/// Linux: the keyboard modules do not exist yet.
#[cfg(target_os = "linux")]
mod platform {
    use super::{Combo, Config};
    pub use lb_linux::key_chars;

    pub fn quick_accent_running() -> bool {
        false
    }

    pub fn windows_settings() -> Vec<(&'static str, bool, bool)> {
        Vec::new()
    }

    pub fn set_windows_setting(_id: &str, _off: bool) -> Result<(), String> {
        Err("unsupported platform".into())
    }

    pub fn restore_windows_settings() {}

    #[derive(Clone, Copy)]
    pub struct KeyReport {
        pub key: u32,
        pub pressed: bool,
        pub time: u32,
    }

    pub type Listener = Box<dyn Fn(KeyReport) + Send>;

    pub fn layouts() -> Vec<(String, String, String)> {
        Vec::new()
    }

    /// (id, name) of the open applications.
    pub fn running_apps() -> Vec<(String, String)> {
        lb_linux::running_apps()
    }

    pub struct Keyboard;

    impl Keyboard {
        pub fn start(_config: Config) -> Result<Self, String> {
            Err("unsupported platform".into())
        }

        pub fn set_config(&self, _config: Config) {}

        pub fn set_capture(&self, _listener: Option<Listener>) {}

        pub fn preview_sound(&self, _sound: &str, _volume: u32) {}

        pub fn set_custom_sound(&self, _samples: Vec<i16>) {}

        pub fn set_shortcuts(&self, _window: isize, _combos: Vec<(usize, Combo)>) {}
    }
}

pub use platform::{
    KeyReport, Keyboard, Listener, key_chars, layouts, quick_accent_running,
    restore_windows_settings, running_apps, set_windows_setting, windows_settings,
};
