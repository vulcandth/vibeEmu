//! Save-state operations and slot checks shared by the players.
//!
//! Keep emulated data in the state and input and display preferences in the
//! player. The caller owns controller polling, audio devices and UI messages.

use std::{io, path::PathBuf};
use vibe_emu_core::{
    gameboy::{Buttons, GameBoy, Player},
    save_state::{self, Metadata},
    state_store::{self, Slot, StateStore},
};

use crate::machine::model_label;

pub enum Request {
    List,
    Save(Slot),
    Load(Slot),
    Import(PathBuf),
    Export(PathBuf),
}

impl Request {
    /// Run one operation. `true` means a new machine state has been installed.
    /// An error leaves input and display settings untouched.
    pub fn execute(&self, store: &StateStore, gb: &mut GameBoy) -> io::Result<bool> {
        let palette = gb.inspect().dmg_palette();
        match self {
            Self::List => return Ok(false),
            Self::Save(slot) => return store.save(gb, *slot).map(|()| false),
            Self::Export(path) => return store.export(gb, path).map(|()| false),
            Self::Load(slot) => store.load(gb, *slot)?,
            Self::Import(path) => store.import(gb, path)?,
        }
        gb.set_dmg_palette(palette);
        // Replace the saved buttons without synthesizing an interrupt. The
        // player will supply current host input when it resumes polling.
        for index in 0..4 {
            gb.restore_buttons(Player::from_index(index).unwrap(), Buttons::default());
        }
        Ok(true)
    }
}

/// An unreadable or incompatible slot is occupied. Only an absent file is empty.
#[derive(Debug)]
pub struct SlotInfo {
    pub slot: Slot,
    pub description: String,
    pub created_unix: u64,
    pub present: bool,
    pub available: bool,
}

impl SlotInfo {
    /// Read the file once and verify it against the running hardware. Only a
    /// validated snapshot can supply the player's description and preview.
    pub fn inspect(
        store: &StateStore,
        slot: Slot,
        gb: &GameBoy,
        describe: impl FnOnce(&Metadata, &GameBoy) -> String,
    ) -> Self {
        let mut row = Self {
            slot,
            description: String::new(),
            created_unix: 0,
            present: true,
            available: false,
        };
        let result = (|| -> io::Result<String> {
            let bytes = match state_store::read(&store.path(slot)?) {
                Ok(bytes) => bytes,
                Err(e) if e.kind() == io::ErrorKind::NotFound => {
                    row.present = false;
                    return Ok("Empty".into());
                }
                Err(e) => return Err(e),
            };
            let meta = save_state::metadata(&bytes)?;
            row.created_unix = meta.created_unix;
            if meta.model != gb.model() {
                return Ok(format!(
                    "Requires {} · Current hardware is {}",
                    model_label(meta.model),
                    model_label(gb.model())
                ));
            }
            let snapshot = gb.prepare_state(&bytes)?;
            row.available = true;
            Ok(describe(&meta, &snapshot))
        })();
        row.description = result.unwrap_or_else(|e| format!("Unavailable: {e}"));
        row
    }
}
