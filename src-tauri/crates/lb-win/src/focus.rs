//! Panels of the shell in front when a shortcut opens one of our windows: quick
//! settings (network, Bluetooth, volume, battery), notification centre, Start
//! menu.
//!
//! Windows keeps the keyboard in them. A window that takes it anyway loses it
//! again a moment later, when the panel closes and gives the focus back to the
//! program used before. So the panel is closed first.

use std::time::{Duration, Instant};

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

use crate::{foreground, inject, layout};

/// Programs that draw the panels of the shell, on Windows 10 and 11.
const SHELL_PANELS: [&str; 5] = [
    "searchapp.exe",
    "searchhost.exe",
    "shellexperiencehost.exe",
    "shellhost.exe",
    "startmenuexperiencehost.exe",
];

/// Time without a change of window after which the focus is where it stays.
const SETTLED: Duration = Duration::from_millis(250);

fn is_shell_panel(window: HWND) -> bool {
    foreground::window_exe_name(window).is_some_and(|name| SHELL_PANELS.contains(&name.as_str()))
}

/// Closes the shell panel in front with Escape and waits for the focus to
/// settle. Returns the window then in front, or `None` if there was no panel.
/// Blocking, for up to two seconds.
pub fn dismiss_shell_panel() -> Option<isize> {
    let mut front = unsafe { GetForegroundWindow() };
    if !is_shell_panel(front) {
        return None;
    }
    // A modifier still held would turn Escape into another shortcut (Ctrl+Esc
    // opens the Start menu).
    let start = Instant::now();
    while [VK_CONTROL, VK_MENU, VK_SHIFT, VK_LWIN, VK_RWIN]
        .into_iter()
        .any(layout::is_down)
    {
        if start.elapsed() > Duration::from_secs(1) {
            return None;
        }
        std::thread::sleep(Duration::from_millis(10));
    }

    let start = Instant::now();
    let mut changed = start;
    let mut escaped: Option<Instant> = None;
    let mut escapes = 0;
    while start.elapsed() < Duration::from_secs(1) {
        let panel = is_shell_panel(front);
        // A second one for the Start menu with a search typed in it.
        if panel
            && escapes < 2
            && escaped.is_none_or(|at| at.elapsed() > Duration::from_millis(300))
        {
            inject::escape();
            escaped = Some(Instant::now());
            escapes += 1;
        }
        std::thread::sleep(Duration::from_millis(20));
        let now = unsafe { GetForegroundWindow() };
        if now != front {
            front = now;
            changed = Instant::now();
        } else if !panel && !front.is_invalid() && changed.elapsed() >= SETTLED {
            break;
        }
    }
    Some(front.0 as isize)
}
