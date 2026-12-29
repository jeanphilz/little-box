//! Hook thread: receives keyboard and mouse input and dispatches each key, in
//! this order: sounds, keyboard test, remapping, key display, shortcuts,
//! accents, text expander.

use std::cell::RefCell;
use std::collections::HashSet;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use lb_core::accents::{AccentMachine, Effect, Output, VariantTable};
use lb_core::config::{AccentsConfig, Config, KeyDisplayMode};
use lb_core::controls::VolumeKey;
use lb_core::keydisplay::{KeyDisplay, Press};
use lb_core::keys;
use lb_core::remap::{Remapper, Stroke};
use lb_core::shortcut::{Combo, Match, Matcher, Modifiers};
use lb_core::snippets::{self, Expander, Hit, Trigger};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    VIRTUAL_KEY, VK_ESCAPE, VK_LCONTROL, VK_LMENU, VK_LSHIFT, VK_LWIN, VK_RCONTROL, VK_RETURN,
    VK_RMENU, VK_RSHIFT, VK_RWIN, VK_TAB, VK_VOLUME_DOWN, VK_VOLUME_MUTE, VK_VOLUME_UP,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::Result;

use crate::audio::Player;
use crate::overlay::{Look, OverlayHandle};
use crate::popup::{self, PopupEvent, PopupHandle, Style};
use crate::session::local_time;
use crate::{desktop, foreground, inject, layout};

const WM_APP_CONFIG: u32 = WM_APP + 1;
const WM_APP_CLICK: u32 = WM_APP + 2;
const WM_APP_EFFECTS: u32 = WM_APP + 3;
const WM_APP_HOVER: u32 = WM_APP + 4;
const WM_APP_CAPTURE: u32 = WM_APP + 5;
const WM_APP_REPORT: u32 = WM_APP + 6;
const WM_APP_SHORTCUTS: u32 = WM_APP + 7;
const WM_APP_EXPAND: u32 = WM_APP + 8;
const WM_APP_OFFER: u32 = WM_APP + 9;
const WM_APP_VOLUME: u32 = WM_APP + 10;

/// An offered text goes away by itself after this time.
const OFFER_MS: u32 = 8_000;

#[derive(Debug, Clone, Copy, Default)]
pub struct Options {
    /// Also process keystrokes injected by other programs. Reserved for automated
    /// tests.
    pub accept_injected: bool,
    /// Development build: leaves the accents to the installed little-box while it
    /// runs.
    pub yield_accents: bool,
}

/// Key seen by the keyboard test.
#[derive(Debug, Clone, Copy)]
pub struct KeyReport {
    /// Identifier from `lb_core::keys`.
    pub key: u32,
    pub pressed: bool,
    /// System clock, in milliseconds.
    pub time: u32,
}

pub type Listener = Box<dyn Fn(KeyReport) + Send>;
/// Called at each press, within the hook: it must answer at once. `false`: the
/// key goes on to Windows.
pub type VolumeListener = Box<dyn Fn(VolumeKey) -> bool + Send>;

#[derive(Default)]
struct Pending {
    config: Option<Config>,
    /// `Some(None)`: stop capturing.
    listener: Option<Option<Listener>>,
    /// `Some(None)`: Windows has its volume keys again.
    volume: Option<Option<VolumeListener>>,
    /// Window to notify and shortcuts to watch.
    shortcuts: Option<(isize, Vec<(usize, Combo)>)>,
}

/// The running feature. Dropping it removes the hooks.
pub struct Engine {
    thread_id: u32,
    pending: Arc<Mutex<Pending>>,
    player: Player,
    thread: Option<JoinHandle<()>>,
}

impl Engine {
    pub fn start(config: Config, options: Options) -> Result<Self> {
        let pending = Arc::new(Mutex::new(Pending::default()));
        let shared = pending.clone();
        let player = Player::spawn();
        let sounds = player.clone();
        let (ready_tx, ready_rx) = channel();
        let thread = std::thread::Builder::new()
            .name("lb-hook".into())
            .spawn(move || run(config, options, shared, sounds, ready_tx))
            .map_err(|_| windows::core::Error::from_thread())?;
        let thread_id = ready_rx
            .recv()
            .map_err(|_| windows::core::Error::from_thread())??;
        Ok(Self {
            thread_id,
            pending,
            player,
            thread: Some(thread),
        })
    }

    /// Applies new settings without restarting.
    pub fn set_config(&self, config: Config) {
        if let Ok(mut pending) = self.pending.lock() {
            pending.config = Some(config);
        }
        post(self.thread_id, WM_APP_CONFIG, 0);
    }

    /// Keyboard test: as long as a listener is provided and one of our windows is
    /// in the foreground, keys are reported to it and have no effect.
    pub fn set_capture(&self, listener: Option<Listener>) {
        if let Ok(mut pending) = self.pending.lock() {
            pending.listener = Some(listener);
        }
        post(self.thread_id, WM_APP_CAPTURE, 0);
    }

    /// The keys of the volume, taken before Windows shows its own panel.
    pub fn set_volume_keys(&self, listener: Option<VolumeListener>) {
        if let Ok(mut pending) = self.pending.lock() {
            pending.volume = Some(listener);
        }
        post(self.thread_id, WM_APP_VOLUME, 0);
    }

    /// Shortcuts to handle before Windows does. `window` receives `WM_HOTKEY` with
    /// the number associated with the recognized shortcut.
    pub fn set_shortcuts(&self, window: isize, combos: Vec<(usize, Combo)>) {
        if let Ok(mut pending) = self.pending.lock() {
            pending.shortcuts = Some((window, combos));
        }
        post(self.thread_id, WM_APP_SHORTCUTS, 0);
    }

    /// Provides the samples of the imported sound (mono, 16-bit, 44.1 kHz).
    pub fn set_custom_sound(&self, samples: Vec<i16>) {
        self.player.custom(samples);
    }

    pub fn preview_sound(&self, sound: &str, volume: u32) {
        self.player.preview(sound, volume);
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        post(self.thread_id, WM_QUIT, 0);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn post(thread_id: u32, message: u32, value: usize) {
    unsafe {
        let _ = PostThreadMessageW(thread_id, message, WPARAM(value), LPARAM(0));
    }
}

struct Context {
    thread_id: u32,
    options: Options,
    config: Config,
    machine: AccentMachine,
    /// Accents enabled for the foreground window.
    accents_on: bool,
    /// The installed little-box shows the accents instead.
    yielding: bool,
    remapper: Remapper,
    player: Player,
    sound_on: bool,
    /// Keys held down: no sound on auto-repeat.
    sounding: HashSet<u32>,
    capture: bool,
    /// Presses swallowed by the test: their release must be swallowed too.
    captured: HashSet<u32>,
    reports: Vec<KeyReport>,
    volume: Option<VolumeListener>,
    /// Volume key whose press was taken: its release is too.
    volume_held: Option<u32>,
    shortcuts: Matcher,
    /// Window that receives the recognized shortcuts.
    shortcut_window: isize,
    /// AltGr held down: Windows presents it as Ctrl + Alt.
    altgr: bool,
    expander: Expander,
    /// Text expander enabled for the foreground window.
    snippets_on: bool,
    /// The foreground window is ours: only its try-out field expands.
    ours: bool,
    /// The previous key is waiting for the next one ("^" then "e").
    after_dead: bool,
    /// Abbreviation to replace, outside the hook callback.
    hit: Option<Hit>,
    /// Abbreviation offered next to the caret, not replaced yet.
    offer: Option<Hit>,
    offer_timer: Option<usize>,
    /// Key that answered an offer: its repeats and its release are swallowed too.
    answered: Option<u32>,
    display: KeyDisplay,
    /// Key display enabled for the foreground window.
    display_on: bool,
    /// Exists only while the key display is enabled.
    overlay: Option<OverlayHandle>,
    popup: PopupHandle,
    keyboard_hook: Option<HHOOK>,
    /// Installed only while waiting and while the popup is shown.
    mouse_hook: Option<HHOOK>,
    timer: Option<(usize, u64)>,
    /// Effects to apply outside the hook callback.
    queued: Vec<Effect>,
}

thread_local! {
    static CONTEXT: RefCell<Option<Context>> = const { RefCell::new(None) };
}

/// `None` if the context is absent or already borrowed (reentrant call).
fn with_context<T>(action: impl FnOnce(&mut Context) -> T) -> Option<T> {
    CONTEXT.with(|cell| {
        cell.try_borrow_mut()
            .ok()
            .and_then(|mut context| context.as_mut().map(action))
    })
}

fn new_machine(config: &AccentsConfig) -> AccentMachine {
    AccentMachine::new(VariantTable::new(&config.languages), config.hold_ms)
        .with_auto_hide(config.auto_hide_ms())
}

fn run(
    config: Config,
    options: Options,
    pending: Arc<Mutex<Pending>>,
    player: Player,
    ready: Sender<Result<u32>>,
) {
    unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        // Creates the message queue before anyone posts to it.
        let mut message = MSG::default();
        let _ = PeekMessageW(&mut message, None, WM_USER, WM_USER, PM_NOREMOVE);
        let thread_id = GetCurrentThreadId();

        let popup = match PopupHandle::spawn(Box::new(move |event| match event {
            PopupEvent::Click(index) => post(thread_id, WM_APP_CLICK, index),
            PopupEvent::Hover => post(thread_id, WM_APP_HOVER, 0),
        })) {
            Ok(popup) => popup,
            Err(error) => {
                let _ = ready.send(Err(error));
                return;
            }
        };

        player.select(&config.sound.sound, config.sound.volume);
        CONTEXT.set(Some(Context {
            thread_id,
            options,
            machine: new_machine(&config.accents),
            accents_on: false,
            yielding: false,
            remapper: new_remapper(&config),
            player,
            sound_on: false,
            sounding: HashSet::new(),
            capture: false,
            captured: HashSet::new(),
            reports: Vec::new(),
            volume: None,
            volume_held: None,
            shortcuts: Matcher::default(),
            shortcut_window: 0,
            altgr: false,
            expander: new_expander(&config),
            snippets_on: false,
            ours: false,
            after_dead: false,
            hit: None,
            offer: None,
            offer_timer: None,
            answered: None,
            display: KeyDisplay::default(),
            display_on: false,
            overlay: None,
            config,
            popup,
            keyboard_hook: None,
            mouse_hook: None,
            timer: None,
            queued: Vec::new(),
        }));

        with_context(Context::configure_display);
        if let Err(error) = with_context(Context::refresh_hook).unwrap_or(Ok(())) {
            CONTEXT.take();
            let _ = ready.send(Err(error));
            return;
        }
        let foreground_hook = SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            None,
            Some(foreground_changed),
            0,
            0,
            WINEVENT_OUTOFCONTEXT,
        );
        let _ = ready.send(Ok(thread_id));

        let mut listener: Option<Listener> = None;
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {
            match message.message {
                WM_TIMER => timer_elapsed(message.wParam.0),
                WM_APP_EFFECTS => run_queued(),
                WM_APP_EXPAND => expand(),
                WM_APP_OFFER => {
                    with_context(Context::show_offer);
                }
                WM_APP_CLICK if with_context(Context::take_offer) == Some(true) => expand(),
                WM_APP_CLICK => {
                    let out = with_context(|c| c.machine.click(message.wParam.0));
                    apply(out.unwrap_or_default());
                }
                WM_APP_HOVER => {
                    let out = with_context(|c| c.machine.touch());
                    apply(out.unwrap_or_default());
                }
                WM_APP_CONFIG => {
                    let config = pending.lock().ok().and_then(|mut p| p.config.take());
                    if let Some(config) = config {
                        reconfigure(config);
                    }
                }
                WM_APP_CAPTURE => {
                    if let Some(next) = pending.lock().ok().and_then(|mut p| p.listener.take()) {
                        listener = next;
                        with_context(|c| {
                            c.capture = listener.is_some();
                            let _ = c.refresh_hook();
                        });
                    }
                }
                WM_APP_SHORTCUTS => {
                    if let Some((window, combos)) =
                        pending.lock().ok().and_then(|mut p| p.shortcuts.take())
                    {
                        with_context(|c| {
                            c.shortcut_window = window;
                            c.shortcuts.set(combos);
                            let _ = c.refresh_hook();
                        });
                    }
                }
                WM_APP_VOLUME => {
                    if let Some(volume) = pending.lock().ok().and_then(|mut p| p.volume.take()) {
                        with_context(|c| {
                            c.volume = volume;
                            let _ = c.refresh_hook();
                        });
                    }
                }
                WM_APP_REPORT => {
                    let reports = with_context(|c| std::mem::take(&mut c.reports));
                    // Outside the context: the listener may take its time.
                    if let Some(listener) = &listener {
                        for report in reports.unwrap_or_default() {
                            listener(report);
                        }
                    }
                }
                _ => {
                    DispatchMessageW(&message);
                }
            }
        }

        if !foreground_hook.is_invalid() {
            let _ = UnhookWinEvent(foreground_hook);
        }
        if let Some(mut context) = CONTEXT.take() {
            inject::send_strokes(&context.remapper.release_all());
            context.remove_keyboard_hook();
            context.remove_mouse_hook();
        }
    }
}

fn reconfigure(config: Config) {
    let out = with_context(|c| c.machine.cancel()).unwrap_or_default();
    apply(out);
    with_context(|c| {
        c.machine = new_machine(&config.accents);
        // Keys already held down keep their planned release.
        c.remapper.set_rules(remap_rules(&config));
        c.withdraw_offer();
        c.expander = new_expander(&config);
        c.hit = None;
        c.player.select(&config.sound.sound, config.sound.volume);
        let display_changed = c.config.key_display != config.key_display
            || c.config.general.theme != config.general.theme;
        c.config = config;
        if display_changed {
            c.configure_display();
        }
        let _ = c.refresh_hook();
    });
}

fn remap_rules(config: &Config) -> &[lb_core::config::RemapRule] {
    if config.remap.enabled {
        &config.remap.rules
    } else {
        &[]
    }
}

fn new_expander(config: &Config) -> Expander {
    let mut expander = Expander::default();
    let snippets = &config.snippets;
    if snippets.enabled {
        expander.set(&snippets.items, snippets.trigger, snippets.follow_case);
    }
    expander
}

fn new_remapper(config: &Config) -> Remapper {
    Remapper::new(remap_rules(config))
}

impl Context {
    /// Whether the installed little-box shows the accents; said once each time.
    fn yields(&mut self) -> bool {
        let running = popup::installed_is_running();
        if running && !self.yielding {
            eprintln!("Accents: left to the installed little-box. Quit it to try them here.");
        }
        self.yielding = running;
        running
    }

    /// Installs, reinstalls or removes the keyboard hook depending on the active
    /// window. Reinstalling on every window change also repairs a hook that Windows
    /// may have silently removed (sleep, callback too slow).
    fn refresh_hook(&mut self) -> Result<()> {
        self.remove_keyboard_hook();
        // Releases that happened without us (elevated window, locked session).
        self.machine
            .retain_held(|vk| layout::is_down(VIRTUAL_KEY(vk as u16)));
        let accents = &self.config.accents;
        self.accents_on = accents.enabled
            && !foreground::is_blocked(&accents.excluded_apps)
            && !(self.options.yield_accents && self.yields());
        let hidden = foreground::is_above_all();
        self.machine.set_in_place(hidden);
        // Keyboard sounds are hidden for now (the page is commented out in index.html):
        // nothing plays, whatever an older configuration file says. To bring them back,
        // restore these two lines.
        // let sound = &self.config.sound;
        // self.sound_on = sound.enabled && !foreground::is_blocked(&sound.excluded_apps);
        self.sound_on = false;
        // Releases that happened without us must not leave keys silent.
        self.sounding.clear();
        let display = &self.config.key_display;
        let was_on = self.display_on;
        self.display_on = self.overlay.is_some() && !foreground::is_blocked(&display.excluded_apps);
        self.display.release_all();
        // Nothing of what was typed elsewhere stays over an excluded program.
        if was_on && !self.display_on {
            self.hide_display();
        }
        // Another window: what was typed before no longer counts.
        self.withdraw_offer();
        self.answered = None;
        self.expander.reset();
        self.after_dead = false;
        self.ours = foreground::is_ours();
        // An offer that cannot be seen must not take Tab or Enter.
        let unseen = hidden && self.config.snippets.trigger == Trigger::Suggest;
        self.snippets_on = !unseen
            && !self.expander.is_empty()
            && !foreground::is_blocked(&self.config.snippets.excluded_apps);
        let needed = self.accents_on
            || self.snippets_on
            || self.sound_on
            || self.display_on
            || self.capture
            || !self.remapper.is_empty()
            || !self.captured.is_empty()
            || self.volume.is_some()
            || !self.shortcuts.is_idle();
        if !needed {
            return Ok(());
        }
        let instance = HINSTANCE(unsafe { GetModuleHandleW(None)? }.0);
        self.keyboard_hook = Some(unsafe {
            SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_proc), Some(instance), 0)?
        });
        Ok(())
    }

    /// Applies the key display settings, creating or removing its window.
    fn configure_display(&mut self) {
        let display = &self.config.key_display;
        let chosen = (display.mode == KeyDisplayMode::Chosen).then_some(&display.chosen[..]);
        self.display.configure(chosen, display.duration_secs * 1000);
        if !display.enabled {
            self.overlay = None;
        } else if self.overlay.is_none() {
            // Without a window, the feature stays off.
            self.overlay = OverlayHandle::spawn().ok();
        } else {
            self.hide_display();
        }
    }

    fn hide_display(&mut self) {
        self.display.clear();
        if let Some(overlay) = &self.overlay {
            overlay.hide();
        }
    }

    /// Key display: observes the keys, never swallows them.
    fn show_key(&mut self, data: &KBDLLHOOKSTRUCT, message: u32) {
        if !self.display_on {
            return;
        }
        let key = key_id(data);
        let changed = if matches!(message, WM_KEYDOWN | WM_SYSKEYDOWN) {
            let altgr = self.altgr && layout::is_down(VK_RMENU);
            let modifiers = held_modifiers(self.altgr);
            let typed = if keys::is_modifier(key) || modifiers.ctrl || modifiers.win {
                None
            } else {
                layout::typed_char(data.vkCode, data.scanCode, altgr)
            };
            let legend = layout::legend(key, data.scanCode);
            self.display.press(
                Press {
                    key,
                    modifiers,
                    altgr,
                    typed,
                    legend: &legend,
                },
                data.time,
            )
        } else {
            self.display.release(key, data.time)
        };
        if changed && let Some(overlay) = &self.overlay {
            let display = &self.config.key_display;
            overlay.show(
                self.display.groups().to_vec(),
                Look {
                    zoom: display.scale as f32 / 100.0,
                    theme: self.config.general.theme,
                    colors: self.config.general.native_colors(self.dark_theme()),
                    position: display.position.clone(),
                    hide_after_ms: display.duration_secs * 1000,
                    animated: self.config.general.animations,
                },
            );
        }
    }

    fn remove_keyboard_hook(&mut self) {
        if let Some(hook) = self.keyboard_hook.take() {
            unsafe {
                let _ = UnhookWindowsHookEx(hook);
            }
        }
    }

    fn install_mouse_hook(&mut self) {
        if self.mouse_hook.is_none()
            && let Ok(module) = unsafe { GetModuleHandleW(None) }
        {
            self.mouse_hook = unsafe {
                SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), Some(HINSTANCE(module.0)), 0).ok()
            };
        }
    }

    fn remove_mouse_hook(&mut self) {
        if let Some(hook) = self.mouse_hook.take() {
            unsafe {
                let _ = UnhookWindowsHookEx(hook);
            }
        }
    }

    fn stop_timer(&mut self) {
        if let Some((id, _)) = self.timer.take() {
            unsafe {
                let _ = KillTimer(None, id);
            }
        }
    }

    /// Effects with no blocking or reentrant call: safe in the hook callback.
    /// Injection is handed back to the caller.
    fn perform(&mut self, effect: Effect) -> Option<char> {
        match effect {
            Effect::StartTimer { generation, ms } => {
                self.stop_timer();
                let id = unsafe { SetTimer(None, 0, ms, None) };
                self.timer = Some((id, generation));
            }
            Effect::StopTimer => self.stop_timer(),
            Effect::Show { variants } => {
                // The same window: the variants take the place of an offered text.
                self.offer = None;
                self.stop_offer_timer();
                self.popup.show(variants, self.popup_style());
            }
            Effect::Select { index } => self.popup.select(index),
            Effect::Hide if self.offer.is_none() => self.popup.hide(),
            Effect::Hide => {}
            Effect::Replace { ch } => return Some(ch),
        }
        None
    }

    fn popup_style(&self) -> Style {
        Style {
            zoom: self.config.accents.popup_scale as f32 / 100.0,
            theme: self.config.general.theme,
            colors: self.config.general.native_colors(self.dark_theme()),
            animated: self.config.general.animations,
        }
    }

    /// Shows what the abbreviation that was just typed would write.
    fn show_offer(&mut self) {
        let Some(hit) = self.offer else {
            return;
        };
        let Some(snippet) = self.config.snippets.items.get(hit.index) else {
            return self.withdraw_offer();
        };
        let text = snippets::glimpse(
            &snippet.text,
            hit.case,
            local_time(),
            snippets::current_date_pattern(),
        );
        self.popup.offer(text, self.popup_style());
        self.stop_offer_timer();
        self.offer_timer = Some(unsafe { SetTimer(None, 0, OFFER_MS, None) });
    }

    fn stop_offer_timer(&mut self) {
        if let Some(id) = self.offer_timer.take() {
            unsafe {
                let _ = KillTimer(None, id);
            }
        }
    }

    fn withdraw_offer(&mut self) {
        if self.offer.take().is_some() {
            self.stop_offer_timer();
            self.popup.hide();
            self.sync_mouse_hook();
        }
    }

    /// The offered text is wanted: `expand` writes it. False without an offer.
    fn take_offer(&mut self) -> bool {
        let Some(hit) = self.offer else {
            return false;
        };
        self.withdraw_offer();
        self.expander.reset();
        self.hit = Some(hit);
        true
    }

    fn sync_mouse_hook(&mut self) {
        if self.machine.is_active() || self.offer.is_some() {
            self.install_mouse_hook();
        } else {
            self.remove_mouse_hook();
        }
    }
}

/// Applies a result of the state machine, outside any hook callback.
fn apply(out: Output) {
    let mut replacement = None;
    with_context(|c| {
        for effect in out.effects {
            replacement = c.perform(effect).or(replacement);
        }
        c.sync_mouse_hook();
    });
    // The context must be released: injection goes back through our hook.
    if let Some(ch) = replacement {
        inject::replace_last_char(ch);
        with_context(|c| c.expander.replace_last(ch));
    }
}

/// Sets aside the effects of an event seen by a hook, to answer quickly.
fn queue(context: &mut Context, effects: Vec<Effect>) {
    if effects.is_empty() {
        return;
    }
    if context.queued.is_empty() {
        post(context.thread_id, WM_APP_EFFECTS, 0);
    }
    context.queued.extend(effects);
}

fn run_queued() {
    let effects = with_context(|c| std::mem::take(&mut c.queued)).unwrap_or_default();
    apply(Output {
        swallow: false,
        effects,
    });
}

fn timer_elapsed(id: usize) {
    let out = with_context(|c| match c.timer {
        _ if c.offer_timer == Some(id) => {
            c.withdraw_offer();
            None
        }
        Some((current, generation)) if current == id => {
            c.stop_timer();
            Some(c.machine.timeout(generation))
        }
        _ => None,
    })
    .flatten();
    if let Some(out) = out {
        apply(out);
    }
}

/// Left and right Shift, as the user holds them. The state kept by Windows lags
/// while this thread is typing; the hook sees every key in its order.
static SHIFTS: [AtomicBool; 2] = [AtomicBool::new(false), AtomicBool::new(false)];

fn held_shift(vk: u32) -> Option<&'static AtomicBool> {
    if vk == u32::from(VK_LSHIFT.0) {
        Some(&SHIFTS[0])
    } else if vk == u32::from(VK_RSHIFT.0) {
        Some(&SHIFTS[1])
    } else {
        None
    }
}

unsafe extern "system" fn keyboard_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let data = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
        let message = wparam.0 as u32;
        let shift = held_shift(data.vkCode);
        if let Some(shift) = shift
            && ![inject::MAGIC, inject::SHIFT_MAGIC].contains(&data.dwExtraInfo)
        {
            let pressed = matches!(message, WM_KEYDOWN | WM_SYSKEYDOWN);
            shift.store(pressed, Ordering::Relaxed);
        }
        let swallow = match data.dwExtraInfo {
            inject::MAGIC => false,
            inject::SHIFT_MAGIC => shift.is_some_and(|held| !held.load(Ordering::Relaxed)),
            // Our remapped key: the key display, shortcuts and accents see it.
            inject::REMAP_MAGIC => {
                with_context(|c| c.show_key(data, message));
                handle_volume(data, message)
                    || handle_shortcut(data, message)
                    || handle_accents(data, message)
                    || handle_snippets(data, message)
            }
            _ => handle_key(data, message),
        };
        if swallow {
            return LRESULT(1);
        }
    }
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

/// What happens to a physical key.
enum Decision {
    Swallow,
    /// Swallow it and send these keystrokes instead.
    Replace(Vec<Stroke>),
    Accents,
}

/// Returns true if the key must be swallowed.
fn handle_key(data: &KBDLLHOOKSTRUCT, message: u32) -> bool {
    let pressed = matches!(message, WM_KEYDOWN | WM_SYSKEYDOWN);
    let key = key_id(data);
    let decision = with_context(|c| {
        if keys::is_altgr_control(key) {
            c.altgr = pressed;
        }
        // Keystrokes from other programs are not remapped, make no sound and are not
        // counted by the test.
        if data.flags.contains(LLKHF_INJECTED) && !c.options.accept_injected {
            return Decision::Accents;
        }
        c.play_sound(key, pressed);
        if c.capture_key(key, pressed, data.time) {
            return Decision::Swallow;
        }
        match c.remapper.key(key, pressed) {
            Some(strokes) => Decision::Replace(strokes),
            None => {
                c.show_key(data, message);
                Decision::Accents
            }
        }
    });
    match decision {
        Some(Decision::Swallow) => true,
        Some(Decision::Replace(strokes)) => {
            // The context is released: these keystrokes go back through our hook.
            inject::send_strokes(&strokes);
            true
        }
        Some(Decision::Accents) => {
            handle_volume(data, message)
                || handle_shortcut(data, message)
                || handle_accents(data, message)
                || handle_snippets(data, message)
        }
        None => false,
    }
}

fn key_id(data: &KBDLLHOOKSTRUCT) -> u32 {
    keys::id(
        data.vkCode,
        data.scanCode,
        data.flags.contains(LLKHF_EXTENDED),
    )
}

/// Modifiers held down. AltGr counts as none of them.
fn held_modifiers(altgr: bool) -> Modifiers {
    let down = layout::is_down;
    let altgr = altgr && down(VK_RMENU);
    Modifiers {
        ctrl: down(VK_RCONTROL) || (down(VK_LCONTROL) && !altgr),
        shift: down(VK_LSHIFT) || down(VK_RSHIFT),
        alt: down(VK_LMENU) || (down(VK_RMENU) && !altgr),
        win: down(VK_LWIN) || down(VK_RWIN),
    }
}

/// Returns true if it is a key of the volume, and little-box answers to it.
fn handle_volume(data: &KBDLLHOOKSTRUCT, message: u32) -> bool {
    let key = match VIRTUAL_KEY(data.vkCode as u16) {
        VK_VOLUME_UP => VolumeKey::Raise,
        VK_VOLUME_DOWN => VolumeKey::Lower,
        VK_VOLUME_MUTE => VolumeKey::Mute,
        _ => return false,
    };
    let pressed = matches!(message, WM_KEYDOWN | WM_SYSKEYDOWN);
    with_context(|c| {
        let held = c.volume_held == Some(data.vkCode);
        if !pressed {
            c.volume_held.take_if(|key| *key == data.vkCode);
            return held;
        }
        // Held down, the sound does not come and go.
        if held && key == VolumeKey::Mute {
            return true;
        }
        let taken = c.volume.as_ref().is_some_and(|listener| listener(key));
        c.volume_held = taken.then_some(data.vkCode);
        taken
    })
    .unwrap_or(false)
}

/// little-box shortcuts: they take precedence over those of Windows. Returns
/// true if the key is taken.
fn handle_shortcut(data: &KBDLLHOOKSTRUCT, message: u32) -> bool {
    let pressed = matches!(message, WM_KEYDOWN | WM_SYSKEYDOWN);
    let found = with_context(|c| {
        let altgr = c.altgr;
        let found = c
            .shortcuts
            .key(key_id(data), pressed, data.time, || held_modifiers(altgr));
        if matches!(found, Match::Trigger(_) | Match::Tap(_)) {
            c.withdraw_offer();
            let out = c.machine.cancel();
            queue(c, out.effects);
        }
        (found, c.shortcut_window)
    });
    match found {
        Some((found @ (Match::Trigger(action) | Match::Tap(action)), window)) => {
            // The context is released: the neutral key goes back through our hook.
            if matches!(found, Match::Tap(_)) {
                inject::release_win(data.vkCode);
            } else {
                inject::mask();
            }
            unsafe {
                let _ = PostMessageW(
                    Some(HWND(window as *mut c_void)),
                    WM_HOTKEY,
                    WPARAM(action),
                    LPARAM(0),
                );
            }
            true
        }
        Some((Match::Swallow, _)) => true,
        _ => false,
    }
}

impl Context {
    /// Whether the native drawings use the dark theme right now.
    fn dark_theme(&self) -> bool {
        match self.config.general.theme {
            lb_core::config::Theme::Auto => popup::system_uses_dark_theme(),
            lb_core::config::Theme::Light => false,
            lb_core::config::Theme::Dark => true,
        }
    }

    fn play_sound(&mut self, key: u32, pressed: bool) {
        if !self.sound_on || keys::is_altgr_control(key) {
            return;
        }
        if pressed {
            if self.sounding.insert(key) {
                self.player.key(false);
            }
        } else if self.sounding.remove(&key) && self.config.sound.release {
            self.player.key(true);
        }
    }

    /// True if the key goes to the keyboard test.
    fn capture_key(&mut self, key: u32, pressed: bool, time: u32) -> bool {
        let taken = if pressed {
            let taken = self.capture && foreground::is_ours();
            if taken {
                self.captured.insert(key);
            } else {
                // Lost release (locked session): do not swallow the next one.
                self.captured.remove(&key);
            }
            taken
        } else {
            self.captured.remove(&key)
        };
        if taken && self.capture && !keys::is_altgr_control(key) {
            if self.reports.is_empty() {
                post(self.thread_id, WM_APP_REPORT, 0);
            }
            self.reports.push(KeyReport { key, pressed, time });
        }
        taken
    }
}

/// Returns true if the key must be swallowed.
fn handle_accents(data: &KBDLLHOOKSTRUCT, message: u32) -> bool {
    let pressed = matches!(message, WM_KEYDOWN | WM_SYSKEYDOWN);
    with_context(|c| {
        if !c.accents_on {
            return false;
        }
        let ours = data.dwExtraInfo == inject::REMAP_MAGIC;
        if data.flags.contains(LLKHF_INJECTED) && !ours && !c.options.accept_injected {
            // Another program is typing: do not replace anything blindly.
            if pressed {
                let out = c.machine.cancel();
                queue(c, out.effects);
            }
            return false;
        }
        let event = layout::key_event(data.vkCode, data.scanCode, pressed);
        let fullscreen_matters = c.config.accents.disable_in_fullscreen;
        let accents = &c.config.accents;
        let extended = data.flags.contains(LLKHF_EXTENDED);
        let out = c.machine.key_with(
            event,
            || !(fullscreen_matters && foreground::is_fullscreen()),
            || layout::custom_chars(accents, data.vkCode, data.scanCode, extended),
        );
        // The timer starts right away; the rest waits for the callback to return.
        let mut later = Vec::new();
        for effect in out.effects {
            match effect {
                Effect::StartTimer { .. } | Effect::StopTimer => {
                    c.perform(effect);
                }
                other => later.push(other),
            }
        }
        queue(c, later);
        c.sync_mouse_hook();
        out.swallow
    })
    .unwrap_or(false)
}

/// Text expander. Returns true if the key completed an abbreviation or answered
/// an offer: it is swallowed, and the text takes its place.
fn handle_snippets(data: &KBDLLHOOKSTRUCT, message: u32) -> bool {
    let pressed = matches!(message, WM_KEYDOWN | WM_SYSKEYDOWN);
    with_context(|c| {
        // Enter held a little too long must not send the message.
        if c.answered == Some(data.vkCode) {
            if !pressed {
                c.answered = None;
            }
            return true;
        }
        if !pressed {
            return false;
        }
        if !c.snippets_on || (c.ours && !snippets::TRYING.load(Ordering::Relaxed)) {
            return false;
        }
        let ours = data.dwExtraInfo == inject::REMAP_MAGIC;
        if data.flags.contains(LLKHF_INJECTED) && !ours && !c.options.accept_injected {
            // Another program is typing.
            c.withdraw_offer();
            c.expander.reset();
            return false;
        }
        if layout::clicked() {
            c.expander.reset();
        }
        let written = layout::written(data.vkCode, data.scanCode);
        if c.offer.is_some() && !matches!(written, layout::Written::Nothing) {
            let key = VIRTUAL_KEY(data.vkCode as u16);
            let bare = held_modifiers(c.altgr) == Modifiers::default();
            if bare && (key == VK_TAB || key == VK_RETURN) {
                c.answered = Some(data.vkCode);
                c.take_offer();
                post(c.thread_id, WM_APP_EXPAND, 0);
                return true;
            }
            // Anything else goes on as if nothing had been offered.
            c.withdraw_offer();
            if bare && key == VK_ESCAPE {
                c.answered = Some(data.vkCode);
                return true;
            }
        }
        let ch = match written {
            layout::Written::Nothing => return false,
            layout::Written::Moved => {
                c.expander.reset();
                c.after_dead = false;
                return false;
            }
            layout::Written::Dead => {
                c.expander.reset();
                c.after_dead = true;
                return false;
            }
            layout::Written::Char(ch) => ch,
        };
        // Written with the accent of the previous key: not what we read.
        if std::mem::take(&mut c.after_dead) {
            return false;
        }
        if ch == '\u{8}' {
            c.expander.backspace();
            return false;
        }
        let Some(hit) = c.expander.typed(ch) else {
            return false;
        };
        if c.config.snippets.trigger == Trigger::Suggest {
            c.offer = Some(hit);
            c.sync_mouse_hook();
            post(c.thread_id, WM_APP_OFFER, 0);
            return false;
        }
        // The last letter must not open the accent popup over the new text.
        let out = c.machine.cancel();
        queue(c, out.effects);
        c.hit = Some(hit);
        post(c.thread_id, WM_APP_EXPAND, 0);
        true
    })
    .unwrap_or(false)
}

/// Types the text of the abbreviation that was just completed.
fn expand() {
    let found = with_context(|c| {
        let hit = c.hit.take()?;
        let snippets = &c.config.snippets;
        let text = snippets.items.get(hit.index)?.text.clone();
        Some((hit, text, snippets.plain_enter))
    })
    .flatten();
    let Some((hit, text, plain_enter)) = found else {
        return;
    };
    let clipboard = snippets::wants_clipboard(&text)
        .then(desktop::clipboard_text)
        .flatten();
    let expanded = snippets::expand(
        &text,
        hit.case,
        local_time(),
        snippets::current_date_pattern(),
        clipboard.as_deref(),
    );
    // The context is released: these keystrokes go back through our hook.
    inject::type_text(hit.erase, &expanded.text, expanded.left, plain_enter);
    // A caret placed inside the text makes the delimiter pointless.
    if let Some(delimiter) = hit.delimiter
        && !expanded.has_cursor
    {
        inject::type_text(0, delimiter.encode_utf8(&mut [0; 4]), 0, true);
    }
}

unsafe extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32
        && matches!(
            wparam.0 as u32,
            WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN | WM_MOUSEWHEEL
        )
    {
        let data = unsafe { &*(lparam.0 as *const MSLLHOOKSTRUCT) };
        let under = unsafe { WindowFromPoint(data.pt) };
        if under != HWND(popup::visible_window() as *mut c_void) || under.is_invalid() {
            with_context(|c| {
                c.withdraw_offer();
                let out = c.machine.cancel();
                queue(c, out.effects);
            });
        }
    }
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

unsafe extern "system" fn foreground_changed(
    _hook: HWINEVENTHOOK,
    _event: u32,
    _window: HWND,
    _object: i32,
    _child: i32,
    _thread: u32,
    _time: u32,
) {
    let out = with_context(|c| c.machine.cancel()).unwrap_or_default();
    apply(out);
    with_context(|c| {
        let _ = c.refresh_hook();
    });
}
