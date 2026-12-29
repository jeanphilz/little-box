//! From the copy of the website to the one of the Microsoft Store: only that one
//! can sell. Its page opens, Windows installs it, then this copy removes itself
//! and opens the other one. Nothing is removed before the other copy is there, and
//! the settings stay on the disk, where both copies read them.

use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Emitter};
use tauri_plugin_autostart::ManagerExt;

use crate::{desktop, status};

/// The package in the Store. Its name and its publisher give the end.
const FAMILY: &str = "Otium.LittleBox_1y7w9ktbrxqz0";
const PAGE: &str = "ms-windows-store://pdp/?productid=9MV7L3HQMCFV";
const LOOK: Duration = Duration::from_secs(2);
/// Then, asking again is needed.
const LONG: Duration = Duration::from_secs(30 * 60);

/// Each request has its number: 0 when nothing is waited for.
static ASKED: AtomicU32 = AtomicU32::new(0);

#[derive(Serialize, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "camelCase")]
enum Stage {
    /// The Store has not installed it yet.
    Waiting,
    /// It is installed, in a version that would not know these settings.
    Older,
    /// This copy closes and removes itself.
    Leaving,
    /// It cannot remove itself: Windows can.
    ByHand,
    Stopped,
}

fn stage(installed: Option<&str>, own: &str) -> Stage {
    match installed {
        None => Stage::Waiting,
        Some(version) if status::version_below(version, own) => Stage::Older,
        Some(_) => Stage::Leaving,
    }
}

fn tell(app: &AppHandle, stage: Stage) {
    let _ = app.emit("store-move", stage);
}

/// Opens the Store, then waits. Asked for by the user, who has read what follows.
#[tauri::command]
pub fn store_move(app: AppHandle) -> Result<(), String> {
    if !cfg!(windows) || status::is_store_package() {
        return Err("store".into());
    }
    static NUMBERS: AtomicU32 = AtomicU32::new(1);
    let number = NUMBERS.fetch_add(1, Ordering::AcqRel);
    ASKED.store(number, Ordering::Release);
    let ready = || {
        stage(
            desktop::package_version(FAMILY).as_deref(),
            env!("CARGO_PKG_VERSION"),
        )
    };
    if ready() != Stage::Leaving && !desktop::open_target(PAGE) {
        ASKED.store(0, Ordering::Release);
        return Err("store".into());
    }
    std::thread::spawn(move || {
        let since = Instant::now();
        let mut told = None;
        while ASKED.load(Ordering::Acquire) == number {
            let now = ready();
            if now == Stage::Leaving {
                ASKED.store(0, Ordering::Release);
                return leave(&app);
            }
            if told != Some(now) {
                tell(&app, now);
                told = Some(now);
            }
            if since.elapsed() > LONG {
                ASKED.store(0, Ordering::Release);
                return tell(&app, Stage::Stopped);
            }
            std::thread::sleep(LOOK);
        }
    });
    Ok(())
}

#[tauri::command]
pub fn store_move_cancel() {
    ASKED.store(0, Ordering::Release);
}

/// The uninstaller of this copy: a build made by hand has none.
fn uninstaller() -> Option<std::path::PathBuf> {
    let file = std::env::current_exe()
        .ok()?
        .with_file_name("uninstall.exe");
    file.is_file().then_some(file)
}

fn leave(app: &AppHandle) {
    let started = uninstaller().is_some_and(|file| {
        // The other copy starts with the session if this one did.
        status::note_move(app, app.autolaunch().is_enabled().unwrap_or(false));
        // See `installer-hooks.nsh`: silent, it keeps the settings, then opens
        // the copy of the Store.
        std::process::Command::new(file)
            .args(["/S", &format!("/STORE={FAMILY}!App")])
            .spawn()
            .is_ok()
    });
    if !started {
        tell(app, Stage::ByHand);
        desktop::open_target("ms-settings:appsfeatures");
        return;
    }
    tell(app, Stage::Leaving);
    // Said before it closes.
    std::thread::sleep(Duration::from_millis(600));
    app.exit(0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_copy_leaves_only_for_one_that_is_there_and_as_recent() {
        assert_eq!(stage(None, "1.2.1"), Stage::Waiting);
        assert_eq!(stage(Some("1.1.1"), "1.2.1"), Stage::Older);
        assert_eq!(stage(Some("1.2.1"), "1.2.1"), Stage::Leaving);
        assert_eq!(stage(Some("1.3.0"), "1.2.1"), Stage::Leaving);
    }

    #[test]
    fn the_uninstaller_knows_what_it_is_asked() {
        let hooks = include_str!("../installer-hooks.nsh");
        assert!(hooks.contains("\"/STORE=\""));
    }
}
