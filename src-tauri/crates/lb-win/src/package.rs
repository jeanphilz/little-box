//! What changes when this copy comes from the Microsoft Store. Windows then
//! runs it from a package: automatic start is declared in the manifest, and what
//! it writes in the registry is only seen by itself.

use windows::ApplicationModel::{StartupTask, StartupTaskState};
use windows::Win32::Foundation::ERROR_INSUFFICIENT_BUFFER;
use windows::Win32::Storage::Packaging::Appx::GetCurrentPackageFullName;
use windows::core::{HSTRING, Result};

/// The task declared in `src-tauri/store/AppxManifest.xml`.
const STARTUP_TASK: &str = "little-box-startup";

/// This process runs from a package.
pub fn is_packaged() -> bool {
    let mut length = 0u32;
    // A packaged process asks for a longer buffer. The other ones have no name.
    unsafe { GetCurrentPackageFullName(&mut length, None) == ERROR_INSUFFICIENT_BUFFER }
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
