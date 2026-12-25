//! Launcher actions on the session: open windows, lock, sleep, restart…

use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;

use lb_core::snippets::Now;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Power::SetSuspendState;
use windows::Win32::System::Shutdown::LockWorkStation;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::UI::Shell::SHEmptyRecycleBinW;
use windows::Win32::UI::WindowsAndMessaging::{
    IsIconic, IsWindow, SW_RESTORE, SetForegroundWindow, ShowWindow,
};
use windows::core::PCWSTR;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Brings an open window to the front. Only works while one of our windows is
/// in front: Windows refuses it to the others.
pub fn focus_window(id: isize) -> bool {
    let window = HWND(id as *mut _);
    unsafe {
        if !IsWindow(Some(window)).as_bool() {
            return false;
        }
        if IsIconic(window).as_bool() {
            let _ = ShowWindow(window, SW_RESTORE);
        }
        SetForegroundWindow(window).as_bool()
    }
}

fn shutdown(arguments: &[&str]) -> bool {
    let folder = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    Command::new(PathBuf::from(folder).join(r"System32\shutdown.exe"))
        .args(arguments)
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .is_ok()
}

/// `lock`, `sleep`, `restart`, `shutdown`, `signout` or `trash`.
pub fn session_command(id: &str) -> bool {
    match id {
        "lock" => unsafe { LockWorkStation() }.is_ok(),
        "sleep" => unsafe { SetSuspendState(false, false, false) },
        "restart" => shutdown(&["/r", "/t", "0"]),
        "shutdown" => shutdown(&["/s", "/t", "0"]),
        "signout" => shutdown(&["/l"]),
        // Windows asks for confirmation itself.
        "trash" => {
            std::thread::spawn(|| {
                crate::files::on_shell_thread(|| {
                    let _ = unsafe { SHEmptyRecycleBinW(None, PCWSTR::null(), 0) };
                })
            });
            true
        }
        _ => false,
    }
}

pub fn local_time() -> Now {
    let time = unsafe { GetLocalTime() };
    Now {
        year: i32::from(time.wYear),
        month: u32::from(time.wMonth),
        day: u32::from(time.wDay),
        hour: u32::from(time.wHour),
        minute: u32::from(time.wMinute),
        second: u32::from(time.wSecond),
    }
}
