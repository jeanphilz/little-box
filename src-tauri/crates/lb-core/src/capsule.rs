//! The capsule: what happens on the computer, told for a moment in a corner of
//! the screen. Its settings, and what is worth telling.

use serde::{Deserialize, Serialize};

use crate::notice::Notice;

/// What it can tell, each one with its switch.
pub const ACTIVITIES: [&str; 11] = [
    "notice", "volume", "light", "charge", "low", "device", "wifi", "shot", "download", "timer",
    "music",
];

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Corner {
    TopLeft,
    TopCenter,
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
    /// Heard when the charger is plugged in.
    pub sound: bool,
    /// It can grow into the screen saver.
    pub saver: bool,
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
            saver: true,
            without: Vec::new(),
        }
    }
}

impl CapsuleConfig {
    /// Left free above it, in pixels of the page: the buttons of the windows are there.
    pub fn bar(&self) -> f64 {
        match self.corner {
            Corner::TopLeft | Corner::TopRight if self.front => TITLE_BAR,
            _ => 0.0,
        }
    }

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

/// Height of a title bar.
const TITLE_BAR: f64 = 38.0;
/// Length of the edge that opens the capsule, in pixels of the page.
const EDGE: f64 = 110.0;
/// Not wider than the capsule: the tabs of the windows are beside it.
const TOP_EDGE: f64 = 260.0;

/// The pointer is against the edge of the screen, where the capsule is: beside
/// a corner, above the middle. `free`: left, top, width and height of the screen
/// without the taskbar. All in pixels of the desktop.
pub fn is_against(
    config: &CapsuleConfig,
    free: (i32, i32, u32, u32),
    scale: f64,
    (x, y): (i32, i32),
) -> bool {
    let (left, top, width, height) = free;
    let (x, y) = (x - left, y - top);
    let (width, height) = (width as i32, height as i32);
    if x < 0 || y < 0 || x >= width || y >= height {
        return false;
    }
    let from = |distance: i32| f64::from(distance) / scale;
    let beside = match config.corner {
        Corner::TopCenter => {
            return y < 2 && from((x - width / 2).abs()) <= TOP_EDGE / 2.0;
        }
        Corner::TopLeft | Corner::BottomLeft => x < 2,
        Corner::TopRight | Corner::BottomRight => x >= width - 2,
    };
    let along = match config.corner {
        Corner::BottomLeft | Corner::BottomRight => from(height - 1 - y),
        _ => from(y) - config.bar(),
    };
    beside && (0.0..=EDGE).contains(&along)
}

/// What the edge of the screen does with the capsule.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Pull {
    /// It starts to come out.
    Start,
    /// It goes back: the pointer did not stay.
    Back,
    Open,
}

/// The pointer has to stay against the edge: passing by opens nothing.
#[derive(Debug, Default)]
pub struct Edge {
    /// Since when, in milliseconds.
    since: Option<u64>,
    pulling: bool,
    /// Opened, or a button was pressed: the pointer first has to leave the edge.
    spent: bool,
}

impl Edge {
    /// Before anything moves, then until it opens.
    const PASSING: u64 = 120;
    pub const HELD: u64 = 420;

    pub fn look(&mut self, against: bool, pressed: bool, now: u64) -> Option<Pull> {
        if !against || pressed {
            self.since = None;
            self.spent = against;
            return std::mem::take(&mut self.pulling).then_some(Pull::Back);
        }
        if self.spent {
            return None;
        }
        let held = now.saturating_sub(*self.since.get_or_insert(now));
        if held >= Self::HELD {
            *self = Self {
                spent: true,
                ..Self::default()
            };
            return Some(Pull::Open);
        }
        (held >= Self::PASSING && !std::mem::replace(&mut self.pulling, true))
            .then_some(Pull::Start)
    }

    /// The pointer is there: it is looked at more often.
    pub fn is_watched(&self) -> bool {
        self.since.is_some()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum News {
    Charging {
        level: u8,
    },
    Unplugged {
        level: u8,
    },
    Full,
    Low {
        level: u8,
    },
    Device {
        name: String,
        level: Option<u8>,
    },
    Gone {
        name: String,
    },
    Wifi {
        name: String,
    },
    Offline,
    Shot {
        name: String,
    },
    Downloaded {
        name: String,
    },
    Music,
    /// A notification of another application.
    Notice(Notice),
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
            Self::Notice(_) => "notice",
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

    const SCREEN: (i32, i32, u32, u32) = (0, 0, 1920, 1040);

    #[test]
    fn each_place_has_its_edge() {
        let against = |corner, front, at| {
            let config = CapsuleConfig {
                corner,
                front,
                ..Default::default()
            };
            is_against(&config, SCREEN, 1.0, at)
        };
        assert!(against(Corner::TopRight, true, (1919, 60)));
        // The button that closes a window is there.
        assert!(!against(Corner::TopRight, true, (1919, 10)));
        assert!(against(Corner::TopRight, false, (1919, 10)));
        assert!(!against(Corner::TopRight, true, (1900, 60)));
        assert!(!against(Corner::TopRight, true, (1919, 400)));
        assert!(against(Corner::TopLeft, true, (0, 60)));
        assert!(against(Corner::BottomLeft, true, (0, 1039)));
        assert!(against(Corner::BottomRight, true, (1919, 1000)));
        assert!(against(Corner::TopCenter, true, (960, 0)));
        assert!(!against(Corner::TopCenter, true, (400, 0)));
        assert!(!against(Corner::TopCenter, true, (960, 20)));
        // Another screen.
        assert!(!against(Corner::TopRight, true, (1920, 60)));
    }

    #[test]
    fn the_edge_opens_only_when_the_pointer_stays() {
        let mut edge = Edge::default();
        assert_eq!(edge.look(true, false, 0), None);
        assert_eq!(edge.look(false, false, 50), None);
        assert_eq!(edge.look(true, false, 1000), None);
        assert_eq!(edge.look(true, false, 1130), Some(Pull::Start));
        assert_eq!(edge.look(true, false, 1300), None);
        assert_eq!(edge.look(false, false, 1310), Some(Pull::Back));
        assert_eq!(edge.look(true, false, 2000), None);
        assert_eq!(edge.look(true, false, 2200), Some(Pull::Start));
        assert_eq!(edge.look(true, false, 2520), Some(Pull::Open));
        // Once, until the pointer leaves the edge.
        assert_eq!(edge.look(true, false, 9000), None);
        assert_eq!(edge.look(false, false, 9010), None);
        assert_eq!(edge.look(true, false, 9100), None);
        assert_eq!(edge.look(true, false, 9300), Some(Pull::Start));
    }

    #[test]
    fn a_pressed_button_is_not_a_call() {
        let mut edge = Edge::default();
        edge.look(true, false, 0);
        assert_eq!(edge.look(true, false, 200), Some(Pull::Start));
        assert_eq!(edge.look(true, true, 300), Some(Pull::Back));
        assert_eq!(edge.look(true, false, 5000), None);
        assert_eq!(edge.look(true, false, 9000), None);
    }

    #[test]
    fn settings_with_the_small_player_are_still_read() {
        let old = r#"{"enabled":true,"player":{"enabled":true,"place":[4,5]},"capsule":{"enabled":true,"corner":"bottom-left"}}"#;
        let read: crate::widgets::WidgetsConfig = serde_json::from_str(old).unwrap();
        assert!(read.enabled && read.capsule.enabled);
        assert_eq!(read.capsule.corner, Corner::BottomLeft);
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
