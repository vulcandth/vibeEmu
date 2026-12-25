use super::{BankMatch, Breakpoint, GameBoy, RunStop, ui::debugger::BreakpointRule};
use std::sync::{Arc, Mutex};
use vibe_emu_core::debug::CpuEvent;
use vibe_emu_core::gameboy::{RunResult, StepKind, StepResult};

/// Idle boundaries are useful to the scheduler, but a debugger step should
/// show the next instruction or interrupt entry. Yield after one frame if the
/// machine is still waiting (for example STOP waiting for a button).
pub(super) fn step_instruction(
    gb: &mut GameBoy,
    mut step: impl FnMut(&mut GameBoy) -> StepResult,
) -> StepResult {
    let start = gb.elapsed_dots();
    let mut frames = 0;
    loop {
        let mut result = step(gb);
        frames += result.frames;
        let cpu = gb.inspect().cpu();
        if result.hit.is_some()
            || matches!(result.kind, StepKind::Instruction { .. } | StepKind::Fault)
            || cpu.faulted
            || (matches!(result.kind, StepKind::Halt | StepKind::Stop)
                && !cpu.halted
                && !cpu.stopped)
            || gb.elapsed_dots() - start >= 70_224
        {
            // The frame boundary may have occurred while waiting in HALT.
            result.frames = frames;
            result.dots = gb.elapsed_dots() - start;
            return result;
        }
    }
}

/// Keep all instruction dispatch in the core. A cheap address and bank
/// match is the only reason to evaluate an expression on the UI worker.
#[derive(Default)]
pub(super) struct Breakpoints {
    saved: Vec<BreakpointRule>,
    active: Vec<Breakpoint>,
}

impl Breakpoints {
    pub fn replace(&mut self, rules: Vec<BreakpointRule>, run: &DebugRun) {
        self.saved = rules;
        self.refresh(run);
    }

    pub fn refresh(&mut self, run: &DebugRun) {
        self.active.clear();
        self.active.extend(run.target);
        if !run.ignore_breaks {
            self.active
                .extend(self.saved.iter().map(|rule| Breakpoint::from(rule.point)));
        }
    }

    /// A wildcard might have a different condition from a bank-specific
    /// rule at the same address. The first matching *condition* wins.
    pub fn matching(&self, gb: &GameBoy, address: u16) -> Option<Breakpoint> {
        self.saved
            .iter()
            .find(|rule| {
                let bp = rule.point;
                bp.addr == address
                    && (bp.bank == BankMatch::Any
                        || gb.inspect().rom_mapping(address) == Some(bp.bank))
                    && rule.condition.as_ref().is_none_or(|c| c.matches(gb))
            })
            .map(|rule| rule.point.into())
    }
}

/// The fetched opcode can differ from a memory peek (DMA or prefetch).
/// CALL and RST push the actual return address high byte first. Recording
/// the two bus writes also handles the PC increment suppressed by HALT.
#[derive(Default, Copy, Clone)]
pub(super) struct StackEffect {
    pub opcode: Option<u8>,
    pub branch: bool,
    pub interrupt: bool,
    pub pushed: u16,
}

impl StackEffect {
    pub fn listen(gb: &mut GameBoy) -> Arc<Mutex<Self>> {
        let effect = Arc::new(Mutex::new(Self::default()));
        let observed = Arc::clone(&effect);
        gb.set_cpu_observer(Some(Box::new(move |event| match event {
            CpuEvent::Instruction { opcode, .. } => observed.lock().unwrap().opcode = Some(opcode),
            CpuEvent::Branch { .. } => observed.lock().unwrap().branch = true,
            CpuEvent::Interrupt { .. } => observed.lock().unwrap().interrupt = true,
            CpuEvent::Bus {
                write: true,
                pc: Some(_),
                value,
                ..
            } => {
                let mut info = observed.lock().unwrap();
                info.pushed = (info.pushed << 8) | u16::from(value);
            }
            _ => {}
        })));
        effect
    }

    pub fn call_return(self, gb: &GameBoy) -> Option<Breakpoint> {
        if !self.branch || !Self::is_call(self.opcode?) {
            return None;
        }
        Some(Breakpoint {
            address: self.pushed,
            bank: gb
                .inspect()
                .rom_mapping(self.pushed)
                .unwrap_or(BankMatch::Any),
        })
    }

    pub fn is_call(opcode: u8) -> bool {
        matches!(opcode, 0xc4 | 0xcc | 0xcd | 0xd4 | 0xdc) || opcode & 0xc7 == 0xc7
    }

    pub fn is_return(opcode: u8) -> bool {
        matches!(opcode, 0xc0 | 0xc8 | 0xc9 | 0xd0 | 0xd8 | 0xd9)
    }
}

/// Shared by Step out and the profiler. Follow the return slot through
/// balanced stack operations. The first observed SP can point to a saved
/// register if the debugger attached in the middle of a routine.
#[derive(Clone, Copy, Debug)]
pub(super) struct ReturnSlot {
    address: u16,
    popped_hl: bool,
}

impl ReturnSlot {
    pub fn new(sp: u16) -> Self {
        Self {
            address: sp,
            popped_hl: false,
        }
    }

    pub fn returned(&mut self, gb: &GameBoy, sp: u16, effect: StackEffect) -> bool {
        let Some(opcode) = effect.opcode else {
            return false;
        };
        // Some RST dispatchers finish with POP HL / JP HL. Only a pop
        // from this slot counts. A PUSH/POP of ordinary data must not.
        let dispatch = sp == self.address && std::mem::take(&mut self.popped_hl) && opcode == 0xe9;
        if effect.branch && sp == self.address && (StackEffect::is_return(opcode) || dispatch) {
            return true;
        }
        // VBlank handlers can load SP with a graphics buffer and POP its
        // contents. Ignore releases which never cross the original slot.
        if matches!(opcode, 0xc1 | 0xd1 | 0xe1 | 0xf1 | 0x33 | 0xe8) {
            // The same boundary may have pushed a new IRQ return address.
            let next_sp = gb
                .inspect()
                .cpu()
                .sp
                .wrapping_add(if effect.interrupt { 2 } else { 0 });
            let released = next_sp.wrapping_sub(sp);
            if released <= 127 && self.address.wrapping_sub(sp) < released {
                self.popped_hl = opcode == 0xe1 && sp == self.address && released == 2;
                self.address = next_sp;
            }
        }
        false
    }
}

/// A run command applies until the next pause. The user's breakpoint list is
/// kept separately so a temporary target or an ignored break never alters it.
#[derive(Default)]
pub(super) struct DebugRun {
    pub target: Option<Breakpoint>,
    /// A recursive callee can return to exactly the same logical and
    /// physical PC. Step over requires the caller's stack depth too.
    pub target_sp: Option<u16>,
    pub ignore_breaks: bool,
    pub resume_from: Option<Breakpoint>,
    pub unwind: Option<ReturnSlot>,
}

impl DebugRun {
    pub fn step_out(sp: u16) -> Self {
        Self {
            unwind: Some(ReturnSlot::new(sp)),
            ..Default::default()
        }
    }

    pub fn slice(&mut self, gb: &mut GameBoy, budget: u64, points: &Breakpoints) -> RunResult {
        if self.unwind.is_none() {
            return self.run_once(gb, budget, points);
        }
        // Bank trampolines can PUSH a synthetic return address or POP one and
        // JP to it. Count actual stack unwinding, even across those sequences.
        let effect = StackEffect::listen(gb);
        let start = gb.elapsed_dots();
        let result = loop {
            let sp = gb.inspect().cpu().sp;
            let mut result = self.run_once(gb, 1, points);
            result.dots = gb.elapsed_dots() - start;
            self.track_stack(gb, sp, std::mem::take(&mut *effect.lock().unwrap()));
            if self.unwind.is_none() || result.stop != RunStop::Budget || result.dots >= budget {
                break result;
            }
        };
        gb.set_cpu_observer(None);
        result
    }

    /// An active Event Viewer already observes this CPU step. Both paths
    /// apply the same stack rules without replacing the viewer's listener.
    pub(super) fn track_stack(&mut self, gb: &GameBoy, sp: u16, effect: StackEffect) {
        if self
            .unwind
            .as_mut()
            .is_some_and(|slot| slot.returned(gb, sp, effect))
        {
            self.unwind = None;
        }
    }

    pub(super) fn run_once(
        &mut self,
        gb: &mut GameBoy,
        budget: u64,
        points: &Breakpoints,
    ) -> RunResult {
        // Only an open line can batch external waits. The core keeps
        // instruction-level service for attached cables and observers.
        let mut result = if points.active.is_empty() && budget > 1 {
            gb.run_unlinked(budget)
        } else {
            gb.run_until(budget, &points.active)
        };
        let previous = self.resume_from.take();
        let RunStop::Breakpoint(hit) = result.stop else {
            return result;
        };
        let resuming = result.dots == 0
            && previous.is_some_and(|p| {
                p.address == hit.address
                    && (p.bank == BankMatch::Any
                        || gb.inspect().rom_mapping(hit.address) == Some(p.bank))
            });
        if !resuming {
            if Some(hit) == self.target
                && self.target_sp.is_none_or(|sp| gb.inspect().cpu().sp == sp)
            {
                return result;
            }
            if !self.ignore_breaks
                && let Some(point) = points.matching(gb, hit.address)
            {
                result.stop = RunStop::Breakpoint(point);
                return result;
            }
        }
        // A false condition and resuming a breakpoint both release just
        // one CPU boundary. Preserve any elapsed time leading up to the
        // candidate and any fault, serial, frame or watchpoint notification.
        let mut boundary = gb.run_until(1, &[]);
        boundary.dots += result.dots;
        boundary.frames += result.frames;
        boundary
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vibe_emu_core::Cartridge;

    #[test]
    fn step_out_follows_nested_calls_with_saved_registers_on_the_stack() {
        let mut gb = GameBoy::default();
        let mut rom = vec![0; 0x8000];
        rom[0x100..0x103].copy_from_slice(&[0xcd, 0x20, 0x01]);
        rom[0x120..0x126].copy_from_slice(&[0xe5, 0xcd, 0x30, 0x01, 0xe1, 0xc9]);
        // The nested subroutine uses RST as a dispatcher. Its trampoline
        // pops the RST return address and jumps there without executing RET.
        // Borrow another stack as a data buffer, restore SP, then dispatch.
        rom[0x130..0x139].copy_from_slice(&[0xf8, 0x00, 0x31, 0x40, 0xc4, 0xc1, 0xf9, 0xcf, 0xc9]);
        rom[0x08..0x0a].copy_from_slice(&[0xe1, 0xe9]); // pop hl; jp hl
        gb.load_cart(Cartridge::from_bytes(rom));
        gb.step(); // CALL $0120
        gb.step(); // PUSH HL (SP now points to a register, not the return address)
        let mut run = DebugRun::step_out(gb.inspect().cpu().sp);
        for _ in 0..16 {
            run.slice(&mut gb, 12, &Breakpoints::default());
            if run.unwind.is_none() {
                break;
            }
        }
        assert!(run.unwind.is_none());
        assert_eq!(gb.inspect().cpu().pc, 0x0103);
    }

    #[test]
    fn resume_executes_the_breakpoint_instruction_once_and_rearms_it() {
        let mut gb = GameBoy::default();
        let mut rom = vec![0; 0x8000];
        rom[0x100..0x103].copy_from_slice(&[0x04, 0x18, 0xfd]); // inc b; jr $0100
        gb.load_cart(Cartridge::from_bytes(rom));
        let b = gb.inspect().cpu().b;
        let point = Breakpoint {
            address: 0x100,
            bank: BankMatch::Rom(0),
        };
        let mut run = DebugRun::default();
        let mut points = Breakpoints::default();
        points.replace(
            vec![
                crate::ui::debugger::BreakpointSpec {
                    bank: point.bank,
                    addr: point.address,
                }
                .into(),
            ],
            &run,
        );
        assert_eq!(
            run.slice(&mut gb, 32, &points).stop,
            RunStop::Breakpoint(point)
        );
        run.resume_from = Some(point);
        assert!(run.slice(&mut gb, 32, &points).dots > 0);
        assert_eq!(gb.inspect().cpu().b, b.wrapping_add(1));
        assert_eq!(
            run.slice(&mut gb, 32, &points).stop,
            RunStop::Breakpoint(point)
        );
    }
}
