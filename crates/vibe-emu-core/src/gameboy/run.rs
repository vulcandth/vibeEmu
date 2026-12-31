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
    /// The first address watchpoint or [hardware exception](crate::watchpoints::Exception)
    /// that matched in the last step.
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
    /// See [`crate::cartridge::MapperKind::rom_bank_size`] for the bank units.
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

/// Outcome of [`GameBoy::step`], including any time spent entering an interrupt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepResult {
    /// Opcode or idle activity at this boundary.
    pub kind: StepKind,
    /// Elapsed LCD dot periods.
    pub dots: u64,
    /// Number of new presentation frames during the step.
    pub frames: u64,
    /// First address watchpoint or [hardware exception](crate::watchpoints::Exception)
    /// that matched during this step, if any.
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
    ///
    /// With [exception checks](Self::set_exception_watchpoints) enabled,
    /// the CPU can still batch device clocks. It checks each instruction
    /// and stops after the first matching step, including interrupt entry.
    ///
    /// ```
    /// use vibe_emu_core::{Cartridge, GameBoy, Model, gameboy::RunStop};
    ///
    /// let mut gb = GameBoy::new(Model::default());
    /// gb.load_cart(Cartridge::from_bytes(vec![0; 0x8000])); // NOPs
    /// let result = gb.run_for_dots(5);
    /// assert_eq!(result.stop, RunStop::Budget);
    /// assert_eq!(result.dots, 8); // Two complete 4-dot instructions.
    /// ```
    pub fn run_for_dots(&mut self, budget: u64) -> RunResult {
        self.run_until(budget, &[])
    }

    /// Run like [`Self::run_for_dots`] when the host will supply no external
    /// serial clock pulses during this call.
    ///
    /// On an open line, a byte already waiting for external clocks can stay
    /// pending across instructions and HALT. No bits shift or IRQ fires just
    /// because time passes. Writing SB or SC ends this optimization. A newly
    /// started transfer can still return [`RunStop::Serial`], as can an SB
    /// write during a transfer. Resume with the remaining budget.
    ///
    /// Attached devices, loopback, CPU and serial observers, watchpoints
    /// (including exceptions) and internally clocked bytes keep their usual
    /// service points. Hosts driving a link should use
    /// [`Self::run_until_frame`] or [`Self::run_for_dots`].
    ///
    /// ```
    /// use vibe_emu_core::{Cartridge, GameBoy, gameboy::RunStop};
    ///
    /// let mut gb = GameBoy::default();
    /// gb.load_cart(Cartridge::from_bytes(vec![0; 0x8000]));
    /// gb.edit().write(0xff01, 0x42).unwrap();
    /// gb.edit().write(0xff02, 0x80).unwrap();
    /// assert_eq!(gb.run_unlinked(256).stop, RunStop::Budget);
    /// assert_eq!(gb.pending_external_byte(), Some(0x42));
    /// assert_eq!(gb.run_for_dots(256).stop, RunStop::Serial);
    /// ```
    pub fn run_unlinked(&mut self, budget: u64) -> RunResult {
        if budget == 0 || !self.mmu.serial.transfer_active() || self.mmu.observed() {
            return self.run_for_dots(budget);
        }
        self.mmu.serial.begin_unlinked_run();
        let result = self.run_for_dots(budget);
        self.mmu.serial.end_unlinked_run();
        result
    }

    /// Advance toward a new presentation frame. This is an alias for
    /// [`Self::run_for_dots`]. It can return early for serial service, a
    /// watchpoint or a CPU fault. An existing frame never satisfies the call.
    ///
    /// When a serial transfer is active, service the endpoint and subtract
    /// the elapsed dots before resuming. Use saturating subtraction since
    /// the last instruction can overshoot the budget.
    ///
    /// ```
    /// use vibe_emu_core::{Cartridge, GameBoy, Model, gameboy::RunStop, serial::NullLinkPort};
    ///
    /// let mut gb = GameBoy::new(Model::default());
    /// gb.load_cart(Cartridge::from_bytes(vec![0; 0x8000]));
    /// gb.replace_link(Box::new(NullLinkPort::new(true))); // Loopback
    /// gb.edit().write(0xff01, 0x96).unwrap();
    /// gb.edit().write(0xff02, 0x80).unwrap(); // Start an externally clocked byte.
    /// let mut remaining = 140_448;
    /// while remaining > 0 {
    ///     let result = gb.run_until_frame(remaining);
    ///     remaining = remaining.saturating_sub(result.dots);
    ///     match result.stop {
    ///         RunStop::Serial => gb.clock_link(8), // Supply all eight pulses here.
    ///         RunStop::Frame => break,
    ///         other => panic!("stopped before a frame: {other:?}"),
    ///     }
    /// }
    /// assert_eq!(gb.inspect().serial().data, 0x96);
    /// assert!(!gb.inspect().serial().active);
    /// ```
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
                        || self.mmu.serial.needs_service())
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
                if breaks.is_empty() {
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
