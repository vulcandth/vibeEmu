//! Real command inputs, worker stops and independently captured BGB register values.
//! See scripts/check_debugger_stops.py for the optional reference run.
use super::*;
use crate::{
    execution::Execution,
    ui::{address::hex_word, condition::Condition, debugger::BreakpointRule},
};
use egui::{Key, Modifiers};
use vibe_emu_core::watchpoints::{Watchpoint, WatchpointTrigger};

const STOPS: &str = include_str!("../../tests/fixtures/commands.txt");

fn machine() -> GameBoy {
    let rom = include_bytes!("../../tests/fixtures/commands.gb");
    GameBoy::with_cartridge(
        Model::default(),
        Cartridge::try_from_bytes(rom.to_vec()).unwrap(),
        None,
    )
    .unwrap()
}

fn state(gb: &GameBoy) -> String {
    let view = gb.inspect();
    let c = view.cpu();
    let Some(BankMatch::Rom(bank)) = view.rom_mapping(0x4000) else {
        panic!("expected cartridge mapping")
    };
    format!(
        "{:04X} {:04X} {:02X}{:02X} {:02X}{:02X} {:02X}{:02X} {:02X}{:02X} {bank:02X} {:02X} {}",
        c.pc,
        c.sp,
        c.a,
        c.f,
        c.b,
        c.c,
        c.d,
        c.e,
        c.h,
        c.l,
        view.peek(0xc000),
        u8::from(c.halted)
    )
}

fn cases() -> impl Iterator<Item = (&'static str, &'static str, &'static str)> {
    STOPS
        .lines()
        .filter(|s| !s.is_empty() && !s.starts_with('#'))
        .map(|s| {
            let (kind, rest) = s.split_once(' ').unwrap();
            let (query, values) = rest.split_once(' ').unwrap();
            (kind, query, values.trim())
        })
}

fn expected(query: &str) -> &'static str {
    cases()
        .find(|&(kind, q, _)| kind == "br" && q == query)
        .unwrap()
        .2
}

fn rule(query: &str) -> BreakpointRule {
    let (location, condition) = query.split_once('/').map_or((query, None), |(l, c)| {
        (l, Some(Condition::parse(c).unwrap()))
    });
    let (bank, addr) = location
        .split_once(':')
        .map_or((BankMatch::Any, location), |(b, a)| {
            (BankMatch::Rom(hex_word(b).unwrap()), a)
        });
    BreakpointRule {
        point: BreakpointSpec {
            bank,
            addr: hex_word(addr).unwrap(),
        },
        condition,
    }
}

fn run_to(gb: &mut GameBoy, query: &str) {
    let mut execution = Execution::default();
    let mut points = vec![rule(query)];
    if !query.starts_with("0280") {
        // BGB uses this sentinel to catch runs which miss the requested bank.
        points.push(rule("0280"));
    }
    execution.update(points);
    for _ in 0..100 {
        if let Some(reason) = execution.slice(gb, 4096).1 {
            assert!(
                matches!(reason, DebuggerPauseReason::Breakpoint { .. }),
                "{query}: {reason:?}"
            );
            return;
        }
    }
    panic!("did not reach {query} from the fixture entry point");
}

fn watch(query: &str) -> Watchpoint {
    let mut fields = query.split('/');
    let addr = hex_word(fields.next().unwrap()).unwrap();
    let value_match = ui::address::hex_byte(fields.next().unwrap());
    let trigger = fields.next().unwrap();
    Watchpoint {
        id: 33,
        enabled: true,
        range: addr..=addr,
        on_read: trigger == "r",
        on_write: trigger == "w",
        on_jump: trigger == "j",
        on_execute: trigger == "x",
        value_match,
        message: None,
    }
}

#[test]
fn command_rom_matches_bgb_registers_mapping_and_responsible_instructions() {
    let mut count = 0;
    for (kind, query, values) in cases() {
        let mut gb = machine();
        match (kind, query) {
            ("br", "0214") => {
                // BGB can break at the PC while asleep. Our pre-execution
                // rules wait until a fetch, so inspect HALT via Step into.
                run_to(&mut gb, "0213");
                debug_run::step_instruction(&mut gb, GameBoy::step);
            }
            ("br", _) => run_to(&mut gb, query),
            ("wp", _) => {
                // BGB reports the state before the access. Our watchpoints
                // preserve the origin and the completed instruction's effect.
                let (trigger, after) = match query {
                    "0161//x" => (WatchpointTrigger::Execute, "0180"),
                    "0180//j" => (WatchpointTrigger::Jump, "0180"),
                    "C000/02/w" => (WatchpointTrigger::Write, "0170"),
                    _ => unreachable!(),
                };
                let origin = values.split_whitespace().next().unwrap();
                run_to(&mut gb, origin);
                assert_eq!(state(&gb), values, "{query} before");
                let rule = watch(query);
                let address = *rule.range.start();
                gb.set_watchpoints(vec![rule]);
                let (_, stop) = Execution::default().slice(&mut gb, 128);
                assert!(
                    matches!(stop, Some(DebuggerPauseReason::Watchpoint {
                    id: 33, trigger: t, addr, pc, ..
                }) if t == trigger && addr == address && pc == hex_word(origin)),
                    "{query}"
                );
                assert_eq!(state(&gb), expected(after), "{query} after");
                count += 1;
                continue;
            }
            _ => unreachable!(),
        }
        assert_eq!(state(&gb), values, "{kind} {query}");
        count += 1;
    }
    assert_eq!(count, 53);
}

#[test]
fn saved_exception_choices_stop_on_the_instructions_reported_by_bgb() {
    let mut count = 0;
    for line in include_str!("../../tests/fixtures/exceptions.txt").lines() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut fields = line.split_whitespace();
        let [key, _flag, system, entry, origin] = std::array::from_fn(|_| fields.next().unwrap());
        assert!(fields.next().is_none());
        let mut gb = machine();
        match system {
            "DMG" => (),
            "SGB" => gb.enable_sgb_extensions(),
            _ => panic!("unknown fixture system {system}"),
        }
        let pref: UiConfig = toml::from_str(&format!(r#"exceptions = ["{key}"]"#)).unwrap();
        pref.exceptions.install(&mut gb);
        let [lo, hi] = hex_word(entry).unwrap().to_le_bytes();
        gb.edit()
            .write_region(vibe_emu_core::debug::Region::Rom(0), 0x160, &[0xc3, lo, hi])
            .unwrap();
        let sentinel = Breakpoint {
            address: 0x0280,
            bank: BankMatch::Any,
        };
        let result = gb.run_until(70_224, &[sentinel]);
        let RunStop::Watchpoint(hit) = result.stop else {
            panic!("{key}: {result:?}");
        };
        assert_eq!(hit.pc, hex_word(origin), "{key}: {hit:?}");
        assert!(exceptions::kind(hit.id).is_some());
        count += 1;
    }
    assert_eq!(count, 12);
}

/// Let the real emulation worker consume actions, including deferred input,
/// live observation and pauses. The harness normally inspects commands itself.
struct Session {
    screen: Desktop,
    worker: Option<thread::JoinHandle<()>>,
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.screen.app.emu_tx.send(EmuCommand::Shutdown);
        if !thread::panicking() {
            self.worker.take().unwrap().join().unwrap();
        }
    }
}

impl Session {
    fn new(at: &str) -> Self {
        let mut s = Desktop::new();
        let mut gb = machine();
        run_to(&mut gb, at);
        assert_eq!(state(&gb), expected(at));
        **s.app.gb.lock().unwrap() = gb;
        s.app.ui_config.preferences.workspace = Workspace::Develop;
        s.size = desktop::DEVELOP;
        s.app.current_rom_path =
            Some(workspace().join("crates/vibe-emu-ui/tests/fixtures/commands.gb"));
        s.app.debugger_state = DebuggerState::default();
        s.app
            .debugger_state
            .load_symbols_for_rom_path(s.app.current_rom_path.as_deref());
        s.stop(DebuggerPauseReason::Manual);
        s.settle();
        let worker = s.spawn_worker();
        Self {
            screen: s,
            worker: Some(worker),
        }
    }

    fn wait(&mut self) -> DebuggerPauseReason {
        let s = &mut self.screen;
        let deadline = Instant::now() + Duration::from_secs(5);
        while !s.app.paused {
            s.app.poll_frames();
            assert!(Instant::now() < deadline, "worker did not pause");
            thread::sleep(Duration::from_millis(1));
        }
        s.settle();
        s.app.debugger_state.pause_reason().unwrap()
    }

    fn check(&mut self, query: &str) {
        let s = &self.screen;
        let gb = s.app.gb.lock().unwrap();
        assert_eq!(
            state(&gb),
            expected(query),
            "{query} ({})",
            s.app.debugger_status()
        );
        assert_eq!(
            s.app.debugger_snapshot.as_ref().unwrap().cpu.pc,
            gb.inspect().cpu().pc,
            "stale UI after {query}"
        );
    }

    fn step(&mut self, key: Key, query: &str) {
        self.screen.key(key);
        let reason = self.wait();
        self.check(query);
        assert_eq!(reason, DebuggerPauseReason::Step, "{key:?} to {query}");
    }

    fn select(&mut self, addr: &str) {
        let s = &mut self.screen;
        s.shortcut(Modifiers::COMMAND, Key::G);
        s.pass(vec![Event::Text(addr.to_owned())]);
        s.key(Key::Enter);
        assert_eq!(
            s.app.debugger_state.cursor().unwrap().addr,
            hex_word(addr).unwrap()
        );
    }
}

#[test]
fn step_into_over_out_conditional_calls_and_restarts() {
    let mut s = Session::new("0160");
    for (key, dest) in [
        (Key::F7, "0161"),
        (Key::F7, "0180"),
        (Key::F3, "0181"),
        (Key::F3, "0184"),
        (Key::F8, "0164"),
        (Key::F7, "0165"),
        (Key::F3, "0168"),
        (Key::F3, "016B"),
        (Key::F3, "016C"),
        (Key::F7, "016D"),
        (Key::F3, "0170"),
        (Key::F3, "0171"),
        (Key::F3, "01A0"),
        (Key::F7, "01A2"),
        (Key::F7, "01B0"),
        (Key::F7, "01B1"),
        (Key::F7, "01B2"),
        (Key::F3, "01B5/SP=$DFFC"),
        (Key::F8, "01A5"),
    ] {
        s.step(key, dest);
    }
}

#[test]
fn live_partial_frame_follows_the_newest_write_across_run_and_step() {
    let mut session = Session::new("0160");
    session.screen.app.develop_layout.focus(Panel::Events);
    session.screen.settle();
    session.select("016D");
    session.step(Key::F4, "016D");
    let update = |s: &mut Desktop| {
        s.app.analysis.poll(&s.ctx, &mut s.app.debugger_state);
        s.settle();
        s.single_line("Frame 1 (partial)");
    };
    update(&mut session.screen);
    session.step(Key::F7, "0170");
    let s = &mut session.screen;
    update(s);
    // The last row is far below the initially visible writes from CALL.
    let row = s.label("C000").y;
    s.label_in_row("00:016D", Some(row));
    s.label_in_row("02", Some(row));
    s.view = View::Tool(Panel::Events);
    s.size = vec2(320.0, 240.0);
    s.settle();
    s.single_line("#1*");
}

#[test]
fn interrupt_entry_reti_halt_and_banked_return_with_live_viewer() {
    let mut s = Session::new("0208");
    let live = recorder::Live::default();
    s.screen
        .app
        .emu_tx
        .send(EmuCommand::LiveEvents(Some(live.clone())))
        .unwrap();
    s.step(Key::F7, "0209");
    s.step(Key::F7, "0040");
    s.step(Key::F8, "020A");
    s.step(Key::F3, "020D");
    s.select("0213");
    s.step(Key::F4, "0213");
    s.step(Key::F7, "0214");
    s.step(Key::F7, "0040/C=3");
    s.step(Key::F8, "0214/C=4");
    s.select("0245");
    s.step(Key::F4, "0245");
    s.step(Key::F3, "0248");
    s.step(Key::F7, "0280");
    s.screen.shortcut(Modifiers::SHIFT, Key::F7);
    assert_eq!(s.wait(), DebuggerPauseReason::Frame);
    assert!(live.drain(&mut recorder::Report::default()));
}

#[test]
fn disassembly_navigation_survives_worker_steps_without_capturing_live_input() {
    for view in [View::Desktop, View::Debugger] {
        let mut s = Session::new("0160");
        s.screen.view = view;
        s.screen.settle();
        s.select("0161");
        s.step(Key::F4, "0161");
        s.screen.key(Key::ArrowDown);
        assert_eq!(s.screen.app.debugger_state.cursor().unwrap().addr, 0x0164);
        s.step(Key::F7, "0180");
        s.step(Key::F8, "0164");
        s.screen.key(Key::ArrowUp);
        assert_eq!(s.screen.app.debugger_state.cursor().unwrap().addr, 0x0161);
        s.step(Key::F7, "0165");
        s.step(Key::F3, "0168");
        s.step(Key::F3, "016B");
        s.screen.key(Key::ArrowUp);
        assert_eq!(s.screen.app.debugger_state.cursor().unwrap().addr, 0x0168);
        s.screen.toggle_pause();
        assert!(!s.screen.app.paused);
        assert!(!s.screen.ctx.egui_wants_keyboard_input());
    }
}

#[test]
fn a_reset_keeps_local_pauses_and_discards_the_old_breakpoint_location() {
    use DebuggerPauseReason::*;
    for (reason, expected) in [
        (Manual, Manual),
        (Fault, Inspection),
        (
            Breakpoint {
                bank: BankMatch::Rom(0),
                addr: 0x0180,
            },
            Inspection,
        ),
    ] {
        let mut session = Session::new("0180");
        let s = &mut session.screen;
        s.stop(reason);
        s.app.dispatch_action(&s.ctx, Action::Reset);
        let deadline = Instant::now() + Duration::from_secs(5);
        while s.app.debugger_snapshot.is_none() {
            s.app.poll_frames();
            assert!(
                Instant::now() < deadline,
                "worker did not acknowledge reset"
            );
            thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(s.app.debugger_snapshot.as_ref().unwrap().cpu.pc, 0x100);
        assert_eq!(s.app.debugger_state.pause_reason(), Some(expected));
        s.settle();
        let picture = s.image_rect(|r| r.width() >= 160.0 && r.height() >= 144.0);
        s.click_at(picture.center());
        assert_eq!(s.app.paused, reason == Manual);
    }
}

#[test]
fn peer_pause_preserves_the_workers_run_to_cursor_and_prevents_a_local_step() {
    let mut session = Session::new("0161");
    session.select("0180");
    let s = &mut session.screen;
    let peer = s.connect_peer(true);
    for action in [Action::StepInto, Action::StepOver] {
        assert!(!s.app.action_enabled(action));
        s.app.dispatch_action(&s.ctx, action);
        assert_eq!(s.app.gb.lock().unwrap().inspect().cpu().pc, 0x161);
    }
    s.app.dispatch_action(&s.ctx, Action::RunToCursor);
    assert_eq!(
        s.app.debugger_state.pause_reason(),
        Some(DebuggerPauseReason::Remote)
    );
    let (reply, query) = mpsc::channel();
    s.app
        .emu_tx
        .send(EmuCommand::Inspect {
            memory: false,
            reply,
        })
        .unwrap();
    assert_eq!(
        query.recv_timeout(Duration::from_secs(5)).unwrap().cpu.pc,
        0x161
    );
    peer.set_paused(false);
    s.wait_for_link(|status| status.connected() && !status.peer_paused());
    assert!(!s.app.paused);
    session.wait();
    session.check("0180");
}

#[test]
fn reset_releases_a_real_partner_pause_only_after_resetting_the_cartridge() {
    let mut session = Session::new("0180");
    let s = &mut session.screen;
    let _peer = s.connect_peer(true);
    s.app.dispatch_action(&s.ctx, Action::TogglePause);
    assert_eq!(
        s.app.debugger_state.pause_reason(),
        Some(DebuggerPauseReason::Remote)
    );
    // The first fetch after the worker resumes must be the new entry point.
    s.app
        .emu_tx
        .send(EmuCommand::UpdateBreakpoints(vec![
            rule("0100"),
            rule("0180"),
        ]))
        .unwrap();
    s.app.dispatch_action(&s.ctx, Action::Reset);
    assert_eq!(s.app.link.status(), &LinkStatus::Disconnected);
    assert!(s.app.link_clock.lock().unwrap().is_none());
    assert!(!s.app.paused);
    assert!(matches!(
        session.wait(),
        DebuggerPauseReason::Breakpoint { addr: 0x100, .. }
    ));
}

#[test]
fn clicking_the_game_runs_through_the_current_breakpoint_and_stops_at_the_next_access() {
    let mut s = Session::new("0161");
    for addr in ["0161", "0180"] {
        s.select(addr);
        s.screen.key(Key::F2);
    }
    s.screen.toggle_pause();
    assert!(matches!(
        s.wait(),
        DebuggerPauseReason::Breakpoint { addr: 0x180, .. }
    ));
    s.check("0180");
    s.screen
        .app
        .gb
        .lock()
        .unwrap()
        .set_watchpoints(vec![watch("C000/02/w")]);
    let game = s
        .screen
        .image_rect(|r| r.width() >= 160.0 && r.height() >= 144.0);
    s.screen.click_at(game.center());
    // The fixture calls Outer twice. Ignore only the instruction we're
    // leaving. A second visit to the same address must still break.
    assert!(matches!(
        s.wait(),
        DebuggerPauseReason::Breakpoint { addr: 0x180, .. }
    ));
    assert_eq!(s.screen.app.gb.lock().unwrap().inspect().cpu().b, 1);
    s.screen.click_at(game.center());
    assert!(matches!(
        s.wait(),
        DebuggerPauseReason::Watchpoint {
            addr: 0xc000,
            value: Some(2),
            ..
        }
    ));
    s.check("0170");
}

#[test]
fn run_and_cursor_skip_current_break_then_rearm_across_ignored_hits() {
    let mut s = Session::new("0161");
    s.select("0161");
    s.screen.key(Key::F2);
    s.select("0180");
    s.screen.key(Key::F2);
    s.screen.toggle_pause();
    assert!(matches!(
        s.wait(),
        DebuggerPauseReason::Breakpoint { addr: 0x180, .. }
    ));
    s.check("0180");
    s.screen
        .app
        .gb
        .lock()
        .unwrap()
        .set_watchpoints(vec![watch("C000/02/w")]);
    s.select("0170");
    s.screen.key(Key::F2);
    s.screen.shortcut(Modifiers::SHIFT, Key::F4);
    assert_eq!(s.wait(), DebuggerPauseReason::Step);
    s.check("0170");
    s.select("0280");
    s.screen.key(Key::F2);
    s.screen.key(Key::F4);
    assert!(matches!(
        s.wait(),
        DebuggerPauseReason::Breakpoint { addr: 0x180, .. }
    ));
    // This time the routine was called after the first interrupt.
    assert_eq!(s.screen.app.gb.lock().unwrap().inspect().cpu().c, 3);
    s.screen.toggle_pause();
    assert!(matches!(
        s.wait(),
        DebuggerPauseReason::Breakpoint { addr: 0x280, .. }
    ));
    s.check("0280");
    s.screen.toggle_pause();
    assert!(matches!(
        s.wait(),
        DebuggerPauseReason::Breakpoint { addr: 0x280, .. }
    ));
    s.check("0280/B=2");
}

#[test]
fn inspect_an_inactive_bank_and_stop_when_the_game_maps_it() {
    let point = BreakpointSpec {
        bank: BankMatch::Rom(2),
        addr: 0x4005,
    };
    for permanent in [true, false] {
        let mut session = Session::new("0245");
        let s = &mut session.screen;
        s.shortcut(Modifiers::COMMAND, Key::G);
        s.pass(vec![Event::Text("02:4005".into())]);
        s.key(Key::Enter);
        assert_eq!(s.app.debugger_state.cursor(), Some(point));
        assert!(s.output.shapes.iter().any(|shape| {
            matches!(&shape.shape, egui::Shape::Text(t) if t.galley.text().contains("02:4005  1C")
                && t.galley.text().contains("inc e"))
        }));
        assert_eq!(state(&s.app.gb.lock().unwrap()), expected("0245"));
        assert_eq!(
            s.app
                .debugger_snapshot
                .as_ref()
                .unwrap()
                .debugger
                .active_rom_bank,
            1
        );
        assert!(!s.app.action_enabled(Action::JumpToCursor));
        assert!(!s.app.action_enabled(Action::CallCursor));
        assert!(s.app.action_enabled(Action::RunToCursor));
        s.key(Key::ArrowDown);
        assert_eq!(
            s.app.debugger_state.cursor(),
            Some(BreakpointSpec {
                addr: 0x4006,
                ..point
            })
        );
        s.key(Key::ArrowUp);
        if permanent {
            s.key(Key::F2);
            assert_eq!(s.app.debugger_state.has_breakpoint(&point), Some(true));
            s.toggle_pause();
            assert_eq!(
                session.wait(),
                DebuggerPauseReason::Breakpoint {
                    bank: point.bank,
                    addr: point.addr,
                }
            );
        } else {
            s.key(Key::F4);
            assert_eq!(session.wait(), DebuggerPauseReason::Step);
        }
        session.check("02:4005");
        let s = &mut session.screen;
        assert!(s.app.action_enabled(Action::JumpToCursor));
        // Bank 1 has a different instruction at the live PC. It is not
        // the current instruction and must not inherit the stop marker.
        s.shortcut(Modifiers::COMMAND, Key::G);
        s.pass(vec![Event::Text("01:4005".into())]);
        s.key(Key::Enter);
        assert!(s.output.shapes.iter().any(|shape| {
            matches!(&shape.shape, egui::Shape::Text(t) if t.galley.text().starts_with("  01:4005  1D")
                && t.galley.text().contains("dec e"))
        }));
        s.click("PC");
        assert_eq!(s.app.debugger_state.cursor(), Some(point));
        session.check("02:4005");
    }
}

#[test]
fn wildcard_cursor_and_breakpoint_follow_a_bank_switch() {
    for permanent in [false, true] {
        let mut session = Session::new("0245");
        let s = &mut session.screen;
        s.shortcut(Modifiers::COMMAND, Key::G);
        s.pass(vec![Event::Text("*:4005".into())]);
        s.key(Key::Enter);
        let point = BreakpointSpec {
            bank: BankMatch::Any,
            addr: 0x4005,
        };
        assert_eq!(s.app.debugger_state.cursor(), Some(point));
        if permanent {
            s.key(Key::F2);
            assert_eq!(s.app.debugger_state.has_breakpoint(&point), Some(true));
            s.toggle_pause();
            assert_eq!(
                session.wait(),
                DebuggerPauseReason::Breakpoint {
                    bank: BankMatch::Any,
                    addr: 0x4005
                }
            );
            assert_eq!(session.screen.app.debugger_state.cursor(), Some(point));
            session.screen.key(Key::F2);
            assert_eq!(
                session.screen.app.debugger_state.has_breakpoint(&point),
                Some(false)
            );
        } else {
            s.key(Key::F4);
            assert_eq!(session.wait(), DebuggerPauseReason::Step);
            assert_eq!(
                session.screen.app.debugger_state.cursor().unwrap().bank,
                BankMatch::Rom(2)
            );
        }
        session.check("02:4005");
    }
}

#[test]
fn jumps_calls_stack_returns_and_sleep_recovery_are_explicit_edits() {
    let mut s = Session::new("0161");
    let dots = s.screen.app.gb.lock().unwrap().elapsed_dots();
    s.select("0180");
    s.screen.shortcut(Modifiers::SHIFT, Key::F6);
    s.check("0180");
    {
        let gb = s.screen.app.gb.lock().unwrap();
        assert_eq!(gb.inspect().peek(0xdffc), 0x61);
        assert_eq!(gb.inspect().peek(0xdffd), 1);
    }
    s.screen.shortcut(Modifiers::COMMAND, Key::F8);
    s.check("0161");
    assert_eq!(s.screen.app.gb.lock().unwrap().elapsed_dots(), dots);
    s.select("02A0");
    s.screen.key(Key::F6);
    for _ in 0..5 {
        s.screen.key(Key::F7);
    }
    assert!(s.screen.app.gb.lock().unwrap().inspect().cpu().halted);
    s.select("02C0");
    s.screen.key(Key::F6);
    s.screen.key(Key::F7);
    assert_eq!(s.wait(), DebuggerPauseReason::Fault);
    s.select("0161");
    s.screen.key(Key::F6);
    s.step(Key::F7, "0180");
    s.screen
        .app
        .gb
        .lock()
        .unwrap()
        .edit()
        .set_register(RegisterId::SP, 0x163);
    s.select("0186");
    let before = state(&s.screen.app.gb.lock().unwrap());
    s.screen.shortcut(Modifiers::SHIFT, Key::F6);
    let gb = s.screen.app.gb.lock().unwrap();
    assert_eq!(state(&gb), before);
    assert_eq!(gb.inspect().peek(0x161), 0xcd);
    assert!(s.screen.app.debugger_status().contains("below SP"));
}

#[test]
fn step_over_honors_breaks_on_the_first_instruction_and_the_call_itself() {
    let mut s = Session::new("0161");
    s.select("0180");
    s.screen.key(Key::F2);
    s.screen.key(Key::F3);
    assert!(matches!(
        s.wait(),
        DebuggerPauseReason::Breakpoint { addr: 0x180, .. }
    ));
    s.check("0180");
    let mut s = Session::new("0161");
    s.screen
        .app
        .gb
        .lock()
        .unwrap()
        .set_watchpoints(vec![watch("0161//x")]);
    s.screen.key(Key::F3);
    assert!(matches!(
        s.wait(),
        DebuggerPauseReason::Watchpoint {
            pc: Some(0x161),
            ..
        }
    ));
    s.check("0180");
}

#[test]
fn step_out_dispatch_and_real_breakpoints_inside_recursive_step_over() {
    let mut s = Session::new("0010");
    s.step(Key::F8, "0171");
    s.select("01B2");
    s.step(Key::F4, "01B2");
    s.select("01B5");
    s.screen.key(Key::F2);
    s.screen.key(Key::F3);
    assert!(matches!(
        s.wait(),
        DebuggerPauseReason::Breakpoint { addr: 0x1b5, .. }
    ));
    s.check("01B5"); // explicit rule wins, even on the inner return
    s.screen.toggle_pause();
    assert!(matches!(
        s.wait(),
        DebuggerPauseReason::Breakpoint { addr: 0x1b5, .. }
    ));
    s.check("01B5/SP=$DFFC");
}

#[test]
fn ignoring_all_breaks_is_temporary_and_pause_still_works() {
    let mut s = Session::new("0280");
    let entry = s.screen.app.debugger_state.cursor().unwrap();
    assert_eq!(entry.addr, 0x280);
    s.screen.key(Key::F2);
    assert_eq!(
        s.screen.app.debugger_state.has_breakpoint(&entry),
        Some(true)
    );
    s.screen
        .app
        .gb
        .lock()
        .unwrap()
        .set_watchpoints(vec![watch("0280//x")]);
    let old_frame = s
        .screen
        .app
        .gb
        .lock()
        .unwrap()
        .frame(FrameSource::Display)
        .number();
    s.screen.shortcut(Modifiers::SHIFT, Key::F9);
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        s.screen.app.poll_frames();
        assert!(!s.screen.app.paused, "{}", s.screen.app.debugger_status());
        let new_frame = s
            .screen
            .app
            .gb
            .lock()
            .unwrap()
            .frame(FrameSource::Display)
            .number();
        if new_frame > old_frame {
            break;
        }
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(1));
    }
    s.screen.toggle_pause();
    assert_eq!(s.wait(), DebuggerPauseReason::Manual);
    // Pause may have landed on either instruction of the loop.
    s.select("0280");
    s.screen.key(Key::F6);
    s.screen.toggle_pause();
    assert!(matches!(
        s.wait(),
        DebuggerPauseReason::Watchpoint {
            trigger: WatchpointTrigger::Execute,
            pc: Some(0x280),
            ..
        }
    ));
    assert_eq!(
        s.screen.app.debugger_state.has_breakpoint(&entry),
        Some(true)
    );
    assert_eq!(s.screen.app.debugger_state.cursor(), Some(entry));
}

#[test]
fn exception_preferences_survive_restart_and_reveal_the_source_in_play() {
    let mut session = Session::new("0160");
    let s = &mut session.screen;
    s.click("Debug");
    s.click("Exceptions…");
    assert!(s.app.show_options);
    assert_eq!(s.app.options_tab, OptionsTab::Exceptions);
    s.view = View::Settings;
    s.size = vec2(700., 520.);
    s.settle();
    s.click("Enable all");
    s.single_line("13 of 13 enabled");
    s.single_line("Uninitialized RAM tracking starts on reset or ROM load.");
    s.click("Disable all");
    s.click("LD B,B ($40)");
    s.click("Invalid opcode");
    s.single_line("2 of 13 enabled");
    let settings = ui_config::load_from_file(&s.app.ui_config_path);
    assert_eq!(settings.exceptions, s.app.ui_config.exceptions);
    s.click("Close");
    {
        let mut gb = s.app.gb.lock().unwrap();
        settings.exceptions.install(&mut gb);
        gb.edit().write(0x160, 0x40).unwrap();
    }
    s.view = View::Desktop;
    s.app.ui_config.preferences.workspace = Workspace::Play;
    s.size = vec2(320., 336.);
    s.settle();
    s.toggle_pause();
    assert!(session.wait().is_exception());
    let s = &mut session.screen;
    assert!(s.app.show_debugger);
    assert_eq!(s.app.ui_config.preferences.workspace, Workspace::Play);
    assert_eq!(s.app.debugger_status(), "LD B,B ($40)  ·  PC $0160");
    assert_eq!(s.app.debugger_snapshot.as_ref().unwrap().cpu.pc, 0x161);
    // Dismiss the debugger first. In this offscreen context egui embeds
    // the floating window over the player instead of creating an OS window.
    s.app.show_debugger = false;
    s.settle();
    s.click_button(s.label("Exception"), egui::PointerButton::Secondary);
    s.single_line("Disable This Exception");
    s.single_line("Show $0160 in Memory");
    s.key(Key::Escape);
    assert!(s.app.paused);
    s.app.show_debugger = true;
    s.view = View::Debugger;
    s.size = vec2(700., 520.);
    s.settle();
    assert_eq!(s.app.debugger_state.cursor().unwrap().addr, 0x160);
    s.key(Key::F7);
    session.check("0180");
    session.select("02C0");
    session.screen.key(Key::F6);
    session.screen.key(Key::F7);
    assert!(session.wait().is_exception());
    let msg = session.screen.app.debugger_status();
    assert!(msg.contains("$02C0") && msg.contains("$D3"), "{msg}");
    session.screen.click(&msg);
    assert!(session.screen.app.show_options);
    assert_eq!(session.screen.app.options_tab, OptionsTab::Exceptions);
}

#[test]
fn recorded_exception_links_to_its_stop_and_disables_only_that_check() {
    let mut session = Session::new("0160");
    let s = &mut session.screen;
    s.app.develop_layout.focus(Panel::Events);
    let config: UiConfig = toml::from_str(r#"exceptions = ["ld_b_b", "halt_bug"]"#).unwrap();
    s.app.ui_config.exceptions = config.exceptions;
    s.app.apply_exceptions();
    s.app.gb.lock().unwrap().edit().write(0x160, 0x40).unwrap();
    s.settle();
    s.key(Key::F7);
    s.app.analysis.poll(&s.ctx, &mut s.app.debugger_state);
    s.settle();
    let status = s.app.debugger_status();
    let DebuggerPauseReason::Watchpoint { id, .. } = s.app.debugger_state.pause_reason().unwrap()
    else {
        panic!("missing LD B,B stop")
    };
    let dot = s.app.debugger_snapshot.as_ref().unwrap().cpu.dots;
    assert!(s.app.analysis.has_stop(dot, id));
    assert!(!s.app.analysis.has_stop(dot + 1, id));
    s.click_button(s.label(&status), egui::PointerButton::Secondary);
    s.click("Show Stop in Event Viewer");
    assert_eq!(s.app.develop_layout.maximized, Some(Panel::Events));
    s.single_line("Break");
    s.single_line("LD B,B ($40)");
    s.click_button(s.label(&status), egui::PointerButton::Secondary);
    s.click("Disable This Exception");
    let expected: UiConfig = toml::from_str(r#"exceptions = ["halt_bug"]"#).unwrap();
    assert_eq!(s.app.ui_config.exceptions, expected.exceptions);
    assert_eq!(
        ui_config::load_from_file(&s.app.ui_config_path).exceptions,
        expected.exceptions
    );
    s.click_button(s.label(&status), egui::PointerButton::Secondary);
    s.click("Enable This Exception");
    assert!(s.app.exception_enabled(id));
    assert_eq!(
        ui_config::load_from_file(&s.app.ui_config_path).exceptions,
        s.app.ui_config.exceptions
    );
    assert!(s.app.paused);
}

#[test]
fn an_exception_reveals_code_and_settings_even_with_the_status_bar_hidden() {
    let mut session = Session::new("0160");
    let s = &mut session.screen;
    s.app.ui_config.preferences.show_status = false;
    s.app.develop_layout.maximized = Some(Panel::Events);
    s.app.develop_layout.set_visible(Panel::Disassembly, false);
    let config: UiConfig = toml::from_str(r#"exceptions = ["ld_b_b"]"#).unwrap();
    s.app.ui_config.exceptions = config.exceptions;
    s.app.apply_exceptions();
    s.app.gb.lock().unwrap().edit().write(0x160, 0x40).unwrap();
    s.settle();
    s.key(Key::F7);
    assert_eq!(s.app.develop_layout.maximized, None);
    assert!(s.app.develop_layout.visible(Panel::Disassembly));
    assert_eq!(s.app.debugger_state.cursor().unwrap().addr, 0x160);
    s.click("LD B,B ($40)  ·  PC $0160");
    assert!(s.app.show_options);
    assert_eq!(s.app.options_tab, OptionsTab::Exceptions);
}

#[test]
fn a_condition_edited_by_keyboard_stops_at_the_matching_recursive_return() {
    let mut s = Session::new("01B2");
    s.select("01B5");
    s.screen.shortcut(Modifiers::SHIFT, Key::F2);
    s.screen.pass(vec![Event::Text("SP = $DFFC".into())]);
    s.screen.key(Key::Enter);
    s.screen.toggle_pause();
    assert!(matches!(
        s.wait(),
        DebuggerPauseReason::Breakpoint { addr: 0x1b5, .. }
    ));
    s.check("01B5/SP=$DFFC");
    s.screen
        .shortcut(Modifiers::COMMAND | Modifiers::SHIFT, Key::L);
    assert!(s.screen.app.debugger_status().contains("commands.sym"));
    s.screen.shortcut(Modifiers::COMMAND, Key::F);
    s.screen.pass(vec![Event::Text("3E 01".into())]);
    assert_eq!(s.screen.app.memory.search.as_deref(), Some("3E 01"));
}
