//! Applications installées (fichiers `.desktop`) et dossiers personnels.

use std::collections::HashSet;
use std::env;
use std::path::{Path, PathBuf};

use lb_core::xdg;

pub struct Application {
    /// Nom du fichier sans `.desktop`, en minuscules.
    pub id: String,
    /// Nom dans la langue du système.
    pub name: String,
    /// Le fichier `.desktop`.
    pub path: String,
    /// Nom de l'exécutable lancé, en minuscules.
    pub program: String,
    /// À proposer dans les menus de ce bureau.
    pub shown: bool,
}

fn home() -> PathBuf {
    env::var_os("HOME").map(PathBuf::from).unwrap_or_default()
}

/// Dossiers des applications, le premier l'emportant sur les suivants.
fn folders() -> Vec<PathBuf> {
    let local = env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home().join(".local/share"));
    // Une AppImage ajoute les siens : ils ne contiennent que nous.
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

/// (identifiant, chemin) des lanceurs d'un dossier ; ceux d'un sous-dossier
/// portent son nom en préfixe.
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
        // Une définition personnelle remplace celle du système, même masquée.
        .filter(|(id, _)| seen.insert(id.clone()))
        .filter_map(|(id, path)| {
            let text = std::fs::read_to_string(&path).ok()?;
            let entry = xdg::parse_desktop_entry(&text, &locale)?;
            Some(Application {
                shown: entry.shown_on(&desktops),
                program: lb_core::memory::file_name(&entry.program),
                name: entry.name,
                path: path.to_string_lossy().into_owned(),
                id,
            })
        })
        .collect()
}

/// Bureau, Documents, Téléchargements… sous leur nom traduit.
pub fn user_folders() -> Vec<String> {
    let home = home();
    let config = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".config"));
    let declared = std::fs::read_to_string(config.join("user-dirs.dirs")).unwrap_or_default();
    xdg::user_folders(&declared, &home.to_string_lossy())
}
