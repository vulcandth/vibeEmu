use crate::common;
use vibe_emu_core::debug::Region;
use vibe_emu_core::gameboy::FrameSource;

use std::{fs, io::Read, path::PathBuf, sync::Mutex};
use vibe_emu_core::{
    cartridge::Cartridge,
    gameboy::GameBoy,
    hardware::{CgbRevision, DmgRevision, Model},
};

const DMG: Model = Model::Dmg(DmgRevision::RevC);
const CGB: Model = Model::Cgb(CgbRevision::RevE);
const SHOOTOUT: &str = "https://raw.githubusercontent.com/gbdev/GBEmulatorShootout/e7e6d80768bfea8139bfe1fb51e53acb508ab27a";
const SKETCH: &str = "https://github.com/Ashiepaws/sketchtests/releases/download/v0.2-alpha/sketchtests-v0.2-alpha.zip";
const WHICHBOOT: &str =
    "https://github.com/nitro2k01/whichboot.gb/releases/download/v1.1/whichboot-v1_1.zip";

fn fixture(url: &str) -> PathBuf {
    // The sketch tests share one archive even under a parallel test runner.
    static LOCK: Mutex<()> = Mutex::new(());
    let name = url.rsplit_once('/').unwrap().1;
    let path = common::rom_path("shootout").join(name);
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if !path.is_file() {
        common::download_file(url, &path);
    }
    path
}

fn archive_rom(url: &str, member: &str) -> Vec<u8> {
    let mut archive = zip::ZipArchive::new(fs::File::open(fixture(url)).unwrap()).unwrap();
    let mut rom = Vec::new();
    archive
        .by_name(member)
        .unwrap()
        .read_to_end(&mut rom)
        .unwrap();
    rom
}

fn boot(rom: Vec<u8>, model: Model) -> GameBoy {
    let mut gb = GameBoy::new(model);
    gb.load_cart(Cartridge::from_bytes(rom));
    gb.set_dmg_palette([0xffffff, 0xaaaaaa, 0x555555, 0]);
    gb
}

fn load(url: &str, model: Model) -> GameBoy {
    boot(fs::read(fixture(url)).unwrap(), model)
}

fn until(gb: &mut GameBoy, frames: usize, description: &str, reached: impl Fn(&GameBoy) -> bool) {
    for _ in 0..frames {
        common::run_frames(gb, 1);
        if reached(gb) {
            return;
        }
    }
    let map = &gb.inspect().region(Region::VideoRam(0)).unwrap()[0x1800..0x1a40];
    let rows: Vec<_> = map
        .as_chunks::<32>()
        .0
        .iter()
        .map(|r| String::from_utf8_lossy(&r[..20]))
        .collect();
    panic!(
        "Timed out waiting for {description} at PC={:04x}: {rows:?}",
        gb.inspect().cpu().pc
    );
}

fn tiles(gb: &GameBoy, row: usize, col: usize, text: &[u8]) -> bool {
    let start = 0x1800 + row * 32 + col;
    gb.inspect().region(Region::VideoRam(0)).unwrap()[start..].starts_with(text)
}

#[test]
fn which_model_identification() {
    // Shootout distributes v0.3, which reports CGB-A and CGB-B together.
    for (model, _) in common::models::ALL {
        let label = match model {
            Model::Dmg(DmgRevision::Rev0) => "DMG-CPU",
            Model::Dmg(_) => "DMG-CPU A/B/C",
            Model::Mgb => "CPU MGB",
            Model::Sgb => "SGB-CPU 01",
            Model::Sgb2 => "CPU SGB2",
            Model::Cgb(CgbRevision::Rev0) => "CPU CGB",
            Model::Cgb(CgbRevision::RevA | CgbRevision::RevB) => "CPU CGB A/B",
            Model::Cgb(CgbRevision::RevC) => "CPU CGB C",
            Model::Cgb(CgbRevision::RevD) => "CPU CGB D",
            Model::Cgb(CgbRevision::RevE) => "CPU CGB E",
            Model::Agb0 | Model::Agb => "CPU AGB 0/A/A E",
        };
        let mut gb = GameBoy::from_boot_rom(
            model,
            Some(fs::read(common::model_boot_rom_path(model)).unwrap()),
        )
        .unwrap();
        gb.load_cart(Cartridge::from_bytes(
            fs::read(fixture(&format!("{SHOOTOUT}/testroms/acid/which.gb"))).unwrap(),
        ));
        until(&mut gb, 410, label, |g| {
            let row = &g.inspect().region(Region::VideoRam(0)).unwrap()[0x18a0..0x18b4];
            row.starts_with(label.as_bytes())
                && row[label.len()..]
                    .iter()
                    .all(|&tile| matches!(tile, 0 | b' '))
        });
    }
}

#[test]
fn rom_and_ram() {
    for (model, _) in common::models::ALL {
        let mut gb = load(&format!("{SHOOTOUT}/testroms/daid/rom_and_ram.gb"), model);
        until(&mut gb, 120, "always-enabled mirrored 2 KiB SRAM", |g| {
            tiles(g, 1, 0, b"No SRAM enable req.") && tiles(g, 2, 0, b"SRAM = 2K, wrapping")
        });
    }
}

fn shootout_screen(name: &str, model: Model) {
    let mut gb = load(&format!("{SHOOTOUT}/testroms/cpp/{name}.gb"), model);
    let (w, h, pixels) =
        common::load_png_rgb(fixture(&format!("{SHOOTOUT}/testroms/cpp/{name}.png")));
    assert_eq!((w, h), (160, 144));
    let expected: Vec<_> = pixels
        .iter()
        .map(|&[r, g, b]| u32::from_be_bytes([0, r, g, b]))
        .collect();
    until(&mut gb, 300, name, |g| {
        g.inspect().lcd_pixels().as_slice() == expected
    });
}

#[test]
fn ramg_mbc3() {
    for (model, _) in common::models::ALL {
        shootout_screen("ramg-mbc3-test", model);
    }
}

#[test]
fn sgb_ext() {
    for model in [Model::Sgb, Model::Sgb2] {
        shootout_screen("sgb-ext-test", model);
    }
}

#[test]
fn whichboot_hardware_handoff() {
    // nitro2k01/whichboot.gb README: CPU snapshots and fractional DIV timing
    // recorded on hardware. The SGB clock measurement spans eight M-cycles.
    for (model, _) in common::models::ALL {
        let (regs, pairs, timing) = match model {
            Model::Dmg(DmgRevision::Rev0) => ("0100 BC:FF13", "00C1 HL:8403", "91 DIV:18.0D"),
            Model::Dmg(_) => ("01B0 BC:0013", "00D8 HL:014D", "00 DIV:AB.34"),
            Model::Mgb => ("FFB0 BC:0013", "00D8 HL:014D", "00 DIV:AB.34"),
            Model::Sgb => ("0100 BC:0014", "0000 HL:C060", "00 DIV:D8."),
            Model::Sgb2 => ("FF00 BC:0014", "0000 HL:C060", "00 DIV:D8."),
            Model::Cgb(CgbRevision::Rev0) => ("1180 BC:0000", "FF56 HL:000D", "90 DIV:20.2B"),
            Model::Cgb(_) => ("1180 BC:0000", "FF56 HL:000D", "90 DIV:1E.28"),
            // The ROM's exact-match table and hardware screenshot have F=$00.
            Model::Agb0 | Model::Agb => ("1100 BC:0100", "FF56 HL:000D", "90 DIV:1E.29"),
        };
        let regs = format!("CPU AF:{regs}");
        let pairs = format!("    DE:{pairs}");
        let timing = format!(" LY:{timing}");
        let mut gb = GameBoy::from_boot_rom(
            model,
            Some(fs::read(common::model_boot_rom_path(model)).unwrap()),
        )
        .unwrap();
        gb.load_cart(Cartridge::from_bytes(archive_rom(
            WHICHBOOT,
            "whichboot.gb",
        )));
        until(
            &mut gb,
            420,
            "boot ROM register, timing and logo reports",
            |g| {
                let cpu = [
                    (1, regs.as_str()),
                    (2, &pairs),
                    (3, "    SP:FFFE"),
                    (5, &timing),
                ]
                .iter()
                .all(|(row, text)| tiles(g, *row, 0, text.as_bytes()));
                if !cpu {
                    return false;
                }
                match model {
                    Model::Sgb | Model::Sgb2 => {
                        (0x12..=0x19).any(|n| tiles(g, 5, 0, format!("{timing}{n:02X}").as_bytes()))
                    }
                    Model::Dmg(DmgRevision::RevA | DmgRevision::RevB | DmgRevision::RevC) => [
                        (9, " DMG"),
                        (11, " DMG"),
                        (13, " DMG/GBP"),
                        (16, " MAP:YES(WITH R)"),
                    ]
                    .iter()
                    .all(|(row, text)| tiles(g, *row, 0, text.as_bytes())),
                    Model::Cgb(
                        CgbRevision::RevA
                        | CgbRevision::RevB
                        | CgbRevision::RevC
                        | CgbRevision::RevD
                        | CgbRevision::RevE,
                    ) => [
                        (9, " GBC"),
                        (11, " GBC"),
                        (13, " GBC"),
                        (16, " MAP:NO(GBC/EMU/CLN)"),
                    ]
                    .iter()
                    .all(|(row, text)| tiles(g, *row, 0, text.as_bytes())),
                    _ => true,
                }
            },
        );
    }
}

#[test]
fn sketch_daa() {
    for (model, _) in common::models::ALL {
        let mut gb = boot(archive_rom(SKETCH, "cpu/instr/daa.gb"), model);
        until(&mut gb, 120, "DAA verdict", |g| tiles(g, 3, 1, b"Test OK!"));
    }
}

#[test]
fn sketch_interrupt_priority() {
    for (model, _) in common::models::ALL {
        let mut gb = boot(
            archive_rom(SKETCH, "interrupts/interrupt_priority.gb"),
            model,
        );
        until(&mut gb, 120, "interrupt priority verdict", |g| {
            tiles(g, 3, 1, b"Test OK!")
        });
        for (i, vector) in [0x40, 0x48, 0x50, 0x58, 0x60].into_iter().enumerate() {
            assert_eq!(gb.inspect().peek(0xc000 + i as u16), vector);
        }
    }
}

#[test]
fn sketch_model_detector() {
    for (model, _) in common::models::ALL {
        let (code, name) = match model {
            // This ROM requires B=$00 on DMG. The DMG0 boot ROM leaves B=$FF.
            Model::Dmg(DmgRevision::Rev0) => (0, "Unknown"),
            Model::Dmg(_) => (1, "DMG"),
            Model::Mgb | Model::Sgb2 => (2, "MGB/SGB2"),
            Model::Sgb => (3, "SGB"),
            Model::Cgb(_) => (5, "CGB"),
            Model::Agb0 | Model::Agb => (6, "AGB/AGS"),
        };
        let mut gb = boot(archive_rom(SKETCH, "other/model_detector.gb"), model);
        until(&mut gb, 120, name, |g| tiles(g, 3, 1, name.as_bytes()));
        assert_eq!(gb.inspect().peek(0xc000), code);
    }
}

#[test]
fn mbc30_rom_and_sram() {
    for (model, _) in common::models::ALL {
        let mut gb = load(
            "https://github.com/ZoomTen/mbc30test/releases/download/v1.1/MBC3_Test.gbc",
            model,
        );
        for report in ["MBC30 ROM OK!", "MBC30 SRAM OK!"] {
            until(&mut gb, 1200, report, |g| tiles(g, 0, 0, report.as_bytes()));
        }
    }
}

#[test]
fn sram128_all_banks() {
    for (model, _) in common::models::ALL {
        let mut gb = load(
            "https://github.com/evie-calico/sram128/releases/download/v1.0.1/sram128.gb",
            model,
        );
        let rows: Vec<_> = (0..16)
            .map(|bank| format!("Bank\0{bank:X}\0Passed!"))
            .collect();
        until(&mut gb, 300, "all sixteen SRAM banks", |g| {
            rows.iter()
                .enumerate()
                .all(|(i, s)| tiles(g, i + 1, 0, s.as_bytes()))
        });
    }
}

#[test]
fn uaflag_cgb_and_sgb() {
    for (model, _) in common::models::ALL {
        if !model.is_cgb() && !model.is_sgb() {
            continue;
        }
        let mut gb = load(
            "https://raw.githubusercontent.com/gbdev/database/5a3138f7cb668677411b70e9f6237661bc4c48b9/entries/uaflag/uaflag.gb",
            model,
        );
        // uaflag.z80 programs identical colors via the CGB palette ports and
        // an SGB PAL01 packet. Inspect the displayed image on each host.
        let (width, left, top) = if model.is_sgb() {
            (256, 48, 40)
        } else {
            (160, 0, 0)
        };
        until(&mut gb, 90, "all four flag bands", |g| {
            let display = g.frame(FrameSource::Display).contiguous_pixels().unwrap();
            (0..144).all(|y| {
                let color = match y {
                    16..72 => 0x0052b5,
                    72..128 => 0xffd600,
                    _ => 0x9cadff,
                };
                let start = (y + top) * width + left;
                display[start..start + 160].iter().all(|&p| p == color)
            })
        });
    }
}

#[test]
fn trn_stress_sgb_scrambles() {
    const ART: &str = "https://raw.githubusercontent.com/pinobatch/little-things-gb/3fea6a7d4bc4426da948f470f7ae93a8e8fa3ef7/trnstress/tilesets";
    let border = |name: &str, transparent: [u8; 3]| {
        let (w, h, pixels) = common::load_png_rgb(fixture(&format!("{ART}/{name}_border.png")));
        assert_eq!((w, h), (256, 224));
        pixels
            .iter()
            .map(|&rgb| {
                // The converter uses the most common color of the play area as
                // transparent. The ROM draws white behind the selected border.
                if rgb == transparent {
                    return 0xffffff;
                }
                let [r, g, b] = rgb.map(|v| (v & 0xf8) | v >> 5);
                u32::from_be_bytes([0, r, g, b])
            })
            .collect::<Vec<_>>()
    };
    let pughe = border("Pughe_Harmless", [255, 131, 192]);
    let cocoa = border("Lowneys_cocoa", [238, 238, 238]);
    for model in [Model::Sgb, Model::Sgb2] {
        let mut gb = load(
            "https://github.com/pinobatch/little-things-gb/releases/download/trnstressv0.01/trnstress-32k.gb",
            model,
        );
        common::run_frames(&mut gb, 180);
        common::press(&mut gb, 0x80); // Start opens the scramble menu.
        for scramble in 0..16 {
            common::run_frames(&mut gb, 150);
            if scramble != 0 {
                common::press(&mut gb, 0x08); // Down from the previous selection.
            }
            // draw_arrow_cursor puts the selected menu row in the first OAM entry.
            // Multiple methods use the same artwork, so verify the actual selection.
            assert_eq!(
                &gb.inspect().region(Region::Oam).unwrap()[..3],
                &[24 + scramble * 8, 52, 0]
            );
            common::press(&mut gb, 0x10);
            let expected = if (2..=3).contains(&scramble) {
                &cocoa
            } else {
                &pughe
            };
            until(
                &mut gb,
                350,
                &format!("TRN Stress scramble {scramble}"),
                |g| {
                    g.frame(FrameSource::Display).contiguous_pixels().unwrap()
                        == expected.as_slice()
                },
            );
            // The program finishes unfreezing the screen before accepting a key.
            common::run_frames(&mut gb, 30);
            common::press(&mut gb, 0x10);
        }
        // The final menu item interleaves eight digit tiles and changes the digit
        // each frame while the two SGB transfers are running. Its on-screen legend
        // contains the same glyphs. A real SGB can sample on frames 1 through 3.
        common::run_frames(&mut gb, 150);
        common::press(&mut gb, 0x08);
        assert_eq!(
            &gb.inspect().region(Region::Oam).unwrap()[..3],
            &[24 + 16 * 8, 52, 0]
        );
        common::press(&mut gb, 0x10);
        common::run_frames(&mut gb, 300);
        let frame = gb.frame(FrameSource::Display).contiguous_pixels().unwrap();
        let tile = |x: usize, y: usize| -> [u32; 64] {
            std::array::from_fn(|i| frame[(y * 8 + i / 8) * 256 + x * 8 + i % 8])
        };
        for (name, glyph) in [("PCT_TRN", tile(2, 0)), ("CHR_TRN", tile(11, 14))] {
            let digits: Vec<_> = (0..8).filter(|&i| tile(12 + i, 14) == glyph).collect();
            assert!(
                matches!(digits.as_slice(), [1..=3]),
                "{name} timing digits {digits:?}"
            );
        }
    }
}

#[test]
fn shootout_startup_screen() {
    let mut gb = load(&format!("{SHOOTOUT}/startup_time_test.gb"), DMG);
    // The runner uses this two-color image to detect when an emulator started.
    gb.set_dmg_palette([0xe0f8d0, 0xaaaaaa, 0x555555, 0x091921]);
    let (w, h, pixels) =
        common::load_png_rgb(fixture(&format!("{SHOOTOUT}/startup_time_test.png")));
    assert_eq!((w, h), (160, 144));
    until(&mut gb, 60, "startup calibration image", |g| {
        g.inspect()
            .lcd_pixels()
            .iter()
            .zip(pixels.iter())
            .all(|(&pixel, &[r, g, b])| pixel == u32::from_be_bytes([0, r, g, b]))
    });
}

fn next_lcd_frame(gb: &mut GameBoy) {
    let deadline = gb.elapsed_dots() + 2 * 70_224;
    let frame = gb.frame(FrameSource::Lcd).number();
    while gb.frame(FrameSource::Lcd).number() == frame {
        gb.run_for_dots(4096);
        assert!(
            gb.elapsed_dots() < deadline
                && !gb.inspect().cpu().faulted
                && !gb.inspect().cpu().stopped,
            "no frame at PC={:04x}",
            gb.inspect().cpu().pc
        );
    }
}

#[test]
fn gb_video_player_raster_subframes() {
    let mut gb = load(
        "https://github.com/LIJI32/GBVideoPlayer/releases/download/v1.0/video.gbc",
        CGB,
    );
    let (w, h, pixels) = common::load_png_rgb(fixture(
        "https://raw.githubusercontent.com/LIJI32/GBVideoPlayer/0055595ec55e2252f06da40fda4385a3e2d56642/PokemonTheme/14.png",
    ));
    assert_eq!((w, h), (20, 288));
    // convert.py rounds each channel to BGR555. Each half of the PNG is a
    // separate LCD refresh; the second is shifted four dots left with SCX.
    let source: Vec<_> = pixels
        .iter()
        .map(|&p| {
            let [r, g, b] = p.map(|c| {
                let v = ((u16::from(c) * 31 + 127) / 255) as u8;
                v << 3 | v >> 2
            });
            u32::from_be_bytes([0, r, g, b])
        })
        .collect();
    let matches = |gb: &GameBoy, phase: usize| {
        let shift = 4 * phase;
        // InitVideo skips the first data row and the STAT handler skips LY=143.
        // Only the first 156 dots of the shifted subframe have source pixels.
        (0..143).all(|y| {
            (0..160 - shift).all(|x| {
                gb.inspect().lcd_pixels()[160 * y + x]
                    == source[(phase * 144 + y + 1) * 20 + (x + shift) / 8]
            })
        })
    };
    for _ in 0..90 {
        next_lcd_frame(&mut gb);
        if matches(&gb, 0) {
            next_lcd_frame(&mut gb);
            assert!(
                matches(&gb, 1),
                "second video subframe differs from the encoder input"
            );
            return;
        }
    }
    panic!("did not display the first subframe of video frame 14");
}

#[test]
fn demotronic_greetings_and_checkerboard() {
    let mut gb = boot(
        archive_rom(
            "https://archive.scene.org/pub/parties/2002/lcp02/demo/mb-dtrnc.zip",
            "mb-dtrnc.gbc",
        ),
        CGB,
    );
    // Pouët's composite has four native-resolution panels with display color
    // correction applied. Check the entire pixel pattern with a one-to-one
    // palette mapping, including the checkerboard's mid-scanline distortions.
    let (w, h, pixels) = common::load_png_rgb(fixture(
        "https://content.pouet.net/files/screenshots/00007/00007175.png",
    ));
    assert_eq!((w, h), (320, 288));
    for (panel, budget) in [(0, 1200), (1, 6500)] {
        let mut first = std::collections::HashMap::new();
        let mut pattern = Vec::with_capacity(160 * 144);
        for row in pixels.as_chunks::<320>().0.iter().take(144) {
            for &color in &row[panel * 160..(panel + 1) * 160] {
                pattern.push(*first.entry(color).or_insert(pattern.len()));
            }
        }
        let mut matched = false;
        for _ in 0..budget {
            next_lcd_frame(&mut gb);
            let frame = gb.inspect().lcd_pixels();
            if frame.iter().zip(&pattern).all(|(&p, &i)| p == frame[i])
                && first
                    .values()
                    .map(|&i| frame[i])
                    .collect::<std::collections::HashSet<_>>()
                    .len()
                    == first.len()
            {
                matched = true;
                break;
            }
        }
        assert!(matched, "Demotronic panel {panel} did not appear");
    }
}
