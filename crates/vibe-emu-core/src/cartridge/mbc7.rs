//! [MBC7](https://gbdev.io/pandocs/MBC7.html) exposes Microwire pins
//! at $Ax8x. See the [EEPROM datasheet](https://ww1.microchip.com/downloads/en/DeviceDoc/21712C.pdf).

use super::{RTC_CYCLES_PER_SECOND, rtc_cycles};

pub(super) const CENTER: u16 = 0x81d0;
const CS: u8 = 0x80;
const CLK: u8 = 0x40;
const DI: u8 = 2;
// Model a typical 4 ms self-timed programming cycle, independent of CPU speed.
const BUSY: u32 = RTC_CYCLES_PER_SECOND / 250;

#[derive(Debug)]
pub(super) struct Mbc7 {
    pub(super) rom: u8,
    primary: bool,
    secondary: bool,
    armed: bool,
    sample: [u16; 2],
    pins: u8,
    output: bool,
    writable: bool,
    transfer: Transfer,
    busy: u32,
    remainder: u32,
}

state_fields!(Mbc7 {
    rom,
    primary,
    secondary,
    armed,
    sample,
    pins,
    output,
    writable,
    transfer,
    busy,
    remainder
});

impl Default for Mbc7 {
    fn default() -> Self {
        Self {
            rom: 1,
            primary: false,
            secondary: false,
            armed: false,
            sample: [0x8000; 2],
            pins: 0,
            output: true,
            writable: false,
            transfer: Transfer::Start,
            busy: 0,
            remainder: 0,
        }
    }
}

#[derive(Debug, Clone, Copy)]
enum Transfer {
    Start,
    Command {
        bits: u8,
        data: u16,
    },
    Read {
        address: u8,
        bit: u8,
    },
    Write {
        address: Option<u8>,
        bits: u8,
        data: u16,
    },
    Commit {
        address: Option<u8>,
        data: u16,
    },
    Done,
}

state_enum!(Transfer { Start, Done } records {
    Command { bits, data },
    Read { address, bit },
    Write { address, bits, data },
    Commit { address, data },
});

impl Mbc7 {
    pub(super) fn valid(&self, clock_hz: u32) -> bool {
        self.rom <= 127
            && self.pins & !(CS | CLK | DI) == 0
            && self.busy <= BUSY
            && self.remainder < clock_hz
            && match self.transfer {
                Transfer::Command { bits, data } => bits < 10 && data < 1 << bits,
                Transfer::Read { bit, .. } => bit < 16,
                Transfer::Write { bits, data, .. } => bits < 16 && data < 1 << bits,
                _ => true,
            }
    }

    pub(super) fn enabled(&self) -> bool {
        self.primary && self.secondary
    }

    pub(super) fn step(&mut self, dots: u32, clock_hz: u32) {
        if self.busy != 0 {
            let elapsed = rtc_cycles(dots, clock_hz, &mut self.remainder);
            self.busy = self
                .busy
                .saturating_sub(elapsed.min(u64::from(self.busy)) as u32);
            if self.busy == 0 {
                self.output = true;
            }
        }
    }

    pub(super) fn read(&self, addr: u16) -> u8 {
        if !self.enabled() || addr >= 0xb000 {
            return 0xff;
        }
        match addr & 0xf0 {
            0x20 => self.sample[0] as u8,
            0x30 => (self.sample[0] >> 8) as u8,
            0x40 => self.sample[1] as u8,
            0x50 => (self.sample[1] >> 8) as u8,
            0x60 => 0,
            0x80 => self.pins | u8::from(self.output),
            _ => 0xff,
        }
    }

    pub(super) fn write(&mut self, addr: u16, value: u8, eeprom: &mut [u8], tilt: [u16; 2]) {
        match addr {
            0..=0x1fff => self.primary = value & 15 == 10,
            0x2000..=0x3fff => self.rom = value & 0x7f,
            0x4000..=0x5fff => self.secondary = value == 0x40,
            0xa000..=0xafff if self.enabled() => match (addr & 0xf0, value) {
                (0, 0x55) => {
                    self.sample = [0x8000; 2];
                    self.armed = true;
                }
                (0x10, 0xaa) if self.armed => {
                    self.sample = tilt;
                    self.armed = false;
                }
                (0x80, _) => self.set_pins(value, eeprom),
                _ => {}
            },
            _ => {}
        }
    }

    fn set_pins(&mut self, value: u8, eeprom: &mut [u8]) {
        let old = self.pins;
        self.pins = value & (CS | CLK | DI);
        if value & CS == 0 {
            // CS falling commits complete writes. Dropping it early aborts.
            if let Transfer::Commit { address, data } = self.transfer
                && self.writable
            {
                // Like SameBoy .sav files, consecutive EEPROM words are
                // little endian on disk even though the wire is MSB first.
                let words = eeprom.as_chunks_mut::<2>().0;
                if let Some(address) = address {
                    words[usize::from(address) % words.len()] = data.to_le_bytes();
                } else {
                    words.fill(data.to_le_bytes());
                }
                self.busy = BUSY;
                self.remainder = 0;
            }
            self.transfer = Transfer::Start;
            self.output = true;
        } else if self.busy != 0 {
            self.output = false;
        } else if old & CLK == 0 && value & CLK != 0 {
            self.clock(u16::from(value & DI != 0), eeprom);
        }
    }

    fn clock(&mut self, input: u16, eeprom: &[u8]) {
        use Transfer::*;
        self.transfer = match self.transfer {
            Start if input == 1 => Command { bits: 0, data: 0 },
            Command { bits, data } => {
                let data = data << 1 | input;
                if bits == 9 {
                    self.decode(data)
                } else {
                    Command {
                        bits: bits + 1,
                        data,
                    }
                }
            }
            Read { address, bit } => {
                let words = eeprom.as_chunks::<2>().0;
                let word = u16::from_le_bytes(words[usize::from(address) % words.len()]);
                self.output = word & (0x8000 >> bit) != 0;
                // Sequential reads wrap around at the last physical word.
                if bit == 15 {
                    Read {
                        address: address.wrapping_add(1),
                        bit: 0,
                    }
                } else {
                    Read {
                        address,
                        bit: bit + 1,
                    }
                }
            }
            Write {
                address,
                bits,
                data,
            } => {
                let data = data << 1 | input;
                if bits == 15 {
                    Commit { address, data }
                } else {
                    Write {
                        address,
                        bits: bits + 1,
                        data,
                    }
                }
            }
            other => other,
        };
    }

    fn decode(&mut self, command: u16) -> Transfer {
        use Transfer::*;
        let address = command as u8;
        match command >> 8 {
            0 => match address >> 6 {
                1 => Write {
                    address: None,
                    bits: 0,
                    data: 0,
                },
                2 => Commit {
                    address: None,
                    data: 0xffff,
                },
                select => {
                    self.writable = select == 3;
                    Done
                }
            },
            1 => Write {
                address: Some(address),
                bits: 0,
                data: 0,
            },
            2 => {
                self.output = false; // Dummy zero, before the first data clock.
                Read { address, bit: 0 }
            }
            _ => Commit {
                address: Some(address),
                data: 0xffff,
            },
        }
    }
}
