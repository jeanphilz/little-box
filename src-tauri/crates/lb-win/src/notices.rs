//! The notifications that Windows shows, read and answered like a screen reader
//! does: nothing has to be allowed, and those that the user silenced are not
//! there. Windows' own banner waits out of the screen meanwhile. It puts each new
//! one back in its place itself, so that nothing is lost without little-box.

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use lb_core::notice::{Notice, sort};
use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::{
    CUIAutomation8, HWINEVENTHOOK, IUIAutomation2, IUIAutomationCacheRequest,
    IUIAutomationCondition, IUIAutomationElement, IUIAutomationInvokePattern, SetWinEventHook,
    TreeScope_Descendants, UIA_AutomationIdPropertyId, UIA_BoundingRectanglePropertyId,
    UIA_ClassNamePropertyId, UIA_InvokePatternId, UIA_NamePropertyId, UnhookWinEvent,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, EVENT_OBJECT_CLOAKED, EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_UNCLOAKED,
    FindWindowExW, GetClassNameW, GetMessageW, GetWindowRect, GetWindowThreadProcessId, IsWindow,
    MSG, OBJID_WINDOW, PM_NOREMOVE, PeekMessageW, PostThreadMessageW, SET_WINDOW_POS_FLAGS,
    SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SetWindowPos,
    WINEVENT_OUTOFCONTEXT, WM_APP, WM_QUIT,
};
use windows::core::{Interface, Result, w};

use crate::foreground::window_exe_name;

/// Between two looks at a banner that is there.
const LOOK: Duration = Duration::from_millis(90);
/// A window has come, but nothing is written in it yet.
const COMING: Duration = Duration::from_millis(1500);
/// The shell has this long to answer.
const PATIENCE: u32 = 400;
/// The banner is given back before the end: a question to the shell may go on.
const END: Duration = Duration::from_millis(600);
/// Out of every screen.
const AWAY: i32 = -30_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoticeEvent {
    Come(Notice),
    /// Windows took it away: its buttons do nothing any more.
    Gone(u32),
}

/// What is done with a notification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    Open,
    /// It goes to the notification centre.
    Close,
    /// One of its buttons.
    Press(usize),
}

enum Order {
    /// A window has come, that may be the banner. Whether it is told here.
    Came(isize, bool),
    Answer(u32, Answer),
    Stop,
}

/// Tells the notifications until it is dropped.
pub struct NoticeWatch {
    guard: u32,
    /// Closed once the reader has finished.
    done: Receiver<()>,
    orders: Sender<Order>,
}

impl NoticeWatch {
    /// `takes`: whether the next one is told, else it is left to Windows.
    pub fn new(
        takes: impl Fn() -> bool + Send + Sync + 'static,
        listener: impl Fn(NoticeEvent) + Send + 'static,
    ) -> Option<Self> {
        let (orders, received) = channel();
        let (ready, started) = channel();
        let banner = Arc::new(Banner::default());
        let takes = Arc::new(takes);
        let (reading, done) = channel::<()>();
        {
            let (banner, takes) = (banner.clone(), takes.clone());
            std::thread::spawn(move || {
                let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
                match Reader::new(banner) {
                    Ok(reader) => {
                        let _ = ready.send(true);
                        reader.run(&received, &*takes, listener);
                    }
                    Err(error) => {
                        eprintln!("Notifications: {error}");
                        let _ = ready.send(false);
                    }
                }
                drop(reading);
                if com.is_ok() {
                    unsafe { CoUninitialize() };
                }
            });
        }
        if !started.recv().ok()? {
            return None;
        }
        // Apart from the reader, that waits for the answers of the shell.
        let (ready, started) = channel();
        let came = orders.clone();
        std::thread::spawn(move || {
            let thread = unsafe {
                // From here on, what is posted to it arrives.
                let _ = PeekMessageW(&mut MSG::default(), None, 0, 0, PM_NOREMOVE);
                GetCurrentThreadId()
            };
            banner.guard.store(thread, Ordering::Release);
            let _ = ready.send(thread);
            guard(banner, move || takes(), came);
        });
        let guard = started.recv().ok()?;
        Some(Self {
            guard,
            done,
            orders,
        })
    }

    pub fn answer(&self, id: u32, answer: Answer) {
        self.send(Order::Answer(id, answer));
    }

    fn send(&self, order: Order) {
        let _ = self.orders.send(order);
    }
}

impl Drop for NoticeWatch {
    fn drop(&mut self) {
        self.send(Order::Stop);
        let _ = self.done.recv_timeout(END);
        let _ = unsafe { PostThreadMessageW(self.guard, WM_QUIT, WPARAM(0), LPARAM(0)) };
    }
}

/// The window where Windows shows the notifications: always the same one, that it
/// cloaks between two of them.
#[derive(Default)]
struct Banner {
    /// The thread that follows it.
    guard: AtomicU32,
    /// 0 until it is known.
    window: AtomicIsize,
    /// It is kept out of the screen.
    hidden: AtomicBool,
    /// Where Windows wanted it.
    place: Mutex<Option<(i32, i32)>>,
}

impl Banner {
    /// `None` too once the shell was started again: it then has another one.
    fn window(&self) -> Option<HWND> {
        let window = HWND(self.window.load(Ordering::Acquire) as *mut _);
        unsafe { IsWindow(Some(window)) }
            .as_bool()
            .then_some(window)
    }

    /// Windows has just put it in its place, or made it larger.
    fn hide(&self, window: HWND) {
        let mut rect = RECT::default();
        if unsafe { GetWindowRect(window, &mut rect) }.is_ok() && !is_away(&rect) {
            *self.place.lock().unwrap_or_else(PoisonError::into_inner) =
                Some((rect.left, rect.top));
            put(window, AWAY, AWAY);
        }
    }

    /// Its content told that it is this one.
    fn learn(&self, window: HWND) {
        self.window.store(window.0 as isize, Ordering::Release);
        self.hidden.store(true, Ordering::Release);
        self.hide(window);
        let guard = self.guard.load(Ordering::Acquire);
        let _ = unsafe { PostThreadMessageW(guard, WM_APP, WPARAM(0), LPARAM(0)) };
    }

    /// Windows shows it after all.
    fn give_back(&self) {
        let place = self.place.lock().unwrap_or_else(PoisonError::into_inner);
        if self.hidden.swap(false, Ordering::AcqRel)
            && let (Some(window), Some((left, top))) = (self.window(), *place)
        {
            put(window, left, top);
        }
    }
}

struct Guard {
    banner: Arc<Banner>,
    takes: Box<dyn Fn() -> bool>,
    came: Sender<Order>,
}

thread_local! {
    static GUARD: RefCell<Option<Guard>> = const { RefCell::new(None) };
}

/// Hides the banner as soon as it comes, and each time that Windows puts it back:
/// once with its place, then with the size of what is written in it, a tenth of a
/// second later. Until the thread is told to quit.
fn guard(banner: Arc<Banner>, takes: impl Fn() -> bool + 'static, came: Sender<Order>) {
    if let Some(window) = core_windows().find(|window| is_banner_at_rest(*window)) {
        banner.window.store(window.0 as isize, Ordering::Release);
    }
    GUARD.set(Some(Guard {
        banner: banner.clone(),
        takes: Box::new(takes),
        came,
    }));
    let hook = |first, last, process| unsafe {
        SetWinEventHook(
            first,
            last,
            None,
            Some(moved),
            process,
            0,
            WINEVENT_OUTOFCONTEXT,
        )
    };
    let unhook = |hook: HWINEVENTHOOK| {
        if !hook.is_invalid() {
            let _ = unsafe { UnhookWinEvent(hook) };
        }
    };
    let comes = hook(EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED, 0);
    // Only those of its program: the pointer moves too.
    let mut moves = (0, HWINEVENTHOOK::default());
    loop {
        let window = banner.window.load(Ordering::Acquire);
        if window != moves.0 {
            let mut process = 0;
            unsafe { GetWindowThreadProcessId(HWND(window as *mut _), Some(&mut process)) };
            unhook(moves.1);
            let event = EVENT_OBJECT_LOCATIONCHANGE;
            let hook = (process != 0).then(|| hook(event, event, process));
            moves = (window, hook.unwrap_or_default());
        }
        let mut message = MSG::default();
        if unsafe { GetMessageW(&mut message, None, 0, 0) }.0 <= 0 {
            break;
        }
        unsafe { DispatchMessageW(&message) };
    }
    unhook(comes);
    unhook(moves.1);
    GUARD.set(None);
}

unsafe extern "system" fn moved(
    _hook: HWINEVENTHOOK,
    event: u32,
    window: HWND,
    object: i32,
    _child: i32,
    _thread: u32,
    _time: u32,
) {
    if object != OBJID_WINDOW.0 {
        return;
    }
    GUARD.with_borrow(|guard| {
        let Some(Guard {
            banner,
            takes,
            came,
        }) = guard
        else {
            return;
        };
        let mut known = banner.window();
        if event == EVENT_OBJECT_UNCLOAKED && known.is_none() && is_core(window) {
            if is_banner_at_rest(window) {
                banner.window.store(window.0 as isize, Ordering::Release);
                known = Some(window);
            } else {
                // Perhaps: what is written in it will tell.
                let _ = came.send(Order::Came(window.0 as isize, takes()));
            }
        }
        if known != Some(window) {
            return;
        }
        match event {
            EVENT_OBJECT_UNCLOAKED => {
                let taken = takes();
                banner.hidden.store(taken, Ordering::Release);
                if taken {
                    banner.hide(window);
                }
                let _ = came.send(Order::Came(window.0 as isize, taken));
            }
            EVENT_OBJECT_CLOAKED => banner.hidden.store(false, Ordering::Release),
            _ if banner.hidden.load(Ordering::Acquire) => banner.hide(window),
            _ => {}
        }
    });
}

fn core_windows() -> impl Iterator<Item = HWND> {
    let next =
        |last| unsafe { FindWindowExW(None, last, w!("Windows.UI.Core.CoreWindow"), None).ok() };
    std::iter::successors(next(None), move |last| next(Some(*last)))
}

/// Between two notifications, and when it has just come, it has no height. Its
/// name is in the language of Windows.
fn is_banner_at_rest(window: HWND) -> bool {
    let mut rect = RECT::default();
    unsafe { GetWindowRect(window, &mut rect) }.is_ok()
        && rect.bottom == rect.top
        && rect.right - rect.left > 100
        && window_exe_name(window).is_some_and(|name| name == "shellexperiencehost.exe")
}

fn is_core(window: HWND) -> bool {
    let mut name = [0u16; 40];
    let length = unsafe { GetClassNameW(window, &mut name) }.max(0) as usize;
    String::from_utf16_lossy(&name[..length]) == "Windows.UI.Core.CoreWindow"
}

fn is_shown(window: HWND) -> bool {
    let mut cloaked = 0u32;
    let read = unsafe {
        DwmGetWindowAttribute(
            window,
            DWMWA_CLOAKED,
            (&raw mut cloaked).cast(),
            size_of::<u32>() as u32,
        )
    };
    read.is_ok() && cloaked == 0
}

/// Out of the screen. It can still be read, and its buttons pressed.
pub(crate) fn send_away(window: HWND) {
    let mut rect = RECT::default();
    if unsafe { GetWindowRect(window, &mut rect) }.is_ok() && !is_away(&rect) {
        put(window, AWAY, AWAY);
    }
}

/// Not to the pixel: the coordinates depend on the scale that the program knows.
fn is_away(rect: &RECT) -> bool {
    rect.left < AWAY / 2
}

fn put(window: HWND, left: i32, top: i32) {
    let flags: SET_WINDOW_POS_FLAGS =
        SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS;
    let _ = unsafe { SetWindowPos(window, None, left, top, 0, 0, flags) };
}

/// One notification of the banner.
struct Shown {
    view: IUIAutomationElement,
    buttons: Vec<IUIAutomationElement>,
    close: Option<IUIAutomationElement>,
    notice: Notice,
}

struct Reader {
    automation: IUIAutomation2,
    /// Everything that is read, in one question.
    cache: IUIAutomationCacheRequest,
    views: IUIAutomationCondition,
    all: IUIAutomationCondition,
    banner: Arc<Banner>,
    shown: Vec<Shown>,
    next: u32,
}

impl Reader {
    fn new(banner: Arc<Banner>) -> Result<Self> {
        unsafe {
            let automation: IUIAutomation2 =
                CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)?;
            automation.SetConnectionTimeout(PATIENCE)?;
            automation.SetTransactionTimeout(PATIENCE)?;
            let cache = automation.CreateCacheRequest()?;
            for property in [
                UIA_AutomationIdPropertyId,
                UIA_NamePropertyId,
                UIA_BoundingRectanglePropertyId,
            ] {
                cache.AddProperty(property)?;
            }
            Ok(Self {
                views: automation.CreatePropertyCondition(
                    UIA_ClassNamePropertyId,
                    &VARIANT::from("FlexibleToastView"),
                )?,
                all: automation.CreateTrueCondition()?,
                cache,
                automation,
                banner,
                shown: Vec::new(),
                next: 1,
            })
        }
    }

    fn run(
        mut self,
        orders: &Receiver<Order>,
        takes: impl Fn() -> bool,
        listener: impl Fn(NoticeEvent),
    ) {
        // The banner is told once: what was there before stays where it is.
        let mut coming: Option<Instant> = None;
        // The one that is told here.
        let mut taken: Option<HWND> = None;
        loop {
            let order = if taken.is_some() {
                orders.recv_timeout(LOOK)
            } else {
                orders.recv().map_err(|_| RecvTimeoutError::Disconnected)
            };
            match order {
                Ok(Order::Came(window, told)) => {
                    taken = told.then_some(HWND(window as *mut _));
                    coming = Some(Instant::now());
                }
                Ok(Order::Answer(id, answer)) => self.answer(id, answer),
                Err(RecvTimeoutError::Timeout) => {}
                Ok(Order::Stop) | Err(RecvTimeoutError::Disconnected) => break,
            }
            let Some(window) = taken else {
                self.forget(&listener);
                continue;
            };
            // An application took the whole screen: the capsule is not there any more.
            if !takes() {
                self.banner.give_back();
                self.forget(&listener);
                taken = None;
                continue;
            }
            if self.look(window, &listener) {
                coming = None;
                if self.banner.window() != Some(window) {
                    // Known from now on: the guard follows it.
                    self.banner.learn(window);
                }
            } else if !is_shown(window) {
                taken = None;
            } else if coming.is_none_or(|since| since.elapsed() > COMING) {
                // Nothing that can be told, or another window of the same kind: the
                // start menu, the search. Windows shows it.
                if self.banner.window() == Some(window) {
                    self.banner.give_back();
                }
                taken = None;
            }
        }
        self.banner.give_back();
    }

    fn forget(&mut self, listener: &impl Fn(NoticeEvent)) {
        for gone in self.shown.drain(..) {
            listener(NoticeEvent::Gone(gone.notice.id));
        }
    }

    /// Tells what is new on the banner, and what left it. Whether there is something.
    fn look(&mut self, window: HWND, listener: &impl Fn(NoticeEvent)) -> bool {
        let read = if is_shown(window) {
            match self.read(window) {
                Ok(read) => read,
                // The shell is busy: what was there still is.
                Err(_) => return !self.shown.is_empty(),
            }
        } else {
            Vec::new()
        };
        let mut before = std::mem::take(&mut self.shown);
        for mut one in read {
            let known = before.iter().position(|known| self.is_same(known, &one));
            let told = match known {
                Some(at) => {
                    let known = before.swap_remove(at);
                    one.notice.id = known.notice.id;
                    known.notice == one.notice
                }
                None => {
                    one.notice.id = self.next;
                    self.next = self.next.wrapping_add(1).max(1);
                    false
                }
            };
            if !told {
                listener(NoticeEvent::Come(one.notice.clone()));
            }
            self.shown.push(one);
        }
        for gone in before {
            listener(NoticeEvent::Gone(gone.notice.id));
        }
        !self.shown.is_empty()
    }

    /// The view of a notification stays the same while its text changes.
    fn is_same(&self, one: &Shown, other: &Shown) -> bool {
        unsafe { self.automation.CompareElements(&one.view, &other.view) }
            .is_ok_and(|same| same.as_bool())
    }

    fn read(&self, window: HWND) -> Result<Vec<Shown>> {
        let mut found = Vec::new();
        unsafe {
            let root = self.automation.ElementFromHandle(window)?;
            let views = root.FindAllBuildCache(TreeScope_Descendants, &self.views, &self.cache)?;
            for at in 0..views.Length()? {
                if let Some(one) = self.one(views.GetElement(at)?)? {
                    found.push(one);
                }
            }
        }
        Ok(found)
    }

    /// `None` while nothing is written in it.
    fn one(&self, view: IUIAutomationElement) -> Result<Option<Shown>> {
        let mut notice = Notice {
            id: 0,
            app: String::new(),
            title: String::new(),
            text: String::new(),
            actions: Vec::new(),
            call: false,
        };
        let (mut buttons, mut labels, mut fields) = (Vec::new(), Vec::new(), Vec::new());
        let mut close = None;
        let pressing;
        unsafe {
            // Followed by its number when there are several.
            pressing = view
                .CachedAutomationId()?
                .to_string()
                .starts_with("PriorityToastView");
            let parts = view.FindAllBuildCache(TreeScope_Descendants, &self.all, &self.cache)?;
            for at in 0..parts.Length()? {
                let part = parts.GetElement(at)?;
                let name = part.CachedName()?.to_string();
                match part.CachedAutomationId()?.to_string().as_str() {
                    "SenderName" => notice.app = name,
                    "Title" | "TitleText" => notice.title = name,
                    "MessageText" => {
                        if !notice.text.is_empty() {
                            notice.text.push('\n');
                        }
                        notice.text.push_str(&name);
                    }
                    "DismissButton" => close = Some(part),
                    "Edit" => fields.push(part.CachedBoundingRectangle()?),
                    "VerbButton" => {
                        let place = part.CachedBoundingRectangle()?;
                        // Beside a field, it sends what is written there: nothing, here.
                        let sends = fields.iter().any(|field| is_beside(field, &place));
                        if !sends && !name.trim().is_empty() {
                            labels.push((buttons.len(), name));
                        }
                        buttons.push(part);
                    }
                    _ => {}
                }
            }
        }
        if notice.title.is_empty() && notice.text.is_empty() {
            return Ok(None);
        }
        (notice.actions, notice.call) = sort(labels, pressing);
        Ok(Some(Shown {
            view,
            buttons,
            close,
            notice,
        }))
    }

    fn answer(&self, id: u32, answer: Answer) {
        let Some(shown) = self.shown.iter().find(|shown| shown.notice.id == id) else {
            return;
        };
        let part = match answer {
            Answer::Open => Some(&shown.view),
            Answer::Close => shown.close.as_ref(),
            Answer::Press(at) => shown.buttons.get(at),
        };
        let press = |part: &IUIAutomationElement| unsafe {
            part.GetCurrentPattern(UIA_InvokePatternId)?
                .cast::<IUIAutomationInvokePattern>()?
                .Invoke()
        };
        if let Some(Err(error)) = part.map(press) {
            eprintln!("Notifications: {error}");
        }
    }
}

fn is_beside(field: &RECT, button: &RECT) -> bool {
    let middle = i32::midpoint(button.top, button.bottom);
    button.bottom > button.top && (field.top..field.bottom).contains(&middle)
}

/// The panel that Windows shows when the volume or the brightness changes. It has
/// no name, unlike the other windows of its kind, and is small.
fn level_panel() -> Option<HWND> {
    let mut last = None;
    loop {
        let window =
            unsafe { FindWindowExW(None, last, w!("XamlExplorerHostIslandWindow"), None) }.ok()?;
        if is_level_panel(window) {
            return Some(window);
        }
        last = Some(window);
    }
}

pub(crate) fn has_level_panel() -> bool {
    level_panel().is_some()
}

fn is_level_panel(window: HWND) -> bool {
    use windows::Win32::UI::HiDpi::GetDpiForWindow;
    use windows::Win32::UI::WindowsAndMessaging::{GetWindowTextLengthW, IsWindowVisible};
    let mut rect = RECT::default();
    unsafe {
        if !IsWindowVisible(window).as_bool()
            || GetWindowTextLengthW(window) > 0
            || GetWindowRect(window, &mut rect).is_err()
        {
            return false;
        }
        let scale = f64::from(GetDpiForWindow(window).max(96)) / 96.0;
        let (width, height) = (
            f64::from(rect.right - rect.left) / scale,
            f64::from(rect.bottom - rect.top) / scale,
        );
        (100.0..420.0).contains(&width) && (30.0..100.0).contains(&height)
    }
}

/// The capsule shows the level that has just changed: the panel of Windows, that
/// comes a moment later, says the same thing twice.
pub fn hide_level_panel() {
    use std::sync::Mutex;
    /// Until when it is looked for.
    static UNTIL: Mutex<Option<Instant>> = Mutex::new(None);
    const COMES: Duration = Duration::from_millis(900);
    let lock = || {
        UNTIL
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    };
    if lock().replace(Instant::now() + COMES).is_some() {
        return;
    }
    std::thread::spawn(move || {
        loop {
            if let Some(window) = level_panel() {
                send_away(window);
            }
            {
                let mut until = lock();
                if until.is_none_or(|until| Instant::now() > until) {
                    *until = None;
                    break;
                }
            }
            std::thread::sleep(Duration::from_millis(12));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_button_that_sends_is_beside_its_field() {
        let rect = |left, top, right, bottom| RECT {
            left,
            top,
            right,
            bottom,
        };
        assert!(is_away(&rect(-52_500, 0, 0, 0)) && is_away(&rect(-17_143, 0, 0, 0)));
        assert!(!is_away(&rect(-3840, 0, 0, 0)));
        let field = rect(0, 100, 200, 140);
        assert!(is_beside(&field, &rect(210, 104, 260, 136)));
        assert!(!is_beside(&field, &rect(0, 150, 90, 190)));
        // Nothing is known of its place.
        assert!(!is_beside(&field, &rect(0, 120, 0, 120)));
    }
}
