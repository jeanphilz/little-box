//! Drives and Trash.

use std::ffi::CString;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::process::Command;

/// File systems that hold user data.
const KINDS: &[&str] = &[
    "bcachefs", "btrfs", "exfat", "ext2", "ext3", "ext4", "f2fs", "fuseblk", "jfs", "ntfs",
    "ntfs3", "vfat", "xfs", "zfs",
];
/// System mounts: packages, boot, containers.
const SKIPPED: &[&str] = &["/boot", "/snap", "/var/lib/docker", "/var/snap"];

pub struct Drive {
    /// Mount point.
    pub path: String,
    /// Name of the mount folder; empty for the root.
    pub label: String,
    pub total: u64,
    pub free: u64,
}

/// `\040` turns back into a space, as the kernel writes it.
fn unescape(field: &str) -> String {
    let mut bytes = Vec::with_capacity(field.len());
    let mut rest = field.as_bytes();
    while let Some((&first, after)) = rest.split_first() {
        let code = (first == b'\\')
            .then(|| after.get(..3))
            .flatten()
            .and_then(|digits| std::str::from_utf8(digits).ok())
            .and_then(|digits| u8::from_str_radix(digits, 8).ok());
        match code {
            Some(code) => {
                bytes.push(code);
                rest = &after[3..];
            }
            None => {
                bytes.push(first);
                rest = after;
            }
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

/// Mount points to offer, the root included whatever its type; a given device
/// only appears once.
fn mount_points(table: &str) -> Vec<String> {
    let mut seen = Vec::new();
    let mut points = Vec::new();
    for line in table.lines() {
        let mut fields = line.split_ascii_whitespace();
        let (Some(device), Some(point), Some(kind)) = (fields.next(), fields.next(), fields.next())
        else {
            continue;
        };
        let point = unescape(point);
        let skipped = SKIPPED
            .iter()
            .any(|folder| Path::new(&point).starts_with(folder));
        if (point != "/" && (!KINDS.contains(&kind) || skipped)) || seen.contains(&device) {
            continue;
        }
        seen.push(device);
        points.push(point);
    }
    points
}

/// (size, free space for the user), in bytes.
fn space(path: &str) -> Option<(u64, u64)> {
    let path = CString::new(Path::new(path).as_os_str().as_bytes()).ok()?;
    // SAFETY: `statvfs` only writes into the structure provided.
    let mut info: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(path.as_ptr(), &mut info) } != 0 {
        return None;
    }
    // Types differ between architectures.
    #[allow(clippy::unnecessary_cast)]
    let (blocks, free, size) = (
        info.f_blocks as u64,
        info.f_bavail as u64,
        info.f_frsize as u64,
    );
    Some((blocks * size, free * size))
}

pub fn drives() -> Vec<Drive> {
    let table = std::fs::read_to_string("/proc/self/mounts").unwrap_or_default();
    mount_points(&table)
        .into_iter()
        // A file mounted on its own (containers) is not a drive.
        .filter(|path| Path::new(path).is_dir())
        .filter_map(|path| {
            let (total, free) = space(&path).filter(|&(total, _)| total > 0)?;
            let label = Path::new(&path)
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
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

/// Sends to the desktop Trash. `path` is absolute.
pub fn recycle(path: &Path) -> Result<(), String> {
    let output = Command::new("gio")
        .arg("trash")
        .arg(path)
        .output()
        .map_err(|error| error.to_string())?;
    if output.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_data_filesystems_are_offered() {
        let table = "/dev/sda2 / ext4 rw 0 0\n\
            proc /proc proc rw 0 0\n\
            /dev/loop0 /snap/core/1 squashfs ro 0 0\n\
            /dev/sda1 /boot/efi vfat rw 0 0\n\
            /dev/sdb1 /media/a/My\\040photos exfat rw 0 0\n\
            /dev/sda2 /home ext4 rw 0 0\n\
            tmpfs /run tmpfs rw 0 0\n";
        assert_eq!(mount_points(table), ["/", "/media/a/My photos"]);
    }

    #[test]
    fn the_root_reports_its_space() {
        let root = drives().into_iter().find(|d| d.path == "/").unwrap();
        assert!(root.total > root.free && root.label.is_empty());
    }
}
