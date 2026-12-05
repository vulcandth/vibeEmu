use crate::common;
use std::path::Path;
use vibe_emu_core::{
    cartridge::Cartridge,
    gameboy::GameBoy,
    hardware::{CgbRevision, DmgRevision, Model},
};

// Devices with a passing verdict in the pinned bundle's Blargg hardware table.
pub(super) const DEVICES: [Model; 4] = [
    Model::Dmg(DmgRevision::RevC),
    Model::Cgb(CgbRevision::RevB),
    Model::Cgb(CgbRevision::RevC),
    Model::Cgb(CgbRevision::RevE),
];

fn check_serial(rom: &Path, max_cycles: u64) {
    let bytes = std::fs::read(rom).unwrap();
    for model in DEVICES {
        let mut gb = GameBoy::new(model);
        gb.load_cart(Cartridge::from_bytes(bytes.clone()));
        let transcript = crate::common::SerialTranscript::attach(&mut gb, false);
        let mut checked = 0;
        while gb.cpu.cycles < max_cycles {
            gb.cpu.step(&mut gb.mmu);
            if common::serial_contains_result(&transcript.read(), &mut checked) {
                break;
            }
        }
        let output = transcript.read();
        let output = String::from_utf8_lossy(&output);
        assert!(
            output.contains("Passed"),
            "{} {model:?}: {output}",
            rom.display()
        );
    }
}

mod cgb_sound_roms;
mod cpu_instrs;
mod dmg_sound_roms;
mod halt_bug;
mod instr_timing;
mod interrupt_time;
mod mem_timing;
mod oam_bug_rom_singles;
mod sound;
