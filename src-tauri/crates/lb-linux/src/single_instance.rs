//! Linux single-instance enforcement (`flock`) and Unix domain socket
//! argument forwarding.
//!
//! Ensures at most one `little-box` process runs per application identifier
//! even in minimal X11 sessions where no D-Bus session bus is available for
//! `tauri-plugin-single-instance`.

use std::env;
use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{self, Read, Write};
use std::net::Shutdown;
use std::os::fd::AsRawFd;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

const MAX_PAYLOAD_BYTES: usize = 64 * 1024;
const CONNECT_ATTEMPTS: usize = 25;
const CONNECT_RETRY_DELAY: Duration = Duration::from_millis(20);
const IO_TIMEOUT: Duration = Duration::from_secs(1);

/// Result of attempting to acquire the single-instance lock.
pub enum AcquireOutcome {
    /// This process is the primary instance and owns the lock and socket.
    Primary(SingleInstance),
    /// Another instance is already running; CLI arguments were forwarded if possible.
    Secondary { forwarded: bool },
}

/// Active primary single-instance guard.
///
/// Keeps the exclusive `flock` held for the lifetime of the process and cleans
/// up the Unix domain socket on shutdown or drop.
pub struct SingleInstance {
    _lock: File,
    listener: Mutex<Option<UnixListener>>,
    socket_path: PathBuf,
    stop: Arc<AtomicBool>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

impl SingleInstance {
    /// Acquires the single-instance lock for `identifier`, or forwards `args`
    /// to the already-running primary instance over its Unix domain socket.
    pub fn acquire(identifier: &str, args: &[String]) -> io::Result<AcquireOutcome> {
        let dir = runtime_dir()?;
        Self::acquire_in_dir(&dir, identifier, args)
    }

    /// Acquires the single-instance lock inside a specific runtime directory.
    pub fn acquire_in_dir(
        dir: &Path,
        identifier: &str,
        args: &[String],
    ) -> io::Result<AcquireOutcome> {
        let safe_id = sanitize_identifier(identifier);
        let lock_path = dir.join(format!("{safe_id}.lock"));
        let socket_path = dir.join(format!("{safe_id}.sock"));

        let lock_file = OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .truncate(false)
            .mode(0o600)
            .open(&lock_path)?;

        if !try_flock_exclusive(&lock_file)? {
            let forwarded = forward_args(&socket_path, args);
            return Ok(AcquireOutcome::Secondary { forwarded });
        }

        // We hold the exclusive kernel flock, so any existing socket file is
        // stale from an earlier crash and safe to remove.
        let _ = fs::remove_file(&socket_path);
        let listener = UnixListener::bind(&socket_path)?;
        let _ = fs::set_permissions(&socket_path, fs::Permissions::from_mode(0o600));

        Ok(AcquireOutcome::Primary(Self {
            _lock: lock_file,
            listener: Mutex::new(Some(listener)),
            socket_path,
            stop: Arc::new(AtomicBool::new(false)),
            worker: Mutex::new(None),
        }))
    }

    /// Starts accepting forwarded CLI invocations on a background thread.
    pub fn start_listener<F>(&self, on_args: F)
    where
        F: Fn(Vec<String>) + Send + 'static,
    {
        let Some(listener) = self.listener.lock().ok().and_then(|mut slot| slot.take()) else {
            return;
        };
        let stop = Arc::clone(&self.stop);
        let handle = thread::Builder::new()
            .name("lb-single-instance".into())
            .spawn(move || {
                for stream in listener.incoming() {
                    if stop.load(Ordering::Acquire) {
                        break;
                    }
                    let Ok(mut stream) = stream else {
                        continue;
                    };
                    let _ = stream.set_read_timeout(Some(IO_TIMEOUT));
                    let _ = stream.set_write_timeout(Some(IO_TIMEOUT));
                    if let Some(args) = read_args(&mut stream) {
                        let _ = stream.write_all(b"ok\n");
                        let _ = stream.flush();
                        on_args(args);
                    }
                }
            });
        if let Ok(handle) = handle
            && let Ok(mut slot) = self.worker.lock()
        {
            *slot = Some(handle);
        }
    }

    /// Stops the listener thread and removes the Unix domain socket.
    pub fn shutdown(&self) {
        if self.stop.swap(true, Ordering::AcqRel) {
            return;
        }
        // Wake the blocking `accept()` call if the worker thread is running.
        let _ = UnixStream::connect(&self.socket_path);
        if let Ok(mut slot) = self.worker.lock()
            && let Some(handle) = slot.take()
        {
            let _ = handle.join();
        }
        if let Ok(mut slot) = self.listener.lock() {
            let _ = slot.take();
        }
        let _ = fs::remove_file(&self.socket_path);
    }
}

impl Drop for SingleInstance {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn sanitize_identifier(identifier: &str) -> String {
    let cleaned: String = identifier
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        .collect();
    if cleaned.is_empty() {
        "little-box".into()
    } else {
        cleaned
    }
}

fn runtime_dir() -> io::Result<PathBuf> {
    if let Some(xdg) = env::var_os("XDG_RUNTIME_DIR").filter(|v| !v.is_empty()) {
        let path = PathBuf::from(xdg);
        if path.is_dir() {
            return Ok(path);
        }
    }
    let uid = unsafe { libc::geteuid() };
    let fallback = env::temp_dir().join(format!("little-box-{uid}"));
    if !fallback.exists() {
        DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&fallback)?;
    }
    let meta = fs::symlink_metadata(&fallback)?;
    if !meta.file_type().is_dir() || meta.uid() != uid {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "fallback runtime directory is not owned by the current user",
        ));
    }
    let _ = fs::set_permissions(&fallback, fs::Permissions::from_mode(0o700));
    Ok(fallback)
}

fn try_flock_exclusive(file: &File) -> io::Result<bool> {
    let rc = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
    if rc == 0 {
        Ok(true)
    } else {
        let err = io::Error::last_os_error();
        if err.raw_os_error() == Some(libc::EWOULDBLOCK) {
            Ok(false)
        } else {
            Err(err)
        }
    }
}

fn forward_args(socket_path: &Path, args: &[String]) -> bool {
    let Ok(mut payload) = serde_json::to_vec(args) else {
        return false;
    };
    payload.push(b'\n');
    if payload.len() > MAX_PAYLOAD_BYTES {
        return false;
    }

    for attempt in 0..CONNECT_ATTEMPTS {
        match UnixStream::connect(socket_path) {
            Ok(mut stream) => {
                let _ = stream.set_write_timeout(Some(IO_TIMEOUT));
                let _ = stream.set_read_timeout(Some(IO_TIMEOUT));
                if stream.write_all(&payload).is_err() || stream.flush().is_err() {
                    return false;
                }
                let _ = stream.shutdown(Shutdown::Write);
                let mut ack = [0u8; 8];
                let _ = stream.read(&mut ack);
                return true;
            }
            Err(_) if attempt + 1 < CONNECT_ATTEMPTS => {
                thread::sleep(CONNECT_RETRY_DELAY);
            }
            Err(_) => return false,
        }
    }
    false
}

fn read_args(stream: &mut UnixStream) -> Option<Vec<String>> {
    let mut raw = String::new();
    stream
        .take(MAX_PAYLOAD_BYTES as u64)
        .read_to_string(&mut raw)
        .ok()?;
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    serde_json::from_str::<Vec<String>>(trimmed).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    fn temp_runtime(label: &str) -> PathBuf {
        let dir =
            env::temp_dir().join(format!("lb-single-instance-{label}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn enforces_single_instance_and_forwards_args_over_unix_socket() {
        let dir = temp_runtime("forward");
        let id = "com.little-box.test";

        let primary = match SingleInstance::acquire_in_dir(&dir, id, &[]).unwrap() {
            AcquireOutcome::Primary(guard) => guard,
            AcquireOutcome::Secondary { .. } => panic!("expected primary instance"),
        };

        let (tx, rx) = mpsc::channel();
        primary.start_listener(move |args| {
            let _ = tx.send(args);
        });

        let second = SingleInstance::acquire_in_dir(&dir, id, &["--launcher".into()]).unwrap();
        assert!(matches!(
            second,
            AcquireOutcome::Secondary { forwarded: true }
        ));
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(2)).unwrap(),
            vec!["--launcher".to_string()]
        );

        let third = SingleInstance::acquire_in_dir(&dir, id, &["--clipboard".into()]).unwrap();
        assert!(matches!(
            third,
            AcquireOutcome::Secondary { forwarded: true }
        ));
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(2)).unwrap(),
            vec!["--clipboard".to_string()]
        );

        let fourth = SingleInstance::acquire_in_dir(&dir, id, &["--show".into()]).unwrap();
        assert!(matches!(
            fourth,
            AcquireOutcome::Secondary { forwarded: true }
        ));
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(2)).unwrap(),
            vec!["--show".to_string()]
        );

        drop(primary);
        assert!(!dir.join("com.little-box.test.sock").exists());

        // After the primary exits, a new launch becomes primary.
        let restarted = SingleInstance::acquire_in_dir(&dir, id, &[]).unwrap();
        assert!(matches!(restarted, AcquireOutcome::Primary(_)));
        drop(restarted);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn recovers_cleanly_from_stale_socket_after_crash() {
        let dir = temp_runtime("stale");
        let id = "com.little-box.stale";
        let sock_path = dir.join(format!("{id}.sock"));
        // Simulate a leftover socket file with no live process holding the flock.
        fs::write(&sock_path, b"stale").unwrap();
        assert!(sock_path.exists());

        let primary = match SingleInstance::acquire_in_dir(&dir, id, &[]).unwrap() {
            AcquireOutcome::Primary(guard) => guard,
            AcquireOutcome::Secondary { .. } => panic!("expected stale socket recovery"),
        };

        let (tx, rx) = mpsc::channel();
        primary.start_listener(move |args| {
            let _ = tx.send(args);
        });

        let secondary = SingleInstance::acquire_in_dir(&dir, id, &["--show".into()]).unwrap();
        assert!(matches!(
            secondary,
            AcquireOutcome::Secondary { forwarded: true }
        ));
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(2)).unwrap(),
            vec!["--show".to_string()]
        );

        drop(primary);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn separate_identifiers_do_not_block_each_other() {
        let dir = temp_runtime("separate");
        let release = SingleInstance::acquire_in_dir(&dir, "com.little-box.app", &[]).unwrap();
        let dev = SingleInstance::acquire_in_dir(&dir, "com.little-box.app.dev", &[]).unwrap();
        assert!(matches!(release, AcquireOutcome::Primary(_)));
        assert!(matches!(dev, AcquireOutcome::Primary(_)));
        drop(release);
        drop(dev);
        fs::remove_dir_all(&dir).unwrap();
    }
}
