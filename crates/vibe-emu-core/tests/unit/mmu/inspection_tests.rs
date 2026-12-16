use super::*;
use crate::watchpoints::Watchpoint;

#[test]
fn memory_dispatch_preserves_full_bus_reads_and_observation_state() {
    for model in [Model::default(), Model::Cgb(CgbRevision::RevE)] {
        for boot in [false, true] {
            for dma_source in [None, Some(0x0000), Some(0xc000)] {
                let make = || {
                    let mut mmu = Mmu::new(model);
                    let mut rom = vec![0; 0x20000];
                    for (i, byte) in rom.iter_mut().enumerate() {
                        *byte = (i as u8).wrapping_mul(17) ^ (i >> 14) as u8;
                    }
                    rom[0x143] = if model.is_cgb() { 0x80 } else { 0 };
                    rom[0x147] = 3;
                    rom[0x148] = 2;
                    rom[0x149] = 3;
                    mmu.load_cart(Cartridge::from_bytes(rom));
                    mmu.write_byte(0x0000, 0x0a);
                    mmu.write_byte(0x2000, 3);
                    mmu.write_byte(0xff70, 5);
                    for (bank, bytes) in mmu.wram.iter_mut().enumerate() {
                        for (offset, byte) in bytes.iter_mut().enumerate() {
                            *byte = (offset as u8).wrapping_mul(29) ^ (bank as u8 * 17);
                        }
                    }
                    for (offset, byte) in mmu.hram.iter_mut().enumerate() {
                        *byte = (offset as u8).wrapping_mul(11);
                    }
                    if boot {
                        mmu.load_boot_rom(vec![0xa5; 0x900]);
                    }
                    if let Some(source) = dma_source {
                        mmu.write_byte(0xff46, (source >> 8) as u8);
                        mmu.dma_step(24);
                    }
                    mmu.last_cpu_pc = Some(0x4567);
                    mmu.watchpoints.set_watchpoints(vec![Watchpoint {
                        id: 7,
                        enabled: true,
                        range: 0..=u16::MAX,
                        on_read: true,
                        on_write: false,
                        on_execute: false,
                        on_jump: false,
                        value_match: None,
                        message: None,
                    }]);
                    mmu
                };
                let mut fast = make();
                let mut reference = make();
                for addr in 0..=u16::MAX {
                    assert_eq!(
                        fast.read_byte(addr),
                        reference.read_byte_observed(addr, OamBugAccess::Read),
                        "{model:?}, boot={boot}, DMA={dma_source:?}, address={addr:04x}"
                    );
                    assert_eq!(
                        (fast.data_bus, fast.main_bus),
                        (reference.data_bus, reference.main_bus)
                    );
                    assert_eq!(
                        fast.watchpoints.take_hit(),
                        reference.watchpoints.take_hit()
                    );
                }
                // Include mapper/bus latches and side effects of every I/O
                // read, not just the values returned by the dispatchers.
                assert!(
                    serde_json::to_value(&fast).unwrap()
                        == serde_json::to_value(&reference).unwrap()
                );
            }
        }
    }
}

#[test]
fn inspection_preserves_bus_oam_palette_dma_and_watchpoint_state() {
    for model in [
        Model::default(),
        Model::Cgb(CgbRevision::RevE),
        Model::Mgb,
        Model::Sgb,
        Model::Sgb2,
        Model::Agb0,
        Model::Agb,
    ] {
        let mut mmu = Mmu::new(model);
        let mut rom = vec![0; 0x8000];
        rom[0x143] = 0x80;
        rom[0x147] = 0x10; // MBC3 + RTC + SRAM.
        rom[0x149] = 3;
        mmu.load_cart(Cartridge::from_bytes(rom));
        mmu.write_byte(0x0000, 0x0A);
        mmu.write_byte(0xA000, 0x42);
        mmu.write_byte(0xFF40, 0);
        mmu.write_byte(0xFF68, 0x80);
        mmu.write_byte(0xFF69, 0x25);
        mmu.write_byte(0xFF68, 0x80);
        mmu.write_byte(0xFF6A, 0x80);
        mmu.write_byte(0xFF6B, 0x37);
        mmu.write_byte(0xFF6A, 0x80);
        for (index, byte) in mmu.ppu.oam.iter_mut().enumerate() {
            *byte = index as u8;
        }
        mmu.ppu.vram[0][0] = 0x67;
        mmu.write_byte(0xFF40, 0x91);
        mmu.ppu.step(24, &mut mmu.if_reg);
        mmu.pending_ppu_dots = 4;
        mmu.dma_cycles = 640;
        mmu.dma_source = 0;
        mmu.watchpoints.set_watchpoints(vec![Watchpoint {
            id: 1,
            enabled: true,
            range: 0..=0xFFFF,
            on_read: true,
            on_write: false,
            on_execute: false,
            on_jump: false,
            value_match: None,
            message: None,
        }]);
        // Peeking must preserve the last CPU cycle on the SGB2 connector.
        let connector_pins = |mmu: &Mmu| mmu.last_sgb2_bus_cycle().and_then(|c| c.pins_at(5));
        let pins_before_inspection = connector_pins(&mmu);
        assert_eq!(pins_before_inspection.is_some(), model == Model::Sgb2);
        let buses = (mmu.data_bus, mmu.main_bus);
        let oam = mmu.ppu.oam;
        // Inspection may populate the derived ROM mapping cache.
        mmu.peek_byte(0);
        let cart = format!("{:?}", mmu.cart);
        let palette_indices = (mmu.peek_byte(0xFF68), mmu.peek_byte(0xFF6A));
        let audio = mmu.apu.debug_state();
        for addr in 0..=u16::MAX {
            mmu.peek_byte(addr);
        }
        assert_eq!(mmu.peek_byte(0x8000), 0x67);
        assert_eq!(mmu.peek_byte(0xFE01), 1);
        assert_eq!(mmu.peek_byte(0xA000), 0x42);
        assert_eq!((mmu.data_bus, mmu.main_bus), buses);
        assert_eq!(connector_pins(&mmu), pins_before_inspection);
        assert_eq!(mmu.ppu.oam, oam);
        assert!(format!("{:?}", mmu.cart) == cart, "cartridge state changed");
        assert_eq!(mmu.pending_ppu_dots, 4);
        assert_eq!(mmu.dma_cycles, 640);
        assert_eq!(
            (mmu.peek_byte(0xFF68), mmu.peek_byte(0xFF6A)),
            palette_indices
        );
        assert_eq!(mmu.apu.debug_state(), audio);
        assert!(mmu.watchpoints.take_hit().is_none());

        mmu.read_byte(0xC000);
        assert!(mmu.last_sgb2_bus_cycle().is_none()); // DMA owns this cycle.
        assert_eq!(mmu.watchpoints.take_hit().unwrap().addr, 0xC000);
        mmu.peek_byte(0xC001);
        mmu.read_byte(0xC002);
        mmu.peek_byte(0xC003);
        assert_eq!(mmu.watchpoints.take_hit().unwrap().addr, 0xC002);
    }
}

#[test]
fn inspection_keeps_boot_overlay_and_selected_ram_banks() {
    let mut mmu = Mmu::new_power_on(Model::Cgb(CgbRevision::RevE));
    let mut rom = vec![0x55; 0x10000];
    rom[0x147] = 0x03; // MBC1 + SRAM.
    rom[0x149] = 3;
    mmu.load_cart(Cartridge::from_bytes(rom));
    mmu.load_boot_rom(vec![0xAA; 0x900]);
    assert_eq!(mmu.peek_byte(0), 0xAA);
    assert_eq!(mmu.peek_byte(0x100), 0x55);
    assert_eq!(mmu.peek_byte(0x200), 0xAA);
    assert_eq!(mmu.peek_byte(0x900), 0x55);
    mmu.write_byte(0x0000, 0x0A);
    mmu.write_byte(0x6000, 1);
    mmu.write_byte(0x4000, 2);
    mmu.write_byte(0xA000, 0x72);
    mmu.write_byte(0x4000, 1);
    mmu.write_byte(0xA000, 0x31);
    assert_eq!(mmu.peek_byte(0xA000), 0x31);
    mmu.write_byte(0x4000, 2);
    assert_eq!(mmu.peek_byte(0xA000), 0x72);
    mmu.write_byte(0x0000, 0);
    assert_eq!(mmu.peek_byte(0xA000), 0xFF);
}

#[test]
fn joypad_irq_observes_falling_pin_levels_on_key_and_row_changes() {
    let mut mmu = Mmu::new(Model::default());
    let pins = |row: u8, keys: u8| {
        let directions = if row & 0x10 == 0 { keys & 15 } else { 15 };
        let actions = if row & 0x20 == 0 { keys >> 4 } else { 15 };
        directions & actions
    };
    for keys in 0..=255 {
        for row in [0, 0x10, 0x20, 0x30] {
            for next_row in [0, 0x10, 0x20, 0x30] {
                mmu.input.set_state(keys);
                mmu.write_byte(0xff00, row);
                mmu.if_reg = 1;
                mmu.write_byte(0xff00, next_row);
                let old = pins(row, keys);
                let new = pins(next_row, keys);
                assert_eq!(mmu.read_byte(0xff00), 0xc0 | next_row | new);
                assert_eq!(mmu.if_reg, 1 | if old & !new != 0 { 16 } else { 0 });
                for bit in 0..8 {
                    mmu.input.set_state(keys);
                    mmu.if_reg = 4;
                    let next = keys ^ (1 << bit);
                    mmu.input.update_state(next, &mut mmu.if_reg);
                    assert_eq!(
                        mmu.if_reg,
                        4 | if new & !pins(next_row, next) != 0 {
                            16
                        } else {
                            0
                        }
                    );
                }
            }
        }
    }
}

#[test]
fn idu_read_corrupts_the_scanned_oam_row_at_every_cpu_address() {
    let initial = std::array::from_fn(|i| (i as u8).wrapping_mul(37) ^ ((i * i) >> 3) as u8);
    for model in [Model::default(), Model::Cgb(CgbRevision::RevE)] {
        let mut mmu = Mmu::new(model);
        mmu.write_byte(0xff40, 0x91);
        mmu.ppu.skip_startup_for_test();
        for row in 1..=20 {
            let mut expected = initial;
            if !model.is_cgb() && row < 20 {
                for lane in 0..8 {
                    let i = row * 8 + lane;
                    let previous = initial[i - 8];
                    let value = match (lane < 2, (4..19).contains(&row)) {
                        (false, _) => previous,
                        (true, false) => previous | (initial[i] & initial[i - 4]),
                        (true, true) => {
                            let (a, c, d) = (initial[i - 16], initial[i], initial[i - 4]);
                            (previous & (a | c | d)) | (a & c & d)
                        }
                    };
                    expected[i] = value;
                    if (4..19).contains(&row) {
                        expected[i - 8] = value;
                        expected[i - 16] = value;
                    }
                }
            }
            for addr in 0xfe00..=0xfeff {
                mmu.ppu.oam = initial;
                mmu.read_byte_with_idu(addr);
                assert_eq!(mmu.ppu.oam, expected, "{model:?}, row {row}, {addr:04x}");
            }
            mmu.ppu.step(4, &mut mmu.if_reg);
        }
    }
}

#[test]
fn oam_dma_high_source_pages_follow_the_model_bus_wiring() {
    for model in [Model::default(), Model::Cgb(CgbRevision::RevE)] {
        let mut mmu = Mmu::new(model);
        mmu.write_byte(0xff40, 0);
        for page in [0xde_u8, 0xdf, 0xfe, 0xff] {
            for seed in [0x00, 0x42, 0xff] {
                let data: [u8; 160] = std::array::from_fn(|i| (i as u8).wrapping_mul(13) ^ seed);
                let base = u16::from(page & !0x20) << 8;
                for (index, &byte) in data.iter().enumerate() {
                    mmu.write_byte(base + index as u16, byte);
                }
                mmu.ppu.oam.fill(0x55);
                mmu.write_byte(0xff46, page);
                mmu.dma_step(648);
                let expected = if model.is_cgb() && page >= 0xe0 {
                    [0xff; 160]
                } else {
                    data
                };
                assert_eq!(mmu.ppu.oam, expected, "{model:?}, page {page:02x}");
            }
        }
    }
}

#[test]
fn power_on_wram_tracks_cell_polarity_without_excluding_byte_values() {
    for model in [
        Model::default(),
        Model::Cgb(CgbRevision::RevB),
        Model::Cgb(CgbRevision::RevE),
    ] {
        let a = Mmu::new_power_on(model);
        let b = Mmu::new_power_on(model);
        assert_eq!(a.wram, b.wram);
        let banks = if model.is_cgb() { 8 } else { 2 };
        for bytes in &a.wram[..banks] {
            assert!(bytes.contains(&0) && bytes.contains(&0xff));
            if model == Model::Cgb(CgbRevision::RevE) {
                assert!(bytes.iter().filter(|&&v| v != 0 && v != 0xff).count() > 3900);
                continue;
            }
            let mut differing = [0u32; 4];
            for (addr, &byte) in bytes.iter().enumerate() {
                let stripe = if model.is_cgb() { 8 } else { 256 };
                let group = usize::from(addr & stripe != 0) + 2 * usize::from(addr & 2048 != 0);
                let high = if model.is_cgb() {
                    matches!(group, 0 | 3)
                } else {
                    matches!(group, 1 | 2)
                };
                differing[group] += if high { !byte } else { byte }.count_ones();
            }
            // A physical bank has 8192 bits per address group. Across these
            // groups, 0.2%–6% differ in Gambatte's DMG08 and CGB captures.
            assert!(differing.iter().all(|&n| (8..600).contains(&n)));
        }
    }
}

#[test]
fn edits_apply_device_semantics_and_preserve_cpu_bus_and_pending_hit() {
    let mut mmu = Mmu::new(Model::Sgb2);
    let mut rom = vec![0; 0x8000];
    rom[0x147] = 3;
    rom[0x149] = 3;
    mmu.load_cart(Cartridge::from_bytes(rom));
    mmu.write_byte(0, 0x0a);
    mmu.timer.div = 0xbeef;
    mmu.watchpoints.set_watchpoints(vec![Watchpoint {
        id: 1,
        enabled: true,
        range: 0..=u16::MAX,
        on_read: false,
        on_write: true,
        on_execute: false,
        on_jump: false,
        value_match: None,
        message: None,
    }]);
    mmu.write_byte(0xc000, 0xab);
    let latches = (
        mmu.data_bus,
        mmu.main_bus,
        mmu.last_sgb2_bus_cycle().and_then(|cycle| cycle.pins_at(5)),
    );
    mmu.debug_write_byte(0xa012, 0x34).unwrap();
    assert_eq!(mmu.peek_byte(0xa012), 0x34);
    assert_eq!(mmu.watchpoints.take_hit().unwrap().addr, 0xc000);
    mmu.debug_write_byte(0xff04, 0x56).unwrap();
    assert_eq!(mmu.timer.div, 0);
    assert!(mmu.watchpoints.take_hit().is_none());
    assert_eq!(
        (
            mmu.data_bus,
            mmu.main_bus,
            mmu.last_sgb2_bus_cycle().and_then(|cycle| cycle.pins_at(5))
        ),
        latches
    );
}

#[test]
fn native_dma_selects_first_word_before_writing_oam() {
    for model in [Model::Cgb(CgbRevision::RevB), Model::Agb] {
        let mut mmu = Mmu::new(model);
        mmu.ppu.oam[0] = 0x25;
        mmu.write_byte(0xc000, 0x75);
        mmu.write_byte(0xff46, 0xc0);
        mmu.dma_step(6);
        assert_eq!(mmu.ppu.oam_dma_current_dest, 0xa1);
        mmu.dma_step(1);
        assert_eq!(mmu.ppu.oam_dma_current_dest, 0);
        assert_eq!(mmu.ppu.oam[0], 0x25);
        mmu.dma_step(1);
        assert_eq!(mmu.ppu.oam_dma_current_dest, 1);
        assert_eq!(mmu.ppu.oam[0], 0x75);
        mmu.write_byte(0xff46, 0xc1);
        mmu.dma_step(7);
        assert_eq!(mmu.ppu.oam_dma_current_dest, 2);
        mmu.dma_step(1);
        assert_eq!(mmu.ppu.oam_dma_current_dest, 1);
    }
}

#[test]
fn oam_dma_handoff_only_between_normal_speed_writes() {
    for double in [false, true] {
        let mut mmu = Mmu::new(Model::Cgb(CgbRevision::RevD));
        mmu.key1 = if double { 0x80 } else { 0 };
        mmu.write_byte(0xff46, 0xc0);
        let period = if double { 2 } else { 4 };
        mmu.dma_step(period * 2 - 1);
        assert!(!mmu.ppu.oam_dma_write_handoff);
        for byte in 0..160 {
            for phase in 0..period {
                mmu.dma_step(1);
                assert_eq!(
                    mmu.ppu.oam_dma_write_handoff,
                    !double && ((phase == 3 && byte < 159) || (phase == 0 && byte > 0)),
                    "double={double} byte={byte} phase={phase}"
                );
            }
        }
        mmu.dma_step(1);
        assert!(!mmu.ppu.oam_dma_write_handoff);
    }
}
