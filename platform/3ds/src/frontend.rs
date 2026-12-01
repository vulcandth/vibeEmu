//! Portable library discovery and checked state storage for the console frontend.
use crate::protocol::sha256;
use std::{
    fs, io,
    path::{Path, PathBuf},
};

pub const ROM_ROOT: &str = "sdmc:/roms/gb";
pub const SAVE_ROOT: &str = "sdmc:/3ds/vibe-emu/saves";

/// Bounded, non-advancing debugger observation for the authenticated harness.
/// This does not pause the game, alter memory, or write a player save slot.
pub fn memory_probe(
    gb: &mut vibe_emu_core::gameboy::GameBoy,
    address: u64,
    length: u64,
) -> Result<serde_json::Value, String> {
    if !(1..=256).contains(&length) || address > 65536 - length {
        return Err("Memory probe must fit the address space and contain 1..256 bytes".into());
    }
    let data: Vec<_> = (address..address + length)
        .map(|a| gb.mmu.peek_byte(a as u16))
        .collect();
    Ok(
        serde_json::json!({"address":address,"data":data,"cycles":gb.cpu.cycles,
        "pc":gb.cpu.pc,"sp":gb.cpu.sp,"halted":gb.cpu.halted,"ime":gb.cpu.ime,
        "rom_bank":gb.mmu.cart.as_ref().map(|c|c.current_rom_bank()),"wram_bank":gb.mmu.wram_bank}),
    )
}

#[derive(Clone, Debug)]
pub struct RomEntry {
    pub path: PathBuf,
    pub name: String,
}

/// List GB/GBC files without recursively traversing an SD card or following links.
pub fn library(root: &Path) -> io::Result<Vec<RomEntry>> {
    fs::create_dir_all(root)?;
    let mut entries = Vec::new();
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        if !entry.file_type()?.is_file() {
            continue;
        }
        let path = entry.path();
        if path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("gb") || e.eq_ignore_ascii_case("gbc"))
        {
            entries.push(RomEntry {
                name: entry.file_name().to_string_lossy().into_owned(),
                path,
            });
        }
    }
    entries.sort_by_key(|e| e.name.to_lowercase());
    Ok(entries)
}

/// Refuse truncated/oversized images before the core parses their header.
pub fn read_rom(path: &Path) -> io::Result<Vec<u8>> {
    let size = fs::metadata(path)?.len();
    if !(0x8000..=16 * 1024 * 1024).contains(&size) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "ROM must be 32 KiB to 16 MiB",
        ));
    }
    fs::read(path)
}

/// Two independently checked slots avoid relying on FAT rename-overwrite semantics.
/// A failed write can only damage the older slot; the newest valid generation survives.
pub struct StateStore {
    root: PathBuf,
    name: String,
}
impl StateStore {
    pub fn new(root: &Path, rom: &[u8]) -> Self {
        Self {
            root: root.join(sha256(rom)),
            name: "quick".into(),
        }
    }
    /// Slot zero preserves the original quick-save files; remaining slots are isolated.
    pub fn numbered(root: &Path, rom: &[u8], slot: u8) -> io::Result<Self> {
        if slot >= 10 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Save slot must be 1 through 10",
            ));
        }
        let mut store = Self::new(root, rom);
        if slot > 0 {
            store.name = format!("slot-{slot}");
        }
        Ok(store)
    }
    pub fn select(&mut self, slot: u8) -> io::Result<()> {
        if slot >= 10 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Save slot must be 1 through 10",
            ));
        }
        self.name = if slot == 0 {
            "quick".into()
        } else {
            format!("slot-{slot}")
        };
        Ok(())
    }
    pub(crate) fn preferences(root: &Path) -> Self {
        Self {
            root: root.into(),
            name: "preferences".into(),
        }
    }
    pub(crate) fn exists(&self) -> bool {
        self.slot(0).exists() || self.slot(1).exists()
    }
    fn slot(&self, slot: usize) -> PathBuf {
        self.root.join(format!("{}-{slot}.state", self.name))
    }
    fn read_slot(&self, slot: usize) -> io::Result<Option<(u64, Vec<u8>)>> {
        match fs::metadata(self.slot(slot)) {
            Ok(meta) if meta.len() > (vibe_emu_core::save_state::MAX_STATE_BYTES + 80) as u64 => {
                return Ok(None);
            }
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        }
        let bytes = match fs::read(self.slot(slot)) {
            Ok(b) => b,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        if bytes.len() < 80 || &bytes[..8] != b"VIBE3DS1" {
            return Ok(None);
        }
        let generation = u64::from_le_bytes(bytes[8..16].try_into().unwrap());
        let data = &bytes[80..];
        if sha256(data).as_bytes() != &bytes[16..80] {
            return Ok(None);
        }
        Ok(Some((generation, data.to_vec())))
    }
    pub fn load(&self) -> io::Result<Vec<u8>> {
        let a = self.read_slot(0)?;
        let b = self.read_slot(1)?;
        [a, b]
            .into_iter()
            .flatten()
            .max_by_key(|(g, _)| *g)
            .map(|(_, b)| b)
            .ok_or_else(|| {
                io::Error::new(io::ErrorKind::NotFound, "No valid quick save for this ROM")
            })
    }
    pub fn save(&self, bytes: &[u8]) -> io::Result<()> {
        fs::create_dir_all(&self.root)?;
        let a = self.read_slot(0)?;
        let b = self.read_slot(1)?;
        let ga = a.as_ref().map_or(0, |(g, _)| *g);
        let gb = b.as_ref().map_or(0, |(g, _)| *g);
        let generation = ga
            .max(gb)
            .checked_add(1)
            .ok_or_else(|| io::Error::other("save generation exhausted"))?;
        let slot = usize::from(ga > gb);
        let mut data = b"VIBE3DS1".to_vec();
        data.extend_from_slice(&generation.to_le_bytes());
        data.extend_from_slice(sha256(bytes).as_bytes());
        data.extend_from_slice(bytes);
        fs::write(self.slot(slot), &data)?;
        fs::File::open(self.slot(slot))?.sync_all()?;
        if self.read_slot(slot)? != Some((generation, bytes.to_vec())) {
            return Err(io::Error::other("Quick-save readback verification failed"));
        }
        Ok(())
    }
}

/// Keep the last on-disk battery files before asking the core to update them.
/// Read/write is intentional: Horizon does not implement std::fs::copy.
pub fn backup_battery(path: &Path) -> io::Result<()> {
    for extension in ["sav", "rtc"] {
        let source = path.with_extension(extension);
        match fs::read(&source) {
            Ok(bytes) => {
                let backup = path.with_extension(format!("{extension}.previous"));
                fs::write(&backup, &bytes)?;
                fs::File::open(&backup)?.sync_all()?;
                if fs::read(backup)? != bytes {
                    return Err(io::Error::other("Battery backup verification failed"));
                }
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

/// Active-low GB order: Right Left Up Down A B Select Start.
pub fn buttons(pressed: [bool; 8]) -> u8 {
    pressed.into_iter().enumerate().fold(
        0xff,
        |state, (bit, down)| if down { state & !(1 << bit) } else { state },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    fn temporary(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("vibe-frontend-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        p
    }
    #[test]
    fn interrupted_quick_save_recovers_previous_generation_and_is_rom_scoped() {
        let root = temporary("state");
        let s = StateStore::new(&root, b"rom-one");
        s.save(b"old").unwrap();
        s.save(b"current").unwrap();
        assert_eq!(s.load().unwrap(), b"current");
        fs::write(s.slot(0), b"interrupted third write").unwrap();
        assert_eq!(s.load().unwrap(), b"current");
        s.save(b"next").unwrap();
        assert_eq!(s.load().unwrap(), b"next");
        assert!(StateStore::new(&root, b"rom-two").load().is_err());
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn numbered_slots_are_isolated_and_slot_zero_keeps_legacy_quick_save() {
        let root = temporary("numbered");
        let original = StateStore::new(&root, b"game");
        original.save(b"original").unwrap();
        for slot in 1..10 {
            StateStore::numbered(&root, b"game", slot)
                .unwrap()
                .save(&[slot])
                .unwrap();
        }
        assert_eq!(
            StateStore::numbered(&root, b"game", 0)
                .unwrap()
                .load()
                .unwrap(),
            b"original"
        );
        for slot in 1..10 {
            assert_eq!(
                StateStore::numbered(&root, b"game", slot)
                    .unwrap()
                    .load()
                    .unwrap(),
                [slot]
            );
        }
        assert!(StateStore::numbered(&root, b"game", 10).is_err());
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn discovers_only_roms_and_rejects_short_images() {
        let root = temporary("library");
        fs::write(root.join("b.GBC"), vec![0; 32768]).unwrap();
        fs::write(root.join("a.gb"), b"bad").unwrap();
        fs::write(root.join("save.sav"), b"save").unwrap();
        fs::create_dir(root.join("folder.gb")).unwrap();
        let entries = library(&root).unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].name, "a.gb");
        assert!(read_rom(&entries[0].path).is_err());
        assert_eq!(read_rom(&entries[1].path).unwrap().len(), 32768);
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn battery_files_round_trip_with_recovery_copy() {
        let root = temporary("battery");
        let path = root.join("probe.gb");
        let mut rom = vec![0; 32768];
        rom[0x147] = 3;
        rom[0x149] = 2;
        fs::write(&path, rom).unwrap();
        let mut cart = vibe_emu_core::cartridge::Cartridge::from_file(&path).unwrap();
        cart.ram[0] = 7;
        cart.save_ram().unwrap();
        backup_battery(&path).unwrap();
        cart.ram[0] = 9;
        cart.save_ram().unwrap();
        let reloaded = vibe_emu_core::cartridge::Cartridge::from_file(&path).unwrap();
        assert_eq!(reloaded.ram[0], 9);
        assert_eq!(fs::read(path.with_extension("sav.previous")).unwrap()[0], 7);
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn start_and_select_are_game_buttons() {
        assert_eq!(buttons([false; 8]), 0xff);
        assert_eq!(
            buttons([false, false, false, false, true, false, true, true]),
            0x2f
        );
        assert_eq!(buttons([true; 8]), 0);
    }
}

#[cfg(test)]
mod memory_probe_tests {
    use super::*;
    #[test]
    fn probe_is_bounded_and_does_not_advance_or_modify_the_machine() {
        let mut gb =
            vibe_emu_core::gameboy::GameBoy::new(vibe_emu_core::hardware::Model::default());
        gb.mmu.wram[0][0] = 0xa5;
        let before = gb.capture_boot_handoff_snapshot();
        let cycles = gb.cpu.cycles;
        assert_eq!(
            memory_probe(&mut gb, 0xc000, 1).unwrap()["data"],
            serde_json::json!([165])
        );
        for (address, length) in [(0, 0), (0, 257), (65535, 2), (u64::MAX, 1)] {
            assert!(memory_probe(&mut gb, address, length).is_err());
        }
        assert!(memory_probe(&mut gb, 65535, 1).is_ok());
        assert_eq!(gb.cpu.cycles, cycles);
        assert_eq!(gb.capture_boot_handoff_snapshot(), before);
    }
}
