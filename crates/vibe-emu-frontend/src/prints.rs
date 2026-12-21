//! Persistent Game Boy Printer album shared by desktop and Android.
//!
//! Paper is stored as native-size grayscale PNGs. A cartridge can split a
//! long job into several sheets. Publish each section immediately, replacing
//! the partial image atomically when the cartridge continues without a feed.

use std::{
    fs::{self, File},
    io::{self, BufReader, BufWriter},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, mpsc},
    thread,
    time::{SystemTime, UNIX_EPOCH},
};
use vibe_emu_core::printer::{Printer, Sheet};

/// Maximum rows in a joined print. Longer rolls continue in a new file.
/// This also bounds the memory needed to load a picture for display.
pub const MAX_HEIGHT: usize = 144 * 32;
const WIDTH: usize = Sheet::WIDTH;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// Microseconds since the Unix epoch, adjusted to avoid name collisions.
    pub id: u64,
    pub favorite: bool,
    pub bytes: u64,
}

#[derive(Clone, Debug)]
pub struct Album(PathBuf);

// A gallery can be open in several views while the printer appends a new
// section. Serialize only the final check/rename and removals, never PNG
// encoding, fsync or a player waiting for the emulation thread.
static FILE_CHANGES: Mutex<()> = Mutex::new(());

impl Album {
    pub fn new(folder: PathBuf) -> Self {
        Self(folder)
    }

    pub fn folder(&self) -> &Path {
        &self.0
    }

    pub fn path(&self, id: u64) -> PathBuf {
        self.0.join(format!("print-{id:020}.png"))
    }

    fn marker(&self, id: u64) -> PathBuf {
        self.path(id).with_extension("favorite")
    }

    /// Only include regular files with names allocated by this album.
    pub fn entries(&self) -> io::Result<Vec<Entry>> {
        let files = match fs::read_dir(&self.0) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            other => other?,
        };
        let mut entries = Vec::new();
        for file in files {
            let file = file?;
            let name = file.file_name();
            let Some(id) = name
                .to_str()
                .and_then(|s| s.strip_prefix("print-"))
                .and_then(|s| s.strip_suffix(".png"))
                .and_then(|s| s.parse::<u64>().ok())
            else {
                continue;
            };
            if self.path(id) != file.path() || !file.file_type()?.is_file() {
                continue;
            }
            entries.push(Entry {
                id,
                favorite: self.marker(id).is_file(),
                bytes: file.metadata()?.len(),
            });
        }
        entries.sort_unstable_by_key(|p| std::cmp::Reverse(p.id));
        Ok(entries)
    }

    pub fn set_favorite(&self, id: u64, favorite: bool) -> io::Result<()> {
        let _guard = FILE_CHANGES.lock().unwrap();
        if !self.path(id).symlink_metadata()?.is_file() {
            return Err(io::Error::other("Print is not a regular file"));
        }
        let marker = self.marker(id);
        if favorite {
            match File::create_new(&marker) {
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists && marker.is_file() => Ok(()),
                result => result.map(drop),
            }
        } else {
            remove_marker(&marker)
        }
    }

    pub fn remove(&self, id: u64) -> io::Result<()> {
        let _guard = FILE_CHANGES.lock().unwrap();
        fs::remove_file(self.path(id))?;
        remove_marker(&self.marker(id))
    }

    /// Decode only the format written by the printer. A damaged file or
    /// external edit cannot make the album allocate an arbitrary-size image.
    pub fn pixels(&self, id: u64) -> io::Result<Vec<u8>> {
        let path = self.path(id);
        let attr = path.symlink_metadata()?;
        if !attr.is_file() || attr.len() > 2 * 1024 * 1024 {
            return Err(io::Error::other("Invalid print file"));
        }
        let mut reader = png::Decoder::new(BufReader::new(File::open(path)?)).read_info()?;
        let info = reader.info();
        if info.width != WIDTH as u32
            || !(1..=MAX_HEIGHT as u32).contains(&info.height)
            || info.color_type != png::ColorType::Grayscale
            || info.bit_depth != png::BitDepth::Eight
            || info.animation_control.is_some()
        {
            return Err(io::Error::other("Invalid printer image"));
        }
        let mut pixels = vec![0; WIDTH * info.height as usize];
        reader.next_frame(&mut pixels)?;
        reader.finish()?;
        Ok(pixels)
    }

    /// Return a validated PNG for export or display on another platform.
    /// Strip metadata and trailing bytes from externally edited files.
    pub fn png(&self, id: u64) -> io::Result<Vec<u8>> {
        let image = self.pixels(id)?;
        let mut bytes = Vec::new();
        encode(&mut bytes, &image)?;
        Ok(bytes)
    }

    /// Each attached printer owns its own roll. Both the queue and the
    /// notifications are bounded, even if a host stops repainting.
    pub fn connect(&self) -> io::Result<(Printer, Notifications)> {
        fs::create_dir_all(&self.0)?;
        let events = Notifications::default();
        let (send, receive) = mpsc::sync_channel(16);
        let mut roll = Roll::new(self.clone());
        let report = events.clone();
        let thread = thread::Builder::new()
            .name("vibeEmu printer".into())
            .spawn(move || {
                for sheet in receive {
                    report.report(roll.append(sheet).map_err(|e| e.to_string()));
                }
            })?;
        let writer = Writer {
            send: Some(send),
            thread: Some(thread),
            events: events.clone(),
        };
        Ok((Printer::new(move |sheet| writer.submit(sheet)), events))
    }
}

fn encode(out: impl io::Write, pixels: &[u8]) -> io::Result<()> {
    crate::image::write_png(
        out,
        WIDTH as u32,
        (pixels.len() / WIDTH) as u32,
        png::ColorType::Grayscale,
        pixels,
    )
}

fn remove_marker(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

/// The latest picture and any write failure are reported independently.
#[derive(Default, Clone)]
pub struct Notifications(Arc<Mutex<Updates>>);

#[derive(Default)]
struct Updates {
    queued: usize,
    saved: Option<u64>,
    error: Option<String>,
}

impl Notifications {
    fn report(&self, result: Result<u64, String>) {
        let mut updates = self.0.lock().unwrap();
        updates.queued = updates.queued.saturating_sub(1);
        match result {
            Ok(id) => updates.saved = Some(id),
            Err(message) => updates.error = Some(message),
        }
    }

    /// Whether the frontend should poll again even when emulation is paused.
    pub fn pending(&self) -> bool {
        let updates = self.0.lock().unwrap();
        updates.queued != 0 || updates.saved.is_some() || updates.error.is_some()
    }

    pub fn take(&self) -> Option<Result<u64, String>> {
        let mut updates = self.0.lock().unwrap();
        updates
            .error
            .take()
            .map(Err)
            .or_else(|| updates.saved.take().map(Ok))
    }
}

struct Writer {
    send: Option<mpsc::SyncSender<Sheet>>,
    thread: Option<thread::JoinHandle<()>>,
    events: Notifications,
}

impl Writer {
    fn submit(&self, sheet: Sheet) {
        self.events.0.lock().unwrap().queued += 1;
        if let Err(e) = self.send.as_ref().unwrap().try_send(sheet) {
            self.events
                .report(Err(format!("Could not queue print. {e}")));
        }
    }
}

impl Drop for Writer {
    fn drop(&mut self) {
        // Drain already completed sheets on game change, disconnect and exit.
        self.send.take();
        if self.thread.take().unwrap().join().is_err() {
            self.events
                .report(Err("The printer stopped unexpectedly.".into()));
        }
    }
}

struct Roll {
    album: Album,
    previous: Option<(u64, Vec<u8>)>,
}

impl Roll {
    fn new(album: Album) -> Self {
        Self {
            album,
            previous: None,
        }
    }

    fn append(&mut self, sheet: Sheet) -> io::Result<u64> {
        let (front, back) = sheet.margins();
        let continuation = self.previous.take().filter(|(id, pixels)| {
            front == 0
                && pixels.len() + sheet.shades().len() <= MAX_HEIGHT * WIDTH
                && self.album.path(*id).is_file()
        });
        let (id, mut pixels) = match continuation {
            Some((id, pixels)) => (Some(id), pixels),
            None => (None, Vec::new()),
        };
        // Density adjusts heat by roughly ±25%. Preserve paper white, and
        // produce exactly 255, 170, 85, 0 at the normal setting of 0x40.
        let scale = 192 + u32::from(sheet.density());
        pixels.extend(sheet.shades().iter().map(|&v| {
            let ink = (u32::from(v) * 85 * scale + 128) / 256;
            255_u8.saturating_sub(ink.min(255) as u8)
        }));
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_micros() as u64;
        let id = match self.publish(id, stamp, &pixels) {
            Err(e) if id.is_some() && e.kind() == io::ErrorKind::NotFound => {
                // The player removed the partial image during encoding. Keep
                // the new section, without resurrecting the deleted picture.
                pixels.drain(..pixels.len() - sheet.shades().len());
                self.publish(None, stamp, &pixels)?
            }
            result => result?,
        };
        if back == 0 {
            self.previous = Some((id, pixels));
        }
        Ok(id)
    }

    fn publish(&self, join: Option<u64>, stamp: u64, pixels: &[u8]) -> io::Result<u64> {
        // Multiple windows can share a profile. Reserve the temporary name
        // exclusively before checking whether a previous owner finished.
        let mut id = join.unwrap_or(stamp);
        loop {
            let path = self.album.path(id);
            let part = path.with_extension("part");
            let file = match File::create_new(&part) {
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists && join.is_none() => {
                    id += 1;
                    continue;
                }
                result => result?,
            };
            if join.is_none() && path.try_exists()? {
                drop(file);
                fs::remove_file(&part)?;
                id += 1;
                continue;
            }
            let store = || -> io::Result<()> {
                encode(BufWriter::new(&file), pixels)?;
                file.sync_all()?;
                drop(file);
                let _guard = FILE_CHANGES.lock().unwrap();
                if join.is_some() {
                    // Reject a missing or externally replaced target.
                    if !path.symlink_metadata()?.is_file() {
                        return Err(io::Error::other("Invalid printer image"));
                    }
                }
                fs::rename(&part, &path)
            };
            if let Err(error) = store() {
                let _ = fs::remove_file(&part);
                return Err(error);
            }
            return Ok(id);
        }
    }
}

#[cfg(test)]
mod tests;
