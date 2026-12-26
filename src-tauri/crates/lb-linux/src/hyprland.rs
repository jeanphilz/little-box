//! Hyprland compositor IPC helpers supporting both legacy hyprlang dispatch
//! syntax (`hyprctl --batch` / `hyprctl dispatch`, Hyprland <0.57 or hyprlang
//! configs) and the Lua config provider (`hyprctl eval`, Hyprland 0.57+ Lua).

use std::env;
use std::process::Command;
use std::sync::{Mutex, PoisonError};

use serde_json::Value;

/// Minimum Hyprland release whose Lua config provider expects `hl.dispatch(...)`
/// syntax when `hyprctl -j status` is unavailable.
const LUA_MIN_VERSION: (u32, u32, u32) = (0, 57, 0);

/// Cached `(HYPRLAND_INSTANCE_SIGNATURE, DispatchMode)` so we avoid re-probing
/// on every popup resize while still invalidating if the compositor restarts.
static MODE_CACHE: Mutex<Option<(String, DispatchMode)>> = Mutex::new(None);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DispatchMode {
    /// Legacy hyprlang CLI syntax (`hyprctl dispatch ...`, `hyprctl --batch ...`).
    Legacy,
    /// Hyprland Lua config provider (`hyprctl eval 'hl.dispatch(hl.dsp....)'`).
    Lua,
}

impl DispatchMode {
    const fn other(self) -> Self {
        match self {
            Self::Legacy => Self::Lua,
            Self::Lua => Self::Legacy,
        }
    }
}

pub(crate) fn is_active() -> bool {
    env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some_and(|v| !v.is_empty())
}

fn instance_signature() -> Option<String> {
    env::var("HYPRLAND_INSTANCE_SIGNATURE")
        .ok()
        .filter(|v| !v.is_empty())
}

/// Validates a Hyprland client address (`0x` followed by one or more ASCII hex
/// digits) so interpolated IPC/Lua strings cannot inject commands.
pub(crate) fn valid_address(address: &str) -> bool {
    address
        .strip_prefix("0x")
        .is_some_and(|hex| !hex.is_empty() && hex.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// Runs a read-only `hyprctl` query (e.g. `["-j", "clients"]`) and returns its
/// stdout when the process exits cleanly.
pub(crate) fn run_json(args: &[&str]) -> Option<String> {
    let output = Command::new("hyprctl").args(args).output().ok()?;
    if !output.status.success() {
        return None;
    }
    String::from_utf8(output.stdout).ok()
}

/// Parses `hyprctl -j status` to determine whether the running compositor uses
/// the Lua config provider (`"configProvider": "lua"`) or legacy hyprlang.
pub(crate) fn parse_status_mode(status_json: &str) -> Option<DispatchMode> {
    let value: Value = serde_json::from_str(status_json).ok()?;
    let provider = value.get("configProvider")?.as_str()?.trim();
    if provider.is_empty() {
        return None;
    }
    if provider.eq_ignore_ascii_case("lua") {
        Some(DispatchMode::Lua)
    } else {
        Some(DispatchMode::Legacy)
    }
}

fn parse_semver_token(token: &str) -> Option<(u32, u32, u32)> {
    let trimmed = token
        .trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '.')
        .strip_prefix('v')
        .or_else(|| {
            token
                .trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '.')
                .strip_prefix('V')
        })
        .unwrap_or_else(|| token.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '.'));

    let mut parts = trimmed.split('.');
    let major: u32 = parts.next()?.parse().ok()?;
    let minor_raw = parts.next()?;
    let minor_digits: String = minor_raw
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect();
    if minor_digits.is_empty() {
        return None;
    }
    let minor: u32 = minor_digits.parse().ok()?;
    let patch = match parts.next() {
        Some(raw) => {
            let digits: String = raw.chars().take_while(|c| c.is_ascii_digit()).collect();
            if digits.is_empty() {
                0
            } else {
                digits.parse().ok()?
            }
        }
        None => 0,
    };
    Some((major, minor, patch))
}

/// Parses a `(major, minor, patch)` version tuple from either `hyprctl -j version`
/// JSON or plain `hyprctl version` text.
pub(crate) fn parse_version(text: &str) -> Option<(u32, u32, u32)> {
    if let Ok(Value::Object(map)) = serde_json::from_str::<Value>(text) {
        for key in ["version", "tag"] {
            if let Some(raw) = map.get(key).and_then(Value::as_str)
                && let Some(ver) = parse_semver_token(raw)
            {
                return Some(ver);
            }
        }
    }

    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("Hyprland ")
            && let Some(token) = rest.split_whitespace().next()
            && let Some(ver) = parse_semver_token(token)
        {
            return Some(ver);
        }
        if let Some(rest) = trimmed.strip_prefix("Tag:")
            && let Some(token) = rest.split_whitespace().next()
            && let Some(ver) = parse_semver_token(token)
        {
            return Some(ver);
        }
    }

    text.split_whitespace().find_map(parse_semver_token)
}

pub(crate) const fn mode_from_version(version: (u32, u32, u32)) -> DispatchMode {
    if version.0 > LUA_MIN_VERSION.0
        || (version.0 == LUA_MIN_VERSION.0 && version.1 > LUA_MIN_VERSION.1)
        || (version.0 == LUA_MIN_VERSION.0
            && version.1 == LUA_MIN_VERSION.1
            && version.2 >= LUA_MIN_VERSION.2)
    {
        DispatchMode::Lua
    } else {
        DispatchMode::Legacy
    }
}

fn probe_mode() -> DispatchMode {
    if let Some(status) = run_json(&["-j", "status"])
        && let Some(mode) = parse_status_mode(&status)
    {
        return mode;
    }
    if let Some(version_json) = run_json(&["-j", "version"])
        && let Some(version) = parse_version(&version_json)
    {
        return mode_from_version(version);
    }
    if let Some(version_text) = run_json(&["version"])
        && let Some(version) = parse_version(&version_text)
    {
        return mode_from_version(version);
    }
    DispatchMode::Legacy
}

pub(crate) fn detect_mode() -> DispatchMode {
    let Some(signature) = instance_signature() else {
        return DispatchMode::Legacy;
    };
    let mut cache = MODE_CACHE.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((cached_sig, mode)) = cache.as_ref()
        && cached_sig == &signature
    {
        return *mode;
    }
    let mode = probe_mode();
    *cache = Some((signature, mode));
    mode
}

fn cache_mode(mode: DispatchMode) {
    if let Some(signature) = instance_signature() {
        let mut cache = MODE_CACHE.lock().unwrap_or_else(PoisonError::into_inner);
        *cache = Some((signature, mode));
    }
}

/// Builds the `hyprctl` argument vector to float, strip WM decorations (such as
/// `hyprbars`), size, position, and focus a popup window.
pub(crate) fn popup_configure_args(
    mode: DispatchMode,
    address: &str,
    x: i32,
    y: i32,
    width: u32,
    height: u32,
) -> Vec<String> {
    match mode {
        DispatchMode::Legacy => vec![
            "--batch".into(),
            format!(
                "dispatch setfloating address:{address} ; \
                 setprop address:{address} decorate 0 ; \
                 dispatch resizewindowpixel exact {width} {height},address:{address} ; \
                 dispatch movewindowpixel exact {x} {y},address:{address} ; \
                 dispatch focuswindow address:{address}"
            ),
        ],
        DispatchMode::Lua => vec![
            "eval".into(),
            format!(
                "hl.dispatch(hl.dsp.window.float({{ action = \"on\", window = \"address:{address}\" }})); \
                 hl.dispatch(hl.dsp.window.set_prop({{ window = \"address:{address}\", prop = \"decorate\", value = \"0\" }})); \
                 hl.dispatch(hl.dsp.window.resize({{ x = {width}, y = {height}, relative = false, window = \"address:{address}\" }})); \
                 hl.dispatch(hl.dsp.window.move({{ x = {x}, y = {y}, relative = false, window = \"address:{address}\" }})); \
                 hl.dispatch(hl.dsp.focus({{ window = \"address:{address}\" }}))"
            ),
        ],
    }
}

/// Builds the `hyprctl` argument vector to resize an existing floating popup.
/// When `anchor` is provided, re-pins the top-left corner in the same batch so
/// Hyprland's center-anchored resize does not shift the search bar vertically.
pub(crate) fn popup_resize_args(
    mode: DispatchMode,
    address: &str,
    width: u32,
    height: u32,
    anchor: Option<(i32, i32)>,
) -> Vec<String> {
    match (mode, anchor) {
        (DispatchMode::Legacy, Some((x, y))) => vec![
            "--batch".into(),
            format!(
                "dispatch resizewindowpixel exact {width} {height},address:{address} ; \
                 dispatch movewindowpixel exact {x} {y},address:{address}"
            ),
        ],
        (DispatchMode::Legacy, None) => vec![
            "dispatch".into(),
            "resizewindowpixel".into(),
            format!("exact {width} {height},address:{address}"),
        ],
        (DispatchMode::Lua, Some((x, y))) => vec![
            "eval".into(),
            format!(
                "hl.dispatch(hl.dsp.window.resize({{ x = {width}, y = {height}, relative = false, window = \"address:{address}\" }})); \
                 hl.dispatch(hl.dsp.window.move({{ x = {x}, y = {y}, relative = false, window = \"address:{address}\" }}))"
            ),
        ],
        (DispatchMode::Lua, None) => vec![
            "eval".into(),
            format!(
                "hl.dispatch(hl.dsp.window.resize({{ x = {width}, y = {height}, relative = false, window = \"address:{address}\" }}))"
            ),
        ],
    }
}

/// Builds the `hyprctl` argument vector to focus a window by address.
pub(crate) fn focus_window_args(mode: DispatchMode, address: &str) -> Vec<String> {
    match mode {
        DispatchMode::Legacy => vec![
            "dispatch".into(),
            "focuswindow".into(),
            format!("address:{address}"),
        ],
        DispatchMode::Lua => vec![
            "eval".into(),
            format!("hl.dispatch(hl.dsp.focus({{ window = \"address:{address}\" }}))"),
        ],
    }
}

/// Builds the `hyprctl` argument vector to close a window by address.
pub(crate) fn close_window_args(mode: DispatchMode, address: &str) -> Vec<String> {
    match mode {
        DispatchMode::Legacy => vec![
            "dispatch".into(),
            "closewindow".into(),
            format!("address:{address}"),
        ],
        DispatchMode::Lua => vec![
            "eval".into(),
            format!("hl.dispatch(hl.dsp.window.close({{ window = \"address:{address}\" }}))"),
        ],
    }
}

/// Extracts an error diagnostic from `hyprctl` output. Hyprland reports some
/// errors (such as `unknown request` or Lua errors) on stdout, occasionally
/// even with a zero exit status.
pub(crate) fn response_error(status_ok: bool, stdout: &str, stderr: &str) -> Option<String> {
    let stderr_trimmed = stderr.trim();
    let stdout_trimmed = stdout.trim();
    if !status_ok {
        let detail = if !stderr_trimmed.is_empty() {
            stderr_trimmed
        } else if !stdout_trimmed.is_empty() {
            stdout_trimmed
        } else {
            "non-zero exit status"
        };
        return Some(detail.to_string());
    }
    if !stderr_trimmed.is_empty() {
        return Some(stderr_trimmed.to_string());
    }
    for line in stdout_trimmed.lines() {
        let lower = line.trim().to_ascii_lowercase();
        if lower.starts_with("error:")
            || lower == "unknown request"
            || lower.starts_with("invalid dispatcher")
            || lower.contains("unknown dispatcher")
        {
            return Some(stdout_trimmed.to_string());
        }
    }
    None
}

/// Returns true when a `hyprctl` error message indicates that the dispatch
/// syntax mode (Legacy vs Lua) did not match the running compositor.
pub(crate) fn is_mode_mismatch_error(error: &str) -> bool {
    let lower = error.to_ascii_lowercase();
    lower.contains("hl.dispatch")
        || lower.contains("unknown request")
        || lower.contains("syntax error")
        || lower.contains("invalid dispatcher")
        || lower.contains("unknown dispatcher")
}

fn execute(args: &[String]) -> Result<(), String> {
    let output = Command::new("hyprctl")
        .args(args)
        .output()
        .map_err(|err| format!("failed to spawn hyprctl: {err}"))?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    if let Some(detail) = response_error(output.status.success(), &stdout, &stderr) {
        return Err(detail);
    }
    Ok(())
}

fn run_with_fallback(context: &str, build: impl Fn(DispatchMode) -> Vec<String>) -> bool {
    let mode = detect_mode();
    let primary_args = build(mode);
    match execute(&primary_args) {
        Ok(()) => true,
        Err(primary_err) => {
            if is_mode_mismatch_error(&primary_err) {
                let fallback = mode.other();
                let fallback_args = build(fallback);
                match execute(&fallback_args) {
                    Ok(()) => {
                        cache_mode(fallback);
                        return true;
                    }
                    Err(fallback_err) => {
                        eprintln!(
                            "Hyprland {context} failed ({mode:?}: {primary_err}; {fallback:?}: {fallback_err})"
                        );
                        return false;
                    }
                }
            }
            eprintln!("Hyprland {context} failed ({mode:?}): {primary_err}");
            false
        }
    }
}

pub(crate) fn configure_popup(address: &str, x: i32, y: i32, width: u32, height: u32) -> bool {
    if !valid_address(address) {
        eprintln!("Hyprland popup configure skipped: invalid address '{address}'");
        return false;
    }
    run_with_fallback("popup configure", |mode| {
        popup_configure_args(mode, address, x, y, width, height)
    })
}

pub(crate) fn resize_popup(
    address: &str,
    width: u32,
    height: u32,
    anchor: Option<(i32, i32)>,
) -> bool {
    if !valid_address(address) {
        eprintln!("Hyprland popup resize skipped: invalid address '{address}'");
        return false;
    }
    run_with_fallback("popup resize", |mode| {
        popup_resize_args(mode, address, width, height, anchor)
    })
}

pub(crate) fn focus_window(address: &str) -> bool {
    if !valid_address(address) {
        eprintln!("Hyprland focus window skipped: invalid address '{address}'");
        return false;
    }
    run_with_fallback("focus window", |mode| focus_window_args(mode, address))
}

pub(crate) fn close_window(address: &str) -> bool {
    if !valid_address(address) {
        eprintln!("Hyprland close window skipped: invalid address '{address}'");
        return false;
    }
    run_with_fallback("close window", |mode| close_window_args(mode, address))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_address_accepts_only_hex_prefixed_addresses() {
        assert!(valid_address("0x56465b49ccb0"));
        assert!(valid_address("0x0"));
        assert!(valid_address("0xDEADBEEF"));
        assert!(!valid_address(""));
        assert!(!valid_address("0x"));
        assert!(!valid_address("56465b49ccb0"));
        assert!(!valid_address("0x12; rm -rf /"));
        assert!(!valid_address("0x12\" })"));
    }

    #[test]
    fn parse_status_mode_detects_lua_and_legacy_providers() {
        assert_eq!(
            parse_status_mode(r#"{"configProvider": "lua", "backend": "drm"}"#),
            Some(DispatchMode::Lua)
        );
        assert_eq!(
            parse_status_mode(r#"{"configProvider": "Lua"}"#),
            Some(DispatchMode::Lua)
        );
        assert_eq!(
            parse_status_mode(r#"{"configProvider": "hyprlang", "backend": "drm"}"#),
            Some(DispatchMode::Legacy)
        );
        assert_eq!(parse_status_mode(r#"{"backend": "drm"}"#), None);
        assert_eq!(parse_status_mode("unknown request"), None);
    }

    #[test]
    fn parse_version_handles_json_and_plain_text_outputs() {
        let json = r#"{
            "branch": "v0.57.2",
            "version": "0.57.2",
            "tag": "v0.57.2"
        }"#;
        assert_eq!(parse_version(json), Some((0, 57, 2)));

        let tag_only_json = r#"{"tag": "v0.48.1-rc2"}"#;
        assert_eq!(parse_version(tag_only_json), Some((0, 48, 1)));

        let plain = "\
Hyprland 0.57.2 built from branch v0.57.2 at commit 11cbc6c577b84ffb1edf4df3fc5b6128c3ae6947 clean.
Date: Mon Nov 9 11:05:46 2026
Tag: v0.57.2, commits: 8015";
        assert_eq!(parse_version(plain), Some((0, 57, 2)));

        let older_plain = "Hyprland, built from branch main.\nTag: v0.45.0, commits: 5000";
        assert_eq!(parse_version(older_plain), Some((0, 45, 0)));

        assert_eq!(parse_version("not a version"), None);
    }

    #[test]
    fn mode_from_version_switches_at_0_57_0() {
        assert_eq!(mode_from_version((0, 45, 0)), DispatchMode::Legacy);
        assert_eq!(mode_from_version((0, 56, 9)), DispatchMode::Legacy);
        assert_eq!(mode_from_version((0, 57, 0)), DispatchMode::Lua);
        assert_eq!(mode_from_version((0, 57, 2)), DispatchMode::Lua);
        assert_eq!(mode_from_version((1, 0, 0)), DispatchMode::Lua);
    }

    #[test]
    fn legacy_commands_generate_batch_and_dispatch_syntax() {
        let args = popup_configure_args(DispatchMode::Legacy, "0x55ab12", 100, 200, 640, 64);
        assert_eq!(args[0], "--batch");
        assert!(args[1].contains("dispatch setfloating address:0x55ab12"));
        assert!(args[1].contains("setprop address:0x55ab12 decorate 0"));
        assert!(args[1].contains("dispatch resizewindowpixel exact 640 64,address:0x55ab12"));
        assert!(args[1].contains("dispatch movewindowpixel exact 100 200,address:0x55ab12"));
        assert!(args[1].contains("dispatch focuswindow address:0x55ab12"));

        assert_eq!(
            popup_resize_args(DispatchMode::Legacy, "0x55ab12", 640, 240, None),
            vec![
                "dispatch",
                "resizewindowpixel",
                "exact 640 240,address:0x55ab12"
            ]
        );
        let anchored =
            popup_resize_args(DispatchMode::Legacy, "0x55ab12", 640, 240, Some((100, 200)));
        assert_eq!(anchored[0], "--batch");
        assert!(anchored[1].contains("dispatch resizewindowpixel exact 640 240,address:0x55ab12"));
        assert!(anchored[1].contains("dispatch movewindowpixel exact 100 200,address:0x55ab12"));
        assert_eq!(
            focus_window_args(DispatchMode::Legacy, "0x55ab12"),
            vec!["dispatch", "focuswindow", "address:0x55ab12"]
        );
        assert_eq!(
            close_window_args(DispatchMode::Legacy, "0x55ab12"),
            vec!["dispatch", "closewindow", "address:0x55ab12"]
        );
    }

    #[test]
    fn lua_commands_generate_eval_hl_dispatch_syntax() {
        let args = popup_configure_args(DispatchMode::Lua, "0x55ab12", 100, 200, 640, 64);
        assert_eq!(args[0], "eval");
        assert!(args[1].contains(
            r#"hl.dispatch(hl.dsp.window.float({ action = "on", window = "address:0x55ab12" }))"#
        ));
        assert!(args[1].contains(
            r#"hl.dispatch(hl.dsp.window.set_prop({ window = "address:0x55ab12", prop = "decorate", value = "0" }))"#
        ));
        assert!(args[1].contains(
            r#"hl.dispatch(hl.dsp.window.resize({ x = 640, y = 64, relative = false, window = "address:0x55ab12" }))"#
        ));
        assert!(args[1].contains(
            r#"hl.dispatch(hl.dsp.window.move({ x = 100, y = 200, relative = false, window = "address:0x55ab12" }))"#
        ));
        assert!(args[1].contains(r#"hl.dispatch(hl.dsp.focus({ window = "address:0x55ab12" }))"#));

        assert_eq!(
            popup_resize_args(DispatchMode::Lua, "0x55ab12", 640, 240, None),
            vec![
                "eval",
                r#"hl.dispatch(hl.dsp.window.resize({ x = 640, y = 240, relative = false, window = "address:0x55ab12" }))"#
            ]
        );
        let anchored = popup_resize_args(DispatchMode::Lua, "0x55ab12", 640, 240, Some((100, 200)));
        assert_eq!(anchored[0], "eval");
        assert!(anchored[1].contains(
            r#"hl.dispatch(hl.dsp.window.resize({ x = 640, y = 240, relative = false, window = "address:0x55ab12" }))"#
        ));
        assert!(anchored[1].contains(
            r#"hl.dispatch(hl.dsp.window.move({ x = 100, y = 200, relative = false, window = "address:0x55ab12" }))"#
        ));
        assert_eq!(
            focus_window_args(DispatchMode::Lua, "0x55ab12"),
            vec![
                "eval",
                r#"hl.dispatch(hl.dsp.focus({ window = "address:0x55ab12" }))"#
            ]
        );
        assert_eq!(
            close_window_args(DispatchMode::Lua, "0x55ab12"),
            vec![
                "eval",
                r#"hl.dispatch(hl.dsp.window.close({ window = "address:0x55ab12" }))"#
            ]
        );
    }

    #[test]
    fn response_error_catches_nonzero_exit_and_stdout_errors() {
        assert_eq!(response_error(true, "ok\n", ""), None);
        assert_eq!(response_error(true, "ok\nok\n", ""), None);
        assert!(response_error(false, "", "failed").is_some());
        assert!(
            response_error(
                false,
                r#"error: 3 [string "return hl.dispatch(setfloating address:0x1)"]:1: ')' expected"#,
                ""
            )
            .is_some()
        );
        assert!(response_error(true, "unknown request\n", "").is_some());
        assert!(response_error(true, "Invalid dispatcher, requested \"foo\"", "").is_some());
    }

    #[test]
    fn mode_mismatch_error_recognizes_lua_and_legacy_failures() {
        assert!(is_mode_mismatch_error(
            r#"error: 3 [string "return hl.dispatch(setfloating address:0x5646)"]:1: ')' expected"#
        ));
        assert!(is_mode_mismatch_error("unknown request"));
        assert!(is_mode_mismatch_error("Invalid dispatcher"));
        assert!(!is_mode_mismatch_error(
            "failed to spawn hyprctl: No such file"
        ));
    }
}
