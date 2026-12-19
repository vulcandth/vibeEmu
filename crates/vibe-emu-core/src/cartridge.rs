use std::cell::Cell;
use std::{
    fs, io,
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

fn read_optional_file(path: &Path) -> io::Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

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

/// SRAM and optional RTC sidecar in the same byte formats as file-backed saves.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BatteryImage {
    /// Physical SRAM contents in bank order.
    pub ram: Vec<u8>,
    /// RTC sidecar for a timer-equipped cartridge.
    pub rtc: Option<Vec<u8>>,
}

/// How to account for time a battery image spent outside the emulator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BatteryClock {
    /// Restore the saved clock without adding offline time.
    Emulated,
    /// Add elapsed wall time between the stored timestamp and this instant.
    CatchUpTo(SystemTime),
}

/// Memory Bank Controller type decoded from the cartridge header.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum MbcType {
    /// No MBC; direct ROM access only.
    NoMbc,
    /// MBC1 mapper.
    Mbc1,
    /// MBC2 mapper (also includes built-in RAM).
    Mbc2,
    /// MBC3 mapper (may include RTC).
    Mbc3,
    /// MBC30 mapper (MBC3 variant with larger RAM).
    Mbc30,
    /// MBC5 mapper.
    Mbc5,
    /// TPP1 mapper.
    Tpp1,
    /// Unrecognized mapper type byte.
    Unknown(u8),
}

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

/// A loaded Game Boy cartridge including ROM, RAM, and MBC state.
#[derive(Debug)]
pub struct Cartridge {
    /// Raw ROM data.
    pub(crate) rom: Vec<u8>,
    /// Cartridge RAM (battery-backed save RAM).
    pub(crate) ram: Vec<u8>,
    /// The MBC type parsed from the cartridge header.
    pub(crate) mbc: MbcType,
    /// Whether this cartridge declares CGB compatibility.
    pub(crate) cgb: bool,
    /// Game title extracted from the cartridge header.
    pub(crate) title: String,
    cart_type: u8,
    save_path: Option<PathBuf>,
    rtc_path: Option<PathBuf>,
    mbc_state: MbcState,
    cart_bus: Cell<u8>,
    // Invalidated by mapper writes; length checking also covers direct mutation
    // of the ROM buffer during state restoration. Offsets cache mapping, never ROM bytes or pointers.
    rom_mapping_len: usize,
    rom_windows: Option<[usize; 2]>,
}

// Version-1 snapshots omit ROM bytes and filesystem paths. Only the validated
// machine loader may turn these untrusted mapper registers into a cartridge.
#[derive(Debug, serde::Serialize, serde::Deserialize)]
#[serde(remote = "Cartridge")]
struct CartridgeWire {
    #[serde(skip)]
    rom: Vec<u8>,
    ram: Vec<u8>,
    mbc: MbcType,
    cgb: bool,
    title: String,
    cart_type: u8,
    #[serde(skip)]
    save_path: Option<PathBuf>,
    #[serde(skip)]
    rtc_path: Option<PathBuf>,
    mbc_state: MbcState,
    cart_bus: Cell<u8>,
    #[serde(skip)]
    rom_mapping_len: usize,
    #[serde(skip)]
    rom_windows: Option<[usize; 2]>,
}

pub(crate) mod checkpoint {
    use super::{Cartridge, CartridgeWire};
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    #[derive(Serialize)]
    struct Borrowed<'a>(#[serde(with = "CartridgeWire")] &'a Cartridge);
    #[derive(Deserialize)]
    struct Owned(#[serde(with = "CartridgeWire")] Cartridge);

    pub fn serialize<S: Serializer>(
        cart: &Option<Cartridge>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        cart.as_ref().map(Borrowed).serialize(serializer)
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Option<Cartridge>, D::Error> {
        Ok(Option::<Owned>::deserialize(deserializer)?.map(|cart| cart.0))
    }
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
enum MbcState {
    NoMbc,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
enum Tpp1Mapping {
    ControlRegisters,
    SramReadOnly,
    SramReadWrite,
    RtcLatched,
}

/// Raw live or latched register values of an MBC3-family clock.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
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

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct Mbc3Rtc {
    regs: RtcRegisters,
    latched: RtcRegisters,
    latched_active: bool,
    #[serde(skip, default = "SystemTime::now")]
    last_update: SystemTime,
    #[serde(default)]
    divisor_offset: i32,
    subsecond_cycles: u32,
    #[serde(default)]
    dot_remainder: u32,
}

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

const RTC_FILE_MAGIC: &[u8; 4] = b"RTC1";
const RTC_FILE_VERSION: u8 = 1;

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
        if self.regs.halt {
            return;
        }

        let elapsed_cycles = (elapsed.as_secs() as u128)
            .saturating_mul(RTC_CYCLES_PER_SECOND as u128)
            .saturating_add(
                (elapsed.subsec_nanos() as u128).saturating_mul(RTC_CYCLES_PER_SECOND as u128)
                    / 1_000_000_000u128,
            );
        self.add_cycles(elapsed_cycles.min(u64::MAX as u128) as u64);
    }

    fn mark_persisted(&mut self, now: SystemTime) {
        self.last_update = now;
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

    fn serialize(&self, now: SystemTime) -> Vec<u8> {
        let mut data = Vec::with_capacity(4 + 1 + 8 + 4 + 1 + 1 + 1 + 2 + 1);
        data.extend_from_slice(RTC_FILE_MAGIC);
        data.push(RTC_FILE_VERSION);

        let saved_time = now.duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
        data.extend_from_slice(&saved_time.to_le_bytes());

        let subsecond_nanos = ((self.subsecond_cycles as u128).saturating_mul(1_000_000_000u128)
            / (self.divisor() as u128))
            .min(u32::MAX as u128) as u32;
        data.extend_from_slice(&subsecond_nanos.to_le_bytes());
        data.push(self.regs.seconds & 0x3F);
        data.push(self.regs.minutes & 0x3F);
        data.push(self.regs.hours & 0x1F);
        data.extend_from_slice(&(self.regs.days & 0x01FF).to_le_bytes());

        let mut flags = 0u8;
        if self.regs.halt {
            flags |= 0x01;
        }
        if self.regs.carry {
            flags |= 0x02;
        }
        data.push(flags);

        data
    }

    fn load_from_bytes(&mut self, data: &[u8]) -> bool {
        if data.len() < 23 || &data[..4] != RTC_FILE_MAGIC || data[4] != RTC_FILE_VERSION {
            return false;
        }

        let Ok(secs_bytes) = data[5..13].try_into() else {
            return false;
        };
        let Ok(nanos_bytes) = data[13..17].try_into() else {
            return false;
        };
        let secs = u64::from_le_bytes(secs_bytes);
        let nanos = u32::from_le_bytes(nanos_bytes).min(999_999_999);

        let Some(saved_at) = UNIX_EPOCH.checked_add(Duration::from_secs(secs)) else {
            return false;
        };
        self.last_update = saved_at;
        self.subsecond_cycles = ((nanos as u128).saturating_mul(self.divisor() as u128)
            / 1_000_000_000u128)
            .min((self.divisor() - 1) as u128) as u32;
        self.regs.seconds = data[17] & 0x3F;
        self.regs.minutes = data[18] & 0x3F;
        self.regs.hours = data[19] & 0x1F;
        self.regs.days = u16::from_le_bytes([data[20], data[21]]) & 0x01FF;

        let flags = data[22];
        self.regs.halt = flags & 0x01 != 0;
        self.regs.carry = flags & 0x02 != 0;
        self.latched = self.regs;
        self.latched_active = false;
        true
    }
}

#[derive(Debug, Clone, Copy, Default, serde::Serialize, serde::Deserialize)]
struct Tpp1RtcRegisters {
    rtcw: u8,
    rtcdh: u8,
    rtcm: u8,
    rtcs: u8,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct Tpp1Rtc {
    regs: Tpp1RtcRegisters,
    latched: Tpp1RtcRegisters,
    running: bool,
    overflow: bool,
    #[serde(skip, default = "SystemTime::now")]
    last_update: SystemTime,
    subsecond_cycles: u32,
    #[serde(default)]
    dot_remainder: u32,
}

const TPP1_RTC_FILE_MAGIC: &[u8; 4] = b"TPP1";
const TPP1_RTC_FILE_VERSION: u8 = 1;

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
            3 => self.latched.rtcs,
            _ => unreachable!(),
        }
    }

    fn write_latched(&mut self, addr: u16, val: u8) {
        match addr & 0x03 {
            0 => self.latched.rtcw = val,
            1 => self.latched.rtcdh = val,
            2 => self.latched.rtcm = val,
            3 => self.latched.rtcs = val,
            _ => unreachable!(),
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
        if !self.running {
            return;
        }

        let elapsed_cycles = (elapsed.as_secs() as u128)
            .saturating_mul(RTC_CYCLES_PER_SECOND as u128)
            .saturating_add(
                (elapsed.subsec_nanos() as u128).saturating_mul(RTC_CYCLES_PER_SECOND as u128)
                    / 1_000_000_000u128,
            );
        self.add_cycles(elapsed_cycles.min(u64::MAX as u128) as u64);
    }

    fn mark_persisted(&mut self, now: SystemTime) {
        self.last_update = now;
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
        while seconds > 0 {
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

    fn serialize(&self, now: SystemTime) -> Vec<u8> {
        let mut data = Vec::with_capacity(22);
        data.extend_from_slice(TPP1_RTC_FILE_MAGIC);
        data.push(TPP1_RTC_FILE_VERSION);

        let saved_time = now.duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
        data.extend_from_slice(&saved_time.to_le_bytes());

        let subsecond_nanos = ((self.subsecond_cycles as u128).saturating_mul(1_000_000_000u128)
            / (RTC_CYCLES_PER_SECOND as u128))
            .min(u32::MAX as u128) as u32;
        data.extend_from_slice(&subsecond_nanos.to_le_bytes());

        data.push(self.regs.rtcw);
        data.push(self.regs.rtcdh);
        data.push(self.regs.rtcm);
        data.push(self.regs.rtcs);

        let mut flags = 0u8;
        if self.running {
            flags |= 0x01;
        }
        if self.overflow {
            flags |= 0x02;
        }
        data.push(flags);

        data
    }

    fn load_from_bytes(&mut self, data: &[u8]) -> bool {
        if data.len() < 22 || &data[..4] != TPP1_RTC_FILE_MAGIC || data[4] != TPP1_RTC_FILE_VERSION
        {
            return false;
        }

        let Ok(secs_bytes) = data[5..13].try_into() else {
            return false;
        };
        let Ok(nanos_bytes) = data[13..17].try_into() else {
            return false;
        };
        let secs = u64::from_le_bytes(secs_bytes);
        let nanos = u32::from_le_bytes(nanos_bytes).min(999_999_999);

        let Some(saved_at) = UNIX_EPOCH.checked_add(Duration::from_secs(secs)) else {
            return false;
        };
        self.last_update = saved_at;
        self.subsecond_cycles = ((nanos as u128).saturating_mul(RTC_CYCLES_PER_SECOND as u128)
            / 1_000_000_000u128)
            .min((RTC_CYCLES_PER_SECOND - 1) as u128) as u32;

        self.regs.rtcw = data[17];
        self.regs.rtcdh = data[18];
        self.regs.rtcm = data[19];
        self.regs.rtcs = data[20];

        let flags = data[21];
        self.running = flags & 0x01 != 0;
        self.overflow = flags & 0x02 != 0;

        self.latched = self.regs;
        true
    }
}

impl Cartridge {
    pub(crate) fn inherit_save_paths(&mut self, current: &Self) {
        self.save_path.clone_from(&current.save_path);
        self.rtc_path.clone_from(&current.rtc_path);
    }
    pub(crate) fn validate_state(&mut self, current: &Self, model: crate::hardware::Model) -> bool {
        // Older states included a synthetic timer for MBC3+RAM+BATTERY.
        if self.cart_type == 0x13
            && let MbcState::Mbc3 { rtc, .. } | MbcState::Mbc30 { rtc, .. } = &mut self.mbc_state
        {
            *rtc = None;
        }
        let rtc_valid = match &self.mbc_state {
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
            && rtc_valid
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

    fn open_bus(cart_bus: &Cell<u8>) -> u8 {
        cart_bus.get()
    }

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
            MbcState::Mbc5 { ram_bank, .. } => *ram_bank,
            MbcState::Tpp1 { mr2, .. } => *mr2,
            MbcState::Unknown => 0,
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
            MbcState::Unknown => false,
        }
    }

    /// Advance a cartridge clock by ticks of the nominal 4,194,304 Hz clock.
    pub(crate) fn step_rtc(&mut self, ticks: u16) {
        self.step_rtc_dots(u32::from(ticks), RTC_CYCLES_PER_SECOND);
    }

    pub(crate) fn step_rtc_dots(&mut self, dots: u32, clock_hz: u32) {
        match &mut self.mbc_state {
            MbcState::Mbc3 { rtc: Some(rtc), .. } | MbcState::Mbc30 { rtc: Some(rtc), .. } => {
                rtc.step(dots, clock_hz)
            }
            MbcState::Tpp1 { rtc: Some(rtc), .. } => rtc.step(dots, clock_hz),
            _ => {}
        }
    }

    /// Load a cartridge from raw bytes and pre-allocate `ram_size` bytes of RAM.
    ///
    /// Useful in tests where you want to supply a specific RAM size rather than
    /// relying on the header.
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
        c.ram = vec![0; ram_size];
        c
    }

    /// Load a cartridge from a file path, automatically loading battery-backed save data.
    ///
    /// A `.sav` file adjacent to the ROM is loaded if present. For cartridges with an
    /// RTC, a `.rtc` file is loaded and advanced to the host clock. Older short
    /// SRAM images populate the prefix and leave the rest initialized. For
    /// reproducible offline-time policy use the byte loader and [`Self::import_battery`].
    ///
    /// # Errors
    ///
    /// Reports file errors, unsupported or incomplete ROM headers, and invalid
    /// RTC sidecars. Missing battery files are normal on the first launch.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use vibe_emu_core::cartridge::Cartridge;
    ///
    /// let cart = Cartridge::from_file("game.gb").expect("ROM file not found");
    /// println!("Loaded: {} (CGB: {})", cart.title(), cart.supports_cgb());
    /// ```
    pub fn from_file<P: AsRef<Path>>(path: P) -> io::Result<Self> {
        let data = fs::read(&path)?;
        let mut cart = Self::try_from_bytes(data)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;

        if cart.has_battery() {
            let mut save = PathBuf::from(path.as_ref());
            save.set_extension("sav");
            cart.save_path = Some(save.clone());
            if let Some(bytes) = read_optional_file(&save)? {
                for (d, s) in cart.ram.iter_mut().zip(bytes.iter()) {
                    *d = *s;
                }
            }
        }

        if cart.has_rtc() {
            let mut rtc_path = PathBuf::from(path.as_ref());
            rtc_path.set_extension("rtc");
            cart.rtc_path = Some(rtc_path.clone());
            let bytes = read_optional_file(&rtc_path)?;
            match &mut cart.mbc_state {
                MbcState::Mbc3 { rtc: Some(rtc), .. } | MbcState::Mbc30 { rtc: Some(rtc), .. } => {
                    if let Some(bytes) = bytes.as_deref()
                        && !rtc.load_from_bytes(bytes)
                    {
                        return Err(io::Error::new(
                            io::ErrorKind::InvalidData,
                            format!("Invalid RTC sidecar at {}", rtc_path.display()),
                        ));
                    }
                    let now = SystemTime::now();
                    rtc.sync_wall(now);
                    rtc.latch();
                }
                MbcState::Tpp1 { rtc: Some(rtc), .. } => {
                    if let Some(bytes) = bytes.as_deref()
                        && !rtc.load_from_bytes(bytes)
                    {
                        return Err(io::Error::new(
                            io::ErrorKind::InvalidData,
                            format!("Invalid RTC sidecar at {}", rtc_path.display()),
                        ));
                    }
                    let now = SystemTime::now();
                    rtc.sync_wall(now);
                    rtc.latch();
                }
                _ => {}
            }
        }

        core_info!(
            target: "vibe_emu_core::cartridge",
            "Loaded ROM: {} (MBC: {:?}, CGB: {})",
            cart.title,
            cart.mbc,
            if cart.cgb { "yes" } else { "no" }
        );
        Ok(cart)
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
            MbcType::Unknown(kind) => return Err(CartridgeError::UnsupportedMapper(kind)),
            MbcType::Tpp1 => {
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
    /// // A minimal ROM: 32 KiB of zeroes is enough for a NoMbc cartridge.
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
            MbcType::NoMbc => MbcState::NoMbc,
            MbcType::Mbc1 => MbcState::Mbc1 {
                rom_bank: 1,
                ram_bank: 0,
                mode: 0,
                ram_enable: false,
                multicart: detect_mbc1_multicart(&data),
            },
            MbcType::Mbc2 => MbcState::Mbc2 {
                rom_bank: 1,
                ram_enable: false,
            },
            MbcType::Mbc3 => MbcState::Mbc3 {
                rom_bank: 1,
                ram_bank: 0,
                ram_enable: false,
                rtc: has_rtc.then(|| Mbc3Rtc::new(now)),
            },
            MbcType::Mbc30 => MbcState::Mbc30 {
                rom_bank: 1,
                ram_bank: 0,
                ram_enable: false,
                rtc: has_rtc.then(|| Mbc3Rtc::new(now)),
            },
            MbcType::Mbc5 => MbcState::Mbc5 {
                rom_bank: 1,
                ram_bank: 0,
                ram_enable: false,
            },
            MbcType::Tpp1 => {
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
            MbcType::Unknown(_) => MbcState::NoMbc,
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
            rtc_path: None,
            mbc_state,
            cart_bus: Cell::new(0xFF),
            rom_mapping_len: usize::MAX,
            rom_windows: None,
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
            MbcState::Tpp1 { mr0, mr1, .. } => (((*mr1 as usize) << 8) | *mr0 as usize) % count,
            MbcState::Unknown => return None,
        };
        Some([lower * 0x4000, upper * 0x4000])
    }

    pub(crate) fn mapped_rom_bank(&self, addr: u16) -> Option<u16> {
        let offset = *self.rom_bank_offsets()?.get(usize::from(addr >> 14))?;
        (offset + usize::from(addr & 0x3fff) < self.rom.len()).then_some((offset / 0x4000) as u16)
    }

    /// Patch the currently mapped ROM byte in memory, without mapper writes or
    /// filesystem access. Returns the previous byte, or `None` for unmapped ROM.
    /// Both MBC1 windows and wrapped bank numbers use the same mapping as fetches.
    pub(crate) fn debug_patch_rom(&mut self, addr: u16, value: u8) -> Option<u8> {
        if addr >= 0x8000 {
            return None;
        }
        if self.rom_mapping_len != self.rom.len() {
            self.refresh_rom_mapping();
        }
        let offset = self.rom_windows?[(addr >> 14) as usize] + (addr as usize & 0x3fff);
        let byte = self.rom.get_mut(offset)?;
        Some(std::mem::replace(byte, value))
    }

    /// Read a byte from the cartridge bus, updating the open-bus latch.
    pub(crate) fn read(&mut self, addr: u16) -> u8 {
        let open_bus = Self::open_bus(&self.cart_bus);
        self.read_with_open_bus(addr, open_bus)
    }

    /// Inspect the current mapping without driving the cartridge data bus.
    pub(crate) fn peek_with_open_bus(&self, addr: u16, open_bus: u8) -> u8 {
        if addr < 0x8000 {
            let Some(bank) = self.mapped_rom_bank(addr) else {
                return 0xff;
            };
            return self.rom[usize::from(bank) * 0x4000 + usize::from(addr & 0x3fff)];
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
                Self::bus_read(
                    &self.cart_bus,
                    self.rom.get(offset).copied().unwrap_or(0xFF),
                )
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
            (MbcState::NoMbc, 0xA000..=0xBFFF) => {
                let idx = self.ram_index(addr);
                Self::bus_read(cart_bus, self.ram.get(idx).copied().unwrap_or(0xFF))
            }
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
            (MbcState::Mbc1 { ram_enable, .. }, 0xA000..=0xBFFF) => {
                if !*ram_enable {
                    0xFF
                } else {
                    let idx = self.ram_index(addr);
                    Self::bus_read(cart_bus, self.ram.get(idx).copied().unwrap_or(0xFF))
                }
            }
            (
                MbcState::Mbc3 {
                    ram_enable,
                    ram_bank,
                    rtc,
                    ..
                },
                0xA000..=0xBFFF,
            ) => {
                if !*ram_enable {
                    return Self::bus_read(cart_bus, 0xFF);
                }

                match *ram_bank {
                    0x00..=0x03 => {
                        if self.ram.is_empty() {
                            Self::bus_read(cart_bus, open_bus)
                        } else {
                            let idx = (*ram_bank as usize) * 0x2000 + addr as usize - 0xA000;
                            Self::bus_read(cart_bus, self.read_ram_wrapped(idx))
                        }
                    }
                    0x04..=0x07 => Self::bus_read(cart_bus, 0xFF),
                    0x08..=0x0C => {
                        if let Some(rtc) = rtc.as_ref() {
                            Self::bus_read(cart_bus, rtc.read_latched(*ram_bank))
                        } else {
                            Self::bus_read(cart_bus, 0xFF)
                        }
                    }
                    _ => Self::bus_read(cart_bus, 0xFF),
                }
            }
            (
                MbcState::Mbc30 {
                    ram_enable,
                    ram_bank,
                    rtc,
                    ..
                },
                0xA000..=0xBFFF,
            ) => {
                if !*ram_enable {
                    return Self::bus_read(cart_bus, 0xFF);
                }

                match *ram_bank {
                    0x00..=0x07 => {
                        if self.ram.is_empty() {
                            Self::bus_read(cart_bus, open_bus)
                        } else {
                            let idx = (*ram_bank as usize) * 0x2000 + addr as usize - 0xA000;
                            Self::bus_read(cart_bus, self.read_ram_wrapped(idx))
                        }
                    }
                    0x08..=0x0C => {
                        if let Some(rtc) = rtc.as_ref() {
                            Self::bus_read(cart_bus, rtc.read_latched(*ram_bank))
                        } else {
                            Self::bus_read(cart_bus, 0xFF)
                        }
                    }
                    _ => Self::bus_read(cart_bus, 0xFF),
                }
            }
            (MbcState::Mbc5 { ram_enable, .. }, 0xA000..=0xBFFF) => {
                if !*ram_enable {
                    0xFF
                } else {
                    let idx = self.ram_index(addr);
                    Self::bus_read(cart_bus, self.ram.get(idx).copied().unwrap_or(0xFF))
                }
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
                        3 => {
                            let mut mr4 = 0xF0;
                            mr4 |= *rumble_speed & 0x03;
                            if let Some(rtc) = rtc.as_ref() {
                                mr4 |= rtc.mr4_bits();
                            }
                            mr4
                        }
                        _ => unreachable!(),
                    };
                    Self::bus_read(cart_bus, val)
                }
                Tpp1Mapping::SramReadOnly | Tpp1Mapping::SramReadWrite => {
                    let idx = (*mr2 as usize) * 0x2000 + (addr as usize - 0xA000);
                    Self::bus_read(cart_bus, self.read_ram_wrapped(idx))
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
                let bank = if rom_bank_count > 0 {
                    bank % rom_bank_count
                } else {
                    0
                };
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
            (MbcState::NoMbc, 0xA000..=0xBFFF) => {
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
            (MbcState::Mbc1 { ram_enable, .. }, 0xA000..=0xBFFF) => {
                if *ram_enable {
                    // For small RAM sizes (e.g. 2KB/8KB), MBC1 always maps to the
                    // single available bank regardless of bank register writes.
                    // ram_index() handles wrapping.
                    let idx = self.ram_index(addr);
                    if let Some(b) = self.ram.get_mut(idx) {
                        *b = val;
                    }
                }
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
            (MbcState::Mbc3 { ram_bank, .. }, 0x4000..=0x5FFF) => {
                *ram_bank = val & 0x0F;
            }
            (MbcState::Mbc30 { ram_bank, .. }, 0x4000..=0x5FFF) => {
                *ram_bank = val & 0x0F;
            }
            // Latch on any write to $6000-$7FFF.
            (MbcState::Mbc3 { rtc: Some(rtc), .. }, 0x6000..=0x7FFF) => rtc.latch(),
            (MbcState::Mbc3 { rtc: None, .. }, 0x6000..=0x7FFF) => {}
            (MbcState::Mbc30 { rtc: Some(rtc), .. }, 0x6000..=0x7FFF) => rtc.latch(),
            (MbcState::Mbc30 { rtc: None, .. }, 0x6000..=0x7FFF) => {}
            (
                MbcState::Mbc3 {
                    ram_enable,
                    ram_bank,
                    rtc,
                    ..
                },
                0xA000..=0xBFFF,
            ) => {
                if *ram_enable {
                    match *ram_bank {
                        0x00..=0x03 => {
                            let idx = (*ram_bank as usize) * 0x2000 + addr as usize - 0xA000;
                            if !self.ram.is_empty() {
                                let wrapped = idx % self.ram.len();
                                self.ram[wrapped] = val;
                            }
                        }
                        0x08..=0x0C => {
                            if let Some(rtc) = rtc.as_mut() {
                                rtc.write_register(*ram_bank, val);
                            }
                        }
                        _ => {}
                    }
                }
            }
            (
                MbcState::Mbc30 {
                    ram_enable,
                    ram_bank,
                    rtc,
                    ..
                },
                0xA000..=0xBFFF,
            ) => {
                if *ram_enable {
                    match *ram_bank {
                        0x00..=0x07 => {
                            let idx = (*ram_bank as usize) * 0x2000 + addr as usize - 0xA000;
                            if !self.ram.is_empty() {
                                let wrapped = idx % self.ram.len();
                                self.ram[wrapped] = val;
                            }
                        }
                        0x08..=0x0C => {
                            if let Some(rtc) = rtc.as_mut() {
                                rtc.write_register(*ram_bank, val);
                            }
                        }
                        _ => {}
                    }
                }
            }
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
                MbcState::Mbc5 {
                    ram_enable,
                    ram_bank,
                    ..
                },
                0xA000..=0xBFFF,
            ) => {
                if *ram_enable {
                    let idx = (*ram_bank as usize) * 0x2000 + addr as usize - 0xA000;
                    if !self.ram.is_empty() {
                        let wrapped = idx % self.ram.len();
                        self.ram[wrapped] = val;
                    }
                }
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
                3 => match val {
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
                _ => unreachable!(),
            },
            (
                MbcState::Tpp1 {
                    mapping, mr2, rtc, ..
                },
                0xA000..=0xBFFF,
            ) => match mapping {
                Tpp1Mapping::SramReadWrite => {
                    let idx = (*mr2 as usize) * 0x2000 + (addr as usize - 0xA000);
                    if !self.ram.is_empty() {
                        let wrapped = idx % self.ram.len();
                        self.ram[wrapped] = val;
                    }
                }
                Tpp1Mapping::RtcLatched => {
                    if let Some(rtc) = rtc.as_mut() {
                        rtc.write_latched(addr, val);
                    }
                }
                _ => {}
            },
            _ => {}
        }
    }

    fn wrap_ram_index(&self, idx: usize) -> usize {
        if self.ram.is_empty() {
            0
        } else {
            idx % self.ram.len()
        }
    }

    fn read_ram_wrapped(&self, idx: usize) -> u8 {
        if self.ram.is_empty() {
            0xFF
        } else {
            self.ram[self.wrap_ram_index(idx)]
        }
    }

    fn ram_index(&self, addr: u16) -> usize {
        let ram_bank_count = if self.ram.is_empty() {
            0
        } else {
            (self.ram.len().saturating_add(0x1FFF)) / 0x2000
        };
        let idx = match &self.mbc_state {
            MbcState::NoMbc => addr as usize - 0xA000,
            MbcState::Mbc2 { .. } => (addr as usize - 0xA000) & 0x01FF,
            MbcState::Mbc1 { ram_bank, mode, .. } => {
                if *mode == 0 {
                    addr as usize - 0xA000
                } else {
                    let bank = if ram_bank_count == 0 {
                        0
                    } else {
                        (*ram_bank as usize) % ram_bank_count
                    };
                    bank * 0x2000 + addr as usize - 0xA000
                }
            }
            MbcState::Mbc3 { ram_bank, .. } => {
                ((*ram_bank as usize) & 0x03) * 0x2000 + addr as usize - 0xA000
            }
            MbcState::Mbc30 { ram_bank, .. } => {
                ((*ram_bank as usize) & 0x07) * 0x2000 + addr as usize - 0xA000
            }
            MbcState::Mbc5 { ram_bank, .. } => {
                (*ram_bank as usize) * 0x2000 + addr as usize - 0xA000
            }
            MbcState::Tpp1 { mr2, .. } => (*mr2 as usize) * 0x2000 + addr as usize - 0xA000,
            MbcState::Unknown => addr as usize - 0xA000,
        };
        self.wrap_ram_index(idx)
    }

    /// Whether the cartridge header declares battery-backed storage.
    pub fn has_battery(&self) -> bool {
        match &self.mbc_state {
            MbcState::Tpp1 { has_battery, .. } => *has_battery,
            _ => matches!(
                self.cart_type,
                0x03 | 0x06 | 0x09 | 0x0F | 0x10 | 0x13 | 0x1B | 0x1E
            ),
        }
    }

    /// Whether this cartridge includes an emulated real-time clock.
    pub fn has_rtc(&self) -> bool {
        match &self.mbc_state {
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
    /// Battery images store the fraction of a second independently of the rate.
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
    /// Physical cartridge RAM in bank order, including batteryless RAM.
    pub fn ram(&self) -> &[u8] {
        &self.ram
    }
    /// Complete immutable ROM bytes, including any in-memory debugger patches.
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
        self.rom.get(0x146) == Some(&3) && self.rom.get(0x14b) == Some(&0x33)
    }

    /// Capture battery contents for host-managed storage. Supply a fixed
    /// timestamp for reproducible bytes. Returns `None` for a volatile cartridge.
    pub fn export_battery(&self, timestamp: SystemTime) -> Option<BatteryImage> {
        if !self.has_battery() && !self.has_rtc() {
            return None;
        }
        let rtc = match &self.mbc_state {
            MbcState::Mbc3 { rtc: Some(rtc), .. } | MbcState::Mbc30 { rtc: Some(rtc), .. } => {
                Some(rtc.serialize(timestamp))
            }
            MbcState::Tpp1 { rtc: Some(rtc), .. } => Some(rtc.serialize(timestamp)),
            _ => None,
        };
        Some(BatteryImage {
            ram: self.ram.clone(),
            rtc,
        })
    }

    /// Restore a battery image atomically in memory. Mapper selection and
    /// file paths are preserved. The caller selects the offline-time policy.
    ///
    /// # Errors
    /// Rejects volatile cartridges, mismatched SRAM sizes, and missing,
    /// unexpected or invalid RTC sidecars before changing the running cartridge.
    pub fn import_battery(&mut self, image: &BatteryImage, clock: BatteryClock) -> io::Result<()> {
        let invalid = crate::save_state::invalid;
        if (!self.has_battery() && !self.has_rtc())
            || image.ram.len() != self.ram.len()
            || image.rtc.is_some() != self.has_rtc()
        {
            return Err(invalid("Battery image does not match cartridge RAM or RTC"));
        }
        if let Some(bytes) = image.rtc.as_deref() {
            macro_rules! restore_clock {
                ($rtc:expr) => {{
                    let mut candidate = $rtc.clone();
                    if !candidate.load_from_bytes(bytes) {
                        return Err(invalid("Invalid battery RTC data"));
                    }
                    candidate.dot_remainder = 0;
                    if let BatteryClock::CatchUpTo(time) = clock {
                        candidate.sync_wall(time);
                    }
                    candidate.latch();
                    *$rtc = candidate;
                }};
            }
            match &mut self.mbc_state {
                MbcState::Mbc3 { rtc: Some(rtc), .. } | MbcState::Mbc30 { rtc: Some(rtc), .. } => {
                    restore_clock!(rtc)
                }
                MbcState::Tpp1 { rtc: Some(rtc), .. } => restore_clock!(rtc),
                _ => unreachable!("checked timer capability"),
            }
        }
        self.ram.copy_from_slice(&image.ram);
        Ok(())
    }

    /// Persist battery-backed RAM (and RTC state) to disk if a save path is set.
    pub fn save_ram(&mut self) -> io::Result<()> {
        use crate::persistence::StagedFile;

        let ram = self
            .save_path
            .as_deref()
            .filter(|_| self.has_battery() && !self.ram.is_empty())
            .map(|path| StagedFile::new(path, &self.ram))
            .transpose()?;
        let now = SystemTime::now();
        let clock = match &self.mbc_state {
            MbcState::Mbc3 { rtc: Some(rtc), .. } | MbcState::Mbc30 { rtc: Some(rtc), .. } => {
                Some(rtc.serialize(now))
            }
            MbcState::Tpp1 { rtc: Some(rtc), .. } => Some(rtc.serialize(now)),
            _ => None,
        };
        let clock = self
            .rtc_path
            .as_deref()
            .zip(clock)
            .map(|(path, bytes)| StagedFile::new(path, &bytes))
            .transpose()?;
        // Finish both writes before replacing either previous file.
        if let Some(ram) = ram {
            ram.persist()?;
        }
        if let Some(clock) = clock {
            clock.persist()?;
            match &mut self.mbc_state {
                MbcState::Mbc3 { rtc: Some(rtc), .. } | MbcState::Mbc30 { rtc: Some(rtc), .. } => {
                    rtc.mark_persisted(now)
                }
                MbcState::Tpp1 { rtc: Some(rtc), .. } => rtc.mark_persisted(now),
                _ => {}
            }
        }
        Ok(())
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

    fn mbc_type(&self) -> MbcType {
        if self.data.len() < 0x150 {
            return MbcType::NoMbc;
        }
        if self.is_tpp1() {
            return MbcType::Tpp1;
        }
        let cart = self.data.get(0x0147).copied().unwrap_or(0);
        match cart {
            0x00 | 0x08 | 0x09 => MbcType::NoMbc,
            0x01..=0x03 => MbcType::Mbc1,
            0x05 | 0x06 => MbcType::Mbc2,
            0x0F..=0x13 => {
                // Treat large MBC3 carts (ROM > 2MB or RAM > 32KB) as MBC30.
                if self.data.len() > 0x200000 || self.ram_size() > 0x8000 {
                    MbcType::Mbc30
                } else {
                    MbcType::Mbc3
                }
            }
            0x19..=0x1E => MbcType::Mbc5,
            other => MbcType::Unknown(other),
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
        matches!(self.cart_type(), 0x0F | 0x10)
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

        // MBC2 has 512x4-bit internal RAM regardless of header RAM size.
        if matches!(self.cart_type(), 0x05 | 0x06) {
            return 0x200;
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
#[path = "../tests/unit/cartridge/tests.rs"]
mod tests;

#[cfg(test)]
#[path = "../tests/unit/cartridge/cartridge.rs"]
mod cartridge_tests;
