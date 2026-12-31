use super::*;

#[test]
fn focus_changes_preserve_an_in_progress_worker_recording() {
    let (gb, _) = cloudrise(EmulationMode::ForceCgb);
    let (commands, rx) = mpsc::channel();
    // Leave the player idle throughout the capture. A pending picture
    // must not hide the final debugger stop or block the worker.
    let frames = display::Frames::default();
    let worker_frames = frames.clone();
    let (reply, reports) = mpsc::channel();
    let plan = recorder::Plan {
        frames: 2,
        pause_after: true,
        watch: None,
        options: Default::default(),
        progress: Default::default(),
        reply,
    };
    // Queue the activation pair at the first frame boundary. In particular,
    // an ordinary pause would finalize the capture before it had any data.
    for command in [
        EmuCommand::Run(Default::default(), execution::RunMode::Record(plan)),
        EmuCommand::Suspend(true),
        EmuCommand::Suspend(false),
    ] {
        commands.send(command).unwrap();
    }
    let worker = std::thread::Builder::new()
        .stack_size(ROM_LOADER_STACK_SIZE)
        .spawn(move || {
            run_emulator_thread(
                Arc::new(Mutex::new(gb)),
                Speed::Unlimited,
                true,
                EmuThreadChannels {
                    rx,
                    frames: worker_frames,
                },
                Default::default(),
            )
        })
        .unwrap();
    let report = reports.recv_timeout(Duration::from_secs(10));
    commands.send(EmuCommand::Shutdown).unwrap();
    worker.join().unwrap();
    let report = report.unwrap();
    assert_eq!(report.traces.len(), 2);
    assert_eq!(report.dots, 2 * 70_224);
    let (count, stopped, rumble) = frames.receive(&mut display::Screen::default());
    assert_eq!(count, 1);
    assert_eq!(rumble, Some(0));
    assert_eq!(stopped, Some(DebuggerPauseReason::Capture));
}

#[test]
fn a_conditional_stop_matches_in_a_recording_and_an_ordinary_run() {
    use ui::{condition::Condition, debugger::BreakpointRule};
    let point = BreakpointSpec {
        bank: BankMatch::Rom(0),
        addr: 0x0224,
    };
    let prepare = || {
        let mut run = execution::Execution::default();
        run.update(vec![BreakpointRule {
            point,
            condition: Some(Condition::parse("LY = 123 && A & %11 = 1").unwrap()),
        }]);
        run
    };
    let (mut plain, _) = cloudrise(EmulationMode::ForceCgb);
    let mut run = prepare();
    let start = plain.elapsed_dots();
    let stop = (0..100).find_map(|_| run.slice(&mut plain, 70_224).1);
    assert!(matches!(
        stop,
        Some(DebuggerPauseReason::Breakpoint { addr: 0x224, .. })
    ));
    assert_eq!(plain.inspect().peek(0xff44), 123);
    let elapsed = plain.elapsed_dots() - start;
    let (mut observed, _) = cloudrise(EmulationMode::ForceCgb);
    let (reply, rx) = mpsc::channel();
    let mut rec = recorder::Recorder::new(recorder::Plan {
        frames: 1,
        pause_after: true,
        watch: None,
        options: Default::default(),
        progress: Default::default(),
        reply,
    });
    rec.begin_frame(&mut observed);
    let stop = rec.slice(&mut observed, &mut prepare(), 70_224);
    assert!(matches!(
        stop,
        Some(DebuggerPauseReason::Breakpoint { addr: 0x224, .. })
    ));
    assert_eq!(observed.inspect().cpu(), plain.inspect().cpu());
    rec.end_frame(&mut observed, false);
    rec.finish();
    let report = rx.recv().unwrap();
    assert_eq!(report.dots, elapsed);
    let writes = report.traces[0]
        .events
        .iter()
        .filter(|e| {
            e.source == Some(point)
                && e.address == 0xff43
                && matches!(e.access, recorder::Access::Write(_))
        })
        .count();
    assert!(writes > 1);
    assert_eq!(report.code[&point].hits, writes as u64);
}

#[test]
fn cloudrise_draws_a_border_and_returns_control_to_the_first_pad() {
    use EmulationMode::*;
    use std::collections::HashSet;
    use vibe_emu_core::gameboy::Button;

    let (reference, _) = cloudrise(ForceCgb);
    let mut border = None;
    for mode in [AutoPreferSgb, ForceSgb2, ForceCgbSgb, CgbInitialSgbBorder] {
        let (mut gb, _) = cloudrise(mode);
        let hybrid = matches!(mode, ForceCgbSgb | CgbInitialSgbBorder);
        assert_eq!(gb.inspect().video().native_color, hybrid);
        let sgb = gb.inspect().sgb().expect("SGB screen");
        assert_eq!(sgb.command_host, mode != CgbInitialSgbBorder);
        assert_eq!((sgb.players, sgb.current_player), (1, 0));
        assert_eq!(sgb.unsupported_commands, 0);

        // Compare the entire SNES surround across two models, a live
        // color host and the one-time border import. The middle 20 × 18
        // cells must stay transparent to the game.
        let screen = gb.frame(FrameSource::Display);
        assert_eq!(screen.dimensions(), (256, 224));
        let mut surround = Vec::new();
        for (y, row) in screen.rows().enumerate() {
            if (40..184).contains(&y) {
                surround.extend_from_slice(&row[..48]);
                surround.extend_from_slice(&row[208..]);
            } else {
                surround.extend_from_slice(row);
            }
        }
        assert!(
            surround.iter().collect::<HashSet<_>>().len() >= 20,
            "{mode:?}"
        );
        if let Some(expected) = &border {
            assert!(&surround == expected, "border changed on {mode:?}");
        } else {
            border = Some(surround);
        }
        let game = gb.frame(FrameSource::GameArea);
        if hybrid {
            assert!(game.rows().eq(gb.frame(FrameSource::Lcd).rows()));
        } else {
            let colors = game.rows().flatten().collect::<HashSet<_>>();
            assert!((10..=13).contains(&colors.len()), "{mode:?}: {colors:?}");
        }
        if mode == CgbInitialSgbBorder {
            assert!(game.rows().eq(reference.frame(FrameSource::Lcd).rows()));
        }

        let x = gb.inspect().peek(0xc0a3);
        gb.set_buttons(Player::One, Buttons::default().with(Button::Right, true));
        for _ in 0..3 {
            run_headless_frame(&mut gb).unwrap();
        }
        assert_eq!(gb.inspect().peek(0xc0a3), x + 3, "{mode:?}");
    }
}

#[test]
fn cloudrise_loads_the_entire_bass_instrument_and_routes_both_sides() {
    let symbols = ui::debugger::RgbdsSymbols::parse(include_str!(
        "../../../../examples/cloudrise/Cloudrise.sym"
    ))
    .unwrap();
    let (_, instrument) = symbols.lookup_name("Reed").unwrap();
    for model in [EmulationMode::ForceDmg, EmulationMode::ForceCgb] {
        let (mut gb, _) = cloudrise(model);
        let view = gb.inspect();
        for offset in 0..16 {
            assert_eq!(view.peek(0xff30 + offset), view.peek(instrument + offset));
        }
        assert_eq!(view.peek(0xff25), 0xd7);
        gb.set_audio_monitor(Some([false; 4]));
        for _ in 0..8 {
            run_headless_frame(&mut gb).unwrap();
        }
        let tap = gb.inspect().audio_monitor().unwrap();
        let mut levels = [false; 16];
        for sample in tap.samples() {
            levels[sample[2] as usize] = true;
        }
        assert_eq!(levels, std::array::from_fn(|i| i <= 7));
        assert!(tap.samples().any(|sample| sample[1] > 0));
        assert!(tap.samples().any(|sample| sample[3] > 0));
    }
}

#[test]
fn live_view_preserves_the_recorded_event_stream_and_all_scanline_timings() {
    use recorder::{Live, Plan, Recorder, Report};
    for model in [EmulationMode::ForceDmg, EmulationMode::ForceCgb] {
        let (mut gb, _) = cloudrise(model);
        let (mut reference, _) = cloudrise(model);
        let feed = Live::default();
        let mut live = Recorder::live(feed.clone());
        let (reply, rx) = mpsc::channel();
        let mut profile = Recorder::new(Plan {
            frames: 1,
            pause_after: true,
            watch: None,
            progress: Default::default(),
            reply,
            options: Default::default(),
        });
        for (recorder, machine) in [(&mut live, &mut gb), (&mut profile, &mut reference)] {
            let mut run = execution::Execution::default();
            let frame = machine.frame(FrameSource::Display).number();
            recorder.begin_frame(machine);
            while machine.frame(FrameSource::Display).number() == frame {
                assert!(recorder.slice(machine, &mut run, 4096).is_none());
            }
            recorder.end_frame(machine, true);
        }
        profile.finish();
        let recording = rx.recv().unwrap();
        let mut recent = Report::default();
        assert!(feed.drain(&mut recent));
        let actual = &recent.traces[0];
        let expected = &recording.traces[0];
        assert_eq!(actual.lines.len(), 144);
        assert_eq!(actual.lines, expected.lines);
        assert_eq!(actual.dropped, 0);
        assert_eq!(actual.events.len(), expected.events.len());
        for (event, other) in actual.events.iter().zip(&expected.events) {
            assert_eq!(event, other);
        }
        assert_eq!(actual.pixels, expected.pixels);
        assert_eq!(gb.inspect().cpu(), reference.inspect().cpu());
    }
}

#[test]
fn cloudrise_ripple_return_cost_matches_the_assembled_code_and_bus() {
    use recorder::{
        Plan, Recorder,
        profiler::{Interval, Options},
    };
    use vibe_emu_core::{debug::CpuEvent, gameboy::StepKind};
    let symbols = ui::debugger::RgbdsSymbols::parse(include_str!(
        "../../../../examples/cloudrise/Cloudrise.sym"
    ))
    .unwrap();
    let (bank, addr) = symbols.lookup_name("Ripple").unwrap();
    let start = BreakpointSpec {
        bank: BankMatch::Rom(bank),
        addr,
    };
    let end = BreakpointSpec {
        addr: addr + 14,
        ..start
    };
    // RGBDS gbz80(7) instruction durations, independently of the profiler.
    // Ten instructions before RET take 16 M-cycles. The return takes four.
    // Each machine cycle is four dots in this normal-speed program.
    let expected = [
        (0x78, 1),
        (0x87, 1),
        (0x87, 1),
        (0x80, 1),
        (0x21, 3),
        (0x86, 2),
        (0xe6, 2),
        (0x6f, 1),
        (0x26, 2),
        (0x4e, 2),
        (0xc9, 4),
    ];
    for model in [EmulationMode::ForceDmg, EmulationMode::ForceCgb] {
        let (mut gb, _) = cloudrise(model);
        let (reply, rx) = mpsc::channel();
        let mut rec = Recorder::new(Plan {
            frames: 1,
            pause_after: true,
            watch: None,
            progress: Default::default(),
            reply,
            options: Options {
                intervals: vec![Interval { start, end }],
                ..Default::default()
            },
        });
        rec.begin_frame(&mut gb);
        assert!(
            rec.slice(&mut gb, &mut execution::Execution::default(), 70_224)
                .is_none()
        );
        assert!(rec.end_frame(&mut gb, true));
        rec.finish();
        let report = rx.recv().unwrap();
        let before_return = report.measurements[0].dots;
        let routine = report.routines[&start];
        assert_eq!(
            (before_return.count, before_return.min, before_return.max),
            (25, 64, 64)
        );
        assert_eq!((routine.hits, routine.min, routine.peak), (25, 80, 80));
        assert_eq!(report.code[&end].own, 25 * 16);
        assert_eq!(report.irq_entry, 28 * 20);
        assert_eq!(
            report.paths.iter().map(|node| node.stats.own).sum::<u64>(),
            report.dots - report.idle - report.irq_entry
        );

        assert!(matches!(
            gb.run_until(70_224, &[start.into()]).stop,
            RunStop::Breakpoint(_)
        ));
        assert!(!gb.inspect().cpu().double_speed);
        let entry = gb.elapsed_dots();
        let sp = gb.inspect().cpu().sp;
        let bus = Arc::new(Mutex::new(Vec::new()));
        let events = bus.clone();
        gb.set_cpu_observer(Some(Box::new(move |e| events.lock().unwrap().push(e))));
        for (opcode, cycles) in expected {
            let pc = gb.inspect().cpu().pc;
            if opcode == 0xc9 {
                assert_eq!(pc, end.addr);
                assert_eq!(gb.elapsed_dots() - entry, 64);
            }
            let result = gb.step();
            assert_eq!(result.kind, StepKind::Instruction { pc, opcode });
            assert_eq!(result.dots, cycles * 4, "opcode ${opcode:02X}");
        }
        gb.set_cpu_observer(None);
        let events = bus.lock().unwrap();
        let popped: Vec<_> = events
            .iter()
            .filter_map(|e| match *e {
                CpuEvent::Bus {
                    pc: Some(pc),
                    address,
                    value,
                    write: false,
                    ..
                } if pc == end.addr && (address == sp || address == sp.wrapping_add(1)) => {
                    Some(value)
                }
                _ => None,
            })
            .collect();
        assert_eq!(
            u16::from_le_bytes(popped.try_into().unwrap()),
            gb.inspect().cpu().pc
        );
        assert_eq!(gb.elapsed_dots() - entry, 80);
        assert_eq!(gb.inspect().cpu().sp, sp + 2);
    }
}

#[test]
fn live_viewer_is_bounded_and_cloudrise_responds_on_both_models() {
    use recorder::{Access, Live, Recorder, Report};
    use vibe_emu_core::gameboy::Button;
    for mode in [EmulationMode::ForceCgb, EmulationMode::ForceDmg] {
        let (mut gb, _) = cloudrise(mode);
        let (mut reference, _) = cloudrise(mode);
        let monitored = gb.enable_audio(44_100);
        let playback = reference.enable_audio(44_100);
        gb.set_audio_monitor(Some([false; 4]));
        let feed = Live::default();
        let mut recorder = Recorder::live(feed.clone());
        let mut run = execution::Execution::default();
        let mut live = Report::default();
        let keys = Buttons::default().with(Button::Right, true);
        let x = gb.inspect().peek(0xc0a3);
        gb.set_buttons(Player::One, keys);
        reference.set_buttons(Player::One, keys);
        for i in 1..=4 {
            recorder.begin_frame(&mut gb);
            assert!(recorder.slice(&mut gb, &mut run, 70_224).is_none());
            assert!(!recorder.end_frame(&mut gb, true));
            run_headless_frame(&mut reference).unwrap();
            assert_eq!(gb.elapsed_dots(), reference.elapsed_dots());
            // Cloudrise spends much of the frame in HALT. Live tracing
            // and the unmuted Sound Viewer must leave the music intact.
            assert!(playback.len() > 700);
            for sample in 0..playback.len() {
                assert_eq!(
                    monitored.pop_stereo(),
                    playback.pop_stereo(),
                    "{mode:?} frame {i}, sample {sample}"
                );
            }
            assert!(monitored.is_empty());
            assert_eq!(gb.inspect().peek(0xc0a3), x + i);
            if i >= 3 {
                assert!(feed.drain(&mut live));
                assert_eq!(live.traces.len(), 2);
                assert_eq!(live.traces[1].number, gb.frame(FrameSource::Lcd).number());
                assert_eq!(live.traces[0].number + 1, live.traces[1].number);
            }
        }
        assert!(!feed.drain(&mut live));
        let trace = &live.traces[1];
        let mut pixels = Vec::new();
        reference.frame(FrameSource::Lcd).copy_to(&mut pixels);
        assert_eq!(trace.pixels, pixels);
        assert_eq!(trace.lines.len(), 144);
        let count = |addr| {
            trace
                .events
                .iter()
                .filter(|e| e.address == addr && matches!(e.access, Access::Interrupt { .. }))
                .count()
        };
        assert_eq!((count(0x40), count(0x48)), (1, 27));
        assert!(trace.events.iter().any(|e| e.access == Access::Halt(true)));
        assert!(trace.events.iter().any(|e| e.access == Access::Halt(false)));
        let dma: Vec<_> = trace
            .events
            .iter()
            .filter(|e| matches!(e.access, Access::Dma { .. }))
            .collect();
        assert_eq!(dma.len(), 160);
        for (i, e) in dma.iter().enumerate() {
            assert_eq!(e.address, 0xfe00 + i as u16);
            assert!(e.previous.is_some());
            assert!(e.beam.is_some());
        }
        assert!(dma.windows(2).all(|p| p[0].dot + 4 == p[1].dot));
        assert!(!recorder.disconnected());
        drop(feed);
        assert!(recorder.disconnected());
    }
}
