//! Information about the active window: executable, elevation, full screen.

use std::time::Duration;

use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, POINT, RECT};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint, MonitorFromWindow,
};
use windows::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentProcessId, OpenProcess, OpenProcessToken, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows::Win32::UI::Shell::{
    QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN, SHQueryUserNotificationState,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, FindWindowExW, GA_ROOTOWNER, GW_OWNER, GWL_EXSTYLE, GWL_STYLE, GetAncestor,
    GetClassNameW, GetForegroundWindow, GetWindow, GetWindowLongW, GetWindowRect, GetWindowTextW,
    GetWindowThreadProcessId, IsIconic, IsWindowVisible, IsZoomed, WS_CAPTION, WS_EX_APPWINDOW,
    WS_EX_TOOLWINDOW,
};
use windows::core::{BOOL, PCWSTR, PWSTR, w};

struct Handle(HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

fn open_process_of(window: HWND) -> Option<Handle> {
    let mut pid = 0;
    unsafe {
        GetWindowThreadProcessId(window, Some(&mut pid));
        if pid == 0 {
            return None;
        }
        OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid)
            .ok()
            .map(Handle)
    }
}

/// Path of the program in front. An application of the Store is inside a window
/// that Windows lends it.
pub fn active_program() -> Option<String> {
    let window = unsafe { GetForegroundWindow() };
    if window.is_invalid() {
        return None;
    }
    let path = exe_path(&open_process_of(window)?)?;
    if !path.to_lowercase().ends_with(r"\applicationframehost.exe") {
        return Some(path);
    }
    let inside = unsafe {
        FindWindowExW(
            Some(window),
            None,
            w!("Windows.UI.Core.CoreWindow"),
            PCWSTR::null(),
        )
    };
    exe_path(&open_process_of(inside.ok()?)?)
}

/// Since the last key or move of the mouse.
pub fn idle() -> Duration {
    let mut last = LASTINPUTINFO {
        cbSize: size_of::<LASTINPUTINFO>() as u32,
        ..Default::default()
    };
    if !unsafe { GetLastInputInfo(&mut last) }.as_bool() {
        return Duration::ZERO;
    }
    let now = unsafe { GetTickCount() };
    Duration::from_millis(u64::from(now.wrapping_sub(last.dwTime)))
}

/// Name of the file of a process, without its extension.
pub(crate) fn program_of(pid: u32) -> Option<String> {
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    let path = exe_path(&Handle(process))?;
    let stem = std::path::Path::new(&path).file_stem()?;
    Some(stem.to_string_lossy().into_owned())
}

fn exe_path(process: &Handle) -> Option<String> {
    let mut buffer = [0u16; 1024];
    let mut len = buffer.len() as u32;
    unsafe {
        QueryFullProcessImageNameW(
            process.0,
            PROCESS_NAME_WIN32,
            PWSTR(buffer.as_mut_ptr()),
            &mut len,
        )
        .ok()?;
    }
    Some(String::from_utf16_lossy(&buffer[..len as usize]))
}

fn exe_name(process: &Handle) -> Option<String> {
    let path = exe_path(process)?;
    path.rsplit('\\').next().map(str::to_lowercase)
}

/// Lowercase executable name of the program that owns `window`.
pub(crate) fn window_exe_name(window: HWND) -> Option<String> {
    exe_name(&open_process_of(window)?)
}

/// `None` if the token cannot be read, which happens with an elevated process.
fn is_elevated(process: HANDLE) -> Option<bool> {
    let mut token = HANDLE::default();
    unsafe {
        OpenProcessToken(process, TOKEN_QUERY, &mut token).ok()?;
        let token = Handle(token);
        let mut elevation = TOKEN_ELEVATION::default();
        let mut size = 0;
        GetTokenInformation(
            token.0,
            TokenElevation,
            Some((&raw mut elevation).cast()),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut size,
        )
        .ok()?;
        Some(elevation.TokenIsElevated != 0)
    }
}

/// True if the feature must be suspended for the active window: excluded
/// application, or elevated while we are not (Windows blocks injection).
pub fn is_blocked(excluded: &[String]) -> bool {
    let window = unsafe { GetForegroundWindow() };
    if window.is_invalid() {
        return false;
    }
    let Some(process) = open_process_of(window) else {
        return false;
    };
    if exe_name(&process).is_some_and(|name| excluded.contains(&name)) {
        return true;
    }
    let ourselves = unsafe { is_elevated(GetCurrentProcess()) }.unwrap_or(false);
    !ourselves && is_elevated(process.0).unwrap_or(true)
}

/// Windows draws the Start menu and its search above every other window: ours
/// would stay hidden behind them. Names of Windows 11, then of Windows 10.
const ABOVE_ALL: [&str; 4] = [
    "searchhost.exe",
    "startmenuexperiencehost.exe",
    "searchapp.exe",
    "searchui.exe",
];

/// True if nothing can be shown over the active window.
pub fn is_above_all() -> bool {
    window_exe_name(unsafe { GetForegroundWindow() })
        .is_some_and(|name| ABOVE_ALL.contains(&name.as_str()))
}

/// True if the active window belongs to our process.
pub fn is_ours() -> bool {
    let mut pid = 0;
    unsafe {
        let window = GetForegroundWindow();
        if window.is_invalid() {
            return false;
        }
        GetWindowThreadProcessId(window, Some(&mut pid));
        pid == GetCurrentProcessId()
    }
}

/// The desktop itself, or a taskbar.
fn is_shell(window: HWND) -> bool {
    let mut class = [0u16; 64];
    let len = unsafe { GetClassNameW(window, &mut class) }.max(0) as usize;
    matches!(
        String::from_utf16_lossy(&class[..len]).as_str(),
        "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
    )
}

/// An application is in front, whatever its size: neither the desktop, the
/// taskbar, the Start menu nor a popup of little-box.
pub fn is_app_in_front() -> bool {
    let window = unsafe { GetForegroundWindow() };
    if window.is_invalid() || unsafe { IsIconic(window) }.as_bool() || is_shell(window) {
        return false;
    }
    // A dialog stands for the window that opened it.
    let owner = unsafe { GetAncestor(window, GA_ROOTOWNER) };
    (is_app_window(window) || (!owner.is_invalid() && is_app_window(owner)))
        && !OWN_POPUPS.contains(&title_of(window).as_str())
        && !is_above_all()
}

/// Full-screen game, video or presentation.
pub fn is_fullscreen() -> bool {
    unsafe {
        if SHQueryUserNotificationState().is_ok_and(|state| {
            state == QUNS_RUNNING_D3D_FULL_SCREEN || state == QUNS_PRESENTATION_MODE
        }) {
            return true;
        }

        // "Borderless" games: a window without a title bar that covers the whole
        // screen.
        let window = GetForegroundWindow();
        if window.is_invalid() {
            return false;
        }
        if is_shell(window) {
            return false;
        }
        if GetWindowLongW(window, GWL_STYLE) as u32 & WS_CAPTION.0 == WS_CAPTION.0 {
            return false;
        }
        let mut rect = RECT::default();
        if GetWindowRect(window, &mut rect).is_err() {
            return false;
        }
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let monitor = MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST);
        if !GetMonitorInfoW(monitor, &mut info).as_bool() {
            return false;
        }
        let screen = info.rcMonitor;
        rect.left <= screen.left
            && rect.top <= screen.top
            && rect.right >= screen.right
            && rect.bottom >= screen.bottom
    }
}

/// The window in front is maximized on the screen where this point is.
pub fn is_maximized_at(x: i32, y: i32) -> bool {
    unsafe {
        let window = GetForegroundWindow();
        !window.is_invalid()
            && IsZoomed(window).as_bool()
            && MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST)
                == MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST)
    }
}

/// A program that has a window on screen or in the taskbar.
#[derive(Debug, Clone)]
pub struct RunningApp {
    /// Executable name, in lowercase.
    pub exe: String,
    /// Title of one of its windows.
    pub title: String,
}

/// True for a window that the user sees as an application.
fn is_app_window(window: HWND) -> bool {
    unsafe {
        if !IsWindowVisible(window).as_bool() {
            return false;
        }
        let style = GetWindowLongW(window, GWL_EXSTYLE) as u32;
        let owned = GetWindow(window, GW_OWNER).is_ok_and(|owner| !owner.is_invalid());
        if style & WS_EX_TOOLWINDOW.0 != 0 || (owned && style & WS_EX_APPWINDOW.0 == 0) {
            return false;
        }
        // "Cloaked" windows of suspended applications still count as visible in the
        // old sense.
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(
            window,
            DWMWA_CLOAKED,
            (&raw mut cloaked).cast(),
            size_of::<u32>() as u32,
        );
        cloaked == 0
    }
}

unsafe extern "system" fn collect_window(window: HWND, found: LPARAM) -> BOOL {
    // `EnumWindows` is synchronous: the list lives for the whole call.
    let found = unsafe { &mut *(found.0 as *mut Vec<HWND>) };
    if is_app_window(window) {
        found.push(window);
    }
    BOOL::from(true)
}

/// Application windows, from topmost to bottommost.
pub(crate) fn app_windows() -> Vec<HWND> {
    let mut windows: Vec<HWND> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(collect_window), LPARAM((&raw mut windows) as isize));
    }
    windows
}

/// Windows of little-box that are not applications to the user.
const OWN_POPUPS: [&str; 3] = [
    "little-box launcher",
    "little-box clipboard",
    "little-box widgets",
];

fn title_of(window: HWND) -> String {
    let mut title = [0u16; 256];
    let len = unsafe { GetWindowTextW(window, &mut title) }.max(0) as usize;
    String::from_utf16_lossy(&title[..len])
}

/// A window that the launcher can bring back.
#[derive(Debug, Clone)]
pub struct OpenWindow {
    pub id: isize,
    pub title: String,
    /// Path of its program, empty if it is protected.
    pub path: String,
}

/// Open windows, from the most recently used one. Those of little-box are left
/// out, except its settings.
pub fn open_windows() -> Vec<OpenWindow> {
    app_windows()
        .into_iter()
        .filter_map(|window| {
            let title = title_of(window);
            if title.is_empty() || OWN_POPUPS.contains(&title.as_str()) {
                return None;
            }
            Some(OpenWindow {
                id: window.0 as isize,
                title,
                path: open_process_of(window)
                    .and_then(|process| exe_path(&process))
                    .unwrap_or_default(),
            })
        })
        .collect()
}

/// Open programs, without duplicates, sorted by name. little-box is omitted.
pub fn running_apps() -> Vec<RunningApp> {
    let windows = app_windows();
    let ourselves = unsafe { GetCurrentProcessId() };
    let mut apps: Vec<RunningApp> = Vec::new();
    for window in windows {
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
        let mut title = [0u16; 256];
        let len = unsafe { GetWindowTextW(window, &mut title) }.max(0) as usize;
        if pid == ourselves || len == 0 {
            continue;
        }
        let Some(exe) = open_process_of(window).and_then(|process| exe_name(&process)) else {
            continue;
        };
        if apps.iter().all(|known| known.exe != exe) {
            apps.push(RunningApp {
                exe,
                title: String::from_utf16_lossy(&title[..len]),
            });
        }
    }
    apps.sort_by(|a, b| a.exe.cmp(&b.exe));
    apps
}
