//! Analyse de l'espace disque : parcours parallèle, sans suivre les liens ni
//! compter les fichiers qui ne sont que dans le nuage.

use std::collections::{BinaryHeap, HashMap, VecDeque};
use std::ffi::{OsStr, OsString};
use std::fs::Metadata;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::{cmp::Reverse, io};

use serde::Serialize;

/// Fichiers détaillés par dossier ; les plus petits sont regroupés.
const FILES_PER_FOLDER: usize = 200;
const LARGEST: usize = 100;
const TYPES: usize = 20;
/// Carte à deux niveaux : dossiers détaillés, puis éléments par dossier.
const NESTED_FOLDERS: usize = 40;
const NESTED_ENTRIES: usize = 60;
const MAX_ENTRIES: usize = 500;

/// Familles de fichiers, qui donnent les couleurs de la carte : photos, vidéos
/// et musique ; programmes ; documents et archives ; le reste.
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

/// Une taille rangée dans sa famille.
fn only(family: usize, size: u64) -> [u64; FAMILIES] {
    let mut sizes = [0; FAMILIES];
    sizes[family] = size;
    sizes
}

/// Avancement, lu pendant l'analyse.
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
    /// Taille et nombre de fichiers, sous-dossiers compris.
    size: u64,
    count: u64,
    folders: Vec<usize>,
    /// Les plus gros fichiers, du plus grand au plus petit.
    files: Vec<File>,
    /// Nombre et taille des fichiers non détaillés.
    others: (u64, u64),
    /// Taille par famille de fichiers, sous-dossiers compris.
    families: [u64; FAMILIES],
}

/// Résultat d'une analyse. Le dossier 0 est la racine.
pub struct Tree {
    root: PathBuf,
    folders: Vec<Folder>,
    /// Extension en minuscules : nombre de fichiers et taille.
    types: HashMap<String, (u64, u64)>,
    /// Dossiers illisibles (droits manquants).
    errors: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Folder,
    File,
    /// Petits fichiers regroupés.
    Others,
}

#[derive(Debug, Clone, Serialize)]
pub struct Entry {
    pub kind: Kind,
    /// Numéro du dossier, ou rang du fichier dans le dossier affiché.
    pub id: usize,
    pub name: String,
    pub size: u64,
    /// Nombre de fichiers contenus.
    pub count: u64,
    /// Ne peut pas être supprimé d'ici (rempli par l'application).
    pub locked: bool,
    /// Taille par famille de fichiers.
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
    /// De la racine au dossier affiché.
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

/// Place réellement occupée sur le disque.
#[cfg(windows)]
fn on_disk(metadata: &Metadata) -> u64 {
    use std::os::windows::fs::MetadataExt;
    // Fichiers « uniquement en ligne » : rien sur le disque.
    const OFFLINE: u32 = 0x1000;
    const RECALL_ON_DATA_ACCESS: u32 = 0x0040_0000;
    if metadata.file_attributes() & (OFFLINE | RECALL_ON_DATA_ACCESS) != 0 {
        0
    } else {
        metadata.len()
    }
}

#[cfg(unix)]
fn on_disk(metadata: &Metadata) -> u64 {
    use std::os::unix::fs::MetadataExt;
    metadata.blocks() * 512
}

#[cfg(not(any(windows, unix)))]
fn on_disk(metadata: &Metadata) -> u64 {
    metadata.len()
}

/// Sous Linux, ne pas sortir du système de fichiers analysé (`/proc`, disques
/// montés).
#[cfg(unix)]
fn device(metadata: &Metadata) -> u64 {
    use std::os::unix::fs::MetadataExt;
    metadata.dev()
}

#[cfg(not(unix))]
fn device(_metadata: &Metadata) -> u64 {
    0
}

/// Chemin réel, sans le préfixe `\\?\` que Windows ajoute.
pub fn resolve(path: &Path) -> io::Result<PathBuf> {
    let mut text = path.as_os_str().to_os_string();
    // « C: » désigne le dossier courant du lecteur, pas sa racine.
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

/// Parties d'un chemin, comparables entre elles.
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

/// Vrai si `path` ne doit pas être supprimé : une racine, un dossier de `sealed`
/// ou son contenu, ou tout ce qui emporterait un dossier de `sealed` ou `kept`.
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
    /// Dossiers en cours de lecture : ils peuvent en ajouter d'autres.
    active: usize,
}

struct Shared<'a> {
    queue: Mutex<Queue>,
    ready: Condvar,
    folders: Mutex<Vec<Folder>>,
    types: Mutex<HashMap<String, (u64, u64)>>,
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
        match std::fs::read_dir(path) {
            Ok(entries) => {
                for entry in entries.flatten() {
                    let Ok(kind) = entry.file_type() else {
                        continue;
                    };
                    // Liens et jonctions : leur cible est comptée ailleurs.
                    if kind.is_symlink() {
                        continue;
                    }
                    let Ok(metadata) = entry.metadata() else {
                        continue;
                    };
                    let name = entry.file_name();
                    if kind.is_dir() {
                        if device(&metadata) == self.device {
                            folders.push(name);
                        }
                        continue;
                    }
                    let size = on_disk(&metadata);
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

/// Analyse `root`. `None` si l'analyse est annulée.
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
    // Un enfant vient toujours après son parent : le parcours inverse additionne.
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

    /// Chemin d'un dossier, ou de son fichier de rang `file`.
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

    /// Contenu d'un dossier, du plus gros au plus petit.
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

    /// Types de fichiers et plus gros fichiers de toute l'analyse.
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

        // Les plus gros sont parmi les fichiers détaillés de chaque dossier.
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

    /// Retire de l'arbre un élément supprimé du disque.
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
