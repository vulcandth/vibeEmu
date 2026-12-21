//! The Game Boy Printer on the serial port.
//!
//! The console supplies the clock. Attach a [`Printer`] with
//! [`GameBoy::replace_link`](crate::GameBoy::replace_link) and keep running
//! the machine while a job is busy. One [`Sheet`] arrives per finished copy.
//! A game can print a long picture in sections with no paper feed between
//! them. Use the margins to join those sections in your viewer.
//!
//! ## Attach, detect and disconnect a printer
#![doc = "```"]
#![doc = include_str!("../examples/printer.rs")]
#![doc = "```"]

use crate::serial::LinkPort;

const STRIP: usize = 640; // two rows of 20 2bpp tiles
const MAX_DATA: usize = 9 * STRIP;
const SUM_ERROR: u8 = 1;
const BUSY: u8 = 2;
const FULL: u8 = 4;
const UNPROCESSED: u8 = 8;
const PACKET_ERROR: u8 = 16;

/// A completed print, without the blank paper that precedes and follows it.
/// Palette remapping has already been applied. Density is kept separately.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sheet {
    shades: Vec<u8>,
    feed: u8,
    density: u8,
}

impl Sheet {
    /// Printable width in dots.
    pub const WIDTH: usize = 160;

    /// Height of the printed image in dots.
    pub fn height(&self) -> usize {
        self.shades.len() / Self::WIDTH
    }

    /// Row-major shades from 0 (white) to 3 (black), one byte per dot.
    pub fn shades(&self) -> &[u8] {
        &self.shades
    }

    /// Paper feed units requested before and after the image, in that order.
    /// A zero trailing feed followed by a zero leading feed allows a seamless join.
    pub fn margins(&self) -> (u8, u8) {
        (self.feed >> 4, self.feed & 15)
    }

    /// Print head density in the range 0–127. The default is 64.
    pub fn density(&self) -> u8 {
        self.density
    }

    fn decode(tiles: &[u8], feed: u8, palette: u8, density: u8) -> Self {
        // On a short last strip the real printer can expose old RAM. Never
        // leak an earlier picture into a new print. Leave missing dots white.
        let mut shades = vec![0; tiles.len().div_ceil(STRIP) * 16 * Self::WIDTH];
        for (i, &[low, high]) in tiles.as_chunks::<2>().0.iter().enumerate() {
            let tile = i / 8;
            let x = tile % 20 * 8;
            let y = tile / 20 * 8 + i % 8;
            let offset = y * Self::WIDTH + x;
            for bit in 0..8 {
                let ink = (low >> bit & 1) | ((high >> bit & 1) << 1);
                shades[offset + 7 - bit] = (palette >> (ink * 2)) & 3;
            }
        }
        Self {
            shades,
            feed,
            density: if density < 128 { density } else { 64 },
        }
    }
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Phase {
    #[default]
    Magic,
    Sync,
    Command,
    Compression,
    LengthLo,
    LengthHi,
    Payload,
    SumLo,
    SumHi,
    Device,
    Status,
}

#[derive(Default)]
struct Packet {
    phase: Phase,
    command: u8,
    flags: u8,
    remaining: u16,
    sum: u16,
    expected: u16,
    data: Vec<u8>,
}

impl Packet {
    // The host sees the last two bytes on the next two transfers. Do not
    // change the print buffer until the entire request has been validated.
    fn push(&mut self, byte: u8) -> Phase {
        use Phase::*;
        let phase = self.phase;
        if matches!(phase, Command | Compression | LengthLo | LengthHi | Payload) {
            self.sum = self.sum.wrapping_add(u16::from(byte));
        }
        self.phase = match phase {
            Magic if byte == 0x88 => Sync,
            Magic => Magic,
            Sync if byte == 0x33 => {
                self.data.clear();
                self.sum = 0;
                Command
            }
            Sync if byte == 0x88 => Sync,
            Sync => Magic,
            Command => {
                self.command = byte;
                Compression
            }
            Compression => {
                self.flags = byte;
                LengthLo
            }
            LengthLo => {
                self.remaining = u16::from(byte);
                LengthHi
            }
            LengthHi => {
                self.remaining |= u16::from(byte) << 8;
                if self.remaining == 0 { SumLo } else { Payload }
            }
            Payload => {
                // Drain oversize packets without allocating their declared size.
                if self.data.len() <= STRIP {
                    self.data.push(byte);
                }
                self.remaining -= 1;
                if self.remaining == 0 { SumLo } else { Payload }
            }
            SumLo => {
                self.expected = u16::from(byte);
                SumHi
            }
            SumHi => {
                self.expected |= u16::from(byte) << 8;
                Device
            }
            Device => Status,
            Status => Magic,
        };
        phase
    }
}

// Pocket Printer, Game Boy Programming Manual ch. 9 §9. A set top bit
// repeats one byte N+2 times. A clear bit copies N+1 literals. Decode into
// a separate strip so a truncated run cannot corrupt a previous packet.
fn expand(mut input: &[u8]) -> Option<[u8; STRIP]> {
    let mut strip = [0; STRIP];
    let mut tail = &mut strip[..];
    while let Some((&tag, rest)) = input.split_first() {
        let repeat = tag & 0x80 != 0;
        let len = usize::from(tag & 127) + 1 + usize::from(repeat);
        let (out, next) = tail.split_at_mut_checked(len)?;
        if repeat {
            let (&value, rest) = rest.split_first()?;
            out.fill(value);
            input = rest;
        } else {
            let (literal, rest) = rest.split_at_checked(len)?;
            out.copy_from_slice(literal);
            input = rest;
        }
        tail = next;
    }
    tail.is_empty().then_some(strip)
}

struct Job {
    sheet: Option<Sheet>,
    copies: u8,
    units: u32,
    elapsed: u64,
    stopping: bool,
}

/// A printer driven by emulated serial transfers and elapsed LCD dots.
///
/// The packet format follows the Game Boy Programming Manual, chapter 9.
/// The paper motor and link timeouts are approximations. This endpoint
/// assumes fresh batteries and freely moving paper. It has no filesystem
/// access and does not participate in save states.
pub struct Printer {
    output: Box<dyn FnMut(Sheet) + Send>,
    packet: Packet,
    tiles: Vec<u8>,
    ready: bool,
    status: u8,
    silence: u64,
    job: Option<Job>,
}

impl Printer {
    /// Create an idle printer. The callback runs synchronously on the emulation
    /// thread when a copy finishes. A feed-only command produces no sheet.
    ///
    /// See the [module example](crate::printer) for connection and detection.
    pub fn new(on_sheet: impl FnMut(Sheet) + Send + 'static) -> Self {
        Self {
            output: Box::new(on_sheet),
            packet: Packet::default(),
            tiles: Vec::new(),
            ready: false,
            status: 0,
            silence: 0,
            job: None,
        }
    }

    fn initialize(&mut self) {
        self.tiles.clear();
        self.ready = false;
        self.status = 0;
    }

    fn finish_packet(&mut self) -> u8 {
        let p = &self.packet;
        if p.sum != p.expected {
            return self.status | SUM_ERROR;
        }
        let previous = self.status;
        if p.command == 0x0f && p.flags == 0 && p.data.is_empty() {
            // Real captures show that an inquiry itself clears Untran.
            // EOF sets Full even when fewer than nine strips were supplied.
            // https://github.com/Raphael-Boichot/The-Arduino-SD-Game-Boy-Printer
            self.status &= !UNPROCESSED;
            if self.ready {
                self.status |= FULL;
            }
            return self.status;
        }
        if let Some(job) = &mut self.job {
            if p.command == 8 && p.flags == 0 && p.data.is_empty() && job.sheet.is_some() {
                job.stopping = true;
            }
            return previous;
        }
        let ok = match (p.command, p.flags, p.data.as_slice()) {
            (1, 0, []) => {
                self.initialize();
                return 0;
            }
            (4, 0, []) if !self.ready => {
                self.ready = true;
                true
            }
            (4, flags, data) if !self.ready && !data.is_empty() && data.len() <= STRIP => {
                let expanded;
                let bytes = match flags & 15 {
                    0 => Some(data),
                    1 => {
                        expanded = expand(data);
                        expanded.as_ref().map(|strip| strip.as_slice())
                    }
                    _ => None,
                };
                if let Some(bytes) = bytes.filter(|b| self.tiles.len() + b.len() <= MAX_DATA) {
                    self.tiles.extend_from_slice(bytes);
                    self.status |= UNPROCESSED;
                    true
                } else {
                    false
                }
            }
            (2, 0, &[copies, feed, palette, density]) if self.ready => {
                let sheet = (copies != 0 && !self.tiles.is_empty())
                    .then(|| Sheet::decode(&self.tiles, feed, palette, density));
                let units = match &sheet {
                    Some(s) => s.height() as u32 / 16 + u32::from(feed >> 4),
                    None => 0,
                } + u32::from(feed & 15);
                self.job = Some(Job {
                    sheet,
                    copies: copies.max(1),
                    units: units.max(1),
                    elapsed: 0,
                    stopping: false,
                });
                self.status = FULL | BUSY;
                true
            }
            (1 | 2 | 4 | 8 | 15, _, _) => p.command == 8 && p.flags == 0 && p.data.is_empty(),
            _ => true, // Unrecognized packet types are ignored.
        };
        if ok {
            previous
        } else {
            self.status |= PACKET_ERROR;
            self.status
        }
    }

    fn advance_job(&mut self, dots: u32, hz: u32) {
        let Some(job) = &mut self.job else { return };
        // Estimate 180 ms per 16-dot strip or feed. Actual motor speed varies
        // with the paper, batteries and image. Keep fractional time in dots
        // × 1000 so repeated instruction-sized advances never lose time.
        let strip = u64::from(hz) * 180;
        let period = u64::from(job.units) * strip;
        let before = job.elapsed;
        job.elapsed += u64::from(dots) * 1000;
        if job.stopping && job.elapsed / strip > before / strip {
            self.job = None;
            self.status = FULL;
            return;
        }
        while job.elapsed >= period {
            job.elapsed -= period;
            job.copies -= 1;
            if let Some(sheet) = &job.sheet {
                (self.output)(sheet.clone());
            }
            if job.copies == 0 {
                self.job = None;
                self.status = FULL;
                return;
            }
        }
    }
}

impl LinkPort for Printer {
    fn transfer(&mut self, byte: u8) -> u8 {
        self.silence = 0;
        match self.packet.push(byte) {
            Phase::Device => 0x81,
            Phase::Status => self.finish_packet(),
            _ => 0,
        }
    }

    fn advance_time(&mut self, dots: u32, clock_hz: u32) {
        if clock_hz == 0 || dots == 0 {
            return;
        }
        if self.job.is_some() {
            self.advance_job(dots, clock_hz);
        }
        // Section 2 allows a 5 ms inter-byte pause and 117 ms between
        // packets. Account for the byte itself (about 1 ms at 8192 Hz).
        if self.packet.phase != Phase::Magic
            || self.status != 0
            || self.ready
            || !self.tiles.is_empty()
        {
            self.silence = self.silence.saturating_add(u64::from(dots) * 1000);
            if self.silence > u64::from(clock_hz) * 6 {
                self.packet.phase = Phase::Magic;
            }
            if self.job.is_none() && self.silence > u64::from(clock_hz) * 118 {
                self.initialize();
            }
        }
    }

    fn try_external_transfer(&mut self, _byte: u8) -> Option<u8> {
        // Only the console can supply SCK.
        None
    }

    fn requires_instruction_polling(&self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests;
