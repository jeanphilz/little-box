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
    fn pactl_is_read() {
        let volume = "Volume: front-left: 26214 /  40% / -23.88 dB,   front-right: 26214 /  40%";
        let sound = parse_pactl(volume, "Mute: yes\n").unwrap();
        assert_eq!((sound.level, sound.muted), (0.4, true));
        assert!(parse_pactl("Failure: No such entity", "").is_none());
    }
}
