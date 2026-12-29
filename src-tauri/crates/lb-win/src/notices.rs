//! The notifications that Windows shows, read and answered like a screen reader
//! does: nothing has to be allowed, and those that the user silenced are not
//! there. Windows' own banner waits out of the screen meanwhile. It puts each new
//! one back in its place itself, so that nothing is lost without little-box.

use std::cell::Cell;
use std::sync::mpsc::{Receiver, Sender, channel};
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
    DispatchMessageW, EVENT_OBJECT_UNCLOAKED, FindWindowExW, GetClassNameW, GetWindowRect, MSG,
    MWMO_INPUTAVAILABLE, MsgWaitForMultipleObjectsEx, OBJID_WINDOW, PM_REMOVE, PeekMessageW,
    PostThreadMessageW, QS_ALLINPUT, SET_WINDOW_POS_FLAGS, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE,
    SWP_NOSIZE, SWP_NOZORDER, SetWindowPos, WINEVENT_OUTOFCONTEXT, WM_APP,
};
use windows::core::{Interface, Result, w};

/// Between two looks at a banner that is there.
const LOOK: u32 = 90;
/// A window has come, but nothing is written in it yet.
const COMING: Duration = Duration::from_millis(1500);
/// The shell has this long to answer.
const PATIENCE: u32 = 400;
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
    Answer(u32, Answer),
    Stop,
}

/// Tells the notifications until it is dropped.
pub struct NoticeWatch {
    thread: u32,
    orders: Sender<Order>,
}

impl NoticeWatch {
    /// `takes`: whether the next one is told, else it is left to Windows.
    pub fn new(
        takes: impl Fn() -> bool + Send + 'static,
        listener: impl Fn(NoticeEvent) + Send + 'static,
    ) -> Option<Self> {
        let (orders, received) = channel();
        let (ready, started) = channel();
        std::thread::spawn(move || {
            let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            match Reader::new() {
                Ok(reader) => {
                    let _ = ready.send(Some(unsafe { GetCurrentThreadId() }));
                    reader.run(&received, takes, listener);
                }
                Err(error) => {
                    eprintln!("Notifications: {error}");
                    let _ = ready.send(None);
                }
            }
            if com.is_ok() {
                unsafe { CoUninitialize() };
            }
        });
        let thread = started.recv().ok()??;
        Some(Self { thread, orders })
    }

    pub fn answer(&self, id: u32, answer: Answer) {
        self.send(Order::Answer(id, answer));
    }

    fn send(&self, order: Order) {
        let _ = self.orders.send(order);
        let _ = unsafe { PostThreadMessageW(self.thread, WM_APP, WPARAM(0), LPARAM(0)) };
    }
}

impl Drop for NoticeWatch {
    fn drop(&mut self) {
        self.send(Order::Stop);
    }
}

thread_local! {
    /// The window that has just come.
    static CAME: Cell<Option<isize>> = const { Cell::new(None) };
}

unsafe extern "system" fn uncloaked(
    _hook: HWINEVENTHOOK,
    _event: u32,
    window: HWND,
    object: i32,
    _child: i32,
    _thread: u32,
    _time: u32,
) {
    if object == OBJID_WINDOW.0 && is_core(window) {
        CAME.set(Some(window.0 as isize));
    }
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
    let there = unsafe { GetWindowRect(window, &mut rect) }.is_ok() && rect.left != AWAY;
    if there {
        let flags: SET_WINDOW_POS_FLAGS =
            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS;
        let _ = unsafe { SetWindowPos(window, None, AWAY, AWAY, 0, 0, flags) };
    }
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
    /// The window of the banners, once it is known.
    banner: Option<isize>,
    shown: Vec<Shown>,
    next: u32,
}

impl Reader {
    fn new() -> Result<Self> {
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
                banner: None,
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
        let hook = unsafe {
            SetWinEventHook(
                EVENT_OBJECT_UNCLOAKED,
                EVENT_OBJECT_UNCLOAKED,
                None,
                Some(uncloaked),
                0,
                0,
                WINEVENT_OUTOFCONTEXT,
            )
        };
        // The banner is told once: what was there before stays where it is.
        let mut coming: Option<(HWND, Instant)> = None;
        // Whether the banner that is there is told here.
        let mut taken = false;
        'watch: loop {
            let looking = coming.is_some() || taken;
            unsafe {
                MsgWaitForMultipleObjectsEx(
                    None,
                    if looking { LOOK } else { u32::MAX },
                    QS_ALLINPUT,
                    MWMO_INPUTAVAILABLE,
                );
                let mut message = MSG::default();
                while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&message);
                }
            }
            while let Ok(order) = orders.try_recv() {
                match order {
                    Order::Stop => break 'watch,
                    Order::Answer(id, answer) => self.answer(id, answer),
                }
            }
            if let Some(window) = CAME.take()
                && self.banner.is_none_or(|known| known == window)
            {
                let window = HWND(window as *mut _);
                coming = Some((window, Instant::now()));
                taken = takes();
                // At once: it slides in from the side.
                if taken && self.banner.is_some() {
                    send_away(window);
                }
            }
            if let Some((window, since)) = coming {
                if !taken || since.elapsed() > COMING {
                    coming = None;
                }
                if taken && self.look(window, &listener) {
                    self.banner = Some(window.0 as isize);
                    coming = None;
                } else if coming.is_none() && self.shown.is_empty() {
                    // Another window of the same kind: the start menu, the search.
                    taken = false;
                }
            } else if taken && let Some(window) = self.banner {
                let window = HWND(window as *mut _);
                self.look(window, &listener);
                if !is_shown(window) {
                    taken = false;
                }
            }
        }
        if !hook.is_invalid() {
            let _ = unsafe { UnhookWinEvent(hook) };
        }
    }

    /// Tells what is new on the banner, and what left it. Whether there is something.
    fn look(&mut self, window: HWND, listener: &impl Fn(NoticeEvent)) -> bool {
        let read = if is_shown(window) {
            self.read(window).unwrap_or_default()
        } else {
            Vec::new()
        };
        if !read.is_empty() {
            send_away(window);
        }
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
                if let Ok(Some(one)) = self.one(views.GetElement(at)?) {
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
        let field = rect(0, 100, 200, 140);
        assert!(is_beside(&field, &rect(210, 104, 260, 136)));
        assert!(!is_beside(&field, &rect(0, 150, 90, 190)));
        // Nothing is known of its place.
        assert!(!is_beside(&field, &rect(0, 120, 0, 120)));
    }
}
