//! Unified Linux keyboard engine powering Keyboard Test capture, Remapping,
//! Accents, Key Display, the text expander, and sound preview.
//!
//! Automatically selects the best available input backend:
//! 1. Linux `evdev` (`/dev/input/event*`) when the user has read access (e.g.
//!    member of the `input` group), working identically on Wayland and X11.
//! 2. X11 `XInput2` (`XI_RawKeyPress` / `XI_RawKeyRelease`) fallback when
//!    `/dev/input/event*` is unreadable, working out-of-the-box on X11 and
//!    XWayland without special permissions.

use std::fs::{self, File};
use std::io::Read;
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

use crate::session::local_time;
use crate::x11::Display;
use crate::{desktop, foreground, inject, layout};

/// After this pause, a word is considered left: clicks are not observed here.
const FORGET_AFTER: Duration = Duration::from_secs(5);
/// Our own keystrokes come back through XInput2 during this time.
const OWN_KEYS: Duration = Duration::from_millis(150);

const EV_KEY: u16 = 1;
const KEY_A: usize = 30;
const KEY_Z: usize = 44;

/// `EVIOCGBIT(EV_KEY, len)` ioctl number on Linux.
fn eviocgbit_key(len: usize) -> libc::c_ulong {
    // _IOC(_IOC_READ=2, 'E'=0x45, 0x20 + EV_KEY, len)
    (2u64 << 30) | ((len as u64) << 16) | ((b'E' as u64) << 8) | (0x20 + u64::from(EV_KEY))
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

struct Processor {
    config: Config,
    remapper: Remapper,
    accents: AccentMachine,
    key_display: KeyDisplay,
    modifiers: Modifiers,
    caps: bool,
    altgr: bool,
    layout_id: String,
    accent_timer: Option<(u64, Instant)>,
    expander: Expander,
    /// Read only while the text expander is on.
    keymap: Option<layout::Keymap>,
    last_typed: Instant,
    deaf_until: Instant,
    epoch: Instant,
}

impl Processor {
    fn new(config: Config) -> Self {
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
            remapper,
            accents,
            key_display,
            modifiers: Modifiers::default(),
            caps: false,
            altgr: false,
            layout_id: layout::active_layout_id(),
            accent_timer: None,
            expander: Expander::default(),
            keymap: None,
            last_typed: Instant::now(),
            deaf_until: Instant::now(),
            epoch: Instant::now(),
        };
        processor.configure_expander();
        processor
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
        if self.modifiers.ctrl || self.modifiers.alt || self.modifiers.win {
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
            _ => keymap.char(key, self.modifiers.shift, self.caps, self.altgr),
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
        let snippets = &self.config.snippets;
        let Some(snippet) = snippets.items.get(hit.index) else {
            return;
        };
        if foreground::is_blocked(&snippets.excluded_apps)
            || (foreground::is_ours() && !snippets::TRYING.load(Ordering::Relaxed))
        {
            return;
        }
        let clipboard = snippets::wants_clipboard(&snippet.text)
            .then(desktop::clipboard_text)
            .flatten();
        let expanded = snippets::expand(
            &snippet.text,
            hit.case,
            local_time(),
            snippets::current_date_pattern(),
            clipboard.as_deref(),
        );
        let delimiter = hit.delimiter.filter(|_| !expanded.has_cursor);
        let text = expanded.text + delimiter.map(String::from).unwrap_or_default().as_str();
        inject::type_text(hit.erase + 1, &text, expanded.left, snippets.plain_enter);
        self.deaf_until = Instant::now() + OWN_KEYS;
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

    fn update_modifiers(&mut self, key: u32, pressed: bool) {
        match key {
            0x1D | 0x11D => self.modifiers.ctrl = pressed,
            0x2A | 0x36 => self.modifiers.shift = pressed,
            0x38 => self.modifiers.alt = pressed,
            0x138 => self.altgr = pressed,
            0x15B | 0x15C => self.modifiers.win = pressed,
            0x3A if pressed => self.caps = !self.caps,
            _ => {}
        }
    }

    fn handle_key(&mut self, key: u32, pressed: bool, repeat: bool, shared: &Mutex<Shared>) {
        self.sync(shared);
        let time = self.epoch.elapsed().as_millis() as u32;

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

        self.update_modifiers(key, pressed);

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
            let typed =
                layout::translate_key(key, self.modifiers.shift, self.caps, &self.layout_id);
            let cap = legend(key).map(str::to_string).unwrap_or_else(|| {
                typed
                    .map(|c| c.to_ascii_uppercase().to_string())
                    .unwrap_or_else(|| format!("0x{key:X}"))
            });
            if pressed {
                self.key_display.press(
                    Press {
                        key,
                        modifiers: self.modifiers,
                        altgr: self.altgr,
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
            let ch = layout::translate_key(key, self.modifiers.shift, self.caps, &self.layout_id);
            let kind = classify_key(key);
            let shortcut =
                self.modifiers.ctrl || self.modifiers.alt || self.modifiers.win || self.altgr;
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
                    inject::replace_with(ch);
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
        if let Ok(file) = File::open(entry.path())
            && is_evdev_keyboard(&file)
        {
            devices.push(file);
        }
    }
    devices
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

fn run_evdev(mut files: Vec<File>, shared: Arc<Mutex<Shared>>, stop: Arc<AtomicBool>) {
    let initial = lock(&shared).config.clone();
    let mut processor = Processor::new(initial);
    let mut buf = [0u8; std::mem::size_of::<libc::input_event>()];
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
            for (idx, (file, pfd)) in files.iter_mut().zip(fds.iter()).enumerate() {
                if (pfd.revents & error_mask) != 0 {
                    dead.push(idx);
                    continue;
                }
                if (pfd.revents & libc::POLLIN) == 0 {
                    continue;
                }
                if file.read_exact(&mut buf).is_ok() {
                    // SAFETY: `buf` has exact size and bytes of `libc::input_event`.
                    let event: libc::input_event = unsafe {
                        std::ptr::read_unaligned(buf.as_ptr() as *const libc::input_event)
                    };
                    if event.type_ == EV_KEY
                        && let Some(scancode) = layout::evdev_to_scancode(event.code)
                    {
                        let pressed = event.value != 0;
                        let repeat = event.value == 2;
                        processor.handle_key(scancode, pressed, repeat, &shared);
                    }
                } else {
                    dead.push(idx);
                }
            }
            for idx in dead.into_iter().rev() {
                files.swap_remove(idx);
            }
        }
        processor.tick_timers();
    }
}

fn run_xinput2(display: Display, shared: Arc<Mutex<Shared>>, stop: Arc<AtomicBool>) {
    let initial = lock(&shared).config.clone();
    let mut processor = Processor::new(initial);
    let mut released = (0u8, 0u32);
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
            while let Ok(Some(event)) = display.connection.poll_for_event() {
                match event {
                    Event::XinputRawKeyRelease(raw) => {
                        if let Ok(code) = u8::try_from(raw.detail) {
                            released = (code, raw.time);
                            if let Some(evdev) = code.checked_sub(8)
                                && let Some(scancode) = layout::evdev_to_scancode(u16::from(evdev))
                            {
                                processor.handle_key(scancode, false, false, &shared);
                            }
                        }
                    }
                    Event::XinputRawKeyPress(raw) => {
                        if let Ok(code) = u8::try_from(raw.detail) {
                            let repeat = released == (code, raw.time);
                            if let Some(evdev) = code.checked_sub(8)
                                && let Some(scancode) = layout::evdev_to_scancode(u16::from(evdev))
                            {
                                processor.handle_key(scancode, true, repeat, &shared);
                            }
                        }
                    }
                    _ => {}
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
    fn processor_forwards_captured_keys_to_listener() {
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

        let mut processor = Processor::new(Config::default());
        processor.handle_key(0x1E, true, false, &shared);
        processor.handle_key(0x1E, true, true, &shared); // repeat ignored in capture
        processor.handle_key(0x1E, false, false, &shared);

        assert_eq!(*lock(&seen), vec![(0x1E, true), (0x1E, false)]);
    }
}
