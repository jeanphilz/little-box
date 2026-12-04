//! Fonctions propres à la plateforme.

use lb_core::config::Config;

#[cfg(windows)]
mod platform {
    use super::Config;
    pub use lb_win::{KeyReport, Listener, key_chars};

    /// (identifiant, langue, premières lettres) des dispositions installées.
    pub fn layouts() -> Vec<(String, String, String)> {
        lb_win::layouts()
            .into_iter()
            .map(|l| (l.id, l.locale, l.sample))
            .collect()
    }

    /// (exécutable, titre) des programmes ouverts.
    pub fn running_apps() -> Vec<(String, String)> {
        lb_win::running_apps()
            .into_iter()
            .map(|app| (app.exe, app.title))
            .collect()
    }

    pub struct Keyboard(lb_win::Engine);

    impl Keyboard {
        pub fn start(config: Config) -> Result<Self, String> {
            lb_win::Engine::start(config, lb_win::Options::default())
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
    }
}

#[cfg(not(windows))]
mod platform {
    use super::Config;

    #[derive(Clone, Copy)]
    pub struct KeyReport {
        pub key: u32,
        pub pressed: bool,
        pub time: u32,
    }

    pub type Listener = Box<dyn Fn(KeyReport) + Send>;

    pub fn key_chars(_ids: &[u32]) -> Vec<(u32, char)> {
        Vec::new()
    }

    pub fn layouts() -> Vec<(String, String, String)> {
        Vec::new()
    }

    pub fn running_apps() -> Vec<(String, String)> {
        Vec::new()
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
    }
}

pub use platform::{KeyReport, Keyboard, Listener, key_chars, layouts, running_apps};
