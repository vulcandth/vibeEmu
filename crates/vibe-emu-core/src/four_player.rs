//! Game Boy Four Player Adapter (DMG-07).
//!
//! One [`Adapter`] provides the serial clock for up to four independent
//! consoles. This is separate from the four [`Player`] joypads on a single
//! Super Game Boy. The adapter has power while player one is plugged in.
//! Drop it or reset it to [`Adapter::default`] when that cable is removed.
//!
//! Each round, send one [`Packet`] to each console. Collect the bytes the
//! consoles shifted out and call [`Adapter::advance`] once. The adapter has
//! no host clock, transport, sockets or threads. A host can distribute the
//! packets or use [`Port`] to drive several local [`GameBoy`] instances.
//!
//! ```
//! use vibe_emu_core::{four_player::Adapter, gameboy::Player};
//!
//! let mut hub = Adapter::default();
//! assert_eq!(hub.packet(Player::Two).bytes(), &[0xfe, 2, 2, 2]);
//! let mut replies = [[0; 5]; 4];
//! // The first $88 is sent DURING the first status byte, after $FE.
//! replies[0] = [0, 0x88, 0x88, 0x10, 0];
//! replies[1] = replies[0];
//! hub.advance(replies);
//! assert_eq!(hub.packet(Player::Two).bytes(), &[0xfe, 0x32, 0x32, 0x32]);
//! ```
//!
//! Protocol reference: [Pan Docs](https://gbdev.io/pandocs/Four_Player_Adapter.html).
//! Timing and command alignment also use [bbbbbr's DMG-07 captures](https://github.com/bbbbbr/gbdk-gb-4-player/tree/44296d1fcd76b7d991189a5cdee3cdc3512e8c03/hardware_data_and_notes).
//! See the [measurement notes](https://github.com/vulcandth/vibeEmu/blob/main/docs/DMG07.md)
//! for the fitted intervals and remaining approximations.

use crate::{GameBoy, gameboy::Player, serial::LinkPort};
use std::sync::{
    Arc,
    atomic::{AtomicU8, Ordering},
};

/// Outgoing console bytes in physical order, including the byte shifted
/// out during the header. Fill absent bytes and unused ports with zero.
/// A console can supply up to four payload bytes *after* the first clocked
/// byte. The remaining transfers in a longer packet only receive data.
pub type Reply = [u8; 5];

/// Contents of one physical adapter packet.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Phase {
    /// A header and three status bytes. Consoles report presence and settings.
    #[default]
    Ping,
    /// Four `$CC` bytes confirm the request to start transmitting.
    Start,
    /// The adapter broadcasts the preceding round of console replies.
    Data,
    /// A full packet of `$FF` bytes announces the return to ping mode.
    Restart,
}

/// One packet sent from the adapter to a particular console.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Packet {
    phase: Phase,
    rate: u8,
    len: u8,
    bytes: [u8; 16],
}

impl Packet {
    /// Rebuild a packet from a remote adapter. Reject bad sizes and control
    /// bytes before accepting a new transfer. A data packet can contain
    /// any bit pattern, including a run of `$FF` bytes.
    ///
    /// ```
    /// use vibe_emu_core::four_player::{Packet, Phase};
    /// let data = Packet::from_bytes(Phase::Data, 0x10, &[5; 8]).unwrap();
    /// assert_eq!(data.bytes().len(), 8);
    /// assert!(Packet::from_bytes(Phase::Start, 0x10, &[0xcc; 3]).is_none());
    /// ```
    pub fn from_bytes(phase: Phase, rate: u8, bytes: &[u8]) -> Option<Self> {
        if !matches!(bytes.len(), 4 | 8 | 12 | 16) {
            return None;
        }
        let valid = match phase {
            Phase::Ping => {
                bytes.len() == 4
                    && bytes[0] == 0xfe
                    && (1..=4).contains(&(bytes[1] & 0xf))
                    && bytes[1..].iter().all(|b| b & 0xf == bytes[1] & 0xf)
            }
            Phase::Start => bytes == [0xcc; 4],
            Phase::Data => true,
            Phase::Restart => bytes.iter().all(|b| *b == 0xff),
        };
        if !valid {
            return None;
        }
        let mut data = [0; 16];
        data[..bytes.len()].copy_from_slice(bytes);
        Some(Self {
            phase,
            rate,
            len: bytes.len() as u8,
            bytes: data,
        })
    }

    /// Current part of the adapter protocol.
    pub fn phase(&self) -> Phase {
        self.phase
    }

    /// Active RATE setting. Zero is the power-on value.
    pub fn rate(&self) -> u8 {
        self.rate
    }

    /// Adapter bytes in wire order. Ping bytes reflect the status at the
    /// start of a round. [`Port`] can also acknowledge its local console
    /// during the third status byte.
    pub fn bytes(&self) -> &[u8] {
        &self.bytes[..self.len as usize]
    }

    // Start-to-start intervals in nanoseconds. bbbbbr's four 25 MHz
    // traces exhibit two different loop costs for short and long packets.
    fn data_stride_ns(&self) -> u32 {
        let base = if self.len <= 8 { 1_001_640 } else { 1_000_980 };
        base + 105_085 * u32::from(self.rate >> 4)
    }

    fn stride_ns(&self) -> u32 {
        match self.phase {
            Phase::Ping => 1_549_000,
            Phase::Start => 1_540_400,
            Phase::Data | Phase::Restart => self.data_stride_ns(),
        }
    }

    /// Typical start-to-start interval in nanoseconds. A full packet
    /// can outlast the RATE minimum. See [`Self::period_before`] for
    /// the shorter intervals before an adapter command.
    pub fn period_ns(&self) -> u32 {
        self.period_before(Phase::Ping)
    }

    /// Start-to-start interval when the next phase is known. Measured
    /// control transitions have different delays from repeated packets.
    /// The external clock on [`Port`] handles these delays automatically.
    pub fn period_before(&self, next: Phase) -> u32 {
        let floor = 16_992_000 + 997_600 * u32::from(self.rate & 15);
        match self.phase {
            Phase::Ping if next == Phase::Start => floor - 22_800,
            Phase::Ping => floor,
            Phase::Start => floor + 67_000,
            Phase::Data | Phase::Restart => {
                let tail = if self.len <= 8 { 371_300 } else { 376_400 };
                let full = self.data_stride_ns() * u32::from(self.len) + tail;
                if self.phase == Phase::Restart {
                    // The restart loop cost scales with the packet width.
                    let delay = 84_900 * u32::from(self.len / 4);
                    (floor + 110_500).max(full + delay - 180_800)
                } else if next == Phase::Restart {
                    (floor - 155_000).max(full - 67_000)
                } else {
                    floor.max(full)
                }
            }
        }
    }

    // The network can learn about a command from another player after
    // this port has sent its reply. Request the next packet at the
    // earliest possible boundary. Charge the rest before its first bit.
    fn earliest_boundary_ns(&self) -> u32 {
        self.period_before(if self.phase == Phase::Ping {
            Phase::Start
        } else {
            Phase::Restart
        })
    }

    /// Nanoseconds to a rising edge from the beginning of the packet.
    /// Index zero clocks the most significant bit of byte zero.
    /// Returns `None` past the end of the packet.
    pub fn pulse_ns(&self, index: usize) -> Option<u32> {
        if index >= self.bytes().len() * 8 {
            return None;
        }
        let byte = (index / 8) as u32;
        let bit = (index % 8) as u32;
        // A 25 MHz sample clock measures about 216 ticks low, 183 high.
        Some(byte * self.stride_ns() + 8_640 + bit * 15_960)
    }

    fn received(&self, index: usize, reply: &Reply) -> u8 {
        let byte = self.bytes[index];
        if self.phase == Phase::Ping && index == 3 && reply[1..3] == [0x88; 2] {
            byte | (0x10 << ((byte & 0xf) - 1))
        } else {
            byte
        }
    }
}

/// DMG-07 protocol state shared by the four consoles. All time values
/// describe the adapter's own clock, independent of CPU speed.
#[derive(Clone, Debug)]
pub struct Adapter {
    phase: Phase,
    connected: u8,
    rate: u8,
    width: u8,
    starting: u8,
    restart: bool,
    payload: [u8; 16],
}

impl Default for Adapter {
    fn default() -> Self {
        Self {
            phase: Phase::Ping,
            connected: 0,
            rate: 0,
            width: 1,
            starting: 0,
            restart: false,
            payload: [0; 16],
        }
    }
}

impl Adapter {
    /// Bitmap of consoles that answered ping, with player one in bit zero.
    /// Unlike a network connection count, this reports in-game participation.
    pub fn connected(&self) -> u8 {
        self.connected
    }

    /// Get the current outgoing packet without advancing the adapter.
    pub fn packet(&self, player: Player) -> Packet {
        let mut bytes = [0; 16];
        let mut len = 4;
        match self.phase {
            Phase::Ping => {
                let status = (self.connected << 4) | (player as u8 + 1);
                bytes[..4].copy_from_slice(&[0xfe, status, status, status]);
            }
            Phase::Start => bytes[..4].fill(0xcc),
            Phase::Data => {
                bytes = self.payload;
                len = self.width * 4;
            }
            Phase::Restart => {
                bytes.fill(0xff);
                len = self.width * 4;
            }
        }
        Packet {
            phase: self.phase,
            rate: self.rate,
            len,
            bytes,
        }
    }

    /// Consume simultaneous replies, indexed by physical port, and prepare
    /// the next round. A missing console contributes zeroes. Port numbers
    /// do not change when another console is unplugged.
    pub fn advance(&mut self, replies: [Reply; 4]) {
        match self.phase {
            Phase::Ping => self.ping(replies),
            Phase::Start => {
                // The fourth $AA overlaps the first $CC from the adapter.
                if replies
                    .iter()
                    .enumerate()
                    .any(|(i, r)| self.starting & (1 << i) != 0 && r[0] == 0xaa)
                {
                    self.phase = Phase::Data;
                    // Initial shift register residue is not valid game data.
                    // Model the repeatable part and leave floating pins low.
                    self.payload.fill(0);
                    self.payload[..usize::from(self.width.min(3))].fill(0xaa);
                    if self.width == 4 {
                        self.payload[3] = 4;
                    }
                } else {
                    self.phase = Phase::Ping;
                }
                self.starting = 0;
            }
            Phase::Data => {
                let n = self.width as usize;
                let stop = replies
                    .iter()
                    .enumerate()
                    .any(|(i, r)| self.connected & (1 << i) != 0 && r[1..4] == [0xff; 3]);
                for (i, data) in self.payload.chunks_exact_mut(n).take(4).enumerate() {
                    data.copy_from_slice(&replies[i][1..=n]);
                }
                // For 12- and 16-byte packets the three command bytes
                // also fill the payload. They appear once before $FF.
                if self.restart || (stop && n <= 2) {
                    self.phase = Phase::Restart;
                    self.restart = false;
                } else {
                    self.restart = stop;
                }
            }
            Phase::Restart => {
                self.phase = Phase::Ping;
                self.connected = 0;
            }
        }
    }

    fn ping(&mut self, replies: [Reply; 4]) {
        let mut present = 0;
        let mut starting = 0;
        let mut configured = false;
        for (i, r) in replies.iter().enumerate() {
            let bit = 1 << i;
            // SIZE is the reply to the last status byte of the previous
            // packet. The next header clocks it in, even for a start command.
            if !configured && self.connected & bit != 0 && (1..=4).contains(&r[0]) {
                self.width = r[0];
                configured = true;
            }
            if r[1..3] == [0x88; 2] {
                if present == 0 && r[3] != 0 {
                    self.rate = r[3];
                }
                present |= bit;
            } else if r[1..4] == [0xaa; 3] && self.connected & bit != 0 {
                starting |= bit;
            }
        }
        self.connected = present | starting;
        if starting != 0 {
            self.phase = Phase::Start;
            self.starting = starting;
        }
    }
}

struct Wire(Arc<AtomicU8>);

impl LinkPort for Wire {
    fn transfer(&mut self, _: u8) -> u8 {
        // The DMG-07 is always clock master. An internally clocked Game
        // Boy cannot use the adapter for a synchronous byte exchange.
        0xff
    }

    fn try_external_transfer(&mut self, _: u8) -> Option<u8> {
        Some(self.0.load(Ordering::Relaxed))
    }
}

/// Externally clocked end of a DMG-07 cable, attached to one emulated console.
///
/// A host supplies the packet for this console and advances the cable after
/// every machine step. Pause the machine when [`Port::needs_packet`] is
/// true and the next packet is not yet available. Disconnect with
/// [`GameBoy::take_link`] before dropping the port.
///
/// ```
/// use vibe_emu_core::{Cartridge, GameBoy, four_player::{Adapter, Port}, gameboy::Player};
/// let mut gb = GameBoy::default();
/// gb.load_cart(Cartridge::from_bytes(vec![0; 0x8000]));
/// let mut port = Port::attach(&mut gb);
/// let hub = Adapter::default();
/// assert!(port.begin(hub.packet(Player::One)));
/// gb.edit().write(0xff01, 0).unwrap();
/// gb.edit().write(0xff02, 0x80).unwrap(); // Wait for the adapter clock.
/// while gb.pending_external_byte().is_some() {
///     let step = gb.step();
///     let _ = port.advance(&mut gb, step.dots);
/// }
/// assert_eq!(gb.inspect().serial().data, 0xfe);
/// gb.take_link();
/// ```
pub struct Port {
    wire: Arc<AtomicU8>,
    packet: Option<Packet>,
    previous: Option<Packet>,
    elapsed: u64,
    origin: u64,
    next: u64,
    end: u64,
    hz: u64,
    edge: usize,
    shifting: bool,
    reply: Reply,
}

impl Port {
    /// Replace the current serial endpoint. The returned port must be
    /// driven with this same console. As with other external endpoints,
    /// portable save states are unavailable until the cable is removed.
    pub fn attach(gb: &mut GameBoy) -> Self {
        let wire = Arc::new(AtomicU8::new(0xff));
        gb.replace_link(Box::new(Wire(Arc::clone(&wire))));
        Self {
            wire,
            packet: None,
            previous: None,
            elapsed: 0,
            origin: 0,
            next: 0,
            end: 0,
            hz: u64::from(gb.model().clock_hz()),
            edge: 0,
            shifting: false,
            reply: [0; 5],
        }
    }

    /// True before the first packet or when the next packet is needed
    /// to finish the inter-packet delay. No clocks are lost while waiting.
    pub fn needs_packet(&self) -> bool {
        self.packet.is_none()
    }

    /// Supply an adapter packet. Returns false without modifying a transfer
    /// if the previous packet still owns the clock.
    pub fn begin(&mut self, packet: Packet) -> bool {
        if self.packet.is_some() {
            return false;
        }
        let delay = self.previous.map_or(0, |p| {
            p.period_before(packet.phase()) - p.earliest_boundary_ns()
        });
        self.origin = u64::from(delay) * self.hz;
        self.next = self.origin + u64::from(packet.pulse_ns(0).unwrap()) * self.hz;
        self.end = self.origin + u64::from(packet.earliest_boundary_ns()) * self.hz;
        self.packet = Some(packet);
        self.edge = 0;
        self.shifting = false;
        self.reply = [0; 5];
        true
    }

    /// Advance by the actual number of dots returned by [`GameBoy::step`]
    /// or [`GameBoy::run_for_dots`], including any final instruction overshoot.
    /// Returns one reply per packet as soon as all relevant console bytes
    /// have arrived. Continue clocking until [`Self::needs_packet`] is true.
    /// Use zeroes for a reply from an idle console.
    #[must_use]
    pub fn advance(&mut self, gb: &mut GameBoy, dots: u64) -> Option<Reply> {
        let packet = self.packet.as_ref()?;
        // Compare integer products to carry fractional dots between packets.
        // An instruction can cross an edge in either CPU speed.
        self.elapsed = self
            .elapsed
            .saturating_add(dots.saturating_mul(1_000_000_000));
        let mut result = None;
        while self.elapsed >= self.next && self.next < self.end {
            let byte = self.edge / 8;
            if self.edge.is_multiple_of(8) {
                self.shifting = false;
                if let Some(sent) = gb.pending_external_byte() {
                    self.shifting = true;
                    if byte < self.reply.len() {
                        self.reply[byte] = sent;
                    }
                    self.wire
                        .store(packet.received(byte, &self.reply), Ordering::Relaxed);
                }
            }
            if self.shifting {
                gb.clock_link(1);
            }
            self.edge += 1;
            if self.edge == 8 * packet.bytes().len().min(self.reply.len()) {
                result = Some(self.reply);
            }
            self.next = packet
                .pulse_ns(self.edge)
                .map_or(self.end, |ns| self.origin + u64::from(ns) * self.hz);
        }
        if self.elapsed >= self.end {
            self.elapsed -= self.end;
            self.previous = self.packet.take();
        }
        result
    }
}

#[cfg(test)]
mod tests;
