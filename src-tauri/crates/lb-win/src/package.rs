//! What changes when this copy comes from the Microsoft Store. Windows then
//! runs it from a package: automatic start is declared in the manifest, and what
//! it writes in the registry is only seen by itself.

use windows::ApplicationModel::{StartupTask, StartupTaskState};
use windows::Win32::Foundation::ERROR_INSUFFICIENT_BUFFER;
use windows::Win32::Storage::Packaging::Appx::{
    GetCurrentPackageFullName, GetPackagesByPackageFamily,
};
use windows::core::{HSTRING, PWSTR, Result};

/// The task declared in `src-tauri/store/AppxManifest.xml`.
const STARTUP_TASK: &str = "little-box-startup";

/// This process runs from a package.
pub fn is_packaged() -> bool {
    let mut length = 0u32;
    // A packaged process asks for a longer buffer. The other ones have no name.
    unsafe { GetCurrentPackageFullName(&mut length, None) == ERROR_INSUFFICIENT_BUFFER }
}

/// The version of an installed package, as in `1.2.1`. `family`: its name and the
/// short form of its publisher.
pub fn package_version(family: &str) -> Option<String> {
    let family = HSTRING::from(family);
    let (mut count, mut length) = (0u32, 0u32);
    let _ = unsafe { GetPackagesByPackageFamily(&family, &mut count, None, &mut length, None) };
    if count == 0 || length == 0 {
        return None;
    }
    let mut names = vec![PWSTR::null(); count as usize];
    let mut text = vec![0u16; length as usize];
    let read = unsafe {
        GetPackagesByPackageFamily(
            &family,
            &mut count,
            Some(names.as_mut_ptr()),
            &mut length,
            Some(PWSTR(text.as_mut_ptr())),
        )
    };
    if read.is_err() {
        return None;
    }
    // One name after the other, each with its end.
    text.split(|unit| *unit == 0)
        .filter_map(|name| version_in(&String::from_utf16_lossy(name)))
        .next()
}

/// `Name_1.2.1.0_x64__publisher`: the Store keeps the last number for itself.
fn version_in(full: &str) -> Option<String> {
    let version = full.split('_').nth(1)?;
    let mut parts = version.split('.');
    let kept: Vec<_> = parts.by_ref().take(3).collect();
    (kept.len() == 3).then(|| kept.join("."))
}

/// Windows forbids waiting on the thread of the windows.
fn with_task<T: Send + 'static>(
    ask: impl FnOnce(StartupTask) -> Result<T> + Send + 'static,
) -> std::result::Result<T, String> {
    std::thread::spawn(move || {
        StartupTask::GetAsync(&HSTRING::from(STARTUP_TASK))?
            .join()
            .and_then(ask)
    })
    .join()
    .map_err(|_| "startup task".to_string())?
    .map_err(|error| error.message())
}

fn enabled(state: StartupTaskState) -> bool {
    matches!(
        state,
        StartupTaskState::Enabled | StartupTaskState::EnabledByPolicy
    )
}

/// The package starts with the session.
pub fn startup_enabled() -> bool {
    with_task(|task| task.State()).is_ok_and(enabled)
}

/// Returns what Windows decided: a start turned off in the Task Manager can only
/// be turned on again there.
pub fn set_startup(on: bool) -> std::result::Result<bool, String> {
    with_task(move |task| {
        if on {
            task.RequestEnableAsync()?.join().map(enabled)
        } else {
            task.Disable()?;
            task.State().map(enabled)
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_version_of_a_package_is_in_its_name() {
        let name = "Otium.LittleBox_1.2.1.0_x64__1y7w9ktbrxqz0";
        assert_eq!(version_in(name).as_deref(), Some("1.2.1"));
        assert_eq!(version_in(""), None);
        assert_eq!(version_in("Name_1.2_x64__a"), None);
    }

    #[test]
    fn a_package_that_is_not_there_has_no_version() {
        assert_eq!(package_version("Nobody.Nothing_1y7w9ktbrxqz0"), None);
    }
}
