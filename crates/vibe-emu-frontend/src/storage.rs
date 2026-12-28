//! Bounded reads and cooperative locking for small user files.
use std::{
    fs::{File, OpenOptions},
    io::{self, Read},
    path::Path,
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

pub struct DirectoryLock(File);

impl Drop for DirectoryLock {
    fn drop(&mut self) {
        // A fork or duplicated descriptor may outlive this guard on Unix.
        // End the transaction here, without waiting for the last close.
        let _ = self.0.unlock();
    }
}

// Lock a stable sibling, not the inode replaced by the atomic rename. An OS lock
// is released on process exit. Never unlink the lock while a peer can open it.
pub fn lock_directory(path: &Path) -> io::Result<DirectoryLock> {
    let lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(path.with_file_name(".vibeemu-saves.lock"))?;
    lock.try_lock().map_err(|e| match e {
        std::fs::TryLockError::WouldBlock => {
            io::Error::other("Another window is saving here. Try again.")
        }
        std::fs::TryLockError::Error(e) => e,
    })?;
    Ok(DirectoryLock(lock))
}
