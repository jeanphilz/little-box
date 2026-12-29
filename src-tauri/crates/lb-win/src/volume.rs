//! Volume of the program that plays, the one of the volume mixer of Windows, and
//! volume of the computer.

use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::time::Duration;

use lb_core::controls::Sound;
use lb_core::media::same_program;
use windows::Win32::Media::Audio::Endpoints::{
    IAudioEndpointVolume, IAudioEndpointVolumeCallback, IAudioEndpointVolumeCallback_Impl,
    IAudioMeterInformation,
};
use windows::Win32::Media::Audio::{
    AUDIO_VOLUME_NOTIFICATION_DATA, IAudioSessionControl2, IAudioSessionManager2,
    IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator, eMultimedia, eRender,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
    CoTaskMemFree, CoUninitialize,
};
use windows::core::{Interface, Result, implement};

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
    with_com(run).flatten()
}

fn with_com<T>(run: impl FnOnce() -> Result<T>) -> Option<T> {
    let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let answer = run().ok();
    if com.is_ok() {
        unsafe { CoUninitialize() };
    }
    answer
}

/// Volume of the computer, after `change` if it gives another one. `None`
/// without a sound output. Blocks for a moment.
pub fn computer_sound(change: impl FnOnce(Sound) -> Option<Sound>) -> Option<Sound> {
    with_com(|| unsafe {
        let devices: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_INPROC_SERVER)?;
        let device = devices.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
        let output: IAudioEndpointVolume = device.Activate(CLSCTX_ALL, None)?;
        let now = Sound {
            level: output.GetMasterVolumeLevelScalar()?,
            muted: output.GetMute()?.as_bool(),
        };
        let Some(next) = change(now) else {
            return Ok(now);
        };
        output.SetMasterVolumeLevelScalar(next.level, std::ptr::null())?;
        output.SetMute(next.muted, std::ptr::null())?;
        Ok(next)
    })
}

/// Tells how loud the computer plays, from 0 to 1, before its own volume, until
/// `tell` refuses. Never on the thread of the interface.
pub fn follow_peak(every: Duration, mut tell: impl FnMut(f32) -> bool) {
    let meter = || unsafe {
        let devices: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_INPROC_SERVER)?;
        let device = devices.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
        device.Activate::<IAudioMeterInformation>(CLSCTX_ALL, None)
    };
    with_com(|| {
        // Another output can be chosen on the way: it is looked for again.
        let mut turn = 0u32;
        let mut output = None;
        loop {
            if turn.is_multiple_of(60) {
                output = meter().ok();
            }
            turn = turn.wrapping_add(1);
            let read = |output: &IAudioMeterInformation| unsafe { output.GetPeakValue() }.ok();
            if !tell(output.as_ref().and_then(read).unwrap_or(0.0)) {
                return Ok(());
            }
            std::thread::sleep(every);
        }
    });
}

type Listener = std::sync::Arc<dyn Fn(Sound) + Send + Sync>;

#[implement(IAudioEndpointVolumeCallback)]
struct Heard(Listener);

impl IAudioEndpointVolumeCallback_Impl for Heard_Impl {
    fn OnNotify(&self, data: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
        if let Some(data) = unsafe { data.as_ref() } {
            (self.0)(Sound {
                level: data.fMasterVolume,
                muted: data.bMuted.as_bool(),
            });
        }
        Ok(())
    }
}

/// Says each change of the volume of the computer, until it is dropped.
pub struct SoundWatch {
    _stop: Sender<()>,
}

/// Between two looks at which sound output is used.
const OUTPUT: Duration = Duration::from_secs(2);

impl SoundWatch {
    pub fn new(listener: impl Fn(Sound) + Send + Sync + 'static) -> Self {
        let (stop, stopped) = channel::<()>();
        let listener: Listener = std::sync::Arc::new(listener);
        std::thread::spawn(move || {
            with_com(|| unsafe {
                let devices: IMMDeviceEnumerator =
                    CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_INPROC_SERVER)?;
                let mut heard: Option<(
                    Vec<u16>,
                    IAudioEndpointVolume,
                    IAudioEndpointVolumeCallback,
                )> = None;
                let leave = |heard: &mut Option<(_, IAudioEndpointVolume, _)>| {
                    if let Some((_, output, callback)) = heard.take() {
                        let _ = output.UnregisterControlChangeNotify(&callback);
                    }
                };
                loop {
                    // Headphones plugged in: another output has its own volume.
                    let now = devices
                        .GetDefaultAudioEndpoint(eRender, eMultimedia)
                        .and_then(|device| {
                            let id = device.GetId()?;
                            let name = id.as_wide().to_vec();
                            CoTaskMemFree(Some(id.0 as *const _));
                            Ok((device, name))
                        });
                    match now {
                        Ok((device, name))
                            if heard.as_ref().is_none_or(|(known, ..)| *known != name) =>
                        {
                            leave(&mut heard);
                            let output = device.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None);
                            if let Ok(output) = output {
                                let callback: IAudioEndpointVolumeCallback =
                                    Heard(listener.clone()).into();
                                if output.RegisterControlChangeNotify(&callback).is_ok() {
                                    heard = Some((name, output, callback));
                                }
                            }
                        }
                        Ok(_) => {}
                        Err(_) => leave(&mut heard),
                    }
                    if stopped.recv_timeout(OUTPUT) != Err(RecvTimeoutError::Timeout) {
                        leave(&mut heard);
                        return Ok(());
                    }
                }
            });
        });
        Self { _stop: stop }
    }
}
