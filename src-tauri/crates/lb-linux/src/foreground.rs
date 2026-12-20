//! Foreground window inspection on Linux: excluded-app matching, own-process
//! detection, and fullscreen detection across X11 and Wayland (Hyprland/Sway).

use std::env;
use std::fs;
use std::path::Path;
use std::process::Command;

use x11rb::protocol::xproto::{AtomEnum, ConnectionExt as _};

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
    if env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some_and(|v| !v.is_empty()) {
        let output = Command::new("hyprctl")
            .args(["-j", "activewindow"])
            .output()
            .ok()?;
        if output.status.success() {
            let text = String::from_utf8_lossy(&output.stdout);
            return extract_json_u32(&text, "\"pid\"");
        }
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
    if is_wayland() && env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some_and(|v| !v.is_empty()) {
        if let Ok(output) = Command::new("hyprctl")
            .args(["-j", "activewindow"])
            .output()
            && output.status.success()
        {
            let text = String::from_utf8_lossy(&output.stdout);
            if let Some(fs) = extract_json_u32(&text, "\"fullscreen\"") {
                return fs > 0;
            }
        }
        return false;
    }
    let Some(display) = Display::open() else {
        return false;
    };
    let active = display.active_window();
    if active == 0 {
        return false;
    }
    let Some(state_atom) = display.atom("_NET_WM_STATE") else {
        return false;
    };
    let Some(fs_atom) = display.atom("_NET_WM_STATE_FULLSCREEN") else {
        return false;
    };
    display
        .connection
        .get_property(false, active, state_atom, AtomEnum::ATOM, 0, 32)
        .ok()
        .and_then(|c| c.reply().ok())
        .and_then(|reply| reply.value32().map(|mut atoms| atoms.any(|a| a == fs_atom)))
        .unwrap_or(false)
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
