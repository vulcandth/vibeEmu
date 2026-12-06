use crate::common;
use vibe_emu_core::debug::Region;

use std::fmt::Write as _;

use vibe_emu_core::{cartridge::Cartridge, gameboy::GameBoy, hardware::Model};

fn tile_id_ascii(tile_id: u8) -> char {
    match tile_id {
        0x00 => ' ',
        0x20..=0x7E => tile_id as char,
        _ => '.',
    }
}

fn bg_tilemap_ascii_dump(gb: &mut GameBoy) -> String {
    let lcdc = gb.inspect().peek(0xFF40);
    let scy = gb.inspect().peek(0xFF42);
    let scx = gb.inspect().peek(0xFF43);

    let bg_map_base = if lcdc & 0x08 != 0 {
        0x1C00usize
    } else {
        0x1800usize
    };
    let vram = &gb.inspect().region(Region::VideoRam(0)).unwrap();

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

    let _ = writeln!(
        out,
        "BG tilemap IDs (interpreted as ASCII) at origin (0,0):"
    );
    for y in 0..visible_rows {
        for x in 0..visible_cols {
            let map_row = y & 31;
            let map_col = x & 31;
            let tile_id = vram[bg_map_base + map_row * 32 + map_col];
            out.push(tile_id_ascii(tile_id));
        }
        out.push('\n');
    }

    let _ = writeln!(out, "BG tilemap IDs (hex) scrolled:");
    for y in 0..visible_rows {
        for x in 0..visible_cols {
            let map_row = (tile_row0 + y) & 31;
            let map_col = (tile_col0 + x) & 31;
            let tile_id = vram[bg_map_base + map_row * 32 + map_col];
            let _ = write!(out, "{:02X} ", tile_id);
        }
        out.push('\n');
    }

    out
}

pub(super) fn check(model: Model, name: &str, frames_to_run: u32, expected_digest: &str) {
    let rom_path = common::rom_path(if model.is_cgb() {
        "blargg/cgb_sound/rom_singles"
    } else {
        "blargg/dmg_sound/rom_singles"
    })
    .join(name);
    let mut gb = GameBoy::new(model);
    let rom = std::fs::read(rom_path).expect("rom not found");
    gb.load_cart(Cartridge::from_bytes(rom));

    common::completed_frames(&mut gb, frames_to_run);

    let actual = common::frame_digest(gb.inspect().lcd_pixels());
    if actual != expected_digest {
        let tilemap = bg_tilemap_ascii_dump(&mut gb);
        let apu_state = gb.inspect().audio();
        panic!(
            "{name} on {model:?}: expected frame {expected_digest}, got {actual}\nAPU: {apu_state:?}\n{tilemap}"
        );
    }
}
