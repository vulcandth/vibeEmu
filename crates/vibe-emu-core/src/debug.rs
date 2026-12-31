//! Passive inspection and explicit debugger edits at a machine boundary.
//!
//! A mapped peek follows boot, mapper and RAM bank selection, bypassing CPU
//! access restrictions on VRAM/OAM. It never drives either bus, advances time,
//! consumes device read effects or triggers a watchpoint. Physical regions
//! expose their backing bytes independently of the active mapping.
//!
//! To observe a running machine, [trace the bus](GameBoy::set_trace_observer),
//! [monitor the mixer](GameBoy::set_audio_monitor) or
//! [stop at a hardware condition](GameBoy::set_exception_watchpoints).
//! Use [`Editor::jump`] to resume at a different address.
//!
//! ```
//! use vibe_emu_core::{GameBoy, Model, debug::Region};
//!
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! let mut gb = GameBoy::new(Model::default());
//! gb.edit().write_u16(0xc000, 0x1234)?;
//! let view = gb.inspect();
//! assert_eq!(view.peek(0xc000), 0x34);
//! assert_eq!(&view.region(Region::WorkRam(0)).unwrap()[..2], &[0x34, 0x12]);
//! assert_eq!(gb.elapsed_dots(), 0);
//! # Ok(())
//! # }
//! ```

use crate::{
    GameBoy,
    cartridge::MbcType,
    gameboy::{BankMatch, Buttons, Player},
};
use std::fmt;

pub use crate::apu::{ApuDebugState, AudioMonitor};
pub use crate::mmu::{Sgb2BusCycle, Sgb2BusPins};
pub use crate::sgb::SgbLcdEvent;

/// Independently addressable memory storage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Region {
    /// Normalized boot image, including the cartridge-header hole on color models.
    Boot,
    /// A 16 KiB physical cartridge ROM bank (the last can be partial).
    Rom(u16),
    /// An 8 KiB chunk of [`crate::Cartridge::ram`], including flash and
    /// serial EEPROM. The last chunk can be shorter than 8 KiB.
    CartridgeRam(u8),
    /// A 4 KiB work RAM bank. Monochrome machines expose banks zero and one.
    WorkRam(u8),
    /// An 8 KiB video RAM bank. Monochrome machines expose bank zero.
    VideoRam(u8),
    /// The 160-byte sprite attribute table.
    Oam,
    /// The 127 bytes of high RAM below the interrupt-enable register.
    HighRam,
}

/// CPU registers and execution status sampled at the same boundary.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct CpuSnapshot {
    /// Accumulator.
    pub a: u8,
    /// Z/N/H/C flags in bits 7–4.
    pub f: u8,
    /// High byte of BC.
    pub b: u8,
    /// Low byte of BC.
    pub c: u8,
    /// High byte of DE.
    pub d: u8,
    /// Low byte of DE.
    pub e: u8,
    /// High byte of HL.
    pub h: u8,
    /// Low byte of HL.
    pub l: u8,
    /// Program counter.
    pub pc: u16,
    /// Stack pointer.
    pub sp: u16,
    /// Interrupt master enable.
    pub ime: bool,
    /// CPU is waiting in HALT.
    pub halted: bool,
    /// CPU is waiting in STOP.
    pub stopped: bool,
    /// CPU locked on an illegal opcode.
    pub faulted: bool,
    /// CGB double-speed CPU clock is selected.
    pub double_speed: bool,
    /// Elapsed LCD dot periods.
    pub dots: u64,
}

/// Interrupt requests, interrupt enables and divider/timer state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimerSnapshot {
    /// Raw interrupt request bits (IF).
    pub requested: u8,
    /// Enabled interrupt sources (IE).
    pub enabled: u8,
    /// Full CPU-clock divider, including its hidden low byte.
    pub div: u16,
    /// Divider in the LCD-dot domain.
    pub dot_div: u16,
    /// TIMA counter.
    pub tima: u8,
    /// TMA reload value.
    pub tma: u8,
    /// TAC configuration.
    pub tac: u8,
}

/// LCD controller status and current bank selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VideoSnapshot {
    /// LCDC master display enable.
    pub enabled: bool,
    /// Current hardware mode (0 HBlank, 1 VBlank, 2 OAM scan, 3 transfer).
    pub mode: u8,
    /// Internal scanline.
    pub line: u8,
    /// Elapsed dots within the current PPU mode.
    pub mode_dots: u16,
    /// Visible VRAM bank.
    pub bank: u8,
    /// CGB hardware is rendering in native color mode.
    pub native_color: bool,
}

/// Output schedule for one completed LCD scanline, available during HBlank.
/// All positions count LCD dots from zero at the start of the line.
/// See [`Inspector::line_timing`] and the [scroll example](GameBoy::set_trace_observer).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineTiming {
    /// Visible line (0–143).
    pub line: u8,
    /// True if pixel clocks were reconstructed from the scheduler's scroll,
    /// window and sprite stalls. False for a complete set of FIFO timestamps.
    pub reconstructed: bool,
    /// First HBlank dot. This varies with fine scrolling, window and OBJ fetches.
    pub hblank: u16,
    /// Output dot for each of the 160 visible pixels, from left to right.
    /// Gaps between consecutive entries are fetch stalls.
    pub pixels: [u16; 160],
}

/// Serial state between CPU steps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SerialSnapshot {
    /// Current SB shift register.
    pub data: u8,
    /// CPU-readable SC control bits.
    pub control: u8,
    /// A transfer is in progress.
    pub active: bool,
    /// Outgoing byte pending external clock pulses.
    pub external_byte: Option<u8>,
}

/// DMA activity, including remaining bytes in an active VRAM burst.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DmaSnapshot {
    /// OAM DMA is active.
    pub oam_active: bool,
    /// OAM DMA source page base.
    pub oam_source: u16,
    /// Remaining OAM DMA dot periods.
    pub oam_dots: u16,
    /// VRAM DMA source address.
    pub video_source: u16,
    /// VRAM DMA destination address.
    pub video_destination: u16,
    /// Remaining bytes of the current VRAM bus grant.
    pub burst_bytes: u16,
    /// A general or HBlank VRAM DMA transfer is armed.
    pub video_active: bool,
}

/// Mapper capabilities and bank registers. Mapped ROM windows are available
/// separately through [`Inspector::rom_mapping`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MapperSnapshot {
    /// Original debugger classification. New controllers use
    /// [`MbcType::Unknown`] with the header byte. Use
    /// [`crate::Cartridge::mapper_kind`] for the full controller type.
    pub kind: MbcType,
    /// Selected RAM bank, RTC register, or mapper-specific selector. On MBC6
    /// this is the 4 KiB bank in window A.
    pub ram_selector: u8,
    /// Whether external RAM access is enabled.
    pub ram_enabled: bool,
    /// Total physical ROM size.
    pub rom_bytes: usize,
    /// Total [`crate::Cartridge::ram`] storage size, including flash and EEPROM.
    pub ram_bytes: usize,
}

/// Super Game Boy command host and multiplayer status.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SgbSnapshot {
    /// Live command host (a borrowed border has no live command host).
    pub command_host: bool,
    /// Number of controllers requested by the game.
    pub players: u8,
    /// Currently multiplexed zero-based controller index.
    pub current_player: usize,
    /// Bit mask of unsupported commands encountered.
    pub unsupported_commands: u32,
}

/// Shared reference to a stopped-at-boundary machine. Creating a view is allocation-free.
#[derive(Clone, Copy)]
pub struct Inspector<'a>(pub(crate) &'a GameBoy);

impl<'a> Inspector<'a> {
    /// Whether the debugger has a complete write history since reset for
    /// [`crate::watchpoints::Exception::UninitializedRam`]. Enabling this
    /// check on a running machine or loading a save state leaves the history
    /// unavailable until reset. See [`GameBoy::set_exception_watchpoints`].
    pub fn tracking_ram_writes(&self) -> bool {
        self.0.mmu.watchpoints.tracking_ram()
    }

    /// Snapshot of CPU registers and execution status.
    pub fn cpu(self) -> CpuSnapshot {
        let c = &self.0.cpu;
        CpuSnapshot {
            a: c.a,
            f: c.f,
            b: c.b,
            c: c.c,
            d: c.d,
            e: c.e,
            h: c.h,
            l: c.l,
            pc: c.pc,
            sp: c.sp,
            ime: c.ime,
            halted: c.halted,
            stopped: c.stopped,
            faulted: c.faulted,
            double_speed: c.double_speed,
            dots: c.cycles,
        }
    }
    /// Read one mapped byte with passive debugger semantics. This includes
    /// active Game Genie substitutions. [`Region::Rom`] reads the underlying bytes.
    pub fn peek(self, address: u16) -> u8 {
        self.0.mmu.peek_byte(address)
    }
    /// Copy successive mapped bytes, wrapping from 0xffff to zero just like a 16-bit address.
    pub fn read(self, start: u16, output: &mut [u8]) {
        for (offset, byte) in output.iter_mut().enumerate() {
            *byte = self.peek(start.wrapping_add(offset as u16));
        }
    }
    /// Borrow a physical region. Absent storage and invalid bank numbers return `None`.
    pub fn region(self, region: Region) -> Option<&'a [u8]> {
        let m = &self.0.mmu;
        match region {
            Region::Boot => m.boot_rom.as_deref(),
            Region::Rom(bank) => m.cart.as_ref()?.rom.chunks(0x4000).nth(usize::from(bank)),
            Region::CartridgeRam(bank) => {
                m.cart.as_ref()?.ram.chunks(0x2000).nth(usize::from(bank))
            }
            Region::WorkRam(bank) if bank < 2 || m.is_cgb() => {
                m.wram.get(usize::from(bank)).map(|a| &a[..])
            }
            Region::VideoRam(bank) if bank == 0 || m.is_cgb() => {
                m.ppu.vram.get(usize::from(bank)).map(|a| &a[..])
            }
            Region::WorkRam(_) | Region::VideoRam(_) => None,
            Region::Oam => Some(&m.ppu.oam),
            Region::HighRam => Some(&m.hram),
        }
    }
    /// Current bank mapped into the switchable work RAM window at 0xd000.
    pub fn wram_bank(self) -> u8 {
        self.0.mmu.wram_bank as u8
    }
    /// Whether the boot ROM overlay is active.
    pub fn boot_mapped(self) -> bool {
        self.0.mmu.boot_mapped
    }

    /// Backing ROM for this logical address, including the lower MBC1 window.
    /// Bank numbers are in [`crate::cartridge::MapperKind::rom_bank_size`]
    /// units. Returns `None` outside ROM, including MBC6 windows set to
    /// flash. Use [`Self::peek`] to inspect the mapped flash.
    pub fn rom_mapping(self, address: u16) -> Option<BankMatch> {
        self.0.mmu.rom_mapping(address)
    }
    /// Native LCD image, contiguous and borrowed, before SGB composition.
    pub fn lcd_pixels(self) -> &'a [u32; crate::ppu::SCREEN_WIDTH * crate::ppu::SCREEN_HEIGHT] {
        self.0.mmu.ppu.framebuffer()
    }
    /// Currently configured display colors for the four monochrome LCD shades.
    pub fn dmg_palette(self) -> [u32; 4] {
        self.0.mmu.ppu.dmg_palette()
    }
    /// Four unmasked digital PCM samples in channel order, before mixing.
    pub fn pcm_samples(self) -> [u8; 4] {
        self.0.mmu.apu.channel_samples()
    }
    /// Most recent CPU cycle routed to the SGB2 cartridge connector.
    pub fn sgb2_bus(self) -> Option<Sgb2BusCycle> {
        self.0.mmu.last_sgb2_bus_cycle()
    }
    /// Divider, timer and interrupt registers.
    pub fn timer(self) -> TimerSnapshot {
        let m = &self.0.mmu;
        let t = &m.timer;
        TimerSnapshot {
            requested: m.if_reg,
            enabled: m.ie_reg,
            div: t.div,
            dot_div: m.dot_div,
            tima: t.tima,
            tma: t.tma,
            tac: t.tac,
        }
    }
    /// LCD timing and operating mode.
    pub fn video(self) -> VideoSnapshot {
        let p = &self.0.mmu.ppu;
        VideoSnapshot {
            enabled: p.lcd_enabled(),
            mode: p.mode(),
            line: p.ly(),
            mode_dots: p.mode_clock(),
            bank: p.vram_bank as u8,
            native_color: p.is_cgb_native_mode(),
        }
    }
    /// Internal scanline and zero-based dot, including blanking. Returns
    /// `None` while LCDC.7 is off. The internal line may differ from LY,
    /// including near the end of VBlank. For the position at a bus strobe
    /// use [`GameBoy::set_trace_observer`].
    pub fn lcd_position(self) -> Option<(u8, u16)> {
        self.0.mmu.ppu.lcd_position()
    }
    /// Inspect the current line once transfer has finished. Returns `None`
    /// outside visible HBlank or while the LCD is starting or completing
    /// a deferred render. [`LineTiming::reconstructed`] distinguishes
    /// scheduler estimates from complete monochrome FIFO timestamps.
    ///
    /// Poll at instruction boundaries and retain the lines you need. The
    /// [scroll example](GameBoy::set_trace_observer) shows how to obtain a
    /// schedule and compare it with [`Self::lcd_position`].
    pub fn line_timing(self) -> Option<LineTiming> {
        self.0.mmu.ppu.line_timing()
    }
    /// Four 0x00RRGGBB colors from one of eight CGB BG or OBJ palettes.
    pub fn color_palette(self, object: bool, palette: u8) -> Option<[u32; 4]> {
        let p = &self.0.mmu.ppu;
        (p.is_cgb() && palette < 8).then(|| {
            std::array::from_fn(|i| {
                if object {
                    p.ob_palette_color(palette.into(), i)
                } else {
                    p.bg_palette_color(palette.into(), i)
                }
            })
        })
    }
    /// Snapshot of power, DAC, length counters and channel activity for the four sound channels.
    pub fn audio(self) -> ApuDebugState {
        self.0.mmu.apu.debug_state()
    }
    /// Current mixer inputs and recent sample history when the host has
    /// enabled [audio monitoring](GameBoy::set_audio_monitor).
    pub fn audio_monitor(self) -> Option<AudioMonitor<'a>> {
        self.0.mmu.apu.monitor()
    }
    /// Serial registers and pending external transfer.
    pub fn serial(self) -> SerialSnapshot {
        let s = &self.0.mmu.serial;
        SerialSnapshot {
            data: s.read(0xff01),
            control: s.read(0xff02),
            active: s.transfer_active(),
            external_byte: s.pending_external_clock_outgoing(),
        }
    }
    /// Host button state before JOYP row selection.
    pub fn buttons(self, player: Player) -> Buttons {
        self.0.mmu.input.buttons(player)
    }
    /// Both OAM and CGB VRAM DMA engines.
    pub fn dma(self) -> DmaSnapshot {
        self.0.mmu.dma_snapshot()
    }
    /// Cartridge mapper and physical storage sizes, if a cartridge is loaded.
    pub fn mapper(self) -> Option<MapperSnapshot> {
        let c = self.0.mmu.cart.as_ref()?;
        Some(MapperSnapshot {
            kind: c.legacy_mbc_type(),
            ram_selector: c.current_ram_bank(),
            ram_enabled: c.ram_enabled(),
            rom_bytes: c.rom.len(),
            ram_bytes: c.ram.len(),
        })
    }
    /// Inspect MBC3, MBC30 and TPP1 clocks without latching or advancing them.
    /// For the HuC-3 time and event, use [`crate::Cartridge::huc3_clock`].
    pub fn rtc(self) -> Option<crate::cartridge::RtcSnapshot> {
        self.0.cartridge()?.rtc_snapshot()
    }
    /// Super Game Boy host status when the display is composed by an SGB host.
    pub fn sgb(self) -> Option<SgbSnapshot> {
        let s = self.0.mmu.ppu.sgb.as_ref()?;
        Some(SgbSnapshot {
            command_host: s.is_command_host(),
            players: s.player_count(),
            current_player: s.current_player(),
            unsupported_commands: s.unsupported_commands(),
        })
    }
}

/// Writable 16-bit CPU register pairs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Register {
    /// Accumulator and flags (the low four flag bits are always cleared).
    AF,
    /// General-purpose B and C.
    BC,
    /// General-purpose D and E.
    DE,
    /// General-purpose H and L.
    HL,
    /// Stack pointer.
    SP,
    /// Program counter. Updating it discards prefetched opcodes.
    PC,
}

/// A mapped debugger write has an invalid destination or crosses the end of memory.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EditError {
    /// Logical address supplied to the editor.
    pub address: u16,
    /// Reason the edit failed.
    pub reason: &'static str,
}
impl fmt::Display for EditError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:#06x}: {}", self.address, self.reason)
    }
}
impl std::error::Error for EditError {}

/// A physical bank is absent or the requested range exceeds its length.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegionError {
    /// Requested physical storage.
    pub region: Region,
    /// Starting byte offset within that bank.
    pub offset: usize,
}
impl fmt::Display for RegionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "range outside {:?} at offset {:#x}",
            self.region, self.offset
        )
    }
}
impl std::error::Error for RegionError {}

/// Explicit state edits at the current execution boundary.
pub struct Editor<'a>(&'a mut GameBoy);
impl Editor<'_> {
    /// Patch the visible ROM/RAM byte, or apply the normal register effect for
    /// I/O and cartridge RAM. No CPU cycles elapse. A disabled SRAM write is
    /// ignored by its mapper. ROM changes affect subsequent state identity
    /// and take place underneath any Game Genie substitutions.
    ///
    /// # Errors
    ///
    /// Fails for an absent ROM byte or unusable memory at `0xfea0..=0xfeff`.
    pub fn write(&mut self, address: u16, value: u8) -> Result<(), EditError> {
        self.0
            .mmu
            .debug_write_byte(address, value)
            .map_err(|reason| EditError { address, reason })
    }
    /// Write a little-endian word at a mapped address, wrapping at 0xffff.
    /// Preflights both byte addresses so an unmapped byte leaves memory unchanged.
    /// Each accepted I/O byte has the same device effects as [`Self::write`].
    ///
    /// # Errors
    ///
    /// Returns the first address rejected by the mapped write checks.
    pub fn write_u16(&mut self, address: u16, value: u16) -> Result<(), EditError> {
        self.write_checked(address, &value.to_le_bytes())
    }

    /// Write bytes in increasing CPU address order without advancing time.
    /// Checks the whole destination before writing. The range cannot wrap
    /// to zero. An empty slice does nothing.
    ///
    /// Each byte has the same mapping and side effects as [`Self::write`].
    /// For example, a cartridge with RAM disabled can ignore writes to RAM.
    /// Use [`Self::write_region`] to edit a physical bank directly.
    ///
    /// # Errors
    ///
    /// Returns [`EditError`] at the start address if the range would extend
    /// past `0xffff`, or at the first missing ROM byte or unusable address.
    ///
    /// # Examples
    ///
    /// ```
    /// use vibe_emu_core::{GameBoy, Model};
    ///
    /// # fn main() -> Result<(), vibe_emu_core::debug::EditError> {
    /// let mut gb = GameBoy::new(Model::default());
    /// gb.edit().write_bytes(0xc000, &[0x3e, 0x2a, 0xc9])?;
    /// assert_eq!(gb.inspect().peek(0xc001), 0x2a);
    /// assert_eq!(gb.elapsed_dots(), 0);
    /// # Ok(())
    /// # }
    /// ```
    pub fn write_bytes(&mut self, address: u16, values: &[u8]) -> Result<(), EditError> {
        if values.len() > usize::from(u16::MAX - address) + 1 {
            return Err(EditError {
                address,
                reason: "The edit extends past $FFFF",
            });
        }
        self.write_checked(address, values)
    }

    // Only write_u16 permits wrapping. Preflight first because a register
    // write can have effects that writing the old byte back cannot undo.
    fn write_checked(&mut self, address: u16, values: &[u8]) -> Result<(), EditError> {
        let destinations = (address..=u16::MAX).chain(0..address).take(values.len());
        for byte in destinations.clone() {
            if (byte < 0x8000 && self.0.inspect().rom_mapping(byte).is_none())
                || (0xfea0..=0xfeff).contains(&byte)
            {
                return Err(EditError {
                    address: byte,
                    reason: "No writable mapped byte",
                });
            }
        }
        for (byte, &value) in destinations.zip(values) {
            self.write(byte, value)?;
        }
        Ok(())
    }

    /// Write a contiguous physical region without changing mapper registers or
    /// generating CPU bus traffic. Bounds are checked before any byte is changed.
    /// ROM and boot edits change the identity used to validate save states.
    ///
    /// # Errors
    ///
    /// Fails if the selected storage is absent or the write exceeds its bounds.
    pub fn write_region(
        &mut self,
        region: Region,
        offset: usize,
        bytes: &[u8],
    ) -> Result<(), RegionError> {
        let m = &mut self.0.mmu;
        let storage: Option<&mut [u8]> = match region {
            Region::Boot => m.boot_rom.as_deref_mut(),
            Region::Rom(n) => m
                .cart
                .as_mut()
                .and_then(|c| c.rom.chunks_mut(0x4000).nth(n.into())),
            Region::CartridgeRam(n) => m
                .cart
                .as_mut()
                .and_then(|c| c.ram.chunks_mut(0x2000).nth(n.into())),
            Region::VideoRam(n) if n == 0 || m.is_cgb() => {
                m.ppu.vram.get_mut(usize::from(n)).map(|v| &mut v[..])
            }
            Region::WorkRam(n) if n < 2 || m.is_cgb() => {
                m.wram.get_mut(usize::from(n)).map(|v| &mut v[..])
            }
            Region::WorkRam(_) | Region::VideoRam(_) => None,
            Region::HighRam => Some(&mut m.hram),
            Region::Oam => Some(&mut m.ppu.oam),
        };
        let dest = storage
            .and_then(|s| s.get_mut(offset..)?.get_mut(..bytes.len()))
            .ok_or(RegionError { region, offset })?;
        dest.copy_from_slice(bytes);
        m.watchpoints.ram_patch(region, offset, bytes.len());
        Ok(())
    }
    /// Redirect the next instruction fetch, discarding any prefetched opcode
    /// and releasing HALT, STOP or illegal-opcode lockup without ticking the
    /// machine. The current memory mapping and pending interrupts are preserved.
    /// For an edit that keeps the CPU asleep, use [`Self::set_register`].
    ///
    /// # Examples
    ///
    /// ```
    /// use vibe_emu_core::GameBoy;
    ///
    /// let mut gb = GameBoy::default();
    /// gb.edit().write(0xff80, 0x76).unwrap(); // HALT in high RAM
    /// gb.edit().jump(0xff80);
    /// gb.step();
    /// assert!(gb.inspect().cpu().halted);
    /// let before = gb.elapsed_dots();
    /// gb.edit().jump(0xff90);
    /// assert!(!gb.inspect().cpu().halted);
    /// assert_eq!(gb.inspect().cpu().pc, 0xff90);
    /// assert_eq!(gb.elapsed_dots(), before);
    /// ```
    pub fn jump(&mut self, address: u16) {
        self.0.cpu.debug_jump(address, &mut self.0.mmu);
    }

    /// Change a register pair without executing an instruction.
    pub fn set_register(&mut self, register: Register, value: u16) {
        let c = &mut self.0.cpu;
        let [hi, lo] = value.to_be_bytes();
        match register {
            Register::AF => (c.a, c.f) = (hi, lo & 0xf0),
            Register::BC => (c.b, c.c) = (hi, lo),
            Register::DE => (c.d, c.e) = (hi, lo),
            Register::HL => (c.h, c.l) = (hi, lo),
            Register::SP => c.sp = value,
            Register::PC => c.debug_set_pc(value),
        }
    }
}

impl GameBoy {
    /// Borrow a passive machine inspector. Multiple inspectors may coexist.
    pub fn inspect(&self) -> Inspector<'_> {
        Inspector(self)
    }
    /// Mutably borrow the machine for explicit debugger edits.
    pub fn edit(&mut self) -> Editor<'_> {
        Editor(self)
    }
}

/// One CPU observation, delivered synchronously on the emulation thread.
/// Timestamps use elapsed LCD dots. Bus events describe the actual strobe,
/// including denied accesses; debugger peeks and edits produce no CPU events.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CpuEvent {
    /// An opcode has been selected for decode, including a previously prefetched byte.
    Instruction {
        /// Dot timestamp at decode.
        dot: u64,
        /// Address of the instruction.
        pc: u16,
        /// First opcode byte consumed.
        opcode: u8,
    },
    /// CPU read or write at the observed bus address.
    Bus {
        /// Dot timestamp of the access.
        dot: u64,
        /// Instruction responsible; interrupt-entry bus cycles have no instruction.
        pc: Option<u16>,
        /// Logical bus address.
        address: u16,
        /// Value read from or driven onto the bus.
        value: u8,
        /// True for writes, false for reads (including opcode fetches).
        write: bool,
    },
    /// A taken JR, JP, CALL, RET, RETI or RST, including transfers to fallthrough.
    Branch {
        /// Dot timestamp when the PC changed.
        dot: u64,
        /// Address of the branching instruction.
        pc: u16,
        /// Actual destination.
        target: u16,
    },
    /// Interrupt dispatch completed, possibly with a cancelled vector of zero.
    Interrupt {
        /// Dot timestamp after interrupt entry.
        dot: u64,
        /// Return address pushed on the stack.
        return_pc: u16,
        /// Destination selected by interrupt arbitration.
        vector: u16,
    },
}

/// Per-machine listener. Callbacks execute on the emulation thread; retain or
/// forward records in caller-owned storage. Dropping the listener ends capture.
pub type CpuObserver = Box<dyn FnMut(CpuEvent) + Send>;

/// Device driving a memory write. DMA transfers have a source address
/// instead of a CPU instruction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum WriteOrigin {
    /// CPU strobe, including interrupt entry and denied writes.
    Cpu {
        /// Instruction responsible, absent during interrupt entry.
        pc: Option<u16>,
    },
    /// Sprite DMA, with the source address of this byte.
    OamDma(u16),
    /// CGB general or HBlank DMA, with the source address of this byte.
    VideoDma(u16),
}

/// A write observed before it reaches the destination. The passive peek
/// includes read masks on I/O ports. The driven byte may differ from the
/// final contents, for example on a write to DIV or a blocked VRAM access.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemoryWrite {
    /// Elapsed machine dots, on the same clock as [`CpuEvent::Bus`].
    /// This timestamp remains available with the LCD disabled.
    pub dot: u64,
    /// Source and, for the CPU, instruction context.
    pub origin: WriteOrigin,
    /// Logical destination.
    pub address: u16,
    /// Mapped byte immediately before the write, using [`Inspector::peek`] semantics.
    /// DMA reports the previous byte at the actual destination, including
    /// the selected VRAM bank, even when CPU access is blocked.
    pub previous: u8,
    /// Value driven onto the bus.
    pub value: u8,
    /// Internal LCD line and dot at the strobe, absent when the LCD is off.
    pub lcd_position: Option<(u8, u16)>,
}

/// A single event on the detailed debugger timeline. Each bus strobe is
/// reported once. CPU writes appear as [`Self::Write`] with the old value.
/// See [`GameBoy::set_trace_observer`] for an example that filters writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum TraceEvent {
    /// An instruction, read, branch or interrupt from the CPU observer stream.
    Cpu {
        /// CPU observation with its elapsed-dot timestamp.
        event: CpuEvent,
        /// Internal LCD line and dot when the event occurred. Absent while
        /// the LCD is off, including the read that fetches the next opcode.
        lcd_position: Option<(u8, u16)>,
    },
    /// CPU or DMA write at the destination bus, before side effects.
    Write(MemoryWrite),
    /// The CPU has committed to interrupt entry, before the internal
    /// cycles and stack writes. Pair with [`CpuEvent::Interrupt`] for the
    /// actual duration and vector, which arbitration can still change.
    InterruptStart {
        /// Elapsed LCD dots at the start of entry.
        dot: u64,
        /// Internal LCD line and dot. Absent while the LCD is off.
        lcd_position: Option<(u8, u16)>,
    },
}

/// Optional synchronous listener for a CPU and DMA timeline.
/// Install or detach it with [`GameBoy::set_trace_observer`].
pub type TraceObserver = Box<dyn FnMut(TraceEvent) + Send>;

// Transient host state. Do not put the observer clock into save states or
// make emulation depend on whether a debugger is attached.
pub(crate) struct TraceListener {
    pub(crate) sink: TraceObserver,
    pub(crate) dot: u64,
}

/// Per-machine callback for events in a requested SGB1 scanline.
pub type SgbLcdObserver = Box<dyn FnMut(SgbLcdEvent) + Send>;

impl GameBoy {
    /// Stream the next eligible SGB1 background-only transfer on this scanline.
    /// A valid request replaces any outstanding request. Sprite/window activity
    /// can postpone delivery. The callback runs synchronously during rendering;
    /// the caller owns any capture buffer. Reset and restore cancel the request.
    /// Returns false for a different hardware model or a line outside 0..144.
    pub fn observe_sgb_line(&mut self, line: u8, observer: SgbLcdObserver) -> bool {
        self.mmu.ppu.observe_sgb_line(line, observer)
    }
    /// Capture four-channel [mixer input](Inspector::audio_monitor) at the
    /// audio sample rate, even with no stereo consumer (default 44,100 Hz).
    /// Pass `Some([false; 4])` to listen normally, or set individual entries
    /// to true to mute pulse 1, pulse 2, wave or noise on the host. This
    /// changes only future output. Game-visible registers are unaffected.
    ///
    /// Changing the mix preserves history. Reset, restore and reconnecting
    /// audio start a new history while retaining the mix. Pass `None` to
    /// release the history and resume listening to all four channels.
    ///
    /// # Examples
    ///
    /// Capture a pulse while it is muted. This works without a sound device.
    ///
    /// ```
    /// use vibe_emu_core::{Cartridge, GameBoy};
    ///
    /// let mut gb = GameBoy::default();
    /// gb.load_cart(Cartridge::from_bytes(vec![0; 32 * 1024])); // NOPs
    /// gb.set_audio_monitor(Some([true, false, false, false]));
    /// gb.edit().write(0xff11, 0x80).unwrap(); // 50% pulse duty
    /// gb.edit().write(0xff12, 0xf0).unwrap(); // maximum volume
    /// gb.edit().write(0xff13, 0xd6).unwrap();
    /// gb.edit().write(0xff14, 0x86).unwrap(); // trigger pulse 1
    /// gb.run_for_dots(8192);
    ///
    /// let monitor = gb.inspect().audio_monitor().unwrap();
    /// assert!(monitor.muted[0]);
    /// assert_eq!(monitor.samples().map(|s| s[0]).max(), Some(15));
    /// gb.set_audio_monitor(None);
    /// assert!(gb.inspect().audio_monitor().is_none());
    /// ```
    pub fn set_audio_monitor(&mut self, muted: Option<[bool; 4]>) {
        self.mmu.apu.set_monitor(muted);
    }

    /// Observe SB writes and completed outgoing bytes without connecting a
    /// link peer. Reset and restore preserve the listener; pass `None` to detach.
    pub fn set_serial_observer(&mut self, observer: Option<crate::serial::SerialObserver>) {
        self.mmu.serial.observer = observer;
    }

    /// Install or detach the CPU listener. No history is allocated in the
    /// machine. The listener belongs to the host across resets and restores.
    pub fn set_cpu_observer(&mut self, observer: Option<CpuObserver>) {
        self.mmu.observer = observer;
    }
    /// Trace CPU events and DMA writes with internal LCD coordinates.
    /// Debugger peeks and edits are excluded. Independent of the CPU observer,
    /// which keeps receiving the original [`CpuEvent`] stream including writes.
    /// Reset and restore preserve both listeners. Pass `None` to detach.
    /// The callback runs synchronously on the emulation thread. Keep a
    /// bounded history or forward events without blocking that thread.
    ///
    /// # Examples
    ///
    /// Find the instruction that wrote to SCX and inspect a completed line.
    ///
    /// ```
    #[doc = include_str!("../examples/trace.rs")]
    /// ```
    pub fn set_trace_observer(&mut self, observer: Option<TraceObserver>) {
        self.mmu.trace_observer = observer.map(|sink| TraceListener {
            sink,
            dot: self.elapsed_dots(),
        });
    }
    /// Replace address watchpoints and clear any pending hit.
    /// [Exception rules](Self::set_exception_watchpoints) are preserved.
    /// Bounded runs surface the first hit across both sets of rules.
    pub fn set_watchpoints(&mut self, points: Vec<crate::watchpoints::Watchpoint>) {
        self.mmu.watchpoints.set_watchpoints(points);
    }
}
