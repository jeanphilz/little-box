//! Colours taken from the screen: how they are written, and the last ones.

use serde::{Deserialize, Serialize};

/// Red, green and blue.
pub type Rgb = [u8; 3];

/// Colours kept, the latest first.
pub const MAX_RECENT: usize = 12;

/// How a colour is copied.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ColorFormat {
    #[default]
    Hex,
    Rgb,
    Hsl,
}

pub fn hex([red, green, blue]: Rgb) -> String {
    format!("#{red:02x}{green:02x}{blue:02x}")
}

/// Same notations as `colorTexts` (`src/launcher/colors.ts`).
pub fn text(color: Rgb, format: ColorFormat) -> String {
    let [red, green, blue] = color;
    match format {
        ColorFormat::Hex => hex(color),
        ColorFormat::Rgb => format!("rgb({red}, {green}, {blue})"),
        ColorFormat::Hsl => {
            let [h, s, l] = hsl(color);
            format!("hsl({h}, {s}%, {l}%)")
        }
    }
}

fn hsl(color: Rgb) -> [u32; 3] {
    let [r, g, b] = color.map(|value| f64::from(value) / 255.0);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let light = (max + min) / 2.0;
    let spread = max - min;
    let percent = |value: f64| (value * 100.0).round() as u32;
    if spread == 0.0 {
        return [0, 0, percent(light)];
    }
    let saturation = spread / (1.0 - (2.0 * light - 1.0).abs());
    let hue = if max == r {
        ((g - b) / spread + 6.0) % 6.0
    } else if max == g {
        (b - r) / spread + 2.0
    } else {
        (r - g) / spread + 4.0
    };
    [
        (hue * 60.0).round() as u32 % 360,
        percent(saturation),
        percent(light),
    ]
}

/// "#rrggbb", in lowercase.
pub fn is_hex(text: &str) -> bool {
    text.len() == 7
        && text.starts_with('#')
        && text[1..]
            .bytes()
            .all(|digit| matches!(digit, b'0'..=b'9' | b'a'..=b'f'))
}

/// Puts a colour first, only once.
pub fn remember(recent: &mut Vec<String>, color: Rgb) {
    let color = hex(color);
    recent.retain(|other| *other != color);
    recent.insert(0, color);
    recent.truncate(MAX_RECENT);
}

/// Whether black reads better than white on this colour.
pub fn is_light([red, green, blue]: Rgb) -> bool {
    let weight = |value: u8, part: u32| u32::from(value) * part;
    weight(red, 299) + weight(green, 587) + weight(blue, 114) > 140_000
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_three_notations() {
        let orange = [255, 136, 0];
        assert_eq!(text(orange, ColorFormat::Hex), "#ff8800");
        assert_eq!(text(orange, ColorFormat::Rgb), "rgb(255, 136, 0)");
        assert_eq!(text(orange, ColorFormat::Hsl), "hsl(32, 100%, 50%)");
        assert_eq!(text([0, 0, 0], ColorFormat::Hsl), "hsl(0, 0%, 0%)");
        assert_eq!(text([255, 255, 255], ColorFormat::Hsl), "hsl(0, 0%, 100%)");
        // Red with a little blue: the hue goes round.
        assert_eq!(text([255, 0, 1], ColorFormat::Hsl), "hsl(0, 100%, 50%)");
    }

    #[test]
    fn the_latest_first_and_only_once() {
        let mut recent = Vec::new();
        for value in 0..20 {
            remember(&mut recent, [value, 0, 0]);
        }
        assert_eq!(recent.len(), MAX_RECENT);
        remember(&mut recent, [15, 0, 0]);
        assert_eq!(recent[0], "#0f0000");
        assert_eq!(recent.len(), MAX_RECENT);
        assert!(recent.iter().all(|color| is_hex(color)));
        assert!(!is_hex("#0F0000") && !is_hex("#12") && !is_hex("0f00000"));
    }
}
