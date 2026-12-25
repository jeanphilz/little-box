//! While a required update is pending, little-box cannot be used: every feature
//! is suspended and only the update window and "Quit" remain. The saved settings
//! are left alone, so everything comes back if the order is withdrawn.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};

use lb_core::config::Config;
use tauri::{AppHandle, Manager};

use crate::{disk, memory, settings, status, tools};

static SUSPENDED: AtomicBool = AtomicBool::new(false);

pub fn suspended() -> bool {
    SUSPENDED.load(Ordering::Acquire)
}

/// The settings that the features must follow now.
pub fn effective(config: &Config) -> Config {
    if suspended() {
        config.suspended()
    } else {
        config.clone()
    }
}

/// Records the decision before anything is started.
pub fn init(suspend: bool) {
    SUSPENDED.store(suspend, Ordering::Release);
}

/// Suspends or resumes the running application. Does nothing if unchanged.
pub fn apply(app: &AppHandle, suspend: bool) {
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
    if SUSPENDED.swap(suspend, Ordering::AcqRel) == suspend {
        return;
    }
    settings::follow(app);
    if suspend {
        // Nothing of the user's stays paused by an app they cannot use.
        app.state::<memory::MemoryState>().release_all();
        memory::announce(app);
        settings::capture_keys(app, false);
        tools::snippet_trying(false);
        disk::release(app);
        tools::close_all(app);
        if let Some(window) = app.get_webview_window(settings::WINDOW) {
            let _ = window.destroy();
        }
        status::open(app);
    } else if let Some(window) = app.get_webview_window(status::WINDOW) {
        let _ = window.destroy();
    }
}
