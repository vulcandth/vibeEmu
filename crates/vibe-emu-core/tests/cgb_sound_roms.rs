mod common;

use std::fmt::Write as _;

use vibe_emu_core::{
    cartridge::Cartridge,
    gameboy::GameBoy,
    hardware::{CgbRevision, Model},
};

fn tile_id_ascii(tile_id: u8) -> char {
    match tile_id {
        0x00 => ' ',
        0x20..=0x7E => tile_id as char,
        _ => '.',
    }
}

fn bg_tilemap_ascii_dump(gb: &mut GameBoy) -> String {
    let lcdc = gb.mmu.read_byte(0xFF40);
    let scy = gb.mmu.read_byte(0xFF42);
    let scx = gb.mmu.read_byte(0xFF43);

    let bg_map_base = if lcdc & 0x08 != 0 {
        0x1C00usize
    } else {
        0x1800usize
    };
    let vram = &gb.mmu.ppu.vram[0];

    let tile_row0 = (scy / 8) as usize;
    let tile_col0 = (scx / 8) as usize;
    let visible_rows = 18usize;
    let visible_cols = 20usize;

    let mut out = String::new();
    let _ = writeln!(
        out,
        "BG tilemap IDs (interpreted as ASCII) lcdc={:02X} scx={:02X} scy={:02X} map_base=0x{:04X}",
        lcdc,
        scx,
        scy,
        0x8000u16 + bg_map_base as u16
    );

    for y in 0..visible_rows {
        for x in 0..visible_cols {
            let map_row = (tile_row0 + y) & 31;
            let map_col = (tile_col0 + x) & 31;
            let tile_id = vram[bg_map_base + map_row * 32 + map_col];
            out.push(tile_id_ascii(tile_id));
        }
        out.push('\n');
    }

    out
}

fn run_single(name: &str, frames_to_run: u32, expected_digest: &str) {
    let rom_path = common::rom_path("blargg/cgb_sound/rom_singles").join(name);
    let mut gb = GameBoy::new(Model::Cgb(CgbRevision::default()));
    let rom = std::fs::read(rom_path).expect("rom not found");
    gb.mmu.load_cart(Cartridge::from_bytes(rom));

    let mut frames = 0u32;
    while frames < frames_to_run {
        gb.cpu.step(&mut gb.mmu);
        if gb.mmu.ppu.frame_ready() {
            gb.mmu.ppu.clear_frame_flag();
            frames += 1;
        }
    }

    let actual = common::frame_digest(gb.mmu.ppu.framebuffer());
    if actual != expected_digest {
        let tilemap = bg_tilemap_ascii_dump(&mut gb);
        let apu_state = gb.mmu.apu.debug_state();
        panic!(
            "{name}: expected frame {expected_digest}, got {actual}\nAPU: {apu_state:?}\n{tilemap}"
        );
    }
}

#[test]
fn cgb_sound_01_registers() {
    run_single(
        "01-registers.gb",
        120,
        "cae3d8048bd15a990b779b7b36c6c5f4c9947f04c53b5c3d10051977dbdd2c5a",
    );
}

#[test]
fn cgb_sound_02_len_ctr() {
    run_single(
        "02-len ctr.gb",
        800,
        "a7a280e0599ef016fca2dd2b02b8f7a9a54e3fe13567d0bf6af82a4c8e0e0923",
    );
}

#[test]
fn cgb_sound_03_trigger() {
    run_single(
        "03-trigger.gb",
        1200,
        "3749b0ae47f0c90096bb61f16a9b07469f856d4bfdc4d6bd219424c5f9ae91d0",
    );
}

#[test]
fn cgb_sound_04_sweep() {
    run_single(
        "04-sweep.gb",
        120,
        "fe78f2ab9eef5cf6f80000543f8446989023be4c705774b4512cc7dc5b87ac68",
    );
}

#[test]
fn cgb_sound_05_sweep_details() {
    run_single(
        "05-sweep details.gb",
        120,
        "63577c47452fff2b139561ea41faa2ad9d1c1ee9f25bb5fed9eb4fae8ef64a13",
    );
}

#[test]
fn cgb_sound_06_overflow_on_trigger() {
    run_single(
        "06-overflow on trigger.gb",
        120,
        "3331b6be2650b380ed78f788c5b122f30d1029c3f86ad0d8de8a8e5c9bfd112d",
    );
}

#[test]
fn cgb_sound_07_len_sweep_period_sync() {
    run_single(
        "07-len sweep period sync.gb",
        120,
        "bc063e26f72f3cf81dda3072358ea696497d1ece213970da8102a5423a1238cc",
    );
}

#[test]
fn cgb_sound_08_len_ctr_during_power() {
    run_single(
        "08-len ctr during power.gb",
        800,
        "d298e2c6022c73ceaed9ec602ab91dd900f55b3b13bd6477588c14b56f99195e",
    );
}

#[test]
fn cgb_sound_09_wave_read_while_on() {
    run_single(
        "09-wave read while on.gb",
        120,
        "94650eb5e29749630d4879c70f82b587bd73be8b7f4b8c7accd191abb3b8a891",
    );
}

#[test]
fn cgb_sound_10_wave_trigger_while_on() {
    run_single(
        "10-wave trigger while on.gb",
        300,
        "9261285ff8afb52971e8da0005a2222104fa99d7ab91bf869cd6e1b4c86e07c6",
    );
}

#[test]
fn cgb_sound_11_regs_after_power() {
    run_single(
        "11-regs after power.gb",
        120,
        "4d5e82231c5ae455eb9f2cb3da7fd2985fb100e1f499de3f5f316ce1dd56ce7c",
    );
}

#[test]
fn cgb_sound_12_wave() {
    run_single(
        "12-wave.gb",
        300,
        "5e94262e6874d46ea5ba61ad912a167e10eeeb5ddf2b9eb5a87b960655ed1b16",
    );
}
