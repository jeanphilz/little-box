//! Global shortcuts tracked by the keyboard hook, to get in ahead of the
//! Windows ones: the key is taken, along with its repeats and its release.

use std::collections::HashMap;

use crate::keys;

/// Beyond this, a new press is no longer a repeat of a taken press: its
/// release was lost (lock screen, elevated window). The longest repeat delay
/// in Windows is one second.
const REPEAT_GAP_MS: u32 = 1100;

const L: u32 = 0x26;
const DELETE: [u32; 2] = [0x53, 0x53 | keys::EXTENDED];

/// Modifiers, left and right sides alike. AltGr is not one of them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Modifiers {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub win: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Combo {
    pub modifiers: Modifiers,
    /// Identifier from `crate::keys`.
    pub key: u32,
}

impl Combo {
    /// `None` if the list is not a shortcut (see `keys::is_hotkey`).
    pub fn parse(ids: &[u32]) -> Option<Self> {
        if !keys::is_hotkey(ids) {
            return None;
        }
        let mut modifiers = Modifiers::default();
        let mut key = 0;
        for &id in ids {
            match id {
                0x1D | 0x11D => modifiers.ctrl = true,
                0x2A | 0x36 => modifiers.shift = true,
                0x38 | 0x138 => modifiers.alt = true,
                0x15B | 0x15C => modifiers.win = true,
                _ => key = id,
            }
        }
        Some(Self { modifiers, key })
    }

    /// Win+L and Ctrl+Alt+Del: Windows keeps them, whatever we do.
    pub fn is_reserved(&self) -> bool {
        let Modifiers {
            ctrl,
            shift,
            alt,
            win,
        } = self.modifiers;
        (win && !ctrl && !shift && !alt && self.key == L)
            || (ctrl && alt && DELETE.contains(&self.key))
    }
}

/// X11 keycode (Linux kernel code + 8) of a `crate::keys` identifier, for the
/// keys a shortcut can use.
pub fn x_keycode(id: u32) -> Option<u8> {
    let code = match id {
        // The kernel reuses the scancodes for the main block.
        0x01..=0x44 | 0x47..=0x53 | 0x56..=0x58 => id,
        0x45 => 119,  // Pause
        0x46 => 70,   // Scroll Lock
        0x145 => 69,  // Num Lock
        0x11C => 96,  // Keypad Enter
        0x11D => 97,  // Right Ctrl
        0x135 => 98,  // Keypad /
        0x137 => 99,  // Print Screen
        0x138 => 100, // Right Alt
        0x147 => 102, // Home
        0x148 => 103, // Up
        0x149 => 104, // Page Up
        0x14B => 105, // Left
        0x14D => 106, // Right
        0x14F => 107, // End
        0x150 => 108, // Down
        0x151 => 109, // Page Down
        0x152 => 110, // Insert
        0x153 => 111, // Delete
        0x15B => 125, // Left Super
        0x15C => 126, // Right Super
        0x15D => 127, // Menu
        _ => return None,
    };
    u8::try_from(code + 8).ok()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Match {
    /// The key does not concern us.
    Pass,
    /// Repeat or release of a taken key: swallow it.
    Swallow,
    /// Shortcut recognised: swallow it and run the action with this number.
    Trigger(usize),
}

#[derive(Debug, Default)]
pub struct Matcher {
    combos: Vec<(usize, Combo)>,
    /// Taken keys, with the time of their last press.
    taken: HashMap<u32, u32>,
}

impl Matcher {
    /// Keys already taken stay so until they are released.
    pub fn set(&mut self, combos: Vec<(usize, Combo)>) {
        self.combos = combos;
    }

    /// True if the hook has nothing to watch.
    pub fn is_idle(&self) -> bool {
        self.combos.is_empty() && self.taken.is_empty()
    }

    /// `time` is the event clock, in milliseconds. `modifiers` is only called if
    /// the key completes a shortcut.
    pub fn key(
        &mut self,
        key: u32,
        pressed: bool,
        time: u32,
        modifiers: impl FnOnce() -> Modifiers,
    ) -> Match {
        if !pressed {
            return match self.taken.remove(&key) {
                Some(_) => Match::Swallow,
                None => Match::Pass,
            };
        }
        if let Some(last) = self.taken.get_mut(&key) {
            if time.wrapping_sub(*last) < REPEAT_GAP_MS {
                *last = time;
                return Match::Swallow;
            }
            self.taken.remove(&key);
        }
        let mut candidates = self.combos.iter().filter(|(_, c)| c.key == key).peekable();
        if candidates.peek().is_none() {
            return Match::Pass;
        }
        let held = modifiers();
        match candidates.find(|(_, combo)| combo.modifiers == held) {
            Some(&(action, _)) => {
                self.taken.insert(key, time);
                Match::Trigger(action)
            }
            None => Match::Pass,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIN_V: [u32; 2] = [0x15B, 0x2F];
    const V: u32 = 0x2F;

    fn win() -> Modifiers {
        Modifiers {
            win: true,
            ..Default::default()
        }
    }

    fn matcher() -> Matcher {
        let mut matcher = Matcher::default();
        matcher.set(vec![(7, Combo::parse(&WIN_V).unwrap())]);
        matcher
    }

    #[test]
    fn press_repeats_and_release_are_taken() {
        let mut m = matcher();
        assert_eq!(m.key(V, true, 0, win), Match::Trigger(7));
        assert_eq!(m.key(V, true, 500, win), Match::Swallow);
        // Win released before V: the repeat must not type anything.
        assert_eq!(m.key(V, true, 530, Modifiers::default), Match::Swallow);
        assert_eq!(m.key(V, false, 560, Modifiers::default), Match::Swallow);
        assert_eq!(m.key(V, true, 600, Modifiers::default), Match::Pass);
        assert_eq!(m.key(V, false, 650, Modifiers::default), Match::Pass);
    }

    #[test]
    fn lost_release_does_not_eat_the_next_press() {
        let mut m = matcher();
        assert_eq!(m.key(V, true, 0, win), Match::Trigger(7));
        assert_eq!(m.key(V, true, 5000, Modifiers::default), Match::Pass);
        assert_eq!(m.key(V, false, 5050, Modifiers::default), Match::Pass);
    }

    #[test]
    fn modifiers_must_match_exactly() {
        let mut m = matcher();
        let with_shift = Modifiers {
            shift: true,
            ..win()
        };
        assert_eq!(m.key(V, true, 0, || with_shift), Match::Pass);
        assert_eq!(m.key(0x30, true, 0, win), Match::Pass);
    }

    #[test]
    fn removing_a_shortcut_keeps_the_pending_release() {
        let mut m = matcher();
        m.key(V, true, 0, win);
        m.set(Vec::new());
        assert!(!m.is_idle());
        assert_eq!(m.key(V, false, 10, win), Match::Swallow);
        assert!(m.is_idle());
    }

    #[test]
    fn keycodes_for_x11() {
        assert_eq!(x_keycode(V), Some(55));
        assert_eq!(x_keycode(0x39), Some(65), "Space");
        assert_eq!(x_keycode(0x15B), Some(133), "Super");
        assert_eq!(x_keycode(0x148), Some(111), "Up");
        assert_eq!(x_keycode(0x999), None);
    }

    #[test]
    fn invalid_and_reserved_combos() {
        assert!(Combo::parse(&[0x2A, 0x2F]).is_none(), "Shift alone");
        assert!(Combo::parse(&[0x2F]).is_none());
        assert!(Combo::parse(&[0x15B, 0x26]).unwrap().is_reserved());
        assert!(Combo::parse(&[0x1D, 0x38, 0x153]).unwrap().is_reserved());
        assert!(!Combo::parse(&WIN_V).unwrap().is_reserved());
    }
}
