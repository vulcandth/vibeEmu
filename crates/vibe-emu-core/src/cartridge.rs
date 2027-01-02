mod battery;
mod diagnostics;
mod hudson;
mod mbc6;
mod mbc7;
mod multicart;
mod rumble;

pub use hudson::HuC3Clock;
use hudson::{Banks, HuC3};
use mbc6::Mbc6;
pub use mbc6::Mbc6Mapping;
use mbc7::Mbc7;
use multicart::{M161, Mmm01};

use std::{
    cell::Cell,
    io,
    path::PathBuf,
    time::{Duration, SystemTime},
};

/// Failure to load a ROM using the checked constructor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CartridgeError {
    /// The image ends before the standard cartridge header is complete.
    ShortHeader(usize),
    /// The mapper named in the cartridge header is unsupported.
    UnsupportedMapper(u8),
    /// The TPP1 SRAM size byte at $0152 is outside the range 0 through 9.
    InvalidTpp1RamSize(u8),
}
impl std::fmt::Display for CartridgeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ShortHeader(len) => write!(f, "ROM has {len} bytes; the header requires 336"),
            Self::UnsupportedMapper(kind) => write!(f, "unsupported cartridge mapper {kind:#04x}"),
            Self::InvalidTpp1RamSize(size) => {
                write!(f, "invalid TPP1 SRAM size code {size:#04x} at $0152")
            }
        }
    }
}
impl std::error::Error for CartridgeError {}

/// Host-managed RAM and clock buffers. For a portable file use [`Cartridge::export_sav`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BatteryImage {
    /// Battery storage in the layout of [`Cartridge::ram`].
    pub ram: Vec<u8>,
    /// Clock data. Native exports retain subsecond progress.
    pub rtc: Option<Vec<u8>>,
}

/// How to account for time a battery image or checkpoint spent outside the emulator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BatteryClock {
    /// Restore the saved clock without adding offline time.
    Emulated,
    /// Add elapsed wall time between the stored timestamp and this instant.
    CatchUpTo(SystemTime),
}

/// Original 1.0 debugger classification. For a complete classification,
/// use [`Cartridge::mapper_kind`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MbcType {
    /// Direct ROM mapping with optional unbanked RAM.
    NoMbc,
    /// MBC1 mapper.
    Mbc1,
    /// MBC2 mapper (also includes built-in RAM).
    Mbc2,
    /// MBC3 mapper (may include RTC).
    Mbc3,
    /// MBC3 variant selected for ROMs over 2 MiB or RAM over 32 KiB.
    Mbc30,
    /// MBC5 mapper.
    Mbc5,
    /// TPP1 mapper.
    Tpp1,
    /// Header byte for unrecognized or subsequently added controllers.
    Unknown(u8),
}

/// Controller selected by the loader, including multicart detection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum MapperKind {
    /// Direct ROM mapping with optional unbanked RAM.
    NoMbc,
    /// MBC1 mapper.
    Mbc1,
    /// MBC2 mapper (also includes built-in RAM).
    Mbc2,
    /// MBC3 mapper (may include RTC).
    Mbc3,
    /// MBC3 variant selected for ROMs over 2 MiB or RAM over 32 KiB.
    Mbc30,
    /// MBC5 mapper.
    Mbc5,
    /// TPP1 mapper.
    Tpp1,
    /// Split ROM, flash and SRAM windows.
    Mbc6,
    /// Tilt sensor and serial EEPROM.
    Mbc7,
    /// Multicart with a menu and configurable MBC1 banking.
    Mmm01,
    /// Mani single-switch multicart.
    M161,
    /// Hudson RAM and infrared controller.
    HuC1,
    /// Hudson controller with a clock and infrared.
    HuC3,
    /// Unrecognized mapper type byte.
    Unknown(u8),
}

impl MapperKind {
    /// Size in bytes of a ROM bank at this CPU address. The bank numbers
    /// returned by [`crate::debug::Inspector::rom_mapping`] use these units.
    /// MBC6 has two 8 KiB windows above its fixed 16 KiB window.
    pub const fn rom_bank_size(self, address: u16) -> usize {
        if matches!(self, Self::Mbc6) && address >= 0x4000 {
            0x2000
        } else {
            0x4000
        }
    }
}

state_enum!(MapperKind { NoMbc, Mbc1, Mbc2, Mbc3, Mbc30, Mbc5, Tpp1, Mbc6, Mbc7, Mmm01, M161, HuC1, HuC3 } values { Unknown });

/// Observable cartridge clock at the current instruction boundary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RtcSnapshot {
    /// MBC3 or MBC30 day-based clock.
    Mbc3 {
        /// Current counter values.
        live: RtcRegisters,
        /// Last latched values, when a latch has occurred.
        latched: Option<RtcRegisters>,
        /// Elapsed nominal 4,194,304 Hz ticks within the current cartridge second.
        /// Its length is 4,194,304 plus [`Cartridge::mbc3_rtc_divisor_offset`].
        subsecond_ticks: u32,
    },
    /// TPP1 week-based clock.
    Tpp1 {
        /// Live register bytes in RTCW, RTCDH, RTCM, RTCS order. RTCDH stores
        /// the weekday in bits 7–5 and the hour in bits 4–0.
        live: [u8; 4],
        /// TPP1's separate latched window in the same order.
        latched: [u8; 4],
        /// The clock is advancing.
        running: bool,
        /// Sticky week-counter overflow.
        overflow: bool,
        /// Elapsed 4,194,304 Hz RTC ticks within the current second.
        subsecond_ticks: u32,
    },
}

/// Game image, memory bank controller, RAM and optional clock.
///
/// Use [`Self::from_file`] to read an adjacent battery save automatically,
/// or [`Self::try_from_bytes`] and [`Self::import_sav`] for host-managed
/// storage. Insert the cartridge with [`crate::GameBoy::with_cartridge`].
#[derive(Debug)]
pub struct Cartridge {
    /// Raw ROM data.
    pub(crate) rom: Vec<u8>,
    /// Cartridge RAM (battery-backed save RAM).
    pub(crate) ram: Vec<u8>,
    /// The MBC type parsed from the cartridge header.
    pub(crate) mbc: MapperKind,
    /// Whether this cartridge declares CGB compatibility.
    pub(crate) cgb: bool,
    /// Game title extracted from the cartridge header.
    pub(crate) title: String,
    cart_type: u8,
    save_path: Option<PathBuf>,
    mbc_state: MbcState,
    cart_bus: Cell<u8>,
    // Invalidated by mapper writes; length checking also covers direct mutation
    // of the ROM buffer during state restoration. Offsets cache mapping, never ROM bytes or pointers.
    rom_mapping_len: usize,
    rom_windows: Option<[usize; 2]>,
    // Host controls are keyed to this cartridge, never part of the snapshot.
    pub(crate) cheats: crate::cheats::Cheats,
    tilt: [u16; 2],
    infrared: bool,
    rumble: rumble::Rumble,
}

// Version-1 snapshots omit ROM bytes and filesystem paths. Only the validated
// machine loader may turn these untrusted mapper registers into a cartridge.
state_fields!(Cartridge {
    ram, mbc, cgb, title, cart_type, mbc_state, cart_bus,
} skip {
    rom: Vec::new(), save_path: None, rom_mapping_len: 0, rom_windows: None,
    cheats: Default::default(), tilt: [mbc7::CENTER; 2], infrared: false, rumble: Default::default(),
});

#[derive(Debug)]
enum MbcState {
    NoMbc,
    Mbc6(Box<Mbc6>),
    Mbc7(Mbc7),
    Mmm01(Mmm01),
    M161(M161),
    HuC1(Banks),
    HuC3(Box<HuC3>),
    Mbc1 {
        rom_bank: u8,
        ram_bank: u8,
        mode: u8,
        ram_enable: bool,
        multicart: bool,
    },
    Mbc2 {
        rom_bank: u8,
        ram_enable: bool,
    },
    Mbc3 {
        rom_bank: u8,
        ram_bank: u8,
        ram_enable: bool,
        rtc: Option<Mbc3Rtc>,
    },
    Mbc30 {
        rom_bank: u8,
        ram_bank: u8,
        ram_enable: bool,
        rtc: Option<Mbc3Rtc>,
    },
    Mbc5 {
        rom_bank: u16,
        ram_bank: u8,
        ram_enable: bool,
    },
    Tpp1 {
        mr0: u8,
        mr1: u8,
        mr2: u8,
        mapping: Tpp1Mapping,
        rumble_speed: u8,
        has_rumble: bool,
        has_multi_rumble: bool,
        has_battery: bool,
        rtc: Option<Tpp1Rtc>,
    },
    Unknown,
}

state_enum!(MbcState { NoMbc, Unknown } values { Mbc6, Mbc7, Mmm01, M161, HuC1, HuC3 } records {
    Mbc1 { rom_bank, ram_bank, mode, ram_enable, multicart },
    Mbc2 { rom_bank, ram_enable },
    Mbc3 { rom_bank, ram_bank, ram_enable, rtc = default },
    Mbc30 { rom_bank, ram_bank, ram_enable, rtc = default },
    Mbc5 { rom_bank, ram_bank, ram_enable },
    Tpp1 {
        mr0, mr1, mr2, mapping, rumble_speed, has_rumble, has_multi_rumble, has_battery,
        rtc = default,
    },
});

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tpp1Mapping {
    ControlRegisters,
    SramReadOnly,
    SramReadWrite,
    RtcLatched,
}

state_enum!(Tpp1Mapping {
    ControlRegisters,
    SramReadOnly,
    SramReadWrite,
    RtcLatched
});

/// Raw live or latched register values of an MBC3-family clock.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RtcRegisters {
    /// Six-bit seconds register. Software may write values above 59.
    pub seconds: u8,
    /// Six-bit minutes register.
    pub minutes: u8,
    /// Five-bit hours register.
    pub hours: u8,
    /// Nine-bit day counter.
    pub days: u16,
    /// Clock advancement is paused.
    pub halt: bool,
    /// Sticky day-counter overflow flag.
    pub carry: bool,
}

state_fields!(RtcRegisters {
    seconds,
    minutes,
    hours,
    days,
    halt,
    carry
});

#[derive(Debug, Clone)]
struct Mbc3Rtc {
    regs: RtcRegisters,
    latched: RtcRegisters,
    latched_active: bool,
    last_update: SystemTime,
    divisor_offset: i32,
    subsecond_cycles: u32,
    dot_remainder: u32,
}

state_fields!(Mbc3Rtc {
    regs, latched, latched_active, divisor_offset = default, subsecond_cycles,
    dot_remainder = default,
} skip { last_update: SystemTime::now() });

const RTC_CYCLES_PER_SECOND: u32 = 4_194_304;

// Keep the file format in 4 MHz ticks and carry fractional ticks between SGB dots.
fn rtc_cycles(dots: u32, clock_hz: u32, remainder: &mut u32) -> u64 {
    if clock_hz == RTC_CYCLES_PER_SECOND {
        return u64::from(dots);
    }
    let numerator = u64::from(dots) * u64::from(RTC_CYCLES_PER_SECOND) + u64::from(*remainder);
    *remainder = (numerator % u64::from(clock_hz)) as u32;
    numerator / u64::from(clock_hz)
}

fn elapsed_rtc_cycles(elapsed: Duration) -> u64 {
    // Even Duration::MAX in nanoseconds times the clock rate fits in u128.
    let cycles = elapsed.as_nanos() * u128::from(RTC_CYCLES_PER_SECOND) / 1_000_000_000;
    cycles.min(u128::from(u64::MAX)) as u64
}

impl RtcRegisters {
    fn control_byte(&self) -> u8 {
        let mut out = ((self.days >> 8) as u8) & 0x01;
        if self.halt {
            out |= 0x40;
        }
        if self.carry {
            out |= 0x80;
        }
        out
    }
}

impl Mbc3Rtc {
    fn new(now: SystemTime) -> Self {
        let regs = RtcRegisters::default();
        Self {
            regs,
            latched: regs,
            latched_active: false,
            last_update: now,
            divisor_offset: 0,
            subsecond_cycles: 0,
            dot_remainder: 0,
        }
    }

    fn divisor(&self) -> u32 {
        // Construction and save-state validation require a positive divisor.
        RTC_CYCLES_PER_SECOND.wrapping_add_signed(self.divisor_offset)
    }

    fn latch(&mut self) {
        self.latched = self.regs;
        self.latched_active = true;
    }

    fn read_register(&self, reg: u8) -> u8 {
        let regs = if self.latched_active {
            &self.latched
        } else {
            &self.regs
        };

        match reg {
            0x08 => regs.seconds & 0x3F,
            0x09 => regs.minutes & 0x3F,
            0x0A => regs.hours & 0x1F,
            0x0B => (regs.days & 0x00FF) as u8,
            0x0C => regs.control_byte(),
            _ => 0xFF,
        }
    }

    fn read_latched(&self, reg: u8) -> u8 {
        self.read_register(reg)
    }

    fn write_register(&mut self, reg: u8, value: u8) {
        match reg {
            0x08 => {
                self.regs.seconds = value & 0x3F;
                self.subsecond_cycles = 0;
                self.dot_remainder = 0;
            }
            0x09 => {
                self.regs.minutes = value & 0x3F;
            }
            0x0A => {
                self.regs.hours = value & 0x1F;
            }
            0x0B => {
                self.regs.days = (self.regs.days & 0x0100) | value as u16;
            }
            0x0C => {
                self.regs.days = (self.regs.days & 0x00FF) | (((value & 0x01) as u16) << 8);
                self.regs.halt = value & 0x40 != 0;
                self.regs.carry = value & 0x80 != 0;
            }
            _ => {}
        }
    }

    fn step(&mut self, dots: u32, clock_hz: u32) {
        if self.regs.halt {
            return;
        }

        let cycles = rtc_cycles(dots, clock_hz, &mut self.dot_remainder);
        self.add_cycles(cycles);
    }

    fn sync_wall(&mut self, now: SystemTime) {
        let elapsed = now.duration_since(self.last_update).unwrap_or_default();
        self.last_update = now;
        self.advance_elapsed(elapsed);
    }

    fn advance_elapsed(&mut self, elapsed: Duration) {
        if !self.regs.halt {
            self.add_cycles(elapsed_rtc_cycles(elapsed));
        }
    }

    fn add_cycles(&mut self, cycles: u64) {
        let divisor = u64::from(self.divisor());
        // Most steps only add a few dots. Avoid a division until a second rolls over.
        if cycles < divisor - u64::from(self.subsecond_cycles) {
            self.subsecond_cycles += cycles as u32;
            return;
        }
        let remaining = cycles - (divisor - u64::from(self.subsecond_cycles));
        self.subsecond_cycles = (remaining % divisor) as u32;
        self.advance_seconds(1 + remaining / divisor);
    }

    fn advance_seconds(&mut self, mut seconds: u64) {
        while seconds > 0 {
            // A fast calibrated oscillator can accumulate many days during offline
            // catch-up. Whole days preserve the time of day once the registers are
            // in range. Software-written out-of-range registers use the normal cascade.
            if seconds >= 86_400
                && self.regs.hours < 24
                && self.regs.minutes < 60
                && self.regs.seconds < 60
            {
                let days = u64::from(self.regs.days) + seconds / 86_400;
                self.regs.days = (days & 511) as u16;
                self.regs.carry |= days >= 512;
                seconds %= 86_400;
            }
            let until_minute_tick = self.seconds_until_minute_tick();
            if seconds < until_minute_tick {
                self.regs.seconds = ((self.regs.seconds as u64 + seconds) & 0x3F) as u8;
                return;
            }

            seconds -= until_minute_tick;
            self.regs.seconds = 0;
            self.minute_tick();
        }
    }

    fn seconds_until_minute_tick(&self) -> u64 {
        let sec = self.regs.seconds as u64;
        if sec <= 59 {
            60 - sec
        } else {
            (63 - sec + 1) + 60
        }
    }

    fn minute_tick(&mut self) {
        let overflow = self.regs.minutes == 59;
        self.regs.minutes = ((self.regs.minutes as u16 + 1) & 0x3F) as u8;
        if overflow {
            self.regs.minutes = 0;
            self.hour_tick();
        }
    }

    fn hour_tick(&mut self) {
        let overflow = self.regs.hours == 23;
        self.regs.hours = ((self.regs.hours as u16 + 1) & 0x1F) as u8;
        if overflow {
            self.regs.hours = 0;
            self.day_tick();
        }
    }

    fn day_tick(&mut self) {
        if self.regs.days >= 0x01FF {
            self.regs.days = 0;
            self.regs.carry = true;
        } else {
            self.regs.days = (self.regs.days + 1) & 0x01FF;
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct Tpp1RtcRegisters {
    rtcw: u8,
    rtcdh: u8,
    rtcm: u8,
    rtcs: u8,
}

state_fields!(Tpp1RtcRegisters {
    rtcw,
    rtcdh,
    rtcm,
    rtcs
});

#[derive(Debug, Clone)]
struct Tpp1Rtc {
    regs: Tpp1RtcRegisters,
    latched: Tpp1RtcRegisters,
    running: bool,
    overflow: bool,
    last_update: SystemTime,
    subsecond_cycles: u32,
    dot_remainder: u32,
}

state_fields!(Tpp1Rtc {
    regs, latched, running, overflow, subsecond_cycles, dot_remainder = default,
} skip { last_update: SystemTime::now() });

impl Tpp1RtcRegisters {
    fn seconds(&self) -> u8 {
        self.rtcs & 0x3F
    }

    fn minutes(&self) -> u8 {
        self.rtcm & 0x3F
    }

    fn hours(&self) -> u8 {
        self.rtcdh & 0x1F
    }

    fn day_of_week(&self) -> u8 {
        (self.rtcdh >> 5) & 0x07
    }
}

impl Tpp1Rtc {
    fn new(now: SystemTime) -> Self {
        Self {
            regs: Tpp1RtcRegisters::default(),
            latched: Tpp1RtcRegisters::default(),
            running: false,
            overflow: false,
            last_update: now,
            subsecond_cycles: 0,
            dot_remainder: 0,
        }
    }

    fn latch(&mut self) {
        self.latched = self.regs;
    }

    fn set_from_latch(&mut self) {
        self.regs = self.latched;
        self.subsecond_cycles = 0;
        self.dot_remainder = 0;
    }

    fn read_latched(&self, addr: u16) -> u8 {
        match addr & 0x03 {
            0 => self.latched.rtcw,
            1 => self.latched.rtcdh,
            2 => self.latched.rtcm,
            _ => self.latched.rtcs,
        }
    }

    fn write_latched(&mut self, addr: u16, val: u8) {
        match addr & 0x03 {
            0 => self.latched.rtcw = val,
            1 => self.latched.rtcdh = val,
            2 => self.latched.rtcm = val,
            _ => self.latched.rtcs = val,
        }
    }

    fn mr4_bits(&self) -> u8 {
        let mut bits = 0u8;
        if self.running {
            bits |= 0x04;
        }
        if self.overflow {
            bits |= 0x08;
        }
        bits
    }

    fn step(&mut self, dots: u32, clock_hz: u32) {
        if !self.running {
            return;
        }
        let cycles = rtc_cycles(dots, clock_hz, &mut self.dot_remainder);
        self.add_cycles(cycles);
    }

    fn sync_wall(&mut self, now: SystemTime) {
        let elapsed = now.duration_since(self.last_update).unwrap_or_default();
        self.last_update = now;
        self.advance_elapsed(elapsed);
    }

    fn advance_elapsed(&mut self, elapsed: Duration) {
        if self.running {
            self.add_cycles(elapsed_rtc_cycles(elapsed));
        }
    }

    fn add_cycles(&mut self, cycles: u64) {
        let mut seconds = cycles / RTC_CYCLES_PER_SECOND as u64;
        let rem = (cycles % RTC_CYCLES_PER_SECOND as u64) as u32;

        let mut sub = self.subsecond_cycles + rem;
        if sub >= RTC_CYCLES_PER_SECOND {
            sub -= RTC_CYCLES_PER_SECOND;
            seconds += 1;
        }
        self.subsecond_cycles = sub;

        if seconds > 0 {
            self.advance_seconds(seconds);
        }
    }

    fn advance_seconds(&mut self, mut seconds: u64) {
        const WEEK: u64 = 7 * 24 * 60 * 60;
        while seconds > 0 {
            // Once any out-of-range writes have cascaded through the counters,
            // full weeks change only the week byte and its sticky overflow bit.
            if seconds >= WEEK
                && self.regs.rtcs < 60
                && self.regs.rtcm < 60
                && self.regs.hours() < 24
                && self.regs.day_of_week() < 7
            {
                let weeks = u64::from(self.regs.rtcw) + seconds / WEEK;
                self.regs.rtcw = weeks as u8;
                self.overflow |= weeks > 0xff;
                seconds %= WEEK;
            }
            let current_sec = self.regs.seconds();
            let until_next = if current_sec < 60 {
                (60 - current_sec) as u64
            } else {
                1
            };

            if seconds < until_next {
                self.regs.rtcs = ((current_sec as u64 + seconds) & 0x3F) as u8;
                return;
            }

            seconds -= until_next;
            self.regs.rtcs = 0;
            self.minute_tick();
        }
    }

    fn minute_tick(&mut self) {
        let min = self.regs.minutes();
        if min >= 59 {
            self.regs.rtcm = 0;
            self.hour_tick();
        } else {
            self.regs.rtcm = min + 1;
        }
    }

    fn hour_tick(&mut self) {
        let hour = self.regs.hours();
        let dow = self.regs.day_of_week();
        if hour >= 23 {
            self.regs.rtcdh = dow << 5;
            self.day_tick();
        } else {
            self.regs.rtcdh = (dow << 5) | (hour + 1);
        }
    }

    fn day_tick(&mut self) {
        let dow = self.regs.day_of_week();
        let hour = self.regs.hours();
        if dow >= 6 {
            self.regs.rtcdh = hour;
            self.week_tick();
        } else {
            self.regs.rtcdh = ((dow + 1) << 5) | hour;
        }
    }

    fn week_tick(&mut self) {
        if self.regs.rtcw == 0xFF {
            self.regs.rtcw = 0;
            self.overflow = true;
        } else {
            self.regs.rtcw += 1;
        }
    }
}

impl Cartridge {
    pub(crate) fn inherit_save_path(&mut self, current: &Self) {
        self.save_path.clone_from(&current.save_path);
        self.tilt = current.tilt;
        self.infrared = current.infrared;
    }
    pub(crate) fn validate_state(&mut self, current: &Self, model: crate::hardware::Model) -> bool {
        // Older states included a synthetic timer for MBC3+RAM+BATTERY.
        if self.cart_type == 0x13
            && let MbcState::Mbc3 { rtc, .. } | MbcState::Mbc30 { rtc, .. } = &mut self.mbc_state
        {
            *rtc = None;
        }
        let registers_valid = match &self.mbc_state {
            MbcState::Mbc6(m) => m.valid() && self.ram.len() == mbc6::STORAGE,
            MbcState::Mbc7(m) => m.valid(model.clock_hz()) && matches!(self.ram.len(), 256 | 512),
            MbcState::HuC3(m) => m.valid(model.clock_hz()),
            MbcState::M161(m) => m.valid(),
            MbcState::Mmm01(m) => {
                m.valid()
                    && matches!(&current.mbc_state,
                MbcState::Mmm01(c) if c.menu_first == m.menu_first)
            }
            MbcState::HuC1(m) => m.mode < 16 && m.rom < 64 && m.ram < 4,
            MbcState::Mbc3 { rtc, .. } | MbcState::Mbc30 { rtc, .. } => {
                rtc.as_ref().is_none_or(|r| {
                    r.divisor_offset > -(RTC_CYCLES_PER_SECOND as i32)
                        && r.dot_remainder < model.clock_hz()
                        && r.subsecond_cycles < r.divisor()
                        && r.regs.days < 512
                        && r.latched.days < 512
                })
            }
            MbcState::Tpp1 { rtc, .. } => rtc.as_ref().is_none_or(|r| {
                r.dot_remainder < model.clock_hz() && r.subsecond_cycles < RTC_CYCLES_PER_SECOND
            }),
            _ => true,
        };
        self.mbc == current.mbc
            && self.cart_type == current.cart_type
            && self.cgb == current.cgb
            && self.ram.len() == current.ram.len()
            && std::mem::discriminant(&self.mbc_state) == std::mem::discriminant(&current.mbc_state)
            && self.has_rtc() == current.has_rtc()
            && registers_valid
    }
}

impl Cartridge {
    fn bus_read(cart_bus: &Cell<u8>, value: u8) -> u8 {
        cart_bus.set(value);
        value
    }

    fn bus_write(cart_bus: &Cell<u8>, value: u8) {
        cart_bus.set(value);
    }

    #[cfg(test)]
    fn open_bus(cart_bus: &Cell<u8>) -> u8 {
        cart_bus.get()
    }

    #[cfg(test)]
    /// Returns the currently selected ROM bank for the $4000-$7FFF window.
    ///
    /// This is intended for UI/debugger tooling; core emulation should not rely
    /// on this for correctness.
    pub(crate) fn current_rom_bank(&self) -> u16 {
        match &self.mbc_state {
            MbcState::NoMbc => 1,
            MbcState::Mbc1 { rom_bank, .. } => (*rom_bank).into(),
            MbcState::Mbc2 { rom_bank, .. } => (*rom_bank).into(),
            MbcState::Mbc3 { rom_bank, .. } => (*rom_bank).into(),
            MbcState::Mbc30 { rom_bank, .. } => (*rom_bank).into(),
            MbcState::Mbc5 { rom_bank, .. } => *rom_bank,
            MbcState::Tpp1 { mr0, mr1, .. } => ((*mr1 as u16) << 8) | *mr0 as u16,
            MbcState::Unknown => 1,
            _ => self.mapped_rom_bank(0x4000).unwrap_or_default(),
        }
    }

    /// Returns the currently selected external RAM bank (if the mapper supports banking).
    ///
    /// This is intended for UI/debugger tooling.
    pub(crate) fn current_ram_bank(&self) -> u8 {
        match &self.mbc_state {
            MbcState::NoMbc => 0,
            MbcState::Mbc1 { ram_bank, .. } => *ram_bank,
            MbcState::Mbc2 { .. } => 0,
            MbcState::Mbc3 { ram_bank, .. } => *ram_bank,
            MbcState::Mbc30 { ram_bank, .. } => *ram_bank,
            // Keep the raw four-bit latch in snapshots. Rumble cartridges
            // connect its high bit to the motor instead of SRAM address A16.
            MbcState::Mbc5 { ram_bank, .. } if self.has_rumble() => *ram_bank & 7,
            MbcState::Mbc5 { ram_bank, .. } => *ram_bank,
            MbcState::Tpp1 { mr2, .. } => *mr2,
            MbcState::Mbc6(m) => m.ram_bank(0xa000),
            MbcState::Mmm01(m) => m.ram_bank(),
            MbcState::HuC1(m) => m.ram,
            MbcState::HuC3(m) => m.banks.ram,
            MbcState::Mbc7(_) | MbcState::M161(_) | MbcState::Unknown => 0,
        }
    }

    /// Returns whether external RAM / RTC is currently enabled for the $A000-$BFFF window.
    ///
    /// This is intended for UI/debugger tooling.
    pub(crate) fn ram_enabled(&self) -> bool {
        match &self.mbc_state {
            MbcState::NoMbc => true,
            MbcState::Mbc1 { ram_enable, .. } => *ram_enable,
            MbcState::Mbc2 { ram_enable, .. } => *ram_enable,
            MbcState::Mbc3 { ram_enable, .. } => *ram_enable,
            MbcState::Mbc30 { ram_enable, .. } => *ram_enable,
            MbcState::Mbc5 { ram_enable, .. } => *ram_enable,
            MbcState::Tpp1 { mapping, .. } => matches!(
                mapping,
                Tpp1Mapping::SramReadOnly | Tpp1Mapping::SramReadWrite
            ),
            MbcState::Mbc6(m) => m.ram_enabled,
            MbcState::Mbc7(m) => m.enabled(),
            MbcState::Mmm01(m) => m.ram_enabled(),
            MbcState::HuC1(m) => m.mode != 0xe,
            MbcState::HuC3(m) => matches!(m.banks.mode, 0 | 0xa),
            MbcState::M161(_) | MbcState::Unknown => false,
        }
    }

    #[cfg(test)]
    /// Advance a cartridge clock by ticks of the nominal 4,194,304 Hz clock.
    pub(crate) fn step_rtc(&mut self, ticks: u16) {
        self.step_rtc_dots(u32::from(ticks), RTC_CYCLES_PER_SECOND);
    }

    pub(crate) fn step_rtc_dots(&mut self, dots: u32, clock_hz: u32) {
        // The MMU flushes this clock before each mapper write.
        if let Some(level) = self.motor_level() {
            self.rumble.step(dots, level);
        }
        match &mut self.mbc_state {
            MbcState::Mbc3 { rtc: Some(rtc), .. } | MbcState::Mbc30 { rtc: Some(rtc), .. } => {
                rtc.step(dots, clock_hz)
            }
            MbcState::Tpp1 { rtc: Some(rtc), .. } => rtc.step(dots, clock_hz),
            MbcState::Mbc7(m) => m.step(dots, clock_hz),
            MbcState::HuC3(m) => m.clock.step(dots, clock_hz),
            _ => {}
        }
    }

    /// Load a cartridge from raw bytes and pre-allocate `ram_size` bytes of RAM.
    ///
    /// Overrides header-sized RAM for synthetic ROMs. MBC6 and MBC7 keep
    /// their fixed storage layout.
    ///
    /// # Examples
    ///
    /// ```
    /// use vibe_emu_core::cartridge::Cartridge;
    ///
    /// let rom = vec![0u8; 0x8000];
    /// let cart = Cartridge::from_bytes_with_ram(rom, 8192);
    /// assert_eq!(cart.ram().len(), 8192);
    /// ```
    pub fn from_bytes_with_ram(data: Vec<u8>, ram_size: usize) -> Self {
        let mut c = Self::from_bytes(data);
        if !matches!(c.mbc, MapperKind::Mbc6 | MapperKind::Mbc7) {
            c.ram = vec![0; ram_size];
        }
        c
    }

    /// Load a complete cartridge header and supported mapper. Homebrew images
    /// may have nonstandard logo/checksum bytes and partial final banks.
    ///
    /// # Errors
    /// Reports a truncated header, unsupported mapper, or invalid TPP1 RAM size.
    pub fn try_from_bytes(data: Vec<u8>) -> Result<Self, CartridgeError> {
        if data.len() < 0x150 {
            return Err(CartridgeError::ShortHeader(data.len()));
        }
        let header = Header::parse(&data);
        match header.mbc_type() {
            MapperKind::Unknown(kind) => return Err(CartridgeError::UnsupportedMapper(kind)),
            MapperKind::Tpp1 => {
                header.tpp1_ram_size()?;
            }
            _ => {}
        }
        Ok(Self::from_bytes(data))
    }

    /// Permissive constructor for synthetic, truncated and experimental images.
    /// Short headers and unknown mappers use the unbanked fallback. Invalid
    /// TPP1 size codes select no SRAM. Use [`Self::try_from_bytes`] to report
    /// these header errors to the caller.
    ///
    /// # Examples
    ///
    /// ```
    /// use vibe_emu_core::cartridge::Cartridge;
    ///
    /// // A 32 KiB image filled with zeros selects an unbanked cartridge.
    /// let rom = vec![0u8; 0x8000];
    /// let cart = Cartridge::from_bytes(rom);
    /// assert!(!cart.supports_cgb()); // no CGB flag set in header
    /// ```
    pub fn from_bytes(data: Vec<u8>) -> Self {
        let header = Header::parse(&data);
        let ram_size = header.ram_size();

        let cart_type = header.cart_type();
        let has_rtc = header.has_rtc();
        let mbc = header.mbc_type();
        let cgb = header.cgb_supported();
        let title = header.title();
        let now = SystemTime::now();

        let mbc_state = match mbc {
            MapperKind::NoMbc => MbcState::NoMbc,
            MapperKind::Mbc6 => MbcState::Mbc6(Box::default()),
            MapperKind::Mbc7 => MbcState::Mbc7(Mbc7::default()),
            MapperKind::M161 => MbcState::M161(M161::default()),
            MapperKind::Mmm01 => MbcState::Mmm01(Mmm01::new(header.data.len() == data.len())),
            MapperKind::HuC1 => MbcState::HuC1(Banks::default()),
            MapperKind::HuC3 => MbcState::HuC3(Box::default()),
            MapperKind::Mbc1 => MbcState::Mbc1 {
                rom_bank: 1,
                ram_bank: 0,
                mode: 0,
                ram_enable: false,
                multicart: detect_mbc1_multicart(&data),
            },
            MapperKind::Mbc2 => MbcState::Mbc2 {
                rom_bank: 1,
                ram_enable: false,
            },
            MapperKind::Mbc3 => MbcState::Mbc3 {
                rom_bank: 1,
                ram_bank: 0,
                ram_enable: false,
                rtc: has_rtc.then(|| Mbc3Rtc::new(now)),
            },
            MapperKind::Mbc30 => MbcState::Mbc30 {
                rom_bank: 1,
                ram_bank: 0,
                ram_enable: false,
                rtc: has_rtc.then(|| Mbc3Rtc::new(now)),
            },
            MapperKind::Mbc5 => MbcState::Mbc5 {
                rom_bank: 1,
                ram_bank: 0,
                ram_enable: false,
            },
            MapperKind::Tpp1 => {
                let features = header.tpp1_features();
                MbcState::Tpp1 {
                    mr0: 1,
                    mr1: 0,
                    mr2: 0,
                    mapping: Tpp1Mapping::ControlRegisters,
                    rumble_speed: 0,
                    has_rumble: features & 0x01 != 0,
                    has_multi_rumble: features & 0x02 != 0,
                    has_battery: features & 0x08 != 0,
                    rtc: has_rtc.then(|| Tpp1Rtc::new(now)),
                }
            }
            // Fallback: treat unsupported mappers as ROM-only so homebrew/test
            // harnesses (and some misheadered dumps) still run.
            MapperKind::Unknown(_) => MbcState::NoMbc,
        };

        Self {
            rom: data,
            // Many titles assume powered-on cart RAM reads as $FF.
            ram: vec![0xFF; ram_size],
            mbc,
            cgb,
            title,
            cart_type,
            save_path: None,
            mbc_state,
            cart_bus: Cell::new(0xFF),
            rom_mapping_len: usize::MAX,
            rom_windows: None,
            cheats: Default::default(),
            tilt: [mbc7::CENTER; 2],
            infrared: false,
            rumble: Default::default(),
        }
    }

    /// Reset mapper control pins and bank registers while keeping cartridge storage.
    pub(crate) fn power_cycle(&mut self) {
        match &mut self.mbc_state {
            MbcState::Mbc1 {
                rom_bank,
                ram_bank,
                mode,
                ram_enable,
                ..
            } => {
                *rom_bank = 1;
                *ram_bank = 0;
                *mode = 0;
                *ram_enable = false;
            }
            MbcState::Mbc2 {
                rom_bank,
                ram_enable,
            } => {
                *rom_bank = 1;
                *ram_enable = false;
            }
            MbcState::Mbc3 {
                rom_bank,
                ram_bank,
                ram_enable,
                rtc,
            }
            | MbcState::Mbc30 {
                rom_bank,
                ram_bank,
                ram_enable,
                rtc,
            } => {
                *rom_bank = 1;
                *ram_bank = 0;
                *ram_enable = false;
                if let Some(rtc) = rtc {
                    rtc.latched_active = false;
                }
            }
            MbcState::Mbc5 {
                rom_bank,
                ram_bank,
                ram_enable,
            } => {
                *rom_bank = 1;
                *ram_bank = 0;
                *ram_enable = false;
            }
            MbcState::Tpp1 {
                mr0,
                mr1,
                mr2,
                mapping,
                rumble_speed,
                ..
            } => {
                *mr0 = 1;
                *mr1 = 0;
                *mr2 = 0;
                *mapping = Tpp1Mapping::ControlRegisters;
                *rumble_speed = 0;
            }
            MbcState::Mbc6(m) => **m = Mbc6::default(),
            MbcState::Mbc7(m) => *m = Mbc7::default(),
            MbcState::Mmm01(m) => *m = Mmm01::new(m.menu_first),
            MbcState::M161(m) => *m = M161::default(),
            MbcState::HuC1(m) => *m = Banks::default(),
            MbcState::HuC3(m) => m.reset(),
            MbcState::NoMbc | MbcState::Unknown => {}
        }
        self.cart_bus.set(0xff);
        self.rom_mapping_len = usize::MAX;
        self.rom_windows = None;
    }

    // Mapper changes are infrequent relative to fetches. Keep modulo and the
    // mapper dispatch out of the ROM read path, including on ARM without IDIV.
    #[cold]
    fn refresh_rom_mapping(&mut self) {
        self.rom_windows = self.rom_bank_offsets();
        self.rom_mapping_len = self.rom.len();
    }

    fn rom_bank_offsets(&self) -> Option<[usize; 2]> {
        let count = (self.rom.len() / 0x4000).max(1);
        let mut lower = 0;
        let upper = match &self.mbc_state {
            MbcState::NoMbc => 1, // Direct 32 KiB mapping, even for partial ROMs.
            MbcState::Mbc1 {
                rom_bank,
                ram_bank,
                mode,
                multicart,
                ..
            } => {
                let high = ((*ram_bank as usize) & 3) << if *multicart { 4 } else { 5 };
                if *mode != 0 {
                    lower = high % count;
                }
                let raw = *rom_bank as usize & 0x1F;
                let bank = if *multicart {
                    let low = if raw == 0 { 1 } else { raw & 0x0F };
                    high | low
                } else {
                    high | if raw == 0 { 1 } else { raw }
                };
                bank % count
            }
            MbcState::Mbc2 { rom_bank, .. } => ((*rom_bank & 0x0F).max(1) as usize) % count,
            MbcState::Mbc3 { rom_bank, .. } | MbcState::Mbc30 { rom_bank, .. } => {
                let bank = *rom_bank as usize % count;
                if bank == 0 && count > 1 { 1 } else { bank }
            }
            MbcState::Mbc5 { rom_bank, .. } => *rom_bank as usize % count,
            MbcState::Mmm01(m) => {
                let [lo, hi] = m.banks(count);
                lower = lo;
                hi
            }
            MbcState::M161(m) => {
                let [lo, hi] = m.banks();
                lower = lo % count;
                hi % count
            }
            MbcState::Mbc7(m) => usize::from(m.rom) % count,
            MbcState::HuC1(m) => usize::from(m.rom) % count,
            MbcState::HuC3(m) => usize::from(m.banks.rom) % count,
            // The two 8 KiB pages can independently address flash.
            MbcState::Mbc6(_) => return None,
            MbcState::Tpp1 { mr0, mr1, .. } => (((*mr1 as usize) << 8) | *mr0 as usize) % count,
            MbcState::Unknown => return None,
        };
        Some([lower * 0x4000, upper * 0x4000])
    }

    fn rom_offset(&self, addr: u16) -> Option<usize> {
        if addr >= 0x8000 {
            return None;
        }
        let offset = if let MbcState::Mbc6(m) = &self.mbc_state {
            m.rom_offset(addr, self.rom.len())?
        } else {
            let base = self.rom_bank_offsets()?[usize::from(addr >> 14)];
            base + usize::from(addr & 0x3fff)
        };
        (offset < self.rom.len()).then_some(offset)
    }

    pub(crate) fn mapped_rom_bank(&self, addr: u16) -> Option<u16> {
        let offset = self.rom_offset(addr)?;
        let size = self.mbc.rom_bank_size(addr);
        Some((offset / size) as u16)
    }

    /// Patch the currently mapped ROM byte in memory, without mapper writes or
    /// filesystem access. Returns the previous byte, or `None` for unmapped ROM.
    /// Both MBC1 windows and wrapped bank numbers use the same mapping as fetches.
    pub(crate) fn debug_patch_rom(&mut self, addr: u16, value: u8) -> Option<u8> {
        let offset = self.rom_offset(addr)?;
        let byte = self.rom.get_mut(offset)?;
        Some(std::mem::replace(byte, value))
    }

    #[cfg(test)]
    /// Read a byte from the cartridge bus, updating the open-bus latch.
    pub(crate) fn read(&mut self, addr: u16) -> u8 {
        let open_bus = Self::open_bus(&self.cart_bus);
        self.read_with_open_bus(addr, open_bus)
    }

    /// Inspect the current mapping without driving the cartridge data bus.
    pub(crate) fn peek_with_open_bus(&self, addr: u16, open_bus: u8) -> u8 {
        if addr < 0x8000 {
            if let MbcState::Mbc6(m) = &self.mbc_state
                && addr >= 0x4000
                && m.rom_offset(addr, self.rom.len()).is_none()
            {
                return m.read_flash(addr, &self.ram);
            }
            return self
                .rom_offset(addr)
                .map_or(0xff, |offset| self.cheats.read(addr, self.rom[offset]));
        }
        self.read_external(addr, open_bus, &Cell::new(open_bus))
    }

    /// Read a ROM-window address, preserving mapping refresh and bus latching.
    /// Callers must exclude cartridge RAM and registers.
    #[inline(always)]
    pub(crate) fn read_rom(&mut self, addr: u16) -> u8 {
        debug_assert!(addr < 0x8000);
        if self.rom_mapping_len != self.rom.len() {
            self.refresh_rom_mapping();
        }
        match self.rom_windows {
            Some(windows) => {
                let offset = windows[(addr >> 14) as usize] + (addr as usize & 0x3FFF);
                let byte = self
                    .rom
                    .get(offset)
                    .map_or(0xff, |&raw| self.cheats.read(addr, raw));
                Self::bus_read(&self.cart_bus, byte)
            }
            None if matches!(self.mbc_state, MbcState::Mbc6(_)) => {
                let value = self.peek_with_open_bus(addr, 0xff);
                Self::bus_read(&self.cart_bus, value)
            }
            None => 0xFF,
        }
    }

    /// Read a byte from the cartridge bus using a caller-supplied open-bus value.
    pub(crate) fn read_with_open_bus(&mut self, addr: u16, open_bus: u8) -> u8 {
        if addr < 0x8000 {
            return self.read_rom(addr);
        }
        self.read_external(addr, open_bus, &self.cart_bus)
    }

    fn read_external(&self, addr: u16, open_bus: u8, cart_bus: &Cell<u8>) -> u8 {
        match (&self.mbc_state, addr) {
            (MbcState::Mbc6(m), 0xa000..=0xbfff) => {
                Self::bus_read(cart_bus, m.read_ram(addr, &self.ram))
            }
            (MbcState::Mbc7(m), 0xa000..=0xbfff) => Self::bus_read(cart_bus, m.read(addr)),
            (MbcState::Mmm01(m), 0xa000..=0xbfff) if !m.ram_enabled() => open_bus,
            (MbcState::HuC1(m), 0xa000..=0xbfff) if m.mode == 0xe => {
                Self::bus_read(cart_bus, 0xc0 | u8::from(self.infrared))
            }
            (MbcState::HuC3(m), 0xa000..=0xbfff) if !matches!(m.banks.mode, 0 | 0xa) => {
                Self::bus_read(cart_bus, m.read_io(open_bus, self.infrared))
            }
            (
                MbcState::NoMbc | MbcState::Mmm01(_) | MbcState::HuC1(_) | MbcState::HuC3(_),
                0xA000..=0xBFFF,
            ) => Self::bus_read(cart_bus, self.read_sram(addr, 0xff)),
            (MbcState::Mbc2 { ram_enable, .. }, 0xA000..=0xBFFF) => {
                if !*ram_enable {
                    0xFF
                } else {
                    // MBC2 has 512x4-bit internal RAM, mirrored across 0xA000-0xBFFF.
                    let idx = (addr as usize - 0xA000) & 0x01FF;
                    let nibble = self.ram.get(idx).copied().unwrap_or(0x0F) & 0x0F;
                    Self::bus_read(cart_bus, 0xF0 | nibble)
                }
            }
            (
                MbcState::Mbc1 { ram_enable, .. } | MbcState::Mbc5 { ram_enable, .. },
                0xA000..=0xBFFF,
            ) => {
                if *ram_enable {
                    Self::bus_read(cart_bus, self.read_sram(addr, 0xff))
                } else {
                    0xff
                }
            }
            (
                MbcState::Mbc3 {
                    ram_enable: true,
                    ram_bank: 0..=3,
                    ..
                }
                | MbcState::Mbc30 {
                    ram_enable: true,
                    ram_bank: 0..=7,
                    ..
                },
                0xA000..=0xBFFF,
            ) => Self::bus_read(cart_bus, self.read_sram(addr, open_bus)),
            (
                MbcState::Mbc3 {
                    ram_enable: true,
                    ram_bank: reg @ 8..=12,
                    rtc: Some(rtc),
                    ..
                }
                | MbcState::Mbc30 {
                    ram_enable: true,
                    ram_bank: reg @ 8..=12,
                    rtc: Some(rtc),
                    ..
                },
                0xA000..=0xBFFF,
            ) => Self::bus_read(cart_bus, rtc.read_latched(*reg)),
            (MbcState::Mbc3 { .. } | MbcState::Mbc30 { .. }, 0xA000..=0xBFFF) => {
                Self::bus_read(cart_bus, 0xff)
            }
            (
                MbcState::Tpp1 {
                    mapping,
                    mr0,
                    mr1,
                    mr2,
                    rumble_speed,
                    rtc,
                    ..
                },
                0xA000..=0xBFFF,
            ) => match mapping {
                Tpp1Mapping::ControlRegisters => {
                    let val = match addr & 0x03 {
                        0 => *mr0,
                        1 => *mr1,
                        2 => *mr2,
                        _ => {
                            let mut mr4 = 0xF0;
                            mr4 |= *rumble_speed & 0x03;
                            if let Some(rtc) = rtc.as_ref() {
                                mr4 |= rtc.mr4_bits();
                            }
                            mr4
                        }
                    };
                    Self::bus_read(cart_bus, val)
                }
                Tpp1Mapping::SramReadOnly | Tpp1Mapping::SramReadWrite => {
                    Self::bus_read(cart_bus, self.read_sram(addr, 0xff))
                }
                Tpp1Mapping::RtcLatched => {
                    if let Some(rtc) = rtc.as_ref() {
                        Self::bus_read(cart_bus, rtc.read_latched(addr))
                    } else {
                        Self::bus_read(cart_bus, 0xFF)
                    }
                }
            },
            _ => 0xFF,
        }
    }

    #[cfg(test)]
    fn read_rom_reference(&mut self, addr: u16) -> u8 {
        let rom_bank_count = (self.rom.len() / 0x4000).max(1);
        let cart_bus = &self.cart_bus;
        match (&mut self.mbc_state, addr) {
            (MbcState::NoMbc, 0x0000..=0x7FFF) => Self::bus_read(
                cart_bus,
                self.rom.get(addr as usize).copied().unwrap_or(0xFF),
            ),
            (MbcState::Mbc2 { .. }, 0x0000..=0x3FFF) => Self::bus_read(
                cart_bus,
                self.rom.get(addr as usize).copied().unwrap_or(0xFF),
            ),
            (MbcState::Mbc2 { rom_bank, .. }, 0x4000..=0x7FFF) => {
                let mut bank = (*rom_bank & 0x0F) as usize;
                if bank == 0 {
                    bank = 1;
                }
                bank %= rom_bank_count;
                let offset = bank * 0x4000 + (addr as usize - 0x4000);
                Self::bus_read(cart_bus, self.rom.get(offset).copied().unwrap_or(0xFF))
            }
            (
                MbcState::Mbc1 {
                    ram_bank,
                    mode,
                    multicart,
                    ..
                },
                0x0000..=0x3FFF,
            ) => {
                let bank = if *mode == 0 {
                    0
                } else if *multicart {
                    (((*ram_bank as usize) & 0x03) << 4) % rom_bank_count
                } else {
                    (((*ram_bank as usize) & 0x03) << 5) % rom_bank_count
                };
                let offset = bank * 0x4000 + addr as usize;
                Self::bus_read(cart_bus, self.rom.get(offset).copied().unwrap_or(0xFF))
            }
            (
                MbcState::Mbc1 {
                    rom_bank,
                    ram_bank,
                    mode: _,
                    multicart,
                    ..
                },
                0x4000..=0x7FFF,
            ) => {
                let bank = if *multicart {
                    let high = ((*ram_bank as usize) & 0x03) << 4;
                    let raw = *rom_bank as usize & 0x1F;
                    let low4 = raw & 0x0F;
                    let bit4 = (raw & 0x10) != 0;
                    let low = if low4 == 0 && !bit4 { 1 } else { low4 };
                    (high | low) % rom_bank_count
                } else {
                    let high = ((*ram_bank as usize) & 0x03) << 5;
                    let mut bank = high | (*rom_bank as usize & 0x1F);
                    if bank & 0x1F == 0 {
                        bank += 1;
                    }
                    bank % rom_bank_count
                };
                let offset = bank * 0x4000 + (addr as usize - 0x4000);
                Self::bus_read(cart_bus, self.rom.get(offset).copied().unwrap_or(0xFF))
            }
            (MbcState::Mbc3 { .. }, 0x0000..=0x3FFF)
            | (MbcState::Mbc30 { .. }, 0x0000..=0x3FFF) => Self::bus_read(
                cart_bus,
                self.rom.get(addr as usize).copied().unwrap_or(0xFF),
            ),
            (MbcState::Mbc3 { rom_bank, .. }, 0x4000..=0x7FFF)
            | (MbcState::Mbc30 { rom_bank, .. }, 0x4000..=0x7FFF) => {
                let mut bank = (*rom_bank as usize) % rom_bank_count;
                if bank == 0 && rom_bank_count > 1 {
                    bank = 1;
                }
                let offset = bank * 0x4000 + (addr as usize - 0x4000);
                Self::bus_read(cart_bus, self.rom.get(offset).copied().unwrap_or(0xFF))
            }
            (MbcState::Mbc5 { .. }, 0x0000..=0x3FFF) => Self::bus_read(
                cart_bus,
                self.rom.get(addr as usize).copied().unwrap_or(0xFF),
            ),
            (MbcState::Mbc5 { rom_bank, .. }, 0x4000..=0x7FFF) => {
                let bank = (*rom_bank as usize) % rom_bank_count;
                let offset = bank * 0x4000 + (addr as usize - 0x4000);
                Self::bus_read(cart_bus, self.rom.get(offset).copied().unwrap_or(0xFF))
            }
            (MbcState::Tpp1 { .. }, 0x0000..=0x3FFF) => Self::bus_read(
                cart_bus,
                self.rom.get(addr as usize).copied().unwrap_or(0xFF),
            ),
            (MbcState::Tpp1 { mr0, mr1, .. }, 0x4000..=0x7FFF) => {
                let bank = ((*mr1 as usize) << 8) | *mr0 as usize;
                let bank = bank % rom_bank_count;
                let offset = bank * 0x4000 + (addr as usize - 0x4000);
                Self::bus_read(cart_bus, self.rom.get(offset).copied().unwrap_or(0xFF))
            }

            _ => 0xFF,
        }
    }

    /// Write a byte to the cartridge bus (MBC register or RAM write).
    pub(crate) fn write(&mut self, addr: u16, val: u8) {
        if matches!(addr, 0x0000..=0x7FFF | 0xA000..=0xBFFF) {
            Self::bus_write(&self.cart_bus, val);
        }
        self.write_mapped(addr, val);
    }

    /// Apply mapper semantics without driving the cartridge data bus.
    pub(crate) fn write_mapped(&mut self, addr: u16, val: u8) {
        if addr < 0x8000 {
            self.rom_mapping_len = usize::MAX;
        }
        match (&mut self.mbc_state, addr) {
            (MbcState::Mbc6(m), _) => m.write(addr, val, &mut self.ram),
            (MbcState::Mbc7(m), _) => m.write(addr, val, &mut self.ram, self.tilt),
            (MbcState::M161(m), 0..=0x7fff) => m.select(val),
            (MbcState::Mmm01(m), 0..=0x7fff) => m.write(addr, val),
            (MbcState::Mmm01(m), 0xa000..=0xbfff) if !m.ram_enabled() => {}
            (MbcState::HuC1(m), _) if addr < 0x8000 || m.mode == 0xe => m.select(addr, val, 0x3f),
            (MbcState::HuC3(m), _) if addr < 0x8000 || m.banks.mode != 0xa => m.write(addr, val),
            (
                MbcState::NoMbc
                | MbcState::Mmm01(_)
                | MbcState::HuC1(_)
                | MbcState::HuC3(_)
                | MbcState::Mbc1 {
                    ram_enable: true, ..
                }
                | MbcState::Mbc3 {
                    ram_enable: true,
                    ram_bank: 0..=3,
                    ..
                }
                | MbcState::Mbc30 {
                    ram_enable: true,
                    ram_bank: 0..=7,
                    ..
                }
                | MbcState::Mbc5 {
                    ram_enable: true, ..
                }
                | MbcState::Tpp1 {
                    mapping: Tpp1Mapping::SramReadWrite,
                    ..
                },
                0xA000..=0xBFFF,
            ) => {
                let idx = self.ram_index(addr);
                if let Some(b) = self.ram.get_mut(idx) {
                    *b = val;
                }
            }
            (
                MbcState::Mbc2 {
                    rom_bank,
                    ram_enable,
                },
                0x0000..=0x3FFF,
            ) => {
                // MBC2 uses address bit 8 to select between RAMG and ROMB across the
                // entire 0x0000-0x3FFF range:
                // - bit8=0: RAM enable (RAMG)
                // - bit8=1: ROM bank select (ROMB)
                if (addr & 0x0100) == 0 {
                    *ram_enable = val & 0x0F == 0x0A;
                } else {
                    *rom_bank = val & 0x0F;
                    if *rom_bank == 0 {
                        *rom_bank = 1;
                    }
                }
            }
            (MbcState::Mbc2 { ram_enable, .. }, 0xA000..=0xBFFF) => {
                if *ram_enable {
                    let idx = (addr as usize - 0xA000) & 0x01FF;
                    if let Some(b) = self.ram.get_mut(idx) {
                        *b = val & 0x0F;
                    }
                }
            }
            (MbcState::Mbc1 { ram_enable, .. }, 0x0000..=0x1FFF) => {
                *ram_enable = val & 0x0F == 0x0A;
            }
            (MbcState::Mbc1 { rom_bank, .. }, 0x2000..=0x3FFF) => {
                *rom_bank = val & 0x1F;
                if *rom_bank == 0 {
                    *rom_bank = 1;
                }
            }
            (MbcState::Mbc1 { ram_bank, .. }, 0x4000..=0x5FFF) => {
                *ram_bank = val & 0x03;
            }
            (MbcState::Mbc1 { mode, .. }, 0x6000..=0x7FFF) => {
                *mode = val & 0x01;
            }
            (MbcState::Mbc3 { ram_enable, .. }, 0x0000..=0x1FFF)
            | (MbcState::Mbc30 { ram_enable, .. }, 0x0000..=0x1FFF) => {
                *ram_enable = val & 0x0F == 0x0A;
            }
            (MbcState::Mbc3 { rom_bank, .. }, 0x2000..=0x3FFF) => {
                *rom_bank = val & 0x7F;
                if *rom_bank == 0 {
                    *rom_bank = 1;
                }
            }
            (MbcState::Mbc30 { rom_bank, .. }, 0x2000..=0x3FFF) => {
                *rom_bank = val;
                if *rom_bank == 0 {
                    *rom_bank = 1;
                }
            }
            (
                MbcState::Mbc3 { ram_bank, .. } | MbcState::Mbc30 { ram_bank, .. },
                0x4000..=0x5FFF,
            ) => {
                *ram_bank = val & 0x0F;
            }
            // Latch on any write to $6000-$7FFF.
            (
                MbcState::Mbc3 { rtc: Some(rtc), .. } | MbcState::Mbc30 { rtc: Some(rtc), .. },
                0x6000..=0x7FFF,
            ) => rtc.latch(),
            (
                MbcState::Mbc3 {
                    ram_enable: true,
                    ram_bank: reg @ 8..=12,
                    rtc: Some(rtc),
                    ..
                }
                | MbcState::Mbc30 {
                    ram_enable: true,
                    ram_bank: reg @ 8..=12,
                    rtc: Some(rtc),
                    ..
                },
                0xA000..=0xBFFF,
            ) => rtc.write_register(*reg, val),
            (MbcState::Mbc5 { ram_enable, .. }, 0x0000..=0x1FFF) => {
                // This mapper expects the enable value to be exactly $0A.
                *ram_enable = val == 0x0A;
            }
            (MbcState::Mbc5 { rom_bank, .. }, 0x2000..=0x2FFF) => {
                *rom_bank = (*rom_bank & 0x100) | val as u16;
            }
            (MbcState::Mbc5 { rom_bank, .. }, 0x3000..=0x3FFF) => {
                *rom_bank = (*rom_bank & 0xFF) | (((val & 0x01) as u16) << 8);
            }
            (MbcState::Mbc5 { ram_bank, .. }, 0x4000..=0x5FFF) => {
                *ram_bank = val & 0x0F;
            }
            (
                MbcState::Tpp1 {
                    mr0,
                    mr1,
                    mr2,
                    mapping,
                    rumble_speed,
                    has_rumble,
                    has_multi_rumble,
                    rtc,
                    ..
                },
                0x0000..=0x3FFF,
            ) => match addr & 0x03 {
                0 => *mr0 = val,
                1 => *mr1 = val,
                2 => *mr2 = val,
                _ => match val {
                    0x00 => *mapping = Tpp1Mapping::ControlRegisters,
                    0x02 => *mapping = Tpp1Mapping::SramReadOnly,
                    0x03 => *mapping = Tpp1Mapping::SramReadWrite,
                    0x05 => *mapping = Tpp1Mapping::RtcLatched,
                    0x10 => {
                        if let Some(rtc) = rtc.as_mut() {
                            rtc.latch();
                        }
                    }
                    0x11 => {
                        if let Some(rtc) = rtc.as_mut() {
                            rtc.set_from_latch();
                        }
                    }
                    0x14 => {
                        if let Some(rtc) = rtc.as_mut() {
                            rtc.overflow = false;
                        }
                    }
                    0x18 => {
                        if let Some(rtc) = rtc.as_mut() {
                            rtc.running = false;
                        }
                    }
                    0x19 => {
                        if let Some(rtc) = rtc.as_mut() {
                            rtc.running = true;
                        }
                    }
                    0x20 => *rumble_speed = 0,
                    0x21..=0x23 => {
                        if !*has_rumble {
                            *rumble_speed = 0;
                        } else if !*has_multi_rumble {
                            *rumble_speed = 1;
                        } else {
                            *rumble_speed = val - 0x20;
                        }
                    }
                    _ => {}
                },
            },
            (
                MbcState::Tpp1 {
                    mapping: Tpp1Mapping::RtcLatched,
                    rtc: Some(rtc),
                    ..
                },
                0xA000..=0xBFFF,
            ) => rtc.write_latched(addr, val),
            _ => {}
        }
    }

    // GameShark can select a bank and enable RAM temporarily. Access the
    // backing bytes directly so we never disturb the mapper, RTC or bus.
    pub(crate) fn write_cheat_ram(&mut self, addr: u16, bank: Option<u8>, value: u8) {
        match &self.mbc_state {
            MbcState::Mbc6(m) => {
                let bank = bank.unwrap_or_else(|| m.ram_bank(addr));
                if bank < 8 {
                    self.ram[usize::from(bank) * 0x1000 + usize::from(addr & 0xfff)] = value;
                }
                return;
            }
            MbcState::Mbc7(_) | MbcState::M161(_) => return,
            MbcState::HuC1(m) if bank.is_none() && m.mode == 0xe => return,
            MbcState::HuC3(m) if bank.is_none() && !matches!(m.banks.mode, 0 | 0xa) => return,
            _ => {}
        }
        if matches!(self.mbc_state, MbcState::Mbc2 { .. }) {
            if bank.unwrap_or(0) == 0
                && let Some(byte) = self.ram.get_mut(usize::from(addr & 0x1ff))
            {
                *byte = value & 0x0f;
            }
            return;
        }
        let index = if let Some(bank) = bank {
            // Never fold a non-existent explicit bank onto a player's bank 0.
            let start = usize::from(bank) * 0x2000;
            if start >= self.ram.len() {
                return;
            }
            start + usize::from(addr & 0x1fff) % (self.ram.len() - start).min(0x2000)
        } else {
            match self.mbc_state {
                MbcState::Mbc3 { ram_bank: 4.., .. }
                | MbcState::Mbc30 { ram_bank: 8.., .. }
                | MbcState::Tpp1 {
                    mapping: Tpp1Mapping::ControlRegisters | Tpp1Mapping::RtcLatched,
                    ..
                }
                | MbcState::Unknown => return,
                _ => self.ram_index(addr),
            }
        };
        if let Some(byte) = self.ram.get_mut(index) {
            *byte = value;
        }
    }

    fn read_sram(&self, addr: u16, missing: u8) -> u8 {
        self.ram
            .get(self.ram_index(addr))
            .copied()
            .unwrap_or(missing)
    }

    // Called only for selected byte-wide SRAM. MBC2 has its own mirrored
    // 512-nibble array. On MBC1 the raw bank register also selects ROM
    // address lines, but only mode 1 drives the SRAM bank lines.
    fn ram_index(&self, addr: u16) -> usize {
        let bank = match self.mbc_state {
            MbcState::Mbc1 { mode: 0, .. } => 0,
            MbcState::Mbc1 { ram_bank, .. } => {
                usize::from(ram_bank) % self.ram.len().div_ceil(0x2000).max(1)
            }
            _ => usize::from(self.current_ram_bank()),
        };
        (bank * 0x2000 + usize::from(addr - 0xA000)) % self.ram.len().max(1)
    }

    /// Whether the cartridge header declares battery-backed storage.
    pub fn has_battery(&self) -> bool {
        match &self.mbc_state {
            MbcState::Tpp1 { has_battery, .. } => *has_battery,
            MbcState::Mbc6(_) | MbcState::Mbc7(_) | MbcState::HuC1(_) | MbcState::HuC3(_) => true,
            MbcState::Mmm01(_) => self.cart_type == 0x0d,
            MbcState::M161(_) => false,
            _ => matches!(
                self.cart_type,
                0x03 | 0x06 | 0x09 | 0x0F | 0x10 | 0x13 | 0x1B | 0x1E
            ),
        }
    }

    /// Whether this cartridge includes an emulated real-time clock.
    pub fn has_rtc(&self) -> bool {
        match &self.mbc_state {
            MbcState::HuC3(_) => true,
            MbcState::Tpp1 { rtc, .. } => rtc.is_some(),
            MbcState::Mbc3 { rtc, .. } | MbcState::Mbc30 { rtc, .. } => rtc.is_some(),
            _ => false,
        }
    }

    /// Signed adjustment to the nominal 4,194,304 ticks per MBC3 cartridge
    /// second. Returns `None` for cartridges without an MBC3-family timer.
    pub fn mbc3_rtc_divisor_offset(&self) -> Option<i32> {
        match &self.mbc_state {
            MbcState::Mbc3 { rtc, .. } | MbcState::Mbc30 { rtc, .. } => {
                rtc.as_ref().map(|r| r.divisor_offset)
            }
            _ => None,
        }
    }

    /// Configure the oscillator of this MBC3 or MBC30 timer before inserting
    /// the cartridge into a [`GameBoy`](crate::GameBoy).
    ///
    /// One RTC second takes `4_194_304 + offset` nominal ticks. Zero is the
    /// default. A negative offset speeds up the clock and a positive one slows
    /// it down. For example, `-69` gives 4,194,235 ticks per second.
    /// Ticks follow emulated elapsed time across CPU speed and console models.
    ///
    /// Changing the rate rescales the elapsed whole ticks, rounding down, and
    /// clears any sub-tick SGB clock-conversion remainder. Save states preserve
    /// the rate and exact phase. Older states restore the nominal rate.
    /// Native [`BatteryImage`] buffers preserve subsecond progress. Portable
    /// `.sav` files have whole-second precision.
    /// Set the offset before [importing](Self::import_battery) a battery image
    /// to apply it to [`BatteryClock::CatchUpTo`] as well as future execution.
    ///
    /// # Examples
    ///
    /// ```
    /// use vibe_emu_core::{Cartridge, GameBoy, Model};
    /// # fn main() -> Result<(), Box<dyn std::error::Error>> {
    /// # let mut rom_bytes = vec![0; 0x8000];
    /// # rom_bytes[0x147] = 0x10;
    /// let mut cart = Cartridge::try_from_bytes(rom_bytes)?;
    /// cart.set_mbc3_rtc_divisor_offset(-69)?;
    /// let gb = GameBoy::with_cartridge(Model::Agb, cart, None)?;
    /// assert_eq!(gb.cartridge().unwrap().mbc3_rtc_divisor_offset(), Some(-69));
    /// # Ok(()) }
    /// ```
    ///
    /// # Errors
    /// Returns [`io::ErrorKind::InvalidInput`] for offsets below `-4_194_303`
    /// or cartridges without an MBC3-family timer.
    pub fn set_mbc3_rtc_divisor_offset(&mut self, offset: i32) -> io::Result<()> {
        let divisor = RTC_CYCLES_PER_SECOND
            .checked_add_signed(offset)
            .filter(|&d| d != 0)
            .ok_or_else(|| {
                io::Error::new(io::ErrorKind::InvalidInput, "RTC divisor must be positive")
            })?;
        let rtc = self.rtc_mut().ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidInput, "Cartridge has no MBC3 timer")
        })?;
        if offset != rtc.divisor_offset {
            rtc.subsecond_cycles = (u64::from(rtc.subsecond_cycles) * u64::from(divisor)
                / u64::from(rtc.divisor())) as u32;
            rtc.dot_remainder = 0;
            rtc.divisor_offset = offset;
        }
        Ok(())
    }

    fn rtc_mut(&mut self) -> Option<&mut Mbc3Rtc> {
        match &mut self.mbc_state {
            MbcState::Mbc3 { rtc: Some(rtc), .. } | MbcState::Mbc30 { rtc: Some(rtc), .. } => {
                Some(rtc)
            }
            _ => None,
        }
    }

    pub(crate) fn rtc_snapshot(&self) -> Option<RtcSnapshot> {
        match &self.mbc_state {
            MbcState::Mbc3 { rtc: Some(rtc), .. } | MbcState::Mbc30 { rtc: Some(rtc), .. } => {
                Some(RtcSnapshot::Mbc3 {
                    live: rtc.regs,
                    latched: rtc.latched_active.then_some(rtc.latched),
                    subsecond_ticks: rtc.subsecond_cycles,
                })
            }
            MbcState::Tpp1 { rtc: Some(rtc), .. } => {
                let bytes = |r: Tpp1RtcRegisters| [r.rtcw, r.rtcdh, r.rtcm, r.rtcs];
                Some(RtcSnapshot::Tpp1 {
                    live: bytes(rtc.regs),
                    latched: bytes(rtc.latched),
                    running: rtc.running,
                    overflow: rtc.overflow,
                    subsecond_ticks: rtc.subsecond_cycles,
                })
            }
            _ => None,
        }
    }
    /// Detected hardware, accounting for multicarts with shared header IDs.
    ///
    /// ```
    /// use vibe_emu_core::{Cartridge, cartridge::MapperKind};
    /// let mut rom = vec![0; 0x8000];
    /// rom[0x147] = 0x22;
    /// let cart = Cartridge::try_from_bytes(rom)?;
    /// assert_eq!(cart.mapper_kind(), MapperKind::Mbc7);
    /// assert_eq!(cart.ram().len(), 256);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn mapper_kind(&self) -> MapperKind {
        self.mbc
    }

    /// Both switched ROM/flash and SRAM windows on MBC6 cartridges.
    /// See [`Mbc6Mapping`] for the addresses and bank sizes.
    pub fn mbc6_mapping(&self) -> Option<Mbc6Mapping> {
        match &self.mbc_state {
            MbcState::Mbc6(m) => Some(m.mapping(self.rom.len())),
            _ => None,
        }
    }

    // MbcType is an exhaustive public enum in 1.0. Keep its original
    // representation for clients matching MapperSnapshot.kind exhaustively.
    pub(crate) fn legacy_mbc_type(&self) -> MbcType {
        match self.mbc {
            MapperKind::NoMbc => MbcType::NoMbc,
            MapperKind::Mbc1 => MbcType::Mbc1,
            MapperKind::Mbc2 => MbcType::Mbc2,
            MapperKind::Mbc3 => MbcType::Mbc3,
            MapperKind::Mbc30 => MbcType::Mbc30,
            MapperKind::Mbc5 => MbcType::Mbc5,
            MapperKind::Tpp1 => MbcType::Tpp1,
            _ => MbcType::Unknown(self.cart_type),
        }
    }

    /// Current HuC-3 clock and scheduled event without sending a command.
    ///
    /// ```
    /// use std::time::{Duration, UNIX_EPOCH};
    /// use vibe_emu_core::{Cartridge, cartridge::BatteryClock};
    /// let mut rom = vec![0; 0x8000];
    /// rom[0x147] = 0xfe;
    /// let mut cart = Cartridge::try_from_bytes(rom)?;
    /// let save = cart.export_sav(UNIX_EPOCH).unwrap();
    /// let later = UNIX_EPOCH + Duration::from_secs(90);
    /// cart.import_sav(&save, BatteryClock::CatchUpTo(later))?;
    /// assert_eq!(cart.huc3_clock().unwrap().minutes, 1);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn huc3_clock(&self) -> Option<HuC3Clock> {
        match &self.mbc_state {
            MbcState::HuC3(m) => Some(m.clock.snapshot()),
            _ => None,
        }
    }

    /// Whether the HuC1 or HuC-3 infrared emitter is on. Other cartridges
    /// have no infrared port and return `None`.
    pub fn infrared_output(&self) -> Option<bool> {
        match &self.mbc_state {
            MbcState::HuC1(m) => Some(m.led),
            MbcState::HuC3(m) => Some(m.banks.led),
            _ => None,
        }
    }

    pub(crate) fn header_data(&self) -> &[u8] {
        if let MbcState::Mmm01(m) = &self.mbc_state
            && !m.menu_first
        {
            &self.rom[self.rom.len().saturating_sub(0x8000)..]
        } else {
            &self.rom
        }
    }

    /// RAM accessible through the cartridge's external memory window.
    /// Excludes MBC6 flash and MBC7 serial EEPROM. For the entire persistent
    /// image, including clock registers, use [`Self::export_sav`].
    ///
    /// ```
    /// use vibe_emu_core::Cartridge;
    /// let mut rom = vec![0; 0x8000];
    /// rom[0x147] = 0x20;
    /// let cart = Cartridge::try_from_bytes(rom)?;
    /// assert_eq!(cart.sram().len(), 32 * 1024);
    /// assert!(cart.ram().len() > cart.sram().len());
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn sram(&self) -> &[u8] {
        match self.mbc {
            MapperKind::Mbc6 => &self.ram[..mbc6::SRAM],
            MapperKind::Mbc7 | MapperKind::M161 => &[],
            _ => &self.ram,
        }
    }

    /// Physical cartridge storage, including batteryless RAM. MBC7 contains
    /// little-endian EEPROM words. MBC6 has 32 KiB SRAM, 1 MiB flash, 256
    /// hidden bytes, then a sector-zero protection byte (1 if protected).
    pub fn ram(&self) -> &[u8] {
        &self.ram
    }
    /// Complete immutable ROM bytes, including any in-memory debugger patches.
    /// Game Genie substitutions affect mapped reads only and do not appear here.
    pub fn rom(&self) -> &[u8] {
        &self.rom
    }
    /// Title decoded from the cartridge header.
    pub fn title(&self) -> &str {
        &self.title
    }
    /// Whether the header requests or supports CGB features.
    pub fn supports_cgb(&self) -> bool {
        self.cgb
    }
    /// Whether the header advertises SGB support.
    pub fn supports_sgb(&self) -> bool {
        let header = self.header_data();
        header.get(0x146) == Some(&3) && header.get(0x14b) == Some(&0x33)
    }
}

impl crate::GameBoy {
    /// Advance only the cartridge's running real-time clock for time spent
    /// suspended. Supply an interval that was not already emulated or added
    /// when loading a battery image or checkpoint. No host clock is read.
    ///
    /// MBC3, MBC30 and TPP1 retain their latched reads until the game
    /// latches again. HuC-3 advances its minute counter. A stopped clock
    /// or a cartridge without a clock is unaffected.
    ///
    /// ```
    /// use std::time::Duration;
    /// use vibe_emu_core::{Cartridge, GameBoy, Model, cartridge::RtcSnapshot};
    ///
    /// let mut rom = vec![0; 0x8000];
    /// rom[0x147] = 0x0f; // MBC3 with timer and battery
    /// let mut gb = GameBoy::new(Model::default());
    /// gb.load_cart(Cartridge::from_bytes(rom));
    /// gb.advance_cartridge_clock(Duration::from_secs(6 * 3600));
    /// let Some(RtcSnapshot::Mbc3 { live, .. }) = gb.inspect().rtc() else { panic!() };
    /// assert_eq!(live.hours, 6);
    /// ```
    pub fn advance_cartridge_clock(&mut self, elapsed: Duration) {
        let Some(cart) = &mut self.mmu.cart else {
            return;
        };
        match &mut cart.mbc_state {
            MbcState::Mbc3 { rtc: Some(rtc), .. } | MbcState::Mbc30 { rtc: Some(rtc), .. } => {
                rtc.advance_elapsed(elapsed);
            }
            MbcState::Tpp1 { rtc: Some(rtc), .. } => rtc.advance_elapsed(elapsed),
            MbcState::HuC3(m) => m.clock.advance(elapsed_rtc_cycles(elapsed)),
            _ => {}
        }
    }

    /// Set the MBC7 sensor input in units of gravity. Positive X tilts right,
    /// positive Y tilts toward the bottom edge. One g moves the sample about
    /// 112 counts from $81D0. Values are captured only when the game performs
    /// its erase/latch sequence. Other controllers ignore this input.
    ///
    /// ```
    /// use vibe_emu_core::{Cartridge, GameBoy, Model};
    /// let mut image = vec![0; 0x8000];
    /// image[0x147] = 0x22;
    /// let mut gb = GameBoy::with_cartridge(Model::default(), Cartridge::try_from_bytes(image)?, None)?;
    /// gb.set_cartridge_tilt(0.5, -0.25);
    /// gb.run_until_frame(140_448);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn set_cartridge_tilt(&mut self, x: f32, y: f32) {
        if let Some(cart) = &mut self.mmu.cart
            && cart.mbc == MapperKind::Mbc7
        {
            cart.tilt = [x, y].map(|g| {
                if g.is_finite() {
                    (f32::from(mbc7::CENTER) - g * 112.0).round() as u16
                } else {
                    mbc7::CENTER
                }
            });
        }
    }

    /// Set incident light at the HuC1 or HuC-3 infrared port. This input
    /// is independent of the CGB's built-in port. To connect two cartridges,
    /// sample [`Cartridge::infrared_output`] on the other machine.
    ///
    /// ```
    /// use vibe_emu_core::{Cartridge, GameBoy};
    ///
    /// // Call between short execution intervals while both ports face each other.
    /// fn exchange_light(a: &mut GameBoy, b: &mut GameBoy) {
    ///     let lit = |gb: &GameBoy| gb.cartridge().and_then(Cartridge::infrared_output) == Some(true);
    ///     a.set_cartridge_infrared(lit(b));
    ///     b.set_cartridge_infrared(lit(a));
    /// }
    /// ```
    pub fn set_cartridge_infrared(&mut self, light: bool) {
        if let Some(cart) = &mut self.mmu.cart {
            cart.infrared = light;
        }
    }

    /// Take the latest HuC-3 speaker request (tone 0–3). This speaker is on
    /// the cartridge, separate from the Game Boy's four audio channels.
    /// Returns `None` if no new tone was requested.
    pub fn take_cartridge_tone(&mut self) -> Option<u8> {
        match &mut self.mmu.cart.as_mut()?.mbc_state {
            MbcState::HuC3(m) => m.tone.take(),
            _ => None,
        }
    }
}

fn detect_mbc1_multicart(rom: &[u8]) -> bool {
    // BANK2 drives ROM A18/A19 on MBC1M boards. Each game's bank zero
    // therefore starts at a 256 KiB boundary. The mapper ID in the header
    // is shared with standard MBC1, so the repeated boot logo is evidence
    // of the wiring. See Gekkio's GBCTR, "MBC1 multicarts".
    const GAME_SLOT: usize = 16 * 0x4000;
    if !matches!(rom.len(), 0x80000 | 0x100000) {
        return false;
    }
    let logo = &rom[0x104..0x134];
    logo.windows(2).any(|pair| pair[0] != pair[1])
        && rom
            .as_chunks::<GAME_SLOT>()
            .0
            .iter()
            .skip(1)
            .any(|slot| &slot[0x104..0x134] == logo)
}

struct Header<'a> {
    data: &'a [u8],
}

impl<'a> Header<'a> {
    fn parse(data: &'a [u8]) -> Self {
        let data = if multicart::menu_at_end(data) {
            &data[data.len() - 0x8000..]
        } else {
            data
        };
        Self { data }
    }

    fn title(&self) -> String {
        let end = 0x0143.min(self.data.len());
        let mut slice = &self.data[0x0134.min(self.data.len())..end];
        if let Some(pos) = slice.iter().position(|&b| b == 0) {
            slice = &slice[..pos];
        }
        String::from_utf8_lossy(slice).trim().to_string()
    }

    fn cgb_supported(&self) -> bool {
        self.data.get(0x0143).copied().unwrap_or(0) & 0x80 != 0
    }

    fn is_tpp1(&self) -> bool {
        self.data.len() >= 0x154
            && self.data.get(0x0147).copied() == Some(0xBC)
            && self.data.get(0x0149).copied() == Some(0xC1)
            && self.data.get(0x014A).copied() == Some(0x65)
    }

    fn tpp1_features(&self) -> u8 {
        self.data.get(0x0153).copied().unwrap_or(0)
    }

    fn mbc_type(&self) -> MapperKind {
        if self.data.len() < 0x150 {
            return MapperKind::NoMbc;
        }
        if self.is_tpp1() {
            return MapperKind::Tpp1;
        }
        if multicart::is_m161(self.data) {
            return MapperKind::M161;
        }
        if multicart::is_mmm01(self.data) {
            return MapperKind::Mmm01;
        }
        let cart = self.cart_type();
        match cart {
            0x00 | 0x08 | 0x09 => MapperKind::NoMbc,
            0x01..=0x03 => MapperKind::Mbc1,
            0x05 | 0x06 => MapperKind::Mbc2,
            0x0F..=0x13 => {
                // Treat large MBC3 carts (ROM > 2MB or RAM > 32KB) as MBC30.
                if self.data.len() > 0x200000 || self.ram_size() > 0x8000 {
                    MapperKind::Mbc30
                } else {
                    MapperKind::Mbc3
                }
            }
            0x19..=0x1E => MapperKind::Mbc5,
            0x20 => MapperKind::Mbc6,
            0x22 => MapperKind::Mbc7,
            0xfe => MapperKind::HuC3,
            0xff => MapperKind::HuC1,
            other => MapperKind::Unknown(other),
        }
    }

    fn cart_type(&self) -> u8 {
        if self.data.len() < 0x150 {
            return 0x00;
        }
        self.data.get(0x0147).copied().unwrap_or(0)
    }

    fn has_rtc(&self) -> bool {
        if self.is_tpp1() {
            return self.tpp1_features() & 0x04 != 0;
        }
        matches!(self.cart_type(), 0x0f | 0x10 | 0xfe) && !multicart::is_m161(self.data)
    }

    // TPP1 v1.0 uses an 8-bit SRAM bank register. Validate the header
    // before shifting so even a malformed image can request at most 2 MiB.
    fn tpp1_ram_size(&self) -> Result<usize, CartridgeError> {
        match self.data[0x152] {
            0 => Ok(0),
            code @ 1..=9 => Ok(0x2000 << (code - 1)),
            code => Err(CartridgeError::InvalidTpp1RamSize(code)),
        }
    }

    fn ram_size(&self) -> usize {
        if self.data.len() < 0x150 {
            return 0x2000;
        }

        if self.is_tpp1() {
            return self.tpp1_ram_size().unwrap_or(0);
        }

        match self.cart_type() {
            // MBC2 includes 512 four-bit cells regardless of the RAM size code.
            0x05 | 0x06 => return 0x200,
            0x0b => return 0,
            0x10 if multicart::is_m161(self.data) => return 0,
            0x11 if multicart::is_mmm01(self.data) => return 0,
            0x20 => return mbc6::STORAGE,
            // Command Master uses a 93LC66 (256 words) instead of a 93LC56.
            0x22 => {
                return if self.data[0x134..0x144].starts_with(b"CMASTER\0") {
                    512
                } else {
                    256
                };
            }
            _ => {}
        }

        match self.data.get(0x0149).copied().unwrap_or(0) {
            0x00 => 0,
            0x01 => 0x800,   // 2KB
            0x02 => 0x2000,  // 8KB
            0x03 => 0x8000,  // 32KB (4 banks)
            0x04 => 0x20000, // 128KB (16 banks)
            0x05 => 0x10000, // 64KB (8 banks)
            _ => 0x2000,
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/cartridge/controllers.rs"]
mod controllers;

#[cfg(test)]
#[path = "../tests/unit/cartridge/tests.rs"]
mod tests;

#[cfg(test)]
#[path = "../tests/unit/cartridge/cartridge.rs"]
mod cartridge_tests;

#[cfg(test)]
#[path = "../tests/unit/cartridge/portable.rs"]
mod portable_tests;
