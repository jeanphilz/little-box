//! Foreground window inspection on Linux: excluded-app matching, own-process
//! detection, and fullscreen detection across X11 and Wayland (Hyprland/Sway).

use std::cell::RefCell;
use std::fs;
use std::path::Path;
use std::time::Duration;

use x11rb::protocol::xproto::{AtomEnum, ConnectionExt as _};

use crate::hyprland;
use crate::session::is_wayland;
use crate::x11::Display;

fn active_pid_x11() -> Option<u32> {
    let display = Display::open()?;
    let active = display.active_window();
    if active == 0 {
        return None;
    }
    let pid = display.window_pid(active);
    (pid > 0).then_some(pid)
}

fn active_pid_wayland() -> Option<u32> {
    if hyprland::is_active()
        && let Some(text) = hyprland::run_json(&["-j", "activewindow"])
    {
        return extract_json_u32(&text, "\"pid\"");
    }
    None
}

fn extract_json_u32(text: &str, key: &str) -> Option<u32> {
    let pos = text.find(key)?;
    let rest = text.get(pos + key.len()..)?;
    let colon = rest.find(':')?;
    let digits: String = rest[colon + 1..]
        .chars()
        .skip_while(|c| c.is_ascii_whitespace())
        .take_while(|c| c.is_ascii_digit())
        .collect();
    digits.parse::<u32>().ok().filter(|&v| v > 0)
}

fn active_pid() -> Option<u32> {
    if is_wayland() {
        active_pid_wayland().or_else(active_pid_x11)
    } else {
        active_pid_x11()
    }
}

/// Path of the program in front.
pub fn active_program() -> Option<String> {
    let link = fs::read_link(format!("/proc/{}/exe", active_pid()?)).ok()?;
    let raw = link.to_string_lossy();
    Some(raw.strip_suffix(" (deleted)").unwrap_or(&raw).into())
}

/// Since the last key or move of the mouse. Desktops do not agree on how to ask:
/// someone is always there.
pub fn idle() -> Duration {
    Duration::ZERO
}

fn exe_name_of(pid: u32) -> Option<String> {
    let link = fs::read_link(format!("/proc/{pid}/exe")).ok()?;
    let raw = link.to_string_lossy();
    let trimmed = raw.strip_suffix(" (deleted)").unwrap_or(&raw);
    Path::new(trimmed)
        .file_name()
        .map(|name| name.to_string_lossy().to_lowercase())
}

fn matches_excluded(exe_name: &str, excluded: &[String]) -> bool {
    let exe_lower = exe_name.to_lowercase();
    excluded.iter().any(|entry| {
        let entry_lower = entry.to_lowercase();
        let stripped = entry_lower.strip_suffix(".exe").unwrap_or(&entry_lower);
        exe_lower == entry_lower || exe_lower == stripped
    })
}

/// True if the foreground application is in `excluded_apps`.
pub fn is_blocked(excluded_apps: &[String]) -> bool {
    if excluded_apps.is_empty() {
        return false;
    }
    let Some(pid) = active_pid() else {
        return false;
    };
    let Some(name) = exe_name_of(pid) else {
        return false;
    };
    matches_excluded(&name, excluded_apps)
}

/// True if one of our own windows currently has focus.
pub fn is_ours() -> bool {
    active_pid().is_some_and(|pid| pid == std::process::id())
}

/// True if the foreground window is in fullscreen mode.
pub fn is_fullscreen() -> bool {
    if is_wayland() && hyprland::is_active() {
        if let Some(text) = hyprland::run_json(&["-j", "activewindow"])
            && let Some(fs) = extract_json_u32(&text, "\"fullscreen\"")
        {
            return fs > 0;
        }
        return false;
    }
    ask_display(|display| active_has(display, &["_NET_WM_STATE_FULLSCREEN"]))
}

/// The window in front is maximized on the screen where this point is. Hyprland
/// already answers for its own in `is_fullscreen`.
pub fn is_maximized_at(x: i32, y: i32) -> bool {
    if is_wayland() && hyprland::is_active() {
        return false;
    }
    ask_display(|display| {
        let maximized = active_has(
            display,
            &[
                "_NET_WM_STATE_MAXIMIZED_VERT",
                "_NET_WM_STATE_MAXIMIZED_HORZ",
            ],
        )?;
        Some(maximized && active_contains(display, x, y))
    })
}

fn ask_display(question: impl FnOnce(&Display) -> Option<bool>) -> bool {
    // Asked every other second by the widgets: the connection is kept.
    thread_local! {
        static DISPLAY: RefCell<Option<Display>> = const { RefCell::new(None) };
    }
    DISPLAY.with_borrow_mut(|kept| {
        if kept.is_none() {
            *kept = Display::open();
        }
        let Some(display) = kept.as_ref() else {
            return false;
        };
        let answer = question(display);
        if answer.is_none() {
            // The server is gone: another connection next time.
            *kept = None;
        }
        answer.unwrap_or(false)
    })
}

/// This point of the desktop is under the active window.
fn active_contains(display: &Display, x: i32, y: i32) -> bool {
    let active = display.active_window();
    let place = || {
        let size = display.connection.get_geometry(active).ok()?.reply().ok()?;
        let corner = display
            .connection
            .translate_coordinates(active, size.root, 0, 0)
            .ok()?
            .reply()
            .ok()?;
        let (left, top) = (i32::from(corner.dst_x), i32::from(corner.dst_y));
        let (width, height) = (i32::from(size.width), i32::from(size.height));
        Some((left..left + width).contains(&x) && (top..top + height).contains(&y))
    };
    place().unwrap_or(false)
}

/// Whether the active window has all these states. `None` if the server does not
/// answer.
fn active_has(display: &Display, names: &[&str]) -> Option<bool> {
    let state = display.atom("_NET_WM_STATE")?;
    let wanted = names
        .iter()
        .map(|name| display.atom(name))
        .collect::<Option<Vec<_>>>()?;
    let active = display.active_window();
    if active == 0 {
        return Some(false);
    }
    // The window may have closed in the meantime.
    let states = display
        .connection
        .get_property(false, active, state, AtomEnum::ATOM, 0, 32)
        .ok()?
        .reply();
    Some(states.is_ok_and(|reply| {
        let atoms: Vec<u32> = reply.value32().into_iter().flatten().collect();
        wanted.iter().all(|atom| atoms.contains(atom))
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn excluded_matching_handles_linux_and_exe_names() {
        let excluded = vec!["keepassxc.exe".into(), "1password".into()];
        assert!(matches_excluded("keepassxc", &excluded));
        assert!(matches_excluded("1password", &excluded));
        assert!(!matches_excluded("firefox", &excluded));
    }

    #[test]
    fn json_u32_extracts_pid_and_fullscreen() {
        let json = r#"{"address":"0x123","pid": 4242, "fullscreen": 1}"#;
        assert_eq!(extract_json_u32(json, "\"pid\""), Some(4242));
        assert_eq!(extract_json_u32(json, "\"fullscreen\""), Some(1));
        assert_eq!(extract_json_u32("{}", "\"pid\""), None);
    }
}
