//! Desktop battery files belong to the player. A ROM can be open in two
//! windows, or a patcher can replace its save while a game is running.
use super::*;
#[cfg(test)]
mod tests;
use std::fs::{File, OpenOptions};
use std::io::{self, Read};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};
use vibe_emu_core::{cartridge::BatteryClock, state_store::write_atomic};

const INTERVAL: Duration = Duration::from_secs(30);
// TPP1 has up to 2 MiB of SRAM. The largest supported clock footer is 48 bytes.
const MAX_SAVE: u64 = 2 * 1024 * 1024 + 48;

fn read(path: &Path) -> io::Result<Option<Vec<u8>>> {
    let file = match File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    if !file.metadata()?.is_file() {
        return Err(io::Error::other("Expected a regular save file."));
    }
    let mut bytes = Vec::new();
    file.take(MAX_SAVE + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_SAVE {
        return Err(io::Error::other("The save file is too large."));
    }
    Ok(Some(bytes))
}

struct DirectoryLock(File);

impl Drop for DirectoryLock {
    fn drop(&mut self) {
        // A fork or duplicated descriptor may outlive this guard on Unix.
        // End the transaction here, without waiting for the last close.
        let _ = self.0.unlock();
    }
}

// Lock a stable sibling, not the inode replaced by the atomic rename. An OS lock
// is released on process exit. Never unlink the lock while a peer can open it.
fn lock_directory(path: &Path) -> io::Result<DirectoryLock> {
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

#[derive(Clone)]
pub(super) struct Session {
    path: PathBuf,
    history: Arc<Mutex<History>>,
    has_backup: Arc<AtomicBool>,
}

struct History {
    // Compare with the exact file, including short saves and legacy clock formats.
    disk: Option<Vec<u8>>,
    // Ignore the host timestamp for dirty checks, but retain emulated clock changes.
    machine: Vec<u8>,
    revision: u64,
}

struct Snapshot {
    machine: Vec<u8>,
    portable: Vec<u8>,
}

impl Snapshot {
    fn capture(gb: &GameBoy) -> Option<Self> {
        Some(Self {
            machine: gb.export_sav(UNIX_EPOCH)?,
            portable: gb.export_sav(SystemTime::now())?,
        })
    }
}

fn conflict() -> io::Error {
    io::Error::other("The .sav changed outside this window. Your changes are still in memory.")
}

impl Session {
    pub(super) fn load(rom: &Path) -> io::Result<(Cartridge, Option<Self>)> {
        let path = rom.with_extension("sav");
        // The core handles legacy RTC sidecars. Never adopt a newer disk image
        // as our baseline if it changed while the cartridge was being read.
        let before = read(&path);
        let cart = Cartridge::from_file(rom)?;
        let Some(machine) = cart.export_sav(UNIX_EPOCH) else {
            return Ok((cart, None));
        };
        let disk = before?;
        if read(&path)? != disk {
            return Err(io::Error::other(
                "The save changed while opening the ROM. Try again.",
            ));
        }
        let backup = path.with_extension("sav.vibeemu-backup");
        let guard = Self {
            path,
            history: Arc::new(Mutex::new(History {
                disk,
                machine,
                revision: 0,
            })),
            has_backup: Arc::new(AtomicBool::new(backup.is_file())),
        };
        Ok((cart, Some(guard)))
    }

    fn backup(&self) -> PathBuf {
        self.path.with_extension("sav.vibeemu-backup")
    }

    fn check(&self, history: &History) -> io::Result<()> {
        if self.path.is_symlink() {
            return Err(io::Error::other(
                "The save is a symbolic link. Choose another file.",
            ));
        }
        if read(&self.path)? != history.disk {
            return Err(conflict());
        }
        Ok(())
    }

    fn save(&self, history: &mut History, snapshot: Snapshot, closing: bool) -> io::Result<()> {
        let dirty = history.machine != snapshot.machine;
        // An unchanged window must never undo an external patch, even at exit.
        // Preserve the first-save behavior for cartridges with no adjacent file.
        if !dirty && (!closing || history.disk.is_some() || self.path.is_file()) {
            return Ok(());
        }
        let _lock = lock_directory(&self.path)?;
        self.check(history)?;
        write_atomic(&self.path, &snapshot.portable)?;
        history.disk = Some(snapshot.portable);
        history.machine = snapshot.machine;
        Ok(())
    }

    pub(super) fn flush(&self, gb: &Mutex<Box<GameBoy>>) -> io::Result<()> {
        let snapshot = gb
            .lock()
            .map_err(|_| io::Error::other("Emulation stopped."))
            .map(|machine| Snapshot::capture(&machine))?
            .ok_or_else(|| io::Error::other("No battery save available."))?;
        let mut history = self
            .history
            .lock()
            .map_err(|_| io::Error::other("Save worker stopped."))?;
        // Invalidate a queued periodic write even when this flush is a no-op.
        history.revision += 1;
        self.save(&mut history, snapshot, true)
    }

    fn import(&self, gb: &mut GameBoy, source: &Path) -> io::Result<()> {
        let mut history = self
            .history
            .lock()
            .map_err(|_| io::Error::other("Save worker stopped."))?;
        history.revision += 1;
        let _lock = lock_directory(&self.path)?;
        self.check(&history)?;
        let incoming = read(source)?.ok_or_else(|| io::Error::other("Save file not found."))?;
        let now = SystemTime::now();
        let previous = gb
            .export_sav(now)
            .ok_or_else(|| io::Error::other("No battery save available."))?;
        // Validate into a separate cartridge. A corrupt clock or a failed
        // backup must leave both the live machine and the current file intact.
        let cart = gb
            .cartridge()
            .ok_or_else(|| io::Error::other("No cartridge."))?;
        let mut staged =
            Cartridge::try_from_bytes(cart.rom().to_vec()).map_err(io::Error::other)?;
        staged.import_sav(&incoming, BatteryClock::CatchUpTo(now))?;
        let portable = staged
            .export_sav(now)
            .ok_or_else(|| io::Error::other("No battery save available."))?;
        // Stage the current session separately. When restoring from the
        // backup itself, a failed replacement must not erase that backup.
        let backup = self.backup();
        if backup.is_symlink() || (backup.exists() && !backup.is_file()) {
            return Err(io::Error::other("Cannot replace the previous save backup."));
        }
        let pending = self.path.with_extension("sav.vibeemu-pending");
        if pending.try_exists()? {
            return Err(io::Error::other(format!(
                "An interrupted import left a save at {}. Move it to a safe location first.",
                pending.display()
            )));
        }
        write_atomic(&pending, &previous)?;
        if let Err(error) = self
            .check(&history)
            .and_then(|()| write_atomic(&self.path, &portable))
        {
            // The destination may already have been replaced if the final
            // directory sync failed. Keep the recovery copy in that case.
            if self.check(&history).is_ok() {
                let _ = std::fs::remove_file(&pending);
            }
            return Err(error);
        }
        if let Err(error) = std::fs::rename(&pending, &backup) {
            // Keep both copies on a failed promotion. Do not install new
            // SRAM under a running game if the import did not finish.
            return Err(io::Error::other(format!(
                "Save written. Previous save kept at {}. Restart the game. {error}",
                pending.display()
            )));
        }
        self.has_backup.store(true, Ordering::Relaxed);
        gb.import_sav(&incoming, BatteryClock::CatchUpTo(now))?;
        history.machine = gb.export_sav(UNIX_EPOCH).unwrap();
        history.disk = Some(portable);
        Ok(())
    }

    fn copy(&self, gb: &Mutex<Box<GameBoy>>, target: &Path) -> io::Result<()> {
        if !target
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("sav"))
        {
            return Err(io::Error::other("Choose a file with the .sav extension."));
        }
        if self.path == target
            || (target.exists()
                && self.path.exists()
                && target.canonicalize()? == self.path.canonicalize()?)
        {
            return Err(io::Error::other(
                "Choose a different name from the game's active save.",
            ));
        }
        let bytes = gb
            .lock()
            .map_err(|_| io::Error::other("Emulation stopped."))?
            .export_sav(SystemTime::now())
            .ok_or_else(|| io::Error::other("No battery save available."))?;
        write_atomic(target, &bytes)
    }
}

pub(super) struct Work {
    pub session: Option<Session>,
    pub import: Option<PathBuf>,
    pub reply: mpsc::Sender<Result<(), String>>,
}

impl Work {
    pub fn run(self, gb: &Mutex<Box<GameBoy>>) {
        let result = match (self.session, self.import) {
            (Some(session), None) => session.flush(gb),
            (Some(session), Some(path)) => match gb.lock() {
                Ok(mut machine) => session.import(&mut machine, &path),
                Err(_) => Err(io::Error::other("Emulation stopped.")),
            },
            (None, None) => Ok(()),
            (None, Some(_)) => Err(io::Error::other("No battery save available.")),
        };
        let _ = self.reply.send(result.map_err(|e| e.to_string()));
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Action {
    Import,
    Export,
    Restore,
}

pub(super) struct Panel {
    pub session: Option<Session>,
    pub retry: Option<rom::Change>,
    due: Instant,
    pending: Option<mpsc::Receiver<io::Result<()>>>,
    pub warned: bool,
    pub exported: Option<desktop::paths::SavedFile>,
}

impl Panel {
    pub fn new(session: Option<Session>) -> Self {
        Self {
            session,
            retry: None,
            due: Instant::now() + INTERVAL,
            pending: None,
            warned: false,
            exported: None,
        }
    }

    pub fn can_restore(&self) -> bool {
        self.session
            .as_ref()
            .is_some_and(|s| s.has_backup.load(Ordering::Relaxed))
    }

    fn tick(&mut self, gb: &Mutex<Box<GameBoy>>) -> io::Result<()> {
        let Some(session) = &self.session else {
            return Ok(());
        };
        if let Some(rx) = &self.pending {
            let result = match rx.try_recv() {
                Ok(r) => r,
                Err(mpsc::TryRecvError::Empty) => return Ok(()),
                Err(_) => Err(io::Error::other("The save worker stopped.")),
            };
            self.pending = None;
            if result.is_ok() {
                self.warned = false;
            }
            return result;
        }
        let now = Instant::now();
        if now < self.due {
            return Ok(());
        }
        let (revision, snapshot) = {
            let Ok(history) = session.history.try_lock() else {
                return Ok(());
            };
            let Ok(machine) = gb.try_lock() else {
                return Ok(());
            };
            self.due = now + INTERVAL;
            let Some(snapshot) = Snapshot::capture(&machine) else {
                return Ok(());
            };
            if history.machine == snapshot.machine {
                return Ok(());
            }
            (history.revision, snapshot)
        };
        let session = session.clone();
        let (tx, rx) = mpsc::channel();
        thread::Builder::new()
            .name("battery-writer".into())
            .spawn(move || {
                let mut history = session.history.lock().unwrap();
                // A close, import or ROM change may have already saved newer data.
                let result = if revision == history.revision {
                    session.save(&mut history, snapshot, false)
                } else {
                    Ok(())
                };
                let _ = tx.send(result);
            })?;
        self.pending = Some(rx);
        Ok(())
    }
}

impl VibeEmuApp {
    pub(super) fn poll_battery(&mut self, ctx: &egui::Context) {
        if self.loading.is_some() || self.problem.is_some() || self.states.pending.is_some() {
            return;
        }
        if let Err(error) = self.battery.tick(&self.gb)
            && !self.battery.warned
        {
            self.pause();
            self.battery.warned = true;
            self.battery.retry = None;
            self.problem = Some(Problem::Battery {
                detail: error.to_string(),
                quitting: false,
            });
        }
        if self.battery.pending.is_some() {
            ctx.request_repaint_after(Duration::from_millis(100));
        } else if self.battery.session.is_some() {
            // A paused game may otherwise stop receiving UI frames before the next save.
            ctx.request_repaint_after(
                self.battery
                    .due
                    .saturating_duration_since(Instant::now())
                    .max(Duration::from_millis(200)),
            );
        }
    }

    pub(super) fn export_copy(&mut self) -> io::Result<bool> {
        let Some(session) = &self.battery.session else {
            return Err(io::Error::other("No battery save available."));
        };
        let default = session.path.with_extension("copy.sav");
        let Some(target) = FileDialog::new()
            .add_filter("In-game save", &["sav"])
            .set_file_name(default.file_name().unwrap_or_default().to_string_lossy())
            .save_file()
        else {
            return Ok(false);
        };
        session.copy(&self.gb, &target)?;
        self.battery.exported = Some(desktop::paths::SavedFile::new(target));
        Ok(true)
    }

    pub(super) fn battery_command(&mut self, action: Action) {
        if !self.action_enabled(vibe_emu_frontend::Action::CloseRom) || self.problem.is_some() {
            return;
        }
        let Some(session) = &self.battery.session else {
            return;
        };
        if action == Action::Export {
            if let Err(e) = self.export_copy() {
                self.problem = Some(Problem::SaveFile(e.to_string()));
            }
            return;
        }
        if self.serial_in_use() {
            return;
        }
        let path = match action {
            Action::Import => FileDialog::new()
                .add_filter("In-game save", &["sav"])
                .pick_file(),
            Action::Restore => Some(session.backup()),
            Action::Export => unreachable!(),
        };
        if let Some(path) = path {
            self.problem = Some(Problem::ConfirmImport {
                path,
                restore: action == Action::Restore,
            });
        }
    }
}
