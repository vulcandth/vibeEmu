//! Each player has its own cartridge RAM. Linked players may deliberately
//! share a .sav, so the last complete save wins. Never merge two cartridges.
use super::*;
#[cfg(test)]
mod tests;
use std::io;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};
use vibe_emu_core::{cartridge::BatteryClock, state_store::write_atomic};
use vibe_emu_frontend::storage::{
    lock_directory, read_optional, retry_background_replace, retry_replace,
};

// Sample in wall time so pausing and fast-forward don't change the interval.
// As in SameBoy, let writes settle for one poll before saving the cartridge.
const INTERVAL: Duration = Duration::from_millis(250);
const RETRY_INTERVAL: Duration = Duration::from_secs(5);
// Covers the largest save (2 MiB TPP1 RAM plus its clock).
const MAX_SAVE: u64 = 2 * 1024 * 1024 + 48;

fn read(path: &Path) -> io::Result<Option<Vec<u8>>> {
    read_optional(path, MAX_SAVE, "save file")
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
    ram_len: usize,
}

fn battery_ram(gb: &GameBoy) -> &[u8] {
    gb.cartridge()
        .filter(|cart| cart.has_battery())
        .map_or(&[], Cartridge::ram)
}

impl Snapshot {
    fn capture(gb: &GameBoy) -> Option<Self> {
        Some(Self {
            machine: gb.export_sav(UNIX_EPOCH)?,
            portable: gb.export_sav(SystemTime::now())?,
            ram_len: battery_ram(gb).len(),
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

    fn check_target(&self) -> io::Result<()> {
        if self.path.is_symlink() {
            return Err(io::Error::other(
                "The save is a symbolic link. Choose another file.",
            ));
        }
        Ok(())
    }

    fn check_import(&self, history: &History) -> io::Result<()> {
        self.check_target()?;
        if read(&self.path)? != history.disk {
            return Err(conflict());
        }
        Ok(())
    }

    fn save(&self, history: &mut History, snapshot: Snapshot) -> io::Result<()> {
        if history.machine == snapshot.machine {
            return Ok(());
        }
        let clock_only = history
            .machine
            .starts_with(&snapshot.machine[..snapshot.ram_len]);
        let written = retry_background_replace(|| {
            let _lock = lock_directory(&self.path)?;
            self.check_target()?;
            // A clock ticks even in an idle second window. Don't let that
            // alone roll back a partner's save when the window closes.
            if clock_only && read(&self.path)? != history.disk {
                return Ok(false);
            }
            write_atomic(&self.path, &snapshot.portable)?;
            Ok(true)
        })?;
        if written {
            history.disk = Some(snapshot.portable);
            history.machine = snapshot.machine;
        }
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
        self.save(&mut history, snapshot)
    }

    fn import(&self, gb: &mut GameBoy, source: &Path) -> io::Result<()> {
        let mut history = self
            .history
            .lock()
            .map_err(|_| io::Error::other("Save worker stopped."))?;
        history.revision += 1;
        let _lock = lock_directory(&self.path)?;
        self.check_import(&history)?;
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
        // An MBC6 SRAM dump can omit the flash and its hidden sector.
        // Start from the live image so the staged file keeps the same tail.
        if incoming.len() < cart.ram().len() {
            staged.import_sav(&previous, BatteryClock::Emulated)?;
        }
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
        retry_replace(|| write_atomic(&pending, &previous))?;
        if let Err(error) = retry_replace(|| {
            self.check_import(&history)?;
            write_atomic(&self.path, &portable)
        }) {
            // The destination may already have been replaced if the final
            // directory sync failed. Keep the recovery copy in that case.
            if self.check_import(&history).is_ok() {
                let _ = std::fs::remove_file(&pending);
            }
            return Err(error);
        }
        if let Err(error) = retry_replace(|| std::fs::rename(&pending, &backup)) {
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
        retry_replace(|| write_atomic(target, &bytes))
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
    due: Instant,
    pending: Option<mpsc::Receiver<io::Result<()>>>,
    observed: Option<Vec<u8>>,
    pub failure: Option<String>,
    pub exported: Option<desktop::paths::SavedFile>,
}

impl Panel {
    pub fn new(session: Option<Session>) -> Self {
        Self {
            session,
            due: Instant::now() + INTERVAL,
            pending: None,
            observed: None,
            failure: None,
            exported: None,
        }
    }

    pub fn can_restore(&self) -> bool {
        self.session
            .as_ref()
            .is_some_and(|s| s.has_backup.load(Ordering::Relaxed))
    }

    pub(super) fn flushed(&mut self) {
        // A successful import or close supersedes any older worker result.
        self.pending = None;
        self.observed = None;
        self.failure = None;
        self.due = Instant::now() + INTERVAL;
    }

    // A ROM change can fail without the player ever choosing a save file.
    pub(super) fn write_error(&self, detail: String) -> String {
        match &self.session {
            Some(session) => format!("{detail}\n{}", session.path.display()),
            None => detail,
        }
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
                self.failure = None;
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
            // Compare only physical battery RAM. The clock runs even when
            // the game isn't saving. Include its footer with each actual
            // write and on close. An idle poll allocates nothing.
            let ram = battery_ram(&machine);
            if history.machine.starts_with(ram) {
                self.observed = None;
                self.failure = None;
                return Ok(());
            }
            if self.observed.as_deref() != Some(ram) {
                let observed = self.observed.get_or_insert_with(Vec::new);
                observed.clear();
                observed.extend_from_slice(ram);
                return Ok(());
            }
            let Some(snapshot) = Snapshot::capture(&machine) else {
                return Ok(());
            };
            self.observed = None;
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
                    session.save(&mut history, snapshot)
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
        if self.quit != rom::Quit::Idle
            || self.loading.is_some()
            || self.problem.is_some()
            || self.states.pending.is_some()
        {
            return;
        }
        if let Err(error) = self.battery.tick(&self.gb) {
            // A temporary disconnect should not halt play or a link session.
            // A close always tries the current image again before prompting.
            self.battery.due = Instant::now() + RETRY_INTERVAL;
            if self.battery.failure.is_none() {
                let detail = self.battery.write_error(error.to_string());
                log::warn!("Battery save failed: {detail}");
                self.battery.failure = Some(detail);
            }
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
        let target = FileDialog::new()
            .add_filter("In-game save", &["sav"])
            .set_file_name(default.file_name().unwrap_or_default().to_string_lossy())
            .save_file();
        self.export_to(target)
    }

    pub(super) fn export_to(&mut self, target: Option<PathBuf>) -> io::Result<bool> {
        let Some(target) = target else {
            return Ok(false);
        };
        let Some(session) = &self.battery.session else {
            return Err(io::Error::other("No battery save available."));
        };
        session
            .copy(&self.gb, &target)
            .map_err(|error| io::Error::other(format!("{error}\n{}", target.display())))?;
        self.battery.exported = Some(desktop::paths::SavedFile::new(target));
        Ok(true)
    }

    pub(super) fn battery_command(&mut self, action: Action) {
        // Import swaps the live cartridge RAM. Export never touches it.
        if crate::RA_RULES.hardcore() && action != Action::Export {
            return;
        }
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
