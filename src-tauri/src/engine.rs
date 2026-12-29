//! Platform-specific functions.

use std::sync::{Mutex, PoisonError};

use lb_core::config::Config;
use lb_core::shortcut::Combo;

#[cfg(windows)]
pub use lb_win::Awake as Inner;

#[cfg(target_os = "linux")]
pub use lb_linux::Awake as Inner;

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

    /// This copy comes from the Microsoft Store.
    pub fn is_packaged() -> bool {
        use std::sync::OnceLock;
        static PACKAGED: OnceLock<bool> = OnceLock::new();
        *PACKAGED.get_or_init(lb_win::is_packaged)
    }

    /// Automatic start of the package: see `settings::set_autostart` for the others.
    pub fn package_startup() -> bool {
        lb_win::startup_enabled()
    }

    pub fn set_package_startup(on: bool) -> Result<bool, String> {
        lb_win::set_startup(on)
    }

    /// (id, turned off in Windows, turned off by us). Empty in a package: Windows
    /// would not see what it writes.
    pub fn windows_settings() -> Vec<(&'static str, bool, bool)> {
        if is_packaged() {
            return Vec::new();
        }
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
                yield_accents: cfg!(debug_assertions),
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

        pub fn set_volume_keys(&self, listener: Option<lb_win::VolumeListener>) {
            self.0.set_volume_keys(listener);
        }
    }
}

/// Linux keyboard engine and platform queries.
#[cfg(target_os = "linux")]
mod platform {
    use super::{Combo, Config};
    pub use lb_linux::{KeyReport, Listener, key_chars};

    pub fn quick_accent_running() -> bool {
        false
    }

    pub fn is_packaged() -> bool {
        false
    }

    pub fn package_startup() -> bool {
        false
    }

    pub fn set_package_startup(_on: bool) -> Result<bool, String> {
        Err("unsupported platform".into())
    }

    pub fn windows_settings() -> Vec<(&'static str, bool, bool)> {
        Vec::new()
    }

    pub fn set_windows_setting(_id: &str, _off: bool) -> Result<(), String> {
        Err("unsupported platform".into())
    }

    pub fn restore_windows_settings() {}

    /// (id, language, first letters) of the installed keyboard layouts.
    pub fn layouts() -> Vec<(String, String, String)> {
        lb_linux::layouts()
            .into_iter()
            .map(|l| (l.id, l.locale, l.sample))
            .collect()
    }

    /// (id, name) of the open applications.
    pub fn running_apps() -> Vec<(String, String)> {
        lb_linux::running_apps()
    }

    pub struct Keyboard(lb_linux::Engine);

    impl Keyboard {
        pub fn start(config: Config) -> Result<Self, String> {
            let options = lb_linux::Options {
                accept_injected: cfg!(debug_assertions)
                    && std::env::var_os("LITTLE_BOX_ACCEPT_INJECTED").is_some(),
            };
            lb_linux::Engine::start(config, options).map(Self)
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

pub use platform::{
    KeyReport, Keyboard, Listener, is_packaged, key_chars, layouts, package_startup,
    quick_accent_running, restore_windows_settings, running_apps, set_package_startup,
    set_windows_setting, windows_settings,
};
