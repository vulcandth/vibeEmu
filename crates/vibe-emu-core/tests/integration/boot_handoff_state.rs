use crate::common;

use vibe_emu_core::{
    cartridge::Cartridge,
    gameboy::{BootHandoffSnapshot, GameBoy},
    hardware::{CgbRevision, DmgRevision, Model},
};

fn build_minimal_bootable_rom(model: Model, cgb: bool, boot: &[u8]) -> Vec<u8> {
    let mut rom = vec![0u8; 0x8000];

    rom[0x0100] = 0x00;
    rom[0x0101] = 0xC3;
    rom[0x0102] = 0x00;
    rom[0x0103] = 0x01;

    // The header must match the comparison bytes in the selected boot ROM.
    let logo = match model {
        Model::Dmg(DmgRevision::Rev0) => 0xcb,
        model if model.is_cgb() => 0x42,
        _ => 0xa8,
    };
    rom[0x0104..0x0134].copy_from_slice(&boot[logo..logo + 48]);

    let title = if cgb {
        b"BOOTSTATE-CGB"
    } else {
        b"BOOTSTATE-DMG"
    };
    rom[0x0134..0x0134 + title.len()].copy_from_slice(title);

    rom[0x0143] = if cgb { 0x80 } else { 0x00 };
    rom[0x0144] = 0x30;
    rom[0x0145] = 0x31;
    rom[0x0146] = 0x00;
    rom[0x0147] = 0x00;
    rom[0x0148] = 0x00;
    rom[0x0149] = 0x00;
    rom[0x014A] = 0x01;
    rom[0x014B] = 0x33;
    rom[0x014C] = 0x00;

    let mut header_checksum = 0u8;
    for byte in &rom[0x0134..=0x014C] {
        header_checksum = header_checksum.wrapping_sub(*byte).wrapping_sub(1);
    }
    rom[0x014D] = header_checksum;

    rom
}

fn handoff_snapshots(model: Model, native_cgb: bool) -> (BootHandoffSnapshot, BootHandoffSnapshot) {
    let boot_rom =
        std::fs::read(common::model_boot_rom_path(model)).expect("failed to read boot ROM");
    let cart = build_minimal_bootable_rom(model, native_cgb, &boot_rom);
    let skipped = {
        let mut gb = GameBoy::new(model);
        gb.load_cart(Cartridge::from_bytes_with_ram(cart.clone(), 0));
        gb.capture_boot_handoff_snapshot()
    };
    let mut gb = GameBoy::new_power_on(model);
    gb.mmu.load_boot_rom(boot_rom);
    gb.load_cart(Cartridge::from_bytes_with_ram(cart, 0));

    let max_steps = 20_000_000usize;
    for _ in 0..max_steps {
        if !gb.mmu.boot_mapped {
            return (gb.capture_boot_handoff_snapshot(), skipped);
        }
        gb.cpu.step(&mut gb.mmu);
    }

    panic!(
        "boot ROM did not hand off within step limit (pc={:04X}, a={:02X}, f={:02X}, div={:04X})",
        gb.cpu.pc, gb.cpu.a, gb.cpu.f, gb.mmu.timer.div
    );
}

fn first_diff_indices<const N: usize>(left: &[u8; N], right: &[u8; N], limit: usize) -> Vec<usize> {
    left.iter()
        .zip(right.iter())
        .enumerate()
        .filter_map(|(index, (l, r))| if l == r { None } else { Some(index) })
        .take(limit)
        .collect()
}

fn first_diff_details<const N: usize>(
    left: &[u8; N],
    right: &[u8; N],
    limit: usize,
) -> Vec<(usize, u8, u8)> {
    left.iter()
        .zip(right.iter())
        .enumerate()
        .filter_map(
            |(index, (l, r))| {
                if l == r { None } else { Some((index, *l, *r)) }
            },
        )
        .take(limit)
        .collect()
}

fn count_diff_slices(left: &[u8], right: &[u8]) -> usize {
    left.iter()
        .zip(right.iter())
        .filter(|(l, r)| l != r)
        .count()
}

fn assert_snapshot_eq(
    expected: &vibe_emu_core::gameboy::BootHandoffSnapshot,
    actual: &vibe_emu_core::gameboy::BootHandoffSnapshot,
) {
    let mut mismatches = Vec::new();

    if expected.cpu != actual.cpu {
        mismatches.push(format!(
            "cpu: expected {:?}, got {:?}",
            expected.cpu, actual.cpu
        ));
    }
    if expected.boot_mapped != actual.boot_mapped {
        mismatches.push(format!(
            "boot_mapped: expected {}, got {}",
            expected.boot_mapped, actual.boot_mapped
        ));
    }
    if expected.if_reg != actual.if_reg {
        mismatches.push(format!(
            "if_reg: expected {:02X}, got {:02X}",
            expected.if_reg, actual.if_reg
        ));
    }
    if expected.ie_reg != actual.ie_reg {
        mismatches.push(format!(
            "ie_reg: expected {:02X}, got {:02X}",
            expected.ie_reg, actual.ie_reg
        ));
    }
    // Divider and CGB LCD phases are covered by the timing ROMs rather than
    // this shared snapshot comparison. The DMG case below additionally
    // compares the LCD mode, dot clock, LY, and STAT at the exact handoff.
    if expected.timer_tima != actual.timer_tima {
        mismatches.push(format!(
            "tima: expected {:02X}, got {:02X}",
            expected.timer_tima, actual.timer_tima
        ));
    }
    if expected.timer_tma != actual.timer_tma {
        mismatches.push(format!(
            "tma: expected {:02X}, got {:02X}",
            expected.timer_tma, actual.timer_tma
        ));
    }
    if expected.timer_tac != actual.timer_tac {
        mismatches.push(format!(
            "tac: expected {:02X}, got {:02X}",
            expected.timer_tac, actual.timer_tac
        ));
    }
    if expected.wram_bank != actual.wram_bank {
        mismatches.push(format!(
            "wram_bank: expected {}, got {}",
            expected.wram_bank, actual.wram_bank
        ));
    }
    if expected.ppu_vram_bank != actual.ppu_vram_bank {
        mismatches.push(format!(
            "ppu_vram_bank: expected {}, got {}",
            expected.ppu_vram_bank, actual.ppu_vram_bank
        ));
    }

    for (bank, (expected_bank, actual_bank)) in
        expected.wram.iter().zip(actual.wram.iter()).enumerate()
    {
        let diff_count = count_diff_slices(expected_bank, actual_bank);
        if diff_count != 0 {
            let first = first_diff_indices(expected_bank, actual_bank, 8);
            let details = first_diff_details(expected_bank, actual_bank, 8);
            mismatches.push(format!(
                "wram bank {bank}: {diff_count} byte diffs, first indices {first:?}, first details {details:?}"
            ));
        }
    }

    let hram_diffs = count_diff_slices(&expected.hram, &actual.hram);
    if hram_diffs != 0 {
        let first = first_diff_indices(&expected.hram, &actual.hram, 16);
        let details = first_diff_details(&expected.hram, &actual.hram, 16);
        mismatches.push(format!(
            "hram: {hram_diffs} byte diffs, first indices {first:?}, first details {details:?}"
        ));
    }

    for (bank, (expected_bank, actual_bank)) in expected
        .ppu_vram
        .iter()
        .zip(actual.ppu_vram.iter())
        .enumerate()
    {
        let diff_count = count_diff_slices(expected_bank, actual_bank);
        if diff_count != 0 {
            let first = first_diff_indices(expected_bank, actual_bank, 8);
            let details = first_diff_details(expected_bank, actual_bank, 8);
            mismatches.push(format!(
                "ppu vram bank {bank}: {diff_count} byte diffs, first indices {first:?}, first details {details:?}"
            ));
        }
    }

    let oam_diffs = count_diff_slices(&expected.ppu_oam, &actual.ppu_oam);
    if oam_diffs != 0 {
        let first = first_diff_indices(&expected.ppu_oam, &actual.ppu_oam, 8);
        let details = first_diff_details(&expected.ppu_oam, &actual.ppu_oam, 8);
        mismatches.push(format!(
            "ppu oam: {oam_diffs} byte diffs, first indices {first:?}, first details {details:?}"
        ));
    }

    if expected.io != actual.io {
        let details = first_diff_details(&expected.io, &actual.io, 16);
        mismatches.push(format!("io register differences: {details:?}"));
    }

    if expected.apu != actual.apu {
        mismatches.push(format!(
            "apu snapshot mismatch: expected {:?}, got {:?}",
            expected.apu, actual.apu
        ));
    }

    assert!(
        mismatches.is_empty(),
        "boot handoff mismatch ({} differences):\n{}",
        mismatches.len(),
        mismatches.join("\n")
    );
}

fn assert_timing_handoff(bootrom_handoff: &BootHandoffSnapshot, no_boot: &BootHandoffSnapshot) {
    assert_eq!(
        (no_boot.ppu_mode, no_boot.ppu_mode_clock),
        (bootrom_handoff.ppu_mode, bootrom_handoff.ppu_mode_clock)
    );
    assert_eq!(no_boot.timer_div, bootrom_handoff.timer_div);
    assert_eq!(no_boot.dot_div, bootrom_handoff.dot_div);
    for register in [0x41, 0x44] {
        assert_eq!(no_boot.io[register], bootrom_handoff.io[register]);
    }
}

#[test]
fn dmg_no_boot_matches_bootrom_handoff() {
    let (bootrom_handoff, no_boot) = handoff_snapshots(Model::from_cgb_flag(false), false);

    assert_snapshot_eq(&bootrom_handoff, &no_boot);
    assert_timing_handoff(&bootrom_handoff, &no_boot);
}

#[test]
fn cgb_no_boot_matches_bootrom_handoff() {
    let (bootrom_handoff, no_boot) = handoff_snapshots(Model::from_cgb_flag(true), true);

    assert_snapshot_eq(&bootrom_handoff, &no_boot);
    assert_timing_handoff(&bootrom_handoff, &no_boot);
}

#[test]
fn skipped_boot_starts_at_the_running_lcd_phase_on_early_and_compatibility_models() {
    for model in [
        Model::Dmg(DmgRevision::Rev0),
        Model::Cgb(CgbRevision::Rev0),
        Model::Agb,
    ] {
        let (boot, skipped) = handoff_snapshots(model, false);
        assert_timing_handoff(&boot, &skipped);
        assert_eq!(boot.apu.wave_ram, skipped.apu.wave_ram);
        // Compare the complete boot tile data and map to the verified image.
        // DMG0 in particular leaves the registered symbol and its cell blank.
        for bank in 0..2 {
            let differences = first_diff_details(&boot.ppu_vram[bank], &skipped.ppu_vram[bank], 12);
            assert!(
                differences.is_empty(),
                "{model:?} VRAM bank {bank} (offset, boot, skipped): {differences:02x?}"
            );
        }
    }
}
