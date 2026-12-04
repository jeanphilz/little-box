//! Fonctions propres à la plateforme.

use lb_core::config::Config;

#[cfg(windows)]
mod platform {
    use super::Config;

    pub struct Accents(lb_win::Engine);

    impl Accents {
        pub fn start(config: Config) -> Result<Self, String> {
            lb_win::Engine::start(config, lb_win::Options::default())
                .map(Self)
                .map_err(|error| error.to_string())
        }

        pub fn set_config(&self, config: Config) {
            self.0.set_config(config);
        }
    }
}

#[cfg(not(windows))]
mod platform {
    use super::Config;

    pub struct Accents;

    impl Accents {
        pub fn start(_config: Config) -> Result<Self, String> {
            Err("unsupported platform".into())
        }

        pub fn set_config(&self, _config: Config) {}
    }
}

pub use platform::Accents;
