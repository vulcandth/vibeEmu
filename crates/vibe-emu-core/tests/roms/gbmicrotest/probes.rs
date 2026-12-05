//! Source-specific adapters for ROMs predating the FF80..FF82 protocol.
//! None of these ROMs reads joypad input. See ../../gbmicrotest_probes.md.
use sha2::{Digest, Sha256};
use vibe_emu_core::debug::Region;
use vibe_emu_core::{
    cartridge::Cartridge,
    gameboy::GameBoy,
    hardware::{DmgRevision, Model},
};

pub fn handles(name: &str) -> bool {
    vram_result(name).is_some()
        || frame_digest(name, DmgRevision::RevB).is_some()
        || matches!(
            name,
            "001-vram_unlocked.gb"
                | "007-lcd_on_stat.gb"
                | "400-dma.gb"
                | "audio_testbench.gb"
                | "cpu_bus_1.gb"
                | "dma_basic.gb"
                | "flood_vram.gb"
                | "poweron.gb"
                | "toggle_lcdc.gb"
                | "wave_write_to_0xC003.gb"
        )
}

fn vram_result(name: &str) -> Option<u8> {
    Some(match name {
        "000-oam_lock.gb" | "mode2_stat_int_to_oam_unlock.gb" => 0xff,
        "000-write_to_x8000.gb"
        | "004-tima_boot_phase.gb"
        | "004-tima_cycle_timer.gb"
        | "ppu_spritex_vs_scx.gb" => 0x55,
        "002-vram_locked.gb" => 0x84,
        "500-scx-timing.gb" | "minimal.gb" => 0x49,
        "lcdon_write_timing.gb" | "ly_while_lcd_off.gb" => 0,
        _ => return None,
    })
}

fn frame_digest(name: &str, revision: DmgRevision) -> Option<&'static str> {
    Some(match name {
        "800-ppu-latch-scx.gb" => {
            "b6e13d2d7183c9f2d16c3115cb0b502fbe1184bc8c1856659f98c3145c3db55d"
        }
        "801-ppu-latch-scy.gb" => {
            "425e35e9a514f297561bbec5366c6af6a333d9946ba6f4a9b53338409c99efa9"
        }
        "802-ppu-latch-tileselect.gb" => {
            "a110b3f320f9823df84ac4d33a520b9403dc102e7967983e1bc085c4b679d395"
        }
        "803-ppu-latch-bgdisplay.gb" if revision == DmgRevision::RevC => {
            "ca3abb4c6cba4dc4202425c968180d9608ee37e9e629ed4b1eceded828720a11"
        }
        "803-ppu-latch-bgdisplay.gb" => {
            "eba58964cd642faee5cf2a050fa3fe5c1259085b7de8b9e2ee888940c64fec38"
        }
        "oam_sprite_trashing.gb" => {
            "bbe3016016c6f99aeff3b2697631c3e5993b89b6fe4041318b651af5bd360a2d"
        }
        "ppu_scx_vs_bgp.gb" => "a2da4a6d4b7704be9c03d09181bd697f08d00525c744b7f1cc8d64b536499e10",
        "ppu_sprite_testbench.gb" => {
            "59535865ce3e4179101661a1ba1e3416efe759545f62f4adf85316ce9b94e78b"
        }
        // GateBoy DMG-B capture and the DMG-blob comparator edge. See gbmicrotest_probes.md.
        "ppu_win_vs_wx.gb" if revision == DmgRevision::RevC => {
            "d41e866d6d21831987a880b31a8ce8152ab81197b6115a2268d659516e291524"
        }
        "ppu_win_vs_wx.gb" => "de79c196e453c97d9615e1112ee074cde21b338fbcaed8192c887a0a1f19e716",
        "ppu_wx_early.gb" => "89d5e16a8afb5a55ea57544f6043df9dff0b46b25dffd1cad17209113020d2e9",
        _ => return None,
    })
}

fn compare_digest(name: &str, actual: String, expected: &str) -> Result<(), String> {
    if actual != expected {
        return Err(format!("{name}: expected SHA-256 {expected}, got {actual}"));
    }
    Ok(())
}

fn equal_bytes(label: &str, actual: &[u8], expected: &[u8]) -> Result<(), String> {
    if actual.len() != expected.len() {
        return Err(format!("{label}: length mismatch"));
    }
    if let Some((i, (a, e))) = actual
        .iter()
        .zip(expected)
        .enumerate()
        .find(|(_, (a, e))| a != e)
    {
        return Err(format!("{label}[{i:#x}]: actual={a:02X}, expected={e:02X}"));
    }
    Ok(())
}

pub fn run(name: &str, rom: Vec<u8>, revision: DmgRevision) -> Result<(), String> {
    let dma_rom_source = rom[0x200..0x2a0].to_vec();
    let mut gb = GameBoy::new(Model::Dmg(revision));
    gb.load_cart(Cartridge::from_bytes(rom));
    gb.set_dmg_palette([0xffffff, 0xaaaaaa, 0x555555, 0]);
    let expected_byte = vram_result(name);
    let mut frames = 0;
    let mut noise_levels = 0u16;
    while gb.elapsed_dots() < super::MAX_CYCLES {
        let pc = gb.inspect().cpu().pc;
        // These ROMs hold their result in A and display it with an endless
        // LD [$8000],A / JR loop. In particular the sprite/scroll sweep uses
        // separate $55 success and $FF failure loops, not HRAM status bytes.
        let display_result = expected_byte.is_some()
            && !gb.inspect().cpu().halted
            && (0..5).map(|i| gb.inspect().peek(pc.wrapping_add(i))).eq([
                0xea,
                0x00,
                0x80,
                0x18,
                if name == "000-write_to_x8000.gb" {
                    0xf9
                } else {
                    0xfb
                },
            ]);
        let result = gb.inspect().cpu().a;
        let step = gb.step();
        if gb.inspect().cpu().faulted || gb.inspect().cpu().stopped {
            return Err(format!(
                "CPU fault/STOP at PC={:04X}",
                gb.inspect().cpu().pc
            ));
        }
        if display_result {
            return equal_bytes("VRAM display result", &[result], &[expected_byte.unwrap()]);
        }
        if name == "audio_testbench.gb" && gb.inspect().cpu().pc == 0x178 {
            noise_levels |= 1 << gb.inspect().pcm_samples()[3];
        }
        if step.frames != 0 {
            frames += 1;
            if expected_byte.is_none() && frames == 6 {
                break;
            }
        }
    }
    if frames < 6 || expected_byte.is_some() {
        return Err(format!(
            "probe did not reach its observation point: PC={:04X}",
            gb.inspect().cpu().pc
        ));
    }
    if let Some(expected) = frame_digest(name, revision) {
        return compare_digest(
            name,
            super::common::frame_digest(gb.inspect().lcd_pixels()),
            expected,
        );
    }
    match name {
        "001-vram_unlocked.gb" => equal_bytes(
            "VRAM after OAM ISR",
            &gb.inspect().region(Region::VideoRam(0)).unwrap()[..1],
            &[0x55],
        ),
        "007-lcd_on_stat.gb" => {
            if gb.inspect().cpu().pc != 0x4d {
                return Err("LCD reset ISR did not finish".into());
            }
            equal_bytes(
                "LY sampled after LCD restart",
                &[
                    gb.inspect().cpu().a,
                    gb.inspect().region(Region::VideoRam(0)).unwrap()[0],
                ],
                &[0, 0],
            )
        }
        "400-dma.gb" => equal_bytes(
            "ROM DMA",
            &gb.inspect().region(Region::Oam).unwrap(),
            &dma_rom_source,
        ),
        "dma_basic.gb" => compare_digest(
            name,
            super::common::hex_digest(&Sha256::digest(gb.inspect().region(Region::Oam).unwrap())),
            "d33fb7f1a9c8c0e34bc8ba43d2833d084647ea93eada0150b70080027ab1059f",
        ),
        "flood_vram.gb" => compare_digest(
            name,
            super::common::hex_digest(&Sha256::digest(
                gb.inspect().region(Region::VideoRam(0)).unwrap(),
            )),
            "737750910df1899c831bdb0d90ab580a435e507fefa06372bd489655bdf29fc5",
        ),
        "cpu_bus_1.gb" => equal_bytes(
            "HRAM write loop",
            &gb.inspect().region(Region::HighRam).unwrap()[..1],
            &[0x55],
        ),
        "wave_write_to_0xC003.gb" => equal_bytes(
            "WRAM write loop",
            &gb.inspect().region(Region::WorkRam(0)).unwrap()[3..4],
            &[0x55],
        ),
        "poweron.gb" => equal_bytes(
            "NR10 read-mask display",
            &gb.inspect().region(Region::VideoRam(0)).unwrap()[..256],
            &[0x80; 256],
        ),
        "toggle_lcdc.gb" => {
            if gb.inspect().cpu().pc != 0x1a0 {
                return Err("LCDC toggle sequence did not finish".into());
            }
            equal_bytes(
                "LCD off state",
                &[
                    gb.inspect().peek(0xff40),
                    gb.inspect().peek(0xff44),
                    gb.inspect().video().mode,
                ],
                &[0, 0, 0],
            )
        }
        "audio_testbench.gb" => {
            let state = gb.inspect().audio();
            if !state.ch4_enabled
                || !state.ch4_dac_enabled
                || state.ch4_length_enable
                || noise_levels != 0x8001
            {
                return Err(format!(
                    "noise channel did not run: state={state:?}, levels={noise_levels:04X}"
                ));
            }
            equal_bytes(
                "noise setup",
                &[
                    gb.inspect().peek(0xff21),
                    gb.inspect().peek(0xff22),
                    gb.inspect().peek(0xff24),
                    gb.inspect().peek(0xff25),
                ],
                &[0xf0, 0x5f, 0x77, 0xff],
            )
        }
        _ => unreachable!("unregistered probe {name}"),
    }
}
