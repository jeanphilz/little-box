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
/// `lock`, `sleep`, `restart`, `shutdown`, `signout` or `trash`.
pub fn session_command(id: &str) -> bool {
    let user = env::var("USER").unwrap_or_default();
    let (program, arguments): (&str, &[&str]) = match id {
        "lock" => ("loginctl", &["lock-session"]),
        "sleep" => ("systemctl", &["suspend"]),
        "restart" => ("systemctl", &["reboot"]),
        "shutdown" => ("systemctl", &["poweroff"]),
        "signout" if !user.is_empty() => ("loginctl", &["terminate-user", &user]),
        "trash" => ("gio", &["trash", "--empty"]),
        _ => return false,
    };
    let mut command = Command::new(program);
    command.args(arguments);
    launch(command)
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
