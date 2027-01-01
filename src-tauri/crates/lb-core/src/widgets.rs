//! Widgets of the desktop: which ones, their sizes, and what they show.

use serde::{Deserialize, Serialize};

use crate::capsule::CapsuleConfig;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Clock,
    Digital,
    Date,
    Weather,
    Battery,
    Month,
    Music,
    Timer,
    Notes,
    Photos,
    System,
    World,
    Usage,
    Network,
    Countdown,
}

/// One square, two side by side, or four.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Size {
    Small,
    Medium,
    Large,
}

impl Kind {
    pub const ALL: [Self; 15] = [
        Self::Clock,
        Self::Digital,
        Self::Date,
        Self::Weather,
        Self::Battery,
        Self::Month,
        Self::Music,
        Self::Timer,
        Self::Notes,
        Self::Photos,
        Self::System,
        Self::World,
        Self::Usage,
        Self::Network,
        Self::Countdown,
    ];

    /// Sizes it can take, the usual one first.
    pub fn sizes(self) -> &'static [Size] {
        match self {
            Self::Clock | Self::Date => &[Size::Small],
            Self::Digital
            | Self::Battery
            | Self::Timer
            | Self::System
            | Self::Network
            | Self::Countdown => &[Size::Small, Size::Medium],
            Self::Weather | Self::World | Self::Usage => &[Size::Medium, Size::Small],
            Self::Month => &[Size::Small, Size::Large],
            Self::Notes | Self::Photos => &[Size::Small, Size::Medium, Size::Large],
            Self::Music => &[Size::Medium, Size::Small, Size::Large],
        }
    }

    /// Its name in the list of what is sold, given by the status service.
    pub fn product(self) -> &'static str {
        match self {
            Self::Clock => "widgets.clock",
            Self::Digital => "widgets.digital",
            Self::Date => "widgets.date",
            Self::Weather => "widgets.weather",
            Self::Battery => "widgets.battery",
            Self::Month => "widgets.month",
            Self::Music => "widgets.music",
            Self::Timer => "widgets.timer",
            Self::Notes => "widgets.notes",
            Self::Photos => "widgets.photos",
            Self::System => "widgets.system",
            Self::World => "widgets.world",
            Self::Usage => "widgets.usage",
            Self::Network => "widgets.network",
            Self::Countdown => "widgets.countdown",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Tile {
    pub kind: Kind,
    pub size: Size,
    /// Place on the desktop, in pixels of the page. Absent until the tile is moved.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y: Option<f64>,
}

/// The arrangement made on the desktop, which only shows the tiles that can be
/// used: the others keep their place in the settings, at the end.
pub fn arranged(before: &[Tile], shown: Vec<Tile>, locked: &[Kind]) -> Vec<Tile> {
    let hidden = before.iter().filter(|tile| locked.contains(&tile.kind));
    let mut tiles: Vec<Tile> = shown
        .into_iter()
        .filter(|tile| !locked.contains(&tile.kind))
        .collect();
    tiles.extend(hidden);
    tiles
}

/// City of the weather, chosen by the user.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Place {
    pub name: String,
    /// Region and country, to tell two cities apart.
    pub region: String,
    pub latitude: f64,
    pub longitude: f64,
}

/// The day that the countdown waits for.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Countdown {
    /// "2027-07-14"; empty until one is chosen.
    pub date: String,
    /// What happens that day, in the words of the user.
    pub name: String,
}

/// A day of the calendar, written as "2027-07-14".
fn is_day(text: &str) -> bool {
    let bytes = text.as_bytes();
    let shaped = bytes.len() == 10
        && bytes.iter().enumerate().all(|(at, byte)| match at {
            4 | 7 => *byte == b'-',
            _ => byte.is_ascii_digit(),
        });
    if !shaped {
        return false;
    }
    let read = |from: usize, to: usize| text[from..to].parse::<u32>().unwrap_or(0);
    let (year, month, day) = (read(0, 4), read(5, 7), read(8, 10));
    let leap = year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
    let days = match month {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => return false,
    };
    year >= 1970 && (1..=days).contains(&day)
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct WidgetsConfig {
    pub enabled: bool,
    /// Those shown, in order. None until the user picks one.
    pub tiles: Vec<Tile>,
    /// Name that the system gives to the chosen screen; empty for the main one.
    pub screen: String,
    /// Without one, nothing is asked for the weather.
    pub place: Option<Place>,
    /// What the note says.
    pub note: String,
    /// Folder of the pictures; empty until one is chosen.
    pub photos: String,
    /// Time zones of the world clock ("Europe/Paris"); a few big cities without any.
    pub zones: Vec<String>,
    pub countdown: Countdown,
    pub capsule: CapsuleConfig,
}

/// Longest name of a screen kept in the settings.
const MAX_SCREEN: usize = 200;
/// In characters.
const MAX_NOTE: usize = 2000;
const MAX_ZONES: usize = 4;
/// In characters.
const MAX_OCCASION: usize = 60;

impl WidgetsConfig {
    pub fn sanitize(&mut self) {
        if self.screen.len() > MAX_SCREEN {
            self.screen.clear();
        }
        if let Some((end, _)) = self.note.char_indices().nth(MAX_NOTE) {
            self.note.truncate(end);
        }
        let Countdown { date, name } = &mut self.countdown;
        if !is_day(date) {
            date.clear();
        }
        if let Some((end, _)) = name.char_indices().nth(MAX_OCCASION) {
            name.truncate(end);
        }
        self.capsule.sanitize();
        let mut zones = Vec::new();
        self.zones.retain(|zone| {
            let known = |c: char| c.is_ascii_alphanumeric() || "/_+-".contains(c);
            let kept = !zone.is_empty()
                && zone.len() <= 60
                && zone.chars().all(known)
                && !zones.contains(zone);
            zones.push(zone.clone());
            kept
        });
        self.zones.truncate(MAX_ZONES);
        let mut seen = Vec::new();
        self.tiles.retain_mut(|tile| {
            if seen.contains(&tile.kind) {
                return false;
            }
            seen.push(tile.kind);
            if !tile.kind.sizes().contains(&tile.size) {
                tile.size = tile.kind.sizes()[0];
            }
            if tile.x.is_some_and(|value| !value.is_finite()) {
                tile.x = None;
            }
            if tile.y.is_some_and(|value| !value.is_finite()) {
                tile.y = None;
            }
            true
        });
        if let Some(place) = &mut self.place {
            // A hundredth of a degree, about a kilometre: enough for a city.
            let round = |value: f64| (value * 100.0).round() / 100.0;
            place.latitude = round(place.latitude);
            place.longitude = round(place.longitude);
            let known = place.latitude.abs() <= 90.0 && place.longitude.abs() <= 180.0;
            if place.name.trim().is_empty() || !known {
                self.place = None;
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum DeviceKind {
    Computer,
    Headphones,
    Mouse,
    Keyboard,
    Gamepad,
    Phone,
    Other,
}

impl DeviceKind {
    /// From the class that a Bluetooth device announces, else from its name.
    pub fn guess(class: Option<u32>, name: &str) -> Self {
        if let Some(class) = class {
            let (major, minor) = ((class >> 8) & 0x1F, (class >> 2) & 0x3F);
            match major {
                2 => return Self::Phone,
                4 => return Self::Headphones,
                5 if matches!(minor & 0xF, 1 | 2) => return Self::Gamepad,
                5 if minor & 0x10 != 0 => return Self::Keyboard,
                5 if minor & 0x20 != 0 => return Self::Mouse,
                _ => {}
            }
        }
        let name = name.to_lowercase();
        let has = |words: &[&str]| words.iter().any(|word| name.contains(word));
        if has(&["mouse", "souris", "trackpad", "mx master", "mx anywhere"]) {
            Self::Mouse
        } else if has(&["keyboard", "clavier", "keys", "teclado"]) {
            Self::Keyboard
        } else if has(&["controller", "gamepad", "manette", "joy-con", "dualsense"]) {
            Self::Gamepad
        } else if has(&[
            "buds", "pods", "head", "ear", "casque", "speaker", "wh-", "wf-",
        ]) {
            Self::Headphones
        } else if has(&["phone", "galaxy", "pixel"]) {
            Self::Phone
        } else {
            Self::Other
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Battery {
    /// Empty for this computer.
    pub name: String,
    pub kind: DeviceKind,
    /// From 0 to 100.
    pub level: u8,
    pub charging: bool,
}

/// What UPower calls a device, on Linux; `None` for what has no battery.
pub fn upower_kind(kind: u32) -> Option<DeviceKind> {
    match kind {
        // A mains adapter, a monitor.
        1 | 4 => None,
        2 | 3 => Some(DeviceKind::Computer),
        5 | 13 => Some(DeviceKind::Mouse),
        6 => Some(DeviceKind::Keyboard),
        8 => Some(DeviceKind::Phone),
        12 => Some(DeviceKind::Gamepad),
        17..=19 => Some(DeviceKind::Headphones),
        _ => Some(DeviceKind::Other),
    }
}

/// First day of the week, from 1 (Monday) to 7, in what `locale -k LC_TIME`
/// writes: a known first day, then how many days after it the week starts.
pub fn parse_week_start(text: &str) -> Option<u32> {
    let value = |name: &str| {
        text.lines()
            .find_map(|line| line.strip_prefix(name)?.strip_prefix('='))
            .map(|value| value.trim().trim_matches('"'))
    };
    // 30 November 1997 was a Sunday, 1 December a Monday.
    let known = match value("week-1stday")? {
        "19971130" => 6,
        "19971201" => 0,
        _ => return None,
    };
    let after: u32 = value("first_weekday")?.parse().ok()?;
    (1..=7)
        .contains(&after)
        .then(|| (known + after - 1) % 7 + 1)
}

/// Rectangle on a screen: left, top, width, height.
pub type Area = [f64; 4];

/// What the system shows on the desktop, on all the screens.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Icons {
    /// The cell of each icon. None when they are hidden.
    pub places: Vec<Area>,
    /// They stay where they are dropped, without a grid.
    pub free: bool,
}

/// The part of `icons` that is on the screen at `area`, measured from its corner
/// in pixels of a page at this scale.
pub fn icons_on(icons: &[Area], area: Area, scale: f64) -> Vec<Area> {
    let [left, top, width, height] = area;
    icons
        .iter()
        .filter(|[x, y, w, h]| {
            x + w > left && y + h > top && *x < left + width && *y < top + height
        })
        .map(|[x, y, w, h]| [(x - left) / scale, (y - top) / scale, w / scale, h / scale])
        .collect()
}

/// Places of the desktop icons that the file managers of Linux keep in the
/// metadata of the files, in what `gio list -a` writes: "...-icon-position=64,38".
pub fn parse_icon_places(text: &str) -> Vec<(f64, f64)> {
    text.lines()
        .filter_map(|line| {
            let (_, place) = line.rsplit_once("-icon-position=")?;
            let (x, y) = place.split_whitespace().next()?.split_once(',')?;
            let (x, y): (f64, f64) = (x.parse().ok()?, y.parse().ok()?);
            (x.is_finite() && y.is_finite()).then_some((x, y))
        })
        .collect()
}

/// Two screens of the same model have the same name: the second one is "name (2)".
pub fn distinct(names: Vec<String>) -> Vec<String> {
    let mut known: Vec<String> = Vec::with_capacity(names.len());
    for name in names {
        let same = known
            .iter()
            .filter(|other| **other == name || other.starts_with(&format!("{name} (")))
            .count();
        known.push(if same == 0 {
            name
        } else {
            format!("{name} ({})", same + 1)
        });
    }
    known
}

/// How long the pointer can be left alone, in milliseconds. `away`: distance to
/// the nearest tile in pixels, `still`: time since it last moved.
pub fn pointer_wait(away: f64, still: u64) -> u64 {
    if away <= 0.0 {
        // On a tile, only leaving it matters.
        return 33;
    }
    let near = if away < 240.0 { 16 } else { 50 };
    if still < 1500 { near } else { near.max(40) }
}

/// Distance from a point to the nearest rectangle, 0 inside one.
pub fn away(rects: &[Area], x: f64, y: f64) -> f64 {
    rects
        .iter()
        .map(|[left, top, width, height]| {
            let across = (left - x).max(x - (left + width)).max(0.0);
            let down = (top - y).max(y - (top + height)).max(0.0);
            across.hypot(down)
        })
        .fold(f64::INFINITY, f64::min)
}

/// Address of a Bluetooth device in the identifier that Windows gives to one of
/// its parts: they all share it. The last group of twelve hexadecimal digits.
pub fn bluetooth_address(id: &str) -> Option<String> {
    id.split(|c: char| !c.is_ascii_hexdigit())
        .rfind(|part| part.len() == 12 && part.bytes().any(|digit| digit != b'0'))
        .map(str::to_uppercase)
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Hour {
    /// As in the answer: ISO 8601, universal time.
    pub at: String,
    pub temperature: f64,
    /// `clearsky_day`, `lightrain`... as named by MET Norway.
    pub symbol: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Weather {
    /// The current hour first.
    pub hours: Vec<Hour>,
    pub high: f64,
    pub low: f64,
}

/// Hours of the day to come, for its highest and lowest temperatures.
const DAY: usize = 24;
/// The current hour, then the six shown.
const HOURS: usize = 7;

pub fn weather_address(place: &Place) -> String {
    format!(
        "https://api.met.no/weatherapi/locationforecast/2.0/compact?lat={:.2}&lon={:.2}",
        place.latitude, place.longitude
    )
}

/// `now`: "2026-12-27T13", hour of universal time. An answer kept for a while
/// starts with hours that are gone.
pub fn parse_weather(answer: &str, now: &str) -> Option<Weather> {
    let answer: serde_json::Value = serde_json::from_str(answer).ok()?;
    let hours: Vec<Hour> = answer["properties"]["timeseries"]
        .as_array()?
        .iter()
        .filter_map(|entry| {
            let data = &entry["data"];
            let symbol = ["next_1_hours", "next_6_hours", "next_12_hours"]
                .iter()
                .find_map(|span| data[span]["summary"]["symbol_code"].as_str())?;
            Some(Hour {
                at: entry["time"].as_str()?.to_string(),
                temperature: data["instant"]["details"]["air_temperature"].as_f64()?,
                symbol: symbol.to_string(),
            })
        })
        .filter(|hour| hour.at.as_str() >= now)
        .take(DAY)
        .collect();
    let first = hours.first()?.temperature;
    let (low, high) = hours.iter().fold((first, first), |(low, high), hour| {
        (low.min(hour.temperature), high.max(hour.temperature))
    });
    Some(Weather {
        hours: hours.into_iter().take(HOURS).collect(),
        high,
        low,
    })
}

/// Cities found by Nominatim (OpenStreetMap).
pub fn parse_places(answer: &str) -> Vec<Place> {
    #[derive(Deserialize)]
    struct Found {
        #[serde(default)]
        name: String,
        display_name: String,
        lat: String,
        lon: String,
    }
    let found: Vec<Found> = serde_json::from_str(answer).unwrap_or_default();
    found
        .into_iter()
        .filter_map(|place| {
            let mut parts = place.display_name.split(", ");
            let first = parts.next()?.to_string();
            let rest: Vec<&str> = parts.collect();
            // The region is enough: not every district up to the country.
            let region = match rest.as_slice() {
                [] => String::new(),
                [country] => (*country).to_string(),
                [region, .., country] => format!("{region}, {country}"),
            };
            Some(Place {
                name: if place.name.is_empty() {
                    first
                } else {
                    place.name
                },
                region,
                latitude: place.lat.parse().ok()?,
                longitude: place.lon.parse().ok()?,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_locked_tile_is_not_lost_when_the_others_are_moved() {
        let tile = |kind: Kind| Tile {
            kind,
            size: kind.sizes()[0],
            x: None,
            y: None,
        };
        let before = [Kind::Music, Kind::Clock, Kind::Date].map(tile);
        let shown = vec![tile(Kind::Date), tile(Kind::Clock)];
        assert_eq!(
            arranged(&before, shown.clone(), &[Kind::Music]),
            [Kind::Date, Kind::Clock, Kind::Music].map(tile)
        );
        assert_eq!(arranged(&before, shown.clone(), &[]), shown);
    }

    #[test]
    fn a_kind_is_shown_once_and_in_a_size_it_has() {
        // `side`: settings of an earlier version.
        let mut config: WidgetsConfig = serde_json::from_str(
            r#"{"enabled":true,"tiles":[{"kind":"clock","size":"large"},
               {"kind":"music","size":"large"},{"kind":"music","size":"small"}],"side":"left"}"#,
        )
        .unwrap();
        config.sanitize();
        let tile = |kind, size| Tile {
            kind,
            size,
            x: None,
            y: None,
        };
        assert_eq!(
            config.tiles,
            [
                tile(Kind::Clock, Size::Small),
                tile(Kind::Music, Size::Large)
            ]
        );
    }

    #[test]
    fn a_note_and_zones_stay_within_bounds() {
        let mut config = WidgetsConfig {
            note: "é".repeat(MAX_NOTE + 5),
            zones: [
                "Asia/Tokyo",
                "Asia/Tokyo",
                "a b",
                "",
                "UTC",
                "A/B",
                "C",
                "D",
            ]
            .map(String::from)
            .to_vec(),
            ..Default::default()
        };
        config.sanitize();
        assert_eq!(config.note.chars().count(), MAX_NOTE);
        assert_eq!(config.zones, ["Asia/Tokyo", "UTC", "A/B", "C"]);
    }

    #[test]
    fn a_countdown_waits_for_a_day_that_exists() {
        for day in ["2027-07-14", "2028-02-29", "2000-02-29", "2027-12-31"] {
            assert!(is_day(day), "{day}");
        }
        for day in [
            "",
            "2027-02-29",
            "2100-02-29",
            "2027-13-01",
            "2027-00-10",
            "2027-04-31",
            "2027-04-00",
            "0027-04-01",
            "2027-4-1",
            "14/07/2027",
            "2027-07-1é",
        ] {
            assert!(!is_day(day), "{day}");
        }
        let mut config = WidgetsConfig {
            countdown: Countdown {
                date: "tomorrow".into(),
                name: "é".repeat(MAX_OCCASION + 5),
            },
            ..Default::default()
        };
        config.sanitize();
        assert!(config.countdown.date.is_empty());
        assert_eq!(config.countdown.name.chars().count(), MAX_OCCASION);
    }

    #[test]
    fn nothing_is_chosen_until_the_user_picks_it() {
        let new = WidgetsConfig::default();
        assert!(!new.enabled && new.tiles.is_empty() && new.screen.is_empty());
        // Settings without the list: written by a version that had no widgets.
        let empty: WidgetsConfig = serde_json::from_str(r#"{"enabled":true}"#).unwrap();
        assert!(empty.tiles.is_empty());
        // What was chosen before stays.
        let saved: WidgetsConfig = serde_json::from_str(
            r#"{"enabled":true,"tiles":[{"kind":"date","size":"small","x":26.0,"y":200.0}]}"#,
        )
        .unwrap();
        assert_eq!(saved.tiles.len(), 1);
        assert_eq!(saved.tiles[0].x, Some(26.0));
    }

    #[test]
    fn the_week_starts_as_the_locale_says() {
        let american = "week-1stday=19971130\nfirst_weekday=1\n";
        let french = "week-1stday=19971130\nfirst_weekday=2\n";
        let other = "week-1stday=\"19971201\"\nfirst_weekday=1\n";
        let egypt = "week-1stday=19971130\nfirst_weekday=7\n";
        assert_eq!(parse_week_start(american), Some(7));
        assert_eq!(parse_week_start(french), Some(1));
        assert_eq!(parse_week_start(other), Some(1));
        assert_eq!(parse_week_start(egypt), Some(6));
        assert_eq!(parse_week_start("first_weekday=1"), None);
    }

    #[test]
    fn upower_devices_are_told_apart() {
        assert_eq!(upower_kind(1), None);
        assert_eq!(upower_kind(2), Some(DeviceKind::Computer));
        assert_eq!(upower_kind(5), Some(DeviceKind::Mouse));
        assert_eq!(upower_kind(17), Some(DeviceKind::Headphones));
        assert_eq!(upower_kind(99), Some(DeviceKind::Other));
    }

    #[test]
    fn two_screens_of_the_same_model_can_be_told_apart() {
        let names = ["DELL", "BenQ", "DELL", "DELL"].map(String::from);
        assert_eq!(
            distinct(names.into()),
            ["DELL", "BenQ", "DELL (2)", "DELL (3)"]
        );
    }

    #[test]
    fn reads_the_places_of_the_desktop_icons() {
        let text = "Notes.txt\t12\t(regular)\tmetadata::nautilus-icon-position=64,38\n\
                    Photos\t4096\t(directory)\n\
                    A b.pdf\t9\t(regular)\tmetadata::nemo-icon-position=1800,540 \n\
                    Odd\t1\t(regular)\tmetadata::nautilus-icon-position=NaN,1\n";
        assert_eq!(parse_icon_places(text), [(64.0, 38.0), (1800.0, 540.0)]);
    }

    #[test]
    fn only_the_icons_of_the_screen_count() {
        let icons = [[0.0, 0.0, 100.0, 100.0], [-1900.0, 20.0, 100.0, 100.0]];
        let main = [0.0, 0.0, 1920.0, 1040.0];
        assert_eq!(icons_on(&icons, main, 1.25), [[0.0, 0.0, 80.0, 80.0]]);
        let left = [-1920.0, 0.0, 1920.0, 1080.0];
        assert_eq!(icons_on(&icons, left, 1.0), [[20.0, 20.0, 100.0, 100.0]]);
    }

    #[test]
    fn the_pointer_is_followed_closely_only_near_a_tile() {
        let tiles = [[100.0, 100.0, 158.0, 158.0]];
        assert_eq!(away(&tiles, 150.0, 150.0), 0.0);
        assert_eq!(away(&tiles, 97.0, 96.0), 5.0);
        assert!(away(&[], 0.0, 0.0).is_infinite());
        assert_eq!(pointer_wait(5.0, 0), 16);
        assert_eq!(pointer_wait(900.0, 0), 50);
        assert!(pointer_wait(5.0, 60_000) > 16);
    }

    #[test]
    fn the_place_is_only_as_precise_as_a_city() {
        let mut config = WidgetsConfig {
            place: Some(Place {
                name: "Lyon".into(),
                latitude: 45.7578137,
                longitude: 4.8320114,
                ..Place::default()
            }),
            ..WidgetsConfig::default()
        };
        config.sanitize();
        let place = config.place.clone().unwrap();
        assert_eq!((place.latitude, place.longitude), (45.76, 4.83));
        assert!(weather_address(&place).ends_with("?lat=45.76&lon=4.83"));
        config.place.as_mut().unwrap().latitude = 200.0;
        config.sanitize();
        assert_eq!(config.place, None);
    }

    #[test]
    fn the_parts_of_a_bluetooth_device_share_its_address() {
        let headset = r"BTHENUM\{0000111E-0000-1000-8000-00805F9B34FB}_VID&0001004C_PID&2014\7&1A2B3C4D&0&A1B2C3D4E5F6_C00000000";
        let device = r"BTHENUM\DEV_A1B2C3D4E5F6\7&1A2B3C4D&0&BLUETOOTHDEVICE_A1B2C3D4E5F6";
        assert_eq!(bluetooth_address(headset).as_deref(), Some("A1B2C3D4E5F6"));
        assert_eq!(bluetooth_address(device), bluetooth_address(headset));
        assert_eq!(bluetooth_address(r"BTH\MS_RFCOMM\7&12&0&0"), None);
    }

    #[test]
    fn devices_are_told_apart() {
        assert_eq!(
            DeviceKind::guess(Some(0x240404), "WH-1000XM5"),
            DeviceKind::Headphones
        );
        assert_eq!(DeviceKind::guess(Some(0x002580), "M720"), DeviceKind::Mouse);
        assert_eq!(
            DeviceKind::guess(Some(0x002540), "K380"),
            DeviceKind::Keyboard
        );
        assert_eq!(
            DeviceKind::guess(None, "Xbox Wireless Controller"),
            DeviceKind::Gamepad
        );
        assert_eq!(DeviceKind::guess(None, "Thing"), DeviceKind::Other);
    }

    #[test]
    fn past_hours_of_the_weather_are_left_out() {
        let entry = |hour: u32, temperature: f64| {
            format!(
                r#"{{"time":"2026-12-27T{hour:02}:00:00Z","data":{{"instant":{{"details":{{"air_temperature":{temperature}}}}},
                "next_1_hours":{{"summary":{{"symbol_code":"cloudy"}}}}}}}}"#
            )
        };
        let entries: Vec<String> = (10..20).map(|hour| entry(hour, f64::from(hour))).collect();
        let answer = format!(
            r#"{{"properties":{{"timeseries":[{}]}}}}"#,
            entries.join(",")
        );
        let weather = parse_weather(&answer, "2026-12-27T12").unwrap();
        assert_eq!(weather.hours[0].at, "2026-12-27T12:00:00Z");
        assert_eq!(weather.hours.len(), 7);
        assert_eq!((weather.low, weather.high), (12.0, 19.0));
        assert_eq!(parse_weather("{}", ""), None);
    }

    #[test]
    fn a_city_keeps_its_region_and_its_country() {
        let places = parse_places(
            r#"[{"name":"Lyon","display_name":"Lyon, Métropole de Lyon, Rhône, France","lat":"45.75","lon":"4.83"}]"#,
        );
        assert_eq!(places[0].name, "Lyon");
        assert_eq!(places[0].region, "Métropole de Lyon, France");
        assert!(parse_places("no").is_empty());
    }
}
