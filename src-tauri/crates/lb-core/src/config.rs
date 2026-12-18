use serde::{Deserialize, Serialize};

/// 2: the soft look and the rose accent became the defaults.
pub const CONFIG_VERSION: u32 = 2;
pub const MIN_HOLD_MS: u32 = 200;
pub const MAX_HOLD_MS: u32 = 1000;
pub const DEFAULT_HOLD_MS: u32 = 400;
pub const MIN_AUTO_HIDE_SECS: u32 = 1;
pub const MAX_AUTO_HIDE_SECS: u32 = 30;
pub const DEFAULT_AUTO_HIDE_SECS: u32 = 5;
pub const MIN_POPUP_SCALE: u32 = 75;
pub const MAX_POPUP_SCALE: u32 = 200;
pub const DEFAULT_VOLUME: u32 = 50;
pub const STYLES: [&str; 3] = ["soft", "sketch", "codex"];
pub const ACCENT_COLORS: [&str; 8] = [
    "rose", "ink", "blue", "green", "red", "violet", "orange", "amber",
];
pub const MIN_UI_SCALE: u32 = 80;
pub const MAX_UI_SCALE: u32 = 140;
pub const MAX_REMAP_KEYS: usize = 4;
/// Most characters that can be added to a key.
pub const MAX_CUSTOM_CHARS: usize = 12;
const MAX_CUSTOM_KEYS: usize = 200;
/// Places of the key display on screen; the first one is the default.
pub const DISPLAY_POSITIONS: [&str; 6] = [
    "bottom-center",
    "bottom-left",
    "bottom-right",
    "top-center",
    "top-left",
    "top-right",
];
pub const MIN_DISPLAY_SECS: u32 = 1;
pub const MAX_DISPLAY_SECS: u32 = 10;

/// Settings of the whole application: one section per module.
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
    pub key_display: KeyDisplayConfig,
    pub hot_coffee: HotCoffeeConfig,
}

/// Hot Coffee: keeps the computer awake while it is switched on.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct HotCoffeeConfig {
    pub enabled: bool,
    /// Also keeps the screen on, which in turn prevents the idle lock.
    pub keep_display: bool,
}

impl Default for HotCoffeeConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            keep_display: true,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum KeyDisplayMode {
    /// Everything that is typed.
    #[default]
    All,
    /// Only the chosen keys and combinations.
    Chosen,
}

/// Keys shown on screen as they are typed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct KeyDisplayConfig {
    pub enabled: bool,
    pub mode: KeyDisplayMode,
    /// Combinations shown in `Chosen` mode: modifiers first (see `crate::keys`).
    pub chosen: Vec<Vec<u32>>,
    /// A value of `DISPLAY_POSITIONS`.
    pub position: String,
    /// Size, as a percentage of the normal size.
    pub scale: u32,
    /// Seconds without a keystroke before the display disappears.
    pub duration_secs: u32,
    pub excluded_apps: Vec<String>,
}

impl Default for KeyDisplayConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            mode: KeyDisplayMode::All,
            chosen: Vec::new(),
            position: DISPLAY_POSITIONS[0].into(),
            scale: 100,
            duration_secs: 2,
            // Password managers: what is typed there is secret.
            excluded_apps: vec![
                "1password.exe".into(),
                "bitwarden.exe".into(),
                "keepass.exe".into(),
                "keepassxc.exe".into(),
            ],
        }
    }
}

/// "Low-end PC" profile: what a single button pauses or stops.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct MemoryConfig {
    /// Executable names, in lowercase.
    pub apps: Vec<String>,
    /// Identifiers from `memory::WINDOWS_SERVICES`.
    pub services: Vec<String>,
}

/// Left Alt + Left Shift + V.
const CLIPBOARD_HOTKEY: [u32; 3] = [0x38, 0x2A, 0x2F];
/// Left Alt + Space.
#[cfg(not(target_os = "linux"))]
const LAUNCHER_HOTKEY: &[u32] = &[0x38, 0x39];
/// Ctrl + Alt + Space: on Linux, Alt + Space opens the window menu.
#[cfg(target_os = "linux")]
const LAUNCHER_HOTKEY: &[u32] = &[0x1D, 0x38, 0x39];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ClipboardConfig {
    pub enabled: bool,
    pub hotkey: Vec<u32>,
    /// Number of unpinned items kept.
    pub max_items: u32,
    /// Also keep copied images.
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
    /// Folders searched; empty: the usual personal folders.
    pub folders: Vec<String>,
    /// At startup, stay among the hidden icons; otherwise, show the search bar.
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
    /// Source key (see `crate::keys`).
    pub from: u32,
    /// Keys sent instead, modifiers first. Empty: disabled.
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
    /// Identifier of a sound from `crate::sounds`.
    pub sound: String,
    /// From 0 to 100.
    pub volume: u32,
    /// Also play a sound when the key comes back up.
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
    /// Follows the system's light or dark setting.
    #[default]
    Auto,
    Light,
    Dark,
}

/// Settings shared by the whole application.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GeneralConfig {
    /// `auto` (device language) or a code from `locale::SUPPORTED`.
    pub language: String,
    pub theme: Theme,
    /// `soft` (default), `sketch` (hand-drawn lines) or `codex` (flat rows, blue-grey).
    pub style: String,
    /// Accent colour: a value of `ACCENT_COLORS`.
    pub accent: String,
    /// Size of the settings content, as a percentage.
    pub ui_scale: u32,
    /// Show the window at launch; otherwise, only the icon appears.
    pub open_window_on_start: bool,
    /// Closing the settings window quits the application; otherwise, it stays
    /// among the hidden icons.
    pub quit_on_close: bool,
}

impl GeneralConfig {
    /// Every look but the hand-drawn `sketch` one draws flat, without hard shadows.
    pub fn is_soft(&self) -> bool {
        self.style != "sketch"
    }

    /// The Codex look: flat rows on a blue-grey base (see DESIGN.md).
    pub fn is_codex(&self) -> bool {
        self.style == "codex"
    }

    /// Flat colour of the accent as `0xRRGGBB`, for the native drawings.
    pub fn accent_rgb(&self, dark: bool) -> u32 {
        match (self.accent.as_str(), dark) {
            ("ink", false) => 0x1F1418,
            ("ink", true) => 0xF4EEF0,
            ("blue", _) => 0x2F6FED,
            ("green", _) => 0x1F8A5B,
            ("red", _) => 0xD3453D,
            ("violet", _) => 0x7A52D1,
            ("orange", _) => 0xE07B12,
            ("amber", _) => 0xE5B551,
            (_, false) => 0xE8265E,
            (_, true) => 0xFF4F85,
        }
    }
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
    /// How long to hold before the popup opens, in milliseconds.
    pub hold_ms: u32,
    /// Language identifiers, from highest to lowest priority.
    pub languages: Vec<String>,
    /// Executable names (lowercase) in which the feature is inactive.
    pub excluded_apps: Vec<String>,
    pub disable_in_fullscreen: bool,
    /// Close the popup after `auto_hide_secs` without action.
    pub auto_hide: bool,
    pub auto_hide_secs: u32,
    /// Popup size, as a percentage of the normal size.
    pub popup_scale: u32,
    /// Characters chosen by the user for some keys.
    pub custom: Vec<CustomKey>,
}

/// Characters offered when holding a key, in addition to the accents.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[derive(Default)]
pub struct CustomKey {
    /// Physical key (see `crate::keys`).
    pub key: u32,
    pub chars: String,
    /// Keyboard layout ("0409040C"); empty: all of them.
    pub layout: String,
}

impl Default for AccentsConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            hold_ms: DEFAULT_HOLD_MS,
            languages: vec!["fr".into(), "ext".into()],
            // These system windows come on top of ours.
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

    /// Characters added to a key: those for the active layout, otherwise those
    /// set for all keyboards.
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
    /// Brings read or received values back within their bounds.
    pub fn sanitized(mut self) -> Self {
        // Files written before version 2 move once to the soft look; the former
        // default accent (ink) and the old red become rose. Later choices are left
        // alone.
        if self.version < 2 {
            self.general.style = STYLES[0].into();
            if matches!(self.general.accent.as_str(), "ink" | "red") {
                self.general.accent = ACCENT_COLORS[0].into();
            }
        }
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

        let display = &mut self.key_display;
        display.chosen = crate::keydisplay::clean_rules(&display.chosen);
        if !DISPLAY_POSITIONS.contains(&display.position.as_str()) {
            display.position = DISPLAY_POSITIONS[0].into();
        }
        display.scale = display.scale.clamp(MIN_POPUP_SCALE, MAX_POPUP_SCALE);
        display.duration_secs = display
            .duration_secs
            .clamp(MIN_DISPLAY_SECS, MAX_DISPLAY_SECS);
        display.excluded_apps = clean_apps(&display.excluded_apps);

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

/// One entry per key and per layout; no whitespace, no duplicates.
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
        // Only character keys, without the extended prefix.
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

/// Executable names in lowercase, without blanks or duplicates.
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
    fn key_display_settings_are_bounded() {
        let json = r#"{"keyDisplay":{"mode":"chosen","position":"middle","scale":5,
            "durationSecs":99,"chosen":[[285,46],[29,46],[0]],"excludedApps":[" A.exe "]}}"#;
        let display = serde_json::from_str::<Config>(json)
            .unwrap()
            .sanitized()
            .key_display;
        assert!(!display.enabled);
        assert_eq!(display.mode, KeyDisplayMode::Chosen);
        assert_eq!(display.position, DISPLAY_POSITIONS[0]);
        assert_eq!(display.scale, MIN_POPUP_SCALE);
        assert_eq!(display.duration_secs, MAX_DISPLAY_SECS);
        assert_eq!(display.chosen, [vec![29, 46]]);
        assert_eq!(display.excluded_apps, ["a.exe"]);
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

    #[test]
    fn an_old_file_moves_once_to_the_soft_look() {
        let old = r#"{"version":1,"general":{"style":"sketch","accent":"ink"}}"#;
        let config = serde_json::from_str::<Config>(old).unwrap().sanitized();
        assert_eq!(config.general.style, "soft");
        assert_eq!(config.general.accent, "rose");

        // A choice made afterwards stays.
        let chosen = r#"{"version":2,"general":{"style":"sketch","accent":"blue"}}"#;
        let config = serde_json::from_str::<Config>(chosen).unwrap().sanitized();
        assert_eq!(config.general.style, "sketch");
        assert_eq!(config.general.accent, "blue");
    }
}
