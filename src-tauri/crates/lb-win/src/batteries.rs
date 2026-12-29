//! Batteries of this computer and of the Bluetooth devices connected to it, as
//! Windows shows them in its settings.

use std::collections::BTreeMap;

use lb_core::widgets::{Battery, DeviceKind, bluetooth_address};
use windows::Win32::Devices::DeviceAndDriverInstallation::{
    CM_GETIDLIST_FILTER_ENUMERATOR, CM_GETIDLIST_FILTER_PRESENT, CM_Get_DevNode_PropertyW,
    CM_Get_Device_ID_List_SizeW, CM_Get_Device_ID_ListW, CM_LOCATE_DEVNODE_NORMAL,
    CM_Locate_DevNodeW, CR_SUCCESS,
};
use windows::Win32::Devices::Properties::DEVPROPTYPE;
use windows::Win32::Foundation::DEVPROPKEY;
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::core::{GUID, HSTRING, PCWSTR};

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

/// The battery saver of Windows is on, by hand or because the battery is low.
pub fn battery_saver() -> bool {
    let mut power = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut power) }.is_ok() && power.SystemStatusFlag == 1
}
