//! Launcher index: installed applications and files from the chosen folders. It
//! is built in the background when the launcher first opens, then refreshed when
//! it gets old.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use lb_core::search;
use serde::Serialize;

const MAX_ENTRIES: usize = 150_000;
const MAX_DEPTH: usize = 10;
const REFRESH_AFTER: Duration = Duration::from_secs(300);
const SKIPPED: [&str; 5] = [
    "node_modules",
    "target",
    "AppData",
    "__pycache__",
    "$RECYCLE.BIN",
];

#[derive(Debug, Clone, Serialize)]
pub struct Entry {
    /// `app`, `folder` or `file`.
    pub kind: &'static str,
    pub name: String,
    pub path: String,
    #[serde(skip)]
    lower: String,
}

#[derive(Default)]
struct State {
    entries: Arc<Vec<Entry>>,
    built: Option<Instant>,
    building: bool,
    folders: Vec<String>,
    /// Icons already read, by application path (`None`: it has none).
    icons: HashMap<String, Option<Arc<Vec<u8>>>>,
}

#[derive(Clone, Default)]
pub struct Index(Arc<Mutex<State>>);

impl Index {
    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Rebuilds in the background if the index is missing, has aged or if the
    /// folders have changed. The old one stays usable meanwhile.
    pub fn refresh(&self, folders: &[String], on_ready: impl FnOnce() + Send + 'static) {
        {
            let mut state = self.lock();
            let fresh = state.built.is_some_and(|at| at.elapsed() < REFRESH_AFTER);
            if state.building || (fresh && state.folders == folders) {
                return;
            }
            state.building = true;
            state.folders = folders.to_vec();
        }
        let index = self.clone();
        let folders = folders.to_vec();
        std::thread::spawn(move || {
            let entries = build(&folders);
            {
                let mut state = index.lock();
                state.entries = Arc::new(entries);
                state.built = Some(Instant::now());
                state.building = false;
            }
            on_ready();
        });
    }

    pub fn is_building(&self) -> bool {
        self.lock().building
    }

    /// Icon of an application of the index. Read once, then kept; a path that
    /// is not an application of the index is refused.
    pub fn icon(
        &self,
        path: &str,
        read: impl FnOnce(&str) -> Option<Vec<u8>>,
    ) -> Option<Arc<Vec<u8>>> {
        {
            let state = self.lock();
            if let Some(known) = state.icons.get(path) {
                return known.clone();
            }
            if !state
                .entries
                .iter()
                .any(|entry| entry.kind == "app" && entry.path == path)
            {
                return None;
            }
        }
        // Read outside of the lock: the shell can be slow.
        let icon = read(path).map(Arc::new);
        self.lock().icons.insert(path.to_string(), icon.clone());
        icon
    }

    pub fn search(&self, query: &str, limit: usize) -> Vec<Entry> {
        let terms = search::terms(query);
        if terms.is_empty() {
            return Vec::new();
        }
        let entries = self.lock().entries.clone();
        let mut found: Vec<(i32, &Entry)> = entries
            .iter()
            .filter_map(|entry| {
                let bonus = match entry.kind {
                    "app" => 500,
                    "folder" => 50,
                    _ => 0,
                };
                search::score(&entry.lower, &terms).map(|score| (score + bonus, entry))
            })
            .collect();
        found.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.lower.cmp(&b.1.lower)));
        found
            .into_iter()
            .take(limit)
            .map(|(_, entry)| entry.clone())
            .collect()
    }
}

fn entry(kind: &'static str, name: &str, path: &Path) -> Entry {
    Entry {
        kind,
        name: name.to_string(),
        path: path.to_string_lossy().into_owned(),
        lower: name.to_lowercase(),
    }
}

#[cfg(windows)]
fn env_path(variable: &str, rest: &str) -> Option<PathBuf> {
    std::env::var_os(variable).map(|base| PathBuf::from(base).join(rest))
}

/// Start menu shortcuts.
#[cfg(windows)]
fn applications(entries: &mut Vec<Entry>) {
    for menu in [
        env_path("APPDATA", r"Microsoft\Windows\Start Menu\Programs"),
        env_path("ProgramData", r"Microsoft\Windows\Start Menu\Programs"),
    ]
    .into_iter()
    .flatten()
    {
        walk(&menu, 0, true, entries);
    }
}

/// User folders browsed when none is chosen.
#[cfg(windows)]
fn default_folders() -> Vec<PathBuf> {
    [
        "Desktop",
        "Documents",
        "Downloads",
        "Pictures",
        "Music",
        "Videos",
    ]
    .iter()
    .filter_map(|name| env_path("USERPROFILE", name))
    .collect()
}

/// Applications offered by the desktop menu.
#[cfg(target_os = "linux")]
fn applications(entries: &mut Vec<Entry>) {
    entries.extend(
        crate::desktop::applications()
            .into_iter()
            .filter(|app| app.shown)
            .map(|app| entry("app", &app.name, Path::new(&app.path))),
    );
}

#[cfg(target_os = "linux")]
fn default_folders() -> Vec<PathBuf> {
    crate::desktop::user_folders()
        .into_iter()
        .map(PathBuf::from)
        .collect()
}

fn build(folders: &[String]) -> Vec<Entry> {
    let mut entries = Vec::new();
    applications(&mut entries);
    entries.sort_by(|a, b| a.lower.cmp(&b.lower));
    entries.dedup_by(|a, b| a.lower == b.lower);

    let roots: Vec<PathBuf> = if folders.is_empty() {
        default_folders()
    } else {
        folders.iter().map(|f| PathBuf::from(f.trim())).collect()
    };
    for root in roots {
        walk(&root, 0, false, &mut entries);
    }
    entries
}

fn walk(folder: &Path, depth: usize, apps: bool, entries: &mut Vec<Entry>) {
    let Ok(listing) = std::fs::read_dir(folder) else {
        return;
    };
    for item in listing.flatten() {
        if entries.len() >= MAX_ENTRIES {
            return;
        }
        let Ok(kind) = item.file_type() else { continue };
        let name = item.file_name().to_string_lossy().into_owned();
        // Symbolic links could loop.
        if kind.is_symlink() || name.starts_with('.') || name == "desktop.ini" {
            continue;
        }
        let path = item.path();
        if kind.is_dir() {
            if SKIPPED.iter().any(|skip| name.eq_ignore_ascii_case(skip)) {
                continue;
            }
            if !apps {
                entries.push(entry("folder", &name, &path));
            }
            if depth < MAX_DEPTH {
                walk(&path, depth + 1, apps, entries);
            }
        } else if !apps {
            entries.push(entry("file", &name, &path));
        } else if let Some(title) = name
            // Windows Start menu.
            .strip_suffix(".lnk")
            .or_else(|| name.strip_suffix(".url"))
            && !title.to_lowercase().contains("uninstall")
        {
            entries.push(entry("app", title, &path));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_files_in_the_chosen_folders() {
        let root = std::env::temp_dir().join(format!("lb-index-{}", std::process::id()));
        std::fs::create_dir_all(root.join("sub/node_modules")).unwrap();
        std::fs::write(root.join("sub/zz-report-lb.txt"), "x").unwrap();
        std::fs::write(root.join("sub/node_modules/zz-report-lb.js"), "x").unwrap();

        let index = Index::default();
        let (done, ready) = std::sync::mpsc::channel();
        index.refresh(&[root.to_string_lossy().into_owned()], move || {
            done.send(()).unwrap();
        });
        ready.recv().unwrap();
        let found = index.search("ZZ-report-lb", 10);
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].kind, "file");
    }
}
