//! Batteries of this computer and of the devices connected to it, from UPower.

use std::collections::HashMap;
use std::fs;
use std::path::Path;

use lb_core::widgets::{Battery, DeviceKind, upower_kind};
use zbus::blocking::Connection;
use zbus::zvariant::{OwnedObjectPath, OwnedValue};

const SERVICE: &str = "org.freedesktop.UPower";

/// This computer first. Empty without any battery.
pub fn batteries() -> Vec<Battery> {
    let mut all = upower().unwrap_or_default();
    // Several batteries in one computer: the first one speaks for it.
    if let Some(at) = all.iter().position(|b| b.kind == DeviceKind::Computer) {
        let computer = all.remove(at);
        all.retain(|b| b.kind != DeviceKind::Computer);
        all.insert(0, computer);
    } else if let Some(computer) = from_kernel(Path::new("/sys/class/power_supply")) {
        all.insert(0, computer);
    }
    all
}

/// That of this computer.
pub fn computer_battery() -> Option<Battery> {
    from_kernel(Path::new("/sys/class/power_supply"))
}

fn upower() -> Option<Vec<Battery>> {
    let connection = Connection::system().ok()?;
    let paths: Vec<OwnedObjectPath> = connection
        .call_method(
            Some(SERVICE),
            "/org/freedesktop/UPower",
            Some(SERVICE),
            "EnumerateDevices",
            &(),
        )
        .ok()?
        .body()
        .deserialize()
        .ok()?;
    let read = |path: &OwnedObjectPath| device(&connection, path.as_str());
    Some(paths.iter().filter_map(read).collect())
}

fn device(connection: &Connection, path: &str) -> Option<Battery> {
    let mut about: HashMap<String, OwnedValue> = connection
        .call_method(
            Some(SERVICE),
            path,
            Some("org.freedesktop.DBus.Properties"),
            "GetAll",
            &("org.freedesktop.UPower.Device",),
        )
        .ok()?
        .body()
        .deserialize()
        .ok()?;
    fn take<T: TryFrom<OwnedValue>>(
        about: &mut HashMap<String, OwnedValue>,
        name: &str,
    ) -> Option<T> {
        T::try_from(about.remove(name)?).ok()
    }
    if take(&mut about, "IsPresent") == Some(false) {
        return None;
    }
    let kind = upower_kind(take(&mut about, "Type")?)?;
    // The battery of an uninterruptible supply or of the computer feeds it.
    let level: f64 = take(&mut about, "Percentage")?;
    let state: u32 = take(&mut about, "State").unwrap_or(0);
    Some(Battery {
        name: if kind == DeviceKind::Computer {
            String::new()
        } else {
            take(&mut about, "Model").unwrap_or_default()
        },
        kind,
        level: level.round().clamp(0.0, 100.0) as u8,
        // Charging, or about to.
        charging: matches!(state, 1 | 5),
    })
}

/// "Power saver" was chosen in the menu of the system.
pub fn battery_saver() -> bool {
    let profile = |service: &str, path: &str| -> Option<String> {
        let answer = Connection::system().ok()?.call_method(
            Some(service),
            path,
            Some("org.freedesktop.DBus.Properties"),
            "Get",
            &(service, "ActiveProfile"),
        );
        let value: OwnedValue = answer.ok()?.body().deserialize().ok()?;
        String::try_from(value).ok()
    };
    profile(
        "org.freedesktop.UPower.PowerProfiles",
        "/org/freedesktop/UPower/PowerProfiles",
    )
    // Its name before 2024.
    .or_else(|| profile("net.hadess.PowerProfiles", "/net/hadess/PowerProfiles"))
    .is_some_and(|profile| profile == "power-saver")
}

/// Without UPower, what the kernel says of the battery of the computer.
fn from_kernel(folder: &Path) -> Option<Battery> {
    let read = |path: &Path, name: &str| {
        fs::read_to_string(path.join(name))
            .map(|text| text.trim().to_string())
            .unwrap_or_default()
    };
    fs::read_dir(folder).ok()?.flatten().find_map(|entry| {
        let path = entry.path();
        // The other ones belong to a mouse, a keyboard…
        if read(&path, "type") != "Battery" || read(&path, "scope") == "Device" {
            return None;
        }
        Some(Battery {
            name: String::new(),
            kind: DeviceKind::Computer,
            level: read(&path, "capacity").parse::<u8>().ok()?.min(100),
            charging: read(&path, "status") == "Charging",
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_battery_of_the_kernel() {
        let folder = std::env::temp_dir().join(format!("lb-battery-{}", std::process::id()));
        let write = |device: &str, files: &[(&str, &str)]| {
            let device = folder.join(device);
            fs::create_dir_all(&device).unwrap();
            for (name, text) in files {
                fs::write(device.join(name), text).unwrap();
            }
        };
        assert_eq!(from_kernel(&folder), None);
        write("AC", &[("type", "Mains\n")]);
        write(
            "hidpp_battery_0",
            &[
                ("type", "Battery\n"),
                ("scope", "Device\n"),
                ("capacity", "12\n"),
            ],
        );
        assert_eq!(from_kernel(&folder), None);
        write(
            "BAT0",
            &[
                ("type", "Battery\n"),
                ("capacity", "81\n"),
                ("status", "Charging\n"),
            ],
        );
        let found = from_kernel(&folder).unwrap();
        fs::remove_dir_all(&folder).unwrap();
        assert_eq!((found.level, found.charging), (81, true));
        assert_eq!(found.kind, DeviceKind::Computer);
    }
}
