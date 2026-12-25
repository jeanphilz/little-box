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
/// the scalable folder.
const ICON_SIZES: [u32; 8] = [48, 64, 32, 96, 128, 256, 512, 0];

/// Where the file of an icon may be, best first. `name` is the `Icon` value of
/// a launcher; `data_dirs` are the `share` folders in order of precedence and
/// `themes` the icon themes to look into (`hicolor` first). Nothing is read
/// here: the caller keeps the first candidate that exists.
pub fn icon_candidates(name: &str, data_dirs: &[String], themes: &[String]) -> Vec<String> {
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
    for size in ICON_SIZES {
        for dir in data_dirs {
            let dir = dir.trim_end_matches('/');
            for theme in themes {
                let folders = if size == 0 {
                    vec![format!("{dir}/icons/{theme}/scalable/apps")]
                } else {
                    vec![
                        format!("{dir}/icons/{theme}/{size}x{size}/apps"),
                        format!("{dir}/icons/{theme}/apps/{size}"),
                    ]
                };
                let extension = if size == 0 { "svg" } else { "png" };
                found.extend(
                    folders
                        .into_iter()
                        .map(|folder| format!("{folder}/{name}.{extension}")),
                );
            }
        }
    }
    for dir in data_dirs {
        let dir = dir.trim_end_matches('/');
        found.push(format!("{dir}/pixmaps/{name}.png"));
        found.push(format!("{dir}/pixmaps/{name}.svg"));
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
        let themes = ["hicolor".to_string(), "Adwaita".to_string()];
        let found = icon_candidates("files", &dirs, &themes);
        assert_eq!(found[0], "/usr/share/icons/hicolor/48x48/apps/files.png");
        assert!(found.contains(&"/usr/share/icons/Adwaita/apps/64/files.png".to_string()));
        assert!(found.contains(&"/usr/share/icons/hicolor/scalable/apps/files.svg".to_string()));
        assert_eq!(found.last().unwrap(), "/usr/share/pixmaps/files.svg");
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
