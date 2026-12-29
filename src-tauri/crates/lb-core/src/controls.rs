//! What the launcher switches on the computer itself: its radios and its sound.

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Radio {
    Wifi,
    Bluetooth,
}

impl Radio {
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "wifi" => Some(Self::Wifi),
            "bluetooth" => Some(Self::Bluetooth),
            _ => None,
        }
    }
}

/// `None`: the computer does not have it, or does not let it be switched.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Radios {
    pub wifi: Option<bool>,
    pub bluetooth: Option<bool>,
}

/// A Wi-Fi network in reach, or a Bluetooth device already paired.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Link {
    /// What the system calls it: its name for a network, its address for a device.
    pub id: String,
    pub name: String,
    pub connected: bool,
    /// little-box can connect it. Otherwise the system has to: it asks for the
    /// password, that little-box never sees.
    pub ready: bool,
    /// From 0 to 100, for a network.
    pub signal: Option<u8>,
    pub secure: bool,
}

/// Whether the system lets little-box list the networks around. They tell where
/// the computer is: Windows protects them as it protects the location.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Access {
    Ready,
    /// The system will ask as soon as they are read.
    Ask,
    Denied,
}

/// Name of what is connected; `None` when nothing is.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Connected {
    pub wifi: Option<String>,
    pub bluetooth: Option<String>,
}

/// One line for each name, the connected one first, then the strongest.
pub fn tidy_links(mut links: Vec<Link>) -> Vec<Link> {
    links.retain(|link| !link.name.trim().is_empty());
    links.sort_by(|a, b| {
        (b.connected, b.ready, b.signal)
            .cmp(&(a.connected, a.ready, a.signal))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    let mut seen = std::collections::HashSet::new();
    links.retain(|link| seen.insert(link.id.clone()));
    links
}

/// Fields of a line of `nmcli -t`: a colon inside one is written `\:`.
fn nmcli_fields(line: &str) -> Vec<String> {
    let mut fields = vec![String::new()];
    let mut letters = line.chars();
    while let Some(letter) = letters.next() {
        match letter {
            ':' => fields.push(String::new()),
            '\\' => fields.last_mut().unwrap().extend(letters.next()),
            other => fields.last_mut().unwrap().push(other),
        }
    }
    fields
}

/// Networks from `nmcli -t -f IN-USE,SIGNAL,SECURITY,SSID device wifi list`, and
/// the names of the connections that NetworkManager keeps.
pub fn parse_nmcli(networks: &str, known: &str) -> Vec<Link> {
    let known: Vec<String> = known
        .lines()
        .filter_map(|line| nmcli_fields(line).into_iter().next())
        .collect();
    let links = networks.lines().filter_map(|line| {
        let [used, signal, security, name] = nmcli_fields(line).try_into().ok()?;
        let secure = !security.is_empty() && security != "--";
        Some(Link {
            connected: used == "*",
            ready: !secure || known.contains(&name),
            signal: signal.parse().ok(),
            secure,
            id: name.clone(),
            name,
        })
    });
    tidy_links(links.collect())
}

/// Devices from `bluetoothctl devices`: "Device AA:BB:CC:DD:EE:FF Name".
pub fn parse_bluetoothctl(paired: &str, connected: &str) -> Vec<Link> {
    let read = |text: &str| -> Vec<(String, String)> {
        text.lines()
            .filter_map(|line| line.trim().strip_prefix("Device ")?.split_once(' '))
            .map(|(address, name)| (address.to_string(), name.to_string()))
            .collect()
    };
    let connected = read(connected);
    let links = read(paired).into_iter().map(|(id, name)| Link {
        connected: connected.iter().any(|(other, _)| *other == id),
        ready: true,
        id,
        name,
        ..Link::default()
    });
    tidy_links(links.collect())
}

/// Volume of the computer.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Sound {
    /// From 0 to 1.
    pub level: f32,
    pub muted: bool,
}

/// What to do with the volume: `up`, `down`, `mute` (or the opposite), or `set`
/// with its level; nothing for anything else, which only reads it. Returns the level and whether it is muted.
pub fn change(sound: Sound, command: &str, level: Option<f32>) -> Option<Sound> {
    const STEP: f32 = 0.1;
    let level = match command {
        "up" => sound.level + STEP,
        "down" => sound.level - STEP,
        "mute" => {
            return Some(Sound {
                muted: !sound.muted,
                ..sound
            });
        }
        "set" => level.filter(|level| level.is_finite())?,
        _ => return None,
    };
    // Rounded: ten steps up and ten down come back to the same place.
    let level = (level.clamp(0.0, 1.0) * 100.0).round() / 100.0;
    Some(Sound {
        level,
        muted: level == 0.0,
    })
}

/// Volume and mute from the answers of `pactl` in English.
pub fn parse_pactl(volume: &str, mute: &str) -> Option<Sound> {
    let percent = volume
        .split_whitespace()
        .find_map(|word| word.strip_suffix('%')?.parse::<f32>().ok())?;
    Some(Sound {
        level: (percent / 100.0).clamp(0.0, 1.0),
        muted: mute.trim_end().ends_with("yes"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const HALF: Sound = Sound {
        level: 0.5,
        muted: false,
    };

    #[test]
    fn the_volume_stays_in_its_bounds() {
        assert_eq!(change(HALF, "up", None).unwrap().level, 0.6);
        assert_eq!(change(HALF, "down", None).unwrap().level, 0.4);
        let loud = Sound {
            level: 0.97,
            ..HALF
        };
        assert_eq!(change(loud, "up", None).unwrap().level, 1.0);
        assert_eq!(change(HALF, "set", Some(7.0)).unwrap().level, 1.0);
        assert!(change(HALF, "set", Some(f32::NAN)).is_none());
        assert!(change(HALF, "louder", None).is_none());
    }

    #[test]
    fn a_change_of_level_is_heard() {
        let quiet = Sound {
            muted: true,
            ..HALF
        };
        assert!(!change(quiet, "up", None).unwrap().muted);
        assert!(change(HALF, "mute", None).unwrap().muted);
        assert_eq!(change(quiet, "mute", None).unwrap(), HALF);
        assert!(change(HALF, "set", Some(0.0)).unwrap().muted);
    }

    #[test]
    fn networks_are_read_once_each_with_the_connected_one_first() {
        let networks =
            "*:62:WPA2:Home\n :90:WPA2:Caf\\:e\n :40:WPA2:Home\n :70::Open\n :99:WPA2:\n";
        let links = parse_nmcli(networks, "Home:802-11-wireless\nlo:loopback\n");
        let names: Vec<_> = links.iter().map(|link| link.name.as_str()).collect();
        assert_eq!(names, ["Home", "Open", "Caf:e"]);
        assert!(links[0].connected && links[0].ready && links[0].signal == Some(62));
        assert!(links[1].ready && !links[1].secure);
        // Its password is not known: the system asks for it.
        assert!(!links[2].ready);
    }

    #[test]
    fn devices_are_read_with_their_state() {
        let links = parse_bluetoothctl(
            "Device AA:BB:CC:DD:EE:01 Mouse\nDevice AA:BB:CC:DD:EE:02 My headphones\n",
            "Device AA:BB:CC:DD:EE:02 My headphones\n",
        );
        assert_eq!(links[0].name, "My headphones");
        assert!(links[0].connected && !links[1].connected);
        assert_eq!(links[1].id, "AA:BB:CC:DD:EE:01");
        assert!(parse_bluetoothctl("No default controller available", "").is_empty());
    }

    #[test]
    fn pactl_is_read() {
        let volume = "Volume: front-left: 26214 /  40% / -23.88 dB,   front-right: 26214 /  40%";
        let sound = parse_pactl(volume, "Mute: yes\n").unwrap();
        assert_eq!((sound.level, sound.muted), (0.4, true));
        assert!(parse_pactl("Failure: No such entity", "").is_none());
    }
}
