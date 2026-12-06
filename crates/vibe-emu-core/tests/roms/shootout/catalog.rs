//! Tests built from the authors' assembly sources by scripts/prepare_shootout_roms.sh.
use crate::common;
use vibe_emu_core::debug::Region;
use vibe_emu_core::gameboy::FrameSource;

use libtest_mimic::Trial;
use std::{fs, path::Path};
use vibe_emu_core::{cartridge::Cartridge, gameboy::GameBoy, hardware::Model};

fn tpp1(gb: &mut GameBoy, _: &Path) {
    // Let the ROM initialize HRAM before looking for its completed-run counter.
    common::run_frames(gb, 160);
    assert_eq!(gb.inspect().peek(0xff92), 0);
    for _ in 0..700 {
        // A advances the initial report, selects "Run all tests", and pages text.
        common::press(gb, 0x10);
        common::run_frames(gb, 4);
        if gb.inspect().peek(0xff92) == 1 {
            // RunAllTests increments hComplianceTestRun before copying the
            // three-byte error count. Give it time to finish that copy.
            common::run_frames(gb, 1);
            assert_eq!(
                &gb.inspect().region(Region::HighRam).unwrap()[0x13..0x16],
                &[0; 3],
                "TPP1 compliance errors"
            );
            return;
        }
    }
    panic!(
        "TPP1 did not complete RunAllTests, PC={:04x}",
        gb.inspect().cpu().pc
    );
}

fn redfromoam(gb: &mut GameBoy, _: &Path) {
    gb.set_dmg_palette([0xffffff, 0xaaaaaa, 0x555555, 0]);
    common::run_frames(gb, 100);
    let pixels = gb.inspect().lcd_pixels();
    // The DMA-conflicted test objects must fetch the same flipped $FF tile
    // and inverted OBP1 as the control objects. Only row four has opaque dots.
    for top in [64, 80] {
        for y in 0..8 {
            for x in 80..144 {
                let expected = if y == 4 && x % 2 == 1 {
                    0x555555
                } else {
                    0xffffff
                };
                assert_eq!(pixels[(top + y) * 160 + x], expected, "({x}, {})", top + y);
            }
        }
    }
}

fn sgbears(gb: &mut GameBoy, dir: &Path, delay: u8, image: &str) {
    common::run_frames(gb, 250);
    for _ in 0..delay.abs_diff(60) {
        common::press(gb, if delay > 60 { 1 } else { 2 });
    }
    common::press(gb, 0x10);
    // Check after all three CHR_TRNs and the fade have finished. Sampling an
    // intermediate frame could accept a host that displays every upload live.
    common::run_frames(gb, 350);
    let (w, h, rgb) = common::load_png_rgb(dir.join(image));
    assert_eq!((w, h), (256, 224));
    for (i, (&p, &color)) in gb
        .frame(FrameSource::Display)
        .contiguous_pixels()
        .unwrap()
        .iter()
        .zip(rgb.iter())
        .enumerate()
    {
        let (x, y) = (i % 256, i / 256);
        if (48..208).contains(&x) && (40..184).contains(&y) {
            continue;
        }
        let [r, g, b] = color.map(|v| (v & 0xf8) | v >> 5);
        assert_eq!(
            p,
            u32::from_be_bytes([0, r, g, b]),
            "{image} at ({x},{y}), delay {delay}"
        );
    }
}

pub fn trials() -> Vec<libtest_mimic::Trial> {
    let dir = common::rom_path("shootout");
    type Check = fn(&mut GameBoy, &Path);
    type Applies = fn(Model) -> bool;
    let cases: &[(&str, &str, Applies, Check)] = &[
        ("tpp1_run_all", "tpp1.gb", |_| true, tpp1),
        ("redfromoam_dmg", "redfromoam.gb", Model::is_dmg, redfromoam),
        ("sgbears_mama", "sgbears.gb", Model::is_sgb, |g, d| {
            sgbears(g, d, 54, "mama_bear.png")
        }),
        ("sgbears_cubby", "sgbears.gb", Model::is_sgb, |g, d| {
            sgbears(g, d, 63, "baby_bear.png")
        }),
        ("sgbears_papa", "sgbears.gb", Model::is_sgb, |g, d| {
            sgbears(g, d, 74, "papa_bear.png")
        }),
    ];
    cases
        .iter()
        .map(|&(name, rom, applies, check)| {
            let path = dir.join(rom);
            let available = path.is_file();
            Trial::test(format!("shootout::{name}"), move || {
                let bytes = fs::read(&path).map_err(|e| {
                    format!(
                        "{}: {e}; run scripts/prepare_shootout_roms.sh",
                        path.display()
                    )
                })?;
                for (model, _) in common::models::ALL {
                    if applies(model) {
                        let mut gb = GameBoy::new(model);
                        gb.load_cart(Cartridge::from_bytes(bytes.clone()));
                        check(&mut gb, path.parent().unwrap());
                    }
                }
                Ok(())
            })
            .with_ignored_flag(!available)
        })
        .collect()
}
