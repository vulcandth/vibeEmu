//! Optional hardware diagnostics share the first-hit and instruction-origin
//! semantics of ordinary watchpoints. They never alter a bus transaction.

use super::{WatchpointEngine, WatchpointHit, WatchpointTrigger};
use crate::{GameBoy, debug::Region};

/// Hardware conditions that a debugger can watch independently of addresses.
///
/// These are development aids. A hit can be deliberate, including a source
/// breakpoint or a register value that aliases a valid cartridge bank.
/// See [`GameBoy::set_exception_watchpoints`] for a working example.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Exception {
    /// Executed `LD B,B` ($40), commonly used as a source-level breakpoint.
    SourceBreakpoint,
    /// HALT with IME clear and an enabled interrupt pending suppressed the next PC increment.
    HaltBug,
    /// A 16-bit increment or decrement drove an address in $FE00–$FEFF.
    OamIncDec,
    /// CPU access collided with an OAM DMA transfer.
    OamDmaConflict,
    /// CPU access to VRAM while the LCD controller owned the bus.
    BlockedVram,
    /// CPU access to sprite attributes while the LCD controller owned OAM.
    BlockedOam,
    /// LCDC bit 7 changed from one to zero outside VBlank.
    LcdOffOutsideVBlank,
    /// CPU access to the work RAM mirror at $E000–$FDFF.
    EchoRam,
    /// Read of a physical WRAM, HRAM or OAM byte before its first write since reset.
    UninitializedRam,
    /// CPU access to the disabled external RAM window of a bank controller.
    LockedRam,
    /// An unusual mapper register value or write to an unsupported bank or register.
    MapperWrite,
    /// Start of an SGB command packet on the JOYP select lines.
    SgbPacket,
    /// Decoded an illegal opcode. The CPU still enters its normal lockup state.
    InvalidOpcode,
}

const COUNT: usize = Exception::InvalidOpcode as usize + 1;
const WRAM: usize = 8 * 0x1000;
const OAM: usize = WRAM + 0x80;

#[derive(Clone, Debug, Default)]
pub(super) struct Diagnostics {
    ids: [Option<u32>; COUNT],
    opcode: u8,
    // A compact shadow per physical byte, independent of the seeded contents.
    // Excluded from save states. None also means there is no complete history.
    written: Option<Box<[u64]>>,
}

impl GameBoy {
    /// Replace exception rules, keeping ordinary watchpoints. Assign each
    /// rule a unique hit ID distinct from your normal watchpoint IDs. An empty
    /// iterator disables all diagnostics. Reset and restore retain the rules.
    ///
    /// [`Self::step`] and [`Self::run_until`] deliver the first hit through
    /// their existing watchpoint results. Instruction checks use
    /// [`WatchpointTrigger::Execute`] with the opcode as the value. For
    /// [`Exception::OamIncDec`], the address is the pre-update bus address.
    /// CPU accesses use the actual address, direction and byte on the bus.
    ///
    /// Configure [`Exception::UninitializedRam`] before execution or reset
    /// afterwards to begin tracking. Loading a state suspends that rule until
    /// reset because save states do not record the history of individual writes.
    ///
    /// # Examples
    ///
    /// Detect a read of unwritten work RAM, initialize that byte with the
    /// debugger and repeat the instruction without another hit.
    ///
    /// ```
    /// use vibe_emu_core::{GameBoy, debug::Region, watchpoints::Exception};
    ///
    /// let mut gb = GameBoy::default();
    /// gb.set_exception_watchpoints([(Exception::UninitializedRam, 7)]);
    /// assert!(gb.inspect().tracking_ram_writes());
    /// // Run LD A,[$C000] from high RAM.
    /// gb.edit().write_region(Region::HighRam, 0, &[0xfa, 0x00, 0xc0]).unwrap();
    /// gb.edit().jump(0xff80);
    /// let hit = gb.step().hit.unwrap();
    /// assert_eq!((hit.id, hit.addr, hit.pc), (7, 0xc000, Some(0xff80)));
    ///
    /// gb.edit().write(0xc000, 42).unwrap();
    /// gb.edit().jump(0xff80);
    /// assert!(gb.step().hit.is_none());
    /// assert_eq!(gb.inspect().cpu().a, 42);
    /// gb.set_exception_watchpoints([]);
    /// ```
    pub fn set_exception_watchpoints(&mut self, rules: impl IntoIterator<Item = (Exception, u32)>) {
        let fresh = self.elapsed_dots() == 0;
        let engine = &mut self.mmu.watchpoints;
        engine.clear_hit();
        let mut ids = [None; COUNT];
        for (kind, id) in rules {
            ids[kind as usize] = Some(id);
        }
        if ids.iter().all(Option::is_none) {
            engine.diagnostics = None;
            return;
        }
        let checks = engine.diagnostics.get_or_insert_with(Box::default);
        checks.ids = ids;
        if ids[Exception::UninitializedRam as usize].is_none() {
            checks.written = None;
        } else if fresh && checks.written.is_none() {
            engine.reset_ram_history();
        }
    }
}

impl WatchpointEngine {
    pub(super) fn decode(&mut self, pc: u16, opcode: u8) {
        if let Some(checks) = &mut self.diagnostics {
            checks.opcode = opcode;
            if opcode == 0x40 {
                self.instruction_exception(Exception::SourceBreakpoint, pc, opcode);
            }
        }
    }

    pub(crate) fn instruction_exception(&mut self, kind: Exception, pc: u16, opcode: u8) {
        self.exception(kind, WatchpointTrigger::Execute, pc, opcode);
    }

    /// Use the address actually driven by the increment/decrement unit.
    /// A conditional call that does not push cannot trigger this warning.
    #[inline]
    pub(crate) fn idu(&mut self, address: u16) {
        if address >> 8 == 0xfe
            && let Some(checks) = &self.diagnostics
        {
            self.instruction_exception(Exception::OamIncDec, address, checks.opcode);
        }
    }

    pub(crate) fn checking_exceptions(&self) -> bool {
        self.diagnostics.is_some() && !self.suspended
    }

    pub(crate) fn reset_ram_history(&mut self) {
        self.clear_hit();
        if let Some(checks) = &mut self.diagnostics
            && checks.ids[Exception::UninitializedRam as usize].is_some()
        {
            checks.written = Some(vec![0; (OAM + 160).div_ceil(64)].into_boxed_slice());
        }
    }

    pub(crate) fn forget_ram_history(&mut self) {
        self.clear_hit();
        if let Some(checks) = &mut self.diagnostics {
            checks.written = None;
        }
    }

    pub(crate) fn tracking_ram(&self) -> bool {
        self.diagnostics
            .as_ref()
            .is_some_and(|c| c.written.is_some())
    }

    fn ram_index(address: u16, bank: usize) -> Option<usize> {
        let page = match address {
            0xc000..=0xcfff | 0xe000..=0xefff => 0,
            0xd000..=0xdfff | 0xf000..=0xfdff => bank,
            0xff80..=0xfffe => return Some(WRAM + usize::from(address - 0xff80)),
            0xfe00..=0xfe9f => return Some(OAM + usize::from(address - 0xfe00)),
            _ => return None,
        };
        Some(page * 0x1000 + usize::from(address & 0xfff))
    }

    pub(crate) fn ram_unwritten(&self, address: u16, bank: usize) -> bool {
        if let Some(bits) = self.diagnostics.as_ref().and_then(|c| c.written.as_deref())
            && let Some(i) = Self::ram_index(address, bank)
        {
            return bits[i / 64] & (1u64 << (i % 64)) == 0;
        }
        false
    }

    pub(crate) fn ram_write(&mut self, address: u16, bank: usize) {
        if let Some(bits) = self
            .diagnostics
            .as_mut()
            .and_then(|c| c.written.as_deref_mut())
            && let Some(i) = Self::ram_index(address, bank)
        {
            bits[i / 64] |= 1u64 << (i % 64);
        }
    }

    pub(crate) fn ram_patch(&mut self, region: Region, offset: usize, len: usize) {
        let Some(bits) = self
            .diagnostics
            .as_mut()
            .and_then(|c| c.written.as_deref_mut())
        else {
            return;
        };
        let start = offset
            + match region {
                Region::WorkRam(bank) => usize::from(bank) * 0x1000,
                Region::HighRam => WRAM,
                Region::Oam => OAM,
                _ => return,
            };
        for i in start..start + len {
            bits[i / 64] |= 1u64 << (i % 64);
        }
    }

    pub(crate) fn exception(
        &mut self,
        kind: Exception,
        trigger: WatchpointTrigger,
        addr: u16,
        value: u8,
    ) {
        if !self.suspended
            && self.pending_hit.is_none()
            && let Some(id) = self.diagnostics.as_ref().and_then(|c| c.ids[kind as usize])
        {
            self.pending_hit = Some(WatchpointHit {
                id,
                trigger,
                addr,
                value: (trigger != WatchpointTrigger::Execute || self.instruction_pc.is_some())
                    .then_some(value),
                pc: self.instruction_pc,
            });
        }
    }
}
