//! Translate desktop debugger commands into bounded worker runs. Only the
//! worker executes a run. The user can still pause a run to an unreachable PC.
use super::*;
use debug_run::{DebugRun, StackEffect};
use vibe_emu_core::gameboy::RunResult;

pub(super) enum RunMode {
    Continue,
    Frame,
    Record(recorder::Plan),
}

impl From<BreakpointSpec> for Breakpoint {
    fn from(point: BreakpointSpec) -> Self {
        Self {
            bank: point.bank,
            address: point.addr,
        }
    }
}

#[derive(Default)]
pub(super) struct Execution {
    run: DebugRun,
    frame: bool,
    points: debug_run::Breakpoints,
}

impl Execution {
    pub fn update(&mut self, points: Vec<ui::debugger::BreakpointRule>) {
        self.points.replace(points, &self.run);
    }

    pub fn begin(&mut self, run: DebugRun, frame: bool) {
        self.run = run;
        self.frame = frame;
        self.points.refresh(&self.run);
    }

    pub fn stepping_out(&self) -> bool {
        self.run.unwind.is_some()
    }

    pub fn stepping_frame(&self) -> bool {
        self.frame
    }

    pub fn cancel(&mut self) {
        self.begin(DebugRun::default(), false);
    }

    pub fn slice(
        &mut self,
        gb: &mut GameBoy,
        budget: u64,
    ) -> (RunResult, Option<DebuggerPauseReason>) {
        let stepping_out = self.stepping_out();
        let result = self.run.slice(gb, budget, &self.points);
        let event = self.stop(gb, &result, stepping_out);
        (result, event)
    }

    pub fn observed_step(&mut self, gb: &mut GameBoy) -> RunResult {
        self.run.run_once(gb, 1, &self.points)
    }

    pub fn observed_stop(
        &mut self,
        gb: &GameBoy,
        result: &RunResult,
        sp: u16,
        effect: StackEffect,
    ) -> Option<DebuggerPauseReason> {
        let stepping_out = self.stepping_out();
        if stepping_out {
            self.run.track_stack(gb, sp, effect);
        }
        self.stop(gb, result, stepping_out)
    }

    fn stop(
        &self,
        gb: &GameBoy,
        result: &RunResult,
        stepping_out: bool,
    ) -> Option<DebuggerPauseReason> {
        match &result.stop {
            RunStop::Breakpoint(point)
                if Some(*point) == self.run.target
                    && (self.run.ignore_breaks
                        || self.points.matching(gb, point.address).is_none()) =>
            {
                Some(DebuggerPauseReason::Step)
            }
            RunStop::Breakpoint(point) => Some(DebuggerPauseReason::Breakpoint {
                bank: point.bank,
                addr: point.address,
            }),
            RunStop::Watchpoint(hit) if !self.run.ignore_breaks => Some(hit.into()),
            RunStop::Fault => Some(DebuggerPauseReason::Fault),
            _ if stepping_out && self.run.unwind.is_none() => Some(DebuggerPauseReason::Step),
            _ if self.frame && result.frames != 0 => Some(DebuggerPauseReason::Frame),
            _ => None,
        }
    }
}

impl VibeEmuApp {
    pub(super) fn sync_breakpoints(&mut self) {
        if RA_RULES.allows(Action::Develop)
            && let Some(update) = self.debugger_state.take_breakpoint_update()
        {
            let _ = self.emu_tx.send(EmuCommand::UpdateBreakpoints(update));
        }
    }

    pub(super) fn start_run(&mut self, mut run: DebugRun, mode: RunMode) {
        // Execute the current instruction once even if a breakpoint was
        // just added here. A later visit, even in this same run, must stop.
        if RA_RULES.allows(Action::Develop)
            && self.paused
            && let Ok(gb) = self.gb.lock()
        {
            let view = gb.inspect();
            let address = view.cpu().pc;
            run.resume_from = Some(Breakpoint {
                bank: view.rom_mapping(address).unwrap_or(BankMatch::Any),
                address,
            });
        }
        self.issue_run(run, mode);
    }

    fn issue_run(&mut self, run: DebugRun, mode: RunMode) {
        let command = if RA_RULES.allows(Action::Develop) {
            EmuCommand::Run(run, mode)
        } else if matches!(mode, RunMode::Continue)
            && matches!(
                run,
                DebugRun {
                    target: None,
                    target_sp: None,
                    ignore_breaks: false,
                    resume_from: None,
                    unwind: None,
                }
            )
        {
            // Resume a paused player without installing a debugger run.
            EmuCommand::SetPaused(false)
        } else {
            return;
        };
        self.sync_breakpoints();
        self.value_editor = None;
        self.debugger_state.resume();
        self.reset_frame_rate(Instant::now());
        self.paused = false;
        // Queue the command behind a peer suspension. This keeps its target,
        // recording plan and one-instruction breakpoint exemption intact.
        self.sync_partner_pause();
        let _ = self.emu_tx.send(command);
        self.update_link_pause();
    }

    pub(super) fn pause(&mut self) {
        self.pause_for(DebuggerPauseReason::Manual);
    }

    pub(super) fn pause_for(&mut self, reason: DebuggerPauseReason) {
        self.paused = true;
        self.debugger_state.set_pause_reason(reason);
        let _ = self.emu_tx.send(EmuCommand::SetPaused(true));
        self.update_link_pause();
    }

    pub(super) fn step_out(&mut self) {
        let sp = self.gb.lock().ok().map(|gb| gb.inspect().cpu().sp);
        if let Some(sp) = sp {
            self.start_run(DebugRun::step_out(sp), RunMode::Continue);
        }
    }

    pub(super) fn step_instruction(&mut self, action: Action) {
        if !RA_RULES.allows(Action::Develop) {
            return;
        }
        let Ok(mut gb) = self.gb.lock() else { return };
        let mut clock = self.link_clock.lock().unwrap();
        if clock
            .as_mut()
            .is_some_and(|link| !link.ready(Duration::ZERO))
        {
            return;
        }
        crash_report::record(&mut gb, "before single step");
        let sp = gb.inspect().cpu().sp;
        let effect = (action == Action::StepOver).then(|| StackEffect::listen(&mut gb));
        let before = gb.elapsed_dots();
        let result = self.analysis.step(&mut gb);
        if let Some(link) = clock.as_mut() {
            let elapsed = gb.elapsed_dots() - before;
            link.advance(&mut gb, elapsed);
        }
        drop(clock);
        let target = effect.and_then(|observed| {
            gb.set_cpu_observer(None);
            observed.lock().unwrap().call_return(&gb)
        });
        let reason = if let Some(hit) = &result.hit {
            hit.into()
        } else if gb.inspect().cpu().faulted {
            DebuggerPauseReason::Fault
        } else {
            DebuggerPauseReason::Step
        };
        crash_report::record(&mut gb, "after single step");
        if result.frames != 0 {
            self.screen.refresh(&gb);
        }
        if reason == DebuggerPauseReason::Step
            && let Some(target) = target
        {
            drop(gb);
            // The CALL already ran. Do not skip a real breakpoint on
            // the first instruction of the callee or interrupt handler.
            self.issue_run(
                DebugRun {
                    target: Some(target),
                    target_sp: Some(sp),
                    ..Default::default()
                },
                RunMode::Continue,
            );
            return;
        }
        self.debugger_snapshot = Some(Arc::new(UiSnapshot::from_gb(&gb, true)));
        drop(gb);
        self.note_debugger_stop(reason);
    }

    pub(super) fn move_pc(&mut self, action: Action) {
        let Ok(mut gb) = self.gb.lock() else { return };
        let cpu = gb.inspect().cpu();
        let target = if action == Action::JumpStack {
            let addr = u16::from_le_bytes([
                gb.inspect().peek(cpu.sp),
                gb.inspect().peek(cpu.sp.wrapping_add(1)),
            ]);
            gb.edit()
                .set_register(RegisterId::SP, cpu.sp.wrapping_add(2));
            addr
        } else {
            let Some(cursor) = self.debugger_state.cursor() else {
                return;
            };
            if cursor.bank != BankMatch::Any
                && gb.inspect().rom_mapping(cursor.addr) != Some(cursor.bank)
            {
                self.debugger_state
                    .set_status("The cursor bank is no longer mapped.".into());
                return;
            }
            if action == Action::CallCursor {
                let sp = cpu.sp.wrapping_sub(2);
                // Mapped debugger writes can patch ROM and trigger I/O.
                // A call must never do either as a side effect of a bad SP.
                if !matches!(sp, 0xc000..=0xfdfe | 0xff80..=0xfffd) {
                    self.debugger_state.set_status(
                        "Call needs two bytes of work RAM or high RAM below SP.".to_owned(),
                    );
                    return;
                }
                if let Err(e) = gb.edit().write_u16(sp, cpu.pc) {
                    self.debugger_state.set_status(e.to_string());
                    return;
                }
                gb.edit().set_register(RegisterId::SP, sp);
            }
            cursor.addr
        };
        gb.edit().jump(target);
        self.debugger_snapshot = Some(Arc::new(UiSnapshot::from_gb(&gb, true)));
        self.debugger_state.repositioned();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn machine(code: &[u8]) -> GameBoy {
        let mut rom = vec![0; 0x8000];
        rom[0x100..0x100 + code.len()].copy_from_slice(code);
        let mut gb = GameBoy::default();
        gb.load_cart(Cartridge::from_bytes(rom));
        gb
    }

    #[test]
    fn step_instruction_counts_frames_crossed_while_waiting() {
        let mut gb = machine(&[0x76, 0]);
        gb.step();
        assert!(gb.inspect().cpu().halted);
        let start = gb.elapsed_dots();
        let result = debug_run::step_instruction(&mut gb, GameBoy::step);
        assert_eq!(result.frames, 1);
        assert_eq!(result.dots, gb.elapsed_dots() - start);
        assert!(result.dots >= 70_224);
    }

    fn take_step(gb: &mut GameBoy) -> Option<Breakpoint> {
        let observed = StackEffect::listen(gb);
        debug_run::step_instruction(gb, GameBoy::step);
        gb.set_cpu_observer(None);
        observed.lock().unwrap().call_return(gb)
    }

    #[test]
    fn step_over_uses_the_return_address_on_taken_calls_only() {
        for opcode in [
            0xc7, 0xcf, 0xd7, 0xdf, 0xe7, 0xef, 0xf7, 0xff, 0xcd, 0xc4, 0xcc, 0xd4, 0xdc,
        ] {
            for flags in [0, 0x90] {
                let mut gb = machine(&[opcode, 0x56, 0x00]);
                gb.edit().set_register(RegisterId::AF, flags);
                let target = take_step(&mut gb);
                let taken = match opcode {
                    0xc4 | 0xd4 => flags == 0,
                    0xcc | 0xdc => flags != 0,
                    _ => true,
                };
                assert_eq!(
                    target.is_some(),
                    taken,
                    "opcode {opcode:02X} flags {flags:02X}"
                );
                if let Some(point) = target {
                    assert_eq!(point.bank, BankMatch::Rom(0));
                    assert_eq!(
                        point.address,
                        if opcode & 0xc7 == 0xc7 { 0x101 } else { 0x103 }
                    );
                }
            }
        }
        assert!(take_step(&mut machine(&[0x04])).is_none());
        assert!(take_step(&mut machine(&[0xc3, 0x55, 0x01])).is_none());
    }

    #[test]
    fn step_over_follows_the_actual_push_after_the_halt_bug() {
        // A pending interrupt with IME clear makes the CPU consume CD twice.
        let mut gb = machine(&[0xf3, 0x76, 0xcd, 0x01, 0x00]);
        gb.edit().write(0xffff, 1).unwrap();
        gb.edit().write(0xff0f, 1).unwrap();
        gb.step();
        gb.step();
        assert_eq!(gb.inspect().cpu().pc, 0x102);
        let target = take_step(&mut gb).unwrap();
        assert_eq!(gb.inspect().cpu().pc, 0x01cd);
        assert_eq!(target.address, 0x104);
    }

    #[test]
    fn overlapping_rules_stop_on_the_first_matching_condition_and_rearm() {
        use crate::ui::{condition::Condition, debugger::BreakpointRule};
        let mut gb = machine(&[0x04, 0x18, 0xfd]); // INC B · JR $0100
        gb.edit().set_register(RegisterId::BC, 0);
        let rule = |bank, text| BreakpointRule {
            point: BreakpointSpec { addr: 0x100, bank },
            condition: Some(Condition::parse(text).unwrap()),
        };
        let mut run = Execution::default();
        run.update(vec![
            rule(BankMatch::Any, "B = 04"),
            rule(BankMatch::Rom(1), "B = 01"),
            rule(BankMatch::Rom(0), "B = 03"),
        ]);
        let start = gb.elapsed_dots();
        for (b, bank) in [(3, BankMatch::Rom(0)), (4, BankMatch::Any)] {
            let hit = (0..10).find_map(|_| run.slice(&mut gb, 256).1).unwrap();
            assert!(
                matches!(hit,DebuggerPauseReason::Breakpoint{bank:actual,addr:0x100} if actual==bank)
            );
            assert_eq!(gb.inspect().cpu().b, b);
            assert_eq!(gb.elapsed_dots() - start, u64::from(b) * 16);
            run.begin(
                DebugRun {
                    resume_from: Some(Breakpoint {
                        address: 0x100,
                        bank,
                    }),
                    ..Default::default()
                },
                false,
            );
        }
    }

    #[test]
    fn testing_a_byte_is_passive_and_skipping_a_break_preserves_the_real_write() {
        use crate::ui::{condition::Condition, debugger::BreakpointRule};
        use vibe_emu_core::watchpoints::{Watchpoint, WatchpointTrigger};
        // NOP · LD [$c000],A
        let mut gb = machine(&[0, 0xea, 0x00, 0xc0]);
        gb.edit().write(0xc000, 0x10).unwrap();
        gb.set_watchpoints(vec![Watchpoint {
            id: 7,
            enabled: true,
            range: 0xc000..=0xc000,
            on_read: true,
            on_write: true,
            on_execute: false,
            on_jump: false,
            value_match: None,
            message: None,
        }]);
        let mut run = Execution::default();
        run.update(vec![BreakpointRule {
            point: BreakpointSpec {
                addr: 0x101,
                bank: BankMatch::Any,
            },
            condition: Some(Condition::parse("[$c000] != $10").unwrap()),
        }]);
        let (result, event) = run.slice(&mut gb, 50);
        assert!(matches!(
            event,
            Some(DebuggerPauseReason::Watchpoint {
                id: 7,
                addr: 0xc000,
                trigger: WatchpointTrigger::Write,
                pc: Some(0x101),
                ..
            })
        ));
        assert_eq!(result.dots, 20);
    }

    #[test]
    fn step_over_landing_on_a_permanent_break_can_resume() {
        let mut gb = machine(&[0xcd, 0x06, 0x01, 0x04, 0x18, 0xfd, 0xc9]);
        let mut execution = Execution::default();
        execution.update(vec![
            BreakpointSpec {
                bank: BankMatch::Any,
                addr: 0x103,
            }
            .into(),
        ]);
        let target = take_step(&mut gb);
        execution.begin(
            DebugRun {
                target,
                ..Default::default()
            },
            false,
        );
        let (_, event) = execution.slice(&mut gb, 128);
        assert!(matches!(
            event,
            Some(DebuggerPauseReason::Breakpoint { addr: 0x103, .. })
        ));
        let b = gb.inspect().cpu().b;
        execution.begin(
            DebugRun {
                resume_from: target,
                ..Default::default()
            },
            false,
        );
        execution.slice(&mut gb, 128);
        assert_eq!(gb.inspect().cpu().b, b.wrapping_add(1));
    }

    #[test]
    fn temporary_target_ignores_then_restores_user_breaks() {
        let mut gb = machine(&[0x04, 0x05, 0x18, 0xfc]);
        let mut execution = Execution::default();
        execution.update(vec![
            BreakpointSpec {
                bank: BankMatch::Any,
                addr: 0x101,
            }
            .into(),
        ]);
        let target = Breakpoint {
            bank: BankMatch::Rom(0),
            address: 0x102,
        };
        execution.begin(
            DebugRun {
                target: Some(target),
                ignore_breaks: true,
                ..Default::default()
            },
            false,
        );
        let (_, stop) = execution.slice(&mut gb, 64);
        assert!(matches!(stop, Some(DebuggerPauseReason::Step)));
        assert_eq!(gb.inspect().cpu().pc, 0x102);
        execution.cancel();
        let (_, stop) = execution.slice(&mut gb, 64);
        assert!(matches!(
            stop,
            Some(DebuggerPauseReason::Breakpoint { addr: 0x101, .. })
        ));
    }

    #[test]
    fn frame_step_stops_at_display_boundary_and_respects_breaks() {
        let mut gb = machine(&[0x18, 0xfe]);
        let mut execution = Execution::default();
        execution.begin(DebugRun::default(), true);
        for _ in 0..80 {
            let (result, stop) = execution.slice(&mut gb, 4096);
            if let Some(event) = stop {
                assert!(matches!(event, DebuggerPauseReason::Frame));
                assert_eq!(result.frames, 1);
                return;
            }
        }
        panic!("frame never completed");
    }
}
