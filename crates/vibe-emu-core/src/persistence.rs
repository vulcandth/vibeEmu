//! Same-directory, atomic replacement for battery saves and state slots.
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Write},
    path::Path,
    sync::atomic::{AtomicU32, Ordering},
};

pub(crate) struct StagedFile<'a> {
    target: &'a Path,
    temp: std::path::PathBuf,
}

impl Drop for StagedFile<'_> {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.temp);
    }
}

impl<'a> StagedFile<'a> {
    pub(crate) fn new(path: &'a Path, bytes: &[u8]) -> io::Result<Self> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        stage_with(path, &NEXT, |file| file.write_all(bytes))
    }

    pub(crate) fn persist(self) -> io::Result<()> {
        fs::rename(&self.temp, self.target)?;
        #[cfg(unix)]
        File::open(parent(self.target))?.sync_all()?;
        Ok(())
    }
}

fn parent(path: &Path) -> &Path {
    path.parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
}

fn stage_with<'a>(
    path: &'a Path,
    next_id: &AtomicU32,
    write: impl FnOnce(&mut File) -> io::Result<()>,
) -> io::Result<StagedFile<'a>> {
    if path.is_dir() {
        return Err(io::Error::new(
            io::ErrorKind::IsADirectory,
            path.display().to_string(),
        ));
    }
    let parent = parent(path);
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let (staging, mut file) = loop {
        let id = next_id.fetch_add(1, Ordering::Relaxed);
        let name = parent.join(format!(".vibeemu-{}-{id}.tmp", std::process::id()));
        if name == path {
            continue;
        }
        match options.open(&name) {
            Ok(file) => break (name, file),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    };
    let staged = StagedFile {
        target: path,
        temp: staging,
    };
    let result = write(&mut file).and_then(|()| file.sync_all());
    drop(file);
    result?;
    Ok(staged)
}

#[cfg(test)]
#[path = "../tests/unit/persistence/tests.rs"]
mod tests;
