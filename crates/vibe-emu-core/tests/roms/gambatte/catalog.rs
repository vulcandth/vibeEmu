#![allow(non_snake_case)]
use crate::common;
#[path = "../../common/gambatte_expectations.rs"]
mod expectations;
use expectations::{Mode, cgb_png_color, detect_out_string, is_silent};

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use libtest_mimic::{Failed, Trial};
use vibe_emu_core::{
    cartridge::Cartridge,
    gameboy::GameBoy,
    hardware::{CgbRevision, DmgBgpWriteSample, DmgRevision, Model},
};

const GB_WIDTH: usize = 160;
const GB_HEIGHT: usize = 144;
const TARGET_FRAMES: u32 = 15;
const MAX_FRAMES: u32 = 20;
const MAX_CYCLES: u64 = 2_000_000;

const IGNORED_LIST: &str = include_str!("ignored.txt");

struct ModeCase {
    out: Option<&'static str>,
    png: Option<PathBuf>,
    needs_frame: bool,
    needs_audio: bool,
}

struct GambatteCase {
    rom: PathBuf,
    name: String,
    stem: String,
    dmg: ModeCase,
    cgb: ModeCase,
}

#[derive(Clone, Copy)]
struct ModeRequirements {
    needs_frame: bool,
    needs_audio: bool,
}

struct GambatteRun {
    frame: Option<Vec<u32>>,
    audio: Option<Vec<(i16, i16)>>,
}

impl ModeCase {
    fn new(stem: &str, out: Option<&'static str>, png: Option<PathBuf>) -> Result<Self, String> {
        let mut needs_frame = png.is_some();
        let mut needs_audio = false;

        if let Some(out_str) = out {
            let tail = expectation_tail(stem, out_str)?;
            if tail.starts_with("audio0") || tail.starts_with("audio1") {
                needs_audio = true;
            } else {
                needs_frame = true;
            }
        }

        Ok(Self {
            out,
            png,
            needs_frame,
            needs_audio,
        })
    }

    fn has_expectations(&self) -> bool {
        self.out.is_some() || self.png.is_some()
    }

    fn requirements(&self) -> Option<ModeRequirements> {
        if self.needs_frame || self.needs_audio {
            Some(ModeRequirements {
                needs_frame: self.needs_frame,
                needs_audio: self.needs_audio,
            })
        } else {
            None
        }
    }
}

fn ignored_cases() -> &'static HashSet<&'static str> {
    static CACHE: OnceLock<HashSet<&'static str>> = OnceLock::new();
    CACHE.get_or_init(|| {
        IGNORED_LIST
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
            .collect::<HashSet<&'static str>>()
    })
}

fn should_ignore(name: &str) -> bool {
    ignored_cases().contains(name)
}

pub fn trials() -> Vec<libtest_mimic::Trial> {
    let rom_root = common::rom_path("gambatte");
    let roms = match collect_roms(&rom_root) {
        Ok(roms) => roms,
        Err(err) => {
            eprintln!("{err}");
            std::process::exit(1);
        }
    };

    let mut trials = Vec::new();
    for rom in roms {
        match build_case(&rom, &rom_root) {
            Ok(Some(case)) => {
                let name = case.name.clone();
                let ignore = should_ignore(&name);
                let mut trial = Trial::test(format!("gambatte::{name}"), move || {
                    run_case(&case).map_err(Failed::from)
                });
                if ignore {
                    trial = trial.with_ignored_flag(true);
                }
                trials.push(trial);
            }
            Ok(None) => {}
            Err(err) => {
                let name = rom
                    .strip_prefix(&rom_root)
                    .unwrap_or(&rom)
                    .to_string_lossy()
                    .replace('\\', "/");
                let ignore = should_ignore(&name);
                let err_msg = err.clone();
                let mut trial = Trial::test(format!("gambatte::{name}"), move || {
                    Err(Failed::from(err_msg.clone()))
                });
                if ignore {
                    trial = trial.with_ignored_flag(true);
                }
                trials.push(trial);
            }
        }
    }

    if trials.is_empty() {
        eprintln!("no Gambatte ROMs found; run `cargo test` once to download them");
        std::process::exit(1);
    }

    trials
}

fn build_case(rom: &Path, rom_root: &Path) -> Result<Option<GambatteCase>, String> {
    let relative = rom
        .strip_prefix(rom_root)
        .map_err(|_| format!("{} is not under {}", rom.display(), rom_root.display()))?;
    let name = relative.to_string_lossy().replace('\\', "/");
    let stem = rom
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or_else(|| format!("invalid ROM filename: {}", rom.display()))?
        .to_owned();

    let png_shared = rom.with_file_name(format!("{}_dmg08_cgb04c.png", stem));
    let png_dmg = rom.with_file_name(format!("{}_dmg08.png", stem));
    let png_cgb = rom.with_file_name(format!("{}_cgb04c.png", stem));

    let shared_exists = png_shared.exists();
    let dmg_png = if shared_exists {
        Some(png_shared.clone())
    } else if png_dmg.exists() {
        Some(png_dmg.clone())
    } else {
        None
    };
    let cgb_png = if shared_exists {
        Some(png_shared)
    } else if png_cgb.exists() {
        Some(png_cgb)
    } else {
        None
    };

    let dmg = ModeCase::new(&stem, detect_out_string(&stem, Mode::Dmg), dmg_png)?;
    let cgb = ModeCase::new(&stem, detect_out_string(&stem, Mode::Cgb), cgb_png)?;

    if !dmg.has_expectations() && !cgb.has_expectations() {
        return Ok(None);
    }

    Ok(Some(GambatteCase {
        rom: rom.to_path_buf(),
        name,
        stem,
        dmg,
        cgb,
    }))
}

fn run_case(case: &GambatteCase) -> Result<(), String> {
    for (mode, model, check) in [
        (Mode::Dmg, Model::Dmg(DmgRevision::RevB), &case.dmg),
        (Mode::Dmg, Model::Dmg(DmgRevision::RevC), &case.dmg),
        (Mode::Cgb, Model::Cgb(CgbRevision::RevC), &case.cgb),
    ] {
        if let Some(result) = execute_mode(&case.rom, mode, model, check.requirements())? {
            if let Some(out) = check.out {
                verify_result(&result, &case.stem, out, mode)
                    .map_err(|e| format!("{model:?}: {e}"))?;
            }
            if let Some(png) = &check.png {
                verify_png(&result, &case.stem, png, mode)
                    .map_err(|e| format!("{model:?}: {e}"))?;
            }
        }
    }

    Ok(())
}

fn collect_roms(root: &Path) -> Result<Vec<PathBuf>, String> {
    let mut roms = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let entries =
            fs::read_dir(&dir).map_err(|err| format!("failed to read {}: {err}", dir.display()))?;
        for entry in entries {
            let entry =
                entry.map_err(|err| format!("failed to read entry in {}: {err}", dir.display()))?;
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if matches!(
                path.extension().and_then(|ext| ext.to_str()),
                Some("gb") | Some("gbc")
            ) {
                roms.push(path);
            }
        }
    }
    roms.sort();
    Ok(roms)
}

fn dmg08_wram() -> &'static [u8] {
    use sha2::{Digest, Sha256};

    static CAPTURE: OnceLock<Vec<u8>> = OnceLock::new();
    CAPTURE.get_or_init(|| {
        let path = common::rom_path("gambatte/wram_dumper_dmg08.bin");
        if !path.is_file() {
            common::download_file(
                "https://raw.githubusercontent.com/pokemon-speedrunning/gambatte-core/5a41a68c25402421fb1983ddadc9faf2418ddb0f/test/hwtests/wram_dumper_dmg08.bin",
                &path,
            );
        }
        let mut bytes = fs::read(path).expect("failed to read Gambatte's DMG-08 WRAM capture");
        assert_eq!(
            common::hex_digest(&Sha256::digest(&bytes)),
            "7e61bddb1ad17637da2f761e334b3b56a87628824f29657c54a5a4cc0511533a"
        );
        // The dumper attempts all eight CGB banks. Only the first 8 KiB
        // map to distinct physical cells on its DMG-08 reference unit.
        bytes.truncate(0x2000);
        bytes
    })
}

fn execute_mode(
    rom: &Path,
    mode: Mode,
    model: Model,
    requirements: Option<ModeRequirements>,
) -> Result<Option<GambatteRun>, String> {
    let Some(requirements) = requirements else {
        return Ok(None);
    };

    let rom_data =
        fs::read(rom).map_err(|err| format!("failed to read {}: {err}", rom.display()))?;
    let cart = Cartridge::from_bytes(rom_data);
    let mut gb = GameBoy::new(model);
    if mode == Mode::Dmg {
        // Some probes read uninitialized memory. Use the same specimen's
        // power-on state for every DMG probe that compares its observations.
        gb.mmu.wram[..2]
            .as_flattened_mut()
            .copy_from_slice(dmg08_wram());
        // The DMG-08 reference unit samples the written BGP on the write
        // dot. AGE's photographed DMG-C instead samples the bitwise OR.
        gb.mmu
            .ppu
            .set_dmg_bgp_write_sample(DmgBgpWriteSample::Written);
        // The upstream runner presents DMG shades 0–3 as exact grayscale
        // levels. The frontend's green display palette merges two levels
        // under a luminance conversion.
        gb.mmu
            .ppu
            .set_dmg_palette([0xffffff, 0xaaaaaa, 0x555555, 0]);
    }
    gb.mmu.load_cart(cart);

    // Attach before execution, then drain once per frame to avoid overruns.
    // Upstream checks the final frame's stereo audio, not startup transients.
    let consumer = requirements
        .needs_audio
        .then(|| gb.mmu.apu.enable_output(44_100));
    let mut audio = requirements.needs_audio.then(Vec::new);
    let mut frames = 0u32;
    let mut frame = if requirements.needs_frame {
        Some(vec![0u32; GB_WIDTH * GB_HEIGHT])
    } else {
        None
    };
    let start_cycles = gb.cpu.cycles;
    while frames < TARGET_FRAMES && gb.cpu.cycles - start_cycles <= MAX_CYCLES {
        gb.cpu.step(&mut gb.mmu);
        if gb.mmu.ppu.frame_ready() {
            if let Some(buffer) = frame.as_mut() {
                buffer.copy_from_slice(gb.mmu.ppu.framebuffer());
            }
            if let (Some(consumer), Some(samples)) = (&consumer, &mut audio) {
                samples.clear();
                while let Some((left, right)) = consumer.pop_stereo() {
                    samples.push((left, right));
                }
            }
            gb.mmu.ppu.clear_frame_flag();
            frames += 1;
            if frames >= MAX_FRAMES {
                break;
            }
        }
    }

    if frames < TARGET_FRAMES {
        return Err(format!(
            "{}: {:?} mode rendered only {frames} frames before hitting the cycle limit",
            rom.display(),
            mode
        ));
    }

    Ok(Some(GambatteRun { frame, audio }))
}

fn expectation_tail<'a>(stem: &'a str, out_str: &str) -> Result<&'a str, String> {
    stem.find(out_str)
        .map(|pos| &stem[pos + out_str.len()..])
        .ok_or_else(|| format!("expected substring {out_str} in {stem}"))
}

fn verify_result(run: &GambatteRun, stem: &str, out_str: &str, mode: Mode) -> Result<(), String> {
    let tail = expectation_tail(stem, out_str)?;

    if tail.starts_with("audio0") {
        let audio = run
            .audio
            .as_ref()
            .ok_or_else(|| format!("{stem}: {:?} mode did not collect audio data", mode))?;
        if !is_silent(audio)? {
            return Err(format!("{stem}: expected silence in {:?} mode", mode));
        }
    } else if tail.starts_with("audio1") {
        let audio = run
            .audio
            .as_ref()
            .ok_or_else(|| format!("{stem}: {:?} mode did not collect audio data", mode))?;
        if is_silent(audio)? {
            return Err(format!("{stem}: expected audio output in {:?} mode", mode));
        }
    } else {
        let frame = run
            .frame
            .as_ref()
            .ok_or_else(|| format!("{stem}: {:?} mode did not collect framebuffer data", mode))?;
        let digits = tail.bytes().take_while(u8::is_ascii_hexdigit).count();
        let expected = &tail[..digits];
        let actual = read_hex_tiles(frame, digits, mode)?;
        if expected.is_empty() || !actual.eq_ignore_ascii_case(expected) {
            return Err(format!(
                "{stem}: framebuffer mismatch for {mode:?} mode (expected {expected}, got {actual})"
            ));
        }
    }

    Ok(())
}

fn verify_png(run: &GambatteRun, stem: &str, png_path: &Path, mode: Mode) -> Result<(), String> {
    let frame = run
        .frame
        .as_ref()
        .ok_or_else(|| format!("{stem}: {:?} mode did not collect framebuffer data", mode))?;
    let (width, height, expected) = common::load_png_rgb(png_path);
    if width as usize != GB_WIDTH {
        return Err(format!("unexpected PNG width for {stem}"));
    }
    if height as usize != GB_HEIGHT {
        return Err(format!("unexpected PNG height for {stem}"));
    }

    for (idx, pixel) in expected.iter().enumerate() {
        let expected_pixel = normalize_pixel(pixel, mode);
        let actual = normalize_color(frame[idx], mode);
        if actual != expected_pixel {
            return Err(format!(
                "{stem}: pixel mismatch at index {idx} for {:?} mode (expected {:02X?}, got {:02X?})",
                mode, expected_pixel, actual
            ));
        }
    }
    Ok(())
}

// The Gambatte ROM's lprint_copytiles copies these 16 two-plane tiles to VRAM.
// https://github.com/pokemon-speedrunning/gambatte-core/blob/5a41a68c25402421fb1983ddadc9faf2418ddb0f/test/hwtests/div/start_inc_1_dmg08_outAB.asm
fn hex_font() -> Result<&'static [u8; 256], String> {
    static FONT: OnceLock<Result<[u8; 256], String>> = OnceLock::new();
    FONT.get_or_init(|| {
        let path = common::rom_path("gambatte/div/start_inc_1_dmg08_outAB.gb");
        let rom = fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        rom.get(0x7a00..0x7b00)
            .and_then(|tiles| tiles.try_into().ok())
            .ok_or_else(|| format!("missing hex font in {}", path.display()))
    })
    .as_ref()
    .map_err(Clone::clone)
}

fn screen_tile(frame: &[u32], column: usize, mode: Mode) -> Option<[u8; 16]> {
    if column >= GB_WIDTH / 8 {
        return None;
    }
    let mut tile = [0u8; 16];
    for (y, planes) in tile.as_chunks_mut::<2>().0.iter_mut().enumerate() {
        let start = y * GB_WIDTH + column * 8;
        let mut bits = 0u8;
        for &pixel in frame.get(start..start + 8)? {
            bits = (bits << 1)
                | match sanitize_color(pixel, mode) {
                    0 => 1,
                    0xf8f8f8 => 0,
                    _ => return None,
                };
        }
        planes.fill(bits);
    }
    Some(tile)
}

fn read_hex_tiles(frame: &[u32], digits: usize, mode: Mode) -> Result<String, String> {
    let font = hex_font()?;
    Ok((0..digits)
        .map(|column| {
            screen_tile(frame, column, mode)
                .and_then(|tile| {
                    font.as_chunks::<16>()
                        .0
                        .iter()
                        .position(|glyph| *glyph == tile)
                })
                .map_or('?', |n| b"0123456789ABCDEF"[n] as char)
        })
        .collect())
}

fn sanitize_color(color: u32, mode: Mode) -> u32 {
    match mode {
        Mode::Cgb => color & 0x00F8F8F8,
        Mode::Dmg => {
            if color & 0xff >= 128 {
                0x00F8F8F8
            } else {
                0x000000
            }
        }
    }
}

fn normalize_pixel(pixel: &[u8; 3], mode: Mode) -> [u8; 3] {
    match mode {
        Mode::Cgb => {
            let r = pixel[0] & 0xF8;
            let g = pixel[1] & 0xF8;
            let b = pixel[2] & 0xF8;
            [r, g, b]
        }
        Mode::Dmg => *pixel,
    }
}

fn normalize_color(color: u32, mode: Mode) -> [u8; 3] {
    match mode {
        Mode::Cgb => cgb_png_color(color),
        Mode::Dmg => [(color >> 16) as u8, (color >> 8) as u8, color as u8],
    }
}
