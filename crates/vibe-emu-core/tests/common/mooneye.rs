//! Shared Mooneye runner. See mooneye_suites.md and each bundle's how-to.
use libtest_mimic::{Failed, Trial};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};
use vibe_emu_core::debug::Region;
use vibe_emu_core::{
    cartridge::Cartridge,
    debug::Sgb2BusCycle,
    debug::SgbLcdEvent,
    gameboy::GameBoy,
    hardware::{CgbRevision, DmgRevision, Model},
};

const PASS: [u8; 6] = [3, 5, 8, 13, 21, 34];
const FAIL: [u8; 6] = [0x42; 6];
// Upstream permits 120 emulated seconds, including large MBC/RAM sweeps.
const MAX_CYCLES: u64 = 120 * 4_194_304;

fn collect(root: &Path, directory: &Path, files: &mut Vec<String>) {
    for entry in fs::read_dir(directory).expect("read ROM directory") {
        let path = entry.expect("read ROM entry").path();
        if path.is_dir() {
            collect(root, &path, files);
        } else if path.extension().is_some_and(|ext| ext == "gb") {
            files.push(
                path.strip_prefix(root)
                    .unwrap()
                    .to_str()
                    .unwrap()
                    .replace('\\', "/"),
            );
        }
    }
}

// Mooneye names individual SoCs or hardware groups in a suffix.
// https://github.com/Gekkio/mooneye-test-suite#test-naming
fn applies(name: &str, model: Model, wilbertpol: bool) -> bool {
    if name.ends_with("/stat_irq_blocking.gb") && model == Model::Dmg(DmgRevision::Rev0) {
        // The modern ROM's hardware results explicitly list DMG 0 as a failure.
        return false;
    }
    if wilbertpol && name.ends_with("/boot_regs-dmg.gb") {
        // This predates discovery of the DMG0 bootstrap (different F, BC, DE and HL).
        return matches!(
            model,
            Model::Dmg(DmgRevision::RevA | DmgRevision::RevB | DmgRevision::RevC)
        );
    }
    if wilbertpol
        && matches!(
            model,
            Model::Cgb(
                CgbRevision::Rev0 | CgbRevision::RevA | CgbRevision::RevB | CgbRevision::RevC
            )
        )
        && matches!(
            name.rsplit('/').next(),
            Some(
                "ly_lyc-C.gb"
                    | "ly_lyc_0-C.gb"
                    | "ly_lyc_144-C.gb"
                    | "ly_lyc_153-C.gb"
                    | "ly_new_frame-C.gb"
                    | "ly00_mode1_2-C.gb"
            )
        )
    {
        // The reference register dumps assume the late CGB LY/STAT latches.
        // AGE's lcd-align-ly and stat-mode report the earlier B/C latches on hardware.
        return false;
    }
    if name.starts_with("utils/") {
        return model == Model::Dmg(DmgRevision::RevC); // Bundled DMG capture.
    }
    if name.starts_with("logic-analysis/external-bus/") {
        return model == Model::Sgb2;
    }
    if name.starts_with("logic-analysis/ppu/") {
        return model == Model::Sgb;
    }
    if name.contains("/mgb_") {
        return model == Model::Mgb;
    }
    let stem = name.rsplit('/').next().unwrap().trim_end_matches(".gb");
    let suffix = stem.rsplit_once('-').map(|(_, suffix)| suffix);
    match suffix {
        Some("G") => matches!(model, Model::Dmg(_) | Model::Mgb),
        Some("S") => model.is_sgb(),
        Some("GS") => model.is_dmg(),
        Some("A") => model.is_agb(),
        Some("C") => model.is_cgb(),
        Some("sgb") => model == Model::Sgb,
        Some("sgb2") => model == Model::Sgb2,
        Some("mgb") => model == Model::Mgb,
        Some("dmg") => matches!(model, Model::Dmg(_)),
        Some("dmg0") => model == Model::Dmg(DmgRevision::Rev0),
        Some("dmgABC" | "dmgABCmgb") => {
            matches!(
                model,
                Model::Dmg(DmgRevision::RevA | DmgRevision::RevB | DmgRevision::RevC)
            ) || (suffix == Some("dmgABCmgb") && model == Model::Mgb)
        }
        Some("cgb") => matches!(model, Model::Cgb(_)),
        Some("cgb0") => model == Model::Cgb(CgbRevision::Rev0),
        Some("cgbABCDE") => matches!(model, Model::Cgb(rev) if rev != CgbRevision::Rev0),
        Some(other) => panic!("unknown hardware suffix {other} in {name}"),
        None => true,
    }
}

/// The dump contains work-RAM-independent I/O readings but also the sixteen
/// wave RAM cells, whose power-on state varies between individual DMGs.
const WAVE_RAM_IMAGE: [u8; 16] = [
    0xee, 0x44, 0xff, 0x11, 0xdf, 0x88, 0xff, 0x40, 0xff, 0xa0, 0xbf, 0x30, 0xff, 0x0c, 0x7f, 0x00,
];

fn check_hwio_dump(gb: &GameBoy, wilbertpol: bool) -> Result<(), String> {
    // DMG boot ROM and SameBoy v1.0.2. The older printer samples DIV
    // earlier; it also sets up the screen before reading the I/O ports.
    let mut expected = [0xff; 128];
    let div = if wilbertpol { 0x51 } else { 0x90 };
    expected[..8].copy_from_slice(&[0xcf, 0, 0x7e, 0xff, div, 0, 0, 0xf8]);
    expected[0x0f] = 0xe1;
    expected[0x10..0x18].copy_from_slice(&[0x80, 0xbf, 0xf3, 0xff, 0xbf, 0xff, 0x3f, 0]);
    expected[0x18..0x20].copy_from_slice(&[0xff, 0xbf, 0x7f, 0xff, 0x9f, 0xff, 0xbf, 0xff]);
    expected[0x20..0x28].copy_from_slice(&[0xff, 0, 0, 0xbf, 0x77, 0xf3, 0xf1, 0xff]);
    expected[0x30..0x40].copy_from_slice(&WAVE_RAM_IMAGE);
    expected[0x40..0x4c].copy_from_slice(&[0x11, 0x80, 0, 0, 0, 0, 0xff, 0xfc, 0xff, 0xff, 0, 0]);
    for (row, bytes) in expected.as_chunks::<8>().0.iter().enumerate() {
        use std::fmt::Write;
        let mut text = format!("{:04X}", 0xff00 + row * 8);
        for byte in bytes {
            write!(text, "{byte:02X}").unwrap();
        }
        let offset = 0x1800 + row * 32;
        let actual =
            &gb.inspect().region(Region::VideoRam(0)).unwrap()[offset..offset + text.len()];
        if actual != text.as_bytes() {
            return Err(format!(
                "HWIO dump row {row}: expected {text}, got {}",
                String::from_utf8_lossy(actual)
            ));
        }
    }
    Ok(())
}

fn check_bootrom_dumper(gb: &mut GameBoy) -> Result<(), String> {
    // The v7.0 bundle contains the DMG dumper. On an ordinary boot it
    // copies the cartridge's first page to SRAM and displays the sad face.
    for bank in 0..=u8::MAX {
        let Some(bytes) = gb.inspect().region(Region::CartridgeRam(bank)) else {
            break;
        };
        let len = bytes.len();
        gb.edit()
            .write_region(Region::CartridgeRam(bank), 0, &vec![0xa5; len])
            .unwrap();
    }
    while gb.elapsed_dots() < MAX_CYCLES
        && !gb.inspect().cpu().faulted
        && !gb.inspect().cpu().halted
    {
        gb.step();
    }
    let cart = gb.cartridge().unwrap();
    if !gb.inspect().cpu().halted
        || gb.inspect().boot_mapped()
        || gb.inspect().region(Region::HighRam).unwrap()[0] != 0
        || cart.ram()[..256] != cart.rom()[..256]
        || cart.ram()[256..].iter().any(|&b| b != 0xa5)
    {
        return Err(format!(
            "incorrect DMG boot dump at PC={:04X}",
            gb.inspect().cpu().pc
        ));
    }
    let face = [
        "....##........##....",
        "....##........##....",
        "....................",
        "....................",
        ".........##.........",
        ".......######.......",
        "......##....##......",
        ".....##......##.....",
        "....##........##....",
        "...##..........##...",
    ];
    for (row, text) in face.iter().enumerate() {
        let start = 0x1880 + row * 32;
        for (x, pixel) in text.bytes().enumerate() {
            if gb.inspect().region(Region::VideoRam(0)).unwrap()[start + x]
                != if pixel == b'#' { 0xff } else { 0 }
            {
                return Err(format!(
                    "DMG boot dumper displayed an unexpected tile at ({x},{row})"
                ));
            }
        }
    }
    Ok(())
}

fn cartridge_bus_samples(cycle: Sgb2BusCycle) -> String {
    use std::fmt::Write;
    let mut result = String::new();
    for half in 0..8 {
        let p = cycle.pins_at(half).unwrap();
        if half > 0 {
            result.push(' ');
        }
        if let Some(low) = p.address_low_15 {
            write!(result, "{:04X}", (u16::from(p.a15) << 15) | low).unwrap();
        } else {
            write!(result, "{}---", u8::from(p.a15)).unwrap();
        }
        if let Some(data) = p.data {
            write!(result, "/{data:02X}").unwrap();
        } else {
            result.push_str("/--");
        }
        let control = u8::from(p.clk) << 3
            | u8::from(!p.rd_low) << 2
            | u8::from(!p.wr_low) << 1
            | u8::from(!p.mreq_low);
        write!(result, "/{control:X}").unwrap();
    }
    result
}

fn check_sgb2_cartridge_bus(image: Vec<u8>, name: &str) -> Result<(), String> {
    let (reference, write) = match name {
        "logic-analysis/external-bus/read_timing/read_timing.gb" => (
            include_str!("../reference_data/wilbertpol/read_timing.txt"),
            false,
        ),
        "logic-analysis/external-bus/write_timing/write_timing.gb" => (
            include_str!("../reference_data/wilbertpol/write_timing.txt"),
            true,
        ),
        _ => return Err(format!("unknown cartridge bus capture for {name}")),
    };
    let mut gb = GameBoy::new(Model::Sgb2);
    // The EMS flash cartridge in the capture has SRAM at A000-BFFF.
    gb.load_cart(Cartridge::from_bytes_with_ram(image, 0x2000));
    if !write {
        // The ROM initializes DFFF, but FDFF mirrors DDFF. The read VCD
        // records 00 on D0–D7 for that otherwise uninitialized WRAM byte.
        gb.edit().write(0xddff, 0).unwrap();
    }
    let mut expected = reference.lines();
    let mut sampling = false;
    while gb.elapsed_dots() < 2 * 70_224 {
        let start = gb.elapsed_dots();
        gb.step();
        let Some(cycle) = gb.inspect().sgb2_bus() else {
            continue;
        };
        let pins = cycle.pins_at(5).unwrap();
        if !sampling {
            // The original analyzer triggers on the data cycle at $3FFF.
            sampling = !pins.a15 && pins.address_low_15 == Some(0x3fff) && pins.wr_low == write;
        }
        if sampling {
            if gb.elapsed_dots() - start != 16 {
                return Err(format!(
                    "expected four bus cycles at PC={:04X}",
                    gb.inspect().cpu().pc
                ));
            }
            let samples = cartridge_bus_samples(cycle);
            let row = expected
                .next()
                .ok_or("capture ended before the ROM reached HALT")?;
            if samples != row {
                return Err(format!(
                    "PC={:04X}\nexpected {row}\n  actual {samples}",
                    gb.inspect().cpu().pc
                ));
            }
            if gb.inspect().peek(gb.inspect().cpu().pc) == 0x76 {
                return if expected.next().is_none() {
                    Ok(())
                } else {
                    Err("incomplete bus capture".into())
                };
            }
        }
    }
    Err("cartridge bus trigger or final HALT timed out".into())
}

fn check_sgb_scx(image: Vec<u8>) -> Result<(), String> {
    let mut gb = GameBoy::new(Model::Sgb);
    gb.load_cart(Cartridge::from_bytes(image));
    let capture = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    while gb.elapsed_dots() < 16 * 70_224 {
        gb.step();
        if gb.inspect().cpu().halted
            && gb.inspect().video().line == 8
            && gb.inspect().peek(0xff41) & 0x78 == 8
        {
            let output = capture.clone();
            assert!(
                gb.observe_sgb_line(8, Box::new(move |event| output.lock().unwrap().push(event)))
            );
            break;
        }
    }
    let deadline = gb.elapsed_dots() + 456;
    while gb.elapsed_dots() < deadline {
        gb.step();
        let events = std::mem::take(&mut *capture.lock().unwrap());
        if !events.is_empty() {
            let mut samples: Vec<_> = events
                .into_iter()
                .map(|event| match event {
                    SgbLcdEvent::VramRead { dot, address } => {
                        format!("{dot:03} VRAM {:04X}", address & 0x107f)
                    }
                    SgbLcdEvent::StartClock(dot) => format!("{dot:03} LCD start"),
                    SgbLcdEvent::ShiftClock(dot) => format!("{dot:03} LCD shift"),
                })
                .collect();
            samples.sort_unstable();
            let expected = include_str!("../reference_data/wilbertpol/simple_scx_00.txt");
            let mut actual = samples.iter().map(String::as_str);
            for row in expected.lines() {
                let sample = actual.next();
                if sample != Some(row) {
                    return Err(format!("SGB scanline 8: expected {row}, got {sample:?}"));
                }
            }
            return match actual.next() {
                Some(extra) => Err(format!("unexpected SGB LCD event {extra}")),
                None => Ok(()),
            };
        }
    }
    Err("the SGB ROM did not produce the triggered LCD transfer".into())
}

fn run(path: &Path, name: &str, wilbertpol: bool, model: Model, boot: bool) -> Result<(), String> {
    let image = fs::read(path).map_err(|e| e.to_string())?;
    if name.starts_with("logic-analysis/external-bus/") {
        return check_sgb2_cartridge_bus(image, name);
    }
    if name == "logic-analysis/ppu/simple_scx/simple_scx.gb" {
        return check_sgb_scx(image);
    }
    let dumper = name == "utils/bootrom_dumper.gb";
    let hwio_dump = name == "utils/dump_boot_hwio.gb";
    let cart = Cartridge::from_bytes(image);
    let cgb = model.is_cgb();
    let image = if boot {
        Some(fs::read(crate::common::model_boot_rom_path(model)).map_err(|e| e.to_string())?)
    } else {
        None
    };
    let mut gb = GameBoy::with_cartridge(model, cart, image).map_err(|e| e.to_string())?;
    if dumper {
        return check_bootrom_dumper(&mut gb);
    }
    if hwio_dump {
        for (offset, value) in WAVE_RAM_IMAGE.iter().enumerate() {
            gb.edit().write(0xff30 + offset as u16, *value).unwrap();
        }
    }
    gb.set_dmg_palette([0xffffff, 0xaaaaaa, 0x555555, 0]);
    if name == "madness/mgb_oam_dma_halt_sprites.gb" {
        // This ROM deliberately HALTs forever with interrupts disabled. Its
        // supplied screenshot, not the register quit protocol, is the verdict.
        while !gb.inspect().cpu().halted && gb.elapsed_dots() < MAX_CYCLES {
            gb.step();
        }
        if !gb.inspect().cpu().halted {
            return Err("MGB DMA test did not reach HALT".into());
        }
        gb.set_dmg_palette([0xffffff, 0xb0b0b0, 0x686868, 0]);
        let end = gb.elapsed_dots() + 3 * 70224;
        while gb.elapsed_dots() < end {
            gb.step();
        }
        let reference = path.with_file_name("mgb_oam_dma_halt_sprites_expected.png");
        let (w, h, expected) = crate::common::load_png_rgb(reference);
        assert_eq!((w, h), (160, 144));
        let mismatches = gb
            .inspect()
            .lcd_pixels()
            .iter()
            .zip(expected.iter())
            .filter(|(actual, rgb)| {
                **actual
                    != ((u32::from(rgb[0]) << 16) | (u32::from(rgb[1]) << 8) | u32::from(rgb[2]))
            })
            .count();
        return if mismatches == 0 {
            Ok(())
        } else {
            Err(format!(
                "MGB halted DMA screenshot: {mismatches} differing pixels"
            ))
        };
    }
    let completion = if wilbertpol { 0xed } else { 0x40 };
    while gb.elapsed_dots() < MAX_CYCLES {
        let pc = gb.inspect().cpu().pc;
        if !gb.inspect().cpu().halted
            && !gb.inspect().boot_mapped()
            && gb.inspect().peek(pc) == completion
        {
            if hwio_dump
                && (wilbertpol
                    || [
                        gb.inspect().cpu().b,
                        gb.inspect().cpu().c,
                        gb.inspect().cpu().d,
                        gb.inspect().cpu().e,
                        gb.inspect().cpu().h,
                        gb.inspect().cpu().l,
                    ] == PASS)
            {
                return check_hwio_dump(&gb, wilbertpol);
            }
            if name == "manual-only/sprite_priority.gb" {
                // Both ROMs have initialized video at the marker. Park the CPU in
                // an interrupt-free HRAM loop while the final image is scanned out.
                gb.edit().write(0xffff, 0).unwrap();
                gb.edit()
                    .write_region(Region::HighRam, 0, &[0x18, 0xfe])
                    .unwrap();
                gb.edit()
                    .set_register(vibe_emu_core::debug::Register::PC, 0xff80);
                crate::common::completed_frames(&mut gb, 3);
                let reference = path.with_file_name(format!(
                    "sprite_priority-{}.png",
                    if cgb { "cgb" } else { "dmg" }
                ));
                let (w, h, expected) = crate::common::load_png_rgb(reference);
                assert_eq!((w, h), (160, 144));
                for (i, (&actual, &[r, g, b])) in gb
                    .inspect()
                    .lcd_pixels()
                    .iter()
                    .zip(expected.iter())
                    .enumerate()
                {
                    let color = (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b);
                    if actual != color {
                        return Err(format!(
                            "pixel ({},{}): actual={actual:06X}, expected={color:06X}",
                            i % 160,
                            i / 160
                        ));
                    }
                }
                return Ok(());
            }
            let regs = [
                gb.inspect().cpu().b,
                gb.inspect().cpu().c,
                gb.inspect().cpu().d,
                gb.inspect().cpu().e,
                gb.inspect().cpu().h,
                gb.inspect().cpu().l,
            ];
            if regs == PASS {
                return Ok(());
            }
            if wilbertpol || regs == FAIL {
                return Err(format!(
                    "failure at PC={pc:04X}, cycles={}, regs={regs:02X?}, HRAM={:02X?}, WRAM={:02X?}",
                    gb.elapsed_dots(),
                    &gb.inspect().region(Region::HighRam).unwrap()[..48],
                    &gb.inspect().region(Region::WorkRam(0)).unwrap()[..64]
                ));
            }
        }
        gb.step();
        if gb.inspect().cpu().faulted || gb.inspect().cpu().stopped {
            return Err(format!(
                "CPU fault/STOP at PC={:04X}",
                gb.inspect().cpu().pc
            ));
        }
    }
    Err(format!(
        "timeout after {MAX_CYCLES} dots at PC={:04X}, HRAM={:02X?}",
        gb.inspect().cpu().pc,
        &gb.inspect().region(Region::HighRam).unwrap()[..48]
    ))
}

pub fn trials(wilbertpol: bool, ignores: &str) -> Vec<Trial> {
    let suite = if wilbertpol { "wilbertpol" } else { "mooneye" };
    let root: PathBuf = crate::common::rom_path(if wilbertpol {
        "mooneye-test-suite-wilbertpol"
    } else {
        "mooneye-test-suite"
    });
    let mut ignored: BTreeMap<&str, &str> = ignores
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.starts_with('#'))
        .map(|s| s.split_once(" # ").expect("ignore must explain its reason"))
        .collect();
    let mut files = Vec::new();
    collect(&root, &root, &mut files);
    files.sort();
    let mut trials = Vec::new();
    for name in files {
        for (model, label) in crate::common::models::ALL {
            if !applies(&name, model, wilbertpol) {
                continue;
            }
            let boot_test = name.contains("/boot_")
                || name.starts_with("utils/")
                || (wilbertpol && name.ends_with("/stat_irq_blocking.gb"));
            // Check skip-boot initialization against the real handoff on modern boot tests.
            let modes: &[bool] = if !wilbertpol
                && (name.contains("/boot_") || name.ends_with("/unused_hwio-GS.gb"))
            {
                &[false, true]
            } else if boot_test {
                &[true]
            } else {
                &[false]
            };
            for &boot in modes {
                let case = format!("{name}/{label}{}", if boot { "/boot" } else { "" });
                let skip = ignored.remove(case.as_str()).is_some();
                let path = root.join(&name);
                let name = name.clone();
                trials.push(
                    Trial::test(format!("{suite}::{case}"), move || {
                        run(&path, &name, wilbertpol, model, boot).map_err(Failed::from)
                    })
                    .with_ignored_flag(skip),
                );
            }
        }
    }
    assert!(!trials.is_empty(), "no Mooneye ROMs found");
    assert!(ignored.is_empty(), "stale ignore entries: {ignored:?}");
    trials
}
