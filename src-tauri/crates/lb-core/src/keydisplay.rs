//! Key display: turns keystrokes into the groups of keycaps shown on screen.
//! Nothing is kept beyond what is on screen.

use std::collections::HashSet;

use crate::keys;
use crate::shortcut::Modifiers;

/// Most keys in one chosen combination.
pub const MAX_RULE_KEYS: usize = 4;
pub const MAX_RULES: usize = 100;
/// Groups kept; the screen may show fewer.
const MAX_GROUPS: usize = 24;

const CTRL: u32 = 0x1D;
const SHIFT: u32 = 0x2A;
const ALT: u32 = 0x38;
const WIN: u32 = 0x15B;
const SPACE_LABEL: &str = "␣";

/// A keystroke or a combination, as shown on screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    /// Labels of the keycaps; a "+" goes between two of them.
    pub caps: Vec<String>,
    /// Number of identical strokes merged into this group.
    pub count: u32,
    /// A typed character: typing it again adds a keycap instead of counting.
    pub typed: bool,
}

/// A key press, as seen by the keyboard hook.
#[derive(Debug, Clone, Copy)]
pub struct Press<'a> {
    /// Identifier from `crate::keys`.
    pub key: u32,
    /// Modifiers held down. AltGr is not one of them.
    pub modifiers: Modifiers,
    pub altgr: bool,
    /// Character the key types, if any.
    pub typed: Option<char>,
    /// What is printed on the key.
    pub legend: &'a str,
}

/// Same identifier for the left and right side of a modifier.
fn canonical(key: u32) -> u32 {
    match key {
        0x11D => CTRL,
        0x36 => SHIFT,
        0x138 => ALT,
        0x15C => WIN,
        other => other,
    }
}

fn modifiers_of(keys: impl IntoIterator<Item = u32>) -> Modifiers {
    let mut modifiers = Modifiers::default();
    for key in keys {
        match canonical(key) {
            CTRL => modifiers.ctrl = true,
            SHIFT => modifiers.shift = true,
            ALT => modifiers.alt = true,
            WIN => modifiers.win = true,
            _ => {}
        }
    }
    modifiers
}

/// Keycaps of the modifiers, in the order Windows documents shortcuts.
fn modifier_caps(modifiers: Modifiers, altgr: bool) -> Vec<String> {
    [
        (modifiers.win, "Win"),
        (modifiers.ctrl, "Ctrl"),
        (modifiers.alt, "Alt"),
        (altgr, "AltGr"),
        (modifiers.shift, "Shift"),
    ]
    .into_iter()
    .filter(|(held, _)| *held)
    .map(|(_, label)| label.to_string())
    .collect()
}

/// Label of a key that does not depend on the keyboard layout.
pub fn legend(key: u32) -> Option<&'static str> {
    Some(match key {
        0x01 => "Esc",
        0x0E => "⌫",
        0x0F => "Tab",
        0x1C | 0x11C => "Enter",
        CTRL | 0x11D => "Ctrl",
        SHIFT | 0x36 => "Shift",
        ALT | 0x138 => "Alt",
        WIN | 0x15C => "Win",
        0x39 => SPACE_LABEL,
        0x3A => "Caps",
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
        0x57 => "F11",
        0x58 => "F12",
        0x45 => "Pause",
        0x46 => "ScrLk",
        0x137 => "PrtSc",
        0x145 => "Num",
        0x147 => "Home",
        0x148 => "↑",
        0x149 => "PgUp",
        0x14B => "←",
        0x14D => "→",
        0x14F => "End",
        0x150 => "↓",
        0x151 => "PgDn",
        0x152 => "Ins",
        0x153 => "Del",
        0x15D => "Menu",
        // Numeric keypad.
        0x47 => "7",
        0x48 => "8",
        0x49 => "9",
        0x4B => "4",
        0x4C => "5",
        0x4D => "6",
        0x4F => "1",
        0x50 => "2",
        0x51 => "3",
        0x52 => "0",
        0x53 => ".",
        0x135 => "/",
        0x37 => "*",
        0x4A => "−",
        0x4E => "+",
        // Media keys, with or without a scancode.
        0x120 | 0x2AD => "Mute",
        0x12E | 0x2AE => "Vol −",
        0x130 | 0x2AF => "Vol +",
        0x122 | 0x2B3 => "Play",
        0x119 | 0x2B0 => "Next",
        0x110 | 0x2B1 => "Prev",
        0x124 | 0x2B2 => "Stop",
        _ => return None,
    })
}

/// A chosen combination: modifiers and at most one other key.
fn clean_rule(rule: &[u32]) -> Option<Vec<u32>> {
    let mut modifiers = Vec::new();
    let mut other = None;
    for &key in rule {
        let key = canonical(key);
        if key == 0 || keys::is_altgr_control(key) {
            return None;
        }
        if keys::is_modifier(key) {
            if !modifiers.contains(&key) {
                modifiers.push(key);
            }
        } else if other.replace(key).is_some_and(|known| known != key) {
            return None;
        }
    }
    modifiers.sort_by_key(|&key| [WIN, CTRL, ALT, SHIFT].iter().position(|&m| m == key));
    modifiers.extend(other);
    (1..=MAX_RULE_KEYS)
        .contains(&modifiers.len())
        .then_some(modifiers)
}

/// Chosen combinations without invalid or duplicate entries.
pub fn clean_rules(rules: &[Vec<u32>]) -> Vec<Vec<u32>> {
    let mut kept: Vec<Vec<u32>> = Vec::new();
    for rule in rules.iter().filter_map(|rule| clean_rule(rule)) {
        if kept.len() < MAX_RULES && !kept.contains(&rule) {
            kept.push(rule);
        }
    }
    kept
}

#[derive(Debug, Default)]
pub struct KeyDisplay {
    /// `None`: everything is shown.
    rules: Option<Vec<(Modifiers, Option<u32>)>>,
    /// Without a new keystroke for this long, the display starts over.
    duration_ms: u32,
    groups: Vec<Group>,
    last: u32,
    held: HashSet<u32>,
    /// A key was pressed along with the modifiers still held: releasing them
    /// shows nothing.
    used: bool,
}

impl KeyDisplay {
    /// `chosen`: combinations to show, or `None` to show everything.
    pub fn configure(&mut self, chosen: Option<&[Vec<u32>]>, duration_ms: u32) {
        self.rules = chosen.map(|rules| {
            clean_rules(rules)
                .into_iter()
                .map(|rule| {
                    let other = rule.iter().copied().find(|&key| !keys::is_modifier(key));
                    (modifiers_of(rule), other)
                })
                .collect()
        });
        self.duration_ms = duration_ms;
        self.clear();
    }

    pub fn groups(&self) -> &[Group] {
        &self.groups
    }

    /// Forgets everything shown.
    pub fn clear(&mut self) {
        self.groups.clear();
        self.release_all();
    }

    /// Releases may have been missed (window change, locked session).
    pub fn release_all(&mut self) {
        self.held.clear();
        self.used = false;
    }

    fn allows(&self, modifiers: Modifiers, key: Option<u32>) -> bool {
        self.rules
            .as_ref()
            .is_none_or(|rules| rules.contains(&(modifiers, key)))
    }

    /// True if what is on screen changed. `time` is the event clock, in
    /// milliseconds.
    pub fn press(&mut self, press: Press<'_>, time: u32) -> bool {
        if keys::is_altgr_control(press.key) {
            return false;
        }
        let repeat = !self.held.insert(press.key);
        // Modifiers are shown with the key they go with, or on release.
        if keys::is_modifier(press.key) {
            return false;
        }
        self.used = self.held.iter().any(|&key| keys::is_modifier(key));
        let modifiers = press.modifiers;
        if !self.allows(modifiers, Some(canonical(press.key))) {
            return false;
        }
        let shortcut = modifiers.ctrl || modifiers.alt || modifiers.win;
        let typed = press.typed.filter(|ch| !ch.is_control());
        let group = match typed {
            // Plain typing: the character itself, Shift and AltGr included.
            Some(ch) if self.rules.is_none() && !shortcut => Group {
                caps: vec![if ch == ' ' {
                    SPACE_LABEL.to_string()
                } else {
                    ch.to_string()
                }],
                count: 1,
                typed: true,
            },
            _ => {
                let mut caps = modifier_caps(modifiers, press.altgr);
                caps.push(press.legend.to_string());
                Group {
                    caps,
                    count: 1,
                    typed: false,
                }
            }
        };
        self.add(group, repeat, time);
        true
    }

    /// A modifier released without any other key is shown on its own.
    pub fn release(&mut self, key: u32, time: u32) -> bool {
        if !self.held.contains(&key) {
            return false;
        }
        let modifier = keys::is_modifier(key);
        let alone = modifier && !self.used;
        let held = modifiers_of(self.held.iter().copied());
        let altgr_released = keys::is_right_alt(key);
        self.held.remove(&key);
        let still_modified = self.held.iter().any(|&key| keys::is_modifier(key));
        if modifier {
            // Releasing the other modifiers of the same stroke shows nothing.
            self.used = still_modified;
        }
        if !alone || !self.allows(held, None) {
            return false;
        }
        let mut caps = modifier_caps(held, false);
        // The right Alt key keeps its name when it is pressed alone.
        if altgr_released && caps.len() == 1 {
            caps = vec!["Alt".to_string()];
        }
        self.add(
            Group {
                caps,
                count: 1,
                typed: false,
            },
            false,
            time,
        );
        true
    }

    fn add(&mut self, group: Group, repeat: bool, time: u32) {
        if time.wrapping_sub(self.last) > self.duration_ms {
            self.groups.clear();
        }
        self.last = time;
        match self.groups.last_mut() {
            Some(last) if last.caps == group.caps && (repeat || !group.typed) => {
                last.count = last.count.saturating_add(1);
            }
            _ => {
                self.groups.push(group);
                if self.groups.len() > MAX_GROUPS {
                    self.groups.remove(0);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const C: u32 = 0x2E;
    const H: u32 = 0x23;
    const ENTER: u32 = 0x1C;

    fn ctrl() -> Modifiers {
        Modifiers {
            ctrl: true,
            ..Default::default()
        }
    }

    fn press(key: u32, modifiers: Modifiers, typed: Option<char>, legend: &str) -> Press<'_> {
        Press {
            key,
            modifiers,
            altgr: false,
            typed,
            legend,
        }
    }

    fn shown(display: &KeyDisplay) -> Vec<(String, u32)> {
        display
            .groups()
            .iter()
            .map(|group| (group.caps.join("+"), group.count))
            .collect()
    }

    fn tap(display: &mut KeyDisplay, stroke: Press<'_>, time: u32) {
        display.press(stroke, time);
        display.release(stroke.key, time + 10);
    }

    fn everything() -> KeyDisplay {
        let mut display = KeyDisplay::default();
        display.configure(None, 2000);
        display
    }

    #[test]
    fn typing_and_combinations() {
        let mut d = everything();
        let none = Modifiers::default();
        tap(&mut d, press(H, none, Some('h'), "H"), 100);
        tap(&mut d, press(H, none, Some('h'), "H"), 200);
        d.press(press(CTRL, none, None, "Ctrl"), 300);
        tap(&mut d, press(C, ctrl(), Some('\u{3}'), "C"), 350);
        tap(&mut d, press(C, ctrl(), None, "C"), 400);
        // Ctrl was used with another key: nothing on its own.
        assert!(!d.release(CTRL, 450));
        tap(&mut d, press(ENTER, none, Some('\r'), "Enter"), 500);
        assert_eq!(
            shown(&d),
            [
                ("h".into(), 1),
                ("h".into(), 1),
                ("Ctrl+C".into(), 2),
                ("Enter".into(), 1)
            ]
        );
    }

    #[test]
    fn held_keys_are_counted_and_silence_starts_over() {
        let mut d = everything();
        let a = press(0x1E, Modifiers::default(), Some('a'), "A");
        d.press(a, 100);
        d.press(a, 600);
        d.press(a, 640);
        assert_eq!(shown(&d), [("a".into(), 3)]);
        d.release(0x1E, 700);
        tap(&mut d, a, 5000);
        assert_eq!(shown(&d), [("a".into(), 1)]);
    }

    #[test]
    fn a_modifier_alone_is_shown_once_on_release() {
        let mut d = everything();
        let none = Modifiers::default();
        assert!(!d.press(press(WIN, none, None, "Win"), 100));
        d.press(press(0x36, none, None, "Shift"), 120);
        assert!(d.release(0x36, 200));
        assert!(!d.release(WIN, 220));
        assert_eq!(shown(&d), [("Win+Shift".into(), 1)]);
    }

    #[test]
    fn only_chosen_combinations() {
        let mut d = KeyDisplay::default();
        d.configure(Some(&[vec![0x11D, C], vec![0x3F], vec![WIN]]), 2000);
        let none = Modifiers::default();
        assert!(!d.press(press(H, none, Some('h'), "H"), 100));
        d.release(H, 110);
        // Either Ctrl matches; an extra Shift does not.
        d.press(press(CTRL, none, None, "Ctrl"), 200);
        let shifted = Modifiers {
            shift: true,
            ..ctrl()
        };
        assert!(!d.press(press(C, shifted, None, "C"), 210));
        d.release(C, 215);
        assert!(d.press(press(C, ctrl(), None, "C"), 220));
        d.release(C, 230);
        assert!(!d.release(CTRL, 240));
        assert!(d.press(press(0x3F, none, None, "F5"), 300));
        d.release(0x3F, 310);
        d.press(press(0x15C, none, None, "Win"), 400);
        assert!(d.release(0x15C, 410));
        assert_eq!(
            shown(&d),
            [("Ctrl+C".into(), 1), ("F5".into(), 1), ("Win".into(), 1)]
        );
    }

    #[test]
    fn rules_are_cleaned() {
        let rules = vec![
            vec![C, 0x11D],
            vec![CTRL, C],
            vec![C, H],
            vec![],
            vec![0],
            vec![CTRL, SHIFT, ALT, WIN, C],
            vec![0x36, 0x15C],
        ];
        assert_eq!(clean_rules(&rules), [vec![CTRL, C], vec![WIN, SHIFT]]);
    }

    #[test]
    fn altgr_types_its_character() {
        let mut d = everything();
        let stroke = Press {
            key: 0x0B,
            modifiers: Modifiers::default(),
            altgr: true,
            typed: Some('@'),
            legend: "0",
        };
        assert!(d.press(stroke, 100));
        assert_eq!(shown(&d), [("@".into(), 1)]);
    }

    #[test]
    fn labels_without_a_layout() {
        assert_eq!(legend(0x39), Some("␣"));
        assert_eq!(legend(0x11D), Some("Ctrl"));
        assert_eq!(legend(C), None);
    }
}
