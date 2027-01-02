//! Keep achievement hit counts at the same frame as the machine, including
//! the automatic undo checkpoint. A save file never initiates a sign-in.

use super::{Notice, Phase, Session};
use std::io;
use vibe_emu_core::{GameBoy, save_state::MAX_FRONTEND_BYTES, state_store::StateStore};
use vibe_emu_frontend::states::Request;

// A separate tag and game identifier keep unrelated application records
// away from rcheevos. The core already validates the exact cartridge.
const TAG: &[u8; 4] = b"VRA\x01";
const HEADER: usize = TAG.len() + 4;

impl Session {
    /// Execute a player save, load, import or export. A successful load
    /// returns `true` and restores the matching challenge attempts. A
    /// machine-only state starts new attempts. Earned awards are permanent.
    pub fn state_operation(
        &mut self,
        request: &Request,
        store: &StateStore,
        gb: &mut GameBoy,
    ) -> io::Result<bool> {
        // Reject before capture, file access or mutation of the undo slot.
        if !self.rules.allows_state(request) {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "Cannot load a state in Hardcore mode.",
            ));
        }
        if matches!(request, Request::List) {
            return Ok(false);
        }
        let current = self.checkpoint();
        let restored = request.execute_with_data(store.with_frontend_data(&current), gb)?;
        let Some(data) = restored else {
            return Ok(false);
        };
        self.clear_indicators();
        match self.phase() {
            Phase::Playing => self.restore_progress(&data),
            Phase::SigningIn | Phase::Loading => self.pending_progress = Some(data),
            Phase::SignedOut => self.pending_progress = data.starts_with(TAG).then_some(data),
            _ => {}
        }
        Ok(true)
    }

    fn checkpoint(&mut self) -> Vec<u8> {
        match self.phase() {
            Phase::Playing => {}
            Phase::SigningIn | Phase::Loading => {
                return self.pending_progress.clone().unwrap_or_default();
            }
            _ => return Vec::new(),
        }
        let Some(bytes) = self
            .client
            .as_ref()
            .and_then(|c| c.progress(MAX_FRONTEND_BYTES - HEADER))
        else {
            // Losing the player's machine state would be worse than losing
            // the partial attempt. Leave this a regular machine-only file.
            self.notice(Notice::plain("Achievement progress could not be saved."));
            return Vec::new();
        };
        let mut data = Vec::with_capacity(HEADER + bytes.len());
        data.extend_from_slice(TAG);
        data.extend_from_slice(&self.status.game_id.to_le_bytes());
        data.extend(bytes);
        data
    }

    pub(super) fn restore_progress(&mut self, data: &[u8]) {
        let Some(client) = self.client.as_ref() else {
            return;
        };
        if let Some(record) = runtime_record(data, self.status.game_id)
            && client.restore(Some(record))
        {
            return;
        }
        client.restore(None);
        if !data.is_empty() {
            self.notice(Notice::plain("State loaded without achievement progress."));
        }
    }
}

// Check lengths in Rust before passing an imported record to the sized
// rcheevos API. The runtime validates its own checksum and definitions.
// Format reference: rcheevos 12.5, src/rcheevos/runtime_progress.c.
fn runtime_record(data: &[u8], game: u32) -> Option<&[u8]> {
    let record = data.strip_prefix(TAG)?.strip_prefix(&game.to_le_bytes())?;
    let mut chunks = record.strip_prefix(b"RAP\n")?;
    loop {
        let (header, rest) = chunks.split_at_checked(8)?;
        let size = u32::from_le_bytes(header[4..].try_into().ok()?) as usize;
        let (_, remaining) = rest.split_at_checked(size)?;
        if &header[..4] == b"DONE" {
            return (size == 16 && remaining.is_empty()).then_some(record);
        }
        chunks = remaining;
    }
}
