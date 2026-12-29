//! Keeps a window on the desktop: above its icons, below every other window, and
//! still there when Windows shows the desktop.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};

use windows::Win32::Foundation::{COLORREF, HANDLE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Power::{
    HPOWERNOTIFY, POWERBROADCAST_SETTING, RegisterPowerSettingNotification,
    UnregisterPowerSettingNotification,
};
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    DEVICE_NOTIFY_WINDOW_HANDLE, FindWindowW, GWL_EXSTYLE, GWLP_HWNDPARENT, GetWindowLongPtrW,
    HWND_BOTTOM, LWA_ALPHA, MA_NOACTIVATE, PBT_POWERSETTINGCHANGE, SPI_SETWORKAREA, SWP_NOACTIVATE,
    SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SetLayeredWindowAttributes, SetWindowLongPtrW,
    SetWindowPos, WINDOWPOS, WM_DISPLAYCHANGE, WM_MOUSEACTIVATE, WM_NCDESTROY, WM_POWERBROADCAST,
    WM_SETTINGCHANGE, WM_WINDOWPOSCHANGING, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TRANSPARENT,
};
use windows::core::{GUID, w};

const SUBCLASS: usize = 0x6C62;

/// `GUID_CONSOLE_DISPLAY_STATE`: the screen goes off or on, sleep included.
const DISPLAY_STATE: GUID = GUID::from_u128(0x6fe69556_704a_47a0_8f24_c28d936fda47);

/// What happened to the desktop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PinnedEvent {
    /// The screen or the taskbar changed: the place has to be found again.
    Moved,
    /// The screen is on again. What was drawn before may be lost.
    Woke,
}

type Listener = Box<dyn Fn(PinnedEvent) + Send + Sync>;
static LISTENER: OnceLock<Listener> = OnceLock::new();
/// Registration for the state of the screen, to give back with the window.
static WATCH: AtomicIsize = AtomicIsize::new(0);
static DARK: AtomicBool = AtomicBool::new(false);

unsafe extern "system" fn procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    match message {
        WM_WINDOWPOSCHANGING => {
            // Whatever is asked, a click included.
            let position = unsafe { &mut *(lparam.0 as *mut WINDOWPOS) };
            position.hwndInsertAfter = HWND_BOTTOM;
            position.flags &= !SWP_NOZORDER;
        }
        // The keyboard stays where it is.
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_DISPLAYCHANGE => notify(PinnedEvent::Moved),
        WM_SETTINGCHANGE if wparam.0 == SPI_SETWORKAREA.0 as usize => notify(PinnedEvent::Moved),
        WM_POWERBROADCAST if wparam.0 == PBT_POWERSETTINGCHANGE as usize && lparam.0 != 0 => {
            let setting = unsafe { &*(lparam.0 as *const POWERBROADCAST_SETTING) };
            if setting.PowerSetting == DISPLAY_STATE && lit_again(setting.Data[0]) {
                notify(PinnedEvent::Woke);
            }
        }
        WM_NCDESTROY => unsafe {
            let watch = WATCH.swap(0, Ordering::AcqRel);
            if watch != 0 {
                let _ = UnregisterPowerSettingNotification(HPOWERNOTIFY(watch));
            }
            let _ = RemoveWindowSubclass(window, Some(procedure), SUBCLASS);
        },
        _ => {}
    }
    unsafe { DefSubclassProc(window, message, wparam, lparam) }
}

fn notify(event: PinnedEvent) {
    if let Some(listener) = LISTENER.get() {
        listener(event);
    }
}

/// `state`: 0 off, 1 on, 2 dimmed. Windows also tells it once at the start.
fn lit_again(state: u8) -> bool {
    match state {
        0 => {
            DARK.store(true, Ordering::Release);
            false
        }
        1 => DARK.swap(false, Ordering::AcqRel),
        _ => false,
    }
}

/// Style of the pinned window, which lets the clicks go through or not. It stays
/// layered: leaving that and coming back makes Windows drop what was drawn.
fn pinned_style(style: isize, through: bool) -> isize {
    let kept = (WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW).0 as isize;
    let clicks = WS_EX_TRANSPARENT.0 as isize;
    if through {
        style | kept | clicks
    } else {
        (style | kept) & !clicks
    }
}

/// Lets the clicks reach what is under the pinned window, or not. Only the style
/// changes: the window is neither shown, moved nor framed again.
pub fn let_clicks_through(window: isize, through: bool) {
    let window = HWND(window as *mut _);
    unsafe {
        let style = GetWindowLongPtrW(window, GWL_EXSTYLE);
        let wanted = pinned_style(style, through);
        // 0: the window is gone.
        if style == 0 || style == wanted {
            return;
        }
        SetWindowLongPtrW(window, GWL_EXSTYLE, wanted);
        if style & WS_EX_LAYERED.0 as isize == 0 {
            let _ = SetLayeredWindowAttributes(window, COLORREF(0), 255, LWA_ALPHA);
        }
    }
}

/// To call on the thread of the window. `listener` is only taken the first time.
pub fn pin_to_desktop(window: isize, listener: Listener) -> bool {
    let _ = LISTENER.set(listener);
    let window = HWND(window as *mut _);
    unsafe {
        // Owned by the desktop: "Show desktop" leaves it on screen.
        if let Ok(desktop) = FindWindowW(w!("Progman"), None) {
            SetWindowLongPtrW(window, GWLP_HWNDPARENT, desktop.0 as isize);
        }
        let style = GetWindowLongPtrW(window, GWL_EXSTYLE);
        let wanted = (WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW).0 as isize;
        SetWindowLongPtrW(window, GWL_EXSTYLE, style | wanted);
        let kept = SetWindowSubclass(window, Some(procedure), SUBCLASS, 0).as_bool();
        if kept
            && let Ok(watch) = RegisterPowerSettingNotification(
                HANDLE(window.0),
                &DISPLAY_STATE,
                DEVICE_NOTIFY_WINDOW_HANDLE,
            )
        {
            WATCH.store(watch.0, Ordering::Release);
        }
        let _ = SetWindowPos(
            window,
            Some(HWND_BOTTOM),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
        kept
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_screen_wakes_up_only_after_it_was_off() {
        assert!(!lit_again(1), "told at the start");
        assert!(!lit_again(2));
        assert!(!lit_again(1), "only dimmed");
        assert!(!lit_again(0));
        assert!(lit_again(1));
        assert!(!lit_again(1));
    }

    #[test]
    fn the_window_stays_layered_whatever_the_pointer_does() {
        let layered = WS_EX_LAYERED.0 as isize;
        let clicks = WS_EX_TRANSPARENT.0 as isize;
        let other = 0x100;
        let through = pinned_style(other, true);
        let over = pinned_style(through, false);
        assert_eq!(through & (layered | clicks), layered | clicks);
        assert_eq!(over & (layered | clicks), layered);
        assert_eq!(over & other, other);
        assert_eq!(pinned_style(over, true), through);
    }
}
