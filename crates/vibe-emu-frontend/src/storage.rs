//! Bounded reads and cooperative locking for small user files.
use std::{
    fs::{File, OpenOptions},
    io::{self, Read},
    path::{Path, PathBuf},
    time::Duration,
};

/// A missing file is distinct from an unreadable one.
pub fn read_optional(path: &Path, limit: u64, label: &str) -> io::Result<Option<Vec<u8>>> {
    let file = match File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    if !file.metadata()?.is_file() {
        return Err(io::Error::other(format!("Expected a regular {label}.")));
    }
    let mut bytes = Vec::new();
    file.take(limit.saturating_add(1)).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(io::Error::other(format!("The {label} is too large.")));
    }
    Ok(Some(bytes))
}

/// An exclusive save transaction. Keep the guard until the replacement is complete.
pub struct DirectoryLock {
    _file: File,
}

#[cfg(not(windows))]
impl Drop for DirectoryLock {
    fn drop(&mut self) {
        // A fork or duplicated descriptor may outlive this guard on Unix.
        // End the transaction here, without waiting for the last close.
        let _ = self._file.unlock();
    }
}

fn lock_path(path: &Path) -> PathBuf {
    let lock = path.with_file_name(".vibeemu-saves.lock");
    #[cfg(windows)]
    {
        use std::{
            ffi::OsString,
            path::{Component, Prefix},
        };

        // WSL exposes one directory under two server names. Windows checks
        // sharing separately for each spelling. Normalize just the lock.
        let mut parts = lock.components();
        if let Some(Component::Prefix(prefix)) = parts.next()
            && let Prefix::UNC(server, distro) | Prefix::VerbatimUNC(server, distro) = prefix.kind()
            && server.eq_ignore_ascii_case("wsl.localhost")
            && parts.next() == Some(Component::RootDir)
        {
            let mut name = OsString::from(if prefix.kind().is_verbatim() {
                r"\\?\UNC\wsl$\"
            } else {
                r"\\wsl$\"
            });
            name.push(distro);
            name.push(r"\");
            name.push(parts.as_path());
            return name.into();
        }
    }
    lock
}

fn busy() -> io::Error {
    io::Error::new(
        io::ErrorKind::WouldBlock,
        "Another window is saving here. Try again.",
    )
}

/// Lock a stable sibling of the file replaced by the atomic rename.
/// Never unlink the lock while a peer can open it.
pub fn lock_directory(path: &Path) -> io::Result<DirectoryLock> {
    let path = lock_path(path);
    let mut options = OpenOptions::new();
    options.create(true).truncate(false).write(true);
    #[cfg(windows)]
    let file = {
        use std::os::windows::fs::OpenOptionsExt;

        // WSL's file server rejects LockFileEx. An exclusive open covers
        // the whole transaction and the OS releases it even after a crash.
        const ERROR_SHARING_VIOLATION: i32 = 32;
        options.share_mode(0).open(path).map_err(|e| {
            if e.raw_os_error() == Some(ERROR_SHARING_VIOLATION) {
                busy()
            } else {
                e
            }
        })?
    };
    #[cfg(not(windows))]
    let file = {
        let file = options.open(path)?;
        file.try_lock().map_err(|e| match e {
            std::fs::TryLockError::WouldBlock => busy(),
            std::fs::TryLockError::Error(e) => e,
        })?;
        file
    };
    Ok(DirectoryLock { _file: file })
}

const SHORT_DELAYS_MS: [u64; 4] = [20, 50, 100, 200];

/// Retry a single atomic replacement when a peer is finishing a write, or
/// Windows briefly denies a rename (notably on WSL shares). Put any
/// preconditions inside the closure so they are checked again on retry.
/// Never retry a multi-step transaction that might already have committed.
pub fn retry_replace<T>(replace: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    retry_with(replace, SHORT_DELAYS_MS, std::thread::sleep)
}

/// Like [`retry_replace`], but allow a slow writer to finish syncing a file
/// on a shared drive. Use only on a worker thread, never on the UI thread.
pub fn retry_background_replace<T>(replace: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    retry_with(replace, background_delays(), std::thread::sleep)
}

fn background_delays() -> impl Iterator<Item = u64> {
    SHORT_DELAYS_MS
        .into_iter()
        .chain([400, 800, 1000, 1000, 1000, 1000])
}

fn retry_with<T>(
    mut replace: impl FnMut() -> io::Result<T>,
    busy_delays: impl IntoIterator<Item = u64>,
    mut wait: impl FnMut(Duration),
) -> io::Result<T> {
    // Waiting for a peer must not use up the rename attempts. Windows can
    // still deny a rename briefly just after that peer has closed its file.
    let mut busy = busy_delays.into_iter();
    let mut rename = SHORT_DELAYS_MS.into_iter();
    loop {
        let result = replace();
        let delay = match &result {
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => busy.next(),
            Err(e) if cfg!(windows) && matches!(e.raw_os_error(), Some(5 | 32)) => rename.next(),
            _ => None,
        };
        let Some(ms) = delay else { return result };
        wait(Duration::from_millis(ms));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retry_is_bounded_and_stops_on_conflict() {
        let mut waits = 0;
        let result = retry_with::<()>(|| Err(busy()), SHORT_DELAYS_MS, |_| waits += 1);
        assert_eq!(result.unwrap_err().kind(), io::ErrorKind::WouldBlock);
        assert_eq!(waits, 4);
        let mut attempts = 0;
        let result = retry_with::<()>(
            || {
                attempts += 1;
                if attempts == 1 {
                    Err(busy())
                } else {
                    Err(io::Error::other("changed"))
                }
            },
            SHORT_DELAYS_MS,
            |_| (),
        );
        assert_eq!(result.unwrap_err().to_string(), "changed");
        assert_eq!(attempts, 2);
    }

    #[test]
    fn background_writes_can_wait_for_a_slow_peer_but_eventually_report_a_busy_directory() {
        let mut elapsed = Duration::ZERO;
        let result = retry_with::<()>(
            || Err(busy()),
            background_delays(),
            |delay| elapsed += delay,
        );
        assert_eq!(result.unwrap_err().kind(), io::ErrorKind::WouldBlock);
        assert!((Duration::from_secs(5)..Duration::from_secs(6)).contains(&elapsed));
    }

    #[cfg(windows)]
    #[test]
    fn a_transient_windows_rename_failure_can_clear_after_waiting_for_another_writer() {
        let mut errors = std::iter::repeat_with(busy)
            .take(6)
            .chain([5, 32].map(io::Error::from_raw_os_error));
        let mut delays = Vec::new();
        retry_with(
            || errors.next().map_or(Ok(()), Err),
            background_delays(),
            |delay| delays.push(delay.as_millis()),
        )
        .unwrap();
        assert_eq!(delays, [20, 50, 100, 200, 400, 800, 20, 50]);
    }

    #[test]
    fn a_transaction_locks_siblings_but_not_other_directories() {
        let dir = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        let guard = lock_directory(&dir.path().join("first.sav")).unwrap();
        let sibling = dir.path().join("second.sav");
        let err = lock_directory(&sibling).err().expect("second writer");
        assert_eq!(err.kind(), io::ErrorKind::WouldBlock);
        assert!(lock_directory(&other.path().join("first.sav")).is_ok());
        drop(guard);
        assert!(lock_directory(&sibling).is_ok());
    }

    #[cfg(unix)]
    #[test]
    fn a_duplicated_descriptor_does_not_extend_the_save_transaction() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("shared.sav");
        let guard = lock_directory(&path).unwrap();
        let copy = guard._file.try_clone().unwrap();
        assert!(lock_directory(&path).is_err());
        drop(guard);
        let next = lock_directory(&path).unwrap();
        drop(copy);
        assert!(lock_directory(&path).is_err());
        drop(next);
        assert!(lock_directory(&path).is_ok());
    }

    #[cfg(windows)]
    #[test]
    fn both_wsl_names_lock_the_same_sibling_without_changing_other_unc_paths() {
        for (path, expected) in [
            (
                r"\\wsl.localhost\Ubuntu\Games\ポケット.sav",
                r"\\wsl$\Ubuntu\Games\.vibeemu-saves.lock",
            ),
            (
                r"\\?\UNC\WSL.LOCALHOST\Ubuntu-24.04\A B\a.sav",
                r"\\?\UNC\wsl$\Ubuntu-24.04\A B\.vibeemu-saves.lock",
            ),
            (
                r"\\wsl$\Debian\game.sav",
                r"\\wsl$\Debian\.vibeemu-saves.lock",
            ),
            (
                r"\\server\wsl.localhost\game.sav",
                r"\\server\wsl.localhost\.vibeemu-saves.lock",
            ),
            (
                r"C:\wsl.localhost\game.sav",
                r"C:\wsl.localhost\.vibeemu-saves.lock",
            ),
        ] {
            assert_eq!(lock_path(Path::new(path)), Path::new(expected));
        }
    }

    #[cfg(windows)]
    #[test]
    fn the_windows_handle_excludes_other_writers_until_close() {
        let dir = tempfile::tempdir().unwrap();
        let save = dir.path().join("game.sav");
        let guard = lock_directory(&save).unwrap();
        let writer = || OpenOptions::new().write(true).open(lock_path(&save));
        // A second open must fail even without calling LockFileEx.
        assert_eq!(writer().unwrap_err().raw_os_error(), Some(32));
        drop(guard);
        let other = writer().unwrap();
        assert_eq!(
            lock_directory(&save).err().unwrap().kind(),
            io::ErrorKind::WouldBlock
        );
        drop(other);
        lock_directory(&save).unwrap();
    }
}
