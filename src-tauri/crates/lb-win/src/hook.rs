//! Thread du hook : reçoit clavier et souris, fait avancer la machine à états
//! et applique ses effets.

use std::cell::RefCell;
use std::ffi::c_void;
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use lb_core::accents::{AccentMachine, Effect, Output, VariantTable};
use lb_core::config::{AccentsConfig, Config};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext,
};
use windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::Result;

use crate::popup::{self, PopupEvent, PopupHandle, Style};
use crate::{foreground, inject, layout};

const WM_APP_CONFIG: u32 = WM_APP + 1;
const WM_APP_CLICK: u32 = WM_APP + 2;
const WM_APP_EFFECTS: u32 = WM_APP + 3;
const WM_APP_HOVER: u32 = WM_APP + 4;

#[derive(Debug, Clone, Copy, Default)]
pub struct Options {
    /// Traiter aussi les frappes injectées par d'autres programmes. Réservé aux
    /// essais automatisés.
    pub accept_injected: bool,
}

/// La fonctionnalité en marche. La détruire retire les hooks.
pub struct Engine {
    thread_id: u32,
    pending_config: Arc<Mutex<Option<Config>>>,
    thread: Option<JoinHandle<()>>,
}

impl Engine {
    pub fn start(config: Config, options: Options) -> Result<Self> {
        let pending_config = Arc::new(Mutex::new(None));
        let shared = pending_config.clone();
        let (ready_tx, ready_rx) = channel();
        let thread = std::thread::Builder::new()
            .name("lb-hook".into())
            .spawn(move || run(config, options, shared, ready_tx))
            .map_err(|_| windows::core::Error::from_thread())?;
        let thread_id = ready_rx
            .recv()
            .map_err(|_| windows::core::Error::from_thread())??;
        Ok(Self {
            thread_id,
            pending_config,
            thread: Some(thread),
        })
    }

    /// Applique de nouveaux réglages sans redémarrer.
    pub fn set_config(&self, config: Config) {
        if let Ok(mut pending) = self.pending_config.lock() {
            *pending = Some(config);
        }
        post(self.thread_id, WM_APP_CONFIG, 0);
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
    pending_config: Arc<Mutex<Option<Config>>>,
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

        CONTEXT.set(Some(Context {
            thread_id,
            options,
            machine: new_machine(&config.accents),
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
                    let config = pending_config.lock().ok().and_then(|mut p| p.take());
                    if let Some(config) = config {
                        reconfigure(config);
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
        c.config = config;
        let _ = c.refresh_hook();
    });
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
        if !accents.enabled || foreground::is_blocked(&accents.excluded_apps) {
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
        if data.dwExtraInfo != inject::MAGIC && handle_key(data, wparam.0 as u32) {
            return LRESULT(1);
        }
    }
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

/// Renvoie vrai si la touche doit être avalée.
fn handle_key(data: &KBDLLHOOKSTRUCT, message: u32) -> bool {
    let pressed = matches!(message, WM_KEYDOWN | WM_SYSKEYDOWN);
    with_context(|c| {
        if data.flags.contains(LLKHF_INJECTED) && !c.options.accept_injected {
            // Un autre programme écrit : ne rien remplacer à l'aveugle.
            if pressed {
                let out = c.machine.cancel();
                queue(c, out.effects);
            }
            return false;
        }
        let event = layout::key_event(data.vkCode, data.scanCode, pressed);
        let fullscreen_matters = c.config.accents.disable_in_fullscreen;
        let out = c.machine.key(event, || {
            !(fullscreen_matters && foreground::is_fullscreen())
        });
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
