//! Installed applications (`.desktop` files) and user folders.

use std::collections::HashSet;
use std::env;
use std::path::{Path, PathBuf};

use lb_core::xdg;

pub struct Application {
    /// File name without `.desktop`, in lowercase.
    pub id: String,
    /// Name in the system language.
    pub name: String,
    /// The `.desktop` file.
    pub path: String,
    /// Name of the launched executable, in lowercase.
    pub program: String,
    /// To be offered in the menus of this desktop.
    pub shown: bool,
    /// Categories of the freedesktop menu: "GTK;Game;".
    pub categories: String,
}

fn home() -> PathBuf {
    env::var_os("HOME").map(PathBuf::from).unwrap_or_default()
}

/// Application folders, the first one taking precedence over the following ones.
fn folders() -> Vec<PathBuf> {
    let local = env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home().join(".local/share"));
    // An AppImage adds its own: they only contain us.
    let own = env::var("APPDIR").ok();
    let shared = env::var("XDG_DATA_DIRS").unwrap_or_default();
    let mut folders = vec![local, home().join(".local/share/flatpak/exports/share")];
    folders.extend(
        shared
            .split(':')
            .filter(|f| {
                !f.is_empty() && own.as_ref().is_none_or(|own| !f.starts_with(own.as_str()))
            })
            .map(PathBuf::from),
    );
    folders.extend(
        [
            "/usr/local/share",
            "/usr/share",
            "/var/lib/flatpak/exports/share",
            "/var/lib/snapd/desktop",
        ]
        .map(PathBuf::from),
    );
    let mut seen = HashSet::new();
    folders
        .into_iter()
        .map(|folder| folder.join("applications"))
        .filter(|folder| seen.insert(folder.clone()))
        .collect()
}

/// (id, path) of the launchers in a folder; those of a subfolder carry its name
/// as a prefix.
fn files(folder: &Path, prefix: &str, depth: usize, found: &mut Vec<(String, PathBuf)>) {
    let Ok(listing) = std::fs::read_dir(folder) else {
        return;
    };
    for item in listing.flatten() {
        let name = item.file_name().to_string_lossy().into_owned();
        let path = item.path();
        if let Some(id) = name.strip_suffix(".desktop") {
            found.push((format!("{prefix}{id}").to_lowercase(), path));
        } else if depth < 2 && item.file_type().is_ok_and(|kind| kind.is_dir()) {
            files(&path, &format!("{prefix}{name}-"), depth + 1, found);
        }
    }
}

pub fn applications() -> Vec<Application> {
    let locale = ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|name| env::var(name).ok().filter(|value| !value.is_empty()))
        .unwrap_or_default();
    let desktops = env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    let mut found = Vec::new();
    for folder in folders() {
        files(&folder, "", 0, &mut found);
    }
    let mut seen = HashSet::new();
    found
        .into_iter()
        // A personal definition replaces the system one, even when hidden.
        .filter(|(id, _)| seen.insert(id.clone()))
        .filter_map(|(id, path)| {
            let text = std::fs::read_to_string(&path).ok()?;
            let entry = xdg::parse_desktop_entry(&text, &locale)?;
            Some(Application {
                shown: entry.shown_on(&desktops),
                program: lb_core::memory::file_name(&entry.program),
                name: entry.name,
                categories: entry.categories,
                path: path.to_string_lossy().into_owned(),
                id,
            })
        })
        .collect()
}

/// Desktop, Documents, Downloads… under their translated names.
pub fn user_folders() -> Vec<String> {
    let home = home();
    let config = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".config"));
    let declared = std::fs::read_to_string(config.join("user-dirs.dirs")).unwrap_or_default();
    xdg::user_folders(&declared, &home.to_string_lossy())
}

/// Largest icon file read: a bigger one is not an icon.
const MAX_ICON_BYTES: u64 = 1 << 20;

/// Bytes (PNG or SVG) of the icon of a launcher, found in the icon themes.
pub fn application_icon(desktop_file: &str) -> Option<Vec<u8>> {
    let text = std::fs::read_to_string(desktop_file).ok()?;
    let entry = xdg::parse_desktop_entry(&text, "")?;
    let data_dirs: Vec<String> = folders()
        .into_iter()
        .filter_map(|folder| {
            folder
                .parent()
                .map(|share| share.to_string_lossy().into_owned())
        })
        .collect();
    let mut themes = vec!["hicolor".to_string()];
    for dir in &data_dirs {
        let Ok(listing) = std::fs::read_dir(Path::new(dir).join("icons")) else {
            continue;
        };
        for item in listing.flatten() {
            let theme = item.file_name().to_string_lossy().into_owned();
            if !themes.contains(&theme) {
                themes.push(theme);
            }
        }
    }
    // The user's own theme choice is not read: `hicolor`, then the others.
    xdg::icon_candidates(&entry.icon, &data_dirs, &themes)
        .into_iter()
        .find_map(|candidate| {
            let file = std::fs::File::open(&candidate).ok()?;
            let size = file.metadata().ok()?.len();
            if size == 0 || size > MAX_ICON_BYTES {
                return None;
            }
            std::fs::read(&candidate).ok()
        })
}
