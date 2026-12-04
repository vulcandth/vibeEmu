use crate::{
    apu::Apu,
    cartridge::Cartridge,
    hardware::{CgbRevision, DmgRevision, Model},
    input::Input,
    ppu::Ppu,
    serial::Serial,
    timer::Timer,
};

use crate::ppu::OamBugAccess;

mod sgb2_bus;
pub use sgb2_bus::{Sgb2BusCycle, Sgb2BusPins};

fn env_bool_or_false(var: &str) -> bool {
    std::env::var_os(var)
        .map(|v| {
            let s = v.to_string_lossy();
            !(s.is_empty() || s == "0" || s.eq_ignore_ascii_case("false"))
        })
        .unwrap_or(false)
}

#[cfg(feature = "ppu-trace")]
fn trace_oambug_enabled() -> bool {
    use std::sync::OnceLock;
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| env_bool_or_false("VIBEEMU_TRACE_OAMBUG"))
}

#[cfg(not(feature = "ppu-trace"))]
#[inline]
fn trace_oambug_enabled() -> bool {
    false
}

#[cfg(feature = "ppu-trace")]
fn trace_lcdc_enabled() -> bool {
    use std::sync::OnceLock;
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| env_bool_or_false("VIBEEMU_TRACE_LCDC"))
}

#[cfg(not(feature = "ppu-trace"))]
#[inline]
fn trace_lcdc_enabled() -> bool {
    false
}

fn dmg_mode3_lcdc_delay_dots() -> u8 {
    use std::sync::OnceLock;
    static DELAY: OnceLock<u8> = OnceLock::new();
    *DELAY.get_or_init(|| {
        std::env::var("VIBEEMU_DMG_MODE3_LCDC_DELAY")
            .ok()
            .and_then(|v| v.trim().parse::<i16>().ok())
            .map(|v| v.clamp(0, 8) as u8)
            .unwrap_or(1)
    })
}

const WRAM_BANK_SIZE: usize = 0x1000;

const CGB_POST_BOOT_WRAM2_BLOCK_0900_0B7F: &[u8] = include_bytes!("cgb_post_boot_wram2.bin");
const CGB_POST_BOOT_WRAM2_BLOCK_0B80_0C8F: &[u8] = include_bytes!("cgb_post_boot_wram2_tail.bin");
const CGB_POST_BOOT_WRAM2_BLOCK_0C90_0CFF: &[u8] = include_bytes!("cgb_post_boot_wram2_tail2.bin");

fn power_on_wram_seed(model: Model) -> u32 {
    let mut seed: u32 = 0xC0DE_1BAD;
    seed ^= if model.is_cgb() {
        0x4347_4221
    } else {
        0x444D_4721
    };
    match model {
        Model::Dmg(rev) => seed ^= (rev as u32).wrapping_mul(0x9E37_79B9),
        Model::Cgb(rev) => seed ^= (rev as u32).wrapping_mul(0x85EB_CA6B),
        Model::Mgb => seed ^= 0x4d4742,
        Model::Sgb => seed ^= 0x534742,
        Model::Sgb2 => seed ^= 0x53474232,
        Model::Agb0 => seed ^= 0x41474230,
        Model::Agb => seed ^= 0x414742,
    }
    if seed == 0 { 0xA5A5_5A5A } else { seed }
}

fn init_power_on_wram(wram: &mut [[u8; WRAM_BANK_SIZE]; 8], model: Model) {
    if matches!(model, Model::Dmg(_)) {
        // The physical DMG WRAM dump in Gambatte's mem_dumps.h alternates
        // polarity by 256-byte page and reverses it in the upper half of
        // each 4 KiB bank. Individual weak cells vary between units.
        for bank in &mut wram[..2] {
            for (addr, byte) in bank.iter_mut().enumerate() {
                *byte = if (addr & 0x100 != 0) ^ (addr & 0x800 != 0) {
                    0xff
                } else {
                    0
                };
            }
        }
        return;
    }
    let mut state = power_on_wram_seed(model);

    for bank_wram in wram {
        for byte in bank_wram.iter_mut() {
            // xorshift32
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            let mut v = state as u8;
            // Ensure we don't accidentally end up with all $00/$FF.
            if v == 0x00 || v == 0xFF {
                v ^= 0xA5;
            }
            *byte = v;
        }
    }
}

/// Transfer mode for CGB DMA operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
enum DmaMode {
    /// General DMA (immediate)
    Gdma,
    /// HBlank DMA
    Hdma,
}

/// Where a CPU memory cycle is routed while OAM DMA owns its source bus.
enum OamDmaAccess {
    Independent,
    Blocked,
    TransferByte(usize),
    WorkRam(usize),
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
struct HdmaState {
    /// 16-bit source pointer (upper 12 bits writable)
    src: u16,
    /// Destination in VRAM (0x8000 | (dst & 0x1FF0))
    dst: u16,
    /// Remaining 0x10-byte blocks (0-7F means 1-128 blocks)
    blocks: u8,
    /// Current DMA mode
    mode: DmaMode,
    /// HDMA active flag
    active: bool,
    /// Whether the previous transfer was explicitly cancelled (FF55 <- 0)
    cancelled: bool,
    /// HBlank has requested the next block at the CPU instruction boundary.
    #[serde(default)]
    requested: bool,
    #[serde(default)]
    halted_outside_hblank: bool,
    /// STOP gates new grants through the oscillator wake M-cycle.
    #[serde(skip)]
    speed_switch_gates_request: bool,
    /// A late STOP grant waits for the first instruction after wake to retire.
    #[serde(default)]
    resume_instruction_owns_bus: bool,
    /// STOP can gate the block-length clock after the bus has been granted.
    #[serde(default)]
    hold_block_count: bool,
    /// Bytes in the current bus grant, excluding subsequent HBlank requests.
    #[serde(default)]
    burst_bytes: u16,
    #[serde(default)]
    dots_until_byte: u8,
    #[serde(default)]
    latched_byte: Option<u8>,
}

/// Transient scheduling state, valid only inside `Cpu::run_for_dots`.
/// Timer clocks stop before the next overflow; RTC clocks have no interrupt
/// deadline and are synchronized before cartridge observations instead.
#[derive(Default)]
struct PeripheralBatch {
    active: bool,
    timer_cycles: u16,
    timer_limit: u16,
    rtc_dots: u32,
}

/// Memory management unit: the full Game Boy memory map and hardware plumbing.
#[derive(serde::Serialize, serde::Deserialize)]
pub struct Mmu {
    #[serde(skip)]
    peripheral_batch: PeripheralBatch,
    // Scoped by Cpu::run_for_dots. Pending clocks never cross a CPU-visible PPU event;
    // memory/register accesses synchronize before observing or changing inputs.
    defer_ppu_ticks: bool,
    pending_ppu_dots: u16,
    ppu_idle_remaining: u16,
    /// Eight WRAM banks (DMG uses only banks 0 and 1).
    #[serde(with = "crate::save_state::arrays2")]
    pub wram: [[u8; WRAM_BANK_SIZE]; 8],
    /// Currently selected WRAM bank index (CGB only).
    pub wram_bank: usize,
    /// High RAM (0xFF80–0xFFFE).
    #[serde(with = "crate::save_state::arrays")]
    pub hram: [u8; 0x7F],
    /// The inserted cartridge, if any.
    pub cart: Option<Cartridge>,
    /// Optional boot ROM image.
    #[serde(skip)]
    pub boot_rom: Option<Vec<u8>>,
    /// Whether the boot ROM is currently mapped at 0x0000.
    pub boot_mapped: bool,
    /// Interrupt flag register (IF / 0xFF0F).
    pub if_reg: u8,
    /// Interrupt enable register (IE / 0xFFFF).
    pub ie_reg: u8,
    /// Serial link unit.
    pub serial: Serial,
    /// Pixel Processing Unit.
    pub ppu: Ppu,
    /// Audio Processing Unit.
    pub apu: Apu,
    /// Divider / timer unit.
    pub timer: Timer,
    /// 16-bit divider counter in the LCD dot clock domain (used for APU/serial timing).
    /// In normal speed this matches the CPU divider progression; in CGB double-speed
    /// the CPU divider advances twice as fast as this dot counter.
    pub dot_div: u16,
    /// Joypad input register state.
    pub input: Input,
    hdma: HdmaState,
    /// KEY1 register (CGB speed-switch control).
    pub key1: u8,
    /// RP register (infrared port, CGB only).
    pub rp: u8,
    undoc_ff72: u8,
    undoc_ff73: u8,
    undoc_ff74: u8,
    undoc_ff75: u8,
    /// Remaining cycles for the active OAM DMA transfer.
    pub dma_cycles: u16,
    dma_source: u16,
    pending_dma: Option<u16>,
    pending_delay: u16,
    /// Remaining stall cycles after a General DMA
    gdma_cycles: u32,
    /// True when this MMU was created in the "skip boot ROM" post-boot state.
    post_boot_state: bool,
    model: Model,
    /// Last CPU program counter observed when the CPU performed a memory
    /// operation. This is set by the `Cpu` helpers before calling into the
    /// MMU so logs can attribute blocked accesses to the originating PC.
    pub last_cpu_pc: Option<u16>,

    /// Last value driven on the CPU data bus by a CPU-visible read/write.
    /// Used to model open-bus behaviour for certain invalid/unused accesses.
    data_bus: u8,

    /// Last value observed on the "main" bus (everything except VRAM) for
    /// addresses below $FF00.
    ///
    /// Some open-bus scenarios on cartridge space depend on the previous value
    /// from this bus specifically rather than the most recent internal I/O/HRAM
    /// access.
    main_bus: u8,
    #[serde(skip)]
    last_sgb2_bus_cycle: Option<Sgb2BusCycle>,

    /// One-shot override for the next OAM access' corruption classification.
    ///
    /// Used for instructions like `LD A,[HL+]` / `LD A,[HL-]` that have a
    /// distinct corruption pattern on DMG.
    pub(crate) oam_bug_next_access: Option<OamBugAccess>,

    /// Backing storage for CGB's "not usable" OAM range ($FEA0-$FEFF).
    ///
    /// Real CGB hardware differs by revision here; DMG ignores this region.
    #[serde(with = "crate::save_state::arrays")]
    cgb_unusable_oam: [u8; 0x60],

    /// Active debugger watchpoints.
    #[serde(skip)]
    pub watchpoints: crate::watchpoints::WatchpointEngine,
}

impl std::fmt::Debug for Mmu {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Mmu")
            .field("model", &self.model)
            .field("boot_mapped", &self.boot_mapped)
            .field("if_reg", &self.if_reg)
            .field("ie_reg", &self.ie_reg)
            .field("wram_bank", &self.wram_bank)
            .field("key1", &self.key1)
            .field("cart", &self.cart.as_ref().map(|c| &c.title))
            .field("ppu", &self.ppu)
            .field("apu", &self.apu)
            .field("timer", &self.timer)
            .field("serial", &self.serial)
            .finish_non_exhaustive()
    }
}

impl Mmu {
    pub(crate) fn validate_state(&mut self, model: Model) -> bool {
        self.model == model
            && self.wram_bank < 8
            && !self.defer_ppu_ticks
            && self.pending_ppu_dots == 0
            && !self.peripheral_batch.active
            && self.peripheral_batch.timer_cycles == 0
            && self.peripheral_batch.rtc_dots == 0
            && self.dma_cycles <= 640
            && self.pending_delay <= 8
            && self.hdma.blocks <= 128
            && self.hdma.burst_bytes <= u16::from(self.hdma.blocks) * 16
            && (self.hdma.burst_bytes == 0
                || (self.hdma.dst & 15) + self.hdma.burst_bytes <= u16::from(self.hdma.blocks) * 16)
            && self.hdma.dots_until_byte <= 4
            && (self.hdma.burst_bytes == 0 || self.hdma.dots_until_byte != 0)
            && self.timer.validate_state()
            && self.serial.validate_state(model)
            && self.ppu.validate_state(model)
            && self.apu.validate_state(model)
    }
}

impl Mmu {
    /// CPU clocks that cannot yet change an IRQ or memory-bus owner. The
    /// device-local queues already exclude their next observable event.
    #[inline]
    pub(crate) fn cpu_batch_idle_cycles(&self, double_speed: bool) -> u16 {
        if self.dma_active()
            || self.hdma.active
            || self.gdma_active()
            || self.serial.transfer_active()
        {
            return 0;
        }
        self.peripheral_batch
            .timer_limit
            .saturating_sub(self.peripheral_batch.timer_cycles)
            .min(
                self.ppu_idle_remaining
                    .saturating_mul(if double_speed { 2 } else { 1 }),
            )
    }

    /// Re-certify the current post-access PPU state before choosing a new CPU
    /// interval. Pending timer effects and bus owners retain their old limits.
    pub(crate) fn refresh_cpu_batch_idle_cycles(&mut self, double_speed: bool) -> u16 {
        debug_assert!(self.peripheral_batch.active && self.defer_ppu_ticks);
        self.refresh_ppu_deadline();
        self.cpu_batch_idle_cycles(double_speed)
    }

    #[inline]
    fn refresh_ppu_deadline(&mut self) {
        // A bus observation catches the PPU up and invalidates its previous
        // deadline. Re-certify the post-access state before forcing a clock
        // through the PPU. Never query a stale PPU with queued dots; delayed
        // writes, IRQ edges, DMA and mode boundaries still limit idle_dots().
        if self.ppu_idle_remaining == 0 && self.pending_ppu_dots == 0 {
            self.ppu_idle_remaining = self.ppu.idle_dots();
        }
    }

    /// Transfer a certified sequence of ordinary M-cycles to the device queues
    /// once. No IRQ, serial edge or DMA activity can occur in this interval.
    pub(crate) fn queue_idle_cpu_cycles(&mut self, cycles: u16, double_speed: bool) {
        debug_assert!(self.peripheral_batch.active && self.defer_ppu_ticks);
        debug_assert!(cycles <= self.cpu_batch_idle_cycles(double_speed));
        let dots = cycles >> u32::from(double_speed);
        let cpu_div = self.cpu_div();
        let dot_div = self.dot_div;
        self.dot_div = dot_div.wrapping_add(dots);
        self.peripheral_batch.timer_cycles += cycles;
        self.peripheral_batch.rtc_dots += u32::from(dots);
        self.pending_ppu_dots += dots;
        self.ppu_idle_remaining -= dots;
        // Preserve a sequence of single-M-cycle APU calls. One long CPU tick
        // (e.g. interrupt entry) has different output-pipeline/sample ordering.
        self.apu
            .run_halt_steps(dots, cpu_div, dot_div, double_speed);
    }

    pub(crate) fn begin_peripheral_batch(&mut self) {
        debug_assert!(!self.peripheral_batch.active);
        self.peripheral_batch.active = true;
        self.peripheral_batch.timer_limit = self.timer.idle_cycles();
    }

    pub(crate) fn end_peripheral_batch(&mut self) {
        self.synchronize_timer();
        self.synchronize_rtc();
        self.peripheral_batch.active = false;
    }

    /// Current CPU divider, including clocks before the next timer event.
    #[inline]
    fn cpu_div(&self) -> u16 {
        self.timer
            .div
            .wrapping_add(self.peripheral_batch.timer_cycles)
    }

    /// Advance CPU-clock peripherals and return the divider before this tick.
    /// APU and serial use this logical divider even when TIMA can wait. An
    /// overflow/reload still runs at its original CPU tick, before IRQ polling.
    #[inline]
    pub(crate) fn step_cpu_peripherals(&mut self, cycles: u16, dots: u16) -> u16 {
        if !self.peripheral_batch.active {
            let prev_div = self.timer.div;
            if let Some(cart) = self.cart.as_mut() {
                cart.step_rtc_dots(u32::from(dots), self.model.clock_hz());
            }
            self.timer.step(cycles, &mut self.if_reg);
            prev_div
        } else {
            let prev_div = self.cpu_div();
            self.peripheral_batch.rtc_dots += u32::from(dots);
            let pending = u32::from(self.peripheral_batch.timer_cycles) + u32::from(cycles);
            if pending <= u32::from(self.peripheral_batch.timer_limit) {
                self.peripheral_batch.timer_cycles = pending as u16;
            } else {
                self.synchronize_timer();
                self.timer.step(cycles, &mut self.if_reg);
                self.peripheral_batch.timer_limit = self.timer.idle_cycles();
            }
            prev_div
        }
    }

    #[inline]
    pub(crate) fn synchronize_timer(&mut self) {
        self.peripheral_batch.timer_limit = 0;
        let cycles = std::mem::take(&mut self.peripheral_batch.timer_cycles);
        if cycles != 0 {
            self.timer.step(cycles, &mut self.if_reg);
        }
    }

    fn synchronize_rtc(&mut self) {
        let dots = std::mem::take(&mut self.peripheral_batch.rtc_dots);
        if let Some(cart) = self.cart.as_mut() {
            cart.step_rtc_dots(dots, self.model.clock_hz());
        }
    }

    pub(crate) fn begin_ppu_batch(&mut self) {
        debug_assert!(!self.defer_ppu_ticks);
        // Both timing models now expose safe observation deadlines. MMIO,
        // OAM-corruption operations and DMA synchronize through the same path.
        self.defer_ppu_ticks = true;
        self.ppu_idle_remaining = self.ppu.idle_dots();
    }

    pub(crate) fn end_ppu_batch(&mut self) {
        self.synchronize_ppu();
        self.defer_ppu_ticks = false;
    }

    /// Catch up strictly before the next CPU-visible PPU event. No interrupt, mode change,
    /// or HBlank DMA can occur here; those retain the original CPU tick boundary.
    #[inline]
    pub(crate) fn synchronize_ppu(&mut self) {
        self.ppu_idle_remaining = 0;
        let dots = std::mem::take(&mut self.pending_ppu_dots);
        if dots != 0 {
            let hblank = self.ppu.step(dots, &mut self.if_reg);
            debug_assert!(!hblank);
        }
    }

    #[inline]
    pub(crate) fn step_ppu(&mut self, dots: u16) -> bool {
        if !self.defer_ppu_ticks {
            return self.ppu.step(dots, &mut self.if_reg);
        }
        self.refresh_ppu_deadline();
        if dots <= self.ppu_idle_remaining {
            self.ppu_idle_remaining -= dots;
            self.pending_ppu_dots += dots;
            return false;
        }
        self.synchronize_ppu();
        let hblank = self.ppu.step(dots, &mut self.if_reg);
        self.ppu_idle_remaining = self.ppu.idle_dots();
        hblank
    }

    #[inline]
    fn synchronize_ppu_access(&mut self, addr: u16) {
        if self.defer_ppu_ticks
            && ((0x8000..=0x9fff).contains(&addr)
                || (0xfe00..=0xfeff).contains(&addr)
                || (0xff40..=0xff6c).contains(&addr))
        {
            // Includes LCD/palette registers, KEY0/KEY1, and OAM/VRAM DMA.
            self.synchronize_ppu();
        }
    }

    #[inline]
    fn post_boot_div(model: Model, native_cgb: bool) -> u16 {
        match model {
            Model::Cgb(cgb_revision) => match cgb_revision {
                CgbRevision::RevA
                | CgbRevision::RevB
                | CgbRevision::RevC
                | CgbRevision::RevD
                | CgbRevision::RevE => {
                    // The boot ROM installs compatibility palettes only for
                    // monochrome cartridges. Gambatte's native-CGB DIV pair
                    // and Mooneye's boot_div-cgbABCDE (a DMG cartridge) measure
                    // these different handoff phases on the same hardware.
                    if native_cgb { 0x1EA0 } else { 0x2678 }
                }
                CgbRevision::Rev0 => 0x2884,
            },
            Model::Mgb => 0xABCC,
            Model::Sgb | Model::Sgb2 => 0, // Header-dependent phase is set when loading a cartridge.
            Model::Agb0 | Model::Agb => 0x267C,
            Model::Dmg(dmg_revision) => match dmg_revision {
                DmgRevision::Rev0 => 0x1830,
                DmgRevision::RevA | DmgRevision::RevB | DmgRevision::RevC => 0xABCC,
            },
        }
    }

    #[inline]
    fn power_on_div(model: Model) -> u16 {
        match model {
            // Approximate power-on phase, calibrated with LCD startup timing
            // to reproduce the boot-ROM DIV value checked by BullyGB.
            // Both AGB boot ROMs retain the CGB-E divider phase; their
            // four extra CPU clocks at handoff give Mooneye boot_div-A $267C.
            Model::Cgb(CgbRevision::RevE) | Model::Agb0 | Model::Agb => 8,
            Model::Dmg(_) | Model::Mgb | Model::Sgb | Model::Sgb2 => 8,
            _ => 0,
        }
    }

    #[inline]
    fn cgb_unusable_oam_index(addr: u16, revision: CgbRevision) -> usize {
        let offset = (addr - 0xFEA0) as usize;
        match revision {
            // CGB 0/A/B/C partially decode this range and alias writes/reads by
            // dropping address bits 3-4.
            CgbRevision::Rev0 | CgbRevision::RevA | CgbRevision::RevB | CgbRevision::RevC => {
                offset & !0x18
            }
            // CGB D has fully addressable storage in this range.
            CgbRevision::RevD => offset,
            // CGB E does not expose stored bytes for this range in CPU reads.
            CgbRevision::RevE => offset,
        }
    }

    #[inline]
    fn read_cgb_unusable_oam(&self, addr: u16) -> u8 {
        match self.cgb_revision() {
            // On CGB E, reads return a deterministic address-derived pattern.
            CgbRevision::RevE => {
                let hi = (addr as u8) & 0xF0;
                hi | (hi >> 4)
            }
            _ => {
                let index = Self::cgb_unusable_oam_index(addr, self.cgb_revision());
                self.cgb_unusable_oam[index]
            }
        }
    }

    #[inline]
    fn write_cgb_unusable_oam(&mut self, addr: u16, val: u8) {
        match self.cgb_revision() {
            // CGB E ignores writes to this range for CPU-visible reads.
            CgbRevision::RevE => {}
            _ => {
                let index = Self::cgb_unusable_oam_index(addr, self.cgb_revision());
                self.cgb_unusable_oam[index] = val;
            }
        }
    }

    fn oam_dma_access(&self, addr: u16) -> OamDmaAccess {
        if addr >= 0xff00 {
            return OamDmaAccess::Independent;
        }
        if addr >= 0xfe00 {
            return OamDmaAccess::Blocked;
        }

        // FF46 changes the bus select before a restarted transfer resets its byte counter.
        let source = self.pending_dma.unwrap_or(self.dma_source);
        let vram_source = source & 0xe000 == 0x8000;
        if vram_source != (addr & 0xe000 == 0x8000) {
            return OamDmaAccess::Independent;
        }
        if self.is_cgb() && !vram_source {
            // CGB separates cartridge and work RAM. During a cartridge
            // transfer the CPU can still address WRAM, but A12 comes from DMA.
            let wram_source = (0xc000..0xe000).contains(&source);
            if addr >= 0xc000 && !wram_source {
                let bank = if source & 0x1000 != 0 {
                    self.wram_bank
                } else {
                    0
                };
                return OamDmaAccess::WorkRam(bank);
            }
            if addr < 0xc000 && wram_source {
                return OamDmaAccess::Independent;
            }
        }
        let dots_per_byte = if self.key1 & 0x80 != 0 { 2 } else { 4 };
        let elapsed = (160u16 * dots_per_byte).saturating_sub(self.dma_cycles);
        OamDmaAccess::TransferByte(usize::from(elapsed.saturating_sub(1) / dots_per_byte))
    }

    #[cold]
    fn read_byte_dma_blocked_value(&mut self, addr: u16) -> Option<u8> {
        match self.oam_dma_access(addr) {
            OamDmaAccess::Independent => None,
            OamDmaAccess::Blocked => Some(0xff),
            OamDmaAccess::WorkRam(bank) => Some(self.wram[bank][usize::from(addr & 0xfff)]),
            OamDmaAccess::TransferByte(index) => {
                let value = self.ppu.oam[index];
                if self.is_cgb() && self.dma_source & 0xe000 == 0x8000 {
                    self.ppu.oam[index] = 0;
                }
                Some(value)
            }
        }
    }

    /// Returns `true` if the MMU is running in CGB mode.
    pub fn is_cgb(&self) -> bool {
        self.model.is_cgb()
    }

    /// Returns the hardware model and revision.
    pub fn model(&self) -> Model {
        self.model
    }

    #[inline]
    fn cgb_revision(&self) -> CgbRevision {
        self.model.cgb_revision().unwrap_or_default()
    }

    #[inline]
    fn dmg_revision(&self) -> DmgRevision {
        self.model.dmg_revision().unwrap_or_default()
    }

    /// Create an MMU in the post-boot state for the given hardware model.
    pub fn new(model: Model) -> Self {
        let cgb = model.is_cgb();
        let dmg_revision = model.dmg_revision().unwrap_or_default();

        let mut timer = Timer::new();
        timer.div = Self::post_boot_div(model, false);

        let dot_div = timer.div;

        let mut ppu = Ppu::new(model);
        ppu.apply_boot_state(if cgb { None } else { Some(dmg_revision) });
        let mut apu = Apu::new_power_on(model);
        apu.apply_post_boot_state();

        let mut wram = [[0; WRAM_BANK_SIZE]; 8];
        init_power_on_wram(&mut wram, model);
        if cgb {
            wram[2] = [0; WRAM_BANK_SIZE];
            wram[2][0] = 0x2E;
            wram[2][8] = 0x1C;
            wram[2][11] = 0x03;
            for i in 0..64 {
                wram[2][2112 + i] = if i % 2 == 0 { 0xFF } else { 0x7F };
            }
            let end = 2304 + CGB_POST_BOOT_WRAM2_BLOCK_0900_0B7F.len();
            wram[2][2304..end].copy_from_slice(CGB_POST_BOOT_WRAM2_BLOCK_0900_0B7F);
            let tail_end = 2944 + CGB_POST_BOOT_WRAM2_BLOCK_0B80_0C8F.len();
            wram[2][2944..tail_end].copy_from_slice(CGB_POST_BOOT_WRAM2_BLOCK_0B80_0C8F);
            let tail2_end = 3216 + CGB_POST_BOOT_WRAM2_BLOCK_0C90_0CFF.len();
            wram[2][3216..tail2_end].copy_from_slice(CGB_POST_BOOT_WRAM2_BLOCK_0C90_0CFF);
        }

        let mut hram = [0; 0x7F];
        if !cgb {
            hram[0x7A] = 0x39;
            hram[0x7B] = 0x01;
            hram[0x7C] = 0x2E;
        } else {
            hram[0x72] = 0x71;
            hram[0x73] = 0x02;
            hram[0x74] = 0x4D;
            hram[0x75] = 0x01;
            hram[0x76] = 0xC1;
            hram[0x77] = 0xFF;
            hram[0x78] = 0x0D;
            hram[0x7A] = 0xD3;
            hram[0x7B] = 0x05;
            hram[0x7C] = 0xF9;
        }

        let hdma = if cgb {
            HdmaState {
                src: 0xD430,
                dst: Self::sanitize_vram_dma_dest(0x19D0),
                blocks: 0,
                mode: DmaMode::Gdma,
                active: false,
                cancelled: false,
                requested: false,
                halted_outside_hblank: false,
                speed_switch_gates_request: false,
                resume_instruction_owns_bus: false,
                hold_block_count: false,
                burst_bytes: 0,
                dots_until_byte: 0,
                latched_byte: None,
            }
        } else {
            HdmaState {
                src: 0,
                dst: Self::sanitize_vram_dma_dest(0),
                blocks: 0,
                mode: DmaMode::Gdma,
                active: false,
                cancelled: false,
                requested: false,
                halted_outside_hblank: false,
                speed_switch_gates_request: false,
                resume_instruction_owns_bus: false,
                hold_block_count: false,
                burst_bytes: 0,
                dots_until_byte: 0,
                latched_byte: None,
            }
        };

        Self {
            peripheral_batch: PeripheralBatch::default(),
            wram,
            wram_bank: 1,
            hram,
            cart: None,
            boot_rom: None,
            boot_mapped: false,
            if_reg: 0xE1,
            ie_reg: 0,
            serial: Serial::new(model),
            ppu,
            apu,
            timer,
            dot_div,
            input: {
                let mut input = Input::new();
                if model.is_sgb() {
                    input.write(0x30);
                }
                input
            },
            hdma,
            key1: if cgb { 0x7E } else { 0 },
            rp: 0,
            undoc_ff72: 0,
            undoc_ff73: 0,
            undoc_ff74: 0,
            undoc_ff75: 0,
            dma_cycles: 0,
            dma_source: 0,
            pending_dma: None,
            pending_delay: 0,
            gdma_cycles: 0,
            post_boot_state: true,
            model,
            defer_ppu_ticks: false,
            pending_ppu_dots: 0,
            ppu_idle_remaining: 0,
            oam_bug_next_access: None,
            cgb_unusable_oam: [0xFF; 0x60],
            last_cpu_pc: None,
            data_bus: 0xFF,
            main_bus: 0xFF,
            last_sgb2_bus_cycle: None,
            watchpoints: crate::watchpoints::WatchpointEngine::default(),
        }
    }

    /// Create an MMU initialized to an approximate power-on state suitable for
    /// executing a boot ROM.
    ///
    /// This differs from [`Self::new`], which intentionally initializes the
    /// system to a *post-boot* state when running without a boot ROM.
    pub fn new_power_on(model: Model) -> Self {
        let cgb = model.is_cgb();

        let mut timer = Timer::new();
        timer.div = Self::power_on_div(model);

        let dot_div = timer.div;

        let ppu = Ppu::new(model);

        let mut wram = [[0; WRAM_BANK_SIZE]; 8];
        init_power_on_wram(&mut wram, model);

        Self {
            peripheral_batch: PeripheralBatch::default(),
            wram,
            wram_bank: 1,
            hram: [0; 0x7F],
            cart: None,
            boot_rom: None,
            boot_mapped: false,
            if_reg: 0xE1,
            ie_reg: 0,
            serial: Serial::new(model),
            ppu,
            apu: Apu::new_power_on(model),
            timer,
            dot_div,
            input: Input::new(),
            hdma: HdmaState {
                src: 0,
                dst: Self::sanitize_vram_dma_dest(0),
                blocks: 0,
                mode: DmaMode::Gdma,
                active: false,
                cancelled: false,
                requested: false,
                halted_outside_hblank: false,
                speed_switch_gates_request: false,
                resume_instruction_owns_bus: false,
                hold_block_count: false,
                burst_bytes: 0,
                dots_until_byte: 0,
                latched_byte: None,
            },
            key1: if cgb { 0x7E } else { 0 },
            rp: 0,
            undoc_ff72: 0,
            undoc_ff73: 0,
            undoc_ff74: 0,
            undoc_ff75: 0,
            dma_cycles: 0,
            dma_source: 0,
            pending_dma: None,
            pending_delay: 0,
            gdma_cycles: 0,
            post_boot_state: false,
            model,
            defer_ppu_ticks: false,
            pending_ppu_dots: 0,
            ppu_idle_remaining: 0,
            oam_bug_next_access: None,
            cgb_unusable_oam: [0xFF; 0x60],
            last_cpu_pc: None,
            data_bus: 0xFF,
            main_bus: 0xFF,
            last_sgb2_bus_cycle: None,
            watchpoints: crate::watchpoints::WatchpointEngine::default(),
        }
    }

    fn updates_main_bus(addr: u16) -> bool {
        addr < 0xFF00 && !(0x8000..=0x9FFF).contains(&addr)
    }

    /// Last SGB2 CPU memory cycle available at the cartridge connector.
    /// Boot mapping and DMA bus ownership are outside this CPU trace.
    pub fn last_sgb2_bus_cycle(&self) -> Option<Sgb2BusCycle> {
        self.last_sgb2_bus_cycle
    }

    #[inline]
    fn latch_cpu_bus(&mut self, addr: u16, value: u8, write: bool) {
        self.data_bus = value;
        let drives_main_bus = if self.model == Model::Sgb2 {
            let cycle = Sgb2BusCycle {
                address: addr,
                value,
                write,
            };
            self.last_sgb2_bus_cycle = (!self.boot_mapped && self.dma_cycles == 0).then_some(cycle);
            cycle.uses_external_data()
        } else {
            Self::updates_main_bus(addr)
        };
        if drives_main_bus {
            self.main_bus = value;
        }
    }

    pub(crate) fn reset_post_boot_in_place(&mut self, model: Model) {
        let output_state = self.apu.take_output_state();
        let mut replacement = Box::new(Self::new(model));
        replacement.apu.restore_output_state(output_state);
        replacement.serial.connect(self.serial.take_port());
        replacement.ppu.copy_dmg_lcd_settings(&self.ppu);
        *self = *replacement;
    }

    pub(crate) fn reset_power_on_in_place(&mut self, model: Model) {
        let output_state = self.apu.take_output_state();
        let mut replacement = Box::new(Self::new_power_on(model));
        replacement.apu.restore_output_state(output_state);
        replacement.serial.connect(self.serial.take_port());
        replacement.ppu.copy_dmg_lcd_settings(&self.ppu);
        *self = *replacement;
    }

    /// Insert a cartridge into the MMU.
    ///
    /// In the post-boot state this also applies logo/header data to VRAM so the
    /// screen reflects the expected boot-time state for the inserted title.
    ///
    /// # Examples
    ///
    /// ```
    /// use vibe_emu_core::mmu::Mmu;
    /// use vibe_emu_core::cartridge::Cartridge;
    /// use vibe_emu_core::hardware::Model;
    ///
    /// let mut mmu = Mmu::new(Model::default());
    /// mmu.load_cart(Cartridge::from_bytes(vec![0u8; 0x8000]));
    /// assert!(mmu.cart.is_some());
    /// ```
    pub fn load_cart(&mut self, cart: Cartridge) {
        if let Some(sgb) = &mut self.ppu.sgb {
            sgb.set_cartridge_header(&cart.rom);
        }
        let is_dmg = !cart.cgb;
        if self.post_boot_state {
            if self.model.is_cgb() && self.cart.is_none() {
                let (div, extra) = if self.model == Model::Cgb(CgbRevision::Rev0) {
                    (Self::post_boot_div(self.model, cart.cgb), 0)
                } else {
                    crate::cgb_boot::handoff(&cart.rom, cart.cgb, self.model.is_agb())
                };
                self.timer.div = div;
                self.dot_div = div;
                self.apu.set_cgb_boot_audio_phase(cart.cgb, div, extra);
            }
            if self.model.is_sgb() {
                self.apply_sgb_header_boot(&cart.rom);
            }
            let logo = cart.rom.get(0x0104..0x0134).unwrap_or(&[]);
            self.ppu.apply_dmg_post_boot_vram(logo);

            if self.model.is_cgb() {
                let header = cart.rom.get(0x0104..0x0134).unwrap_or(&[]);
                let copy_len = header.len().min(self.hram.len());
                self.hram[..copy_len].copy_from_slice(&header[..copy_len]);
            }
        }
        self.cart = Some(cart);
        if self.model.is_cgb() && is_dmg && self.post_boot_state {
            self.ppu.apply_dmg_compatibility_palettes();
            self.serial.set_dmg_compat_mode(true);
        }
    }

    // Reproduce the SGB boot ROM's six header packets and their timing without
    // embedding a boot ROM. See ISSOtm/gb-bootroms src/sgb.asm (SendData and
    // Wait4Frames). A zero bit costs four extra dots; each LY poll costs 32.
    // Both checksums and all header bytes matter, not just the global checksum.
    fn apply_sgb_header_boot(&mut self, rom: &[u8]) {
        let mut packets = [0u8; 96];
        for (n, packet) in packets.as_chunks_mut::<16>().0.iter_mut().enumerate() {
            packet[0] = 0xf1 + 2 * n as u8;
            for i in 0..14 {
                let addr = 0x104 + n * 14 + i;
                if addr < 0x150 {
                    packet[i + 2] = rom.get(addr).copied().unwrap_or(0);
                    packet[1] = packet[1].wrapping_add(packet[i + 2]);
                }
            }
        }
        self.wram[0][..96].copy_from_slice(&packets);
        // Fixed setup takes 270848 dots through LCD enable. Time below is
        // relative to that instruction's completion (LCD is already six dots in).
        let mut dots = 20u32;
        for (n, packet) in packets.as_chunks::<16>().0.iter().enumerate() {
            let zero_bits: u32 = packet.iter().map(|b| b.count_zeros()).sum();
            dots += 10340 + 4 * zero_bits;
            for frame in 0..4 {
                // LDH reads eight dots into the instruction; readable LY leads
                // the physical VBlank line by four dots.
                while ((dots + 18) / 456) % 154 != 144 {
                    dots += 32;
                }
                dots += 28 + 8 + 4092 + 4 + if frame < 3 { 12 } else { 8 };
            }
            dots += 16 + 4 + 8 + if n < 5 { 12 } else { 8 };
        }
        dots += 76;
        self.timer.div = (270848u32 + dots + 8) as u16;
        self.dot_div = self.timer.div;
        self.ppu.apply_sgb_boot_phase((dots + 6) % 70224);
    }

    /// Flush battery-backed cartridge RAM to disk.
    pub fn save_cart_ram(&mut self) {
        if let Some(cart) = &mut self.cart
            && let Err(e) = cart.save_ram()
        {
            core_warn!(target: "vibe_emu_core::cartridge", "Failed to save RAM: {e}");
        }
    }

    /// Map a boot ROM image and enable boot-ROM mode.
    pub fn load_boot_rom(&mut self, data: Vec<u8>) {
        self.boot_rom = Some(data);
        self.boot_mapped = true;
    }

    /// Edit the currently visible memory for a paused debugger. ROM and boot ROM
    /// edits affect only their in-memory copies. VRAM/OAM edits bypass CPU access
    /// restrictions; I/O and cartridge RAM retain their normal register semantics.
    /// No emulated cycles elapse and no CPU access is recorded.
    pub fn debug_write_byte(&mut self, addr: u16, value: u8) -> Result<(), &'static str> {
        match addr {
            0x0000..=0x7fff
                if self.boot_mapped
                    && (addr <= 0xff
                        || (self.model.is_cgb() && (0x200..=0x8ff).contains(&addr))) =>
            {
                let byte = self
                    .boot_rom
                    .as_mut()
                    .and_then(|rom| rom.get_mut(addr as usize))
                    .ok_or("No boot ROM byte at this address")?;
                *byte = value;
            }
            0x0000..=0x7fff => {
                self.cart
                    .as_mut()
                    .and_then(|cart| cart.debug_patch_rom(addr, value))
                    .ok_or("No cartridge ROM byte at this address")?;
            }
            0x8000..=0x9fff => self.ppu.vram[self.ppu.vram_bank][(addr - 0x8000) as usize] = value,
            0xc000..=0xcfff => self.wram[0][(addr - 0xc000) as usize] = value,
            0xd000..=0xdfff => self.wram[self.wram_bank][(addr - 0xd000) as usize] = value,
            0xe000..=0xefff => self.wram[0][(addr - 0xe000) as usize] = value,
            0xf000..=0xfdff => self.wram[self.wram_bank][(addr - 0xf000) as usize] = value,
            0xfe00..=0xfe9f => self.ppu.oam[(addr - 0xfe00) as usize] = value,
            0xfea0..=0xfeff => return Err("This address has no writable memory"),
            0xff80..=0xfffe => self.hram[(addr - 0xff80) as usize] = value,
            _ => self.write_byte(addr, value),
        }
        Ok(())
    }

    fn read_byte_inner(&mut self, addr: u16, allow_dma: bool) -> u8 {
        if !allow_dma
            && self.dma_cycles > 0
            && let Some(value) = self.read_byte_dma_blocked_value(addr)
        {
            return value;
        }

        if (0x0000..=0x7FFF).contains(&addr) {
            if self.boot_mapped
                && (addr <= 0x00FF || (self.model.is_cgb() && (0x0200..=0x08FF).contains(&addr)))
            {
                return self
                    .boot_rom
                    .as_ref()
                    .and_then(|b| b.get(addr as usize).copied())
                    .unwrap_or(0xFF);
            }
            return self
                .cart
                .as_mut()
                .map(|c| c.read_with_open_bus(addr, self.main_bus))
                .unwrap_or(0xFF);
        }

        if (0xFF80..=0xFFFE).contains(&addr) {
            return self.hram[(addr - 0xFF80) as usize];
        }

        if (0xC000..=0xCFFF).contains(&addr) {
            return self.wram[0][(addr - 0xC000) as usize];
        }
        if (0xD000..=0xDFFF).contains(&addr) {
            return self.wram[self.wram_bank][(addr - 0xD000) as usize];
        }
        if (0xE000..=0xEFFF).contains(&addr) {
            return self.wram[0][(addr - 0xE000) as usize];
        }
        if (0xF000..=0xFDFF).contains(&addr) {
            return self.wram[self.wram_bank][(addr - 0xF000) as usize];
        }

        match addr {
            // When the boot ROM is mapped, overlay it on the lower
            // portion of the address space. On DMG this covers
            // 0x0000-0x00FF. On CGB the internal boot ROM also maps
            // 0x0200-0x08FF while leaving the cartridge header at
            // 0x0100-0x01FF visible.
            0x0000..=0x00FF if self.boot_mapped => self
                .boot_rom
                .as_ref()
                .and_then(|b| b.get(addr as usize).copied())
                .unwrap_or(0xFF),
            0x0200..=0x08FF if self.boot_mapped && self.model.is_cgb() => self
                .boot_rom
                .as_ref()
                .and_then(|b| b.get(addr as usize).copied())
                .unwrap_or(0xFF),
            0x0000..=0x7FFF => self
                .cart
                .as_mut()
                .map(|c| c.read_with_open_bus(addr, self.main_bus))
                .unwrap_or(0xFF),
            0x8000..=0x9FFF => {
                let accessible = self
                    .ppu
                    .vram_read_accessible_at_speed(self.key1 & 0x80 != 0);
                if accessible {
                    let value = self.ppu.vram[self.ppu.vram_bank][(addr - 0x8000) as usize];
                    #[cfg(feature = "ppu-trace")]
                    {
                        let (stage, cycle, mode, mode_clock) = self.ppu.debug_startup_snapshot();
                        let pc_str = self
                            .last_cpu_pc
                            .map(|p| format!("{:04X}", p))
                            .unwrap_or_else(|| "<none>".to_string());
                        core_trace!(
                            target: "vibe_emu_core::ppu",
                            "VRAM read allow addr={:04X} val={:02X} bank={} pc={} stage={:?} cycle={:?} mode={} mode_clock={}",
                            addr,
                            value,
                            self.ppu.vram_bank,
                            pc_str,
                            stage,
                            cycle,
                            mode,
                            mode_clock
                        );
                    }
                    value
                } else {
                    #[cfg(feature = "ppu-trace")]
                    {
                        let (stage, cycle, mode, mode_clock) = self.ppu.debug_startup_snapshot();
                        let pc_str = self
                            .last_cpu_pc
                            .map(|p| format!("{:04X}", p))
                            .unwrap_or_else(|| "<none>".to_string());
                        core_trace!(
                            target: "vibe_emu_core::ppu",
                            "VRAM read blocked addr={:04X} bank={} pc={} stage={:?} cycle={:?} mode={} mode_clock={}",
                            addr,
                            self.ppu.vram_bank,
                            pc_str,
                            stage,
                            cycle,
                            mode,
                            mode_clock
                        );
                    }
                    0xFF
                }
            }
            0xA000..=0xBFFF => {
                // This path also serves OAM/VRAM DMA reads of RTC registers.
                self.synchronize_rtc();
                self.cart
                    .as_mut()
                    .map(|c| c.read_with_open_bus(addr, self.main_bus))
                    .unwrap_or(0xFF)
            }
            0xC000..=0xCFFF => self.wram[0][(addr - 0xC000) as usize],
            0xD000..=0xDFFF => self.wram[self.wram_bank][(addr - 0xD000) as usize],
            0xE000..=0xEFFF => self.wram[0][(addr - 0xE000) as usize],
            0xF000..=0xFDFF => self.wram[self.wram_bank][(addr - 0xF000) as usize],
            0xFE00..=0xFE9F => {
                if self.ppu.oam_read_accessible_at_speed(self.key1 & 0x80 != 0) {
                    self.oam_bug_next_access = None;
                    let val = self.ppu.oam[(addr - 0xFE00) as usize];
                    if trace_oambug_enabled() && self.ppu.lcd_enabled() {
                        let pc_str = self
                            .last_cpu_pc
                            .map(|p| format!("{:04X}", p))
                            .unwrap_or_else(|| "<none>".to_string());
                        let (mode, mode_clock, accessed_row, row) =
                            self.ppu.debug_oam_bug_snapshot();
                        let (stage, cycle, _, _) = self.ppu.debug_startup_snapshot();
                        core_trace!(
                            target: "vibe_emu_core::oambug",
                            "read ok pc={} addr={:04X} val={:02X} ppu_mode={} mode_clock={} accessed_oam_row={:?} row={:?} dmg_stage={:?} dmg_cycle={:?}",
                            pc_str,
                            addr,
                            val,
                            mode,
                            mode_clock,
                            accessed_row,
                            row,
                            stage,
                            cycle
                        );
                    }
                    val
                } else {
                    if !self.model.is_cgb() {
                        let access = self
                            .oam_bug_next_access
                            .take()
                            .unwrap_or(OamBugAccess::Read);
                        if trace_oambug_enabled() {
                            let pc_str = self
                                .last_cpu_pc
                                .map(|p| format!("{:04X}", p))
                                .unwrap_or_else(|| "<none>".to_string());
                            let (mode, mode_clock, accessed_row, row) =
                                self.ppu.debug_oam_bug_snapshot();
                            let (stage, cycle, _, _) = self.ppu.debug_startup_snapshot();
                            core_trace!(
                                target: "vibe_emu_core::oambug",
                                "read blocked pc={} addr={:04X} access={:?} ppu_mode={} mode_clock={} accessed_oam_row={:?} row={:?} dmg_stage={:?} dmg_cycle={:?}",
                                pc_str,
                                addr,
                                access,
                                mode,
                                mode_clock,
                                accessed_row,
                                row,
                                stage,
                                cycle
                            );
                        }
                        self.ppu.oam_bug_access(addr, access);
                    } else {
                        self.oam_bug_next_access = None;
                    }
                    0xFF
                }
            }
            0xFEA0..=0xFEFF => {
                if self.model.is_cgb() {
                    self.oam_bug_next_access = None;
                    return self.read_cgb_unusable_oam(addr);
                }
                if self.ppu.oam_read_accessible() {
                    self.oam_bug_next_access = None;
                    0
                } else {
                    let access = self
                        .oam_bug_next_access
                        .take()
                        .unwrap_or(OamBugAccess::Read);
                    self.ppu.oam_bug_access(addr, access);
                    0xff
                }
            }
            0xFF00 => {
                if let Some(sgb) = self.ppu.sgb.as_ref().filter(|sgb| sgb.is_command_host()) {
                    let value = self.input.read_player(sgb.current_player());
                    if value & 0x30 == 0x30 {
                        (value & 0xf0) | sgb.controller_id()
                    } else {
                        value
                    }
                } else {
                    self.input.read()
                }
            }
            0xFF01 | 0xFF02 => self.serial.read(addr),
            0xFF04..=0xFF07 => self.timer.read(addr),
            // IF: upper 3 bits are unused and read back as 1 on hardware.
            0xFF0F => self.if_reg | 0xE0,
            0xFF10..=0xFF3F => self.apu.read_reg(addr),
            0xFF41 => self.ppu.read_stat(self.key1 & 0x80 != 0),
            0xFF44 => self.ppu.read_ly(self.key1 & 0x80 != 0),
            0xFF40 | 0xFF42..=0xFF43 | 0xFF45 | 0xFF47..=0xFF4B | 0xFF68..=0xFF6B => {
                self.ppu.read_reg(addr)
            }
            0xFF46 => self.ppu.dma,
            // HDMA1-4 are write-only, on every model/revision.
            0xFF51..=0xFF54 => 0xFF,
            0xFF55 => {
                if !self.ppu.is_cgb_native_mode() {
                    0xFF
                } else if self.hdma.active {
                    // Busy flag (bit 7) is cleared while the DMA is running.
                    self.hdma.blocks.saturating_sub(1) & 0x7F
                } else if self.hdma.cancelled {
                    // Cancelling also loads the length register from this write.
                    0x80 | self.hdma.blocks.saturating_sub(1)
                } else {
                    // Hardware returns 0xFF once HDMA/GDMA has completed or no transfer is pending.
                    0xFF
                }
            }
            0xFF4D => {
                if self.ppu.is_cgb_native_mode() {
                    (self.key1 & 0x81) | 0x7E
                } else {
                    0xFF
                }
            }
            0xFF56 => {
                if self.ppu.is_cgb_native_mode() {
                    self.rp | 0xC0
                } else {
                    0xFF
                }
            }
            0xFF4F => {
                if self.model.is_cgb() {
                    0xFE | self.ppu.vram_bank as u8
                } else {
                    0xFF
                }
            }
            0xFF70 => {
                if self.ppu.is_cgb_native_mode() {
                    self.wram_bank as u8
                } else {
                    0xFF
                }
            }
            0xFF72 => {
                if self.model.is_cgb() {
                    self.undoc_ff72
                } else {
                    0xFF
                }
            }
            0xFF73 => {
                if self.model.is_cgb() {
                    self.undoc_ff73
                } else {
                    0xFF
                }
            }
            0xFF74 => {
                if self.ppu.is_cgb_native_mode() {
                    self.undoc_ff74
                } else {
                    // DMG: read-only, locked to $FF.
                    0xFF
                }
            }
            0xFF75 => {
                if self.model.is_cgb() {
                    // Only bits 4-6 are readable/writable; other bits read high.
                    (self.undoc_ff75 & 0x70) | 0x8F
                } else {
                    0xFF
                }
            }
            0xFF76 | 0xFF77 => {
                if self.model.is_cgb() {
                    self.apu.read_pcm(addr)
                } else {
                    0xFF
                }
            }
            0xFF80..=0xFFFE => self.hram[(addr - 0xFF80) as usize],
            0xFFFF => self.ie_reg,
            _ => 0xFF,
        }
    }

    /// Inspect the current mapped memory without performing a CPU bus access.
    ///
    /// This does not advance devices, change bus latches, trigger watchpoints or
    /// OAM corruption, or consume register-read effects. VRAM, OAM and wave RAM
    /// remain inspectable during DMA/rendering. Cartridge RAM still follows its
    /// mapper's enable/bank selection. Deferred device state is not synchronized;
    /// in particular PCM registers show the last cached output.
    pub fn peek_byte(&mut self, addr: u16) -> u8 {
        match addr {
            0x0000..=0x7FFF
                if self.boot_mapped
                    && (addr <= 0x00FF
                        || (self.model.is_cgb() && (0x0200..=0x08FF).contains(&addr))) =>
            {
                self.boot_rom
                    .as_ref()
                    .and_then(|rom| rom.get(addr as usize).copied())
                    .unwrap_or(0xFF)
            }
            0x0000..=0x7FFF | 0xA000..=0xBFFF => self
                .cart
                .as_mut()
                .map(|cart| cart.peek_with_open_bus(addr, self.main_bus))
                .unwrap_or(0xFF),
            0x8000..=0x9FFF => self.ppu.vram[self.ppu.vram_bank][(addr - 0x8000) as usize],
            0xFE00..=0xFE9F => self.ppu.oam[(addr - 0xFE00) as usize],
            0xFEA0..=0xFEFF if self.model.is_cgb() => self.read_cgb_unusable_oam(addr),
            0xFEA0..=0xFEFF => {
                if self.ppu.oam_read_accessible() {
                    0
                } else {
                    0xff
                }
            }
            0xFF10..=0xFF3F | 0xFF76..=0xFF77 => self.apu.peek_reg(addr),
            0xFF69 | 0xFF6B => self.ppu.peek_palette_data(addr),
            // The remaining RAM and I/O reads have no read-side effects. Bypass
            // DMA ownership checks, which can themselves access the cartridge.
            _ => self.read_byte_inner(addr, true),
        }
    }

    /// Read a byte from the memory map, subject to DMA blocking and bus-open rules.
    pub fn read_byte(&mut self, addr: u16) -> u8 {
        // Ordinary memory neither observes peripheral clocks nor changes bus
        // ownership. Keep it in this small dispatcher; device reads and ROM
        // overlays/conflicts retain the synchronized path below.
        let value = match addr {
            0x0000..=0x7fff if !self.boot_mapped && self.dma_cycles == 0 => {
                self.cart.as_mut().map_or(0xff, |cart| cart.read_rom(addr))
            }
            0xc000..=0xcfff | 0xe000..=0xefff if self.dma_cycles == 0 => {
                self.wram[0][usize::from(addr & 0xfff)]
            }
            0xd000..=0xdfff | 0xf000..=0xfdff if self.dma_cycles == 0 => {
                self.wram[self.wram_bank][usize::from(addr & 0xfff)]
            }
            0xff80..=0xfffe => self.hram[usize::from(addr - 0xff80)],
            _ => return self.read_byte_observed(addr),
        };
        self.latch_cpu_bus(addr, value, false);
        self.watchpoints.note_read(self.last_cpu_pc, addr, value);
        value
    }

    #[inline(never)]
    fn read_byte_observed(&mut self, addr: u16) -> u8 {
        self.synchronize_ppu_access(addr);
        if (0xff04..=0xff07).contains(&addr) {
            self.synchronize_timer();
        }
        let value = self.read_byte_inner(addr, false);
        self.latch_cpu_bus(addr, value, false);
        self.watchpoints.note_read(self.last_cpu_pc, addr, value);
        value
    }

    #[doc(hidden)]
    pub fn debug_io_snapshot(&mut self) -> [u8; 0x80] {
        let mut io = [0u8; 0x80];
        for (index, byte) in io.iter_mut().enumerate() {
            *byte = self.read_byte_inner(0xFF00 + index as u16, true);
        }
        io
    }

    fn dma_read_byte(&mut self, addr: u16) -> u8 {
        let addr = if !self.model.is_cgb() && (0xFE00..=0xFF9F).contains(&addr) {
            addr.wrapping_sub(0x2000)
        } else {
            addr
        };

        if (0xff04..=0xff07).contains(&addr) {
            self.synchronize_timer();
        }

        // DMA owns the VRAM bus independently of the CPU access lock.
        if (0x8000..=0x9fff).contains(&addr) {
            return self.ppu.vram[self.ppu.vram_bank][(addr & 0x1fff) as usize];
        }
        self.read_byte_inner(addr, true)
    }

    /// Write a byte to the memory map.
    pub fn write_byte(&mut self, addr: u16, val: u8) {
        self.synchronize_ppu_access(addr);
        self.latch_cpu_bus(addr, val, true);
        self.watchpoints.note_write(self.last_cpu_pc, addr, val);
        if self.dma_cycles > 0 {
            match self.oam_dma_access(addr) {
                OamDmaAccess::Independent => {}
                OamDmaAccess::Blocked => return,
                OamDmaAccess::WorkRam(bank) => {
                    self.wram[bank][usize::from(addr & 0xfff)] = val;
                    return;
                }
                OamDmaAccess::TransferByte(index) => {
                    // Both devices drive the active transfer. DMG WRAM
                    // drives low bits through a CPU write. CGB isolates
                    // its WRAM source, and a VRAM write drives zero.
                    if self.is_cgb() {
                        if addr < 0xc000 {
                            self.ppu.oam[index] = if self.dma_source & 0xe000 == 0x8000 {
                                0
                            } else {
                                val
                            };
                        }
                    } else if self.dma_source >= 0xc000 {
                        self.ppu.oam[index] &= val;
                    } else {
                        self.ppu.oam[index] = val;
                    }
                    return;
                }
            }
        }

        match addr {
            0x8000..=0x9FFF => {
                let allow = self.ppu.vram_write_accessible();
                if trace_lcdc_enabled() && val == 0x81 {
                    let pc_str = self
                        .last_cpu_pc
                        .map(|p| format!("{:04X}", p))
                        .unwrap_or_else(|| "<none>".to_string());
                    let (stage, cycle, mode, mode_clock) = self.ppu.debug_startup_snapshot();
                    core_trace!(
                        target: "vibe_emu_core::lcdc",
                        "VRAM write pc={} addr={:04X} val={:02X} bank={} allow={} dmg_stage={:?} dmg_cycle={:?} ppu_mode={} mode_clock={}",
                        pc_str,
                        addr,
                        val,
                        self.ppu.vram_bank,
                        allow,
                        stage,
                        cycle,
                        mode,
                        mode_clock
                    );
                }

                if allow {
                    self.ppu.vram[self.ppu.vram_bank][(addr - 0x8000) as usize] = val;
                } else {
                    #[cfg(feature = "ppu-trace")]
                    {
                        let pc_str = self
                            .last_cpu_pc
                            .map(|p| format!("{:04X}", p))
                            .unwrap_or_else(|| "<none>".to_string());
                        core_trace!(
                            target: "vibe_emu_core::ppu",
                            "VRAM write blocked addr={:04X} val={:02X} bank={} pc={}",
                            addr,
                            val,
                            self.ppu.vram_bank,
                            pc_str
                        );
                    }
                }
            }
            0x0000..=0x7FFF | 0xA000..=0xBFFF => {
                self.synchronize_rtc();
                if let Some(cart) = self.cart.as_mut() {
                    cart.write(addr, val);
                }
            }
            0xC000..=0xCFFF => self.wram[0][(addr - 0xC000) as usize] = val,
            0xD000..=0xDFFF => self.wram[self.wram_bank][(addr - 0xD000) as usize] = val,
            0xE000..=0xEFFF => self.wram[0][(addr - 0xE000) as usize] = val,
            0xF000..=0xFDFF => self.wram[self.wram_bank][(addr - 0xF000) as usize] = val,
            0xFE00..=0xFE9F => {
                let allow = self
                    .ppu
                    .oam_write_accessible_at_speed(self.key1 & 0x80 != 0);
                if trace_lcdc_enabled() && val == 0x81 {
                    let pc_str = self
                        .last_cpu_pc
                        .map(|p| format!("{:04X}", p))
                        .unwrap_or_else(|| "<none>".to_string());
                    let (stage, cycle, mode, mode_clock) = self.ppu.debug_startup_snapshot();
                    core_trace!(
                        target: "vibe_emu_core::lcdc",
                        "OAM write pc={} addr={:04X} val={:02X} allow={} dmg_stage={:?} dmg_cycle={:?} ppu_mode={} mode_clock={}",
                        pc_str,
                        addr,
                        val,
                        allow,
                        stage,
                        cycle,
                        mode,
                        mode_clock
                    );
                }

                if allow {
                    self.oam_bug_next_access = None;
                    self.ppu.write_oam_byte(addr, val);
                } else if !self.model.is_cgb() {
                    let access = self
                        .oam_bug_next_access
                        .take()
                        .unwrap_or(OamBugAccess::Write);
                    if trace_oambug_enabled() {
                        let pc_str = self
                            .last_cpu_pc
                            .map(|p| format!("{:04X}", p))
                            .unwrap_or_else(|| "<none>".to_string());
                        let (mode, mode_clock, accessed_row, row) =
                            self.ppu.debug_oam_bug_snapshot();
                        let (stage, cycle, _, _) = self.ppu.debug_startup_snapshot();
                        core_trace!(
                            target: "vibe_emu_core::oambug",
                            "write blocked pc={} addr={:04X} val={:02X} access={:?} ppu_mode={} mode_clock={} accessed_oam_row={:?} row={:?} dmg_stage={:?} dmg_cycle={:?}",
                            pc_str,
                            addr,
                            val,
                            access,
                            mode,
                            mode_clock,
                            accessed_row,
                            row,
                            stage,
                            cycle
                        );
                    }
                    self.ppu.oam_bug_access(addr, access);
                } else {
                    self.oam_bug_next_access = None;
                }
            }
            0xFEA0..=0xFEFF => {
                if self.model.is_cgb() {
                    self.oam_bug_next_access = None;
                    self.write_cgb_unusable_oam(addr, val);
                    return;
                }
                // Unusable region: ignore writes, but the CPU still drives the address bus.
                // On DMG, blocked CPU accesses in $FE00-$FEFF during mode 2 can trigger
                // the OAM corruption bug even if the address is in the unusable subrange.
                if !self.model.is_cgb() && !self.ppu.oam_write_accessible() {
                    let access = self
                        .oam_bug_next_access
                        .take()
                        .unwrap_or(OamBugAccess::Write);
                    // No extra tracing here; just route the blocked write to the PPU OAM-bug
                    // handler. Tracing was removed to keep logs clean.
                    self.ppu.oam_bug_access(addr, access);
                } else {
                    self.oam_bug_next_access = None;
                }
            }
            0xFF00 => {
                if let Some(sgb) = &mut self.ppu.sgb {
                    sgb.write_joyp(val);
                }
                self.input.write(val);
            }
            0xFF01 | 0xFF02 => self.serial.write(addr, val),
            0xFF04 => {
                self.reset_div();
            }
            0xFF05..=0xFF07 => {
                self.synchronize_timer();
                self.timer.write(addr, val, &mut self.if_reg);
            }
            // IF: only bits 0-4 are writable; bits 5-7 remain set.
            0xFF0F => self.if_reg = (val & 0x1F) | 0xE0,
            0xFF14 | 0xFF19 | 0xFF26 => {
                let double_speed = self.key1 & 0x80 != 0;
                let div = self.cpu_div();
                self.apu.write_reg_with_div(addr, val, div, double_speed);
            }
            0xFF10..=0xFF3F => self.apu.write_reg(addr, val),
            0xFF40 => {
                let lcd_was_on = self.ppu.lcd_enabled();
                let was_hblank = self.ppu.in_hblank();
                let old = self.ppu.read_reg(0xFF40);
                if trace_lcdc_enabled() {
                    let pc_str = self
                        .last_cpu_pc
                        .map(|p| format!("{:04X}", p))
                        .unwrap_or_else(|| "<none>".to_string());
                    core_trace!(
                        target: "vibe_emu_core::lcdc",
                        "LCDC write pc={} old={:02X} new={:02X}",
                        pc_str,
                        old,
                        val
                    );
                }
                if !self.model.is_cgb() && lcd_was_on && self.ppu.mode == 3 {
                    // DMG LCDC writes during mode 3 are conflict-prone: the
                    // bus first exposes a transitional value, then the target
                    // value is observed one dot later.
                    // OBJ disable releases the fetch bus on the write strobe.
                    // An enable still propagates with the latched LCDC bits.
                    let transitional = ((old & !1) | (val & 1)) & (val | !2);
                    self.ppu.write_reg(addr, transitional);
                    if val != transitional {
                        let delay = dmg_mode3_lcdc_delay_dots();
                        if delay == 0 {
                            self.ppu.write_reg(addr, val);
                        } else {
                            self.ppu.queue_lcdc_write(val, delay);
                        }
                    }
                } else {
                    self.ppu.write_reg(addr, val);
                }
                if !lcd_was_on && self.ppu.lcd_enabled() {
                    self.ppu.on_lcd_enable(self.key1 & 0x80 != 0);
                }
                if lcd_was_on && !self.ppu.lcd_enabled() && !was_hblank && self.hdma_armed() {
                    // LCD-off enters mode 0 once. Only one block gets a grant.
                    self.hdma.requested = true;
                }
            }
            0xFF41 => self.ppu.write_stat(val, &mut self.if_reg),
            0xFF45 => self
                .ppu
                .write_lyc(val, self.key1 & 0x80 != 0, &mut self.if_reg),
            0xFF47..=0xFF49
                if self.ppu.is_cgb_dmg_compat_mode()
                    && self.key1 & 0x80 == 0
                    && (self.ppu.mode == 3
                        || (self.ppu.in_hblank() && self.ppu.mode_clock() < 8))
                    && !matches!(self.cgb_revision(), CgbRevision::RevD | CgbRevision::RevE) =>
            {
                // Before CGB-D the compatibility palette write strobe reaches
                // the LCD one dot later (Mealybug m3_bgp_change/obp0_change).
                self.ppu.queue_reg_write(addr, val, 1);
            }
            0xFF42..=0xFF44 | 0xFF47..=0xFF4B | 0xFF68..=0xFF6B => self
                .ppu
                .write_reg_with_boot_access(addr, val, self.boot_mapped),
            0xFF51 => {
                if self.ppu.is_cgb_native_mode() {
                    self.hdma.src = (val as u16) << 8 | (self.hdma.src & 0x00FF);
                }
            }
            0xFF52 => {
                if self.ppu.is_cgb_native_mode() {
                    self.hdma.src = (self.hdma.src & 0xFF00) | (val & 0xF0) as u16;
                }
            }
            0xFF53 => {
                if self.ppu.is_cgb_native_mode() {
                    let vram_hi = val as u16;
                    let raw = (vram_hi << 8) | (self.hdma.dst & 0x00F0);
                    self.hdma.dst = raw;
                }
            }
            0xFF54 => {
                if self.ppu.is_cgb_native_mode() {
                    let raw = (self.hdma.dst & 0xFF00) | (val as u16 & 0x00F0);
                    self.hdma.dst = raw;
                }
            }
            0xFF55 => {
                if !self.ppu.is_cgb_native_mode() {
                    return;
                }
                let granted = std::mem::take(&mut self.hdma.requested);
                let requested_blocks = (val & 0x7F) + 1;
                if self.hdma_armed() && (val & 0x80) == 0 {
                    // FF55 latches bits 0-6 even when bit 7 cancels HBlank DMA.
                    self.hdma.active = false;
                    self.hdma.blocks = requested_blocks;
                    self.hdma.cancelled = true;
                    // Clearing HDMA5 prevents future requests. A block
                    // already granted by the LCD still owns the bus.
                    if granted {
                        self.start_vram_dma_burst(1);
                    }
                } else if val & 0x80 == 0 {
                    self.hdma.mode = DmaMode::Gdma;
                    self.hdma.active = true;
                    self.hdma.cancelled = false;
                    self.hdma.blocks = requested_blocks;
                    self.start_vram_dma_burst(requested_blocks);
                } else {
                    self.hdma.mode = DmaMode::Hdma;
                    self.hdma.blocks = requested_blocks;
                    self.hdma.active = true;
                    self.hdma.cancelled = false;
                    // The LCD releases the HBlank grant before the next line.
                    // A write in that interval must wait for another HBlank.
                    // HDMA5 is written at the start of this emulated bus
                    // cycle. The controller samples the grant at its end.
                    let write_dots = if self.key1 & 0x80 != 0 { 2 } else { 4 };
                    self.hdma.requested =
                        granted || !self.ppu.lcd_enabled() || self.in_hdma_period(write_dots);
                }
            }
            0xFF4D => {
                if self.ppu.is_cgb_native_mode() {
                    self.key1 = (self.key1 & 0x80) | (val & 0x01);
                }
            }
            0xFF4C => {
                if self.model.is_cgb() && self.boot_mapped {
                    // KEY0 bit 2 selects DMG compatibility mode on CGB
                    // hardware. CGB boot ROMs set this near handoff for DMG
                    // cartridges, after rendering the native CGB logo path.
                    self.ppu.set_dmg_compat_mode((val & 0x04) != 0);
                    self.serial.set_dmg_compat_mode((val & 0x04) != 0);
                }
            }
            0xFF56 => {
                if self.model.is_cgb() {
                    self.rp = val & 0xC1;
                }
            }
            0xFF4F => {
                if self.ppu.is_cgb_native_mode() {
                    self.ppu.vram_bank = (val & 0x01) as usize;
                }
            }
            0xFF46 => {
                self.ppu.dma = val;
                let src = (val as u16) << 8;
                self.pending_dma = Some(src);
                // DMA starts after two M-cycles. `pending_delay` is tracked
                // in T-cycles (dots). In double-speed mode an M-cycle is 2
                // T-cycles instead of 4, so halve the delay there.
                self.pending_delay = if self.key1 & 0x80 != 0 { 4 } else { 8 };
                #[cfg(feature = "ppu-trace")]
                {
                    let region = if (0x0000..=0x7FFF).contains(&src) {
                        "ROM"
                    } else if (0xA000..=0xBFFF).contains(&src) {
                        "CARTRAM"
                    } else if (0xC000..=0xDFFF).contains(&src) || (0xE000..=0xFDFF).contains(&src) {
                        "WRAM"
                    } else {
                        "OTHER"
                    };
                    let pc_str = self
                        .last_cpu_pc
                        .map(|p| format!("{:04X}", p))
                        .unwrap_or_else(|| "<none>".to_string());
                    core_trace!(
                        target: "vibe_emu_core::dma",
                        "pending OAM DMA scheduled src={:04X} region={} pending_delay=8 pc={}",
                        src,
                        region,
                        pc_str
                    );
                }
            }
            0xFF50 => self.boot_mapped = false,
            0xFF70 => {
                if self.ppu.is_cgb_native_mode() {
                    let bank = (val & 0x07) as usize;
                    self.wram_bank = if bank == 0 { 1 } else { bank };
                }
            }
            0xFF72 => {
                if self.model.is_cgb() {
                    self.undoc_ff72 = val;
                }
            }
            0xFF73 => {
                if self.model.is_cgb() {
                    self.undoc_ff73 = val;
                }
            }
            0xFF74 => {
                if self.ppu.is_cgb_native_mode() {
                    self.undoc_ff74 = val;
                }
            }
            0xFF75 => {
                if self.model.is_cgb() {
                    self.undoc_ff75 = val & 0x70;
                }
            }
            0xFF80..=0xFFFE => self.hram[(addr - 0xFF80) as usize] = val,
            0xFFFF => self.ie_reg = val,
            _ => {}
        }
    }

    /// Write to VRAM bypassing mode checks (used by DMA transfers)
    fn vram_dma_write(&mut self, addr: u16, val: u8) {
        self.ppu.invalidate_mode3_obj_data();
        self.ppu.vram[self.ppu.vram_bank][(addr - 0x8000) as usize] = val;
    }

    /// Take and return all bytes output by the serial link since the last call.
    pub fn take_serial(&mut self) -> Vec<u8> {
        self.serial.take_output()
    }

    pub(crate) fn set_dma_halted(&mut self, halted: bool) {
        if self.model != Model::Mgb {
            self.ppu.mgb_halted_dma_bus = None;
            return;
        }
        if !halted || self.dma_cycles == 0 {
            if self.ppu.mgb_halted_dma_bus.is_some() {
                // Deferred sprite fetches must still see the old held bus.
                self.synchronize_ppu();
                self.ppu.mgb_halted_dma_bus = None;
            }
            return;
        }
        if self.ppu.mgb_halted_dma_bus.is_some() {
            return;
        }
        self.synchronize_ppu();
        // On MGB, HALT gates DMA while the in-flight word still drives OAM.
        // The measured corruption is described in Mooneye's
        // madness/mgb_oam_dma_halt_sprites.s. No bytes are committed to OAM.
        let next = ((640 - self.dma_cycles).div_ceil(4) as usize).min(159);
        let incoming = self.dma_read_byte(self.dma_source.wrapping_add(next as u16));
        let word = next & !1;
        let enabled = self.ppu.oam.as_chunks::<4>().0.iter().any(|row| {
            (0x98..=0x9f).contains(&row[0])
                && row[1] <= 0xa7
                && (9..=0x9f).contains(&row[2])
                && row[3] <= 0xa7
        });
        self.ppu.mgb_halted_dma_bus = Some(if enabled {
            [
                (self.ppu.oam[word] | incoming) & 0xfc,
                self.ppu.oam[word + 1] | incoming,
            ]
        } else {
            [0xff; 2]
        });
    }

    /// DMA counts CPU machine cycles. Preserve the byte and startup phase
    /// when a speed switch changes how many PPU dots each M-cycle occupies.
    pub(crate) fn rescale_dma_for_speed_switch(&mut self) {
        if self.key1 & 0x80 == 0 {
            self.dma_cycles = self.dma_cycles.div_ceil(2);
            self.pending_delay = self.pending_delay.div_ceil(2);
        } else {
            self.dma_cycles *= 2;
            self.pending_delay *= 2;
        }
    }

    /// Advance the ongoing OAM DMA transfer if active.
    #[inline]
    pub fn dma_step(&mut self, cycles: u16) {
        if self.dma_cycles == 0 && self.pending_delay == 0 {
            self.ppu.oam_dma_current_dest = 0xA1;
            return;
        }

        self.dma_step_active(cycles, false);
    }

    // Ordinary CPU ticks only need the idle check above. Keep the byte transfer
    // and bus-conflict machinery out of that frequently inlined path.
    #[inline(never)]
    fn dma_step_active(&mut self, cycles: u16, vram_dma_owns_bus: bool) {
        for _ in 0..cycles {
            self.ppu.oam_dma_current_dest = 0xA1;
            if self.pending_delay > 0 {
                self.pending_delay -= 1;
                if self.pending_delay == 0
                    && let Some(src) = self.pending_dma.take()
                {
                    self.dma_source = src;
                    // Number of T-cycles for the OAM DMA transfer: 160 M-cycles.
                    // In normal speed M-cycle = 4 T-cycles => 160 * 4 = 640.
                    // In double-speed M-cycle = 2 T-cycles => 160 * 2 = 320.
                    self.dma_cycles = if self.key1 & 0x80 != 0 { 320 } else { 640 };
                    #[cfg(feature = "ppu-trace")]
                    {
                        let region = if (0x0000..=0x7FFF).contains(&src) {
                            "ROM"
                        } else if (0xA000..=0xBFFF).contains(&src) {
                            "CARTRAM"
                        } else if (0xC000..=0xDFFF).contains(&src)
                            || (0xE000..=0xFDFF).contains(&src)
                        {
                            "WRAM"
                        } else {
                            "OTHER"
                        };
                        core_trace!(
                            target: "vibe_emu_core::dma",
                            "OAM DMA started src={:04X} region={} dma_cycles={}",
                            src,
                            region,
                            self.dma_cycles
                        );
                    }
                }
            }

            if self.dma_cycles == 0 {
                continue;
            }

            #[cfg(feature = "ppu-trace")]
            {
                self.last_cpu_pc = None;
            }
            let per_byte = if self.key1 & 0x80 != 0 { 2 } else { 4 };
            let initial = if self.key1 & 0x80 != 0 { 320 } else { 640 };
            let elapsed = initial - self.dma_cycles;
            let current_dest = ((elapsed / per_byte) + 1).min(0xA1) as u8;
            self.ppu.oam_dma_current_dest = current_dest;
            if elapsed.is_multiple_of(per_byte) {
                let idx: u16 = elapsed / per_byte;
                if idx < 0xA0 && !vram_dma_owns_bus {
                    // Clear `last_cpu_pc` to avoid attributing DMA-originated reads
                    // to the last CPU instruction that happened to run. DMA
                    // engine operations are independent of the CPU and should
                    // not surface a CPU PC in logs.
                    #[cfg(feature = "ppu-trace")]
                    {
                        self.last_cpu_pc = None;
                    }
                    let byte = if self.is_cgb() && self.dma_source >= 0xe000 {
                        0xff
                    } else {
                        self.dma_read_byte(self.dma_source.wrapping_add(idx))
                    };
                    self.ppu.oam[idx as usize] = byte;
                }
            }

            if self.dma_source & 0xe000 == 0x8000 {
                self.ppu
                    .dmg_oam_dma_vram_conflict(self.dma_source.wrapping_add(elapsed / per_byte));
            }
            self.dma_cycles -= 1;
        }
    }

    /// Whether a DMA transfer is in progress.
    pub fn dma_active(&self) -> bool {
        self.dma_cycles > 0 || self.pending_delay > 0
    }

    /// Whether a General DMA stall is in progress.
    pub fn gdma_active(&self) -> bool {
        self.gdma_cycles > 0
    }

    /// Advance the VRAM DMA engine by CPU machine cycles, without stepping other devices.
    pub fn gdma_step(&mut self, cycles: u16) {
        let dots_per_cycle = if self.key1 & 0x80 != 0 { 2 } else { 4 };
        for _ in 0..u32::from(cycles).min(self.gdma_cycles) {
            for _ in 0..dots_per_cycle {
                self.vram_dma_dot();
            }
            self.finish_vram_dma_mcycle();
        }
    }

    pub(crate) fn finish_vram_dma_mcycle(&mut self) {
        self.gdma_cycles = self.gdma_cycles.saturating_sub(1);
    }

    #[inline]
    fn sanitize_vram_dma_dest(addr: u16) -> u16 {
        0x8000 | (addr & 0x1FF0)
    }

    fn start_vram_dma_burst(&mut self, blocks: u8) {
        // Only overflowing the full destination counter stops the transfer.
        // The physical VRAM address wraps independently every 8 KiB.
        let until_wrap = 0x10000 - u32::from(self.hdma.dst);
        let bytes = (u32::from(blocks) * 16).min(until_wrap);
        self.hdma.burst_bytes = bytes as u16;
        // Two dots acquire the bus, then each byte occupies two dots. Normal
        // speed also needs two dots at the end to release on an M boundary.
        self.hdma.dots_until_byte = 2;
        self.hdma.latched_byte = None;
        self.gdma_cycles = 1 + if self.key1 & 0x80 != 0 {
            bytes
        } else {
            bytes / 2
        };
    }

    pub(crate) fn step_dma_buses(&mut self) {
        // Both counters run. The VRAM DMA source drives the bus until its
        // final byte, preventing the other DMA from driving the OAM write.
        if self.dma_active() {
            self.dma_step_active(1, self.hdma.burst_bytes > 1);
        }
        self.vram_dma_dot();
    }

    pub(crate) fn vram_dma_dot(&mut self) {
        if self.hdma.burst_bytes == 0 {
            return;
        }
        self.hdma.dots_until_byte -= 1;
        if self.hdma.dots_until_byte != 0 {
            return;
        }
        self.hdma.dots_until_byte = 2;
        if let Some(byte) = self.hdma.latched_byte.take() {
            self.vram_dma_write(0x8000 | (self.hdma.dst & 0x1fff), byte);
            self.hdma.dst = self.hdma.dst.wrapping_add(1);
            self.hdma.burst_bytes -= 1;
            if self.hdma.dst & 0xf == 0 && !self.hdma.hold_block_count {
                self.hdma.blocks -= 1;
                if self.hdma.blocks == 0 || self.hdma.dst == 0 {
                    self.hdma.active = false;
                    self.hdma.cancelled = false;
                }
            }
            if self.hdma.burst_bytes == 0 {
                self.hdma.hold_block_count = false;
                return;
            }
        }
        let src = self.hdma.src;
        let byte = match src {
            0x0000..=0x7fff | 0xa000..=0xdfff => self.read_byte_inner(src, true),
            _ => 0xff,
        };
        self.hdma.latched_byte = Some(byte);
        // When OAM samples this bus, both the low address and data are
        // supplied by VRAM DMA. Double speed samples every byte.
        if self.dma_cycles != 0 && (self.key1 & 0x80 != 0 || self.dma_cycles % 4 == 3) {
            let addr = src as u8;
            if addr < 0xa0 {
                self.ppu.oam[usize::from(addr)] = byte;
            } else {
                self.write_cgb_unusable_oam(0xfe00 | u16::from(addr), byte);
            }
        }
        self.hdma.src = src.wrapping_add(1);
    }

    pub(crate) fn hdma_armed(&self) -> bool {
        self.hdma.active && self.hdma.mode == DmaMode::Hdma
    }

    pub(crate) fn observe_hdma_dot(&mut self) {
        if self.hdma_armed()
            && !self.hdma.speed_switch_gates_request
            // The byte engine can accept the next HBlank grant during the
            // release clocks of the preceding block, before the CPU resumes.
            && self.hdma.burst_bytes == 0
            && self.ppu.in_hblank()
            && self.ppu.mode_clock() == self.ppu.hblank_dma_request_dot()
        {
            self.hdma.requested = true;
        }
    }

    fn in_hdma_period(&self, elapsed: u16) -> bool {
        let start = self.ppu.hblank_dma_request_dot();
        let dot = self.ppu.mode_clock() + elapsed;
        // The grant closes before the next scan. Switching a running LCD
        // to double speed advances both edges of the grant by one dot.
        self.ppu.in_hblank() && dot >= start && dot + 2 - start < self.ppu.hblank_target_cycles()
    }

    pub(crate) fn hdma_enter_halt(&mut self) -> bool {
        self.hdma.halted_outside_hblank = !self.in_hdma_period(0);
        self.hdma.requested
    }

    pub(crate) fn latch_speed_switch_dma(&mut self) -> bool {
        self.hdma_enter_halt();
        std::mem::take(&mut self.hdma.requested)
            || (self.key1 & 0x80 != 0 && self.speed_switch_hblank_edge())
    }

    pub(crate) fn speed_switch_hblank_edge(&self) -> bool {
        self.hdma_armed() && self.ppu.in_hblank() && self.ppu.mode_clock() == 0
    }

    pub(crate) fn enter_speed_switch_dma(&mut self, granted: bool, was_double_speed: bool) {
        // Gate new HBlank requests while the oscillator is settling. A grant
        // sampled on the double-speed operand strobe survives until wake.
        self.hdma.speed_switch_gates_request = true;
        self.hdma.requested = granted && was_double_speed;
        self.hdma.resume_instruction_owns_bus = self.hdma.requested;
        if granted && !was_double_speed {
            // The byte engine still has the bus, but STOP gates the block
            // counter. The transfer ends with the old length in HDMA5.
            self.start_vram_dma_burst(1);
            self.hdma.hold_block_count = true;
            self.hdma.active = false;
            self.hdma.cancelled = true;
        }
    }

    pub(crate) fn dma_enter_halt(&mut self) {
        // The transfer already on the OAM bus finishes as HALT gates the
        // byte clock. If it was the last byte, the PPU can scan OAM during
        // HALT; otherwise the bus stays occupied until wakeup.
        if self.dma_cycles != 0 && self.model != Model::Mgb {
            self.dma_step(if self.key1 & 0x80 != 0 { 2 } else { 4 });
        }
    }

    pub(crate) fn dma_leave_halt(&mut self) {
        // MGB holds both the old word and the incoming byte on the bus
        // throughout HALT. Its pending write finishes when clocks resume.
        if self.model == Model::Mgb && self.dma_cycles != 0 {
            self.dma_step(4);
        }
        self.hdma_wake();
    }

    pub(crate) fn hdma_wake(&mut self) {
        self.hdma.speed_switch_gates_request = false;
        if self.hdma.active && self.hdma.halted_outside_hblank && self.in_hdma_period(0) {
            self.hdma.requested = true;
        }
        self.hdma.halted_outside_hblank = false;
    }

    pub(crate) fn service_hdma_request(&mut self) {
        if std::mem::take(&mut self.hdma.resume_instruction_owns_bus) {
            return;
        }
        if self.hdma.requested && !self.gdma_active() {
            self.hdma.requested = false;
            self.hdma_hblank_transfer();
        }
    }

    /// Grant one 16-byte HBlank transfer. The DMA clock copies the bytes
    /// while the CPU is stalled, and updates FF55 at the end of the block.
    pub fn hdma_hblank_transfer(&mut self) {
        if self.hdma_armed() && !self.gdma_active() {
            self.hdma.requested = false;
            self.start_vram_dma_burst(1);
        }
    }

    /// Write 0 to FF04, resetting the CPU divider and propagating the DIV-reset event.
    pub fn reset_div(&mut self) {
        self.reset_div_inner(false);
    }

    pub(crate) fn reset_div_for_speed_switch(&mut self) {
        self.reset_div_inner(true);
    }

    fn reset_div_inner(&mut self, speed_switch: bool) {
        self.synchronize_timer();
        // rDIV reset affects the CPU divider (timer.div). The PPU/APU dot clock
        // domain keeps running and is not reset by writes to FF04.
        let prev_div = self.timer.div;

        // DIV/TIMA are derived from the CPU clock domain.
        if speed_switch {
            self.timer.reset_div_for_speed_switch(
                &mut self.if_reg,
                self.model.cgb_revision().expect("CGB speed switch"),
            );
        } else {
            self.timer.reset_div(&mut self.if_reg);
        }

        let double_speed = self.key1 & 0x80 != 0;
        self.serial
            .on_div_reset(prev_div, double_speed, &mut self.if_reg);
        if speed_switch {
            self.apu.on_speed_switch_div_reset(prev_div, double_speed);
        } else {
            self.apu.on_div_reset(prev_div, double_speed);
        }
    }

    fn tick(&mut self, m_cycles: u32) {
        self.synchronize_timer();
        let dot_cycles = if self.key1 & 0x80 != 0 {
            2 * m_cycles as u16
        } else {
            4 * m_cycles as u16
        };

        let prev_dot_div = self.dot_div;
        self.dot_div = self.dot_div.wrapping_add(dot_cycles);
        let curr_dot_div = self.dot_div;

        // CPU clock cycles: always 4 cycles per M-cycle regardless of CGB speed.
        let cpu_cycles = 4u16.saturating_mul(m_cycles as u16);

        self.timer.step(cpu_cycles, &mut self.if_reg);
        // Advance 2 MHz domain before 1 MHz staging to match APU internal ordering
        self.apu.step(dot_cycles);
        self.apu
            .tick(prev_dot_div, curr_dot_div, self.key1 & 0x80 != 0);
        let _ = self.ppu.step(dot_cycles, &mut self.if_reg);
    }
}

impl Default for Mmu {
    fn default() -> Self {
        Self::new(Model::default())
    }
}

#[cfg(test)]
mod inspection_tests {
    use super::*;
    use crate::watchpoints::Watchpoint;

    #[test]
    fn memory_dispatch_preserves_full_bus_reads_and_observation_state() {
        for model in [Model::default(), Model::Cgb(CgbRevision::RevE)] {
            for boot in [false, true] {
                for dma_source in [None, Some(0x0000), Some(0xc000)] {
                    let make = || {
                        let mut mmu = Mmu::new(model);
                        let mut rom = vec![0; 0x20000];
                        for (i, byte) in rom.iter_mut().enumerate() {
                            *byte = (i as u8).wrapping_mul(17) ^ (i >> 14) as u8;
                        }
                        rom[0x143] = if model.is_cgb() { 0x80 } else { 0 };
                        rom[0x147] = 3;
                        rom[0x148] = 2;
                        rom[0x149] = 3;
                        mmu.load_cart(Cartridge::from_bytes(rom));
                        mmu.write_byte(0x0000, 0x0a);
                        mmu.write_byte(0x2000, 3);
                        mmu.write_byte(0xff70, 5);
                        for (bank, bytes) in mmu.wram.iter_mut().enumerate() {
                            for (offset, byte) in bytes.iter_mut().enumerate() {
                                *byte = (offset as u8).wrapping_mul(29) ^ (bank as u8 * 17);
                            }
                        }
                        for (offset, byte) in mmu.hram.iter_mut().enumerate() {
                            *byte = (offset as u8).wrapping_mul(11);
                        }
                        if boot {
                            mmu.load_boot_rom(vec![0xa5; 0x900]);
                        }
                        if let Some(source) = dma_source {
                            mmu.write_byte(0xff46, (source >> 8) as u8);
                            mmu.dma_step(24);
                        }
                        mmu.last_cpu_pc = Some(0x4567);
                        mmu.watchpoints.set_watchpoints(vec![Watchpoint {
                            id: 7,
                            enabled: true,
                            range: 0..=u16::MAX,
                            on_read: true,
                            on_write: false,
                            on_execute: false,
                            on_jump: false,
                            value_match: None,
                            message: None,
                        }]);
                        mmu
                    };
                    let mut fast = make();
                    let mut reference = make();
                    for addr in 0..=u16::MAX {
                        assert_eq!(
                            fast.read_byte(addr),
                            reference.read_byte_observed(addr),
                            "{model:?}, boot={boot}, DMA={dma_source:?}, address={addr:04x}"
                        );
                        assert_eq!(
                            (fast.data_bus, fast.main_bus),
                            (reference.data_bus, reference.main_bus)
                        );
                        assert_eq!(
                            fast.watchpoints.take_hit(),
                            reference.watchpoints.take_hit()
                        );
                    }
                    // Include mapper/bus latches and side effects of every I/O
                    // read, not just the values returned by the dispatchers.
                    assert!(
                        serde_json::to_value(&fast).unwrap()
                            == serde_json::to_value(&reference).unwrap()
                    );
                }
            }
        }
    }

    #[test]
    fn inspection_preserves_bus_oam_palette_dma_and_watchpoint_state() {
        for model in [
            Model::default(),
            Model::Cgb(CgbRevision::RevE),
            Model::Mgb,
            Model::Sgb,
            Model::Sgb2,
            Model::Agb0,
            Model::Agb,
        ] {
            let mut mmu = Mmu::new(model);
            let mut rom = vec![0; 0x8000];
            rom[0x143] = 0x80;
            rom[0x147] = 0x10; // MBC3 + RTC + SRAM.
            rom[0x149] = 3;
            mmu.load_cart(Cartridge::from_bytes(rom));
            mmu.write_byte(0x0000, 0x0A);
            mmu.write_byte(0xA000, 0x42);
            mmu.write_byte(0xFF40, 0);
            mmu.write_byte(0xFF68, 0x80);
            mmu.write_byte(0xFF69, 0x25);
            mmu.write_byte(0xFF68, 0x80);
            mmu.write_byte(0xFF6A, 0x80);
            mmu.write_byte(0xFF6B, 0x37);
            mmu.write_byte(0xFF6A, 0x80);
            for (index, byte) in mmu.ppu.oam.iter_mut().enumerate() {
                *byte = index as u8;
            }
            mmu.ppu.vram[0][0] = 0x67;
            mmu.write_byte(0xFF40, 0x91);
            mmu.ppu.step(24, &mut mmu.if_reg);
            mmu.oam_bug_next_access = Some(OamBugAccess::Read);
            mmu.pending_ppu_dots = 4;
            mmu.dma_cycles = 640;
            mmu.dma_source = 0;
            mmu.watchpoints.set_watchpoints(vec![Watchpoint {
                id: 1,
                enabled: true,
                range: 0..=0xFFFF,
                on_read: true,
                on_write: false,
                on_execute: false,
                on_jump: false,
                value_match: None,
                message: None,
            }]);
            // Peeking must preserve the last CPU cycle on the SGB2 connector.
            let connector_pins = |mmu: &Mmu| mmu.last_sgb2_bus_cycle().and_then(|c| c.pins_at(5));
            let pins_before_inspection = connector_pins(&mmu);
            assert_eq!(pins_before_inspection.is_some(), model == Model::Sgb2);
            let buses = (mmu.data_bus, mmu.main_bus);
            let oam = mmu.ppu.oam;
            // Inspection may populate the derived ROM mapping cache.
            mmu.peek_byte(0);
            let cart = format!("{:?}", mmu.cart);
            let palette_indices = (mmu.peek_byte(0xFF68), mmu.peek_byte(0xFF6A));
            let audio = mmu.apu.debug_state();
            for addr in 0..=u16::MAX {
                mmu.peek_byte(addr);
            }
            assert_eq!(mmu.peek_byte(0x8000), 0x67);
            assert_eq!(mmu.peek_byte(0xFE01), 1);
            assert_eq!(mmu.peek_byte(0xA000), 0x42);
            assert_eq!((mmu.data_bus, mmu.main_bus), buses);
            assert_eq!(connector_pins(&mmu), pins_before_inspection);
            assert_eq!(mmu.ppu.oam, oam);
            assert!(format!("{:?}", mmu.cart) == cart, "cartridge state changed");
            assert_eq!(mmu.pending_ppu_dots, 4);
            assert_eq!(mmu.dma_cycles, 640);
            assert!(matches!(mmu.oam_bug_next_access, Some(OamBugAccess::Read)));
            assert_eq!(
                (mmu.peek_byte(0xFF68), mmu.peek_byte(0xFF6A)),
                palette_indices
            );
            assert_eq!(mmu.apu.debug_state(), audio);
            assert!(mmu.watchpoints.take_hit().is_none());

            mmu.read_byte(0xC000);
            assert!(mmu.last_sgb2_bus_cycle().is_none()); // DMA owns this cycle.
            assert_eq!(mmu.watchpoints.take_hit().unwrap().addr, 0xC000);
            mmu.peek_byte(0xC001);
            mmu.read_byte(0xC002);
            mmu.peek_byte(0xC003);
            assert_eq!(mmu.watchpoints.take_hit().unwrap().addr, 0xC002);
        }
    }

    #[test]
    fn inspection_keeps_boot_overlay_and_selected_ram_banks() {
        let mut mmu = Mmu::new_power_on(Model::Cgb(CgbRevision::RevE));
        let mut rom = vec![0x55; 0x10000];
        rom[0x147] = 0x03; // MBC1 + SRAM.
        rom[0x149] = 3;
        mmu.load_cart(Cartridge::from_bytes(rom));
        mmu.load_boot_rom(vec![0xAA; 0x900]);
        assert_eq!(mmu.peek_byte(0), 0xAA);
        assert_eq!(mmu.peek_byte(0x100), 0x55);
        assert_eq!(mmu.peek_byte(0x200), 0xAA);
        assert_eq!(mmu.peek_byte(0x900), 0x55);
        mmu.write_byte(0x0000, 0x0A);
        mmu.write_byte(0x6000, 1);
        mmu.write_byte(0x4000, 2);
        mmu.write_byte(0xA000, 0x72);
        mmu.write_byte(0x4000, 1);
        mmu.write_byte(0xA000, 0x31);
        assert_eq!(mmu.peek_byte(0xA000), 0x31);
        mmu.write_byte(0x4000, 2);
        assert_eq!(mmu.peek_byte(0xA000), 0x72);
        mmu.write_byte(0x0000, 0);
        assert_eq!(mmu.peek_byte(0xA000), 0xFF);
    }
}
