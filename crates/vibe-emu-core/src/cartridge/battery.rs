//! Battery interchange. A file-backed cartridge has one writable target, the
//! .sav file. Separate clocks are import sources only.
use super::{
    BatteryClock, BatteryImage, Cartridge, Mbc3Rtc, MbcState, RTC_CYCLES_PER_SECOND, RtcRegisters,
    Tpp1Rtc, Tpp1RtcRegisters, elapsed_rtc_cycles, hudson, mbc6,
};
use crate::{persistence::StagedFile, save_state::invalid};
use std::{
    fs,
    io::{self, Read},
    path::Path,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

// https://bgb.bircd.org/rtcsave.html
// Five little-endian 32-bit words per register set, followed by a Unix
// timestamp. Older VBA files store only its low 32 bits.
const NO_TIMESTAMP: u64 = 0x7fff_ffff_7fff_ffff;
const MBC3_FOOTER: usize = 48;
const TPP1_FOOTER: usize = 20;
const HUC3_COMPACT: usize = 17;
const HUC3_FOOTER: usize = 128 + 8;
const HUC3_NATIVE: usize = 9 + HUC3_FOOTER;

fn seconds(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn timestamp(bytes: &[u8]) -> io::Result<SystemTime> {
    let mut raw = [0u8; 8];
    raw[..bytes.len()].copy_from_slice(bytes);
    UNIX_EPOCH
        .checked_add(Duration::from_secs(u64::from_le_bytes(raw)))
        .ok_or_else(|| invalid("RTC timestamp is out of range"))
}

// Host-managed clocks have a versioned header and store the oscillator
// phase in nanoseconds. Use the same reader for old vibeEmu sidecars.
fn native_header(magic: &[u8; 5], time: SystemTime, phase: u32, divisor: u32) -> Vec<u8> {
    let mut data = Vec::with_capacity(23);
    data.extend_from_slice(magic);
    data.extend_from_slice(&seconds(time).to_le_bytes());
    // Choose the first whole nanosecond of this tick. On import a clock
    // with a different calibration counts only complete ticks. Extremely
    // slow clocks can have more ticks than representable nanoseconds.
    let nanos = (u64::from(phase) * 1_000_000_000)
        .div_ceil(u64::from(divisor))
        .min(999_999_999);
    data.extend_from_slice(&(nanos as u32).to_le_bytes());
    data
}

fn native_time(data: &[u8], magic: &[u8; 5], divisor: u32) -> io::Result<(SystemTime, u32)> {
    let nanos = u32::from_le_bytes(data[13..17].try_into().unwrap());
    if &data[..5] != magic || nanos >= 1_000_000_000 || data[data.len() - 1] > 3 {
        return Err(invalid("Invalid native clock header, phase or flags"));
    }
    let phase = u64::from(nanos) * u64::from(divisor) / 1_000_000_000;
    Ok((timestamp(&data[5..13])?, phase as u32))
}

impl RtcRegisters {
    fn from_fields([seconds, minutes, hours, day, flags]: [u8; 5]) -> io::Result<Self> {
        // Games can write seconds 60–63, minutes 60–63 and hours 24–31.
        if seconds > 63 || minutes > 63 || hours > 31 || flags & !0xc1 != 0 {
            return Err(invalid("Invalid MBC3 register bits"));
        }
        Ok(Self {
            seconds,
            minutes,
            hours,
            days: u16::from(day) | (u16::from(flags & 1) << 8),
            halt: flags & 0x40 != 0,
            carry: flags & 0x80 != 0,
        })
    }

    fn from_words(bytes: &[u8]) -> io::Result<Self> {
        let mut fields = [0; 5];
        for (field, word) in fields.iter_mut().zip(bytes.as_chunks::<4>().0) {
            if word[1..] != [0; 3] {
                return Err(invalid("Invalid padding in MBC3 save footer"));
            }
            *field = word[0];
        }
        Self::from_fields(fields)
    }

    fn append_words(&self, save: &mut Vec<u8>) {
        for byte in [
            self.seconds,
            self.minutes,
            self.hours,
            self.days as u8,
            self.control_byte(),
        ] {
            save.extend_from_slice(&u32::from(byte).to_le_bytes());
        }
    }
}

impl Mbc3Rtc {
    pub(super) fn serialize(&self, time: SystemTime) -> Vec<u8> {
        let mut data = native_header(b"RTC1\x01", time, self.subsecond_cycles, self.divisor());
        data.extend_from_slice(&[self.regs.seconds, self.regs.minutes, self.regs.hours]);
        data.extend_from_slice(&self.regs.days.to_le_bytes());
        data.push(self.regs.control_byte() >> 6);
        data
    }

    fn append_footer(&self, save: &mut Vec<u8>, time: SystemTime) {
        self.regs.append_words(save);
        let latched = if self.latched_active {
            self.latched
        } else {
            self.regs
        };
        latched.append_words(save);
        save.extend_from_slice(&seconds(time).to_le_bytes());
    }

    pub(super) fn restore(
        &mut self,
        data: &[u8],
        clock: BatteryClock,
        sidecar: bool,
    ) -> io::Result<()> {
        self.dot_remainder = 0;
        let mut catch_up = true;
        match data.len() {
            44 | MBC3_FOOTER => {
                self.regs = RtcRegisters::from_words(&data[..20])?;
                self.latched = RtcRegisters::from_words(&data[20..40])?;
                self.latched_active = true;
                self.subsecond_cycles = 0;
                if data[40..] == NO_TIMESTAMP.to_le_bytes() {
                    catch_up = false;
                } else {
                    self.last_update = timestamp(&data[40..])?;
                }
            }
            32 if sidecar => {
                // SameBoy 1.0.2 libretro saves GB_SECTION(rtc) verbatim. Only
                // accept its little-endian 32-byte layout with zero padding.
                let (time, phase) = sameboy_section(data, self.divisor())?;
                if data[28] != 0 {
                    return Err(invalid("Unexpected TPP1 flags in MBC3 clock"));
                }
                self.regs = RtcRegisters::from_fields(data[..5].try_into().unwrap())?;
                self.latched = RtcRegisters::from_fields(data[5..10].try_into().unwrap())?;
                self.latched_active = true;
                self.last_update = time;
                self.subsecond_cycles = phase;
            }
            12 if sidecar => {
                return Err(invalid(
                    "Possible BGB legacy clock. Resave with BGB's RTC in SAV option or import with the original UTC offset",
                ));
            }
            23 if sidecar => {
                (self.last_update, self.subsecond_cycles) =
                    native_time(data, b"RTC1\x01", self.divisor())?;
                if data[21] > 1 {
                    return Err(invalid("Invalid MBC3 day counter"));
                }
                self.regs = RtcRegisters::from_fields([
                    data[17],
                    data[18],
                    data[19],
                    data[20],
                    data[21] | (data[22] << 6),
                ])?;
                self.latched_active = false;
            }
            _ => return Err(invalid("Unrecognized MBC3 clock format")),
        }
        if catch_up && let BatteryClock::CatchUpTo(now) = clock {
            self.sync_wall(now);
        }
        // Native RTC1 stores only the live registers. The portable formats
        // also preserve the game's last latch, which never advances offline.
        if !self.latched_active {
            self.latch();
        }
        Ok(())
    }
}

// SameBoy libretro returns the raw RTC section as RETRO_MEMORY_RTC.
// https://github.com/LIJI32/SameBoy/blob/v1.0.2/Core/gb.h
fn sameboy_section(data: &[u8], divisor: u32) -> io::Result<(SystemTime, u32)> {
    let cycles = u32::from_le_bytes(data[24..28].try_into().unwrap());
    let rate = 2 * RTC_CYCLES_PER_SECOND;
    if data[10..16] != [0; 6] || data[29..] != [0; 3] || cycles >= rate || data == [0; 32] {
        return Err(invalid("Unsupported SameBoy RTC layout or clock rate"));
    }
    let phase = u64::from(cycles) * u64::from(divisor) / u64::from(rate);
    Ok((timestamp(&data[16..24])?, phase as u32))
}

impl Tpp1Rtc {
    pub(super) fn serialize(&self, time: SystemTime) -> Vec<u8> {
        let mut data = native_header(
            b"TPP1\x01",
            time,
            self.subsecond_cycles,
            RTC_CYCLES_PER_SECOND,
        );
        data.extend_from_slice(&[
            self.regs.rtcw,
            self.regs.rtcdh,
            self.regs.rtcm,
            self.regs.rtcs,
        ]);
        data.push(self.mr4_bits() >> 2);
        data
    }

    // SameBoy standalone stores TPP1 1.0 with big-endian magic/version,
    // little-endian time and the four live bytes in cartridge address order.
    // https://github.com/LIJI32/SameBoy/blob/v1.0.2/Core/gb.c
    fn append_footer(&self, save: &mut Vec<u8>, time: SystemTime) {
        save.extend_from_slice(b"TPP1\x01\x00");
        save.extend_from_slice(&[self.mr4_bits(), 0]);
        save.extend_from_slice(&seconds(time).to_le_bytes());
        save.extend_from_slice(&[
            self.regs.rtcw,
            self.regs.rtcdh,
            self.regs.rtcm,
            self.regs.rtcs,
        ]);
    }

    pub(super) fn restore(
        &mut self,
        data: &[u8],
        clock: BatteryClock,
        sidecar: bool,
    ) -> io::Result<()> {
        self.dot_remainder = 0;
        let mut keep_latch = false;
        match data.len() {
            TPP1_FOOTER if &data[..6] == b"TPP1\x01\x00" && data[6] & 0xf0 == 0 && data[7] == 0 => {
                self.running = data[6] & 4 != 0;
                self.overflow = data[6] & 8 != 0;
                self.last_update = timestamp(&data[8..16])?;
                self.subsecond_cycles = 0;
                self.regs = Tpp1RtcRegisters {
                    rtcw: data[16],
                    rtcdh: data[17],
                    rtcm: data[18],
                    rtcs: data[19],
                };
            }
            32 if sidecar => {
                let (time, phase) = sameboy_section(data, RTC_CYCLES_PER_SECOND)?;
                if data[4] != 0 || data[9] != 0 || data[28] & 0xf0 != 0 {
                    return Err(invalid("Invalid SameBoy TPP1 clock"));
                }
                self.last_update = time;
                self.subsecond_cycles = phase;
                self.running = data[28] & 4 != 0;
                self.overflow = data[28] & 8 != 0;
                let fields = |offset: usize| Tpp1RtcRegisters {
                    rtcs: data[offset],
                    rtcm: data[offset + 1],
                    rtcdh: data[offset + 2],
                    rtcw: data[offset + 3],
                };
                self.regs = fields(0);
                self.latched = fields(5);
                keep_latch = true;
            }
            22 if sidecar => {
                (self.last_update, self.subsecond_cycles) =
                    native_time(data, b"TPP1\x01", RTC_CYCLES_PER_SECOND)?;
                self.regs = Tpp1RtcRegisters {
                    rtcw: data[17],
                    rtcdh: data[18],
                    rtcm: data[19],
                    rtcs: data[20],
                };
                self.running = data[21] & 1 != 0;
                self.overflow = data[21] & 2 != 0;
            }
            _ => return Err(invalid("Unrecognized TPP1 clock format")),
        }
        if let BatteryClock::CatchUpTo(now) = clock {
            self.sync_wall(now);
        }
        if !keep_latch {
            self.latch();
        }
        Ok(())
    }
}

// HuC-3 files with the mGBA footer contain all 256 nibbles and the
// timestamp of the last minute tick. SameBoy uses a compact 17-byte
// layout instead. See https://github.com/LIJI32/SameBoy/blob/master/BESS.md
// and https://github.com/mgba-emu/mgba/blob/master/include/mgba/internal/gb/mbc.h.
impl hudson::Clock {
    fn append_footer(&self, save: &mut Vec<u8>, time: SystemTime, native: bool) {
        let mut instant = seconds(time);
        if native {
            save.extend_from_slice(b"HUC3\x01");
            save.extend_from_slice(&self.ticks.to_le_bytes());
        } else {
            instant = instant.saturating_sub(u64::from(self.ticks / RTC_CYCLES_PER_SECOND));
        }
        save.extend(
            self.cells
                .as_chunks::<2>()
                .0
                .iter()
                .map(|[low, high]| low | high << 4),
        );
        save.extend_from_slice(&instant.to_le_bytes());
    }

    fn from_save(bytes: &[u8], clock: BatteryClock, sidecar: bool) -> io::Result<Self> {
        let mut rtc = Self::default();
        let data = if sidecar && bytes.len() == HUC3_NATIVE && bytes.starts_with(b"HUC3\x01") {
            rtc.ticks = u32::from_le_bytes(bytes[5..9].try_into().unwrap());
            if !rtc.valid(RTC_CYCLES_PER_SECOND) {
                return Err(invalid("Invalid HuC-3 clock phase"));
            }
            &bytes[9..]
        } else {
            bytes
        };
        let saved = match data.len() {
            HUC3_FOOTER => {
                for (pair, &packed) in rtc.cells.as_chunks_mut::<2>().0.iter_mut().zip(data) {
                    *pair = [packed & 15, packed >> 4];
                }
                timestamp(&data[128..])?
            }
            HUC3_COMPACT => {
                let word = |i: usize| u16::from_le_bytes([data[i], data[i + 1]]);
                if data[16] > 1 || [8, 10, 12, 14].iter().any(|&i| word(i) > 4095) {
                    return Err(invalid("Invalid HuC-3 clock or event"));
                }
                rtc.restore_counters(word(8), word(10), word(12), word(14), data[16]);
                timestamp(&data[..8])?
            }
            _ => return Err(invalid("Unrecognized HuC-3 clock format")),
        };
        if let BatteryClock::CatchUpTo(now) = clock {
            rtc.advance(elapsed_rtc_cycles(
                now.duration_since(saved).unwrap_or_default(),
            ));
        }
        Ok(rtc)
    }
}

// BGB 1.6.7's optional 12-byte sidecar is a local wall-clock origin
// (days since 1899-12-30, little-endian f64) and a 32-bit halt flag.
// The 512-day carry adds a second 512-day range to the encoded age.
// A file name and length alone cannot identify the writer's time zone.
impl BatteryImage {
    /// Convert BGB's legacy 12-byte MBC3 clock using the original save time.
    ///
    /// Use this only for a raw SRAM file with a known BGB sidecar. If the
    /// `.sav` already includes a clock, use [`Cartridge::import_sav`] instead.
    /// `saved_at` is the instant BGB wrote the file. `utc_offset_seconds` is
    /// the writer's local offset east of UTC at that instant (e.g. −18,000
    /// for UTC−05:00). A copied file's modification time may be misleading.
    /// Apply [`BatteryClock::CatchUpTo`] on import to include offline time.
    ///
    /// # Errors
    /// Rejects invalid lengths, flags, offsets and unrepresentable clock ages.
    pub fn from_bgb_legacy(
        ram: Vec<u8>,
        sidecar: &[u8],
        saved_at: SystemTime,
        utc_offset_seconds: i32,
    ) -> io::Result<Self> {
        if sidecar.len() != 12 || utc_offset_seconds.unsigned_abs() >= 86_400 {
            return Err(invalid(
                "Expected a 12-byte BGB clock and a UTC offset of less than a day",
            ));
        }
        let origin_days = f64::from_le_bytes(sidecar[..8].try_into().unwrap());
        let halt = u32::from_le_bytes(sidecar[8..].try_into().unwrap());
        let local = saved_at
            .duration_since(UNIX_EPOCH)
            .map_err(|_| invalid("BGB save time predates the Unix epoch"))?
            .as_secs_f64()
            + f64::from(utc_offset_seconds);
        let age = (local - (origin_days - 25_569.0) * 86_400.0).round();
        if halt > 1 || !(0.0..1024.0 * 86_400.0).contains(&age) {
            return Err(invalid("Invalid BGB clock flags, origin or save time"));
        }
        let age = age as u32;
        let days = age / 86_400;
        let mut rtc = Mbc3Rtc::new(saved_at);
        rtc.regs = RtcRegisters {
            seconds: (age % 60) as u8,
            minutes: (age / 60 % 60) as u8,
            hours: (age / 3600 % 24) as u8,
            days: (days & 511) as u16,
            carry: days >= 512,
            halt: halt != 0,
        };
        Ok(Self {
            ram,
            rtc: Some(rtc.serialize(saved_at)),
        })
    }
}

fn read_optional_file(path: &Path, max_len: usize) -> io::Result<Option<Vec<u8>>> {
    let file = match fs::File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    let mut bytes = Vec::new();
    file.take(max_len as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > max_len {
        return Err(invalid(&format!("Save is too large: {}", path.display())));
    }
    Ok(Some(bytes))
}

impl Cartridge {
    // Older SRAM files can be short, but bank-aligned data followed by
    // another cartridge's clock must not be mistaken for a partial bank.
    // For structured flash and serial storage, use only recognized lengths.
    fn needs_sav_parser(&self, size: usize) -> bool {
        let ram = self.saved_ram_len();
        if size == 0 {
            return false;
        }
        match self.mbc_state {
            MbcState::Mbc6(_) | MbcState::Mbc7(_) => true,
            MbcState::HuC3(_) => size != ram,
            _ => {
                size > ram || (size < ram && matches!(size % 8192, 44 | MBC3_FOOTER | TPP1_FOOTER))
            }
        }
    }

    /// Load a ROM and its adjacent battery save, advancing the live clock to host time.
    ///
    /// A clock appended to `.sav` takes precedence over a separate `.rtc`.
    /// Raw or short SRAM files can use a supported sidecar (see
    /// [`Self::import_battery`]). Short files populate the start of SRAM.
    /// MBC6 and MBC7 require the sizes described by [`Self::import_sav`].
    /// HuC-3 accepts full SRAM with a footer or a separate clock.
    /// [`Self::save_ram`] writes only the combined `.sav` file.
    ///
    /// # Errors
    /// Reports I/O failures, invalid cartridge headers and unrecognized clock data.
    /// Missing saves are normal on the first launch. For a legacy BGB sidecar
    /// without a footer, use [`BatteryImage::from_bgb_legacy`] with the original
    /// local time information.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use vibe_emu_core::Cartridge;
    /// let cart = Cartridge::from_file("game.gb")?;
    /// println!("Loaded {}", cart.title());
    /// # Ok::<(), std::io::Error>(())
    /// ```
    pub fn from_file<P: AsRef<Path>>(path: P) -> io::Result<Self> {
        let path = path.as_ref();
        let mut cart = Self::try_from_bytes(fs::read(path)?)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        if cart.has_battery() || cart.has_rtc() {
            let save_path = path.with_extension("sav");
            if save_path == path {
                return Err(invalid("The ROM and save paths must differ"));
            }
            let len = cart.saved_ram_len();
            let (max_footer, max_sidecar) = match cart.mbc_state {
                MbcState::HuC3(_) => (HUC3_FOOTER, HUC3_NATIVE),
                _ => (MBC3_FOOTER, MBC3_FOOTER),
            };
            let save = read_optional_file(&save_path, len + max_footer)?.unwrap_or_default();
            let clock = BatteryClock::CatchUpTo(SystemTime::now());
            if cart.needs_sav_parser(save.len()) {
                cart.import_sav(&save, clock).map_err(|err| {
                    invalid(&format!("Cannot load {}: {err}", save_path.display()))
                })?;
            } else {
                cart.ram[..save.len()].copy_from_slice(&save);
                if cart.has_rtc() {
                    let sidecar = path.with_extension("rtc");
                    if let Some(bytes) = read_optional_file(&sidecar, max_sidecar)? {
                        cart.restore_clock(&bytes, clock, true).map_err(|err| {
                            invalid(&format!("Cannot load {}: {err}", sidecar.display()))
                        })?;
                    }
                }
            }
            cart.save_path = Some(save_path);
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

    fn saved_ram_len(&self) -> usize {
        if self.has_battery() {
            self.ram.len()
        } else {
            0
        }
    }

    /// Create a portable `.sav` with physical battery RAM followed by any clock.
    ///
    /// MBC3 and MBC30 use the [48-byte BGB/VBA footer](https://bgb.bircd.org/rtcsave.html).
    /// TPP1 uses SameBoy's 20-byte footer. HuC-3 writes an mGBA-compatible
    /// 136-byte footer with the last minute boundary. MBC6 and MBC7 use the
    /// layout in [`Self::ram`]. The timestamp has whole-second
    /// precision. [`Self::export_battery`] retains fractional clock progress.
    /// Returns `None` for a cartridge with neither a battery nor a clock.
    pub fn export_sav(&self, timestamp: SystemTime) -> Option<Vec<u8>> {
        if !self.has_battery() && !self.has_rtc() {
            return None;
        }
        let len = self.saved_ram_len();
        let mut save = Vec::with_capacity(len + if self.has_rtc() { HUC3_FOOTER } else { 0 });
        save.extend_from_slice(&self.ram[..len]);
        match &self.mbc_state {
            MbcState::Mbc3 { rtc: Some(rtc), .. } | MbcState::Mbc30 { rtc: Some(rtc), .. } => {
                rtc.append_footer(&mut save, timestamp)
            }
            MbcState::Tpp1 { rtc: Some(rtc), .. } => rtc.append_footer(&mut save, timestamp),
            MbcState::HuC3(m) => m.clock.append_footer(&mut save, timestamp, false),
            _ => {}
        }
        Some(save)
    }

    /// Restore a portable save without changing the backing file path.
    ///
    /// Timed cartridges require a footer. Both 44-byte and 48-byte MBC3 footers
    /// are accepted. HuC-3 also accepts SameBoy's 17-byte footer. MBC6 accepts
    /// SRAM alone or with main flash, leaving omitted flash storage intact.
    /// For separate SRAM and clock data use [`Self::import_battery`].
    ///
    /// # Errors
    /// Rejects missing or unknown data and size mismatches before installing either
    /// the RAM or clock. Save files carry no ROM identity.
    ///
    /// # Examples
    ///
    /// ```
    /// use std::time::UNIX_EPOCH;
    /// use vibe_emu_core::{Cartridge, cartridge::BatteryClock};
    /// let mut rom = vec![0; 0x8000];
    /// rom[0x147] = 0x10; // MBC3 with a timer, RAM and battery
    /// rom[0x149] = 2;    // 8 KiB of RAM
    /// let mut cart = Cartridge::try_from_bytes(rom)?;
    /// let save = cart.export_sav(UNIX_EPOCH).unwrap();
    /// assert_eq!(save.len(), 8192 + 48);
    /// cart.import_sav(&save, BatteryClock::Emulated)?;
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn import_sav(&mut self, save: &[u8], clock: BatteryClock) -> io::Result<()> {
        let len = self.saved_ram_len();
        if matches!(self.mbc_state, MbcState::Mbc6(_))
            && matches!(save.len(), mbc6::SRAM | mbc6::HIDDEN)
        {
            self.ram[..save.len()].copy_from_slice(save);
            return Ok(());
        }
        if (!self.has_battery() && !self.has_rtc()) || save.len() < len {
            return Err(invalid("Save does not match cartridge RAM"));
        }
        let (ram, footer) = save.split_at(len);
        if self.has_rtc() {
            self.restore_clock(footer, clock, false)?;
        } else if !footer.is_empty() {
            return Err(invalid("Unexpected data after cartridge RAM"));
        }
        self.ram[..len].copy_from_slice(ram);
        Ok(())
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
            MbcState::HuC3(m) => {
                let mut bytes = Vec::with_capacity(HUC3_NATIVE);
                m.clock.append_footer(&mut bytes, timestamp, true);
                Some(bytes)
            }
            _ => None,
        };
        Some(BatteryImage {
            ram: self.ram.clone(),
            rtc,
        })
    }

    /// Restore raw RAM and a separate clock atomically. Also accepts detached
    /// BGB/VBA or SameBoy footers, and the 32-byte little-endian SameBoy
    /// libretro RTC section at the nominal clock rate. An explicit offline
    /// time policy applies to live counters only.
    ///
    /// # Errors
    /// Rejects volatile cartridges, mismatched RAM sizes, and missing,
    /// unexpected or invalid clocks before changing the running cartridge.
    pub fn import_battery(&mut self, image: &BatteryImage, clock: BatteryClock) -> io::Result<()> {
        if (!self.has_battery() && !self.has_rtc())
            || image.ram.len() != self.ram.len()
            || (image.rtc.is_none() && self.has_rtc())
        {
            return Err(invalid("Battery image does not match cartridge RAM or RTC"));
        }
        if let Some(bytes) = image.rtc.as_deref() {
            self.restore_clock(bytes, clock, true)?;
        }
        self.ram.copy_from_slice(&image.ram);
        Ok(())
    }

    fn restore_clock(
        &mut self,
        bytes: &[u8],
        clock: BatteryClock,
        sidecar: bool,
    ) -> io::Result<()> {
        match &mut self.mbc_state {
            MbcState::Mbc3 { rtc: Some(rtc), .. } | MbcState::Mbc30 { rtc: Some(rtc), .. } => {
                let mut candidate = rtc.clone();
                candidate.restore(bytes, clock, sidecar)?;
                *rtc = candidate;
            }
            MbcState::Tpp1 { rtc: Some(rtc), .. } => {
                let mut candidate = rtc.clone();
                candidate.restore(bytes, clock, sidecar)?;
                *rtc = candidate;
            }
            MbcState::HuC3(m) => m.clock = hudson::Clock::from_save(bytes, clock, sidecar)?,
            _ => return Err(invalid("Cartridge has no clock")),
        }
        Ok(())
    }

    /// Atomically replace the adjacent `.sav` with a snapshot of nonvolatile storage.
    /// Buffer-backed cartridges have no path, so this is a no-op for them.
    ///
    /// # Errors
    /// Returns the filesystem error if staging or replacing the save fails.
    pub fn save_ram(&mut self) -> io::Result<()> {
        if let Some(path) = &self.save_path
            && let Some(bytes) = self.export_sav(SystemTime::now())
        {
            StagedFile::new(path, &bytes)?.persist()?;
        }
        Ok(())
    }
}
