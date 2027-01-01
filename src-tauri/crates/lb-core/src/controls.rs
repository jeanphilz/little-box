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

/// Name of what is connected; `None` when nothing is.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Connected {
    pub wifi: Option<String>,
    pub bluetooth: Option<String>,
}

/// The Wi-Fi of the computer, and the network it is on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Wifi {
    pub on: bool,
    pub name: Option<String>,
}

impl Wifi {
    /// `on`: state of the radio, when the system tells it. Nothing for a computer
    /// without Wi-Fi.
    pub fn read(on: Option<bool>, name: Option<String>) -> Option<Self> {
        match (on, name) {
            // The network is still named for a moment after the radio is off.
            (Some(false), _) => Some(Self {
                on: false,
                name: None,
            }),
            (None, None) => None,
            (_, name) => Some(Self { on: true, name }),
        }
    }
}

/// Wi-Fi cards in `nmcli -t -f TYPE,CONNECTION device`: nothing without one, else
/// the name of the network, when there is one.
pub fn wifi_card(devices: &str) -> Option<Option<String>> {
    let cards = devices
        .lines()
        .filter_map(|line| line.strip_prefix("wifi:"));
    cards
        .map(|name| {
            let name = name.trim().replace("\\:", ":").replace("\\\\", "\\");
            (!name.is_empty() && name != "--").then_some(name)
        })
        .reduce(|known, next| known.or(next))
}

/// First device of `bluetoothctl devices`: "Device AA:BB:CC:DD:EE:FF Name".
pub fn first_device(devices: &str) -> Option<String> {
    devices
        .lines()
        .filter_map(|line| line.trim().strip_prefix("Device ")?.split_once(' '))
        .map(|(_, name)| name.trim().to_string())
        .find(|name| !name.is_empty())
}

/// Volume of the computer.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Sound {
    /// From 0 to 1.
    pub level: f32,
    pub muted: bool,
}

/// Keys of the volume.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VolumeKey {
    Raise,
    Lower,
    Mute,
}

impl VolumeKey {
    /// For `change`.
    pub fn command(self) -> &'static str {
        match self {
            Self::Raise => "raise",
            Self::Lower => "lower",
            Self::Mute => "mute",
        }
    }
}

/// What to do with the volume: `raise` and `lower` by the step of a key, `up`, `down`, `mute` (or the opposite), or `set`
/// with its level; nothing for anything else, which only reads it. Returns the level and whether it is muted.
pub fn change(sound: Sound, command: &str, level: Option<f32>) -> Option<Sound> {
    const STEP: f32 = 0.1;
    /// As Windows does.
    const KEY: f32 = 0.02;
    let level = match command {
        "up" => sound.level + STEP,
        "down" => sound.level - STEP,
        "raise" => sound.level + KEY,
        "lower" => sound.level - KEY,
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
    fn a_computer_without_wifi_says_nothing() {
        let home = || Some("Home".to_string());
        let wifi = |on, name| Some(Wifi { on, name });
        assert_eq!(Wifi::read(None, None), None);
        assert_eq!(Wifi::read(Some(false), home()), wifi(false, None));
        assert_eq!(Wifi::read(Some(true), None), wifi(true, None));
        assert_eq!(Wifi::read(None, home()), wifi(true, home()));
    }

    #[test]
    fn the_wifi_card_is_found_among_the_others() {
        assert_eq!(wifi_card("ethernet:Wired\nloopback:lo\n"), None);
        assert_eq!(wifi_card("wifi-p2p:\nethernet:\n"), None);
        assert_eq!(wifi_card("wifi:\nwifi-p2p:\n"), Some(None));
        assert_eq!(
            wifi_card("wifi:\nethernet:Wired\nwifi:Caf\u{e9}\\: 5G\n"),
            Some(Some("Caf\u{e9}: 5G".into()))
        );
    }

    #[test]
    fn the_volume_stays_in_its_bounds() {
        assert_eq!(change(HALF, "up", None).unwrap().level, 0.6);
        assert_eq!(change(HALF, "down", None).unwrap().level, 0.4);
        assert_eq!(change(HALF, "raise", None).unwrap().level, 0.52);
        assert_eq!(change(HALF, "lower", None).unwrap().level, 0.48);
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
    fn the_device_that_is_connected_is_named() {
        let devices = "Device AA:BB:CC:DD:EE:02 My headphones\nDevice AA:BB:CC:DD:EE:01 Mouse\n";
        assert_eq!(first_device(devices).as_deref(), Some("My headphones"));
        assert_eq!(first_device("No default controller available"), None);
    }

    #[test]
    fn pactl_is_read() {
        let volume = "Volume: front-left: 26214 /  40% / -23.88 dB,   front-right: 26214 /  40%";
        let sound = parse_pactl(volume, "Mute: yes\n").unwrap();
        assert_eq!((sound.level, sound.muted), (0.4, true));
        assert!(parse_pactl("Failure: No such entity", "").is_none());
    }
}
