//! Habits of the region: first day of the week, temperatures and hours. What
//! GNOME was told first, else what the locale says.

use std::process::Command;

use lb_core::widgets::parse_week_start;

fn ask(program: &str, arguments: &[&str]) -> Option<String> {
    let output = Command::new(program).args(arguments).output().ok()?;
    let text = String::from_utf8(output.stdout).ok()?;
    output.status.success().then(|| text.trim().to_string())
}

/// A choice made in the settings of GNOME; `None` elsewhere.
fn chosen(schema: &str, key: &str) -> Option<String> {
    ask("gsettings", &["get", schema, key]).map(|text| text.trim_matches('\'').to_string())
}

/// File of the picture behind the desktop, where GNOME chooses it.
pub fn wallpaper() -> Option<String> {
    let dark = chosen("org.gnome.desktop.interface", "color-scheme")
        .is_some_and(|scheme| scheme == "prefer-dark");
    let key = if dark {
        "picture-uri-dark"
    } else {
        "picture-uri"
    };
    let address = chosen("org.gnome.desktop.background", key)?;
    crate::desktop::parse_uri_list(&address).into_iter().next()
}

/// First day of the week, from 1 (Monday) to 7.
pub fn week_start() -> u32 {
    ask("locale", &["-k", "LC_TIME"])
        .and_then(|text| parse_week_start(&text))
        .unwrap_or(1)
}

pub fn fahrenheit() -> bool {
    match chosen("org.gnome.GWeather4", "temperature-unit").as_deref() {
        Some("fahrenheit") => true,
        Some("centigrade" | "kelvin") => false,
        // 2: the measures of the United States.
        _ => ask("locale", &["measurement"]).is_some_and(|measures| measures == "2"),
    }
}

/// Hours from 0 to 23, rather than twice 12.
pub fn hour24() -> bool {
    match chosen("org.gnome.desktop.interface", "clock-format").as_deref() {
        Some("12h") => false,
        Some("24h") => true,
        // Written only where the hours go from 1 to 12.
        _ => ask("locale", &["t_fmt_ampm"]).is_none_or(|text| text.is_empty()),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_week_starts_on_a_day() {
        assert!((1..=7).contains(&super::week_start()));
    }
}
