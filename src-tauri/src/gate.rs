//! While a required update is pending, little-box cannot be used: every feature
//! is suspended and only the update window and "Quit" remain. The saved settings
//! are left alone, so everything comes back if the order is withdrawn.
//!
//! The administration can also turn off some modules, for everyone: they leave
//! the pages and stop, and their settings wait for them.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};

use lb_core::config::Config;
use tauri::{AppHandle, Manager};

use crate::{disk, memory, settings, status, tools};

static SUSPENDED: AtomicBool = AtomicBool::new(false);
/// Modules turned off from the administration.
static HIDDEN: Mutex<Vec<String>> = Mutex::new(Vec::new());

pub fn suspended() -> bool {
    SUSPENDED.load(Ordering::Acquire)
}

/// The settings that the features must follow now.
pub fn effective(config: &Config) -> Config {
    if suspended() {
        config.suspended()
    } else {
        config.without(&hidden())
    }
}

pub fn hidden() -> Vec<String> {
    HIDDEN
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
}

pub fn is_hidden(module: &str) -> bool {
    hidden().iter().any(|name| name == module)
}

/// Records the decision before anything is started.
pub fn init(suspend: bool, modules: Vec<String>) {
    SUSPENDED.store(suspend, Ordering::Release);
    *HIDDEN.lock().unwrap_or_else(PoisonError::into_inner) = modules;
}

/// Turns modules off, or back on, while the application runs.
pub fn hide(app: &AppHandle, modules: Vec<String>) {
    let before = std::mem::replace(
        &mut *HIDDEN.lock().unwrap_or_else(PoisonError::into_inner),
        modules,
    );
    let now = hidden();
    if before == now {
        return;
    }
    settings::follow(app);
    let gone = |module: &str| is_hidden(module) && !before.iter().any(|name| name == module);
    if gone("memory") {
        // Nothing stays paused by a page that cannot be opened any more.
        app.state::<memory::MemoryState>().release_all();
        memory::announce(app);
    }
    if gone("disk") {
        disk::release(app);
    }
    for (module, window) in [
        ("clipboard", tools::CLIPBOARD),
        ("launcher", tools::LAUNCHER),
    ] {
        if gone(module)
            && let Some(window) = app.get_webview_window(window)
        {
            let _ = window.destroy();
        }
    }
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
