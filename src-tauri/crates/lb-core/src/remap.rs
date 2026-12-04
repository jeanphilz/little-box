//! Key remapping. The platform feeds it the physical keys and sends the
//! returned strokes instead.

use std::collections::HashMap;

use crate::config::RemapRule;
use crate::keys;

/// Stroke to send in place of the source key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stroke {
    pub key: u32,
    pub pressed: bool,
}

#[derive(Debug, Default)]
pub struct Remapper {
    rules: HashMap<u32, Vec<u32>>,
    /// Source keys that are down, with what was sent in their place. The release
    /// thus follows the press, even if the rules changed in the meantime.
    held: HashMap<u32, Vec<u32>>,
}

impl Remapper {
    pub fn new(rules: &[RemapRule]) -> Self {
        let mut remapper = Self::default();
        remapper.set_rules(rules);
        remapper
    }

    pub fn set_rules(&mut self, rules: &[RemapRule]) {
        self.rules = rules
            .iter()
            .map(|rule| (rule.from, rule.to.clone()))
            .collect();
    }

    pub fn is_empty(&self) -> bool {
        self.rules.is_empty() && self.held.is_empty()
    }

    /// `None`: let the key through. `Some`: swallow it and send these strokes
    /// (none for a disabled key).
    pub fn key(&mut self, key: u32, pressed: bool) -> Option<Vec<Stroke>> {
        // AltGr arrives preceded by a fake Ctrl: it disappears along with the rule.
        if keys::is_altgr_control(key) {
            return self
                .rules
                .keys()
                .any(|&from| keys::is_right_alt(from))
                .then(Vec::new);
        }
        if pressed {
            let repeat = self.held.contains_key(&key);
            let target = match self.held.get(&key) {
                Some(target) => target.clone(),
                None => self.rules.get(&key)?.clone(),
            };
            // On repeat, only the last key of the combination comes again.
            let skip = if repeat {
                target.len().saturating_sub(1)
            } else {
                0
            };
            let strokes = target[skip..]
                .iter()
                .map(|&key| Stroke { key, pressed: true })
                .collect();
            self.held.insert(key, target);
            Some(strokes)
        } else {
            self.held.remove(&key).map(|target| releases(&target))
        }
    }

    /// Releases everything still down (settings change, shutdown).
    pub fn release_all(&mut self) -> Vec<Stroke> {
        self.held
            .drain()
            .flat_map(|(_, target)| releases(&target))
            .collect()
    }
}

fn releases(target: &[u32]) -> Vec<Stroke> {
    target
        .iter()
        .rev()
        .map(|&key| Stroke {
            key,
            pressed: false,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const CAPS: u32 = 0x3A;
    const CTRL: u32 = 0x1D;
    const C: u32 = 0x2E;

    fn rule(from: u32, to: &[u32]) -> RemapRule {
        RemapRule {
            from,
            to: to.to_vec(),
        }
    }

    fn down(key: u32) -> Stroke {
        Stroke { key, pressed: true }
    }

    fn up(key: u32) -> Stroke {
        Stroke {
            key,
            pressed: false,
        }
    }

    #[test]
    fn unknown_keys_pass() {
        let mut remapper = Remapper::new(&[rule(CAPS, &[CTRL])]);
        assert_eq!(remapper.key(C, true), None);
        assert_eq!(remapper.key(C, false), None);
    }

    #[test]
    fn a_shortcut_presses_in_order_and_releases_in_reverse() {
        let mut remapper = Remapper::new(&[rule(CAPS, &[CTRL, C])]);
        assert_eq!(remapper.key(CAPS, true), Some(vec![down(CTRL), down(C)]));
        assert_eq!(remapper.key(CAPS, true), Some(vec![down(C)]));
        assert_eq!(remapper.key(CAPS, false), Some(vec![up(C), up(CTRL)]));
    }

    #[test]
    fn a_disabled_key_is_swallowed() {
        let mut remapper = Remapper::new(&[rule(CAPS, &[])]);
        assert_eq!(remapper.key(CAPS, true), Some(vec![]));
        assert_eq!(remapper.key(CAPS, true), Some(vec![]));
        assert_eq!(remapper.key(CAPS, false), Some(vec![]));
    }

    #[test]
    fn release_follows_the_press_even_after_a_rule_change() {
        let mut remapper = Remapper::new(&[rule(CAPS, &[CTRL])]);
        remapper.key(CAPS, true);
        remapper.set_rules(&[]);
        assert!(!remapper.is_empty());
        assert_eq!(remapper.key(CAPS, false), Some(vec![up(CTRL)]));
        assert!(remapper.is_empty());
    }

    #[test]
    fn a_key_pressed_before_the_rule_is_released_normally() {
        let mut remapper = Remapper::new(&[]);
        assert_eq!(remapper.key(CAPS, true), None);
        remapper.set_rules(&[rule(CAPS, &[CTRL])]);
        assert_eq!(remapper.key(CAPS, false), None);
    }

    #[test]
    fn release_all_lets_go_of_everything() {
        let mut remapper = Remapper::new(&[rule(CAPS, &[CTRL])]);
        remapper.key(CAPS, true);
        assert_eq!(remapper.release_all(), vec![up(CTRL)]);
        assert_eq!(remapper.release_all(), vec![]);
    }
}
