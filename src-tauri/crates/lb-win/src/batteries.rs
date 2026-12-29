//! Batteries of this computer and of the Bluetooth devices connected to it, as
//! Windows shows them in its settings.

use std::collections::BTreeMap;
use std::ffi::c_void;
use std::sync::Once;
use std::sync::atomic::{AtomicI32, Ordering};

use lb_core::widgets::{Battery, DeviceKind, bluetooth_address};
use windows::Win32::Devices::DeviceAndDriverInstallation::{
    CM_GETIDLIST_FILTER_ENUMERATOR, CM_GETIDLIST_FILTER_PRESENT, CM_Get_DevNode_PropertyW,
    CM_Get_Device_ID_List_SizeW, CM_Get_Device_ID_ListW, CM_LOCATE_DEVNODE_NORMAL,
    CM_Locate_DevNodeW, CR_SUCCESS,
};
use windows::Win32::Devices::Properties::DEVPROPTYPE;
use windows::Win32::Foundation::{DEVPROPKEY, HLOCAL, LocalFree};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::System::Power::{
    EFFECTIVE_POWER_MODE, EFFECTIVE_POWER_MODE_V2, EffectivePowerModeBatterySaver,
    EffectivePowerModeBetterBattery, GetSystemPowerStatus, PowerGetActiveScheme,
    PowerReadACValueIndex, SYSTEM_POWER_STATUS,
};
use windows::core::{GUID, HRESULT, HSTRING, PCWSTR, s, w};

const fn key(group: u128, pid: u32) -> DEVPROPKEY {
    DEVPROPKEY {
        fmtid: GUID::from_u128(group),
        pid,
    }
}

const NAME: DEVPROPKEY = key(0xa45c254e_df1c_4efd_8020_67d146a850e0, 14);
const LEVEL: DEVPROPKEY = key(0x104ea319_6ee2_4701_bd47_8ddbf425bbe5, 2);
const CONNECTED: DEVPROPKEY = key(0x83da6326_97a6_4088_9453_a1923f573b29, 15);
const CLASS: DEVPROPKEY = key(0x2bd67d8b_8beb_48d5_87e0_6cda3428040a, 10);

/// Identifiers of the devices present behind `enumerator`.
fn identifiers(enumerator: &str) -> Vec<String> {
    let filter = HSTRING::from(enumerator);
    let flags = CM_GETIDLIST_FILTER_ENUMERATOR | CM_GETIDLIST_FILTER_PRESENT;
    let mut length = 0u32;
    unsafe {
        if CM_Get_Device_ID_List_SizeW(&mut length, &filter, flags) != CR_SUCCESS || length < 2 {
            return Vec::new();
        }
        let mut list = vec![0u16; length as usize];
        if CM_Get_Device_ID_ListW(&filter, &mut list, flags) != CR_SUCCESS {
            return Vec::new();
        }
        list.split(|unit| *unit == 0)
            .filter(|id| !id.is_empty())
            .map(String::from_utf16_lossy)
            .collect()
    }
}

fn property(node: u32, key: &DEVPROPKEY) -> Option<Vec<u8>> {
    let mut kind = DEVPROPTYPE::default();
    let mut buffer = [0u8; 512];
    let mut size = buffer.len() as u32;
    let read = unsafe {
        CM_Get_DevNode_PropertyW(
            node,
            key,
            &mut kind,
            Some(buffer.as_mut_ptr()),
            &mut size,
            0,
        )
    };
    (read == CR_SUCCESS).then(|| buffer[..size as usize].to_vec())
}

fn text(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .take_while(|unit| *unit != 0)
        .collect();
    String::from_utf16_lossy(&units)
}

#[derive(Default)]
struct Device {
    name: String,
    level: Option<u8>,
    connected: bool,
    class: Option<u32>,
}

/// Paired Bluetooth devices: address, name, and whether it is connected.
pub(crate) fn paired() -> Vec<(String, String, bool)> {
    devices()
        .into_iter()
        .filter(|(_, device)| !device.name.is_empty())
        .map(|(address, device)| (address, device.name, device.connected))
        .collect()
}

fn devices() -> BTreeMap<String, Device> {
    // The parts of one device: its name is on one, its battery often on another.
    let mut devices: BTreeMap<String, Device> = BTreeMap::new();
    for id in ["BTHENUM", "BTHLE", "BTHLEDEVICE"]
        .into_iter()
        .flat_map(identifiers)
    {
        let Some(address) = bluetooth_address(&id) else {
            continue;
        };
        let mut node = 0u32;
        let path = HSTRING::from(id.as_str());
        let found = unsafe {
            CM_Locate_DevNodeW(&mut node, PCWSTR(path.as_ptr()), CM_LOCATE_DEVNODE_NORMAL)
        };
        if found != CR_SUCCESS {
            continue;
        }
        let device = devices.entry(address).or_default();
        if let Some(level) = property(node, &LEVEL).and_then(|bytes| bytes.first().copied()) {
            device.level = Some(level);
        }
        if id.to_uppercase().contains(r"\DEV_") {
            device.name = property(node, &NAME)
                .map(|bytes| text(&bytes))
                .unwrap_or_default();
            device.connected |= property(node, &CONNECTED)
                .and_then(|bytes| bytes.first().copied())
                .is_some_and(|value| value != 0);
            device.class = property(node, &CLASS)
                .and_then(|bytes| bytes.try_into().ok())
                .map(u32::from_le_bytes);
        }
    }
    devices
}

fn bluetooth() -> Vec<Battery> {
    devices()
        .into_values()
        .filter(|device| device.connected && !device.name.is_empty())
        .filter_map(|device| {
            Some(Battery {
                level: device.level.filter(|level| *level <= 100)?,
                kind: DeviceKind::guess(device.class, &device.name),
                name: device.name,
                charging: false,
            })
        })
        .collect()
}

/// That of this computer. Read at once, unlike those of the devices.
pub fn computer_battery() -> Option<Battery> {
    let mut power = SYSTEM_POWER_STATUS::default();
    let read = unsafe { GetSystemPowerStatus(&mut power) }.is_ok();
    // 128: no battery; 255: unknown.
    let known = read && power.BatteryFlag & 128 == 0 && power.BatteryLifePercent <= 100;
    known.then(|| Battery {
        name: String::new(),
        kind: DeviceKind::Computer,
        level: power.BatteryLifePercent,
        charging: power.ACLineStatus == 1,
    })
}

/// This computer first. Empty without any battery.
pub fn batteries() -> Vec<Battery> {
    computer_battery().into_iter().chain(bluetooth()).collect()
}

/// The computer is asked to do little: the battery saver of Windows, its most
/// economical power mode, or a power plan of that kind, which is what the silent
/// mode of several brands chooses.
pub fn battery_saver() -> bool {
    let mut power = SYSTEM_POWER_STATUS::default();
    let saver = unsafe { GetSystemPowerStatus(&mut power) }.is_ok() && power.SystemStatusFlag == 1;
    saver || is_economical(power_mode()) || plan_kind() == Some(POWER_SAVER)
}

fn is_economical(mode: i32) -> bool {
    [
        EffectivePowerModeBatterySaver,
        EffectivePowerModeBetterBattery,
    ]
    .contains(&EFFECTIVE_POWER_MODE(mode))
}

const UNKNOWN: i32 = -1;

/// The power mode of the settings of Windows, that tells by itself when it
/// changes. Unknown before Windows 10 1809, that does not have the function.
fn power_mode() -> i32 {
    static MODE: AtomicI32 = AtomicI32::new(UNKNOWN);
    static ASKED: Once = Once::new();
    type Callback = unsafe extern "system" fn(EFFECTIVE_POWER_MODE, *const c_void);
    type Register =
        unsafe extern "system" fn(u32, Callback, *const c_void, *mut *mut c_void) -> HRESULT;
    unsafe extern "system" fn changed(mode: EFFECTIVE_POWER_MODE, _: *const c_void) {
        MODE.store(mode.0, Ordering::Release);
    }
    ASKED.call_once(|| unsafe {
        let Ok(library) = LoadLibraryW(w!("powrprof.dll")) else {
            return;
        };
        let name = s!("PowerRegisterForEffectivePowerModeNotifications");
        let Some(register) = GetProcAddress(library, name) else {
            return;
        };
        let register: Register = std::mem::transmute(register);
        // Kept for as long as the application runs.
        let mut handle = std::ptr::null_mut();
        let asked = register(
            EFFECTIVE_POWER_MODE_V2,
            changed,
            std::ptr::null(),
            &mut handle,
        );
        if asked.is_err() {
            eprintln!("Power mode: {asked:?}");
        }
    });
    MODE.load(Ordering::Acquire)
}

const POWER_SAVER: u32 = 0;
const NO_GROUP: GUID = GUID::from_u128(0xfea3413e_7e05_4911_9a71_700331f1c294);
const PLAN_KIND: GUID = GUID::from_u128(0x245d8541_3943_4422_b025_13a784f679b7);

/// Kind of the active power plan: 0 saves power, 1 is fast, 2 is balanced.
fn plan_kind() -> Option<u32> {
    unsafe {
        let mut plan: *mut GUID = std::ptr::null_mut();
        PowerGetActiveScheme(None, &mut plan).ok().ok()?;
        let mut kind = u32::MAX;
        let read = PowerReadACValueIndex(
            None,
            Some(plan),
            Some(&NO_GROUP),
            Some(&PLAN_KIND),
            &mut kind,
        );
        LocalFree(Some(HLOCAL(plan.cast())));
        read.ok().ok()?;
        Some(kind)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_economical_modes_are_calm() {
        let calm: Vec<i32> = (-1..=6).filter(|&mode| is_economical(mode)).collect();
        assert_eq!(calm, [0, 1]);
    }

    /// Reads this computer: `cargo test -p lb-win power -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn power_of_this_computer() {
        power_mode();
        std::thread::sleep(std::time::Duration::from_millis(300));
        println!(
            "mode {}, plan {:?}, calm {}",
            power_mode(),
            plan_kind(),
            battery_saver()
        );
        assert_ne!(power_mode(), UNKNOWN);
    }
}
