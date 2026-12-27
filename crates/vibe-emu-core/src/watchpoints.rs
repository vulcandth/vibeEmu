use std::ops::RangeInclusive;

// Select once at a run boundary. Each level adds hooks to the previous one.
// Const parameters let the decoder and memory bus drop unused checks entirely.
pub(crate) mod hooks {
    pub const NONE: u8 = 0;
    pub const OPCODES: u8 = 1;
    pub const BUS: u8 = 2;
    pub const ALL: u8 = 3; // Single steps, address watchpoints and observers.
}

mod exceptions;
pub use exceptions::Exception;

/// Reason a watchpoint was triggered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WatchpointTrigger {
    /// The watched address was read.
    Read,
    /// The watched address was written.
    Write,
    /// The CPU executed an instruction at the watched address.
    Execute,
    /// The CPU jumped to the watched address.
    Jump,
}

/// A single configurable watchpoint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Watchpoint {
    /// Unique identifier assigned by the debugger.
    pub id: u32,
    /// Whether this watchpoint is currently active.
    pub enabled: bool,
    /// Address range that triggers this watchpoint.
    pub range: RangeInclusive<u16>,
    /// Trigger on memory reads.
    pub on_read: bool,
    /// Trigger on memory writes.
    pub on_write: bool,
    /// Trigger on instruction execution.
    pub on_execute: bool,
    /// Trigger on jump/branch targets.
    pub on_jump: bool,
    /// Optional byte filter. Reads and writes match the bus value, execute
    /// matches the decoded opcode, and a jump matches only an absent filter.
    pub value_match: Option<u8>,
    /// Optional human-readable label shown when the watchpoint fires.
    pub message: Option<String>,
}

impl Watchpoint {
    /// Returns `true` if `addr` falls within this watchpoint's range.
    pub fn matches_addr(&self, addr: u16) -> bool {
        self.range.contains(&addr)
    }

    /// Returns `true` if `value` satisfies the optional value filter.
    pub fn matches_value(&self, value: Option<u8>) -> bool {
        match (self.value_match, value) {
            (None, _) => true,
            (Some(expected), Some(actual)) => expected == actual,
            (Some(_), None) => false,
        }
    }
}

/// Details of an address watchpoint or [`Exception`] that fired during emulation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatchpointHit {
    /// Caller-assigned ID of the watchpoint or exception rule that fired.
    pub id: u32,
    /// The kind of access that triggered this hit.
    pub trigger: WatchpointTrigger,
    /// The memory address that caused the hit.
    pub addr: u16,
    /// Byte read, written or decoded. Taken branches and instruction
    /// checks outside a decoded instruction have no associated byte.
    pub value: Option<u8>,
    /// Address of the responsible instruction. Interrupt-entry bus cycles have no instruction PC.
    pub pc: Option<u16>,
}

/// Engine that evaluates a set of watchpoints against memory accesses.
#[derive(Debug, Default, Clone)]
pub(crate) struct WatchpointEngine {
    watchpoints: Vec<Watchpoint>,
    diagnostics: Option<Box<exceptions::Diagnostics>>,
    has_read: bool,
    has_write: bool,
    has_execute: bool,
    has_jump: bool,
    pub(crate) instruction_pc: Option<u16>,
    pub(crate) instruction_opcode: u8,
    suspended: bool,
    pending_hit: Option<WatchpointHit>,
}

impl WatchpointEngine {
    pub(crate) fn address_watchpoints_active(&self) -> bool {
        !self.suspended && (self.has_read || self.has_write || self.has_execute || self.has_jump)
    }

    pub(crate) fn has_hit(&self) -> bool {
        self.pending_hit.is_some()
    }

    /// Replace the active watchpoint list.
    pub fn set_watchpoints(&mut self, watchpoints: Vec<Watchpoint>) {
        self.watchpoints = watchpoints;
        self.recompute_fast_paths();
        self.pending_hit = None;
    }

    #[cfg(test)]
    /// Returns a slice of the currently registered watchpoints.
    pub fn watchpoints(&self) -> &[Watchpoint] {
        &self.watchpoints
    }

    #[cfg(test)]
    /// Suspend or resume watchpoint evaluation.
    ///
    /// While suspended, no hits are recorded. Suspending also clears any pending hit.
    pub fn set_suspended(&mut self, value: bool) {
        self.suspended = value;
        if value {
            self.pending_hit = None;
        }
    }

    #[cfg(test)]
    /// Returns `true` if watchpoint evaluation is currently suspended.
    pub fn suspended(&self) -> bool {
        self.suspended
    }

    /// Take the pending hit, leaving `None` in its place.
    pub fn take_hit(&mut self) -> Option<WatchpointHit> {
        self.pending_hit.take()
    }

    /// Discard any pending hit without returning it.
    pub fn clear_hit(&mut self) {
        self.pending_hit = None;
    }

    /// Notify the engine of a memory read at `addr` with `value`.
    pub fn note_read(&mut self, pc: Option<u16>, addr: u16, value: u8) {
        if self.suspended || !self.has_read || self.pending_hit.is_some() {
            return;
        }

        self.record(WatchpointTrigger::Read, pc, addr, Some(value));
    }

    /// Notify the engine of a CPU write to the bus.
    pub fn note_write(&mut self, pc: Option<u16>, addr: u16, value: u8) {
        if self.has_write && !self.suspended && self.pending_hit.is_none() {
            self.record(WatchpointTrigger::Write, pc, addr, Some(value));
        }
    }

    pub(crate) fn execute(&mut self, pc: u16, opcode: u8) {
        if self.has_execute && !self.suspended && self.pending_hit.is_none() {
            self.record(WatchpointTrigger::Execute, Some(pc), pc, Some(opcode));
        }
    }

    pub(crate) fn jump(&mut self, pc: u16, target: u16) {
        if self.has_jump && !self.suspended && self.pending_hit.is_none() {
            self.record(WatchpointTrigger::Jump, Some(pc), target, None);
        }
    }

    #[cold]
    fn record(
        &mut self,
        trigger: WatchpointTrigger,
        pc: Option<u16>,
        addr: u16,
        value: Option<u8>,
    ) {
        if let Some(wp) = self.watchpoints.iter().find(|wp| {
            wp.enabled
                && wp.matches_addr(addr)
                && wp.matches_value(value)
                && match trigger {
                    WatchpointTrigger::Read => wp.on_read,
                    WatchpointTrigger::Write => wp.on_write,
                    WatchpointTrigger::Execute => wp.on_execute,
                    WatchpointTrigger::Jump => wp.on_jump,
                }
        }) {
            self.pending_hit = Some(WatchpointHit {
                id: wp.id,
                trigger,
                addr,
                value,
                pc,
            });
        }
    }

    fn recompute_fast_paths(&mut self) {
        self.has_jump = self.watchpoints.iter().any(|wp| wp.enabled && wp.on_jump);
        self.has_execute = self
            .watchpoints
            .iter()
            .any(|wp| wp.enabled && wp.on_execute);
        self.has_read = self.watchpoints.iter().any(|wp| wp.enabled && wp.on_read);
        self.has_write = self.watchpoints.iter().any(|wp| wp.enabled && wp.on_write);
    }
}

#[cfg(test)]
#[path = "../tests/unit/watchpoints/tests.rs"]
mod tests;
