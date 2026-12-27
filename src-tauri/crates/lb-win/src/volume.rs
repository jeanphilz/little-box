//! Volume of the program that plays: the one of the volume mixer of Windows, not
//! the volume of the computer.

use lb_core::media::same_program;
use windows::Win32::Media::Audio::{
    IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator, ISimpleAudioVolume,
    MMDeviceEnumerator, eMultimedia, eRender,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
    CoUninitialize,
};
use windows::core::{Interface, Result};

use crate::foreground::program_of;

/// Every sound output of this program: a browser can have several.
fn outputs(source: &str, app: &str) -> Result<Vec<ISimpleAudioVolume>> {
    let mut found = Vec::new();
    unsafe {
        let devices: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_INPROC_SERVER)?;
        let device = devices.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
        let manager: IAudioSessionManager2 = device.Activate(CLSCTX_ALL, None)?;
        let sessions = manager.GetSessionEnumerator()?;
        for index in 0..sessions.GetCount()? {
            let session: IAudioSessionControl2 = sessions.GetSession(index)?.cast()?;
            // An error here: the sounds of the system.
            let Ok(pid) = session.GetProcessId() else {
                continue;
            };
            if program_of(pid).is_some_and(|program| same_program(&program, source, app)) {
                found.push(session.cast()?);
            }
        }
    }
    Ok(found)
}

/// Volume of this program, from 0 to 1, after having changed it to `level`.
/// `None` if it has no sound output. Blocks for a moment.
pub fn media_volume(source: &str, app: &str, level: Option<f32>) -> Option<f32> {
    let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let run = || -> Result<Option<f32>> {
        let outputs = outputs(source, app)?;
        let mut now = None;
        for output in outputs {
            unsafe {
                if let Some(level) = level {
                    output.SetMasterVolume(level.clamp(0.0, 1.0), std::ptr::null())?;
                    output.SetMute(false, std::ptr::null())?;
                }
                let heard = if output.GetMute()?.as_bool() {
                    0.0
                } else {
                    output.GetMasterVolume()?
                };
                now = Some(heard.max(now.unwrap_or(0.0)));
            }
        }
        Ok(now)
    };
    let volume = run().ok().flatten();
    if com.is_ok() {
        unsafe { CoUninitialize() };
    }
    volume
}
