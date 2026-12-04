use serde::{Deserialize, Serialize};

pub const CONFIG_VERSION: u32 = 1;
pub const MIN_HOLD_MS: u32 = 200;
pub const MAX_HOLD_MS: u32 = 1000;
pub const DEFAULT_HOLD_MS: u32 = 400;
pub const MIN_AUTO_HIDE_SECS: u32 = 1;
pub const MAX_AUTO_HIDE_SECS: u32 = 30;
pub const DEFAULT_AUTO_HIDE_SECS: u32 = 5;
pub const MIN_POPUP_SCALE: u32 = 75;
pub const MAX_POPUP_SCALE: u32 = 200;

/// Réglages de toute l'application : une section par module.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Config {
    pub version: u32,
    pub general: GeneralConfig,
    pub accents: AccentsConfig,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    /// Suit le réglage clair ou sombre du système.
    #[default]
    Auto,
    Light,
    Dark,
}

/// Réglages communs à toute l'application.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GeneralConfig {
    /// `auto` (langue de l'appareil) ou un code de `locale::SUPPORTED`.
    pub language: String,
    pub theme: Theme,
    /// Afficher la fenêtre au lancement ; sinon, seule l'icône apparaît.
    pub open_window_on_start: bool,
}

impl Default for GeneralConfig {
    fn default() -> Self {
        Self {
            language: crate::locale::AUTO.into(),
            theme: Theme::Auto,
            open_window_on_start: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AccentsConfig {
    pub enabled: bool,
    /// Durée de maintien avant l'ouverture de la fenêtre, en millisecondes.
    pub hold_ms: u32,
    /// Identifiants de langues, de la plus prioritaire à la moins prioritaire.
    pub languages: Vec<String>,
    /// Noms d'exécutables (en minuscules) dans lesquels la fonction est inactive.
    pub excluded_apps: Vec<String>,
    pub disable_in_fullscreen: bool,
    /// Fermer la fenêtre après `auto_hide_secs` sans action.
    pub auto_hide: bool,
    pub auto_hide_secs: u32,
    /// Taille de la fenêtre, en pourcentage de la taille normale.
    pub popup_scale: u32,
}

impl Default for AccentsConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            hold_ms: DEFAULT_HOLD_MS,
            languages: vec!["fr".into(), "ext".into()],
            // Ces fenêtres du système passent au-dessus de la nôtre.
            excluded_apps: vec![
                "searchhost.exe".into(),
                "startmenuexperiencehost.exe".into(),
            ],
            disable_in_fullscreen: true,
            auto_hide: false,
            auto_hide_secs: DEFAULT_AUTO_HIDE_SECS,
            popup_scale: 100,
        }
    }
}

impl AccentsConfig {
    pub fn auto_hide_ms(&self) -> Option<u32> {
        self.auto_hide.then(|| self.auto_hide_secs * 1000)
    }
}

impl Config {
    /// Ramène les valeurs lues ou reçues dans leurs bornes.
    pub fn sanitized(mut self) -> Self {
        self.version = CONFIG_VERSION;
        let language = &mut self.general.language;
        if !crate::locale::SUPPORTED.contains(&language.as_str()) {
            *language = crate::locale::AUTO.into();
        }

        let accents = &mut self.accents;
        accents.hold_ms = accents.hold_ms.clamp(MIN_HOLD_MS, MAX_HOLD_MS);
        accents.auto_hide_secs = accents
            .auto_hide_secs
            .clamp(MIN_AUTO_HIDE_SECS, MAX_AUTO_HIDE_SECS);
        accents.popup_scale = accents.popup_scale.clamp(MIN_POPUP_SCALE, MAX_POPUP_SCALE);

        let mut languages: Vec<String> = Vec::new();
        for id in accents.languages.drain(..) {
            if crate::accents::tables::language(&id).is_some() && !languages.contains(&id) {
                languages.push(id);
            }
        }
        accents.languages = languages;

        let mut apps: Vec<String> = Vec::new();
        for app in accents.excluded_apps.drain(..) {
            let app = app.trim().to_lowercase();
            if !app.is_empty() && !apps.contains(&app) {
                apps.push(app);
            }
        }
        accents.excluded_apps = apps;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_fields_take_their_defaults() {
        let config: Config = serde_json::from_str(r#"{"accents":{"holdMs":600}}"#).unwrap();
        assert_eq!(config.accents.hold_ms, 600);
        assert!(config.accents.enabled);
        assert_eq!(config.accents.languages, ["fr", "ext"]);
        assert!(!config.general.open_window_on_start);
    }

    #[test]
    fn new_settings_are_bounded() {
        let json = r#"{"general":{"language":"xx","theme":"dark"},
            "accents":{"popupScale":900,"autoHide":true,"autoHideSecs":0}}"#;
        let config = serde_json::from_str::<Config>(json).unwrap().sanitized();
        assert_eq!(config.general.language, "auto");
        assert_eq!(config.general.theme, Theme::Dark);
        assert_eq!(config.accents.popup_scale, MAX_POPUP_SCALE);
        assert_eq!(config.accents.auto_hide_ms(), Some(1000));
        assert_eq!(Config::default().accents.auto_hide_ms(), None);
    }

    #[test]
    fn sanitizing_clamps_and_cleans() {
        let mut config = Config::default();
        config.accents.hold_ms = 5;
        config.accents.languages = vec!["de".into(), "xx".into(), "de".into()];
        config.accents.excluded_apps = vec![" Game.EXE ".into(), "game.exe".into(), "  ".into()];
        let config = config.sanitized();
        assert_eq!(config.accents.hold_ms, MIN_HOLD_MS);
        assert_eq!(config.accents.languages, ["de"]);
        assert_eq!(config.accents.excluded_apps, ["game.exe"]);
        assert_eq!(config.version, CONFIG_VERSION);
    }
}
