//! One folder as the file system describes it: the space each file really takes
//! on disk, without following links.

use std::ffi::OsString;
use std::io;
use std::path::Path;

pub(super) struct Item {
    pub name: OsString,
    pub folder: bool,
    /// Bytes taken on disk; 0 for a folder.
    pub size: u64,
    /// The names of one file (hard links) share this number. `None`: nothing to
    /// match.
    pub identity: Option<u64>,
}

/// Below this size, counting a file under each of its names changes nothing.
#[cfg(windows)]
const TOO_SMALL_TO_MATCH: u64 = 1024;

/// What a file takes when the directory reports nothing for it: that is the
/// case of the files compressed by Windows (CompactOS, `compact /exe`).
#[cfg(windows)]
fn taken(path: &Path) -> u64 {
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::Foundation::{GetLastError, NO_ERROR};
    use windows::Win32::Storage::FileSystem::GetCompressedFileSizeW;
    use windows::core::PCWSTR;

    let mut wide: Vec<u16> = Vec::new();
    // Prefix for long paths, only valid on a path with a drive letter.
    if path.as_os_str().as_encoded_bytes().get(1) == Some(&b':') {
        wide.extend(r"\\?\".encode_utf16());
    }
    wide.extend(path.as_os_str().encode_wide());
    wide.push(0);
    let mut high = 0;
    // SAFETY: `wide` ends with a zero and outlives the call.
    unsafe {
        let low = GetCompressedFileSizeW(PCWSTR(wide.as_ptr()), Some(&mut high));
        if low == u32::MAX && GetLastError() != NO_ERROR {
            return 0;
        }
        (u64::from(high) << 32) | u64::from(low)
    }
}

/// The directory gives, for each entry, the space allocated to it and the number
/// of the file: no file has to be opened.
#[cfg(windows)]
pub(super) fn read(path: &Path, _device: u64) -> io::Result<Vec<Item>> {
    use std::os::windows::ffi::OsStringExt;
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::AsRawHandle;
    use windows::Win32::Foundation::{ERROR_NO_MORE_FILES, HANDLE};
    use windows::Win32::Storage::FileSystem::{
        FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_OFFLINE, FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS,
        FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS, FILE_ID_BOTH_DIR_INFO,
        FILE_LIST_DIRECTORY, FileIdBothDirectoryInfo, GetFileInformationByHandleEx,
    };

    /// Reparse points that stand for another path: symbolic links, junctions.
    const NAME_SURROGATE: u32 = 0x2000_0000;
    const DOT: u16 = b'.' as u16;

    // The standard library handles long paths and closes the handle.
    let folder = std::fs::OpenOptions::new()
        .access_mode(FILE_LIST_DIRECTORY.0)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0)
        .open(path)?;
    // Records start on multiples of 8 bytes.
    let mut buffer = vec![0u64; 8 * 1024];
    let mut items = Vec::new();
    let mut first = true;
    loop {
        // SAFETY: the buffer is writable over the given length.
        let read = unsafe {
            GetFileInformationByHandleEx(
                HANDLE(folder.as_raw_handle()),
                FileIdBothDirectoryInfo,
                buffer.as_mut_ptr().cast(),
                size_of_val(buffer.as_slice()) as u32,
            )
        };
        if let Err(error) = read {
            if error.code() == ERROR_NO_MORE_FILES.to_hresult() {
                return Ok(items);
            }
            // Some file systems cannot answer: the file sizes will do.
            return if first {
                basic(path)
            } else {
                Err(error.into())
            };
        }
        first = false;
        let mut offset = 0;
        loop {
            // SAFETY: the system filled the buffer with a chain of records,
            // each followed by its name.
            let (info, name) = unsafe {
                let record = buffer
                    .as_ptr()
                    .byte_add(offset)
                    .cast::<FILE_ID_BOTH_DIR_INFO>();
                let name = std::slice::from_raw_parts(
                    (&raw const (*record).FileName).cast::<u16>(),
                    (*record).FileNameLength as usize / 2,
                );
                (&*record, name)
            };
            let attributes = info.FileAttributes;
            // For a reparse point, this field holds its tag.
            let link = attributes & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0
                && info.EaSize & NAME_SURROGATE != 0;
            if !link && name != [DOT] && name != [DOT, DOT] {
                let name = OsString::from_wide(name);
                let directory = attributes & FILE_ATTRIBUTE_DIRECTORY.0 != 0;
                // "Online-only" files: nothing on disk.
                let online = attributes
                    & (FILE_ATTRIBUTE_OFFLINE.0 | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS.0)
                    != 0;
                let size = if directory || online {
                    0
                } else if info.AllocationSize == 0 && info.EndOfFile > 0 {
                    taken(&path.join(&name))
                } else {
                    info.AllocationSize.max(0) as u64
                };
                // 0 and -1: the file system gives no number.
                let number = info.FileId as u64;
                let identity = (size >= TOO_SMALL_TO_MATCH && number != 0 && number != u64::MAX)
                    .then_some(number);
                items.push(Item {
                    name,
                    folder: directory,
                    size,
                    identity,
                });
            }
            if info.NextEntryOffset == 0 {
                break;
            }
            offset += info.NextEntryOffset as usize;
        }
    }
}

#[cfg(unix)]
pub(super) fn read(path: &Path, device: u64) -> io::Result<Vec<Item>> {
    use std::os::unix::fs::MetadataExt;

    let mut items = Vec::new();
    for entry in std::fs::read_dir(path)?.flatten() {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        // Links: their target is counted elsewhere.
        if kind.is_symlink() {
            continue;
        }
        let Ok(metadata) = entry.metadata() else {
            continue;
        };
        let folder = kind.is_dir();
        // Do not leave the scanned file system (`/proc`, mounted disks).
        if folder && metadata.dev() != device {
            continue;
        }
        items.push(Item {
            name: entry.file_name(),
            folder,
            size: if folder { 0 } else { metadata.blocks() * 512 },
            identity: (!folder && metadata.nlink() > 1).then(|| metadata.ino()),
        });
    }
    Ok(items)
}

#[cfg(not(any(windows, unix)))]
pub(super) fn read(path: &Path, _device: u64) -> io::Result<Vec<Item>> {
    basic(path)
}

/// File sizes only, when nothing more precise is available.
#[cfg(not(unix))]
fn basic(path: &Path) -> io::Result<Vec<Item>> {
    let mut items = Vec::new();
    for entry in std::fs::read_dir(path)?.flatten() {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_symlink() {
            continue;
        }
        let folder = kind.is_dir();
        let size = if folder {
            0
        } else {
            entry.metadata().map_or(0, |metadata| metadata.len())
        };
        items.push(Item {
            name: entry.file_name(),
            folder,
            size,
            identity: None,
        });
    }
    Ok(items)
}
