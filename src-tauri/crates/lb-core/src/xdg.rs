//! Fichiers des bureaux Linux (conventions freedesktop) : lanceurs `.desktop` et
//! dossiers de l'utilisateur. Du texte seulement, testable partout.

/// Application décrite par un fichier `.desktop`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DesktopEntry {
    /// Nom dans la langue demandée.
    pub name: String,
    /// Programme de la ligne `Exec`, sans ses arguments.
    pub program: String,
    /// `NoDisplay` : lançable, mais absente des menus.
    pub hidden: bool,
    pub only_show_in: Vec<String>,
    pub not_show_in: Vec<String>,
}

impl DesktopEntry {
    /// Faut-il la proposer sur ce bureau (`XDG_CURRENT_DESKTOP`) ?
    pub fn shown_on(&self, desktops: &str) -> bool {
        let current: Vec<&str> = desktops.split(':').filter(|d| !d.is_empty()).collect();
        let named = |list: &[String]| list.iter().any(|d| current.contains(&d.as_str()));
        !self.hidden
            && (self.only_show_in.is_empty() || named(&self.only_show_in))
            && !named(&self.not_show_in)
    }
}

/// « fr_FR.UTF-8 » : `fr_FR` d'abord, puis `fr`.
fn locale_keys(locale: &str) -> Vec<String> {
    let base = locale.split(['.', '@']).next().unwrap_or_default();
    let base = base.replace('-', "_");
    let language = base.split('_').next().unwrap_or_default().to_string();
    [base, language]
        .into_iter()
        .filter(|key| !key.is_empty())
        .collect()
}

/// Séquences d'échappement des valeurs.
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

/// Premier mot de `Exec` qui n'est ni `env` ni une variable.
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

/// `None` si le fichier ne décrit pas une application, ou la déclare supprimée.
pub fn parse_desktop_entry(text: &str, locale: &str) -> Option<DesktopEntry> {
    let keys = locale_keys(locale);
    let mut entry = DesktopEntry::default();
    let mut inside = false;
    let mut application = false;
    // Rang de la meilleure traduction du nom : plus petit, mieux c'est.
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
            "NoDisplay" => entry.hidden = value == "true",
            "Hidden" if value == "true" => return None,
            "OnlyShowIn" => entry.only_show_in = list(),
            "NotShowIn" => entry.not_show_in = list(),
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

/// Dossiers personnels déclarés par `~/.config/user-dirs.dirs` (leurs noms sont
/// traduits : « Bureau », « Téléchargements »…). Sans fichier, les noms anglais.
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
        // « $HOME/ » signifie que le dossier est désactivé.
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
        Exec=env VAR=1 \"/opt/mes outils/files\" --new %U\n\
        NotShowIn=KDE;\n\
        [Desktop Action new]\n\
        Name=Autre\n\
        Exec=autre\n";

    #[test]
    fn reads_the_main_group_in_the_right_language() {
        let entry = parse_desktop_entry(FILE, "fr_FR.UTF-8").unwrap();
        assert_eq!(entry.name, "Fichiers");
        assert_eq!(entry.program, "/opt/mes outils/files");
        assert_eq!(parse_desktop_entry(FILE, "fr-CA").unwrap().name, "Classeur");
        assert_eq!(parse_desktop_entry(FILE, "de_DE").unwrap().name, "Files");
        assert!(entry.shown_on("ubuntu:GNOME"));
        assert!(!entry.shown_on("KDE"));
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
