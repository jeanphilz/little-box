//! "Disk space" module: scan, browsing, Explorer and Trash.
//! The result stays in memory until another place is chosen or the settings
//! window closes.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use lb_core::disk::{self, Guard, Kind, Progress, Summary, Tree, View};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};

use crate::desktop;
use crate::settings::WINDOW;

#[derive(Default)]
pub struct DiskState {
    /// Scan number and its result.
    tree: Mutex<(u64, Option<Tree>)>,
    /// Cancellation of the running scan.
    running: Mutex<Option<Arc<AtomicBool>>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(windows)]
fn handle(window: &WebviewWindow) -> isize {
    window.hwnd().map(|hwnd| hwnd.0 as isize).unwrap_or(0)
}

#[cfg(not(windows))]
fn handle(_window: &WebviewWindow) -> isize {
    0
}

/// System dialog to choose a folder. Blocking.
#[cfg(windows)]
fn choose_folder(window: &WebviewWindow) -> Option<PathBuf> {
    desktop::pick_folder(handle(window))
}

#[cfg(target_os = "linux")]
fn choose_folder(window: &WebviewWindow) -> Option<PathBuf> {
    use tauri_plugin_dialog::DialogExt;
    window
        .dialog()
        .file()
        .set_parent(window)
        .blocking_pick_folder()?
        .into_path()
        .ok()
}

fn variable(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

/// Folders of a Windows installation, at the root of its drive.
#[cfg(windows)]
const INSTALLED: [&str; 4] = [
    "Windows",
    "Program Files",
    "Program Files (x86)",
    "ProgramData",
];

/// Written by Windows at the root of the drives.
#[cfg(windows)]
const AT_THE_ROOT: [&str; 15] = [
    "$Recycle.Bin",
    "$WinREAgent",
    "System Volume Information",
    "Recovery",
    "Boot",
    "EFI",
    "Config.Msi",
    "Documents and Settings",
    "bootmgr",
    "BOOTNXT",
    "DumpStack.log",
    "DumpStack.log.tmp",
    "pagefile.sys",
    "hiberfil.sys",
    "swapfile.sys",
];

#[cfg(windows)]
fn protect_system(guard: &mut Guard) {
    for name in [
        "SystemRoot",
        "ProgramFiles",
        "ProgramFiles(x86)",
        "ProgramW6432",
        "ProgramData",
    ] {
        guard.sealed.extend(variable(name));
    }
    // "C:" alone means the current folder of the drive.
    let system = std::env::var("SystemDrive")
        .ok()
        .map(|drive| PathBuf::from(drive + "\\"));
    for drive in desktop::drives() {
        let root = PathBuf::from(&drive.path);
        guard
            .sealed
            .extend(AT_THE_ROOT.iter().map(|name| root.join(name)));
        // Windows on another drive: its accounts are old ones of the user, whose
        // files stay free.
        if system.as_ref() != Some(&root) && root.join(r"Windows\System32\config").exists() {
            guard
                .sealed
                .extend(INSTALLED.iter().map(|name| root.join(name)));
            let accounts = std::fs::read_dir(root.join("Users"));
            for account in accounts.into_iter().flatten().flatten() {
                guard.kept.push(account.path());
                guard.open.push(account.path());
            }
        }
        guard.drives.push(root);
    }
    let own = variable("USERPROFILE");
    let public = variable("PUBLIC");
    let accounts = public
        .as_deref()
        .and_then(Path::parent)
        .filter(|folder| folder.parent().is_some())
        .map(Path::to_path_buf)
        .or_else(|| system.map(|drive| drive.join("Users")));
    guard.accounts.extend(accounts);
    guard
        .sealed
        .extend(variable("LOCALAPPDATA").map(|data| data.join(r"Microsoft\Windows")));
    for name in ["APPDATA", "LOCALAPPDATA"] {
        guard.kept.extend(variable(name));
    }
    for account in [own, public].into_iter().flatten() {
        guard.kept.push(account.clone());
        guard.open.push(account);
    }
}

#[cfg(not(windows))]
fn protect_system(guard: &mut Guard) {
    guard.sealed.extend(
        [
            "/bin", "/boot", "/dev", "/etc", "/lib", "/lib32", "/lib64", "/proc", "/run", "/sbin",
            "/snap", "/sys", "/usr", "/var",
        ]
        .map(PathBuf::from),
    );
    guard
        .kept
        .extend(["/home", "/opt", "/root"].map(PathBuf::from));
    guard
        .kept
        .extend(variable("HOME").map(|home| home.join(".config")));
    guard.kept.extend(variable("HOME"));
}

fn protected_folders(app: &AppHandle) -> Guard {
    let mut guard = Guard::default();
    protect_system(&mut guard);
    // Our own settings and our program.
    guard.sealed.extend(app.path().app_config_dir().ok());
    guard.sealed.extend(std::env::current_exe().ok());
    guard
}

/// `\\computer\C$\Windows` is `C:\Windows`, of this computer or of another one.
fn without_share(path: &Path) -> Option<PathBuf> {
    let text = path.to_str()?;
    let rest = text
        .strip_prefix(r"\\?\UNC\")
        .or_else(|| text.strip_prefix(r"\\"))?;
    let (_, rest) = rest.split_once('\\')?;
    let (share, rest) = rest.split_once('\\').unwrap_or((rest, ""));
    let drive = share.strip_suffix('$').filter(|name| name.len() == 1)?;
    Some(PathBuf::from(format!(r"{drive}:\{rest}")))
}

/// True if the item must not be deleted, including when a parent folder has been
/// replaced by a link since the scan.
fn is_locked(path: &Path, guard: &Guard) -> bool {
    let kept = |path: &Path| {
        guard.reason(path, disk::mark).is_some()
            || without_share(path).is_some_and(|path| guard.reason(&path, disk::mark).is_some())
    };
    if kept(path) {
        return true;
    }
    match (path.parent().map(disk::resolve), path.file_name()) {
        (Some(Ok(parent)), Some(name)) => kept(&parent.join(name)),
        _ => true,
    }
}

#[derive(Serialize)]
pub struct Report {
    /// Scan number, to send back with each action.
    scan: u64,
    view: View,
    summary: Summary,
}

fn report(app: &AppHandle, scan: u64, tree: &Tree, folder: usize) -> Option<Report> {
    let mut view = tree.view(folder)?;
    let mut summary = tree.summary();
    let protected = protected_folders(app);
    let path = PathBuf::from(&view.path);
    for entry in view.entries.iter_mut().filter(|e| e.kind != Kind::Others) {
        // No link resolution here: it is done again before any deletion.
        entry.locked = protected.reason(&path.join(&entry.name), disk::mark);
    }
    for large in &mut summary.largest {
        large.locked = protected.reason(Path::new(&large.path), disk::mark);
    }
    Some(Report {
        scan,
        view,
        summary,
    })
}

#[derive(Serialize)]
pub struct DriveInfo {
    path: String,
    label: String,
    total: u64,
    free: u64,
}

#[derive(Serialize)]
pub struct Places {
    drives: Vec<DriveInfo>,
    home: Option<String>,
}

#[tauri::command]
pub async fn disk_drives(app: AppHandle) -> Places {
    Places {
        drives: desktop::drives()
            .into_iter()
            .map(|d| DriveInfo {
                path: d.path,
                label: d.label,
                total: d.total,
                free: d.free,
            })
            .collect(),
        home: app
            .path()
            .home_dir()
            .ok()
            .map(|home| home.to_string_lossy().into_owned()),
    }
}

#[tauri::command]
pub async fn disk_pick(window: WebviewWindow) -> Option<String> {
    tauri::async_runtime::spawn_blocking(move || choose_folder(&window))
        .await
        .ok()
        .flatten()
        .map(|path| path.to_string_lossy().into_owned())
}

#[derive(Clone, Serialize)]
struct Advance {
    files: u64,
    bytes: u64,
}

/// `None` if the scan was cancelled. `shown` is the folder to report, the root
/// without it: a refresh stays where the user was.
#[tauri::command]
pub async fn disk_scan(
    app: AppHandle,
    path: String,
    shown: Option<String>,
) -> Result<Option<Report>, String> {
    let state = app.state::<DiskState>();
    let cancel = Arc::new(AtomicBool::new(false));
    if let Some(previous) = lock(&state.running).replace(cancel.clone()) {
        previous.store(true, Ordering::Relaxed);
    }
    // The old result is freed before building another one.
    lock(&state.tree).1 = None;

    let progress = Arc::new(Progress::default());
    let done = Arc::new(AtomicBool::new(false));
    let reporter = {
        let (app, progress, done) = (app.clone(), progress.clone(), done.clone());
        std::thread::spawn(move || {
            while !done.load(Ordering::Relaxed) {
                std::thread::park_timeout(Duration::from_millis(200));
                let advance = Advance {
                    files: progress.files.load(Ordering::Relaxed),
                    bytes: progress.bytes.load(Ordering::Relaxed),
                };
                let _ = app.emit_to(WINDOW, "disk-progress", advance);
            }
        })
    };
    let stop = cancel.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        disk::scan(Path::new(&path), &stop, &progress)
    })
    .await;
    done.store(true, Ordering::Relaxed);
    reporter.thread().unpark();
    let _ = reporter.join();

    let tree = result
        .map_err(|error| error.to_string())?
        .map_err(|error| error.to_string())?;
    let Some(tree) = tree else {
        return Ok(None);
    };
    let mut current = lock(&state.tree);
    // Cancelled right at the end, or replaced by a more recent scan.
    if cancel.load(Ordering::Relaxed) {
        return Ok(None);
    }
    current.0 += 1;
    let folder = shown.map_or(0, |path| tree.closest(Path::new(&path)));
    let result = report(&app, current.0, &tree, folder);
    current.1 = Some(tree);
    Ok(result)
}

#[tauri::command]
pub fn disk_cancel(state: State<'_, DiskState>) {
    if let Some(cancel) = lock(&state.running).take() {
        cancel.store(true, Ordering::Relaxed);
    }
}

/// The page is back to the choice of a place: this result has no use any more.
/// A scan started since is left alone.
#[tauri::command]
pub async fn disk_forget(app: AppHandle, scan: u64) {
    let state = app.state::<DiskState>();
    let mut current = lock(&state.tree);
    if current.0 == scan {
        current.1 = None;
    }
}

/// Frees the result when the window closes.
pub fn release(app: &AppHandle) {
    if let Some(state) = app.try_state::<DiskState>() {
        disk_cancel(state.clone());
        lock(&state.tree).1 = None;
    }
}

#[tauri::command]
pub async fn disk_view(app: AppHandle, scan: u64, folder: usize) -> Option<Report> {
    let state = app.state::<DiskState>();
    let current = lock(&state.tree);
    let tree = current.1.as_ref().filter(|_| current.0 == scan)?;
    report(&app, scan, tree, folder)
}

fn target(app: &AppHandle, scan: u64, folder: usize, file: Option<usize>) -> Option<PathBuf> {
    let state = app.state::<DiskState>();
    let current = lock(&state.tree);
    current
        .1
        .as_ref()
        .filter(|_| current.0 == scan)?
        .path(folder, file)
}

#[tauri::command]
pub fn disk_reveal(app: AppHandle, scan: u64, folder: usize, file: Option<usize>) -> bool {
    target(&app, scan, folder, file).is_some_and(|path| desktop::reveal(&path.to_string_lossy()))
}

/// Sends to the Trash, then returns the displayed folder, up to date.
#[tauri::command]
pub async fn disk_trash(
    window: WebviewWindow,
    scan: u64,
    folder: usize,
    file: Option<usize>,
    shown: usize,
) -> Result<Report, String> {
    let app = window.app_handle().clone();
    // The scanned root is never deleted.
    if folder == 0 && file.is_none() {
        return Err("protected".into());
    }
    let path = target(&app, scan, folder, file).ok_or("missing")?;
    if is_locked(&path, &protected_folders(&app)) {
        return Err("protected".into());
    }
    if path.symlink_metadata().is_err() {
        return Err("missing".into());
    }
    let owner = handle(&window);
    let doomed = path.clone();
    tauri::async_runtime::spawn_blocking(move || desktop::recycle(&doomed, owner))
        .await
        .map_err(|error| error.to_string())??;
    if path.symlink_metadata().is_ok() {
        return Err("cancelled".into());
    }

    let state = app.state::<DiskState>();
    let mut current = lock(&state.tree);
    if current.0 != scan {
        return Err("missing".into());
    }
    let tree = current.1.as_mut().ok_or("missing")?;
    tree.remove(folder, file);
    report(&app, scan, tree, shown).ok_or_else(|| "missing".into())
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    /// On the computer that runs the test.
    #[test]
    fn this_windows_is_protected() {
        let mut guard = Guard::default();
        protect_system(&mut guard);
        let windows = variable("SystemRoot").unwrap();
        let own = variable("USERPROFILE").unwrap();
        let users = variable("PUBLIC").unwrap().parent().unwrap().to_owned();
        for path in [
            windows.join("System32"),
            windows.join(r"System32\kernel32.dll"),
            own.join("NTUSER.DAT"),
            users.join("Default"),
            own.clone(),
            users,
        ] {
            assert!(is_locked(&path, &guard), "{}", path.display());
        }
        // Through the administration share too.
        let share = windows.to_str().unwrap().replacen(':', "$", 1);
        assert!(is_locked(
            Path::new(&format!(r"\\localhost\{share}\System32")),
            &guard
        ));
        // The variable may hold a short name (`RUNNER~1`); a scan has the real ones.
        let temp = disk::resolve(&std::env::temp_dir()).unwrap();
        let mine = temp.join(format!("lb-lock-{}.txt", std::process::id()));
        std::fs::write(&mine, "x").unwrap();
        let locked = is_locked(&mine, &guard);
        std::fs::remove_file(&mine).unwrap();
        assert!(!locked);
    }
}
