#![allow(non_snake_case)]

use crate::common;

use vibe_emu_core::{cartridge::Cartridge, gameboy::GameBoy, hardware::Model};

const EXPECTED_SUCCESS: &[u8] = b"All tests OK!";

// Both bounds count emulated CPU cycles, including the hardware boot ROM.
const MAX_CYCLES: u64 = 80_000_000;
const SERIAL_IDLE_CYCLES: u64 = 20_000_000;

fn run_bullygb(model: Model) {
    // v1.2 has one initial DIV constant per family. Mooneye boot_div
    // distinguishes the original DMG/CGB boot ROMs; the SGB constant in
    // BullyGB/src/tests/divtest.asm is explicitly marked unconfirmed.
    let expected: &[u8] = match model {
        Model::Dmg(vibe_emu_core::hardware::DmgRevision::Rev0)
        | Model::Cgb(vibe_emu_core::hardware::CgbRevision::Rev0)
        | Model::Sgb
        | Model::Sgb2 => b"Invalid initial   DIV",
        _ => EXPECTED_SUCCESS,
    };
    let rom_bytes = std::fs::read(common::rom_path("bullygb/bullygb-v1.2.gb"))
        .expect("bullygb-v1.2.gb not found (download should happen automatically)");

    let boot_rom_path = common::model_boot_rom_path(model);
    let boot_rom_bytes = std::fs::read(&boot_rom_path).expect("boot ROM not found");

    let cart = Cartridge::from_bytes(rom_bytes);

    // Force DMG/CGB mode explicitly (even if the ROM header is CGB-compatible)
    // and start from a power-on state so we can execute the real boot ROM.
    let mut gb = GameBoy::new_power_on(model);
    gb.mmu.load_cart(cart);
    gb.mmu.load_boot_rom(boot_rom_bytes);

    let transcript = crate::common::SerialTranscript::attach(&mut gb, true);
    let mut serial_len = 0;
    let mut last_output_cycle = 0;
    while gb.cpu.cycles < MAX_CYCLES {
        gb.cpu.step(&mut gb.mmu);

        // PrintString writes each character to SB in its own instruction.
        // Both verdict paths enter a permanent loop after printing.
        let serial = transcript.read();
        if serial.len() != serial_len {
            if serial.ends_with(expected) {
                return;
            }
            serial_len = serial.len();
            last_output_cycle = gb.cpu.cycles;
        } else if serial_len > 0 && gb.cpu.cycles - last_output_cycle > SERIAL_IDLE_CYCLES {
            break;
        }
    }

    let out = transcript.read();
    panic!(
        "BullyGB did not report the expected verdict before timeout (mode={}); pc={:04X} cycles={}\nserial=\n{}",
        format_args!("{model:?}"),
        gb.cpu.pc,
        gb.cpu.cycles,
        String::from_utf8_lossy(&out)
    );
}

#[test]
fn bullygb_serial() {
    for (model, _) in common::models::ALL {
        run_bullygb(model);
    }
}
