//! The album belongs to the app. Only the active machine owns a printer.
//! Listing, opening and exporting existing prints require no emulator lock.
use super::*;
use serde_json::{Value, json};
use std::io;
use vibe_emu_frontend::prints::Album;

impl EmulatorHandle {
    pub(super) fn enable_printer(&mut self, album: Album) -> bool {
        if self.gb.cartridge().is_none()
            || self.peripheral_attached()
            || self.cable.status().in_use()
        {
            return false;
        }
        let Ok((port, events)) = album.connect() else {
            return false;
        };
        self.gb.replace_link(Box::new(port));
        self.printer = Some(events);
        true
    }

    pub(super) fn disable_printer(&mut self) {
        if self.printer.take().is_some() {
            // Dropping the old port flushes completed sheets to disk.
            self.gb.replace_link(Box::new(NullLinkPort::default()));
        }
    }
}

/// Match the operation IDs in PrintAlbum.kt. Keep IDs in the positive range
/// of a Kotlin Long even if the album contains unrelated files.
pub(super) fn update(album: &Album, operation: i32, id: i64) -> io::Result<Value> {
    let id = u64::try_from(id).map_err(|_| io::Error::other("Invalid print"))?;
    match operation {
        0 => {}
        1 | 2 => album.set_favorite(id, operation == 1)?,
        3 => album.remove(id)?,
        _ => return Err(io::Error::other("Unknown print action")),
    }
    let items: Vec<_> = album
        .entries()?
        .into_iter()
        .filter(|entry| i64::try_from(entry.id).is_ok())
        .map(|entry| {
            json!({
                "id": entry.id,
                "favorite": entry.favorite,
                "bytes": entry.bytes,
            })
        })
        .collect();
    Ok(json!({ "items": items }))
}
