//! Unified Linux keyboard engine powering Keyboard Test capture, Remapping,
//! Accents, Key Display, the text expander, and sound preview.
//!
//! Automatically selects the best available input backend:
//! 1. Linux `evdev` (`/dev/input/event*`) when the user has read access (e.g.
//!    member of the `input` group), working identically on Wayland and X11.
//! 2. X11 `XInput2` (`XI_RawKeyPress` / `XI_RawKeyRelease`) fallback when
//!    `/dev/input/event*` is unreadable, working out-of-the-box on X11 and
//!    XWayland without special permissions.

use std::collections::VecDeque;
use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Read};
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::io::AsRawFd;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use lb_core::accents::{AccentMachine, Effect, KeyEvent, KeyKind, VariantTable};
use lb_core::config::{Config, KeyDisplayMode};
use lb_core::keydisplay::{KeyDisplay, Press, legend};
use lb_core::remap::Remapper;
use lb_core::shortcut::{Combo, Modifiers};
use lb_core::snippets::{self, Expander, Hit};
use lb_core::sounds;
use x11rb::connection::Connection;
use x11rb::protocol::Event;
use x11rb::protocol::xinput::{ConnectionExt as _, EventMask as XiEventMask, XIEventMask};
use x11rb::protocol::xproto::{ConnectionExt as _, KeyButMask};

use crate::inject::{ExpectedEvent, InjectionResult};
use crate::session::local_time;
use crate::x11::Display;
use crate::{desktop, foreground, inject, layout};

/// After this pause, a word is considered left: clicks are not observed here.
const FORGET_AFTER: Duration = Duration::from_secs(5);
/// Fallback deaf window when an external injector (`xdotool`) is used, and
/// expiry timeout for expected XTest echo events.
const OWN_KEYS: Duration = Duration::from_millis(250);

const EV_SYN: u16 = 0;
const SYN_DROPPED: u16 = 3;
const EV_KEY: u16 = 1;
const KEY_LEFTCTRL: usize = 29;
const KEY_A: usize = 30;
const KEY_LEFTSHIFT: usize = 42;
const KEY_Z: usize = 44;
const KEY_RIGHTSHIFT: usize = 54;
const KEY_LEFTALT: usize = 56;
const KEY_RIGHTCTRL: usize = 97;
const KEY_RIGHTALT: usize = 100;
const KEY_LEFTMETA: usize = 125;
const KEY_RIGHTMETA: usize = 126;
const LED_CAPSL: usize = 1;

/// `EVIOCGBIT(EV_KEY, len)` ioctl number on Linux.
fn eviocgbit_key(len: usize) -> libc::c_ulong {
    // _IOC(_IOC_READ=2, 'E'=0x45, 0x20 + EV_KEY, len)
    (2u64 << 30) | ((len as u64) << 16) | ((b'E' as u64) << 8) | (0x20 + u64::from(EV_KEY))
}

/// `EVIOCGKEY(len)` ioctl number on Linux: live pressed-key bitmask.
fn eviocgkey(len: usize) -> libc::c_ulong {
    (2u64 << 30) | ((len as u64) << 16) | ((b'E' as u64) << 8) | 0x18
}

/// `EVIOCGLED(len)` ioctl number on Linux: live LED state bitmask.
fn eviocgled(len: usize) -> libc::c_ulong {
    (2u64 << 30) | ((len as u64) << 16) | ((b'E' as u64) << 8) | 0x19
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Options {
    pub accept_injected: bool,
}

/// Key seen by the keyboard test or shortcut recorder.
#[derive(Debug, Clone, Copy)]
pub struct KeyReport {
    /// Identifier from `lb_core::keys`.
    pub key: u32,
    pub pressed: bool,
    /// Monotonic clock, in milliseconds.
    pub time: u32,
}

pub type Listener = Box<dyn Fn(KeyReport) + Send>;

struct Shared {
    config: Config,
    listener: Option<Listener>,
    custom_sound: Option<Vec<i16>>,
    shortcuts: Vec<(usize, Combo)>,
    config_dirty: bool,
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The running Linux keyboard engine. Dropping it stops the background thread.
pub struct Engine {
    shared: Arc<Mutex<Shared>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Engine {
    pub fn start(config: Config, _options: Options) -> Result<Self, String> {
        let evdev_files = open_evdev_keyboards();
        let use_evdev = !evdev_files.is_empty();
        let x11_display = if !use_evdev {
            open_xinput2_display()
        } else {
            None
        };

        if !use_evdev && x11_display.is_none() {
            return Err(
                "keyboard engine unavailable: grant /dev/input read access (e.g. `usermod -aG input $USER`) or run under X11/XWayland"
                    .into(),
            );
        }

        let shared = Arc::new(Mutex::new(Shared {
            config,
            listener: None,
            custom_sound: None,
            shortcuts: Vec::new(),
            config_dirty: true,
        }));
        let stop = Arc::new(AtomicBool::new(false));

        let thread_shared = shared.clone();
        let thread_stop = stop.clone();
        let thread = std::thread::Builder::new()
            .name("lb-hook".into())
            .spawn(move || {
                if use_evdev {
                    run_evdev(evdev_files, thread_shared, thread_stop);
                } else if let Some(display) = x11_display {
                    run_xinput2(display, thread_shared, thread_stop);
                }
            })
            .map_err(|error| error.to_string())?;

        Ok(Self {
            shared,
            stop,
            thread: Some(thread),
        })
    }

    pub fn set_config(&self, config: Config) {
        let mut shared = lock(&self.shared);
        shared.config = config;
        shared.config_dirty = true;
    }

    pub fn set_capture(&self, listener: Option<Listener>) {
        lock(&self.shared).listener = listener;
    }

    pub fn preview_sound(&self, sound: &str, volume: u32) {
        let samples = if sound == sounds::CUSTOM {
            lock(&self.shared).custom_sound.clone()
        } else {
            sounds::render(sound, 0, false)
        };
        if let Some(samples) = samples {
            inject::play_pcm(samples, volume);
        }
    }

    pub fn set_custom_sound(&self, samples: Vec<i16>) {
        lock(&self.shared).custom_sound = (!samples.is_empty()).then_some(samples);
    }

    pub fn set_shortcuts(&self, _window: isize, combos: Vec<(usize, Combo)>) {
        lock(&self.shared).shortcuts = combos;
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Authoritative live modifier snapshot queried from X11 (`query_pointer`) or
/// kernel `evdev` (`EVIOCGKEY` / `EVIOCGLED`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct LiveModifiers {
    ctrl: bool,
    shift: bool,
    alt: bool,
    win: bool,
    altgr: bool,
    caps: bool,
}

/// Modifier transitions already sitting in our buffered event queue behind the
/// event currently being processed.
#[derive(Debug, Clone, Copy, Default)]
struct PendingModifierEvents {
    ctrl_press: bool,
    ctrl_release: bool,
    shift_press: bool,
    shift_release: bool,
    alt_press: bool,
    alt_release: bool,
    win_press: bool,
    win_release: bool,
    altgr_press: bool,
    altgr_release: bool,
    caps_press: bool,
}

impl PendingModifierEvents {
    fn record(&mut self, scancode: u32, pressed: bool) {
        match scancode {
            0x1D | 0x11D => {
                if pressed {
                    self.ctrl_press = true;
                } else {
                    self.ctrl_release = true;
                }
            }
            0x2A | 0x36 => {
                if pressed {
                    self.shift_press = true;
                } else {
                    self.shift_release = true;
                }
            }
            0x38 => {
                if pressed {
                    self.alt_press = true;
                } else {
                    self.alt_release = true;
                }
            }
            0x138 => {
                if pressed {
                    self.altgr_press = true;
                } else {
                    self.altgr_release = true;
                }
            }
            0x15B | 0x15C => {
                if pressed {
                    self.win_press = true;
                } else {
                    self.win_release = true;
                }
            }
            0x3A if pressed => self.caps_press = true,
            _ => {}
        }
    }
}

/// Tracks left and right modifier keys independently and reconciles against
/// live OS state so missed release events (e.g. during grabs or focus changes)
/// can never lock out text expansion, accents, or key display.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct ModifierState {
    left_ctrl: bool,
    right_ctrl: bool,
    left_shift: bool,
    right_shift: bool,
    left_alt: bool,
    altgr: bool,
    left_win: bool,
    right_win: bool,
    caps: bool,
}

impl ModifierState {
    fn update(&mut self, key: u32, pressed: bool) {
        match key {
            0x1D => self.left_ctrl = pressed,
            0x11D => self.right_ctrl = pressed,
            0x2A => self.left_shift = pressed,
            0x36 => self.right_shift = pressed,
            0x38 => self.left_alt = pressed,
            0x138 => self.altgr = pressed,
            0x15B => self.left_win = pressed,
            0x15C => self.right_win = pressed,
            0x3A if pressed => self.caps = !self.caps,
            _ => {}
        }
    }

    fn ctrl(self) -> bool {
        self.left_ctrl || self.right_ctrl
    }

    fn shift(self) -> bool {
        self.left_shift || self.right_shift
    }

    fn alt(self) -> bool {
        self.left_alt
    }

    fn win(self) -> bool {
        self.left_win || self.right_win
    }

    fn any_held(self) -> bool {
        self.ctrl() || self.shift() || self.alt() || self.win() || self.altgr
    }

    fn modifiers(self) -> Modifiers {
        Modifiers {
            ctrl: self.ctrl(),
            shift: self.shift(),
            alt: self.alt(),
            win: self.win(),
        }
    }

    fn sync_from(&mut self, live: LiveModifiers) {
        self.left_ctrl = live.ctrl;
        self.right_ctrl = false;
        self.left_shift = live.shift;
        self.right_shift = false;
        self.left_alt = live.alt;
        self.altgr = live.altgr;
        self.left_win = live.win;
        self.right_win = false;
        self.caps = live.caps;
    }

    /// Reconciles tracked state against a live OS query while respecting any
    /// modifier transitions already buffered in `pending` behind the current key.
    fn reconcile(&mut self, live: LiveModifiers, pending: PendingModifierEvents) {
        if self.ctrl() && !live.ctrl && !pending.ctrl_release {
            self.left_ctrl = false;
            self.right_ctrl = false;
        } else if !self.ctrl() && live.ctrl && !pending.ctrl_press {
            self.left_ctrl = true;
        }

        if self.shift() && !live.shift && !pending.shift_release {
            self.left_shift = false;
            self.right_shift = false;
        } else if !self.shift() && live.shift && !pending.shift_press {
            self.left_shift = true;
        }

        if self.alt() && !live.alt && !pending.alt_release {
            self.left_alt = false;
        } else if !self.alt() && live.alt && !pending.alt_press {
            self.left_alt = true;
        }

        if self.win() && !live.win && !pending.win_release {
            self.left_win = false;
            self.right_win = false;
        } else if !self.win() && live.win && !pending.win_press {
            self.left_win = true;
        }

        if self.altgr && !live.altgr && !pending.altgr_release {
            self.altgr = false;
        } else if !self.altgr && live.altgr && !pending.altgr_press {
            self.altgr = true;
        }

        if !pending.caps_press {
            self.caps = live.caps;
        }
    }
}

/// Filters our own XTest keystroke echoes out of the XInput2 stream while
/// preserving every live user keystroke typed right before or after expansion.
struct InjectionFilter {
    expected: VecDeque<ExpectedEvent>,
    deadline: Instant,
}

impl InjectionFilter {
    fn new() -> Self {
        Self {
            expected: VecDeque::new(),
            deadline: Instant::now(),
        }
    }

    fn push(&mut self, events: Vec<ExpectedEvent>, now: Instant) {
        if events.is_empty() {
            return;
        }
        self.expected.extend(events);
        self.deadline = now + OWN_KEYS;
    }

    /// Returns `true` if `(code, pressed)` matches our next expected injected
    /// echo (skipping only leading `optional` defensive pre-releases).
    fn consume(&mut self, code: u8, pressed: bool, now: Instant) -> bool {
        if self.expected.is_empty() {
            return false;
        }
        if now > self.deadline {
            self.expected.clear();
            return false;
        }
        let mut matched_idx = None;
        for (idx, item) in self.expected.iter().enumerate() {
            if item.code == code && item.pressed == pressed {
                matched_idx = Some(idx);
                break;
            }
            if !item.optional {
                break;
            }
        }
        let Some(idx) = matched_idx else {
            return false;
        };
        for _ in 0..=idx {
            self.expected.pop_front();
        }
        if self.expected.iter().all(|item| item.optional) {
            self.expected.clear();
        }
        true
    }
}

struct Processor {
    config: Config,
    is_evdev: bool,
    remapper: Remapper,
    accents: AccentMachine,
    key_display: KeyDisplay,
    modifiers: ModifierState,
    layout_id: String,
    accent_timer: Option<(u64, Instant)>,
    expander: Expander,
    /// Read only while the text expander is on.
    keymap: Option<layout::Keymap>,
    last_typed: Instant,
    deaf_until: Instant,
    injected_events: Vec<ExpectedEvent>,
    epoch: Instant,
}

impl Processor {
    fn new(config: Config, is_evdev: bool) -> Self {
        let remapper = Remapper::new(&config.remap.rules);
        let accents = AccentMachine::new(
            VariantTable::new(&config.accents.languages),
            config.accents.hold_ms,
        )
        .with_auto_hide(config.accents.auto_hide_ms());
        let mut key_display = KeyDisplay::default();
        key_display.configure(
            (config.key_display.mode == KeyDisplayMode::Chosen)
                .then_some(config.key_display.chosen.as_slice()),
            config.key_display.duration_secs * 1000,
        );
        let mut processor = Self {
            config,
            is_evdev,
            remapper,
            accents,
            key_display,
            modifiers: ModifierState::default(),
            layout_id: layout::active_layout_id(),
            accent_timer: None,
            expander: Expander::default(),
            keymap: None,
            last_typed: Instant::now(),
            deaf_until: Instant::now(),
            injected_events: Vec::new(),
            epoch: Instant::now(),
        };
        processor.configure_expander();
        processor
    }

    fn sync_modifiers(&mut self, live: LiveModifiers) {
        self.modifiers.sync_from(live);
    }

    fn reconcile_modifiers(&mut self, live: LiveModifiers, pending: PendingModifierEvents) {
        self.modifiers.reconcile(live, pending);
    }

    fn take_injected_events(&mut self) -> Vec<ExpectedEvent> {
        std::mem::take(&mut self.injected_events)
    }

    fn record_injection(&mut self, result: InjectionResult) {
        if !result.x11_events.is_empty() {
            self.injected_events.extend(result.x11_events);
        } else if result.used_external && !self.is_evdev {
            // Fallback deaf window only when an external X11 tool (`xdotool`)
            // injected events whose exact keycode stream we do not observe.
            self.deaf_until = Instant::now() + OWN_KEYS;
        }
    }

    fn configure_expander(&mut self) {
        let snippets = &self.config.snippets;
        let items = if snippets.enabled {
            snippets.items.as_slice()
        } else {
            &[]
        };
        self.expander
            .set(items, snippets.trigger, snippets.follow_case);
        self.keymap = (!self.expander.is_empty()).then(layout::Keymap::load);
    }

    /// Text expander. The keys cannot be held back here: the abbreviation is
    /// already on screen, last character included.
    fn follow_typing(&mut self, key: u32) {
        let Some(keymap) = &self.keymap else {
            return;
        };
        if Instant::now() < self.deaf_until {
            return;
        }
        if self.last_typed.elapsed() > FORGET_AFTER {
            self.expander.reset();
        }
        self.last_typed = Instant::now();
        if lb_core::keys::is_modifier(key) || key == 0x3A {
            return;
        }
        if self.modifiers.ctrl() || self.modifiers.alt() || self.modifiers.win() {
            self.expander.reset();
            return;
        }
        let ch = match key {
            0x0E => {
                self.expander.backspace();
                return;
            }
            0x1C | 0x11C => Some('\n'),
            0x0F => Some('\t'),
            _ => keymap.char(
                key,
                self.modifiers.shift(),
                self.modifiers.caps,
                self.modifiers.altgr,
            ),
        };
        let Some(ch) = ch else {
            self.expander.reset();
            return;
        };
        // Enter may have sent the message, Tab may have left the field.
        if let Some(hit) = self.expander.typed(ch)
            && !matches!(hit.delimiter, Some('\n' | '\t'))
        {
            self.expand(hit);
        }
    }

    fn expand(&mut self, hit: Hit) {
        let Some((snippet_text, plain_enter, excluded_apps)) =
            self.config.snippets.items.get(hit.index).map(|s| {
                (
                    s.text.clone(),
                    self.config.snippets.plain_enter,
                    self.config.snippets.excluded_apps.clone(),
                )
            })
        else {
            return;
        };
        if foreground::is_blocked(&excluded_apps)
            || (foreground::is_ours() && !snippets::TRYING.load(Ordering::Relaxed))
        {
            return;
        }
        // Cancel any pending accent hold on the completing character so it
        // cannot fire over the expanded text.
        let cancel_effects = self.accents.cancel().effects;
        self.apply_effects(cancel_effects);

        let clipboard = snippets::wants_clipboard(&snippet_text)
            .then(desktop::clipboard_text)
            .flatten();
        let expanded = snippets::expand(
            &snippet_text,
            hit.case,
            local_time(),
            snippets::current_date_pattern(),
            clipboard.as_deref(),
        );
        let delimiter = hit.delimiter.filter(|_| !expanded.has_cursor);
        let text = expanded.text + delimiter.map(String::from).unwrap_or_default().as_str();
        let result = inject::type_text(hit.erase + 1, &text, expanded.left, plain_enter);
        self.record_injection(result);
    }

    fn apply_config(&mut self, config: Config) {
        // Once remapping is off, releases no longer reach the remapper: let go
        // of what it still holds.
        if !config.remap.enabled {
            inject::send_strokes(&self.remapper.release_all());
        }
        self.remapper.set_rules(&config.remap.rules);
        self.accents = AccentMachine::new(
            VariantTable::new(&config.accents.languages),
            config.accents.hold_ms,
        )
        .with_auto_hide(config.accents.auto_hide_ms());
        self.key_display.configure(
            (config.key_display.mode == KeyDisplayMode::Chosen)
                .then_some(config.key_display.chosen.as_slice()),
            config.key_display.duration_secs * 1000,
        );
        self.accent_timer = None;
        self.layout_id = layout::active_layout_id();
        self.config = config;
        self.configure_expander();
    }

    fn sync(&mut self, shared: &Mutex<Shared>) {
        let mut guard = lock(shared);
        if guard.config_dirty {
            let next = guard.config.clone();
            guard.config_dirty = false;
            drop(guard);
            self.apply_config(next);
        }
    }

    fn tick_timers(&mut self) {
        if let Some((generation, deadline)) = self.accent_timer
            && Instant::now() >= deadline
        {
            self.accent_timer = None;
            let output = self.accents.timeout(generation);
            self.apply_effects(output.effects);
        }
    }

    fn handle_key(&mut self, key: u32, pressed: bool, repeat: bool, shared: &Mutex<Shared>) {
        self.sync(shared);
        let time = self.epoch.elapsed().as_millis() as u32;

        // Always keep modifier tracking up to date, even while a capture
        // listener or fallback deaf window is active.
        if !repeat {
            self.modifiers.update(key, pressed);
        }

        // 1. Keyboard test / shortcut capture listener.
        {
            let guard = lock(shared);
            if let Some(listener) = &guard.listener {
                if !repeat {
                    listener(KeyReport { key, pressed, time });
                }
                return;
            }
        }

        // 2. Remapping.
        if self.config.remap.enabled
            && !self.remapper.is_empty()
            && !foreground::is_ours()
            && let Some(strokes) = self.remapper.key(key, pressed)
        {
            inject::send_strokes(&strokes);
            return;
        }

        // 3. Key Display state tracking.
        if self.config.key_display.enabled
            && !repeat
            && !foreground::is_blocked(&self.config.key_display.excluded_apps)
        {
            let typed = layout::translate_key(
                key,
                self.modifiers.shift(),
                self.modifiers.caps,
                &self.layout_id,
            );
            let cap = legend(key).map(str::to_string).unwrap_or_else(|| {
                typed
                    .map(|c| c.to_ascii_uppercase().to_string())
                    .unwrap_or_else(|| format!("0x{key:X}"))
            });
            if pressed {
                self.key_display.press(
                    Press {
                        key,
                        modifiers: self.modifiers.modifiers(),
                        altgr: self.modifiers.altgr,
                        typed,
                        legend: &cap,
                    },
                    time,
                );
            } else {
                self.key_display.release(key, time);
            }
        }

        // 4. Accents state machine.
        if self.config.accents.enabled {
            let ch = layout::translate_key(
                key,
                self.modifiers.shift(),
                self.modifiers.caps,
                &self.layout_id,
            );
            let kind = classify_key(key);
            let shortcut = self.modifiers.ctrl()
                || self.modifiers.alt()
                || self.modifiers.win()
                || self.modifiers.altgr;
            let excluded = &self.config.accents.excluded_apps;
            let no_fullscreen = self.config.accents.disable_in_fullscreen;
            let output = self.accents.key_with(
                KeyEvent {
                    code: key,
                    pressed,
                    kind,
                    ch,
                    shortcut,
                },
                || {
                    !foreground::is_blocked(excluded)
                        && !(no_fullscreen && foreground::is_fullscreen())
                },
                || self.config.accents.custom_chars(key, &self.layout_id),
            );
            self.apply_effects(output.effects);
        }

        // 5. Text expander.
        if pressed {
            self.follow_typing(key);
        }
    }

    fn apply_effects(&mut self, effects: Vec<Effect>) {
        for effect in effects {
            match effect {
                Effect::StartTimer { generation, ms } => {
                    self.accent_timer = Some((
                        generation,
                        Instant::now() + Duration::from_millis(u64::from(ms)),
                    ));
                }
                Effect::StopTimer => self.accent_timer = None,
                Effect::Replace { ch } => {
                    let result = inject::replace_with(ch);
                    self.record_injection(result);
                    self.expander.replace_last(ch);
                }
                Effect::Show { .. } | Effect::Select { .. } | Effect::Hide => {}
            }
        }
    }
}

fn classify_key(key: u32) -> KeyKind {
    match key {
        0x02..=0x0A => KeyKind::Digit((key - 0x01) as u8),
        0x4F => KeyKind::Digit(1),
        0x50 => KeyKind::Digit(2),
        0x51 => KeyKind::Digit(3),
        0x4B => KeyKind::Digit(4),
        0x4C => KeyKind::Digit(5),
        0x4D => KeyKind::Digit(6),
        0x47 => KeyKind::Digit(7),
        0x48 => KeyKind::Digit(8),
        0x49 => KeyKind::Digit(9),
        0x14B => KeyKind::Left,
        0x14D => KeyKind::Right,
        0x1C | 0x11C => KeyKind::Enter,
        0x01 => KeyKind::Escape,
        0x2A | 0x36 | 0x3A => KeyKind::Shift,
        0x1D | 0x11D | 0x38 | 0x138 | 0x15B | 0x15C => KeyKind::Modifier,
        _ => KeyKind::Other,
    }
}

/// Checks if an `/dev/input/event*` fd advertises keyboard keys (`KEY_A`..`KEY_Z`).
fn is_evdev_keyboard(file: &File) -> bool {
    let mut bits = [0u8; 96];
    // SAFETY: `EVIOCGBIT(EV_KEY, 96)` writes at most 96 bytes into `bits`.
    let rc = unsafe {
        libc::ioctl(
            file.as_raw_fd(),
            eviocgbit_key(bits.len()) as _,
            bits.as_mut_ptr(),
        )
    };
    if rc < 0 {
        return false;
    }
    let has_bit = |code: usize| (bits[code / 8] & (1 << (code % 8))) != 0;
    has_bit(KEY_A) && has_bit(KEY_Z)
}

fn open_evdev_keyboards() -> Vec<File> {
    let Ok(entries) = fs::read_dir("/dev/input") else {
        return Vec::new();
    };
    let mut devices = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        if !name.starts_with("event") {
            continue;
        }
        if let Ok(file) = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NONBLOCK)
            .open(entry.path())
            && is_evdev_keyboard(&file)
        {
            devices.push(file);
        }
    }
    devices
}

fn query_evdev_modifiers(files: &[File]) -> Option<LiveModifiers> {
    if files.is_empty() {
        return None;
    }
    let mut live = LiveModifiers::default();
    let mut queried_any = false;
    for file in files {
        let mut keys = [0u8; 96];
        // SAFETY: `EVIOCGKEY(96)` writes at most 96 bytes into `keys`.
        let rc = unsafe {
            libc::ioctl(
                file.as_raw_fd(),
                eviocgkey(keys.len()) as _,
                keys.as_mut_ptr(),
            )
        };
        if rc >= 0 {
            queried_any = true;
            let down = |code: usize| (keys[code / 8] & (1 << (code % 8))) != 0;
            live.ctrl |= down(KEY_LEFTCTRL) || down(KEY_RIGHTCTRL);
            live.shift |= down(KEY_LEFTSHIFT) || down(KEY_RIGHTSHIFT);
            live.alt |= down(KEY_LEFTALT);
            live.altgr |= down(KEY_RIGHTALT);
            live.win |= down(KEY_LEFTMETA) || down(KEY_RIGHTMETA);
        }

        let mut leds = [0u8; 4];
        // SAFETY: `EVIOCGLED(4)` writes at most 4 bytes into `leds`.
        let led_rc = unsafe {
            libc::ioctl(
                file.as_raw_fd(),
                eviocgled(leds.len()) as _,
                leds.as_mut_ptr(),
            )
        };
        if led_rc >= 0 && (leds[LED_CAPSL / 8] & (1 << (LED_CAPSL % 8))) != 0 {
            live.caps = true;
        }
    }
    queried_any.then_some(live)
}

fn open_xinput2_display() -> Option<Display> {
    let display = Display::open()?;
    let connection = &display.connection;
    connection
        .xinput_xi_query_version(2, 0)
        .ok()?
        .reply()
        .ok()?;
    let mask = XiEventMask {
        deviceid: 1, // XIAllMasterDevices
        mask: vec![XIEventMask::RAW_KEY_PRESS | XIEventMask::RAW_KEY_RELEASE],
    };
    connection
        .xinput_xi_select_events(display.root, &[mask])
        .ok()?
        .check()
        .ok()?;
    Some(display)
}

fn query_x11_modifiers(display: &Display) -> Option<LiveModifiers> {
    let reply = display
        .connection
        .query_pointer(display.root)
        .ok()?
        .reply()
        .ok()?;
    let mask = reply.mask;
    Some(LiveModifiers {
        ctrl: mask.contains(KeyButMask::CONTROL),
        shift: mask.contains(KeyButMask::SHIFT),
        alt: mask.contains(KeyButMask::MOD1),
        win: mask.contains(KeyButMask::MOD4),
        altgr: mask.contains(KeyButMask::MOD5),
        caps: mask.contains(KeyButMask::LOCK),
    })
}

#[derive(Debug, Clone, Copy)]
struct EvdevQueuedEvent {
    scancode: u32,
    pressed: bool,
    repeat: bool,
}

fn drain_evdev_events(
    files: &mut Vec<File>,
    queue: &mut VecDeque<EvdevQueuedEvent>,
) -> (bool, bool) {
    let mut buf = [0u8; std::mem::size_of::<libc::input_event>()];
    let mut dead = Vec::new();
    let mut syn_dropped = false;

    for (idx, file) in files.iter_mut().enumerate() {
        loop {
            match file.read_exact(&mut buf) {
                Ok(()) => {
                    // SAFETY: `buf` has exact size and bytes of `libc::input_event`.
                    let event: libc::input_event = unsafe {
                        std::ptr::read_unaligned(buf.as_ptr() as *const libc::input_event)
                    };
                    if event.type_ == EV_SYN && event.code == SYN_DROPPED {
                        syn_dropped = true;
                    } else if event.type_ == EV_KEY
                        && let Some(scancode) = layout::evdev_to_scancode(event.code)
                    {
                        queue.push_back(EvdevQueuedEvent {
                            scancode,
                            pressed: event.value != 0,
                            repeat: event.value == 2,
                        });
                    }
                }
                Err(err) if err.kind() == ErrorKind::WouldBlock => break,
                Err(_) => {
                    dead.push(idx);
                    break;
                }
            }
        }
    }

    let removed_any = !dead.is_empty();
    for idx in dead.into_iter().rev() {
        files.swap_remove(idx);
    }
    (syn_dropped, removed_any)
}

fn pending_modifiers_from_evdev(queue: &VecDeque<EvdevQueuedEvent>) -> PendingModifierEvents {
    let mut pending = PendingModifierEvents::default();
    for ev in queue {
        if !ev.repeat {
            pending.record(ev.scancode, ev.pressed);
        }
    }
    pending
}

fn run_evdev(mut files: Vec<File>, shared: Arc<Mutex<Shared>>, stop: Arc<AtomicBool>) {
    let initial = lock(&shared).config.clone();
    let mut processor = Processor::new(initial, true);
    if let Some(live) = query_evdev_modifiers(&files) {
        processor.sync_modifiers(live);
    }
    let mut queue = VecDeque::new();
    let error_mask = libc::POLLERR | libc::POLLHUP | libc::POLLNVAL;

    while !stop.load(Ordering::Relaxed) && !files.is_empty() {
        let mut fds: Vec<libc::pollfd> = files
            .iter()
            .map(|f| libc::pollfd {
                fd: f.as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            })
            .collect();
        // SAFETY: `fds` is a valid slice of `pollfd` descriptors.
        let ready = unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, 50) };
        if ready > 0 {
            let mut dead = Vec::new();
            for (idx, pfd) in fds.iter().enumerate() {
                if (pfd.revents & error_mask) != 0 {
                    dead.push(idx);
                }
            }
            let poll_removed = !dead.is_empty();
            for idx in dead.into_iter().rev() {
                files.swap_remove(idx);
            }
            let (syn_dropped, read_removed) = drain_evdev_events(&mut files, &mut queue);
            if (poll_removed || read_removed || syn_dropped)
                && let Some(live) = query_evdev_modifiers(&files)
            {
                processor.sync_modifiers(live);
            }

            while let Some(ev) = queue.pop_front() {
                if ev.pressed
                    && !ev.repeat
                    && !lb_core::keys::is_modifier(ev.scancode)
                    && ev.scancode != 0x3A
                    && processor.modifiers.any_held()
                {
                    // Query live kernel key state BEFORE draining the evdev fds
                    // so any modifier release that occurred prior to EVIOCGKEY
                    // is guaranteed to be captured in `queue` as pending.
                    let live = query_evdev_modifiers(&files);
                    let (syn_dropped, read_removed) = drain_evdev_events(&mut files, &mut queue);
                    if syn_dropped || read_removed {
                        if let Some(fresh) = query_evdev_modifiers(&files) {
                            processor.sync_modifiers(fresh);
                        }
                    } else if let Some(live) = live {
                        let pending = pending_modifiers_from_evdev(&queue);
                        processor.reconcile_modifiers(live, pending);
                    }
                }
                processor.handle_key(ev.scancode, ev.pressed, ev.repeat, &shared);
            }
        }
        processor.tick_timers();
    }
}

#[derive(Debug, Clone, Copy)]
struct RawX11Event {
    code: u8,
    pressed: bool,
    time: u32,
}

fn drain_x11_events(display: &Display, queue: &mut VecDeque<RawX11Event>) {
    while let Ok(Some(event)) = display.connection.poll_for_event() {
        match event {
            Event::XinputRawKeyRelease(raw) => {
                if let Ok(code) = u8::try_from(raw.detail) {
                    queue.push_back(RawX11Event {
                        code,
                        pressed: false,
                        time: raw.time,
                    });
                }
            }
            Event::XinputRawKeyPress(raw) => {
                if let Ok(code) = u8::try_from(raw.detail) {
                    queue.push_back(RawX11Event {
                        code,
                        pressed: true,
                        time: raw.time,
                    });
                }
            }
            _ => {}
        }
    }
}

fn pending_modifiers_from_x11(queue: &VecDeque<RawX11Event>) -> PendingModifierEvents {
    let mut pending = PendingModifierEvents::default();
    for ev in queue {
        if let Some(evdev) = ev.code.checked_sub(8)
            && let Some(scancode) = layout::evdev_to_scancode(u16::from(evdev))
        {
            pending.record(scancode, ev.pressed);
        }
    }
    pending
}

fn run_xinput2(display: Display, shared: Arc<Mutex<Shared>>, stop: Arc<AtomicBool>) {
    let initial = lock(&shared).config.clone();
    let mut processor = Processor::new(initial, false);
    if let Some(live) = query_x11_modifiers(&display) {
        processor.sync_modifiers(live);
    }
    let mut released = (0u8, 0u32);
    let mut queue = VecDeque::new();
    let mut filter = InjectionFilter::new();
    let error_mask = libc::POLLERR | libc::POLLHUP | libc::POLLNVAL;

    while !stop.load(Ordering::Relaxed) {
        let mut pfd = libc::pollfd {
            fd: display.connection.stream().as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        // SAFETY: single valid pollfd pointing to the X11 socket.
        let ready = unsafe { libc::poll(&mut pfd, 1, 50) };
        if ready > 0 {
            if (pfd.revents & error_mask) != 0 {
                break;
            }
            drain_x11_events(&display, &mut queue);
            while let Some(ev) = queue.pop_front() {
                let repeat = ev.pressed && released == (ev.code, ev.time);
                if !ev.pressed {
                    released = (ev.code, ev.time);
                }
                if filter.consume(ev.code, ev.pressed, Instant::now()) {
                    continue;
                }
                let Some(evdev) = ev.code.checked_sub(8) else {
                    continue;
                };
                let Some(scancode) = layout::evdev_to_scancode(u16::from(evdev)) else {
                    continue;
                };
                if ev.pressed
                    && !repeat
                    && !lb_core::keys::is_modifier(scancode)
                    && scancode != 0x3A
                {
                    // Reconcile against live X11 modifier state. Because X11 is
                    // strictly FIFO, draining after `query_pointer` guarantees
                    // any modifier transition that happened before the query
                    // reply is already in `queue`.
                    if let Some(live) = query_x11_modifiers(&display) {
                        drain_x11_events(&display, &mut queue);
                        let pending = pending_modifiers_from_x11(&queue);
                        processor.reconcile_modifiers(live, pending);
                    }
                }
                processor.handle_key(scancode, ev.pressed, repeat, &shared);

                let injected = processor.take_injected_events();
                if !injected.is_empty() {
                    filter.push(injected, Instant::now());
                    // Roundtrip sync so all XTest echoes generated by our
                    // injection are buffered in `queue` immediately.
                    let _ = display
                        .connection
                        .get_input_focus()
                        .ok()
                        .and_then(|c| c.reply().ok());
                    drain_x11_events(&display, &mut queue);
                }
            }
        }
        processor.tick_timers();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classify_key_maps_digits_arrows_and_modifiers() {
        assert_eq!(classify_key(0x02), KeyKind::Digit(1));
        assert_eq!(classify_key(0x0A), KeyKind::Digit(9));
        assert_eq!(classify_key(0x4F), KeyKind::Digit(1));
        assert_eq!(classify_key(0x14B), KeyKind::Left);
        assert_eq!(classify_key(0x14D), KeyKind::Right);
        assert_eq!(classify_key(0x1C), KeyKind::Enter);
        assert_eq!(classify_key(0x01), KeyKind::Escape);
        assert_eq!(classify_key(0x2A), KeyKind::Shift);
        assert_eq!(classify_key(0x1D), KeyKind::Modifier);
        assert_eq!(classify_key(0x1E), KeyKind::Other);
    }

    #[test]
    fn processor_forwards_captured_keys_to_listener_and_tracks_modifiers() {
        let shared = Arc::new(Mutex::new(Shared {
            config: Config::default(),
            listener: None,
            custom_sound: None,
            shortcuts: Vec::new(),
            config_dirty: false,
        }));
        let seen = Arc::new(Mutex::new(Vec::new()));
        let seen_clone = seen.clone();
        lock(&shared).listener = Some(Box::new(move |report| {
            lock(&seen_clone).push((report.key, report.pressed));
        }));

        let mut processor = Processor::new(Config::default(), false);
        processor.handle_key(0x1D, true, false, &shared); // Left Ctrl pressed during capture
        assert!(processor.modifiers.ctrl());
        processor.handle_key(0x1E, true, false, &shared);
        processor.handle_key(0x1E, true, true, &shared); // repeat ignored in capture
        processor.handle_key(0x1E, false, false, &shared);
        processor.handle_key(0x1D, false, false, &shared); // Left Ctrl released during capture
        assert!(!processor.modifiers.ctrl());

        assert_eq!(
            *lock(&seen),
            vec![(0x1D, true), (0x1E, true), (0x1E, false), (0x1D, false)]
        );
    }

    #[test]
    fn modifier_state_tracks_left_and_right_independently() {
        let mut state = ModifierState::default();
        state.update(0x2A, true); // LShift down
        state.update(0x36, true); // RShift down
        assert!(state.shift());
        state.update(0x2A, false); // LShift up, RShift still held
        assert!(state.shift());
        state.update(0x36, false); // RShift up
        assert!(!state.shift());

        state.update(0x1D, true); // LCtrl down
        state.update(0x11D, true); // RCtrl down
        state.update(0x1D, false);
        assert!(state.ctrl());
        state.update(0x11D, false);
        assert!(!state.ctrl());
    }

    #[test]
    fn modifier_reconcile_recovers_stuck_ctrl_alt_without_breaking_fast_shift() {
        let mut state = ModifierState::default();
        // Simulate ctrl+alt+space where Ctrl and Alt releases were dropped.
        state.update(0x1D, true);
        state.update(0x38, true);
        assert!(state.ctrl() && state.alt());

        // Live OS reports no modifiers held and no release queued -> recovers immediately.
        state.reconcile(LiveModifiers::default(), PendingModifierEvents::default());
        assert!(!state.ctrl());
        assert!(!state.alt());
        assert!(!state.win());

        // Fast Shift+T where Shift_L release is already in the pending queue:
        // live query already sees shift=false, but pending.shift_release=true
        // preserves Shift for this keystroke.
        state.update(0x2A, true);
        let mut pending = PendingModifierEvents::default();
        pending.record(0x2A, false);
        state.reconcile(LiveModifiers::default(), pending);
        assert!(state.shift());
        // Then the queued release clears it in order.
        state.update(0x2A, false);
        assert!(!state.shift());

        // Missed press (e.g. Ctrl already held before Engine started) is picked up.
        state.reconcile(
            LiveModifiers {
                ctrl: true,
                caps: true,
                ..Default::default()
            },
            PendingModifierEvents::default(),
        );
        assert!(state.ctrl());
        assert!(state.caps);
    }

    #[test]
    fn modifier_releases_are_not_dropped_during_deaf_window() {
        let shared = Arc::new(Mutex::new(Shared {
            config: Config::default(),
            listener: None,
            custom_sound: None,
            shortcuts: Vec::new(),
            config_dirty: false,
        }));
        let mut processor = Processor::new(Config::default(), false);
        processor.handle_key(0x1D, true, false, &shared);
        assert!(processor.modifiers.ctrl());

        // Even while deaf_until is active, releasing Ctrl updates modifier state.
        processor.deaf_until = Instant::now() + Duration::from_secs(1);
        processor.handle_key(0x1D, false, false, &shared);
        assert!(!processor.modifiers.ctrl());
    }

    #[test]
    fn injection_filter_swallows_exact_echoes_and_preserves_user_keys() {
        let mut filter = InjectionFilter::new();
        let now = Instant::now();
        filter.push(
            vec![
                ExpectedEvent {
                    code: 26,
                    pressed: false,
                    optional: true,
                },
                ExpectedEvent {
                    code: 22,
                    pressed: true,
                    optional: false,
                },
                ExpectedEvent {
                    code: 22,
                    pressed: false,
                    optional: false,
                },
            ],
            now,
        );

        // Real user key (space = 65) arriving before our echoes is NOT swallowed.
        assert!(!filter.consume(65, true, now));
        // If Xorg omitted the optional pre-release (26, false), (22, true) still matches!
        assert!(filter.consume(22, true, now));
        assert!(filter.consume(22, false, now));
        // Subsequent real user BackSpace (22, true) is NOT swallowed.
        assert!(!filter.consume(22, true, now));
    }

    #[test]
    fn injection_filter_expires_stale_entries() {
        let mut filter = InjectionFilter::new();
        let start = Instant::now();
        filter.push(
            vec![ExpectedEvent {
                code: 22,
                pressed: true,
                optional: false,
            }],
            start,
        );
        assert!(!filter.consume(22, true, start + OWN_KEYS + Duration::from_millis(1)));
    }
}
