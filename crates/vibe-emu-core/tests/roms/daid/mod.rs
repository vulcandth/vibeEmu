use crate::common;
use vibe_emu_core::debug::Region;

use vibe_emu_core::{
    cartridge::Cartridge,
    gameboy::GameBoy,
    hardware::{CgbRevision, Model},
};

fn assert_framebuffer_matches_png(gb: &GameBoy, png_relative_path: &str) {
    let (width, height, expected) = common::load_png_rgb(common::rom_path(png_relative_path));
    assert_eq!(width, 160);
    assert_eq!(height, 144);

    let frame = gb.inspect().lcd_pixels();

    for (idx, pixel) in expected.iter().enumerate() {
        let &[r, g, b] = pixel;
        let expected_color = (r as u32) << 16 | (g as u32) << 8 | b as u32;
        assert_eq!(frame[idx], expected_color, "pixel mismatch at index {idx}");
    }
}

#[test]
fn daid_speed_switch_timing_div() {
    for (model, _) in common::models::ALL {
        if !model.is_cgb() {
            continue;
        }
        daid_speed_switch_timing_div_on(model);
    }
}

fn daid_speed_switch_timing_div_on(model: Model) {
    // Validates correctness by comparing the framebuffer against the reference PNG
    // from GBEmulatorShootout.
    let mut gb = GameBoy::new(model);
    let rom =
        std::fs::read(common::rom_path("daid/speed_switch_timing_div.gbc")).expect("rom not found");
    gb.load_cart(Cartridge::from_bytes(rom));

    common::completed_frames(&mut gb, 120);
    assert_framebuffer_matches_png(&gb, "daid/speed_switch_timing_div.png");
}

#[test]
fn daid_speed_switch_timing_ly() {
    for (model, _) in common::models::ALL {
        if !model.is_cgb() {
            continue;
        }
        daid_speed_switch_timing_ly_on(model);
    }
}

fn daid_speed_switch_timing_ly_on(model: Model) {
    // The ROM samples `rLY` 128 times after a speed switch and stores results into
    // WRAM0 at $C000..$C07F. Validate that buffer against Daid's published `expect`
    // table from the upstream ASM.
    let mut gb = GameBoy::new(model);
    let rom =
        std::fs::read(common::rom_path("daid/speed_switch_timing_ly.gbc")).expect("rom not found");
    gb.load_cart(Cartridge::from_bytes(rom));

    const EXPECT: [u8; 128] = [
        0x85, 0x86, 0x86, 0x86, 0x86, 0x86, 0x86, 0x86, 0x86, 0x86, 0x86, 0x86, 0x86, 0x86, 0x86,
        0x86, 0x86, 0x86, 0x86, 0x86, 0x86, 0x86, 0x86, 0x86, 0x86, 0x86, 0x86, 0x86, 0x86, 0x86,
        0x86, 0x86, 0x86, 0x86, 0x86, 0x86, 0x86, 0x86, 0x86, 0x86, 0x86, 0x86, 0x86, 0x86, 0x86,
        0x86, 0x87, 0x87, 0x87, 0x87, 0x87, 0x87, 0x87, 0x87, 0x87, 0x87, 0x87, 0x87, 0x87, 0x87,
        0x87, 0x87, 0x87, 0x87, 0x87, 0x87, 0x87, 0x87, 0x87, 0x87, 0x87, 0x87, 0x87, 0x87, 0x87,
        0x87, 0x87, 0x87, 0x87, 0x87, 0x87, 0x87, 0x87, 0x87, 0x87, 0x87, 0x87, 0x87, 0x87, 0x87,
        0x87, 0x87, 0x88, 0x88, 0x88, 0x88, 0x88, 0x88, 0x88, 0x88, 0x88, 0x88, 0x88, 0x88, 0x88,
        0x88, 0x88, 0x88, 0x88, 0x88, 0x88, 0x88, 0x88, 0x88, 0x88, 0x88, 0x88, 0x88, 0x88, 0x88,
        0x88, 0x88, 0x88, 0x88, 0x88, 0x88, 0x88, 0x88,
    ];

    common::completed_frames(&mut gb, 120);

    let actual = &gb.inspect().region(Region::WorkRam(0)).unwrap()[0..EXPECT.len()];
    if let Some((idx, (&got, &exp))) = actual
        .iter()
        .zip(EXPECT.iter())
        .enumerate()
        .find(|(_, (got, exp))| got != exp)
    {
        let window_start = idx.saturating_sub(8);
        let window_end = (idx + 9).min(EXPECT.len());
        panic!(
            "speed_switch_timing_ly mismatch at sample {idx}: got 0x{got:02X}, expected 0x{exp:02X}. window[{window_start}..{window_end}]: got={:?} expected={:?}",
            &actual[window_start..window_end],
            &EXPECT[window_start..window_end]
        );
    }
}

#[test]
fn daid_speed_switch_timing_stat() {
    for (model, _) in common::models::ALL {
        if !model.is_cgb() {
            continue;
        }
        daid_speed_switch_timing_stat_on(model);
    }
}

fn daid_speed_switch_timing_stat_on(model: Model) {
    let mut gb = GameBoy::new(model);
    let rom = std::fs::read(common::rom_path("daid/speed_switch_timing_stat.gbc"))
        .expect("rom not found");
    gb.load_cart(Cartridge::from_bytes(rom));

    const EXPECT: [u8; 64] = [
        0x80, 0x82, 0x82, 0x82, 0x82, 0x82, 0x82, 0x82, 0x82, 0x83, 0x83, 0x83, 0x83, 0x83, 0x83,
        0x83, 0x83, 0x83, 0x83, 0x83, 0x83, 0x83, 0x83, 0x83, 0x83, 0x83, 0x80, 0x80, 0x80, 0x80,
        0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80,
        0x80, 0x80, 0x82, 0x82, 0x82, 0x82, 0x82, 0x82, 0x82, 0x82, 0x83, 0x83, 0x83, 0x83, 0x83,
        0x83, 0x83, 0x83, 0x83,
    ];

    common::completed_frames(&mut gb, 120);

    let actual = &gb.inspect().region(Region::WorkRam(0)).unwrap()[0..EXPECT.len()];
    if let Some((idx, (&got, &exp))) = actual
        .iter()
        .zip(EXPECT.iter())
        .enumerate()
        .find(|(_, (got, exp))| got != exp)
    {
        let window_start = idx.saturating_sub(8);
        let window_end = (idx + 9).min(EXPECT.len());
        panic!(
            "speed_switch_timing_stat mismatch at sample {idx}: got 0x{got:02X}, expected 0x{exp:02X}. window[{window_start}..{window_end}]: got={:?} expected={:?}",
            &actual[window_start..window_end],
            &EXPECT[window_start..window_end]
        );
    }
}

#[test]
fn daid_stop_instr_dmg() {
    for (model, _) in common::models::ALL {
        if model.is_cgb() {
            continue;
        }
        daid_stop_instr_dmg_on(model);
    }
}

fn daid_stop_instr_dmg_on(model: Model) {
    let mut gb = GameBoy::new(model);
    let rom = std::fs::read(common::rom_path("daid/stop_instr.gb")).expect("rom not found");
    gb.load_cart(Cartridge::from_bytes(rom));

    // The ROM prints a failure message and then executes STOP with the LCD on.
    // If STOP returns, it will print "STOP not stopping..." (failure).
    // In DMG mode, validate that we do enter STOP and remain stopped.
    let mut steps = 0u64;
    while !gb.inspect().cpu().stopped && steps < 5_000_000 {
        gb.step();
        steps += 1;
    }
    assert!(
        gb.inspect().cpu().stopped,
        "CPU never entered STOP in DMG mode"
    );

    gb.set_dmg_palette([0xffffff, 0xaaaaaa, 0x555555, 0]);
    common::completed_frames(&mut gb, 2);
    assert_framebuffer_matches_png(&gb, "daid/stop_instr.dmg.png");
    let stopped_pc = gb.inspect().cpu().pc;
    for _ in 0..10_000 {
        gb.step();
    }
    assert!(
        gb.inspect().cpu().stopped,
        "CPU unexpectedly left STOP in DMG mode"
    );
    assert_eq!(
        gb.inspect().cpu().pc,
        stopped_pc,
        "PC changed while stopped"
    );
}

#[test]
fn daid_stop_instr_cgb() {
    for (model, _) in common::models::ALL {
        if !model.is_cgb() {
            continue;
        }
        daid_stop_instr_cgb_on(model);
    }
}

fn daid_stop_instr_cgb_on(model: Model) {
    // STOP in VBlank leaves the CGB LCD running without access to
    // palette RAM, resulting in a black screen.
    let mut gb = GameBoy::new(model);
    let rom = std::fs::read(common::rom_path("daid/stop_instr.gb")).expect("rom not found");
    gb.load_cart(Cartridge::from_bytes(rom));

    common::completed_frames(&mut gb, 120);
    assert_framebuffer_matches_png(&gb, "daid/stop_instr.gbc.png");
}

#[test]
fn daid_stop_instr_cgb_mode3() {
    for (model, _) in common::models::ALL {
        if !model.is_cgb() {
            continue;
        }
        daid_stop_instr_cgb_mode3_on(model);
    }
}

fn daid_stop_instr_cgb_mode3_on(model: Model) {
    // STOP during mode 3 on CGB should keep the already-displayed frame stable
    // (the PPU continues running and can access VRAM during mode 3).
    let mut gb = GameBoy::new(model);
    let rom =
        std::fs::read(common::rom_path("daid/stop_instr_gbc_mode3.gb")).expect("rom not found");
    gb.load_cart(Cartridge::from_bytes(rom));

    common::completed_frames(&mut gb, 120);
    assert_framebuffer_matches_png(&gb, "daid/stop_instr_gbc_mode3.png");
}

#[test]
fn daid_ppu_scanline_bgp_gbc() {
    for (model, _) in common::models::ALL {
        if !model.is_cgb() {
            continue;
        }
        daid_ppu_scanline_bgp_gbc_on(model);
    }
}

fn daid_ppu_scanline_bgp_gbc_on(model: Model) {
    // Mid-scanline BGP changes should take effect immediately on GBC in DMG-compat mode.
    // The test ROM writes different BGP values during mode 3 to create colored bands.
    let rom = std::fs::read(common::rom_path("daid/ppu_scanline_bgp.gb")).expect("rom not found");

    let mut gb = GameBoy::new(model);
    gb.load_cart(Cartridge::from_bytes(rom));

    common::completed_frames(&mut gb, 60);
    if matches!(
        model.cgb_revision(),
        Some(CgbRevision::RevD | CgbRevision::RevE)
    ) {
        assert_framebuffer_matches_png(&gb, "daid/ppu_scanline_bgp.gbc.png");
    } else {
        // Early CGBs sample BGP one dot later. SameBoy v1.0.2 produces
        // this RGB frame on CGB 0/A/B/C with the matching boot ROMs.
        assert_eq!(
            common::frame_digest(gb.inspect().lcd_pixels()),
            "b0caf015f90754703652b4071dc7d2577511c58f0956aa9d66ba719a69c3bc95",
            "{model:?}"
        );
    }
}

#[test]
fn daid_ppu_scanline_bgp_dmg() {
    for (model, _) in common::models::ALL {
        if model.is_cgb() {
            continue;
        }
        daid_ppu_scanline_bgp_dmg_on(model);
    }
}

fn daid_ppu_scanline_bgp_dmg_on(model: Model) {
    // Mid-scanline BGP changes on DMG. The ROM writes different BGP values
    // during mode 3 to create colored bands.
    let rom = std::fs::read(common::rom_path("daid/ppu_scanline_bgp.gb")).expect("rom not found");

    let mut gb = GameBoy::new(model);
    gb.load_cart(Cartridge::from_bytes(rom));

    // Use grayscale palette to match the reference screenshots
    gb.set_dmg_palette([0xFFFFFF, 0xAAAAAA, 0x555555, 0x000000]);

    common::completed_frames(&mut gb, 60);
    // Upstream accepts three hardware captures (testroms/daid.py). The DMG-C
    // palette latch modeled here combines old/new BGP for the transition dot,
    // matching the OR variant also exercised by AGE's m3-bg-bgp.
    assert_framebuffer_matches_png(&gb, common::DAID_SCANLINE_BGP_DMG_PNG);
}
