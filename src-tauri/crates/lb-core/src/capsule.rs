//! The capsule: what happens on the computer, told for a moment in a corner of
//! the screen. Its settings, and what is worth telling.

use serde::{Deserialize, Serialize};

/// What it can tell, each one with its switch.
pub const ACTIVITIES: [&str; 8] = [
    "charge", "low", "device", "wifi", "shot", "download", "timer", "music",
];

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Corner {
    TopLeft,
    #[default]
    TopRight,
    BottomLeft,
    BottomRight,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct CapsuleConfig {
    pub enabled: bool,
    pub corner: Corner,
    /// Above the windows, rather than on the desktop behind them.
    pub front: bool,
    /// Always there, rather than only when something happens.
    pub stays: bool,
    /// Heard when the charger is plugged in or out.
    pub sound: bool,
    /// Those of `ACTIVITIES` that are not told.
    pub without: Vec<String>,
}

impl Default for CapsuleConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            corner: Corner::default(),
            front: true,
            stays: false,
            sound: true,
            without: Vec::new(),
        }
    }
}

impl CapsuleConfig {
    pub fn tells(&self, activity: &str) -> bool {
        !self.without.iter().any(|name| name == activity)
    }

    pub fn sanitize(&mut self) {
        let given = std::mem::take(&mut self.without);
        self.without = ACTIVITIES
            .into_iter()
            .filter(|name| given.iter().any(|given| given == name))
            .map(String::from)
            .collect();
    }
}

/// The player that stays above the windows.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PlayerConfig {
    pub enabled: bool,
    /// Its corner, in pixels of the desktop. Absent until it is moved.
    pub place: Option<(i32, i32)>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum News {
    Charging { level: u8 },
    Unplugged { level: u8 },
    Full,
    Low { level: u8 },
    Device { name: String, level: Option<u8> },
    Gone { name: String },
    Wifi { name: String },
    Offline,
    Shot { name: String },
    Downloaded { name: String },
    Music,
}

impl News {
    /// Its switch, among `ACTIVITIES`.
    pub fn activity(&self) -> &'static str {
        match self {
            Self::Charging { .. } | Self::Unplugged { .. } | Self::Full => "charge",
            Self::Low { .. } => "low",
            Self::Device { .. } | Self::Gone { .. } => "device",
            Self::Wifi { .. } | Self::Offline => "wifi",
            Self::Shot { .. } => "shot",
            Self::Downloaded { .. } => "download",
            Self::Music => "music",
        }
    }
}

/// The battery is said to be low when it goes under one of these levels.
const LOW: [u8; 2] = [20, 10];

/// What was seen last: nothing is told before a first look.
#[derive(Debug, Default)]
pub struct Watch {
    power: Option<(u8, bool)>,
    full: bool,
    devices: Option<Vec<(String, Option<u8>)>>,
    wifi: Option<Option<String>>,
    /// Looks without a network: one alone happens between two access points.
    lost: u8,
}

impl Watch {
    /// After a sleep, the changes are not news.
    pub fn forget(&mut self) {
        *self = Self::default();
    }

    /// `now`: level, and whether the charger is plugged in.
    pub fn power(&mut self, now: Option<(u8, bool)>) -> Option<News> {
        let before = std::mem::replace(&mut self.power, now);
        let ((level, plugged), Some((was, before))) = (now?, before) else {
            self.full = now.is_some_and(|(level, _)| level >= 100);
            return None;
        };
        if plugged != before {
            self.full = level >= 100;
            return Some(if plugged {
                News::Charging { level }
            } else {
                News::Unplugged { level }
            });
        }
        if plugged && level >= 100 && !std::mem::replace(&mut self.full, true) {
            return Some(News::Full);
        }
        let under = LOW.iter().any(|&limit| level <= limit && was > limit);
        (!plugged && under).then_some(News::Low { level })
    }

    /// `now`: the Bluetooth devices connected, with their battery when it is known.
    pub fn devices(&mut self, now: Vec<(String, Option<u8>)>) -> Vec<News> {
        let before = self.devices.replace(now.clone());
        let Some(before) = before else {
            return Vec::new();
        };
        let has = |list: &[(String, Option<u8>)], name: &str| list.iter().any(|(n, _)| n == name);
        let new = now
            .iter()
            .filter(|(name, _)| !has(&before, name))
            .map(|(name, level)| News::Device {
                name: name.clone(),
                level: *level,
            });
        let gone = before
            .iter()
            .filter(|(name, _)| !has(&now, name))
            .map(|(name, _)| News::Gone { name: name.clone() });
        new.chain(gone).collect()
    }

    /// `now`: name of the Wi-Fi network.
    pub fn wifi(&mut self, now: Option<String>) -> Option<News> {
        let Some(before) = &self.wifi else {
            self.wifi = Some(now);
            return None;
        };
        if *before == now {
            self.lost = 0;
            return None;
        }
        if now.is_none() {
            self.lost += 1;
            if self.lost < 2 {
                return None;
            }
        }
        self.lost = 0;
        self.wifi = Some(now.clone());
        Some(now.map_or(News::Offline, |name| News::Wifi { name }))
    }
}

/// What browsers call a file until it is all there.
pub fn is_partial(name: &str) -> bool {
    let name = name.to_lowercase();
    [
        ".crdownload",
        ".part",
        ".partial",
        ".download",
        ".opdownload",
    ]
    .iter()
    .any(|end| name.ends_with(end))
}

/// The name of the file to come, when the browser already gives it.
pub fn partial_name(name: &str) -> &str {
    let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    // "Unconfirmed 123456", or letters drawn by lot.
    if stem.contains('.') { stem } else { "" }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_battery_is_told_when_it_changes_side() {
        let mut watch = Watch::default();
        assert_eq!(watch.power(Some((21, false))), None);
        assert_eq!(
            watch.power(Some((20, false))),
            Some(News::Low { level: 20 })
        );
        assert_eq!(watch.power(Some((19, false))), None);
        assert_eq!(
            watch.power(Some((19, true))),
            Some(News::Charging { level: 19 })
        );
        assert_eq!(watch.power(Some((10, true))), None);
        assert_eq!(watch.power(Some((100, true))), Some(News::Full));
        assert_eq!(watch.power(Some((100, true))), None);
        assert_eq!(
            watch.power(Some((100, false))),
            Some(News::Unplugged { level: 100 })
        );
        // Without a battery there is nothing to tell.
        assert_eq!(watch.power(None), None);
    }

    #[test]
    fn devices_come_and_go_after_a_first_look() {
        let mut watch = Watch::default();
        let mouse = ("Mouse".to_string(), None);
        let buds = ("Buds".to_string(), Some(80));
        assert!(watch.devices(vec![mouse.clone()]).is_empty());
        let news = watch.devices(vec![buds]);
        assert_eq!(
            news,
            [
                News::Device {
                    name: "Buds".into(),
                    level: Some(80)
                },
                News::Gone { name: mouse.0 }
            ]
        );
    }

    #[test]
    fn a_short_cut_of_the_network_is_not_told() {
        let mut watch = Watch::default();
        let home = || Some("Home".to_string());
        assert_eq!(watch.wifi(home()), None);
        assert_eq!(watch.wifi(None), None);
        assert_eq!(watch.wifi(home()), None);
        assert_eq!(watch.wifi(None), None);
        assert_eq!(watch.wifi(None), Some(News::Offline));
        assert_eq!(watch.wifi(None), None);
        assert_eq!(
            watch.wifi(home()),
            Some(News::Wifi {
                name: "Home".into()
            })
        );
    }

    #[test]
    fn unfinished_files_are_known_by_their_name() {
        assert!(is_partial("Unconfirmed 12.crdownload") && is_partial("a.zip.part"));
        assert!(!is_partial("a.zip"));
        assert_eq!(partial_name("a.zip.part"), "a.zip");
        assert_eq!(partial_name("Unconfirmed 12.crdownload"), "");
    }

    #[test]
    fn only_known_activities_can_be_left_out() {
        let mut config = CapsuleConfig {
            without: vec!["wifi".into(), "nothing".into(), "wifi".into()],
            ..Default::default()
        };
        config.sanitize();
        assert_eq!(config.without, ["wifi"]);
        assert!(!config.tells("wifi") && config.tells("low"));
    }
}
