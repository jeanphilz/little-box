//! Installed applications (`.desktop` files) and user folders.

use std::collections::{HashSet, VecDeque};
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

fn config_home(home: &Path) -> PathBuf {
    env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".config"))
}

/// Share directories (`XDG_DATA_HOME`, `XDG_DATA_DIRS`, and standard system
/// fallbacks), in order of precedence with duplicates removed.
fn resolve_data_dirs(
    home: &Path,
    xdg_data_home: Option<&str>,
    xdg_data_dirs: Option<&str>,
    appdir: Option<&str>,
) -> Vec<PathBuf> {
    let local = xdg_data_home
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".local/share"));
    let mut dirs = vec![local, home.join(".local/share/flatpak/exports/share")];
    if let Some(shared) = xdg_data_dirs {
        dirs.extend(
            shared
                .split(':')
                .filter(|f| !f.is_empty() && appdir.is_none_or(|own| !f.starts_with(own)))
                .map(PathBuf::from),
        );
    }
    // Always include standard freedesktop system dirs so empty/unset
    // XDG_DATA_DIRS still resolves icons and .desktop entries.
    dirs.extend(
        [
            "/usr/local/share",
            "/usr/share",
            "/var/lib/flatpak/exports/share",
            "/var/lib/snapd/desktop",
        ]
        .map(PathBuf::from),
    );
    let mut seen = HashSet::new();
    dirs.into_iter()
        .filter(|dir| !dir.as_os_str().is_empty() && seen.insert(dir.clone()))
        .collect()
}

fn data_dirs() -> Vec<PathBuf> {
    let home = home();
    let xdg_home = env::var("XDG_DATA_HOME").ok();
    let xdg_dirs = env::var("XDG_DATA_DIRS").ok();
    // An AppImage adds its own: they only contain us.
    let appdir = env::var("APPDIR").ok();
    resolve_data_dirs(
        &home,
        xdg_home.as_deref(),
        xdg_dirs.as_deref(),
        appdir.as_deref(),
    )
}

/// Application folders, the first one taking precedence over the following ones.
fn folders() -> Vec<PathBuf> {
    data_dirs()
        .into_iter()
        .map(|folder| folder.join("applications"))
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
    let config = config_home(&home);
    let declared = std::fs::read_to_string(config.join("user-dirs.dirs")).unwrap_or_default();
    xdg::user_folders(&declared, &home.to_string_lossy())
}

/// Reads the user's configured GTK icon theme from GTK 3/4 `settings.ini` or
/// `~/.gtkrc-2.0`.
fn configured_gtk_icon_theme(home: &Path, config_home: &Path) -> Option<String> {
    let candidates = [
        config_home.join("gtk-3.0/settings.ini"),
        config_home.join("gtk-4.0/settings.ini"),
        home.join(".gtkrc-2.0"),
        PathBuf::from("/etc/gtk-3.0/settings.ini"),
    ];
    for path in candidates {
        if let Ok(text) = std::fs::read_to_string(path)
            && let Some(theme) = xdg::parse_gtk_icon_theme(&text)
        {
            return Some(theme);
        }
    }
    None
}

fn theme_inherits(icon_roots: &[PathBuf], theme: &str) -> Vec<String> {
    for root in icon_roots {
        let index = root.join(theme).join("index.theme");
        if let Ok(text) = std::fs::read_to_string(index) {
            return xdg::parse_theme_inherits(&text);
        }
    }
    Vec::new()
}

/// Builds the icon theme search list in freedesktop priority order:
/// 1. User's configured GTK icon theme (+ its transitive `Inherits` chain).
/// 2. `Adwaita` (+ its transitive `Inherits`, e.g. `AdwaitaLegacy`, `hicolor`).
/// 3. `hicolor` (mandatory freedesktop fallback).
/// 4. Any remaining installed themes, sorted deterministically.
fn ordered_icon_themes(icon_roots: &[PathBuf], configured: Option<&str>) -> Vec<String> {
    let mut ordered = Vec::new();
    let mut seen = HashSet::new();

    let mut expand = |start: &str| {
        let mut queue = VecDeque::new();
        queue.push_back(start.to_string());
        while let Some(theme) = queue.pop_front() {
            if theme.is_empty() || !seen.insert(theme.clone()) {
                continue;
            }
            let parents = theme_inherits(icon_roots, &theme);
            ordered.push(theme);
            for parent in parents {
                if !seen.contains(&parent) {
                    queue.push_back(parent);
                }
            }
        }
    };

    if let Some(theme) = configured {
        expand(theme);
    }
    expand("Adwaita");
    expand("hicolor");

    let mut extras = Vec::new();
    for root in icon_roots {
        let Ok(listing) = std::fs::read_dir(root) else {
            continue;
        };
        for item in listing.flatten() {
            if !item.file_type().is_ok_and(|kind| kind.is_dir()) {
                continue;
            }
            let theme = item.file_name().to_string_lossy().into_owned();
            if !seen.contains(&theme) {
                extras.push(theme);
            }
        }
    }
    extras.sort();
    for theme in extras {
        if seen.insert(theme.clone()) {
            ordered.push(theme);
        }
    }
    ordered
}

/// Largest icon file read: a bigger one is not an icon.
const MAX_ICON_BYTES: u64 = 1 << 20;

fn resolve_icon_bytes(
    icon_name: &str,
    icon_roots: &[PathBuf],
    pixmap_roots: &[PathBuf],
    configured_theme: Option<&str>,
) -> Option<Vec<u8>> {
    let themes = ordered_icon_themes(icon_roots, configured_theme);
    let icon_root_strs: Vec<String> = icon_roots
        .iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect();
    let pixmap_root_strs: Vec<String> = pixmap_roots
        .iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect();
    xdg::icon_candidates_in_roots(icon_name, &icon_root_strs, &pixmap_root_strs, &themes)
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

/// Bytes (PNG or SVG) of the icon of a launcher, found in the icon themes.
pub fn application_icon(desktop_file: &str) -> Option<Vec<u8>> {
    let text = std::fs::read_to_string(desktop_file).ok()?;
    let entry = xdg::parse_desktop_entry(&text, "")?;
    let home = home();
    let config = config_home(&home);
    let configured = configured_gtk_icon_theme(&home, &config);
    let dirs = data_dirs();

    let mut icon_roots = Vec::new();
    let mut seen_icons = HashSet::new();
    let home_icons = home.join(".icons");
    if !home.as_os_str().is_empty() && seen_icons.insert(home_icons.clone()) {
        icon_roots.push(home_icons);
    }
    for dir in &dirs {
        let icons = dir.join("icons");
        if seen_icons.insert(icons.clone()) {
            icon_roots.push(icons);
        }
    }

    let mut pixmap_roots = Vec::new();
    let mut seen_pixmaps = HashSet::new();
    for dir in &dirs {
        let pixmaps = dir.join("pixmaps");
        if seen_pixmaps.insert(pixmaps.clone()) {
            pixmap_roots.push(pixmaps);
        }
    }

    resolve_icon_bytes(
        &entry.icon,
        &icon_roots,
        &pixmap_roots,
        configured.as_deref(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unique_temp_dir(label: &str) -> PathBuf {
        let dir = env::temp_dir().join(format!(
            "lb-apps-test-{label}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn empty_xdg_data_dirs_still_includes_standard_system_paths() {
        let home = PathBuf::from("/home/tester");
        let dirs = resolve_data_dirs(&home, Some(""), Some(""), None);
        assert!(dirs.contains(&PathBuf::from("/home/tester/.local/share")));
        assert!(dirs.contains(&PathBuf::from("/usr/local/share")));
        assert!(dirs.contains(&PathBuf::from("/usr/share")));
    }

    #[test]
    fn resolves_configured_theme_inheritance_and_non_apps_contexts() {
        let root = unique_temp_dir("themes");
        let icons = root.join("icons");
        let pixmaps = root.join("pixmaps");

        // Custom theme inherits from Adwaita, which inherits from AdwaitaLegacy.
        let custom = icons.join("MyTheme");
        std::fs::create_dir_all(custom.join("scalable/apps")).unwrap();
        std::fs::write(
            custom.join("index.theme"),
            "[Icon Theme]\nName=MyTheme\nInherits=Adwaita\n",
        )
        .unwrap();
        std::fs::write(
            custom.join("scalable/apps/custom-app.svg"),
            b"<svg>custom</svg>",
        )
        .unwrap();

        let adwaita = icons.join("Adwaita");
        std::fs::create_dir_all(adwaita.join("scalable/places")).unwrap();
        std::fs::create_dir_all(adwaita.join("scalable/devices")).unwrap();
        std::fs::write(
            adwaita.join("index.theme"),
            "[Icon Theme]\nName=Adwaita\nInherits=AdwaitaLegacy,hicolor\n",
        )
        .unwrap();
        std::fs::write(
            adwaita.join("scalable/places/user-desktop.svg"),
            b"<svg>desktop</svg>",
        )
        .unwrap();
        std::fs::write(
            adwaita.join("scalable/devices/computer.svg"),
            b"<svg>computer</svg>",
        )
        .unwrap();

        let legacy = icons.join("AdwaitaLegacy");
        std::fs::create_dir_all(legacy.join("48x48/legacy")).unwrap();
        std::fs::write(
            legacy.join("48x48/legacy/system-file-manager.png"),
            b"\x89PNGfilemgr",
        )
        .unwrap();

        // Hicolor also has a fallback version of custom-app; configured theme must win.
        let hicolor = icons.join("hicolor");
        std::fs::create_dir_all(hicolor.join("48x48/apps")).unwrap();
        std::fs::write(hicolor.join("48x48/apps/custom-app.png"), b"\x89PNGhicolor").unwrap();

        let icon_roots = vec![icons];
        let pixmap_roots = vec![pixmaps];

        let themes = ordered_icon_themes(&icon_roots, Some("MyTheme"));
        assert_eq!(themes[0], "MyTheme");
        assert_eq!(themes[1], "Adwaita");
        assert_eq!(themes[2], "AdwaitaLegacy");
        assert_eq!(themes[3], "hicolor");

        assert_eq!(
            resolve_icon_bytes("custom-app", &icon_roots, &pixmap_roots, Some("MyTheme"))
                .as_deref(),
            Some(&b"<svg>custom</svg>"[..])
        );
        assert_eq!(
            resolve_icon_bytes("user-desktop", &icon_roots, &pixmap_roots, Some("MyTheme"))
                .as_deref(),
            Some(&b"<svg>desktop</svg>"[..])
        );
        assert_eq!(
            resolve_icon_bytes("computer", &icon_roots, &pixmap_roots, Some("MyTheme")).as_deref(),
            Some(&b"<svg>computer</svg>"[..])
        );
        assert_eq!(
            resolve_icon_bytes(
                "system-file-manager",
                &icon_roots,
                &pixmap_roots,
                Some("MyTheme")
            )
            .as_deref(),
            Some(&b"\x89PNGfilemgr"[..])
        );

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn theme_inheritance_handles_cycles_without_looping() {
        let root = unique_temp_dir("cycle");
        let icons = root.join("icons");
        let a = icons.join("ThemeA");
        let b = icons.join("ThemeB");
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        std::fs::write(a.join("index.theme"), "[Icon Theme]\nInherits=ThemeB\n").unwrap();
        std::fs::write(b.join("index.theme"), "[Icon Theme]\nInherits=ThemeA\n").unwrap();

        let themes = ordered_icon_themes(&[icons], Some("ThemeA"));
        assert!(themes.starts_with(&["ThemeA".to_string(), "ThemeB".to_string()]));

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn reads_configured_gtk_theme_from_settings_ini() {
        let root = unique_temp_dir("gtk");
        let cfg = root.join("config");
        std::fs::create_dir_all(cfg.join("gtk-3.0")).unwrap();
        std::fs::write(
            cfg.join("gtk-3.0/settings.ini"),
            "[Settings]\ngtk-icon-theme-name=Papirus\n",
        )
        .unwrap();

        assert_eq!(
            configured_gtk_icon_theme(&root, &cfg).as_deref(),
            Some("Papirus")
        );

        let _ = std::fs::remove_dir_all(&root);
    }
}
