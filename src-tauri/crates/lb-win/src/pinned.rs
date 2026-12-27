//! Keeps a window on the desktop: above its icons, below every other window, and
//! still there when Windows shows the desktop.

use std::sync::OnceLock;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, GWL_EXSTYLE, GWLP_HWNDPARENT, GetWindowLongPtrW, HWND_BOTTOM, MA_NOACTIVATE,
    SPI_SETWORKAREA, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SetWindowLongPtrW,
    SetWindowPos, WINDOWPOS, WM_DISPLAYCHANGE, WM_MOUSEACTIVATE, WM_NCDESTROY, WM_SETTINGCHANGE,
    WM_WINDOWPOSCHANGING, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
};
use windows::core::w;

const SUBCLASS: usize = 0x6C62;

/// Called when the screen or the taskbar changes: the place has to be found again.
static MOVED: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();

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
        WM_DISPLAYCHANGE => notify(),
        WM_SETTINGCHANGE if wparam.0 == SPI_SETWORKAREA.0 as usize => notify(),
        WM_NCDESTROY => unsafe {
            let _ = RemoveWindowSubclass(window, Some(procedure), SUBCLASS);
        },
        _ => {}
    }
    unsafe { DefSubclassProc(window, message, wparam, lparam) }
}

fn notify() {
    if let Some(moved) = MOVED.get() {
        moved();
    }
}

/// To call on the thread of the window. `moved` is only taken the first time.
pub fn pin_to_desktop(window: isize, moved: Box<dyn Fn() + Send + Sync>) -> bool {
    let _ = MOVED.set(moved);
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
