//! Keystroke injection, Unicode character replacement, and lightweight PCM
//! sound playback on Linux.

use std::io::Write;
use std::process::{Command, Stdio};

use lb_core::remap::Stroke;
use lb_core::shortcut::x_keycode;
use lb_core::sounds::SAMPLE_RATE;
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{KEY_PRESS_EVENT, KEY_RELEASE_EVENT};
use x11rb::protocol::xtest::ConnectionExt as _;
use x11rb::{CURRENT_TIME, NONE};

use crate::session::is_wayland;
use crate::x11::Display;

/// Injects remapped key strokes via X11 XTest (when not on pure Wayland).
pub fn send_strokes(strokes: &[Stroke]) {
    if strokes.is_empty() {
        return;
    }
    let Some(display) = Display::open() else {
        return;
    };
    let connection = &display.connection;
    for stroke in strokes {
        let Some(code) = x_keycode(stroke.key) else {
            continue;
        };
        let kind = if stroke.pressed {
            KEY_PRESS_EVENT
        } else {
            KEY_RELEASE_EVENT
        };
        let _ = connection.xtest_fake_input(kind, code, CURRENT_TIME, NONE, 0, 0, 0);
    }
    let _ = connection.flush();
}

/// Erases the held base letter (BackSpace) and writes `ch` into the focused app.
pub fn replace_with(ch: char) {
    let text = ch.to_string();
    if is_wayland() {
        let ok = Command::new("wtype")
            .args(["-k", "BackSpace", "--", &text])
            .status()
            .is_ok_and(|s| s.success());
        if ok {
            return;
        }
    }
    // X11 / XWayland fallback via xdotool.
    let _ = Command::new("xdotool")
        .args(["key", "BackSpace", "type", "--clearmodifiers", "--", &text])
        .status();
}

fn run(program: &str, args: &[&str]) -> bool {
    Command::new(program)
        .args(args)
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

/// Erases `erase` characters, types `text`, then moves the caret `left` times.
/// `wtype` on Wayland, `xdotool` on X11 and XWayland.
pub fn type_text(erase: usize, text: &str, left: usize, plain_enter: bool) {
    let wayland = is_wayland() && {
        let keys = ["-k", "BackSpace"].repeat(erase);
        erase == 0 || run("wtype", &keys)
    };
    let press = |name: &str, times: usize| {
        if times == 0 {
            return;
        }
        if wayland {
            run("wtype", &["-k", name].repeat(times));
        } else {
            let mut args = vec!["key", "--clearmodifiers"];
            args.extend(std::iter::repeat_n(name, times));
            run("xdotool", &args);
        }
    };
    if !wayland {
        press("BackSpace", erase);
    }
    for (index, line) in text.split('\n').enumerate() {
        if index > 0 {
            match (plain_enter, wayland) {
                (true, _) => press("Return", 1),
                (false, true) => {
                    run("wtype", &["-M", "shift", "-k", "Return", "-m", "shift"]);
                }
                (false, false) => press("shift+Return", 1),
            }
        }
        if line.is_empty() {
            continue;
        }
        if wayland {
            run("wtype", &["--", line]);
        } else {
            run("xdotool", &["type", "--clearmodifiers", "--", line]);
        }
    }
    press("Left", left);
}

/// Scales 16-bit mono PCM samples by `volume` (0..=100) and plays them on a
/// background thread using `pw-play`, `paplay`, or `aplay` when available.
pub fn play_pcm(samples: Vec<i16>, volume: u32) {
    if samples.is_empty() || volume == 0 {
        return;
    }
    let scale = (volume.min(100) as f32) / 100.0;
    let mut bytes = Vec::with_capacity(samples.len() * 2);
    for sample in samples {
        let scaled = ((f32::from(sample) * scale).round() as i32)
            .clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16;
        bytes.extend_from_slice(&scaled.to_le_bytes());
    }
    std::thread::spawn(move || {
        let rate = SAMPLE_RATE.to_string();
        let candidates: &[(&str, &[&str])] = &[
            (
                "pw-play",
                &[
                    "--raw",
                    "--format",
                    "s16",
                    "--rate",
                    &rate,
                    "--channels",
                    "1",
                    "-",
                ],
            ),
            (
                "paplay",
                &[
                    "--raw",
                    "--format=s16le",
                    &format!("--rate={rate}"),
                    "--channels=1",
                ],
            ),
            (
                "aplay",
                &["-q", "-f", "S16_LE", "-r", &rate, "-c", "1", "-t", "raw"],
            ),
        ];
        for (program, args) in candidates {
            if let Ok(mut child) = Command::new(program)
                .args(*args)
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
            {
                if let Some(mut stdin) = child.stdin.take() {
                    let _ = stdin.write_all(&bytes);
                }
                let _ = child.wait();
                return;
            }
        }
    });
}
