//! Brightness of the screen of the computer. Windows says when it changes; an
//! external screen that Windows does not drive never does.

use std::ffi::c_void;
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{ERROR_SUCCESS, HANDLE};
use windows::Win32::System::Power::{
    DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS, GetSystemPowerStatus, HPOWERNOTIFY, POWERBROADCAST_SETTING,
    PowerSettingRegisterNotification, PowerSettingUnregisterNotification, SYSTEM_POWER_STATUS,
};
use windows::Win32::UI::WindowsAndMessaging::{DEVICE_NOTIFY_CALLBACK, PBT_POWERSETTINGCHANGE};
use windows::core::GUID;

use crate::notices::{has_level_panel, hide_level_panel};

/// The panel of Windows comes this long after the change, at most.
const PANEL: Duration = Duration::from_millis(900);
const GLANCE: Duration = Duration::from_millis(12);

/// `GUID_DEVICE_POWER_POLICY_VIDEO_BRIGHTNESS`, in hundredths.
const BRIGHTNESS: GUID = GUID::from_u128(0xaded5e82_b909_4619_9949_f5d71dac0bcb);

/// Where the notifications go. Not in their context, that one of them could
/// still use after the end.
static HEARD: Mutex<Option<Sender<u8>>> = Mutex::new(None);

unsafe extern "system" fn notified(
    _context: *const c_void,
    event: u32,
    setting: *const c_void,
) -> u32 {
    let setting = setting.cast::<POWERBROADCAST_SETTING>();
    if event == PBT_POWERSETTINGCHANGE && !setting.is_null() {
        let level = unsafe {
            ((*setting).PowerSetting == BRIGHTNESS && (*setting).DataLength >= 4)
                .then(|| (&raw const (*setting).Data).cast::<u32>().read_unaligned())
        };
        let heard = HEARD.lock().unwrap_or_else(PoisonError::into_inner);
        if let (Some(level), Some(heard)) = (level, heard.as_ref()) {
            let _ = heard.send(level.min(100) as u8);
        }
    }
    0
}

/// Plugged in, and on battery saver: Windows keeps a brightness for each.
fn power() -> (u8, u8) {
    let mut power = SYSTEM_POWER_STATUS::default();
    let _ = unsafe { GetSystemPowerStatus(&mut power) };
    (power.ACLineStatus, power.SystemStatusFlag)
}

/// What was known: only a change made by hand is worth telling.
#[derive(Default)]
struct Known(Option<(u8, (u8, u8))>);

impl Known {
    fn is_told(&mut self, level: u8, power: (u8, u8)) -> bool {
        let before = self.0.replace((level, power));
        before.is_some_and(|(known, source)| known != level && source == power)
    }
}

/// Says each change of the brightness made by hand, until it is dropped. One at a time.
pub struct BrightnessWatch(HPOWERNOTIFY);

impl BrightnessWatch {
    /// `None` when Windows refuses.
    pub fn new(listener: impl Fn(u8) + Send + 'static) -> Option<Self> {
        let (send, levels) = channel();
        *HEARD.lock().unwrap_or_else(PoisonError::into_inner) = Some(send);
        // Ends with the sender.
        std::thread::spawn(move || {
            // Windows starts with the present one.
            let mut known = Known::default();
            let mut changed = None;
            loop {
                let next = match changed {
                    None => levels.recv().map_err(|_| RecvTimeoutError::Disconnected),
                    Some(_) => levels.recv_timeout(GLANCE),
                };
                match next {
                    Ok(level) if known.is_told(level, power()) => {
                        changed = Some((level, Instant::now()));
                    }
                    Ok(_) | Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => break,
                }
                // Windows shows its panel for the keys only, and not when it follows
                // the light of the room: then nobody asked for anything.
                if let Some((level, at)) = changed {
                    if has_level_panel() {
                        changed = None;
                        hide_level_panel();
                        listener(level);
                    } else if at.elapsed() > PANEL {
                        changed = None;
                    }
                }
            }
        });
        let recipient = DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS {
            Callback: Some(notified),
            Context: std::ptr::null_mut(),
        };
        let mut watch = std::ptr::null_mut();
        let answer = unsafe {
            PowerSettingRegisterNotification(
                &BRIGHTNESS,
                DEVICE_NOTIFY_CALLBACK,
                HANDLE((&raw const recipient).cast_mut().cast()),
                &mut watch,
            )
        };
        if answer != ERROR_SUCCESS {
            HEARD.lock().unwrap_or_else(PoisonError::into_inner).take();
            return None;
        }
        Some(Self(HPOWERNOTIFY(watch as isize)))
    }
}

impl Drop for BrightnessWatch {
    fn drop(&mut self) {
        let _ = unsafe { PowerSettingUnregisterNotification(self.0) };
        HEARD.lock().unwrap_or_else(PoisonError::into_inner).take();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_change_made_by_hand_is_told() {
        let (battery, plugged) = ((0, 0), (1, 0));
        let mut known = Known::default();
        assert!(!known.is_told(50, battery), "the present one");
        assert!(!known.is_told(50, battery), "nothing changed");
        assert!(known.is_told(60, battery));
        assert!(!known.is_told(90, plugged), "the charger changed it");
        assert!(known.is_told(80, plugged));
    }
}
