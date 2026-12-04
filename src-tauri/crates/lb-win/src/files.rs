//! Lecteurs, choix d'un dossier et envoi à la Corbeille.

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
    FO_DELETE, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_WANTNUKEWARNING, FOS_FORCEFILESYSTEM,
    FOS_PICKFOLDERS, FileOpenDialog, IFileOpenDialog, SHFILEOPSTRUCTW, SHFileOperationW,
    SIGDN_FILESYSPATH,
};
use windows::core::PCWSTR;

// Valeurs de GetDriveTypeW.
const REMOVABLE: u32 = 2;
const FIXED: u32 = 3;
const RAM_DISK: u32 = 6;
/// Longueur au-delà de laquelle l'interpréteur de Windows échoue.
const MAX_SHELL_PATH: usize = 260;

pub struct Drive {
    /// « C:\ ».
    pub path: String,
    pub label: String,
    pub total: u64,
    pub free: u64,
}

/// Disques fixes et amovibles lisibles.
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
            let mut name = [0u16; 261];
            let label =
                unsafe { GetVolumeInformationW(root, Some(&mut name), None, None, None, None) }
                    .map(|()| {
                        let length = name.iter().position(|&u| u == 0).unwrap_or(0);
                        String::from_utf16_lossy(&name[..length])
                    })
                    .unwrap_or_default();
            Some(Drive {
                path,
                label,
                total,
                free,
            })
        })
        .collect()
}

/// Les fenêtres et opérations de l'Explorateur veulent leur propre appartement
/// COM : un thread à part le leur donne.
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

/// Fenêtre de Windows pour choisir un dossier. `None` si elle est fermée.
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

/// Envoie à la Corbeille. Si Windows devait supprimer définitivement (élément
/// trop grand, disque sans Corbeille), il prévient lui-même.
pub fn recycle(path: &Path, owner: isize) -> Result<(), String> {
    let mut list: Vec<u16> = path.as_os_str().encode_wide().collect();
    if list.len() >= MAX_SHELL_PATH {
        return Err("path too long".into());
    }
    // Liste de chemins : terminée par deux zéros.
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
