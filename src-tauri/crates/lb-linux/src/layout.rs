//! Keyboard layout enumeration, evdev <-> scancode translation, and
//! scancode -> character mapping on Linux (both X11 and pure Wayland).

use std::env;
use std::process::Command;

use crate::desktop;

/// Installed keyboard layout, matching `lb_win::Layout`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    pub id: String,
    pub locale: String,
    pub sample: String,
}

/// Maps a Linux kernel `evdev` key code (`KEY_*`) to a `lb_core::keys`
/// scancode identifier.
pub fn evdev_to_scancode(code: u16) -> Option<u32> {
    let id = match code {
        1..=68 | 71..=83 | 86..=88 => u32::from(code),
        69 => 0x145,                               // Num Lock
        70 => 0x46,                                // Scroll Lock
        96 => 0x11C,                               // Keypad Enter
        97 => 0x11D,                               // Right Ctrl
        98 => 0x135,                               // Keypad /
        99 => 0x137,                               // Print Screen
        100 => 0x138,                              // Right Alt (AltGr)
        102 => 0x147,                              // Home
        103 => 0x148,                              // Up
        104 => 0x149,                              // Page Up
        105 => 0x14B,                              // Left
        106 => 0x14D,                              // Right
        107 => 0x14F,                              // End
        108 => 0x150,                              // Down
        109 => 0x151,                              // Page Down
        110 => 0x152,                              // Insert
        111 => 0x153,                              // Delete
        113 => 0x120,                              // Mute
        114 => 0x12E,                              // Volume Down
        115 => 0x130,                              // Volume Up
        119 => 0x45,                               // Pause
        125 => 0x15B,                              // Left Super
        126 => 0x15C,                              // Right Super
        127 => 0x15D,                              // Menu
        163 => 0x119,                              // Next Song
        164 => 0x122,                              // Play/Pause
        165 => 0x110,                              // Previous Song
        166 => 0x124,                              // Stop
        183..=190 => 0x64 + u32::from(code - 183), // F13..F20
        191..=194 => 0x6C + u32::from(code - 191), // F21..F24
        _ => return None,
    };
    Some(id)
}

/// Maps a `lb_core::keys` scancode identifier to a Linux kernel `evdev` code.
pub fn scancode_to_evdev(id: u32) -> Option<u16> {
    let code = match id {
        0x01..=0x44 | 0x47..=0x53 | 0x56..=0x58 => id,
        0x45 => 119,
        0x46 => 70,
        0x64..=0x6B => 183 + (id - 0x64),
        0x6C..=0x6F => 191 + (id - 0x6C),
        0x110 | 0x2B1 => 165,
        0x119 | 0x2B0 => 163,
        0x11C => 96,
        0x11D => 97,
        0x120 | 0x2AD => 113,
        0x122 | 0x2B3 => 164,
        0x124 | 0x2B2 => 166,
        0x12E | 0x2AE => 114,
        0x130 | 0x2AF => 115,
        0x135 => 98,
        0x137 => 99,
        0x138 => 100,
        0x145 => 69,
        0x147 => 102,
        0x148 => 103,
        0x149 => 104,
        0x14B => 105,
        0x14D => 106,
        0x14F => 107,
        0x150 => 108,
        0x151 => 109,
        0x152 => 110,
        0x153 => 111,
        0x15B => 125,
        0x15C => 126,
        0x15D => 127,
        _ => return None,
    };
    u16::try_from(code).ok()
}

fn is_bcp47_primary_subtag(tag: &str) -> bool {
    (2..=3).contains(&tag.len()) && tag.bytes().all(|b| b.is_ascii_alphabetic())
}

fn layout_info(code: &str) -> Layout {
    let base = code.split('+').next().unwrap_or(code).trim().to_lowercase();
    let primary = base.split(['-', '_', '(']).next().unwrap_or(base.as_str());
    let (locale, sample) = match primary {
        "fr" => ("fr", "azerty"),
        "be" => ("fr-BE", "azerty"),
        "ca" => ("fr-CA", "qwerty"),
        "de" => ("de", "qwertz"),
        "at" => ("de-AT", "qwertz"),
        "ch" => ("de-CH", "qwertz"),
        "es" => ("es", "qwerty"),
        "latam" => ("es-419", "qwerty"),
        "pt" => ("pt", "qwerty"),
        "br" => ("pt-BR", "qwerty"),
        "it" => ("it", "qwerty"),
        "pl" => ("pl", "qwerty"),
        "cz" => ("cs", "qwertz"),
        "gb" | "uk" => ("en-GB", "qwerty"),
        "us" => ("en-US", "qwerty"),
        "ie" => ("en-IE", "qwerty"),
        "ara" | "ar" => ("ar", "ضصثقفغ"),
        "ru" => ("ru", "йцукен"),
        "ua" => ("uk", "йцукен"),
        "by" => ("be", "йцукен"),
        "kz" => ("kk", "йцукен"),
        "dk" => ("da", "qwerty"),
        "se" => ("sv", "qwerty"),
        "no" => ("nb", "qwerty"),
        "gr" => ("el", "qwerty"),
        "il" => ("he", "qwerty"),
        "jp" => ("ja", "qwerty"),
        "kr" => ("ko", "qwerty"),
        "cn" => ("zh", "qwerty"),
        "ir" => ("fa", "qwerty"),
        "ee" => ("et", "qwerty"),
        "si" => ("sl", "qwertz"),
        "rs" => ("sr", "qwertz"),
        "sk" => ("sk", "qwertz"),
        "hu" => ("hu", "qwertz"),
        "hr" => ("hr", "qwertz"),
        "al" => ("sq", "qwerty"),
        "am" => ("hy", "qwerty"),
        "ge" => ("ka", "qwerty"),
        "bd" => ("bn", "qwerty"),
        "pk" => ("ur", "qwerty"),
        "vn" => ("vi", "qwerty"),
        "ph" => ("fil", "qwerty"),
        other if is_bcp47_primary_subtag(other) => (other, "qwerty"),
        _ => ("und", "qwerty"),
    };
    let locale = locale.to_string();
    Layout {
        id: base,
        locale,
        sample: sample.to_string(),
    }
}

fn parse_layout_list(raw: &str) -> Vec<Layout> {
    let mut out = Vec::new();
    for item in raw.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        let layout = layout_info(item);
        if !out.iter().any(|existing: &Layout| existing.id == layout.id) {
            out.push(layout);
        }
    }
    out
}

fn parse_setxkbmap_query(text: &str) -> Vec<Layout> {
    text.lines()
        .find_map(|line| line.strip_prefix("layout:"))
        .map(parse_layout_list)
        .unwrap_or_default()
}

fn parse_localectl_status(text: &str) -> Vec<Layout> {
    text.lines()
        .find_map(|line| line.trim().strip_prefix("X11 Layout:"))
        .map(parse_layout_list)
        .unwrap_or_default()
}

/// Enumerates installed / configured keyboard layouts on X11 and Wayland.
pub fn layouts() -> Vec<Layout> {
    if let Ok(output) = Command::new("setxkbmap").arg("-query").output()
        && output.status.success()
    {
        let found = parse_setxkbmap_query(&String::from_utf8_lossy(&output.stdout));
        if !found.is_empty() {
            return found;
        }
    }
    if let Ok(output) = Command::new("localectl").arg("status").output()
        && output.status.success()
    {
        let found = parse_localectl_status(&String::from_utf8_lossy(&output.stdout));
        if !found.is_empty() {
            return found;
        }
    }
    if let Ok(env_layouts) = env::var("XKB_DEFAULT_LAYOUT") {
        let found = parse_layout_list(&env_layouts);
        if !found.is_empty() {
            return found;
        }
    }
    vec![layout_info("us")]
}

/// Active primary layout ID (e.g. `"us"`, `"fr"`, `"de"`).
pub fn active_layout_id() -> String {
    layouts()
        .into_iter()
        .next()
        .map_or_else(|| "us".into(), |l| l.id)
}

/// Fallback character map when X11 `get_keyboard_mapping` is unavailable
/// (e.g. pure Wayland without XWayland).
pub fn fallback_char(scancode: u32, layout_id: &str) -> Option<char> {
    let ch = match (layout_id, scancode) {
        // AZERTY (fr)
        ("fr", 0x10) => 'a',
        ("fr", 0x11) => 'z',
        ("fr", 0x1E) => 'q',
        ("fr", 0x27) => 'm',
        ("fr", 0x2C) => 'w',
        ("fr", 0x32) => ',',
        // QWERTZ (de / cz)
        ("de" | "cz", 0x15) => 'z',
        ("de" | "cz", 0x2C) => 'y',
        // Standard QWERTY base
        (_, 0x02) => '1',
        (_, 0x03) => '2',
        (_, 0x04) => '3',
        (_, 0x05) => '4',
        (_, 0x06) => '5',
        (_, 0x07) => '6',
        (_, 0x08) => '7',
        (_, 0x09) => '8',
        (_, 0x0A) => '9',
        (_, 0x0B) => '0',
        (_, 0x0C) => '-',
        (_, 0x0D) => '=',
        (_, 0x10) => 'q',
        (_, 0x11) => 'w',
        (_, 0x12) => 'e',
        (_, 0x13) => 'r',
        (_, 0x14) => 't',
        (_, 0x15) => 'y',
        (_, 0x16) => 'u',
        (_, 0x17) => 'i',
        (_, 0x18) => 'o',
        (_, 0x19) => 'p',
        (_, 0x1A) => '[',
        (_, 0x1B) => ']',
        (_, 0x1E) => 'a',
        (_, 0x1F) => 's',
        (_, 0x20) => 'd',
        (_, 0x21) => 'f',
        (_, 0x22) => 'g',
        (_, 0x23) => 'h',
        (_, 0x24) => 'j',
        (_, 0x25) => 'k',
        (_, 0x26) => 'l',
        (_, 0x27) => ';',
        (_, 0x28) => '\'',
        (_, 0x29) => '`',
        (_, 0x2B) => '\\',
        (_, 0x2C) => 'z',
        (_, 0x2D) => 'x',
        (_, 0x2E) => 'c',
        (_, 0x2F) => 'v',
        (_, 0x30) => 'b',
        (_, 0x31) => 'n',
        (_, 0x32) => 'm',
        (_, 0x33) => ',',
        (_, 0x34) => '.',
        (_, 0x35) => '/',
        (_, 0x39) => ' ',
        _ => return None,
    };
    Some(ch)
}

/// Characters printed on the requested keys: uses X11 `get_keyboard_mapping`
/// when available, falling back to the active XKB layout table on pure Wayland.
pub fn key_chars(ids: &[u32]) -> Vec<(u32, char)> {
    let x11 = desktop::key_chars(ids);
    if !x11.is_empty() {
        return x11;
    }
    let layout_id = active_layout_id();
    ids.iter()
        .filter_map(|&id| Some((id, fallback_char(id, &layout_id)?)))
        .collect()
}

/// Translates a physical scancode into the character it types given shift/caps.
pub fn translate_key(scancode: u32, shift: bool, caps: bool, layout_id: &str) -> Option<char> {
    let base = fallback_char(scancode, layout_id)?;
    if base.is_ascii_alphabetic() {
        let upper = shift ^ caps;
        Some(if upper {
            base.to_ascii_uppercase()
        } else {
            base
        })
    } else {
        Some(base)
    }
}

/// What each key writes, for the text expander: plain, with Shift, with AltGr
/// and with both.
pub struct Keymap {
    /// From the X server (or XWayland); empty if there is none.
    levels: Vec<(u32, [Option<char>; 4])>,
    layout_id: String,
}

impl Keymap {
    pub fn load() -> Self {
        Self {
            levels: desktop::key_levels(),
            layout_id: active_layout_id(),
        }
    }

    pub fn char(&self, scancode: u32, shift: bool, caps: bool, altgr: bool) -> Option<char> {
        let base = match self.levels.iter().find(|(known, _)| *known == scancode) {
            Some((_, levels)) => {
                let ch = levels[usize::from(shift) + 2 * usize::from(altgr)]?;
                // Caps Lock only acts on letters.
                return Some(match (caps, shift, ch.is_alphabetic()) {
                    (true, false, true) => single(ch.to_uppercase(), ch),
                    (true, true, true) => single(ch.to_lowercase(), ch),
                    _ => ch,
                });
            }
            None if altgr => return None,
            None => fallback_char(scancode, &self.layout_id)?,
        };
        if base.is_alphabetic() {
            Some(if shift ^ caps {
                single(base.to_uppercase(), base)
            } else {
                base
            })
        } else if !shift {
            Some(base)
        } else if self.layout_id.starts_with("us") {
            us_shifted(base)
        } else {
            // Unknown sign: better no expansion than a wrong one.
            None
        }
    }
}

/// "ß" has no single capital: it stays as it is.
fn single(mut chars: impl Iterator<Item = char>, otherwise: char) -> char {
    match (chars.next(), chars.next()) {
        (Some(ch), None) => ch,
        _ => otherwise,
    }
}

fn us_shifted(base: char) -> Option<char> {
    const PLAIN: &str = "`1234567890-=[]\\;',./ ";
    const SHIFTED: &str = "~!@#$%^&*()_+{}|:\"<>? ";
    let at = PLAIN.chars().position(|ch| ch == base)?;
    SHIFTED.chars().nth(at)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_keymap_knows_shift_altgr_and_caps_lock() {
        let french = Keymap {
            levels: vec![
                (0x03, [Some('é'), Some('2'), Some('~'), None]),
                (0x10, [Some('a'), Some('A'), Some('æ'), None]),
            ],
            layout_id: "fr".into(),
        };
        assert_eq!(french.char(0x03, false, true, false), Some('É'));
        assert_eq!(french.char(0x03, true, false, false), Some('2'));
        assert_eq!(french.char(0x03, false, false, true), Some('~'));
        assert_eq!(french.char(0x10, true, true, false), Some('a'));
        assert_eq!(french.char(0x10, true, false, true), None);

        let us = Keymap {
            levels: Vec::new(),
            layout_id: "us".into(),
        };
        assert_eq!(us.char(0x27, false, false, false), Some(';'));
        assert_eq!(us.char(0x27, true, false, false), Some(':'));
        assert_eq!(us.char(0x1E, true, false, false), Some('A'));
    }

    #[test]
    fn evdev_and_scancode_roundtrip() {
        for (evdev, scancode) in [
            (30u16, 0x1Eu32), // A
            (57, 0x39),       // Space
            (103, 0x148),     // Up
            (125, 0x15B),     // Left Super
            (164, 0x122),     // Play/Pause
            (183, 0x64),      // F13
        ] {
            assert_eq!(evdev_to_scancode(evdev), Some(scancode));
            assert_eq!(scancode_to_evdev(scancode), Some(evdev));
        }
        assert_eq!(evdev_to_scancode(999), None);
    }

    #[test]
    fn parses_setxkbmap_and_localectl_layouts() {
        let setxkb = "rules:      evdev\nmodel:      pc105\nlayout:     fr,us\n";
        let found = parse_setxkbmap_query(setxkb);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].id, "fr");
        assert_eq!(found[0].sample, "azerty");
        assert_eq!(found[1].id, "us");

        let localectl =
            "   System Locale: LANG=en_US.UTF-8\n       VC Keymap: de\n      X11 Layout: de,us\n";
        let found = parse_localectl_status(localectl);
        assert_eq!(found[0].id, "de");
        assert_eq!(found[0].sample, "qwertz");
    }

    #[test]
    fn translates_letters_according_to_layout_and_case() {
        assert_eq!(translate_key(0x10, false, false, "us"), Some('q'));
        assert_eq!(translate_key(0x10, true, false, "us"), Some('Q'));
        assert_eq!(translate_key(0x10, false, false, "fr"), Some('a'));
        assert_eq!(translate_key(0x10, false, true, "fr"), Some('A'));
        assert_eq!(translate_key(0x10, true, true, "fr"), Some('a'));
    }

    #[test]
    fn layout_locales_are_valid_bcp47_tags() {
        let cases = [
            ("us", "us", "en-US", "qwerty"),
            ("gb", "gb", "en-GB", "qwerty"),
            ("fr", "fr", "fr", "azerty"),
            ("de", "de", "de", "qwertz"),
            ("es", "es", "es", "qwerty"),
            ("pt", "pt", "pt", "qwerty"),
            ("br", "br", "pt-BR", "qwerty"),
            ("it", "it", "it", "qwerty"),
            ("pl", "pl", "pl", "qwerty"),
            ("cz", "cz", "cs", "qwertz"),
            ("ara", "ara", "ar", "ضصثقفغ"),
            ("ar", "ar", "ar", "ضصثقفغ"),
            ("ru", "ru", "ru", "йцукен"),
            ("se", "se", "sv", "qwerty"),
            ("latam", "latam", "es-419", "qwerty"),
            ("us-intl", "us-intl", "en-US", "qwerty"),
            ("fr_oss", "fr_oss", "fr", "azerty"),
            ("fr+oss", "fr", "fr", "azerty"),
            ("nl", "nl", "nl", "qwerty"),
            ("dvorak", "dvorak", "und", "qwerty"),
            ("custom_1", "custom_1", "und", "qwerty"),
            ("123", "123", "und", "qwerty"),
        ];

        for (code, expected_id, expected_locale, expected_sample) in cases {
            let info = layout_info(code);
            assert_eq!(info.id, expected_id, "id mismatch for {code}");
            assert_eq!(info.locale, expected_locale, "locale mismatch for {code}");
            assert_eq!(info.sample, expected_sample, "sample mismatch for {code}");
            // Verify BCP-47 subtag syntax: ASCII alphanumeric subtags separated by '-'.
            assert!(
                !info.locale.is_empty()
                    && info.locale.split('-').all(
                        |sub| !sub.is_empty() && sub.bytes().all(|b| b.is_ascii_alphanumeric())
                    ),
                "locale {:?} for {code} is not a valid BCP-47 tag",
                info.locale
            );
        }
    }
}
