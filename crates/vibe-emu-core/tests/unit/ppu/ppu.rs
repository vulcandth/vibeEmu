use crate::{
    hardware::{CgbRevision, Model},
    ppu::{MODE2_CYCLES, Ppu},
};

#[test]
fn mode2_interrupt_is_an_entry_pulse_not_the_entire_oam_scan() {
    for model in [Model::default(), Model::Cgb(CgbRevision::RevE)] {
        let mut ppu = Ppu::new(model);
        ppu.write_reg(0xFF40, 0);
        ppu.write_reg(0xFF40, 0x91);
        ppu.skip_startup_for_test();
        let mut interrupts = 0;
        ppu.step(20, &mut interrupts);
        ppu.write_reg(0xFF41, 0x20);
        ppu.step(1, &mut interrupts);
        assert_eq!(
            interrupts & 2,
            0,
            "enabling mid-scan waits for the next line"
        );
        ppu.step(435, &mut interrupts);
        assert_eq!(interrupts & 2, 2);
        assert_eq!((ppu.ly(), ppu.mode()), (1, 2));
        interrupts = 0;
        ppu.step(20, &mut interrupts);
        ppu.write_reg(0xFF45, 1);
        ppu.write_reg(0xFF41, 0x60);
        ppu.step(1, &mut interrupts);
        assert_eq!(
            interrupts & 2,
            2,
            "the expired pulse cannot block a LYC edge"
        );
    }
}

#[test]
fn cgb_compatibility_bus_edges_follow_each_fine_scroll_dot() {
    for revision in [CgbRevision::RevB, CgbRevision::RevC, CgbRevision::RevE] {
        for scx in 0..8 {
            let mut ppu = Ppu::new(Model::Cgb(revision));
            ppu.set_dmg_compat_mode(true);
            ppu.write_reg(0xFF40, 0);
            ppu.write_reg(0xFF43, scx);
            ppu.write_reg(0xFF40, 0x91);
            let mut interrupts = 0;
            ppu.step(454, &mut interrupts);
            assert_eq!((ppu.ly(), ppu.mode()), (1, 2));

            // AGE's read strobe sees the bus unlock on the last transfer
            // dot. CGB E keeps OAM reads locked through that dot.
            ppu.step(80 + 172 + u16::from(scx) - 2, &mut interrupts);
            assert_eq!(ppu.read_reg(0xFF41) & 3, 3);
            assert!(!ppu.vram_read_accessible());
            assert!(!ppu.oam_read_accessible());
            assert!(!ppu.oam_write_accessible());
            ppu.step(1, &mut interrupts);
            assert_eq!(ppu.mode(), 3);
            assert_eq!(ppu.read_reg(0xFF41) & 3, 0);
            assert!(ppu.vram_read_accessible());
            assert_eq!(ppu.oam_read_accessible(), revision != CgbRevision::RevE);
            assert!(ppu.oam_write_accessible());
            ppu.step(1, &mut interrupts);
            assert_eq!(ppu.mode(), 0);
            assert!(ppu.oam_read_accessible());
            ppu.step(204 - u16::from(scx), &mut interrupts);
            assert_eq!((ppu.ly(), ppu.mode()), (2, 2));
        }
    }
}

#[test]
fn native_window_fetch_delays_hblank_at_both_screen_edges() {
    // Transfer lengths derived from AGE's normal/double-speed STAT samples.
    for (wx, scx, length) in [
        (0, 0, 178),
        (0, 3, 182),
        (7, 3, 181),
        (166, 3, 181),
        (167, 3, 175),
    ] {
        let mut ppu = Ppu::new(Model::Cgb(CgbRevision::RevE));
        ppu.write_reg(0xFF40, 0);
        ppu.write_reg(0xFF43, scx);
        ppu.write_reg(0xFF4A, 0);
        ppu.write_reg(0xFF4B, wx);
        ppu.write_reg(0xFF40, 0xB1);
        ppu.skip_startup_for_test();
        let mut interrupts = 0;
        ppu.step(80 + length - 1, &mut interrupts);
        assert_eq!(ppu.mode(), 3, "WX={wx}, SCX={scx}");
        ppu.step(1, &mut interrupts);
        assert_eq!(ppu.mode(), 0, "WX={wx}, SCX={scx}");
        ppu.step(456 - 80 - length, &mut interrupts);
        assert_eq!((ppu.ly(), ppu.mode()), (1, 2));
    }
}

#[test]
fn cgb_wx_write_only_cancels_an_unsampled_window_match() {
    // Move WX off screen on either side of the sampling boundary. Without
    // sprites, pixel x reaches the FIFO output after 12 + fine scroll + x dots.
    for scx in 0..8 {
        for x in [0, 1, 13, 64, 127, 158] {
            for (lead, started) in [(2, false), (1, true)] {
                let mut ppu = Ppu::new(Model::Cgb(CgbRevision::RevC));
                ppu.write_reg(0xff40, 0);
                ppu.write_reg(0xff43, scx);
                ppu.write_reg(0xff4a, 0);
                ppu.write_reg(0xff4b, x + 7);
                ppu.write_reg(0xff40, 0xb1);
                ppu.skip_startup_for_test();
                let mut interrupts = 0;
                let write = MODE2_CYCLES + u16::from(12 + scx + x - lead);
                ppu.step(write, &mut interrupts);
                ppu.write_reg(0xff4b, 167);
                let hblank = MODE2_CYCLES + 172 + u16::from(scx) + 6 * u16::from(started);
                ppu.step(hblank - write - 1, &mut interrupts);
                assert_eq!(ppu.mode(), 3);
                ppu.step(1, &mut interrupts);
                assert_eq!(ppu.mode(), 0);
                assert_eq!(
                    ppu.window_line_counter(),
                    u8::from(started),
                    "SCX={scx} x={x} lead={lead}"
                );
            }
        }
    }
}

#[test]
fn cgb_lyc_interrupt_waits_for_the_physical_scanline_transition() {
    for revision in [CgbRevision::RevB, CgbRevision::RevC, CgbRevision::RevE] {
        for bulk in [false, true] {
            let mut ppu = Ppu::new(Model::Cgb(revision));
            let mut interrupts = 0;
            ppu.write_reg(0xFF40, 0);
            ppu.write_reg(0xFF40, 0x91);
            ppu.step(454, &mut interrupts); // The LCD-enable line is two dots shorter.
            ppu.write_reg(0xFF45, 2);
            ppu.write_reg(0xFF41, 0x40);
            interrupts = 0;
            if bulk {
                ppu.step(451, &mut interrupts);
            } else {
                for _ in 0..451 {
                    ppu.step(1, &mut interrupts);
                }
            }
            assert_eq!(interrupts & 2, 0);
            assert_eq!(ppu.read_reg(0xFF44), 1);
            ppu.step(1, &mut interrupts);
            assert_eq!(interrupts & 2, 0);
            // B/C expose the old/new LY bus overlap at this dot; E does so
            // one dot later. Coincidence must still wait for the new line.
            assert_eq!(
                ppu.read_reg(0xFF44),
                u8::from(revision == CgbRevision::RevE)
            );
            assert_eq!(ppu.read_reg(0xFF41) & 4, 0);
            assert_eq!((ppu.ly(), ppu.mode()), (1, 0));
            interrupts = 0;
            ppu.step(2, &mut interrupts);
            assert_eq!(ppu.read_reg(0xFF44), 2);
            ppu.step(2, &mut interrupts);
            assert_eq!((ppu.ly(), ppu.mode()), (2, 2));
            assert_eq!(
                interrupts & 2,
                2,
                "coincidence asserts at the physical boundary"
            );
            assert_ne!(ppu.read_reg(0xFF41) & 4, 0);
            interrupts = 0;
            ppu.step(4, &mut interrupts);
            assert_eq!(interrupts & 2, 0, "the match must not assert twice");
        }
    }
}

#[test]
fn compatibility_mode_keeps_boot_palettes_when_cgb_ports_are_written() {
    for revision in [CgbRevision::RevB, CgbRevision::RevC, CgbRevision::RevE] {
        let mut ppu = Ppu::new(Model::Cgb(revision));
        ppu.apply_dmg_compatibility_palettes();
        ppu.write_reg(0xFF40, 0);
        let background = std::array::from_fn::<_, 4, _>(|i| ppu.bg_palette_color(0, i));
        let objects = std::array::from_fn::<_, 4, _>(|i| ppu.ob_palette_color(0, i));
        for index in [0xFF68, 0xFF6A] {
            ppu.write_reg(index, 0x80);
            for _ in 0..64 {
                ppu.write_reg(index + 1, 0);
            }
            // Index ports stay writable; only palette data is locked.
            // Bit 6 reads high, and blocked data writes do not increment.
            assert_eq!(ppu.read_reg(index), 0xC0);
            assert_eq!(ppu.read_reg(index + 1), 0xFF);
        }
        for i in 0..4 {
            assert_eq!(ppu.bg_palette_color(0, i), background[i]);
            assert_eq!(ppu.ob_palette_color(0, i), objects[i]);
        }
        // DMG shade registers remain accessible.
        ppu.write_reg(0xFF47, 0x1B);
        assert_eq!(ppu.read_reg(0xFF47), 0x1B);
    }
}

#[test]
fn lcd_startup_blanks_only_the_first_frame_without_stopping_the_ppu() {
    for model in [Model::default(), Model::Cgb(CgbRevision::default())] {
        let mut ppu = Ppu::new(model);
        assert!(ppu.framebuffer().iter().all(|&pixel| pixel == 0xFFFFFF));
        ppu.set_dmg_palette([0xFFFFFF, 0, 0, 0]);
        ppu.write_reg(0xFF47, 0xE4);
        ppu.write_reg(0xFF4B, 7);
        for row in 0..8 {
            ppu.vram[0][row * 2] = 0xFF;
        }
        ppu.write_reg(0xFF40, 0xB1);
        let mut interrupts = 0;
        for first_frame in [true, false] {
            ppu.clear_frame_flag();
            let mut dots = 0;
            while !ppu.frame_ready() {
                assert!(dots < 70_224 * 2);
                ppu.step(4, &mut interrupts);
                dots += 4;
            }
            assert_eq!(ppu.ly(), 144);
            assert_ne!(interrupts & 1, 0, "VBlank must still fire");
            assert!(ppu.window_line_counter() > 0, "window must still advance");
            let expected = if first_frame { 0xFFFFFF } else { 0 };
            assert!(
                ppu.framebuffer().iter().all(|&pixel| pixel == expected),
                "{model:?}, first_frame={first_frame}"
            );
        }
        ppu.write_reg(0xFF40, 0);
        assert!(ppu.framebuffer().iter().all(|&pixel| pixel == 0xFFFFFF));
        ppu.write_reg(0xFF40, 0xB1);
        ppu.clear_frame_flag();
        for _ in 0..144 {
            ppu.step(456, &mut interrupts);
        }
        assert!(ppu.framebuffer().iter().all(|&pixel| pixel == 0xFFFFFF));
    }
}

#[test]
fn cgb_lcd_enable_draws_line_zero_before_advancing_ly() {
    for compat in [false, true] {
        let mut ppu = Ppu::new(Model::Cgb(CgbRevision::default()));
        ppu.set_dmg_compat_mode(compat);
        ppu.write_reg(0xFF40, 0);
        ppu.write_reg(0xFF40, 0x91);
        let mut interrupts = 0;
        ppu.step(79, &mut interrupts);
        assert_eq!(ppu.ly(), 0);
        assert_eq!(ppu.read_reg(0xFF41) & 3, 0);
        assert!(ppu.vram_read_accessible());
        assert!(ppu.oam_read_accessible());
        ppu.step(1, &mut interrupts);
        assert_eq!(ppu.ly(), 0);
        assert_eq!(ppu.mode(), 3);
        assert!(ppu.vram_read_accessible());
        ppu.step(1, &mut interrupts);
        assert!(!ppu.vram_read_accessible());
        ppu.step(373, &mut interrupts);
        assert_eq!(ppu.ly(), 1);
        assert_eq!(ppu.mode(), 2);
        ppu.step(80, &mut interrupts);
        assert_eq!((ppu.ly(), ppu.mode()), (1, 3));
        // At normal speed, the CGB locks VRAM one dot after mode 3 begins.
        assert!(ppu.vram_read_accessible());
        assert!(ppu.vram_write_accessible());
        ppu.step(1, &mut interrupts);
        assert!(!ppu.vram_read_accessible());
        assert!(!ppu.vram_write_accessible());

        // Restarting the LCD must repeat the initial drawing period.
        ppu.write_reg(0xFF40, 0);
        ppu.write_reg(0xFF40, 0x91);
        ppu.step(80, &mut interrupts);
        assert_eq!((ppu.ly(), ppu.mode()), (0, 3));
    }
}

#[test]
fn disabled_window_pixel_depends_on_scroll_alignment_and_prior_window_start() {
    for model in [Model::default(), Model::Cgb(CgbRevision::default())] {
        for triggered in [false, true] {
            for scx in 0..8u8 {
                for wx in 0..=168u8 {
                    let mut ppu = Ppu::new(model);
                    // Color ID 0 must use the palette, rather than hardcoded black.
                    ppu.set_dmg_palette([3, 2, 1, 0]);
                    if model.is_cgb() {
                        ppu.apply_dmg_compatibility_palettes();
                    }
                    ppu.write_reg(0xFF47, 0xE4);
                    ppu.write_reg(0xFF4A, 0);
                    ppu.write_reg(0xFF4B, 7);
                    ppu.write_reg(0xFF40, if triggered { 0xB1 } else { 0x91 });
                    ppu.skip_startup_for_test();
                    // A repeating 0,1,2,3 pattern exposes both inserted pixels
                    // and a one-pixel shift, including insertions left of X=0.
                    for row in 0..8 {
                        ppu.vram[0][row * 2] = 0x55;
                        ppu.vram[0][row * 2 + 1] = 0x33;
                    }
                    let mut interrupts = 0;
                    ppu.step(456, &mut interrupts);
                    ppu.write_reg(0xFF40, 0x91);
                    ppu.write_reg(0xFF43, scx);
                    ppu.write_reg(0xFF4B, wx);
                    // The effect persists beyond the immediately following line.
                    ppu.step(456 * 4, &mut interrupts);
                    for x in 0..160usize {
                        let glitch =
                            model.is_dmg() && triggered && wx <= 166 && (wx & 7) == 7 - scx;
                        let origin = i16::from(wx) - 7;
                        let color_id = if glitch && x as i16 == origin {
                            0
                        } else {
                            (x + scx as usize - usize::from(glitch && x as i16 > origin)) & 3
                        };
                        let expected = if model.is_cgb() {
                            ppu.bg_palette_color(0, color_id)
                        } else {
                            3 - color_id as u32
                        };
                        assert_eq!(
                            ppu.framebuffer()[4 * 160 + x],
                            expected,
                            "{model:?}, triggered={triggered}, SCX={scx}, WX={wx}, x={x}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn disabled_window_glitch_resets_at_new_frame_and_lcd_disable() {
    for reset_lcd in [false, true] {
        let mut ppu = Ppu::new(Model::default());
        ppu.set_dmg_palette([0, 1, 2, 3]);
        ppu.write_reg(0xFF47, 0xE4);
        ppu.write_reg(0xFF4B, 7);
        ppu.write_reg(0xFF40, 0xB1);
        ppu.skip_startup_for_test();
        for row in 0..8 {
            ppu.vram[0][row * 2] = 0xFF;
        }
        let mut interrupts = 0;
        ppu.step(456, &mut interrupts);
        ppu.write_reg(0xFF40, 0x91);
        ppu.step(456, &mut interrupts);
        assert_eq!(&ppu.framebuffer()[160..162], &[0, 1]);

        if reset_lcd {
            ppu.write_reg(0xFF40, 0);
            ppu.write_reg(0xFF40, 0x91);
            ppu.skip_startup_for_test();
        } else {
            for _ in 2..154 {
                ppu.step(456, &mut interrupts);
            }
        }
        ppu.step(456, &mut interrupts);
        assert_eq!(&ppu.framebuffer()[..2], &[1, 1]);
    }
}

#[test]
fn obj_stalls_do_not_advance_the_window_x_comparator() {
    let objects = [32, 40, 48, 56, 68, 69, 70, 80];
    let schedule = |enable_window| {
        let mut ppu = Ppu::new(Model::Agb);
        ppu.write_reg(0xff4a, 0);
        ppu.write_reg(0xff4b, 69);
        ppu.write_reg(0xff40, if enable_window { 0xb3 } else { 0x93 });
        for (&raw_x, entry) in objects.iter().zip(ppu.oam.as_chunks_mut::<4>().0) {
            *entry = [16, raw_x, 1, 0];
        }
        ppu.skip_startup_for_test();
        ppu.step(456 + 80, &mut 0);
        assert_eq!(ppu.sprite_count, objects.len());
        assert_eq!(ppu.mode3_window_restart.is_some(), enable_window);
        ppu.line_sprites[..objects.len()]
            .iter()
            .map(|s| s.fetch_t)
            .collect::<Vec<_>>()
    };
    let bg = schedule(false);
    let window = schedule(true);
    for ((x, before), after) in objects.into_iter().zip(bg).zip(window) {
        // OBJ X is screen X+8, while WX is screen X+7. The first
        // object inside the window therefore has raw X = WX+1.
        if x <= 69 {
            assert_eq!(before, after, "raw X={x}");
        } else {
            assert!(after > before, "raw X={x}");
        }
    }
}

#[test]
fn native_obj_latches_the_contending_dma_word_at_the_fetch_handoff() {
    // An OBJ at raw X=45 with SCX=0 can take over the BG fetcher immediately.
    // A timed WRAM-to-OAM transfer distinguishes adjacent words at this edge.
    for model in [Model::Cgb(CgbRevision::RevC), Model::Agb] {
        for (double_speed, started_double, latch_dot) in
            [(false, false, 51), (true, true, 50), (true, false, 49)]
        {
            let mut ppu = Ppu::new(model);
            ppu.write_reg(0xff40, 0x93);
            ppu.cgb_double_speed = double_speed;
            ppu.cgb_lcd_started_double_speed = started_double;
            ppu.oam[..4].copy_from_slice(&[16, 45, 1, 0]);
            ppu.oam[0x20..0x24].copy_from_slice(&[2, 0x40, 3, 0x20]);
            ppu.skip_startup_for_test();
            let mut interrupts = 0;
            ppu.step(456 + 80, &mut interrupts);
            assert_eq!(ppu.sprite_count, 1);
            ppu.oam_dma_current_dest = 0x21; // Both models present the word at 0x20.
            ppu.step(latch_dot - 1, &mut interrupts);
            assert!(!ppu.line_sprites[0].fetched);
            ppu.step(1, &mut interrupts);
            ppu.oam_dma_current_dest = 0x22;
            ppu.step(2, &mut interrupts);
            let sprite = ppu.line_sprites[0];
            assert!(sprite.fetched);
            assert_eq!((sprite.tile, sprite.flags), (2, 0x40));
        }
    }
}

#[test]
fn native_color_dma_drives_both_oam_lanes() {
    for model in [Model::Cgb(CgbRevision::RevC), Model::Agb] {
        let mut ppu = Ppu::new(model);
        ppu.oam[..8].copy_from_slice(&[11, 22, 33, 44, 0, 0, 55, 66]);
        ppu.oam[158..].copy_from_slice(&[77, 88]);
        let boundary = if model.is_agb() { (33, 44) } else { (11, 22) };
        for (dest, expected) in [
            (0xa1, (55, 66)), // Idle. OBJ 1 supplies its own tile and flags.
            (0, (11, 22)),    // Address setup, before the first write.
            (1, (11, 22)),
            (2, boundary),
            (3, (33, 44)),
            (159, (77, 88)),
        ] {
            ppu.oam_dma_current_dest = dest;
            assert_eq!(ppu.fetch_obj_attributes(4), expected);
            assert_eq!((ppu.mode2_y_bus, ppu.mode2_x_bus), expected);
        }
    }
}

#[test]
fn sprite_tiles_do_not_depend_on_background_scroll() {
    for model in [Model::default(), Model::Cgb(CgbRevision::default())] {
        for scx in 0..8 {
            for flags in [0, 0x20, 0x40, 0x60] {
                let mut ppu = Ppu::new(model);
                if model.is_cgb() {
                    ppu.apply_dmg_compatibility_palettes();
                }
                ppu.write_reg(0xFF40, 0x93); // 8x8 sprites, BG enabled
                ppu.write_reg(0xFF47, 0);
                ppu.write_reg(0xFF48, 0xE4);
                ppu.write_reg(0xFF43, scx);
                // Tile 0 is transparent; tile 1 is solid color 1. An 8x8 OBJ
                // must retain the odd tile index at every scroll position.
                for row in 0..8 {
                    ppu.vram[0][16 + row * 2] = 0xFF;
                }
                for (i, x) in [48, 80, 112].into_iter().enumerate() {
                    ppu.oam[i * 4..i * 4 + 4].copy_from_slice(&[16, x, 1, flags]);
                }
                ppu.skip_startup_for_test();
                let mut interrupts = 0;
                for y in 0..8 {
                    ppu.step(456, &mut interrupts);
                    let color = if model.is_cgb() {
                        ppu.ob_palette_color(0, 1)
                    } else {
                        0x008BAC0F
                    };
                    for x in [40, 72, 104] {
                        assert!(
                            ppu.framebuffer[y * 160 + x..y * 160 + x + 8]
                                .iter()
                                .all(|&pixel| pixel == color),
                            "{model:?}, SCX={scx}, flags={flags:#04x}, x={x}, y={y}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn visible_sprites_are_not_dropped_by_fetch_timing() {
    for model in [Model::default(), Model::Cgb(CgbRevision::default())] {
        for scx in 0..8 {
            for count in [1, 2, 7, 10] {
                for first_x in 1..168u8 {
                    let mut ppu = Ppu::new(model);
                    if model.is_cgb() {
                        ppu.apply_dmg_compatibility_palettes();
                    }
                    ppu.write_reg(0xFF40, 0x87); // 8x16 OBJs, BG color 0
                    ppu.write_reg(0xFF47, 0);
                    ppu.write_reg(0xFF48, 0xE4);
                    ppu.write_reg(0xFF43, scx);
                    for row in 0..16 {
                        ppu.vram[0][32 + row * 2] = 0xFF;
                    }
                    for i in 0..count {
                        let x = first_x + i as u8 * 8;
                        ppu.oam[i * 4..i * 4 + 4].copy_from_slice(&[16, x, 2, 0]);
                    }
                    ppu.skip_startup_for_test();
                    let mut interrupts = 0;
                    ppu.step(456, &mut interrupts);
                    let color = if model.is_cgb() {
                        ppu.ob_palette_color(0, 1)
                    } else {
                        0x008BAC0F
                    };
                    let start = (first_x as usize).saturating_sub(8);
                    let end = (first_x as usize + count * 8 - 8).min(160);
                    for (x, &pixel) in ppu.framebuffer.iter().enumerate().take(end).skip(start) {
                        assert_eq!(
                            pixel, color,
                            "{model:?}, SCX={scx}, count={count}, OAM X={first_x}, pixel={x}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn fine_scroll_comparator_samples_the_cpu_write_edge() {
    for model in [Model::default(), Model::Cgb(CgbRevision::RevC), Model::Agb] {
        for double_speed in [false, true] {
            if double_speed && !model.is_cgb() {
                continue;
            }
            for fine in 1..8 {
                let render = |write_dot: u16| {
                    let mut ppu = Ppu::new(model);
                    ppu.cgb_double_speed = double_speed;
                    ppu.write_reg(0xff40, 0x91);
                    ppu.write_reg(0xff47, 0xe4);
                    ppu.cgb_bg_color_table[..4].copy_from_slice(&[0, 1, 2, 3]);
                    ppu.write_reg(0xff43, fine);
                    for row in 0..8 {
                        ppu.vram[0][2 * row] = 0xa8;
                    }
                    for col in 0..32 {
                        ppu.vram[0][0x1800 + col] = u8::from(col % 4 != 0);
                    }
                    ppu.skip_startup_for_test();
                    let mut interrupts = 0;
                    ppu.step(456 + 80 + write_dot, &mut interrupts);
                    ppu.write_reg(0xff43, 0);
                    let duration = ppu.mode3_target_cycles;
                    ppu.step(300, &mut interrupts);
                    // Ignore the initial prefetched tile. Compare three whole
                    // map periods after the coarse scroll write has settled.
                    (duration, ppu.framebuffer[192..288].to_vec())
                };
                // Writing zero after the counter passed zero forces an eight-dot
                // wrap, unless the old fine-scroll value has already matched.
                let cutoff = u16::from(fine)
                    + if !model.is_cgb() {
                        6
                    } else if double_speed {
                        5
                    } else {
                        4
                    };
                let early_pixels = render(2).1;
                let late_pixels = render(16).1;
                assert_ne!(early_pixels, late_pixels);
                assert_eq!(
                    render(cutoff - 1),
                    (180, early_pixels),
                    "{model:?}, speed={double_speed}, fine={fine}"
                );
                assert_eq!(
                    render(cutoff),
                    (172 + u16::from(fine), late_pixels),
                    "{model:?}, speed={double_speed}, fine={fine}"
                );
            }
        }
    }
}

// Rewriting SCX without changing its value must leave both the background
// coordinates and sprite output alone, including while OBJ fetches stall the
// pixel pipeline. Games can repeat the same scroll write on every scanline.
#[test]
fn unchanged_scx_writes_with_sprites_preserve_pixels() {
    for model in [Model::default(), Model::Cgb(CgbRevision::default())] {
        for fine_scroll in 0..8 {
            let render = |repeat_write: bool| {
                let mut ppu = Ppu::new(model);
                if model.is_cgb() {
                    ppu.apply_dmg_compatibility_palettes();
                }
                ppu.write_reg(0xFF40, 0x97); // BG and 8x16 OBJs, unsigned tiles
                ppu.write_reg(0xFF47, 0xE4);
                ppu.write_reg(0xFF48, 0xE4);
                ppu.write_reg(0xFF43, 160 + fine_scroll);
                for tile in 1..=32 {
                    for row in 0..8 {
                        ppu.vram[0][tile * 16 + row * 2] = (tile as u8).rotate_left(row as u32);
                        ppu.vram[0][tile * 16 + row * 2 + 1] = !(tile as u8);
                    }
                }
                for col in 0..32 {
                    ppu.vram[0][0x1800 + col] = col as u8 + 1;
                }
                for (i, x) in [78, 86, 94, 102, 126, 134, 142].into_iter().enumerate() {
                    ppu.oam[i * 4..i * 4 + 4].copy_from_slice(&[16, x, 2, 0]);
                }
                ppu.skip_startup_for_test();
                let mut interrupts = 0;
                ppu.step(456 + 80, &mut interrupts); // second line, start of mode 3
                assert_eq!(ppu.mode(), 3);
                for dot in 1..=300 {
                    ppu.step(1, &mut interrupts);
                    if repeat_write && [12, 40, 80, 120, 160].contains(&dot) {
                        ppu.write_reg(0xFF43, 160 + fine_scroll);
                    }
                }
                ppu.framebuffer[160..320].to_vec()
            };
            assert_eq!(
                render(true),
                render(false),
                "unchanged SCX, {model:?}, fine scroll {fine_scroll}"
            );
        }
    }
}

#[test]
fn register_access() {
    let mut ppu = Ppu::new(Model::Cgb(CgbRevision::default()));
    ppu.write_reg(0xFF40, 0x91);
    ppu.write_reg(0xFF47, 0xFC);
    ppu.write_reg(0xFF4A, 0x01);
    ppu.write_reg(0xFF4B, 0x20);
    assert_eq!(ppu.read_reg(0xFF40), 0x91);
    assert_eq!(ppu.read_reg(0xFF47), 0xFC);
    assert_eq!(ppu.read_reg(0xFF4A), 0x01);
    assert_eq!(ppu.read_reg(0xFF4B), 0x20);

    // write palette data with auto-increment
    ppu.write_reg(0xFF68, 0x83); // index 3, auto-inc
    ppu.write_reg(0xFF69, 0xAA);
    ppu.write_reg(0xFF69, 0x55);
    assert_eq!(ppu.read_reg(0xFF68) & 0x3F, 5);
    // read back first written entry
    ppu.write_reg(0xFF68, 0x03);
    assert_eq!(ppu.read_reg(0xFF69), 0xAA);
}

#[test]
fn step_vblank_interrupt() {
    let mut ppu = Ppu::new(Model::default());
    ppu.write_reg(0xFF40, 0x80);
    let mut if_reg = 0u8;
    for _ in 0..144 {
        ppu.step(456, &mut if_reg);
    }
    assert_eq!(ppu.read_reg(0xFF44), 144);
    assert_eq!(ppu.read_reg(0xFF41) & 0x03, 1); // mode 1
    assert!(if_reg & 0x01 != 0);
}

#[test]
fn render_sprite_scanline() {
    let mut ppu = Ppu::new(Model::default());
    ppu.write_reg(0xFF40, 0x82); // LCD on, sprites enabled
    let mut if_reg = 0u8;
    ppu.write_reg(0xFF48, 0xE4); // palette
    for i in 0..8 {
        ppu.vram[0][i * 2] = 0xFF;
        ppu.vram[0][i * 2 + 1] = 0x00;
    }
    ppu.oam[0] = 16; // y
    ppu.oam[1] = 8; // x
    ppu.oam[2] = 0; // tile
    ppu.oam[3] = 0; // flags
    ppu.skip_startup_for_test();
    ppu.step(456, &mut if_reg);
    assert_eq!(ppu.framebuffer[0], 0x008BAC0F);
}

#[test]
fn sprite_8x16_tile_offset() {
    let mut ppu = Ppu::new(Model::default());
    ppu.write_reg(0xFF40, 0x86); // LCD on, sprites 8x16
    let mut if_reg = 0u8;
    ppu.write_reg(0xFF48, 0xE4);
    // top tile -> color 1
    ppu.vram[0][0] = 0xFF;
    ppu.vram[0][1] = 0x00;
    // bottom tile -> color 2
    ppu.vram[0][16] = 0x00;
    ppu.vram[0][17] = 0xFF;
    ppu.oam[0] = 16;
    ppu.oam[1] = 8;
    ppu.oam[2] = 1; // bit0 ignored
    ppu.oam[3] = 0;
    ppu.skip_startup_for_test();
    ppu.step(456, &mut if_reg);
    assert_eq!(ppu.framebuffer[0], 0x008BAC0F);
    for _ in 0..8 {
        ppu.step(456, &mut if_reg);
    }
    assert_eq!(ppu.framebuffer[8 * 160], 0x00306230);
}

#[test]
fn sprite_x_priority() {
    let mut ppu = Ppu::new(Model::default());
    ppu.write_reg(0xFF40, 0x82); // LCD on, sprites enabled
    let mut if_reg = 0u8;
    ppu.write_reg(0xFF48, 0xE4);
    // tile 0 -> color 2
    ppu.vram[0][0] = 0x00;
    ppu.vram[0][1] = 0xFF;
    // tile 1 -> color 1
    ppu.vram[0][16] = 0xFF;
    ppu.vram[0][17] = 0x00;
    // sprite 0 at x=9 (behind)
    ppu.oam[0] = 16;
    ppu.oam[1] = 9;
    ppu.oam[2] = 0;
    ppu.oam[3] = 0;
    // sprite 1 at x=8 (front)
    ppu.oam[4] = 16;
    ppu.oam[5] = 8;
    ppu.oam[6] = 1;
    ppu.oam[7] = 0;
    ppu.skip_startup_for_test();
    ppu.step(456, &mut if_reg);
    assert_eq!(ppu.framebuffer[1], 0x008BAC0F);
}

#[test]
fn cgb_obj_priority_mode_cgb() {
    let mut ppu = Ppu::new(Model::Cgb(CgbRevision::default()));
    ppu.write_reg(0xFF40, 0x82); // LCD on, sprites enabled
    ppu.write_reg(0xFF48, 0xE4);
    // two sprite tiles -> color1
    ppu.vram[0][0] = 0xFF;
    ppu.vram[0][1] = 0x00;
    ppu.vram[0][16] = 0xFF;
    ppu.vram[0][17] = 0x00;
    // sprite 0 at x=9 (should be drawn on top)
    ppu.oam[0] = 16;
    ppu.oam[1] = 9;
    ppu.oam[2] = 0;
    ppu.oam[3] = 0;
    // sprite 1 at x=8
    ppu.oam[4] = 16;
    ppu.oam[5] = 8;
    ppu.oam[6] = 1;
    ppu.oam[7] = 0;
    // sprite palette 0 color1 -> blue
    ppu.write_reg(0xFF6A, 0x80); // index 0 with auto inc
    ppu.write_reg(0xFF6B, 0x00);
    ppu.write_reg(0xFF6B, 0x00);
    ppu.write_reg(0xFF6B, 0x00);
    ppu.write_reg(0xFF6B, 0x7C);
    // CGB-style priority: prioritize by OAM order
    ppu.write_reg(0xFF6C, 0);
    let mut if_reg = 0u8;
    ppu.skip_startup_for_test(); // Test priority on a normal line with OAM scanning.
    ppu.step(456, &mut if_reg);
    // sprite 0 should be visible at x=1
    assert_eq!(ppu.framebuffer[1], 0x000000FF);
}

#[test]
fn cgb_obj_priority_mode_dmg() {
    let mut ppu = Ppu::new(Model::Cgb(CgbRevision::default()));
    ppu.write_reg(0xFF40, 0x82); // LCD on, sprites enabled
    ppu.write_reg(0xFF48, 0xE4);
    ppu.vram[0][0] = 0xFF;
    ppu.vram[0][1] = 0x00;
    ppu.vram[0][16] = 0xFF;
    ppu.vram[0][17] = 0x00;
    // sprite 0 at x=9
    ppu.oam[0] = 16;
    ppu.oam[1] = 9;
    ppu.oam[2] = 0;
    ppu.oam[3] = 0;
    // sprite 1 at x=8 (should be drawn on top when DMG priority)
    ppu.oam[4] = 16;
    ppu.oam[5] = 8;
    ppu.oam[6] = 1;
    ppu.oam[7] = 0;
    // sprite palette 0 color1 -> blue
    ppu.write_reg(0xFF6A, 0x80);
    ppu.write_reg(0xFF6B, 0x00);
    ppu.write_reg(0xFF6B, 0x00);
    ppu.write_reg(0xFF6B, 0x00);
    ppu.write_reg(0xFF6B, 0x7C);
    // DMG-style priority
    ppu.write_reg(0xFF6C, 1);
    let mut if_reg = 0u8;
    ppu.skip_startup_for_test(); // Test priority on a normal line with OAM scanning.
    ppu.step(456, &mut if_reg);
    // sprite 1 should be visible at x=1
    assert_eq!(ppu.framebuffer[1], 0x000000FF);
}

#[test]
fn obj_priority_color0() {
    let mut ppu = Ppu::new(Model::default());
    ppu.write_reg(0xFF40, 0x83); // LCD on, BG and OBJ
    let mut if_reg = 0u8;
    ppu.write_reg(0xFF47, 0xE4);
    ppu.write_reg(0xFF48, 0xE4);
    // BG tile -> color 0
    ppu.vram[0][0] = 0x00;
    ppu.vram[0][1] = 0x00;
    ppu.vram[0][0x1800] = 0x00;
    // sprite tile -> color 1
    ppu.vram[0][16] = 0xFF;
    ppu.vram[0][17] = 0x00;
    ppu.oam[0] = 16;
    ppu.oam[1] = 8;
    ppu.oam[2] = 1;
    ppu.oam[3] = 0x80; // behind BG
    ppu.skip_startup_for_test();
    ppu.step(456, &mut if_reg);
    assert_eq!(ppu.framebuffer[0], 0x008BAC0F);
}

#[test]
fn cgb_bg_attr_priority() {
    let mut ppu = Ppu::new(Model::Cgb(CgbRevision::default()));
    ppu.write_reg(0xFF40, 0x93); // BG and OBJ
    // BG palette 0 color1 -> red
    ppu.write_reg(0xFF68, 0x80);
    ppu.write_reg(0xFF69, 0x00);
    ppu.write_reg(0xFF69, 0x00);
    ppu.write_reg(0xFF69, 0x1F);
    ppu.write_reg(0xFF69, 0x00);
    // sprite palette 0 color1 -> blue
    ppu.write_reg(0xFF6A, 0x80); // start at index 0 with auto inc
    ppu.write_reg(0xFF6B, 0x00); // color0 lo
    ppu.write_reg(0xFF6B, 0x00); // color0 hi
    ppu.write_reg(0xFF6B, 0x00); // color1 lo
    ppu.write_reg(0xFF6B, 0x7C); // color1 hi (blue)
    // BG tile
    ppu.vram[0][0] = 0xFF;
    ppu.vram[0][1] = 0x00;
    ppu.vram[0][0x1800] = 0x00;
    ppu.vram[1][0x1800] = 0x80; // priority
    // sprite tile
    ppu.vram[0][16] = 0xFF;
    ppu.vram[0][17] = 0x00;
    ppu.oam[0] = 16;
    ppu.oam[1] = 8;
    ppu.oam[2] = 1;
    ppu.oam[3] = 0;
    let mut if_reg = 0u8;
    ppu.skip_startup_for_test(); // Exercise rendering after the blank startup frame.
    ppu.step(456, &mut if_reg);
    assert_eq!(ppu.framebuffer[0], 0x00FF0000);
}

#[test]
fn cgb_master_priority() {
    let mut ppu = Ppu::new(Model::Cgb(CgbRevision::default()));
    // LCD on, OBJ enabled, master priority cleared
    ppu.write_reg(0xFF40, 0x92);
    // BG palette 0 color1 -> red
    ppu.write_reg(0xFF68, 0x80);
    ppu.write_reg(0xFF69, 0x00);
    ppu.write_reg(0xFF69, 0x00);
    ppu.write_reg(0xFF69, 0x1F);
    ppu.write_reg(0xFF69, 0x00);
    // sprite palette 0 color1 -> blue
    ppu.write_reg(0xFF6A, 0x80); // start index 0 with autoinc
    ppu.write_reg(0xFF6B, 0x00); // color0 lo
    ppu.write_reg(0xFF6B, 0x00); // color0 hi
    ppu.write_reg(0xFF6B, 0x00); // color1 lo
    ppu.write_reg(0xFF6B, 0x7C); // color1 hi
    // BG tile with priority attribute
    ppu.vram[0][0] = 0xFF;
    ppu.vram[0][1] = 0x00;
    ppu.vram[0][0x1800] = 0x00;
    ppu.vram[1][0x1800] = 0x80; // priority bit set
    // sprite tile
    ppu.vram[0][16] = 0xFF;
    ppu.vram[0][17] = 0x00;
    ppu.oam[0] = 16;
    ppu.oam[1] = 8;
    ppu.oam[2] = 1;
    ppu.oam[3] = 0;
    let mut if_reg = 0u8;
    ppu.skip_startup_for_test(); // Test priority on a normal line with OAM scanning.
    ppu.step(456, &mut if_reg);
    // sprite should appear on top despite BG priority
    assert_eq!(ppu.framebuffer[0], 0x000000FF);
}

#[test]
fn cgb_bg_palette() {
    let mut ppu = Ppu::new(Model::Cgb(CgbRevision::default()));
    ppu.write_reg(0xFF40, 0x91);
    ppu.skip_startup_for_test();
    // palette 2 color 1 -> red
    ppu.write_reg(0xFF68, 0x80 | 0x10); // index 0x10 with auto inc
    ppu.write_reg(0xFF69, 0x00); // color 0
    ppu.write_reg(0xFF69, 0x00);
    ppu.write_reg(0xFF69, 0x1F); // color 1 lo
    ppu.write_reg(0xFF69, 0x00); // color 1 hi
    for i in 0..8 {
        ppu.vram[0][i * 2] = 0xFF;
        ppu.vram[0][i * 2 + 1] = 0x00;
    }
    ppu.vram[0][0x1800] = 0x00;
    ppu.vram[1][0x1800] = 0x02; // use palette 2
    let mut if_reg = 0u8;
    ppu.step(456, &mut if_reg);
    assert_eq!(ppu.framebuffer[0], 0x00FF0000);
}

#[test]
fn cgb_bg_bank_select() {
    let mut ppu = Ppu::new(Model::Cgb(CgbRevision::default()));
    ppu.write_reg(0xFF40, 0x91);
    ppu.skip_startup_for_test();
    // palette 0 color 1 -> red
    ppu.write_reg(0xFF68, 0x80); // index 0 with auto inc
    ppu.write_reg(0xFF69, 0x00); // color 0 lo
    ppu.write_reg(0xFF69, 0x00); // color 0 hi
    ppu.write_reg(0xFF69, 0x1F); // color 1 lo
    ppu.write_reg(0xFF69, 0x00); // color 1 hi
    for i in 0..8 {
        ppu.vram[1][i * 2] = 0xFF;
        ppu.vram[1][i * 2 + 1] = 0x00;
    }
    ppu.vram[0][0x1800] = 0x00; // tile index
    ppu.vram[1][0x1800] = 0x08; // use bank 1
    let mut if_reg = 0u8;
    ppu.step(456, &mut if_reg);
    assert_eq!(ppu.framebuffer[0], 0x00FF0000);
}

#[test]
fn cgb_palette_indexes_only_advance_on_writes() {
    for (index, data) in [(0xff68, 0xff69), (0xff6a, 0xff6b)] {
        let mut ppu = Ppu::new(Model::Cgb(CgbRevision::default()));
        ppu.write_reg(0xff40, 0);
        ppu.write_reg(index, 0xbf);
        ppu.write_reg(data, 0x11);
        ppu.write_reg(data, 0x22);
        assert_eq!(ppu.read_reg(index) & 0x3f, 1);
        ppu.write_reg(index, 0xbf);
        assert_eq!(ppu.read_reg(data), 0x11);
        assert_eq!(ppu.read_reg(data), 0x11);
        assert_eq!(ppu.read_reg(index) & 0x3f, 63);
        ppu.write_reg(index, 0);
        assert_eq!(ppu.read_reg(data), 0x22);
    }
}

#[test]
fn bg_disable_yields_color0() {
    let mut ppu = Ppu::new(Model::default());
    // LCD enabled, background/window disabled
    ppu.write_reg(0xFF40, 0x80);
    ppu.write_reg(0xFF47, 0xFC); // default palette
    ppu.skip_startup_for_test();
    let mut if_reg = 0u8;
    ppu.step(456, &mut if_reg);
    assert_eq!(ppu.framebuffer[0], 0x009BBC0F);
    assert_eq!(ppu.framebuffer[159], 0x009BBC0F);
}

#[test]
fn masked_sprite_keeps_priority_over_later_objects() {
    for model in [Model::default(), Model::Cgb(CgbRevision::default())] {
        let mut ppu = Ppu::new(model);
        ppu.write_reg(0xff40, 0x93);
        ppu.write_reg(0xff47, 0xe4);
        ppu.write_reg(0xff48, 0xe4);
        ppu.set_dmg_palette([0, 1, 2, 3]);
        ppu.cgb_bg_color_table[..4].copy_from_slice(&[0, 1, 2, 3]);
        ppu.cgb_obj_color_table[..4].copy_from_slice(&[0, 1, 2, 3]);
        ppu.vram[0][0..2].fill(0xff); // Opaque BG color 3.
        ppu.vram[0][16] = 0x80; // First OBJ is opaque at its first pixel.
        ppu.vram[0][33] = 0xff; // Second OBJ has color 2 throughout.
        ppu.oam[..8].copy_from_slice(&[16, 48, 1, 0x80, 16, 48, 2, 0]);
        ppu.skip_startup_for_test();
        ppu.step(456, &mut 0);
        assert_eq!(
            &ppu.framebuffer[40..48],
            &[3, 2, 2, 2, 2, 2, 2, 2],
            "{model:?}"
        );
    }
}

#[test]
fn both_object_palettes_sample_writes_during_transfer() {
    for fine in 0..8 {
        for palette in 0..=1 {
            let mut ppu = Ppu::new(Model::default());
            ppu.write_reg(0xff40, 0x93);
            ppu.set_dmg_palette([0, 1, 2, 3]);
            ppu.write_reg(0xff43, fine);
            let register = 0xff48 + u16::from(palette);
            ppu.write_reg(register, 0xe4);
            ppu.vram[0][16] = 0xff;
            for (i, x) in [24, 56, 112].into_iter().enumerate() {
                ppu.oam[i * 4..i * 4 + 4].copy_from_slice(&[16, x, 1, palette << 4]);
            }
            ppu.skip_startup_for_test();
            ppu.step(MODE2_CYCLES + 80, &mut 0);
            ppu.write_reg(register, 0x0c);
            ppu.step(456 - MODE2_CYCLES - 80, &mut 0);
            assert_eq!(&ppu.framebuffer[16..24], &[1; 8], "SCX={fine} OBP{palette}");
            assert_eq!(
                &ppu.framebuffer[104..112],
                &[3; 8],
                "SCX={fine} OBP{palette}"
            );
        }
    }
}

#[test]
fn cgb_stop_holds_lcd_bus_owners_until_wake() {
    for compat in [false, true] {
        let mut ppu = Ppu::new(Model::Cgb(CgbRevision::RevE));
        ppu.write_reg(0xff40, 0);
        ppu.write_reg(0xff68, 0x80);
        for _ in 0..32 {
            // every color in every BG palette is red
            ppu.write_reg(0xff69, 0x1f);
            ppu.write_reg(0xff69, 0);
        }
        ppu.set_dmg_compat_mode(compat);
        ppu.write_reg(0xff40, 0x91);
        ppu.skip_startup_for_test();
        let mut irq = 0;
        ppu.step(320, &mut irq); // HBlank grants all three buses to the CPU
        let color = ppu.framebuffer()[0];
        assert_ne!(color, 0);
        ppu.enter_stop(false);
        assert_eq!(ppu.vram_read_for_render(0, 0), 0xff);
        assert_eq!(ppu.oam_read_for_ppu(0), 0xff);
        ppu.step(456, &mut irq);
        assert!(ppu.framebuffer()[160..320].iter().all(|&p| p == 0));
        ppu.step(300, &mut irq); // resume partway through line 2
        assert_eq!(ppu.mode(), 3);
        ppu.leave_stop();
        ppu.step(156, &mut irq);
        let line = &ppu.framebuffer()[320..480];
        let split = line.iter().position(|&p| p == color).unwrap();
        assert!((1..160).contains(&split));
        assert!(line[..split].iter().all(|&p| p == 0));
        assert!(line[split..].iter().all(|&p| p == color));
        ppu.step(300, &mut irq); // enter during mode 3 with buses owned by LCD
        ppu.enter_stop(false);
        ppu.step(456, &mut irq);
        assert!(ppu.framebuffer()[480..640].iter().all(|&p| p == color));
    }
}

#[test]
fn all_queued_writes_reach_the_bus_in_strobe_order() {
    let mut ppu = Ppu::new(Model::default());
    for dot in 1..=20 {
        ppu.queue_reg_write(0xff43, dot * 2, dot);
        ppu.queue_reg_write(0xff43, dot * 2 + 1, dot);
    }
    for dot in 1..=20 {
        ppu.step(1, &mut 0);
        assert_eq!(ppu.read_reg(0xff43), dot * 2 + 1);
    }
}

#[test]
fn cgb_obj_handoff_preserves_both_lanes_through_the_write() {
    for model in [Model::Cgb(CgbRevision::RevD), Model::Agb] {
        let mut ppu = Ppu::new(model);
        ppu.oam[6..8].copy_from_slice(&[0x25, 0x60]);
        ppu.oam[18..20].copy_from_slice(&[0x42, 0x09]);
        assert_eq!(ppu.fetch_obj_attributes(4), (0x25, 0x60));
        ppu.oam_dma_current_dest = 19;
        ppu.oam_dma_write_handoff = true;
        let expected = if model.is_agb() {
            (0x42, 0x09)
        } else {
            (0x25, 0x60)
        };
        assert_eq!(ppu.fetch_obj_attributes(12), expected);
        ppu.oam_dma_current_dest = 20;
        ppu.oam[20..22].copy_from_slice(&[0x42, 0x09]);
        assert_eq!(ppu.fetch_obj_attributes(12), expected);
        ppu.oam_dma_write_handoff = false;
        assert_eq!(ppu.fetch_obj_attributes(12), (0x42, 0x09));
    }
}
