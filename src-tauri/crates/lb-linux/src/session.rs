//! User session: Wayland or X11, and launching programs detached from
//! little-box.

use std::env;
use std::ffi::OsStr;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub fn is_wayland() -> bool {
    env::var_os("WAYLAND_DISPLAY").is_some()
        || env::var("XDG_SESSION_TYPE").is_ok_and(|kind| kind == "wayland")
}

/// What to run to start little-box again: the AppImage itself (its contents
/// disappear with it), otherwise our program.
pub fn own_program() -> io::Result<PathBuf> {
    match env::var_os("APPIMAGE") {
        Some(path) => Ok(path.into()),
        None => env::current_exe(),
    }
}

/// Removes what the AppImage added to the environment: launched programs would
/// otherwise look for their libraries in our files.
fn restore_environment(command: &mut Command) {
    let Ok(folder) = env::var("APPDIR") else {
        return;
    };
    for (name, value) in env::vars_os() {
        let (Some(name), Some(value)) = (name.to_str(), value.to_str()) else {
            continue;
        };
        if !value.contains(&folder) {
            continue;
        }
        let kept: Vec<&str> = value
            .split(':')
            .filter(|part| !part.is_empty() && !part.contains(&folder))
            .collect();
        if kept.is_empty() {
            command.env_remove(name);
        } else {
            command.env(name, kept.join(":"));
        }
    }
    // Forced to `x11` by the AppImage launcher.
    command.env_remove("GDK_BACKEND");
}

fn installed(program: &str) -> Option<PathBuf> {
    env::split_paths(&env::var_os("PATH")?)
        .map(|folder| folder.join(program))
        .find(|path| path.is_file())
}

/// `program` in its own systemd group: it outlives little-box, even when the
/// latter is a session service, which takes its processes down with it.
pub(crate) fn detached<S: AsRef<OsStr>>(
    program: impl AsRef<OsStr>,
    arguments: &[S],
    unit: Option<&str>,
) -> Command {
    let systemd = env::var_os("XDG_RUNTIME_DIR")
        .is_some_and(|folder| Path::new(&folder).join("systemd/private").exists());
    let mut command = match installed("systemd-run").filter(|_| systemd) {
        Some(run) => {
            let mut command = Command::new(run);
            command.args([
                "--user",
                "--scope",
                "--quiet",
                "--collect",
                "--slice=app.slice",
            ]);
            if let Some(unit) = unit {
                command.arg(format!("--unit={unit}"));
            }
            command.arg("--").arg(program);
            command
        }
        None => Command::new(program),
    };
    command.args(arguments);
    restore_environment(&mut command);
    command
}

/// Command that starts another little-box, with these arguments.
pub fn own_command<S: AsRef<OsStr>>(arguments: &[S]) -> io::Result<Command> {
    Ok(detached(own_program()?, arguments, None))
}

/// Fire and forget; a thread waits for the end so that no zombie is left.
pub(crate) fn launch(mut command: Command) -> bool {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    match command.spawn() {
        Ok(mut child) => {
            std::thread::spawn(move || {
                let _ = child.wait();
            });
            true
        }
        Err(_) => false,
    }
}
/// Runs `command` with standard streams silenced and reports whether it exited cleanly.
fn run_checked(mut command: Command) -> bool {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

fn session_command_spec(id: &str, session_id: Option<&str>) -> Option<(&'static str, Vec<String>)> {
    let owned = |args: &[&str]| args.iter().map(|arg| (*arg).to_string()).collect();
    let session = session_id.map(str::trim).filter(|value| !value.is_empty());
    match id {
        "lock" => {
            let mut args = vec!["lock-session".to_string()];
            if let Some(session) = session {
                args.push(session.to_string());
            }
            Some(("loginctl", args))
        }
        "sleep" => Some(("systemctl", owned(&["suspend"]))),
        "restart" => Some(("systemctl", owned(&["reboot"]))),
        "shutdown" => Some(("systemctl", owned(&["poweroff"]))),
        // Terminate only the active session rather than all sessions of `$USER` (SSH/tmux/etc.).
        "signout" => Some((
            "loginctl",
            vec![
                "terminate-session".to_string(),
                session.unwrap_or("self").to_string(),
            ],
        )),
        "trash" => Some(("gio", owned(&["trash", "--empty"]))),
        _ => None,
    }
}

/// `lock`, `sleep`, `restart`, `shutdown`, `signout` or `trash`.
pub fn session_command(id: &str) -> bool {
    let session_id = env::var("XDG_SESSION_ID").ok();
    let Some((program, arguments)) = session_command_spec(id, session_id.as_deref()) else {
        return false;
    };
    let mut command = Command::new(program);
    command.args(arguments);
    run_checked(command)
}

pub fn local_time() -> lb_core::snippets::Now {
    // SAFETY: `localtime_r` only writes into the structure it is given.
    let local = unsafe {
        let time = libc::time(std::ptr::null_mut());
        let mut local: libc::tm = std::mem::zeroed();
        libc::localtime_r(&time, &mut local);
        local
    };
    lb_core::snippets::Now {
        year: local.tm_year + 1900,
        month: local.tm_mon as u32 + 1,
        day: local.tm_mday as u32,
        hour: local.tm_hour as u32,
        minute: local.tm_min as u32,
        second: local.tm_sec as u32,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signout_targets_current_session_never_terminate_user() {
        assert_eq!(
            session_command_spec("signout", Some("42")),
            Some((
                "loginctl",
                vec!["terminate-session".to_string(), "42".to_string()]
            ))
        );
        assert_eq!(
            session_command_spec("signout", Some("  ")),
            Some((
                "loginctl",
                vec!["terminate-session".to_string(), "self".to_string()]
            ))
        );
        assert_eq!(
            session_command_spec("signout", None),
            Some((
                "loginctl",
                vec!["terminate-session".to_string(), "self".to_string()]
            ))
        );
    }

    #[test]
    fn lock_and_other_session_commands_map_cleanly() {
        assert_eq!(
            session_command_spec("lock", Some("7")),
            Some((
                "loginctl",
                vec!["lock-session".to_string(), "7".to_string()]
            ))
        );
        assert_eq!(
            session_command_spec("lock", None),
            Some(("loginctl", vec!["lock-session".to_string()]))
        );
        assert_eq!(
            session_command_spec("sleep", None),
            Some(("systemctl", vec!["suspend".to_string()]))
        );
        assert_eq!(
            session_command_spec("restart", None),
            Some(("systemctl", vec!["reboot".to_string()]))
        );
        assert_eq!(
            session_command_spec("shutdown", None),
            Some(("systemctl", vec!["poweroff".to_string()]))
        );
        assert_eq!(
            session_command_spec("trash", None),
            Some(("gio", vec!["trash".to_string(), "--empty".to_string()]))
        );
        assert_eq!(session_command_spec("unknown", None), None);
    }

    #[test]
    fn run_checked_reflects_command_exit_status() {
        assert!(run_checked(Command::new("true")));
        assert!(!run_checked(Command::new("false")));
        assert!(!run_checked(Command::new(
            "/nonexistent/little-box-missing-binary"
        )));
    }
}
