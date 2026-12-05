//! Release contracts exercised through the supported library surface.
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
    serial::SerialEvent,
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
    assert_eq!(
        Cartridge::try_from_bytes(vec![0; 50]).unwrap_err(),
        CartridgeError::ShortHeader(50)
    );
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
    assert!(normalize_boot_rom(model, vec![0; 256]).is_err());
    let c = Cartridge::from_bytes(vec![0; 0x8000]);
    let gb = GameBoy::with_cartridge(Model::default(), c, Some(vec![0xcd; 256])).unwrap();
    assert_eq!(gb.inspect().cpu().pc, 0);
    assert_eq!(gb.inspect().rom_mapping(0), Some(BankMatch::Boot));
    assert_eq!(gb.inspect().peek(0), 0xcd);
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
    // Written by the baseline (647414c) after seven NOPs, an SB write and a WRAM edit.
    let archive = include_bytes!("reference_data/state-v1-0.0.3.zip");
    let mut archive = zip::ZipArchive::new(Cursor::new(archive)).unwrap();
    let mut bytes = Vec::new();
    archive
        .by_index(0)
        .unwrap()
        .read_to_end(&mut bytes)
        .unwrap();
    let mut gb = machine(&[]);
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
