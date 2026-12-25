//! Disk space analysis: parallel traversal, without following links. Sizes are
//! the space taken on disk, which the size of a file may not tell: sparse and
//! compressed files take less, and files that only exist in the cloud nothing.

mod listing;

use std::collections::{BinaryHeap, HashMap, HashSet, VecDeque};
use std::ffi::{OsStr, OsString};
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

struct File {
    name: OsString,
    size: u64,
}

#[derive(Default)]
struct Folder {
    name: OsString,
    parent: Option<usize>,
    /// Size and number of files, subfolders included.
    size: u64,
    count: u64,
    folders: Vec<usize>,
    /// The biggest files, from largest to smallest.
    files: Vec<File>,
    /// Number and size of the files not detailed.
    others: (u64, u64),
    /// Size per file family, subfolders included.
    families: [u64; FAMILIES],
}

/// Result of a scan. Folder 0 is the root.
pub struct Tree {
    root: PathBuf,
    folders: Vec<Folder>,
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
    /// Cannot be deleted from here (filled in by the application).
    pub locked: bool,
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
    pub locked: bool,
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

struct Queue {
    pending: VecDeque<(usize, PathBuf)>,
    /// Folders being read: they may add more.
    active: usize,
}

struct Shared<'a> {
    queue: Mutex<Queue>,
    ready: Condvar,
    folders: Mutex<Vec<Folder>>,
    types: Mutex<HashMap<String, (u64, u64)>>,
    /// Files with several names already counted.
    seen: Mutex<HashSet<u64>>,
    errors: AtomicU64,
    device: u64,
    cancel: &'a AtomicBool,
    progress: &'a Progress,
}

impl Shared<'_> {
    fn next(&self) -> Option<(usize, PathBuf)> {
        let mut queue = lock(&self.queue);
        loop {
            if self.cancel.load(Ordering::Relaxed) {
                break;
            }
            if let Some(job) = queue.pending.pop_front() {
                queue.active += 1;
                return Some(job);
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
                    files.push(File { name, size });
                }
            }
            Err(_) => {
                self.errors.fetch_add(1, Ordering::Relaxed);
            }
        }

        let count = files.len() as u64;
        let size: u64 = files.iter().map(|f| f.size).sum();
        self.progress.files.fetch_add(count, Ordering::Relaxed);
        self.progress.bytes.fetch_add(size, Ordering::Relaxed);
        files.sort_unstable_by_key(|f| Reverse(f.size));
        let others = files
            .iter()
            .skip(FILES_PER_FOLDER)
            .fold((0, 0), |(n, total), f| (n + 1, total + f.size));
        files.truncate(FILES_PER_FOLDER);
        files.shrink_to_fit();

        let mut jobs = Vec::with_capacity(folders.len());
        {
            let mut all = lock(&self.folders);
            for name in folders {
                let child = all.len();
                jobs.push((child, path.join(&name)));
                all.push(Folder {
                    name,
                    parent: Some(id),
                    ..Default::default()
                });
                all[id].folders.push(child);
            }
            let folder = &mut all[id];
            folder.size = size;
            folder.count = count;
            folder.files = files;
            folder.others = others;
            folder.families = families;
        }

        let mut queue = lock(&self.queue);
        queue.pending.extend(jobs);
        queue.active -= 1;
        self.ready.notify_all();
    }

    fn work(&self) {
        let mut types = HashMap::new();
        while let Some((id, path)) = self.next() {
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
        queue: Mutex::new(Queue {
            pending: VecDeque::from([(0, root.clone())]),
            active: 0,
        }),
        ready: Condvar::new(),
        folders: Mutex::new(vec![Folder::default()]),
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

    let mut folders = shared
        .folders
        .into_inner()
        .unwrap_or_else(PoisonError::into_inner);
    // A child always comes after its parent: walking backwards adds them up.
    for index in (1..folders.len()).rev() {
        let (size, count) = (folders[index].size, folders[index].count);
        let families = folders[index].families;
        if let Some(parent) = folders[index].parent {
            folders[parent].size += size;
            folders[parent].count += count;
            for (total, part) in folders[parent].families.iter_mut().zip(families) {
                *total += part;
            }
        }
    }
    Ok(Some(Tree {
        root,
        folders,
        types: shared
            .types
            .into_inner()
            .unwrap_or_else(PoisonError::into_inner),
        errors: shared.errors.load(Ordering::Relaxed),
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
            let child = self.folders[current]
                .folders
                .iter()
                .find(|&&child| self.folders[child].name == name);
            let Some(&child) = child else { break };
            current = child;
        }
        current
    }

    /// Path of a folder, or of its file of rank `file`.
    pub fn path(&self, folder: usize, file: Option<usize>) -> Option<PathBuf> {
        let mut names = Vec::new();
        let mut current = folder;
        while current != 0 {
            let entry = self.folders.get(current)?;
            names.push(&entry.name);
            current = entry.parent?;
        }
        let mut path = self.root.clone();
        path.extend(names.iter().rev());
        if let Some(index) = file {
            path.push(&self.folders.get(folder)?.files.get(index)?.name);
        }
        Some(path)
    }

    fn name(&self, folder: usize) -> String {
        if folder == 0 {
            self.root.to_string_lossy().into_owned()
        } else {
            self.folders[folder].name.to_string_lossy().into_owned()
        }
    }

    /// Contents of a folder, from biggest to smallest.
    fn entries(&self, id: usize, limit: usize) -> Vec<Entry> {
        let folder = &self.folders[id];
        let folders = folder.folders.iter().map(|&child| Entry {
            kind: Kind::Folder,
            id: child,
            name: self.name(child),
            size: self.folders[child].size,
            count: self.folders[child].count,
            locked: false,
            families: self.folders[child].families,
            children: Vec::new(),
        });
        let files = folder.files.iter().enumerate().map(|(index, file)| Entry {
            kind: Kind::File,
            id: index,
            name: file.name.to_string_lossy().into_owned(),
            size: file.size,
            count: 1,
            locked: false,
            families: only(family(&extension_of(&file.name)), file.size),
            children: Vec::new(),
        });
        let mut entries: Vec<Entry> = folders.chain(files).collect();
        entries.sort_by_key(|e| Reverse(e.size));

        let (mut count, mut size) = folder.others;
        for left in entries.iter().skip(limit) {
            count += left.count;
            size += left.size;
        }
        entries.truncate(limit);
        if count > 0 {
            entries.push(Entry {
                kind: Kind::Others,
                id: 0,
                name: String::new(),
                size,
                count,
                locked: true,
                families: only(OTHER, size),
                children: Vec::new(),
            });
        }
        entries
    }

    pub fn view(&self, id: usize) -> Option<View> {
        let folder = self.folders.get(id)?;
        let mut crumbs = Vec::new();
        let mut current = Some(id);
        while let Some(index) = current {
            crumbs.push(Crumb {
                id: index,
                name: self.name(index),
            });
            current = self.folders[index].parent;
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
            size: folder.size,
            count: folder.count,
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
            pending.extend(&self.folders[id].folders);
            for (index, file) in self.folders[id].files.iter().enumerate() {
                heap.push(Reverse((file.size, id, index)));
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
                    family: family(&extension_of(&self.folders[folder].files[file].name)),
                    path: self
                        .path(folder, Some(file))?
                        .to_string_lossy()
                        .into_owned(),
                    size,
                    locked: false,
                })
            })
            .collect();
        Summary { types, largest }
    }

    /// Removes from the tree an item deleted from disk.
    pub fn remove(&mut self, folder: usize, file: Option<usize>) {
        let (mut current, size, count, families) = match file {
            Some(index) => {
                let Some(entry) = self
                    .folders
                    .get_mut(folder)
                    .filter(|f| index < f.files.len())
                else {
                    return;
                };
                let file = entry.files.remove(index);
                let families = only(family(&extension_of(&file.name)), file.size);
                (Some(folder), file.size, 1, families)
            }
            None => {
                let Some(entry) = self.folders.get(folder) else {
                    return;
                };
                let (Some(parent), size, count) = (entry.parent, entry.size, entry.count) else {
                    return;
                };
                let families = self.folders[folder].families;
                self.folders[parent].folders.retain(|&c| c != folder);
                (Some(parent), size, count, families)
            }
        };
        while let Some(index) = current {
            let entry = &mut self.folders[index];
            entry.size = entry.size.saturating_sub(size);
            entry.count = entry.count.saturating_sub(count);
            for (total, part) in entry.families.iter_mut().zip(families) {
                *total = total.saturating_sub(part);
            }
            current = entry.parent;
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
}
