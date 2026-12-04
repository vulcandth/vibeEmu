use crate::common;

use vibe_emu_core::{
    cartridge::Cartridge,
    hardware::{CgbRevision, Model},
    mmu::Mmu,
};

#[test]
fn cgb_compatibility_locks_native_io_but_keeps_palette_indices() {
    for boot_rom in [false, true] {
        let model = Model::Cgb(CgbRevision::RevE);
        let mut mmu = if boot_rom {
            Mmu::new_power_on(model)
        } else {
            Mmu::new(model)
        };
        if boot_rom {
            mmu.load_boot_rom(vec![0; 0x900]);
        }
        mmu.load_cart(Cartridge::from_bytes(vec![0; 0x8000]));
        mmu.write_byte(0xFF40, 0);
        if boot_rom {
            mmu.write_byte(0xFF4C, 4);
            // The boot ROM selects compatibility mode before finishing the
            // palette upload. Data writes must still auto-increment here.
            mmu.write_byte(0xFF68, 0x80);
            mmu.write_byte(0xFF69, 0x12);
            assert_eq!(mmu.read_byte(0xFF68), 0xC1);
            mmu.write_byte(0xFF50, 1);
        }
        // KEY0 cannot unlock CGB functions after boot-ROM handoff.
        mmu.write_byte(0xFF4C, 0);
        for addr in [
            0xFF4D, 0xFF51, 0xFF52, 0xFF53, 0xFF54, 0xFF55, 0xFF56, 0xFF70, 0xFF74,
        ] {
            mmu.write_byte(addr, 0);
            assert_eq!(mmu.read_byte(addr), 0xFF, "register {addr:04X}");
        }
        mmu.write_byte(0xFF4F, 1);
        assert_eq!(mmu.read_byte(0xFF4F), 0xFE);
        for (index, data) in [(0xFF68, 0xFF69), (0xFF6A, 0xFF6B)] {
            mmu.write_byte(index, 0x80);
            mmu.write_byte(data, 0x34);
            assert_eq!(mmu.read_byte(index), 0xC0);
            assert_eq!(mmu.read_byte(data), 0xFF);
        }
        mmu.write_byte(0xFF02, 0);
        assert_eq!(mmu.read_byte(0xFF02), 0x7E);
        mmu.write_byte(0xFF02, 0x83);
        let mut interrupts = 0;
        mmu.serial.step(0, 128, false, &mut interrupts);
        assert_eq!(
            interrupts & 8,
            0,
            "compatibility mode has no fast serial clock"
        );
        assert_ne!(mmu.read_byte(0xFF02) & 0x80, 0);
        mmu.serial.step(128, 4096, false, &mut interrupts);
        assert_eq!(interrupts & 8, 8);
        assert_eq!(mmu.read_byte(0xFF02) & 0x80, 0);
    }
}

#[test]
fn cgb_ppu_bus_edges_distinguish_speed_revision_and_read_write_strobes() {
    for revision in [CgbRevision::RevB, CgbRevision::RevC, CgbRevision::RevE] {
        for double_speed in [false, true] {
            for scx in 0..8 {
                let mut mmu = Mmu::new(Model::Cgb(revision));
                mmu.write_byte(0xFF40, 0);
                mmu.key1 = if double_speed { 0x80 } else { 0 };
                mmu.write_byte(0xFF43, scx);
                mmu.ppu.vram[0][0] = 0x42;
                mmu.ppu.oam[0] = 0x24;
                mmu.write_byte(0xFF40, 0x91);

                mmu.ppu.step(80, &mut mmu.if_reg);
                assert_eq!(
                    mmu.read_byte(0x8000),
                    if double_speed { 0xFF } else { 0x42 }
                );
                mmu.ppu.step(1, &mut mmu.if_reg);
                assert_eq!(mmu.read_byte(0x8000), 0xFF);
                mmu.ppu.step(170 + u16::from(scx), &mut mmu.if_reg);

                // One dot before mode 0: normal-speed VRAM reads and OAM
                // writes are released, but CGB E keeps OAM reads blocked.
                assert_eq!(
                    mmu.read_byte(0x8000),
                    if double_speed { 0xFF } else { 0x42 }
                );
                let oam_read = !double_speed && revision != CgbRevision::RevE;
                assert_eq!(mmu.read_byte(0xFE00), if oam_read { 0x24 } else { 0xFF });
                mmu.write_byte(0xFE00, 0x55);
                assert_eq!(mmu.ppu.oam[0], if double_speed { 0x24 } else { 0x55 });
                mmu.ppu.step(1, &mut mmu.if_reg);
                assert_eq!(mmu.read_byte(0x8000), 0x42);
                assert_eq!(mmu.read_byte(0xFE00), mmu.ppu.oam[0]);

                mmu.ppu.step(200 - u16::from(scx), &mut mmu.if_reg);
                // Two dots before mode 2: writes lock on every revision;
                // double-speed reads remain available on B/C.
                let read_locked = !double_speed || revision == CgbRevision::RevE;
                assert_eq!(mmu.read_byte(0xFE00), if read_locked { 0xFF } else { 0x24 });
                let before = mmu.ppu.oam[0];
                mmu.write_byte(0xFE00, 0x99);
                assert_eq!(mmu.ppu.oam[0], before);
                mmu.ppu.step(2, &mut mmu.if_reg);
                assert_eq!(mmu.read_byte(0xFE00), 0xFF);
            }
        }
    }
}

#[test]
fn cgb_lcd_enable_speed_establishes_stat_and_ly_read_phase() {
    for started_double_speed in [false, true] {
        let mut mmu = Mmu::new(Model::Cgb(CgbRevision::RevE));
        mmu.write_byte(0xFF40, 0);
        mmu.key1 = if started_double_speed { 0x80 } else { 0 };
        mmu.write_byte(0xFF40, 0x91);
        // Observe the same physical PPU dots with a double-speed CPU. The
        // live speed-switch delay is covered by AGE's repeated-switch ROMs.
        mmu.key1 = 0x80;
        mmu.ppu.step(251, &mut mmu.if_reg);
        assert_eq!(
            mmu.read_byte(0xFF41) & 3,
            if started_double_speed { 3 } else { 0 }
        );
        mmu.ppu.step(203, &mut mmu.if_reg);
        for _ in 0..152 {
            mmu.ppu.step(456, &mut mmu.if_reg);
        }
        assert_eq!(mmu.ppu.ly(), 153);
        mmu.ppu.step(1, &mut mmu.if_reg);
        assert_eq!(mmu.read_byte(0xFF44), 153);
        mmu.ppu.step(1, &mut mmu.if_reg);
        assert_eq!(
            mmu.read_byte(0xFF44),
            if started_double_speed { 153 } else { 0 }
        );
        mmu.ppu.step(2, &mut mmu.if_reg);
        assert_eq!(mmu.read_byte(0xFF44), 0);
    }
}

#[test]
fn hdma_wait_loop_observes_idle_ff55() {
    let mut mmu = Mmu::new(Model::Cgb(CgbRevision::default()));
    // Ensure the LCD is considered enabled so HDMA enters H-Blank mode.
    mmu.write_byte(0xFF40, 0x80);

    // Populate the HDMA source region with a known pattern.
    for (i, byte) in (0xC000..0xC010).enumerate() {
        mmu.write_byte(byte, i as u8);
    }

    // Program source (0xC000) and destination (0x8000).
    mmu.write_byte(0xFF51, 0xC0);
    mmu.write_byte(0xFF52, 0x00);
    mmu.write_byte(0xFF53, 0x80);
    mmu.write_byte(0xFF54, 0x00);

    // Kick off a single 16-byte H-Blank DMA block (value 0 => 1 block).
    mmu.write_byte(0xFF55, 0x80);
    assert_ne!(
        mmu.read_byte(0xFF55),
        0xFF,
        "HDMA should report busy immediately after start"
    );

    // Deliver one H-Blank slot and ensure the transfer completes.
    mmu.hdma_hblank_transfer();
    mmu.gdma_step(9);

    // Hardware returns 0xFF after HDMA completes, which the legacy wait loop relies on.
    assert_eq!(mmu.read_byte(0xFF55), 0xFF);
}

#[test]
fn wram_echo_and_bank_switch() {
    let mut mmu = Mmu::new(Model::Cgb(CgbRevision::default()));
    mmu.write_byte(0xC000, 0xAA);
    assert_eq!(mmu.read_byte(0xC000), 0xAA);
    mmu.write_byte(0xE000, 0xBB);
    assert_eq!(mmu.read_byte(0xC000), 0xBB);

    mmu.write_byte(0xFF70, 0x02);
    mmu.write_byte(0xD000, 0xCC);
    assert_eq!(mmu.read_byte(0xD000), 0xCC);

    mmu.write_byte(0xFF70, 0x03);
    mmu.write_byte(0xD000, 0xDD);
    assert_eq!(mmu.read_byte(0xD000), 0xDD);

    mmu.write_byte(0xFF70, 0x02);
    assert_eq!(mmu.read_byte(0xD000), 0xCC);

    mmu.write_byte(0xFF70, 0x03);
    assert_eq!(mmu.read_byte(0xD000), 0xDD);
}

#[test]
fn vram_bank_switch() {
    let mut mmu = Mmu::new(Model::Cgb(CgbRevision::default()));
    mmu.write_byte(0x8000, 0x11);
    assert_eq!(mmu.read_byte(0x8000), 0x11);

    mmu.write_byte(0xFF4F, 0x01);
    assert_eq!(mmu.read_byte(0x8000), 0x00);
    mmu.write_byte(0x8000, 0x22);
    assert_eq!(mmu.read_byte(0x8000), 0x22);

    mmu.write_byte(0xFF4F, 0x00);
    assert_eq!(mmu.read_byte(0x8000), 0x11);
}

#[test]
fn boot_rom_disable() {
    let mut mmu = Mmu::new(Model::default());
    mmu.load_boot_rom(vec![0xAA; 0x100]);
    mmu.load_cart(Cartridge::from_bytes_with_ram(vec![0xBB; 0x200], 0x2000));
    assert_eq!(mmu.read_byte(0x00), 0xAA);
    mmu.write_byte(0xFF50, 1);
    assert_eq!(mmu.read_byte(0x00), 0xBB);
}

#[test]
fn cgb_boot_rom_mapping() {
    // CGB mode MMU with a cartridge and a synthetic 0x900-byte boot ROM.
    let mut rom = vec![0u8; 0x8000];
    rom[0x0000] = 0xC0;
    rom[0x00FF] = 0xC1;
    rom[0x0100] = 0xC2;
    rom[0x01FF] = 0xC3;
    rom[0x0200] = 0xC4;
    rom[0x08FF] = 0xC5;
    let cart = Cartridge::from_bytes_with_ram(rom, 0);

    let mut mmu = Mmu::new(Model::Cgb(CgbRevision::default()));
    mmu.load_cart(cart);

    let mut boot = vec![0u8; 0x900];
    boot[0x0000] = 0xA0;
    boot[0x00FF] = 0xA1;
    boot[0x0100] = 0xA2; // should never be visible while boot ROM is mapped
    boot[0x01FF] = 0xA3; // should never be visible while boot ROM is mapped
    boot[0x0200] = 0xA4;
    boot[0x08FF] = 0xA5;
    mmu.load_boot_rom(boot);

    // While boot ROM is mapped, DMG-compatible 0x0000-0x00FF region comes from boot ROM.
    assert_eq!(mmu.read_byte(0x0000), 0xA0);
    assert_eq!(mmu.read_byte(0x00FF), 0xA1);

    // On CGB, 0x0100-0x01FF remains mapped to the cartridge header.
    assert_eq!(mmu.read_byte(0x0100), 0xC2);
    assert_eq!(mmu.read_byte(0x01FF), 0xC3);

    // CGB-only extension: 0x0200-0x08FF should also be served from boot ROM.
    assert_eq!(mmu.read_byte(0x0200), 0xA4);
    assert_eq!(mmu.read_byte(0x08FF), 0xA5);

    // After disabling the boot ROM via FF50, all addresses should revert to the cartridge.
    mmu.write_byte(0xFF50, 1);
    assert_eq!(mmu.read_byte(0x0000), 0xC0);
    assert_eq!(mmu.read_byte(0x00FF), 0xC1);
    assert_eq!(mmu.read_byte(0x0100), 0xC2);
    assert_eq!(mmu.read_byte(0x01FF), 0xC3);
    assert_eq!(mmu.read_byte(0x0200), 0xC4);
    assert_eq!(mmu.read_byte(0x08FF), 0xC5);
}

#[test]
fn dmg_post_boot_vram_matches_real_boot_rom() {
    let boot_rom = std::fs::read(common::dmg_boot_rom_path()).expect("boot ROM not found");
    assert!(
        boot_rom.len() >= 0x00D8,
        "unexpected DMG boot ROM size: {}",
        boot_rom.len()
    );

    // The DMG boot ROM stores the canonical Nintendo logo bytes here and
    // compares cart header bytes against this block.
    let logo = &boot_rom[0x00A8..0x00D8];

    let mut rom = vec![0u8; 0x8000];
    rom[0x0104..0x0134].copy_from_slice(logo);

    let mut mmu = Mmu::new(Model::default());
    mmu.load_cart(Cartridge::from_bytes(rom));
    let vram = &mmu.ppu.vram[0];

    fn expand_nibble(nibble: u8) -> u8 {
        let mut out = 0u8;
        for i in 0..4 {
            let bit = (nibble >> (3 - i)) & 1;
            out |= bit << (7 - i * 2);
            out |= bit << (6 - i * 2);
        }
        out
    }

    let mut addr = 0x0010usize;
    for &src in logo {
        for nibble in [src >> 4, src & 0x0F] {
            let expanded = expand_nibble(nibble);
            assert_eq!(vram[addr], expanded);
            assert_eq!(vram[addr + 1], 0);
            assert_eq!(vram[addr + 2], expanded);
            assert_eq!(vram[addr + 3], 0);
            addr += 4;
        }
    }

    let trademark = [0x3C, 0x42, 0xB9, 0xA5, 0xB9, 0xA5, 0x42, 0x3C];
    for (i, &b) in trademark.iter().enumerate() {
        assert_eq!(vram[0x0190 + i * 2], b);
        assert_eq!(vram[0x0191 + i * 2], 0);
    }

    assert_eq!(vram[0x1910], 0x19);
    for i in 0..12usize {
        assert_eq!(vram[0x192F - i], (0x18 - i as u8));
    }
    for i in 0..12usize {
        assert_eq!(vram[0x190F - i], (0x0C - i as u8));
    }
}

#[test]
fn cartridge_ram_access() {
    let mut mmu = Mmu::new(Model::default());
    mmu.load_cart(Cartridge::from_bytes_with_ram(vec![0; 0x200], 0x2000));

    mmu.write_byte(0xA000, 0x55);
    assert_eq!(mmu.read_byte(0xA000), 0x55);

    mmu.write_byte(0xBFFF, 0xAA);
    assert_eq!(mmu.read_byte(0xBFFF), 0xAA);
}

#[test]
fn mbc1_rom_bank_switching() {
    let mut rom = vec![0u8; 35 * 0x4000];
    rom[0x0147] = 0x01; // MBC1
    for i in 0..35 {
        rom[i * 0x4000] = i as u8;
    }

    let cart = Cartridge::from_bytes(rom);
    let mut mmu = Mmu::new(Model::default());
    mmu.load_cart(cart);

    // default bank 1 at 0x4000
    assert_eq!(mmu.read_byte(0x4000), 1);

    mmu.write_byte(0x2000, 0x02); // select bank 2
    assert_eq!(mmu.read_byte(0x4000), 2);

    mmu.write_byte(0x4000, 0x01); // high bits 1 -> bank 0x22
    assert_eq!(mmu.read_byte(0x4000), 34);

    mmu.write_byte(0x6000, 0x01); // mode 1
    assert_eq!(mmu.read_byte(0x0000), 32);
}

#[test]
fn cgb_rev_c_unusable_oam_aliases_by_masked_bits() {
    let mut mmu = Mmu::new(Model::Cgb(CgbRevision::RevC));

    // Matches which.gb's CGB D/E discriminator setup.
    mmu.write_byte(0xFEA0, 0x55);
    mmu.write_byte(0xFEB8, 0x44);

    // On CGB 0/A/B/C, FEB8 aliases over FEA0 by masking bits 3-4.
    assert_eq!(mmu.read_byte(0xFEA0), 0x44);
}

#[test]
fn cgb_rev_d_unusable_oam_is_fully_addressable() {
    let mut mmu = Mmu::new(Model::Cgb(CgbRevision::RevD));

    mmu.write_byte(0xFEA0, 0x55);
    mmu.write_byte(0xFEB8, 0x44);

    // On CGB D, FEB8 does not alias FEA0.
    assert_eq!(mmu.read_byte(0xFEA0), 0x55);
}

#[test]
fn cgb_rev_e_unusable_oam_reads_address_pattern() {
    let mut mmu = Mmu::new(Model::Cgb(CgbRevision::RevE));

    // Writes should not affect CPU-visible reads for RevE's pattern behavior.
    mmu.write_byte(0xFEA0, 0x55);
    mmu.write_byte(0xFEB8, 0x44);

    // which.gb expects $AA for $FEA0 on CGB E.
    assert_eq!(mmu.read_byte(0xFEA0), 0xAA);
}

#[test]
fn mbc1_ram_enable() {
    let mut rom = vec![0u8; 0x8000];
    rom[0x0147] = 0x03; // MBC1 + RAM + Battery
    rom[0x0149] = 0x03; // 32KB RAM
    let cart = Cartridge::from_bytes_with_ram(rom, 0x8000);

    let mut mmu = Mmu::new(Model::default());
    mmu.load_cart(cart);

    mmu.write_byte(0xA000, 0x55);
    assert_eq!(mmu.read_byte(0xA000), 0xFF);

    mmu.write_byte(0x0000, 0x0A); // enable RAM
    mmu.write_byte(0xA000, 0x55);
    assert_eq!(mmu.read_byte(0xA000), 0x55);

    mmu.write_byte(0x0000, 0x00); // disable RAM
    assert_eq!(mmu.read_byte(0xA000), 0xFF);
}

#[test]
fn dmg_peek_unusable_oam_follows_lcd_bus_ownership() {
    let mut mmu = Mmu::new(Model::default());
    mmu.write_byte(0xff40, 0);
    assert_eq!(mmu.peek_byte(0xfea0), 0);
    mmu.write_byte(0xff40, 0x91);
    mmu.ppu.step(100, &mut mmu.if_reg);
    assert_eq!(mmu.ppu.mode, 3);
    assert_eq!(mmu.peek_byte(0xfea0), 0xff);
    mmu.ppu.step(200, &mut mmu.if_reg);
    assert_eq!(mmu.ppu.mode, 0);
    assert_eq!(mmu.peek_byte(0xfea0), 0);
}

#[test]
fn overlapping_dma_drives_the_vram_source_onto_high_oam_addresses() {
    for revision in [CgbRevision::RevD, CgbRevision::RevE] {
        let model = Model::Cgb(revision);
        let mut cpu = vibe_emu_core::cpu::Cpu::new(model);
        let mut mmu = Mmu::new(model);
        mmu.write_byte(0xff40, 0);
        cpu.double_speed = true;
        mmu.key1 = 0x80;
        cpu.pc = 0xff80;
        for i in 0..16 {
            mmu.write_byte(0xc1a0 + i, 0x50 + i as u8);
        }
        mmu.write_byte(0xff51, 0xc1);
        mmu.write_byte(0xff52, 0xa0);
        mmu.write_byte(0xff53, 0x80);
        mmu.write_byte(0xff54, 0);
        mmu.write_byte(0xff46, 0xc0);
        mmu.dma_step(4);
        assert!(mmu.dma_active());
        mmu.write_byte(0xff55, 0);
        for _ in 0..17 {
            cpu.step(&mut mmu);
        }
        assert!(!mmu.gdma_active());
        mmu.dma_step(320);
        for i in 0..16 {
            let value = 0x50 + i as u8;
            assert_eq!(mmu.read_byte(0x8000 + i), value);
            let expected = if revision == CgbRevision::RevD {
                value
            } else {
                0xaa
            };
            assert_eq!(mmu.read_byte(0xfea0 + i), expected);
        }
    }
}

#[test]
fn oam_dma_transfer() {
    let mut mmu = Mmu::new(Model::default());
    for i in 0..0xA0u16 {
        mmu.write_byte(0x8000 + i, i as u8);
    }
    mmu.write_byte(0xFF46, 0x80); // copy from 0x8000
    mmu.dma_step(644);
    assert_eq!(mmu.ppu.oam[0], 0x00);
    assert_eq!(mmu.ppu.oam[0x9F], 0x9F);
}

#[test]
fn oam_dma_initial_delay() {
    let mut mmu = Mmu::new(Model::default());
    for i in 0..0xA0u16 {
        mmu.write_byte(0x8000 + i, i as u8);
    }
    mmu.write_byte(0xFF46, 0x80);
    // First 4 cycles should be idle
    mmu.dma_step(4);
    assert_eq!(mmu.ppu.oam[0], 0x00);
    assert_eq!(mmu.ppu.oam[0x9F], 0x00);
    // Remaining cycles copy the data
    mmu.dma_step(640);
    assert_eq!(mmu.ppu.oam[0], 0x00);
    assert_eq!(mmu.ppu.oam[0x9F], 0x9F);
}

#[test]
fn oam_dma_restart_timing() {
    let mut mmu = Mmu::new(Model::default());
    for i in 0..0xA0u16 {
        mmu.write_byte(0x8000 + i, i as u8);
        mmu.write_byte(0x9000 + i, (i + 0x10) as u8);
    }

    mmu.write_byte(0xFF46, 0x80);
    // Start DMA and copy first two bytes
    mmu.dma_step(8);
    assert_eq!(mmu.ppu.oam[0], 0x00);

    // Restart DMA while previous one is running
    mmu.write_byte(0xFF46, 0x90);
    // 1 M-cycle later, previous DMA still active
    mmu.dma_step(4);
    assert_eq!(mmu.ppu.oam[0], 0x00);
    // After another M-cycle, new DMA begins and overwrites first byte
    mmu.dma_step(4);
    assert_eq!(mmu.ppu.oam[0], 0x10);
}

#[test]
fn vram_oam_access_blocking() {
    let mut mmu = Mmu::new(Model::default());
    // Test each mode from dot zero, independently of the boot-handoff phase.
    mmu.ppu.skip_startup_for_test();
    mmu.ppu.mode = 3;
    mmu.write_byte(0x8000, 0x12);
    assert_eq!(mmu.read_byte(0x8000), 0xFF);
    mmu.ppu.mode = 0;
    mmu.write_byte(0x8000, 0x34);
    assert_eq!(mmu.read_byte(0x8000), 0x34);

    mmu.ppu.mode = 2;
    mmu.write_byte(0xFE00, 0x56);
    assert_eq!(mmu.read_byte(0xFE00), 0xFF);
    mmu.ppu.mode = 0;
    mmu.write_byte(0xFE00, 0x56);
    assert_eq!(mmu.read_byte(0xFE00), 0x56);
}

#[test]
fn vram_dma_address_ports_are_write_only_without_losing_transfer_addresses() {
    for revision in [CgbRevision::RevC, CgbRevision::RevE] {
        for hblank in [false, true] {
            let mut mmu = Mmu::new(Model::Cgb(revision));
            mmu.write_byte(0xFF40, 0);
            for i in 0..32u16 {
                mmu.write_byte(0xC120 + i, (i ^ 0x5a) as u8);
            }
            mmu.write_byte(0xFF51, 0xc1);
            mmu.write_byte(0xFF52, 0x2f);
            mmu.write_byte(0xFF53, 0xa3);
            mmu.write_byte(0xFF54, 0x4f);
            for addr in 0xFF51..=0xFF54 {
                assert_eq!(mmu.read_byte(addr), 0xff);
            }
            if hblank {
                mmu.write_byte(0xFF40, 0x80);
            }
            mmu.write_byte(0xFF55, if hblank { 0x81 } else { 1 });
            if hblank {
                mmu.hdma_hblank_transfer();
                mmu.gdma_step(9);
                mmu.hdma_hblank_transfer();
                mmu.gdma_step(9);
            } else {
                mmu.gdma_step(17);
            }
            mmu.write_byte(0xFF40, 0);
            for i in 0..32u16 {
                assert_eq!(mmu.read_byte(0x8340 + i), (i ^ 0x5a) as u8);
            }
            assert_eq!(mmu.read_byte(0xFF55), 0xff);
        }
    }
}

#[test]
fn vram_dma_uses_its_source_bus_for_both_transfer_modes() {
    for hblank in [false, true] {
        for source in [0x9000, 0xe000, 0xfe00, 0xff80] {
            let mut mmu = Mmu::new(Model::Cgb(CgbRevision::RevC));
            mmu.write_byte(0xFF40, 0);
            for i in 0..16u16 {
                mmu.write_byte(source + i, i as u8);
            }
            mmu.write_byte(0xFF51, (source >> 8) as u8);
            mmu.write_byte(0xFF52, source as u8);
            mmu.write_byte(0xFF53, 0x80);
            mmu.write_byte(0xFF54, 0);
            if hblank {
                mmu.write_byte(0xFF40, 0x80);
            }
            mmu.write_byte(0xFF55, if hblank { 0x80 } else { 0 });
            if hblank {
                mmu.hdma_hblank_transfer();
            }
            mmu.gdma_step(9);
            mmu.write_byte(0xFF40, 0);
            for i in 0..16u16 {
                assert_eq!(mmu.read_byte(0x8000 + i), 0xff, "{source:04x}");
            }
        }
    }
}

#[test]
fn vram_dma_stops_at_counter_overflow_not_at_vram_address_wrap() {
    for hblank in [false, true] {
        for high in [0xdf, 0xff] {
            let mut mmu = Mmu::new(Model::Cgb(CgbRevision::RevC));
            mmu.write_byte(0xFF40, 0);
            for i in 0..32u16 {
                mmu.write_byte(0xc000 + i, (i + 1) as u8);
            }
            mmu.write_byte(0x8000, 0);
            mmu.write_byte(0xFF51, 0xc0);
            mmu.write_byte(0xFF52, 0);
            mmu.write_byte(0xFF53, high);
            mmu.write_byte(0xFF54, 0xf0);
            if hblank {
                mmu.write_byte(0xFF40, 0x80);
            }
            mmu.write_byte(0xFF55, if hblank { 0x81 } else { 1 });
            if hblank {
                mmu.hdma_hblank_transfer();
                mmu.gdma_step(9);
                mmu.hdma_hblank_transfer();
                mmu.gdma_step(9);
            } else {
                mmu.gdma_step(17);
            }
            mmu.write_byte(0xFF40, 0);
            assert_eq!(mmu.read_byte(0x9fff), 16);
            assert_eq!(mmu.read_byte(0x8000), if high == 0xdf { 17 } else { 0 });
            // Overflow terminates the transfer; do not prescribe the low
            // status bits, whose hardware value is not established here.
            assert_ne!(mmu.read_byte(0xFF55) & 0x80, 0);
        }
    }
}
