use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::colors::ColorFormat;
use crate::snippets::{Snippet, Trigger};
use crate::widgets::WidgetsConfig;

/// 2: the accents work in the search of the Start menu, which was excluded.
/// 3: the launcher is kept ready unless it is asked not to be.
/// 4: the icons have two tones; the ones on a tile were the default before.
pub const CONFIG_VERSION: u32 = 4;
pub const MIN_HOLD_MS: u32 = 200;
pub const MAX_HOLD_MS: u32 = 1000;
pub const DEFAULT_HOLD_MS: u32 = 400;
pub const MIN_AUTO_HIDE_SECS: u32 = 1;
pub const MAX_AUTO_HIDE_SECS: u32 = 30;
pub const DEFAULT_AUTO_HIDE_SECS: u32 = 5;
pub const MIN_POPUP_SCALE: u32 = 75;
pub const MAX_POPUP_SCALE: u32 = 200;
pub const DEFAULT_VOLUME: u32 = 50;
/// Colour themes of the interface; the first one is the default. Their colours are in
/// `src/palettes.css` (and `src/flat.css` for the default one).
pub const PALETTES: [&str; 5] = ["default", "absolutely", "ayu", "catppuccin", "everforest"];
pub const ACCENT_COLORS: [&str; 7] = ["ink", "blue", "green", "red", "violet", "orange", "amber"];
/// Looks of the coloured icons (`src/color-icons.css`); the first one is the default.
pub const ICON_STYLES: [&str; 3] = ["duo", "vivid", "soft"];
pub const MIN_UI_SCALE: u32 = 80;
pub const MAX_UI_SCALE: u32 = 140;
pub const MAX_REMAP_KEYS: usize = 4;
/// Most characters that can be added to a key.
pub const MAX_CUSTOM_CHARS: usize = 12;
const MAX_CUSTOM_KEYS: usize = 200;
const MAX_LAYOUT_ID_LEN: usize = 32;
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
    pub snippets: SnippetsConfig,
    pub widgets: WidgetsConfig,
    pub color_picker: ColorPickerConfig,
}

/// Text expander: an abbreviation typed anywhere becomes a longer text.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SnippetsConfig {
    pub enabled: bool,
    pub trigger: Trigger,
    /// "Btw" gives a text that starts with a capital.
    pub follow_case: bool,
    /// Line breaks of a text are typed with Enter alone; otherwise with
    /// Shift+Enter, which does not send a message in a chat.
    pub plain_enter: bool,
    pub items: Vec<Snippet>,
    pub excluded_apps: Vec<String>,
}

impl Default for SnippetsConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            trigger: Trigger::Instant,
            follow_case: true,
            plain_enter: false,
            items: Vec::new(),
            // Password managers: nothing typed there is looked at.
            excluded_apps: DEFAULT_KEY_DISPLAY_EXCLUDED
                .iter()
                .map(|app| (*app).into())
                .collect(),
        }
    }
}

/// Left Alt + Left Shift + C.
const COLOR_HOTKEY: [u32; 3] = [0x38, 0x2A, 0x2E];

/// Colour picker: copies the colour of a point of the screen.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ColorPickerConfig {
    /// Its shortcut; the button of its page always works.
    pub enabled: bool,
    pub hotkey: Vec<u32>,
    pub format: ColorFormat,
    /// Last colours, as "#rrggbb", the latest first.
    pub recent: Vec<String>,
}

impl Default for ColorPickerConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            hotkey: COLOR_HOTKEY.into(),
            format: ColorFormat::default(),
            recent: Vec::new(),
        }
    }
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

#[cfg(not(target_os = "linux"))]
const DEFAULT_KEY_DISPLAY_EXCLUDED: &[&str] = &[
    "1password.exe",
    "bitwarden.exe",
    "keepass.exe",
    "keepassxc.exe",
];

#[cfg(target_os = "linux")]
const DEFAULT_KEY_DISPLAY_EXCLUDED: &[&str] = &["1password", "bitwarden", "keepass", "keepassxc"];

/// Legacy Windows default password-manager entries from pre-1.0.0 configs,
/// migrated to Linux executable names when sanitizing on Linux.
const LEGACY_WINDOWS_EXCLUDED_RENAMES: &[(&str, &str)] = &[
    ("1password.exe", "1password"),
    ("bitwarden.exe", "bitwarden"),
    ("keepass.exe", "keepass"),
    ("keepassxc.exe", "keepassxc"),
];

/// Search of the Start menu, excluded from the accents by default until version 2;
/// also dropped on Linux.
const LEGACY_WINDOWS_ONLY_EXCLUDED: &[&str] = &["searchhost.exe", "startmenuexperiencehost.exe"];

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
            excluded_apps: DEFAULT_KEY_DISPLAY_EXCLUDED
                .iter()
                .map(|app| (*app).into())
                .collect(),
        }
    }
}

/// "Low-end PC" profile: what a single button pauses or stops.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct MemoryConfig {
    /// Executable names, in lowercase.
    pub apps: Vec<String>,
    /// Identifiers from `memory::WINDOWS_SERVICES` (Windows) or `memory::LINUX_SERVICES` (Linux).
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
    /// Drives switched on or off by hand ("D:\\"), on Windows. The others follow
    /// `drive_by_default`.
    pub drives: BTreeMap<String, bool>,
    /// At startup, stay among the hidden icons; otherwise, show the search bar.
    pub minimized: bool,
    /// Open with the home screen; otherwise, the bar alone, which unfolds when
    /// the mouse moves.
    pub unfolded: bool,
    /// Engine of the web search row: an id of `websearch::ENGINES`, or `custom`.
    pub search_engine: String,
    /// Address template of the `custom` engine, with `{query}` in it.
    pub search_url: String,
    /// Plugins switched off, by id (`src/launcher/plugins.ts`).
    pub disabled_plugins: Vec<String>,
    /// Sites opened with a keyword: "yt cats".
    pub links: Vec<QuickLink>,
    /// Until 1.0.3, the animations of the launcher alone. Read once, then
    /// `GeneralConfig::animations`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub animations: Option<bool>,
    /// Keep the hidden window loaded: opens at once, at the cost of memory.
    pub keep_ready: bool,
    /// Rank first what is opened often. The counts stay on the computer.
    pub learn: bool,
    /// Also ask Everything, when it runs, for the files of the whole computer.
    /// Windows only.
    pub everything: bool,
    /// Show what is being played on the home screen, with its controls.
    pub media: bool,
    /// Look for the lyrics of what is played: its title and its artist are then
    /// sent to lrclib.net. Only once asked for.
    pub lyrics: bool,
    /// Show the usual folders on the home screen.
    pub folders_shown: bool,
}

impl LauncherConfig {
    /// Whether the files of a drive are searched. Without a choice of the user:
    /// the internal drives, except the one of the system, whose personal folders
    /// are already searched. Whoever listed their own folders gets only those.
    pub fn searches_drive(&self, path: &str, internal: bool, system: bool) -> bool {
        self.drives
            .get(&path.to_uppercase())
            .copied()
            .unwrap_or(internal && !system && self.folders.is_empty())
    }
}

/// Site opened from the launcher with a keyword.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct QuickLink {
    pub keyword: String,
    pub name: String,
    /// Address with `{query}` in it.
    pub url: String,
}

const MAX_LINKS: usize = 100;
const DEFAULT_LINKS: [(&str, &str, &str); 6] = [
    (
        "yt",
        "YouTube",
        "https://www.youtube.com/results?search_query={query}",
    ),
    (
        "w",
        "Wikipedia",
        "https://www.wikipedia.org/search-redirect.php?search={query}",
    ),
    (
        "def",
        "Wiktionary",
        "https://en.wiktionary.org/wiki/Special:Search?search={query}",
    ),
    ("gh", "GitHub", "https://github.com/search?q={query}"),
    (
        "map",
        "OpenStreetMap",
        "https://www.openstreetmap.org/search?query={query}",
    ),
    (
        "tr",
        "DeepL",
        "https://www.deepl.com/translator#auto/en/{query}",
    ),
];

impl Default for LauncherConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            hotkey: LAUNCHER_HOTKEY.into(),
            folders: Vec::new(),
            drives: BTreeMap::new(),
            minimized: true,
            unfolded: false,
            search_engine: crate::websearch::DEFAULT.into(),
            search_url: String::new(),
            disabled_plugins: Vec::new(),
            links: DEFAULT_LINKS
                .iter()
                .map(|(keyword, name, url)| QuickLink {
                    keyword: (*keyword).into(),
                    name: (*name).into(),
                    url: (*url).into(),
                })
                .collect(),
            animations: None,
            keep_ready: true,
            learn: true,
            everything: true,
            media: true,
            lyrics: false,
            folders_shown: true,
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
    /// Colour theme: a value of `PALETTES`.
    pub palette: String,
    /// Accent colour: a value of `ACCENT_COLORS`.
    pub accent: String,
    /// Look of the coloured icons: a value of `ICON_STYLES`.
    pub icons: String,
    /// Size of the settings content, as a percentage.
    pub ui_scale: u32,
    /// Springs of the windows, of the launcher and of the native drawings. The
    /// system can turn them off too.
    pub animations: bool,
    /// Show the window at launch; otherwise, only the icon appears.
    pub open_window_on_start: bool,
    /// Closing the settings window quits the application; otherwise, it stays
    /// among the hidden icons.
    pub quit_on_close: bool,
    /// The getting started tour is still to be shown: set on first launch only,
    /// so that an update does not bring it up.
    pub show_tour: bool,
}

/// Colours of the native drawings (accent popup, key display): the same values as the
/// tokens of the stylesheets, as `0xRRGGBB`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NativeColors {
    /// Panels and keycaps (`--lb-bg-surface`).
    pub surface: u32,
    /// Text (`--lb-ink-primary`).
    pub ink: u32,
    /// Secondary text (`--lb-ink-secondary`).
    pub secondary: u32,
    /// Outline (`--lb-line-strong`).
    pub line: u32,
    /// Accent of the theme, used when the accent chosen is the first swatch.
    pub accent: u32,
}

const DEFAULT_LIGHT: NativeColors = NativeColors {
    surface: 0xF3F4F6,
    ink: 0x1A1C20,
    secondary: 0x6B7078,
    line: 0xD9DCE1,
    accent: 0x1A1A1A,
};
const DEFAULT_DARK: NativeColors = NativeColors {
    surface: 0x161A21,
    ink: 0xC5C6C8,
    secondary: 0x84888B,
    line: 0x262A33,
    accent: 0xECECEA,
};

/// Colours of the named themes, light then dark (same values as `src/palettes.css`).
const THEMES: [(&str, NativeColors, NativeColors); 4] = [
    (
        "absolutely",
        NativeColors {
            surface: 0xF0EEE6,
            ink: 0x141413,
            secondary: 0x6B6A64,
            line: 0xD6D3C6,
            accent: 0xB5532F,
        },
        NativeColors {
            surface: 0x30302E,
            ink: 0xECE9E2,
            secondary: 0xA8A59B,
            line: 0x4A4945,
            accent: 0xD97757,
        },
    ),
    (
        "ayu",
        NativeColors {
            surface: 0xF3F4F5,
            ink: 0x5C6166,
            secondary: 0x6C6F74,
            line: 0xD5D8DC,
            accent: 0xB85008,
        },
        NativeColors {
            surface: 0x131721,
            ink: 0xBFBDB6,
            secondary: 0x8A9199,
            line: 0x2A303C,
            accent: 0xE6B450,
        },
    ),
    (
        "catppuccin",
        NativeColors {
            surface: 0xE6E9EF,
            ink: 0x4C4F69,
            secondary: 0x5C5F77,
            line: 0xBCC0CC,
            accent: 0x8839EF,
        },
        NativeColors {
            surface: 0x2A2B3C,
            ink: 0xCDD6F4,
            secondary: 0xA6ADC8,
            line: 0x45475A,
            accent: 0xCBA6F7,
        },
    ),
    (
        "everforest",
        NativeColors {
            surface: 0xF8F5E4,
            ink: 0x4B5961,
            secondary: 0x637076,
            line: 0xD8D9C2,
            accent: 0x657700,
        },
        NativeColors {
            surface: 0x343F44,
            ink: 0xD3C6AA,
            secondary: 0xA5B1A8,
            line: 0x475258,
            accent: 0xA7C080,
        },
    ),
];

impl GeneralConfig {
    /// Colours for the native drawings, with the accent that was chosen.
    pub fn native_colors(&self, dark: bool) -> NativeColors {
        let mut colors = THEMES
            .iter()
            .find(|(name, ..)| *name == self.palette)
            .map(|(_, light, night)| if dark { *night } else { *light })
            .unwrap_or(if dark { DEFAULT_DARK } else { DEFAULT_LIGHT });
        let chosen = match (self.accent.as_str(), dark) {
            ("blue", false) => 0x2563EB,
            ("blue", true) => 0x6EA8FE,
            ("green", false) => 0x15803D,
            ("green", true) => 0x4ADE80,
            ("red", false) => 0xDC2626,
            ("red", true) => 0xF87171,
            ("violet", false) => 0x7C3AED,
            ("violet", true) => 0xA78BFA,
            ("orange", false) => 0xC2410C,
            ("orange", true) => 0xFB923C,
            ("amber", false) => 0xA16207,
            ("amber", true) => 0xFBBF24,
            _ => colors.accent,
        };
        colors.accent = chosen;
        colors
    }
}

impl Default for GeneralConfig {
    fn default() -> Self {
        Self {
            language: crate::locale::AUTO.into(),
            theme: Theme::Auto,
            palette: PALETTES[0].into(),
            accent: ACCENT_COLORS[0].into(),
            icons: ICON_STYLES[0].into(),
            ui_scale: 100,
            animations: true,
            open_window_on_start: false,
            quit_on_close: false,
            show_tour: false,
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
    /// Keyboard layout ("0409040C" on Windows, "us" / "fr" on Linux); empty: all of them.
    pub layout: String,
}

impl Default for AccentsConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            hold_ms: DEFAULT_HOLD_MS,
            languages: vec!["fr".into(), "ext".into()],
            // These system windows come on top of ours on Windows.
            excluded_apps: Vec::new(),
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
                .find(|entry| entry.key == key && entry.layout.eq_ignore_ascii_case(wanted))
        };
        if !layout.is_empty()
            && let Some(entry) = find(layout)
        {
            return entry.chars.chars().collect();
        }
        find("")
            .map(|entry| entry.chars.chars().collect())
            .unwrap_or_default()
    }
}

impl Config {
    /// The same settings with every feature switched off, for the time a
    /// required update is pending. The saved settings are not touched.
    pub fn suspended(&self) -> Self {
        let mut config = self.clone();
        config.accents.enabled = false;
        config.sound.enabled = false;
        config.remap.enabled = false;
        // The Linux engine loads the rules whatever the switch says.
        config.remap.rules.clear();
        config.key_display.enabled = false;
        config.snippets.enabled = false;
        config.clipboard.enabled = false;
        config.launcher.enabled = false;
        config.hot_coffee.enabled = false;
        config.color_picker.enabled = false;
        config.widgets.enabled = false;
        config
    }

    /// The same settings without the modules that the administration turned off.
    /// The saved settings are not touched: they come back with the module.
    pub fn without(&self, hidden: &[String]) -> Self {
        let mut config = self.clone();
        for module in hidden {
            match module.as_str() {
                "accents" => config.accents.enabled = false,
                "sounds" => config.sound.enabled = false,
                "remap" => {
                    config.remap.enabled = false;
                    // The Linux engine loads the rules whatever the switch says.
                    config.remap.rules.clear();
                }
                "keydisplay" => config.key_display.enabled = false,
                "snippets" => config.snippets.enabled = false,
                "clipboard" => config.clipboard.enabled = false,
                "launcher" => config.launcher.enabled = false,
                "hotcoffee" => config.hot_coffee.enabled = false,
                "widgets" => config.widgets.enabled = false,
                "capsule" => config.widgets.capsule.enabled = false,
                "player" => config.widgets.player.enabled = false,
                "colorpicker" => config.color_picker.enabled = false,
                // Nothing of theirs runs by itself: only their page goes.
                _ => {}
            }
        }
        config
    }

    /// Brings read or received values back within their bounds.
    pub fn sanitized(mut self) -> Self {
        // Once only: the user can still exclude them again.
        if self.version < 2 {
            self.accents.excluded_apps.retain(|app| {
                !LEGACY_WINDOWS_ONLY_EXCLUDED.contains(&app.trim().to_lowercase().as_str())
            });
        }
        if self.version < 3 {
            self.launcher.keep_ready = true;
        }
        if self.version < 4 && self.general.icons == "vivid" {
            self.general.icons = ICON_STYLES[0].into();
        }
        self.version = CONFIG_VERSION;
        let language = &mut self.general.language;
        if !crate::locale::SUPPORTED.contains(&language.as_str()) {
            *language = crate::locale::AUTO.into();
        }

        let general = &mut self.general;
        if let Some(animations) = self.launcher.animations.take() {
            general.animations = animations;
        }
        if !PALETTES.contains(&general.palette.as_str()) {
            general.palette = PALETTES[0].into();
        }
        if !ACCENT_COLORS.contains(&general.accent.as_str()) {
            general.accent = ACCENT_COLORS[0].into();
        }
        if !ICON_STYLES.contains(&general.icons.as_str()) {
            general.icons = ICON_STYLES[0].into();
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

        accents.excluded_apps = clean_excluded_apps(&accents.excluded_apps);
        accents.custom = clean_custom(&accents.custom);

        let sound = &mut self.sound;
        sound.volume = sound.volume.min(100);
        if !crate::sounds::exists(&sound.sound) {
            sound.sound = crate::sounds::DEFAULT_SOUND.into();
        }
        sound.excluded_apps = clean_excluded_apps(&sound.excluded_apps);

        if !crate::keys::is_hotkey(&self.clipboard.hotkey) {
            self.clipboard.hotkey = CLIPBOARD_HOTKEY.into();
        }
        self.clipboard.max_items = self.clipboard.max_items.clamp(5, 200);
        let picker = &mut self.color_picker;
        if !crate::keys::is_hotkey(&picker.hotkey) {
            picker.hotkey = COLOR_HOTKEY.into();
        }
        picker.recent.retain(|color| crate::colors::is_hex(color));
        picker.recent.truncate(crate::colors::MAX_RECENT);
        // The Windows key alone opens the launcher, in place of the Start menu.
        let lone_win = cfg!(windows) && self.launcher.hotkey == crate::keys::LONE_WIN;
        if !lone_win && !crate::keys::is_hotkey(&self.launcher.hotkey) {
            self.launcher.hotkey = LAUNCHER_HOTKEY.into();
        }
        self.launcher
            .folders
            .retain(|folder| !folder.trim().is_empty());
        self.launcher.drives = std::mem::take(&mut self.launcher.drives)
            .into_iter()
            .map(|(drive, on)| (drive.to_uppercase(), on))
            .filter(|(drive, _)| matches!(drive.as_bytes(), [b'A'..=b'Z', b':', b'\\']))
            .collect();
        if !crate::websearch::is_engine(&self.launcher.search_engine) {
            self.launcher.search_engine = crate::websearch::DEFAULT.into();
        }
        self.launcher.search_url = self.launcher.search_url.trim().to_string();

        self.launcher.links = clean_links(&self.launcher.links);
        let plugins = &mut self.launcher.disabled_plugins;
        plugins.retain(|id| !id.is_empty() && id.len() <= 32);
        plugins.sort();
        plugins.dedup();

        self.snippets.items = crate::snippets::clean(&self.snippets.items);
        // The Linux engine watches the keys without holding them back: Tab and Enter
        // would also reach the program.
        if cfg!(target_os = "linux") && self.snippets.trigger == Trigger::Suggest {
            self.snippets.trigger = Trigger::Delimiter;
        }
        self.snippets.excluded_apps = clean_excluded_apps(&self.snippets.excluded_apps);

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
        display.excluded_apps = clean_excluded_apps(&display.excluded_apps);

        self.widgets.sanitize();

        self.memory.apps = clean_apps(&self.memory.apps);
        let chosen = std::mem::take(&mut self.memory.services);
        #[cfg(target_os = "linux")]
        let offered = crate::memory::LINUX_SERVICES;
        #[cfg(not(target_os = "linux"))]
        let offered = crate::memory::WINDOWS_SERVICES;
        self.memory.services = offered
            .iter()
            .filter(|group| chosen.iter().any(|id| id == group.id))
            .map(|group| group.id.to_string())
            .collect();
        self
    }
}

/// Normalizes a keyboard layout identifier:
/// - Empty: applies to all layouts.
/// - 8-char ASCII hex (Windows HKL, e.g. `"0409040C"`): uppercased.
/// - Linux XKB layout ID (ASCII alphanumeric plus `-` / `_`, up to 32 chars): lowercased.
/// - Invalid values: cleared to `""` (all layouts).
fn clean_layout_id(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > MAX_LAYOUT_ID_LEN {
        return String::new();
    }
    if trimmed.len() == 8 && trimmed.chars().all(|c| c.is_ascii_hexdigit()) {
        return trimmed.to_ascii_uppercase();
    }
    let valid_xkb = trimmed
        .bytes()
        .next()
        .is_some_and(|b| b.is_ascii_alphanumeric())
        && trimmed
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    if valid_xkb {
        trimmed.to_ascii_lowercase()
    } else {
        String::new()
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
        let layout = clean_layout_id(&entry.layout);
        // Only character keys, without the extended prefix.
        let usable = (1..=0xFF).contains(&entry.key) && !crate::keys::is_modifier(entry.key);
        let known = kept
            .iter()
            .any(|other| other.key == entry.key && other.layout.eq_ignore_ascii_case(&layout));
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

/// A keyword in one word, unique, and an address that search words can complete.
fn clean_links(list: &[QuickLink]) -> Vec<QuickLink> {
    let mut kept: Vec<QuickLink> = Vec::new();
    for link in list {
        let keyword: String = link
            .keyword
            .chars()
            .filter(|c| !c.is_whitespace())
            .take(16)
            .collect::<String>()
            .to_lowercase();
        let url = link.url.trim().to_string();
        let name = link.name.trim().chars().take(60).collect();
        let known = kept.iter().any(|other| other.keyword == keyword);
        let usable = !keyword.is_empty() && crate::websearch::valid_template(&url);
        if usable && !known && kept.len() < MAX_LINKS {
            kept.push(QuickLink { keyword, name, url });
        }
    }
    kept
}

/// Executable names in lowercase, without blanks or duplicates, migrating legacy
/// Windows default entries on Linux.
fn clean_excluded_apps(list: &[String]) -> Vec<String> {
    clean_excluded_apps_for_platform(list, cfg!(target_os = "linux"))
}

fn clean_excluded_apps_for_platform(list: &[String], is_linux: bool) -> Vec<String> {
    let mut apps: Vec<String> = Vec::new();
    for app in list {
        let mut app = app.trim().to_lowercase();
        if app.is_empty() {
            continue;
        }
        if is_linux {
            if LEGACY_WINDOWS_ONLY_EXCLUDED.contains(&app.as_str()) {
                continue;
            }
            if let Some((_, linux_name)) = LEGACY_WINDOWS_EXCLUDED_RENAMES
                .iter()
                .find(|(win_name, _)| *win_name == app.as_str())
            {
                app = (*linux_name).to_string();
            }
        }
        if !apps.contains(&app) {
            apps.push(app);
        }
    }
    apps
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
    fn suspending_switches_every_feature_off_and_keeps_the_rest() {
        let mut config = Config::default();
        config.accents.enabled = true;
        config.remap.enabled = true;
        config.remap.rules = vec![RemapRule {
            from: 0x3A,
            to: vec![0x1D],
        }];
        config.hot_coffee.enabled = true;
        config.general.language = "fr".into();
        let off = config.suspended();
        assert!(!off.accents.enabled && !off.remap.enabled && !off.hot_coffee.enabled);
        assert!(!off.launcher.enabled && !off.clipboard.enabled);
        assert!(off.remap.rules.is_empty());
        assert_eq!(off.general, config.general);
        assert_eq!(off.launcher.hotkey, config.launcher.hotkey);
        // The settings themselves are left as they were.
        assert!(config.accents.enabled && config.remap.rules.len() == 1);
    }

    #[test]
    fn a_module_turned_off_from_the_administration_leaves_the_others_alone() {
        let mut config = Config::default();
        config.accents.enabled = true;
        config.launcher.enabled = true;
        config.key_display.enabled = true;
        let hidden = ["keydisplay", "keytest", "unknown"].map(String::from);
        let left = config.without(&hidden);
        assert!(!left.key_display.enabled);
        assert!(left.accents.enabled && left.launcher.enabled);
        assert!(config.key_display.enabled);
        assert_eq!(config.without(&[]), config);
    }

    #[test]
    fn the_search_engine_is_kept_to_a_known_choice() {
        let config: Config =
            serde_json::from_str(r#"{"launcher":{"searchEngine":"nope"}}"#).unwrap();
        assert_eq!(config.sanitized().launcher.search_engine, "google");
        let config: Config = serde_json::from_str(
            r#"{"launcher":{"searchEngine":"custom","searchUrl":" https://e.org/?q={query} "}}"#,
        )
        .unwrap();
        let launcher = config.sanitized().launcher;
        assert_eq!(launcher.search_engine, "custom");
        assert_eq!(launcher.search_url, "https://e.org/?q={query}");
        // An old configuration has neither field.
        let config: Config = serde_json::from_str(r#"{"launcher":{"enabled":true}}"#).unwrap();
        assert_eq!(config.launcher.search_engine, "google");
    }

    #[test]
    fn quick_links_and_snippets_are_cleaned() {
        let config: Config = serde_json::from_str(
            r#"{"launcher":{"disabledPlugins":["units","units",""],"links":[
                {"keyword":" Y T ","name":" You ","url":"https://e.org/?q={query}"},
                {"keyword":"yt","name":"again","url":"https://e.org/?q={query}"},
                {"keyword":"x","name":"unsafe","url":"javascript:alert({query})"}]},
              "snippets":{"trigger":"delimiter","items":[
                {"abbreviation":"a","text":"b"},{"abbreviation":"a","text":"c"}]}}"#,
        )
        .unwrap();
        let config = config.sanitized();
        assert_eq!(config.launcher.disabled_plugins, ["units"]);
        assert_eq!(config.launcher.links.len(), 1);
        assert_eq!(config.launcher.links[0].keyword, "yt");
        assert_eq!(config.launcher.links[0].name, "You");
        assert_eq!(config.snippets.trigger, Trigger::Delimiter);
        assert_eq!(config.snippets.items.len(), 1);
        assert!(!config.snippets.enabled);
    }

    #[test]
    fn default_links_are_usable() {
        let links = LauncherConfig::default().links;
        assert_eq!(clean_links(&links), links);
        assert_eq!(links.len(), DEFAULT_LINKS.len());
    }

    #[test]
    fn an_old_style_setting_is_ignored_and_the_palette_is_kept_in_bounds() {
        let config: Config =
            serde_json::from_str(r#"{"general":{"style":"sketch","palette":"nope"}}"#).unwrap();
        assert_eq!(config.sanitized().general.palette, PALETTES[0]);
        let config: Config =
            serde_json::from_str(r#"{"general":{"palette":"catppuccin"}}"#).unwrap();
        assert_eq!(config.sanitized().general.palette, "catppuccin");
    }

    /// The native drawings repeat the values of `src/palettes.css`.
    #[test]
    fn native_colors_match_the_stylesheet() {
        let css = include_str!("../../../../src/palettes.css").to_lowercase();
        let hex = |value: u32| format!("#{value:06x}");
        for (name, light, dark) in THEMES {
            assert!(PALETTES.contains(&name), "{name} is not in PALETTES");
            for (colors, selector) in [
                (light, format!(":root[data-palette=\"{name}\"] {{")),
                (dark, format!(":root.dark[data-palette=\"{name}\"] {{")),
            ] {
                let start = css.find(&selector).unwrap_or_else(|| panic!("{selector}"));
                let block = &css[start..start + css[start..].find('}').unwrap()];
                for (token, value) in [
                    ("--lb-bg-surface", colors.surface),
                    ("--lb-ink-primary", colors.ink),
                    ("--lb-ink-secondary", colors.secondary),
                    ("--lb-line-strong", colors.line),
                    ("--accent-ink", colors.accent),
                ] {
                    let wanted = format!("{token}: {};", hex(value));
                    assert!(block.contains(&wanted), "{selector} lacks {wanted}");
                }
            }
        }
        assert_eq!(THEMES.len() + 1, PALETTES.len());
    }

    #[test]
    fn the_first_swatch_follows_the_theme_and_other_accents_do_not() {
        let mut general = GeneralConfig {
            palette: "catppuccin".into(),
            ..GeneralConfig::default()
        };
        assert_eq!(general.native_colors(true).accent, 0xCBA6F7);
        general.accent = "blue".into();
        assert_eq!(general.native_colors(true).accent, 0x6EA8FE);
        assert_eq!(general.native_colors(false).surface, 0xE6E9EF);
    }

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
        assert_eq!(accents.custom[1].layout, "0409040C");
        assert_eq!(accents.custom_chars(3, "040C040C"), ['@', '#']);
        assert_eq!(accents.custom_chars(3, "0409040C"), ['<', '>']);
        assert_eq!(accents.custom_chars(3, "0409040c"), ['<', '>']);
        assert!(accents.custom_chars(4, "0409040C").is_empty());
    }

    #[test]
    fn custom_keys_preserve_linux_xkb_layouts_and_match_case_insensitively() {
        let json = r#"{"accents":{"custom":[
            {"key":3,"chars":"*","layout":""},
            {"key":3,"chars":"@","layout":"us"},
            {"key":3,"chars":"£","layout":"gb"},
            {"key":3,"chars":"€","layout":"fr"},
            {"key":3,"chars":"§","layout":"DE"},
            {"key":3,"chars":"!","layout":"de"},
            {"key":3,"chars":"؟","layout":"ara"},
            {"key":3,"chars":"~","layout":"us-intl"},
            {"key":3,"chars":"œ","layout":"fr_oss"},
            {"key":5,"chars":"x","layout":"bad layout"},
            {"key":6,"chars":"y","layout":"../evil"},
            {"key":7,"chars":"z","layout":"-leading"},
            {"key":8,"chars":"w","layout":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"}]}}"#;
        let accents = serde_json::from_str::<Config>(json)
            .unwrap()
            .sanitized()
            .accents;

        // "DE" normalizes to "de", so the duplicate "de" entry is dropped.
        let layouts_for_3: Vec<&str> = accents
            .custom
            .iter()
            .filter(|e| e.key == 3)
            .map(|e| e.layout.as_str())
            .collect();
        assert_eq!(
            layouts_for_3,
            ["", "us", "gb", "fr", "de", "ara", "us-intl", "fr_oss"]
        );

        assert_eq!(accents.custom_chars(3, "us"), ['@']);
        assert_eq!(accents.custom_chars(3, "US"), ['@']);
        assert_eq!(accents.custom_chars(3, "gb"), ['£']);
        assert_eq!(accents.custom_chars(3, "fr"), ['€']);
        assert_eq!(accents.custom_chars(3, "de"), ['§']);
        assert_eq!(accents.custom_chars(3, "DE"), ['§']);
        assert_eq!(accents.custom_chars(3, "ara"), ['؟']);
        assert_eq!(accents.custom_chars(3, "us-intl"), ['~']);
        assert_eq!(accents.custom_chars(3, "fr_oss"), ['œ']);
        // Unmatched layout falls back to the global ("") entry.
        assert_eq!(accents.custom_chars(3, "it"), ['*']);
        assert_eq!(accents.custom_chars(3, ""), ['*']);

        // Invalid layout strings are cleared to "" (all layouts).
        for key in [5, 6, 7, 8] {
            let entry = accents.custom.iter().find(|e| e.key == key).unwrap();
            assert_eq!(
                entry.layout, "",
                "expected invalid layout cleared for key {key}"
            );
        }

        // Unsanitized mixed-case layout entries still match case-insensitively.
        let mut raw = AccentsConfig::default();
        raw.custom.push(CustomKey {
            key: 30,
            chars: "ä".into(),
            layout: "DE".into(),
        });
        assert_eq!(raw.custom_chars(30, "de"), ['ä']);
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
    fn default_excluded_apps_match_platform() {
        let config = Config::default();
        if cfg!(target_os = "linux") {
            assert!(
                config
                    .key_display
                    .excluded_apps
                    .iter()
                    .all(|app| !app.ends_with(".exe"))
            );
        } else {
            assert!(
                config
                    .key_display
                    .excluded_apps
                    .iter()
                    .any(|app| app == "keepassxc.exe")
            );
        }
        assert!(config.accents.excluded_apps.is_empty());
    }

    #[test]
    fn the_start_menu_is_no_longer_excluded_from_the_accents() {
        let read = |version: u32| {
            let json = format!(
                r#"{{"version": {version}, "accents": {{"excludedApps":
                ["SearchHost.exe", "startmenuexperiencehost.exe", "game.exe"]}}}}"#
            );
            let config = serde_json::from_str::<Config>(&json).unwrap().sanitized();
            assert_eq!(config.version, CONFIG_VERSION);
            config.accents.excluded_apps
        };
        assert_eq!(read(1), ["game.exe"]);
        // Excluded again by the user.
        if cfg!(windows) {
            assert_eq!(read(2).len(), 3);
        }
        assert!(Config::default().accents.excluded_apps.is_empty());
    }

    #[test]
    fn the_launcher_is_kept_ready_unless_asked_not_to() {
        let read = |version: u32| {
            let json = format!(r#"{{"version": {version}, "launcher": {{"keepReady": false}}}}"#);
            serde_json::from_str::<Config>(&json)
                .unwrap()
                .sanitized()
                .launcher
                .keep_ready
        };
        assert!(Config::default().launcher.keep_ready);
        // It was off for everyone.
        assert!(read(2));
        assert!(!read(3));
    }

    #[test]
    fn internal_drives_are_searched_unless_switched_off() {
        let mut launcher = LauncherConfig::default();
        assert!(launcher.searches_drive(r"D:\", true, false));
        assert!(!launcher.searches_drive(r"C:\", true, true));
        assert!(!launcher.searches_drive(r"E:\", false, false));
        launcher.drives = [("D:\\".into(), false), ("E:\\".into(), true)].into();
        assert!(!launcher.searches_drive(r"d:\", true, false));
        assert!(launcher.searches_drive(r"E:\", false, false));
        launcher = LauncherConfig {
            folders: vec!["C:\\Work".into()],
            ..Default::default()
        };
        assert!(!launcher.searches_drive(r"D:\", true, false));

        let json = r#"{"launcher": {"drives": {"d:\\": false, "D:\\Work": true, "nas": true}}}"#;
        let config = serde_json::from_str::<Config>(json).unwrap().sanitized();
        assert_eq!(config.launcher.drives, [("D:\\".into(), false)].into());
    }

    #[test]
    fn the_animations_of_the_launcher_become_those_of_the_application() {
        let read = |text: &str| serde_json::from_str::<Config>(text).unwrap().sanitized();
        let old = read(r#"{"launcher": {"animations": false}}"#);
        assert!(!old.general.animations);
        // Written once in its new place, and no longer in the old one.
        let written = serde_json::to_string(&old).unwrap();
        assert_eq!(written.matches("\"animations\"").count(), 1);
        assert_eq!(read(&written), old);
        assert!(read("{}").general.animations);
        assert!(!read("{}").launcher.lyrics);
    }

    #[test]
    fn legacy_windows_excluded_apps_migrate_on_linux_and_stay_intact_on_windows() {
        let legacy_accents = vec![
            "SearchHost.exe".into(),
            "startmenuexperiencehost.exe".into(),
            "firefox".into(),
            "proton-game.exe".into(),
        ];
        assert_eq!(
            clean_excluded_apps_for_platform(&legacy_accents, true),
            ["firefox", "proton-game.exe"]
        );
        assert_eq!(
            clean_excluded_apps_for_platform(&legacy_accents, false),
            [
                "searchhost.exe",
                "startmenuexperiencehost.exe",
                "firefox",
                "proton-game.exe",
            ]
        );

        let legacy_pw = vec![
            "1Password.exe".into(),
            "bitwarden.exe".into(),
            "keepass.exe".into(),
            "keepassxc.exe".into(),
            "keepassxc".into(),
            "alacritty".into(),
            "custom.exe".into(),
        ];
        assert_eq!(
            clean_excluded_apps_for_platform(&legacy_pw, true),
            [
                "1password",
                "bitwarden",
                "keepass",
                "keepassxc",
                "alacritty",
                "custom.exe",
            ]
        );
        assert_eq!(
            clean_excluded_apps_for_platform(&legacy_pw, false),
            [
                "1password.exe",
                "bitwarden.exe",
                "keepass.exe",
                "keepassxc.exe",
                "keepassxc",
                "alacritty",
                "custom.exe",
            ]
        );
    }

    #[test]
    fn upgrade_from_030_config_migrates_all_excluded_app_lists_on_linux() {
        let json = r#"{
            "version": 1,
            "accents": {
                "excludedApps": ["searchhost.exe", "startmenuexperiencehost.exe", "firefox"]
            },
            "keyDisplay": {
                "excludedApps": ["1password.exe", "bitwarden.exe", "keepass.exe", "keepassxc.exe"]
            },
            "snippets": {
                "excludedApps": ["1password.exe", "bitwarden.exe", "keepass.exe", "keepassxc.exe"]
            },
            "sound": {
                "excludedApps": ["keepassxc.exe", "searchhost.exe", "vlc"]
            }
        }"#;
        let config = serde_json::from_str::<Config>(json).unwrap().sanitized();
        if cfg!(target_os = "linux") {
            assert_eq!(config.accents.excluded_apps, ["firefox"]);
            assert_eq!(
                config.key_display.excluded_apps,
                ["1password", "bitwarden", "keepass", "keepassxc"]
            );
            assert_eq!(
                config.snippets.excluded_apps,
                ["1password", "bitwarden", "keepass", "keepassxc"]
            );
            assert_eq!(config.sound.excluded_apps, ["keepassxc", "vlc"]);
        } else {
            // The Start menu is no longer left out; the choice of the user stays.
            assert_eq!(config.accents.excluded_apps, ["firefox"]);
            assert_eq!(
                config.key_display.excluded_apps,
                [
                    "1password.exe",
                    "bitwarden.exe",
                    "keepass.exe",
                    "keepassxc.exe"
                ]
            );
            assert_eq!(
                config.snippets.excluded_apps,
                [
                    "1password.exe",
                    "bitwarden.exe",
                    "keepass.exe",
                    "keepassxc.exe"
                ]
            );
            assert_eq!(
                config.sound.excluded_apps,
                ["keepassxc.exe", "searchhost.exe", "vlc"]
            );
        }
    }

    #[test]
    fn memory_services_are_sanitized_for_the_current_platform() {
        let mut config = Config::default();
        config.memory.services = vec![
            "xbox".into(),
            "maps".into(),
            "preload".into(),
            "search".into(),
            "printing".into(),
            "unknown".into(),
        ];
        let config = config.sanitized();
        if cfg!(target_os = "linux") {
            assert_eq!(config.memory.services, ["search", "printing"]);
        } else {
            assert_eq!(
                config.memory.services,
                ["search", "preload", "printing", "xbox", "maps"]
            );
        }
    }
}
