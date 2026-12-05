//! Remaining bundled ROMs; protocols and diagnostic exceptions: rom_inventory.md.
use crate::common;
use vibe_emu_core::debug::Region;
use vibe_emu_core::gameboy::FrameSource;
use vibe_emu_core::gameboy::{Buttons, Player};

use libtest_mimic::{Failed, Trial};
use std::{collections::BTreeMap, fs};
use vibe_emu_core::{
    cartridge::Cartridge,
    gameboy::GameBoy,
    hardware::{CgbRevision, DmgRevision, Model},
};

const FRAME: u64 = 70_224;
const SECOND: u64 = 4_194_304;

#[derive(Clone)]
enum Check {
    // Aggregates must reach their final screen: a single subtest can publish
    // a passing RAM/serial result before the rest have run.
    Screenshot { png: String, dots: u64 },
    Rtc { menu: u8, seconds: u64, png: String },
    Statcount,
    WinPos,
    Blargg { seconds: u64 },
    Bully,
    Fairylake,
}

#[derive(Clone)]
struct Case {
    rom: String,
    cgb: bool,
    check: Check,
}

impl Case {
    fn screen(rom: String, png: String, cgb: bool, frames: u64) -> Self {
        Self {
            rom,
            cgb,
            check: Check::Screenshot {
                png,
                dots: frames * FRAME,
            },
        }
    }

    fn applies(&self, model: Model) -> bool {
        if self.cgb != model.is_cgb() {
            return false;
        }
        match self.rom.split('/').next().unwrap() {
            "mbc3-tester" => true,
            // rtc3test/tests.md documents that timed checks fail on the faster
            // SGB1 oscillator. The cartridge register range checks still apply.
            "rtc3test" => model != Model::Sgb || matches!(self.check, Check::Rtc { menu: 1, .. }),
            "turtle-tests" => matches!(model, Model::Cgb(_) | Model::Dmg(_)),
            "scribbltests" => matches!(
                model,
                Model::Mgb | Model::Dmg(DmgRevision::RevC) | Model::Cgb(CgbRevision::RevD)
            ),
            "blargg" if self.rom.contains("cgb_sound/") => matches!(
                model,
                Model::Cgb(CgbRevision::RevC | CgbRevision::RevD | CgbRevision::RevE)
            ),
            "blargg" | "bully" => matches!(
                model,
                Model::Dmg(DmgRevision::RevC)
                    | Model::Cgb(
                        CgbRevision::RevB
                            | CgbRevision::RevC
                            | CgbRevision::RevD
                            | CgbRevision::RevE
                    )
            ),
            suite => panic!("missing hardware expectations for {suite}"),
        }
    }

    fn name(&self) -> String {
        let suffix = match &self.check {
            Check::Rtc { menu, .. } => format!("/menu{menu}"),
            _ => String::new(),
        };
        format!(
            "{}{suffix}/{}",
            self.rom,
            if self.cgb { "cgb" } else { "dmg" }
        )
    }
}

fn run_dots(gb: &mut GameBoy, dots: u64) -> Result<(), String> {
    let end = gb.elapsed_dots() + dots;
    while gb.elapsed_dots() < end {
        gb.step();
        if gb.inspect().cpu().faulted || gb.inspect().cpu().stopped {
            return Err(format!(
                "CPU fault/STOP at PC={:04X}",
                gb.inspect().cpu().pc
            ));
        }
    }
    Ok(())
}

fn press(gb: &mut GameBoy, bit: u8) -> Result<(), String> {
    gb.set_buttons(Player::One, Buttons::from_active_low(!(1 << bit)));
    run_dots(gb, 2 * FRAME)?;
    gb.set_buttons(Player::One, Buttons::from_active_low(0xff));
    // Release long enough for Scribbl's five-VBlank input cooldown, too.
    run_dots(gb, 8 * FRAME)
}

fn screenshot(gb: &mut GameBoy, png: &str) -> Result<(), String> {
    screenshot_from(gb, png, common::rom_path(png))
}

fn screenshot_from(gb: &mut GameBoy, png: &str, path: std::path::PathBuf) -> Result<(), String> {
    // Capture a completed frame, never the partially rendered working buffer.
    let frame = gb.frame(FrameSource::Lcd).number();
    let deadline = gb.elapsed_dots() + 2 * FRAME;
    while gb.frame(FrameSource::Lcd).number() == frame && gb.elapsed_dots() < deadline {
        run_dots(gb, 4)?;
    }
    if gb.frame(FrameSource::Lcd).number() == frame {
        return Err("LCD produced no complete frame".into());
    }
    compare_frame(gb, png, path)
}

fn compare_frame(gb: &GameBoy, png: &str, path: std::path::PathBuf) -> Result<(), String> {
    let (w, h, pixels) = common::load_png_rgb(path);
    assert_eq!((w, h), (160, 144), "invalid reference dimensions");
    let differences: Vec<_> = gb
        .inspect()
        .lcd_pixels()
        .iter()
        .zip(pixels.iter())
        .enumerate()
        .filter_map(|(i, (&actual, &[r, g, b]))| {
            let expected = u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b);
            // A few bundled PNGs use older display palettes or near-white
            // export artifacts instead of the colors specified by their how-to.
            // Normalize only those known colors; every pixel and shade must
            // still match exactly.
            let expected = match (png, expected) {
                ("scribbltests/scxly/scxly-cgb.png", 0x0f380f) => 0,
                ("scribbltests/scxly/scxly-cgb.png", 0x98c00f) => 0xffffff,
                ("mbc3-tester/mbc3-tester-cgb.png", 0x7bff4a) => 0x7bff31,
                ("blargg/oam_bug/oam_bug-dmg.png", 0xfefefe | 0xfdfdfd) => 0xffffff,
                _ => expected,
            };
            (actual != expected).then_some((i % 160, i / 160, actual, expected))
        })
        .collect();
    if differences.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "{} pixels differ from {png}; first (x,y,actual,expected): {:06X?}",
            differences.len(),
            &differences[..differences.len().min(8)]
        ))
    }
}

fn run(case: Case, model: Model) -> Result<(), String> {
    let boot = matches!(case.check, Check::Bully);
    let image = if boot {
        Some(fs::read(common::model_boot_rom_path(model)).map_err(|e| e.to_string())?)
    } else {
        None
    };
    let mut gb = GameBoy::from_boot_rom(model, image).map_err(|e| e.to_string())?;
    gb.load_cart(Cartridge::from_bytes(
        fs::read(common::rom_path(&case.rom)).map_err(|e| e.to_string())?,
    ));
    gb.set_dmg_palette([0xffffff, 0xaaaaaa, 0x555555, 0]);
    match case.check {
        Check::Screenshot { png, dots } => {
            run_dots(&mut gb, dots)?;
            screenshot(&mut gb, &png)
        }
        Check::Rtc { menu, seconds, png } => {
            run_dots(&mut gb, 30 * FRAME)?;
            for _ in 0..menu {
                press(&mut gb, 3)?;
            }
            press(&mut gb, 4)?;
            run_dots(&mut gb, seconds * SECOND)?;
            screenshot(&mut gb, &png)
        }
        Check::WinPos => {
            // The first frame of the upstream recording shows WX/WY = $10/$10.
            // The ROM boots at $07/$00 and accepts one D-pad step per press.
            run_dots(&mut gb, 30 * FRAME)?;
            for _ in 7..16 {
                press(&mut gb, 0)?;
            }
            for _ in 0..16 {
                press(&mut gb, 3)?;
            }
            let model = if case.cgb { "cgb" } else { "dmg" };
            let png = format!("scribbltests/winpos-10-10-{model}.png");
            screenshot_from(&mut gb, &png, common::test_assets_dir().join(&png))
        }
        Check::Statcount => {
            run_dots(&mut gb, 30 * FRAME)?;
            press(&mut gb, 7)?;
            // statcount.sm83: Start runs the selected one-NOP probe and writes
            // ASCII "OK" to BG tiles $98A7/8 only after comparing StatTestData.
            // Inspect VRAM directly: CPU reads can be blocked during mode 3.
            let result = &gb.inspect().region(Region::VideoRam(0)).unwrap()[0x18a7..0x18a9];
            if result == b"OK" {
                Ok(())
            } else {
                Err(format!(
                    "manual STAT probe did not report OK: {result:02X?}"
                ))
            }
        }
        Check::Blargg { seconds } => {
            let transcript = common::SerialTranscript::attach(&mut gb, false);
            let mut seen_running = false;
            let deadline = gb.elapsed_dots() + seconds * SECOND;
            while gb.elapsed_dots() < deadline {
                run_dots(&mut gb, FRAME)?;
                // Blargg's documented cartridge-RAM protocol: signature plus
                // $80 while running, then a final result (zero means pass).
                if [
                    gb.inspect().peek(0xa001),
                    gb.inspect().peek(0xa002),
                    gb.inspect().peek(0xa003),
                ] == [0xde, 0xb0, 0x61]
                {
                    let result = gb.inspect().peek(0xa000);
                    // The ROM writes the signature before setting $A000 to
                    // $80. Do not mistake that initialization window for a
                    // completed test with a zero result.
                    seen_running |= result == 0x80;
                    if seen_running && result < 0x80 {
                        if result == 0 {
                            return Ok(());
                        }
                        let message: Vec<_> = (0xa004..0xa400)
                            .map(|a| gb.inspect().peek(a))
                            .take_while(|&b| b != 0)
                            .collect();
                        return Err(format!(
                            "Blargg result {result}: {}",
                            String::from_utf8_lossy(&message)
                        ));
                    }
                }
                // Older CPU/memory ROMs use serial rather than the RAM protocol.
                let bytes = transcript.read();
                let serial = String::from_utf8_lossy(&bytes);
                if serial.contains("Passed") {
                    return Ok(());
                }
                if serial.contains("Failed") {
                    return Err(serial.into_owned());
                }
            }
            let status: Vec<_> = (0xa000..0xa008).map(|a| gb.inspect().peek(a)).collect();
            let screen: String = gb.inspect().region(Region::VideoRam(0)).unwrap()[0x1800..0x1c00]
                .chunks(32)
                .map(|row| {
                    row.iter()
                        .map(|&b| {
                            if (32..127).contains(&b) {
                                b as char
                            } else {
                                '.'
                            }
                        })
                        .collect::<String>()
                        + "\n"
                })
                .collect();
            Err(format!(
                "Blargg timeout at PC={:04X}, status={status:02X?}: {}\n{screen}",
                gb.inspect().cpu().pc,
                String::from_utf8_lossy(&transcript.read())
            ))
        }
        Check::Bully => {
            let transcript = common::SerialTranscript::attach(&mut gb, true);
            for _ in 0..600 {
                run_dots(&mut gb, FRAME)?;
                if transcript.read().windows(13).any(|s| s == b"All tests OK!") {
                    return Ok(());
                }
            }
            Err(format!(
                "Bully did not pass: {}",
                String::from_utf8_lossy(&transcript.read())
            ))
        }
        Check::Fairylake => {
            let model = if case.cgb { "cgb" } else { "dmg" };
            let deadline = gb.elapsed_dots() + 600 * FRAME;
            // Cloud scroll, frame divider, ripple index and direction identify
            // frames 0 and 3 of the author’s animation before its VBlank ISR.
            for (frame, counters) in [(0, [83, 1, 5, 1]), (3, [86, 1, 0, 1])] {
                loop {
                    if gb.elapsed_dots() >= deadline {
                        return Err(format!("Fairylake never reached frame {frame}"));
                    }
                    if gb.step().frames != 0 {
                        if gb.inspect().peek(0xff4a) == 96
                            && [0xc000, 0xc005, 0xc006, 0xc007].map(|a| gb.inspect().peek(a))
                                == counters
                        {
                            let png = format!("scribbltests/fairylake-{frame}-{model}.png");
                            compare_frame(&gb, &png, common::test_assets_dir().join(&png))?;
                            break;
                        }
                    }
                }
            }
            Ok(())
        }
    }
}

#[path = "../ashiepaws/bundled.rs"]
mod ashiepaws;
#[path = "../blargg/bundled.rs"]
mod blargg;
#[path = "../mbc3_tester/bundled.rs"]
mod mbc3_tester;
#[path = "../rtc3test/bundled.rs"]
mod rtc3test;
#[path = "../scribbltests/bundled.rs"]
mod scribbltests;
#[path = "../turtle/bundled.rs"]
mod turtle;

fn cases() -> Vec<Case> {
    let mut cases = Vec::new();
    for cgb in [false, true] {
        scribbltests::register(&mut cases, cgb);
        turtle::register(&mut cases, cgb);
        mbc3_tester::register(&mut cases, cgb);
        rtc3test::register(&mut cases, cgb);
        blargg::register(&mut cases, cgb);
        ashiepaws::register(&mut cases, cgb);
    }
    cases
}

pub fn trials() -> Vec<libtest_mimic::Trial> {
    let mut ignores = BTreeMap::new();
    for line in include_str!("ignored.txt")
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
    {
        let (name, reason) = line.split_once(" # ").expect("ignore needs a reason");
        assert!(
            ignores.insert(name, reason).is_none(),
            "duplicate ignore: {name}"
        );
    }
    let trials = cases()
        .into_iter()
        .map(|case| {
            let name = case.name();
            let ignored = ignores.remove(name.as_str()).is_some();
            let name = name.replacen('/', "::", 1);
            let name = name
                .strip_prefix("bully::")
                .map(|n| format!("ashiepaws::bully/{n}"))
                .unwrap_or(name);
            Trial::test(name, move || {
                for (model, label) in common::models::ALL {
                    if !case.applies(model) {
                        continue;
                    }
                    run(case.clone(), model).map_err(|e| Failed::from(format!("{label}: {e}")))?;
                }
                Ok(())
            })
            .with_ignored_flag(ignored)
        })
        .collect();
    assert!(ignores.is_empty(), "stale ignores: {ignores:?}");
    trials
}
