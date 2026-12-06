//! GBMicrotest from the pinned c-sp bundle, using HRAM and source-audited probe results.
//! Upstream verifies DMG hardware; the DMG-CPU-08 board may carry revision B or C.
use crate::common;
use vibe_emu_core::debug::Region;
mod probes;

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use libtest_mimic::{Failed, Trial};
use vibe_emu_core::{
    cartridge::Cartridge,
    gameboy::GameBoy,
    hardware::{DmgRevision, Model},
};

// Most cases finish within two frames. is_if_set_during_ime0 needs ~380 ms.
const MAX_CYCLES: u64 = 2_000_000;

fn check_rom_version(path: &Path, rom: &[u8]) -> Result<(), String> {
    let trailing_nops = match path.file_name().and_then(|name| name.to_str()) {
        Some("line_153_lyc_a.gb") => 0,
        Some("line_153_lyc_b.gb") => 1,
        Some("line_153_lyc_c.gb") => 2,
        _ => return Ok(()),
    };
    // Upstream PR #2 rebuilds these ROMs because the old assembler omitted
    // +105/+106/+107 from long_delay. The pinned c-sp v7.0 bundle already
    // matches commit 5b1a6a34989ca0527d5385e2000e22344264b4bf byte for byte.
    // https://github.com/aappleby/gbmicrotest/pull/2
    // The corrected delay loads BC=$0C58, loops, then adds 0/1/2 NOPs:
    // 9 + 6 * ($0C58 - $100) + NOPs = 152 * 114 + 105/106/107 M-cycles.
    let mut delay = vec![0xaf, 0x01, 0x58, 0x0c, 0x0b, 0xb8, 0x20, 0xfc];
    delay.resize(delay.len() + trailing_nops, 0);
    delay.extend_from_slice(&[0x3e, 153, 0xe0, 0x45]); // following LYC write
    if rom.get(0x162..0x162 + delay.len()) != Some(delay.as_slice()) {
        return Err("incorrect line-153 delay: use the rebuilt ROM from GBMicrotest PR #2".into());
    }
    Ok(())
}

fn run_case(path: &Path, revision: DmgRevision) -> Result<(), String> {
    let rom = fs::read(path).map_err(|err| err.to_string())?;
    check_rom_version(path, &rom)?;
    let name = path.file_name().unwrap().to_str().unwrap();
    if probes::handles(name) {
        return probes::run(name, rom, revision);
    }
    let mut gb = GameBoy::new(Model::Dmg(revision));
    gb.load_cart(Cartridge::from_bytes(rom));
    while gb.elapsed_dots() < MAX_CYCLES {
        // Observe the result-store instruction, rather than accepting an
        // uninitialized HRAM byte or bytes copied there as DMA test code.
        // Both macros.inc:test_end2 and the MBC tests use LDH [$82],A.
        let result_store = !gb.inspect().cpu().halted
            && !gb.inspect().cpu().stopped
            && gb.inspect().peek(gb.inspect().cpu().pc) == 0xe0
            && gb.inspect().peek(gb.inspect().cpu().pc.wrapping_add(1)) == 0x82
            && matches!(gb.inspect().cpu().a, 1 | 0xff);
        gb.step();
        if result_store {
            // Only FF82 is authoritative: some failures intentionally store
            // identical actual/expected bytes in FF80 and FF81.
            return match gb.inspect().region(Region::HighRam).unwrap()[2] {
                1 => Ok(()),
                0xff => Err(format!(
                    "reported failure: actual={:02X}, expected={:02X}, PC={:04X}, cycles={}",
                    gb.inspect().region(Region::HighRam).unwrap()[0],
                    gb.inspect().region(Region::HighRam).unwrap()[1],
                    gb.inspect().cpu().pc,
                    gb.elapsed_dots()
                )),
                value => Err(format!("result store did not complete: FF82={value:02X}")),
            };
        }
        if gb.inspect().cpu().stopped || gb.inspect().cpu().faulted {
            return Err(format!(
                "CPU {} at PC={:04X}",
                if gb.inspect().cpu().stopped {
                    "stopped"
                } else {
                    "faulted"
                },
                gb.inspect().cpu().pc
            ));
        }
    }
    Err(format!(
        "no completion after {MAX_CYCLES} cycles: PC={:04X}, HRAM={:02X?}",
        gb.inspect().cpu().pc,
        &gb.inspect().region(Region::HighRam).unwrap()[..3]
    ))
}

pub fn trials() -> Vec<libtest_mimic::Trial> {
    let root = common::rom_path("gbmicrotest");
    let ignored: BTreeSet<_> = include_str!("ignored.txt")
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| line.split_once(" # ").expect("ignore needs a reason").0)
        .collect();
    let mut names = BTreeSet::new();
    let mut trials = Vec::new();
    for entry in fs::read_dir(root).expect("cannot read GBMicrotest ROM directory") {
        let path = entry.expect("cannot read GBMicrotest ROM entry").path();
        if !path.extension().is_some_and(|ext| ext == "gb") {
            continue;
        }
        let name = path.file_name().unwrap().to_str().unwrap().to_owned();
        assert!(
            names.insert(name.clone()),
            "duplicate GBMicrotest case {name}"
        );
        let ignore = ignored.contains(name.as_str());
        trials.push(
            Trial::test(format!("gbmicrotest::{name}"), move || {
                for revision in [DmgRevision::RevB, DmgRevision::RevC] {
                    run_case(&path, revision)
                        .map_err(|e| Failed::from(format!("{revision:?}: {e}")))?;
                }
                Ok(())
            })
            .with_ignored_flag(ignore),
        );
    }
    assert!(!trials.is_empty(), "no GBMicrotest ROMs found");
    for name in ignored {
        assert!(
            names.contains(name),
            "stale GBMicrotest ignore entry: {name}"
        );
    }
    trials.sort_by(|a, b| a.name().cmp(b.name()));
    trials
}
