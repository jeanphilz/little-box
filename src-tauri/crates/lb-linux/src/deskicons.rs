//! Where the icons of the desktop are. The desktops of GNOME (Ubuntu) and
//! Cinnamon keep it in the metadata of the files; the others keep it to
//! themselves.

use std::path::PathBuf;
use std::process::Command;

use lb_core::widgets::{Icons, parse_icon_places};

/// Room of an icon with its name, in logical pixels.
const WIDTH: f64 = 120.0;
const HEIGHT: f64 = 130.0;

fn folder() -> Option<PathBuf> {
    let output = Command::new("xdg-user-dir").arg("DESKTOP").output().ok()?;
    let path = PathBuf::from(String::from_utf8(output.stdout).ok()?.trim());
    path.is_dir().then_some(path)
}

/// In logical pixels.
pub fn desktop_icons() -> Icons {
    Icons {
        places: places().unwrap_or_default(),
        free: false,
    }
}

/// Nothing tells quickly that they changed.
pub fn desktop_icons_mark() -> (bool, isize) {
    (true, 0)
}

fn places() -> Option<Vec<[f64; 4]>> {
    let wanted = "metadata::nautilus-icon-position,metadata::nemo-icon-position";
    let output = Command::new("gio")
        .args(["list", "-a", wanted])
        .arg(folder()?)
        .output()
        .ok()?;
    let places = parse_icon_places(&String::from_utf8_lossy(&output.stdout));
    Some(
        places
            .into_iter()
            .map(|(x, y)| [x, y, WIDTH, HEIGHT])
            .collect(),
    )
}
