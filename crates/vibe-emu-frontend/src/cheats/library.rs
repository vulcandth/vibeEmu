use super::parse_group;
use crate::storage::{lock_directory, read_optional, retry_replace};
use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    num::NonZeroU32,
    path::{Path, PathBuf},
};
use vibe_emu_core::{
    GameBoy, cartridge::MapperKind, cheats::CheatCode, save_state::rom_identity,
    state_store::write_atomic,
};

const LIMIT: u64 = 512 * 1024;
const VERSION: u8 = 1;
const MAX_ENTRIES: usize = 256;
pub const MAX_FRAMES: u32 = 999_999;
type Rule = (CheatCode, Option<NonZeroU32>);

/// A named group can be switched as one unit. Names are optional.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub name: String,
    pub codes: String,
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frames: Option<NonZeroU32>,
    #[serde(skip)]
    elapsed: u32,
}

impl Entry {
    pub fn new(name: &str, codes: &str, enabled: bool) -> Self {
        Self {
            name: name.into(),
            codes: codes.into(),
            enabled,
            frames: None,
            elapsed: 0,
        }
    }

    fn remaining(&self) -> Option<NonZeroU32> {
        self.frames
            .and_then(|limit| NonZeroU32::new(limit.get().saturating_sub(self.elapsed)))
    }

    fn normalize(&mut self) -> Result<Vec<CheatCode>, String> {
        if self.frames.is_some_and(|n| n.get() > MAX_FRAMES) {
            return Err(format!("Enter 1 to {MAX_FRAMES} frames."));
        }
        self.name = self.name.trim().to_string();
        if self.name.chars().count() > 80 || self.name.chars().any(char::is_control) {
            return Err("Use one line of up to 80 characters for the name.".into());
        }
        let codes = parse_group(&self.codes)?;
        self.codes = codes
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("\n");
        Ok(codes)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct List {
    version: u8,
    pub enabled: bool,
    pub entries: Vec<Entry>,
}

impl Default for List {
    fn default() -> Self {
        Self {
            version: VERSION,
            enabled: true,
            entries: Vec::new(),
        }
    }
}

impl List {
    fn validate(&mut self) -> Result<Vec<Rule>, String> {
        if self.version != VERSION {
            return Err("Unsupported cheat list version.".into());
        }
        if self.entries.len() > MAX_ENTRIES {
            return Err(format!("Use up to {MAX_ENTRIES} cheats per game."));
        }
        let mut active = Vec::new();
        for entry in &mut self.entries {
            let codes = entry.normalize()?;
            if self.enabled && entry.enabled {
                let remaining = entry.remaining();
                if entry.frames.is_none() || remaining.is_some() {
                    active.extend(codes.into_iter().map(|code| (code, remaining)));
                }
            }
        }
        Ok(active)
    }

    // Temporary cheats are armed only by the player. Closing or losing power
    // must never leave a pending one-shot in the next session. Expiry needs
    // no filesystem access, even if the directory becomes read-only.
    fn disarm_temporary(&mut self) {
        for entry in &mut self.entries {
            if entry.frames.is_some() {
                entry.enabled = false;
            }
        }
    }

    fn for_disk(&self) -> Result<Vec<u8>, String> {
        let mut saved = self.clone();
        saved.disarm_temporary();
        serde_json::to_vec_pretty(&saved).map_err(|e| e.to_string())
    }

    fn edit(&mut self, change: Change) -> Result<(), String> {
        let missing = "The selected cheat no longer exists.";
        match change {
            Change::Master { enabled } => self.enabled = enabled,
            Change::Toggle { index, enabled } => {
                let entry = self.entries.get_mut(index).ok_or(missing)?;
                if entry.enabled != enabled {
                    entry.enabled = enabled;
                    entry.elapsed = 0;
                }
            }
            Change::Save { index: None, entry } => self.entries.push(entry),
            Change::Save {
                index: Some(i),
                mut entry,
            } => {
                let old = self.entries.get_mut(i).ok_or(missing)?;
                entry.normalize()?;
                // Renaming a live entry must not restart its countdown.
                entry.elapsed = if old.enabled == entry.enabled
                    && old.codes == entry.codes
                    && old.frames == entry.frames
                {
                    old.elapsed
                } else {
                    0
                };
                *old = entry;
            }
            Change::Delete { index } => {
                if index >= self.entries.len() {
                    return Err(missing.into());
                }
                self.entries.remove(index);
            }
        }
        Ok(())
    }
}

/// The two UIs submit the same edits. Turning off the master switch retains
/// every individual selection.
#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "op", rename_all = "lowercase", deny_unknown_fields)]
pub enum Change {
    Master { enabled: bool },
    Toggle { index: usize, enabled: bool },
    Save { index: Option<usize>, entry: Entry },
    Delete { index: usize },
}

/// One session owns a stable path derived from the unmodified ROM. Never
/// recalculate it after an in-memory debugger edit or a state load.
#[derive(Default)]
pub struct Session {
    path: PathBuf,
    previous: Option<Vec<u8>>,
    list: List,
    problem: Option<String>,
    last_frame: Option<u32>,
}

impl Session {
    /// Opening a missing list creates no files. A corrupt list is left untouched
    /// and never prevents playing the cartridge.
    pub fn open(root: &Path, gb: &mut GameBoy) -> Self {
        let Ok(id) = rom_identity(gb) else {
            return Self::default();
        };
        let mut session = Self {
            path: root.join(format!("{id}.json")),
            ..Self::default()
        };
        if let Err(error) = session.reload(gb) {
            gb.set_cheats(&[]);
            session.problem = Some(error);
        }
        session
    }

    pub fn list(&self) -> &List {
        &self.list
    }
    pub fn problem(&self) -> Option<&str> {
        self.problem.as_deref()
    }

    /// Reload after an external change. Do not replace a working list on error.
    pub fn reload(&mut self, gb: &mut GameBoy) -> Result<(), String> {
        if self.path.as_os_str().is_empty() {
            return Err("Open a game first.".into());
        }
        let previous = self.read()?;
        let mut list = match &previous {
            None => List::default(),
            Some(bytes) => serde_json::from_slice::<List>(bytes)
                .map_err(|_| "Could not read the cheat list.")?,
        };
        list.disarm_temporary();
        let active = list.validate()?;
        self.install(gb, &active);
        self.previous = previous;
        self.list = list;
        self.problem = None;
        Ok(())
    }

    fn install(&mut self, gb: &mut GameBoy, active: &[Rule]) {
        gb.set_cheats_with_limits(active);
        self.last_frame = active.iter().any(|(_, limit)| limit.is_some()).then_some(0);
    }

    pub fn has_timers(&self) -> bool {
        self.last_frame.is_some()
    }

    /// Mirror expiry for the UI. The core enforces deadlines even if no
    /// window is open. Read this clock before editing so the next install
    /// receives only the unused frames, including after a master toggle.
    pub fn synchronize(&mut self, gb: &GameBoy) {
        let Some(last) = self.last_frame else { return };
        let now = gb.cheat_frames_elapsed();
        let delta = now.saturating_sub(last);
        if delta == 0 {
            return;
        }
        self.last_frame = None;
        for entry in &mut self.list.entries {
            if entry.enabled
                && let Some(limit) = entry.frames
            {
                entry.elapsed = entry.elapsed.saturating_add(delta);
                if entry.elapsed >= limit.get() {
                    entry.enabled = false;
                    entry.elapsed = 0;
                } else {
                    self.last_frame = Some(now);
                }
            }
        }
    }

    fn read(&self) -> Result<Option<Vec<u8>>, String> {
        read_optional(&self.path, LIMIT, "cheat list").map_err(|e| e.to_string())
    }

    /// Validate the entire candidate before publishing it. Failed writes
    /// leave the active list alone. Two windows must not silently race.
    pub fn change(&mut self, gb: &mut GameBoy, mut change: Change) -> Result<(), String> {
        // Do not accidentally rearm a code that expired between the last
        // displayed frame and a click on Save in an already-open editor.
        let editing_active = match change {
            Change::Save { index: Some(i), .. } => {
                self.list.entries.get(i).is_some_and(|old| old.enabled)
            }
            _ => false,
        };
        self.synchronize(gb);
        if editing_active
            && let Change::Save {
                index: Some(i),
                entry,
            } = &mut change
        {
            entry.enabled &= self.list.entries[*i].enabled;
        }
        if let Some(error) = &self.problem {
            return Err(error.clone());
        }
        let root = self.path.parent().ok_or("Open a game first.")?;
        let mut next = self.list.clone();
        next.edit(change)?;
        let active = next.validate()?;
        let bytes = next.for_disk()?;
        if bytes.len() as u64 > LIMIT {
            return Err("The cheat list is full.".into());
        }
        fs::create_dir_all(root).map_err(|e| e.to_string())?;
        retry_replace(|| {
            let _lock = lock_directory(&self.path)?;
            if self.read().map_err(io::Error::other)? != self.previous {
                // Keep Reload available if an index belongs to a different
                // cheat, even when the other edit happened between retries.
                let problem = "Another window changed the cheats. Reload the list before editing.";
                self.problem = Some(problem.to_owned());
                return Err(io::Error::other(problem));
            }
            write_atomic(&self.path, &bytes)
        })
        .map_err(|e| e.to_string())?;
        self.install(gb, &active);
        self.list = next;
        self.previous = Some(bytes);
        Ok(())
    }
}

/// Compact, read-only details for an entry that has not been saved yet.
#[derive(Debug, Serialize)]
pub struct Details {
    pub summary: String,
    pub warning: Option<String>,
}

/// Decode without installing any codes. Warn only when there is a concrete
/// reason for the player to check the ROM version, hardware or battery save.
pub fn describe(gb: &GameBoy, input: &str) -> Result<Details, String> {
    let codes = parse_group(input)?;
    let cart = gb.cartridge().ok_or("Open a game first.")?;
    let mut warning = None;
    let kind = cart.mapper_kind();
    let writes_save = cart.has_battery()
        && !cart.sram().is_empty()
        && codes
            .iter()
            .any(|c| (0xa000..=0xbfff).contains(&c.address()));
    for &code in &codes {
        let address = code.address();
        if (0xa000..=0xbfff).contains(&address) {
            let size = if kind == MapperKind::Mbc6 {
                0x1000
            } else {
                0x2000
            };
            if usize::from(code.bank().unwrap_or(0)) * size >= cart.sram().len() {
                warning = Some("This game has no cartridge RAM at that bank.".to_owned());
                break;
            }
        } else if code.bank().is_some_and(|bank| bank > 1)
            && (!gb.model().is_cgb() || !cart.supports_cgb())
        {
            warning = Some("This work RAM bank needs Game Boy Color mode.".to_owned());
            break;
        } else if code.is_game_genie() {
            let size = kind.rom_bank_size(address);
            let offset = usize::from(address) % size;
            let matches = cart.rom().chunks(size).enumerate().any(|(bank, data)| {
                let lower = address < 0x4000;
                let reachable = match kind {
                    MapperKind::M161 => (bank % 2 == 0) == lower,
                    MapperKind::Mmm01 => !lower || bank % 2 == 0,
                    MapperKind::Mbc1 if lower => bank % 16 == 0,
                    _ if lower => bank == 0,
                    MapperKind::Mbc5
                    | MapperKind::Tpp1
                    | MapperKind::Mbc2
                    | MapperKind::Mbc6
                    | MapperKind::Mbc7
                    | MapperKind::HuC1
                    | MapperKind::HuC3 => true,
                    _ => bank != 0,
                };
                reachable
                    && data
                        .get(offset)
                        .is_some_and(|byte| code.compare().is_none_or(|c| c == *byte))
            });
            if !matches {
                warning = Some("No matching byte in this ROM. Check the game version.".to_owned());
                break;
            }
        }
    }
    if writes_save {
        let risk = "Writes to cartridge RAM. Back up your save first.";
        warning = Some(warning.map_or_else(|| risk.to_owned(), |w| format!("{w} {risk}")));
    }
    let summary = if let [code] = codes.as_slice() {
        let bank = code
            .bank()
            .map_or_else(String::new, |b| format!("{b:02X}:"));
        let address = format!("${bank}{:04X}", code.address());
        let value = code.value();
        if let Some(before) = code.compare() {
            format!("Game Genie · Replace ${before:02X} with ${value:02X} at {address}")
        } else if code.is_game_genie() {
            format!("Game Genie · Set {address} to ${value:02X}")
        } else {
            format!("GameShark · Write ${value:02X} to {address}")
        }
    } else {
        let genie = codes.iter().filter(|c| c.is_game_genie()).count();
        let shark = codes.len() - genie;
        match (genie, shark) {
            (0, count) => format!("{count} GameShark codes"),
            (count, 0) => format!("{count} Game Genie codes"),
            _ => format!("{genie} Game Genie · {shark} GameShark"),
        }
    };
    Ok(Details { summary, warning })
}

#[cfg(test)]
mod tests;
