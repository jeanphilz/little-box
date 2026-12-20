//! Hot Coffee: keeps the computer awake on Linux.
//!
//! Tries `systemd-inhibit` first (verifying lock acquisition via a stdout
//! readiness handshake and reaping immediately on failure so no zombie child
//! remains), then falls back to the XDG Desktop Portal `Inhibit` interface and
//! finally `org.freedesktop.ScreenSaver.Inhibit` over the session D-Bus.
//! Nothing runs while the module is off.

use std::collections::HashMap;
use std::io::Read;
use std::process::{Child, Command, Stdio};

use zbus::blocking::Connection;
use zbus::zvariant::{OwnedObjectPath, Value};

const PORTAL_INHIBIT_SUSPEND: u32 = 4;
const PORTAL_INHIBIT_IDLE: u32 = 8;

enum Backend {
    Systemd(Child),
    Portal {
        connection: Connection,
        request_path: OwnedObjectPath,
    },
    ScreenSaver {
        connection: Connection,
        cookie: u32,
    },
}

struct Holder {
    keep_display: bool,
    backend: Backend,
}

impl Holder {
    fn is_alive(&mut self) -> bool {
        match &mut self.backend {
            Backend::Systemd(child) => matches!(child.try_wait(), Ok(None)),
            Backend::Portal { .. } | Backend::ScreenSaver { .. } => true,
        }
    }

    fn release(self) {
        match self.backend {
            Backend::Systemd(mut child) => {
                let _ = child.kill();
                let _ = child.wait();
            }
            Backend::Portal {
                connection,
                request_path,
            } => {
                let _ = connection.call_method(
                    Some("org.freedesktop.portal.Desktop"),
                    request_path.as_str(),
                    Some("org.freedesktop.portal.Request"),
                    "Close",
                    &(),
                );
            }
            Backend::ScreenSaver { connection, cookie } => {
                let _ = connection.call_method(
                    Some("org.freedesktop.ScreenSaver"),
                    "/org/freedesktop/ScreenSaver",
                    Some("org.freedesktop.ScreenSaver"),
                    "UnInhibit",
                    &(cookie,),
                );
            }
        }
    }
}

/// Switch that keeps the computer awake. Safe to call with the same values
/// repeatedly: only a change does anything.
#[derive(Default)]
pub struct Awake {
    holder: Option<Holder>,
}

impl Awake {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_on(&self) -> bool {
        self.holder.is_some()
    }

    /// Turns the lock on or off; `keep_display` also blocks the idle action
    /// (screen blanking and locking), not only suspending.
    pub fn set(&mut self, enabled: bool, keep_display: bool) -> Result<(), String> {
        if let Some(holder) = &mut self.holder
            && enabled
            && holder.is_alive()
            && holder.keep_display == keep_display
        {
            return Ok(());
        }
        self.stop();
        if enabled {
            self.start(keep_display)?;
        }
        Ok(())
    }

    fn start(&mut self, keep_display: bool) -> Result<(), String> {
        let systemd_err = match start_systemd(keep_display) {
            Ok(backend) => {
                self.holder = Some(Holder {
                    keep_display,
                    backend,
                });
                return Ok(());
            }
            Err(error) => error,
        };

        let portal_err = match start_portal(keep_display) {
            Ok(backend) => {
                self.holder = Some(Holder {
                    keep_display,
                    backend,
                });
                return Ok(());
            }
            Err(error) => error,
        };

        let screensaver_err = match start_screensaver() {
            Ok(backend) => {
                self.holder = Some(Holder {
                    keep_display,
                    backend,
                });
                return Ok(());
            }
            Err(error) => error,
        };

        let message = format!(
            "systemd-inhibit: {systemd_err}; portal: {portal_err}; screensaver: {screensaver_err}"
        );
        eprintln!("Hot Coffee: {message}");
        Err(message)
    }

    fn stop(&mut self) {
        if let Some(holder) = self.holder.take() {
            holder.release();
        }
    }
}

impl Drop for Awake {
    fn drop(&mut self) {
        self.stop();
    }
}

fn start_systemd(keep_display: bool) -> Result<Backend, String> {
    let what = if keep_display { "idle:sleep" } else { "sleep" };
    let mut command = Command::new("systemd-inhibit");
    command.args([
        "--what",
        what,
        "--who",
        "little-box",
        "--why",
        "Hot Coffee",
        "--mode",
        "block",
        "sh",
        "-c",
        "printf ok; exec sleep infinity",
    ]);
    spawn_with_handshake(command)
}

/// Spawns a lock-holding child and waits for a 2-byte `ok` readiness token on
/// stdout. If the child exits before sending `ok`, it is immediately reaped so
/// no defunct zombie process is left behind.
fn spawn_with_handshake(mut command: Command) -> Result<Backend, String> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| error.to_string())?;

    let ready = if let Some(mut stdout) = child.stdout.take() {
        let mut token = [0u8; 2];
        stdout.read_exact(&mut token).is_ok() && &token == b"ok"
    } else {
        false
    };

    if ready {
        return Ok(Backend::Systemd(child));
    }

    // Read stderr and reap the child so it never lingers as a zombie.
    let mut stderr_text = String::new();
    if let Some(mut stderr) = child.stderr.take() {
        let _ = stderr.read_to_string(&mut stderr_text);
    }
    let _ = child.kill();
    let status = child.wait().ok();
    let detail = stderr_text.trim();
    if !detail.is_empty() {
        Err(detail.to_string())
    } else if let Some(status) = status {
        Err(format!("exited with {status}"))
    } else {
        Err("failed before acquiring inhibit lock".into())
    }
}

fn start_portal(keep_display: bool) -> Result<Backend, String> {
    let connection = Connection::session().map_err(|error| error.to_string())?;
    let flags = if keep_display {
        PORTAL_INHIBIT_SUSPEND | PORTAL_INHIBIT_IDLE
    } else {
        PORTAL_INHIBIT_SUSPEND
    };
    let mut options: HashMap<&str, Value<'_>> = HashMap::new();
    options.insert("reason", Value::from("Hot Coffee"));

    let reply = connection
        .call_method(
            Some("org.freedesktop.portal.Desktop"),
            "/org/freedesktop/portal/desktop",
            Some("org.freedesktop.portal.Inhibit"),
            "Inhibit",
            &("", flags, options),
        )
        .map_err(|error| error.to_string())?;

    let request_path: OwnedObjectPath = reply
        .body()
        .deserialize()
        .map_err(|error| error.to_string())?;

    Ok(Backend::Portal {
        connection,
        request_path,
    })
}

fn start_screensaver() -> Result<Backend, String> {
    let connection = Connection::session().map_err(|error| error.to_string())?;
    let reply = connection
        .call_method(
            Some("org.freedesktop.ScreenSaver"),
            "/org/freedesktop/ScreenSaver",
            Some("org.freedesktop.ScreenSaver"),
            "Inhibit",
            &("little-box", "Hot Coffee"),
        )
        .map_err(|error| error.to_string())?;

    let cookie: u32 = reply
        .body()
        .deserialize()
        .map_err(|error| error.to_string())?;

    Ok(Backend::ScreenSaver { connection, cookie })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handshake_succeeds_and_reaps_on_release() {
        let mut cmd = Command::new("sh");
        cmd.args(["-c", "printf ok; exec sleep 60"]);
        let backend = spawn_with_handshake(cmd).expect("ready child should succeed");
        let mut holder = Holder {
            keep_display: true,
            backend,
        };
        assert!(holder.is_alive());
        holder.release();
    }

    #[test]
    fn handshake_captures_stderr_and_reaps_failed_child() {
        let mut cmd = Command::new("sh");
        cmd.args([
            "-c",
            "echo 'Failed to connect to bus: No such file or directory' >&2; exit 1",
        ]);
        let err = match spawn_with_handshake(cmd) {
            Ok(_) => panic!("failing child must return Err"),
            Err(err) => err,
        };
        assert!(
            err.contains("Failed to connect to bus"),
            "expected stderr detail, got: {err}"
        );
    }

    #[test]
    fn handshake_rejects_missing_binary() {
        let cmd = Command::new("/nonexistent/systemd-inhibit-binary");
        assert!(spawn_with_handshake(cmd).is_err());
    }
}
