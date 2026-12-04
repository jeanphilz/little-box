//! Informations sur la fenêtre active : exécutable, élévation, plein écran.

use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, RECT};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
};
use windows::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentProcessId, OpenProcess, OpenProcessToken, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::Shell::{
    QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN, SHQueryUserNotificationState,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GW_OWNER, GWL_EXSTYLE, GWL_STYLE, GetClassNameW, GetForegroundWindow, GetWindow,
    GetWindowLongW, GetWindowRect, GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible,
    WS_CAPTION, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
};
use windows::core::{BOOL, PWSTR};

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

fn exe_name(process: &Handle) -> Option<String> {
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
    let path = String::from_utf16_lossy(&buffer[..len as usize]);
    path.rsplit('\\').next().map(str::to_lowercase)
}

/// `None` si le jeton est illisible, ce qui arrive face à un processus élevé.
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

/// Vrai si la fonction doit être suspendue pour la fenêtre active : application
/// exclue, ou élevée alors que nous ne le sommes pas (Windows bloque l'injection).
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

/// Vrai si la fenêtre active appartient à notre processus.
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

/// Jeu, vidéo ou présentation en plein écran.
pub fn is_fullscreen() -> bool {
    unsafe {
        if SHQueryUserNotificationState().is_ok_and(|state| {
            state == QUNS_RUNNING_D3D_FULL_SCREEN || state == QUNS_PRESENTATION_MODE
        }) {
            return true;
        }

        // Jeux « sans bordure » : une fenêtre sans barre de titre qui couvre
        // tout l'écran.
        let window = GetForegroundWindow();
        if window.is_invalid() {
            return false;
        }
        let mut class = [0u16; 64];
        let len = GetClassNameW(window, &mut class).max(0) as usize;
        let class = String::from_utf16_lossy(&class[..len]);
        if matches!(class.as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd") {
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

/// Un programme qui a une fenêtre à l'écran ou dans la barre des tâches.
#[derive(Debug, Clone)]
pub struct RunningApp {
    /// Nom de l'exécutable, en minuscules.
    pub exe: String,
    /// Titre d'une de ses fenêtres.
    pub title: String,
}

/// Vrai pour une fenêtre que l'utilisateur voit comme une application.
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
        // Les fenêtres « masquées » des applications en veille restent visibles
        // au sens ancien.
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
    // `EnumWindows` est synchrone : la liste vit pendant tout l'appel.
    let found = unsafe { &mut *(found.0 as *mut Vec<HWND>) };
    if is_app_window(window) {
        found.push(window);
    }
    BOOL::from(true)
}

/// Fenêtres d'applications, de la plus haute à la plus basse.
pub(crate) fn app_windows() -> Vec<HWND> {
    let mut windows: Vec<HWND> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(collect_window), LPARAM((&raw mut windows) as isize));
    }
    windows
}

/// Programmes ouverts, sans doublon, triés par nom. little-box est omis.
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
