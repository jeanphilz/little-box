//! Wi-Fi, Bluetooth and sound of the computer, through the programs of the
//! desktops: NetworkManager, BlueZ, and PulseAudio or PipeWire.

use std::process::Command;

use lb_core::controls::{
    Access, Connected, Link, Radio, Radios, Sound, parse_bluetoothctl, parse_nmcli, parse_pactl,
};

/// What it writes, in English; `None` if it is missing or fails.
fn ask(program: &str, arguments: &[&str]) -> Option<String> {
    let output = Command::new(program)
        .args(arguments)
        .env("LC_ALL", "C")
        .output()
        .ok()?;
    let text = String::from_utf8(output.stdout).ok()?;
    output.status.success().then_some(text)
}

pub fn radios() -> Radios {
    let wifi = ask("nmcli", &["radio", "wifi"]).map(|text| text.trim() == "enabled");
    // Without a controller, `show` fails.
    let bluetooth =
        ask("bluetoothctl", &["show"]).map(|text| text.lines().any(|l| l.trim() == "Powered: yes"));
    Radios { wifi, bluetooth }
}

pub fn set_radio(radio: Radio, on: bool) -> bool {
    let state = if on { "on" } else { "off" };
    match radio {
        Radio::Wifi => ask("nmcli", &["radio", "wifi", state]),
        Radio::Bluetooth => ask("bluetoothctl", &["power", state]),
    }
    .is_some()
}

/// NetworkManager asks for nothing to list the networks.
pub fn links_access(_radio: Radio) -> Access {
    Access::Ready
}

/// Networks in reach, or paired devices. Blocks while the system looks around.
pub fn links(radio: Radio) -> Vec<Link> {
    match radio {
        Radio::Wifi => {
            let fields = "IN-USE,SIGNAL,SECURITY,SSID";
            let networks = ask("nmcli", &["-t", "-f", fields, "device", "wifi", "list"]);
            let known = ask("nmcli", &["-t", "-f", "NAME,TYPE", "connection", "show"]);
            parse_nmcli(&networks.unwrap_or_default(), &known.unwrap_or_default())
        }
        Radio::Bluetooth => {
            // The versions before 5.65 have another command for the paired ones.
            let paired = ask("bluetoothctl", &["devices", "Paired"])
                .filter(|text| text.contains("Device "))
                .or_else(|| ask("bluetoothctl", &["paired-devices"]));
            let connected = ask("bluetoothctl", &["devices", "Connected"]);
            parse_bluetoothctl(&paired.unwrap_or_default(), &connected.unwrap_or_default())
        }
    }
}

/// Connects or leaves one of `links`. `false` if the system refused.
pub fn set_link(radio: Radio, link: &Link, on: bool) -> bool {
    let id = link.id.as_str();
    match (radio, on) {
        (Radio::Wifi, true) => {
            ask("nmcli", &["connection", "up", "id", id]).is_some()
                || (!link.secure && ask("nmcli", &["device", "wifi", "connect", id]).is_some())
        }
        (Radio::Wifi, false) => ask("nmcli", &["connection", "down", "id", id]).is_some(),
        (Radio::Bluetooth, true) => ask("bluetoothctl", &["connect", id]).is_some(),
        (Radio::Bluetooth, false) => ask("bluetoothctl", &["disconnect", id]).is_some(),
    }
}

/// Without looking around: only what is connected now.
pub fn connected() -> Connected {
    let wifi = ask(
        "nmcli",
        &["-t", "-f", "TYPE,NAME", "connection", "show", "--active"],
    )
    .and_then(|text| {
        text.lines()
            .find_map(|line| line.strip_prefix("802-11-wireless:"))
            .map(|name| name.replace("\\:", ":"))
    });
    let bluetooth = ask("bluetoothctl", &["devices", "Connected"]).and_then(|text| {
        let link = parse_bluetoothctl(&text, &text).into_iter().next()?;
        Some(link.name)
    });
    Connected { wifi, bluetooth }
}

pub fn computer_sound(change: impl FnOnce(Sound) -> Option<Sound>) -> Option<Sound> {
    const OUTPUT: &str = "@DEFAULT_SINK@";
    let volume = ask("pactl", &["get-sink-volume", OUTPUT])?;
    let mute = ask("pactl", &["get-sink-mute", OUTPUT])?;
    let now = parse_pactl(&volume, &mute)?;
    let Some(next) = change(now) else {
        return Some(now);
    };
    let level = format!("{}%", (next.level * 100.0).round());
    ask("pactl", &["set-sink-volume", OUTPUT, &level])?;
    ask(
        "pactl",
        &["set-sink-mute", OUTPUT, if next.muted { "1" } else { "0" }],
    )?;
    Some(next)
}
