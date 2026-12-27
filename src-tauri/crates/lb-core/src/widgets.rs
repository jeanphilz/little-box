//! Widgets of the desktop: which ones, their sizes, and what they show.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Clock,
    Date,
    Weather,
    Battery,
    Month,
    Music,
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
    pub const ALL: [Self; 6] = [
        Self::Clock,
        Self::Date,
        Self::Weather,
        Self::Battery,
        Self::Month,
        Self::Music,
    ];

    /// Sizes it can take, the usual one first.
    pub fn sizes(self) -> &'static [Size] {
        match self {
            Self::Clock | Self::Date => &[Size::Small],
            Self::Battery => &[Size::Small, Size::Medium],
            Self::Weather => &[Size::Medium, Size::Small],
            Self::Month => &[Size::Small, Size::Large],
            Self::Music => &[Size::Medium, Size::Small, Size::Large],
        }
    }

    /// Its name in the list of what is sold, given by the status service.
    pub fn product(self) -> &'static str {
        match self {
            Self::Clock => "widgets.clock",
            Self::Date => "widgets.date",
            Self::Weather => "widgets.weather",
            Self::Battery => "widgets.battery",
            Self::Month => "widgets.month",
            Self::Music => "widgets.music",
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

/// Side of the screen where the group stands.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    Left,
    /// Away from the icons of the desktop.
    #[default]
    Right,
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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct WidgetsConfig {
    pub enabled: bool,
    /// Those shown, in order.
    pub tiles: Vec<Tile>,
    pub side: Side,
    /// Without one, nothing is asked for the weather.
    pub place: Option<Place>,
}

impl Default for WidgetsConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            tiles: Kind::ALL
                .iter()
                .map(|kind| Tile {
                    kind: *kind,
                    size: kind.sizes()[0],
                    x: None,
                    y: None,
                })
                .collect(),
            side: Side::default(),
            place: None,
        }
    }
}

impl WidgetsConfig {
    pub fn sanitize(&mut self) {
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
        assert_eq!(config.side, Side::Left);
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
