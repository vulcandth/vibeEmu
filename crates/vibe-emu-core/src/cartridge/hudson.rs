//! Hudson controllers. HuC1 selects IR instead of disabling RAM. HuC-3
//! adds a mailbox and a battery-backed 4-bit controller.
//! See [HuC1](https://gbdev.io/pandocs/HuC1.html),
//! [HuC-3](https://gbdev.io/pandocs/HuC3.html) and the
//! [tone generator tests](https://gbdev.gg8.se/forums/viewtopic.php?id=744).

use super::{RTC_CYCLES_PER_SECOND, rtc_cycles};

const MINUTE: u32 = RTC_CYCLES_PER_SECOND * 60;
const DAY: u64 = 1440;
const PERIOD: u64 = DAY * 4096;
const NOW: usize = 0x10;
const EVENT: usize = 0x58;

#[derive(Debug)]
pub(super) struct Banks {
    pub(super) rom: u8,
    pub(super) ram: u8,
    pub(super) mode: u8,
    pub(super) led: bool,
}

state_fields!(Banks {
    rom,
    ram,
    mode,
    led
});

impl Default for Banks {
    fn default() -> Self {
        Self {
            rom: 1,
            ram: 0,
            mode: 0,
            led: false,
        }
    }
}

impl Banks {
    pub(super) fn select(&mut self, addr: u16, value: u8, rom_mask: u8) {
        match addr {
            0..=0x1fff => self.mode = value & 15,
            0x2000..=0x3fff => self.rom = value & rom_mask,
            0x4000..=0x5fff => self.ram = value & 3,
            0xa000..=0xbfff if self.mode == 0xe => self.led = value & 1 != 0,
            _ => {}
        }
    }
}

/// A non-destructive reading of the HuC-3 cartridge clock.
/// The day counter wraps after 4095. The event time uses the same units.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct HuC3Clock {
    /// Day number, starting at zero.
    pub days: u16,
    /// Minutes since midnight.
    pub minutes: u16,
    /// Nominal 4,194,304 Hz ticks since the last minute boundary.
    pub subminute_ticks: u32,
    /// Day stored in the event registers.
    pub event_days: u16,
    /// Minute of the scheduled event.
    pub event_minutes: u16,
    /// Bit zero of register $5F.
    pub event_enabled: bool,
}

#[derive(Debug, Clone)]
pub(super) struct Clock {
    pub(super) cells: [u8; 256],
    pub(super) ticks: u32,
    pub(super) remainder: u32,
}

state_fields!(Clock {
    cells,
    ticks,
    remainder
});

impl Default for Clock {
    fn default() -> Self {
        let mut cells = [0; 256];
        cells[0x16] = 1;
        Self {
            cells,
            ticks: 0,
            remainder: 0,
        }
    }
}

impl Clock {
    pub(super) fn snapshot(&self) -> HuC3Clock {
        HuC3Clock {
            days: self.number(NOW + 3),
            minutes: self.number(NOW),
            subminute_ticks: self.ticks,
            event_days: self.number(EVENT + 3),
            event_minutes: self.number(EVENT),
            event_enabled: self.cells[0x5f] & 1 != 0,
        }
    }

    fn number(&self, at: usize) -> u16 {
        u16::from(self.cells[at])
            | u16::from(self.cells[at + 1]) << 4
            | u16::from(self.cells[at + 2]) << 8
    }

    fn put(&mut self, at: usize, value: u16) {
        for i in 0..3 {
            self.cells[at + i] = (value >> (4 * i)) as u8 & 15;
        }
    }

    fn minutes(&self, at: usize) -> u64 {
        u64::from(self.number(at + 3)) * DAY + u64::from(self.number(at))
    }

    fn set_minutes(&mut self, at: usize, minutes: u64) {
        self.put(at, (minutes % DAY) as u16);
        self.put(at + 3, (minutes / DAY) as u16);
    }

    fn apply_time(&mut self) {
        // A manual time change moves the event by the same delta, even
        // across day 4095. Normal clock ticks leave the event alone.
        let delta = (self.minutes(0) + PERIOD - self.minutes(NOW) % PERIOD) % PERIOD;
        self.set_minutes(EVENT, self.minutes(EVENT) + delta);
        self.cells.copy_within(0..7, NOW);
        self.ticks = 0;
        self.remainder = 0;
    }

    pub(super) fn restore_counters(
        &mut self,
        minutes: u16,
        days: u16,
        event_minutes: u16,
        event_days: u16,
        enabled: u8,
    ) {
        self.put(NOW, minutes);
        self.put(NOW + 3, days);
        self.put(EVENT, event_minutes);
        self.put(EVENT + 3, event_days);
        self.cells[0x5f] = enabled;
    }

    pub(super) fn step(&mut self, dots: u32, clock_hz: u32) {
        let ticks = rtc_cycles(dots, clock_hz, &mut self.remainder);
        self.advance(ticks);
    }

    pub(super) fn advance(&mut self, ticks: u64) {
        let remaining = u64::from(MINUTE - self.ticks);
        if ticks < remaining {
            self.ticks += ticks as u32;
            return;
        }
        let extra = ticks - remaining;
        self.ticks = (extra % u64::from(MINUTE)) as u32;
        self.set_minutes(NOW, self.minutes(NOW) + 1 + extra / u64::from(MINUTE));
    }

    pub(super) fn valid(&self, clock_hz: u32) -> bool {
        self.ticks < MINUTE && self.remainder < clock_hz && self.cells.iter().all(|&n| n <= 15)
    }
}

#[derive(Debug, Default)]
pub(super) struct HuC3 {
    pub(super) banks: Banks,
    pub(super) clock: Clock,
    address: u8,
    mailbox: u8,
    response: u8,
    tone_armed: bool,
    pub(super) tone: Option<u8>,
}

state_fields!(HuC3 {
    banks,
    clock,
    address,
    mailbox,
    response,
    tone_armed,
    tone
});

impl HuC3 {
    pub(super) fn reset(&mut self) {
        *self = Self {
            clock: std::mem::take(&mut self.clock),
            ..Self::default()
        };
    }

    pub(super) fn valid(&self, clock_hz: u32) -> bool {
        self.clock.valid(clock_hz)
            && self.banks.mode < 16
            && self.banks.ram < 4
            && self.banks.rom < 128
            && self.mailbox < 128
            && self.response < 16
            && self.tone.is_none_or(|t| t < 4)
    }

    pub(super) fn read_io(&self, bus: u8, light: bool) -> u8 {
        // D7 is not connected. Commands complete synchronously by the
        // next bus access, so the low semaphore bit always reads ready.
        let value = match self.banks.mode {
            0x0c => (self.mailbox & 0x70) | self.response,
            0x0d => (self.mailbox & 0x7c) | 1,
            0x0e => 0x40 | u8::from(light),
            _ => return bus,
        };
        (bus & 0x80) | value
    }

    pub(super) fn write(&mut self, addr: u16, value: u8) {
        if (0xa000..=0xbfff).contains(&addr) {
            match self.banks.mode {
                0x0b => self.mailbox = value & 0x7f,
                0x0d if value & 1 == 0 => self.execute(),
                _ => self.banks.select(addr, value, 0x7f),
            }
        } else {
            self.banks.select(addr, value, 0x7f);
        }
    }

    fn execute(&mut self) {
        let arg = self.mailbox & 15;
        match self.mailbox >> 4 {
            1 => {
                self.response = self.clock.cells[usize::from(self.address)];
                self.address = self.address.wrapping_add(1);
            }
            3 => {
                self.clock.cells[usize::from(self.address)] = arg;
                self.address = self.address.wrapping_add(1);
            }
            4 => self.address = self.address & 0xf0 | arg,
            5 => self.address = self.address & 0x0f | (arg << 4),
            6 => match arg {
                0 => self.clock.cells.copy_within(NOW..NOW + 7, 0),
                1 => self.clock.apply_time(),
                2 => self.response = 1,
                0x0e if self.clock.cells[0x27] == 1 => {
                    self.tone_armed = !self.tone_armed;
                    if !self.tone_armed {
                        self.tone = Some(self.clock.cells[0x26] & 3);
                    }
                }
                _ => {}
            },
            _ => {}
        }
    }
}
