//! Disk space analysis: parallel traversal, without following links. Sizes are
//! the space taken on disk, which the size of a file may not tell: sparse and
//! compressed files take less, and files that only exist in the cloud nothing.

mod listing;

use std::collections::{BinaryHeap, HashMap, HashSet, VecDeque};
use std::ffi::OsStr;
use std::fs::Metadata;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::{cmp::Reverse, io};

use serde::Serialize;

/// Files detailed per folder; the smallest are grouped together.
const FILES_PER_FOLDER: usize = 200;
const LARGEST: usize = 100;
const TYPES: usize = 20;
/// Two-level map: detailed folders, then entries per folder.
const NESTED_FOLDERS: usize = 40;
const NESTED_ENTRIES: usize = 60;
const MAX_ENTRIES: usize = 500;

/// File families, which give the map its colours: photos, videos and music;
/// programs; documents and archives; the rest.
const FAMILIES: usize = 4;
const OTHER: usize = FAMILIES - 1;
const EXTENSIONS: [&[&str]; OTHER] = [
    &[
        "3gp", "aac", "aiff", "arw", "avi", "avif", "bmp", "cr2", "dng", "flac", "flv", "gif",
        "heic", "heif", "ico", "jpeg", "jpg", "m4a", "m4v", "mkv", "mov", "mp3", "mp4", "mpeg",
        "mpg", "nef", "ogg", "opus", "png", "psd", "raw", "svg", "tif", "tiff", "wav", "webm",
        "webp", "wma", "wmv",
    ],
    &[
        "apk", "appimage", "appx", "bin", "cab", "deb", "dll", "drv", "efi", "exe", "jar", "msi",
        "msix", "msp", "mui", "node", "ocx", "pyd", "rpm", "so", "sys",
    ],
    &[
        "7z", "bz2", "csv", "doc", "docx", "epub", "gz", "img", "iso", "md", "odp", "ods", "odt",
        "pdf", "ppt", "pptx", "rar", "rtf", "tar", "txt", "vhd", "vhdx", "xls", "xlsx", "xz",
        "zip", "zst",
    ],
];

fn extension_of(name: &OsStr) -> String {
    Path::new(name)
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

fn family(extension: &str) -> usize {
    EXTENSIONS
        .iter()
        .position(|known| known.contains(&extension))
        .unwrap_or(OTHER)
}

/// A size filed under its family.
fn only(family: usize, size: u64) -> [u64; FAMILIES] {
    let mut sizes = [0; FAMILIES];
    sizes[family] = size;
    sizes
}

/// Progress, read during the scan.
#[derive(Default)]
pub struct Progress {
    pub files: AtomicU64,
    pub bytes: AtomicU64,
}

/// A name in `Contents::names`, from the start of the names of its folder.
#[derive(Clone, Copy, Default)]
struct Name {
    start: u32,
    length: u32,
}

/// A detailed file. There are millions of them on a drive: 16 bytes each.
struct File {
    size: u64,
    name: Name,
}

/// Up to millions of them too: 72 bytes each. What can be worked out from the
/// rest is not stored.
#[derive(Default)]
struct Folder {
    /// Size per file family, subfolders included. They add up to its size.
    families: [u64; FAMILIES],
    /// Where the names of its contents start.
    names: u64,
    /// Its own name, among those of its parent.
    name: Name,
    /// Number of files, subfolders included.
    count: u32,
    /// The root is its own parent.
    parent: u32,
    /// Its subfolders follow each other.
    first_folder: u32,
    folders: u32,
    /// The biggest files, from largest to smallest, follow each other too.
    first_file: u32,
    /// At most `FILES_PER_FOLDER`.
    files: u8,
    /// Deleted from disk since the scan.
    removed: bool,
}

impl Folder {
    /// Subfolders included.
    fn size(&self) -> u64 {
        self.families.iter().sum()
    }
}

/// Everything a scan found, in three blocks. One allocation for each name and
/// each list took several times more memory.
#[derive(Default)]
struct Contents {
    folders: Vec<Folder>,
    files: Vec<File>,
    /// Names one after the other, as `OsStr::as_encoded_bytes` gives them.
    names: Vec<u8>,
}

/// Numbers are stored on 32 bits: memory runs out long before they do.
fn short(number: usize) -> u32 {
    u32::try_from(number).expect("too many items to scan")
}

impl Contents {
    /// Stores a name of the folder whose names start at `names`.
    fn add_name(&mut self, names: usize, name: &OsStr) -> Name {
        let start = short(self.names.len() - names);
        let bytes = name.as_encoded_bytes();
        self.names.extend_from_slice(bytes);
        Name {
            start,
            length: short(bytes.len()),
        }
    }

    /// `name`, which belongs to the contents of `folder`.
    fn name(&self, folder: &Folder, name: Name) -> &OsStr {
        let start = folder.names as usize + name.start as usize;
        let bytes = &self.names[start..start + name.length as usize];
        // SAFETY: `add_name` stored exactly these bytes, from a whole `OsStr`.
        unsafe { OsStr::from_encoded_bytes_unchecked(bytes) }
    }

    fn folder_name(&self, id: usize) -> &OsStr {
        let folder = &self.folders[id];
        self.name(&self.folders[folder.parent as usize], folder.name)
    }

    /// Numbers of the subfolders.
    fn subfolders(&self, id: usize) -> impl Iterator<Item = usize> {
        let folder = &self.folders[id];
        let first = folder.first_folder as usize;
        (first..first + folder.folders as usize).filter(|&child| !self.folders[child].removed)
    }

    /// Detailed files with their name, from largest to smallest.
    fn files(&self, id: usize) -> impl Iterator<Item = (&OsStr, u64)> {
        let folder = &self.folders[id];
        let first = folder.first_file as usize;
        self.files[first..first + usize::from(folder.files)]
            .iter()
            .map(|file| (self.name(folder, file.name), file.size))
    }

    /// Path of a folder; `root` is the path of the first one.
    fn path(&self, root: &Path, id: usize) -> PathBuf {
        let mut names = Vec::new();
        let mut current = id;
        while let Some(parent) = self.parent(current) {
            names.push(self.folder_name(current));
            current = parent;
        }
        let mut path = root.to_path_buf();
        path.extend(names.iter().rev());
        path
    }

    /// `None` for the root.
    fn parent(&self, id: usize) -> Option<usize> {
        (id != 0).then(|| self.folders[id].parent as usize)
    }
}

/// Result of a scan. Folder 0 is the root.
pub struct Tree {
    root: PathBuf,
    contents: Contents,
    /// Lowercase extension: number of files and size.
    types: HashMap<String, (u64, u64)>,
    /// Unreadable folders (missing permissions).
    errors: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Folder,
    File,
    /// Small files grouped together.
    Others,
}

#[derive(Debug, Clone, Serialize)]
pub struct Entry {
    pub kind: Kind,
    /// Folder number, or rank of the file within the displayed folder.
    pub id: usize,
    pub name: String,
    pub size: u64,
    /// Number of files contained.
    pub count: u64,
    /// Why it cannot be deleted from here (filled in by the application).
    pub locked: Option<Reason>,
    /// Size per file family.
    pub families: [u64; FAMILIES],
    pub children: Vec<Entry>,
}

#[derive(Debug, Serialize)]
pub struct Crumb {
    pub id: usize,
    pub name: String,
}

#[derive(Debug, Serialize)]
pub struct View {
    pub id: usize,
    pub path: String,
    pub size: u64,
    pub count: u64,
    pub errors: u64,
    /// From the root to the displayed folder.
    pub crumbs: Vec<Crumb>,
    pub entries: Vec<Entry>,
}

#[derive(Debug, Serialize)]
pub struct Type {
    pub extension: String,
    pub family: usize,
    pub count: u64,
    pub size: u64,
}

#[derive(Debug, Serialize)]
pub struct Large {
    pub folder: usize,
    pub file: usize,
    pub path: String,
    pub family: usize,
    pub size: u64,
    pub locked: Option<Reason>,
}

#[derive(Debug, Serialize)]
pub struct Summary {
    pub types: Vec<Type>,
    pub largest: Vec<Large>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// On Linux, do not leave the scanned file system (`/proc`, mounted disks).
#[cfg(unix)]
fn device(metadata: &Metadata) -> u64 {
    use std::os::unix::fs::MetadataExt;
    metadata.dev()
}

#[cfg(not(unix))]
fn device(_metadata: &Metadata) -> u64 {
    0
}

/// Real path, without the `\\?\` prefix that Windows adds.
pub fn resolve(path: &Path) -> io::Result<PathBuf> {
    let mut text = path.as_os_str().to_os_string();
    // "C:" means the drive's current folder, not its root.
    if cfg!(windows) && text.to_string_lossy().ends_with(':') {
        text.push("\\");
    }
    let real = std::fs::canonicalize(text)?;
    let shown = real.to_string_lossy();
    Ok(match shown.strip_prefix(r"\\?\") {
        Some(rest) if rest.as_bytes().get(1) == Some(&b':') => PathBuf::from(rest),
        _ => real,
    })
}

/// Parts of a path, comparable with each other.
fn parts(path: &Path) -> Vec<String> {
    path.components()
        .filter(|part| !matches!(part, Component::CurDir))
        .map(|part| {
            let text = part.as_os_str().to_string_lossy();
            if cfg!(windows) {
                text.to_lowercase()
            } else {
                text.into_owned()
            }
        })
        .collect()
}

/// True if `path` must not be deleted: a root, a folder of `sealed` or its
/// contents, or anything that would take a folder of `sealed` or `kept` along.
pub fn is_protected(path: &Path, sealed: &[PathBuf], kept: &[PathBuf]) -> bool {
    let target = parts(path);
    if path.parent().is_none() || target.is_empty() {
        return true;
    }
    sealed.iter().map(|p| parts(p)).any(|sealed| {
        !sealed.is_empty() && (target.starts_with(&sealed) || sealed.starts_with(&target))
    }) || kept.iter().any(|kept| parts(kept).starts_with(&target))
}

/// Why an item must stay.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Reason {
    /// The system, or an installed program, needs it.
    System,
    /// It belongs to a user account: its registry, or the files of someone else.
    Account,
    /// Folder that holds others to keep; what is inside stays free.
    Folder,
}

/// How the system marks an item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    None,
    /// System: many folders of the user are too, those with their own icon.
    System,
    /// System and hidden, as Windows does for what must not be touched.
    Sealed,
}

/// Attributes of the item itself, not of what a link points to.
#[cfg(windows)]
pub fn mark(path: &Path) -> Mark {
    use std::os::windows::fs::MetadataExt;
    const HIDDEN: u32 = 0x2;
    const SYSTEM: u32 = 0x4;
    let attributes = path.symlink_metadata().map_or(0, |m| m.file_attributes());
    match (attributes & SYSTEM != 0, attributes & HIDDEN != 0) {
        (true, true) => Mark::Sealed,
        (true, false) => Mark::System,
        _ => Mark::None,
    }
}

#[cfg(not(windows))]
pub fn mark(_path: &Path) -> Mark {
    Mark::None
}

/// What must not be deleted.
#[derive(Debug, Default)]
pub struct Guard {
    /// Folders and files to keep, along with their contents.
    pub sealed: Vec<PathBuf>,
    /// Folders to keep, but whose contents remain free.
    pub kept: Vec<PathBuf>,
    /// Drives: what the system marks at their root stays.
    pub drives: Vec<PathBuf>,
    /// Folders that hold the user accounts (`C:\Users`).
    pub accounts: Vec<PathBuf>,
    /// Accounts whose files can be deleted: ours, and the public one.
    pub open: Vec<PathBuf>,
}

impl Guard {
    /// `None` if the item can be deleted. `mark` reads the attributes.
    pub fn reason(&self, path: &Path, mark: impl Fn(&Path) -> Mark) -> Option<Reason> {
        let target = parts(path);
        let inside = |folder: &PathBuf| {
            let folder = parts(folder);
            !folder.is_empty() && target.starts_with(&folder)
        };
        if path.parent().is_none() || self.sealed.iter().any(inside) {
            return Some(Reason::System);
        }
        let under = |folder: &PathBuf| {
            let folder = parts(folder);
            (!folder.is_empty() && target.starts_with(&folder)).then_some(folder.len())
        };
        // Same item, cut after `count` parts.
        let start = |count: usize| path.components().take(count).collect::<PathBuf>();

        let mut homes: Vec<usize> = self.open.iter().filter_map(under).collect();
        for accounts in self.accounts.iter().filter_map(under) {
            if target.len() == accounts {
                return Some(Reason::Folder);
            }
            // Someone else's, or the model of the new accounts.
            if homes.is_empty() {
                return Some(Reason::Account);
            }
            homes.push(accounts + 1);
        }
        for &home in &homes {
            // Registry of the account and its logs.
            if target
                .get(home)
                .is_some_and(|name| name.starts_with("ntuser."))
            {
                return Some(Reason::Account);
            }
        }
        // First item under the root of a drive or of an account.
        for root in self.drives.iter().filter_map(under).chain(homes) {
            if target.len() <= root {
                continue;
            }
            match mark(&start(root + 1)) {
                Mark::Sealed => return Some(Reason::System),
                Mark::System if target.len() == root + 1 => return Some(Reason::System),
                _ => {}
            }
        }
        is_protected(path, &self.sealed, &self.kept).then_some(Reason::Folder)
    }
}

struct Queue {
    /// Folder numbers only: a whole path for each would weigh on the peak.
    pending: VecDeque<usize>,
    /// Folders being read: they may add more.
    active: usize,
}

struct Shared<'a> {
    root: &'a Path,
    queue: Mutex<Queue>,
    ready: Condvar,
    contents: Mutex<Contents>,
    types: Mutex<HashMap<String, (u64, u64)>>,
    /// Files with several names already counted.
    seen: Mutex<HashSet<u64>>,
    errors: AtomicU64,
    device: u64,
    cancel: &'a AtomicBool,
    progress: &'a Progress,
}

impl Shared<'_> {
    fn next(&self) -> Option<usize> {
        let mut queue = lock(&self.queue);
        loop {
            if self.cancel.load(Ordering::Relaxed) {
                break;
            }
            if let Some(id) = queue.pending.pop_front() {
                queue.active += 1;
                return Some(id);
            }
            if queue.active == 0 {
                break;
            }
            queue = self
                .ready
                .wait(queue)
                .unwrap_or_else(PoisonError::into_inner);
        }
        self.ready.notify_all();
        None
    }

    fn read(&self, id: usize, path: &Path, types: &mut HashMap<String, (u64, u64)>) {
        let mut files = Vec::new();
        let mut folders = Vec::new();
        let mut families = [0; FAMILIES];
        match listing::read(path, self.device) {
            Ok(mut items) => {
                {
                    // Its space goes to the first name met.
                    let mut seen = lock(&self.seen);
                    for item in &mut items {
                        if item.identity.is_some_and(|number| !seen.insert(number)) {
                            item.size = 0;
                        }
                    }
                }
                for item in items {
                    let listing::Item {
                        name, folder, size, ..
                    } = item;
                    if folder {
                        folders.push(name);
                        continue;
                    }
                    let extension = extension_of(&name);
                    families[family(&extension)] += size;
                    let total = types.entry(extension).or_default();
                    total.0 += 1;
                    total.1 += size;
                    files.push((name, size));
                }
            }
            Err(_) => {
                self.errors.fetch_add(1, Ordering::Relaxed);
            }
        }

        let count = files.len();
        let size: u64 = families.iter().sum();
        self.progress
            .files
            .fetch_add(count as u64, Ordering::Relaxed);
        self.progress.bytes.fetch_add(size, Ordering::Relaxed);
        files.sort_unstable_by_key(|&(_, size)| Reverse(size));
        files.truncate(FILES_PER_FOLDER);

        let children = {
            let mut all = lock(&self.contents);
            let names = all.names.len();
            let first_folder = all.folders.len();
            let first_file = all.files.len();
            for name in &folders {
                let name = all.add_name(names, name);
                all.folders.push(Folder {
                    name,
                    parent: short(id),
                    ..Default::default()
                });
            }
            for (name, size) in &files {
                let name = all.add_name(names, name);
                all.files.push(File { size: *size, name });
            }
            let folder = &mut all.folders[id];
            folder.families = families;
            folder.names = names as u64;
            folder.count = short(count);
            folder.first_folder = short(first_folder);
            folder.folders = short(folders.len());
            folder.first_file = short(first_file);
            folder.files = files.len() as u8;
            first_folder..first_folder + folders.len()
        };

        let mut queue = lock(&self.queue);
        queue.pending.extend(children);
        queue.active -= 1;
        self.ready.notify_all();
    }

    fn work(&self) {
        let mut types = HashMap::new();
        while let Some(id) = self.next() {
            let path = lock(&self.contents).path(self.root, id);
            self.read(id, &path, &mut types);
        }
        let mut shared = lock(&self.types);
        for (extension, (count, size)) in types {
            let total = shared.entry(extension).or_default();
            total.0 += count;
            total.1 += size;
        }
    }
}

/// Scans `root`. `None` if the scan is cancelled.
pub fn scan(root: &Path, cancel: &AtomicBool, progress: &Progress) -> io::Result<Option<Tree>> {
    let root = resolve(root)?;
    let metadata = std::fs::metadata(&root)?;
    if !metadata.is_dir() {
        return Err(io::ErrorKind::NotADirectory.into());
    }
    let shared = Shared {
        root: &root,
        queue: Mutex::new(Queue {
            pending: VecDeque::from([0]),
            active: 0,
        }),
        ready: Condvar::new(),
        contents: Mutex::new(Contents {
            folders: vec![Folder::default()],
            ..Default::default()
        }),
        types: Mutex::default(),
        seen: Mutex::default(),
        errors: AtomicU64::new(0),
        device: device(&metadata),
        cancel,
        progress,
    };
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get().min(8));
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| shared.work());
        }
    });
    if cancel.load(Ordering::Relaxed) {
        return Ok(None);
    }

    let Shared {
        contents,
        types,
        errors,
        seen,
        ..
    } = shared;
    // Freed before the blocks are copied to their final size.
    drop(seen);
    let mut contents = contents
        .into_inner()
        .unwrap_or_else(PoisonError::into_inner);
    contents.folders.shrink_to_fit();
    contents.files.shrink_to_fit();
    contents.names.shrink_to_fit();
    // A child always comes after its parent: walking backwards adds them up.
    for index in (1..contents.folders.len()).rev() {
        let folder = &contents.folders[index];
        let (parent, count, families) = (folder.parent, folder.count, folder.families);
        let parent = &mut contents.folders[parent as usize];
        parent.count = parent.count.saturating_add(count);
        for (total, part) in parent.families.iter_mut().zip(families) {
            *total += part;
        }
    }
    Ok(Some(Tree {
        root,
        contents,
        types: types.into_inner().unwrap_or_else(PoisonError::into_inner),
        errors: errors.into_inner(),
    }))
}

impl Tree {
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Number of the folder at `path`, or else of the closest of its parents
    /// that the scan found. The root for a path outside of it.
    pub fn closest(&self, path: &Path) -> usize {
        let mut current = 0;
        for name in path.strip_prefix(&self.root).into_iter().flatten() {
            let child = self
                .contents
                .subfolders(current)
                .find(|&child| self.contents.folder_name(child) == name);
            let Some(child) = child else { break };
            current = child;
        }
        current
    }

    /// Path of a folder, or of its file of rank `file`.
    pub fn path(&self, folder: usize, file: Option<usize>) -> Option<PathBuf> {
        if folder >= self.contents.folders.len() {
            return None;
        }
        let mut path = self.contents.path(&self.root, folder);
        if let Some(index) = file {
            path.push(self.contents.files(folder).nth(index)?.0);
        }
        Some(path)
    }

    fn name(&self, folder: usize) -> String {
        if folder == 0 {
            self.root.to_string_lossy().into_owned()
        } else {
            self.contents
                .folder_name(folder)
                .to_string_lossy()
                .into_owned()
        }
    }

    /// Contents of a folder, from biggest to smallest.
    fn entries(&self, id: usize, limit: usize) -> Vec<Entry> {
        let folder = &self.contents.folders[id];
        let folders = self.contents.subfolders(id).map(|child| {
            let folder = &self.contents.folders[child];
            Entry {
                kind: Kind::Folder,
                id: child,
                name: self.name(child),
                size: folder.size(),
                count: folder.count.into(),
                locked: None,
                families: folder.families,
                children: Vec::new(),
            }
        });
        let files = self
            .contents
            .files(id)
            .enumerate()
            .map(|(index, (name, size))| Entry {
                kind: Kind::File,
                id: index,
                name: name.to_string_lossy().into_owned(),
                size,
                count: 1,
                locked: None,
                families: only(family(&extension_of(name)), size),
                children: Vec::new(),
            });
        let mut entries: Vec<Entry> = folders.chain(files).collect();
        entries.sort_by_key(|e| Reverse(e.size));

        // What is not shown: the files not detailed, and the smallest entries.
        let (mut count, mut size) = (u64::from(folder.count), folder.size());
        for shown in entries.iter().take(limit) {
            count = count.saturating_sub(shown.count);
            size = size.saturating_sub(shown.size);
        }
        entries.truncate(limit);
        if count > 0 {
            entries.push(Entry {
                kind: Kind::Others,
                id: 0,
                name: String::new(),
                size,
                count,
                locked: None,
                families: only(OTHER, size),
                children: Vec::new(),
            });
        }
        entries
    }

    pub fn view(&self, id: usize) -> Option<View> {
        let folder = self.contents.folders.get(id)?;
        let mut crumbs = Vec::new();
        let mut current = Some(id);
        while let Some(index) = current {
            crumbs.push(Crumb {
                id: index,
                name: self.name(index),
            });
            current = self.contents.parent(index);
        }
        crumbs.reverse();

        let mut entries = self.entries(id, MAX_ENTRIES);
        for entry in entries
            .iter_mut()
            .filter(|e| e.kind == Kind::Folder)
            .take(NESTED_FOLDERS)
        {
            entry.children = self.entries(entry.id, NESTED_ENTRIES);
        }
        Some(View {
            id,
            path: self.path(id, None)?.to_string_lossy().into_owned(),
            size: folder.size(),
            count: folder.count.into(),
            errors: self.errors,
            crumbs,
            entries,
        })
    }

    /// File types and biggest files of the whole scan.
    pub fn summary(&self) -> Summary {
        let mut types: Vec<Type> = self
            .types
            .iter()
            .map(|(extension, &(count, size))| Type {
                extension: extension.clone(),
                family: family(extension),
                count,
                size,
            })
            .collect();
        types.sort_by_key(|t| Reverse(t.size));
        types.truncate(TYPES);

        // The biggest are among the detailed files of each folder.
        let mut heap: BinaryHeap<Reverse<(u64, usize, usize)>> = BinaryHeap::new();
        let mut pending = vec![0];
        while let Some(id) = pending.pop() {
            pending.extend(self.contents.subfolders(id));
            for (index, (_, size)) in self.contents.files(id).enumerate() {
                heap.push(Reverse((size, id, index)));
                if heap.len() > LARGEST {
                    heap.pop();
                }
            }
        }
        let largest = heap
            .into_sorted_vec()
            .into_iter()
            .filter_map(|Reverse((size, folder, file))| {
                Some(Large {
                    folder,
                    file,
                    family: family(&extension_of(self.contents.files(folder).nth(file)?.0)),
                    path: self
                        .path(folder, Some(file))?
                        .to_string_lossy()
                        .into_owned(),
                    size,
                    locked: None,
                })
            })
            .collect();
        Summary { types, largest }
    }

    /// Removes from the tree an item deleted from disk.
    pub fn remove(&mut self, folder: usize, file: Option<usize>) {
        let Some(entry) = self.contents.folders.get_mut(folder) else {
            return;
        };
        let (mut current, count, families) = match file {
            Some(index) if index < usize::from(entry.files) => {
                let first = entry.first_file as usize;
                let last = first + usize::from(entry.files);
                entry.files -= 1;
                // The next ones move up; the freed place is no longer read.
                self.contents.files[first + index..last].rotate_left(1);
                let file = &self.contents.files[last - 1];
                let name = self
                    .contents
                    .name(&self.contents.folders[folder], file.name);
                let families = only(family(&extension_of(name)), file.size);
                (Some(folder), 1, families)
            }
            None if folder != 0 && !entry.removed => {
                entry.removed = true;
                (Some(entry.parent as usize), entry.count, entry.families)
            }
            _ => return,
        };
        while let Some(index) = current {
            let entry = &mut self.contents.folders[index];
            entry.count = entry.count.saturating_sub(count);
            for (total, part) in entry.families.iter_mut().zip(families) {
                *total = total.saturating_sub(part);
            }
            current = self.contents.parent(index);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    struct Temp(PathBuf);

    impl Temp {
        fn new(name: &str) -> Self {
            let path =
                std::env::temp_dir().join(format!("little-box-disk-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        fn file(&self, relative: &str, size: usize) {
            let path = self.0.join(relative);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, vec![1; size]).unwrap();
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn analyse(temp: &Temp) -> Tree {
        scan(&temp.0, &AtomicBool::new(false), &Progress::default())
            .unwrap()
            .unwrap()
    }

    fn summary_of(entries: &[Entry]) -> Vec<(&str, Kind, u64)> {
        entries
            .iter()
            .map(|e| (e.name.as_str(), e.kind, e.count))
            .collect()
    }

    #[test]
    fn a_new_scan_finds_the_folder_again_or_its_parent() {
        let temp = Temp::new("closest");
        temp.file("video/old/clip.mp4", 1_000);
        let tree = analyse(&temp);
        let shown = tree.path(tree.closest(&tree.root().join("video/old")), None);
        let shown = shown.unwrap();
        assert!(shown.ends_with("old"));

        fs::remove_dir_all(&shown).unwrap();
        let tree = analyse(&temp);
        let parent = tree.path(tree.closest(&shown), None).unwrap();
        assert!(parent.ends_with("video"));
        assert_eq!(tree.closest(Path::new("elsewhere")), 0);
    }

    #[test]
    fn sizes_add_up_and_entries_are_sorted() {
        let temp = Temp::new("sizes");
        temp.file("a.txt", 10_000);
        temp.file("video/big.mp4", 200_000);
        temp.file("video/old/clip.MP4", 50_000);
        let mut tree = analyse(&temp);

        let view = tree.view(0).unwrap();
        assert_eq!(view.count, 3);
        assert_eq!(
            summary_of(&view.entries),
            [("video", Kind::Folder, 2), ("a.txt", Kind::File, 1)]
        );
        assert_eq!(view.size, view.entries.iter().map(|e| e.size).sum::<u64>());
        assert_eq!(
            summary_of(&view.entries[0].children),
            [("big.mp4", Kind::File, 1), ("old", Kind::Folder, 1)]
        );

        assert_eq!(view.entries[0].families[0], view.entries[0].size);
        assert_eq!(view.entries[1].families[2], view.entries[1].size);

        let summary = tree.summary();
        assert_eq!(summary.types[0].extension, "mp4");
        assert_eq!((summary.types[0].family, summary.largest[0].family), (0, 0));
        assert_eq!(summary.types[0].count, 2);
        assert!(summary.largest[0].path.ends_with("big.mp4"));

        let video = view.entries[0].id;
        assert!(tree.view(video).unwrap().path.ends_with("video"));
        let before = tree.view(0).unwrap().size;
        let big = &summary.largest[0];
        tree.remove(big.folder, Some(big.file));
        assert!(tree.view(0).unwrap().size < before);
        assert_eq!(tree.view(0).unwrap().count, 2);
        tree.remove(video, None);
        let view = tree.view(0).unwrap();
        assert_eq!(view.size, view.entries[0].families.iter().sum::<u64>());
        assert_eq!(
            summary_of(&tree.view(0).unwrap().entries),
            [("a.txt", Kind::File, 1)]
        );
        assert_eq!(tree.summary().largest.len(), 1);
    }

    /// Makes a file `length` long without writing anything in it.
    fn empty_file(path: &Path, length: u64) {
        let file = fs::File::create(path).unwrap();
        // Elsewhere, extending a file leaves a hole; Windows must be asked.
        #[cfg(windows)]
        // SAFETY: the handle is open, and no buffer is involved.
        unsafe {
            use std::os::windows::io::AsRawHandle;
            use windows::Win32::Foundation::HANDLE;
            use windows::Win32::System::IO::DeviceIoControl;
            use windows::Win32::System::Ioctl::FSCTL_SET_SPARSE;
            let handle = HANDLE(file.as_raw_handle());
            let mut returned = 0;
            DeviceIoControl(
                handle,
                FSCTL_SET_SPARSE,
                None,
                0,
                None,
                0,
                Some(&mut returned),
                None,
            )
            .unwrap();
        }
        file.set_len(length).unwrap();
    }

    #[test]
    fn sizes_are_what_is_taken_on_disk() {
        let temp = Temp::new("real");
        temp.file("data/film.bin", 1_000_000);
        // A second name for the same content.
        fs::hard_link(temp.0.join("data/film.bin"), temp.0.join("again.bin")).unwrap();
        // 100 MB long, nothing stored.
        empty_file(&temp.0.join("machine.img"), 100_000_000);
        let view = analyse(&temp).view(0).unwrap();
        assert_eq!(view.count, 3);
        assert!((1_000_000..1_100_000).contains(&view.size), "{}", view.size);
    }

    /// The directory reports nothing for these files.
    #[cfg(windows)]
    #[test]
    fn files_compressed_by_windows_count_for_what_they_take() {
        let temp = Temp::new("compact");
        temp.file("system.bin", 1_000_000);
        let compressed = std::process::Command::new("compact")
            .args(["/c", "/exe:xpress4k"])
            .arg(temp.0.join("system.bin"))
            .output()
            .is_ok_and(|output| output.status.success());
        let size = analyse(&temp).view(0).unwrap().size;
        assert!(size > 0 && size <= 1_100_000, "{size}");
        // Not every file system can compress.
        if compressed {
            assert!(size < 500_000, "{size}");
        }
    }

    #[test]
    fn many_small_files_are_grouped() {
        let temp = Temp::new("many");
        for index in 0..FILES_PER_FOLDER + 5 {
            temp.file(&format!("{index}.bin"), 1);
        }
        let view = analyse(&temp).view(0).unwrap();
        assert_eq!(view.count, FILES_PER_FOLDER as u64 + 5);
        assert_eq!(view.entries.last().unwrap().kind, Kind::Others);
        assert_eq!(view.entries.last().unwrap().count, 5);
    }

    /// A drive has millions of each: a few bytes more are tens of megabytes.
    #[test]
    fn folders_and_files_stay_small_in_memory() {
        assert!(size_of::<Folder>() <= 72, "{}", size_of::<Folder>());
        assert!(size_of::<File>() <= 16, "{}", size_of::<File>());
    }

    #[test]
    fn a_deleted_item_leaves_the_others_in_place() {
        let temp = Temp::new("delete");
        temp.file("été/grand 日本.bin", 300_000);
        temp.file("été/middle.bin", 200_000);
        temp.file("été/small.bin", 100_000);
        temp.file("été/sub/deep.bin", 50_000);
        temp.file("zone/last.bin", 40_000);
        let mut tree = analyse(&temp);
        let id = tree.closest(&tree.root().join("été"));
        let path = |tree: &Tree, file| tree.path(id, Some(file)).unwrap();
        assert!(path(&tree, 0).ends_with("été/grand 日本.bin"));

        tree.remove(id, Some(0));
        assert!(path(&tree, 0).ends_with("été/middle.bin"));
        assert!(path(&tree, 1).ends_with("été/small.bin"));
        assert!(tree.path(id, Some(2)).is_none());
        // Out of range: nothing changes.
        tree.remove(id, Some(2));
        assert_eq!(tree.view(id).unwrap().count, 3);

        let sub = tree.closest(&tree.root().join("été/sub"));
        tree.remove(sub, None);
        assert_eq!(tree.closest(&tree.root().join("été/sub")), id);
        let view = tree.view(id).unwrap();
        assert_eq!(
            summary_of(&view.entries),
            [("middle.bin", Kind::File, 1), ("small.bin", Kind::File, 1)]
        );
        assert_eq!(view.size, view.entries.iter().map(|e| e.size).sum::<u64>());
        assert_eq!(tree.view(0).unwrap().count, 3);
        assert!(tree.path(usize::MAX, None).is_none());
    }

    #[test]
    fn cancelled_scan_gives_nothing() {
        let temp = Temp::new("cancel");
        let cancel = AtomicBool::new(true);
        assert!(
            scan(&temp.0, &cancel, &Progress::default())
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn system_folders_and_their_parents_are_protected() {
        let sealed = [PathBuf::from("/data/system")];
        let kept = [PathBuf::from("/data/users/me")];
        let protected = |path: &str| is_protected(Path::new(path), &sealed, &kept);
        for path in [
            "/",
            "/data",
            "/data/system",
            "/data/system/lib/x",
            "/data/users",
            "/data/users/me",
        ] {
            assert!(protected(path), "{path}");
        }
        for path in [
            "/data/users/me/film.mp4",
            "/data/users/other",
            "/data/systems",
            "/photos",
        ] {
            assert!(!protected(path), "{path}");
        }
        if cfg!(windows) {
            assert!(is_protected(Path::new(r"/DATA/System\x"), &sealed, &kept));
        }
    }

    /// As the application fills it: Windows on `C:`, another one on `D:`.
    #[cfg(windows)]
    fn guard() -> Guard {
        let paths = |list: &[&str]| list.iter().map(PathBuf::from).collect();
        Guard {
            sealed: paths(&[
                r"C:\Windows",
                r"C:\Program Files",
                r"C:\bootmgr",
                r"C:\Users\me\AppData\Local\Microsoft\Windows",
                r"D:\Windows",
                r"D:\Program Files",
            ]),
            kept: paths(&[
                r"C:\Users\me",
                r"C:\Users\me\AppData\Local",
                r"D:\Users\old",
            ]),
            drives: paths(&[r"C:\", r"D:\", r"E:\"]),
            accounts: paths(&[r"C:\Users"]),
            open: paths(&[r"C:\Users\me", r"C:\Users\Public", r"D:\Users\old"]),
        }
    }

    #[cfg(windows)]
    #[test]
    fn what_windows_needs_is_protected() {
        let guard = guard();
        let reason = |path: &str| guard.reason(Path::new(path), |_| Mark::None);
        for path in [
            r"C:\",
            r"C:\Windows",
            r"c:\windows\SYSTEM32",
            r"C:\Windows\System32\ntoskrnl.exe",
            r"C:\bootmgr",
            r"D:\Windows\System32\config\SAM",
            r"D:\Program Files\App\app.exe",
            r"C:\Users\me\AppData\Local\Microsoft\Windows\UsrClass.dat",
        ] {
            assert_eq!(reason(path), Some(Reason::System), "{path}");
        }
        for path in [
            r"C:\Users\me\NTUSER.DAT",
            r"C:\Users\me\ntuser.dat.LOG1",
            r"D:\Users\old\NTUSER.DAT",
            r"C:\Users\Default",
            r"C:\Users\Default\Desktop",
            r"C:\Users\other\Documents\letter.txt",
        ] {
            assert_eq!(reason(path), Some(Reason::Account), "{path}");
        }
        // They would take something along.
        for path in [
            r"C:\Users",
            r"C:\Users\me",
            r"C:\Users\me\AppData\Local\Microsoft",
            r"D:\Users",
            r"D:\Users\old",
        ] {
            assert_eq!(reason(path), Some(Reason::Folder), "{path}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn personal_files_can_still_be_deleted() {
        let guard = guard();
        for path in [
            r"C:\Users\me\Downloads",
            r"C:\Users\me\Downloads\setup.exe",
            r"C:\Users\me\Documents\ntuser.dat.txt",
            r"C:\Users\Public\Videos\film.mp4",
            r"C:\Games\big",
            r"C:\Windows.old",
            r"D:\Users\old\Pictures\a.jpg",
            r"E:\Windows\wallpaper.png",
            r"E:\Program Files",
        ] {
            assert_eq!(
                guard.reason(Path::new(path), |_| Mark::None),
                None,
                "{path}"
            );
        }
    }

    #[cfg(windows)]
    #[test]
    fn what_windows_marks_at_a_root_is_protected() {
        let guard = guard();
        let marked = |path: &Path| match path.to_str().unwrap() {
            r"E:\Secret" | r"C:\Users\me\Cookies" => Mark::Sealed,
            r"C:\Users\me\Cloud" => Mark::System,
            _ => Mark::None,
        };
        let reason = |path: &str| guard.reason(Path::new(path), marked);
        assert_eq!(reason(r"E:\Secret"), Some(Reason::System));
        assert_eq!(reason(r"E:\Secret\inside\x"), Some(Reason::System));
        assert_eq!(reason(r"C:\Users\me\Cookies"), Some(Reason::System));
        // A folder with its own icon: itself only.
        assert_eq!(reason(r"C:\Users\me\Cloud"), Some(Reason::System));
        assert_eq!(reason(r"C:\Users\me\Cloud\photo.jpg"), None);
        assert_eq!(reason(r"E:\Photos\Secret"), None);
    }

    #[cfg(windows)]
    #[test]
    fn attributes_are_read_on_the_disk() {
        let system = std::env::var("SystemDrive").unwrap();
        // Always there, hidden and system.
        assert_eq!(
            mark(Path::new(&format!(r"{system}\System Volume Information"))),
            Mark::Sealed
        );
        assert_eq!(mark(Path::new(&format!(r"{system}\Users"))), Mark::None);
    }
}
