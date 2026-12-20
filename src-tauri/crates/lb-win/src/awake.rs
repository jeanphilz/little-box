//! Hot Coffee: keeps the computer awake.
//!
//! The execution state belongs to the thread that sets it and is released when
//! the thread ends, so a dedicated thread holds it and waits. Nothing runs while
//! the module is off.

use std::sync::mpsc::{Sender, channel};
use std::thread::JoinHandle;

use windows::Win32::System::Power::{
    ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED, EXECUTION_STATE,
    SetThreadExecutionState,
};

struct Holder {
    keep_display: bool,
    /// Dropping the sender ends the thread, which releases the state.
    release: Sender<()>,
    thread: JoinHandle<()>,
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

    /// Turns the state on or off; `keep_display` also keeps the screen on.
    pub fn set(&mut self, enabled: bool, keep_display: bool) -> Result<(), String> {
        if let Some(holder) = &self.holder
            && enabled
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
        let (release, wait) = channel::<()>();
        let spawned = std::thread::Builder::new()
            .name("lb-awake".into())
            .spawn(move || {
                let mut state: EXECUTION_STATE = ES_CONTINUOUS | ES_SYSTEM_REQUIRED;
                if keep_display {
                    state |= ES_DISPLAY_REQUIRED;
                }
                if unsafe { SetThreadExecutionState(state) }.0 == 0 {
                    eprintln!("Hot Coffee: the request was refused");
                }
                // Blocks until the switch is turned off (or the application ends).
                let _ = wait.recv();
                unsafe { SetThreadExecutionState(ES_CONTINUOUS) };
            });
        match spawned {
            Ok(thread) => {
                self.holder = Some(Holder {
                    keep_display,
                    release,
                    thread,
                });
                Ok(())
            }
            Err(error) => {
                eprintln!("Hot Coffee: {error}");
                Err(error.to_string())
            }
        }
    }

    fn stop(&mut self) {
        if let Some(holder) = self.holder.take() {
            drop(holder.release);
            let _ = holder.thread.join();
        }
    }
}

impl Drop for Awake {
    fn drop(&mut self) {
        self.stop();
    }
}
