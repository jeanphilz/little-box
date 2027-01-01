//! Wi-Fi, Bluetooth and sound of the computer, through the programs of the
//! desktops: NetworkManager, BlueZ, and PulseAudio or PipeWire.

use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, PoisonError};

use lb_core::controls::{
    Connected, Radio, Radios, Sound, Wifi, first_device, parse_pactl, wifi_card,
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

fn wifi_on() -> Option<bool> {
    ask("nmcli", &["radio", "wifi"]).map(|text| text.trim() == "enabled")
}

/// Nothing on a computer without Wi-Fi: its radio is said to be on all the same.
pub fn wifi() -> Option<Wifi> {
    let name = wifi_card(&ask("nmcli", &["-t", "-f", "TYPE,CONNECTION", "device"])?)?;
    Wifi::read(wifi_on(), name)
}

pub fn radios() -> Radios {
    let wifi = wifi_on();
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
    let bluetooth =
        ask("bluetoothctl", &["devices", "Connected"]).and_then(|text| first_device(&text));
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

/// Says each change of the volume of the computer, until it is dropped.
pub struct SoundWatch(Arc<Mutex<Option<Child>>>);

impl SoundWatch {
    pub fn new(listener: impl Fn(Sound) + Send + Sync + 'static) -> Self {
        let child = Command::new("pactl")
            .arg("subscribe")
            .env("LC_ALL", "C")
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok();
        let held = Arc::new(Mutex::new(child));
        let output = held
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_mut()
            .and_then(|child| child.stdout.take());
        if let Some(output) = output {
            std::thread::spawn(move || {
                let mut last = computer_sound(|_| None);
                for line in BufReader::new(output).lines().map_while(Result::ok) {
                    // "Event 'change' on sink #0", and not on a sink input.
                    if !line.contains("'change' on sink #") {
                        continue;
                    }
                    let now = computer_sound(|_| None);
                    if now != last
                        && let Some(sound) = now
                    {
                        listener(sound);
                    }
                    last = now;
                }
            });
        }
        Self(held)
    }
}

impl Drop for SoundWatch {
    fn drop(&mut self) {
        let mut held = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(mut child) = held.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}
