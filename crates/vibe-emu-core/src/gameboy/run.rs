use super::GameBoy;
use crate::watchpoints::WatchpointHit;

/// Work performed by a single CPU step. Interrupt entry can occur at its end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepKind {
    /// Decoded an opcode at the given CPU address, including an illegal opcode that faults.
    Instruction {
        /// Address at decode, before advancing PC.
        pc: u16,
        /// First opcode byte actually fetched or consumed from prefetch.
        opcode: u8,
    },
    /// Waited for an interrupt or woke from HALT.
    Halt,
    /// Advanced model-specific STOP clocks or woke from STOP.
    Stop,
    /// An active VRAM DMA transfer owned the bus.
    Dma,
    /// Advanced device clocks while the CPU was already locked on an illegal opcode.
    Fault,
}

/// Why a bounded run returned at a CPU step boundary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunStop {
    /// The elapsed-dot budget was met (possibly exceeded by the last step).
    Budget,
    /// A new presentation frame completed.
    Frame,
    /// The host can service an external endpoint or an active serial transfer.
    Serial,
    /// The CPU encountered an illegal opcode.
    Fault,
    /// The first matching CPU event in the last step.
    Watchpoint(WatchpointHit),
    /// Execution is about to begin at a requested address. Use a single step to resume past it.
    Breakpoint(Breakpoint),
}

/// Match a CPU address in any mapping or only when backed by the specified ROM.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum BankMatch {
    /// All mappings, including RAM and I/O.
    Any,
    /// The mapped cartridge ROM bank (including bank zero and bank 255).
    Rom(u16),
    /// The boot ROM overlay.
    Boot,
}

impl std::fmt::UpperHex for BankMatch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Rom(n) => std::fmt::UpperHex::fmt(n, f),
            Self::Boot => f.write_str("BOOT"),
            Self::Any => f.write_str("*"),
        }
    }
}

/// A pre-execution stop at a logical address in the requested mapping.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Breakpoint {
    /// CPU program counter to match.
    pub address: u16,
    /// Optional mapping constraint.
    pub bank: BankMatch,
}

/// Outcome of running a machine for a bounded number of LCD dots.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunResult {
    /// Time advanced by this call, measured in LCD dot periods.
    pub dots: u64,
    /// Number of presentation frames delivered during this call.
    pub frames: u64,
    /// Condition that ended this call. Frame progress is reported independently.
    pub stop: RunStop,
}

/// Outcome of one scalar CPU step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepResult {
    /// Opcode or idle activity at this boundary.
    pub kind: StepKind,
    /// Elapsed LCD dot periods.
    pub dots: u64,
    /// Number of new presentation frames during the step.
    pub frames: u64,
    /// First watchpoint hit during this step, if any.
    pub hit: Option<WatchpointHit>,
}

impl GameBoy {
    /// Advance one instruction or idle/DMA interval, including any interrupt
    /// entry it triggers. Pre-execution breakpoints are bypassed for this step.
    pub fn step(&mut self) -> StepResult {
        let before = self.elapsed_dots();
        let frames = self.mmu.ppu.frames();
        let kind = self.cpu.step_report(&mut self.mmu);
        StepResult {
            kind,
            dots: self.elapsed_dots() - before,
            frames: self.mmu.ppu.frames() - frames,
            hit: self.mmu.watchpoints.take_hit(),
        }
    }

    /// Run up to a dot budget, stopping early on a frame, fault, watchpoint,
    /// or serial service point. The last instruction may overshoot even in CGB
    /// double speed. A zero budget leaves the machine untouched.
    pub fn run_for_dots(&mut self, budget: u64) -> RunResult {
        self.run_until(budget, &[])
    }

    /// Wait for the next frame for at most the specified dot budget plus
    /// instruction overshoot. An already completed frame does not satisfy
    /// this request. This has the same stop conditions as [`Self::run_for_dots`].
    /// Inspect the returned reason and service serial yields before calling
    /// again with the remaining budget.
    pub fn run_until_frame(&mut self, max_dots: u64) -> RunResult {
        self.run_until(max_dots, &[])
    }

    /// Run with caller-supplied pre-execution breakpoints. With multiple
    /// breakpoints at one PC the first matching entry in the slice wins.
    /// A zero budget immediately returns [`RunStop::Budget`]. After each
    /// step the priority is a watchpoint, CPU fault, frame, serial yield and
    /// budget, followed by the next pre-execution breakpoint. A breakpoint
    /// can return zero elapsed dots. Call [`Self::step`] to pass that address.
    pub fn run_until(&mut self, budget: u64, breaks: &[Breakpoint]) -> RunResult {
        let start = self.elapsed_dots();
        let frames = self.mmu.ppu.frames();
        let stop = if budget == 0 {
            RunStop::Budget
        } else {
            self.mmu.ppu.clear_frame_flag();
            loop {
                if let Some(hit) = self.mmu.watchpoints.take_hit() {
                    break RunStop::Watchpoint(hit);
                }
                if self.cpu.faulted {
                    break RunStop::Fault;
                }
                if self.mmu.ppu.frames() != frames {
                    break RunStop::Frame;
                }
                let elapsed = self.elapsed_dots() - start;
                if elapsed > 0
                    && (self.mmu.serial.requires_instruction_polling()
                        || self.mmu.serial.transfer_active())
                {
                    break RunStop::Serial;
                }
                if elapsed >= budget {
                    break RunStop::Budget;
                }
                if !breaks.is_empty()
                    && !self.cpu.halted
                    && !self.cpu.stopped
                    && !self.mmu.vram_dma_precedes_instruction()
                {
                    let pc = self.cpu.pc;
                    if let Some(point) = breaks.iter().find(|point| {
                        point.address == pc
                            && (point.bank == BankMatch::Any
                                || Some(point.bank) == self.mmu.rom_mapping(pc))
                    }) {
                        break RunStop::Breakpoint(*point);
                    }
                }
                if breaks.is_empty() && !self.mmu.observed() {
                    self.cpu.run_for_dots(
                        &mut self.mmu,
                        (budget - elapsed).min(u64::from(u16::MAX)) as u16,
                    );
                } else {
                    self.cpu.step(&mut self.mmu);
                }
            }
        };
        RunResult {
            dots: self.elapsed_dots() - start,
            frames: self.mmu.ppu.frames() - frames,
            stop,
        }
    }
}
