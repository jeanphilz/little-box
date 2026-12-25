//! Linux desktop files (freedesktop conventions): `.desktop` launchers and the
//! user's folders. Text only, testable anywhere.

/// Application described by a `.desktop` file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DesktopEntry {
    /// Name in the requested language.
    pub name: String,
    /// Program of the `Exec` line, without its arguments.
    pub program: String,
    /// `Icon`: an icon name of the theme, or an absolute path.
    pub icon: String,
    /// `NoDisplay`: can be launched, but absent from the menus.
    pub hidden: bool,
    pub only_show_in: Vec<String>,
    pub not_show_in: Vec<String>,
    /// `Categories`, as written: "GTK;Game;".
    pub categories: String,
}

impl DesktopEntry {
    /// Should it be offered on this desktop (`XDG_CURRENT_DESKTOP`)?
    pub fn shown_on(&self, desktops: &str) -> bool {
        let current: Vec<&str> = desktops.split(':').filter(|d| !d.is_empty()).collect();
        let named = |list: &[String]| list.iter().any(|d| current.contains(&d.as_str()));
        !self.hidden
            && (self.only_show_in.is_empty() || named(&self.only_show_in))
            && !named(&self.not_show_in)
    }
}

/// "fr_FR.UTF-8": `fr_FR` first, then `fr`.
fn locale_keys(locale: &str) -> Vec<String> {
    let base = locale.split(['.', '@']).next().unwrap_or_default();
    let base = base.replace('-', "_");
    let language = base.split('_').next().unwrap_or_default().to_string();
    [base, language]
        .into_iter()
        .filter(|key| !key.is_empty())
        .collect()
}

/// Escape sequences in values.
fn unescape(value: &str) -> String {
    let mut result = String::with_capacity(value.len());
    let mut characters = value.chars();
    while let Some(character) = characters.next() {
        if character != '\\' {
            result.push(character);
            continue;
        }
        match characters.next() {
            Some('s') => result.push(' '),
            Some('t') => result.push('\t'),
            Some('n' | 'r') => result.push(' '),
            Some(other) => result.push(other),
            None => {}
        }
    }
    result
}

/// First word of `Exec` that is neither `env` nor a variable.
fn program(exec: &str) -> String {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut quoted = false;
    for character in exec.chars() {
        match character {
            '"' => quoted = !quoted,
            ' ' if !quoted => words.push(std::mem::take(&mut word)),
            other => word.push(other),
        }
    }
    words.push(word);
    words
        .into_iter()
        .filter(|w| !w.is_empty())
        .find(|w| w != "env" && !w.ends_with("/env") && !w.contains('='))
        .unwrap_or_default()
}

/// `None` if the file does not describe an application, or declares it deleted.
pub fn parse_desktop_entry(text: &str, locale: &str) -> Option<DesktopEntry> {
    let keys = locale_keys(locale);
    let mut entry = DesktopEntry::default();
    let mut inside = false;
    let mut application = false;
    // Rank of the best translation of the name: the lower, the better.
    let mut rank = usize::MAX;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            inside = line == "[Desktop Entry]";
            continue;
        }
        let Some((key, value)) = line.split_once('=').filter(|_| inside) else {
            continue;
        };
        let (key, value) = (key.trim(), value.trim());
        let list = || {
            value
                .split(';')
                .filter(|v| !v.is_empty())
                .map(str::to_string)
                .collect()
        };
        match key {
            "Type" => application = value == "Application",
            "Exec" => entry.program = program(&unescape(value)),
            "Icon" => entry.icon = unescape(value),
            "NoDisplay" => entry.hidden = value == "true",
            "Hidden" if value == "true" => return None,
            "OnlyShowIn" => entry.only_show_in = list(),
            "NotShowIn" => entry.not_show_in = list(),
            "Categories" => entry.categories = value.to_string(),
            _ => {
                let Some(rest) = key.strip_prefix("Name") else {
                    continue;
                };
                let found = if rest.is_empty() {
                    Some(keys.len())
                } else {
                    let language = rest.strip_prefix('[').and_then(|r| r.strip_suffix(']'));
                    keys.iter().position(|k| Some(k.as_str()) == language)
                };
                if let Some(found) = found.filter(|&found| found < rank) {
                    rank = found;
                    entry.name = unescape(value);
                }
            }
        }
    }
    (application && !entry.name.is_empty()).then_some(entry)
}

/// Sizes tried for an icon, closest to a 32 to 48 pixel display first. `0` is
/// the scalable folder. Small sizes (`24`, `22`, `16`) are checked after
/// scalable SVGs so crisp vectors beat blurry 16px PNGs.
const ICON_SIZES: [u32; 11] = [48, 64, 32, 96, 128, 256, 512, 0, 24, 22, 16];

/// Freedesktop icon theme contexts searched in priority order. `apps` comes
/// first; `places`, `devices`, `categories`, and `legacy` cover standard system
/// entries such as `user-desktop`, `computer`, and `system-file-manager`.
const ICON_CONTEXTS: &[&str] = &[
    "apps",
    "places",
    "devices",
    "categories",
    "legacy",
    "actions",
    "status",
    "mimetypes",
];

/// Reads `gtk-icon-theme-name` from GTK 3/4 `settings.ini` or GTK 2 `.gtkrc-2.0`.
pub fn parse_gtk_icon_theme(text: &str) -> Option<String> {
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with('[') {
            continue;
        }
        let Some((key, value)) = trimmed.split_once('=') else {
            continue;
        };
        if key.trim() == "gtk-icon-theme-name" {
            let theme = value.trim().trim_matches(['"', '\'']).trim();
            if !theme.is_empty() {
                return Some(theme.to_string());
            }
        }
    }
    None
}

/// Reads `Inherits=...` from the `[Icon Theme]` section of a theme's
/// `index.theme` file.
pub fn parse_theme_inherits(index_theme: &str) -> Vec<String> {
    let mut inside = false;
    for line in index_theme.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            inside = trimmed == "[Icon Theme]";
            continue;
        }
        if !inside {
            continue;
        }
        if let Some((key, value)) = trimmed.split_once('=')
            && key.trim() == "Inherits"
        {
            return value
                .split(',')
                .map(str::trim)
                .filter(|name| !name.is_empty())
                .map(str::to_string)
                .collect();
        }
    }
    Vec::new()
}

/// Where the file of an icon may be, best first. `name` is the `Icon` value of
/// a launcher; `data_dirs` are the `share` folders in order of precedence and
/// `themes` the icon themes to look into in priority order. Nothing is read
/// here: the caller keeps the first candidate that exists.
pub fn icon_candidates(name: &str, data_dirs: &[String], themes: &[String]) -> Vec<String> {
    let icon_roots: Vec<String> = data_dirs
        .iter()
        .map(|dir| format!("{}/icons", dir.trim_end_matches('/')))
        .collect();
    let pixmap_roots: Vec<String> = data_dirs
        .iter()
        .map(|dir| format!("{}/pixmaps", dir.trim_end_matches('/')))
        .collect();
    icon_candidates_in_roots(name, &icon_roots, &pixmap_roots, themes)
}

/// Like [`icon_candidates`], accepting explicit icon root directories (such as
/// `~/.icons` and `/usr/share/icons`) and pixmap directories separately.
pub fn icon_candidates_in_roots(
    name: &str,
    icon_roots: &[String],
    pixmap_roots: &[String],
    themes: &[String],
) -> Vec<String> {
    let name = name.trim();
    if name.is_empty() || name.contains("..") {
        return Vec::new();
    }
    if name.starts_with('/') {
        return vec![name.to_string()];
    }
    if name.contains('/') {
        return Vec::new();
    }
    let mut found = Vec::new();
    // Search theme-by-theme (Freedesktop Icon Theme Spec) so the active theme
    // and its inheritance chain beat lower-priority fallback themes.
    for theme in themes {
        for context in ICON_CONTEXTS {
            for size in ICON_SIZES {
                for root in icon_roots {
                    let root = root.trim_end_matches('/');
                    if size == 0 {
                        found.push(format!("{root}/{theme}/scalable/{context}/{name}.svg"));
                    } else {
                        found.push(format!("{root}/{theme}/{size}x{size}/{context}/{name}.png"));
                        found.push(format!("{root}/{theme}/{size}x{size}/{context}/{name}.svg"));
                        found.push(format!("{root}/{theme}/{context}/{size}/{name}.png"));
                        found.push(format!("{root}/{theme}/{context}/{size}/{name}.svg"));
                    }
                }
            }
        }
    }
    // Full-color pixmaps before monochrome symbolic fallbacks.
    for root in pixmap_roots {
        let root = root.trim_end_matches('/');
        found.push(format!("{root}/{name}.png"));
        found.push(format!("{root}/{name}.svg"));
    }
    // Symbolic SVG fallback for modern themes (such as Adwaita 46+) where
    // legacy names only ship as `-symbolic.svg`.
    let symbolic_name = if name.ends_with("-symbolic") {
        name.to_string()
    } else {
        format!("{name}-symbolic")
    };
    for theme in themes {
        for context in ICON_CONTEXTS {
            for root in icon_roots {
                let root = root.trim_end_matches('/');
                found.push(format!(
                    "{root}/{theme}/symbolic/{context}/{symbolic_name}.svg"
                ));
            }
        }
    }
    found
}

/// Personal folders declared by `~/.config/user-dirs.dirs` (their names are
/// translated: "Bureau", "Téléchargements"…). Without the file, the English
/// names.
pub fn user_folders(user_dirs: &str, home: &str) -> Vec<String> {
    let home = home.trim_end_matches('/');
    [
        ("DESKTOP", "Desktop"),
        ("DOCUMENTS", "Documents"),
        ("DOWNLOAD", "Downloads"),
        ("PICTURES", "Pictures"),
        ("MUSIC", "Music"),
        ("VIDEOS", "Videos"),
    ]
    .into_iter()
    .filter_map(|(key, default)| {
        let declared = user_dirs.lines().find_map(|line| {
            line.trim()
                .strip_prefix(&format!("XDG_{key}_DIR="))
                .map(|value| value.trim_matches('"').to_string())
        });
        let folder = match declared {
            Some(value) => value.replacen("$HOME", home, 1),
            None => format!("{home}/{default}"),
        };
        // "$HOME/" means the folder is disabled.
        let folder = folder.trim_end_matches('/').to_string();
        (!folder.is_empty() && folder != home).then_some(folder)
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = "[Desktop Entry]\n\
        Type=Application\n\
        Name=Files\n\
        Name[fr]=Fichiers\n\
        Name[fr_CA]=Classeur\n\
        Exec=env VAR=1 \"/opt/my tools/files\" --new %U\n\
        NotShowIn=KDE;\n\
        [Desktop Action new]\n\
        Name=Other\n\
        Exec=other\n";

    #[test]
    fn reads_the_main_group_in_the_right_language() {
        let entry = parse_desktop_entry(FILE, "fr_FR.UTF-8").unwrap();
        assert_eq!(entry.name, "Fichiers");
        assert_eq!(entry.program, "/opt/my tools/files");
        assert_eq!(parse_desktop_entry(FILE, "fr-CA").unwrap().name, "Classeur");
        assert_eq!(parse_desktop_entry(FILE, "de_DE").unwrap().name, "Files");
        assert!(entry.shown_on("ubuntu:GNOME"));
        assert!(!entry.shown_on("KDE"));
    }

    #[test]
    fn reads_the_icon() {
        let text = "[Desktop Entry]\nType=Application\nName=a\nIcon=org.gnome.Files";
        assert_eq!(
            parse_desktop_entry(text, "en").unwrap().icon,
            "org.gnome.Files"
        );
        assert_eq!(parse_desktop_entry(FILE, "en").unwrap().icon, "");
    }

    #[test]
    fn icon_candidates_follow_the_theme_layout() {
        let dirs = ["/usr/share".to_string()];
        let themes = ["Adwaita".to_string(), "hicolor".to_string()];
        let found = icon_candidates("files", &dirs, &themes);
        assert_eq!(found[0], "/usr/share/icons/Adwaita/48x48/apps/files.png");
        assert!(found.contains(&"/usr/share/icons/Adwaita/apps/64/files.png".to_string()));
        assert!(found.contains(&"/usr/share/icons/Adwaita/apps/48/files.svg".to_string()));
        assert!(found.contains(&"/usr/share/icons/Adwaita/scalable/places/files.svg".to_string()));
        assert!(found.contains(&"/usr/share/icons/Adwaita/48x48/legacy/files.png".to_string()));
        assert!(found.contains(&"/usr/share/icons/hicolor/scalable/apps/files.svg".to_string()));
        assert!(found.contains(&"/usr/share/pixmaps/files.svg".to_string()));
        assert!(
            found.contains(
                &"/usr/share/icons/Adwaita/symbolic/legacy/files-symbolic.svg".to_string()
            )
        );
        // Active theme scalable icon must come before fallback theme icons.
        let adwaita_svg = found
            .iter()
            .position(|p| p == "/usr/share/icons/Adwaita/scalable/apps/files.svg")
            .unwrap();
        let hicolor_png = found
            .iter()
            .position(|p| p == "/usr/share/icons/hicolor/48x48/apps/files.png")
            .unwrap();
        assert!(adwaita_svg < hicolor_png);
    }

    #[test]
    fn parses_gtk_icon_theme_and_index_inherits() {
        let gtk3 = "[Settings]\ngtk-theme-name=Adwaita-dark\ngtk-icon-theme-name=Papirus-Dark\n";
        assert_eq!(parse_gtk_icon_theme(gtk3).as_deref(), Some("Papirus-Dark"));

        let gtk2 = "# comment\ngtk-icon-theme-name = \"Adwaita\"\n";
        assert_eq!(parse_gtk_icon_theme(gtk2).as_deref(), Some("Adwaita"));

        assert_eq!(parse_gtk_icon_theme("[Settings]\n"), None);

        let index = "[Icon Theme]\nName=Adwaita\nInherits=AdwaitaLegacy, hicolor\n[16x16/apps]\nInherits=ignored\n";
        assert_eq!(
            parse_theme_inherits(index),
            vec!["AdwaitaLegacy".to_string(), "hicolor".to_string()]
        );
    }

    #[test]
    fn icon_names_cannot_leave_the_icon_folders() {
        let dirs = ["/usr/share".to_string()];
        let themes = ["hicolor".to_string()];
        assert_eq!(
            icon_candidates("/opt/app/icon.png", &dirs, &themes),
            ["/opt/app/icon.png"]
        );
        assert!(icon_candidates("../../etc/passwd", &dirs, &themes).is_empty());
        assert!(icon_candidates("a/b", &dirs, &themes).is_empty());
        assert!(icon_candidates("", &dirs, &themes).is_empty());
    }

    #[test]
    fn refuses_links_and_deleted_entries() {
        assert!(parse_desktop_entry("[Desktop Entry]\nType=Link\nName=a", "fr").is_none());
        let deleted = format!("[Desktop Entry]\nHidden=true\n{FILE}");
        assert!(parse_desktop_entry(&deleted, "fr").is_none());
        let hidden = "[Desktop Entry]\nType=Application\nName=a\nNoDisplay=true";
        assert!(!parse_desktop_entry(hidden, "fr").unwrap().shown_on("GNOME"));
    }

    #[test]
    fn user_folders_follow_the_declared_names() {
        let file = "XDG_DESKTOP_DIR=\"$HOME/Bureau\"\nXDG_MUSIC_DIR=\"$HOME/\"\n";
        let folders = user_folders(file, "/home/a");
        assert_eq!(folders[0], "/home/a/Bureau");
        assert!(folders.contains(&"/home/a/Documents".to_string()));
        assert!(
            !folders
                .iter()
                .any(|f| f.ends_with("Music") || f == "/home/a")
        );
    }
}
