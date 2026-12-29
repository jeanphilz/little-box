//! Launcher index: installed applications and files from the chosen folders. It
//! is built in the background when the launcher first opens, then refreshed when
//! it gets old. The room is shared between the drives, so that a large one leaves
//! some to the others.

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use lb_core::search::{self, Reach};
use serde::Serialize;

const MAX_ENTRIES: usize = 150_000;
const MAX_DEPTH: usize = 10;
const REFRESH_AFTER: Duration = Duration::from_secs(300);
const SKIPPED: [&str; 4] = ["node_modules", "target", "AppData", "__pycache__"];
/// Folders of the system, at the root of a drive.
const SYSTEM: [&str; 12] = [
    "$RECYCLE.BIN",
    "$WinREAgent",
    "Config.Msi",
    "Documents and Settings",
    "MSOCache",
    "PerfLogs",
    "Program Files",
    "Program Files (x86)",
    "ProgramData",
    "Recovery",
    "System Volume Information",
    "Windows",
];

/// Where the files are searched.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Sources {
    /// Folders chosen by the user; empty: the personal folders.
    pub folders: Vec<String>,
    /// Whole drives, the internal ones first.
    pub drives: Vec<String>,
}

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
    sources: Sources,
    /// Some files were left out: there are too many.
    full: bool,
    /// Icons already read, by application path (`None`: it has none).
    icons: HashMap<String, Option<Arc<Vec<u8>>>>,
    /// Programs that the shortcuts open, already read.
    targets: HashMap<String, Option<String>>,
    /// Programs of the open windows: their icon can be read too.
    programs: HashSet<String>,
    /// Programs of the memory list: their icon can be read too.
    measured: HashSet<String>,
    /// Programs of the screen time: their icon can be read too.
    timed: HashSet<String>,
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
    pub fn refresh(&self, sources: Sources, on_ready: impl Fn() + Send + 'static) {
        {
            let mut state = self.lock();
            let fresh = state.built.is_some_and(|at| at.elapsed() < REFRESH_AFTER);
            if state.building || (fresh && state.sources == sources) {
                return;
            }
            state.building = true;
            state.sources = sources.clone();
        }
        let index = self.clone();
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
            let full = add_files(&sources, MAX_ENTRIES, &mut entries);
            entries.shrink_to_fit();
            {
                let mut state = index.lock();
                state.entries = Arc::new(entries);
                state.full = full;
                state.built = Some(Instant::now());
                state.building = false;
                // A shortcut can open another program since.
                state.targets.clear();
            }
            on_ready();
        });
    }

    pub fn is_building(&self) -> bool {
        self.lock().building
    }

    /// The limit was reached: some files cannot be found.
    pub fn is_full(&self) -> bool {
        self.lock().full
    }

    /// Accepts to read the icon of these programs.
    pub fn allow(&self, programs: impl Iterator<Item = String>) {
        self.lock().programs = programs.collect();
    }

    /// Same, for the programs of the memory list.
    pub fn allow_measured(&self, programs: impl Iterator<Item = String>) {
        self.lock().measured = programs.collect();
    }

    /// Same, for the programs of the screen time.
    pub fn allow_timed(&self, programs: impl Iterator<Item = String>) {
        self.lock().timed = programs.collect();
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
                || state.timed.contains(path)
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

    /// Program that a shortcut opens. Read once, then kept.
    #[cfg(windows)]
    pub fn target(
        &self,
        shortcut: &str,
        read: impl FnOnce(&str) -> Option<String>,
    ) -> Option<String> {
        if let Some(known) = self.lock().targets.get(shortcut) {
            return known.clone();
        }
        // Read outside of the lock: the shell can be slow.
        let target = read(shortcut);
        self.lock()
            .targets
            .insert(shortcut.to_string(), target.clone());
        target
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
        walk_menu(&menu, 0, entries);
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
    crate::desktop::user_folders()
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

/// Name to compare two folders.
fn same(path: &Path) -> String {
    let text = path.to_string_lossy();
    let text = text.trim_end_matches(std::path::MAIN_SEPARATOR);
    if cfg!(windows) {
        text.to_lowercase()
    } else {
        text.into()
    }
}

/// Folders still to read of one source, the closest to its root first: if the
/// room runs out, the deepest files are the ones left out.
struct Walk {
    pending: VecDeque<(PathBuf, usize)>,
    drive: bool,
}

impl Walk {
    fn new(roots: Vec<PathBuf>, drive: bool) -> Self {
        Self {
            pending: roots.into_iter().map(|root| (root, 0)).collect(),
            drive,
        }
    }

    /// Adds up to `room` entries; whole folders only, so that none is read twice.
    fn advance(&mut self, room: usize, roots: &HashSet<String>, entries: &mut Vec<Entry>) {
        let end = entries.len() + room;
        while entries.len() < end
            && let Some((folder, depth)) = self.pending.pop_front()
        {
            self.read(&folder, depth, roots, entries);
        }
    }

    fn read(
        &mut self,
        folder: &Path,
        depth: usize,
        roots: &HashSet<String>,
        entries: &mut Vec<Entry>,
    ) {
        let Ok(listing) = std::fs::read_dir(folder) else {
            return;
        };
        for item in listing.flatten() {
            let Ok(kind) = item.file_type() else { continue };
            let name = item.file_name().to_string_lossy().into_owned();
            // Symbolic links could loop.
            if kind.is_symlink() || name.starts_with('.') || name == "desktop.ini" {
                continue;
            }
            let path = item.path();
            if !kind.is_dir() {
                entries.push(entry("file", &name, &path));
                continue;
            }
            let is = |list: &[&str]| list.iter().any(|skip| name.eq_ignore_ascii_case(skip));
            if is(&SKIPPED) || (self.drive && depth == 0 && is(&SYSTEM)) {
                continue;
            }
            entries.push(entry("folder", &name, &path));
            // A source inside another one is read once, on its own.
            if depth < MAX_DEPTH && !roots.contains(&same(&path)) {
                self.pending.push_back((path, depth + 1));
            }
        }
    }
}

/// Reads the files of every source, `limit` entries at most. True if some were
/// left out.
fn add_files(sources: &Sources, limit: usize, entries: &mut Vec<Entry>) -> bool {
    // "D:/Work" and "D:\\Work" are the same folder.
    let clean = |path: &str| Path::new(path.trim()).components().collect::<PathBuf>();
    let mut folders: Vec<PathBuf> = if sources.folders.is_empty() {
        default_folders()
    } else {
        sources.folders.iter().map(|folder| clean(folder)).collect()
    };
    let drives: Vec<PathBuf> = sources.drives.iter().map(|drive| clean(drive)).collect();
    let mut roots = HashSet::new();
    folders.retain(|folder| roots.insert(same(folder)));
    let drives: Vec<_> = drives
        .into_iter()
        .filter(|drive| roots.insert(same(drive)))
        .collect();

    let mut walks = vec![Walk::new(folders, false)];
    walks.extend(drives.into_iter().map(|drive| Walk::new(vec![drive], true)));
    // Equal shares, then what some did not need goes to the others.
    loop {
        walks.retain(|walk| !walk.pending.is_empty());
        let room = limit.saturating_sub(entries.len());
        if walks.is_empty() || room == 0 {
            entries.truncate(limit);
            return !walks.is_empty();
        }
        let share = room.div_ceil(walks.len());
        for walk in &mut walks {
            let room = limit.saturating_sub(entries.len());
            walk.advance(share.min(room), &roots, entries);
        }
    }
}

/// Shortcuts of the Start menu.
#[cfg(windows)]
fn walk_menu(folder: &Path, depth: usize, entries: &mut Vec<Entry>) {
    let Ok(listing) = std::fs::read_dir(folder) else {
        return;
    };
    for item in listing.flatten() {
        let Ok(kind) = item.file_type() else { continue };
        if kind.is_symlink() {
            continue;
        }
        let name = item.file_name().to_string_lossy().into_owned();
        let path = item.path();
        if kind.is_dir() {
            if depth < MAX_DEPTH {
                walk_menu(&path, depth + 1, entries);
            }
        } else if let Some(title) = name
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
        let sources = Sources {
            folders: vec![root.to_string_lossy().into_owned()],
            drives: Vec::new(),
        };
        index.refresh(sources, move || {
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
    fn a_large_drive_leaves_room_for_the_others() {
        let root = std::env::temp_dir().join(format!("lb-share-{}", std::process::id()));
        let files = |folder: &str, count: usize| {
            std::fs::create_dir_all(root.join(folder)).unwrap();
            for n in 0..count {
                std::fs::write(root.join(folder).join(format!("{n}.txt")), "").unwrap();
            }
        };
        for n in 0..20 {
            files(&format!("large/{n}"), 10);
        }
        files("small", 5);
        files("small/Windows", 5);
        files("small/moved", 3);
        let path = |name: &str| root.join(name).to_string_lossy().into_owned();
        let sources = Sources {
            folders: vec![path("small/moved")],
            drives: vec![path("large"), path("small")],
        };
        let read = |limit| {
            let mut entries = Vec::new();
            let full = add_files(&sources, limit, &mut entries);
            let of = |name: &str| {
                let start = root.join(name);
                entries
                    .iter()
                    .filter(|e| Path::new(&*e.path).starts_with(&start))
                    .count()
            };
            (full, entries.len(), of("large"), of("small"))
        };
        let (short, all) = (read(60), read(1_000));
        std::fs::remove_dir_all(&root).unwrap();
        // 5 files, the folder moved there and its 3 files, once; not "Windows".
        assert_eq!(all, (false, 229, 220, 9));
        assert_eq!(short, (true, 60, 51, 9));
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
