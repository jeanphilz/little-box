//! Launcher index: installed applications and files from the chosen folders. It
//! is built in the background when the launcher first opens, then refreshed when
//! it gets old.

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use lb_core::search::{self, Reach};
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

/// An application, a folder or a file. Kept small: there are many of them.
#[derive(Debug, Clone)]
struct Entry {
    /// `app`, `folder` or `file`.
    kind: &'static str,
    name: Box<str>,
    path: Box<str>,
    /// Name as it is compared; `None` if it is the same.
    folded: Option<Box<str>>,
    /// Group of an application (`lb_core::apps`); empty for the others.
    group: &'static str,
}

impl Entry {
    fn folded(&self) -> &str {
        self.folded.as_deref().unwrap_or(&self.name)
    }
}

/// A result of the search.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Found {
    pub kind: &'static str,
    pub name: String,
    pub path: String,
    pub score: i32,
}

/// An application, for the view of all of them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AppEntry {
    pub name: String,
    pub path: String,
    pub group: &'static str,
}

#[derive(Default)]
struct State {
    entries: Arc<Vec<Entry>>,
    built: Option<Instant>,
    building: bool,
    folders: Vec<String>,
    /// Icons already read, by application path (`None`: it has none).
    icons: HashMap<String, Option<Arc<Vec<u8>>>>,
    /// Programs of the open windows: their icon can be read too.
    programs: HashSet<String>,
    /// Programs of the memory list: their icon can be read too.
    measured: HashSet<String>,
}

#[derive(Clone, Default)]
pub struct Index(Arc<Mutex<State>>);

impl Index {
    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Rebuilds in the background if the index is missing, has aged or if the
    /// folders have changed. The old one stays usable meanwhile; the first time,
    /// the applications can be searched before the files are read. `on_ready` is
    /// called at each of these steps.
    pub fn refresh(&self, folders: &[String], on_ready: impl Fn() + Send + 'static) {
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
            let first = index.lock().entries.is_empty();
            let publish = |entries: &Vec<Entry>| {
                if first {
                    index.lock().entries = Arc::new(entries.clone());
                    on_ready();
                }
            };
            let mut entries = apps();
            publish(&entries);
            add_store_apps(&mut entries);
            publish(&entries);
            add_files(&folders, &mut entries);
            entries.shrink_to_fit();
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

    /// Accepts to read the icon of these programs.
    pub fn allow(&self, programs: impl Iterator<Item = String>) {
        self.lock().programs = programs.collect();
    }

    /// Same, for the programs of the memory list.
    pub fn allow_measured(&self, programs: impl Iterator<Item = String>) {
        self.lock().measured = programs.collect();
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
            let known = state.programs.contains(path)
                || state.measured.contains(path)
                || state
                    .entries
                    .iter()
                    .any(|entry| entry.kind == "app" && &*entry.path == path);
            if !known {
                return None;
            }
        }
        // Read outside of the lock: the shell can be slow.
        let icon = read(path).map(Arc::new);
        self.lock().icons.insert(path.to_string(), icon.clone());
        icon
    }

    /// The `limit` best entries. `habit` is a bonus by path.
    pub fn search(&self, query: &str, limit: usize, habit: impl Fn(&str) -> i32) -> Vec<Found> {
        let terms = search::terms(query);
        if terms.is_empty() || limit == 0 {
            return Vec::new();
        }
        let entries = self.lock().entries.clone();
        // Only the best ones are kept while going through: sorting tens of
        // thousands of results for a single letter would be the slowest part.
        let mut best: Vec<(i32, &Entry)> = Vec::with_capacity(limit + 1);
        for entry in entries.iter() {
            let score = match entry.kind {
                "app" => search::score(entry.folded(), &terms, Reach::Close).map(|s| s + 500),
                "folder" => search::score(entry.folded(), &terms, Reach::Exact).map(|s| s + 50),
                _ => search::score_file(entry.folded(), &entry.path, &terms),
            };
            let Some(score) = score else { continue };
            let score = score + habit(&entry.path);
            let at = best.partition_point(|&(other, known)| {
                (other, Reverse(known.folded())) >= (score, Reverse(entry.folded()))
            });
            if at < limit {
                best.insert(at, (score, entry));
                best.truncate(limit);
            }
        }
        best.into_iter()
            .map(|(score, entry)| found(entry, score))
            .collect()
    }

    /// Every application, by name.
    pub fn apps(&self) -> Vec<AppEntry> {
        let entries = self.lock().entries.clone();
        let mut list: Vec<&Entry> = entries
            .iter()
            .filter(|entry| entry.kind == "app" && !lb_core::apps::is_document(&entry.name))
            .collect();
        list.sort_by_key(|entry| entry.folded().to_owned());
        list.into_iter()
            .map(|entry| AppEntry {
                name: entry.name.to_string(),
                path: entry.path.to_string(),
                group: entry.group,
            })
            .collect()
    }
}

fn found(entry: &Entry, score: i32) -> Found {
    Found {
        kind: entry.kind,
        name: entry.name.to_string(),
        path: entry.path.to_string(),
        score,
    }
}

fn entry(kind: &'static str, name: &str, path: &Path) -> Entry {
    let folded = search::fold(name);
    Entry {
        kind,
        name: name.into(),
        path: path.to_string_lossy().into(),
        folded: (folded != name).then(|| folded.into()),
        group: "",
    }
}

fn app(name: &str, path: &Path, categories: &str) -> Entry {
    Entry {
        group: lb_core::apps::group(name, &path.to_string_lossy(), categories),
        ..entry("app", name, path)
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

/// Applications of the Microsoft Store have no shortcut (Paint, Calculator...).
/// Windows takes a few seconds to list them. At equal names, the shortcut wins.
#[cfg(windows)]
fn add_store_apps(entries: &mut Vec<Entry>) {
    entries.extend(
        crate::desktop::store_apps()
            .into_iter()
            .map(|(name, address)| app(&name, Path::new(&address), "")),
    );
    tidy(entries);
}

#[cfg(target_os = "linux")]
fn add_store_apps(_entries: &mut Vec<Entry>) {}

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
            .map(|app| self::app(&app.name, Path::new(&app.path), &app.categories)),
    );
}

#[cfg(target_os = "linux")]
fn default_folders() -> Vec<PathBuf> {
    crate::desktop::user_folders()
        .into_iter()
        .map(PathBuf::from)
        .collect()
}

fn apps() -> Vec<Entry> {
    let mut entries = Vec::new();
    applications(&mut entries);
    tidy(&mut entries);
    entries
}

/// One entry for each name: the first one stays.
fn tidy(entries: &mut Vec<Entry>) {
    entries.sort_by(|a, b| a.folded().cmp(b.folded()));
    entries.dedup_by(|a, b| a.folded() == b.folded());
}

fn add_files(folders: &[String], entries: &mut Vec<Entry>) {
    let roots: Vec<PathBuf> = if folders.is_empty() {
        default_folders()
    } else {
        folders.iter().map(|f| PathBuf::from(f.trim())).collect()
    };
    for root in roots {
        walk(&root, 0, false, entries);
    }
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
            entries.push(app(title, &path, ""));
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
        // Applications first, then the files.
        while index.is_building() {
            ready.recv().unwrap();
        }
        let found = index.search("ZZ-report-lb", 10, |_| 0);
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].kind, "file");
    }

    #[test]
    fn the_view_of_applications_leaves_out_documents_and_files() {
        let index = Index::default();
        index.lock().entries = Arc::new(vec![
            app("Zed", Path::new("z.lnk"), ""),
            app("Éditeur", Path::new("e.lnk"), ""),
            app("Zed Release Notes", Path::new("n.lnk"), ""),
            entry("file", "a.txt", Path::new("a.txt")),
        ]);
        let list = index.apps();
        let names: Vec<_> = list.iter().map(|a| (a.name.as_str(), a.group)).collect();
        assert_eq!(names, [("Éditeur", "other"), ("Zed", "development")]);
    }

    #[test]
    fn the_best_entries_come_first_and_habits_count() {
        let index = Index::default();
        let names = ["keynote.txt", "notes.txt", "note.txt", "my note.txt"];
        index.lock().entries = Arc::new(
            names
                .iter()
                .map(|name| entry("file", name, Path::new(name)))
                .collect(),
        );
        let search = |limit, habit: fn(&str) -> i32| {
            let found = index.search("note", limit, habit);
            found.into_iter().map(|f| f.name).collect::<Vec<_>>()
        };
        assert_eq!(
            search(10, |_| 0),
            ["note.txt", "notes.txt", "my note.txt", "keynote.txt"]
        );
        assert_eq!(search(2, |_| 0), ["note.txt", "notes.txt"]);
        let used = |path: &str| if path == "notes.txt" { 100 } else { 0 };
        assert_eq!(search(1, used), ["notes.txt"]);
    }
}
