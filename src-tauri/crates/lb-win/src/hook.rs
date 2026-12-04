//! Thread du hook : reçoit clavier et souris et distribue chaque touche, dans
//! cet ordre : sons, test du clavier, remappage, raccourcis, accents.

use std::cell::RefCell;
use std::collections::HashSet;
use std::ffi::c_void;
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use lb_core::accents::{AccentMachine, Effect, Output, VariantTable};
use lb_core::config::{AccentsConfig, Config};
use lb_core::keys;
use lb_core::remap::{Remapper, Stroke};
use lb_core::shortcut::{Combo, Match, Matcher, Modifiers};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    VIRTUAL_KEY, VK_LCONTROL, VK_LMENU, VK_LSHIFT, VK_LWIN, VK_RCONTROL, VK_RMENU, VK_RSHIFT,
    VK_RWIN,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::Result;

use crate::audio::Player;
use crate::popup::{self, PopupEvent, PopupHandle, Style};
use crate::{foreground, inject, layout};

const WM_APP_CONFIG: u32 = WM_APP + 1;
const WM_APP_CLICK: u32 = WM_APP + 2;
const WM_APP_EFFECTS: u32 = WM_APP + 3;
const WM_APP_HOVER: u32 = WM_APP + 4;
const WM_APP_CAPTURE: u32 = WM_APP + 5;
const WM_APP_REPORT: u32 = WM_APP + 6;
const WM_APP_SHORTCUTS: u32 = WM_APP + 7;

#[derive(Debug, Clone, Copy, Default)]
pub struct Options {
    /// Traiter aussi les frappes injectées par d'autres programmes. Réservé aux
    /// essais automatisés.
    pub accept_injected: bool,
}

/// Touche vue par le test du clavier.
#[derive(Debug, Clone, Copy)]
pub struct KeyReport {
    /// Identifiant de `lb_core::keys`.
    pub key: u32,
    pub pressed: bool,
    /// Horloge du système, en millisecondes.
    pub time: u32,
}

pub type Listener = Box<dyn Fn(KeyReport) + Send>;

#[derive(Default)]
struct Pending {
    config: Option<Config>,
    /// `Some(None)` : arrêter la capture.
    listener: Option<Option<Listener>>,
    /// Fenêtre à prévenir et raccourcis à surveiller.
    shortcuts: Option<(isize, Vec<(usize, Combo)>)>,
}

/// La fonctionnalité en marche. La détruire retire les hooks.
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

    /// Applique de nouveaux réglages sans redémarrer.
    pub fn set_config(&self, config: Config) {
        if let Ok(mut pending) = self.pending.lock() {
            pending.config = Some(config);
        }
        post(self.thread_id, WM_APP_CONFIG, 0);
    }

    /// Test du clavier : tant qu'un destinataire est fourni et qu'une de nos
    /// fenêtres est au premier plan, les touches lui sont signalées et
    /// n'agissent pas.
    pub fn set_capture(&self, listener: Option<Listener>) {
        if let Ok(mut pending) = self.pending.lock() {
            pending.listener = Some(listener);
        }
        post(self.thread_id, WM_APP_CAPTURE, 0);
    }

    /// Raccourcis à traiter avant Windows. `window` reçoit `WM_HOTKEY` avec le
    /// numéro associé au raccourci reconnu.
    pub fn set_shortcuts(&self, window: isize, combos: Vec<(usize, Combo)>) {
        if let Ok(mut pending) = self.pending.lock() {
            pending.shortcuts = Some((window, combos));
        }
        post(self.thread_id, WM_APP_SHORTCUTS, 0);
    }

    /// Fournit les échantillons du son importé (mono, 16 bits, 44,1 kHz).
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
    /// Accents actifs pour la fenêtre au premier plan.
    accents_on: bool,
    remapper: Remapper,
    player: Player,
    sound_on: bool,
    /// Touches enfoncées : pas de son à la répétition.
    sounding: HashSet<u32>,
    capture: bool,
    /// Appuis avalés par le test : leur relâchement doit l'être aussi.
    captured: HashSet<u32>,
    reports: Vec<KeyReport>,
    shortcuts: Matcher,
    /// Fenêtre qui reçoit les raccourcis reconnus.
    shortcut_window: isize,
    /// AltGr enfoncé : Windows le présente comme Ctrl + Alt.
    altgr: bool,
    popup: PopupHandle,
    keyboard_hook: Option<HHOOK>,
    /// Installé seulement pendant l'attente et l'affichage.
    mouse_hook: Option<HHOOK>,
    timer: Option<(usize, u64)>,
    /// Effets à appliquer hors du rappel du hook.
    queued: Vec<Effect>,
}

thread_local! {
    static CONTEXT: RefCell<Option<Context>> = const { RefCell::new(None) };
}

/// `None` si le contexte est absent ou déjà emprunté (appel réentrant).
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
        // Crée la file de messages avant que quiconque ne poste dedans.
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
            remapper: new_remapper(&config),
            player,
            sound_on: false,
            sounding: HashSet::new(),
            capture: false,
            captured: HashSet::new(),
            reports: Vec::new(),
            shortcuts: Matcher::default(),
            shortcut_window: 0,
            altgr: false,
            config,
            popup,
            keyboard_hook: None,
            mouse_hook: None,
            timer: None,
            queued: Vec::new(),
        }));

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
                WM_APP_REPORT => {
                    let reports = with_context(|c| std::mem::take(&mut c.reports));
                    // Hors du contexte : le destinataire peut prendre son temps.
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
        // Les touches déjà enfoncées gardent leur relâchement prévu.
        c.remapper.set_rules(remap_rules(&config));
        c.player.select(&config.sound.sound, config.sound.volume);
        c.config = config;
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

fn new_remapper(config: &Config) -> Remapper {
    Remapper::new(remap_rules(config))
}

impl Context {
    /// Installe, réinstalle ou retire le hook clavier selon la fenêtre active.
    /// La réinstallation à chaque changement de fenêtre répare aussi un hook que
    /// Windows aurait retiré en silence (veille, rappel trop lent).
    fn refresh_hook(&mut self) -> Result<()> {
        self.remove_keyboard_hook();
        // Les relâchements survenus sans nous (fenêtre élevée, verrouillage).
        self.machine
            .retain_held(|vk| layout::is_down(VIRTUAL_KEY(vk as u16)));
        let accents = &self.config.accents;
        self.accents_on = accents.enabled && !foreground::is_blocked(&accents.excluded_apps);
        let sound = &self.config.sound;
        self.sound_on = sound.enabled && !foreground::is_blocked(&sound.excluded_apps);
        // Les relâchements survenus sans nous ne doivent pas rendre muet.
        self.sounding.clear();
        let needed = self.accents_on
            || self.sound_on
            || self.capture
            || !self.remapper.is_empty()
            || !self.captured.is_empty()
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

    /// Effets sans appel bloquant ni réentrant : sûrs dans le rappel du hook.
    /// L'injection est rendue à l'appelant.
    fn perform(&mut self, effect: Effect) -> Option<char> {
        match effect {
            Effect::StartTimer { generation, ms } => {
                self.stop_timer();
                let id = unsafe { SetTimer(None, 0, ms, None) };
                self.timer = Some((id, generation));
            }
            Effect::StopTimer => self.stop_timer(),
            Effect::Show { variants } => {
                let style = Style {
                    zoom: self.config.accents.popup_scale as f32 / 100.0,
                    theme: self.config.general.theme,
                };
                self.popup.show(variants, style);
            }
            Effect::Select { index } => self.popup.select(index),
            Effect::Hide => self.popup.hide(),
            Effect::Replace { ch } => return Some(ch),
        }
        None
    }

    fn sync_mouse_hook(&mut self) {
        if self.machine.is_active() {
            self.install_mouse_hook();
        } else {
            self.remove_mouse_hook();
        }
    }
}

/// Applique un résultat de la machine, hors de tout rappel de hook.
fn apply(out: Output) {
    let mut replacement = None;
    with_context(|c| {
        for effect in out.effects {
            replacement = c.perform(effect).or(replacement);
        }
        c.sync_mouse_hook();
    });
    // Le contexte doit être libéré : l'injection repasse par notre hook.
    if let Some(ch) = replacement {
        inject::replace_last_char(ch);
    }
}

/// Met de côté les effets d'un événement vu par un hook, pour répondre vite.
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

unsafe extern "system" fn keyboard_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let data = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
        let message = wparam.0 as u32;
        let swallow = match data.dwExtraInfo {
            inject::MAGIC => false,
            // Notre touche remappée : raccourcis et accents la voient.
            inject::REMAP_MAGIC => handle_shortcut(data, message) || handle_accents(data, message),
            _ => handle_key(data, message),
        };
        if swallow {
            return LRESULT(1);
        }
    }
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

/// Sort réservé à une touche physique.
enum Decision {
    Swallow,
    /// L'avaler et envoyer ces frappes à la place.
    Replace(Vec<Stroke>),
    Accents,
}

/// Renvoie vrai si la touche doit être avalée.
fn handle_key(data: &KBDLLHOOKSTRUCT, message: u32) -> bool {
    let pressed = matches!(message, WM_KEYDOWN | WM_SYSKEYDOWN);
    let key = key_id(data);
    let decision = with_context(|c| {
        if keys::is_altgr_control(key) {
            c.altgr = pressed;
        }
        // Les frappes d'autres programmes ne sont ni remappées, ni sonores, ni
        // comptées par le test.
        if data.flags.contains(LLKHF_INJECTED) && !c.options.accept_injected {
            return Decision::Accents;
        }
        c.play_sound(key, pressed);
        if c.capture_key(key, pressed, data.time) {
            return Decision::Swallow;
        }
        match c.remapper.key(key, pressed) {
            Some(strokes) => Decision::Replace(strokes),
            None => Decision::Accents,
        }
    });
    match decision {
        Some(Decision::Swallow) => true,
        Some(Decision::Replace(strokes)) => {
            // Le contexte est libéré : ces frappes repassent par notre hook.
            inject::send_strokes(&strokes);
            true
        }
        Some(Decision::Accents) => handle_shortcut(data, message) || handle_accents(data, message),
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

/// Modificateurs enfoncés. AltGr n'en est aucun.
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

/// Raccourcis de little-box : ils passent avant ceux de Windows. Renvoie vrai si
/// la touche est prise.
fn handle_shortcut(data: &KBDLLHOOKSTRUCT, message: u32) -> bool {
    let pressed = matches!(message, WM_KEYDOWN | WM_SYSKEYDOWN);
    let found = with_context(|c| {
        let altgr = c.altgr;
        let found = c
            .shortcuts
            .key(key_id(data), pressed, data.time, || held_modifiers(altgr));
        if matches!(found, Match::Trigger(_)) {
            let out = c.machine.cancel();
            queue(c, out.effects);
        }
        (found, c.shortcut_window)
    });
    match found {
        Some((Match::Trigger(action), window)) => {
            // Le contexte est libéré : la touche neutre repasse par notre hook.
            inject::mask();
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

    /// Vrai si la touche revient au test du clavier.
    fn capture_key(&mut self, key: u32, pressed: bool, time: u32) -> bool {
        let taken = if pressed {
            let taken = self.capture && foreground::is_ours();
            if taken {
                self.captured.insert(key);
            } else {
                // Relâchement perdu (verrouillage) : ne pas avaler le prochain.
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

/// Renvoie vrai si la touche doit être avalée.
fn handle_accents(data: &KBDLLHOOKSTRUCT, message: u32) -> bool {
    let pressed = matches!(message, WM_KEYDOWN | WM_SYSKEYDOWN);
    with_context(|c| {
        if !c.accents_on {
            return false;
        }
        let ours = data.dwExtraInfo == inject::REMAP_MAGIC;
        if data.flags.contains(LLKHF_INJECTED) && !ours && !c.options.accept_injected {
            // Un autre programme écrit : ne rien remplacer à l'aveugle.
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
        // Le minuteur part tout de suite ; le reste attend la sortie du rappel.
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
