use crate::debug::CpuEvent;
use crate::gameboy::StepKind;
use crate::hardware::{CgbRevision, DmgRevision, Model};
use crate::ppu::OamBugAccess;
use crate::watchpoints::{Exception, hooks};

// CPU flag bits as documented in gbdev.io/pandocs/The_CPU_Flags.html
const FLAG_Z: u8 = 0x80; // Zero
const FLAG_N: u8 = 0x40; // Subtract
const FLAG_H: u8 = 0x20; // Half Carry
const FLAG_C: u8 = 0x10; // Carry

// Interrupt vectors (gbdev.io/pandocs/Interrupts.html)
const INTERRUPT_VBLANK: u16 = 0x40;
const INTERRUPT_STAT: u16 = 0x48;
const INTERRUPT_TIMER: u16 = 0x50;
const INTERRUPT_SERIAL: u16 = 0x58;
const INTERRUPT_JOYPAD: u16 = 0x60;

// Post-boot CPU state from gbdev.io/pandocs/Power_Up_State.html
const BOOT_PC: u16 = 0x0100;
const BOOT_SP: u16 = 0xFFFE;

const DMG0_BOOT_A: u8 = 0x01;
const DMG0_BOOT_F: u8 = 0x00;
const DMG0_BOOT_B: u8 = 0xFF;
const DMG0_BOOT_C: u8 = 0x13;
const DMG0_BOOT_D: u8 = 0x00;
const DMG0_BOOT_E: u8 = 0xC1;
const DMG0_BOOT_H: u8 = 0x84;
const DMG0_BOOT_L: u8 = 0x03;

const DMG_ABC_BOOT_A: u8 = 0x01;
const DMG_ABC_BOOT_F: u8 = 0xB0;
const DMG_ABC_BOOT_B: u8 = 0x00;
const DMG_ABC_BOOT_C: u8 = 0x13;
const DMG_ABC_BOOT_D: u8 = 0x00;
const DMG_ABC_BOOT_E: u8 = 0xD8;
const DMG_ABC_BOOT_H: u8 = 0x01;
const DMG_ABC_BOOT_L: u8 = 0x4D;

const CGB_BOOT_A: u8 = 0x11;
const CGB_BOOT_F: u8 = 0x80;
const CGB_BOOT_B: u8 = 0x00;
const CGB_BOOT_C: u8 = 0x00;
const CGB_BOOT_D: u8 = 0xFF;
const CGB_BOOT_E: u8 = 0x56;
const CGB_BOOT_H: u8 = 0x00;
const CGB_BOOT_L: u8 = 0x0D;

// An M-cycle takes four CPU clocks at either speed (four or two LCD dots).
const CYCLES_PER_M_CYCLE: u16 = 4;

/// One deadline shared by ordinary CPU M-cycles. Device-local clocks may wait
/// until an observation, but an interrupt or bus-ownership event may not.
#[derive(Debug, Default)]
struct ClockBatch {
    active: bool,
    pending: u16,
    remaining: u16,
    link_from: u64,
}

/// LR35902 CPU state.
#[derive(Debug)]
pub struct Cpu {
    clock_batch: ClockBatch,
    /// Accumulator register.
    pub a: u8,
    /// Flags register (Z/N/H/C in bits 7-4).
    pub f: u8,
    /// General-purpose register B.
    pub b: u8,
    /// General-purpose register C.
    pub c: u8,
    /// General-purpose register D.
    pub d: u8,
    /// General-purpose register E.
    pub e: u8,
    /// General-purpose register H.
    pub h: u8,
    /// General-purpose register L.
    pub l: u8,
    /// Program counter.
    pub pc: u16,
    /// Stack pointer.
    pub sp: u16,
    /// Elapsed time in LCD dot periods, including HALT and STOP.
    pub cycles: u64,
    /// Interrupt master enable flag.
    pub ime: bool,
    /// Whether the CPU is halted waiting for an interrupt.
    pub halted: bool,
    /// Whether the CPU is in the STOP state.
    pub stopped: bool,
    pub(crate) stop_vram_blocked: bool,
    /// Whether the CPU is running in CGB double-speed mode.
    pub double_speed: bool,
    /// Set when the CPU encounters an illegal opcode.
    ///
    /// Once faulted the CPU refuses to execute further instructions.
    /// Frontends should check this flag in their run loop.
    pub faulted: bool,
    halt_bug: bool,
    stop_prefetch: Option<(u16, u8)>,
    dma_prefetch: Option<(u16, u8)>,
    ime_enable_delay: u8,
    halt_pc: Option<u16>,
    halt_pending: u8,
    first_halt_cycle: bool,
}

state_fields!(Cpu {
    a, f, b, c, d, e, h, l, pc, sp, cycles, ime, halted, stopped, double_speed, faulted,
    halt_bug, stop_prefetch = default, dma_prefetch = default, ime_enable_delay,
    halt_pc = default, halt_pending, first_halt_cycle = default,
} skip { clock_batch: Default::default() } read_only { stop_vram_blocked });

impl Cpu {
    pub(crate) fn debug_set_pc(&mut self, value: u16) {
        self.pc = value;
        self.stop_prefetch = None;
        self.dma_prefetch = None;
        self.halt_pc = None;
        self.halt_bug = false;
    }

    pub(crate) fn debug_jump(&mut self, value: u16, mmu: &mut crate::mmu::Mmu) {
        // A deliberate debugger redirect must release every owner of the
        // wait state without acknowledging an interrupt or advancing time.
        if self.halted {
            mmu.dma_leave_halt();
        }
        self.exit_halt();
        if self.stopped {
            self.stopped = false;
            mmu.ppu.leave_stop();
            mmu.hdma_wake();
        }
        self.faulted = false;
        self.debug_set_pc(value);
    }

    pub(crate) fn validate_state(&self) -> bool {
        !self.clock_batch.active
            && self.clock_batch.pending == 0
            && self.f & 0x0f == 0
            && self.ime_enable_delay <= 2
            && self.halt_pending <= 0x1f
    }
}

impl Cpu {
    /// Create a CPU initialized to the post-boot register state for the given
    /// hardware model.
    pub fn new(model: Model) -> Self {
        match model {
            Model::Cgb(_) | Model::Agb0 | Model::Agb => Self {
                clock_batch: ClockBatch::default(),
                a: CGB_BOOT_A,
                f: if model.is_agb() { 0 } else { CGB_BOOT_F },
                b: if model.is_agb() { 1 } else { CGB_BOOT_B },
                c: CGB_BOOT_C,
                d: CGB_BOOT_D,
                e: CGB_BOOT_E,
                h: CGB_BOOT_H,
                l: CGB_BOOT_L,
                pc: BOOT_PC,
                sp: BOOT_SP,
                cycles: 0,
                ime: false,
                halted: false,
                stopped: false,
                stop_vram_blocked: false,
                double_speed: false,
                faulted: false,
                halt_bug: false,
                stop_prefetch: None,
                dma_prefetch: None,
                ime_enable_delay: 0,
                halt_pc: None,
                halt_pending: 0,
                first_halt_cycle: false,
            },
            Model::Mgb | Model::Sgb | Model::Sgb2 => {
                let mut cpu = Self::new(Model::default());
                cpu.a = if matches!(model, Model::Mgb | Model::Sgb2) {
                    0xff
                } else {
                    1
                };
                if model.is_sgb() {
                    cpu.f = 0;
                    cpu.c = 0x14;
                    cpu.e = 0;
                    cpu.h = 0xc0;
                    cpu.l = 0x60;
                }
                cpu
            }
            Model::Dmg(dmg_revision) => {
                let (a, f, b, c, d, e, h, l) = match dmg_revision {
                    DmgRevision::Rev0 => (
                        DMG0_BOOT_A,
                        DMG0_BOOT_F,
                        DMG0_BOOT_B,
                        DMG0_BOOT_C,
                        DMG0_BOOT_D,
                        DMG0_BOOT_E,
                        DMG0_BOOT_H,
                        DMG0_BOOT_L,
                    ),
                    DmgRevision::RevA | DmgRevision::RevB | DmgRevision::RevC => (
                        DMG_ABC_BOOT_A,
                        DMG_ABC_BOOT_F,
                        DMG_ABC_BOOT_B,
                        DMG_ABC_BOOT_C,
                        DMG_ABC_BOOT_D,
                        DMG_ABC_BOOT_E,
                        DMG_ABC_BOOT_H,
                        DMG_ABC_BOOT_L,
                    ),
                };
                Self {
                    clock_batch: ClockBatch::default(),
                    a,
                    f,
                    b,
                    c,
                    d,
                    e,
                    h,
                    l,
                    pc: BOOT_PC,
                    sp: BOOT_SP,
                    cycles: 0,
                    ime: false,
                    halted: false,
                    stopped: false,
                    stop_vram_blocked: false,
                    double_speed: false,
                    faulted: false,
                    halt_bug: false,
                    stop_prefetch: None,
                    dma_prefetch: None,
                    ime_enable_delay: 0,
                    halt_pc: None,
                    halt_pending: 0,
                    first_halt_cycle: false,
                }
            }
        }
    }

    /// Create a CPU initialized to an approximate power-on state suitable for
    /// executing a boot ROM.
    ///
    /// Power-on register contents are identical regardless of model — boot ROMs
    /// re-initialize early.
    pub fn new_power_on() -> Self {
        Self {
            clock_batch: ClockBatch::default(),
            a: 0,
            f: 0,
            b: 0,
            c: 0,
            d: 0,
            e: 0,
            h: 0,
            l: 0,
            pc: 0x0000,
            sp: 0x0000,
            cycles: 0,
            ime: false,
            halted: false,
            stopped: false,
            stop_vram_blocked: false,
            double_speed: false,
            faulted: false,
            halt_bug: false,
            stop_prefetch: None,
            dma_prefetch: None,
            ime_enable_delay: 0,
            halt_pc: None,
            halt_pending: 0,
            first_halt_cycle: false,
        }
    }

    fn get_bc(&self) -> u16 {
        ((self.b as u16) << 8) | self.c as u16
    }

    fn set_bc(&mut self, val: u16) {
        self.b = (val >> 8) as u8;
        self.c = val as u8;
    }

    fn get_de(&self) -> u16 {
        ((self.d as u16) << 8) | self.e as u16
    }

    fn set_de(&mut self, val: u16) {
        self.d = (val >> 8) as u8;
        self.e = val as u8;
    }

    /// Returns the HL register pair as a 16-bit value.
    pub fn get_hl(&self) -> u16 {
        ((self.h as u16) << 8) | self.l as u16
    }

    fn set_hl(&mut self, val: u16) {
        self.h = (val >> 8) as u8;
        self.l = val as u8;
    }

    fn enter_halt(&mut self, next_pc: u16, buffered: u8) {
        self.halted = true;
        self.halt_pc = Some(next_pc);
        self.halt_pending = buffered;
        self.first_halt_cycle = true;
    }

    fn exit_halt(&mut self) {
        self.halted = false;
        self.halt_pc = None;
        self.halt_pending = 0;
        self.first_halt_cycle = false;
    }

    fn next_interrupt(pending: u8) -> (u8, u16) {
        if pending & 0x01 != 0 {
            (0x01, INTERRUPT_VBLANK)
        } else if pending & 0x02 != 0 {
            (0x02, INTERRUPT_STAT)
        } else if pending & 0x04 != 0 {
            (0x04, INTERRUPT_TIMER)
        } else if pending & 0x08 != 0 {
            (0x08, INTERRUPT_SERIAL)
        } else {
            (0x10, INTERRUPT_JOYPAD)
        }
    }

    #[inline(always)]
    fn tick(&mut self, mmu: &mut crate::mmu::Mmu, m_cycles: u8) {
        self.tick_clocks(mmu, CYCLES_PER_M_CYCLE * u16::from(m_cycles));
    }

    #[inline(always)]
    fn tick_clocks(&mut self, mmu: &mut crate::mmu::Mmu, cpu_cycles: u16) {
        let dot_cycles = cpu_cycles >> u32::from(self.double_speed);
        self.cycles += dot_cycles as u64;

        if cpu_cycles == 4 && self.clock_batch.remaining >= 4 {
            self.clock_batch.remaining -= 4;
            self.clock_batch.pending += 4;
            return;
        }
        self.tick_clock_boundary(mmu, cpu_cycles);
    }

    #[inline(never)]
    fn tick_clock_boundary(&mut self, mmu: &mut crate::mmu::Mmu, cpu_cycles: u16) {
        self.synchronize_clocks(mmu);
        if cpu_cycles == 4 && self.clock_batch.active && !self.halted && !self.stopped {
            // An observation invalidates a deadline, but need not require a
            // device event. Re-certify after the access, before advancing the
            // next ordinary M-cycle. Multi-cycle ticks retain their indivisible
            // APU pipeline ordering through tick_devices below.
            let remaining = mmu.refresh_cpu_batch_idle_cycles(self.double_speed);
            if remaining >= 4 {
                self.clock_batch.remaining = remaining - 4;
                self.clock_batch.pending = 4;
                return;
            }
        }
        self.tick_devices(mmu, cpu_cycles);
        if self.clock_batch.active && !self.halted && !self.stopped {
            self.clock_batch.remaining = mmu.cpu_batch_idle_cycles(self.double_speed);
        }
    }

    #[inline]
    fn synchronize_clocks(&mut self, mmu: &mut crate::mmu::Mmu) {
        self.clock_batch.remaining = 0;
        let pending = std::mem::take(&mut self.clock_batch.pending);
        if pending != 0 {
            mmu.queue_idle_cpu_cycles(pending, self.double_speed);
        }
    }

    #[inline(always)]
    fn synchronize_bus_access(&mut self, mmu: &mut crate::mmu::Mmu, addr: u16, write: bool) {
        // ROM fetches and ordinary RAM cannot observe device clocks. Mapper
        // writes, cartridge RAM/RTC, video memory and all I/O can. HRAM remains
        // ordinary RAM; IE is included among the observations.
        if (write && addr < 0x8000)
            || (0x8000..=0xbfff).contains(&addr)
            || (0xfe00..=0xff7f).contains(&addr)
            || addr == 0xffff
        {
            self.synchronize_clocks(mmu);
            if write && addr == 0xff02 {
                // The final M-cycle of an SC write can already ask the
                // endpoint for a byte. Deliver the time *before* this
                // transfer now, or the printer sees a whole CPU batch of
                // silence immediately after receiving its first byte.
                self.synchronize_link(mmu);
                self.clock_batch.link_from = self.cycles;
            }
        }
    }

    fn synchronize_link(&mut self, mmu: &mut crate::mmu::Mmu) {
        let from = std::mem::take(&mut self.clock_batch.link_from);
        mmu.serial.advance_time((self.cycles - from) as u32);
    }

    #[inline(never)]
    fn tick_devices(&mut self, mmu: &mut crate::mmu::Mmu, cpu_cycles: u16) {
        let dot_cycles = cpu_cycles >> u32::from(self.double_speed);

        let prev_dot_div = mmu.dot_div;
        mmu.dot_div = mmu.dot_div.wrapping_add(dot_cycles);

        let prev_cpu_div = mmu.step_cpu_peripherals(cpu_cycles, dot_cycles);

        // Advance APU domains in the same order as before (2 MHz -> frame sequencer -> 1 MHz).
        mmu.apu.run_cpu_tick_steps(
            dot_cycles,
            prev_cpu_div,
            cpu_cycles,
            prev_dot_div,
            dot_cycles,
            self.double_speed,
        );
        mmu.serial.step_cpu_steps(
            prev_cpu_div,
            u32::from(cpu_cycles),
            self.double_speed,
            &mut mmu.if_reg,
        );

        mmu.set_dma_halted(self.halted);
        let vram_dma_running = (self.dma_prefetch.is_some() || self.stopped) && mmu.gdma_active();
        if mmu.dma_active() || mmu.hdma_armed() || vram_dma_running {
            mmu.synchronize_ppu();
            for elapsed in 0..dot_cycles {
                // CPU cycles already point to the end of this tick. DMA
                // drives its byte before the corresponding PPU dot advances.
                if let Some(listener) = &mut mmu.trace_observer {
                    listener.dot = self.cycles - u64::from(dot_cycles - elapsed);
                }
                if !self.halted && !self.stopped {
                    if vram_dma_running {
                        mmu.step_dma_buses();
                    } else {
                        mmu.dma_step(1);
                    }
                } else if self.stopped && vram_dma_running {
                    mmu.vram_dma_dot();
                }
                mmu.ppu.step(1, &mut mmu.if_reg);
                if !self.halted && !self.stopped {
                    mmu.observe_hdma_dot();
                }
            }
            // HALT entry and wake can finish a pending OAM byte at the
            // boundary itself, with no further PPU advance.
            if let Some(listener) = &mut mmu.trace_observer {
                listener.dot = self.cycles;
            }
        } else {
            mmu.step_ppu(dot_cycles);
            mmu.dma_step(dot_cycles);
        }
    }

    fn speed_switch_stall(&mut self, mmu: &mut crate::mmu::Mmu, dma_granted: bool) {
        // AGE measures 128 increments of the 4096 Hz timer during this
        // wait: 0x20000 CPU clocks at the new speed. DIV wraps twice.
        for _ in 0..0x8000 {
            if mmu.if_reg & mmu.ie_reg & 0x1F != 0 {
                return;
            }
            self.tick(mmu, 1);
            if mmu.gdma_active() {
                mmu.finish_vram_dma_mcycle();
            }
            if mmu.if_reg & mmu.ie_reg & 0x1F != 0 {
                // An interrupt that arrives during STOP's settling wait
                // takes one additional M-cycle to release the CPU.
                self.tick(mmu, 1);
                // STOP has consumed its second byte before entering the
                // wait. A waking interrupt discards that prefetched byte.
                self.pc = self.pc.wrapping_add(1);
                self.stop_prefetch = None;
                return;
            }
        }
        if !dma_granted {
            // At the end of the oscillator wait the CPU consumes STOP's padding
            // and takes a wake M-cycle. A granted HDMA preserves the prefetched
            // opcode instead, even if the transfer changed the byte in memory.
            self.stop_prefetch = None;
            self.pc = self.pc.wrapping_add(1);
        }
        // After switching to normal speed, a completed opcode-fetch grant
        // already supplied the wake cycle. Otherwise OAM resumes on this cycle.
        self.stopped = false;
        if !dma_granted || self.double_speed {
            self.tick(mmu, 1);
        }
    }

    #[inline(always)]
    fn fetch8<const OBSERVE: u8>(&mut self, mmu: &mut crate::mmu::Mmu) -> u8 {
        self.synchronize_bus_access(mmu, self.pc, false);
        mmu.last_cpu_pc = Some(self.pc);
        let val = mmu.trace_read::<OBSERVE>(self.pc, OamBugAccess::ReadDuringIncDec, self.cycles);
        self.pc = self.pc.wrapping_add(1);
        self.tick(mmu, 1);
        val
    }

    #[inline(always)]
    fn fetch16<const OBSERVE: u8>(&mut self, mmu: &mut crate::mmu::Mmu) -> u16 {
        let lo = self.fetch8::<OBSERVE>(mmu) as u16;
        let hi = self.fetch8::<OBSERVE>(mmu) as u16;
        (hi << 8) | lo
    }

    #[inline(always)]
    fn read8<const OBSERVE: u8>(&mut self, mmu: &mut crate::mmu::Mmu, addr: u16) -> u8 {
        self.read_data::<OBSERVE>(mmu, addr, OamBugAccess::Read)
    }

    #[inline(always)]
    fn read_data<const OBSERVE: u8>(
        &mut self,
        mmu: &mut crate::mmu::Mmu,
        addr: u16,
        access: OamBugAccess,
    ) -> u8 {
        if OBSERVE >= hooks::BUS && matches!(access, OamBugAccess::ReadDuringIncDec) {
            mmu.watchpoints.idu(addr);
        }
        self.synchronize_bus_access(mmu, addr, false);
        mmu.last_cpu_pc = Some(self.pc);
        let val = mmu.trace_read::<OBSERVE>(addr, access, self.cycles);
        self.tick(mmu, 1);
        val
    }

    #[inline(always)]
    fn write8<const OBSERVE: u8>(&mut self, mmu: &mut crate::mmu::Mmu, addr: u16, val: u8) {
        self.synchronize_bus_access(mmu, addr, true);
        mmu.last_cpu_pc = Some(self.pc);
        if addr == 0xff0f {
            // The CPU write wins over an IRQ asserted on the first LCD
            // dot of this M-cycle. Later requests survive the write.
            let strobe = 1 + u16::from(self.double_speed);
            self.tick_clocks(mmu, strobe);
            mmu.trace_write::<OBSERVE>(addr, val, self.cycles);
            self.tick_clocks(mmu, 4 - strobe);
        } else {
            mmu.trace_write::<OBSERVE>(addr, val, self.cycles);
            self.tick(mmu, 1);
        }
    }

    #[inline(always)]
    fn write16<const OBSERVE: u8>(&mut self, mmu: &mut crate::mmu::Mmu, addr: u16, val: u16) {
        self.write8::<OBSERVE>(mmu, addr, val as u8);
        self.write8::<OBSERVE>(mmu, addr.wrapping_add(1), (val >> 8) as u8);
    }

    #[cfg(test)]
    /// Formatted CPU state string for debugging.
    pub fn debug_state(&self) -> String {
        format!(
            "AF:{:04X} BC:{:04X} DE:{:04X} HL:{:04X} PC:{:04X} SP:{:04X} CY:{}",
            ((self.a as u16) << 8) | self.f as u16,
            ((self.b as u16) << 8) | self.c as u16,
            ((self.d as u16) << 8) | self.e as u16,
            self.get_hl(),
            self.pc,
            self.sp,
            self.cycles
        )
    }

    #[inline(always)]
    fn tick_idu<const OBSERVE: u8>(&mut self, mmu: &mut crate::mmu::Mmu, addr: u16) {
        // The 16-bit increment/decrement unit drives its input address
        // during this internal M-cycle, even without a CPU write strobe.
        if addr >> 8 == 0xfe {
            if OBSERVE >= hooks::BUS {
                mmu.watchpoints.idu(addr);
            }
            self.synchronize_clocks(mmu);
            mmu.synchronize_ppu();
            mmu.ppu.oam_bug_access(addr, OamBugAccess::Write);
        }
        self.tick(mmu, 1);
    }

    fn push_stack<const OBSERVE: u8>(&mut self, mmu: &mut crate::mmu::Mmu, val: u16) {
        self.tick_idu::<OBSERVE>(mmu, self.sp);
        self.sp = self.sp.wrapping_sub(1);
        self.write8::<OBSERVE>(mmu, self.sp, (val >> 8) as u8);
        self.sp = self.sp.wrapping_sub(1);
        self.write8::<OBSERVE>(mmu, self.sp, val as u8);
    }

    fn pop_stack<const OBSERVE: u8>(&mut self, mmu: &mut crate::mmu::Mmu) -> u16 {
        // Only the first stack read coincides with the IDU strobe.
        let lo = self.read_data::<OBSERVE>(mmu, self.sp, OamBugAccess::ReadDuringIncDec) as u16;
        self.sp = self.sp.wrapping_add(1);
        let hi = self.read8::<OBSERVE>(mmu, self.sp) as u16;
        self.sp = self.sp.wrapping_add(1);
        (hi << 8) | lo
    }

    // LD, ALU and CB instructions use the same three-bit register selector.
    // Selector six performs a timed memory access through HL.
    #[inline(always)]
    fn read_reg<const OBSERVE: u8>(&mut self, mmu: &mut crate::mmu::Mmu, index: u8) -> u8 {
        match index & 7 {
            0 => self.b,
            1 => self.c,
            2 => self.d,
            3 => self.e,
            4 => self.h,
            5 => self.l,
            6 => self.read8::<OBSERVE>(mmu, self.get_hl()),
            _ => self.a,
        }
    }

    #[inline(always)]
    fn write_reg<const OBSERVE: u8>(&mut self, mmu: &mut crate::mmu::Mmu, index: u8, val: u8) {
        match index & 7 {
            0 => self.b = val,
            1 => self.c = val,
            2 => self.d = val,
            3 => self.e = val,
            4 => self.h = val,
            5 => self.l = val,
            6 => {
                let addr = self.get_hl();
                self.write8::<OBSERVE>(mmu, addr, val);
            }
            _ => self.a = val,
        }
    }

    fn handle_cb<const OBSERVE: u8>(&mut self, opcode: u8, mmu: &mut crate::mmu::Mmu) {
        match opcode {
            0x00..=0x07 => {
                let val = self.read_reg::<OBSERVE>(mmu, opcode);
                let res = val.rotate_left(1);
                self.write_reg::<OBSERVE>(mmu, opcode, res);
                self.f =
                    if res == 0 { FLAG_Z } else { 0 } | if val & 0x80 != 0 { FLAG_C } else { 0 };
            }
            0x08..=0x0F => {
                let val = self.read_reg::<OBSERVE>(mmu, opcode);
                let res = val.rotate_right(1);
                self.write_reg::<OBSERVE>(mmu, opcode, res);
                self.f =
                    if res == 0 { FLAG_Z } else { 0 } | if val & 0x01 != 0 { FLAG_C } else { 0 };
            }
            0x10..=0x17 => {
                let val = self.read_reg::<OBSERVE>(mmu, opcode);
                let carry_in = if self.f & FLAG_C != 0 { 1 } else { 0 };
                let res = (val << 1) | carry_in;
                self.write_reg::<OBSERVE>(mmu, opcode, res);
                self.f =
                    if res == 0 { FLAG_Z } else { 0 } | if val & 0x80 != 0 { FLAG_C } else { 0 };
            }
            0x18..=0x1F => {
                let val = self.read_reg::<OBSERVE>(mmu, opcode);
                let carry_in = if self.f & FLAG_C != 0 { 1 } else { 0 };
                let res = (val >> 1) | ((carry_in as u8) << 7);
                self.write_reg::<OBSERVE>(mmu, opcode, res);
                self.f =
                    if res == 0 { FLAG_Z } else { 0 } | if val & 0x01 != 0 { FLAG_C } else { 0 };
            }
            0x20..=0x27 => {
                let val = self.read_reg::<OBSERVE>(mmu, opcode);
                let res = val << 1;
                self.write_reg::<OBSERVE>(mmu, opcode, res);
                self.f =
                    if res == 0 { FLAG_Z } else { 0 } | if val & 0x80 != 0 { FLAG_C } else { 0 };
            }
            0x28..=0x2F => {
                let val = self.read_reg::<OBSERVE>(mmu, opcode);
                let res = (val >> 1) | (val & 0x80);
                self.write_reg::<OBSERVE>(mmu, opcode, res);
                self.f =
                    if res == 0 { FLAG_Z } else { 0 } | if val & 0x01 != 0 { FLAG_C } else { 0 };
            }
            0x30..=0x37 => {
                let val = self.read_reg::<OBSERVE>(mmu, opcode);
                let res = val.rotate_left(4);
                self.write_reg::<OBSERVE>(mmu, opcode, res);
                self.f = if res == 0 { FLAG_Z } else { 0 };
            }
            0x38..=0x3F => {
                let val = self.read_reg::<OBSERVE>(mmu, opcode);
                let res = val >> 1;
                self.write_reg::<OBSERVE>(mmu, opcode, res);
                self.f =
                    if res == 0 { FLAG_Z } else { 0 } | if val & 0x01 != 0 { FLAG_C } else { 0 };
            }
            0x40..=0x7F => {
                let bit = (opcode - 0x40) >> 3;
                // BIT (HL) performs only the read, for 12 clocks in total.
                let val = self.read_reg::<OBSERVE>(mmu, opcode);
                self.f =
                    (self.f & FLAG_C) | FLAG_H | if val & (1 << bit) == 0 { FLAG_Z } else { 0 };
            }
            0x80..=0xBF => {
                let bit = (opcode - 0x80) >> 3;
                let mut val = self.read_reg::<OBSERVE>(mmu, opcode);
                val &= !(1 << bit);
                self.write_reg::<OBSERVE>(mmu, opcode, val);
            }
            0xC0..=0xFF => {
                let bit = (opcode - 0xC0) >> 3;
                let mut val = self.read_reg::<OBSERVE>(mmu, opcode);
                val |= 1 << bit;
                self.write_reg::<OBSERVE>(mmu, opcode, val);
            }
        }
    }

    #[inline(always)]
    fn handle_interrupts<const OBSERVE: u8>(&mut self, mmu: &mut crate::mmu::Mmu) {
        // Most instructions have nothing to dispatch. A pending interrupt can
        // wake HALT even with IME clear. Keep the stack and vector work out of
        // the instruction loop in every hook configuration.
        let pending = (mmu.if_reg & mmu.ie_reg) & 0x1f;
        if pending != 0 && (self.ime || self.halted) {
            self.dispatch_interrupt::<OBSERVE>(mmu, pending);
        }
    }

    #[inline(never)]
    fn dispatch_interrupt<const OBSERVE: u8>(&mut self, mmu: &mut crate::mmu::Mmu, pending: u8) {
        if self.ime {
            let (initial_bit, _) = Self::next_interrupt(pending);
            let mut return_pc = self.pc;

            if let Some(halt_pc) = self.halt_pc {
                if (self.halt_pending & initial_bit) != 0 {
                    return_pc = halt_pc.wrapping_sub(1);
                } else if self.halted {
                    return_pc = halt_pc;
                }
            }

            if self.halted {
                mmu.dma_leave_halt();
                self.halted = false;
            }
            // The LCD bus grant wins arbitration before interrupt entry.
            // The stack writes must wait until VRAM DMA releases the CPU.
            mmu.service_hdma_request();
            if mmu.gdma_active() {
                return;
            }
            if self.halt_bug && self.dma_prefetch.is_some() {
                // HALT's speculative read did not increment PC. Interrupt
                // entry still backs up the prefetched return address.
                return_pc = self.pc.wrapping_sub(1);
                self.halt_bug = false;
            }
            self.dma_prefetch = None;
            self.ime = false;

            // Interrupt entry normally consumes 5 M-cycles total. Two of those cycles are the
            // stack pushes; the other 3 are internal cycles that occur before the
            // pushes. Ordering matters because IE/IF can change while the CPU is
            // acknowledging the interrupt (Pinball Deluxe relies on this).
            // On CGB B/C an interrupt already pending at a speed-switching
            // STOP reuses one entry M-cycle. Interrupts arriving during the
            // settling wait discard the prefetch and use the normal entry.
            if OBSERVE >= hooks::BUS {
                mmu.watchpoints.instruction_pc = None;
            }
            if OBSERVE == hooks::ALL
                && let Some(listener) = &mut mmu.trace_observer
            {
                (listener.sink)(crate::debug::TraceEvent::InterruptStart {
                    dot: self.cycles,
                    lcd_position: mmu.ppu.lcd_position(),
                });
            }
            let immediate_stop_irq = self.stop_prefetch.is_some()
                && matches!(
                    mmu.model().cgb_revision(),
                    Some(CgbRevision::RevB | CgbRevision::RevC)
                );
            self.tick(mmu, if immediate_stop_irq { 1 } else { 2 });
            self.tick_idu::<OBSERVE>(mmu, self.sp);

            // Interrupt entry pushes the return address onto the stack.
            // If the upper-byte push targets IE ($FFFF), the write can change
            // which interrupt is dispatched (or cancel dispatch entirely).
            // Re-check IE/IF after the upper-byte push but before the lower-byte
            // push to match hardware (mooneye "interrupts/ie_push").

            // Upper byte push.
            self.sp = self.sp.wrapping_sub(1);
            self.write8::<OBSERVE>(mmu, self.sp, (return_pc >> 8) as u8);

            let queue = (mmu.ie_reg & mmu.if_reg) & 0x1F;

            #[cfg(feature = "cpu-trace")]
            {
                if queue != pending || (queue != 0 && Self::next_interrupt(queue).0 != initial_bit)
                {
                    core_trace!(
                        target: "vibe_emu_core::cpu",
                        "irq-entry change: pc={:04X} sp={:04X} pending={:02X} queue={:02X} if={:02X} ie={:02X}",
                        self.pc,
                        self.sp,
                        pending,
                        queue,
                        mmu.if_reg,
                        mmu.ie_reg
                    );
                }
            }

            // The low-byte push still occurs even if the dispatch is cancelled.
            let (bit, vector) = if queue == 0 {
                (0, 0)
            } else {
                Self::next_interrupt(queue)
            };

            // Lower byte push.
            self.sp = self.sp.wrapping_sub(1);
            self.synchronize_bus_access(mmu, self.sp, true);
            mmu.last_cpu_pc = Some(self.pc);
            mmu.trace_write::<OBSERVE>(self.sp, return_pc as u8, self.cycles);
            // IF acknowledge shares the last stack write. A source that
            // rises after its acknowledge strobe remains pending on exit.
            let ack_clock = match bit {
                0x01 | 0x02 => 2,
                0x04 if !mmu.is_cgb() => 2,
                0x08 if !mmu.is_cgb() => 3,
                _ => 4,
            };
            self.tick_clocks(mmu, ack_clock);
            mmu.if_reg &= !bit;
            if ack_clock < 4 {
                self.tick_clocks(mmu, 4 - ack_clock);
            }

            if bit != 0 {
                // EI; HALT can push the HALT address for re-execution, but
                // interrupt dispatch still leaves HALT immediately. Keeping
                // the CPU halted here delays the handler until another IRQ
                // and turns the returning HALT into a spurious HALT bug.
                self.exit_halt();
                self.pc = vector;
            } else {
                self.exit_halt();
                self.pc = 0;
            }

            if OBSERVE == hooks::ALL {
                mmu.observe(CpuEvent::Interrupt {
                    dot: self.cycles,
                    return_pc,
                    vector: self.pc,
                });
            }

            #[cfg(feature = "cpu-trace")]
            {
                if bit != 0 && bit != initial_bit {
                    core_trace!(
                        target: "vibe_emu_core::cpu",
                        "irq hijack: initial={:02X} chosen={:02X} vector={:04X} if={:02X} ie={:02X}",
                        initial_bit,
                        bit,
                        vector,
                        mmu.if_reg,
                        mmu.ie_reg
                    );
                }
            }
        } else if self.halted {
            mmu.dma_leave_halt();
            self.exit_halt();
        }
    }

    /// Execute instructions for a dot budget, stopping at a frame or serial
    /// service point. The final instruction may exceed the budget. A zero
    /// budget does nothing; STOP/faults return after at most one step.
    ///
    /// CPU and bus accesses retain their normal timing. Peripheral clocks are
    /// combined between observations and synchronized before returning. Timer
    /// and PPU batches stop before events, preserving interrupt and DMA timing.
    /// Attached link endpoints retain instruction polling unless they opt out.
    /// An exception hit returns after the matching step, including interrupt entry.
    /// Debuggers requiring instruction boundaries should use [`Self::step`].
    pub fn run_for_dots(&mut self, mmu: &mut crate::mmu::Mmu, dots: u16) {
        if dots == 0 {
            return;
        }
        if mmu.requires_single_step() {
            self.step(mmu);
            return;
        }
        if mmu.serial.requires_instruction_polling() {
            self.step_with_halt_batch(mmu, dots.min(256));
            return;
        }
        // The rule set is stable until this run returns to the host.
        if mmu.watchpoints.checking_bus() {
            self.run_batch::<{ hooks::BUS }>(mmu, dots);
        } else if mmu.watchpoints.checking_exceptions() {
            self.run_batch::<{ hooks::OPCODES }>(mmu, dots);
        } else {
            self.run_batch::<{ hooks::NONE }>(mmu, dots);
        }
    }

    fn run_batch<const OBSERVE: u8>(&mut self, mmu: &mut crate::mmu::Mmu, dots: u16) {
        self.clock_batch.link_from = self.cycles;
        let target = self.cycles + u64::from(dots);
        mmu.begin_peripheral_batch();
        mmu.apu.begin_cpu_batch();
        mmu.begin_ppu_batch();
        self.clock_batch.active = true;
        self.clock_batch.remaining = mmu.cpu_batch_idle_cycles(self.double_speed);
        while self.cycles < target {
            let before = self.cycles;
            if OBSERVE >= hooks::BUS {
                mmu.watchpoints.instruction_pc = Some(self.pc);
            }
            if !self.halted || !self.try_halt_batch(mmu, (target - self.cycles) as u16) {
                self.step_instruction::<OBSERVE>(mmu);
            }
            // Retire the entire instruction (including any interrupt entry)
            // before handing its first hit back to GameBoy::run_until.
            if (OBSERVE != hooks::NONE && mmu.watchpoints.has_hit())
                || mmu.ppu.frame_ready()
                || mmu.serial.needs_service()
                || self.faulted
                || self.stopped
                || self.cycles == before
            {
                break;
            }
        }
        if OBSERVE >= hooks::BUS {
            mmu.watchpoints.instruction_pc = None;
        }
        self.synchronize_clocks(mmu);
        mmu.end_ppu_batch();
        mmu.apu.end_cpu_batch();
        mmu.end_peripheral_batch();
        self.synchronize_link(mmu);
        self.clock_batch = ClockBatch::default();
    }

    /// Execute one instruction, or combine HALT cycles within `max_idle_dots`.
    ///
    /// Only HALT intervals without CPU-visible events are combined. The APU
    /// handles audio events locally; interrupt delivery, DMA, serial transfers,
    /// and frame boundaries use ordinary stepping. Instructions may exceed
    /// the budget just as with [`Self::step`].
    /// Use `step` when observing the machine after every instruction/M-cycle.
    pub fn step_with_halt_batch(&mut self, mmu: &mut crate::mmu::Mmu, max_idle_dots: u16) {
        if mmu.observed() {
            self.step(mmu);
            return;
        }
        self.clock_batch.link_from = self.cycles;
        if !self.try_halt_batch(mmu, max_idle_dots) {
            self.step_instruction::<{ hooks::NONE }>(mmu);
        }
        self.synchronize_link(mmu);
    }

    fn try_halt_batch(&mut self, mmu: &mut crate::mmu::Mmu, max_idle_dots: u16) -> bool {
        self.synchronize_clocks(mmu);
        mmu.synchronize_ppu();
        mmu.synchronize_timer();
        if self.halted
            && !self.stopped
            && !self.faulted
            && (mmu.if_reg & mmu.ie_reg & 0x1f) == 0
            && !mmu.dma_active()
            && !mmu.hdma_armed()
            && !mmu.gdma_active()
            && !mmu.serial.needs_service()
        {
            let m_dots = if self.double_speed { 2 } else { 4 };
            let dots = max_idle_dots
                .min(mmu.ppu.idle_dots())
                .min(mmu.timer.idle_cycles() >> u32::from(self.double_speed));
            let dots = dots / m_dots * m_dots;
            if dots >= m_dots * 2 {
                let first = std::mem::take(&mut self.first_halt_cycle);
                let cpu_cycles = dots << u32::from(self.double_speed);
                self.cycles += u64::from(dots);
                let prev_dot_div = mmu.dot_div;
                mmu.dot_div = mmu.dot_div.wrapping_add(dots);
                let prev_cpu_div = mmu.step_cpu_peripherals(cpu_cycles, dots);
                mmu.apu
                    .run_halt_steps(dots, prev_cpu_div, prev_dot_div, self.double_speed, first);
                let hblank = mmu.ppu.step(dots, &mut mmu.if_reg);
                debug_assert!(!hblank);
                mmu.dma_step(dots);
                return true;
            }
        }
        false
    }

    /// Execute one instruction and update internal state accordingly.
    pub fn step(&mut self, mmu: &mut crate::mmu::Mmu) {
        self.step_report(mmu);
    }

    pub(crate) fn step_report(&mut self, mmu: &mut crate::mmu::Mmu) -> StepKind {
        self.clock_batch.link_from = self.cycles;
        mmu.watchpoints.instruction_pc = Some(self.pc);
        let result = self.step_instruction::<{ hooks::ALL }>(mmu);
        mmu.watchpoints.instruction_pc = None;
        self.synchronize_link(mmu);
        result
    }

    // Keep the bounded runner's decoder in its loop, allowing clock-deadline
    // and register state to remain visible across instruction boundaries.
    // Each batch selects its debugger hooks before entering the loop.
    // Specialize all CPU bus strobes, including stack and interrupt accesses,
    // so playback keeps the same clocks without testing debugger hooks.
    #[inline(always)]
    fn step_instruction<const OBSERVE: u8>(&mut self, mmu: &mut crate::mmu::Mmu) -> StepKind {
        if self.faulted {
            // Keep hardware clocks advancing after a CPU fault so callers that
            // wait on PPU/timer progress do not spin forever. Frontends can
            // still stop emulation by checking `faulted` explicitly.
            self.tick(mmu, 1);
            return StepKind::Fault;
        }

        if self.stopped {
            let dots = CYCLES_PER_M_CYCLE >> u32::from(self.double_speed);
            self.cycles += u64::from(dots);
            let div = mmu.step_cpu_peripherals(0, dots);
            if mmu.is_cgb() {
                // The LCD dot clock continues while the CPU divider and SCK stop.
                let prev_dot_div = mmu.dot_div;
                mmu.dot_div = mmu.dot_div.wrapping_add(dots);
                mmu.apu
                    .run_cpu_tick_steps(dots, div, 0, prev_dot_div, dots, self.double_speed);
                mmu.step_ppu(dots);
            } else {
                // The cartridge RTC and host frame/input deadlines still see
                // elapsed time while the system oscillator is stopped.
                mmu.ppu.step_stopped_lcd(dots);
            }
            if mmu.input.read() & 15 != 15 {
                mmu.synchronize_ppu();
                self.stopped = false;
                mmu.ppu.leave_stop();
                mmu.hdma_wake();
                // Oscillator wake interval in SameBoy v1.0.2 GB_cpu_run
                // (Core/sm83_cpu.c, Lior Halphon, MIT/Expat).
                self.tick(mmu, 2);
                self.handle_interrupts::<OBSERVE>(mmu);
            }
            return StepKind::Stop;
        }
        if !self.halted {
            mmu.service_hdma_request();
        }
        let mut opcode_clocked = false;
        if mmu.gdma_active() {
            // The opcode read completes before the CPU yields the bus. Its
            // operands are read after the transfer, even when PC is in VRAM.
            if self.dma_prefetch.is_none() {
                self.synchronize_bus_access(mmu, self.pc, false);
                mmu.last_cpu_pc = Some(self.pc);
                self.dma_prefetch = self.stop_prefetch.take().or_else(|| {
                    Some((
                        self.pc,
                        mmu.trace_read::<OBSERVE>(self.pc, OamBugAccess::Read, self.cycles),
                    ))
                });
            }
            self.tick(mmu, 1);
            mmu.finish_vram_dma_mcycle();
            if mmu.gdma_active() {
                return StepKind::Dma;
            }
            if !self.halt_bug || self.dma_prefetch.is_none() {
                if self.ime {
                    self.handle_interrupts::<OBSERVE>(mmu);
                }
                return StepKind::Dma;
            }
            // HALT's prefetched opcode already owns the decode cycle. It
            // retires before the CPU samples interrupts again; its operands
            // follow the last DMA byte on the released bus.
            opcode_clocked = true;
        }

        if self.halted {
            let first = std::mem::take(&mut self.first_halt_cycle);
            if !mmu.is_cgb() && !first {
                // After the first idle M-cycle, DMG samples halfway through its idle
                // M-cycle. An IRQ raised in the second half waits until the
                // next cycle; CGB samples at the start of the M-cycle instead.
                self.tick_clocks(mmu, 2);
                let wake = mmu.if_reg & mmu.ie_reg & 0x1F != 0;
                self.tick_clocks(mmu, 2);
                if !wake {
                    return StepKind::Halt;
                }
            } else {
                let wake = mmu.if_reg & mmu.ie_reg & 0x1F != 0;
                self.tick(mmu, 1);
                if !wake {
                    return StepKind::Halt;
                }
            }
            self.handle_interrupts::<OBSERVE>(mmu);
            return StepKind::Halt;
        }

        let instruction_pc = self.pc;
        let enable_after = self.ime_enable_delay == 1;
        let prefetched = self
            .dma_prefetch
            .take()
            .or_else(|| self.stop_prefetch.take())
            .filter(|(pc, _)| *pc == self.pc);
        let opcode = if let Some((_, opcode)) = prefetched {
            opcode
        } else {
            self.synchronize_bus_access(mmu, self.pc, false);
            mmu.last_cpu_pc = Some(self.pc);
            if self.halt_bug {
                mmu.trace_read::<OBSERVE>(self.pc, OamBugAccess::Read, self.cycles)
            } else {
                mmu.trace_read::<OBSERVE>(self.pc, OamBugAccess::ReadDuringIncDec, self.cycles)
            }
        };
        if OBSERVE >= hooks::BUS {
            mmu.watchpoints.instruction_opcode = opcode;
        }
        if OBSERVE == hooks::ALL {
            mmu.watchpoints.execute(instruction_pc, opcode);
            mmu.observe(CpuEvent::Instruction {
                dot: self.cycles,
                pc: instruction_pc,
                opcode,
            });
        }
        if self.halt_bug {
            self.halt_bug = false;
        } else {
            self.pc = self.pc.wrapping_add(1);
        }
        // STOP latches the following opcode before the speed-switch wait.
        if opcode == 0x10 && mmu.key1 & 1 != 0 && mmu.input.read() & 15 == 15 {
            self.synchronize_bus_access(mmu, self.pc, false);
            self.stop_prefetch = Some((
                self.pc,
                mmu.trace_read::<OBSERVE>(self.pc, OamBugAccess::Read, self.cycles),
            ));
        }
        if !opcode_clocked {
            self.tick(mmu, 1);
        }

        match opcode {
            0x00 => {}
            0x01 => {
                let val = self.fetch16::<OBSERVE>(mmu);
                self.set_bc(val);
            }
            0x02 => {
                let addr = self.get_bc();
                self.write8::<OBSERVE>(mmu, addr, self.a);
            }
            0x03 => {
                let old = self.get_bc();
                let val = old.wrapping_add(1);
                self.set_bc(val);
                self.tick_idu::<OBSERVE>(mmu, old);
            }
            0x04 => {
                let res = self.b.wrapping_add(1);
                self.f = (self.f & FLAG_C)
                    | if res == 0 { FLAG_Z } else { 0 }
                    | if (self.b & 0x0F) + 1 > 0x0F {
                        FLAG_H
                    } else {
                        0
                    };
                self.b = res;
            }
            0x05 => {
                let res = self.b.wrapping_sub(1);
                self.f = (self.f & FLAG_C)
                    | FLAG_N
                    | if res == 0 { FLAG_Z } else { 0 }
                    | if self.b & 0x0F == 0 { FLAG_H } else { 0 };
                self.b = res;
            }
            0x06 => {
                let val = self.fetch8::<OBSERVE>(mmu);
                self.b = val;
            }
            0x07 => {
                let carry = (self.a & 0x80) != 0;
                self.a = self.a.rotate_left(1);
                self.f = if carry { FLAG_C } else { 0 };
            }
            0x08 => {
                let addr = self.fetch16::<OBSERVE>(mmu);
                self.write16::<OBSERVE>(mmu, addr, self.sp);
            }
            0x09 => {
                let hl = self.get_hl();
                let bc = self.get_bc();
                let res = hl.wrapping_add(bc);
                self.f = (self.f & FLAG_Z)
                    | if ((hl & 0x0FFF) + (bc & 0x0FFF)) & 0x1000 != 0 {
                        0x20
                    } else {
                        0
                    }
                    | if (hl as u32 + bc as u32) > 0xFFFF {
                        0x10
                    } else {
                        0
                    };
                self.set_hl(res);
                self.tick(mmu, 1);
            }
            0x0A => {
                let addr = self.get_bc();
                self.a = self.read8::<OBSERVE>(mmu, addr);
            }
            0x0B => {
                let old = self.get_bc();
                let val = old.wrapping_sub(1);
                self.set_bc(val);
                self.tick_idu::<OBSERVE>(mmu, old);
            }
            0x0C => {
                let res = self.c.wrapping_add(1);
                self.f = (self.f & FLAG_C)
                    | if res == 0 { FLAG_Z } else { 0 }
                    | if (self.c & 0x0F) + 1 > 0x0F {
                        FLAG_H
                    } else {
                        0
                    };
                self.c = res;
            }
            0x0D => {
                let res = self.c.wrapping_sub(1);
                self.f = (self.f & FLAG_C)
                    | FLAG_N
                    | if res == 0 { FLAG_Z } else { 0 }
                    | if self.c & 0x0F == 0 { FLAG_H } else { 0 };
                self.c = res;
            }
            0x0E => {
                let val = self.fetch8::<OBSERVE>(mmu);
                self.c = val;
            }
            0x0F => {
                let carry = (self.a & 0x01) != 0;
                self.a = self.a.rotate_right(1);
                self.f = if carry { FLAG_C } else { 0 };
            }
            0x10 => {
                // STOP
                self.synchronize_clocks(mmu);
                mmu.synchronize_ppu();
                let pending = mmu.if_reg & mmu.ie_reg & 0x1f;
                if mmu.input.read() & 15 != 15 {
                    // A low P10–P13 bypasses the oscillator stop (including KEY1).
                    if pending == 0 {
                        self.fetch8::<OBSERVE>(mmu);
                        self.synchronize_clocks(mmu);
                        mmu.synchronize_ppu();
                        mmu.hdma_enter_halt();
                        mmu.dma_enter_halt();
                        self.enter_halt(self.pc, 0);
                    }
                } else if mmu.key1 & 0x01 != 0 {
                    let dma_granted = mmu.latch_speed_switch_dma();
                    if dma_granted {
                        // DMA samples the operand bus at the grant, which can
                        // already see VRAM released by the LCD on this dot.
                        self.stop_prefetch = Some((
                            self.pc,
                            mmu.trace_read::<OBSERVE>(self.pc, OamBugAccess::Read, self.cycles),
                        ));
                    }
                    let was_double_speed = self.double_speed;
                    // HDMA that wins the opcode fetch holds STOP at the old
                    // double speed. A grant on the operand strobe instead
                    // waits for the new normal-speed clock to resume.
                    let mut resume_grant = dma_granted;
                    if was_double_speed && dma_granted {
                        self.dma_prefetch = self.stop_prefetch;
                        mmu.hdma_hblank_transfer();
                        while mmu.gdma_active() {
                            self.tick(mmu, 1);
                            mmu.finish_vram_dma_mcycle();
                        }
                        self.dma_prefetch = None;
                        resume_grant = false;
                    }
                    if was_double_speed && !dma_granted && mmu.hdma_armed() {
                        self.tick_clocks(mmu, 2);
                        resume_grant = mmu.speed_switch_hblank_edge();
                        self.tick_clocks(mmu, 2);
                    } else {
                        self.tick(mmu, 1);
                    }
                    self.synchronize_clocks(mmu);
                    mmu.reset_div_for_speed_switch();
                    mmu.rescale_dma_for_speed_switch();
                    mmu.key1 &= !0x01;
                    mmu.key1 ^= 0x80;
                    self.double_speed = mmu.key1 & 0x80 != 0;
                    mmu.apu.on_speed_switch(self.double_speed);
                    self.synchronize_clocks(mmu);
                    mmu.synchronize_ppu();
                    mmu.ppu.on_speed_switch(self.double_speed);
                    mmu.enter_speed_switch_dma(resume_grant, was_double_speed);
                    self.stopped = true;
                    self.speed_switch_stall(mmu, dma_granted);
                    self.synchronize_clocks(mmu);
                    self.stopped = false;
                    mmu.hdma_wake();
                } else {
                    if mmu.is_cgb() {
                        mmu.ppu.enter_stop(self.double_speed);
                        mmu.hdma_enter_halt();
                    }
                    if pending == 0 {
                        self.fetch8::<OBSERVE>(mmu);
                    }
                    self.synchronize_clocks(mmu);
                    mmu.reset_div();
                    self.stopped = true;
                }
            }
            0x11 => {
                let val = self.fetch16::<OBSERVE>(mmu);
                self.set_de(val);
            }
            0x12 => {
                let addr = self.get_de();
                self.write8::<OBSERVE>(mmu, addr, self.a);
            }
            0x13 => {
                let old = self.get_de();
                let val = old.wrapping_add(1);
                self.set_de(val);
                self.tick_idu::<OBSERVE>(mmu, old);
            }
            0x14 => {
                let res = self.d.wrapping_add(1);
                self.f = (self.f & FLAG_C)
                    | if res == 0 { FLAG_Z } else { 0 }
                    | if (self.d & 0x0F) + 1 > 0x0F {
                        FLAG_H
                    } else {
                        0
                    };
                self.d = res;
            }
            0x15 => {
                let res = self.d.wrapping_sub(1);
                self.f = (self.f & FLAG_C)
                    | FLAG_N
                    | if res == 0 { FLAG_Z } else { 0 }
                    | if self.d & 0x0F == 0 { FLAG_H } else { 0 };
                self.d = res;
            }
            0x16 => {
                let val = self.fetch8::<OBSERVE>(mmu);
                self.d = val;
            }
            0x17 => {
                let carry = (self.a & 0x80) != 0;
                self.a = (self.a << 1) | if self.f & FLAG_C != 0 { 1 } else { 0 };
                self.f = if carry { FLAG_C } else { 0 };
            }
            0x18 => {
                let offset = self.fetch8::<OBSERVE>(mmu) as i8;
                self.pc = self.pc.wrapping_add(offset as u16);
                mmu.note_branch::<OBSERVE>(instruction_pc, self.pc, self.cycles);
                self.tick(mmu, 1);
            }
            0x19 => {
                let hl = self.get_hl();
                let de = self.get_de();
                let res = hl.wrapping_add(de);
                self.f = (self.f & FLAG_Z)
                    | if ((hl & 0x0FFF) + (de & 0x0FFF)) & 0x1000 != 0 {
                        0x20
                    } else {
                        0
                    }
                    | if (hl as u32 + de as u32) > 0xFFFF {
                        0x10
                    } else {
                        0
                    };
                self.set_hl(res);
                self.tick(mmu, 1);
            }
            0x1A => {
                let addr = self.get_de();
                self.a = self.read8::<OBSERVE>(mmu, addr);
            }
            0x1B => {
                let old = self.get_de();
                let val = old.wrapping_sub(1);
                self.set_de(val);
                self.tick_idu::<OBSERVE>(mmu, old);
            }
            0x1C => {
                let res = self.e.wrapping_add(1);
                self.f = (self.f & FLAG_C)
                    | if res == 0 { FLAG_Z } else { 0 }
                    | if (self.e & 0x0F) + 1 > 0x0F {
                        FLAG_H
                    } else {
                        0
                    };
                self.e = res;
            }
            0x1D => {
                let res = self.e.wrapping_sub(1);
                self.f = (self.f & FLAG_C)
                    | FLAG_N
                    | if res == 0 { FLAG_Z } else { 0 }
                    | if self.e & 0x0F == 0 { FLAG_H } else { 0 };
                self.e = res;
            }
            0x1E => {
                let val = self.fetch8::<OBSERVE>(mmu);
                self.e = val;
            }
            0x1F => {
                let carry = (self.a & 0x01) != 0;
                self.a = (self.a >> 1) | if self.f & FLAG_C != 0 { FLAG_Z } else { 0 };
                self.f = if carry { FLAG_C } else { 0 };
            }
            0x20 => {
                let offset = self.fetch8::<OBSERVE>(mmu) as i8;
                if self.f & FLAG_Z == 0 {
                    self.pc = self.pc.wrapping_add(offset as u16);
                    mmu.note_branch::<OBSERVE>(instruction_pc, self.pc, self.cycles);
                    self.tick(mmu, 1);
                }
            }
            0x21 => {
                let val = self.fetch16::<OBSERVE>(mmu);
                self.set_hl(val);
            }
            0x22 => {
                let addr = self.get_hl();
                if OBSERVE >= hooks::BUS {
                    mmu.watchpoints.idu(addr);
                }
                self.write8::<OBSERVE>(mmu, addr, self.a);
                self.set_hl(addr.wrapping_add(1));
            }
            0x23 => {
                let old = self.get_hl();
                let val = old.wrapping_add(1);
                self.set_hl(val);
                self.tick_idu::<OBSERVE>(mmu, old);
            }
            0x24 => {
                let res = self.h.wrapping_add(1);
                self.f = (self.f & FLAG_C)
                    | if res == 0 { FLAG_Z } else { 0 }
                    | if (self.h & 0x0F) + 1 > 0x0F {
                        FLAG_H
                    } else {
                        0
                    };
                self.h = res;
            }
            0x25 => {
                let res = self.h.wrapping_sub(1);
                self.f = (self.f & FLAG_C)
                    | FLAG_N
                    | if res == 0 { FLAG_Z } else { 0 }
                    | if self.h & 0x0F == 0 { FLAG_H } else { 0 };
                self.h = res;
            }
            0x26 => {
                let val = self.fetch8::<OBSERVE>(mmu);
                self.h = val;
            }
            0x27 => {
                let mut correction = 0u8;
                let mut carry = false;
                if self.f & FLAG_H != 0 || (self.f & FLAG_N == 0 && (self.a & 0x0F) > 9) {
                    correction |= 0x06;
                }
                if self.f & FLAG_C != 0 || (self.f & FLAG_N == 0 && self.a > 0x99) {
                    correction |= 0x60;
                    carry = true;
                }
                if self.f & FLAG_N == 0 {
                    self.a = self.a.wrapping_add(correction);
                } else {
                    self.a = self.a.wrapping_sub(correction);
                }
                self.f = if self.a == 0 { FLAG_Z } else { 0 }
                    | (self.f & FLAG_N)
                    | if carry { FLAG_C } else { 0 };
            }
            0x28 => {
                let offset = self.fetch8::<OBSERVE>(mmu) as i8;
                if self.f & FLAG_Z != 0 {
                    self.pc = self.pc.wrapping_add(offset as u16);
                    mmu.note_branch::<OBSERVE>(instruction_pc, self.pc, self.cycles);
                    self.tick(mmu, 1);
                }
            }
            0x29 => {
                let hl = self.get_hl();
                let res = hl.wrapping_add(hl);
                self.f = (self.f & FLAG_Z)
                    | if ((hl & 0x0FFF) << 1) & 0x1000 != 0 {
                        0x20
                    } else {
                        0
                    }
                    | if (hl as u32 * 2) > 0xFFFF { FLAG_C } else { 0 };
                self.set_hl(res);
                self.tick(mmu, 1);
            }
            0x2A => {
                let addr = self.get_hl();
                self.a = self.read_data::<OBSERVE>(mmu, addr, OamBugAccess::ReadDuringIncDec);
                self.set_hl(addr.wrapping_add(1));
            }
            0x2B => {
                let old = self.get_hl();
                let val = old.wrapping_sub(1);
                self.set_hl(val);
                self.tick_idu::<OBSERVE>(mmu, old);
            }
            0x2C => {
                let res = self.l.wrapping_add(1);
                self.f = (self.f & FLAG_C)
                    | if res == 0 { FLAG_Z } else { 0 }
                    | if (self.l & 0x0F) + 1 > 0x0F {
                        FLAG_H
                    } else {
                        0
                    };
                self.l = res;
            }
            0x2D => {
                let res = self.l.wrapping_sub(1);
                self.f = (self.f & FLAG_C)
                    | FLAG_N
                    | if res == 0 { FLAG_Z } else { 0 }
                    | if self.l & 0x0F == 0 { FLAG_H } else { 0 };
                self.l = res;
            }
            0x2E => {
                let val = self.fetch8::<OBSERVE>(mmu);
                self.l = val;
            }
            0x2F => {
                self.a ^= 0xFF;
                self.f = (self.f & 0x90) | 0x60;
            }
            0x30 => {
                let offset = self.fetch8::<OBSERVE>(mmu) as i8;
                if self.f & FLAG_C == 0 {
                    self.pc = self.pc.wrapping_add(offset as u16);
                    mmu.note_branch::<OBSERVE>(instruction_pc, self.pc, self.cycles);
                    self.tick(mmu, 1);
                }
            }
            0x31 => {
                let val = self.fetch16::<OBSERVE>(mmu);
                self.sp = val;
            }
            0x32 => {
                let addr = self.get_hl();
                if OBSERVE >= hooks::BUS {
                    mmu.watchpoints.idu(addr);
                }
                self.write8::<OBSERVE>(mmu, addr, self.a);
                self.set_hl(addr.wrapping_sub(1));
            }
            0x33 => {
                let old = self.sp;
                self.sp = self.sp.wrapping_add(1);
                self.tick_idu::<OBSERVE>(mmu, old);
            }
            0x34 => {
                let addr = self.get_hl();
                let old = self.read8::<OBSERVE>(mmu, addr);
                let val = old.wrapping_add(1);
                self.write8::<OBSERVE>(mmu, addr, val);
                self.f = (self.f & FLAG_C)
                    | if val == 0 { FLAG_Z } else { 0 }
                    | if (old & 0x0F) + 1 > 0x0F { FLAG_H } else { 0 };
            }
            0x35 => {
                let addr = self.get_hl();
                let old = self.read8::<OBSERVE>(mmu, addr);
                let val = old.wrapping_sub(1);
                self.write8::<OBSERVE>(mmu, addr, val);
                self.f = (self.f & FLAG_C)
                    | FLAG_N
                    | if val == 0 { FLAG_Z } else { 0 }
                    | if old & 0x0F == 0 { FLAG_H } else { 0 };
            }
            0x36 => {
                let val = self.fetch8::<OBSERVE>(mmu);
                let addr = self.get_hl();
                self.write8::<OBSERVE>(mmu, addr, val);
            }
            0x37 => {
                self.f = (self.f & FLAG_Z) | FLAG_C;
            }
            0x38 => {
                let offset = self.fetch8::<OBSERVE>(mmu) as i8;
                if self.f & FLAG_C != 0 {
                    self.pc = self.pc.wrapping_add(offset as u16);
                    mmu.note_branch::<OBSERVE>(instruction_pc, self.pc, self.cycles);
                    self.tick(mmu, 1);
                }
            }
            0x39 => {
                let hl = self.get_hl();
                let sp = self.sp;
                let res = hl.wrapping_add(sp);
                self.f = (self.f & FLAG_Z)
                    | if ((hl & 0x0FFF) + (sp & 0x0FFF)) & 0x1000 != 0 {
                        0x20
                    } else {
                        0
                    }
                    | if (hl as u32 + sp as u32) > 0xFFFF {
                        0x10
                    } else {
                        0
                    };
                self.set_hl(res);
                self.tick(mmu, 1);
            }
            0x3A => {
                let addr = self.get_hl();
                self.a = self.read_data::<OBSERVE>(mmu, addr, OamBugAccess::ReadDuringIncDec);
                self.set_hl(addr.wrapping_sub(1));
            }
            0x3B => {
                let old = self.sp;
                self.sp = self.sp.wrapping_sub(1);
                self.tick_idu::<OBSERVE>(mmu, old);
            }
            0x3C => {
                let res = self.a.wrapping_add(1);
                self.f = (self.f & FLAG_C)
                    | if res == 0 { FLAG_Z } else { 0 }
                    | if (self.a & 0x0F) + 1 > 0x0F {
                        FLAG_H
                    } else {
                        0
                    };
                self.a = res;
            }
            0x3D => {
                let res = self.a.wrapping_sub(1);
                self.f = (self.f & FLAG_C)
                    | FLAG_N
                    | if res == 0 { FLAG_Z } else { 0 }
                    | if self.a & 0x0F == 0 { FLAG_H } else { 0 };
                self.a = res;
            }
            0x3E => {
                let val = self.fetch8::<OBSERVE>(mmu);
                self.a = val;
            }
            0x3F => {
                self.f = (self.f & FLAG_Z) | if self.f & FLAG_C != 0 { 0 } else { FLAG_C };
            }
            // LD B,B has no register effect and can mark a source breakpoint.
            0x40 if OBSERVE != hooks::NONE => {
                mmu.watchpoints.opcode_exception(
                    Exception::SourceBreakpoint,
                    instruction_pc,
                    opcode,
                );
            }
            0x40..=0x75 | 0x77..=0x7F => {
                let val = self.read_reg::<OBSERVE>(mmu, opcode);
                self.write_reg::<OBSERVE>(mmu, opcode >> 3, val);
            }
            0x76 => {
                self.synchronize_clocks(mmu);
                mmu.synchronize_ppu();
                let pending = (mmu.if_reg & mmu.ie_reg) & 0x1F;
                if self.ime || pending == 0 || self.ime_enable_delay > 0 {
                    if mmu.hdma_enter_halt() && pending == 0 {
                        // An HBlank grant on the HALT fetch preserves the next
                        // opcode on the bus without incrementing the counter.
                        self.dma_prefetch = Some((
                            self.pc,
                            mmu.trace_read::<OBSERVE>(self.pc, OamBugAccess::Read, self.cycles),
                        ));
                        self.halt_bug = true;
                    }
                    // A pending interrupt prevents the HALT prefetch from
                    // advancing PC. RET resumes at HALT even if IME was
                    // already set before this instruction.
                    mmu.dma_enter_halt();
                    self.enter_halt(self.pc, pending);
                } else {
                    if OBSERVE != hooks::NONE {
                        mmu.watchpoints.opcode_exception(
                            Exception::HaltBug,
                            instruction_pc,
                            opcode,
                        );
                    }
                    self.halt_bug = true;
                    self.exit_halt();
                }
            }
            opcode @ 0x80..=0x87 => {
                let val = self.read_reg::<OBSERVE>(mmu, opcode);
                let (res, carry) = self.a.overflowing_add(val);
                self.f = if res == 0 { FLAG_Z } else { 0 }
                    | if (self.a & 0x0F) + (val & 0x0F) > 0x0F {
                        0x20
                    } else {
                        0
                    }
                    | if carry { FLAG_C } else { 0 };
                self.a = res;
            }
            opcode @ 0x88..=0x8F => {
                let val = self.read_reg::<OBSERVE>(mmu, opcode);
                let carry_in = if self.f & FLAG_C != 0 { 1 } else { 0 };
                let (res1, carry1) = self.a.overflowing_add(val);
                let (res2, carry2) = res1.overflowing_add(carry_in);
                self.f = if res2 == 0 { FLAG_Z } else { 0 }
                    | if (self.a & 0x0F) + (val & 0x0F) + carry_in > 0x0F {
                        0x20
                    } else {
                        0
                    }
                    | if carry1 || carry2 { FLAG_C } else { 0 };
                self.a = res2;
            }
            opcode @ 0x90..=0x97 => {
                let val = self.read_reg::<OBSERVE>(mmu, opcode);
                let (res, borrow) = self.a.overflowing_sub(val);
                self.f = FLAG_N
                    | if res == 0 { FLAG_Z } else { 0 }
                    | if (self.a & 0x0F) < (val & 0x0F) {
                        0x20
                    } else {
                        0
                    }
                    | if borrow { FLAG_C } else { 0 };
                self.a = res;
            }
            opcode @ 0x98..=0x9F => {
                let val = self.read_reg::<OBSERVE>(mmu, opcode);
                let carry_in = if self.f & FLAG_C != 0 { 1 } else { 0 };
                let (res1, borrow1) = self.a.overflowing_sub(val);
                let (res2, borrow2) = res1.overflowing_sub(carry_in);
                self.f = FLAG_N
                    | if res2 == 0 { FLAG_Z } else { 0 }
                    | if (self.a & 0x0F) < ((val & 0x0F) + carry_in) {
                        0x20
                    } else {
                        0
                    }
                    | if borrow1 || borrow2 { FLAG_C } else { 0 };
                self.a = res2;
            }
            opcode @ 0xA0..=0xA7 => {
                let val = self.read_reg::<OBSERVE>(mmu, opcode);
                self.a &= val;
                self.f = if self.a == 0 { FLAG_Z } else { 0 } | FLAG_H;
            }
            opcode @ 0xA8..=0xAE => {
                let val = self.read_reg::<OBSERVE>(mmu, opcode);
                self.a ^= val;
                self.f = if self.a == 0 { FLAG_Z } else { 0 };
            }
            0xAF => {
                self.a ^= self.a;
                // XOR A resets NF, HF, CF and sets Z
                self.f = 0x80;
            }
            opcode @ 0xB0..=0xB7 => {
                let val = self.read_reg::<OBSERVE>(mmu, opcode);
                self.a |= val;
                self.f = if self.a == 0 { FLAG_Z } else { 0 };
            }
            opcode @ 0xB8..=0xBF => {
                let val = self.read_reg::<OBSERVE>(mmu, opcode);
                let res = self.a.wrapping_sub(val);
                self.f = FLAG_N
                    | if res == 0 { FLAG_Z } else { 0 }
                    | if (self.a & 0x0F) < (val & 0x0F) {
                        0x20
                    } else {
                        0
                    }
                    | if self.a < val { FLAG_C } else { 0 };
            }
            0xC0 => {
                if self.f & FLAG_Z == 0 {
                    self.tick(mmu, 1);
                    self.pc = self.pop_stack::<OBSERVE>(mmu);
                    mmu.note_branch::<OBSERVE>(instruction_pc, self.pc, self.cycles);
                    self.tick(mmu, 1);
                } else {
                    self.tick(mmu, 1);
                }
            }
            0xC1 => {
                let val = self.pop_stack::<OBSERVE>(mmu);
                self.set_bc(val);
            }
            0xC2 => {
                let addr = self.fetch16::<OBSERVE>(mmu);
                if self.f & FLAG_Z == 0 {
                    self.pc = addr;
                    mmu.note_branch::<OBSERVE>(instruction_pc, self.pc, self.cycles);
                    self.tick(mmu, 1);
                }
            }
            0xC3 => {
                let addr = self.fetch16::<OBSERVE>(mmu);
                self.pc = addr;
                mmu.note_branch::<OBSERVE>(instruction_pc, self.pc, self.cycles);
                self.tick(mmu, 1);
            }
            0xC4 => {
                let addr = self.fetch16::<OBSERVE>(mmu);
                if self.f & FLAG_Z == 0 {
                    self.push_stack::<OBSERVE>(mmu, self.pc);
                    self.pc = addr;
                    mmu.note_branch::<OBSERVE>(instruction_pc, self.pc, self.cycles);
                }
            }
            0xC5 => {
                let val = self.get_bc();
                self.push_stack::<OBSERVE>(mmu, val);
            }
            0xC6 => {
                let val = self.fetch8::<OBSERVE>(mmu);
                let (res, carry) = self.a.overflowing_add(val);
                self.f = if res == 0 { FLAG_Z } else { 0 }
                    | if (self.a & 0x0F) + (val & 0x0F) > 0x0F {
                        0x20
                    } else {
                        0
                    }
                    | if carry { FLAG_C } else { 0 };
                self.a = res;
            }
            0xC7 | 0xCF | 0xD7 | 0xDF | 0xE7 | 0xEF | 0xF7 | 0xFF => {
                // RST embeds its vector in bits 3–5 of the opcode.
                let target = u16::from(opcode & 0x38);
                self.push_stack::<OBSERVE>(mmu, self.pc);
                self.pc = target;
                mmu.note_branch::<OBSERVE>(instruction_pc, self.pc, self.cycles);
            }
            0xC8 => {
                if self.f & FLAG_Z != 0 {
                    self.tick(mmu, 1);
                    self.pc = self.pop_stack::<OBSERVE>(mmu);
                    mmu.note_branch::<OBSERVE>(instruction_pc, self.pc, self.cycles);
                    self.tick(mmu, 1);
                } else {
                    self.tick(mmu, 1);
                }
            }
            0xC9 => {
                self.pc = self.pop_stack::<OBSERVE>(mmu);
                mmu.note_branch::<OBSERVE>(instruction_pc, self.pc, self.cycles);
                self.tick(mmu, 1);
            }
            0xCA => {
                let addr = self.fetch16::<OBSERVE>(mmu);
                if self.f & FLAG_Z != 0 {
                    self.pc = addr;
                    mmu.note_branch::<OBSERVE>(instruction_pc, self.pc, self.cycles);
                    self.tick(mmu, 1);
                }
            }
            0xCB => {
                let op = self.fetch8::<OBSERVE>(mmu);
                self.handle_cb::<OBSERVE>(op, mmu);
            }
            0xCC => {
                let addr = self.fetch16::<OBSERVE>(mmu);
                if self.f & FLAG_Z != 0 {
                    self.push_stack::<OBSERVE>(mmu, self.pc);
                    self.pc = addr;
                    mmu.note_branch::<OBSERVE>(instruction_pc, self.pc, self.cycles);
                }
            }
            0xCD => {
                let addr = self.fetch16::<OBSERVE>(mmu);
                self.push_stack::<OBSERVE>(mmu, self.pc);
                self.pc = addr;
                mmu.note_branch::<OBSERVE>(instruction_pc, self.pc, self.cycles);
            }
            0xCE => {
                let val = self.fetch8::<OBSERVE>(mmu);
                let carry_in = if self.f & FLAG_C != 0 { 1 } else { 0 };
                let (res1, carry1) = self.a.overflowing_add(val);
                let (res2, carry2) = res1.overflowing_add(carry_in);
                self.f = if res2 == 0 { FLAG_Z } else { 0 }
                    | if ((self.a & 0x0F) + (val & 0x0F) + carry_in) > 0x0F {
                        0x20
                    } else {
                        0
                    }
                    | if carry1 || carry2 { FLAG_C } else { 0 };
                self.a = res2;
            }
            0xD0 => {
                if self.f & FLAG_C == 0 {
                    self.tick(mmu, 1);
                    self.pc = self.pop_stack::<OBSERVE>(mmu);
                    mmu.note_branch::<OBSERVE>(instruction_pc, self.pc, self.cycles);
                    self.tick(mmu, 1);
                } else {
                    self.tick(mmu, 1);
                }
            }
            0xD1 => {
                let val = self.pop_stack::<OBSERVE>(mmu);
                self.set_de(val);
            }
            0xD2 => {
                let addr = self.fetch16::<OBSERVE>(mmu);
                if self.f & FLAG_C == 0 {
                    self.pc = addr;
                    mmu.note_branch::<OBSERVE>(instruction_pc, self.pc, self.cycles);
                    self.tick(mmu, 1);
                }
            }
            0xD4 => {
                let addr = self.fetch16::<OBSERVE>(mmu);
                if self.f & FLAG_C == 0 {
                    self.push_stack::<OBSERVE>(mmu, self.pc);
                    self.pc = addr;
                    mmu.note_branch::<OBSERVE>(instruction_pc, self.pc, self.cycles);
                }
            }
            0xD5 => {
                let val = self.get_de();
                self.push_stack::<OBSERVE>(mmu, val);
            }
            0xD6 => {
                let val = self.fetch8::<OBSERVE>(mmu);
                let (res, borrow) = self.a.overflowing_sub(val);
                self.f = FLAG_N
                    | if res == 0 { FLAG_Z } else { 0 }
                    | if (self.a & 0x0F) < (val & 0x0F) {
                        0x20
                    } else {
                        0
                    }
                    | if borrow { FLAG_C } else { 0 };
                self.a = res;
            }
            0xD8 => {
                if self.f & FLAG_C != 0 {
                    self.tick(mmu, 1);
                    self.pc = self.pop_stack::<OBSERVE>(mmu);
                    mmu.note_branch::<OBSERVE>(instruction_pc, self.pc, self.cycles);
                    self.tick(mmu, 1);
                } else {
                    self.tick(mmu, 1);
                }
            }
            0xD9 => {
                self.pc = self.pop_stack::<OBSERVE>(mmu);
                mmu.note_branch::<OBSERVE>(instruction_pc, self.pc, self.cycles);
                self.ime = true;
                self.tick(mmu, 1);
            }
            0xDA => {
                let addr = self.fetch16::<OBSERVE>(mmu);
                if self.f & FLAG_C != 0 {
                    self.pc = addr;
                    mmu.note_branch::<OBSERVE>(instruction_pc, self.pc, self.cycles);
                    self.tick(mmu, 1);
                }
            }
            0xDC => {
                let addr = self.fetch16::<OBSERVE>(mmu);
                if self.f & FLAG_C != 0 {
                    self.push_stack::<OBSERVE>(mmu, self.pc);
                    self.pc = addr;
                    mmu.note_branch::<OBSERVE>(instruction_pc, self.pc, self.cycles);
                }
            }
            0xDE => {
                let val = self.fetch8::<OBSERVE>(mmu);
                let carry_in = if self.f & FLAG_C != 0 { 1 } else { 0 };
                let (res1, borrow1) = self.a.overflowing_sub(val);
                let (res2, borrow2) = res1.overflowing_sub(carry_in);
                self.f = FLAG_N
                    | if res2 == 0 { FLAG_Z } else { 0 }
                    | if (self.a & 0x0F) < (val & 0x0F) + carry_in {
                        0x20
                    } else {
                        0
                    }
                    | if borrow1 || borrow2 { FLAG_C } else { 0 };
                self.a = res2;
            }
            0xE0 => {
                let offset = self.fetch8::<OBSERVE>(mmu);
                let addr = 0xFF00u16 | offset as u16;
                self.write8::<OBSERVE>(mmu, addr, self.a);
            }
            0xE1 => {
                let val = self.pop_stack::<OBSERVE>(mmu);
                self.set_hl(val);
            }
            0xE2 => {
                let addr = 0xFF00u16 | self.c as u16;
                self.write8::<OBSERVE>(mmu, addr, self.a);
            }
            0xE5 => {
                let val = self.get_hl();
                self.push_stack::<OBSERVE>(mmu, val);
            }
            0xE6 => {
                let val = self.fetch8::<OBSERVE>(mmu);
                self.a &= val;
                self.f = if self.a == 0 { FLAG_Z } else { 0 } | FLAG_H;
            }
            0xE8 => {
                let val = self.fetch8::<OBSERVE>(mmu) as i8 as i16 as u16;
                let sp = self.sp;
                let result = sp.wrapping_add(val);
                self.f = if ((sp & 0xF) + (val & 0xF)) > 0xF {
                    0x20
                } else {
                    0
                } | if ((sp & 0xFF) + (val & 0xFF)) > 0xFF {
                    0x10
                } else {
                    0
                };
                self.sp = result;
                self.tick(mmu, 2);
            }
            0xE9 => {
                self.pc = self.get_hl();
                mmu.note_branch::<OBSERVE>(instruction_pc, self.pc, self.cycles);
            }
            0xEA => {
                let addr = self.fetch16::<OBSERVE>(mmu);
                self.write8::<OBSERVE>(mmu, addr, self.a);
            }
            0xEE => {
                let val = self.fetch8::<OBSERVE>(mmu);
                self.a ^= val;
                self.f = if self.a == 0 { FLAG_Z } else { 0 };
            }
            0xF0 => {
                let offset = self.fetch8::<OBSERVE>(mmu);
                let addr = 0xFF00u16 | offset as u16;
                self.a = self.read8::<OBSERVE>(mmu, addr);
            }
            0xF1 => {
                let val = self.pop_stack::<OBSERVE>(mmu);
                self.a = (val >> 8) as u8;
                self.f = (val as u8) & 0xF0;
            }
            0xF2 => {
                let addr = 0xFF00u16 | self.c as u16;
                self.a = self.read8::<OBSERVE>(mmu, addr);
            }
            0xF3 => {
                self.ime = false;
                self.ime_enable_delay = 0;
            }
            0xF5 => {
                let val = ((self.a as u16) << 8) | (self.f as u16 & 0xF0);
                self.push_stack::<OBSERVE>(mmu, val);
            }
            0xF6 => {
                let val = self.fetch8::<OBSERVE>(mmu);
                self.a |= val;
                self.f = if self.a == 0 { FLAG_Z } else { 0 };
            }
            0xF8 => {
                let val = self.fetch8::<OBSERVE>(mmu) as i8 as i16 as u16;
                let sp = self.sp;
                let res = sp.wrapping_add(val);
                self.f = if ((sp & 0xF) + (val & 0xF)) > 0xF {
                    0x20
                } else {
                    0
                } | if ((sp & 0xFF) + (val & 0xFF)) > 0xFF {
                    0x10
                } else {
                    0
                };
                self.set_hl(res);
                self.tick(mmu, 1);
            }
            0xF9 => {
                self.sp = self.get_hl();
                self.tick(mmu, 1);
            }
            0xFA => {
                let addr = self.fetch16::<OBSERVE>(mmu);
                self.a = self.read8::<OBSERVE>(mmu, addr);
            }
            0xFB => {
                self.ime_enable_delay = 2;
            }
            0xFE => {
                let val = self.fetch8::<OBSERVE>(mmu);
                let res = self.a.wrapping_sub(val);
                self.f = FLAG_N
                    | if res == 0 { FLAG_Z } else { 0 }
                    | if (self.a & 0x0F) < (val & 0x0F) {
                        0x20
                    } else {
                        0
                    }
                    | if self.a < val { FLAG_C } else { 0 };
            }
            _ => {
                core_warn!(
                    target: "vibe_emu_core::cpu",
                    "unhandled opcode {:02X} at PC={:04X}; CPU faulted",
                    opcode,
                    self.pc.wrapping_sub(1)
                );
                if OBSERVE != hooks::NONE {
                    mmu.watchpoints.opcode_exception(
                        Exception::InvalidOpcode,
                        instruction_pc,
                        opcode,
                    );
                }
                self.faulted = true;
                return StepKind::Instruction {
                    pc: instruction_pc,
                    opcode,
                };
            }
        }

        if enable_after && self.ime_enable_delay > 0 {
            self.ime = true;
        }
        if self.ime_enable_delay > 0 {
            self.ime_enable_delay -= 1;
        }
        if !self.stopped {
            self.handle_interrupts::<OBSERVE>(mmu);
        }
        StepKind::Instruction {
            pc: instruction_pc,
            opcode,
        }
    }
}

impl Default for Cpu {
    fn default() -> Self {
        Self::new(Model::default())
    }
}

#[cfg(test)]
#[path = "../tests/unit/cpu/cpu.rs"]
mod cpu_tests;
