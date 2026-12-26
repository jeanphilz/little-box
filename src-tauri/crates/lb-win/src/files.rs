//! Drives, folder picking and sending to the Recycle Bin.

use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use windows::Win32::Foundation::HWND;
use windows::Win32::Storage::FileSystem::{
    GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoTaskMemFree, CoUninitialize,
};
use windows::Win32::UI::Shell::{
    FO_DELETE, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_WANTNUKEWARNING, FOLDERID_Desktop,
    FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_Music, FOLDERID_Pictures, FOLDERID_Videos,
    FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, FileOpenDialog, IFileOpenDialog, KF_FLAG_DEFAULT,
    SHFILEOPSTRUCTW, SHFileOperationW, SHGetKnownFolderPath, SIGDN_FILESYSPATH,
};
use windows::core::PCWSTR;

// GetDriveTypeW values.
const REMOVABLE: u32 = 2;
const FIXED: u32 = 3;
const NETWORK: u32 = 4;
const RAM_DISK: u32 = 6;
/// Length beyond which the Windows shell fails.
const MAX_SHELL_PATH: usize = 260;

pub struct Drive {
    /// "C:\".
    pub path: String,
    pub label: String,
    pub total: u64,
    pub free: u64,
}

/// Drive that the launcher can search.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    /// "D:\".
    pub path: String,
    /// Empty for a network drive: asking could wait for it.
    pub label: String,
    /// Neither removable nor on the network.
    pub internal: bool,
}

/// Every drive that holds files, without waiting for any of them.
pub fn places() -> Vec<Place> {
    let mask = unsafe { GetLogicalDrives() };
    (0..26)
        .filter(|index| mask & (1 << index) != 0)
        .filter_map(|index| {
            let path = format!("{}:\\", char::from(b'A' + index as u8));
            let wide: Vec<u16> = path.encode_utf16().chain([0]).collect();
            let root = PCWSTR(wide.as_ptr());
            let kind = unsafe { GetDriveTypeW(root) };
            if kind == NETWORK {
                return Some(Place {
                    path,
                    label: String::new(),
                    internal: false,
                });
            }
            if !matches!(kind, REMOVABLE | FIXED | RAM_DISK) {
                return None;
            }
            // An empty card reader has no volume.
            let label = volume_label(root)?;
            Some(Place {
                path,
                label,
                internal: kind == FIXED,
            })
        })
        .collect()
}

/// Personal folders, wherever the user moved them.
pub fn user_folders() -> Vec<PathBuf> {
    [
        FOLDERID_Desktop,
        FOLDERID_Documents,
        FOLDERID_Downloads,
        FOLDERID_Pictures,
        FOLDERID_Music,
        FOLDERID_Videos,
    ]
    .iter()
    .filter_map(|id| unsafe {
        let text = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let path = text.to_string().ok();
        CoTaskMemFree(Some(text.0.cast()));
        path.map(PathBuf::from)
    })
    .collect()
}

fn volume_label(root: PCWSTR) -> Option<String> {
    let mut name = [0u16; 261];
    unsafe { GetVolumeInformationW(root, Some(&mut name), None, None, None, None) }.ok()?;
    let length = name.iter().position(|&u| u == 0).unwrap_or(0);
    Some(String::from_utf16_lossy(&name[..length]))
}

/// Readable fixed and removable drives.
pub fn drives() -> Vec<Drive> {
    let mask = unsafe { GetLogicalDrives() };
    (0..26)
        .filter(|index| mask & (1 << index) != 0)
        .filter_map(|index| {
            let path = format!("{}:\\", char::from(b'A' + index as u8));
            let wide: Vec<u16> = path.encode_utf16().chain([0]).collect();
            let root = PCWSTR(wide.as_ptr());
            if !matches!(unsafe { GetDriveTypeW(root) }, REMOVABLE | FIXED | RAM_DISK) {
                return None;
            }
            let (mut total, mut free) = (0, 0);
            unsafe { GetDiskFreeSpaceExW(root, None, Some(&mut total), Some(&mut free)) }.ok()?;
            let label = volume_label(root).unwrap_or_default();
            Some(Drive {
                path,
                label,
                total,
                free,
            })
        })
        .collect()
}

/// Explorer windows and operations want their own COM apartment: a separate
/// thread gives them one.
pub(crate) fn on_shell_thread<T: Send>(action: impl FnOnce() -> T + Send) -> Option<T> {
    std::thread::scope(|scope| {
        scope
            .spawn(|| {
                let ready = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok();
                let result = action();
                if ready {
                    unsafe { CoUninitialize() };
                }
                result
            })
            .join()
            .ok()
    })
}

/// Windows dialog to choose a folder. `None` if it is closed.
pub fn pick_folder(owner: isize) -> Option<PathBuf> {
    on_shell_thread(move || unsafe {
        let dialog: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let options = dialog.GetOptions().ok()?;
        dialog
            .SetOptions(options | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM)
            .ok()?;
        dialog.Show(Some(HWND(owner as *mut _))).ok()?;
        let name = dialog
            .GetResult()
            .ok()?
            .GetDisplayName(SIGDN_FILESYSPATH)
            .ok()?;
        let path = name.to_string().ok().map(PathBuf::from);
        CoTaskMemFree(Some(name.0.cast()));
        path
    })?
}

/// Sends to the Recycle Bin. If Windows had to delete permanently (item too
/// large, drive without a Recycle Bin), it gives the warning itself.
pub fn recycle(path: &Path, owner: isize) -> Result<(), String> {
    let mut list: Vec<u16> = path.as_os_str().encode_wide().collect();
    if list.len() >= MAX_SHELL_PATH {
        return Err("path too long".into());
    }
    // List of paths: terminated by two zeros.
    list.extend([0, 0]);
    on_shell_thread(move || {
        let mut operation = SHFILEOPSTRUCTW {
            hwnd: HWND(owner as *mut _),
            wFunc: FO_DELETE,
            pFrom: PCWSTR(list.as_ptr()),
            fFlags: (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_WANTNUKEWARNING).0 as u16,
            ..Default::default()
        };
        let code = unsafe { SHFileOperationW(&mut operation) };
        if code != 0 {
            Err(format!("error {code:#x}"))
        } else if operation.fAnyOperationsAborted.as_bool() {
            Err("cancelled".into())
        } else {
            Ok(())
        }
    })
    .unwrap_or_else(|| Err("unavailable".into()))
}
