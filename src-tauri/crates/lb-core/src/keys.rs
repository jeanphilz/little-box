//! Identifier of a physical key, shared by remapping, the keyboard test and
//! the settings page (src/keyboard-layout.ts).
//!
//! Scancode of the key, plus `EXTENDED` for "extended" keys; keys without a
//! scancode (some media keys) use their virtual key plus `VIRTUAL`.

pub const EXTENDED: u32 = 0x100;
pub const VIRTUAL: u32 = 0x200;

/// Right Shift: Windows sometimes reports it as extended.
const RIGHT_SHIFT: u32 = 0x36;
/// Fake left Ctrl that Windows adds in front of AltGr.
const ALTGR_CONTROL: u32 = 0x21D;
const RIGHT_ALT: u32 = 0x38 | EXTENDED;

pub fn id(vk: u32, scan: u32, extended: bool) -> u32 {
    match scan {
        0 => VIRTUAL | (vk & 0xFF),
        RIGHT_SHIFT => RIGHT_SHIFT,
        ALTGR_CONTROL => ALTGR_CONTROL,
        _ => (scan & 0xFF) | if extended { EXTENDED } else { 0 },
    }
}

/// Ctrl, Shift, Alt or Win, on either side.
pub fn is_modifier(id: u32) -> bool {
    matches!(
        id,
        0x1D | 0x11D | 0x2A | 0x36 | 0x38 | 0x138 | 0x15B | 0x15C
    )
}

/// Global shortcut: modifiers and exactly one other key. Shift is not enough:
/// the shortcut would take the place of a capital letter.
pub fn is_hotkey(keys: &[u32]) -> bool {
    let others = keys.iter().filter(|&&key| !is_modifier(key)).count();
    let more_than_shift = keys
        .iter()
        .any(|&key| is_modifier(key) && !matches!(key, 0x2A | 0x36));
    (2..=4).contains(&keys.len()) && others == 1 && more_than_shift && !keys.contains(&0)
}

/// The Windows key alone, on either side.
pub const LONE_WIN: [u32; 1] = [0x15B];

pub fn is_win(id: u32) -> bool {
    matches!(id, 0x15B | 0x15C)
}

/// True for the event added by Windows, with no physical key.
pub fn is_altgr_control(id: u32) -> bool {
    id == ALTGR_CONTROL
}

pub fn is_right_alt(id: u32) -> bool {
    id == RIGHT_ALT
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sides_and_special_keys() {
        assert_eq!(id(0xA2, 0x1D, false), 0x1D);
        assert_eq!(id(0xA3, 0x1D, true), 0x11D);
        assert_eq!(id(0xA1, 0x36, true), id(0xA1, 0x36, false));
        assert_eq!(id(0xB3, 0, false), VIRTUAL | 0xB3);
        assert!(is_altgr_control(id(0xA2, 0x21D, false)));
    }
}
