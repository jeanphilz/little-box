//! From the copy of the website to the one of the Microsoft Store, for what was
//! bought there, or while the website does not take payments. Its page opens, Windows installs it, then this copy removes itself
//! and opens the other one. Nothing is removed before the other copy is there, and
//! the settings stay on the disk, where both copies read them.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Emitter};
use tauri_plugin_autostart::ManagerExt;

use crate::{desktop, gate, status, widgets};

/// The package in the Store. Its name and its publisher give the end.
const FAMILY: &str = "Otium.LittleBox_1y7w9ktbrxqz0";
const PAGE: &str = "ms-windows-store://pdp/?productid=9MV7L3HQMCFV";
const LOOK: Duration = Duration::from_secs(2);
/// Then, asking again is needed.
const LONG: Duration = Duration::from_secs(30 * 60);

/// Each request has its number: 0 when nothing is waited for.
static ASKED: AtomicU32 = AtomicU32::new(0);
/// The Store copy was started while this one runs: the page has to know.
static OPENED: AtomicBool = AtomicBool::new(false);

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

/// The copy of the Store is on this computer, next to this one.
pub fn is_installed() -> bool {
    !status::is_store_package() && desktop::package_version(FAMILY).is_some()
}

/// This program is the one of the Store package, in any version:
/// `…\WindowsApps\Name_1.2.1.0_x64__publisher\little-box.exe`.
fn is_store_copy(program: &str) -> bool {
    let Some((name, publisher)) = FAMILY.split_once('_') else {
        return false;
    };
    let program = program.to_ascii_lowercase();
    let start = format!("{}_", name.to_ascii_lowercase());
    let end = format!("__{publisher}");
    let mut folders = program.split(['\\', '/']);
    folders.any(|folder| folder == "windowsapps")
        && folders
            .next()
            .is_some_and(|folder| folder.starts_with(&start) && folder.ends_with(&end))
}

/// Both copies share one lock: started from the Store, the other one hands over
/// to this one and closes. The window then offers to change copies. `arguments`:
/// those of the program that has just closed, with its path first.
pub fn note_second(app: &AppHandle, arguments: &[String]) {
    let from_store = arguments
        .first()
        .is_some_and(|program| is_store_copy(program));
    if from_store && widgets::sells() && !status::is_store_package() && !gate::suspended() {
        OPENED.store(true, Ordering::Release);
        let _ = app.emit("store-copy-opened", ());
    }
}

/// Whether the Store copy was started since the last question. The window may
/// not have been there to hear it.
#[tauri::command]
pub fn store_copy_opened() -> bool {
    OPENED.swap(false, Ordering::AcqRel)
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
    fn the_copy_of_the_store_is_known_by_its_folder() {
        let folder = r"C:\Program Files\WindowsApps\Otium.LittleBox_1.2.1.0_x64__1y7w9ktbrxqz0";
        assert!(is_store_copy(&format!(r"{folder}\little-box.exe")));
        assert!(is_store_copy(
            &format!(r"{folder}\little-box.exe").to_uppercase()
        ));
        for other in [
            "",
            "--show",
            r"C:\Users\me\AppData\Local\little-box\little-box.exe",
            r"C:\Program Files\WindowsApps\Other.App_1.0.0.0_x64__1y7w9ktbrxqz0\app.exe",
            r"C:\Program Files\WindowsApps\Otium.LittleBox_1.2.1.0_x64__other\app.exe",
            r"C:\Otium.LittleBox_1.2.1.0_x64__1y7w9ktbrxqz0\little-box.exe",
        ] {
            assert!(!is_store_copy(other), "{other}");
        }
    }

    #[test]
    fn the_uninstaller_knows_what_it_is_asked() {
        let hooks = include_str!("../installer-hooks.nsh");
        assert!(hooks.contains("\"/STORE=\""));
    }
}
