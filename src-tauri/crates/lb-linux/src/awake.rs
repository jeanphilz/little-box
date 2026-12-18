//! Hot Coffee: keeps the computer awake with a `systemd-inhibit` lock, held by a
//! child process that lives as long as the switch is on. Nothing runs while the
//! module is off.

use std::process::{Child, Command, Stdio};

struct Holder {
    keep_display: bool,
    child: Child,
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
    pub fn set(&mut self, enabled: bool, keep_display: bool) {
        if let Some(holder) = &mut self.holder {
            let alive = matches!(holder.child.try_wait(), Ok(None));
            if enabled && alive && holder.keep_display == keep_display {
                return;
            }
        }
        self.stop();
        if enabled {
            self.start(keep_display);
        }
    }

    fn start(&mut self, keep_display: bool) {
        let what = if keep_display { "idle:sleep" } else { "sleep" };
        let spawned = Command::new("systemd-inhibit")
            .args([
                "--what",
                what,
                "--who",
                "little-box",
                "--why",
                "Hot Coffee",
                "--mode",
                "block",
                "sleep",
                "infinity",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        match spawned {
            Ok(child) => {
                self.holder = Some(Holder {
                    keep_display,
                    child,
                });
            }
            Err(error) => eprintln!("Hot Coffee: systemd-inhibit: {error}"),
        }
    }

    fn stop(&mut self) {
        if let Some(mut holder) = self.holder.take() {
            let _ = holder.child.kill();
            let _ = holder.child.wait();
        }
    }
}

impl Drop for Awake {
    fn drop(&mut self) {
        self.stop();
    }
}
