use std::fmt;

use crate::hardware::Model;

/// Clock information for an in-flight serial transfer.
///
/// This is provided to [`LinkPort`] implementations so external link cable
/// endpoints can make timing-aware decisions (e.g. scheduling/pacing) without
/// coupling core emulation code to a specific on-wire protocol.
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub struct SerialTransferClock {
    /// Dot cycles per serial bit for this transfer.
    pub dot_cycles_per_bit: u32,
    /// Whether the CGB high-speed serial mode is requested (SC bit1).
    pub high_speed: bool,
    /// Whether the system is currently in CGB double-speed mode.
    pub double_speed: bool,
}

impl Default for SerialTransferClock {
    fn default() -> Self {
        Self {
            dot_cycles_per_bit: 512,
            high_speed: false,
            double_speed: false,
        }
    }
}

/// A link cable endpoint installed with [`crate::GameBoy::replace_link`].
///
/// For a local device, implement [`Self::transfer`]. For a remote peer,
/// override [`Self::try_transfer`] so a pending reply can yield to the host.
///
/// # Examples
///
/// ```
/// use vibe_emu_core::serial::LinkPort;
///
/// struct EchoPort;
///
/// impl LinkPort for EchoPort {
///     fn transfer(&mut self, byte: u8) -> u8 {
///         byte // echo whatever was sent
///     }
/// }
/// ```
pub trait LinkPort: Send {
    /// Advance a host-driven peripheral by elapsed emulated dots.
    ///
    /// Idle periods may be batched. A CPU write to SC first delivers the
    /// elapsed dots up to that write, so time before a transfer is not
    /// charged against the next byte's timeout. The clock is in dots per
    /// second, including in CGB double-speed mode.
    fn advance_time(&mut self, _dots: u32, _clock_hz: u32) {}

    /// Return `Some(false)` for an open line or `Some(true)` for loopback.
    /// On restore these become a [`NullLinkPort`]. The default, `None`,
    /// blocks saving and restoring while the endpoint is attached.
    fn save_state_stub(&self) -> Option<bool> {
        None
    }

    /// Whether the host must observe each CPU instruction, for example to
    /// publish a network timestamp before starting a transfer. Custom endpoints
    /// receive a [`crate::gameboy::RunStop::Serial`] yield at instruction
    /// boundaries even while idle. A self-contained device can return `false`.
    fn requires_instruction_polling(&self) -> bool {
        true
    }

    /// Whether this is an open line with no peripheral or peer. Only an open
    /// line can skip external-clock service points in
    /// [`GameBoy::run_unlinked`](crate::GameBoy::run_unlinked). A cable that
    /// can batch idle time still needs every active transfer notification.
    fn is_disconnected(&self) -> bool {
        false
    }

    /// Transfer a byte over the link. Returns the byte received from the
    /// partner. Implementations may perform the transfer immediately.
    fn transfer(&mut self, byte: u8) -> u8;

    /// Attempt to transfer a byte over the link without blocking.
    ///
    /// Return `Some(byte)` when a reply is available or `None` to retry
    /// later. With the internal clock, a reply can arrive after the first
    /// rising edge without delaying the transfer. The first shift waits
    /// for a reply. The default calls [`Self::transfer`] synchronously.
    fn try_transfer(&mut self, byte: u8) -> Option<u8> {
        Some(self.transfer(byte))
    }

    /// Attempt to transfer a byte over the link without blocking while also
    /// providing the active transfer clock information.
    fn try_transfer_with_clock(&mut self, byte: u8, _clock: SerialTransferClock) -> Option<u8> {
        self.try_transfer(byte)
    }

    /// Attempt to complete an externally-clocked transfer without blocking.
    ///
    /// This is used when the local GB is the serial slave (`SC` bit0 = 0). The
    /// default behavior mirrors [`LinkPort::try_transfer`].
    fn try_external_transfer(&mut self, byte: u8) -> Option<u8> {
        self.try_transfer(byte)
    }
}

/// A stub link port used when no cable is attached.
/// By default it emulates a "line dead" scenario where incoming bits are all 1,
/// so any transfer receives 0xFF. When `loopback` is true the sent byte is
/// echoed back instead.
#[derive(Debug, Default)]
pub struct NullLinkPort {
    loopback: bool,
}

impl NullLinkPort {
    /// Creates a new stub link port.
    ///
    /// If `loopback` is `true`, transferred bytes are echoed back. Otherwise the
    /// port behaves like an open line (incoming bits read as 1), returning `0xFF`.
    ///
    /// # Examples
    ///
    /// ```
    /// use vibe_emu_core::serial::{LinkPort, NullLinkPort};
    ///
    /// let mut open = NullLinkPort::new(false);
    /// assert_eq!(open.transfer(0x42), 0xFF); // no cable attached
    ///
    /// let mut loopback = NullLinkPort::new(true);
    /// assert_eq!(loopback.transfer(0x42), 0x42); // echoed back
    /// ```
    pub fn new(loopback: bool) -> Self {
        Self { loopback }
    }
}

impl LinkPort for NullLinkPort {
    fn is_disconnected(&self) -> bool {
        !self.loopback
    }

    fn save_state_stub(&self) -> Option<bool> {
        Some(self.loopback)
    }
    fn requires_instruction_polling(&self) -> bool {
        false
    }

    fn transfer(&mut self, byte: u8) -> u8 {
        if self.loopback { byte } else { 0xFF }
    }
}

/// Diagnostic byte emitted synchronously by the serial engine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SerialEvent {
    /// A write to SB (FF01), including writes that never start a transfer.
    DataWrite(u8),
    /// The byte driven out during a completed transfer, captured at its start.
    Transmitted(u8),
}

/// Listener for serial test output. The caller owns any retained bytes.
pub type SerialObserver = Box<dyn FnMut(SerialEvent) + Send>;

/// Represents the Game Boy serial registers.
/// This struct handles SB/SC behavior and raises the serial interrupt
/// when a transfer completes.
pub(crate) struct Serial {
    sb: u8,
    stub_loopback: bool,
    sc: u8,
    // Older v1 readers require these fields. Old capture history is ignored on load.
    out_buf: DiscardedCapture,
    sb_out_buf: DiscardedCapture,
    pub(crate) observer: Option<SerialObserver>,
    port: Box<dyn LinkPort + Send>,
    transfer: Option<TransferState>,
    // Permission for one unlinked run, never part of the emulated byte.
    batch_external_wait: bool,
    model: Model,
    dmg_compat: bool,
    // DIV clocks this second divider stage; SC writes restart it low.
    master_clock: bool,
}

state_fields!(Serial {
    sb, stub_loopback = default, sc, out_buf = default, sb_out_buf = default,
    transfer = default, model, dmg_compat, master_clock,
} skip {
    observer: Default::default(), port: default_port(), batch_external_wait: false,
});

#[derive(Default)]
struct DiscardedCapture;

impl crate::save_state::json::State for DiscardedCapture {
    fn write(&self, out: &mut String) {
        out.push_str("[]");
    }

    fn read(input: &mut crate::save_state::json::Reader<'_>) -> std::io::Result<Self> {
        input.skip(32)?;
        Ok(Self)
    }
}

impl fmt::Debug for Serial {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Serial")
            .field("sb", &self.sb)
            .field("sc", &self.sc)
            .field("transfer_active", &self.transfer.is_some())
            .field("model", &self.model)
            .finish_non_exhaustive()
    }
}

struct TransferState {
    remaining_bits: u8,
    outgoing: u8,
    pending_in: u8,
    incoming_latched: bool,
    internal_clock: bool,
    fast_clock: bool,
}

state_fields!(TransferState {
    remaining_bits,
    outgoing,
    pending_in,
    incoming_latched,
    internal_clock,
    fast_clock,
});

impl TransferState {
    fn new(outgoing: u8, internal_clock: bool, fast_clock: bool) -> Self {
        Self {
            remaining_bits: 8,
            outgoing,
            pending_in: 0xFF,
            incoming_latched: false,
            internal_clock,
            fast_clock,
        }
    }

    /// A pending endpoint may be polled again. Once it supplies a byte,
    /// subsequent pulses shift the remaining bits of that same byte.
    fn poll_incoming(&mut self, read: impl FnOnce(u8) -> Option<u8>) -> bool {
        if self.incoming_latched {
            return true;
        }
        let Some(incoming) = read(self.outgoing) else {
            return false;
        };
        self.pending_in = incoming;
        self.incoming_latched = true;
        true
    }

    fn shift(&mut self, sb: &mut u8) -> bool {
        if self.remaining_bits == 0 {
            return true;
        }

        let incoming_bit = (self.pending_in & 0x80) != 0;
        self.pending_in <<= 1;
        *sb = (*sb << 1) | incoming_bit as u8;
        self.remaining_bits -= 1;
        self.remaining_bits == 0
    }
}

fn default_port() -> Box<dyn LinkPort + Send> {
    Box::new(NullLinkPort::default())
}

impl Serial {
    pub(crate) fn advance_time(&mut self, dots: u32) {
        self.port.advance_time(dots, self.model.clock_hz());
    }
    pub(crate) fn state_supported(&self) -> bool {
        self.port.save_state_stub().is_some()
    }
    pub(crate) fn validate_state(&mut self, model: Model) -> bool {
        self.port = Box::new(NullLinkPort::new(self.stub_loopback));
        self.model == model && self.transfer.as_ref().is_none_or(|t| t.remaining_bits <= 8)
    }
}

impl Serial {
    /// Creates a new serial unit.
    pub fn new(model: Model) -> Self {
        Self {
            sb: 0,
            stub_loopback: false,
            sc: 0x7E,
            out_buf: DiscardedCapture,
            sb_out_buf: DiscardedCapture,
            observer: None,
            port: Box::new(NullLinkPort::default()),
            transfer: None,
            batch_external_wait: false,
            model,
            dmg_compat: false,
            master_clock: false,
        }
    }

    #[inline]
    fn cgb_mode(&self) -> bool {
        self.model.is_cgb() && !self.dmg_compat
    }

    // KEY0 disables the fast serial clock and makes SC.1 read high when
    // CGB hardware is running a monochrome cartridge.
    pub(crate) fn set_dmg_compat_mode(&mut self, enabled: bool) {
        self.dmg_compat = enabled;
    }

    /// Attaches a link cable endpoint.
    pub fn connect(&mut self, port: Box<dyn LinkPort + Send>) {
        self.stub_loopback = port.save_state_stub().unwrap_or(false);
        self.port = port;
    }

    /// Detach the external device without carrying serial registers or an
    /// in-flight transfer into a replacement machine of a different model.
    pub fn take_port(&mut self) -> Box<dyn LinkPort + Send> {
        self.stub_loopback = false;
        std::mem::replace(&mut self.port, Box::new(NullLinkPort::default()))
    }

    /// Reads the SB/SC registers.
    pub fn read(&self, addr: u16) -> u8 {
        match addr {
            0xFF01 => self.sb,
            0xFF02 => {
                if self.cgb_mode() {
                    self.sc | 0x7C
                } else {
                    self.sc | 0x7E
                }
            }
            _ => 0xFF,
        }
    }

    /// Writes the SB/SC registers.
    pub fn write(&mut self, addr: u16, val: u8) {
        // Even an identical SC write restarts the transfer. Reconsider the
        // clock before the last M-cycle of the write can clock a new byte.
        self.batch_external_wait = false;
        match addr {
            0xFF01 => {
                self.sb = val;
                if let Some(sink) = self.observer.as_mut() {
                    sink(SerialEvent::DataWrite(val));
                }
            }
            0xFF02 => {
                // SC restarts the serial divider stage, not the CPU divider.
                // Gambatte's start/restart pairs distinguish the two phases.
                self.master_clock = false;
                if let Some(state) = self.transfer.as_mut() {
                    // Mid-transfer SC writes:
                    // - If bit7 is cleared, cancel the transfer.
                    // - If bit7 remains set, treat the write as a (re)start
                    //   request: restart the transfer using the current SB
                    //   value, and apply clock mode bits.
                    if val & 0x80 == 0 {
                        self.sc = val;
                        self.transfer = None;
                        return;
                    }

                    self.sc = val;
                    state.remaining_bits = 8;
                    state.outgoing = self.sb;
                    state.pending_in = 0xFF;
                    state.incoming_latched = false;
                    state.internal_clock = (val & 0x01) != 0;
                    state.fast_clock = (val & 0x02) != 0;
                    return;
                }

                self.sc = val;
                if val & 0x80 != 0 {
                    let internal_clock = val & 0x01 != 0;
                    let fast_clock = val & 0x02 != 0;
                    let state = TransferState::new(self.sb, internal_clock, fast_clock);
                    self.transfer = Some(state);
                }
            }
            _ => {}
        }
    }

    /// Deliver external clock pulses to the serial unit.
    ///
    /// Each pulse clocks one bit. This is only meaningful when the transfer
    /// is in external clock mode (SC bit0 = 0).
    pub fn external_clock_pulse(&mut self, count: u8, if_reg: &mut u8) {
        let Some(state) = self.transfer.as_mut() else {
            return;
        };
        if state.internal_clock
            || !state.poll_incoming(|byte| self.port.try_external_transfer(byte))
        {
            return;
        }

        for _ in 0..count {
            if state.shift(&mut self.sb) {
                let outgoing = state.outgoing;
                self.finish_transfer(outgoing, if_reg);
                break;
            }
        }
    }

    #[cfg(test)]
    /// Advance serial using a dot-domain divider interval.
    ///
    /// Double-speed CGB intervals are converted to CPU clocks before clocking
    /// the shared serial divider. CPU emulation supplies its actual DIV instead.
    pub fn step(&mut self, prev_div: u16, curr_div: u16, double_speed: bool, if_reg: &mut u8) {
        self.step_steps(
            prev_div,
            curr_div.wrapping_sub(prev_div),
            double_speed,
            if_reg,
        );
    }

    /// A byte remains active even if no external clocks can arrive.
    pub(crate) fn transfer_active(&self) -> bool {
        self.transfer.is_some()
    }

    pub(crate) fn begin_unlinked_run(&mut self) {
        self.batch_external_wait = self.pending_external_clock_outgoing().is_some()
            && self.observer.is_none()
            && self.port.is_disconnected()
            && !self.requires_instruction_polling();
    }

    pub(crate) fn end_unlinked_run(&mut self) {
        self.batch_external_wait = false;
    }

    /// Keep the runner, HALT and device clock queues on the same boundary.
    #[inline]
    pub(crate) fn needs_service(&self) -> bool {
        self.transfer_active() && !self.batch_external_wait
    }

    pub(crate) fn requires_instruction_polling(&self) -> bool {
        self.port.requires_instruction_polling()
    }

    #[cfg(test)]
    /// Advance serial by an explicit number of dot-domain divider `steps`.
    pub fn step_steps(&mut self, prev_div: u16, steps: u16, double_speed: bool, if_reg: &mut u8) {
        let shift = u32::from(double_speed && self.model.is_cgb());
        self.step_cpu_steps(
            prev_div.wrapping_shl(shift),
            u32::from(steps) << shift,
            double_speed,
            if_reg,
        );
    }

    fn clock_bit(&self) -> u8 {
        // Falling edges of CPU DIV bit 7 (normal) or bit 2 (CGB fast)
        // toggle the serial clock. Its falling edge shifts one bit, giving
        // 512 or 16 CPU clocks per bit, independent of CPU speed mode.
        if self.cgb_mode() && self.sc & 2 != 0 {
            2
        } else {
            7
        }
    }

    pub(crate) fn step_cpu_steps(
        &mut self,
        prev_div: u16,
        steps: u32,
        double_speed: bool,
        if_reg: &mut u8,
    ) {
        if !self.poll_internal_transfer(double_speed) {
            return;
        }
        let mask = 1 << self.clock_bit();
        let mut div = prev_div;
        for _ in 0..steps {
            let next = div.wrapping_add(1);
            if div & mask != 0 && next & mask == 0 {
                self.master_edge(if_reg);
            }
            div = next;
        }
    }

    // A DIV write can clock the first stage without resetting the second.
    // The same edge path handles ordinary ticks and this synthetic falling
    // edge (Gambatte start*_late_div_write and div_write_start pairs).
    pub(crate) fn on_div_reset(&mut self, prev_div: u16, double_speed: bool, if_reg: &mut u8) {
        if prev_div & (1 << self.clock_bit()) != 0 && self.poll_internal_transfer(double_speed) {
            self.master_edge(if_reg);
        }
    }

    fn master_edge(&mut self, if_reg: &mut u8) {
        let Some(state) = self.transfer.as_mut() else {
            return;
        };
        // The last M-cycle of the SC write can raise the clock before
        // the host gets control. Only the falling edge needs a data bit.
        if !self.master_clock {
            self.master_clock = true;
        } else if state.incoming_latched {
            self.master_clock = false;
            if state.shift(&mut self.sb) {
                let outgoing = state.outgoing;
                self.finish_transfer(outgoing, if_reg);
            }
        }
    }

    #[cfg(test)]
    /// Returns `true` if there is a pending transfer using external clock.
    ///
    /// This is useful for link cable emulation where the remote side needs to
    /// deliver clock pulses to complete the transfer.
    pub fn has_external_clock_transfer_pending(&self) -> bool {
        self.transfer
            .as_ref()
            .is_some_and(|state| !state.internal_clock)
    }

    /// Returns the outgoing byte for a pending external clock transfer.
    ///
    /// Returns `None` if no external clock transfer is pending.
    pub fn pending_external_clock_outgoing(&self) -> Option<u8> {
        self.transfer
            .as_ref()
            .filter(|state| !state.internal_clock)
            .map(|state| state.outgoing)
    }

    // Poll once per step. Return whether the internal clock can advance.
    fn poll_internal_transfer(&mut self, double_speed: bool) -> bool {
        let cgb = self.cgb_mode();
        let Some(state) = self.transfer.as_mut() else {
            return false;
        };
        if !state.internal_clock {
            return false;
        }

        let fast = state.fast_clock;
        let ready = state.poll_incoming(|outgoing| {
            let clock = if cgb {
                SerialTransferClock {
                    dot_cycles_per_bit: serial_dot_cycles_per_bit(fast, double_speed),
                    high_speed: fast,
                    double_speed,
                }
            } else {
                // DMG has no double-speed mode and no high-speed serial.
                SerialTransferClock::default()
            };
            self.port.try_transfer_with_clock(outgoing, clock)
        });
        ready || !self.master_clock
    }

    fn finish_transfer(&mut self, outgoing: u8, if_reg: &mut u8) {
        if let Some(sink) = self.observer.as_mut() {
            sink(SerialEvent::Transmitted(outgoing));
        }
        self.sc &= 0x7F;
        *if_reg |= 0x08;
        self.transfer = None;
    }
}

/// Returns dot cycles per serial bit for the requested speed mode.
///
/// This matches the standard CGB serial timing table:
/// - 8192 Hz   -> 512 dot cycles/bit
/// - 16384 Hz  -> 256 dot cycles/bit (double-speed mode)
/// - 262144 Hz -> 16 dot cycles/bit (high speed)
/// - 524288 Hz -> 8 dot cycles/bit (high speed + double-speed mode)
pub fn serial_dot_cycles_per_bit(high_speed: bool, double_speed: bool) -> u32 {
    match (high_speed, double_speed) {
        (false, false) => 512,
        (false, true) => 256,
        (true, false) => 16,
        (true, true) => 8,
    }
}

#[cfg(test)]
#[path = "../tests/unit/serial/tests.rs"]
mod tests;

#[cfg(test)]
#[path = "../tests/unit/serial/serial.rs"]
mod serial_tests;
