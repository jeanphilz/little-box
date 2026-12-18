//! Position of the text cursor (caret), in screen pixels. Several methods,
//! because each family of applications only supports some of them.

use std::ffi::c_void;
use std::thread::sleep;
use std::time::Duration;

use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, SAFEARRAY};
use windows::Win32::System::Ole::{
    SafeArrayAccessData, SafeArrayDestroy, SafeArrayGetLBound, SafeArrayGetUBound,
    SafeArrayUnaccessData,
};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::{
    AccessibleObjectFromWindow, CUIAutomation8, IAccessible, IUIAutomation2,
    IUIAutomationTextPattern, IUIAutomationTextPattern2, IUIAutomationTextRange,
    TextUnit_Character, UIA_TextPattern2Id, UIA_TextPatternId,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GUITHREADINFO, GetClassNameW, GetForegroundWindow, GetGUIThreadInfo, GetWindowThreadProcessId,
    OBJID_CARET,
};
use windows::core::{BOOL, Interface};

/// Maximum time given to an application to answer.
const UIA_TIMEOUT_MS: u32 = 100;

/// Chromium and Electron build their accessibility tree when they are first
/// asked about it, so the first answer is empty. Asking again a moment later
/// finds the cursor.
const CHROMIUM_RETRIES: u32 = 2;
const CHROMIUM_RETRY_DELAY: Duration = Duration::from_millis(120);

/// Finds the text cursor. Must be called from a thread where COM is
/// initialized.
#[derive(Default)]
pub struct CaretFinder {
    automation: Option<IUIAutomation2>,
}

impl CaretFinder {
    pub fn find(&mut self) -> Option<RECT> {
        if let Some(rect) = self.find_once() {
            return Some(rect);
        }
        if !is_chromium(unsafe { GetForegroundWindow() }) {
            return None;
        }
        for _ in 0..CHROMIUM_RETRIES {
            sleep(CHROMIUM_RETRY_DELAY);
            if let Some(rect) = self.find_once() {
                return Some(rect);
            }
        }
        None
    }

    fn find_once(&mut self) -> Option<RECT> {
        let window = unsafe { GetForegroundWindow() };
        if window.is_invalid() {
            return None;
        }
        let mut info = GUITHREADINFO {
            cbSize: size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        let thread = unsafe { GetWindowThreadProcessId(window, None) };
        let focus = match unsafe { GetGUIThreadInfo(thread, &mut info) } {
            Ok(()) => {
                if let Some(rect) = system_caret(&info) {
                    return Some(rect);
                }
                if info.hwndFocus.is_invalid() {
                    window
                } else {
                    info.hwndFocus
                }
            }
            Err(_) => window,
        };
        accessible_caret(focus).or_else(|| self.automation_caret())
    }

    /// UI Automation: modern applications.
    fn automation_caret(&mut self) -> Option<RECT> {
        if self.automation.is_none() {
            let automation: IUIAutomation2 =
                unsafe { CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER) }.ok()?;
            unsafe {
                let _ = automation.SetConnectionTimeout(UIA_TIMEOUT_MS);
                let _ = automation.SetTransactionTimeout(UIA_TIMEOUT_MS);
            }
            self.automation = Some(automation);
        }
        let automation = self.automation.as_ref()?;
        unsafe {
            let element = automation.GetFocusedElement().ok()?;
            if let Ok(pattern) =
                element.GetCurrentPatternAs::<IUIAutomationTextPattern2>(UIA_TextPattern2Id)
            {
                let mut active = BOOL::default();
                if let Ok(range) = pattern.GetCaretRange(&mut active)
                    && let Some(rect) = range_rect(&range)
                {
                    return Some(rect);
                }
            }
            let pattern = element
                .GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId)
                .ok()?;
            let selection = pattern.GetSelection().ok()?;
            range_rect(&selection.GetElement(0).ok()?)
        }
    }
}

/// Window of a Chromium-based application (Chrome, Edge, Electron apps).
fn is_chromium(window: HWND) -> bool {
    let mut name = [0u16; 64];
    let length = unsafe { GetClassNameW(window, &mut name) };
    length > 0 && String::from_utf16_lossy(&name[..length as usize]).starts_with("Chrome_WidgetWin")
}

/// System caret: classic Win32 applications.
fn system_caret(info: &GUITHREADINFO) -> Option<RECT> {
    let caret = info.rcCaret;
    if info.hwndCaret.is_invalid() || caret.bottom <= caret.top {
        return None;
    }
    let mut top_left = POINT {
        x: caret.left,
        y: caret.top,
    };
    let mut bottom_right = POINT {
        x: caret.right,
        y: caret.bottom,
    };
    unsafe {
        if !ClientToScreen(info.hwndCaret, &mut top_left).as_bool()
            || !ClientToScreen(info.hwndCaret, &mut bottom_right).as_bool()
        {
            return None;
        }
    }
    Some(RECT {
        left: top_left.x,
        top: top_left.y,
        right: bottom_right.x,
        bottom: bottom_right.y,
    })
}

/// MSAA: many Chromium and Electron applications.
fn accessible_caret(window: HWND) -> Option<RECT> {
    let mut object: *mut c_void = std::ptr::null_mut();
    unsafe {
        AccessibleObjectFromWindow(window, OBJID_CARET.0 as u32, &IAccessible::IID, &mut object)
            .ok()?;
        if object.is_null() {
            return None;
        }
        let accessible = IAccessible::from_raw(object);
        let (mut x, mut y, mut width, mut height) = (0, 0, 0, 0);
        accessible
            .accLocation(&mut x, &mut y, &mut width, &mut height, &VARIANT::default())
            .ok()?;
        if height <= 0 || (x == 0 && y == 0) {
            return None;
        }
        Some(RECT {
            left: x,
            top: y,
            right: x + width,
            bottom: y + height,
        })
    }
}

fn range_rect(range: &IUIAutomationTextRange) -> Option<RECT> {
    if let Some(rect) = first_rect(range) {
        return Some(rect);
    }
    // An empty range sometimes has no rectangle: expand it to one character.
    unsafe {
        let wider = range.Clone().ok()?;
        wider.ExpandToEnclosingUnit(TextUnit_Character).ok()?;
        first_rect(&wider)
    }
}

fn first_rect(range: &IUIAutomationTextRange) -> Option<RECT> {
    unsafe {
        let array: *mut SAFEARRAY = range.GetBoundingRectangles().ok()?;
        if array.is_null() {
            return None;
        }
        let rect = read_first_rect(array);
        let _ = SafeArrayDestroy(array);
        rect
    }
}

/// The array holds groups of (left, top, width, height) as `f64`.
unsafe fn read_first_rect(array: *mut SAFEARRAY) -> Option<RECT> {
    unsafe {
        let low = SafeArrayGetLBound(array, 1).ok()?;
        let high = SafeArrayGetUBound(array, 1).ok()?;
        if high - low + 1 < 4 {
            return None;
        }
        let mut data: *mut c_void = std::ptr::null_mut();
        SafeArrayAccessData(array, &mut data).ok()?;
        let values = std::slice::from_raw_parts(data.cast::<f64>(), 4);
        let [left, top, width, height] = [values[0], values[1], values[2], values[3]];
        let _ = SafeArrayUnaccessData(array);
        (height > 0.0).then_some(RECT {
            left: left as i32,
            top: top as i32,
            right: (left + width) as i32,
            bottom: (top + height) as i32,
        })
    }
}
