//! Key-hold state machine. No system dependency: the platform feeds it events
//! and applies the effects it returns.

use std::collections::HashSet;

use super::tables::VariantTable;

/// Time each accent stays while the key is held, when they are written in place.
const CYCLE_MS: u32 = 700;

/// Kind of a key, decided by the platform.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyKind {
    /// Digit from 1 to 9, whatever the layout (top row or numeric keypad).
    Digit(u8),
    Left,
    Right,
    Enter,
    Escape,
    /// Shift or Caps Lock: interrupts nothing.
    Shift,
    /// Ctrl, Alt, Win or AltGr.
    Modifier,
    /// Dead key (accent waiting for its letter).
    Dead,
    Other,
}

#[derive(Debug, Clone, Copy)]
pub struct KeyEvent {
    /// Physical identifier of the key, platform-specific.
    pub code: u32,
    pub pressed: bool,
    pub kind: KeyKind,
    /// Character the key would produce, if known.
    pub ch: Option<char>,
    /// True if Ctrl, Alt, Win or AltGr is down.
    pub shortcut: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    StartTimer {
        generation: u64,
        ms: u32,
    },
    StopTimer,
    Show {
        variants: Vec<char>,
    },
    Select {
        index: usize,
    },
    Hide,
    /// Erase the letter already typed and write this character.
    Replace {
        ch: char,
    },
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Output {
    /// The key must not reach the application.
    pub swallow: bool,
    pub effects: Vec<Effect>,
}

enum State {
    Idle,
    /// Letter down, delay running.
    Pending {
        code: u32,
        letter: Option<char>,
        variants: Vec<char>,
        generation: u64,
    },
    /// Popup shown.
    Picking {
        code: u32,
        variants: Vec<char>,
        selected: Option<usize>,
        /// Auto-hide timer, if armed.
        hide_timer: Option<u64>,
    },
    /// No popup: the accents follow one another in the text while the key is held.
    Cycling {
        code: u32,
        /// The accents, then the letter itself.
        choices: Vec<char>,
        index: usize,
        generation: u64,
    },
}

pub struct AccentMachine {
    table: VariantTable,
    hold_ms: u32,
    /// Time before the popup closes by itself.
    auto_hide_ms: Option<u32>,
    /// The popup cannot be seen here: write the accents in place.
    in_place: bool,
    state: State,
    generation: u64,
    /// Keys physically down, to recognise repeats.
    held: HashSet<u32>,
    /// Swallowed presses: their release must be swallowed too.
    swallowed: HashSet<u32>,
    /// Letter whose repeats stay swallowed until it is released.
    muted: Option<u32>,
    /// A dead key is waiting for its letter.
    dead_pending: bool,
}

impl AccentMachine {
    pub fn new(table: VariantTable, hold_ms: u32) -> Self {
        Self {
            table,
            hold_ms,
            auto_hide_ms: None,
            in_place: false,
            state: State::Idle,
            generation: 0,
            held: HashSet::new(),
            swallowed: HashSet::new(),
            muted: None,
            dead_pending: false,
        }
    }

    /// Closes the popup after this long without action. `None`: it stays open.
    pub fn with_auto_hide(mut self, ms: Option<u32>) -> Self {
        self.auto_hide_ms = ms;
        self
    }

    /// Writes the accents one after the other instead of showing the popup.
    pub fn set_in_place(&mut self, in_place: bool) {
        self.in_place = in_place;
    }

    /// True while a delay is running or the popup is shown.
    pub fn is_active(&self) -> bool {
        !matches!(self.state, State::Idle)
    }

    /// `eligible`: false if the feature is inactive in the current context (full
    /// screen, etc.). Only read on the first press of a letter.
    pub fn key(&mut self, event: KeyEvent, eligible: impl FnOnce() -> bool) -> Output {
        self.key_with(event, eligible, Vec::new)
    }

    /// Like [`Self::key`], with the characters the user added to the key. `custom`
    /// is only read on a first press that is not part of a shortcut.
    pub fn key_with(
        &mut self,
        event: KeyEvent,
        eligible: impl FnOnce() -> bool,
        custom: impl FnOnce() -> Vec<char>,
    ) -> Output {
        let mut out = Output::default();
        if !event.pressed {
            self.release(event.code, &mut out);
        } else if !self.held.insert(event.code) {
            self.repeat(event, &mut out);
        } else {
            self.press(event, eligible, custom, &mut out);
        }
        out
    }

    fn release(&mut self, code: u32, out: &mut Output) {
        self.held.remove(&code);
        out.swallow = self.swallowed.remove(&code);
        if self.muted == Some(code) {
            self.muted = None;
        }
        // In place, the accent that is shown stays.
        if matches!(self.state, State::Pending { code: c, .. } | State::Cycling { code: c, .. } if c == code)
        {
            self.state = State::Idle;
            out.effects.push(Effect::StopTimer);
        }
    }

    fn repeat(&mut self, event: KeyEvent, out: &mut Output) {
        if self.muted == Some(event.code) {
            out.swallow = true;
            return;
        }
        match &mut self.state {
            State::Pending { code, .. } if *code == event.code => out.swallow = true,
            State::Picking { .. } if matches!(event.kind, KeyKind::Left | KeyKind::Right) => {
                self.navigate(event.kind, out);
            }
            State::Cycling { .. } if matches!(event.kind, KeyKind::Left | KeyKind::Right) => {
                self.cycle(event.kind == KeyKind::Right, out);
                out.swallow = true;
            }
            _ => out.swallow = self.swallowed.contains(&event.code),
        }
    }

    fn press(
        &mut self,
        event: KeyEvent,
        eligible: impl FnOnce() -> bool,
        custom: impl FnOnce() -> Vec<char>,
        out: &mut Output,
    ) {
        match event.kind {
            // Shift changes nothing, neither to the pending delay nor to the open popup.
            KeyKind::Shift => return,
            KeyKind::Modifier => {
                self.close(out);
                return;
            }
            _ => {}
        }

        if matches!(self.state, State::Picking { .. }) && !event.shortcut && self.pick(event, out) {
            out.swallow = true;
            self.swallowed.insert(event.code);
            return;
        }

        if matches!(self.state, State::Cycling { .. })
            && matches!(event.kind, KeyKind::Left | KeyKind::Right)
            && !event.shortcut
        {
            self.cycle(event.kind == KeyKind::Right, out);
            out.swallow = true;
            self.swallowed.insert(event.code);
            return;
        }

        // Any other key abandons what was in progress.
        self.close(out);

        let after_dead_key = std::mem::replace(&mut self.dead_pending, false);
        if event.kind == KeyKind::Dead {
            self.dead_pending = !after_dead_key;
            return;
        }
        // Digits have no accents, but can have added characters.
        if !matches!(event.kind, KeyKind::Other | KeyKind::Digit(_))
            || event.shortcut
            || after_dead_key
        {
            return;
        }
        let mut variants = custom();
        if event.kind == KeyKind::Other
            && let Some(accents) = event.ch.and_then(|c| self.table.get(c))
        {
            for &accent in accents {
                if !variants.contains(&accent) {
                    variants.push(accent);
                }
            }
        }
        if variants.is_empty() || !eligible() {
            return;
        }
        self.generation += 1;
        self.state = State::Pending {
            code: event.code,
            letter: event.ch,
            variants,
            generation: self.generation,
        };
        out.effects.push(Effect::StartTimer {
            generation: self.generation,
            ms: self.hold_ms,
        });
    }

    /// Handles a key while the popup is open. False: the key does not concern it.
    fn pick(&mut self, event: KeyEvent, out: &mut Output) -> bool {
        let State::Picking {
            variants, selected, ..
        } = &self.state
        else {
            return false;
        };
        match event.kind {
            KeyKind::Digit(d) => {
                let index = usize::from(d).wrapping_sub(1);
                if index >= variants.len() {
                    return false;
                }
                self.choose(index, out);
                true
            }
            KeyKind::Left | KeyKind::Right => {
                self.navigate(event.kind, out);
                true
            }
            KeyKind::Enter => match *selected {
                Some(index) => {
                    self.choose(index, out);
                    true
                }
                None => false,
            },
            KeyKind::Escape => {
                self.close(out);
                true
            }
            _ => false,
        }
    }

    fn navigate(&mut self, kind: KeyKind, out: &mut Output) {
        let State::Picking {
            variants, selected, ..
        } = &mut self.state
        else {
            return;
        };
        let len = variants.len();
        let index = match (kind, *selected) {
            (KeyKind::Right, Some(i)) => (i + 1) % len,
            (KeyKind::Right, None) => 0,
            (_, Some(i)) => (i + len - 1) % len,
            (_, None) => len - 1,
        };
        *selected = Some(index);
        out.swallow = true;
        out.effects.push(Effect::Select { index });
        self.restart_hide_timer(out);
    }

    /// Writes the next accent, or the previous one, over the one shown.
    fn cycle(&mut self, forward: bool, out: &mut Output) {
        let armed = self.arm_timer(CYCLE_MS, out);
        if let State::Cycling {
            choices,
            index,
            generation,
            ..
        } = &mut self.state
        {
            let step = if forward { 1 } else { choices.len() - 1 };
            *index = (*index + step) % choices.len();
            *generation = armed;
            out.effects.push(Effect::Replace {
                ch: choices[*index],
            });
        }
    }

    fn arm_timer(&mut self, ms: u32, out: &mut Output) -> u64 {
        self.generation += 1;
        out.effects.push(Effect::StartTimer {
            generation: self.generation,
            ms,
        });
        self.generation
    }

    /// Restarts the countdown of the open popup.
    fn restart_hide_timer(&mut self, out: &mut Output) {
        let Some(ms) = self.auto_hide_ms else {
            return;
        };
        if matches!(self.state, State::Picking { .. }) {
            let armed = self.arm_timer(ms, out);
            if let State::Picking { hide_timer, .. } = &mut self.state {
                *hide_timer = Some(armed);
            }
        }
    }

    /// Closes the popup: stops its timer and hides it.
    fn hide(&mut self, out: &mut Output) {
        if let State::Picking {
            hide_timer: Some(_),
            ..
        } = self.state
        {
            out.effects.push(Effect::StopTimer);
        }
        self.state = State::Idle;
        out.effects.push(Effect::Hide);
    }

    fn choose(&mut self, index: usize, out: &mut Output) {
        let State::Picking { variants, .. } = &self.state else {
            return;
        };
        let Some(&ch) = variants.get(index) else {
            return;
        };
        self.hide(out);
        out.effects.push(Effect::Replace { ch });
    }

    fn close(&mut self, out: &mut Output) {
        match self.state {
            State::Idle => {}
            State::Pending { .. } | State::Cycling { .. } => {
                self.state = State::Idle;
                out.effects.push(Effect::StopTimer);
            }
            State::Picking { .. } => self.hide(out),
        }
    }

    /// A delay has elapsed: the letter was held, or the popup is to disappear.
    pub fn timeout(&mut self, generation: u64) -> Output {
        let mut out = Output::default();
        match std::mem::replace(&mut self.state, State::Idle) {
            State::Pending {
                code,
                letter,
                variants,
                generation: current,
            } if current == generation && self.in_place => {
                let mut choices = variants;
                choices.extend(letter);
                self.muted = Some(code);
                self.state = State::Cycling {
                    code,
                    // The first step goes to the first accent.
                    index: choices.len() - 1,
                    choices,
                    generation,
                };
                self.cycle(true, &mut out);
            }
            State::Cycling {
                code,
                choices,
                index,
                generation: current,
            } if current == generation => {
                self.state = State::Cycling {
                    code,
                    choices,
                    index,
                    generation,
                };
                self.cycle(true, &mut out);
            }
            State::Pending {
                code,
                variants,
                generation: current,
                ..
            } if current == generation => {
                out.effects.push(Effect::StopTimer);
                out.effects.push(Effect::Show {
                    variants: variants.clone(),
                });
                self.muted = Some(code);
                self.state = State::Picking {
                    code,
                    variants,
                    selected: None,
                    hide_timer: None,
                };
                self.restart_hide_timer(&mut out);
            }
            State::Picking {
                hide_timer: Some(current),
                ..
            } if current == generation => {
                out.effects.push(Effect::StopTimer);
                out.effects.push(Effect::Hide);
            }
            other => self.state = other,
        }
        out
    }

    /// The mouse hovers over the popup: it must not disappear.
    pub fn touch(&mut self) -> Output {
        let mut out = Output::default();
        self.restart_hide_timer(&mut out);
        out
    }

    /// Variant chosen with the mouse.
    pub fn click(&mut self, index: usize) -> Output {
        let mut out = Output::default();
        self.choose(index, &mut out);
        out
    }

    /// Abort: window switch, click elsewhere, etc.
    pub fn cancel(&mut self) -> Output {
        let mut out = Output::default();
        self.close(&mut out);
        self.dead_pending = false;
        out
    }

    /// Forgets keys released without us seeing it (elevated window, session
    /// lock).
    pub fn retain_held(&mut self, still_down: impl Fn(u32) -> bool) {
        let keep = match &self.state {
            State::Pending { code, .. }
            | State::Picking { code, .. }
            | State::Cycling { code, .. } => Some(*code),
            State::Idle => None,
        };
        self.held
            .retain(|&c| Some(c) == keep || self.swallowed.contains(&c) || still_down(c));
        if self.muted.is_some_and(|c| !self.held.contains(&c)) {
            self.muted = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const E: u32 = 69;
    const A: u32 = 65;
    const ONE: u32 = 49;

    fn machine() -> AccentMachine {
        AccentMachine::new(VariantTable::new(&["fr", "ext"]), 400)
    }

    fn event(code: u32, pressed: bool, kind: KeyKind, ch: Option<char>) -> KeyEvent {
        KeyEvent {
            code,
            pressed,
            kind,
            ch,
            shortcut: false,
        }
    }

    fn down(m: &mut AccentMachine, code: u32, kind: KeyKind, ch: Option<char>) -> Output {
        m.key(event(code, true, kind, ch), || true)
    }

    fn up(m: &mut AccentMachine, code: u32) -> Output {
        m.key(event(code, false, KeyKind::Other, None), || true)
    }

    fn letter(m: &mut AccentMachine, code: u32, c: char) -> Output {
        down(m, code, KeyKind::Other, Some(c))
    }

    fn generation_of(out: &Output) -> u64 {
        out.effects
            .iter()
            .find_map(|e| match e {
                Effect::StartTimer { generation, .. } => Some(*generation),
                _ => None,
            })
            .expect("a timer should have started")
    }

    fn written(out: &Output) -> Option<char> {
        out.effects.iter().find_map(|e| match e {
            Effect::Replace { ch } => Some(*ch),
            _ => None,
        })
    }

    #[test]
    fn in_place_the_accents_follow_one_another_until_the_release() {
        let mut m = AccentMachine::new(VariantTable::new(&["fr"]), 400);
        m.set_in_place(true);
        let first = letter(&mut m, A, 'a');
        let mut generation = generation_of(&first);
        let mut seen = String::new();
        for _ in 0..5 {
            let out = m.timeout(generation);
            assert!(!out.effects.iter().any(|e| matches!(e, Effect::Show { .. })));
            generation = generation_of(&out);
            seen.extend(written(&out));
            // The repeats of the key write nothing.
            assert!(letter(&mut m, A, 'a').swallow);
        }
        // Every accent, the letter itself, then again.
        let cycle: Vec<char> = seen.chars().collect();
        assert!(cycle.contains(&'à') && cycle.contains(&'a'), "{seen}");

        // The arrows go faster, both ways.
        let next = written(&down(&mut m, 39, KeyKind::Right, None));
        up(&mut m, 39);
        let back = down(&mut m, 37, KeyKind::Left, None);
        assert!(back.swallow);
        assert_eq!(written(&back), cycle.last().copied());
        assert_ne!(next, written(&back));

        // Released: the accent stays, and the next letter is free.
        let out = up(&mut m, A);
        assert_eq!(out.effects, [Effect::StopTimer]);
        assert!(!m.is_active());
        assert_eq!(m.timeout(generation_of(&back)), Output::default());
        assert!(!letter(&mut m, E, 'e').swallow);
    }

    /// Holds "e" until the popup opens.
    fn open(m: &mut AccentMachine) {
        let g = generation_of(&letter(m, E, 'e'));
        let out = m.timeout(g);
        assert!(matches!(
            out.effects[..],
            [Effect::StopTimer, Effect::Show { .. }]
        ));
    }

    fn held(
        m: &mut AccentMachine,
        code: u32,
        kind: KeyKind,
        ch: Option<char>,
        added: &[char],
    ) -> Output {
        m.key_with(event(code, true, kind, ch), || true, || added.to_vec())
    }

    fn shown(m: &mut AccentMachine, out: &Output) -> Vec<char> {
        m.timeout(generation_of(out))
            .effects
            .into_iter()
            .find_map(|effect| match effect {
                Effect::Show { variants } => Some(variants),
                _ => None,
            })
            .expect("the popup should have opened")
    }

    #[test]
    fn added_characters_work_on_a_digit_key() {
        let mut m = machine();
        let out = held(&mut m, ONE, KeyKind::Digit(1), None, &['@', '#']);
        assert!(!out.swallow);
        assert_eq!(shown(&mut m, &out), ['@', '#']);
        // With the popup open, another digit key picks.
        up(&mut m, ONE);
        let out = down(&mut m, 50, KeyKind::Digit(2), None);
        assert!(out.swallow);
        assert!(out.effects.contains(&Effect::Replace { ch: '#' }));
    }

    #[test]
    fn added_characters_come_before_accents_without_duplicates() {
        let mut m = machine();
        let out = held(&mut m, E, KeyKind::Other, Some('e'), &['€', 'é']);
        let variants = shown(&mut m, &out);
        assert_eq!(variants[..2], ['€', 'é']);
        assert_eq!(variants.iter().filter(|&&c| c == 'é').count(), 1);
    }

    #[test]
    fn no_added_character_leaves_digits_alone() {
        let mut m = machine();
        assert_eq!(
            down(&mut m, ONE, KeyKind::Digit(1), None),
            Output::default()
        );
    }

    #[test]
    fn the_letter_passes_through_immediately() {
        let mut m = machine();
        let out = letter(&mut m, E, 'e');
        assert!(!out.swallow);
        assert_eq!(
            out.effects,
            [Effect::StartTimer {
                generation: 1,
                ms: 400
            }]
        );
    }

    #[test]
    fn short_press_does_nothing() {
        let mut m = machine();
        let g = generation_of(&letter(&mut m, E, 'e'));
        let out = up(&mut m, E);
        assert!(!out.swallow);
        assert_eq!(out.effects, [Effect::StopTimer]);
        assert_eq!(m.timeout(g), Output::default());
    }

    #[test]
    fn repeats_are_swallowed_but_not_the_release() {
        let mut m = machine();
        letter(&mut m, E, 'e');
        assert!(letter(&mut m, E, 'e').swallow);
        assert!(!up(&mut m, E).swallow);
    }

    #[test]
    fn digit_replaces_the_letter_and_its_release_is_swallowed() {
        let mut m = machine();
        open(&mut m);
        let out = down(&mut m, ONE + 1, KeyKind::Digit(2), None);
        assert!(out.swallow);
        assert_eq!(out.effects, [Effect::Hide, Effect::Replace { ch: 'é' }]);
        assert!(up(&mut m, ONE + 1).swallow);
        assert!(!m.is_active());
    }

    #[test]
    fn popup_stays_after_releasing_the_letter() {
        let mut m = machine();
        open(&mut m);
        let out = up(&mut m, E);
        assert!(!out.swallow);
        assert!(out.effects.is_empty());
        assert!(m.is_active());
    }

    #[test]
    fn held_letter_stays_muted_after_a_choice() {
        let mut m = machine();
        open(&mut m);
        down(&mut m, ONE, KeyKind::Digit(1), None);
        assert!(letter(&mut m, E, 'e').swallow);
        up(&mut m, E);
        assert!(!letter(&mut m, E, 'e').swallow);
    }

    #[test]
    fn fast_typing_cancels_and_restarts() {
        let mut m = machine();
        let first = generation_of(&letter(&mut m, E, 'e'));
        let out = letter(&mut m, A, 'a');
        assert!(!out.swallow);
        assert_eq!(
            out.effects,
            [
                Effect::StopTimer,
                Effect::StartTimer {
                    generation: first + 1,
                    ms: 400
                }
            ]
        );
        assert_eq!(m.timeout(first), Output::default());
        assert!(!up(&mut m, E).swallow);
        assert!(m.is_active());
    }

    #[test]
    fn other_key_closes_the_popup_and_is_typed() {
        let mut m = machine();
        open(&mut m);
        let out = down(&mut m, 32, KeyKind::Other, Some(' '));
        assert!(!out.swallow);
        assert_eq!(out.effects, [Effect::Hide]);
    }

    #[test]
    fn digit_out_of_range_is_typed() {
        let mut m = AccentMachine::new(VariantTable::new(&["fr"]), 400);
        open(&mut m);
        let out = down(&mut m, ONE + 8, KeyKind::Digit(9), None);
        assert!(!out.swallow);
        assert_eq!(out.effects, [Effect::Hide]);
    }

    #[test]
    fn escape_closes_and_is_swallowed() {
        let mut m = machine();
        open(&mut m);
        let out = down(&mut m, 27, KeyKind::Escape, None);
        assert!(out.swallow);
        assert_eq!(out.effects, [Effect::Hide]);
        assert!(up(&mut m, 27).swallow);
    }

    #[test]
    fn arrows_navigate_and_wrap_then_enter_validates() {
        let mut m = machine();
        open(&mut m);
        let left = down(&mut m, 37, KeyKind::Left, None);
        assert_eq!(left.effects, [Effect::Select { index: 8 }]);
        assert!(up(&mut m, 37).swallow);
        let right = down(&mut m, 39, KeyKind::Right, None);
        assert_eq!(right.effects, [Effect::Select { index: 0 }]);
        let repeated = down(&mut m, 39, KeyKind::Right, None);
        assert!(repeated.swallow);
        assert_eq!(repeated.effects, [Effect::Select { index: 1 }]);
        let enter = down(&mut m, 13, KeyKind::Enter, None);
        assert!(enter.swallow);
        assert_eq!(enter.effects, [Effect::Hide, Effect::Replace { ch: 'é' }]);
    }

    #[test]
    fn enter_without_selection_is_typed() {
        let mut m = machine();
        open(&mut m);
        let out = down(&mut m, 13, KeyKind::Enter, None);
        assert!(!out.swallow);
        assert_eq!(out.effects, [Effect::Hide]);
    }

    #[test]
    fn shift_does_not_interrupt() {
        let mut m = machine();
        open(&mut m);
        assert_eq!(down(&mut m, 160, KeyKind::Shift, None), Output::default());
        assert!(m.is_active());
    }

    #[test]
    fn shortcuts_are_not_eligible_and_close() {
        let mut m = machine();
        let ctrl_e = KeyEvent {
            shortcut: true,
            ..event(E, true, KeyKind::Other, Some('e'))
        };
        assert_eq!(m.key(ctrl_e, || true), Output::default());
        up(&mut m, E);

        letter(&mut m, E, 'e');
        let out = down(&mut m, 162, KeyKind::Modifier, None);
        assert_eq!(out.effects, [Effect::StopTimer]);
    }

    #[test]
    fn letter_after_a_dead_key_is_not_eligible() {
        let mut m = machine();
        down(&mut m, 221, KeyKind::Dead, None);
        up(&mut m, 221);
        assert_eq!(letter(&mut m, E, 'e'), Output::default());
        up(&mut m, E);
        assert!(
            m.key(event(A, true, KeyKind::Other, Some('a')), || true)
                .effects
                .len()
                == 1
        );
    }

    #[test]
    fn ineligible_context_is_ignored() {
        let mut m = machine();
        let out = m.key(event(E, true, KeyKind::Other, Some('e')), || false);
        assert_eq!(out, Output::default());
        assert!(!letter(&mut m, E, 'e').swallow);
    }

    #[test]
    fn click_chooses_and_cancel_hides() {
        let mut m = machine();
        open(&mut m);
        assert_eq!(
            m.click(2).effects,
            [Effect::Hide, Effect::Replace { ch: 'ê' }]
        );
        assert_eq!(m.click(2), Output::default());
        up(&mut m, E);
        open(&mut m);
        assert_eq!(m.cancel().effects, [Effect::Hide]);
    }

    fn auto_hiding() -> AccentMachine {
        machine().with_auto_hide(Some(3000))
    }

    fn open_auto(m: &mut AccentMachine) -> u64 {
        let g = generation_of(&letter(m, E, 'e'));
        generation_of(&m.timeout(g))
    }

    #[test]
    fn popup_disappears_after_the_configured_delay() {
        let mut m = auto_hiding();
        let g = open_auto(&mut m);
        assert_eq!(m.timeout(g).effects, [Effect::StopTimer, Effect::Hide]);
        assert!(!m.is_active());
        // The letter, still down, does not start repeating.
        assert!(letter(&mut m, E, 'e').swallow);
    }

    #[test]
    fn navigating_or_hovering_restarts_the_countdown() {
        let mut m = auto_hiding();
        let first = open_auto(&mut m);
        let second = generation_of(&down(&mut m, 39, KeyKind::Right, None));
        assert_eq!(m.timeout(first), Output::default());
        let third = generation_of(&m.touch());
        assert_eq!(m.timeout(second), Output::default());
        assert!(m.is_active());
        assert_eq!(m.timeout(third).effects, [Effect::StopTimer, Effect::Hide]);
    }

    #[test]
    fn choosing_stops_the_countdown() {
        let mut m = auto_hiding();
        let g = open_auto(&mut m);
        let out = down(&mut m, ONE, KeyKind::Digit(1), None);
        assert_eq!(
            out.effects,
            [Effect::StopTimer, Effect::Hide, Effect::Replace { ch: 'è' }]
        );
        assert_eq!(m.timeout(g), Output::default());
    }

    #[test]
    fn lost_releases_are_forgotten() {
        let mut m = machine();
        letter(&mut m, E, 'e');
        m.cancel();
        m.retain_held(|_| false);
        assert_eq!(letter(&mut m, E, 'e').effects.len(), 1);
    }
}
