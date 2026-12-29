//! Release contracts exercised through the supported library surface.
#[path = "public_api/exceptions.rs"]
mod exceptions;

use std::{
    io::{Cursor, Read},
    sync::{Arc, Mutex},
    time::{Duration, UNIX_EPOCH},
};
use vibe_emu_core::{
    Cartridge, GameBoy, Model,
    cartridge::{BatteryClock, CartridgeError},
    debug::{CpuEvent, Region, Register},
    gameboy::{
        BankMatch, Breakpoint, Button, Buttons, FrameSource, Player, RunStop, StepKind,
        normalize_boot_rom,
    },
    serial::{LinkPort, SerialEvent},
    watchpoints::{Watchpoint, WatchpointTrigger},
};

fn machine(program: &[u8]) -> GameBoy {
    let mut rom = vec![0; 0x8000];
    rom[0x100..0x100 + program.len()].copy_from_slice(program);
    GameBoy::with_cartridge(
        Model::default(),
        Cartridge::try_from_bytes(rom).unwrap(),
        None,
    )
    .unwrap()
}

#[test]
fn an_embedded_machine_can_boot_reset_and_restore_on_a_one_mib_stack() {
    std::thread::Builder::new()
        .stack_size(1024 * 1024)
        .spawn(|| {
            for model in [Model::default(), Model::Agb, Model::Sgb] {
                let boot_size = if model.is_cgb() { 0x900 } else { 0x100 };
                let cart = Cartridge::try_from_bytes(vec![0; 0x8000]).unwrap();
                let mut gb =
                    GameBoy::with_cartridge(model, cart, Some(vec![0; boot_size])).unwrap();
                assert_eq!(gb.inspect().cpu().pc, 0);
                gb.reset();
                assert_eq!(gb.inspect().cpu().pc, 0x100);
                let state = gb.save_state_at(UNIX_EPOCH).unwrap();
                gb.reset_power_on();
                assert!(gb.inspect().boot_mapped());
                gb.load_state(&state).unwrap();
                assert_eq!(gb.inspect().cpu().pc, 0x100);
                assert!(!gb.inspect().boot_mapped());
            }
        })
        .unwrap()
        .join()
        .unwrap();
}

fn point(trigger: WatchpointTrigger, addr: u16) -> Watchpoint {
    Watchpoint {
        id: 7,
        enabled: true,
        range: addr..=addr,
        on_read: trigger == WatchpointTrigger::Read,
        on_write: trigger == WatchpointTrigger::Write,
        on_execute: trigger == WatchpointTrigger::Execute,
        on_jump: trigger == WatchpointTrigger::Jump,
        value_match: None,
        message: None,
    }
}

#[test]
fn boot_and_cartridge_errors_identify_bad_inputs() {
    let short = Cartridge::try_from_bytes(vec![0; 50]).unwrap_err();
    assert_eq!(short, CartridgeError::ShortHeader(50));
    assert!(short.to_string().contains("336"));
    let mut rom = vec![0; 0x8000];
    rom[0x147] = 0xfc;
    assert_eq!(
        Cartridge::try_from_bytes(rom).unwrap_err().to_string(),
        "unsupported cartridge mapper 0xfc"
    );
    assert!(Cartridge::from_bytes(vec![]).rom().is_empty());
    let model = Model::Agb;
    let compact = vec![0x23; 0x800];
    let expanded = normalize_boot_rom(model, compact.clone()).unwrap();
    assert_eq!(&expanded[0x100..0x200], &[0; 256]);
    assert_eq!(expanded[0x200], 0x23);
    assert_eq!(
        expanded,
        normalize_boot_rom(model, expanded.clone()).unwrap()
    );
    assert!(
        normalize_boot_rom(Model::default(), compact)
            .unwrap_err()
            .to_string()
            .contains("256")
    );
    let error = normalize_boot_rom(model, vec![0; 256]).unwrap_err();
    assert!(error.to_string().contains("2048 or 2304"));
    let c = Cartridge::from_bytes(vec![0; 0x8000]);
    let gb = GameBoy::with_cartridge(Model::default(), c, Some(vec![0xcd; 256])).unwrap();
    assert_eq!(gb.inspect().cpu().pc, 0);
    assert_eq!(gb.inspect().rom_mapping(0), Some(BankMatch::Boot));
    assert_eq!(gb.inspect().peek(0), 0xcd);
}

#[test]
fn installed_diagnostics_receive_cartridge_and_cpu_events() {
    use std::{fmt, sync::mpsc, thread};
    use vibe_emu_core::diagnostics::{Level, LogSink, has_log_sink, try_set_log_sink};

    // Other tests may load cartridges concurrently. Listen only to this thread.
    struct Sink(
        thread::ThreadId,
        mpsc::Sender<(Level, &'static str, String)>,
    );
    impl LogSink for Sink {
        fn log(&self, level: Level, target: &'static str, args: fmt::Arguments<'_>) {
            if thread::current().id() == self.0 {
                let _ = self.1.send((level, target, args.to_string()));
            }
        }
    }

    let (sender, receiver) = mpsc::channel();
    let sink = || Box::new(Sink(thread::current().id(), sender.clone()));
    assert!(!has_log_sink());
    assert!(try_set_log_sink(sink()).is_ok());
    assert!(has_log_sink());
    assert!(try_set_log_sink(sink()).is_err());

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("diagnostics.gb");
    let mut rom = vec![0; 0x8000];
    rom[0x134..0x138].copy_from_slice(b"TEST");
    rom[0x100] = 0xd3;
    std::fs::write(&path, rom).unwrap();
    let cart = Cartridge::from_file(path).unwrap();
    let mut gb = GameBoy::with_cartridge(Model::default(), cart, None).unwrap();
    assert_eq!(gb.run_for_dots(4).stop, RunStop::Fault);
    let events: Vec<_> = receiver.try_iter().collect();
    assert!(events.iter().any(|(level, target, message)| {
        *level == Level::Info && *target == "vibe_emu_core::cartridge" && message.contains("TEST")
    }));
    assert!(events.iter().any(|(level, target, message)| {
        *level == Level::Warn
            && *target == "vibe_emu_core::cpu"
            && message.contains("D3 at PC=0100")
    }));

    #[cfg(any(feature = "apu-trace", feature = "cpu-trace"))]
    let check_traces = |component: &str, expected: &[&str]| {
        let traces: Vec<_> = receiver
            .try_iter()
            .filter(|(level, target, _)| *level == Level::Trace && *target == component)
            .map(|(_, _, message)| message)
            .collect();
        for &record in expected {
            assert!(
                traces.iter().any(|s| s.contains(record)),
                "{record} missing in {traces:?}"
            );
        }
    };

    #[cfg(feature = "cpu-trace")]
    {
        // The interrupt push writes the high byte of PC ($01) to IE, so
        // VBlank takes the place of the originally selected timer interrupt.
        let mut gb = machine(&[0xfb, 0x00]); // EI, NOP
        gb.edit().set_register(Register::SP, 0);
        gb.edit().write(0xffff, 0x04).unwrap();
        gb.edit().write(0xff0f, 0x05).unwrap();
        gb.run_for_dots(28);
        assert_eq!(gb.inspect().cpu().pc, 0x40);
        check_traces(
            "vibe_emu_core::cpu",
            &["pending=04 queue=01", "initial=04 chosen=01 vector=0040"],
        );
    }

    #[cfg(feature = "apu-trace")]
    {
        let mut gb = machine(&[0x00]);
        gb.edit().write(0xff12, 0xf0).unwrap(); // Enable the pulse DAC.
        gb.edit().write(0xff14, 0x80).unwrap(); // Trigger channel 1.
        gb.step(); // The first APU tick holds the sweep reload.
        gb.edit().write(0xff22, 0x35).unwrap(); // Noise polynomial register.

        check_traces(
            "vibe_emu_core::apu",
            &["CH1 trigger", "CH1 hold_skip", "noise event=NR43"],
        );
    }
}

#[test]
fn explicit_debugger_jumps_leave_sleep_or_lockup_without_running_clocks() {
    for opcode in [0x76, 0x10, 0xd3] {
        let mut gb = machine(&[opcode, 0, 0x04]);
        gb.edit().write(0xff00, 0x10).unwrap();
        gb.step();
        let before = gb.inspect().cpu();
        assert!(before.halted || before.stopped || before.faulted);
        let dots = gb.elapsed_dots();
        gb.edit().jump(0x102);
        assert_eq!(gb.elapsed_dots(), dots);
        let cpu = gb.inspect().cpu();
        assert!(!cpu.halted && !cpu.stopped && !cpu.faulted);
        assert_eq!(
            gb.step().kind,
            StepKind::Instruction {
                pc: 0x102,
                opcode: 4
            }
        );
        assert_eq!(gb.inspect().cpu().b, before.b.wrapping_add(1));
    }
}

#[test]
fn runner_reports_actual_steps_frames_faults_and_stop_wakeup() {
    let mut gb = machine(&[0x00, 0x76]);
    assert_eq!(gb.run_until_frame(0).dots, 0);
    let step = gb.step();
    assert_eq!(
        (step.kind, step.dots),
        (
            StepKind::Instruction {
                pc: 0x100,
                opcode: 0
            },
            4
        )
    );
    assert_eq!(gb.run_for_dots(1).dots, 4);
    assert_eq!(gb.step().kind, StepKind::Halt);
    for next in 1..=2 {
        let result = gb.run_until_frame(140_448);
        assert_eq!((result.stop, result.frames), (RunStop::Frame, 1));
        assert_eq!(gb.frame(FrameSource::Lcd).number(), next);
    }
    let mut gb = machine(&[0xd3]);
    assert_eq!(gb.run_for_dots(1).stop, RunStop::Fault);
    assert_eq!(gb.step().kind, StepKind::Fault);
    let mut gb = machine(&[0x10, 0]);
    gb.edit().write(0xff00, 0x10).unwrap();
    gb.step();
    assert_eq!(gb.step().kind, StepKind::Stop);
    let pressed = Buttons::default().with(Button::A, true);
    gb.set_buttons(Player::One, pressed);
    assert_eq!(gb.inspect().buttons(Player::One), pressed);
    assert_ne!(gb.inspect().timer().requested & 0x10, 0);
    gb.step();
    assert!(!gb.inspect().cpu().stopped);
}

#[test]
fn observer_and_watchpoints_identify_the_instruction_issuing_each_access() {
    let mut gb = machine(&[0x3e, 0x2a, 0xea, 0x00, 0xc0, 0x18, 0xfe]);
    let records = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&records);
    gb.set_cpu_observer(Some(Box::new(move |e| sink.lock().unwrap().push(e))));
    for (kind, addr, pc) in [
        (WatchpointTrigger::Execute, 0x100, 0x100),
        (WatchpointTrigger::Read, 0x103, 0x102),
        (WatchpointTrigger::Jump, 0x105, 0x105),
    ] {
        gb.set_watchpoints(vec![point(kind, addr)]);
        let RunStop::Watchpoint(hit) = gb.run_for_dots(1_000).stop else {
            panic!("missing {kind:?}")
        };
        assert_eq!((hit.addr, hit.pc, hit.trigger), (addr, Some(pc), kind));
    }
    let events = records.lock().unwrap();
    assert!(events.contains(&CpuEvent::Bus {
        dot: 20,
        pc: Some(0x102),
        address: 0xc000,
        value: 42,
        write: true
    }));
    assert!(events.iter().any(|event| matches!(
        event,
        CpuEvent::Branch {
            pc: 0x105,
            target: 0x105,
            ..
        }
    )));
    drop(events);
    gb.edit().set_register(Register::PC, 0x102);
    gb.set_watchpoints(vec![point(WatchpointTrigger::Write, 0xc000)]);
    gb.edit().write(0xc000, 0xff).unwrap();
    let RunStop::Watchpoint(hit) = gb.run_for_dots(1_000).stop else {
        panic!("missing write")
    };
    assert_eq!((hit.pc, hit.value), (Some(0x102), Some(42)));
    assert_eq!(gb.inspect().cpu().pc, 0x105);
    gb.set_cpu_observer(None);
}

#[test]
fn inspection_and_breakpoints_resolve_full_rom_banks() {
    let mut rom = vec![0; 0x4000 * 257];
    rom[0x147] = 0x19;
    // Select MBC5 bank 256, then jump into it. Bank 255 starts with an illegal opcode.
    rom[0x100..0x10e].copy_from_slice(&[
        0x3e, 0, 0xea, 0, 0x20, 0x3e, 1, 0xea, 0, 0x30, 0xc3, 0, 0x40, 0,
    ]);
    rom[255 * 0x4000] = 0xd3;
    let mut gb = GameBoy::with_cartridge(
        Model::default(),
        Cartridge::try_from_bytes(rom).unwrap(),
        None,
    )
    .unwrap();
    let target = Breakpoint {
        address: 0x4000,
        bank: BankMatch::Rom(256),
    };
    let other = Breakpoint {
        bank: BankMatch::Rom(255),
        ..target
    };
    let mut left = 1000;
    loop {
        let result = gb.run_until(left, &[other, target]);
        if result.stop != RunStop::Frame {
            assert_eq!(result.stop, RunStop::Breakpoint(target));
            break;
        }
        left = left.saturating_sub(result.dots);
    }
    let view = gb.inspect();
    assert_eq!(view.region(Region::Rom(255)).unwrap()[0], 0xd3);
    assert_eq!(view.peek(0x4000), 0);
    assert_eq!(view.rom_mapping(0x4000), Some(target.bank));
    assert_eq!(view.rom_mapping(0x8000), None);
    assert!(view.region(Region::Rom(257)).is_none());
    let mut wrap = [0; 2];
    view.read(0xffff, &mut wrap);
    assert_eq!(wrap, [view.peek(0xffff), view.peek(0)]);
    assert!(view.region(Region::VideoRam(1)).is_none());
    assert!(view.region(Region::WorkRam(2)).is_none());
    assert_eq!(
        gb.step().kind,
        StepKind::Instruction {
            pc: 0x4000,
            opcode: 0
        }
    );
}

#[test]
fn sgb_views_preserve_pixel_format_and_stride_and_joypad_slots() {
    let mut gb = GameBoy::new(Model::Sgb);
    let display = gb.frame(FrameSource::Display);
    let game = gb.frame(FrameSource::GameArea);
    assert_eq!(display.dimensions(), (256, 224));
    assert_eq!(game.dimensions(), (160, 144));
    assert_eq!(game.stride(), 256);
    assert_eq!(gb.frame(FrameSource::Lcd).stride(), 160);
    for (row, full) in game.rows().zip(display.rows().skip(40)) {
        assert_eq!(row, &full[48..208]);
    }
    for index in 0..4 {
        let player = Player::from_index(index).unwrap();
        let state = Buttons::from_active_low(0xf0 | index as u8);
        gb.set_buttons(player, state);
        assert_eq!(
            gb.inspect().buttons(player).active_low(),
            state.active_low()
        );
    }
    assert!(Player::from_index(4).is_none());
    assert!(gb.inspect().sgb().unwrap().command_host);
    assert_eq!(gb.inspect().region(Region::HighRam).unwrap().len(), 127);
    assert!(gb.inspect().color_palette(false, 0).is_none());
}

#[test]
fn v1_fixture_restores_machine_and_keeps_caller_owned_observers() {
    // Development build 647414c wrote this after seven NOPs, an SB write and a WRAM edit.
    // The 0.0.3 in the fixture name was never published to crates.io.
    let archive = include_bytes!("reference_data/state-v1-0.0.3.zip");
    let mut archive = zip::ZipArchive::new(Cursor::new(archive)).unwrap();
    let mut bytes = Vec::new();
    archive
        .by_index(0)
        .unwrap()
        .read_to_end(&mut bytes)
        .unwrap();
    let mut gb = machine(&[]);
    let deterministic = gb.save_state_at(UNIX_EPOCH).unwrap();
    assert_eq!(
        vibe_emu_core::save_state::metadata(&deterministic)
            .unwrap()
            .created_unix,
        0
    );
    assert_eq!(gb.save_state_at(UNIX_EPOCH).unwrap(), deterministic);
    let (tx, rx) = std::sync::mpsc::channel();
    gb.set_serial_observer(Some(Box::new(move |event| tx.send(event).unwrap())));
    gb.load_state(&bytes).unwrap();
    assert_eq!(
        (
            gb.inspect().cpu().pc,
            gb.elapsed_dots(),
            gb.inspect().peek(0xc001)
        ),
        (0x107, 28, 0x42)
    );
    assert!(rx.try_iter().next().is_none());
    gb.edit().write(0xff01, 0x55).unwrap();
    gb.reset();
    gb.edit().write(0xff01, 0x66).unwrap();
    assert_eq!(
        rx.try_iter().collect::<Vec<_>>(),
        [SerialEvent::DataWrite(0x55), SerialEvent::DataWrite(0x66)]
    );
}

#[test]
fn serial_endpoints_observe_elapsed_dots_before_sc_starts_the_next_byte() {
    #[derive(Default)]
    struct Timeline {
        dots: u64,
        bytes: Vec<(u64, u8)>,
    }

    struct TimedPort(Arc<Mutex<Timeline>>, bool);
    impl LinkPort for TimedPort {
        fn requires_instruction_polling(&self) -> bool {
            self.1
        }
        fn advance_time(&mut self, dots: u32, _: u32) {
            self.0.lock().unwrap().dots += u64::from(dots);
        }
        fn transfer(&mut self, byte: u8) -> u8 {
            let mut timeline = self.0.lock().unwrap();
            let when = timeline.dots;
            timeline.bytes.push((when, byte));
            0
        }
    }

    for (poll, step, budget) in [
        (false, false, 60_000),
        (false, false, 256),
        (true, false, 60_000),
        (false, true, 0),
    ] {
        // Delay before writing SB, then start SC. The write falls on the
        // third M-cycle of LDH and time continues through the final M-cycle.
        let mut program = vec![0; 32];
        program.extend_from_slice(&[0x3e, 0x88, 0xe0, 1, 0x3e, 0x81, 0xe0, 2, 0x18, 0xfe]);
        let mut gb = machine(&program);
        let timeline = Arc::new(Mutex::new(Timeline::default()));
        gb.replace_link(Box::new(TimedPort(timeline.clone(), poll)));
        for _ in 0..64 {
            if step {
                gb.step();
            } else {
                gb.run_for_dots(budget);
            }
            if gb.inspect().serial().active {
                break;
            }
        }
        let t = timeline.lock().unwrap();
        assert_eq!(t.dots, 168);
        assert_eq!(t.bytes, [(164, 0x88)]);
    }
}

#[test]
fn a_host_can_round_trip_a_portable_save_on_the_running_machine() {
    let mut gb = GameBoy::default();
    assert!(gb.export_sav(UNIX_EPOCH).is_none());
    assert!(gb.import_sav(&[], BatteryClock::Emulated).is_err());
    let mut rom = vec![0; 0x8000];
    rom[0x147] = 0x10;
    rom[0x149] = 2;
    gb.load_cart(Cartridge::try_from_bytes(rom).unwrap());
    let mut save = gb.export_sav(UNIX_EPOCH).unwrap();
    assert_eq!(save.len(), 8192 + 48);
    save[0] = 0x79;
    save[8192] = 23;
    save[8192 + 20] = 19;
    gb.import_sav(&save, BatteryClock::Emulated).unwrap();
    assert_eq!(gb.export_sav(UNIX_EPOCH).unwrap(), save);
    assert!(
        gb.import_sav(&save[..8192], BatteryClock::Emulated)
            .is_err()
    );
    assert_eq!(gb.export_sav(UNIX_EPOCH).unwrap(), save);
}

#[test]
fn battery_import_is_atomic_and_offline_time_is_explicit() {
    for kind in [0x10, 0x03] {
        let mut rom = vec![0; 0x8000];
        rom[0x147] = kind;
        rom[0x149] = 2;
        let mut cart = Cartridge::try_from_bytes(rom).unwrap();
        let mut image = cart.export_battery(UNIX_EPOCH).unwrap();
        image.ram[1] = 42;
        cart.import_battery(&image, BatteryClock::Emulated).unwrap();
        assert_eq!(cart.export_battery(UNIX_EPOCH).unwrap(), image);
        if kind == 0x10 {
            cart.import_battery(
                &image,
                BatteryClock::CatchUpTo(UNIX_EPOCH + Duration::from_secs(1)),
            )
            .unwrap();
            assert_ne!(cart.export_battery(UNIX_EPOCH).unwrap().rtc, image.rtc);
            image.rtc = Some(vec![0; 20]);
            image.ram[1] = 0;
            assert!(cart.import_battery(&image, BatteryClock::Emulated).is_err());
            assert_eq!(cart.export_battery(UNIX_EPOCH).unwrap().ram[1], 42);
        }
        image.ram.clear();
        assert!(cart.import_battery(&image, BatteryClock::Emulated).is_err());
    }
}

#[test]
fn mapped_byte_edits_preflight_the_entire_destination_without_advancing_time() {
    let mut gb = machine(&[]);
    gb.edit().write_bytes(0xcfff, &[0xa5, 0x5a]).unwrap();
    assert_eq!(gb.inspect().peek(0xcfff), 0xa5);
    assert_eq!(gb.inspect().peek(0xd000), 0x5a);

    gb.edit().write_bytes(0xfe9e, &[1, 2]).unwrap();
    let error = gb.edit().write_bytes(0xfe9e, &[3, 4, 5, 6]).unwrap_err();
    assert_eq!(error.address, 0xfea0);
    assert_eq!(gb.inspect().peek(0xfe9e), 1);
    assert_eq!(gb.inspect().peek(0xfe9f), 2);

    gb.edit().write_bytes(0xfffe, &[7, 8]).unwrap();
    assert!(gb.edit().write_bytes(0xfffe, &[0, 0, 0]).is_err());
    assert_eq!(gb.inspect().peek(0xfffe), 7);
    assert_eq!(gb.inspect().peek(0xffff), 8);
    gb.edit().write_bytes(0xffff, &[]).unwrap();
    assert_eq!(gb.inspect().peek(0xffff), 8);
    gb.edit().write_u16(0xffff, 0x1234).unwrap();
    assert_eq!(gb.inspect().peek(0xffff), 0x34);
    assert_eq!(gb.inspect().peek(0), 0x12);
    assert_eq!(gb.elapsed_dots(), 0);
}

#[test]
fn mapped_byte_edits_follow_rom_overlays_and_io_registers() {
    let cart = Cartridge::try_from_bytes(vec![0; 0x8000]).unwrap();
    let mut gb = GameBoy::with_cartridge(Model::Agb, cart, Some(vec![0; 0x900])).unwrap();
    gb.edit().write_bytes(0xff, &[0xa5, 0x5a]).unwrap();
    assert_eq!(gb.inspect().region(Region::Boot).unwrap()[0xff], 0xa5);
    assert_eq!(gb.inspect().region(Region::Rom(0)).unwrap()[0x100], 0x5a);
    assert_eq!(gb.inspect().region(Region::Rom(0)).unwrap()[0xff], 0);
    gb.edit().write_bytes(0xff42, &[23, 42]).unwrap();
    assert_eq!(gb.inspect().peek(0xff42), 23);
    assert_eq!(gb.inspect().peek(0xff43), 42);
    assert_eq!(gb.elapsed_dots(), 0);

    let mut empty = GameBoy::new(Model::default());
    assert!(empty.edit().write_bytes(0x7fff, &[1, 2]).is_err());
    empty.edit().write(0xffff, 0x37).unwrap();
    assert!(empty.edit().write_u16(0xffff, 0x1234).is_err());
    assert_eq!(empty.inspect().peek(0xffff), 0x37);
}

#[test]
fn physical_edits_are_bounded_and_available_without_selecting_banks() {
    let mut rom = vec![0; 0x8000];
    rom[0x143] = 0x80;
    rom[0x147] = 0x1b;
    rom[0x149] = 3;
    let mut gb = GameBoy::with_cartridge(
        Model::Agb,
        Cartridge::try_from_bytes(rom).unwrap(),
        Some(vec![0; 0x900]),
    )
    .unwrap();
    for region in [
        Region::Boot,
        Region::Rom(1),
        Region::CartridgeRam(2),
        Region::VideoRam(1),
        Region::WorkRam(7),
        Region::HighRam,
        Region::Oam,
    ] {
        let end = gb.inspect().region(region).unwrap().len() - 1;
        gb.edit().write_region(region, end, &[0xaa]).unwrap();
        assert!(gb.edit().write_region(region, end, &[0x55, 0x66]).is_err());
        assert_eq!(gb.inspect().region(region).unwrap()[end], 0xaa);
    }
    for region in [
        Region::Rom(2),
        Region::VideoRam(2),
        Region::WorkRam(8),
        Region::CartridgeRam(4),
    ] {
        assert!(gb.inspect().region(region).is_none());
        assert!(gb.edit().write_region(region, 0, &[1]).is_err());
    }
    gb.edit().write(0xfe9f, 42).unwrap();
    assert!(gb.edit().write_u16(0xfe9f, 0x1234).is_err());
    assert_eq!(gb.inspect().peek(0xfe9f), 42);
    gb.edit().write_u16(0xff80, 0x3412).unwrap();
    assert_eq!(
        &gb.inspect().region(Region::HighRam).unwrap()[..2],
        &[0x12, 0x34]
    );
    assert_eq!(gb.elapsed_dots(), 0);
    gb.edit().set_register(Register::AF, 0xabff);
    gb.edit().set_register(Register::BC, 0x1234);
    gb.edit().set_register(Register::DE, 0x5678);
    gb.edit().set_register(Register::HL, 0xabcd);
    gb.edit().set_register(Register::SP, 0xff80);
    let cpu = gb.inspect().cpu();
    assert_eq!(
        [cpu.a, cpu.f, cpu.b, cpu.c, cpu.d, cpu.e, cpu.h, cpu.l],
        [0xab, 0xf0, 0x12, 0x34, 0x56, 0x78, 0xab, 0xcd]
    );
    assert_eq!(cpu.sp, 0xff80);
    assert_eq!(gb.inspect().mapper().unwrap().ram_bytes, 32768);
    assert!(gb.inspect().color_palette(true, 8).is_none());
    assert!(gb.inspect().color_palette(true, 0).is_some());
    assert!(gb.inspect().color_palette(false, 7).is_some());
    assert!(!gb.inspect().dma().oam_active);
    assert!(!gb.inspect().dma().video_active);
    assert_eq!(gb.inspect().serial().external_byte, None);
    assert!(gb.inspect().rtc().is_none());
    assert!(!gb.observe_sgb_line(8, Box::new(|_| unreachable!())));
}

#[test]
fn sgb_line_observer_captures_one_transfer_with_the_measured_lcd_clocks() {
    use vibe_emu_core::debug::SgbLcdEvent::{ShiftClock, StartClock, VramRead};

    let mut rom = vec![0; 0x8000];
    rom[0x100] = 0x76; // HALT while the PPU runs.
    let mut gb =
        GameBoy::with_cartridge(Model::Sgb, Cartridge::try_from_bytes(rom).unwrap(), None).unwrap();
    gb.edit().write(0xff40, 0x91).unwrap();
    gb.edit()
        .write_region(Region::VideoRam(0), 0x1820, &[7, 3])
        .unwrap();
    assert!(gb.observe_sgb_line(8, Box::new(|_| panic!("replaced observer ran"))));
    let events = Arc::new(Mutex::new(Vec::new()));
    let out = events.clone();
    assert!(gb.observe_sgb_line(8, Box::new(move |event| out.lock().unwrap().push(event))));
    assert!(!gb.observe_sgb_line(144, Box::new(|_| unreachable!())));
    gb.run_for_dots(2 * 70_224);

    // First map and plane reads, then the duplicated fetch and visible
    // clock train in Wilbert Pol's simple_scx_00 capture.
    let events = events.lock().unwrap();
    assert_eq!(
        &events[..7],
        &[
            VramRead {
                dot: 0,
                address: 0x1820
            },
            VramRead {
                dot: 2,
                address: 0x70
            },
            VramRead {
                dot: 4,
                address: 0x71
            },
            StartClock(6),
            VramRead {
                dot: 6,
                address: 0x1820
            },
            VramRead {
                dot: 8,
                address: 0x70
            },
            VramRead {
                dot: 10,
                address: 0x71
            },
        ]
    );
    let shifts = events.iter().filter_map(|event| match event {
        ShiftClock(dot) => Some(*dot),
        _ => None,
    });
    assert!(shifts.eq(15..=173));
}

#[test]
fn rtc_inspection_distinguishes_live_and_latched_counters() {
    use vibe_emu_core::cartridge::RtcSnapshot;
    let mut rom = vec![0; 0x8000];
    rom[0x147] = 0x10;
    rom[0x149] = 2;
    // Enable RAM/RTC, select seconds, write 19, latch, then write 23.
    let program = [
        0x3e, 0x0a, 0xea, 0, 0, 0x3e, 8, 0xea, 0, 0x40, 0x3e, 19, 0xea, 0, 0xa0, 0x3e, 1, 0xea, 0,
        0x60, 0x3e, 23, 0xea, 0, 0xa0,
    ];
    rom[0x100..0x100 + program.len()].copy_from_slice(&program);
    let mut gb = GameBoy::with_cartridge(
        Model::default(),
        Cartridge::try_from_bytes(rom).unwrap(),
        None,
    )
    .unwrap();
    for _ in 0..10 {
        gb.step();
    }
    let Some(RtcSnapshot::Mbc3 {
        live,
        latched: Some(latched),
        ..
    }) = gb.inspect().rtc()
    else {
        panic!("expected latched MBC3 clock")
    };
    assert_eq!((live.seconds, latched.seconds), (23, 19));
    assert_eq!(gb.inspect().peek(0xa000), 19);
    let mut rom = vec![0; 0x8000];
    rom[0x147..0x14b].copy_from_slice(&[0xbc, 1, 0xc1, 0x65]);
    rom[0x150..0x154].copy_from_slice(&[1, 0, 1, 0x0c]);
    let gb = GameBoy::with_cartridge(
        Model::default(),
        Cartridge::try_from_bytes(rom).unwrap(),
        None,
    )
    .unwrap();
    assert_eq!(
        gb.inspect().rtc(),
        Some(RtcSnapshot::Tpp1 {
            live: [0; 4],
            latched: [0; 4],
            running: false,
            overflow: false,
            subsecond_ticks: 0
        })
    );
}

#[test]
fn mbc1_breakpoint_uses_the_actual_lower_window() {
    let mut rom = vec![0; 64 * 0x4000];
    rom[0x147] = 1;
    let program = [0x3e, 1, 0xea, 0, 0x40, 0xea, 0, 0x60];
    rom[0x100..0x108].copy_from_slice(&program);
    rom[32 * 0x4000 + 0x108] = 0x76;
    let mut gb = GameBoy::with_cartridge(
        Model::default(),
        Cartridge::try_from_bytes(rom).unwrap(),
        None,
    )
    .unwrap();
    let point = Breakpoint {
        address: 0x108,
        bank: BankMatch::Rom(32),
    };
    assert_eq!(
        gb.run_until(
            100,
            &[
                Breakpoint {
                    bank: BankMatch::Rom(0),
                    ..point
                },
                point
            ]
        )
        .stop,
        RunStop::Breakpoint(point)
    );
    assert_eq!(gb.inspect().peek(0x108), 0x76);
    assert_eq!(
        gb.step().kind,
        StepKind::Instruction {
            pc: 0x108,
            opcode: 0x76
        }
    );
}

#[test]
fn observed_and_batched_double_speed_agree_on_dot_deadlines() {
    let mut rom = vec![0; 0x8000];
    rom[0x143] = 0x80;
    rom[0x147] = 0x0f;
    rom[0x100..0x10c].copy_from_slice(&[
        0x3e, 1, 0xe0, 0x4d, 0x10, 0, 0x21, 0, 0xc0, 0x34, 0x18, 0xfd,
    ]);
    let make = || {
        let mut cart = Cartridge::try_from_bytes(rom.clone()).unwrap();
        // A short cartridge second exercises rollovers during the speed switch.
        cart.set_mbc3_rtc_divisor_offset(4_096 - 4_194_304).unwrap();
        GameBoy::with_cartridge(Model::from_cgb_flag(true), cart, None).unwrap()
    };
    let mut fast = make();
    let mut observed = make();
    observed.set_cpu_observer(Some(Box::new(|_| {})));
    for budget in [1, 15, 17, 70_224, 36_000, 400] {
        assert_eq!(fast.run_for_dots(budget), observed.run_for_dots(budget));
        assert_eq!(fast.inspect().cpu(), observed.inspect().cpu());
        assert_eq!(fast.inspect().timer(), observed.inspect().timer());
        assert_eq!(fast.inspect().rtc(), observed.inspect().rtc());
        let Some(vibe_emu_core::cartridge::RtcSnapshot::Mbc3 {
            live,
            subsecond_ticks,
            ..
        }) = fast.inspect().rtc()
        else {
            panic!("expected an MBC3 clock")
        };
        assert_eq!(u64::from(live.seconds), fast.elapsed_dots() / 4_096);
        assert_eq!(u64::from(subsecond_ticks), fast.elapsed_dots() % 4_096);
        assert_eq!(fast.inspect().peek(0xc000), observed.inspect().peek(0xc000));
        assert_eq!(fast.inspect().lcd_pixels(), observed.inspect().lcd_pixels());
    }
    assert!(fast.inspect().cpu().double_speed);
}

#[test]
fn battery_sidecar_errors_are_visible_before_play() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("timer.gb");
    let mut rom = vec![0; 0x8000];
    rom[0x147] = 0x10;
    rom[0x149] = 2;
    std::fs::write(&path, rom).unwrap();
    let empty = Cartridge::from_file(&path).unwrap();
    assert!(empty.has_rtc() && empty.has_battery());
    std::fs::write(path.with_extension("sav"), [0x42]).unwrap();
    let cart = Cartridge::from_file(&path).unwrap();
    assert_eq!(cart.ram()[0], 0x42);
    assert_eq!(&cart.ram()[1..], &empty.ram()[1..]);
    std::fs::write(path.with_extension("rtc"), b"partial").unwrap();
    assert_eq!(
        Cartridge::from_file(&path).unwrap_err().kind(),
        std::io::ErrorKind::InvalidData
    );
    let path = directory.path().join("other.gb");
    std::fs::write(&path, cart.rom()).unwrap();
    std::fs::create_dir(path.with_extension("sav")).unwrap();
    assert!(Cartridge::from_file(path).is_err());
}

#[test]
fn detailed_writes_preserve_machine_state_and_distinguish_dma() {
    use vibe_emu_core::debug::{TraceEvent, WriteOrigin};
    let setup = || {
        let mut gb = machine(&[0x18, 0xfe]);
        // Execute LD A,$C0 / LDH [$46],A / JR -2 from HRAM during DMA.
        gb.edit()
            .write_region(Region::HighRam, 0, &[0x3e, 0xc0, 0xe0, 0x46, 0x18, 0xfe])
            .unwrap();
        gb.edit().set_register(Register::PC, 0xff80);
        gb.edit()
            .write_region(Region::WorkRam(0), 0, &[0xa9; 160])
            .unwrap();
        gb.edit()
            .write_region(Region::Oam, 0, &[0x16; 160])
            .unwrap();
        gb
    };
    let mut plain = setup();
    let mut watched = setup();
    let events = Arc::new(Mutex::new(Vec::new()));
    let log = events.clone();
    watched.set_trace_observer(Some(Box::new(move |e| {
        if let TraceEvent::Write(write) = e {
            log.lock().unwrap().push(write);
        }
    })));
    let t = UNIX_EPOCH + Duration::from_secs(123);
    let checkpoint = watched.save_state_at(t).unwrap();
    watched.load_state(&checkpoint).unwrap();
    plain.load_state(&checkpoint).unwrap();
    plain.edit().write(0xc000, 0xa9).unwrap();
    watched.edit().write(0xc000, 0xa9).unwrap();
    assert_eq!(plain.run_for_dots(900), watched.run_for_dots(900));
    assert_eq!(plain.inspect().cpu(), watched.inspect().cpu());
    assert_eq!(plain.inspect().audio(), watched.inspect().audio());
    assert_eq!(plain.inspect().timer(), watched.inspect().timer());
    assert_eq!(plain.inspect().video(), watched.inspect().video());
    assert_eq!(
        plain.inspect().region(Region::Oam),
        watched.inspect().region(Region::Oam)
    );
    // An observed run bypasses peripheral batching. One common batch
    // refreshes the inactive APU scratch dividers saved in v1 states.
    watched.set_trace_observer(None);
    assert_eq!(plain.run_for_dots(1024), watched.run_for_dots(1024));
    assert!(plain.save_state_at(t).unwrap() == watched.save_state_at(t).unwrap());
    let events = events.lock().unwrap();
    assert_eq!(events.len(), 161);
    assert!(matches!(
        events[0].origin,
        WriteOrigin::Cpu {
            pc: Some(0xff82),
            ..
        }
    ));
    assert_eq!((events[0].address, events[0].value), (0xff46, 0xc0));
    for (i, e) in events[1..].iter().enumerate() {
        assert_eq!(e.origin, WriteOrigin::OamDma(0xc000 + i as u16));
        assert_eq!(
            (e.address, e.previous, e.value),
            (0xfe00 + i as u16, 0x16, 0xa9)
        );
        assert!(e.lcd_position.is_some());
        assert_eq!(e.dot, events[1].dot + 4 * i as u64);
    }
}

#[test]
fn detailed_trace_samples_the_bus_without_replacing_the_cpu_observer() {
    use vibe_emu_core::debug::{TraceEvent, WriteOrigin};
    for color in [false, true] {
        let mut rom = vec![0; 0x8000];
        rom[0x143] = 0x80;
        let mut gb = GameBoy::with_cartridge(
            Model::from_cgb_flag(color),
            Cartridge::from_bytes(rom),
            None,
        )
        .unwrap();
        let timeline = Arc::new(Mutex::new(Vec::new()));
        let cpu = Arc::new(Mutex::new(Vec::new()));
        let log = timeline.clone();
        gb.set_trace_observer(Some(Box::new(move |e| log.lock().unwrap().push(e))));
        let log = cpu.clone();
        gb.set_cpu_observer(Some(Box::new(move |e| log.lock().unwrap().push(e))));

        // Run NOPs from WRAM, each a single fetch exactly at the boundary.
        // Check line transitions against the PPU before the access, including
        // the irregular first line after LCD startup.
        gb.edit().write(0xff40, 0).unwrap();
        gb.edit()
            .write_region(Region::WorkRam(0), 0, &[0; 512])
            .unwrap();
        gb.edit().set_register(Register::PC, 0xc000);
        for i in 0..360 {
            if i == 2 {
                gb.edit().write(0xff40, 0x91).unwrap();
            }
            let expected = gb.inspect().lcd_position();
            let before = gb.elapsed_dots();
            gb.run_for_dots(1);
            let mut events = timeline.lock().unwrap();
            assert_eq!(
                events[0],
                TraceEvent::Cpu {
                    event: CpuEvent::Bus {
                        address: 0xc000 + i,
                        pc: Some(0xc000 + i),
                        value: 0,
                        write: false,
                        dot: before
                    },
                    lcd_position: expected,
                }
            );
            assert_eq!(expected.is_some(), i >= 2);
            let mut plain = cpu.lock().unwrap();
            assert_eq!(plain.len(), events.len());
            for (event, trace) in plain.drain(..).zip(events.drain(..)) {
                let TraceEvent::Cpu { event: traced, .. } = trace else {
                    panic!("unexpected write")
                };
                assert_eq!(event, traced);
            }
        }
        assert!(gb.inspect().lcd_position().unwrap().0 >= 2);

        // LD A,0 / LDH [$40],A / NOP. The write itself has a position,
        // but no beam exists at the following opcode fetch.
        gb.edit()
            .write_region(Region::HighRam, 0, &[0x3e, 0, 0xe0, 0x40, 0])
            .unwrap();
        gb.edit().set_register(Register::PC, 0xff80);
        for _ in 0..3 {
            gb.run_for_dots(1);
        }
        let events = timeline.lock().unwrap();
        let plain = cpu.lock().unwrap();
        assert_eq!(plain.len(), events.len());
        let mut writes = 0;
        for (old, new) in plain.iter().zip(events.iter()) {
            match new {
                TraceEvent::Cpu {
                    event,
                    lcd_position,
                } => {
                    assert_eq!(old, event);
                    if matches!(
                        event,
                        CpuEvent::Bus {
                            address: 0xff84,
                            ..
                        }
                    ) {
                        assert_eq!(*lcd_position, None);
                    }
                }
                TraceEvent::Write(w) => {
                    writes += 1;
                    assert_eq!(w.address, 0xff40);
                    assert_eq!(w.origin, WriteOrigin::Cpu { pc: Some(0xff82) });
                    assert!(w.lcd_position.is_some());
                    assert_eq!(
                        *old,
                        CpuEvent::Bus {
                            address: w.address,
                            pc: Some(0xff82),
                            value: 0,
                            write: true,
                            dot: w.dot
                        }
                    );
                }
                _ => panic!("unexpected observation {new:?}"),
            }
        }
        assert_eq!(writes, 1);
        drop(plain);
        drop(events);
        gb.set_trace_observer(None);
        let count = timeline.lock().unwrap().len();
        gb.run_for_dots(1);
        assert_eq!(timeline.lock().unwrap().len(), count);
        assert!(cpu.lock().unwrap().len() > count);
    }
}

#[test]
fn dma_timestamps_use_machine_dots_even_without_an_lcd_beam() {
    use vibe_emu_core::debug::{TraceEvent, WriteOrigin};
    // Start either an OAM transfer or one CGB general DMA block using
    // LD A,n / LDH [n],A. Execution from HRAM remains possible during OAM DMA.
    for (color, video, port, start, count, cadence) in [
        (false, false, 0x46, 0xc0, 160, 4),
        (true, false, 0x46, 0xc0, 160, 4),
        (true, true, 0x55, 0, 16, 2),
    ] {
        let mut rom = vec![0; 0x8000];
        rom[0x143] = 0x80;
        let mut gb = GameBoy::with_cartridge(
            Model::from_cgb_flag(color),
            Cartridge::from_bytes(rom),
            None,
        )
        .unwrap();
        let log = Arc::new(Mutex::new(Vec::new()));
        let events = log.clone();
        gb.set_trace_observer(Some(Box::new(move |e| {
            if let TraceEvent::Write(write) = e {
                events.lock().unwrap().push(write);
            }
        })));
        gb.reset();
        gb.edit().write(0xff40, 0).unwrap();
        gb.edit()
            .write_region(Region::HighRam, 0, &[0x3e, start, 0xe0, port, 0x18, 0xfe])
            .unwrap();
        gb.edit().set_register(Register::PC, 0xff80);
        let data = std::array::from_fn::<_, 160, _>(|i| i as u8);
        gb.edit()
            .write_region(Region::WorkRam(0), 0, &data)
            .unwrap();
        let target = if video {
            // A passive DMA trace must read the selected bank, even during
            // the transfer. Give both banks a different previous value.
            gb.edit()
                .write_region(Region::VideoRam(0), 0, &[0x77; 16])
                .unwrap();
            gb.edit().write(0xff4f, 1).unwrap();
            for (reg, byte) in [(0xff51, 0xc0), (0xff52, 0), (0xff53, 0), (0xff54, 0)] {
                gb.edit().write(reg, byte).unwrap();
            }
            Region::VideoRam(1)
        } else {
            Region::Oam
        };
        let prior = data.map(|byte| !byte);
        gb.edit().write_region(target, 0, &prior[..count]).unwrap();
        let before = gb.elapsed_dots();
        gb.run_for_dots(900);
        assert_eq!(
            &gb.inspect().region(target).unwrap()[..count],
            &data[..count]
        );
        if video {
            assert_eq!(
                &gb.inspect().region(Region::VideoRam(0)).unwrap()[..16],
                &[0x77; 16]
            );
        }
        let writes = log.lock().unwrap();
        assert_eq!(writes.len(), 1 + count);
        assert_eq!(writes[0].dot, before + 16);
        assert!(writes[1].dot >= writes[0].dot);
        for (i, write) in writes[1..].iter().enumerate() {
            let src = 0xc000 + i as u16;
            assert_eq!(
                write.origin,
                if video {
                    WriteOrigin::VideoDma(src)
                } else {
                    WriteOrigin::OamDma(src)
                }
            );
            assert_eq!(
                write.address,
                (if video { 0x8000 } else { 0xfe00 }) + i as u16
            );
            assert_eq!((write.previous, write.value), (prior[i], data[i]));
            assert!(write.lcd_position.is_none());
            assert_eq!(write.dot, writes[1].dot + i as u64 * cadence);
            assert!(write.dot < gb.elapsed_dots());
        }
    }
}

#[test]
fn lcd_schedule_tracks_scroll_and_sprite_stalls_in_hblank_only() {
    for color in [false, true] {
        let mut rom = vec![0; 0x8000];
        rom[0x143] = 0x80;
        rom[0x100..0x102].copy_from_slice(&[0x18, 0xfe]);
        let mut gb = GameBoy::with_cartridge(
            Model::from_cgb_flag(color),
            Cartridge::from_bytes(rom),
            None,
        )
        .unwrap();
        gb.edit().write(0xff40, 0).unwrap();
        assert_eq!(gb.inspect().lcd_position(), None);
        assert_eq!(gb.inspect().line_timing(), None);
        gb.edit().write_region(Region::Oam, 0, &[0; 160]).unwrap();
        gb.edit()
            .write_region(Region::Oam, 0, &[18, 48, 1, 0])
            .unwrap();
        gb.edit().write(0xff43, 3).unwrap();
        gb.edit().write(0xff40, 0x93).unwrap();
        let mut lines = Vec::new();
        for _ in 0..200 {
            gb.run_for_dots(1);
            let view = gb.inspect();
            let (line, dot) = view.lcd_position().unwrap();
            if let Some(schedule) = view.line_timing() {
                assert_eq!(schedule.line, line);
                assert_eq!(view.video().mode, 0);
                assert!(dot >= schedule.hblank && dot < 456);
                if line == 1 || line == 2 {
                    assert!(
                        schedule.pixels.windows(2).all(|w| w[0] < w[1]),
                        "{color} {schedule:?}"
                    );
                    if lines
                        .last()
                        .is_none_or(|prev: &vibe_emu_core::debug::LineTiming| prev.line != line)
                    {
                        lines.push(schedule);
                    }
                }
            }
        }
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].hblank, 255);
        assert_eq!(lines[1].hblank, 263);
        assert_eq!(lines[0].pixels[159] - lines[0].pixels[0], 159);
        assert_eq!(lines[1].pixels[159] - lines[1].pixels[0], 167);
        assert_eq!(lines[1].pixels[40] - lines[1].pixels[39], 9);
        if color {
            assert!(lines.iter().all(|l| l.reconstructed));
            assert_eq!(lines[0].pixels[0], 95);
        }
    }
}

#[test]
fn color_lcd_schedule_places_the_window_restart_at_wx_minus_seven() {
    let capture = |window| {
        let mut rom = vec![0; 0x8000];
        rom[0x143] = 0x80;
        rom[0x100..0x102].copy_from_slice(&[0x18, 0xfe]);
        let mut gb = GameBoy::with_cartridge(Model::Agb, Cartridge::from_bytes(rom), None).unwrap();
        for (address, value) in [
            (0xff40, 0),
            (0xff43, 3), // Fine scrolling delays output, not the window's X coordinate.
            (0xff4a, 0),
            (0xff4b, 47),
            (0xff40, if window { 0xb1 } else { 0x91 }),
        ] {
            gb.edit().write(address, value).unwrap();
        }
        (0..200)
            .find_map(|_| {
                gb.step();
                gb.inspect().line_timing().filter(|s| s.line == 2)
            })
            .expect("line 2 HBlank")
    };
    let bg = capture(false);
    let window = capture(true);
    assert!(window.reconstructed);
    assert_eq!(window.hblank, bg.hblank + 6);
    for (x, (base, actual)) in bg.pixels.into_iter().zip(window.pixels).enumerate() {
        assert_eq!(actual, base + if x < 40 { 0 } else { 6 }, "pixel {x}");
    }
}

#[test]
fn detailed_trace_brackets_irq_entry_in_display_dots_at_both_speeds() {
    use vibe_emu_core::debug::TraceEvent;

    for fast in [false, true] {
        let mut rom = vec![0; 0x8000];
        rom[0x143] = 0x80;
        // Switch to double speed if requested, then take VBlank after EI, NOP.
        rom[0x100..0x108].copy_from_slice(&[0x3e, 1, 0xe0, 0x4d, 0x10, 0, 0xfb, 0]);
        let mut gb = GameBoy::with_cartridge(
            Model::from_cgb_flag(true),
            Cartridge::try_from_bytes(rom).unwrap(),
            None,
        )
        .unwrap();
        if fast {
            let setup = Breakpoint {
                bank: BankMatch::Rom(0),
                address: 0x106,
            };
            assert_eq!(
                gb.run_until(70_224, &[setup]).stop,
                RunStop::Breakpoint(setup)
            );
        } else {
            gb.edit().set_register(Register::PC, 0x106);
        }
        assert_eq!(gb.inspect().cpu().double_speed, fast);
        gb.edit().write(0xffff, 1).unwrap();
        gb.edit().write(0xff0f, 1).unwrap();
        let events = Arc::new(Mutex::new(Vec::new()));
        let sink = events.clone();
        gb.set_trace_observer(Some(Box::new(move |e| sink.lock().unwrap().push(e))));
        gb.step();
        let start = gb.elapsed_dots();
        let step = gb.step();
        assert_eq!(gb.inspect().cpu().pc, 0x40);
        let events = events.lock().unwrap();
        let marks: Vec<_> = events
            .iter()
            .filter_map(|e| match *e {
                TraceEvent::InterruptStart { dot, .. } => Some(("entry", dot - start)),
                TraceEvent::Cpu {
                    event:
                        CpuEvent::Interrupt {
                            dot, vector: 0x40, ..
                        },
                    ..
                } => Some(("vector", dot - start)),
                _ => None,
            })
            .collect();
        let cycle = if fast { 2 } else { 4 };
        assert_eq!(step.dots, 6 * cycle);
        assert_eq!(marks, [("entry", cycle), ("vector", 6 * cycle)]);
    }
}

#[test]
fn interrupt_entry_reports_the_stack_write_without_an_instruction_pc() {
    let mut gb = machine(&[0xfb, 0, 0]); // EI; NOP lets delayed IME become active.
    gb.edit().write(0xffff, 1).unwrap();
    gb.edit().write(0xff0f, 1).unwrap();
    let records = Arc::new(Mutex::new(Vec::new()));
    let capture = records.clone();
    gb.set_cpu_observer(Some(Box::new(move |event| {
        capture.lock().unwrap().push(event)
    })));
    gb.set_watchpoints(vec![point(WatchpointTrigger::Write, 0xfffd)]);
    let RunStop::Watchpoint(hit) = gb.run_for_dots(100).stop else {
        panic!("missing interrupt stack write")
    };
    assert_eq!(hit.pc, None);
    assert_eq!(gb.inspect().cpu().pc, 0x40);
    let records = records.lock().unwrap();
    assert!(
        records
            .iter()
            .any(|event| matches!(event, CpuEvent::Interrupt { vector: 0x40, .. }))
    );
    assert!(records.iter().any(|event| matches!(
        event,
        CpuEvent::Bus {
            pc: None,
            address: 0xfffd,
            write: true,
            ..
        }
    )));
}

#[test]
fn player_can_copy_frames_and_reconcile_input_without_a_joypad_edge() {
    let mut gb = GameBoy::new(Model::Sgb);
    let mut pixels = vec![u32::MAX; 1];
    for source in [
        FrameSource::Display,
        FrameSource::GameArea,
        FrameSource::Lcd,
    ] {
        let frame = gb.frame(source);
        frame.copy_to(&mut pixels);
        let (width, height) = frame.dimensions();
        assert_eq!(pixels.len(), width * height);
        assert!(frame.rows().eq(pixels.chunks_exact(width)));
        assert_eq!(frame.contiguous_pixels().is_some(), width == frame.stride());
    }

    gb.edit().write(0xff00, 0x10).unwrap();
    gb.edit().write(0xff0f, 0).unwrap();
    let held = Buttons::default().with(Button::A, true);
    gb.restore_buttons(Player::One, held);
    assert_eq!(gb.inspect().peek(0xff00) & 1, 0);
    assert_eq!(gb.inspect().timer().requested & 0x10, 0);
    gb.set_buttons(Player::One, held.with(Button::A, false));
    gb.set_buttons(Player::One, held);
    assert_ne!(gb.inspect().timer().requested & 0x10, 0);
}

#[test]
fn unlinked_wait_is_scoped_and_preserves_partial_bytes() {
    use vibe_emu_core::serial::NullLinkPort;
    let mut gb = machine(&[0x18, 0xfe]);
    gb.edit().write(0xff0f, 0).unwrap();
    gb.edit().write(0xff01, 0x96).unwrap();
    gb.edit().write(0xff02, 0x80).unwrap();
    assert_eq!(gb.run_unlinked(0).dots, 0);
    assert_eq!(gb.run_until_frame(256).stop, RunStop::Serial);
    gb.clock_link(3);
    let partial = gb.inspect().serial().data;
    let wait = gb.run_unlinked(256);
    assert_eq!(wait.stop, RunStop::Budget);
    assert_eq!(wait.dots, 264);
    assert_eq!(gb.pending_external_byte(), Some(0x96));
    assert_eq!(gb.inspect().serial().data, partial);
    assert!(gb.inspect().serial().active);
    assert_eq!(gb.run_for_dots(256).dots, 12);

    let state = gb.save_state_at(UNIX_EPOCH).unwrap();
    gb.load_state(&state).unwrap();
    assert_eq!(gb.run_until(256, &[]).stop, RunStop::Serial);
    gb.clock_link(4);
    assert_eq!(gb.run_unlinked(256).stop, RunStop::Budget);
    assert_eq!(gb.inspect().timer().requested & 8, 0);
    gb.clock_link(1);
    assert_eq!(gb.inspect().serial().data, 0xff);
    assert_ne!(gb.inspect().timer().requested & 8, 0);

    gb.edit().write(0xff02, 0x80).unwrap();
    gb.set_serial_observer(Some(Box::new(|_| {})));
    assert_eq!(gb.run_unlinked(256).stop, RunStop::Serial);
    gb.set_serial_observer(None);
    gb.set_cpu_observer(Some(Box::new(|_| {})));
    assert_eq!(gb.run_unlinked(256).stop, RunStop::Serial);
    gb.set_cpu_observer(None);
    gb.replace_link(Box::new(NullLinkPort::new(true)));
    assert_eq!(gb.run_unlinked(256).stop, RunStop::Serial);
    gb.take_link();
    assert_eq!(gb.run_unlinked(256).stop, RunStop::Budget);
}

#[test]
fn unlinked_runs_still_yield_to_an_attached_device_that_batches_idle_time() {
    struct Device;
    impl LinkPort for Device {
        fn requires_instruction_polling(&self) -> bool {
            false
        }

        fn transfer(&mut self, byte: u8) -> u8 {
            !byte
        }
    }

    let mut gb = machine(&[0x18, 0xfe]); // JR to self, 12 dots per instruction.
    gb.replace_link(Box::new(Device));
    assert_eq!(gb.run_unlinked(48).stop, RunStop::Budget);
    gb.edit().write(0xff01, 0x96).unwrap();
    gb.edit().write(0xff02, 0x80).unwrap();
    for pulses in [3, 5] {
        let wait = gb.run_unlinked(48);
        assert_eq!(wait.stop, RunStop::Serial);
        assert_eq!(wait.dots, 12);
        assert_eq!(gb.pending_external_byte(), Some(0x96));
        gb.clock_link(pulses);
    }
    assert_eq!(gb.inspect().serial().data, 0x69);
    assert!(!gb.inspect().serial().active);
    assert_eq!(gb.run_unlinked(48).stop, RunStop::Budget);
}

#[test]
fn unlinked_runs_recheck_serial_writes_and_internal_clocks() {
    let mut gb = machine(&[
        0x3e, 0x80, 0xe0, 2, // arm external
        0x3e, 0x42, 0xe0, 1, // change SB without restarting the byte
        0x3e, 0x80, 0xe0, 2, // restart with the same SC
        0x3e, 0x81, 0xe0, 2, // switch to internal
        0x18, 0xfe,
    ]);
    gb.edit().write(0xff01, 0x96).unwrap();
    for byte in [Some(0x96), Some(0x96), Some(0x42), None] {
        let result = gb.run_unlinked(4096);
        assert_eq!(result.stop, RunStop::Serial);
        assert_eq!(result.dots, 20);
        assert_eq!(gb.pending_external_byte(), byte);
    }
    assert_eq!(gb.run_unlinked(4096).dots, 12);

    let mut gb = machine(&[0xaf, 0xe0, 2, 0x18, 0xfe]); // cancel SC
    gb.edit().write(0xff02, 0x80).unwrap();
    assert_eq!(gb.run_unlinked(256).stop, RunStop::Budget);
    assert!(!gb.inspect().serial().active);
}

#[test]
fn host_can_clock_an_external_transfer_and_reuse_the_endpoint() {
    use vibe_emu_core::serial::NullLinkPort;
    let mut gb = machine(&[0x18, 0xfe]);
    let mut open = gb.replace_link(Box::new(NullLinkPort::new(true)));
    assert_eq!(open.transfer(0x42), 0xff);
    gb.edit().write(0xff0f, 0).unwrap();
    gb.edit().write(0xff01, 0x96).unwrap();
    gb.edit().write(0xff02, 0x80).unwrap();
    assert_eq!(gb.pending_external_byte(), Some(0x96));
    assert_eq!(gb.run_for_dots(64).stop, RunStop::Serial);
    gb.clock_link(7);
    assert!(gb.inspect().serial().active);
    assert_eq!(gb.inspect().timer().requested & 8, 0);
    gb.clock_link(1);
    assert_eq!(gb.pending_external_byte(), None);
    assert_eq!(gb.inspect().serial().data, 0x96);
    assert_ne!(gb.inspect().timer().requested & 8, 0);
    let mut loopback = gb.take_link();
    assert_eq!(loopback.transfer(0x42), 0x42);
}

#[test]
fn a_game_restart_resets_mapper_pins_without_losing_ram_or_the_cartridge_clock() {
    for boot in [None, Some(vec![0u8; 0x100])] {
        let mut rom = vec![0; 0x10000];
        rom[0x147] = 0x10; // MBC3 with timer, battery and RAM
        rom[0x148] = 1;
        rom[0x149] = 3;
        rom[0x4000] = 1;
        rom[0x8000] = 2;
        // Execute mapper writes through the CPU. A debugger edit to an
        // address in the cartridge ROM would patch the program instead.
        for (i, (high, value)) in [
            (0x00, 0x0a),
            (0x20, 2),
            (0x40, 3),
            (0xa0, 0x5a),
            (0x40, 8),
            (0xa0, 23),
        ]
        .into_iter()
        .enumerate()
        {
            let pos = 0x100 + 5 * i;
            rom[pos..pos + 5].copy_from_slice(&[0x3e, value, 0xea, 0, high]);
        }
        let cart = Cartridge::try_from_bytes(rom).unwrap();
        let mut gb = GameBoy::with_cartridge(Model::default(), cart, boot).unwrap();
        gb.reset();
        for _ in 0..12 {
            gb.step();
        }
        let before = gb.export_battery(UNIX_EPOCH).unwrap();
        assert_eq!(before.ram[3 * 8192], 0x5a);
        assert_eq!(gb.inspect().peek(0xa000), 23);
        gb.reset();
        assert_eq!(gb.inspect().peek(0x4000), 2);
        gb.restart_game();
        assert_eq!(
            gb.inspect().cpu().pc,
            if gb.has_boot_rom() { 0 } else { 0x100 }
        );
        assert_eq!(gb.inspect().boot_mapped(), gb.has_boot_rom());
        assert_eq!(gb.inspect().peek(0x4000), 1);
        assert_eq!(gb.inspect().peek(0xa000), 0xff);
        assert_eq!(gb.export_battery(UNIX_EPOCH), Some(before));
        gb.reset();
        for _ in 0..10 {
            gb.step();
        }
        assert_eq!(gb.inspect().peek(0xa000), 23);
    }
}

#[test]
fn a_host_can_round_trip_an_installed_cartridge_battery() {
    let mut gb = GameBoy::default();
    gb.flush_battery().unwrap();
    assert!(gb.export_battery(UNIX_EPOCH).is_none());
    let mut rom = vec![0; 0x8000];
    rom[0x147] = 3;
    rom[0x149] = 2;
    let cart = Cartridge::try_from_bytes(rom).unwrap();
    let mut image = cart.export_battery(UNIX_EPOCH).unwrap();
    image.ram[0x1234] = 0x5a;
    assert!(gb.import_battery(&image, BatteryClock::Emulated).is_err());
    gb.load_cart(cart);
    gb.import_battery(&image, BatteryClock::Emulated).unwrap();
    assert_eq!(
        gb.inspect().region(Region::CartridgeRam(0)).unwrap()[0x1234],
        0x5a
    );
    gb.reset_power_on();
    assert_eq!(gb.export_battery(UNIX_EPOCH), Some(image));
    gb.flush_battery().unwrap();
}

#[test]
fn reconnecting_audio_redirects_future_samples_and_allows_draining_the_old_queue() {
    let mut gb = machine(&[0x18, 0xfe]);
    let old = gb.enable_audio(48_000);
    assert_eq!(gb.run_for_dots(4096).stop, RunStop::Budget);
    let queued = old.len();
    assert!(queued > 0);
    let current = gb.enable_audio(44_100);
    assert_eq!(gb.run_for_dots(4096).stop, RunStop::Budget);
    assert!(!current.is_empty());
    assert_eq!(std::iter::from_fn(|| old.pop_stereo()).count(), queued);
    gb.disable_audio();
    let remaining = current.len();
    gb.run_for_dots(4096);
    assert_eq!(current.len(), remaining);
    let muted = gb.enable_audio(0);
    gb.run_for_dots(4096);
    assert!(muted.is_empty());
}

fn two_pulses() -> GameBoy {
    let mut gb = machine(&[0x18, 0xfe]);
    gb.edit().write(0xff26, 0).unwrap();
    gb.edit().write(0xff26, 0x80).unwrap();
    start_pulses(&mut gb);
    gb
}

fn start_pulses(gb: &mut GameBoy) {
    for (offset, value) in [
        (0x24, 0x77),
        (0x25, 0x12), // Pulse 1 on the left, pulse 2 on the right.
        (0x11, 0x80),
        (0x12, 0xf0),
        (0x13, 0xd6),
        (0x14, 0x86),
        (0x16, 0x40),
        (0x17, 0x70),
        (0x18, 0x23),
        (0x19, 0x87),
    ] {
        gb.edit().write(0xff00 | offset, value).unwrap();
    }
}

#[test]
fn a_muted_mix_starts_clean_after_apu_power_off_or_all_dacs_disconnecting() {
    // Compare a continuously attached monitor to a newly attached one at
    // the same sample phase. A stale high-pass filter leaves a transient.
    for power_off in [false, true] {
        let restart = |reconnect| {
            let mut gb = two_pulses();
            let queue = gb.enable_audio(44_100);
            let drain = || std::iter::from_fn(|| queue.pop_stereo()).collect::<Vec<_>>();
            let mute = Some([false, true, false, false]);
            gb.set_audio_monitor(mute);
            gb.run_for_dots(8192);
            assert!(drain().iter().any(|&(l, _)| l != 0));
            if power_off {
                // A power cycle between samples must also clear the filter.
                gb.edit().write(0xff26, 0).unwrap();
                gb.edit().write(0xff26, 0x80).unwrap();
            } else {
                gb.edit().write(0xff12, 0).unwrap();
                gb.edit().write(0xff17, 0).unwrap();
                gb.run_for_dots(1024);
                let silent = drain();
                assert!(!silent.is_empty());
                assert!(silent.into_iter().all(|pair| pair == (0, 0)));
            }
            if reconnect {
                gb.set_audio_monitor(None);
                gb.set_audio_monitor(mute);
            }
            start_pulses(&mut gb);
            gb.run_for_dots(8192);
            let samples = drain();
            assert!(samples.iter().any(|&(l, _)| l != 0));
            assert!(samples.iter().all(|&(_, r)| r == 0));
            samples
        };
        assert_eq!(restart(false), restart(true), "power_off={power_off}");
    }
}

#[test]
fn audio_monitor_keeps_the_last_mixer_samples_with_or_without_a_device() {
    let mut gb = two_pulses();
    let mut device = two_pulses();
    let mut plain = two_pulses();
    let playback = device.enable_audio(44_100);
    assert!(gb.inspect().audio_monitor().is_none());
    gb.set_audio_monitor(Some([false; 4]));
    device.set_audio_monitor(Some([true; 4]));
    for machine in [&mut gb, &mut device, &mut plain] {
        for _ in 0..8 {
            machine.run_for_dots(70_224);
        }
    }
    let m = gb.inspect().audio_monitor().unwrap();
    assert_eq!(m.sample_rate, 44_100);
    assert_eq!(m.samples().len(), 4096);
    assert_eq!(m.period_values[..2], [0x6d6, 0x723]);
    assert_eq!(m.levels[..2], [15, 7]);
    assert_eq!(m.duty, [2, 1]);
    assert!(m.samples().any(|s| s[0] == 15));
    assert!(m.samples().any(|s| s[1] == 7));
    assert!(m.samples().all(|s| s[2..] == [0, 0]));
    assert!(
        m.samples()
            .eq(device.inspect().audio_monitor().unwrap().samples())
    );
    assert!(!playback.is_empty());
    assert!(std::iter::from_fn(|| playback.pop_stereo()).all(|s| s == (0, 0)));
    assert_eq!(gb.inspect().pcm_samples(), plain.inspect().pcm_samples());
    assert_eq!(gb.inspect().audio(), plain.inspect().audio());
    assert!(gb.save_state_at(UNIX_EPOCH).unwrap() == plain.save_state_at(UNIX_EPOCH).unwrap());
    gb.enable_audio(0);
    gb.run_for_dots(8192);
    assert_eq!(gb.inspect().audio_monitor().unwrap().samples().len(), 0);
}

#[test]
fn audio_monitor_mutes_only_the_host_and_survives_restore_without_stale_samples() {
    let mut gb = two_pulses();
    let mut plain = two_pulses();
    let out = gb.enable_audio(48_000);
    let reference = plain.enable_audio(48_000);
    let muted = [true, false, false, false];
    gb.set_audio_monitor(Some(muted));
    for _ in 0..2 {
        gb.run_for_dots(32_768);
        plain.run_for_dots(32_768);
        let trace = gb.inspect().audio_monitor().unwrap();
        assert_eq!(trace.muted, muted);
        assert_eq!(trace.sample_rate, 48_000);
        assert_eq!(trace.samples().len(), out.len());
        assert!(trace.samples().any(|s| s[0] != 0));
        assert_eq!(gb.inspect().peek(0xff25), 0x12);
        assert_eq!(gb.inspect().pcm_samples(), plain.inspect().pcm_samples());
        assert!(std::iter::from_fn(|| out.pop_stereo()).all(|(l, _)| l == 0));
        assert!(std::iter::from_fn(|| reference.pop_stereo()).any(|(l, r)| l != 0 && r != 0));
        while reference.pop_stereo().is_some() {}
        let state = gb.save_state_at(UNIX_EPOCH).unwrap();
        assert!(state == plain.save_state_at(UNIX_EPOCH).unwrap());
        gb.load_state(&state).unwrap();
        plain.load_state(&state).unwrap();
        assert_eq!(gb.inspect().audio_monitor().unwrap().samples().len(), 0);
    }
    gb.run_for_dots(4096);
    plain.run_for_dots(4096);
    assert!(std::iter::from_fn(|| out.pop_stereo()).any(|(l, r)| l == 0 && r != 0));
    while out.pop_stereo().is_some() {}
    while reference.pop_stereo().is_some() {}
    gb.set_audio_monitor(None);
    assert!(gb.inspect().audio_monitor().is_none());
    gb.run_for_dots(4096);
    plain.run_for_dots(4096);
    assert!(!out.is_empty());
    assert!(
        std::iter::from_fn(|| out.pop_stereo()).eq(std::iter::from_fn(|| reference.pop_stereo()))
    );
    gb.set_audio_monitor(Some(muted));
    gb.run_for_dots(4096);
    gb.reset_power_on();
    let m = gb.inspect().audio_monitor().unwrap();
    assert_eq!(m.muted, muted);
    assert_eq!(m.samples().len(), 0);
}

#[test]
fn debugger_can_read_device_state_during_color_boot_without_mutating_the_machine() {
    let mut rom = vec![0; 0x8000];
    rom[0x134..0x138].copy_from_slice(b"TEST");
    rom[0x143] = 0x80;
    rom[0x146] = 3;
    rom[0x14b] = 0x33;
    let cart = Cartridge::try_from_bytes(rom).unwrap();
    assert_eq!(cart.title(), "TEST");
    assert!(cart.supports_cgb() && cart.supports_sgb());
    assert!(cart.export_battery(UNIX_EPOCH).is_none());
    let mut gb = GameBoy::with_cartridge(Model::Agb, cart, Some(vec![0; 0x900])).unwrap();
    gb.edit().write(0xff70, 7).unwrap();
    gb.edit().write(0xff40, 0).unwrap();
    gb.edit().write(0xff26, 0).unwrap();
    let before = gb.save_state_at(UNIX_EPOCH).unwrap();
    let view = gb.inspect();
    assert_eq!(gb.model(), Model::Agb);
    assert!(gb.has_boot_rom() && view.boot_mapped());
    assert_eq!(view.wram_bank(), 7);
    assert!(!view.video().enabled);
    assert_eq!(view.video().line, 0);
    assert_eq!(view.audio().nr52 & 0x80, 0);
    assert_eq!(view.pcm_samples(), [0; 4]);
    assert!(view.sgb2_bus().is_none());
    assert_eq!(gb.save_state_at(UNIX_EPOCH).unwrap(), before);
    gb.edit().write(0xff50, 1).unwrap();
    assert!(gb.has_boot_rom() && !gb.inspect().boot_mapped());
}

#[test]
fn editing_a_monochrome_machine_preserves_display_settings_and_reports_invalid_banks() {
    use vibe_emu_core::hardware::DmgBgpWriteSample;
    let mut gb = machine(&[]);
    let colors = [0xe8f8c0, 0x98b850, 0x506830, 0x182818];
    gb.set_dmg_palette(colors);
    gb.set_dmg_bgp_write_sample(DmgBgpWriteSample::BitwiseOr);
    gb.reset();
    assert_eq!(gb.inspect().dmg_palette(), colors);
    let err = gb
        .edit()
        .write_region(Region::VideoRam(1), 2, &[3])
        .unwrap_err();
    assert_eq!((err.region, err.offset), (Region::VideoRam(1), 2));
    assert!(err.to_string().contains("VideoRam(1)"));
    let err = gb.edit().write(0xfea0, 3).unwrap_err();
    assert_eq!(err.address, 0xfea0);
    assert!(err.to_string().contains("0xfea0"));
    assert_eq!(format!("{:03X}", BankMatch::Rom(256)), "100");
    assert_eq!(format!("{:X}", BankMatch::Boot), "BOOT");
    assert_eq!(format!("{:X}", BankMatch::Any), "*");
}

#[test]
fn tpp1_battery_round_trips_and_rejects_an_invalid_rtc_sidecar() {
    let mut rom = vec![0; 0x8000];
    rom[0x147..0x14b].copy_from_slice(&[0xbc, 1, 0xc1, 0x65]);
    rom[0x150..0x154].copy_from_slice(&[1, 0, 1, 0x0c]);
    let mut gb = GameBoy::with_cartridge(
        Model::default(),
        Cartridge::try_from_bytes(rom.clone()).unwrap(),
        None,
    )
    .unwrap();
    let image = gb.export_battery(UNIX_EPOCH).unwrap();
    assert!(image.rtc.is_some());
    gb.import_battery(
        &image,
        BatteryClock::CatchUpTo(UNIX_EPOCH + Duration::from_secs(60)),
    )
    .unwrap();
    // The TPP1 counter is stopped at power-on.
    assert_eq!(gb.export_battery(UNIX_EPOCH).unwrap(), image);
    let mut broken = image.clone();
    broken.rtc.as_mut().unwrap().truncate(5);
    assert!(gb.import_battery(&broken, BatteryClock::Emulated).is_err());
    assert_eq!(gb.export_battery(UNIX_EPOCH).unwrap(), image);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("clock.gb");
    std::fs::write(&path, rom).unwrap();
    std::fs::write(path.with_extension("rtc"), broken.rtc.unwrap()).unwrap();
    assert_eq!(
        Cartridge::from_file(path).unwrap_err().kind(),
        std::io::ErrorKind::InvalidData
    );
}

#[test]
fn mbc3_calibration_is_cartridge_specific_and_restored_by_checkpoints() {
    let mut untimed = Cartridge::try_from_bytes(vec![0; 0x8000]).unwrap();
    assert_eq!(untimed.mbc3_rtc_divisor_offset(), None);
    assert_eq!(
        untimed.set_mbc3_rtc_divisor_offset(0).unwrap_err().kind(),
        std::io::ErrorKind::InvalidInput
    );
    let mut rom = vec![0; 0x8000];
    rom[0x147] = 0x0f;
    let mut cart = Cartridge::try_from_bytes(rom.clone()).unwrap();
    assert_eq!(cart.mbc3_rtc_divisor_offset(), Some(0));
    cart.set_mbc3_rtc_divisor_offset(-69).unwrap();
    for invalid in [i32::MIN, -4_194_304] {
        assert!(cart.set_mbc3_rtc_divisor_offset(invalid).is_err());
    }
    let mut gb = GameBoy::with_cartridge(Model::Agb, cart, None).unwrap();
    gb.step();
    let phase = gb.inspect().rtc();
    let state = gb.save_state_at(UNIX_EPOCH).unwrap();
    gb.reset_power_on();
    assert_eq!(gb.cartridge().unwrap().mbc3_rtc_divisor_offset(), Some(-69));
    let mut other =
        GameBoy::with_cartridge(Model::Agb, Cartridge::try_from_bytes(rom).unwrap(), None).unwrap();
    other.load_state(&state).unwrap();
    assert_eq!(
        other.cartridge().unwrap().mbc3_rtc_divisor_offset(),
        Some(-69)
    );
    assert_eq!(other.inspect().rtc(), phase);
}
