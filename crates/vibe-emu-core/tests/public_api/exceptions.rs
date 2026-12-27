//! Exercise diagnostic hits through the same public API as desktop tools.
use super::*;
use WatchpointTrigger::{Execute, Read as Load, Write};
use vibe_emu_core::watchpoints::{Exception::*, WatchpointHit};

fn hit(gb: &mut GameBoy) -> WatchpointHit {
    match gb.run_for_dots(4096).stop {
        RunStop::Watchpoint(hit) => hit,
        reason => panic!("missing diagnostic, stopped for {reason:?}"),
    }
}

#[test]
fn decode_checks_use_real_opcodes_and_acknowledge_each_hit_once() {
    // LD A,$40 / LD B,B / DI / LD A,1 / LD [IE],A / LDH [IF],A / HALT
    let mut gb = machine(&[
        0x3e, 0x40, 0x40, 0xf3, 0x3e, 1, 0xea, 0xff, 0xff, 0xe0, 0x0f, 0x76, 0x04, 0xd3,
    ]);
    gb.set_exception_watchpoints([(SourceBreakpoint, 44), (HaltBug, 88), (InvalidOpcode, 99)]);
    assert_eq!(
        hit(&mut gb),
        WatchpointHit {
            id: 44,
            pc: Some(0x102),
            addr: 0x102,
            trigger: Execute,
            value: Some(0x40)
        }
    );
    assert_eq!(
        hit(&mut gb),
        WatchpointHit {
            id: 88,
            pc: Some(0x10b),
            addr: 0x10b,
            trigger: Execute,
            value: Some(0x76)
        }
    );
    let b = gb.inspect().cpu().b;
    assert_eq!(
        hit(&mut gb),
        WatchpointHit {
            id: 99,
            pc: Some(0x10d),
            addr: 0x10d,
            trigger: Execute,
            value: Some(0xd3)
        }
    );
    assert_eq!(gb.inspect().cpu().b, b.wrapping_add(2));
    assert_eq!(gb.run_for_dots(1).stop, RunStop::Fault);
}

#[test]
fn a_normal_halt_and_cb_prefix_are_not_source_breakpoints_or_halt_bugs() {
    let mut gb = machine(&[0xcb, 0x40, 0x76]);
    gb.set_exception_watchpoints([(SourceBreakpoint, 1), (HaltBug, 2)]);
    assert_eq!(gb.run_for_dots(400).stop, RunStop::Budget);
    assert!(gb.inspect().cpu().halted);
}

#[test]
fn a_pending_interrupt_wakes_halt_with_ime_clear_without_skipping_a_marker() {
    // DI; HALT; LD B,B; INC B. The interrupt arrives during HALT.
    for check_bus in [false, true] {
        let mut gb = machine(&[0xf3, 0x76, 0x40, 0x04]);
        let mut rules = vec![(HaltBug, 1), (SourceBreakpoint, 2)];
        if check_bus {
            rules.push((EchoRam, 3));
        }
        gb.set_exception_watchpoints(rules);
        gb.edit().write(0xff0f, 0).unwrap();
        gb.edit().write(0xffff, 1).unwrap();
        assert_eq!(gb.run_for_dots(512).stop, RunStop::Budget);
        let asleep = gb.inspect().cpu();
        assert!(asleep.halted);
        gb.edit().write(0xff0f, 1).unwrap();
        let marker = hit(&mut gb);
        assert_eq!((marker.id, marker.pc), (2, Some(0x102)));
        let awake = gb.inspect().cpu();
        assert!(!awake.halted);
        assert_eq!((awake.pc, awake.sp, awake.b), (0x103, asleep.sp, asleep.b));
        assert_eq!(gb.inspect().peek(0xff0f) & 1, 1);
        assert_eq!(gb.run_for_dots(4).stop, RunStop::Budget);
        assert_eq!(gb.inspect().cpu().b, asleep.b.wrapping_add(1));
    }
}

#[test]
fn changing_rules_during_play_takes_effect_at_the_next_run_boundary() {
    // LD B,B / LD B,B / LD [E000],A / LD B,B / LD B,B / LD B,B
    let mut gb = machine(&[0x40, 0x40, 0xea, 0, 0xe0, 0x40, 0x40, 0x40]);
    assert_eq!(gb.run_unlinked(4).stop, RunStop::Budget);
    gb.set_exception_watchpoints([(SourceBreakpoint, 1)]);
    assert_eq!(gb.run_unlinked(0).stop, RunStop::Budget);
    let first = hit(&mut gb);
    assert_eq!((first.id, first.pc), (1, Some(0x101)));
    gb.set_exception_watchpoints([(EchoRam, 2), (SourceBreakpoint, 3)]);
    let access = hit(&mut gb);
    assert_eq!(
        (access.id, access.pc, access.addr),
        (2, Some(0x102), 0xe000)
    );
    gb.set_watchpoints(vec![point(Execute, 0x105)]);
    assert_eq!(hit(&mut gb).id, 7); // Address watchpoint wins over the marker.
    gb.set_watchpoints(vec![]);
    gb.set_exception_watchpoints([(SourceBreakpoint, 4)]);
    let RunStop::Watchpoint(marker) = gb.run_unlinked(64).stop else {
        panic!("expected source breakpoint");
    };
    assert_eq!((marker.id, marker.pc), (4, Some(0x106)));
    gb.set_exception_watchpoints([]);
    assert_eq!(gb.run_unlinked(4).stop, RunStop::Budget);
    assert_eq!(gb.inspect().cpu().pc, 0x108);
}

#[test]
fn diagnostic_and_address_watchpoints_coexist_and_preserve_access_order() {
    let mut gb = machine(&[0xea, 0x23, 0xe1, 0xfa, 0x23, 0xe1, 0x40, 0x40]);
    gb.set_exception_watchpoints([(EchoRam, 99), (SourceBreakpoint, 11)]);
    gb.set_watchpoints(vec![point(Write, 0xe123)]);
    assert_eq!(hit(&mut gb).id, 7);
    gb.set_watchpoints(vec![]);
    let access = hit(&mut gb);
    assert_eq!(
        (access.trigger, access.id, access.addr, access.pc),
        (Load, 99, 0xe123, Some(0x103))
    );
    assert_eq!(access.value, Some(gb.inspect().peek(0xc123)));
    assert_eq!(gb.step().hit.unwrap().id, 11);
    gb.set_exception_watchpoints([]);
    assert_eq!(gb.step().hit, None);
}

#[test]
fn increment_warning_uses_the_old_bus_address_and_taken_stack_accesses() {
    for (opcode, reg) in [
        (0x03, Register::BC),
        (0x0b, Register::BC),
        (0x13, Register::DE),
        (0x1b, Register::DE),
        (0x23, Register::HL),
        (0x2b, Register::HL),
        (0x33, Register::SP),
        (0x3b, Register::SP),
        (0x22, Register::HL),
        (0x32, Register::HL),
        (0x2a, Register::HL),
        (0x3a, Register::HL),
        (0xc5, Register::SP),
        (0xe1, Register::SP),
        (0xcd, Register::SP),
    ] {
        for addr in [0xfdff, 0xfe00, 0xfeff, 0xff00] {
            let make = || {
                let mut gb = machine(&[opcode, 0, 0]);
                gb.edit().set_register(reg, addr);
                gb.set_exception_watchpoints([(OamIncDec, 31)]);
                gb
            };
            let expected = (addr >> 8 == 0xfe).then_some(WatchpointHit {
                id: 31,
                trigger: Execute,
                addr,
                value: Some(opcode),
                pc: Some(0x100),
            });
            assert_eq!(make().step().hit, expected, "{opcode:02x} {addr:04x}");
            assert_eq!(
                make().run_for_dots(1).stop,
                expected.map_or(RunStop::Budget, RunStop::Watchpoint),
                "{opcode:02x} {addr:04x}"
            );
        }
    }
    // XOR A / CALL NZ (not taken) / INC [HL] (8-bit) / LD A,[HL]
    let mut gb = machine(&[0xaf, 0xc4, 0, 0, 0x34, 0x7e]);
    gb.edit().set_register(Register::SP, 0xfe87);
    gb.edit().set_register(Register::HL, 0xfe53);
    gb.set_exception_watchpoints([(OamIncDec, 31)]);
    for _ in 0..4 {
        assert_eq!(gb.step().hit, None);
    }
}

#[test]
fn ram_history_tracks_echoes_edits_banks_and_restores_without_guessing() {
    let mut rom = vec![0; 0x8000];
    rom[0x143] = 0x80;
    let mut gb = GameBoy::with_cartridge(Model::Agb, Cartridge::from_bytes(rom), None).unwrap();
    let rules = [(UninitializedRam, 1)];
    gb.set_exception_watchpoints(rules);
    assert!(gb.inspect().tracking_ram_writes());
    // Mapped writes to echo, byte and region edits, and first read of HRAM.
    gb.edit()
        .write_region(
            Region::Rom(0),
            0x100,
            &[
                0xea, 0x01, 0xe0, 0xfa, 0x01, 0xc0, 0xfa, 0x00, 0xd0, 0xf0, 0xfe, 0xf0, 0xfd, 0xfa,
                0x00, 0xd0,
            ],
        )
        .unwrap();
    gb.edit()
        .write_region(Region::HighRam, 126, &[0x45])
        .unwrap();
    gb.edit().write(0xf000, 0xae).unwrap();
    let first = hit(&mut gb);
    assert_eq!((first.addr, first.pc), (0xfffd, Some(0x10b)));
    gb.edit().write(0xff70, 2).unwrap();
    let second = hit(&mut gb);
    assert_eq!((second.addr, second.pc), (0xd000, Some(0x10d)));
    let state = gb.save_state_at(UNIX_EPOCH).unwrap();
    gb.load_state(&state).unwrap();
    assert!(!gb.inspect().tracking_ram_writes());
    gb.edit().jump(0x10b);
    assert_eq!(gb.step().hit, None);
    gb.reset();
    assert!(gb.inspect().tracking_ram_writes());
    assert_eq!(hit(&mut gb).addr, 0xd000);
    gb.set_exception_watchpoints([]);
    gb.set_exception_watchpoints(rules);
    assert!(!gb.inspect().tracking_ram_writes());
    gb.reset_power_on();
    assert!(gb.inspect().tracking_ram_writes());
}

fn color_with_write_history() -> GameBoy {
    let mut rom = vec![0; 0x8000];
    rom[0x143] = 0x80;
    let mut gb = GameBoy::with_cartridge(Model::Agb, Cartridge::from_bytes(rom), None).unwrap();
    gb.set_exception_watchpoints([(UninitializedRam, 1), (OamDmaConflict, 2)]);
    gb.edit().write(0xff40, 0).unwrap();
    gb.edit().write(0xff70, 5).unwrap();
    gb
}

// Read the target through LD A,[HL] in HRAM so the debugger sees a CPU access.
fn check_history(gb: &mut GameBoy, address: u16, written: Option<u8>) {
    gb.edit().write(0xff80, 0x7e).unwrap();
    gb.edit().set_register(Register::HL, address);
    gb.edit().jump(0xff80);
    let result = gb.step();
    if let Some(value) = written {
        assert_eq!(result.hit, None, "read at {address:04x}");
        assert_eq!(gb.inspect().cpu().a, value);
    } else {
        let hit = result.hit.expect("expected unwritten RAM warning");
        assert_eq!((hit.id, hit.trigger, hit.addr), (1, Load, address));
    }
}

#[test]
fn region_edits_initialize_only_the_written_bytes_in_the_selected_physical_bank() {
    let mut gb = color_with_write_history();
    for (region, start) in [(Region::WorkRam(5), 0xd000), (Region::Oam, 0xfe00)] {
        // Cross a 64-bit boundary in the shadow map.
        gb.edit().write_region(region, 63, &[0x4d, 0x65]).unwrap();
        check_history(&mut gb, start + 62, None);
        check_history(&mut gb, start + 63, Some(0x4d));
        check_history(&mut gb, start + 64, Some(0x65));
        check_history(&mut gb, start + 65, None);
    }
    gb.edit().write(0xff70, 4).unwrap();
    check_history(&mut gb, 0xd03f, None);
}

#[test]
fn cartridge_dma_conflict_reports_the_cpu_address_but_tracks_the_physical_write() {
    // DMA supplies A12. Verify both directions across the WRAM bank boundary.
    for (page, cpu, physical) in [(0, 0xd012u16, 0xc012), (0x10, 0xc012, 0xd012)] {
        let mut gb = color_with_write_history();
        let [lo, hi] = cpu.to_le_bytes();
        gb.edit()
            .write_region(
                Region::HighRam,
                0,
                &[
                    0x3e, page, 0xe0, 0x46, // Start OAM DMA from cartridge ROM.
                    0x3e, 0x42, 0xea, lo, hi, // Store through the shared bus.
                    0x18, 0xfe, // Wait in HRAM.
                ],
            )
            .unwrap();
        gb.edit().jump(0xff80);
        let conflict = hit(&mut gb);
        assert_eq!(
            (conflict.id, conflict.addr, conflict.trigger),
            (2, cpu, Write)
        );
        assert_eq!((conflict.pc, conflict.value), (Some(0xff86), Some(0x42)));
        assert_eq!(gb.run_for_dots(800).stop, RunStop::Budget);
        check_history(&mut gb, physical, Some(0x42));
        check_history(&mut gb, cpu, None);
    }
}

#[test]
fn actual_lcd_strobes_distinguish_idle_transfer_and_vblank() {
    for (addr, kind) in [(0x8123, BlockedVram), (0xfe48, BlockedOam)] {
        for op in [0xfa, 0xea] {
            let mut gb = machine(&[op, addr as u8, (addr >> 8) as u8, 0x18, 0xfb]);
            gb.set_exception_watchpoints([(kind, 7)]);
            gb.edit().write(0xff40, 0).unwrap();
            assert_eq!(gb.run_for_dots(600).stop, RunStop::Budget);
            gb.edit().write(0xff40, 0x91).unwrap();
            let access = hit(&mut gb);
            assert_eq!((access.addr, access.pc), (addr, Some(0x100)));
            assert_eq!(access.trigger, if op == 0xfa { Load } else { Write });
            if op == 0xfa {
                assert_eq!(access.value, Some(0xff));
            }
        }
    }
    let mut gb = machine(&[0xaf, 0xe0, 0x40, 0xe0, 0x40]);
    gb.set_exception_watchpoints([(LcdOffOutsideVBlank, 7)]);
    gb.edit().write(0xff40, 0).unwrap();
    gb.edit().write(0xff40, 0x91).unwrap();
    assert_eq!(hit(&mut gb).pc, Some(0x101));
    assert_eq!(gb.step().hit, None, "LCD was already off");
    gb.edit().write(0xff40, 0x91).unwrap();
    gb.edit()
        .write_region(Region::Rom(0), 0x105, &[0x18, 0xfe])
        .unwrap();
    for _ in 0..400 {
        if gb.inspect().video().mode == 1 {
            break;
        }
        gb.run_for_dots(256);
    }
    assert_eq!(gb.inspect().video().mode, 1);
    gb.edit().jump(0x101);
    assert_eq!(gb.step().hit, None);
}

#[test]
fn rom_fetches_still_report_dma_bus_conflicts() {
    let mut gb = machine(&[0x00]);
    gb.edit()
        .write_region(
            Region::HighRam,
            0,
            &[0x3e, 0x00, 0xe0, 0x46, 0x00, 0xc3, 0x00, 0x01], // DMA from ROM; JP $0100
        )
        .unwrap();
    gb.edit().jump(0xff80);
    gb.set_exception_watchpoints([(OamDmaConflict, 5)]);
    let access = hit(&mut gb);
    assert_eq!(
        (access.trigger, access.pc, access.addr),
        (Load, Some(0x100), 0x100)
    );
}

#[test]
fn an_exception_on_the_frame_boundary_preserves_frame_progress() {
    // Replace the NOP that finishes the first frame with a four-dot marker.
    let frame = machine(&[]).run_until_frame(140_448);
    assert_eq!(frame.stop, RunStop::Frame);
    let mut program = vec![0x00; (frame.dots / 4) as usize];
    *program.last_mut().unwrap() = 0x40;
    let mut gb = machine(&program);
    gb.set_exception_watchpoints([(SourceBreakpoint, 19)]);
    let result = gb.run_until_frame(frame.dots);
    assert_eq!((result.dots, result.frames), (frame.dots, 1));
    let RunStop::Watchpoint(marker) = result.stop else {
        panic!("the exception must take precedence over frame and budget");
    };
    assert_eq!(marker.pc, Some(gb.inspect().cpu().pc - 1));
    assert_eq!(gb.run_unlinked(4).stop, RunStop::Budget);
}

#[test]
fn exceptions_preserve_serial_service_and_breakpoint_priority() {
    let mut gb = machine(&[0x00, 0x40, 0x04, 0x04]);
    gb.set_exception_watchpoints([(SourceBreakpoint, 19)]);
    gb.edit().write(0xff02, 0x80).unwrap();
    assert_eq!(gb.run_unlinked(100).stop, RunStop::Serial);
    assert_eq!(gb.inspect().cpu().pc, 0x101);
    let point = Breakpoint {
        address: 0x101,
        bank: BankMatch::Any,
    };
    assert_eq!(gb.run_until(100, &[point]).stop, RunStop::Breakpoint(point));
    assert_eq!(gb.run_unlinked(0).stop, RunStop::Budget);
    let RunStop::Watchpoint(h) = gb.run_unlinked(4).stop else {
        panic!("hit must win over serial service and budget");
    };
    assert_eq!((h.id, h.pc), (19, Some(0x101)));
    gb.set_exception_watchpoints([]);
    assert_eq!(gb.run_unlinked(8).stop, RunStop::Budget);
    assert_eq!(gb.inspect().cpu().pc, 0x104);
}

#[test]
fn dma_warning_excludes_its_own_transfers_and_hram_code() {
    let mut gb = machine(&[0xfa, 0x00, 0xfe, 0xfa, 0x9f, 0xfe]);
    gb.set_exception_watchpoints([(OamDmaConflict, 10), (UninitializedRam, 20)]);
    gb.edit().write(0xff40, 0).unwrap();
    gb.edit()
        .write_region(
            Region::HighRam,
            0,
            &[0x3e, 0xc0, 0xe0, 0x46, 0, 0xfa, 0x50, 0xc0, 0x18, 0xfe],
        )
        .unwrap();
    gb.edit().jump(0xff80);
    let access = hit(&mut gb);
    assert_eq!(
        (access.id, access.pc, access.addr),
        (10, Some(0xff85), 0xc050)
    );
    assert_eq!(gb.run_for_dots(800).stop, RunStop::Budget);
    gb.edit().jump(0x100);
    assert_eq!(gb.step().hit, None);
    assert_eq!(gb.step().hit, None);
}

#[test]
fn sgb_packet_waits_for_a_data_pulse_and_an_enabled_receiver() {
    for enabled in [true, false] {
        let mut rom = vec![0; 0x8000];
        rom[0x146] = if enabled { 3 } else { 0 };
        rom[0x14b] = 0x33;
        rom[0x100..0x10b]
            .copy_from_slice(&[0xaf, 0xe0, 0, 0x3e, 0x30, 0xe0, 0, 0x3e, 0x10, 0xe0, 0]);
        let mut gb = GameBoy::with_cartridge(Model::Sgb, Cartridge::from_bytes(rom), None).unwrap();
        gb.set_exception_watchpoints([(SgbPacket, 19)]);
        for _ in 0..5 {
            assert_eq!(gb.step().hit, None);
        }
        assert_eq!(gb.step().hit.is_some(), enabled);
        gb.reset();
        if enabled {
            let h = hit(&mut gb);
            assert_eq!((h.id, h.addr, h.pc), (19, 0xff00, Some(0x109)));
        } else {
            assert_eq!(gb.run_for_dots(56).stop, RunStop::Budget);
        }
    }
}

#[test]
fn mapper_diagnostics_report_masked_bank_values_without_changing_the_mapping() {
    // MBC1+RAM, four ROM banks and one SRAM bank.
    let setup = || {
        let mut rom = vec![0; 0x10000];
        rom[0x147..=0x149].copy_from_slice(&[2, 1, 2]);
        let code = [
            0xfa, 0x00, 0xa0, 0x3e, 0x0a, 0xea, 0, 0, 0xea, 0, 0xa0, 0x3e, 2, 0xea, 1, 0x20, 0x3e,
            5, 0xea, 0, 0x20, 0xea, 0, 0, 0xfa, 0x00, 0xa0, 0x18, 0xfe,
        ];
        rom[0x100..0x100 + code.len()].copy_from_slice(&code);
        GameBoy::with_cartridge(Model::default(), Cartridge::from_bytes(rom), None).unwrap()
    };
    let mut gb = setup();
    let mut observed = setup();
    let mut batched = setup();
    let rules = [(LockedRam, 12), (MapperWrite, 13)];
    gb.set_exception_watchpoints(rules);
    observed.set_exception_watchpoints(rules);
    observed.set_cpu_observer(Some(Box::new(|_| {})));
    for (id, pc, addr) in [
        (12, 0x100, 0xa000),
        (13, 0x112, 0x2000),
        (13, 0x115, 0),
        (12, 0x118, 0xa000),
    ] {
        let h = hit(&mut gb);
        assert_eq!((h.id, h.pc, h.addr), (id, Some(pc), addr));
        assert_eq!(hit(&mut observed), h);
        assert_eq!(gb.elapsed_dots(), observed.elapsed_dots());
        // Use the same batch boundaries without diagnostic hooks. Check the
        // whole machine, including the mapper, after each stop.
        let dots = gb.elapsed_dots() - batched.elapsed_dots();
        assert_eq!(batched.run_for_dots(dots).dots, dots);
        assert!(
            gb.save_state_at(UNIX_EPOCH).unwrap() == batched.save_state_at(UNIX_EPOCH).unwrap()
        );
    }
    let mut steps = setup();
    while steps.elapsed_dots() < gb.elapsed_dots() {
        steps.step();
    }
    let scalar = steps.save_state_at(UNIX_EPOCH).unwrap();
    assert!(observed.save_state_at(UNIX_EPOCH).unwrap() == scalar);

    // Batched playback can legitimately store a different number of
    // deferred waveform ticks at the same dot. Restore both checkpoints
    // and verify the observable continuation, including every sample.
    let checked = gb.save_state_at(UNIX_EPOCH).unwrap();
    batched.load_state(&scalar).unwrap();
    gb.load_state(&checked).unwrap();
    let audio = gb.enable_audio(48_000);
    let reference = batched.enable_audio(48_000);
    for _ in 0..2 {
        assert_eq!(gb.run_for_dots(80_000), batched.run_for_dots(80_000));
        assert_eq!(gb.inspect().cpu(), batched.inspect().cpu());
        assert_eq!(gb.inspect().pcm_samples(), batched.inspect().pcm_samples());
        assert!(!audio.is_empty());
        assert!(
            std::iter::from_fn(|| audio.pop_stereo())
                .eq(std::iter::from_fn(|| reference.pop_stereo()))
        );
    }
    gb.set_exception_watchpoints([]);
    gb.run_for_dots(16_384);
    batched.run_for_dots(16_384);
    assert!(gb.save_state_at(UNIX_EPOCH).unwrap() == batched.save_state_at(UNIX_EPOCH).unwrap());
}
