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
        if ids == keys::LONE_WIN {
            return Some(Self {
                modifiers: Modifiers::default(),
                key: ids[0],
            });
        }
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

    /// The Windows key, pressed and released with nothing else.
    pub fn is_lone_win(&self) -> bool {
        keys::is_win(self.key)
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
        0x45 => 119,                      // Pause
        0x46 => 70,                       // Scroll Lock
        0x64..=0x6B => 183 + (id - 0x64), // F13..F20
        0x6C..=0x6F => 191 + (id - 0x6C), // F21..F24
        0x110 | 0x2B1 => 165,             // Media Previous (KEY_PREVIOUSSONG)
        0x119 | 0x2B0 => 163,             // Media Next (KEY_NEXTSONG)
        0x11C => 96,                      // Keypad Enter
        0x11D => 97,                      // Right Ctrl
        0x120 | 0x2AD => 113,             // Volume Mute (KEY_MUTE)
        0x121 => 140,                     // Calculator (KEY_CALC)
        0x122 | 0x2B3 => 164,             // Media Play/Pause (KEY_PLAYPAUSE)
        0x124 | 0x2B2 => 166,             // Media Stop (KEY_STOPCD)
        0x12E | 0x2AE => 114,             // Volume Down (KEY_VOLUMEDOWN)
        0x130 | 0x2AF => 115,             // Volume Up (KEY_VOLUMEUP)
        0x132 => 172,                     // Browser Home (KEY_HOMEPAGE)
        0x135 => 98,                      // Keypad /
        0x137 => 99,                      // Print Screen
        0x138 => 100,                     // Right Alt
        0x145 => 69,                      // Num Lock
        0x147 => 102,                     // Home
        0x148 => 103,                     // Up
        0x149 => 104,                     // Page Up
        0x14B => 105,                     // Left
        0x14D => 106,                     // Right
        0x14F => 107,                     // End
        0x150 => 108,                     // Down
        0x151 => 109,                     // Page Down
        0x152 => 110,                     // Insert
        0x153 => 111,                     // Delete
        0x15B => 125,                     // Left Super
        0x15C => 126,                     // Right Super
        0x15D => 127,                     // Menu
        0x15E => 116,                     // Power (KEY_POWER)
        0x15F => 142,                     // Sleep (KEY_SLEEP)
        0x163 => 143,                     // Wake (KEY_WAKEUP)
        0x165 => 217,                     // Browser Search (KEY_SEARCH)
        0x166 => 156,                     // Browser Favorites (KEY_BOOKMARKS)
        0x167 => 173,                     // Browser Refresh (KEY_REFRESH)
        0x168 => 128,                     // Browser Stop (KEY_STOP)
        0x169 => 159,                     // Browser Forward (KEY_FORWARD)
        0x16A => 158,                     // Browser Back (KEY_BACK)
        0x16C => 155,                     // Mail (KEY_MAIL)
        0x16D => 226,                     // Media Select (KEY_MEDIA)
        _ => return None,
    };
    u8::try_from(code + 8).ok()
}

/// Formats a shortcut in the XDG GlobalShortcuts portal `preferred_trigger`
/// syntax (e.g. `<CTRL><ALT>space`, `<ALT><SHIFT>v`, `<LOGO>v`).
pub fn xdg_trigger(combo: &Combo) -> Option<String> {
    let key = xkb_key_name(combo.key)?;
    let mut out = String::new();
    if combo.modifiers.ctrl {
        out.push_str("<CTRL>");
    }
    if combo.modifiers.alt {
        out.push_str("<ALT>");
    }
    if combo.modifiers.shift {
        out.push_str("<SHIFT>");
    }
    if combo.modifiers.win {
        out.push_str("<LOGO>");
    }
    out.push_str(key);
    Some(out)
}

fn xkb_key_name(id: u32) -> Option<&'static str> {
    let name = match id {
        0x01 => "Escape",
        0x02 => "1",
        0x03 => "2",
        0x04 => "3",
        0x05 => "4",
        0x06 => "5",
        0x07 => "6",
        0x08 => "7",
        0x09 => "8",
        0x0A => "9",
        0x0B => "0",
        0x0C => "minus",
        0x0D => "equal",
        0x0E => "BackSpace",
        0x0F => "Tab",
        0x10 => "q",
        0x11 => "w",
        0x12 => "e",
        0x13 => "r",
        0x14 => "t",
        0x15 => "y",
        0x16 => "u",
        0x17 => "i",
        0x18 => "o",
        0x19 => "p",
        0x1A => "bracketleft",
        0x1B => "bracketright",
        0x1C => "Return",
        0x1E => "a",
        0x1F => "s",
        0x20 => "d",
        0x21 => "f",
        0x22 => "g",
        0x23 => "h",
        0x24 => "j",
        0x25 => "k",
        0x26 => "l",
        0x27 => "semicolon",
        0x28 => "apostrophe",
        0x29 => "grave",
        0x2B => "backslash",
        0x2C => "z",
        0x2D => "x",
        0x2E => "c",
        0x2F => "v",
        0x30 => "b",
        0x31 => "n",
        0x32 => "m",
        0x33 => "comma",
        0x34 => "period",
        0x35 => "slash",
        0x37 => "KP_Multiply",
        0x39 => "space",
        0x3B => "F1",
        0x3C => "F2",
        0x3D => "F3",
        0x3E => "F4",
        0x3F => "F5",
        0x40 => "F6",
        0x41 => "F7",
        0x42 => "F8",
        0x43 => "F9",
        0x44 => "F10",
        0x45 => "Pause",
        0x46 => "Scroll_Lock",
        0x47 => "KP_7",
        0x48 => "KP_8",
        0x49 => "KP_9",
        0x4A => "KP_Subtract",
        0x4B => "KP_4",
        0x4C => "KP_5",
        0x4D => "KP_6",
        0x4E => "KP_Add",
        0x4F => "KP_1",
        0x50 => "KP_2",
        0x51 => "KP_3",
        0x52 => "KP_0",
        0x53 => "KP_Decimal",
        0x56 => "less",
        0x57 => "F11",
        0x58 => "F12",
        0x64 => "F13",
        0x65 => "F14",
        0x66 => "F15",
        0x67 => "F16",
        0x68 => "F17",
        0x69 => "F18",
        0x6A => "F19",
        0x6B => "F20",
        0x6C => "F21",
        0x6D => "F22",
        0x6E => "F23",
        0x6F => "F24",
        0x110 | 0x2B1 => "XF86AudioPrev",
        0x119 | 0x2B0 => "XF86AudioNext",
        0x11C => "KP_Enter",
        0x120 | 0x2AD => "XF86AudioMute",
        0x121 => "XF86Calculator",
        0x122 | 0x2B3 => "XF86AudioPlay",
        0x124 | 0x2B2 => "XF86AudioStop",
        0x12E | 0x2AE => "XF86AudioLowerVolume",
        0x130 | 0x2AF => "XF86AudioRaiseVolume",
        0x132 => "XF86HomePage",
        0x135 => "KP_Divide",
        0x137 => "Print",
        0x145 => "Num_Lock",
        0x147 => "Home",
        0x148 => "Up",
        0x149 => "Page_Up",
        0x14B => "Left",
        0x14D => "Right",
        0x14F => "End",
        0x150 => "Down",
        0x151 => "Page_Down",
        0x152 => "Insert",
        0x153 => "Delete",
        0x15D => "Menu",
        0x165 => "XF86Search",
        0x167 => "XF86Refresh",
        0x169 => "XF86Forward",
        0x16A => "XF86Back",
        0x16C => "XF86Mail",
        _ => return None,
    };
    Some(name)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Match {
    /// The key does not concern us.
    Pass,
    /// Repeat or release of a taken key: swallow it.
    Swallow,
    /// Shortcut recognised: swallow it and run the action with this number.
    Trigger(usize),
    /// The Windows key was released alone: run the action, and keep the Start menu
    /// from opening.
    Tap(usize),
}

/// The Windows key, held down.
#[derive(Debug)]
struct HeldWin {
    key: u32,
    /// Time of its last press or repeat.
    last: u32,
    /// Nothing else was pressed with it.
    alone: bool,
}

#[derive(Debug, Default)]
pub struct Matcher {
    combos: Vec<(usize, Combo)>,
    /// Taken keys, with the time of their last press.
    taken: HashMap<u32, u32>,
    win: Option<HeldWin>,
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
        if keys::is_win(key) {
            return self.win_key(key, pressed, time, modifiers);
        }
        if pressed && let Some(win) = &mut self.win {
            win.alone = false;
        }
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

    /// Windows sees the key go down: Win+E and the others still work.
    fn win_key(
        &mut self,
        key: u32,
        pressed: bool,
        time: u32,
        modifiers: impl FnOnce() -> Modifiers,
    ) -> Match {
        let Some(&(action, _)) = self.combos.iter().find(|(_, combo)| combo.is_lone_win()) else {
            self.win = None;
            return Match::Pass;
        };
        if !pressed {
            return match self.win.take() {
                Some(held) if held.alone && held.key == key => Match::Tap(action),
                _ => Match::Pass,
            };
        }
        match &mut self.win {
            Some(held) if time.wrapping_sub(held.last) < REPEAT_GAP_MS => {
                held.last = time;
                // The one of the other side joins it.
                held.alone &= held.key == key;
            }
            win => {
                let Modifiers {
                    ctrl, shift, alt, ..
                } = modifiers();
                *win = Some(HeldWin {
                    key,
                    last: time,
                    alone: !(ctrl || shift || alt),
                });
            }
        }
        Match::Pass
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

    fn lone_win() -> Matcher {
        let mut matcher = Matcher::default();
        matcher.set(vec![
            (1, Combo::parse(&keys::LONE_WIN).unwrap()),
            (7, Combo::parse(&WIN_V).unwrap()),
        ]);
        matcher
    }

    #[test]
    fn the_windows_key_alone() {
        const WIN: u32 = 0x15B;
        let mut m = lone_win();
        assert_eq!(m.key(WIN, true, 0, Modifiers::default), Match::Pass);
        assert_eq!(m.key(WIN, true, 500, win), Match::Pass);
        assert_eq!(m.key(WIN, false, 530, win), Match::Tap(1));
        assert_eq!(m.key(WIN, false, 540, win), Match::Pass, "only once");

        // Win+E stays the one of Windows, Win+V the other shortcut.
        for (other, found) in [(0x12, Match::Pass), (V, Match::Trigger(7))] {
            m.key(WIN, true, 1000, Modifiers::default);
            assert_eq!(m.key(other, true, 1100, win), found);
            m.key(other, false, 1200, win);
            assert_eq!(m.key(WIN, false, 1300, win), Match::Pass);
        }

        // Ctrl held before it.
        let ctrl = Modifiers {
            ctrl: true,
            ..Default::default()
        };
        m.key(WIN, true, 2000, || ctrl);
        assert_eq!(m.key(WIN, false, 2100, win), Match::Pass);

        // Win+L: its release was lost with the session.
        m.key(WIN, true, 3000, Modifiers::default);
        m.key(L, true, 3100, win);
        m.key(WIN, true, 60_000, Modifiers::default);
        assert_eq!(m.key(WIN, false, 60_100, win), Match::Tap(1));
    }

    #[test]
    fn the_windows_key_is_left_alone_without_its_shortcut() {
        let mut m = matcher();
        assert_eq!(m.key(0x15B, true, 0, Modifiers::default), Match::Pass);
        assert_eq!(m.key(0x15B, false, 50, win), Match::Pass);
    }

    #[test]
    fn keycodes_for_x11() {
        assert_eq!(x_keycode(V), Some(55));
        assert_eq!(x_keycode(0x39), Some(65), "Space");
        assert_eq!(x_keycode(0x15B), Some(133), "Super");
        assert_eq!(x_keycode(0x148), Some(111), "Up");
        assert_eq!(x_keycode(0x120), Some(121), "Mute");
        assert_eq!(x_keycode(0x2AD), Some(121), "Mute virtual");
        assert_eq!(x_keycode(0x122), Some(172), "Play/Pause");
        assert_eq!(x_keycode(0x2B3), Some(172), "Play/Pause virtual");
        assert_eq!(x_keycode(0x12E), Some(122), "Vol Down");
        assert_eq!(x_keycode(0x130), Some(123), "Vol Up");
        assert_eq!(x_keycode(0x64), Some(191), "F13");
        assert_eq!(x_keycode(0x6F), Some(202), "F24");
        assert_eq!(x_keycode(0x999), None);
    }

    #[test]
    fn xdg_trigger_formats_shortcuts() {
        let clip = Combo::parse(&[0x38, 0x2A, 0x2F]).unwrap();
        assert_eq!(xdg_trigger(&clip).as_deref(), Some("<ALT><SHIFT>v"));
        let launcher = Combo::parse(&[0x1D, 0x38, 0x39]).unwrap();
        assert_eq!(xdg_trigger(&launcher).as_deref(), Some("<CTRL><ALT>space"));
        let win_v = Combo::parse(&WIN_V).unwrap();
        assert_eq!(xdg_trigger(&win_v).as_deref(), Some("<LOGO>v"));
        let media = Combo::parse(&[0x1D, 0x122]).unwrap();
        assert_eq!(xdg_trigger(&media).as_deref(), Some("<CTRL>XF86AudioPlay"));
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
