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
pub const DEFAULT_VOLUME: u32 = 50;
pub const STYLES: [&str; 2] = ["sketch", "simple"];
pub const ACCENT_COLORS: [&str; 6] = ["ink", "blue", "green", "red", "violet", "orange"];
pub const MIN_UI_SCALE: u32 = 80;
pub const MAX_UI_SCALE: u32 = 140;
pub const MAX_REMAP_KEYS: usize = 4;
/// Caractères ajoutés au plus à une touche.
pub const MAX_CUSTOM_CHARS: usize = 12;
const MAX_CUSTOM_KEYS: usize = 200;

/// Réglages de toute l'application : une section par module.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Config {
    pub version: u32,
    pub general: GeneralConfig,
    pub accents: AccentsConfig,
    pub remap: RemapConfig,
    pub sound: SoundConfig,
    pub clipboard: ClipboardConfig,
    pub launcher: LauncherConfig,
    pub memory: MemoryConfig,
}

/// Profil « petit PC » : ce qu'un seul bouton met en pause ou arrête.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct MemoryConfig {
    /// Noms d'exécutables, en minuscules.
    pub apps: Vec<String>,
    /// Identifiants de `memory::WINDOWS_SERVICES`.
    pub services: Vec<String>,
}

/// Alt gauche + Maj gauche + V.
const CLIPBOARD_HOTKEY: [u32; 3] = [0x38, 0x2A, 0x2F];
/// Alt gauche + Espace.
#[cfg(not(target_os = "linux"))]
const LAUNCHER_HOTKEY: &[u32] = &[0x38, 0x39];
/// Ctrl + Alt + Espace : sous Linux, Alt + Espace ouvre le menu des fenêtres.
#[cfg(target_os = "linux")]
const LAUNCHER_HOTKEY: &[u32] = &[0x1D, 0x38, 0x39];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ClipboardConfig {
    pub enabled: bool,
    pub hotkey: Vec<u32>,
    /// Nombre d'éléments non épinglés conservés.
    pub max_items: u32,
    /// Conserver aussi les images copiées.
    pub images: bool,
}

impl Default for ClipboardConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            hotkey: CLIPBOARD_HOTKEY.into(),
            max_items: 50,
            images: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct LauncherConfig {
    pub enabled: bool,
    pub hotkey: Vec<u32>,
    /// Dossiers parcourus ; vide : les dossiers personnels habituels.
    pub folders: Vec<String>,
    /// Au démarrage, rester dans les icônes cachées ; sinon, afficher la barre
    /// de recherche.
    pub minimized: bool,
}

impl Default for LauncherConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            hotkey: LAUNCHER_HOTKEY.into(),
            folders: Vec::new(),
            minimized: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemapRule {
    /// Touche d'origine (voir `crate::keys`).
    pub from: u32,
    /// Touches envoyées à la place, modificateurs d'abord. Vide : désactivée.
    #[serde(default)]
    pub to: Vec<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct RemapConfig {
    pub enabled: bool,
    pub rules: Vec<RemapRule>,
}

impl Default for RemapConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            rules: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SoundConfig {
    pub enabled: bool,
    /// Identifiant d'un son de `crate::sounds`.
    pub sound: String,
    /// De 0 à 100.
    pub volume: u32,
    /// Jouer aussi un son quand la touche remonte.
    pub release: bool,
    pub excluded_apps: Vec<String>,
}

impl Default for SoundConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            sound: crate::sounds::DEFAULT_SOUND.into(),
            volume: DEFAULT_VOLUME,
            release: false,
            excluded_apps: Vec::new(),
        }
    }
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
    /// `sketch` (trait à la main) ou `simple`.
    pub style: String,
    /// Couleur d'accent : une valeur de `ACCENT_COLORS`.
    pub accent: String,
    /// Taille du contenu des réglages, en pourcentage.
    pub ui_scale: u32,
    /// Afficher la fenêtre au lancement ; sinon, seule l'icône apparaît.
    pub open_window_on_start: bool,
    /// Fermer la fenêtre des réglages quitte l'application ; sinon, elle reste
    /// dans les icônes cachées.
    pub quit_on_close: bool,
}

impl Default for GeneralConfig {
    fn default() -> Self {
        Self {
            language: crate::locale::AUTO.into(),
            theme: Theme::Auto,
            style: STYLES[0].into(),
            accent: ACCENT_COLORS[0].into(),
            ui_scale: 100,
            open_window_on_start: false,
            quit_on_close: false,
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
    /// Caractères choisis par l'utilisateur pour certaines touches.
    pub custom: Vec<CustomKey>,
}

/// Caractères proposés en maintenant une touche, en plus des accents.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[derive(Default)]
pub struct CustomKey {
    /// Touche physique (voir `crate::keys`).
    pub key: u32,
    pub chars: String,
    /// Disposition de clavier (« 0409040C ») ; vide : toutes.
    pub layout: String,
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
            custom: Vec::new(),
        }
    }
}

impl AccentsConfig {
    pub fn auto_hide_ms(&self) -> Option<u32> {
        self.auto_hide.then(|| self.auto_hide_secs * 1000)
    }

    /// Caractères ajoutés à une touche : ceux de la disposition active, sinon
    /// ceux prévus pour tous les claviers.
    pub fn custom_chars(&self, key: u32, layout: &str) -> Vec<char> {
        let find = |wanted: &str| {
            self.custom
                .iter()
                .find(|entry| entry.key == key && entry.layout == wanted)
        };
        find(layout)
            .or_else(|| find(""))
            .map(|entry| entry.chars.chars().collect())
            .unwrap_or_default()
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

        let general = &mut self.general;
        if !STYLES.contains(&general.style.as_str()) {
            general.style = STYLES[0].into();
        }
        if !ACCENT_COLORS.contains(&general.accent.as_str()) {
            general.accent = ACCENT_COLORS[0].into();
        }
        general.ui_scale = general.ui_scale.clamp(MIN_UI_SCALE, MAX_UI_SCALE);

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

        accents.excluded_apps = clean_apps(&accents.excluded_apps);
        accents.custom = clean_custom(&accents.custom);

        let sound = &mut self.sound;
        sound.volume = sound.volume.min(100);
        if !crate::sounds::exists(&sound.sound) {
            sound.sound = crate::sounds::DEFAULT_SOUND.into();
        }
        sound.excluded_apps = clean_apps(&sound.excluded_apps);

        if !crate::keys::is_hotkey(&self.clipboard.hotkey) {
            self.clipboard.hotkey = CLIPBOARD_HOTKEY.into();
        }
        self.clipboard.max_items = self.clipboard.max_items.clamp(5, 200);
        if !crate::keys::is_hotkey(&self.launcher.hotkey) {
            self.launcher.hotkey = LAUNCHER_HOTKEY.into();
        }
        self.launcher
            .folders
            .retain(|folder| !folder.trim().is_empty());

        let mut rules: Vec<RemapRule> = Vec::new();
        for rule in self.remap.rules.drain(..) {
            let useless = rule.from == 0
                || rule.to == [rule.from]
                || rule.to.len() > MAX_REMAP_KEYS
                || rule.to.contains(&0);
            if !useless && rules.iter().all(|known| known.from != rule.from) {
                rules.push(rule);
            }
        }
        self.remap.rules = rules;

        self.memory.apps = clean_apps(&self.memory.apps);
        let chosen = std::mem::take(&mut self.memory.services);
        self.memory.services = crate::memory::WINDOWS_SERVICES
            .iter()
            .filter(|group| chosen.iter().any(|id| id == group.id))
            .map(|group| group.id.to_string())
            .collect();
        self
    }
}

/// Une entrée par touche et par disposition ; ni espaces ni doublons.
fn clean_custom(list: &[CustomKey]) -> Vec<CustomKey> {
    let mut kept: Vec<CustomKey> = Vec::new();
    for entry in list {
        let mut chars = String::new();
        for ch in entry.chars.chars() {
            if !ch.is_whitespace() && !ch.is_control() && !chars.contains(ch) {
                chars.push(ch);
            }
        }
        let chars: String = chars.chars().take(MAX_CUSTOM_CHARS).collect();
        let layout = entry.layout.to_uppercase();
        let layout = if layout.len() <= 8 && layout.chars().all(|c| c.is_ascii_hexdigit()) {
            layout
        } else {
            String::new()
        };
        // Seules les touches de caractères, sans préfixe étendu.
        let usable = (1..=0xFF).contains(&entry.key) && !crate::keys::is_modifier(entry.key);
        let known = kept
            .iter()
            .any(|other| other.key == entry.key && other.layout == layout);
        if usable && !chars.is_empty() && !known && kept.len() < MAX_CUSTOM_KEYS {
            kept.push(CustomKey {
                key: entry.key,
                chars,
                layout,
            });
        }
    }
    kept
}

/// Noms d'exécutables en minuscules, sans vides ni doublons.
fn clean_apps(list: &[String]) -> Vec<String> {
    let mut apps: Vec<String> = Vec::new();
    for app in list {
        let app = app.trim().to_lowercase();
        if !app.is_empty() && !apps.contains(&app) {
            apps.push(app);
        }
    }
    apps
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
    fn keyboard_settings_are_cleaned() {
        let json = r#"{"sound":{"sound":"nope","volume":300,"excludedApps":[" A.exe "]},
            "remap":{"rules":[{"from":58,"to":[29]},{"from":58,"to":[]},
            {"from":30,"to":[30]},{"from":0,"to":[1]},{"from":31}]}}"#;
        let config = serde_json::from_str::<Config>(json).unwrap().sanitized();
        assert_eq!(config.sound.sound, crate::sounds::DEFAULT_SOUND);
        assert_eq!(config.sound.volume, 100);
        assert_eq!(config.sound.excluded_apps, ["a.exe"]);
        assert!(!config.sound.enabled);
        let from: Vec<u32> = config.remap.rules.iter().map(|rule| rule.from).collect();
        assert_eq!(from, [58, 31]);
        assert_eq!(config.remap.rules[0].to, [29]);
    }

    #[test]
    fn custom_keys_are_cleaned_and_looked_up() {
        let json = r#"{"accents":{"custom":[
            {"key":3,"chars":"@ @#"},
            {"key":3,"chars":"<>","layout":"0409040c"},
            {"key":3,"chars":"!"},
            {"key":42,"chars":"x"},
            {"key":4,"chars":"  "}]}}"#;
        let accents = serde_json::from_str::<Config>(json)
            .unwrap()
            .sanitized()
            .accents;
        assert_eq!(accents.custom.len(), 2);
        assert_eq!(accents.custom_chars(3, "040C040C"), ['@', '#']);
        assert_eq!(accents.custom_chars(3, "0409040C"), ['<', '>']);
        assert!(accents.custom_chars(4, "0409040C").is_empty());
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
