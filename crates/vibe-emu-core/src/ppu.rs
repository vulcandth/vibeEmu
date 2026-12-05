use crate::hardware::{CgbRevision, DmgBgpWriteSample, DmgRevision, Model};
use crate::sgb::SgbLcdEvent;

#[inline]
fn env_flag_from_str(value: &str) -> bool {
    !(value.is_empty() || value == "0" || value.eq_ignore_ascii_case("false"))
}

#[inline]
fn env_i16_or(key: &str, default: i16) -> i16 {
    std::env::var(key)
        .ok()
        .and_then(|v| v.trim().parse::<i16>().ok())
        .unwrap_or(default)
}

#[inline]
fn env_u16_or(key: &str, default: u16) -> u16 {
    std::env::var(key)
        .ok()
        .and_then(|v| v.trim().parse::<u16>().ok())
        .unwrap_or(default)
}

#[inline]
fn env_bool_or_false(key: &str) -> bool {
    std::env::var(key)
        .ok()
        .is_some_and(|v| env_flag_from_str(v.trim()))
}

#[inline]
fn env_os_bool_or_false(key: &str) -> bool {
    std::env::var_os(key).is_some_and(|v| env_flag_from_str(v.to_string_lossy().as_ref()))
}

#[inline]
fn env_bool_or_true(key: &str) -> bool {
    std::env::var(key)
        .ok()
        .is_none_or(|v| env_flag_from_str(v.trim()))
}

// Capture process-wide tuning once when the first PPU is constructed. The PPU
// retains this immutable reference so pixel/FIFO paths do not repeatedly acquire
// OnceLock on weakly ordered targets such as ARM11. Trace controls remain separate.
macro_rules! define_ppu_tuning {
    ($($name:ident: $ty:ty = $value:expr,)*) => {
        #[derive(Clone)]
        struct PpuTuning {
            $($name: $ty,)*
        }

        impl PpuTuning {
            fn process_default() -> &'static Self {
                static TUNING: std::sync::OnceLock<PpuTuning> = std::sync::OnceLock::new();
                TUNING.get_or_init(|| Self { $($name: $value,)* })
            }
        }
    };
}

define_ppu_tuning! {
    dmg_mode3_scx_start_delay_bias: i16 = env_i16_or("VIBEEMU_DMG_MODE3_SCX_START_DELAY_BIAS", -1),
    dmg_hblank_render_delay: u16 = env_u16_or("VIBEEMU_DMG_HBLANK_RENDER_DELAY", DMG_HBLANK_RENDER_DELAY),
    dmg_obj_size_tuning: DmgObjSizeTuning = load_obj_size_tuning(),
}

macro_rules! define_trace_env_bool_false {
    ($func:ident, $key:literal) => {
        #[cfg(feature = "ppu-trace")]
        fn $func() -> bool {
            use std::sync::OnceLock;
            static VALUE: OnceLock<bool> = OnceLock::new();
            *VALUE.get_or_init(|| env_bool_or_false($key))
        }

        #[cfg(not(feature = "ppu-trace"))]
        #[inline]
        fn $func() -> bool {
            false
        }
    };
}

macro_rules! define_trace_env_os_bool_false {
    ($func:ident, $key:literal) => {
        #[cfg(feature = "ppu-trace")]
        fn $func() -> bool {
            use std::sync::OnceLock;
            static VALUE: OnceLock<bool> = OnceLock::new();
            *VALUE.get_or_init(|| env_os_bool_or_false($key))
        }

        #[cfg(not(feature = "ppu-trace"))]
        #[inline]
        fn $func() -> bool {
            false
        }
    };
}

define_trace_env_os_bool_false!(oam_bug_trace_enabled, "VIBEEMU_TRACE_OAMBUG");

#[cfg(feature = "ppu-trace")]
macro_rules! ppu_trace {
    ($($arg:tt)*) => {
        core_trace!(target: "vibe_emu_core::ppu", "{}", format_args!($($arg)*));
    };
}

#[cfg(not(feature = "ppu-trace"))]
macro_rules! ppu_trace {
    ($($arg:tt)*) => {};
}

/// Screen width in pixels (Game Boy native resolution).
pub const SCREEN_WIDTH: usize = 160;
/// Screen height in pixels (Game Boy native resolution).
pub const SCREEN_HEIGHT: usize = 144;

// Timing constants per LCD mode in T-cycles
const MODE0_CYCLES: u16 = 204; // HBlank
const MODE1_CYCLES: u16 = 456; // One line during VBlank
const MODE2_CYCLES: u16 = 80; // OAM scan
const MODE3_CYCLES: u16 = 172; // Pixel transfer
// DMG mode 3 peaks around 289 dots on hardware; higher estimates distort
// HBlank timing and split effects.

const DMG_HBLANK_RENDER_DELAY: u16 = 8;

// Total number of T-cycles per scanline.
const LINE_CYCLES: u16 = 456;

// Number of lines spent in VBlank
const VBLANK_LINES: u8 = 10;
const FRAME_DOT_CYCLES: u32 = LINE_CYCLES as u32 * (SCREEN_HEIGHT as u32 + VBLANK_LINES as u32);

// Sprite limits
const MAX_SPRITES_PER_LINE: usize = 10;
const TOTAL_SPRITES: usize = 40;

// Internal memory sizes
const VRAM_BANK_SIZE: usize = 0x2000;
const OAM_SIZE: usize = 0xA0;
// OBJ palette SRAM is not cleared by the native CGB bootstrap. Use a
// reproducible power-on sample, as with WRAM. Source: Gambatte's hardware
// capture (cgbObjpDump), in FF6B auto-increment address order.
// https://github.com/pokemon-speedrunning/gambatte-core/blob/5a41a68c25402421fb1983ddadc9faf2418ddb0f/libgambatte/src/initstate.cpp#L32
const CGB_POWER_ON_OBPD: [u8; PAL_RAM_SIZE] = [
    0x00, 0x00, 0xf2, 0xab, 0x61, 0xc2, 0xd9, 0xba, 0x88, 0x6e, 0xdd, 0x63, 0x28, 0x27, 0xfb, 0x9f,
    0x35, 0x42, 0xd6, 0xd4, 0x50, 0x48, 0x57, 0x5e, 0x23, 0x3e, 0x3d, 0xca, 0x71, 0x21, 0x37, 0xc0,
    0xc6, 0xb3, 0xfb, 0xf9, 0x08, 0x00, 0x8d, 0x29, 0xa3, 0x20, 0xdb, 0x87, 0x62, 0x05, 0x5d, 0xd4,
    0x0e, 0x08, 0xfe, 0xaf, 0x20, 0x02, 0xd7, 0xff, 0x07, 0x6a, 0x55, 0xec, 0x83, 0x40, 0x0b, 0x77,
];
const PAL_RAM_SIZE: usize = 0x40;
const PAL_INDEX_MASK: u8 = 0x3F;
const PAL_UNUSED_BIT: u8 = 0x40;
const PAL_AUTO_INCREMENT_BIT: u8 = 0x80;

// Window X position is clipped if greater than this value
const WINDOW_X_MAX: u8 = 166;

// VRAM layout constants
const BG_MAP_0_BASE: usize = 0x1800;
const BG_MAP_1_BASE: usize = 0x1C00;
const TILE_DATA_0_BASE: usize = 0x0000;
const TILE_DATA_1_BASE: usize = 0x0800;

// LCD modes used in the `mode` field
const MODE_HBLANK: u8 = 0;
const MODE_VBLANK: u8 = 1;
const MODE_OAM: u8 = 2;
const MODE_TRANSFER: u8 = 3;
const MODE3_OBJ_FETCH_STAGE_ATTR_0: u8 = 1;
const MODE3_OBJ_FETCH_STAGE_ATTR_1: u8 = 2;
const MODE3_OBJ_FETCH_STAGE_LOW_0: u8 = 3;
const MODE3_OBJ_FETCH_STAGE_LOW_1: u8 = 4;
const MODE3_OBJ_FETCH_STAGE_HIGH: u8 = 5;

/// DMG OAM corruption bug access classification.
///
/// On DMG hardware, OAM can become corrupted during PPU mode 2 (OAM scan) when
/// the CPU accesses OAM, or when the CPU's 16-bit increment/decrement unit drives
/// an address in the OAM range. CGB hardware is not affected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) enum OamBugAccess {
    /// A CPU read from OAM during mode 2.
    Read,
    /// A CPU write to OAM during mode 2, or a glitched write caused by the CPU
    /// IDU when incrementing/decrementing a 16-bit register in the OAM range.
    Write,
    /// A CPU read that is accompanied by an implied INC/DEC of the address
    /// register (e.g. `LD A,[HL+]` / `LD A,[HL-]`) while pointing into OAM.
    ///
    /// This corresponds to the "Read During Increase/Decrease" corruption pattern.
    ReadDuringIncDec,
}

// The revision-0 boot approximation retains its existing hold and half-cycle
// phase. DMG A/B/C use the exact running LCD handoff state below.
const BOOT_HOLD_CYCLES_DMG0: u16 = 8194;

const DMG_STARTUP_STAGE0_END: u16 = 80;
const DMG_STARTUP_STAGE1_END: u16 = 252;
const DMG_STARTUP_STAGE2_END: u16 = 456;
const DMG_STARTUP_STAGE3_END: u16 = 536;
const DMG_STARTUP_STAGE4_END: u16 = 708;
const DMG_STARTUP_STAGE5_END: u16 = 912;
const DMG_STAGE2_LY1_TICK: u16 = 452;
// Stage 5 keeps LY = 1 until just before the end of the line. The mooneye
// lcdon_timing-GS test samples at machine cycles 174, 175 and 176 across its
// passes (696, 700 and 704 T-cycles). It also checks that LY is still 1 at
// machine cycle 224 (896 T-cycles) during the first pass but has advanced to 2
// by machine cycle 226 (904 T-cycles) on the second pass. Transitioning LY at
// 908 T-cycles satisfies both observations.
const DMG_STAGE5_LY2_TICK: u16 = 908;
// (no DMG-specific VRAM block ticks currently modeled here)
const DMG_BOOT_LOGO_BYTES: usize = 0x30;
const DMG_BOOT_LOGO_VRAM_BASE: usize = 0x0010;
const DMG_BOOT_TRADEMARK_VRAM_BASE: usize = 0x0190;
const DMG_BOOT_LOGO_MAP_9910: usize = 0x1910;
const DMG_BOOT_LOGO_MAP_992F: usize = 0x192F;
const DMG_BOOT_TRADEMARK_BYTES: [u8; 8] = [0x3C, 0x42, 0xB9, 0xA5, 0xB9, 0xA5, 0x42, 0x3C];

// Shared storage for DMG and CGB replay fetchers. Sequencing, pixel payloads,
// palette semantics, and priority rules remain model-specific.
struct PixelFifo<T: Copy + Default> {
    data: [T; 32],
    head: usize,
    len: usize,
}

impl<T: Copy + Default> PixelFifo<T> {
    #[inline]
    fn new() -> Self {
        Self {
            data: [T::default(); 32],
            head: 0,
            len: 0,
        }
    }

    #[inline]
    fn len(&self) -> usize {
        self.len
    }

    #[inline]
    fn is_empty(&self) -> bool {
        self.len == 0
    }

    #[inline]
    fn clear(&mut self) {
        self.head = 0;
        self.len = 0;
    }

    #[inline]
    fn push_back(&mut self, value: T) {
        if self.len >= self.data.len() {
            return;
        }
        let tail = (self.head + self.len) % self.data.len();
        self.data[tail] = value;
        self.len += 1;
    }

    #[inline]
    fn push_front(&mut self, value: T) {
        if self.len >= self.data.len() {
            return;
        }
        self.head = (self.head + self.data.len() - 1) % self.data.len();
        self.data[self.head] = value;
        self.len += 1;
    }

    #[inline]
    fn pop_front(&mut self) -> Option<T> {
        if self.len == 0 {
            return None;
        }
        let value = self.data[self.head];
        self.head = (self.head + 1) % self.data.len();
        self.len -= 1;
        Some(value)
    }
}
// Content-addressed rows remain coherent even when a caller changes public
// VRAM directly. The complete tag is compared; hash collisions only cause misses.
const TILE_ROW_CACHE_LEN: usize = 64;

#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
struct DecodedTileRow {
    key: u32,
    #[serde(with = "crate::save_state::arrays")]
    pixels: [u32; 8],
    #[serde(with = "crate::save_state::arrays")]
    color_zero: [bool; 8],
}

impl DecodedTileRow {
    const EMPTY: Self = Self {
        key: u32::MAX,
        pixels: [0; 8],
        color_zero: [false; 8],
    };
}

/// Pixel Processing Unit emulating the Game Boy / Game Boy Color display hardware.
#[derive(serde::Serialize, serde::Deserialize)]
pub struct Ppu {
    #[serde(skip, default = "PpuTuning::process_default")]
    tuning: &'static PpuTuning,
    /// Two VRAM banks (bank 1 is CGB-only).
    #[serde(with = "crate::save_state::arrays2")]
    pub vram: [[u8; VRAM_BANK_SIZE]; 2],
    /// Currently selected VRAM bank (0 or 1).
    pub vram_bank: usize,
    /// Object Attribute Memory (160 bytes).
    #[serde(with = "crate::save_state::arrays")]
    pub oam: [u8; OAM_SIZE],

    render_vram_blocked: bool,

    model: Model,
    #[serde(skip)]
    sgb_trace_line: Option<u8>,
    #[serde(skip)]
    sgb_lcd_trace: Option<Vec<SgbLcdEvent>>,
    /// True when running a DMG cartridge on CGB hardware (DMG compatibility mode).
    dmg_compat: bool,

    lcdc: u8,
    stat: u8,
    scy: u8,
    scx: u8,
    ly: u8,
    lyc: u8,
    lyc_eq_ly: bool,
    /// The IRQ comparator retains its last valid result while STAT.2 is blanked.
    #[serde(default)]
    held_lyc_irq_match: Option<bool>,
    /// CGB: separate value used for LYC comparison, differs from LY during
    /// line 153 quirk (LY becomes 0 early but comparison uses different timing)
    ly_for_comparison: u8,
    /// DMA source address register (0xFF46).
    pub dma: u8,
    bgp: u8,
    obp0: u8,
    obp1: u8,
    wy: u8,
    wx: u8,

    /// Internal window line counter
    win_line_counter: u8,
    /// DMG can match WX on the last output dot and start fetching on the next line.
    #[serde(default)]
    dmg_window_start_pending: bool,
    /// Once WY matches an enabled window, subsequent lines can start the
    /// window at WX even if software moves WY or hides the window.
    #[serde(alias = "dmg_window_triggered")]
    wy_matched: bool,
    /// First transfer dot eligible for a window start on this line.
    #[serde(default)]
    mode3_wy_match_dot: Option<u16>,
    /// Scheduled WX comparison dot and cost of restarting the tile fetcher.
    #[serde(default)]
    mode3_window_restart: Option<(u16, u16)>,
    /// OBJ fetches after the horizontal STAT comparator has fired.
    #[serde(default)]
    mode3_trailing_sprite_dots: u16,
    #[serde(default)]
    wy_compare_delay: u8,
    /// Delay from a normal-speed CGB LYC write reaching the comparator to IF.1.
    #[serde(default)]
    lyc_write_irq_delay: u8,
    /// LCD enable starts with a mode-0 interval instead of an OAM scan.
    cgb_lcd_startup: bool,
    /// The LCD stays white during the first frame after it is enabled.
    lcd_startup_blank: bool,

    bgpi: u8,
    #[serde(with = "crate::save_state::arrays")]
    bgpd: [u8; PAL_RAM_SIZE],
    obpi: u8,
    #[serde(with = "crate::save_state::arrays")]
    obpd: [u8; PAL_RAM_SIZE],
    #[serde(with = "crate::save_state::arrays")]
    cgb_bg_color_table: [u32; 32],
    #[serde(with = "crate::save_state::arrays")]
    tile_row_cache: [DecodedTileRow; TILE_ROW_CACHE_LEN],
    #[serde(with = "crate::save_state::arrays")]
    cgb_obj_color_table: [u32; 32],
    #[serde(with = "crate::save_state::arrays")]
    dmg_bg_color_table: [u32; 1024],
    #[serde(with = "crate::save_state::arrays2")]
    dmg_obj_color_table: [[u32; 4]; 2],
    /// Object priority mode register (OPRI)
    opri: u8,

    mode_clock: u16,
    /// Current PPU mode (0=HBlank, 1=VBlank, 2=OAM, 3=Transfer).
    pub mode: u8,
    stat_mode: u8,
    stat_mode_delay: u8,
    mode3_target_cycles: u16,
    mode0_target_cycles: u16,
    // Boot handoff and CGB speed switching can pause the LCD clock.
    clock_hold_cycles: u16,
    // The native renderer's dot origin is established by the LCD-enable
    // write. A running LCD retains that origin when the CPU changes speed.
    cgb_lcd_started_double_speed: bool,
    // Current CPU speed determines when native CGB LCDC writes reach the fetcher.
    cgb_double_speed: bool,
    // An LCD restart in DMG rendering mode establishes the fetcher origin.
    // KEY0 switches on an already running native LCD retain its old origin.
    dmg_lcd_restarted: bool,
    // SCY can change after the fetcher starts but before STAT reports mode 3.
    mode2_scy_write: Option<(u8, u8)>,

    /// Completed pixel output in 0x00RRGGBB format; updated once per frame.
    #[serde(with = "crate::save_state::arrays")]
    pub framebuffer: [u32; SCREEN_WIDTH * SCREEN_HEIGHT],
    /// Optional SNES-side Super Game Boy host.
    pub sgb: Option<Box<crate::sgb::Sgb>>,
    #[serde(with = "crate::save_state::arrays")]
    line_priority: [bool; SCREEN_WIDTH],
    #[serde(with = "crate::save_state::arrays")]
    line_color_zero: [bool; SCREEN_WIDTH],
    #[serde(with = "crate::save_state::arrays")]
    cgb_line_obj_enabled: [bool; SCREEN_WIDTH],
    #[serde(with = "crate::save_state::arrays")]
    dmg_line_lcdc_at_pixel: [u8; SCREEN_WIDTH],
    #[serde(with = "crate::save_state::arrays")]
    dmg_line_mode3_t_at_pixel: [u16; SCREEN_WIDTH],
    #[serde(with = "crate::save_state::arrays")]
    dmg_line_obj_size_16: [bool; SCREEN_WIDTH],
    /// Latched sprites for the current scanline
    #[serde(with = "crate::save_state::arrays")]
    line_sprites: [Sprite; MAX_SPRITES_PER_LINE],
    sprite_count: usize,
    oam_scan_index: usize,
    oam_scan_dot: u16,
    oam_scan_phase: u8,
    mode2_y_bus: u8,
    mode2_x_bus: u8,
    oam_scan_entry_y: i16,
    oam_scan_entry_visible: bool,
    /// CGB samples OBJ size on both clocks of an OAM selection.
    #[serde(default)]
    oam_large_at_entry: bool,
    mode3_sprite_latch_index: usize,
    mode3_position_in_line: i16,
    mode3_lcd_x: u16,
    mode3_bg_fifo: u8,
    mode3_fetcher_state: u8,
    mode3_obj_fetch_active: bool,
    mode3_obj_data_stable: bool,
    // Derived from the line initializer and subsequent LCDC.2 writes. A loaded
    // state conservatively resumes captures until the next line initializer.
    #[serde(skip)]
    mode3_obj_size_stable: bool,
    mode3_obj_fetch_stage: u8,
    mode3_obj_fetch_sprite_index: usize,
    mode3_render_delay: u16,
    pub(crate) oam_dma_current_dest: u8,
    pub(crate) mgb_halted_dma_bus: Option<[u8; 2]>,
    /// Indicates a completed frame is available in `framebuffer`
    frame_ready: bool,
    stat_irq_line: bool,
    #[serde(default)]
    vblank_stat_blocked: bool,
    #[serde(default)]
    hblank_stat_blocked: bool,
    #[serde(default)]
    first_oam_masked_by_vblank: bool,
    stat_irq_dirty: bool,
    // One-shot pulse used for the mode-2-on-entering-VBlank STAT quirk.
    // Used on DMG and on CGB when running in DMG-compat mode.
    dmg_mode2_vblank_irq_pending: bool,
    /// CGB: tracks whether we've triggered the early LY=0 comparison during line 153
    cgb_line153_ly0_triggered: bool,
    frame_counter: u64,
    lcd_off_frame_cycle_accum: u32,
    dmg_startup_cycle: Option<u16>,
    dmg_startup_stage: Option<usize>,
    dmg_post_startup_line2: bool,
    #[cfg(feature = "ppu-trace")]
    #[serde(skip)]
    debug_lcd_enable_timer: Option<u64>,
    #[cfg(feature = "ppu-trace")]
    #[serde(skip)]
    debug_prev_mode: u8,
    /// Runtime DMG palette (allows choosing alternate non-green palettes)
    #[serde(with = "crate::save_state::arrays")]
    dmg_palette: [u32; 4],
    #[serde(default)]
    dmg_bgp_write_sample: DmgBgpWriteSample,

    // --- DMG timing quirks ---
    //
    // The core renderer below is scanline-based (it synthesizes the full line
    // at the end of MODE3). Some test ROMs rely on mid-scanline palette changes
    // (BGP) being visible, so we record BGP writes during MODE3 and re-sample
    // them per output pixel when generating the scanline.
    dmg_line_bgp_base: u8,
    #[serde(with = "crate::save_state::arrays")]
    dmg_line_bgp_at_pixel: [u8; SCREEN_WIDTH],
    dmg_bgp_event_count: usize,
    dmg_bgp_events: Vec<DmgBgpEvent>,
    dmg_line_obp0_base: u8,
    dmg_obp0_event_count: usize,
    dmg_obp0_events: Vec<Mode3RegEvent>,
    #[serde(default)]
    dmg_line_obp1_base: Option<u8>,
    #[serde(default)]
    dmg_obp1_event_count: usize,
    #[serde(default)]
    dmg_obp1_events: Vec<Mode3RegEvent>,
    dmg_hblank_render_pending: bool,
    /// Unmapped BG/window color still connected to BGP on the last LCD dot.
    #[serde(default)]
    dmg_final_bg_color: Option<u8>,

    // --- Mode3 LCDC timing quirks ---
    //
    // Mid-scanline LCDC writes can affect rendering timing and fetch behavior.
    // CGB relies on this for TILE_SEL bit mixing/glitches; DMG relies on this
    // for per-pixel BG enable behavior when bit 0 changes during mode 3.
    mode3_lcdc_base: u8,
    #[serde(default)]
    tile_data_latch: u8,
    mode3_lcdc_event_count: usize,
    mode3_lcdc_events: Vec<Mode3LcdcEvent>,
    mode3_scx_base: u8,
    // The initial SCX comparator can wrap if software moves its target
    // behind the discard counter before the first pixel is accepted.
    #[serde(default)]
    mode3_fine_discard: Option<u16>,
    mode3_scx_event_count: usize,
    mode3_scx_events: Vec<Mode3RegEvent>,
    mode3_scy_base: u8,
    mode3_scy_event_count: usize,
    mode3_scy_events: Vec<Mode3RegEvent>,
    mode3_wx_base: u8,
    mode3_wx_event_count: usize,
    mode3_wx_events: Vec<Mode3RegEvent>,
    mode3_wy_base: u8,
    mode3_wy_event_count: usize,
    mode3_wy_events: Vec<Mode3RegEvent>,
    mode3_obj_fetch_base: u8,
    mode3_obj_fetch_event_count: usize,
    #[serde(with = "crate::save_state::arrays")]
    mode3_obj_fetch_events: [Mode3RegEvent; MODE3_REG_EVENTS_MAX],
    mode3_pop_event_count: usize,
    #[serde(with = "crate::save_state::arrays")]
    mode3_pop_events: [Mode3PopEvent; MODE3_POP_EVENTS_MAX],
    pending_reg_write_count: usize,
    #[serde(with = "crate::save_state::arrays")]
    pending_reg_writes: [PendingRegWrite; PENDING_REG_WRITES_MAX],
    dmg_prev_line_window_active: bool,
    dmg_prev2_line_window_active: bool,
}

impl std::fmt::Debug for Ppu {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Ppu")
            .field("mode", &self.mode)
            .field("ly", &self.ly)
            .field("lcdc", &self.lcdc)
            .field("stat", &self.stat)
            .field("scy", &self.scy)
            .field("scx", &self.scx)
            .field("vram_bank", &self.vram_bank)
            .field("frame_ready", &self.frame_ready)
            .field("frame_counter", &self.frame_counter)
            .field("model", &self.model)
            .finish_non_exhaustive()
    }
}

#[derive(Copy, Clone, Default, serde::Serialize, serde::Deserialize)]
struct DmgBgpEvent {
    t: u16,
    #[serde(default)]
    bus_dot: Option<u16>,
    x: u8,
    val: u8,
}

const INITIAL_RASTER_EVENTS: usize = 64;

const MODE3_REG_EVENTS_MAX: usize = 64;

const MODE3_POP_EVENTS_MAX: usize = 256;
const PENDING_REG_WRITES_MAX: usize = 8;

#[derive(Copy, Clone, Default, serde::Serialize, serde::Deserialize)]
struct PendingRegWrite {
    addr: u16,
    val: u8,
    delay: u8,
}

#[derive(Copy, Clone)]
struct DmgObjSizeTuning {
    capture_bias: i16,
    capture_phase_weight: i16,
    capture_use_position: bool,
    use_fetch_latch: bool,
    object_match_bias: i16,
    fetch_stall_extra: i16,
    fetch_ready_state: i16,
}

fn load_obj_size_tuning() -> DmgObjSizeTuning {
    DmgObjSizeTuning {
        capture_bias: env_i16_or("VIBEEMU_DMG_OBJ_SIZE_CAPTURE_BIAS", 2),
        capture_phase_weight: env_i16_or("VIBEEMU_DMG_OBJ_SIZE_CAPTURE_PHASE_WEIGHT", 0),
        capture_use_position: env_bool_or_false("VIBEEMU_DMG_OBJ_SIZE_CAPTURE_USE_POSITION"),
        use_fetch_latch: env_bool_or_false("VIBEEMU_DMG_OBJ_SIZE_FETCH_LATCH"),
        object_match_bias: env_i16_or("VIBEEMU_DMG_MODE3_OBJECT_MATCH_BIAS", 0),
        fetch_stall_extra: env_i16_or("VIBEEMU_DMG_MODE3_OBJ_FETCH_STALL_EXTRA", 0),
        fetch_ready_state: env_i16_or("VIBEEMU_DMG_MODE3_OBJ_FETCH_READY_STATE", 5),
    }
}

#[cfg(feature = "ppu-trace")]
fn parse_trace_line_set(spec: &str) -> [bool; SCREEN_HEIGHT] {
    let mut set = [false; SCREEN_HEIGHT];
    for token in spec.split(',') {
        let t = token.trim();
        if t.is_empty() {
            continue;
        }
        if let Some((a, b)) = t.split_once('-') {
            let start = a.trim().parse::<i16>().ok();
            let end = b.trim().parse::<i16>().ok();
            let (Some(mut s), Some(mut e)) = (start, end) else {
                continue;
            };
            if s > e {
                std::mem::swap(&mut s, &mut e);
            }
            let lo = s.max(0) as usize;
            let hi = e.min((SCREEN_HEIGHT - 1) as i16) as usize;
            for v in set.iter_mut().take(hi + 1).skip(lo) {
                *v = true;
            }
        } else if let Ok(v) = t.parse::<i16>()
            && (0..SCREEN_HEIGHT as i16).contains(&v)
        {
            set[v as usize] = true;
        }
    }
    set
}

#[cfg(feature = "ppu-trace")]
fn trace_obj_debug_line_enabled(ly: u8) -> bool {
    if !trace_obj_debug_enabled() {
        return false;
    }
    use std::sync::OnceLock;
    static LINES: OnceLock<[bool; SCREEN_HEIGHT]> = OnceLock::new();
    let set = LINES.get_or_init(|| {
        std::env::var("VIBEEMU_TRACE_OBJ_DEBUG_LINES")
            .ok()
            .map(|v| parse_trace_line_set(&v))
            .unwrap_or([true; SCREEN_HEIGHT])
    });
    set[ly as usize]
}

#[cfg(not(feature = "ppu-trace"))]
#[inline]
fn trace_obj_debug_line_enabled(_ly: u8) -> bool {
    false
}

#[cfg(feature = "ppu-trace")]
fn read_trace_u64_env(key: &str) -> Option<u64> {
    std::env::var(key)
        .ok()
        .and_then(|v| v.trim().parse::<u64>().ok())
}

define_trace_env_bool_false!(trace_scx_writes_enabled, "VIBEEMU_TRACE_SCX_WRITES_ALL");
define_trace_env_bool_false!(
    trace_lcd_reg_writes_enabled,
    "VIBEEMU_TRACE_LCD_REG_WRITES_ALL"
);
define_trace_env_bool_false!(trace_obj_debug_enabled, "VIBEEMU_TRACE_OBJ_DEBUG");
define_trace_env_bool_false!(trace_scx_events_enabled, "VIBEEMU_TRACE_SCX_EVENTS");
define_trace_env_bool_false!(trace_scy_events_enabled, "VIBEEMU_TRACE_SCY_EVENTS");
define_trace_env_bool_false!(trace_bgp_sample_enabled, "VIBEEMU_TRACE_BGP_SAMPLE");
define_trace_env_bool_false!(
    trace_window_event_gate_enabled,
    "VIBEEMU_TRACE_WINDOW_EVENT_GATE"
);
define_trace_env_bool_false!(trace_bg_fetcher_enabled, "VIBEEMU_TRACE_BG_FETCHER");
define_trace_env_bool_false!(trace_dmg_right_obj_enabled, "VIBEEMU_TRACE_DMG_RIGHT_OBJ");

define_trace_env_bool_false!(trace_win_map_fetch_enabled, "VIBEEMU_TRACE_WIN_MAP_FETCH");
define_trace_env_bool_false!(trace_scy_render_enabled, "VIBEEMU_TRACE_SCY_RENDER");
define_trace_env_bool_false!(trace_dmg_bg_output_enabled, "VIBEEMU_TRACE_DMG_BG_OUTPUT");

macro_rules! define_trace_line_filter {
    ($func:ident, $key:literal) => {
        #[cfg(feature = "ppu-trace")]
        fn $func(ly: u8) -> bool {
            if ly as usize >= SCREEN_HEIGHT {
                return false;
            }
            use std::sync::OnceLock;
            static LINES: OnceLock<[bool; SCREEN_HEIGHT]> = OnceLock::new();
            static HAS_FILTER: OnceLock<bool> = OnceLock::new();
            let has_filter = *HAS_FILTER.get_or_init(|| std::env::var_os($key).is_some());
            if !has_filter {
                return true;
            }
            let set = LINES.get_or_init(|| {
                std::env::var($key)
                    .ok()
                    .map(|v| parse_trace_line_set(&v))
                    .unwrap_or([true; SCREEN_HEIGHT])
            });
            set[ly as usize]
        }

        #[cfg(not(feature = "ppu-trace"))]
        #[inline]
        fn $func(_ly: u8) -> bool {
            true
        }
    };
}

define_trace_line_filter!(
    trace_scx_write_line_enabled,
    "VIBEEMU_TRACE_SCX_WRITES_LINES"
);
define_trace_line_filter!(
    trace_lcd_reg_write_line_enabled,
    "VIBEEMU_TRACE_LCD_REG_WRITES_LINES"
);

macro_rules! define_trace_frame_filter {
    ($func:ident, $min_key:literal, $max_key:literal) => {
        #[cfg(feature = "ppu-trace")]
        fn $func(frame: u64) -> bool {
            use std::sync::OnceLock;
            static FRAME_MIN: OnceLock<Option<u64>> = OnceLock::new();
            static FRAME_MAX: OnceLock<Option<u64>> = OnceLock::new();

            let min = *FRAME_MIN.get_or_init(|| read_trace_u64_env($min_key));
            if let Some(v) = min
                && frame < v
            {
                return false;
            }
            let max = *FRAME_MAX.get_or_init(|| read_trace_u64_env($max_key));
            if let Some(v) = max
                && frame > v
            {
                return false;
            }
            true
        }

        #[cfg(not(feature = "ppu-trace"))]
        #[inline]
        fn $func(_frame: u64) -> bool {
            true
        }
    };
}

define_trace_frame_filter!(
    trace_scx_write_frame_enabled,
    "VIBEEMU_TRACE_SCX_WRITES_FRAME_MIN",
    "VIBEEMU_TRACE_SCX_WRITES_FRAME_MAX"
);
define_trace_frame_filter!(
    trace_lcd_reg_write_frame_enabled,
    "VIBEEMU_TRACE_LCD_REG_WRITES_FRAME_MIN",
    "VIBEEMU_TRACE_LCD_REG_WRITES_FRAME_MAX"
);

define_trace_frame_filter!(
    trace_frame_window_enabled,
    "VIBEEMU_TRACE_FRAME_MIN",
    "VIBEEMU_TRACE_FRAME_MAX"
);

define_trace_line_filter!(
    trace_bg_output_line_enabled,
    "VIBEEMU_TRACE_DMG_BG_OUTPUT_LINES"
);

#[derive(Copy, Clone, Default, serde::Serialize, serde::Deserialize)]
struct Mode3LcdcEvent {
    t: u16,
    #[serde(default)]
    bus_dot: Option<u16>,
    x: u8,
    val: u8,
    bg_fifo: u8,
    fetcher_state: u8,
}

#[derive(Copy, Clone, Default, serde::Serialize, serde::Deserialize)]
struct Mode3RegEvent {
    t: u16,
    #[serde(default)]
    bus_dot: Option<u16>,
    val: u8,
}

#[derive(Copy, Clone, Default, serde::Serialize, serde::Deserialize)]
struct Mode3PopEvent {
    t: u16,
    position_in_line: i16,
}

/// Default DMG palette colors in 0x00RRGGBB order for the `pixels` crate.
const DMG_PALETTE: [u32; 4] = [0x009BBC0F, 0x008BAC0F, 0x00306230, 0x000F380F];

#[derive(Copy, Clone, Default, serde::Serialize, serde::Deserialize)]
#[cfg_attr(test, derive(Debug, PartialEq, Eq))]
struct Sprite {
    x: i16,
    y: i16,
    tile: u8,
    flags: u8,
    oam_index: usize,
    fetched: bool,
    obj_row_addr: u16,
    obj_row_valid: bool,
    obj_size16_low: bool,
    obj_lo: u8,
    obj_hi: u8,
    obj_data_valid: bool,
    fetch_t: u16,
    fetch_t_valid: bool,
}

impl Sprite {
    #[inline]
    fn clear_fetch_state(&mut self) {
        self.fetched = false;
        self.obj_row_valid = false;
        self.obj_size16_low = false;
        self.obj_data_valid = false;
        self.fetch_t_valid = false;
    }
}

impl Ppu {
    pub(crate) fn validate_state(&mut self, model: Model) -> bool {
        let valid = self.model == model
            && self.vram_bank < 2
            && self.mode < 4
            && self.stat_mode < 4
            && self.ly <= 153
            && self.mode_clock <= LINE_CYCLES
            && self.mode3_trailing_sprite_dots <= self.mode3_target_cycles
            && self.mode3_target_cycles <= LINE_CYCLES
            && self
                .mode3_fine_discard
                .is_none_or(|discard| discard <= LINE_CYCLES)
            && self.mode0_target_cycles <= LINE_CYCLES
            && self.wy_compare_delay <= 4
            && self.lyc_write_irq_delay <= 2
            && self.mode3_window_restart.is_none_or(|(dot, cost)| {
                dot <= LINE_CYCLES && (1..=7).contains(&cost) && cost <= self.mode3_target_cycles
            })
            && self.sprite_count <= MAX_SPRITES_PER_LINE
            && self.oam_scan_index <= TOTAL_SPRITES
            && self.mode3_sprite_latch_index <= MAX_SPRITES_PER_LINE
            && self.mode3_obj_fetch_sprite_index < MAX_SPRITES_PER_LINE
            && self.mode3_lcd_x <= SCREEN_WIDTH as u16
            && self.dmg_bgp_event_count <= self.dmg_bgp_events.len()
            && self.dmg_final_bg_color.is_none_or(|id| id < 4)
            && self.dmg_obp0_event_count <= self.dmg_obp0_events.len()
            && self.dmg_obp1_event_count <= self.dmg_obp1_events.len()
            && self.mode3_lcdc_event_count <= self.mode3_lcdc_events.len()
            && self.mode3_scx_event_count <= self.mode3_scx_events.len()
            && self.mode3_scy_event_count <= self.mode3_scy_events.len()
            && self.mode3_wx_event_count <= self.mode3_wx_events.len()
            && self.mode3_wy_event_count <= self.mode3_wy_events.len()
            && self.mode3_obj_fetch_event_count <= MODE3_REG_EVENTS_MAX
            && self.mode3_pop_event_count <= MODE3_POP_EVENTS_MAX
            && self.pending_reg_write_count <= PENDING_REG_WRITES_MAX
            && self.dmg_startup_stage.is_none_or(|v| v <= 6)
            && self.line_sprites.iter().all(|s| {
                s.oam_index < TOTAL_SPRITES
                    && (-8..=247).contains(&s.x)
                    && (-16..=239).contains(&s.y)
            })
            && self.sgb.as_ref().is_none_or(|s| s.validate_state());
        if valid
            && self.is_cgb_native_mode()
            && self.mode == MODE_TRANSFER
            && self.line_sprites[..self.sprite_count]
                .iter()
                .any(|s| !s.fetched && s.fetch_t == 0)
        {
            // Earlier v1 snapshots left the pending native-CGB fetch clocks at zero.
            self.schedule_sprite_fetches(self.mode3_scx_base, self.mode3_lcdc_base);
        }
        valid
    }
}

impl Ppu {
    /// Create a PPU for the given hardware model.
    ///
    /// Timing-tuning environment variables are captured process-wide when the
    /// first PPU is constructed. Set them before creating an emulator.
    pub fn new(model: Model) -> Self {
        let mut ppu = Self {
            tuning: PpuTuning::process_default(),
            vram: [[0; VRAM_BANK_SIZE]; 2],
            vram_bank: 0,
            oam: [0; OAM_SIZE],

            render_vram_blocked: false,
            model,
            sgb_trace_line: None,
            sgb_lcd_trace: None,
            dmg_compat: false,
            lcdc: 0,
            stat: 0,
            scy: 0,
            scx: 0,
            ly: 0,
            lyc: 0,
            lyc_eq_ly: false,
            held_lyc_irq_match: None,
            ly_for_comparison: 0,
            dma: if model.is_dmg() { 0xff } else { 0 },
            bgp: 0,
            obp0: if model.is_dmg() { 0xff } else { 0 },
            obp1: if model.is_dmg() { 0xff } else { 0 },
            wy: 0,
            wx: 0,
            win_line_counter: 0,
            dmg_window_start_pending: false,
            wy_matched: false,
            mode3_wy_match_dot: None,
            mode3_window_restart: None,
            mode3_trailing_sprite_dots: 0,
            wy_compare_delay: 0,
            lyc_write_irq_delay: 0,
            cgb_lcd_startup: false,
            lcd_startup_blank: false,
            bgpi: PAL_UNUSED_BIT,
            bgpd: [0; PAL_RAM_SIZE],
            obpi: PAL_UNUSED_BIT,
            obpd: if model.is_cgb() {
                CGB_POWER_ON_OBPD
            } else {
                [0; PAL_RAM_SIZE]
            },
            cgb_bg_color_table: [0; 32],
            tile_row_cache: [DecodedTileRow::EMPTY; TILE_ROW_CACHE_LEN],
            cgb_obj_color_table: [0; 32],
            dmg_bg_color_table: [0; 1024],
            dmg_obj_color_table: [[0; 4]; 2],
            opri: 0,
            mode_clock: 0,
            mode: MODE_OAM,
            stat_mode: MODE_OAM,
            stat_mode_delay: 0,
            mode3_target_cycles: MODE3_CYCLES,
            mode0_target_cycles: MODE0_CYCLES,
            clock_hold_cycles: 0,
            cgb_lcd_started_double_speed: false,
            cgb_double_speed: false,
            dmg_lcd_restarted: false,
            mode2_scy_write: None,
            framebuffer: [0xFFFFFF; SCREEN_WIDTH * SCREEN_HEIGHT],
            sgb: model.is_sgb().then(|| Box::new(crate::sgb::Sgb::default())),
            line_priority: [false; SCREEN_WIDTH],
            line_color_zero: [false; SCREEN_WIDTH],
            cgb_line_obj_enabled: [true; SCREEN_WIDTH],
            dmg_line_lcdc_at_pixel: [0; SCREEN_WIDTH],
            dmg_line_mode3_t_at_pixel: [0; SCREEN_WIDTH],
            dmg_line_obj_size_16: [false; SCREEN_WIDTH],
            line_sprites: [Sprite::default(); MAX_SPRITES_PER_LINE],
            sprite_count: 0,
            oam_scan_index: 0,
            oam_scan_dot: 0,
            oam_scan_phase: 0,
            mode2_y_bus: 0,
            mode2_x_bus: 0,
            oam_scan_entry_y: 0,
            oam_scan_entry_visible: false,
            oam_large_at_entry: false,
            mode3_sprite_latch_index: 0,
            mode3_position_in_line: -16,
            mode3_lcd_x: 0,
            mode3_bg_fifo: 8,
            mode3_fetcher_state: 0,
            mode3_obj_fetch_active: false,
            mode3_obj_size_stable: false,
            mode3_obj_data_stable: false,
            mode3_obj_fetch_stage: 0,
            mode3_obj_fetch_sprite_index: 0,
            mode3_render_delay: 0,
            oam_dma_current_dest: 0xA1,
            mgb_halted_dma_bus: None,
            frame_ready: false,
            stat_irq_line: false,
            vblank_stat_blocked: false,
            hblank_stat_blocked: false,
            first_oam_masked_by_vblank: false,
            stat_irq_dirty: true,
            dmg_mode2_vblank_irq_pending: false,
            cgb_line153_ly0_triggered: false,
            frame_counter: 0,
            lcd_off_frame_cycle_accum: 0,
            dmg_startup_cycle: None,
            dmg_startup_stage: None,
            dmg_post_startup_line2: false,
            dmg_palette: DMG_PALETTE,
            dmg_bgp_write_sample: DmgBgpWriteSample::default(),

            dmg_line_bgp_base: 0,
            dmg_line_bgp_at_pixel: [0; SCREEN_WIDTH],
            dmg_bgp_event_count: 0,
            dmg_bgp_events: vec![DmgBgpEvent::default(); INITIAL_RASTER_EVENTS],
            dmg_line_obp0_base: 0,
            dmg_obp0_event_count: 0,
            dmg_obp0_events: vec![Mode3RegEvent::default(); INITIAL_RASTER_EVENTS],
            dmg_line_obp1_base: None,
            dmg_obp1_event_count: 0,
            dmg_obp1_events: Vec::new(),
            dmg_hblank_render_pending: false,
            dmg_final_bg_color: None,

            mode3_lcdc_base: 0,
            tile_data_latch: 0,
            mode3_lcdc_event_count: 0,
            mode3_lcdc_events: vec![Mode3LcdcEvent::default(); INITIAL_RASTER_EVENTS],
            mode3_scx_base: 0,
            mode3_fine_discard: None,
            mode3_scx_event_count: 0,
            mode3_scx_events: vec![Mode3RegEvent::default(); INITIAL_RASTER_EVENTS],
            mode3_scy_base: 0,
            mode3_scy_event_count: 0,
            mode3_scy_events: vec![Mode3RegEvent::default(); INITIAL_RASTER_EVENTS],
            mode3_wx_base: 0,
            mode3_wx_event_count: 0,
            mode3_wx_events: vec![Mode3RegEvent::default(); INITIAL_RASTER_EVENTS],
            mode3_wy_base: 0,
            mode3_wy_event_count: 0,
            mode3_wy_events: vec![Mode3RegEvent::default(); INITIAL_RASTER_EVENTS],
            mode3_obj_fetch_base: 0,
            mode3_obj_fetch_event_count: 0,
            mode3_obj_fetch_events: [Mode3RegEvent::default(); MODE3_REG_EVENTS_MAX],
            mode3_pop_event_count: 0,
            mode3_pop_events: [Mode3PopEvent::default(); MODE3_POP_EVENTS_MAX],
            pending_reg_write_count: 0,
            pending_reg_writes: [PendingRegWrite::default(); PENDING_REG_WRITES_MAX],
            dmg_prev_line_window_active: false,
            dmg_prev2_line_window_active: false,
            #[cfg(feature = "ppu-trace")]
            debug_lcd_enable_timer: None,
            #[cfg(feature = "ppu-trace")]
            debug_prev_mode: MODE_OAM,
        };
        ppu.refresh_palette_color_tables();
        ppu
    }

    fn refresh_cgb_bg_color_table(&mut self) {
        for entry in &mut self.tile_row_cache {
            entry.key = u32::MAX;
        }
        for palette in 0..8 {
            for color_id in 0..4 {
                let ram_off = palette * 8 + color_id * 2;
                let table_off = palette * 4 + color_id;
                self.cgb_bg_color_table[table_off] =
                    Self::decode_cgb_color(self.bgpd[ram_off], self.bgpd[ram_off + 1])
                        | if self.sgb.is_some() {
                            (color_id as u32) << 24
                        } else {
                            0
                        };
            }
        }
    }

    fn refresh_cgb_obj_color_table(&mut self) {
        for palette in 0..8 {
            for color_id in 0..4 {
                let ram_off = palette * 8 + color_id * 2;
                let table_off = palette * 4 + color_id;
                self.cgb_obj_color_table[table_off] =
                    Self::decode_cgb_color(self.obpd[ram_off], self.obpd[ram_off + 1])
                        | if self.sgb.is_some() {
                            (color_id as u32) << 24
                        } else {
                            0
                        };
            }
        }
    }

    // With an SGB host, carry the LCD shade (native CGB color ID in hybrid mode)
    // in the unused high byte through every
    // renderer path. capture_line extracts it and restores 0x00RRGGBB before
    // exposing the line. This remains unambiguous even with duplicate custom
    // colors, and includes mid-line BGP/OBP changes and sprite priority.
    fn refresh_dmg_bg_color_table(&mut self) {
        for entry in &mut self.tile_row_cache {
            entry.key = u32::MAX;
        }
        for bgp in u8::MIN..=u8::MAX {
            for color_id in 0..4u8 {
                let shade = Self::dmg_shade(bgp, color_id) as usize;
                let color = if self.dmg_compat {
                    self.cgb_bg_color_table[shade]
                } else {
                    self.dmg_palette[shade]
                };
                let off = ((bgp as usize) << 2) | color_id as usize;
                self.dmg_bg_color_table[off] = color
                    | if self.sgb.is_some() {
                        (shade as u32) << 24
                    } else {
                        0
                    };
            }
        }
    }

    fn refresh_dmg_obj_color_table(&mut self) {
        for shade in 0..4 {
            let color = if self.dmg_compat {
                self.cgb_obj_color_table[shade]
            } else {
                self.dmg_palette[shade]
            };
            self.dmg_obj_color_table[0][shade] = color
                | if self.sgb.is_some() {
                    (shade as u32) << 24
                } else {
                    0
                };
        }
        for shade in 0..4 {
            let color = if self.dmg_compat {
                self.cgb_obj_color_table[4 + shade]
            } else {
                self.dmg_palette[shade]
            };
            self.dmg_obj_color_table[1][shade] = color
                | if self.sgb.is_some() {
                    (shade as u32) << 24
                } else {
                    0
                };
        }
    }

    fn refresh_palette_color_tables(&mut self) {
        self.refresh_cgb_bg_color_table();
        self.refresh_cgb_obj_color_table();
        self.refresh_dmg_bg_color_table();
        self.refresh_dmg_obj_color_table();
    }

    fn schedule_window_y_check(&mut self) {
        if self.wy_matched || self.lcdc & 0xa0 != 0xa0 {
            return;
        }
        // At normal speed WY/LCDC writes reach the comparator on the
        // four-dot clock. At double speed the write strobe is one LCD dot.
        let line_dot = self.mode_clock
            + match self.mode {
                MODE_TRANSFER => MODE2_CYCLES,
                MODE_HBLANK if !self.cgb_lcd_startup => MODE2_CYCLES + self.mode3_target_cycles,
                _ => 0,
            };
        let phase = if !self.cgb() { 1 } else { 2 };
        self.wy_compare_delay = if self.cgb_double_speed {
            1
        } else {
            4 - ((line_dot as u8).wrapping_add(phase) & 3)
        };
    }

    fn check_window_y(&mut self) {
        let comparison = if self.cgb()
            && self.mode == MODE_HBLANK
            && !self.cgb_lcd_startup
            && self.mode_clock + 4 + u16::from(self.cgb_double_speed) >= self.mode0_target_cycles
        {
            self.next_visible_ly()
        } else if !self.cgb() {
            self.ly_for_comparison
        } else {
            self.ly
        };
        if !self.wy_matched
            && self.lcdc & 0xa0 == 0xa0
            && comparison < SCREEN_HEIGHT as u8
            && comparison == self.wy
        {
            self.wy_matched = true;
            if self.mode == MODE_TRANSFER {
                self.mode3_wy_match_dot = Some(self.mode3_render_clock());
            }
        }
    }

    fn set_mode(&mut self, new_mode: u8) {
        let old_mode = self.mode;
        self.mode = new_mode;
        self.stat_irq_dirty = true;

        if new_mode == MODE_VBLANK {
            self.wy_matched = false;
        }
        if new_mode == MODE_OAM {
            self.sprite_count = 0;
            self.oam_scan_index = 0;
            self.oam_scan_dot = 0;
            self.oam_scan_phase = 0;
            self.oam_scan_entry_y = 0;
            self.oam_scan_entry_visible = false;
            self.oam_large_at_entry = self.cgb() && self.lcdc & 4 != 0;
            self.latch_oam_scan_position();
        }

        if new_mode == MODE_TRANSFER {
            self.mode3_sprite_latch_index = 0;
            self.mode3_obj_fetch_active = false;
            self.mode3_obj_fetch_stage = 0;
            self.mode3_obj_fetch_sprite_index = 0;
        } else {
            self.mode3_obj_fetch_active = false;
            self.mode3_obj_fetch_stage = 0;
            self.mode3_obj_fetch_sprite_index = 0;
        }

        // In CGB mode, the STAT mode bits can lag very slightly behind the
        // internal mode transition at the end of HBlank. Daid's
        // speed_switch_timing_stat test expects this behavior.
        if self.is_cgb_native_mode() {
            // CGB STAT mode bits can lag very slightly behind internal mode
            // transitions (as exercised by Daid's speed_switch_timing_stat).
            if old_mode == MODE_HBLANK && new_mode == MODE_OAM {
                self.stat_mode = MODE_HBLANK;
                self.stat_mode_delay = 1;
                return;
            }
            if old_mode == MODE_OAM && new_mode == MODE_TRANSFER {
                self.stat_mode = MODE_OAM;
                self.stat_mode_delay = 1;
                return;
            }
        }

        self.stat_mode = new_mode;
        self.stat_mode_delay = 0;
    }

    fn tick_stat_mode_delay(&mut self) {
        if self.stat_mode_delay > 0 {
            self.stat_mode_delay -= 1;
            if self.stat_mode_delay == 0 {
                self.stat_mode = self.mode;
            }
        }
    }

    /// Override whether VRAM reads during rendering return 0x00 (blocked) or real data.
    pub fn set_render_vram_blocked(&mut self, blocked: bool) {
        self.render_vram_blocked = blocked;
        if blocked {
            self.invalidate_mode3_obj_data();
        }
    }

    pub(crate) fn invalidate_mode3_obj_data(&mut self) {
        self.mode3_obj_data_stable = false;
    }

    fn vram_read_for_render(&self, bank: usize, addr: usize) -> u8 {
        if self.render_vram_blocked {
            0
        } else {
            self.vram[bank][addr]
        }
    }

    fn dmg_begin_transfer_line(&mut self) {
        self.dmg_line_bgp_base = self.bgp;
        self.dmg_line_bgp_at_pixel.fill(self.bgp);
        self.dmg_bgp_event_count = 0;
        self.dmg_line_obp0_base = self.obp0;
        self.dmg_obp0_event_count = 0;
        self.dmg_line_obp1_base = Some(self.obp1);
        self.dmg_obp1_event_count = 0;
    }

    fn begin_mode3_line(&mut self) {
        self.dmg_final_bg_color = None;
        self.hblank_stat_blocked = false;
        if self.ly == 0 && !self.cgb() {
            self.dmg_prev_line_window_active = false;
            self.dmg_prev2_line_window_active = false;
        }
        self.mode3_lcdc_base = self.lcdc;
        self.mode3_lcdc_event_count = 0;
        self.mode3_scx_base = self.scx;
        self.mode3_fine_discard = Some(u16::from(self.scx & 7));
        self.mode3_scx_event_count = 0;
        self.mode3_scy_base = self.scy;
        self.mode3_scy_event_count = 0;
        self.mode3_wx_base = self.wx;
        self.mode3_wx_event_count = 0;
        self.mode3_wy_base = self.wy;
        self.mode3_wy_match_dot = self.wy_matched.then_some(0);
        self.mode3_window_restart = self.window_restart_on_line();
        self.mode3_wy_event_count = 0;
        self.mode3_obj_fetch_base = 0;
        self.mode3_obj_data_stable = !self.render_vram_blocked;
        self.mode3_obj_fetch_event_count = 0;
        self.mode3_pop_event_count = 0;
        self.dmg_line_lcdc_at_pixel.fill(self.mode3_lcdc_base);
        self.dmg_line_mode3_t_at_pixel.fill(0);
        self.dmg_line_obj_size_16.fill((self.lcdc & 0x04) != 0);
        self.mode3_obj_size_stable = true;

        // The LCD discards the hidden pipeline pixels before visible output.
        self.mode3_position_in_line = -16;
        self.mode3_lcd_x = 0;
        self.mode3_bg_fifo = 8;
        self.mode3_fetcher_state = 0;
        self.mode3_obj_fetch_active = false;
        self.mode3_obj_fetch_stage = 0;
        self.mode3_obj_fetch_sprite_index = 0;
        let scx_delay = (self.scx & 0x07) as i16;
        let scx_delay = (scx_delay + self.tuning.dmg_mode3_scx_start_delay_bias)
            .clamp(0, SCREEN_WIDTH as i16) as u16;
        self.mode3_render_delay = scx_delay;
        if let Some((old, val)) = self.mode2_scy_write.take() {
            self.mode3_scy_base = old;
            Self::record_register_write(
                &mut self.mode3_scy_events,
                &mut self.mode3_scy_event_count,
                0,
                val,
            );
        }
    }

    #[inline]
    fn is_dmg_mode(&self) -> bool {
        !self.cgb() || self.dmg_compat
    }

    #[inline]
    pub(crate) fn is_cgb_native_mode(&self) -> bool {
        self.cgb() && !self.dmg_compat
    }

    #[inline]
    pub(crate) fn is_cgb_dmg_compat_mode(&self) -> bool {
        self.cgb() && self.dmg_compat
    }

    #[inline]
    fn mode3_render_offset(&self) -> i16 {
        // Line zero retains the first-line fetcher origin. Subsequent
        // DMG/compat lines begin fetching two dots before the bus-visible
        // mode-3 origin. Register events share this renderer timeline.
        if self.dmg_lcd_restarted && self.is_dmg_mode() {
            if self.ly == 0 { 2 } else { -2 }
        } else if !self.cgb() {
            // The running boot LCD uses the regular fetcher origin.
            -2
        } else {
            0
        }
    }

    #[inline]
    fn mode3_render_clock(&self) -> u16 {
        (self.mode_clock as i16 - self.mode3_render_offset()).max(0) as u16
    }

    #[inline]
    fn should_record_mode3_reg_event(&self) -> bool {
        self.mode == MODE_TRANSFER
            && self.ly < SCREEN_HEIGHT as u8
            && (self.lcdc & 0x80) != 0
            && self.mode_clock <= self.mode3_target_cycles
    }

    #[inline]
    fn should_trace_lcd_reg_write(&self) -> bool {
        trace_lcd_reg_writes_enabled()
            && trace_frame_window_enabled(self.frame_counter)
            && trace_lcd_reg_write_line_enabled(self.ly)
            && trace_lcd_reg_write_frame_enabled(self.frame_counter)
    }

    fn record_mode3_lcdc_event(&mut self, mode3_t: u16, val: u8) {
        let t = self.clamp_mode3_t_for_events(
            mode3_t + u16::from(self.is_cgb_native_mode() && !self.cgb_double_speed),
        );
        let x = self.mode3_lcd_x.min(SCREEN_WIDTH as u16) as u8;
        let prev_val = if self.mode3_lcdc_event_count > 0 {
            self.mode3_lcdc_events[self.mode3_lcdc_event_count - 1].val
        } else {
            self.mode3_lcdc_base
        };
        if prev_val == val {
            return;
        }
        Self::record_raster_event(
            &mut self.mode3_lcdc_events,
            &mut self.mode3_lcdc_event_count,
            Mode3LcdcEvent {
                bus_dot: Some(self.mode_clock),
                t,
                x,
                val,
                bg_fifo: self.mode3_bg_fifo,
                fetcher_state: self.mode3_fetcher_state,
            },
        );
    }

    fn clamp_mode3_t_for_events(&self, mode3_t: u16) -> u16 {
        let max_t = self.mode3_target_cycles.saturating_sub(1);
        mode3_t.min(max_t)
    }

    fn push_mode3_reg_event(
        events: &mut [Mode3RegEvent; MODE3_REG_EVENTS_MAX],
        count: &mut usize,
        t: u16,
        val: u8,
    ) {
        // Preserve write ordering when timing bias/clamping collapses multiple
        // mode-3 writes onto the same dot.
        let t = if *count > 0 {
            t.max(events[*count - 1].t.saturating_add(1))
        } else {
            t
        };
        if *count >= MODE3_REG_EVENTS_MAX {
            events[MODE3_REG_EVENTS_MAX - 1] = Mode3RegEvent {
                t,
                val,
                bus_dot: None,
            };
            return;
        }
        events[*count] = Mode3RegEvent {
            t,
            val,
            bus_dot: None,
        };
        *count += 1;
    }

    // Register writes are consumed at their bus dot by the corresponding
    // address, data, or output stage. Equal-dot writes retain CPU order.
    fn record_register_write(
        events: &mut Vec<Mode3RegEvent>,
        count: &mut usize,
        dot: u16,
        val: u8,
    ) {
        Self::record_raster_event(
            events,
            count,
            Mode3RegEvent {
                t: dot,
                bus_dot: Some(dot),
                val,
            },
        );
    }

    // Reuse each scanline's storage. Double-speed writes can exceed the
    // 64 slots used by older save states, particularly on OBJ-heavy lines.
    fn record_raster_event<T>(events: &mut Vec<T>, count: &mut usize, event: T) {
        if let Some(slot) = events.get_mut(*count) {
            *slot = event;
        } else {
            events.push(event);
        }
        *count += 1;
    }

    fn record_mode3_pop_event(&mut self, mode3_t: u16, position_in_line: i16) {
        let t = self.clamp_mode3_t_for_events(mode3_t);
        if self.mode3_pop_event_count >= MODE3_POP_EVENTS_MAX {
            self.mode3_pop_events[MODE3_POP_EVENTS_MAX - 1] = Mode3PopEvent {
                t,
                position_in_line,
            };
            return;
        }
        self.mode3_pop_events[self.mode3_pop_event_count] = Mode3PopEvent {
            t,
            position_in_line,
        };
        self.mode3_pop_event_count += 1;
    }

    #[inline]
    fn record_mode3_obj_fetch_transition_if_needed(&mut self, prev_active: bool) {
        if prev_active == self.mode3_obj_fetch_active {
            return;
        }
        let t = self.clamp_mode3_t_for_events(self.mode3_render_clock());
        Self::push_mode3_reg_event(
            &mut self.mode3_obj_fetch_events,
            &mut self.mode3_obj_fetch_event_count,
            t,
            u8::from(self.mode3_obj_fetch_active),
        );
    }

    #[cfg(test)]
    fn mode3_reg_value_at_t(base: u8, events: &[Mode3RegEvent], count: usize, t: u16) -> u8 {
        let mut current = base;
        for ev in events[..count].iter() {
            if ev.t > t {
                break;
            }
            current = ev.val;
        }
        current
    }

    fn record_dmg_bgp_event(&mut self, mode3_t: u16, val: u8) {
        // The output mux samples BGP on the LCD dot. Keep the live output
        // position for debugger inspection.
        let x = self.mode3_lcd_x.min(SCREEN_WIDTH as u16) as u8;
        let bus_dot = Some(if self.mode == MODE_HBLANK {
            self.mode3_target_cycles + self.mode_clock
        } else {
            self.mode_clock
        });
        Self::record_raster_event(
            &mut self.dmg_bgp_events,
            &mut self.dmg_bgp_event_count,
            DmgBgpEvent {
                t: mode3_t,
                bus_dot,
                x,
                val,
            },
        );
    }

    #[inline]
    fn dmg_bgp_at_dot(&self, dot: u16, x: usize) -> u8 {
        let mut palette = self.dmg_line_bgp_base;
        for event in &self.dmg_bgp_events[..self.dmg_bgp_event_count] {
            let strobe = event.bus_dot.unwrap_or(event.t);
            if strobe > dot {
                break;
            }
            palette = if !self.cgb() && x != 0 && strobe == dot {
                self.dmg_bgp_write_sample.sample(palette, event.val)
            } else {
                event.val
            };
        }
        palette
    }

    #[inline]
    fn compute_obj_row_addr_from_lcdc(
        &self,
        sprite_y: i16,
        tile: u8,
        flags: u8,
        lcdc: u8,
    ) -> usize {
        let size_16 = (lcdc & 0x04) != 0;
        let mut sprite_line = (self.ly as i16 - sprite_y).max(0) as usize;
        sprite_line = if size_16 {
            sprite_line & 0x0F
        } else {
            sprite_line & 0x07
        };
        if (flags & 0x40) != 0 {
            sprite_line = if size_16 {
                15usize.saturating_sub(sprite_line)
            } else {
                7usize.saturating_sub(sprite_line)
            };
        }

        let mut tile_index = tile;
        if size_16 {
            tile_index &= 0xFE;
            tile_index = tile_index.wrapping_add((sprite_line >> 3) as u8);
        }

        tile_index as usize * 16 + (sprite_line & 0x07) * 2
    }

    #[inline]
    /// Return the four user-selected DMG display colors.
    pub fn dmg_palette(&self) -> [u32; 4] {
        self.dmg_palette
    }

    /// Set a runtime DMG palette. Colors are in 0x00RRGGBB order.
    pub fn set_dmg_palette(&mut self, pal: [u32; 4]) {
        self.dmg_palette = pal;
        self.refresh_dmg_bg_color_table();
        self.refresh_dmg_obj_color_table();
    }

    /// Select an individual DMG's BGP write-dot behavior. This affects the
    /// pixel latched during a write. Subsequent pixels use the written value.
    pub fn set_dmg_bgp_write_sample(&mut self, sample: DmgBgpWriteSample) {
        self.dmg_bgp_write_sample = sample;
    }

    /// Request the next background-only transfer on a visible SGB scanline.
    /// The dot renderer records VRAM reads and LCD clocks while producing
    /// the frame. A single completed scanline is retained for inspection.
    pub fn trace_sgb_background_line(&mut self, line: u8) {
        self.sgb_trace_line =
            (self.model == Model::Sgb && usize::from(line) < SCREEN_HEIGHT).then_some(line);
        self.sgb_lcd_trace = None;
    }

    /// Take the requested SGB transfer once the scanline has finished.
    pub fn take_sgb_lcd_trace(&mut self) -> Option<Vec<SgbLcdEvent>> {
        self.sgb_lcd_trace.take()
    }

    pub(crate) fn copy_dmg_lcd_settings(&mut self, previous: &Self) {
        self.set_dmg_palette(previous.dmg_palette);
        self.dmg_bgp_write_sample = previous.dmg_bgp_write_sample;
    }

    /// Schedule a delayed PPU register write to take effect after `delay_dots` dot cycles.
    pub fn queue_reg_write(&mut self, addr: u16, value: u8, delay_dots: u8) {
        let delay = delay_dots.max(1);
        if self.pending_reg_write_count >= PENDING_REG_WRITES_MAX {
            self.pending_reg_writes[PENDING_REG_WRITES_MAX - 1] = PendingRegWrite {
                addr,
                val: value,
                delay,
            };
            return;
        }
        self.pending_reg_writes[self.pending_reg_write_count] = PendingRegWrite {
            addr,
            val: value,
            delay,
        };
        self.pending_reg_write_count += 1;
    }

    /// Schedule a delayed LCDC (0xFF40) write to take effect after `delay_dots` dot cycles.
    pub fn queue_lcdc_write(&mut self, value: u8, delay_dots: u8) {
        self.queue_reg_write(0xFF40, value, delay_dots);
    }

    #[inline]
    /// Returns `true` if a DMG mode-3 object-fetch is currently in progress.
    pub fn dmg_mode3_during_object_fetch(&self) -> bool {
        !self.cgb() && self.mode == MODE_TRANSFER && self.mode3_obj_fetch_active
    }

    #[inline]
    /// Returns the current horizontal dot position within the active rendering line.
    pub fn dmg_mode3_position_in_line(&self) -> i16 {
        self.mode3_position_in_line
    }

    fn dmg_abort_mode3_object_fetch(&mut self) {
        let idx = self.mode3_obj_fetch_sprite_index;
        let stage = self.mode3_obj_fetch_stage;

        // If the low byte was already latched, keep the partially fetched row.
        // This allows the in-flight object to survive certain mid-fetch OBJ
        // disable windows that still produce visible pixels on DMG.
        if stage >= MODE3_OBJ_FETCH_STAGE_LOW_1 && self.line_sprites[idx].obj_row_valid {
            self.line_sprites[idx].obj_data_valid = true;
            self.line_sprites[idx].fetch_t_valid = false;
        } else {
            self.line_sprites[idx].clear_fetch_state();
        }

        self.mode3_obj_fetch_active = false;
        self.mode3_obj_fetch_stage = 0;
    }

    fn tick_pending_reg_writes(&mut self) -> bool {
        let mut i = 0usize;
        let mut new_lyc_match = false;
        while i < self.pending_reg_write_count {
            let delay = self.pending_reg_writes[i].delay;
            if delay <= 1 {
                let addr = self.pending_reg_writes[i].addr;
                let val = self.pending_reg_writes[i].val;
                for j in (i + 1)..self.pending_reg_write_count {
                    self.pending_reg_writes[j - 1] = self.pending_reg_writes[j];
                }
                self.pending_reg_write_count -= 1;
                let lyc_was_different = addr == 0xff45 && !self.lyc_eq_ly && self.lyc != val;
                self.write_reg(addr, val);
                if lyc_was_different
                    && self.cgb()
                    && !self.cgb_double_speed
                    && self.lyc_eq_ly
                    && self.stat & 0x40 != 0
                    && !self.stat_irq_line
                {
                    new_lyc_match = true;
                }
                continue;
            }
            self.pending_reg_writes[i].delay = delay - 1;
            i += 1;
        }
        new_lyc_match
    }

    #[inline]
    fn oam_read_for_ppu(&self, addr: usize) -> u8 {
        let addr = addr.min(0x9F);
        if let Some(bus) = self.mgb_halted_dma_bus {
            return bus[addr & 1];
        }
        // DMG models expose OAM DMA word-level contention on the PPU OAM read
        // path during active transfers.
        if self.oam_dma_contention_active() {
            let dest = self.oam_dma_current_dest;
            let mux = ((dest & !1) | ((addr as u8) & 1)).min(0x9F);
            return self.oam[mux as usize];
        }
        self.oam[addr]
    }

    #[inline]
    fn oam_dma_contention_active(&self) -> bool {
        (1..=0xA0).contains(&self.oam_dma_current_dest)
    }

    #[inline]
    fn fetch_obj_attributes(&mut self, base: usize) -> (u8, u8) {
        // The tile number uses the same OAM data latch as the mode-2 Y read.
        // Its value can survive HBlank if DMA owns OAM at the next scan.
        self.mode2_y_bus = self.oam_read_for_ppu(base + 2);
        (self.mode2_y_bus, self.oam_read_for_ppu(base + 3))
    }

    // Adapted from SameBoy v1.0.2, Core/display.c (vram_read).
    // Copyright (c) 2015-2025 Lior Halphon. MIT (Expat).
    // DMG shares the VRAM address bus between OAM DMA and PPU fetches:
    // competing address bits are ORed and the fetched byte also reaches OAM.
    // CPU VRAM locks must not substitute $FF for this bus value. Only the
    // read half of a fetch drives the bus; PUSH does not. The first five
    // mode-3 dots precede the fetcher's VRAM reads.
    pub(crate) fn dmg_oam_dma_vram_conflict(&mut self, source: u16) {
        if self.cgb()
            || self.mode != MODE_TRANSFER
            || self.mode_clock < 5
            || !self.lcd_enabled()
            || !self.oam_dma_contention_active()
        {
            return;
        }
        let state = self.mode3_fetcher_state;
        if !matches!(state, 1 | 3 | 5) {
            return;
        }
        let y = self.ly.wrapping_add(self.scy);
        let x = (self.scx as i16 + (self.mode3_position_in_line + 8).max(0)) as u8;
        let map = if self.lcdc & 8 == 0 {
            BG_MAP_0_BASE
        } else {
            BG_MAP_1_BASE
        };
        let tile_addr = map + (y as usize / 8) * 32 + (x as usize / 8);
        let addr = if state == 1 {
            tile_addr
        } else {
            let tile = self.vram[0][tile_addr];
            Self::bg_tile_row_plane_addr(tile, y as usize & 7, self.lcdc & 0x10 != 0, state == 5)
        };
        self.oam[self.oam_dma_current_dest as usize - 1] =
            self.vram[0][addr | (source as usize & 0x1fff)];
    }

    fn complete_stable_obj_rows(&mut self) {
        if !self.is_dmg_mode()
            || !self.mode3_obj_data_stable
            || (self.mode3_lcdc_base & 0x02) == 0
            || self.mode3_lcdc_events[..self.mode3_lcdc_event_count]
                .iter()
                .any(|ev| ((self.mode3_lcdc_base ^ ev.val) & 0x06) != 0)
        {
            return;
        }

        // With unchanged OBJ controls and no DMA/VRAM contention, every
        // selected visible OBJ has an unambiguous row. Decode it at the end
        // of transfer, before HBlank can modify memory. The simplified live
        // fetch model can otherwise leave right-edge rows unfinished when
        // the independently computed Mode 3 duration expires. Its progress
        // must not decide visibility on a stable line, nor extend Mode 3.
        // Lines with size/enable changes or DMA retain the timed fetch data.
        for idx in 0..self.sprite_count {
            let sprite = self.line_sprites[idx];
            if sprite.x <= -8 || sprite.x >= SCREEN_WIDTH as i16 {
                continue;
            }
            let base = sprite.oam_index * 4;
            let tile = self.oam[base + 2];
            let flags = self.oam[base + 3];
            let addr =
                self.compute_obj_row_addr_from_lcdc(sprite.y, tile, flags, self.mode3_lcdc_base);
            let lo = self.vram_read_for_render(0, addr);
            let hi = self.vram_read_for_render(0, addr + 1);
            let sprite = &mut self.line_sprites[idx];
            sprite.tile = tile;
            sprite.flags = flags;
            sprite.obj_row_addr = addr as u16;
            sprite.obj_row_valid = true;
            sprite.obj_lo = lo;
            sprite.obj_hi = hi;
            sprite.obj_data_valid = true;
        }
    }

    fn mode3_latch_sprite_attributes<const SKIP_STABLE_CAPTURE: bool>(&mut self) {
        if (1..=0xA0).contains(&self.oam_dma_current_dest) {
            self.invalidate_mode3_obj_data();
        }
        let offset = self.mode3_render_offset();
        if offset > 0 && self.mode_clock <= offset as u16 {
            return;
        }
        let render_clock = (self.mode_clock as i16 - offset).max(0) as u16;
        let obj_fetch_active_before = self.mode3_obj_fetch_active;
        // Latch OAM attributes during transfer so an overlapping DMA can drive the bus.
        let obj_size_tuning = &self.tuning.dmg_obj_size_tuning;
        // These per-pixel captures are debugger observations. The tile
        // address uses the live LCDC size at each OBJ plane read.
        // The line initializer already captured a stable LCDC.2 at every
        // position. Writes to unrelated LCDC bits cannot change those values.
        // The unoptimized specialization preserves the original dot reference.
        if !SKIP_STABLE_CAPTURE || !self.mode3_obj_size_stable {
            let cap_base_x = if obj_size_tuning.capture_use_position {
                let x = self.mode3_position_in_line + 8;
                if (0..SCREEN_WIDTH as i16).contains(&x) {
                    Some(x as usize)
                } else {
                    None
                }
            } else if self.mode3_lcd_x < SCREEN_WIDTH as u16 {
                Some(self.mode3_lcd_x as usize)
            } else {
                None
            };
            if let Some(mut cap_x) = cap_base_x {
                let phase = ((render_clock >> 2) & 1) as i16;
                let cap_bias =
                    obj_size_tuning.capture_bias + phase * obj_size_tuning.capture_phase_weight;
                if cap_bias < 0 {
                    cap_x = cap_x.saturating_sub((-cap_bias) as usize);
                } else {
                    cap_x = cap_x
                        .saturating_add(cap_bias as usize)
                        .min(SCREEN_WIDTH - 1);
                }
                self.dmg_line_obj_size_16[cap_x] = (self.lcdc & 0x04) != 0;
            }
        }

        if self.is_cgb_native_mode() {
            // OPRI controls pixel priority. The fetcher always visits sprites by X.
            for idx in 0..self.sprite_count {
                let sprite = self.line_sprites[idx];
                if sprite.fetched || sprite.fetch_t > self.mode_clock {
                    continue;
                }
                let base = sprite.oam_index * 4;
                (self.line_sprites[idx].tile, self.line_sprites[idx].flags) =
                    self.fetch_obj_attributes(base);
                self.line_sprites[idx].fetched = true;
                self.line_sprites[idx].obj_data_valid = false;
                self.line_sprites[idx].fetch_t_valid = false;
                if obj_size_tuning.use_fetch_latch {
                    let row_addr = self.compute_obj_row_addr_from_lcdc(
                        self.line_sprites[idx].y,
                        self.line_sprites[idx].tile,
                        self.line_sprites[idx].flags,
                        self.lcdc,
                    );
                    self.line_sprites[idx].obj_row_addr = row_addr as u16;
                    self.line_sprites[idx].obj_row_valid = true;
                    self.line_sprites[idx].obj_size16_low = (self.lcdc & 0x04) != 0;
                } else {
                    self.line_sprites[idx].obj_row_valid = false;
                    self.line_sprites[idx].obj_size16_low = false;
                }
                self.mode3_sprite_latch_index += 1;
            }
        } else {
            let tick_no_render =
                |render_delay: &mut u16, bg_fifo: &mut u8, fetcher_state: &mut u8| {
                    if *render_delay > 0 {
                        *render_delay -= 1;
                    }
                    Self::advance_bg_fetcher(bg_fifo, fetcher_state);
                };

            let tick_render = |position_in_line: &mut i16,
                               lcd_x: &mut u16,
                               bg_fifo: &mut u8,
                               fetcher_state: &mut u8| {
                *bg_fifo = bg_fifo.saturating_sub(1);
                *position_in_line += 1;
                if *position_in_line >= 0 {
                    *lcd_x = lcd_x.saturating_add(1);
                }
                Self::advance_bg_fetcher(bg_fifo, fetcher_state);
            };

            // One "dot" of simplified mode 3 progression.
            let sprites_enabled = (self.lcdc & 0x02) != 0;

            let match_x = self.dmg_sprite_match_x(self.mode3_position_in_line);

            let mut obj_fetch_stage_advanced = false;
            if self.mode3_obj_fetch_active {
                obj_fetch_stage_advanced = true;
                let idx = self.mode3_obj_fetch_sprite_index;
                if !sprites_enabled {
                    self.dmg_abort_mode3_object_fetch();
                } else {
                    match self.mode3_obj_fetch_stage {
                        MODE3_OBJ_FETCH_STAGE_ATTR_0 => {
                            let sprite = self.line_sprites[idx];
                            let base = sprite.oam_index * 4;
                            let (tile, flags) = self.fetch_obj_attributes(base);
                            self.line_sprites[idx].tile = tile;
                            self.line_sprites[idx].flags = flags;
                            self.line_sprites[idx].clear_fetch_state();
                            self.line_sprites[idx].fetched = true;
                            if !self.line_sprites[idx].fetch_t_valid {
                                self.line_sprites[idx].fetch_t = render_clock;
                                self.line_sprites[idx].fetch_t_valid = true;
                            }
                            self.mode3_obj_fetch_stage = MODE3_OBJ_FETCH_STAGE_ATTR_1;
                        }
                        MODE3_OBJ_FETCH_STAGE_ATTR_1 => {
                            self.mode3_obj_fetch_stage = MODE3_OBJ_FETCH_STAGE_LOW_0;
                        }
                        MODE3_OBJ_FETCH_STAGE_LOW_0 => {
                            let sprite = self.line_sprites[idx];
                            let addr_lo = self.compute_obj_row_addr_from_lcdc(
                                sprite.y,
                                sprite.tile,
                                sprite.flags,
                                self.lcdc,
                            );
                            self.line_sprites[idx].obj_row_addr = addr_lo as u16;
                            self.line_sprites[idx].obj_row_valid = true;
                            self.line_sprites[idx].obj_size16_low = self.lcdc & 4 != 0;
                            self.line_sprites[idx].obj_lo = self.vram_read_for_render(0, addr_lo);
                            self.mode3_obj_fetch_stage = MODE3_OBJ_FETCH_STAGE_LOW_1;
                        }
                        MODE3_OBJ_FETCH_STAGE_LOW_1 => {
                            self.mode3_obj_fetch_stage = MODE3_OBJ_FETCH_STAGE_HIGH;
                        }
                        MODE3_OBJ_FETCH_STAGE_HIGH => {
                            let sprite = self.line_sprites[idx];
                            let addr_hi = self.compute_obj_row_addr_from_lcdc(
                                sprite.y,
                                sprite.tile,
                                sprite.flags,
                                self.lcdc,
                            );
                            self.line_sprites[idx].obj_hi =
                                self.vram_read_for_render(0, addr_hi + 1);
                            self.line_sprites[idx].obj_data_valid = true;
                            self.mode3_obj_fetch_active = false;
                            self.mode3_obj_fetch_stage = 0;
                        }
                        _ => {
                            self.mode3_obj_fetch_active = false;
                            self.mode3_obj_fetch_stage = 0;
                        }
                    }
                }
            }
            if obj_fetch_stage_advanced {
                tick_no_render(
                    &mut self.mode3_render_delay,
                    &mut self.mode3_bg_fifo,
                    &mut self.mode3_fetcher_state,
                );
                self.record_mode3_obj_fetch_transition_if_needed(obj_fetch_active_before);
                return;
            }

            if !self.mode3_obj_fetch_active {
                while self.mode3_sprite_latch_index < self.sprite_count {
                    let idx = self.mode3_sprite_latch_index;
                    let sprite = self.line_sprites[idx];
                    let raw_x = (sprite.x + 8).clamp(0, 255) as u8;
                    if raw_x >= match_x {
                        break;
                    }
                    let base = sprite.oam_index * 4;
                    self.line_sprites[idx].tile = self.oam_read_for_ppu(base + 2);
                    self.line_sprites[idx].flags = self.oam_read_for_ppu(base + 3);
                    self.line_sprites[idx].clear_fetch_state();
                    self.mode3_sprite_latch_index += 1;
                }
            }

            let x0_pending = sprites_enabled
                && self.mode3_sprite_latch_index < self.sprite_count
                && (self.line_sprites[self.mode3_sprite_latch_index].x + 8) == 0;

            // Attempt at most one sprite attribute fetch per dot.
            //
            // Important: object matching/fetch happens *before* a pixel is
            // rendered. If the fetcher isn't ready, the pipeline stalls here.
            if !obj_fetch_stage_advanced
                && !self.mode3_obj_fetch_active
                && sprites_enabled
                && self.mode3_sprite_latch_index < self.sprite_count
            {
                let idx = self.mode3_sprite_latch_index;
                let sprite = self.line_sprites[idx];
                let raw_x = (sprite.x + 8).clamp(0, 255) as u8;

                if raw_x == match_x {
                    let ready_state = obj_size_tuning.fetch_ready_state.clamp(0, 6) as u8;
                    if self.mode3_fetcher_state < ready_state || self.mode3_bg_fifo == 0 {
                        tick_no_render(
                            &mut self.mode3_render_delay,
                            &mut self.mode3_bg_fifo,
                            &mut self.mode3_fetcher_state,
                        );
                        self.record_mode3_obj_fetch_transition_if_needed(obj_fetch_active_before);
                        return;
                    }

                    self.line_sprites[idx].clear_fetch_state();
                    self.line_sprites[idx].fetch_t_valid = true;
                    self.line_sprites[idx].fetch_t = render_clock;
                    self.mode3_obj_fetch_active = true;
                    self.mode3_obj_fetch_stage = MODE3_OBJ_FETCH_STAGE_ATTR_0;
                    self.mode3_obj_fetch_sprite_index = idx;
                    self.mode3_sprite_latch_index += 1;
                    if obj_size_tuning.fetch_stall_extra > 0 {
                        self.mode3_render_delay = self
                            .mode3_render_delay
                            .saturating_add(obj_size_tuning.fetch_stall_extra as u16);
                    }

                    // OBJ leaves the BG fetch phase in place for the next X match.
                    tick_no_render(
                        &mut self.mode3_render_delay,
                        &mut self.mode3_bg_fifo,
                        &mut self.mode3_fetcher_state,
                    );
                    self.record_mode3_obj_fetch_transition_if_needed(obj_fetch_active_before);
                    return;
                }
            }

            // If we've already produced the full visible line, keep advancing the
            // internal fetcher timing so late sprite fetches can still occur.
            if self.mode3_lcd_x >= SCREEN_WIDTH as u16
                || x0_pending
                || self.mode3_render_delay > 0
                || self.mode3_bg_fifo == 0
            {
                tick_no_render(
                    &mut self.mode3_render_delay,
                    &mut self.mode3_bg_fifo,
                    &mut self.mode3_fetcher_state,
                );
            } else {
                let prev_lcd_x = self.mode3_lcd_x;
                tick_render(
                    &mut self.mode3_position_in_line,
                    &mut self.mode3_lcd_x,
                    &mut self.mode3_bg_fifo,
                    &mut self.mode3_fetcher_state,
                );
                self.record_mode3_pop_event(render_clock, self.mode3_position_in_line);
                if self.mode3_lcd_x > prev_lcd_x {
                    let out_x = self.mode3_lcd_x.saturating_sub(1) as usize;
                    if out_x < SCREEN_WIDTH {
                        self.dmg_line_bgp_at_pixel[out_x] = self.bgp;
                        self.dmg_line_lcdc_at_pixel[out_x] = self.lcdc;
                        self.dmg_line_mode3_t_at_pixel[out_x] = render_clock;
                    }
                }
            }
        }
        self.record_mode3_obj_fetch_transition_if_needed(obj_fetch_active_before);

        // Before we render the scanline at the end of MODE3, ensure we've
        // latched remaining sprite attributes. This keeps non-fetched sprites
        // from rendering with placeholder tile/flags values.
        if self.mode_clock + 1 >= self.mode3_target_cycles {
            // DMG advances a cursor when a fetch starts or a sprite is skipped.
            // Native CGB can fetch a later OAM entry first when OPRI is clear.
            let first = if self.is_cgb_native_mode() {
                0
            } else {
                self.mode3_sprite_latch_index
            };
            for idx in first..self.sprite_count {
                if self.line_sprites[idx].fetched {
                    continue;
                }
                let base = self.line_sprites[idx].oam_index * 4;
                self.line_sprites[idx].tile = self.oam_read_for_ppu(base + 2);
                self.line_sprites[idx].flags = self.oam_read_for_ppu(base + 3);
                self.line_sprites[idx].obj_data_valid = false;
                self.line_sprites[idx].fetch_t_valid = false;
                if obj_size_tuning.use_fetch_latch {
                    let size_16 = self.lcdc & 4 != 0;
                    let lcdc_for_obj = if size_16 {
                        self.lcdc | 0x04
                    } else {
                        self.lcdc & !0x04
                    };
                    let row_addr = self.compute_obj_row_addr_from_lcdc(
                        self.line_sprites[idx].y,
                        self.line_sprites[idx].tile,
                        self.line_sprites[idx].flags,
                        lcdc_for_obj,
                    );
                    self.line_sprites[idx].obj_row_addr = row_addr as u16;
                    self.line_sprites[idx].obj_row_valid = true;
                    self.line_sprites[idx].obj_size16_low = size_16;
                } else {
                    self.line_sprites[idx].obj_row_valid = false;
                    self.line_sprites[idx].obj_size16_low = false;
                }
            }
            self.mode3_sprite_latch_index = self.sprite_count;
        }
    }

    fn oam_scan_advance(&mut self) {
        // The line comparison becomes active during the first OAM entry.
        // A WY write before that sample can still prevent a match.
        if self.oam_scan_dot < 2 && self.mode_clock >= 2 {
            self.check_window_y();
        }
        let limit = self.mode_clock.min(MODE2_CYCLES);
        if self.oam_scan_phase == 0 && !self.oam_dma_contention_active() {
            let large = self.lcdc & 4 != 0;
            let cgb_large = self.cgb() && large;
            // A complete Y/X scan pair has no intervening observer. Odd dots
            // and DMA contention retain the original phase-by-phase path.
            while self.oam_scan_dot + 1 < limit && self.oam_scan_index < TOTAL_SPRITES {
                let y = i16::from(self.mode2_y_bus) - 16;
                let height = if large || self.oam_large_at_entry {
                    16
                } else {
                    8
                };
                self.oam_large_at_entry = cgb_large;
                self.oam_scan_entry_y = y;
                self.oam_scan_entry_visible =
                    i16::from(self.ly) >= y && i16::from(self.ly) < y + height;
                if self.oam_scan_entry_visible && self.sprite_count < MAX_SPRITES_PER_LINE {
                    self.append_scanned_sprite(i16::from(self.mode2_x_bus) - 8);
                }
                self.oam_scan_index += 1;
                self.latch_oam_scan_position();
                self.oam_scan_dot += 2;
            }
        }
        if self.oam_scan_dot < limit {
            self.oam_scan_advance_dots();
        }
    }

    #[inline]
    fn append_scanned_sprite(&mut self, x: i16) {
        self.line_sprites[self.sprite_count] = Sprite {
            x,
            y: self.oam_scan_entry_y,
            tile: 0,
            flags: 0,
            oam_index: self.oam_scan_index,
            fetched: false,
            obj_row_addr: 0,
            obj_row_valid: false,
            obj_size16_low: false,
            obj_lo: 0,
            obj_hi: 0,
            obj_data_valid: false,
            fetch_t: 0,
            fetch_t_valid: false,
        };
        self.sprite_count += 1;
    }

    #[inline]
    fn latch_oam_scan_position(&mut self) {
        // The scanner drives the address at the start of each two-dot entry.
        // DMA can acquire or release the bus before the height comparison.
        if self.oam_scan_index < TOTAL_SPRITES
            && (!self.oam_dma_contention_active() || self.mgb_halted_dma_bus.is_some())
        {
            let base = self.oam_scan_index * 4;
            self.mode2_y_bus = self.oam_read_for_ppu(base);
            self.mode2_x_bus = self.oam_read_for_ppu(base + 1);
        }
    }

    fn oam_scan_advance_dots(&mut self) {
        let limit = self.mode_clock.min(MODE2_CYCLES);
        let large = self.lcdc & 4 != 0;

        while self.oam_scan_dot < limit && self.oam_scan_index < TOTAL_SPRITES {
            match self.oam_scan_phase {
                0 => {
                    let y = self.mode2_y_bus as i16 - 16;
                    let sprite_height = if large || self.oam_large_at_entry {
                        16
                    } else {
                        8
                    };
                    let visible = self.ly as i16 >= y && (self.ly as i16) < y + sprite_height;
                    self.oam_scan_entry_y = y;
                    self.oam_scan_entry_visible = visible;
                    self.oam_scan_phase = 1;
                }
                _ => {
                    self.oam_large_at_entry = self.cgb() && large;
                    let x = self.mode2_x_bus as i16 - 8;
                    if self.oam_scan_entry_visible && self.sprite_count < MAX_SPRITES_PER_LINE {
                        self.append_scanned_sprite(x);
                    }
                    self.oam_scan_index += 1;
                    self.latch_oam_scan_position();
                    self.oam_scan_phase = 0;
                }
            }
            self.oam_scan_dot += 1;
        }
    }

    fn oam_scan_finalize(&mut self) {
        if self.is_cgb_native_mode() && self.opri & 0x01 == 0 {
            self.line_sprites[..self.sprite_count].sort_by_key(|s| s.oam_index);
        } else {
            self.line_sprites[..self.sprite_count].sort_by_key(|s| (s.x, s.oam_index));
        }
    }

    #[inline]
    fn advance_bg_fetcher(bg_fifo: &mut u8, fetcher_state: &mut u8) {
        if *fetcher_state == 6 {
            if *bg_fifo == 0 {
                *bg_fifo = 8;
                *fetcher_state = 0;
            }
            return;
        }
        *fetcher_state += 1;
        if *fetcher_state > 6 {
            *fetcher_state = 0;
        }
    }

    fn window_restart_on_line(&self) -> Option<(u16, u16)> {
        if self.lcdc & 0x20 == 0
            || !self.wy_matched
            || self.wx > if self.cgb() { WINDOW_X_MAX } else { 165 }
        {
            return None;
        }
        let fine = u16::from(self.mode3_scx_base & 7);
        // The WX comparator sees the internal X coordinate seven pixels
        // ahead of LCD output, including the pipeline startup and SCX discard.
        let trigger = 5 + fine + u16::from(self.wx);
        let cost = 6 + u16::from(self.wx == 0 && fine != 0);
        Some((trigger, cost))
    }

    fn update_window_restart(&mut self, enable_edge: Option<bool>) {
        if self.mode != MODE_TRANSFER || !self.lcd_enabled() {
            return;
        }
        let now = self.mode_clock;
        // WX equality precedes the fetch restart. On DMG an enable can
        // still promote the pending match before the first window tile.
        let match_lead = if self.cgb() { 2 } else { 1 };
        let sampled = |dot: u16| match enable_edge {
            Some(false) if !self.cgb() => now > dot + 1,
            Some(false) => now >= dot,
            Some(true) if !self.cgb() => now > dot + 2,
            _ => now > dot.saturating_sub(match_lead),
        };
        if let Some((dot, cost)) = self.mode3_window_restart
            && sampled(dot)
        {
            // CGB continues output if WIN_EN falls during the initial fetch.
            // Only the dots already stalled at the output have been lost.
            if self.cgb() && self.lcdc & 0x20 == 0 && now < dot + cost {
                let remaining = (dot + cost).saturating_sub(now + 1);
                self.mode3_target_cycles -= remaining;
                self.mode0_target_cycles += remaining;
                self.set_window_restart(Some((dot, cost - remaining)));
            }
            return;
        }
        let next = self
            .window_restart_on_line()
            .filter(|&(dot, _)| !sampled(dot));
        let before = self.mode3_window_restart.map_or(0, |(_, cost)| cost);
        let after = next.map_or(0, |(_, cost)| cost);
        self.set_window_restart(next);
        self.mode3_target_cycles = self.mode3_target_cycles + after - before;
        self.mode0_target_cycles = self.mode0_target_cycles + before - after;
    }

    fn set_window_restart(&mut self, restart: Option<(u16, u16)>) {
        if self.mode3_window_restart != restart {
            self.mode3_window_restart = restart;
            if self.is_cgb_native_mode() && self.sprite_count > 0 {
                let fine = self
                    .mode3_fine_discard
                    .unwrap_or(u16::from(self.mode3_scx_base & 7));
                self.schedule_sprite_fetches(fine as u8, self.lcdc);
            }
        }
    }

    fn compute_mode3_cycles_for_line(&mut self) -> u16 {
        self.mode3_trailing_sprite_dots = 0;
        // Fine-scroll pixels are discarded before visible output. OBJ
        // fetches then wait for the BG fetch phase and take six dots.
        let mut cycles = MODE3_CYCLES + u16::from(self.scx & 7);
        if self.lcdc & 0x20 != 0
            && self.wy_matched
            && self.wx <= if self.cgb() { WINDOW_X_MAX } else { 165 }
        {
            // Restarting the BG fetcher for the window costs six dots.
            // At WX=0, a nonzero fine scroll adds one alignment dot
            // (AGE stat-mode-window, in both CPU speed modes).
            cycles += 6 + u16::from(self.wx == 0 && self.scx & 7 != 0);
        }
        let (stalls, trailing) = self.schedule_sprite_fetches(self.scx, self.lcdc);
        self.mode3_trailing_sprite_dots = trailing;
        cycles + stalls
    }

    fn schedule_sprite_fetches(&mut self, scx: u8, lcdc: u8) -> (u16, u16) {
        let (stalls, trailing, attribute_dots) = self.sprite_fetch_timing(scx, lcdc, &[]);
        if self.is_cgb_native_mode() {
            for (sprite, dot) in self.line_sprites[..self.sprite_count]
                .iter_mut()
                .zip(attribute_dots)
            {
                if !sprite.fetched {
                    sprite.fetch_t = dot;
                }
            }
        }
        (stalls, trailing)
    }

    fn sprite_stall_dots(&self, scx: u8, lcdc: u8, events: &[Mode3LcdcEvent]) -> (u16, u16) {
        let (stalls, trailing, _) = self.sprite_fetch_timing(scx, lcdc, events);
        (stalls, trailing)
    }

    fn sprite_fetch_timing(
        &self,
        scx: u8,
        lcdc: u8,
        events: &[Mode3LcdcEvent],
    ) -> (u16, u16, [u16; MAX_SPRITES_PER_LINE]) {
        let mut attribute_dots = [u16::MAX; MAX_SPRITES_PER_LINE];
        if self.sprite_count == 0 || (events.is_empty() && lcdc & 2 == 0 && !self.cgb()) {
            return (0, 0, attribute_dots);
        }
        let mut positions = [(0u16, 0usize); MAX_SPRITES_PER_LINE];
        let mut count = 0;
        for (i, sprite) in self.line_sprites[..self.sprite_count].iter().enumerate() {
            let raw_x = sprite.x + 8;
            if (0..168).contains(&raw_x) {
                positions[count] = (raw_x as u16, i);
                count += 1;
            }
        }
        positions[..count].sort_unstable();
        let fine = u16::from(scx & 7);
        let mut previous_tile = None;
        let mut stalls = 0;
        let mut trailing = 0;
        for &(raw_x, idx) in &positions[..count] {
            let position = raw_x + fine;
            let mut trigger = 5 + position + stalls;
            if let Some((window_dot, cost)) = self.mode3_window_restart
                && window_dot <= trigger
            {
                trigger += cost;
            }
            let event_dot = |e: &Mode3LcdcEvent| e.bus_dot.unwrap_or(e.t);
            let at_trigger = events.partition_point(|e| event_dot(e) <= trigger);
            let control = events[..at_trigger].last().map_or(lcdc, |e| e.val);
            if !self.cgb() && control & 2 == 0 {
                continue;
            }
            // OBJ waits for the BG high plane. Neighbouring sprites in the
            // same fetch group can use the VRAM bus without a second wait.
            // A window restart begins a fresh tile fetch on the pixel after
            // the WX match. The sprite wait is relative to that tile's phase.
            let window_origin = self
                .mode3_window_restart
                .map(|(dot, _)| dot.saturating_sub(5) + 1)
                .filter(|&origin| origin <= position);
            let fetch_position = position - window_origin.unwrap_or(0);
            let tile = (
                window_origin.is_some(),
                if raw_x == 0 { 0 } else { fetch_position / 8 },
            );
            let wait = if previous_tile == Some(tile) {
                0
            } else if raw_x == 0 {
                5
            } else {
                5u16.saturating_sub(fetch_position & 7)
            };
            // OAM supplies tile and flags after BG releases the fetcher and
            // before either tile-data plane is read from VRAM.
            attribute_dots[idx] = trigger + wait + 2;
            let mut cost = wait + 6;
            if !self.cgb()
                && let Some(off) = events[at_trigger..].iter().find(|e| e.val & 2 == 0)
            {
                // Removing OBJ enable on DMG releases a fetch in progress.
                cost = cost.min(event_dot(off) - trigger);
            }
            stalls += cost;
            if raw_x > 166 {
                trailing += cost;
            }
            previous_tile = Some(tile);
        }
        (stalls, trailing, attribute_dots)
    }

    /// Create a PPU in the default post-boot DMG state.
    #[inline]
    fn cgb(&self) -> bool {
        self.model.is_cgb()
    }

    #[inline]
    fn dmg_revision(&self) -> DmgRevision {
        self.model.dmg_revision().unwrap_or_default()
    }

    #[inline]
    fn cgb_revision(&self) -> CgbRevision {
        self.model.cgb_revision().unwrap_or_default()
    }

    /// Skip the LCD startup delay; used to put the PPU into a known state for tests.
    pub fn skip_startup_for_test(&mut self) {
        self.lcd_startup_blank = false;
        self.cgb_lcd_startup = false;
        self.dmg_startup_cycle = None;
        self.dmg_startup_stage = None;
        self.dmg_post_startup_line2 = false;
        self.lcd_off_frame_cycle_accum = 0;
        self.set_mode(MODE_OAM);
        self.mode_clock = 0;
        self.ly = 0;
        self.ly_for_comparison = 0;
        self.update_lyc_compare();
    }

    pub(crate) fn debug_oam_bug_snapshot(&self) -> (u8, u16, Option<usize>, Option<usize>) {
        (
            self.mode,
            self.mode_clock,
            self.oam_bug_current_accessed_oam_row(),
            self.oam_bug_current_row(),
        )
    }

    /// Returns `true` if the PPU is currently in HBlank (mode 0).
    pub fn in_hblank(&self) -> bool {
        self.mode == MODE_HBLANK
    }

    /// Current LY (scanline) register value.
    pub fn ly(&self) -> u8 {
        self.ly
    }

    /// Dot cycles elapsed within the current PPU mode.
    pub fn mode_clock(&self) -> u16 {
        self.mode_clock
    }

    /// Dot cycle count at which mode 3 ends and HBlank begins for the current line.
    pub fn hblank_target_cycles(&self) -> u16 {
        self.mode0_target_cycles
    }

    /// Current PPU mode (0=HBlank, 1=VBlank, 2=OAM scan, 3=Pixel transfer).
    pub fn mode(&self) -> u8 {
        self.mode
    }

    /// Current value of the BGP palette register.
    pub fn bgp(&self) -> u8 {
        self.bgp
    }

    /// Debug: get the BGP event count and events for the current line.
    #[allow(dead_code)]
    pub fn debug_dmg_bgp_events(&self) -> (u8, usize, Vec<(u8, u8)>) {
        let events: Vec<(u8, u8)> = self.dmg_bgp_events[..self.dmg_bgp_event_count]
            .iter()
            .map(|e| (e.x, e.val))
            .collect();
        (self.dmg_line_bgp_base, self.dmg_bgp_event_count, events)
    }

    /// Returns `true` if the LCD is currently enabled (LCDC bit 7 set).
    pub fn lcd_enabled(&self) -> bool {
        self.lcdc & 0x80 != 0
    }

    pub(crate) fn on_speed_switch(&mut self, double_speed: bool) {
        self.cgb_double_speed = double_speed;
        if double_speed != self.cgb_lcd_started_double_speed
            && self.lcd_enabled()
            && self.is_cgb_native_mode()
        {
            // Switching away from the speed at LCD enable changes the CPU
            // strobe phase by one dot (AGE lcd-align-ly and Gambatte speedchange2).
            self.clock_hold_cycles += 1;
        }
    }

    pub(crate) fn on_lcd_enable(&mut self, double_speed: bool) {
        // MMU supplies the CPU phase after the rising LCDC enable edge.
        self.cgb_lcd_started_double_speed = double_speed;
        self.cgb_double_speed = double_speed;
    }

    #[inline]
    fn decode_cgb_color(lo: u8, hi: u8) -> u32 {
        let raw = ((hi as u16) << 8) | lo as u16;
        let r = ((raw & 0x1F) as u8) << 3 | ((raw & 0x1F) as u8 >> 2);
        let g = (((raw >> 5) & 0x1F) as u8) << 3 | (((raw >> 5) & 0x1F) as u8 >> 2);
        let b = (((raw >> 10) & 0x1F) as u8) << 3 | (((raw >> 10) & 0x1F) as u8 >> 2);
        ((r as u32) << 16) | ((g as u32) << 8) | b as u32
    }

    /// Initialize registers to the state expected after the boot ROM
    /// has finished executing.
    pub fn apply_boot_state(&mut self, dmg_revision: Option<DmgRevision>) {
        self.lcd_startup_blank = false;
        self.mode2_scy_write = None;
        self.dmg_lcd_restarted = false;
        if let Some(rev) = dmg_revision
            && matches!(self.model, Model::Dmg(_))
        {
            self.model = Model::Dmg(rev);
        }
        self.lcdc = 0x91;
        self.dma = if self.cgb() { 0 } else { 0xff };
        self.bgp = 0xFC;
        self.win_line_counter = 0;
        self.wy_matched = false;
        self.cgb_lcd_startup = false;

        if self.cgb() {
            self.stat = 0x80;
            self.set_mode(MODE_VBLANK);
            // Physical LCD phase at the skipped CGB boot handoff. LY and
            // coincidence reads have their own offsets from this clock.
            self.mode_clock = 166;
            self.ly = 0x90;
            self.ly_for_comparison = 0x90;
            self.lyc = 0;
            self.bgpi = 0xC0;
            self.obpi = 0xC1;
            // The native bootstrap fills all eight BG palettes with white.
            self.bgpd
                .as_chunks_mut::<2>()
                .0
                .fill(0x7fffu16.to_le_bytes());
            self.refresh_cgb_bg_color_table();
            self.clock_hold_cycles = 0;
        } else {
            self.stat = 0x80;
            match dmg_revision.unwrap_or_default() {
                DmgRevision::Rev0 => {
                    // Keep the older revision's separate boot approximation.
                    self.set_mode(MODE_TRANSFER);
                    self.ly = 0x01;
                    self.ly_for_comparison = 0x01;
                    self.lyc = 0x00;
                    self.clock_hold_cycles = BOOT_HOLD_CYCLES_DMG0;
                }
                DmgRevision::RevA | DmgRevision::RevB | DmgRevision::RevC => {
                    // The boot ROM hands off late in physical line 153, after
                    // readable LY and the coincidence comparator reset to 0.
                    // Keep the LCD running: GBMicrotest samples these first
                    // dots, while Mooneye reads LY=10 much later in its setup.
                    self.set_mode(MODE_VBLANK);
                    self.mode_clock = 398;
                    self.ly = 153;
                    self.ly_for_comparison = 0;
                    self.cgb_line153_ly0_triggered = true;
                    self.lyc = 0;
                    self.clock_hold_cycles = 0;
                }
            }
        }

        self.lyc_eq_ly = self.ly_for_comparison == self.lyc;
        self.stat_irq_line = false;
        self.dmg_mode2_vblank_irq_pending = false;
    }

    pub(crate) fn apply_sgb_boot_phase(&mut self, frame_dot: u32) {
        self.ly = (frame_dot / 456) as u8;
        self.mode_clock = (frame_dot % 456) as u16;
        self.set_mode(MODE_VBLANK);
        self.ly_for_comparison = if self.ly == 153 && self.mode_clock >= 8 {
            0
        } else {
            self.ly
        };
        self.cgb_line153_ly0_triggered = self.ly == 153 && self.mode_clock >= 8;
        self.lyc_eq_ly = self.ly_for_comparison == self.lyc;
    }

    /// Apply the DMG boot ROM's logo/tile-map writes when skipping boot ROM
    /// execution and starting directly in post-boot state.
    ///
    /// `logo` is the cartridge-header logo slice (normally `0x0104..0x0134`).
    pub(crate) fn apply_dmg_post_boot_vram(&mut self, logo: &[u8]) {
        let mut addr = DMG_BOOT_LOGO_VRAM_BASE;
        for i in 0..DMG_BOOT_LOGO_BYTES {
            let src = logo.get(i).copied().unwrap_or(0);
            for nibble in [src >> 4, src & 0x0F] {
                let expanded = Self::dmg_boot_expand_nibble(nibble);
                self.vram[0][addr] = expanded;
                self.vram[0][addr + 2] = expanded;
                addr += 4;
            }
        }

        for (i, &b) in DMG_BOOT_TRADEMARK_BYTES.iter().enumerate() {
            self.vram[0][DMG_BOOT_TRADEMARK_VRAM_BASE + i * 2] = b;
        }

        // The DMG boot ROM explicitly primes map entries around $9910/$992F.
        // Keep that map initialization DMG-only; CGB post-boot DMG-compat
        // palette mode does not rely on this DMG tilemap priming.
        if self.cgb() {
            return;
        }

        // Match the DMG boot ROM tile-map setup around $9900/$9920.
        self.vram[0][DMG_BOOT_LOGO_MAP_9910] = 0x19;
        let mut a: u8 = 0x19;
        let mut map_addr = DMG_BOOT_LOGO_MAP_992F;
        let mut c: u8 = 0x0C;
        loop {
            a = a.wrapping_sub(1);
            if a == 0 {
                break;
            }
            self.vram[0][map_addr] = a;
            map_addr = map_addr.saturating_sub(1);
            c = c.wrapping_sub(1);
            if c != 0 {
                continue;
            }
            map_addr = (map_addr & 0x1F00) | 0x000F;
            c = 0x0C;
        }
    }

    #[inline]
    fn dmg_boot_expand_nibble(nibble: u8) -> u8 {
        let mut out = 0u8;
        for i in 0..4 {
            let bit = (nibble >> (3 - i)) & 1;
            out |= bit << (7 - i * 2);
            out |= bit << (6 - i * 2);
        }
        out
    }

    /// Load the default CGB palettes used when running a DMG cartridge in
    /// compatibility mode. These values are based on the behavior of the
    /// official boot ROM.
    pub fn apply_dmg_compatibility_palettes(&mut self) {
        const OBJ_PAL: [u16; 4] = [0x7FFF, 0x421F, 0x1CF2, 0x0000];
        const BG_PAL: [u16; 4] = [0x7FFF, 0x1BEF, 0x6180, 0x0000];

        let (obj0, rest) = self.obpd.split_at_mut(8);
        let (obj1, _) = rest.split_at_mut(8);
        Self::write_palette(obj0, OBJ_PAL);
        Self::write_palette(obj1, OBJ_PAL);

        let (bg0, _) = self.bgpd.split_at_mut(8);
        Self::write_palette(bg0, BG_PAL);

        // The boot ROM wrote four BG and eight OBJ colors with auto-increment.
        self.bgpi = 0x88;
        self.obpi = 0x90;
        self.bgp = 0xfc;
        self.obp0 = 0;
        self.obp1 = 0;

        self.dmg_compat = true;
        self.refresh_palette_color_tables();
    }

    /// Select whether CGB hardware should render in DMG-compat mode.
    ///
    /// The CGB boot ROM keeps native rendering during the logo animation and
    /// only switches to DMG compatibility after writing KEY0 near handoff.
    pub fn set_dmg_compat_mode(&mut self, enabled: bool) {
        self.dmg_compat = enabled;
        self.refresh_palette_color_tables();
    }

    fn write_palette(slice: &mut [u8], pal: [u16; 4]) {
        for (i, &c) in pal.iter().enumerate() {
            slice[i * 2] = (c & 0xFF) as u8;
            slice[i * 2 + 1] = (c >> 8) as u8;
        }
    }

    /// Returns true if a full frame has been rendered and is ready to display.
    pub fn frame_ready(&self) -> bool {
        self.frame_ready
    }

    /// Returns the current value of the internal window line counter.
    pub fn window_line_counter(&self) -> u8 {
        self.win_line_counter
    }

    /// Attach the high-level SGB host to this PPU, including CGB hardware.
    /// Hybrid CGB output keeps its native colors; SGB transfers use color IDs.
    pub fn enable_sgb_extensions(&mut self) {
        if self.sgb.as_ref().is_none_or(|sgb| !sgb.is_command_host()) {
            self.sgb = Some(Box::new(crate::sgb::Sgb::default()));
            self.refresh_palette_color_tables();
        }
    }

    /// Display a captured border without exposing SGB commands or controllers.
    pub fn set_sgb_border(&mut self, border: crate::sgb::SgbBorder) {
        self.sgb = Some(Box::new(crate::sgb::Sgb::from_border(
            border,
            &self.framebuffer,
        )));
        self.refresh_palette_color_tables();
    }

    /// Frontend output dimensions, including the border on SGB models.
    pub fn display_dimensions(&self) -> (usize, usize) {
        if self.sgb.is_some() {
            (crate::sgb::WIDTH, crate::sgb::HEIGHT)
        } else {
            (SCREEN_WIDTH, SCREEN_HEIGHT)
        }
    }

    /// Frontend RGB output. Debuggers can still inspect the original GB framebuffer.
    pub fn display_framebuffer(&self) -> &[u32] {
        self.sgb
            .as_ref()
            .map_or(&self.framebuffer[..], |sgb| sgb.framebuffer())
    }

    /// Returns the current framebuffer. Call `frame_ready()` to check if a
    /// frame is complete. After presenting, call `clear_frame_flag()`.
    pub fn framebuffer(&self) -> &[u32; SCREEN_WIDTH * SCREEN_HEIGHT] {
        &self.framebuffer
    }

    /// Clears the frame ready flag after a frame has been consumed.
    pub fn clear_frame_flag(&mut self) {
        self.frame_ready = false;
    }

    /// Returns the number of frames that have been completed since power on.
    pub fn frames(&self) -> u64 {
        self.frame_counter
    }

    /// Returns true if the PPU is running in Game Boy Color mode.
    pub fn is_cgb(&self) -> bool {
        self.cgb()
    }

    /// Get a CGB background palette color as 0x00RRGGBB.
    pub fn bg_palette_color(&self, palette: usize, color_id: usize) -> u32 {
        self.cgb_bg_color_table[palette * 4 + color_id] & 0xffffff
    }

    /// Return a 0x00RRGGBB colour from **OBJ** palette RAM.
    ///
    /// * `palette` â€“ CGB OBJ palette index (0-7)
    /// * `color_id` â€“ colour within that palette (0-3)
    ///
    /// This is identical to `bg_palette_color` but uses the object-palette
    /// data (OBPD) instead of BGPD.
    pub fn ob_palette_color(&self, palette: usize, color_id: usize) -> u32 {
        self.cgb_obj_color_table[palette * 4 + color_id] & 0xffffff
    }

    fn sanitize_palette_index(value: u8) -> u8 {
        (value & (PAL_AUTO_INCREMENT_BIT | PAL_INDEX_MASK)) | PAL_UNUSED_BIT
    }

    fn palette_ram_index(index: u8) -> usize {
        (index & PAL_INDEX_MASK) as usize
    }

    fn step_palette_index(index: &mut u8) {
        let current = *index;
        let idx = current & PAL_INDEX_MASK;
        let next_idx = if current & PAL_AUTO_INCREMENT_BIT != 0 {
            idx.wrapping_add(1) & PAL_INDEX_MASK
        } else {
            idx
        };
        let auto = current & PAL_AUTO_INCREMENT_BIT;
        *index = auto | PAL_UNUSED_BIT | next_idx;
    }

    fn palette_bus_blocked(&self) -> bool {
        self.lcd_enabled()
            && match self.mode {
                // The palette RAM bus changes owner independently of STAT.
                MODE_TRANSFER => self.mode_clock >= self.cgb_register_phase(),
                MODE_HBLANK => {
                    !self.cgb_lcd_startup && self.mode_clock < 1 + self.cgb_register_phase()
                }
                _ => false,
            }
    }

    #[inline]
    fn write_palette_data_port(data: &mut [u8; 64], index: &mut u8, val: u8) {
        let idx = Self::palette_ram_index(*index);
        data[idx] = val;
        Self::step_palette_index(index);
    }

    #[inline]
    fn cgb_bg_color_from_color_id(&self, palette: u8, color_id: u8) -> u32 {
        self.cgb_bg_color_table[palette as usize * 4 + color_id as usize]
    }

    #[inline]
    fn cgb_obj_color_from_color_id(&self, palette: u8, color_id: u8) -> u32 {
        self.cgb_obj_color_table[palette as usize * 4 + color_id as usize]
    }

    #[inline]
    fn dmg_obj_color_from_shade(&self, palette: usize, shade: usize) -> u32 {
        self.dmg_obj_color_table[palette][shade]
    }

    #[inline]
    fn bg_tile_row_base_addr(tile_index: u8, lcdc_tile_data_unsigned: bool) -> usize {
        if lcdc_tile_data_unsigned {
            TILE_DATA_0_BASE + tile_index as usize * 16
        } else {
            TILE_DATA_1_BASE + ((tile_index as i8 as i16 + 128) as usize) * 16
        }
    }

    #[inline]
    fn bg_tile_row_plane_addr(
        tile_index: u8,
        tile_y: usize,
        lcdc_tile_data_unsigned: bool,
        high_plane: bool,
    ) -> usize {
        Self::bg_tile_row_base_addr(tile_index, lcdc_tile_data_unsigned)
            + tile_y * 2
            + usize::from(high_plane)
    }

    fn update_lyc_compare(&mut self) {
        if self.lcdc & 0x80 != 0 {
            // CGB holds the previous comparator result while the line counter
            // changes. In particular, an LYC write in this interval must not
            // create a match against the old line (Wilbertpol ly_lyc*_write).
            if self.cgb()
                && ((self.mode == MODE_HBLANK
                    && !self.cgb_lcd_startup
                    && self.mode_clock + 3 + u16::from(self.cgb_double_speed)
                        >= self.mode0_target_cycles)
                    || (self.mode == MODE_VBLANK
                        && self.ly < 153
                        && self.mode_clock + 4 >= MODE1_CYCLES)
                    || (self.mode == MODE_VBLANK
                        && self.ly == 153
                        && self.mode_clock < 8
                        && self.mode_clock
                            >= if !self.cgb_double_speed
                                && !matches!(
                                    self.cgb_revision(),
                                    CgbRevision::RevD | CgbRevision::RevE
                                )
                            {
                                5
                            } else {
                                4
                            }))
            {
                return;
            }
            // Use ly_for_comparison for the LYC check (differs from LY during
            // CGB line 153 quirk)
            let mut coincide = self.ly_for_comparison == self.lyc;
            // The pin feeding the IRQ gate holds its charge while LY is
            // changing. STAT.2 can read zero during the same interval.
            let blank = !self.cgb()
                && match self.mode {
                    MODE_VBLANK if self.ly == 153 => (4..8).contains(&self.mode_clock),
                    MODE_VBLANK => self.mode_clock + 4 >= MODE1_CYCLES,
                    MODE_HBLANK => {
                        !self.cgb_lcd_startup && self.mode_clock + 4 >= self.mode0_target_cycles
                    }
                    _ => false,
                };
            if blank {
                self.held_lyc_irq_match.get_or_insert(self.lyc_eq_ly);
                coincide = false;
            } else if self.held_lyc_irq_match.take().is_some() {
                self.stat_irq_dirty = true;
            }
            if coincide
                && !self.cgb()
                && let Some(stage) = self.dmg_startup_stage
                && stage == 2
                && self.ly_for_comparison == 1
                && self.lyc == 1
                && self
                    .dmg_startup_cycle
                    .is_some_and(|cycle| cycle < DMG_STARTUP_STAGE2_END)
            {
                coincide = false;
            }
            if self.lyc_eq_ly != coincide {
                self.lyc_eq_ly = coincide;
                self.stat_irq_dirty = true;
            }
        }
    }

    #[inline]
    fn refresh_stat_irq_if_dirty(&mut self, if_reg: &mut u8) {
        if self.stat_irq_dirty || self.dmg_mode2_vblank_irq_pending {
            self.sample_stat_irq(if_reg, true);
        }
    }

    pub(crate) fn write_lyc(&mut self, value: u8, double_speed: bool, if_reg: &mut u8) {
        if value != self.lyc {
            // The horizontal comparator samples LYC before its interrupt
            // reaches IF. A late FF45 write can change STAT.2 independently.
            self.capture_hblank_stat_mask(if self.cgb() {
                if double_speed { 2 } else { 6 }
            } else {
                1
            });
        }
        if self.cgb() && self.lcd_enabled() {
            // CPU writes enter the MMU at the beginning of the M-cycle.
            // The comparator has its own write strobe;
            // a line transition during the write can still match the old LYC.
            self.queue_reg_write(0xff45, value, if double_speed { 2 } else { 3 });
            return;
        }
        self.write_reg(0xff45, value);
        // A write can produce a short coincidence edge immediately before
        // the line boundary clears it. Latch that edge before advancing LCD.
        if self.lcd_enabled() {
            self.update_stat_irq(if_reg);
        }
    }

    pub(crate) fn write_stat(&mut self, value: u8, if_reg: &mut u8) {
        if self.cgb() && value & 0x40 == 0 {
            self.capture_hblank_stat_mask(if self.cgb_double_speed { 1 } else { 2 });
        }
        // DMG drives all four enables for one dot before the written value.
        // CGB has separate write strobes for coincidence at normal speed and
        // for HBlank at double speed. Preserve the intervening IRQ edge.
        // The short line-144 OAM request is still live immediately after
        // its leading edge. A held coincidence signal masks a late enable.
        if self.switched_lcd_double_speed()
            && self.mode == MODE_HBLANK
            && self.ly == 143
            && self.lcd_enabled()
            && (3..=4).contains(&(self.mode0_target_cycles.saturating_sub(self.mode_clock)))
            && !self.stat_irq_line
            && self.stat & 0x20 == 0
            && value & 0x28 == 0x20
        {
            *if_reg |= 2;
        }
        let transient = if !self.cgb() {
            0x78
        } else {
            let held = if self.cgb_double_speed {
                0x08
            } else if self.mode == MODE_VBLANK {
                0x58
            } else {
                0x48
            };
            value | (self.stat & held)
        };
        if !self.lcd_enabled() && !self.cgb() {
            // The comparator holds its last result while the LCD is off.
            // The DMG STAT write pulse still reaches this gate.
            self.write_reg(0xff41, transient);
            self.update_stat_irq(if_reg);
        }
        if self.lcd_enabled() && (transient ^ value) & 0x78 != 0 {
            self.write_reg(0xff41, transient);
            if !self.cgb() {
                // On DMG the bus briefly enables all sources. Its falling
                // edge precedes the next LCD dot, which may raise a new source.
                self.update_stat_irq(if_reg);
                self.write_reg(0xff41, value);
                self.update_stat_irq(if_reg);
                return;
            }
            // A CGB HBlank request already in the output pipeline survives
            // clearing its enable in the last two dots of the transfer.
            let falling = transient ^ value;
            let delay = if self.cgb()
                && !self.cgb_double_speed
                && ((self.mode == MODE_TRANSFER && falling & 8 != 0)
                    // The coincidence enable and the VBlank source reach
                    // the comparator through the normal-speed write strobe.
                    || (self.mode != MODE_TRANSFER && falling & 0x40 != 0)
                    || (self.mode == MODE_VBLANK && falling & 0x10 != 0))
            {
                3
            } else if self.cgb_double_speed && self.mode == MODE_TRANSFER && falling & 8 != 0 {
                2
            } else {
                1
            };
            self.queue_reg_write(0xff41, value, delay);
        } else {
            self.write_reg(0xff41, value);
        }
        self.update_stat_irq(if_reg);
    }

    /// Returns `true` if OAM is accessible for a normal-speed CPU read.
    pub fn oam_read_accessible(&self) -> bool {
        self.oam_read_accessible_at_speed(false)
    }

    pub(crate) fn oam_read_accessible_at_speed(&self, double_speed: bool) -> bool {
        // AGE's OAM reads distinguish the normal-speed read strobe from
        // the double-speed strobe, which locks earlier only on CGB E.
        let early_lock = if !double_speed
            || self.cgb_revision() == CgbRevision::RevE
            || self.switched_lcd_double_speed()
        {
            2
        } else {
            0
        };
        if self.in_oam_pre_scan_window(early_lock, false) {
            return false;
        }
        if self.switched_lcd_double_speed()
            && self.mode == MODE_TRANSFER
            && self.mode_clock + 1 >= self.mode3_target_cycles
        {
            return true;
        }
        if !double_speed
            && (!self.cgb() || self.cgb_revision() != CgbRevision::RevE)
            && self.mode == MODE_TRANSFER
            && self.mode_clock + 1 >= self.mode3_target_cycles
        {
            return true;
        }
        self.oam_accessible_internal(true)
    }

    /// Returns `true` if OAM is accessible for a normal-speed CPU write.
    pub fn oam_write_accessible(&self) -> bool {
        self.oam_write_accessible_at_speed(false)
    }

    pub(crate) fn oam_write_accessible_at_speed(&self, double_speed: bool) -> bool {
        if !self.cgb() {
            if self.mode == MODE_TRANSFER && self.mode_clock + 1 >= self.mode3_target_cycles {
                return true;
            }
            if self.mode == MODE_OAM && self.mode_clock >= MODE2_CYCLES - 2 {
                return true;
            }
        }
        if self.cgb() {
            // The write lock also covers the end of the LCD-enable mode-0
            // interval. Unlike reads, every tested CGB revision uses this edge.
            if self.in_oam_pre_scan_window(self.oam_irq_lead(), true) {
                return false;
            }
            if (!double_speed || self.switched_lcd_double_speed())
                && self.mode == MODE_TRANSFER
                && self.mode_clock + 1 >= self.mode3_target_cycles
            {
                return true;
            }
        }
        self.oam_accessible_internal(false)
    }

    /// Commit an accessible CPU write, including DMG scan-boundary corruption.
    ///
    /// The boundary contention algorithm follows SameBoy v1.0.2, Core/memory.c,
    /// Copyright (c) 2015-2025 Lior Halphon, MIT/Expat. See THIRD_PARTY_LICENSES.md.
    pub(crate) fn write_oam_byte(&mut self, addr: u16, value: u8) {
        let index = usize::from(addr - 0xFE00);
        let row = index & !7;
        let word = index & !1;
        let mix = |a: u8, b: u8, c: u8| (a & b) | (a & c) | (b & c);
        // At the end of scanning, the last OAM row still drives the bus.
        // It replaces the CPU-addressed row, with bitwise contention in the
        // selected word. The CPU's written byte then wins its own lane.
        if !self.cgb()
            && self.lcd_enabled()
            && self.mode == MODE_OAM
            && self.mode_clock >= MODE2_CYCLES - 2
        {
            for i in 0..8 {
                self.oam[row + i] = if (i & 6) == (index & 6) {
                    mix(self.oam[row + i], self.oam[0x9C], self.oam[0x98 + i])
                } else {
                    self.oam[0x98 + i]
                };
            }
        }
        self.oam[index] = value;
        // On entry to the next scan, both the CPU row and row zero are
        // selected. This can modify row zero even though the write succeeds.
        if !self.cgb() && self.lcd_enabled() && self.in_oam_pre_scan_window(2, false) {
            self.oam[0] = mix(self.oam[0], self.oam[row], self.oam[word]);
            self.oam[1] = mix(self.oam[1], self.oam[row + 1], self.oam[word + 1]);
            for i in 2..8 {
                self.oam[i] = self.oam[row + i];
            }
        }
    }

    fn in_oam_pre_scan_window(&self, lead: u16, include_lcd_start: bool) -> bool {
        (self.mode == MODE_HBLANK
            && (include_lcd_start || !self.cgb_lcd_startup)
            && self.ly < SCREEN_HEIGHT as u8 - 1
            && self.mode_clock + lead >= self.mode0_target_cycles)
            || (self.mode == MODE_VBLANK
                && self.ly == 153
                && self.mode_clock + lead >= MODE1_CYCLES)
    }

    /// Returns `true` if OAM is accessible for CPU reads (backwards-compatible helper).
    pub fn oam_accessible(&self) -> bool {
        // Backwards-compatible helper (historically used for both reads and writes).
        self.oam_read_accessible()
    }

    fn oam_accessible_internal(&self, is_read: bool) -> bool {
        if self.mode == MODE_TRANSFER {
            return false;
        }

        if self.mode == MODE_OAM {
            // DMG LCD-enable quirk (mooneye lcdon_write_timing-GS): during the
            // final few cycles of the first mode-2 periods after enabling the
            // PPU, OAM writes can slip through even though reads remain blocked.
            if !self.cgb()
                && !is_read
                && self.mode_clock >= MODE2_CYCLES.saturating_sub(4)
                && (self.dmg_startup_stage == Some(3) || self.dmg_post_startup_line2)
            {
                return true;
            }
            return false;
        }

        let mut allow = true;
        if !self.cgb()
            && let Some(stage) = self.dmg_startup_stage
        {
            // DMG LCD-enable quirk: OAM reads become blocked slightly earlier
            // than writes around the LY transition ticks (mooneye lcdon_timing-GS
            // vs lcdon_write_timing-GS).
            allow = match stage {
                0 => true,
                1 | 3 | 4 => false,
                2 => {
                    if is_read {
                        self.dmg_startup_cycle
                            .is_none_or(|cycle| cycle < DMG_STAGE2_LY1_TICK)
                    } else {
                        true
                    }
                }
                5 if is_read => self
                    .dmg_startup_cycle
                    .is_none_or(|cycle| cycle < DMG_STAGE5_LY2_TICK),
                _ => true,
            };
            #[cfg(feature = "ppu-trace")]
            if stage <= 5 {
                ppu_trace!(
                    "oam stage={} cycle={:?} is_read={} allow={}",
                    stage,
                    self.dmg_startup_cycle,
                    is_read,
                    allow
                );
            }
        }
        allow
    }

    fn oam_bug_current_row(&self) -> Option<usize> {
        if self.cgb() {
            return None;
        }
        if self.mode != MODE_OAM {
            return None;
        }
        // MODE2_CYCLES == 80 T-cycles == 20 M-cycles; one OAM row per M-cycle.
        if self.mode_clock >= MODE2_CYCLES {
            return None;
        }
        // Corruption is tied to the OAM row currently being scanned.
        // We intentionally model rows 1..=19 (8..=152 bytes). The final
        // mode-2 machine cycle does not perform a usable row access.
        let row = (self.mode_clock / 4) as usize + 1;
        if row > 19 {
            return None;
        }
        Some(row)
    }

    #[inline]
    fn oam_bug_current_accessed_oam_row(&self) -> Option<usize> {
        if self.cgb() {
            return None;
        }
        if self.mode != MODE_OAM {
            return None;
        }
        if self.mode_clock >= MODE2_CYCLES {
            return None;
        }

        // Approximation: during mode 2 (80 T-cycles), the PPU iterates over 40
        // OAM entries with a 2 T-cycle cadence.
        let oam_index = (self.mode_clock / 2) as usize; // 0..=39
        let accessed_oam_row = (oam_index & !1) * 4 + 8;
        if accessed_oam_row >= OAM_SIZE {
            return None;
        }
        Some(accessed_oam_row)
    }

    // Adapted from SameBoy v1.0.2, Core/memory.c (bitwise_glitch family).
    // Copyright (c) 2015-2025 Lior Halphon. MIT (Expat).
    #[inline]
    fn oam_bug_bitwise_glitch(a: u16, b: u16, c: u16) -> u16 {
        ((a ^ c) & (b ^ c)) ^ c
    }

    #[inline]
    fn oam_bug_bitwise_glitch_read(a: u16, b: u16, c: u16) -> u16 {
        b | (a & c)
    }

    #[inline]
    fn oam_bug_bitwise_glitch_read_secondary(a: u16, b: u16, c: u16, d: u16) -> u16 {
        (b & (a | c | d)) | (a & c & d)
    }

    #[inline]
    fn oam_bug_bitwise_glitch_tertiary_read_1(a: u16, b: u16, c: u16, d: u16, e: u16) -> u16 {
        c | (a & b & d & e)
    }

    #[inline]
    fn oam_bug_bitwise_glitch_tertiary_read_2(a: u16, b: u16, c: u16, d: u16, e: u16) -> u16 {
        (c & (a | b | d | e)) | (a & b & d & e)
    }

    #[inline]
    fn oam_bug_bitwise_glitch_tertiary_read_3(a: u16, b: u16, c: u16, d: u16, e: u16) -> u16 {
        (c & (a | b | d | e)) | (b & d & e)
    }

    #[inline]
    fn oam_bug_bitwise_glitch_quaternary_read_dmg(vals: [u16; 8]) -> u16 {
        // Quaternary glitch read model for DMG.
        // Some DMG instances are non-deterministic here; we follow a
        // deterministic branch for repeatability.
        let [a, b, c, d, e, f, g, h] = vals;
        let _ = a;
        (e & (h | g | ((!d) & f) | c | b)) | (c & g & h)
    }

    #[inline]
    fn oam_get_word(&self, word_index: usize) -> u16 {
        let b0 = self.oam[word_index * 2] as u16;
        let b1 = self.oam[word_index * 2 + 1] as u16;
        b0 | (b1 << 8)
    }

    #[inline]
    fn oam_set_word(&mut self, word_index: usize, value: u16) {
        self.oam[word_index * 2] = (value & 0x00FF) as u8;
        self.oam[word_index * 2 + 1] = (value >> 8) as u8;
    }

    fn oam_bug_apply_corruption(
        &mut self,
        row: usize,
        word_in_row: usize,
        glitch: fn(u16, u16, u16) -> u16,
    ) {
        if row == 0 {
            return;
        }
        debug_assert!(word_in_row < 4);

        let base = row * 4;
        let prev = (row - 1) * 4;
        let target = base + word_in_row;
        let prev_same = prev + word_in_row;
        let prev_plus2 = prev + ((word_in_row + 2) & 3);

        let a = self.oam_get_word(target);
        let b = self.oam_get_word(prev_same);
        let c = self.oam_get_word(prev_plus2);
        let new_val = glitch(a, b, c);

        let prev_words = [
            self.oam_get_word(prev),
            self.oam_get_word(prev + 1),
            self.oam_get_word(prev + 2),
            self.oam_get_word(prev + 3),
        ];
        for (i, &word) in prev_words.iter().enumerate() {
            self.oam_set_word(base + i, word);
        }
        self.oam_set_word(target, new_val);
    }

    fn oam_bug_apply_write_corruption(&mut self, row: usize, word_in_row: usize) {
        self.oam_bug_apply_corruption(row, word_in_row, |a, b, c| ((a ^ c) & (b ^ c)) ^ c);
    }

    fn oam_bug_apply_read_corruption(&mut self, row: usize, word_in_row: usize) {
        self.oam_bug_apply_corruption(row, word_in_row, |a, b, c| b | (a & c));
    }

    fn oam_bug_apply_read_during_incdec(&mut self, row: usize, word_in_row: usize) {
        // First stage is suppressed for first four rows and the last row.
        if (4..=18).contains(&row) {
            let base = row * 4;
            let prev = (row - 1) * 4;
            let prev2 = (row - 2) * 4;

            let a = self.oam_get_word(prev2);
            let b = self.oam_get_word(prev);
            let c = self.oam_get_word(base);
            let d = self.oam_get_word(prev + 2);
            let new_prev0 = (b & (a | c | d)) | (a & c & d);

            self.oam_set_word(prev, new_prev0);

            let row_words = [
                self.oam_get_word(prev),
                self.oam_get_word(prev + 1),
                self.oam_get_word(prev + 2),
                self.oam_get_word(prev + 3),
            ];

            for (i, &word) in row_words.iter().enumerate() {
                self.oam_set_word(base + i, word);
                self.oam_set_word(prev2 + i, word);
            }
        }

        // Second stage is always a normal read corruption.
        self.oam_bug_apply_read_corruption(row, word_in_row);
    }

    /// Apply the DMG OAM corruption bug if the PPU is currently in mode 2.
    pub(crate) fn oam_bug_access(&mut self, addr: u16, access: OamBugAccess) {
        let trace = oam_bug_trace_enabled() && !matches!(access, OamBugAccess::Write);
        if trace {
            core_trace!(
                target: "vibe_emu_core::oambug",
                "trigger addr={:04X} access={:?} ppu_mode={} mode_clock={}",
                addr,
                access,
                self.mode,
                self.mode_clock
            );
        }
        // Most corruption depends only on the currently scanned OAM row (and
        // not on the CPU's OAM address).
        if matches!(access, OamBugAccess::Read | OamBugAccess::Write) {
            let Some(accessed_oam_row) = self.oam_bug_current_accessed_oam_row() else {
                if trace {
                    core_trace!(target: "vibe_emu_core::oambug", "-> no accessed_oam_row (ignored)");
                }
                return;
            };
            if accessed_oam_row < 8 {
                if trace {
                    core_trace!(
                        target: "vibe_emu_core::oambug",
                        "-> accessed_oam_row={accessed_oam_row} (<8, ignored)"
                    );
                }
                return;
            }
            if trace {
                core_trace!(
                    target: "vibe_emu_core::oambug",
                    "-> accessed_oam_row={accessed_oam_row}"
                );
            }
            match access {
                OamBugAccess::Read => self.oam_bug_trigger_read(accessed_oam_row),
                OamBugAccess::Write => self.oam_bug_trigger_write(accessed_oam_row),
                OamBugAccess::ReadDuringIncDec => unreachable!(),
            }
            return;
        }

        let Some(row) = self.oam_bug_current_row() else {
            if trace {
                core_trace!(target: "vibe_emu_core::oambug", "-> no current_row (ignored)");
            }
            return;
        };
        let word_in_row = ((addr & 0x0006) >> 1) as usize;
        if trace {
            core_trace!(target: "vibe_emu_core::oambug", "-> row={row} word_in_row={word_in_row}");
        }
        match access {
            OamBugAccess::ReadDuringIncDec => {
                self.oam_bug_apply_read_during_incdec(row, word_in_row)
            }
            OamBugAccess::Read | OamBugAccess::Write => unreachable!(),
        }
    }

    // Adapted from SameBoy v1.0.2, Core/memory.c (GB_trigger_oam_bug).
    // Copyright (c) 2015-2025 Lior Halphon. MIT (Expat).
    fn oam_bug_trigger_write(&mut self, accessed_oam_row: usize) {
        // Trigger write corruption for the common DMG path.
        // accessed_oam_row is a byte offset within OAM and must be >= 8.
        let word_index = accessed_oam_row / 2;
        if word_index < 4 {
            return;
        }

        let a = self.oam_get_word(word_index);
        let b = self.oam_get_word(word_index - 4);
        let c = self.oam_get_word(word_index - 2);
        let new_val = Self::oam_bug_bitwise_glitch(a, b, c);

        self.oam_set_word(word_index, new_val);

        if accessed_oam_row >= 8 {
            for i in 2..8 {
                let dst = accessed_oam_row + i;
                let src = accessed_oam_row - 8 + i;
                if dst < OAM_SIZE && src < OAM_SIZE {
                    self.oam[dst] = self.oam[src];
                }
            }
        }
    }

    // Adapted from SameBoy v1.0.2, Core/memory.c (GB_trigger_oam_bug_read and its row corruption helpers).
    // Copyright (c) 2015-2025 Lior Halphon. MIT (Expat).
    fn oam_bug_trigger_read(&mut self, accessed_oam_row: usize) {
        // Trigger read corruption for the common DMG path, including the
        // secondary corruption case.
        let word_index = accessed_oam_row / 2;
        if word_index < 4 {
            return;
        }

        if (accessed_oam_row & 0x18) == 0x10 {
            // Secondary read corruption.
            if word_index >= 8 {
                let a = self.oam_get_word(word_index - 8);
                let b = self.oam_get_word(word_index - 4);
                let c = self.oam_get_word(word_index);
                let d = self.oam_get_word(word_index - 2);
                let new_val = Self::oam_bug_bitwise_glitch_read_secondary(a, b, c, d);
                self.oam_set_word(word_index - 4, new_val);

                // Copy row-1 into row-2.
                if accessed_oam_row >= 0x10 {
                    for i in 0..8 {
                        let dst = accessed_oam_row - 0x10 + i;
                        let src = accessed_oam_row - 0x08 + i;
                        if dst < OAM_SIZE && src < OAM_SIZE {
                            self.oam[dst] = self.oam[src];
                        }
                    }
                }
            }
        } else if (accessed_oam_row & 0x18) == 0x00 {
            // Special cases for accessed rows 0x20/0x40/0x60/... (very revision
            // and instance specific). We implement the common DMG-like path.
            if accessed_oam_row < 0x98 {
                match accessed_oam_row {
                    0x20 => {
                        self.oam_bug_tertiary_read_corruption(
                            accessed_oam_row,
                            Self::oam_bug_bitwise_glitch_tertiary_read_2,
                        );
                    }
                    0x40 => {
                        self.oam_bug_quaternary_read_corruption_dmg(accessed_oam_row);
                    }
                    0x60 => {
                        self.oam_bug_tertiary_read_corruption(
                            accessed_oam_row,
                            Self::oam_bug_bitwise_glitch_tertiary_read_3,
                        );
                    }
                    _ => {
                        self.oam_bug_tertiary_read_corruption(
                            accessed_oam_row,
                            Self::oam_bug_bitwise_glitch_tertiary_read_1,
                        );
                    }
                }
            }
        } else {
            // Default read corruption.
            let a = self.oam_get_word(word_index);
            let b = self.oam_get_word(word_index - 4);
            let c = self.oam_get_word(word_index - 2);
            let new_val = Self::oam_bug_bitwise_glitch_read(a, b, c);
            self.oam_set_word(word_index - 4, new_val);
            self.oam_set_word(word_index, new_val);
        }

        // Copy the previous row into the accessed row.
        if accessed_oam_row >= 8 {
            for i in 0..8 {
                let dst = accessed_oam_row + i;
                let src = accessed_oam_row - 8 + i;
                if dst < OAM_SIZE && src < OAM_SIZE {
                    self.oam[dst] = self.oam[src];
                }
            }
        }

        // On DMG, for accessed row 0x80, the copied row is also mirrored into
        // the first 8 bytes.
        if accessed_oam_row == 0x80 {
            for i in 0..8 {
                self.oam[i] = self.oam[accessed_oam_row + i];
            }
        }
    }

    fn oam_bug_copy_row_to_two_predecessors(&mut self, accessed_oam_row: usize) {
        for i in 0..8 {
            let src = accessed_oam_row - 0x08 + i;
            let dst1 = accessed_oam_row - 0x10 + i;
            let dst2 = accessed_oam_row - 0x20 + i;
            if src < OAM_SIZE {
                if dst1 < OAM_SIZE {
                    self.oam[dst1] = self.oam[src];
                }
                if dst2 < OAM_SIZE {
                    self.oam[dst2] = self.oam[src];
                }
            }
        }
    }

    fn oam_bug_tertiary_read_corruption(
        &mut self,
        accessed_oam_row: usize,
        bitwise_op: fn(u16, u16, u16, u16, u16) -> u16,
    ) {
        if accessed_oam_row >= 0x98 {
            return;
        }
        let base = accessed_oam_row / 2;
        if base < 16 {
            return;
        }

        let new_val = bitwise_op(
            self.oam_get_word(base),
            self.oam_get_word(base - 2),
            self.oam_get_word(base - 4),
            self.oam_get_word(base - 8),
            self.oam_get_word(base - 16),
        );
        self.oam_set_word(base - 4, new_val);

        self.oam_bug_copy_row_to_two_predecessors(accessed_oam_row);
    }

    fn oam_bug_quaternary_read_corruption_dmg(&mut self, accessed_oam_row: usize) {
        if accessed_oam_row >= 0x98 {
            return;
        }
        let base = accessed_oam_row / 2;
        if base < 16 {
            return;
        }

        let new_val = Self::oam_bug_bitwise_glitch_quaternary_read_dmg([
            self.oam_get_word(0),
            self.oam_get_word(base),
            self.oam_get_word(base - 2),
            self.oam_get_word(base - 3),
            self.oam_get_word(base - 4),
            self.oam_get_word(base - 7),
            self.oam_get_word(base - 8),
            self.oam_get_word(base - 16),
        ]);
        self.oam_set_word(base - 4, new_val);

        self.oam_bug_copy_row_to_two_predecessors(accessed_oam_row);
    }

    /// Returns `true` if VRAM is accessible for a normal-speed CPU read.
    pub fn vram_read_accessible(&self) -> bool {
        self.vram_read_accessible_at_speed(false)
    }

    pub(crate) fn vram_read_accessible_at_speed(&self, double_speed: bool) -> bool {
        if !self.cgb() && self.mode == MODE_OAM && self.mode_clock >= MODE2_CYCLES - 2 {
            return false;
        }
        if !double_speed && self.mode == MODE_TRANSFER {
            // The normal-speed read strobe overlaps the last transfer dot.
            if self.mode_clock + 1 >= self.mode3_target_cycles {
                return true;
            }
        }
        self.vram_accessible_internal(true)
    }

    /// Returns `true` if VRAM is accessible for CPU writes in the current PPU mode.
    pub fn vram_write_accessible(&self) -> bool {
        // At normal speed the write strobe reaches VRAM after the fetcher
        // releases it on the final transfer dot.
        if !self.cgb_double_speed
            && self.mode == MODE_TRANSFER
            && self.mode_clock + 1 >= self.mode3_target_cycles
        {
            return true;
        }
        self.vram_accessible_internal(false)
    }

    /// Returns `true` if VRAM is accessible for CPU reads (backwards-compatible helper).
    pub fn vram_accessible(&self) -> bool {
        // Backwards-compatible helper (historically used for both reads and writes).
        self.vram_read_accessible()
    }

    fn vram_accessible_internal(&self, is_read: bool) -> bool {
        // At normal speed the CGB's VRAM lock follows the mode transition.
        // A CPU access aligned with dot zero can still reach the bus.
        if self.cgb()
            && !self.cgb_double_speed
            && self.mode == MODE_TRANSFER
            && self.mode_clock == 0
        {
            return true;
        }
        if self.switched_lcd_double_speed() {
            if self.mode == MODE_OAM && self.mode_clock + 1 >= MODE2_CYCLES {
                return false;
            }
            if self.mode == MODE_TRANSFER && self.mode_clock + 1 >= self.mode3_target_cycles {
                return true;
            }
        }
        if self.mode == MODE_TRANSFER {
            #[cfg(feature = "ppu-trace")]
            {
                if let Some(stage) = self.dmg_startup_stage {
                    if stage <= 5 {
                        ppu_trace!(
                            "vram blocked by mode stage={} cycle={:?} mode_clock={}",
                            stage,
                            self.dmg_startup_cycle,
                            self.mode_clock
                        );
                    }
                } else {
                    ppu_trace!(
                        "vram blocked by mode stage=<none> cycle={:?} mode_clock={}",
                        self.dmg_startup_cycle,
                        self.mode_clock
                    );
                }
            }
            return false;
        }

        // DMG LCD-enable quirk (mooneye lcdon_timing-GS): on the first two mode-2
        // periods after enabling the PPU, VRAM becomes inaccessible a few cycles
        // before STAT reports the transition to mode 3.
        if is_read
            && !self.cgb()
            && self.mode == MODE_OAM
            && self.mode_clock >= MODE2_CYCLES.saturating_sub(4)
            && (self.dmg_startup_stage == Some(3) || self.dmg_post_startup_line2)
        {
            return false;
        }

        let mut allow = true;
        if !self.cgb()
            && let Some(stage) = self.dmg_startup_stage
        {
            allow = match stage {
                0 | 2 => true,
                1 | 4 => false,
                3 => true,
                5 => true,
                _ => true,
            };
            #[cfg(feature = "ppu-trace")]
            {
                ppu_trace!(
                    "vram stage={:?} cycle={:?} mode={} mode_clock={} allow={}",
                    self.dmg_startup_stage,
                    self.dmg_startup_cycle,
                    self.mode,
                    self.mode_clock,
                    allow
                );
            }
        }
        allow
    }

    pub(crate) fn debug_startup_snapshot(&self) -> (Option<usize>, Option<u16>, u8, u16) {
        (
            self.dmg_startup_stage,
            self.dmg_startup_cycle,
            self.mode,
            self.mode_clock,
        )
    }

    pub(crate) fn read_ly(&self, double_speed: bool) -> u8 {
        // CPU-visible LY leads the internal scanline transition. Keep the
        // physical line 153 intact: the readable value resets early, with
        // revision/speed-dependent timing verified by AGE's ly ROMs.
        let mut ly = self.ly;
        let cgb = self.cgb();
        let switched_double_speed = double_speed && !self.cgb_lcd_started_double_speed;
        let ahead = if cgb {
            2 + u16::from(switched_double_speed)
        } else {
            4
        };
        // The CGB counter can briefly drive the intersection of the old
        // and new line numbers. The counter keeps ticking during VBlank.
        let glitch_lead = if (double_speed && self.cgb_lcd_started_double_speed)
            || (!double_speed
                && matches!(self.cgb_revision(), CgbRevision::RevD | CgbRevision::RevE))
        {
            3
        } else {
            4
        };
        if self.mode == MODE_VBLANK && self.lcdc & 0x80 != 0 {
            let phase = self.mode_clock + ahead;
            if ly < 153 {
                if phase >= MODE1_CYCLES {
                    ly += 1;
                } else if cgb && self.mode_clock + glitch_lead >= MODE1_CYCLES {
                    ly &= ly + 1;
                }
            } else if ly == 153 {
                let reset_at = if double_speed {
                    if cgb && switched_double_speed { 5 } else { 6 }
                } else if cgb
                    && matches!(self.cgb_revision(), CgbRevision::RevD | CgbRevision::RevE)
                {
                    5
                } else {
                    4
                };
                if phase >= reset_at {
                    ly = 0;
                }
            }
        }
        if self.lcdc & 0x80 != 0
            && self.lcdc & 0x01 != 0
            && self.mode == MODE_HBLANK
            && self.dmg_startup_cycle.is_none()
            && !self.cgb_lcd_startup
        {
            if self.mode_clock + ahead >= self.dmg_hblank_ly_advance_cycle() {
                ly = self.next_visible_ly();
            } else if cgb {
                // During the counter transition both old and new LY bits
                // drive the read bus. AGE lcd-align-ly samples this window.
                if self.mode_clock + glitch_lead >= self.dmg_hblank_ly_advance_cycle() {
                    ly &= self.next_visible_ly();
                }
            }
        }
        ly
    }

    pub(crate) fn read_stat(&self, double_speed: bool) -> u8 {
        // Double-speed reads observe the mode transition without the
        // normal-speed mode-bit latch delay. Mode 0 is visible on the last
        // transfer dot to a normal-speed read. Switching a running LCD
        // to double speed retains that origin; starting the LCD in double
        // speed uses the following dot (AGE stat-mode and spsw-mode0).
        let mut coincide = self.lyc_eq_ly;
        let scan_lead = if self.cgb() && !self.cgb_lcd_started_double_speed {
            1 + u16::from(double_speed)
        } else {
            0
        };
        let mut mode = if double_speed || scan_lead != 0 {
            self.mode
        } else {
            self.stat_mode
        };
        if self.mode == MODE_OAM && self.mode_clock + scan_lead >= MODE2_CYCLES {
            mode = MODE_TRANSFER;
        }
        if self.mode == MODE_TRANSFER
            && self.mode_clock + u16::from(!double_speed || !self.cgb_lcd_started_double_speed)
                >= self.mode3_target_cycles
        {
            mode = MODE_HBLANK;
        }
        if scan_lead != 0 && !self.cgb_lcd_startup && self.mode == MODE_HBLANK && self.lcd_enabled()
        {
            // The CPU read strobe can see the next scanline before the PPU's
            // internal mode counter rolls over. At VBlank the old LYC drops
            // during the counter transition before STAT begins reporting mode 1.
            let left = self.mode0_target_cycles.saturating_sub(self.mode_clock);
            if double_speed && self.ly == 143 && left <= 4 {
                coincide = false;
            }
            if left <= scan_lead - u16::from(self.ly == 143) {
                mode = if self.ly == 143 {
                    MODE_VBLANK
                } else {
                    MODE_OAM
                };
                coincide = self.next_visible_ly() == self.lyc;
            }
        }
        // The CPU samples the comparator separately from the interrupt
        // line. At normal speed the old match disappears before a new
        // line can assert it. At double speed the next result is visible
        // at the interrupt edge, including the second comparison on LY 153.
        if self.cgb() && self.lcd_enabled() {
            if double_speed && self.mode == MODE_VBLANK {
                let lead = self.lyc_irq_lead();
                if self.ly < 153 && self.mode_clock + lead >= MODE1_CYCLES {
                    coincide = self.ly + 1 == self.lyc;
                } else if self.ly == 153 && self.mode_clock + lead >= 8 {
                    coincide = self.lyc == 0;
                }
            } else if !double_speed
                && !matches!(self.cgb_revision(), CgbRevision::RevD | CgbRevision::RevE)
            {
                // Before revision D the normal-speed STAT read latch clears
                // while neither LY drives the comparator. D/E hold the
                // preceding result, as measured by Wilbert Pol's LY/LYC ROMs.
                let between_lines = self.mode == MODE_HBLANK
                    && !self.cgb_lcd_startup
                    && self.mode_clock + 2 >= self.mode0_target_cycles;
                let between_vblank_lines = self.mode == MODE_VBLANK
                    && self.ly < 153
                    && self.mode_clock + 2 >= MODE1_CYCLES;
                let ly153_reset =
                    self.mode == MODE_VBLANK && self.ly == 153 && (6..8).contains(&self.mode_clock);
                if between_lines || between_vblank_lines || ly153_reset {
                    coincide = false;
                }
            }
        }
        // DMG and CGB B/C briefly report mode 0 at the end of VBlank.
        // E and double-speed reads proceed directly to mode 2.
        if (!self.cgb() || !matches!(self.cgb_revision(), CgbRevision::RevD | CgbRevision::RevE))
            && !double_speed
            && self.mode == MODE_VBLANK
            && self.ly == 153
            && self.mode_clock >= MODE1_CYCLES - 2
        {
            mode = MODE_HBLANK;
        }
        if scan_lead != 0
            && self.mode == MODE_VBLANK
            && self.ly == 153
            && self.mode_clock + scan_lead >= MODE1_CYCLES
        {
            mode = MODE_OAM;
        }
        (self.stat & 0x78) | 0x80 | mode | if coincide { 0x04 } else { 0 }
    }

    /// Inspect palette data without advancing the auto-increment index.
    pub(crate) fn peek_palette_data(&self, addr: u16) -> u8 {
        if !self.cgb() || self.dmg_compat {
            return 0xFF;
        }
        match addr {
            0xFF69 => self.bgpd[Self::palette_ram_index(self.bgpi)],
            0xFF6B => self.obpd[Self::palette_ram_index(self.obpi)],
            _ => 0xFF,
        }
    }

    /// Read a PPU register at `addr`.
    pub fn read_reg(&mut self, addr: u16) -> u8 {
        if self.dmg_compat && matches!(addr, 0xFF69 | 0xFF6B) {
            return 0xFF;
        }
        let value = match addr {
            0xFF40 => self.lcdc,
            0xFF41 => self.read_stat(false),
            0xFF42 => self.scy,
            0xFF43 => self.scx,
            0xFF44 => self.read_ly(false),
            0xFF45 => self.lyc,
            0xFF46 => self.dma,
            0xFF47 => self.bgp,
            0xFF48 => self.obp0,
            0xFF49 => self.obp1,
            0xFF4A => self.wy,
            0xFF4B => self.wx,
            0xFF68 => {
                if self.cgb() {
                    self.bgpi | 0x40
                } else {
                    0xFF
                }
            }
            0xFF69 => {
                if self.cgb() && !self.palette_bus_blocked() {
                    self.bgpd[Self::palette_ram_index(self.bgpi)]
                } else {
                    0xFF
                }
            }
            0xFF6A => {
                if self.cgb() {
                    self.obpi | 0x40
                } else {
                    0xFF
                }
            }
            0xFF6B => {
                if self.cgb() && !self.palette_bus_blocked() {
                    self.obpd[Self::palette_ram_index(self.obpi)]
                } else {
                    0xFF
                }
            }
            0xFF6C if self.cgb() => self.opri | 0xFE,
            _ => 0xFF,
        };

        #[cfg(feature = "ppu-trace")]
        if !self.cgb() && (self.dmg_startup_cycle.is_some() || self.ly < 5) {
            match addr {
                0xFF41 | 0xFF44 => {
                    ppu_trace!(
                        "DMG read {:04X} -> {:02X} (ly={} mode={} mode_clock={} dmg_cycle={:?})",
                        addr,
                        value,
                        self.ly,
                        self.mode,
                        self.mode_clock,
                        self.dmg_startup_cycle
                    );
                }
                _ => {}
            }
        }

        value
    }

    /// Write a PPU register at `addr`.
    pub fn write_reg(&mut self, addr: u16, val: u8) {
        self.write_reg_with_boot_access(addr, val, false);
    }

    pub(crate) fn write_reg_with_boot_access(&mut self, addr: u16, val: u8, boot_mapped: bool) {
        // Compatibility-mode software cannot overwrite the color palettes
        // selected by the CGB boot ROM, even while the LCD is disabled.
        if self.dmg_compat && !boot_mapped && matches!(addr, 0xFF69 | 0xFF6B) {
            return;
        }
        match addr {
            0xFF40 => {
                let old_lcdc = self.lcdc;
                let was_on = old_lcdc & 0x80 != 0;
                if self.mode == MODE_TRANSFER
                    && self.ly < SCREEN_HEIGHT as u8
                    && was_on
                    && self.mode_clock <= self.mode3_target_cycles
                {
                    let changing_obj =
                        !self.cgb() && self.sprite_count != 0 && (old_lcdc ^ val) & 2 != 0;
                    let stalls = |ppu: &Self| {
                        ppu.sprite_stall_dots(
                            ppu.scx,
                            ppu.mode3_lcdc_base,
                            &ppu.mode3_lcdc_events[..ppu.mode3_lcdc_event_count],
                        )
                    };
                    let before = if changing_obj { stalls(self).0 } else { 0 };
                    self.record_mode3_lcdc_event(self.mode3_render_clock(), val);
                    if changing_obj {
                        let (after, trailing) = stalls(self);
                        self.mode3_trailing_sprite_dots = trailing;
                        self.mode3_target_cycles = self.mode3_target_cycles + after - before;
                        self.mode0_target_cycles = self.mode0_target_cycles + before - after;
                    }
                }

                if (old_lcdc ^ val) & 4 != 0 {
                    self.mode3_obj_size_stable = false;
                }
                // WX=166 can leave a window request pending between lines.
                // Re-enabling a pending request clocks the window row counter,
                // before the fetcher's separate advance at the start of mode 3.
                if !self.cgb()
                    && self.dmg_window_start_pending
                    && was_on
                    && old_lcdc & 0x20 == 0
                    && val & 0x20 != 0
                    && (self.mode != MODE_TRANSFER || self.mode_clock <= 3)
                {
                    self.win_line_counter = self.win_line_counter.wrapping_add(1);
                }
                self.lcdc = val;
                self.schedule_window_y_check();
                if (old_lcdc ^ val) & 0x20 != 0 {
                    self.update_window_restart(Some(val & 0x20 != 0));
                }
                // DMG: clearing OBJ enable during an active object fetch aborts
                // that fetch; the object is skipped for this line.
                if !self.cgb()
                    && self.mode == MODE_TRANSFER
                    && (old_lcdc & 0x02) != 0
                    && (self.lcdc & 0x02) == 0
                    && self.mode3_obj_fetch_active
                {
                    self.dmg_abort_mode3_object_fetch();
                }
                if was_on && self.lcdc & 0x80 == 0 {
                    // LCD disable ends the skipped-boot timing hold on both
                    // models. A subsequent enable starts a fresh LCD clock,
                    // even if the game turns it off immediately after boot.
                    self.clock_hold_cycles = 0;
                    // The late-line-153 flag also applies to skipped DMG boot.
                    // Retaining it ends the restarted LCD's VBlank at line 144.
                    self.cgb_line153_ly0_triggered = false;
                    if self.cgb() {
                        self.cgb_lcd_started_double_speed = false;
                    }
                    self.framebuffer.fill(0xFFFFFF);
                    self.lcd_startup_blank = false;
                    self.dmg_final_bg_color = None;
                    self.mode2_scy_write = None;
                    self.dmg_lcd_restarted = false;
                    self.set_mode(MODE_HBLANK);
                    self.mode_clock = 0;
                    self.mode3_target_cycles = MODE3_CYCLES;
                    self.mode0_target_cycles = MODE0_CYCLES;
                    self.lcd_off_frame_cycle_accum = 0;
                    self.win_line_counter = 0;
                    self.dmg_window_start_pending = false;
                    self.wy_matched = false;
                    self.cgb_lcd_startup = false;
                    self.ly = 0;
                    self.ly_for_comparison = 0;
                    ppu_trace!("LCD disabled");
                    #[cfg(feature = "ppu-trace")]
                    {
                        self.debug_lcd_enable_timer = None;
                    }
                    self.dmg_startup_cycle = None;
                    self.dmg_startup_stage = None;
                    self.dmg_post_startup_line2 = false;
                    self.dmg_prev_line_window_active = false;
                    self.dmg_prev2_line_window_active = false;
                }
                if !was_on && self.lcdc & 0x80 != 0 {
                    self.dmg_lcd_restarted = self.is_dmg_mode();
                    self.framebuffer.fill(0xFFFFFF);
                    self.lcd_startup_blank = true;
                    ppu_trace!(
                        "LCD enabled: mode={} ly={} mode_clock={}",
                        self.mode,
                        self.ly,
                        self.mode_clock
                    );
                    self.lcd_off_frame_cycle_accum = 0;
                    #[cfg(feature = "ppu-trace")]
                    {
                        self.debug_lcd_enable_timer = Some(0);
                        self.debug_prev_mode = self.mode;
                    }
                    self.dmg_startup_cycle = None;
                    self.dmg_startup_stage = None;
                    self.dmg_post_startup_line2 = false;
                    // LCD enable begins an 80-dot mode-0 interval without
                    // scanning OAM, followed by the first pixel transfer.
                    self.cgb_lcd_startup = true;
                    self.set_mode(MODE_HBLANK);
                    self.mode_clock = 0;
                    self.mode0_target_cycles = MODE2_CYCLES;
                    self.sprite_count = 0;
                }
                if self.lcdc & 0x80 != 0 {
                    self.update_lyc_compare();
                }
                if self.should_trace_lcd_reg_write() {
                    eprintln!(
                        "LCDWR frame={} ly={} mode={} mode_clock={} reg=FF40 old={:02X} new={:02X} scx={} wx={} wy={}",
                        self.frame_counter,
                        self.ly,
                        self.mode,
                        self.mode_clock,
                        old_lcdc,
                        self.lcdc,
                        self.scx,
                        self.wx,
                        self.wy
                    );
                }
            }
            0xFF41 => {
                self.stat = (self.stat & 0x07) | (val & 0xF8);
                self.stat_irq_dirty = true;
            }
            0xFF42 => {
                let old = self.scy;
                if self.is_dmg_mode()
                    && self.mode == MODE_OAM
                    && self.mode_clock >= MODE2_CYCLES - 2
                    && self.mode3_render_offset() < 0
                {
                    self.mode2_scy_write = Some((old, val));
                }
                if self.should_record_mode3_reg_event() {
                    let dot = self.mode_clock
                        + if self.switched_lcd_double_speed() {
                            1
                        } else {
                            self.cgb_register_phase()
                        };
                    Self::record_register_write(
                        &mut self.mode3_scy_events,
                        &mut self.mode3_scy_event_count,
                        dot,
                        val,
                    );
                }
                self.scy = val;
                if self.should_trace_lcd_reg_write() {
                    eprintln!(
                        "LCDWR frame={} ly={} mode={} mode_clock={} reg=FF42 old={:02X} new={:02X} scx={} wx={} wy={} lcdc={:02X}",
                        self.frame_counter,
                        self.ly,
                        self.mode,
                        self.mode_clock,
                        old,
                        self.scy,
                        self.scx,
                        self.wx,
                        self.wy,
                        self.lcdc
                    );
                }
            }
            0xFF43 => {
                // SCX is sampled by the fetcher; writing the current value does
                // not restart it or change the pixel coordinates. In particular,
                // repeated scroll writes must not turn a static sprite-heavy
                // scanline into a different background fetch schedule.
                if self.scx != val && self.should_record_mode3_reg_event() {
                    // During startup, the fine SCX comparator is still
                    // running. Moving its target behind the current phase
                    // holds the LCD until the three-bit counter wraps.
                    if (self.scx ^ val) & 7 != 0 {
                        // LCD startup skips the first DMG fetcher dot.
                        let first_pop =
                            4 - u16::from(!self.cgb() && self.lcd_startup_blank && self.ly == 0);
                        let compare_dot =
                            self.mode_clock + u16::from(self.cgb() && !self.cgb_double_speed);
                        let elapsed = compare_dot.saturating_sub(first_pop);
                        let discard = self.mode3_fine_discard.unwrap_or_else(|| {
                            self.mode3_target_cycles.saturating_sub(
                                MODE3_CYCLES
                                    + self.mode3_window_restart.map_or(0, |(_, n)| n)
                                    + self.sprite_stall_dots(self.scx, self.lcdc, &[]).0,
                            )
                        });
                        if elapsed <= discard + u16::from(!self.cgb()) {
                            let next = elapsed + ((u16::from(val & 7).wrapping_sub(elapsed)) & 7);
                            self.mode3_fine_discard = Some(next);
                            // OBJ fetch waits are relative to the tile phase
                            // established by the initial fine-scroll discard.
                            let old_stalls = self.sprite_stall_dots(self.scx, self.lcdc, &[]).0;
                            let (stalls, trailing) = self.schedule_sprite_fetches(val, self.lcdc);
                            self.mode3_trailing_sprite_dots = trailing;
                            let remaining_line =
                                self.mode3_target_cycles + self.mode0_target_cycles;
                            self.mode3_target_cycles =
                                self.mode3_target_cycles + next + stalls - discard - old_stalls;
                            self.mode0_target_cycles =
                                remaining_line.saturating_sub(self.mode3_target_cycles);
                        }
                    }
                    Self::record_register_write(
                        &mut self.mode3_scx_events,
                        &mut self.mode3_scx_event_count,
                        self.mode_clock,
                        val,
                    );
                }
                if trace_scx_writes_enabled()
                    && trace_frame_window_enabled(self.frame_counter)
                    && trace_scx_write_line_enabled(self.ly)
                    && trace_scx_write_frame_enabled(self.frame_counter)
                {
                    eprintln!(
                        "SCXWR frame={} ly={} mode={} mode_clock={} mode3_target={} old={:02X} new={:02X} wx={} wy={} lcdc={:02X}",
                        self.frame_counter,
                        self.ly,
                        self.mode,
                        self.mode_clock,
                        self.mode3_target_cycles,
                        self.scx,
                        val,
                        self.wx,
                        self.wy,
                        self.lcdc
                    );
                }
                self.scx = val;
            }
            0xFF44 => {}
            0xFF45 => {
                self.lyc = val;
                self.update_lyc_compare();
            }
            0xFF46 => self.dma = val,
            0xFF47 => {
                if self.is_dmg_mode() && self.ly < SCREEN_HEIGHT as u8 && self.lcdc & 0x80 != 0 {
                    let last_lcd_dot = !self.cgb()
                        && self.mode == MODE_HBLANK
                        && self.mode_clock == 0
                        && !self.cgb_lcd_startup;
                    if last_lcd_dot
                        && !self.dmg_hblank_render_pending
                        && let Some(id) = self.dmg_final_bg_color
                    {
                        // The pixel data is latched, but the physical DMG
                        // palette still drives the LCD on the release dot.
                        let palette = self.dmg_bgp_write_sample.sample(self.bgp, val);
                        let color =
                            self.dmg_bg_color_table[usize::from(palette) * 4 + usize::from(id)];
                        let index = (usize::from(self.ly) + 1) * SCREEN_WIDTH - 1;
                        self.framebuffer[index] = color & 0xffffff;
                        if let Some(sgb) = &mut self.sgb {
                            sgb.capture_pixel(index, color);
                        }
                    }
                    // A restored state may still have a deferred HBlank render.
                    if self.mode == MODE_TRANSFER
                        || (last_lcd_dot && self.dmg_hblank_render_pending)
                    {
                        self.record_dmg_bgp_event(self.mode_clock, val);
                    }
                }
                self.bgp = val;
            }
            0xFF48 | 0xFF49 => {
                let is_dmg = !self.cgb();
                let record = self.is_dmg_mode() && self.should_record_mode3_reg_event();
                let (palette, events, count) = if addr == 0xff48 {
                    (
                        &mut self.obp0,
                        &mut self.dmg_obp0_events,
                        &mut self.dmg_obp0_event_count,
                    )
                } else {
                    if record {
                        self.dmg_line_obp1_base.get_or_insert(self.obp1);
                    }
                    (
                        &mut self.obp1,
                        &mut self.dmg_obp1_events,
                        &mut self.dmg_obp1_event_count,
                    )
                };
                if record {
                    if is_dmg {
                        Self::record_register_write(events, count, self.mode_clock, *palette | val);
                    }
                    Self::record_register_write(
                        events,
                        count,
                        self.mode_clock + u16::from(is_dmg),
                        val,
                    );
                }
                *palette = val;
            }
            0xFF4A => {
                let old = self.wy;
                if self.should_record_mode3_reg_event() {
                    Self::record_register_write(
                        &mut self.mode3_wy_events,
                        &mut self.mode3_wy_event_count,
                        self.mode_clock,
                        val,
                    );
                }
                self.wy = val;
                self.schedule_window_y_check();
                self.update_window_restart(None);
                if self.should_trace_lcd_reg_write() {
                    eprintln!(
                        "LCDWR frame={} ly={} mode={} mode_clock={} reg=FF4A old={:02X} new={:02X} scx={} wx={} lcdc={:02X}",
                        self.frame_counter,
                        self.ly,
                        self.mode,
                        self.mode_clock,
                        old,
                        self.wy,
                        self.scx,
                        self.wx,
                        self.lcdc
                    );
                }
            }
            0xFF4B => {
                let old = self.wx;
                if self.should_record_mode3_reg_event() {
                    Self::record_register_write(
                        &mut self.mode3_wx_events,
                        &mut self.mode3_wx_event_count,
                        self.mode_clock,
                        val,
                    );
                }
                self.wx = val;
                self.update_window_restart(None);
                if self.should_trace_lcd_reg_write() {
                    eprintln!(
                        "LCDWR frame={} ly={} mode={} mode_clock={} reg=FF4B old={:02X} new={:02X} scx={} wy={} lcdc={:02X}",
                        self.frame_counter,
                        self.ly,
                        self.mode,
                        self.mode_clock,
                        old,
                        self.wx,
                        self.scx,
                        self.wy,
                        self.lcdc
                    );
                }
            }
            0xFF68 => {
                if self.cgb() {
                    self.bgpi = Self::sanitize_palette_index(val);
                }
            }
            0xFF69 => {
                if self.cgb() {
                    if self.palette_bus_blocked() {
                        // The index counter receives the write strobe even while
                        // the FIFO owns palette RAM and discards the data.
                        Self::step_palette_index(&mut self.bgpi);
                        return;
                    }
                    Self::write_palette_data_port(&mut self.bgpd, &mut self.bgpi, val);
                    self.refresh_cgb_bg_color_table();
                    if self.dmg_compat {
                        self.refresh_dmg_bg_color_table();
                    }
                }
            }
            0xFF6A => {
                if self.cgb() {
                    self.obpi = Self::sanitize_palette_index(val);
                }
            }
            0xFF6B => {
                if self.cgb() {
                    if self.palette_bus_blocked() {
                        // The index counter receives the write strobe even while
                        // the FIFO owns palette RAM and discards the data.
                        Self::step_palette_index(&mut self.obpi);
                        return;
                    }
                    Self::write_palette_data_port(&mut self.obpd, &mut self.obpi, val);
                    self.refresh_cgb_obj_color_table();
                    if self.dmg_compat {
                        self.refresh_dmg_obj_color_table();
                    }
                }
            }
            0xFF6C if self.cgb() => {
                self.opri = val & 0x01;
            }
            _ => {}
        }
    }

    #[inline(always)]
    fn dmg_shade(palette: u8, color_id: u8) -> u8 {
        (palette >> (color_id * 2)) & 0x03
    }

    fn next_visible_ly(&self) -> u8 {
        if self.ly == SCREEN_HEIGHT as u8 + VBLANK_LINES - 1 {
            0
        } else {
            self.ly.wrapping_add(1)
        }
    }

    fn dmg_hblank_ly_advance_cycle(&self) -> u16 {
        self.mode0_target_cycles
    }

    fn lyc_irq_lead(&self) -> u16 {
        if self.switched_lcd_double_speed() {
            1
        } else {
            2
        }
    }

    fn next_vblank_event(&self) -> u16 {
        let target = if self.ly == 153 && !self.cgb_line153_ly0_triggered {
            8
        } else {
            MODE1_CYCLES
        };
        if self.ly == 153 && target == MODE1_CYCLES {
            if self.cgb() {
                if self.mode_clock + 2 < target {
                    return target - 2;
                }
                let release = target - 1 - u16::from(self.switched_lcd_double_speed());
                if self.mode_clock < release {
                    return release;
                }
            }
            if !self.cgb_double_speed {
                return target;
            }
        }
        let lead = if self.cgb_double_speed {
            self.lyc_irq_lead()
        } else if !self.cgb() {
            4
        } else {
            2
        };
        if self.mode_clock < target - lead {
            target - lead
        } else {
            target
        }
    }

    fn next_hblank_event(&self) -> u16 {
        let compare_at = self.mode0_target_cycles.saturating_sub(4);
        let mode2_at = self.mode0_target_cycles.saturating_sub(2);
        if !self.cgb_lcd_startup && self.mode_clock < compare_at {
            compare_at
        } else if !self.cgb_lcd_startup
            && self.switched_lcd_double_speed()
            && self.mode_clock + self.oam_irq_lead() < self.mode0_target_cycles
        {
            self.mode0_target_cycles - self.oam_irq_lead()
        } else if !self.cgb_lcd_startup && self.mode_clock < mode2_at {
            mode2_at
        } else if (self.switched_lcd_double_speed() || !self.cgb())
            && self.mode_clock + 1 < self.mode0_target_cycles
        {
            self.mode0_target_cycles - 1
        } else {
            self.mode0_target_cycles
        }
    }

    fn trace_obj_debug_line(&self, cgb_render: bool) {
        eprintln!(
            "OBJDBG_LINE ly={} scx={} mode={} mode_clock={} mode3_target={} lcdc_base={:02X} lcdc_now={:02X} obj_events={} bgp_events={} bgp_base={:02X} bgp_now={:02X}",
            self.ly,
            self.scx,
            self.mode,
            self.mode_clock,
            self.mode3_target_cycles,
            self.mode3_lcdc_base,
            self.lcdc,
            self.mode3_lcdc_event_count,
            self.dmg_bgp_event_count,
            self.dmg_line_bgp_base,
            self.bgp
        );
        for (i, ev) in self.mode3_lcdc_events[..self.mode3_lcdc_event_count]
            .iter()
            .enumerate()
        {
            eprintln!(
                "  OBJDBG_EVT i={} t={} x={} val={:02X} fetcher_state={} bg_fifo={}",
                i, ev.t, ev.x, ev.val, ev.fetcher_state, ev.bg_fifo
            );
        }
        for (i, ev) in self.dmg_bgp_events[..self.dmg_bgp_event_count]
            .iter()
            .enumerate()
        {
            eprintln!(
                "  OBJDBG_BGP i={} t={} x={} val={:02X}",
                i, ev.t, ev.x, ev.val
            );
        }
        macro_rules! trace_reg_events {
            ($label:literal, $events:expr, $count:expr) => {
                for (i, ev) in $events[..$count].iter().enumerate() {
                    eprintln!(
                        concat!("  ", $label, " i={} t={} val={:02X}"),
                        i, ev.t, ev.val
                    );
                }
            };
        }
        trace_reg_events!(
            "OBJDBG_SCX",
            self.mode3_scx_events,
            self.mode3_scx_event_count
        );
        trace_reg_events!(
            "OBJDBG_SCY",
            self.mode3_scy_events,
            self.mode3_scy_event_count
        );
        trace_reg_events!("OBJDBG_WX", self.mode3_wx_events, self.mode3_wx_event_count);
        trace_reg_events!("OBJDBG_WY", self.mode3_wy_events, self.mode3_wy_event_count);
        if self.mode3_pop_event_count > 0 {
            let visible = self.mode3_pop_events[..self.mode3_pop_event_count]
                .iter()
                .filter(|ev| (0..SCREEN_WIDTH as i16).contains(&ev.position_in_line))
                .count();
            let has_159 = self.mode3_pop_events[..self.mode3_pop_event_count]
                .iter()
                .any(|ev| ev.position_in_line == (SCREEN_WIDTH - 1) as i16);
            eprintln!(
                "  OBJDBG_POP count={} visible={} has_x159={}",
                self.mode3_pop_event_count, visible, has_159
            );
        }
        if !cgb_render {
            let mut runs: Vec<(usize, usize, bool)> = Vec::new();
            let mut start = 0usize;
            let mut cur = self.dmg_line_obj_size_16[0];
            for (x, &v) in self.dmg_line_obj_size_16.iter().enumerate().skip(1) {
                if v != cur {
                    runs.push((start, x.saturating_sub(1), cur));
                    start = x;
                    cur = v;
                }
            }
            runs.push((start, SCREEN_WIDTH - 1, cur));
            for (a, b, v) in runs {
                if b >= 48 {
                    break;
                }
                eprintln!("  OBJDBG_SIZE_RUN x={}..{} size16={}", a, b, v);
            }

            let mut bgp_runs: Vec<(usize, usize, u8)> = Vec::new();
            let mut bgp_start = 0usize;
            let mut bgp_cur = self.dmg_line_bgp_at_pixel[0];
            for (x, &v) in self.dmg_line_bgp_at_pixel.iter().enumerate().skip(1) {
                if v != bgp_cur {
                    bgp_runs.push((bgp_start, x.saturating_sub(1), bgp_cur));
                    bgp_start = x;
                    bgp_cur = v;
                }
            }
            bgp_runs.push((bgp_start, SCREEN_WIDTH - 1, bgp_cur));
            for (a, b, v) in bgp_runs {
                eprintln!("  OBJDBG_BGP_RUN x={}..{} bgp={:02X}", a, b, v);
            }
        }
        for (i, s) in self.line_sprites[..self.sprite_count].iter().enumerate() {
            eprintln!(
                "  OBJDBG_SPR i={} oam={} x={} y={} tile={:02X} flags={:02X} fetched={} obj_valid={} fetch_t_valid={} fetch_t={} obj_row_valid={} obj_row={:04X} obj_lo={:02X} obj_hi={:02X}",
                i,
                s.oam_index,
                s.x,
                s.y,
                s.tile,
                s.flags,
                s.fetched,
                s.obj_data_valid,
                s.fetch_t_valid,
                s.fetch_t,
                s.obj_row_valid,
                s.obj_row_addr,
                s.obj_lo,
                s.obj_hi
            );
        }
    }

    fn render_scanline(&mut self) {
        if self.lcdc & 0x80 == 0 || self.ly as usize >= SCREEN_HEIGHT {
            self.dmg_final_bg_color = None;
            self.dmg_prev_line_window_active = false;
            self.dmg_prev2_line_window_active = false;
            return;
        }

        self.dmg_final_bg_color = (!self.cgb()).then_some(0);
        let row_base = self.ly as usize * SCREEN_WIDTH;
        let line_has_sprites = self.sprite_count > 0;

        if line_has_sprites {
            self.line_priority.fill(false);
            self.line_color_zero.fill(true);
            self.cgb_line_obj_enabled.fill(self.lcdc & 0x02 != 0);
        }

        let cgb_render = self.is_cgb_native_mode();
        // LCDC.0 may rise during mode 3 even if BG was off at line entry.
        // Render those pixels and let the per-pixel output gate mask the rest.
        let bg_enabled = cgb_render
            || (self.mode3_lcdc_base & 0x01 != 0)
            || self.mode3_lcdc_events[..self.mode3_lcdc_event_count]
                .iter()
                .any(|ev| ev.val & 1 != 0);
        let master_priority = !cgb_render
            || self.mode3_lcdc_base & 1 != 0
            || self.mode3_lcdc_events[..self.mode3_lcdc_event_count]
                .iter()
                .any(|e| e.val & 1 != 0);

        // Pre-fill the scanline. When the background is disabled via LCDC bit 0
        // in DMG mode, the Game Boy outputs color 0 for every pixel and sprites
        // treat the line as having color 0. The framebuffer is initialized with
        // this color so sprite rendering can overlay on top.
        let cgb_bg_color0 = self.cgb_bg_color_from_color_id(0, 0);
        if cgb_render {
            self.framebuffer[row_base..row_base + SCREEN_WIDTH].fill(cgb_bg_color0);
        } else {
            self.framebuffer[row_base..row_base + SCREEN_WIDTH]
                .fill(self.dmg_bg_color_table[usize::from(self.dmg_line_bgp_base) * 4]);
        }

        let window_enabled = self.mode3_lcdc_base & 0x20 != 0;
        let dynamic = self.needs_dot_fetcher()
            || self.dmg_window_start_pending
            || (window_enabled
                && self.wy_matched
                && (self.mode3_wx_base < 7 || self.mode3_wx_base == 166));
        if !window_enabled && !self.cgb() && !dynamic {
            self.dmg_window_start_pending = self.wy_matched && self.wx == 166;
        }
        if bg_enabled || dynamic {
            if self.sgb_trace_line == Some(self.ly)
                && self.mode3_lcdc_base & 0x22 == 0
                && self.mode3_lcdc_event_count == 0
            {
                let mut trace = Vec::new();
                self.render_scanline_with_dot_fetcher::<true>(&mut trace);
                self.sgb_lcd_trace = Some(trace);
                self.sgb_trace_line = None;
            } else if dynamic {
                self.render_scanline_with_dot_fetcher::<false>(&mut Vec::new());
            } else if cgb_render {
                self.render_cgb_static_line();
            } else {
                self.render_dmg_static_scanline();
            }
        }

        // sprites
        let any_obj_enabled = if self.sprite_count == 0 {
            false
        } else if cgb_render {
            self.cgb_line_obj_enabled.iter().any(|&v| v)
        } else {
            (self.mode3_lcdc_base & 0x02) != 0
                || self.mode3_lcdc_events[..self.mode3_lcdc_event_count]
                    .iter()
                    .any(|ev| (ev.val & 0x02) != 0)
        };
        if any_obj_enabled {
            let trace_obj_line = !cgb_render && trace_obj_debug_line_enabled(self.ly);
            if trace_obj_line {
                self.trace_obj_debug_line(cgb_render);
            }
            let mut obj_occupied = [false; SCREEN_WIDTH];
            for s in &self.line_sprites[..self.sprite_count] {
                if s.x <= -8 {
                    continue;
                }
                if !cgb_render && s.x >= SCREEN_WIDTH as i16 {
                    break;
                }
                let bank = if cgb_render {
                    ((s.flags >> 3) & 0x01) as usize
                } else {
                    0
                };
                for px in 0..8 {
                    let sx = s.x + px as i16;
                    if !(0i16..SCREEN_WIDTH as i16).contains(&sx) || obj_occupied[sx as usize] {
                        continue;
                    }

                    if !self.cgb_line_obj_enabled[sx as usize] {
                        continue;
                    }

                    let bit = if s.flags & 0x20 != 0 { px } else { 7 - px };
                    let color_id = if cgb_render && !s.obj_data_valid {
                        let addr = self.compute_obj_row_addr_from_lcdc(
                            s.y,
                            s.tile,
                            s.flags,
                            self.mode3_lcdc_base,
                        );
                        let lo = self.vram_read_for_render(bank, addr);
                        let hi = self.vram_read_for_render(bank, addr + 1);
                        ((hi >> bit) & 1) << 1 | ((lo >> bit) & 1)
                    } else {
                        let (lo, hi, dbg_addr_lo, dbg_addr_hi) = if s.obj_data_valid {
                            let row_addr = s.obj_row_addr as usize;
                            (s.obj_lo, s.obj_hi, row_addr, row_addr + 1)
                        } else {
                            if trace_obj_line {
                                eprintln!(
                                    "  OBJDBG_PX ly={} sx={} spr_oam={} px={} skipped=obj_row_data fetched={} obj_valid={}",
                                    self.ly, sx, s.oam_index, px, s.fetched, s.obj_data_valid
                                );
                            }
                            continue;
                        };
                        let color_id = ((hi >> bit) & 1) << 1 | ((lo >> bit) & 1);
                        if trace_obj_line {
                            eprintln!(
                                "  OBJDBG_PX ly={} sx={} spr_oam={} px={} bit={} cid={} fetched={} obj_valid={} addr_lo={:04X} addr_hi={:04X} lo={:02X} hi={:02X} tile={:02X} flags={:02X}",
                                self.ly,
                                sx,
                                s.oam_index,
                                px,
                                bit,
                                color_id,
                                s.fetched,
                                s.obj_data_valid,
                                dbg_addr_lo,
                                dbg_addr_hi,
                                lo,
                                hi,
                                s.tile,
                                s.flags
                            );
                        }
                        color_id
                    };
                    if color_id == 0 {
                        continue;
                    }

                    // Object priority selects one opaque pixel before BG priority is applied.
                    obj_occupied[sx as usize] = true;
                    let bg_zero = !bg_enabled || self.line_color_zero[sx as usize];
                    if master_priority {
                        if cgb_render && self.line_priority[sx as usize] && !bg_zero {
                            continue;
                        }
                        if s.flags & 0x80 != 0 && !bg_zero {
                            continue;
                        }
                    }
                    let color = if cgb_render {
                        let palette = (s.flags & 0x07) as usize;
                        self.cgb_obj_color_from_color_id(palette as u8, color_id)
                    } else {
                        // DMG and CGB DMG-compat both use OBP0/OBP1 mapping.
                        let (pal_reg, pal_idx) = if s.flags & 0x10 != 0 {
                            (
                                Self::scroll_at_dot(
                                    self.dmg_line_obp1_base.unwrap_or(self.obp1),
                                    &self.dmg_obp1_events[..self.dmg_obp1_event_count],
                                    self.dmg_line_mode3_t_at_pixel[sx as usize],
                                ),
                                1usize,
                            )
                        } else {
                            (
                                Self::scroll_at_dot(
                                    self.dmg_line_obp0_base,
                                    &self.dmg_obp0_events[..self.dmg_obp0_event_count],
                                    self.dmg_line_mode3_t_at_pixel[sx as usize],
                                ),
                                0,
                            )
                        };
                        let shade = Self::dmg_shade(pal_reg, color_id) as usize;
                        self.dmg_obj_color_from_shade(pal_idx, shade)
                    };
                    self.framebuffer[row_base + sx as usize] = color;
                    if sx as usize == SCREEN_WIDTH - 1 {
                        self.dmg_final_bg_color = None;
                    }
                }
            }
        }
        if self.lcd_startup_blank {
            self.dmg_final_bg_color = None;
            // LCD output is suppressed, but fetches, window counters, STAT,
            // VRAM access and frame delivery still run for the first frame.
            self.framebuffer[row_base..row_base + SCREEN_WIDTH].fill(0xFFFFFF);
        }
        let native_color = self.is_cgb_native_mode();
        if let Some(sgb) = &mut self.sgb {
            sgb.capture_line(
                self.ly as usize,
                &mut self.framebuffer[row_base..row_base + SCREEN_WIDTH],
                native_color,
            );
        }
    }

    fn hblank_irq_dot(&self) -> u16 {
        // The horizontal STAT comparator sees X=166. A window restart or
        // OBJ at the far right can keep the fetch bus busy beyond that edge.
        let window = self.mode3_window_restart.map_or(0, |(dot, cost)| {
            if dot >= 171 + u16::from(self.mode3_scx_base & 7) {
                cost
            } else {
                0
            }
        });
        self.mode3_target_cycles.saturating_sub(
            self.mode3_trailing_sprite_dots + window + u16::from(self.switched_lcd_double_speed()),
        )
    }

    fn capture_hblank_stat_mask(&mut self, lead: u16) {
        if self.mode == MODE_TRANSFER
            && self.stat & 0x48 == 0x48
            && self.lyc_eq_ly
            && self.mode_clock + lead >= self.hblank_irq_dot()
        {
            self.hblank_stat_blocked = true;
        }
    }

    fn last_transfer_event(&self) -> u16 {
        let irq = self.hblank_irq_dot();
        if self.mode_clock < irq {
            irq.min(self.mode3_target_cycles.saturating_sub(1))
        } else {
            self.mode3_target_cycles.saturating_sub(1)
        }
    }

    fn next_cgb_transfer_event(&self) -> u16 {
        let end = self.last_transfer_event();
        if self.mode3_sprite_latch_index >= self.sprite_count {
            return end;
        }
        self.line_sprites[..self.sprite_count]
            .iter()
            .filter(|sprite| !sprite.fetched)
            .map(|sprite| sprite.fetch_t)
            .min()
            .unwrap_or(end)
            .min(end)
    }

    // The live DMG timing FIFO and the line renderer are separate. During an
    // uninterrupted pixel run we can project the former, but must retain every
    // pop timestamp used later by register-write and window rendering logic.
    fn dmg_fifo_run_limit(&self) -> u16 {
        if self.mode3_obj_fetch_active
            || self.mode3_render_delay != 0
            || self.mode3_position_in_line < 0
            || self.mode3_lcd_x >= SCREEN_WIDTH as u16
            || self.mode3_bg_fifo == 0
            || self.mode3_fetcher_state > 6
            || (1..=0xa0).contains(&self.oam_dma_current_dest)
        {
            return 0;
        }
        let mut dots = self
            .mode3_target_cycles
            .saturating_sub(self.mode3_render_clock().max(self.mode_clock) + 2)
            .min(SCREEN_WIDTH as u16 - self.mode3_lcd_x);
        // An underfilled startup FIFO can empty before its fetcher is ready.
        // Keep that stall on the dot path. Otherwise each refill starts the
        // exact periodic sequence (fifo=8, fetcher=0), repeating every 8 dots.
        if self.mode3_bg_fifo <= 6 - self.mode3_fetcher_state {
            dots = dots.min(u16::from(self.mode3_bg_fifo));
        }
        if self.mode3_sprite_latch_index < self.sprite_count {
            let raw_x = (self.line_sprites[self.mode3_sprite_latch_index].x + 8).clamp(0, 255);
            let match_x = self.dmg_sprite_match_x(self.mode3_position_in_line);
            if raw_x <= i16::from(match_x) {
                return 0;
            }
            dots = dots.min((raw_x - i16::from(match_x)) as u16);
        }
        dots
    }

    // The startup pixels and fetcher-only stalls are observable timing work,
    // but do not touch visible pixels. Certify them separately so the ordinary
    // visible FIFO run keeps its small, established projection path.
    fn dmg_nonvisible_run_limit(&self) -> u16 {
        if self.mode3_obj_fetch_active
            || self.mode3_fetcher_state > 6
            || (1..=0xa0).contains(&self.oam_dma_current_dest)
            || self.mode_clock < self.mode3_render_offset().max(0) as u16
        {
            return 0;
        }
        let hidden = self.mode3_render_delay == 0
            && self.mode3_bg_fifo != 0
            && self.mode3_lcd_x < SCREEN_WIDTH as u16;
        let mut dots = if hidden {
            if self.mode3_position_in_line >= -1 {
                return 0;
            }
            // Leave the first visible pop on the original dot path.
            let mut hidden = (-self.mode3_position_in_line - 1) as u16;
            if self.mode3_position_in_line < -7 {
                // Object matching changes from fixed zero to the biased X
                // coordinate here; never project across that discontinuity.
                hidden = hidden.min((-7 - self.mode3_position_in_line) as u16);
            }
            if self.mode3_bg_fifo <= 6 - self.mode3_fetcher_state {
                hidden = hidden.min(u16::from(self.mode3_bg_fifo));
            }
            hidden
        } else if self.mode3_render_delay != 0 {
            self.mode3_render_delay
        } else if self.mode3_lcd_x >= SCREEN_WIDTH as u16 {
            u16::MAX
        } else {
            // An empty FIFO fills on the dot after fetcher state six.
            u16::from(7 - self.mode3_fetcher_state)
        };
        dots = dots.min(
            self.mode3_target_cycles
                .saturating_sub(self.mode3_render_clock().max(self.mode_clock) + 2),
        );
        if self.mode3_sprite_latch_index < self.sprite_count {
            let raw_x = (self.line_sprites[self.mode3_sprite_latch_index].x + 8).clamp(0, 255);
            let match_x = self.dmg_sprite_match_x(self.mode3_position_in_line);
            if raw_x <= i16::from(match_x) {
                return 0;
            }
            if hidden {
                dots = dots.min((raw_x - i16::from(match_x)) as u16);
            }
        }
        dots
    }

    #[inline]
    fn dmg_sprite_match_x(&self, position: i16) -> u8 {
        if position < -7 {
            return 0;
        }
        (position + 8 + self.tuning.dmg_obj_size_tuning.object_match_bias).clamp(0, 255) as u8
    }

    // Raster writes do not prevent a stable run: the current LCDC value is
    // constant until the next write. Preserve the dot path's OBJ-size captures
    // by filling the exact positions it visits. Capture phase changes every
    // four renderer dots; native CGB keeps its capture position stationary.
    fn capture_obj_sizes_for_run<const ADVANCE_PIXELS: bool>(&mut self, dots: u16) {
        let tuning = &self.tuning.dmg_obj_size_tuning;
        let base = if tuning.capture_use_position {
            i32::from(self.mode3_position_in_line) + 8
        } else {
            i32::from(self.mode3_lcd_x)
        };
        let first_clock = self.mode3_render_clock() + 1;
        let size_16 = self.lcdc & 4 != 0;
        if !ADVANCE_PIXELS {
            // A stationary capture can visit at most two positions. Store the
            // initial phase and, only if crossed, the other four-dot phase.
            if dots == 0 || !(0..SCREEN_WIDTH as i32).contains(&base) {
                return;
            }
            let phase = ((first_clock >> 2) & 1) as i16;
            let bias = tuning.capture_bias + phase * tuning.capture_phase_weight;
            let position = (base + i32::from(bias)).clamp(0, SCREEN_WIDTH as i32 - 1) as usize;
            self.dmg_line_obj_size_16[position] = size_16;
            if tuning.capture_phase_weight != 0 && dots > 4 - (first_clock & 3) {
                let bias = tuning.capture_bias + (phase ^ 1) * tuning.capture_phase_weight;
                let position = (base + i32::from(bias)).clamp(0, SCREEN_WIDTH as i32 - 1) as usize;
                self.dmg_line_obj_size_16[position] = size_16;
            }
            return;
        }
        let mut offset = 0;
        while offset < dots {
            let clock = first_clock + offset;
            let phase = ((clock >> 2) & 1) as i16;
            let run = if tuning.capture_phase_weight == 0 {
                dots - offset
            } else {
                (4 - (clock & 3)).min(dots - offset)
            };
            let first = base + i32::from(offset);
            let end = first + i32::from(run);
            // The dot path rejects offscreen base positions before applying
            // the bias. Only the biased positions themselves are clamped.
            let first = first.max(0);
            let end = end.min(SCREEN_WIDTH as i32);
            if first < end {
                let bias = i32::from(tuning.capture_bias + phase * tuning.capture_phase_weight);
                let start = (first + bias).clamp(0, SCREEN_WIDTH as i32 - 1) as usize;
                let end = (end - 1 + bias).clamp(0, SCREEN_WIDTH as i32 - 1) as usize + 1;
                self.dmg_line_obj_size_16[start..end].fill(size_16);
            }
            offset += run;
        }
    }

    fn advance_dmg_fifo_run(&mut self, dots: u16) {
        if !self.mode3_obj_size_stable {
            self.capture_obj_sizes_for_run::<true>(dots);
        }
        let fifo = u16::from(self.mode3_bg_fifo);
        if dots < fifo || fifo <= u16::from(6 - self.mode3_fetcher_state) {
            self.mode3_bg_fifo -= dots as u8;
            self.mode3_fetcher_state = (u16::from(self.mode3_fetcher_state) + dots).min(6) as u8;
        } else {
            let phase = ((dots - fifo) & 7) as u8;
            self.mode3_bg_fifo = 8 - phase;
            self.mode3_fetcher_state = phase.min(6);
        }
        let render_clock = self.mode3_render_clock();
        let start = usize::from(self.mode3_lcd_x);
        let end = start + usize::from(dots);
        self.dmg_line_bgp_at_pixel[start..end].fill(self.bgp);
        if self.mode3_lcdc_event_count != 0 {
            self.dmg_line_lcdc_at_pixel[start..end].fill(self.lcdc);
        }
        // Stable OBJ-size captures retain the line initializer's values;
        // actual size changes and per-pixel LCDC writes are preserved above.
        // The certified run ends before transfer housekeeping, so these times
        // cannot need clamping. Reserve both ranges once, retaining every pop
        // timestamp while avoiding per-pixel capacity and count updates.
        let count = self.mode3_pop_event_count;
        let added = usize::from(dots).min(MODE3_POP_EVENTS_MAX - count);
        let (times, overflow_times) =
            self.dmg_line_mode3_t_at_pixel[start..end].split_at_mut(added);
        for (offset, (time, event)) in times
            .iter_mut()
            .zip(&mut self.mode3_pop_events[count..count + added])
            .enumerate()
        {
            let t = render_clock + offset as u16 + 1;
            *time = t;
            *event = Mode3PopEvent {
                t,
                position_in_line: self.mode3_position_in_line + offset as i16 + 1,
            };
        }
        for (offset, time) in overflow_times.iter_mut().enumerate() {
            *time = render_clock + (added + offset) as u16 + 1;
        }
        self.mode3_pop_event_count += added;
        if added < usize::from(dots) {
            // Match record_mode3_pop_event's overwrite-last behavior at capacity.
            self.mode3_pop_events[MODE3_POP_EVENTS_MAX - 1] = Mode3PopEvent {
                t: render_clock + dots,
                position_in_line: self.mode3_position_in_line + dots as i16,
            };
        }
        self.mode3_position_in_line += dots as i16;
        self.mode3_lcd_x += dots;
        self.mode_clock += dots;
        #[cfg(feature = "ppu-trace")]
        if let Some(timer) = self.debug_lcd_enable_timer.as_mut() {
            *timer += u64::from(dots);
        }
    }

    fn advance_dmg_nonvisible_run(&mut self, dots: u16) {
        let hidden = self.mode3_render_delay == 0
            && self.mode3_bg_fifo != 0
            && self.mode3_lcd_x < SCREEN_WIDTH as u16;
        if !self.mode3_obj_size_stable {
            if hidden && self.tuning.dmg_obj_size_tuning.capture_use_position {
                self.capture_obj_sizes_for_run::<true>(dots);
            } else {
                self.capture_obj_sizes_for_run::<false>(dots);
            }
        }
        if hidden {
            let fifo = u16::from(self.mode3_bg_fifo);
            if dots < fifo || fifo <= u16::from(6 - self.mode3_fetcher_state) {
                self.mode3_bg_fifo -= dots as u8;
                self.mode3_fetcher_state =
                    (u16::from(self.mode3_fetcher_state) + dots).min(6) as u8;
            } else {
                let phase = ((dots - fifo) & 7) as u8;
                self.mode3_bg_fifo = 8 - phase;
                self.mode3_fetcher_state = phase.min(6);
            }
            // Hidden pops are retained too: later raster/window replay uses
            // this complete schedule even though no framebuffer pixel appeared.
            let clock = self.mode3_render_clock();
            let count = self.mode3_pop_event_count;
            let added = usize::from(dots).min(MODE3_POP_EVENTS_MAX - count);
            for (offset, event) in self.mode3_pop_events[count..count + added]
                .iter_mut()
                .enumerate()
            {
                *event = Mode3PopEvent {
                    t: clock + offset as u16 + 1,
                    position_in_line: self.mode3_position_in_line + offset as i16 + 1,
                };
            }
            self.mode3_pop_event_count += added;
            if added < usize::from(dots) {
                self.mode3_pop_events[MODE3_POP_EVENTS_MAX - 1] = Mode3PopEvent {
                    t: clock + dots,
                    position_in_line: self.mode3_position_in_line + dots as i16,
                };
            }
            self.mode3_position_in_line += dots as i16;
        } else {
            // Without pops a nonempty FIFO holds the fetcher at state six.
            // An empty FIFO first refills, then reaches the same held state.
            let until_push = u16::from(7 - self.mode3_fetcher_state);
            if self.mode3_bg_fifo == 0 && dots >= until_push {
                self.mode3_bg_fifo = 8;
                self.mode3_fetcher_state = (dots - until_push).min(6) as u8;
            } else {
                self.mode3_fetcher_state =
                    (u16::from(self.mode3_fetcher_state) + dots).min(6) as u8;
            }
            self.mode3_render_delay = self.mode3_render_delay.saturating_sub(dots);
        }
        self.mode_clock += dots;
        #[cfg(feature = "ppu-trace")]
        if let Some(timer) = self.debug_lcd_enable_timer.as_mut() {
            *timer += u64::from(dots);
        }
    }

    // During an uninterrupted OBJ fetch, only three of its five stages read
    // memory. With a stable LCDC the intermediate dots only advance the held
    // BG fetcher and delay counter. Preserve partial fetches at observations,
    // while applying each crossed read once instead of rerunning the complete
    // pixel/match scheduler for every stage. Raster writes and DMA retain the
    // original dot path.
    fn advance_dmg_obj_fetch_run(&mut self, requested: u16) -> u16 {
        let stage = self.mode3_obj_fetch_stage;
        if self.mode3_lcdc_event_count != 0
            || self.lcdc & 2 == 0
            || !(MODE3_OBJ_FETCH_STAGE_ATTR_0..=MODE3_OBJ_FETCH_STAGE_HIGH).contains(&stage)
            || self.mode3_fetcher_state > 6
        {
            return 0;
        }
        let dots = requested.min(u16::from(MODE3_OBJ_FETCH_STAGE_HIGH + 1 - stage));
        let next_stage = stage + dots as u8;
        let idx = self.mode3_obj_fetch_sprite_index;
        if stage == MODE3_OBJ_FETCH_STAGE_ATTR_0 {
            let base = self.line_sprites[idx].oam_index * 4;
            let (tile, flags) = self.fetch_obj_attributes(base);
            let clock = self.mode3_render_clock() + 1;
            let sprite = &mut self.line_sprites[idx];
            sprite.tile = tile;
            sprite.flags = flags;
            sprite.clear_fetch_state();
            sprite.fetched = true;
            sprite.fetch_t = clock;
            sprite.fetch_t_valid = true;
        }
        if stage <= MODE3_OBJ_FETCH_STAGE_LOW_0 && next_stage > MODE3_OBJ_FETCH_STAGE_LOW_0 {
            let sprite = self.line_sprites[idx];
            let lcdc = self.lcdc;
            let addr =
                self.compute_obj_row_addr_from_lcdc(sprite.y, sprite.tile, sprite.flags, lcdc);
            let lo = self.vram_read_for_render(0, addr);
            let sprite = &mut self.line_sprites[idx];
            sprite.obj_row_addr = addr as u16;
            sprite.obj_row_valid = true;
            sprite.obj_size16_low = lcdc & 4 != 0;
            sprite.obj_lo = lo;
        }
        if next_stage > MODE3_OBJ_FETCH_STAGE_HIGH {
            let sprite = self.line_sprites[idx];
            let lcdc = self.lcdc;
            let addr =
                self.compute_obj_row_addr_from_lcdc(sprite.y, sprite.tile, sprite.flags, lcdc);
            self.line_sprites[idx].obj_hi = self.vram_read_for_render(0, addr + 1);
            self.line_sprites[idx].obj_data_valid = true;
            self.mode3_obj_fetch_active = false;
            self.mode3_obj_fetch_stage = 0;
        } else {
            self.mode3_obj_fetch_stage = next_stage;
        }
        let until_push = u16::from(7 - self.mode3_fetcher_state);
        if self.mode3_bg_fifo == 0 && dots >= until_push {
            self.mode3_bg_fifo = 8;
            self.mode3_fetcher_state = (dots - until_push).min(6) as u8;
        } else {
            self.mode3_fetcher_state = (u16::from(self.mode3_fetcher_state) + dots).min(6) as u8;
        }
        self.mode3_render_delay = self.mode3_render_delay.saturating_sub(dots);
        self.mode_clock += dots;
        #[cfg(feature = "ppu-trace")]
        if let Some(timer) = self.debug_lcd_enable_timer.as_mut() {
            *timer += u64::from(dots);
        }
        self.record_mode3_obj_fetch_transition_if_needed(true);
        dots
    }

    // Catch up a transfer interval certified free of CPU-visible boundaries.
    // Internal fetch/latch boundaries still execute in order, but do not need
    // the outer mode/IRQ/register-write machinery on every individual dot.
    fn advance_transfer_run(&mut self, mut dots: u16) {
        let native_cgb = self.is_cgb_native_mode();
        while dots != 0 {
            if native_cgb {
                let run = self
                    .next_cgb_transfer_event()
                    .saturating_sub(self.mode_clock.saturating_add(1))
                    .min(dots);
                if run != 0 {
                    if !self.mode3_obj_size_stable {
                        self.capture_obj_sizes_for_run::<false>(run);
                    }
                    self.mode_clock += run;
                    #[cfg(feature = "ppu-trace")]
                    if let Some(timer) = self.debug_lcd_enable_timer.as_mut() {
                        *timer += u64::from(run);
                    }
                    dots -= run;
                    continue;
                }
            } else if self.mode3_obj_fetch_active {
                let fetch = self.advance_dmg_obj_fetch_run(dots);
                if fetch != 0 {
                    dots -= fetch;
                    continue;
                }
            } else {
                let visible = self.dmg_fifo_run_limit().min(dots);
                if visible != 0 {
                    self.advance_dmg_fifo_run(visible);
                    dots -= visible;
                    continue;
                }
                let nonvisible = self.dmg_nonvisible_run_limit().min(dots);
                if nonvisible != 0 {
                    self.advance_dmg_nonvisible_run(nonvisible);
                    dots -= nonvisible;
                    continue;
                }
            }
            self.mode_clock += 1;
            #[cfg(feature = "ppu-trace")]
            if let Some(timer) = self.debug_lcd_enable_timer.as_mut() {
                *timer += 1;
            }
            self.mode3_latch_sprite_attributes::<true>();
            dots -= 1;
        }
    }

    /// Dots before the next externally observable PPU event. Internal transfer
    /// fetches can wait until a synchronized CPU observation, then execute in
    /// order during catch-up. Stop strictly before end-of-transfer housekeeping,
    /// mode changes, and IRQ events so frame delivery and HBlank DMA retain
    /// their original M-cycle timing. Callers must synchronize before PPU access
    /// or changes to its VRAM/OAM buses.
    pub(crate) fn idle_dots(&self) -> u16 {
        if self.clock_hold_cycles != 0
            || self.stat_mode_delay != 0
            || self.pending_reg_write_count != 0
            || self.wy_compare_delay != 0
            || self.lyc_write_irq_delay != 0
            || self.stat_irq_dirty
            || self.dmg_mode2_vblank_irq_pending
            || (!self.cgb() && self.dmg_startup_cycle.is_some())
        {
            return 0;
        }
        if self.lcdc & 0x80 == 0 {
            // LCD-off scanout has no mode/LY transitions, but still delivers
            // frames (including SGB transfers). Stop before that boundary;
            // register/VRAM/OAM observations synchronize queued dots as usual.
            return FRAME_DOT_CYCLES
                .saturating_sub(self.lcd_off_frame_cycle_accum + 1)
                .min(u32::from(u16::MAX)) as u16;
        }
        let event = match self.mode {
            MODE_TRANSFER if !(1..=0xA0).contains(&self.oam_dma_current_dest) => {
                self.last_transfer_event()
            }
            MODE_HBLANK => {
                if self.dmg_hblank_render_pending {
                    self.next_hblank_event()
                        .min(self.tuning.dmg_hblank_render_delay)
                } else {
                    self.next_hblank_event()
                }
            }
            MODE_VBLANK => self.next_vblank_event(),
            MODE_OAM if !self.oam_dma_contention_active() => MODE2_CYCLES,
            _ => return 0,
        };
        event.saturating_sub(self.mode_clock.saturating_add(1))
    }

    /// Advance LCD-off frame delivery and preserve the reset scanout state.
    /// Callers must settle STAT latency before batching multiple dots.
    fn advance_lcd_off(&mut self, dots: u16, if_reg: &mut u8) {
        self.wy_compare_delay = 0;
        self.lcd_off_frame_cycle_accum += u32::from(dots);
        while self.lcd_off_frame_cycle_accum >= FRAME_DOT_CYCLES {
            self.lcd_off_frame_cycle_accum -= FRAME_DOT_CYCLES;
            self.frame_ready = true;
            if let Some(sgb) = &mut self.sgb {
                sgb.finish_lcd_off_frame(&self.framebuffer);
            }
            self.frame_counter = self.frame_counter.wrapping_add(1);
        }
        self.dmg_hblank_render_pending = false;
        self.set_mode(MODE_HBLANK);
        self.ly = 0;
        self.ly_for_comparison = 0;
        self.mode_clock = 0;
        self.win_line_counter = 0;
        self.wy_matched = false;
        self.cgb_lcd_startup = false;
        self.dmg_mode2_vblank_irq_pending = false;
        self.refresh_stat_irq_if_dirty(if_reg);
    }

    /// Advance the PPU by `cycles` dot cycles.
    ///
    /// Returns `true` when HBlank begins (the HDMA transfer boundary).
    pub fn step(&mut self, cycles: u16, if_reg: &mut u8) -> bool {
        self.step_inner::<true>(cycles, if_reg)
    }

    fn step_inner<const BATCH_TRANSFER: bool>(&mut self, cycles: u16, if_reg: &mut u8) -> bool {
        let mut remaining = cycles;
        if self.clock_hold_cycles > 0 {
            let consume = remaining.min(self.clock_hold_cycles);
            self.clock_hold_cycles -= consume;
            remaining -= consume;
            if remaining == 0 {
                return false;
            }
        }

        if BATCH_TRANSFER
            && remaining != 0
            && self.lcdc & 0x80 == 0
            && self.stat_mode_delay == 0
            && self.pending_reg_write_count == 0
            && self.wy_compare_delay == 0
            && self.lyc_write_irq_delay == 0
            && !self.stat_irq_dirty
        {
            // Once pending register/STAT effects have settled, LCD-off dots
            // repeat the same reset state. Aggregate the frame clock while
            // retaining each frame delivery (and SGB transfer), then perform
            // that reset once. The scalar path below remains the reference.
            #[cfg(feature = "ppu-trace")]
            if let Some(timer) = self.debug_lcd_enable_timer.as_mut() {
                *timer += u64::from(remaining);
            }
            self.advance_lcd_off(remaining, if_reg);
            return false;
        }

        if self.lcdc & 0x80 != 0
            && self.stat_mode_delay == 0
            && self.pending_reg_write_count == 0
            && self.wy_compare_delay == 0
            && self.lyc_write_irq_delay == 0
            && !self.stat_irq_dirty
            && !self.dmg_mode2_vblank_irq_pending
            && (self.cgb() || self.dmg_startup_cycle.is_none())
        {
            match self.mode {
                MODE_TRANSFER
                    if BATCH_TRANSFER
                        && self.is_cgb_native_mode()
                        && !(1..=0xA0).contains(&self.oam_dma_current_dest)
                        && self.mode_clock.saturating_add(remaining)
                            < self.next_cgb_transfer_event() =>
                {
                    // Native CGB's current live timing model has no observable
                    // work between OBJ attribute latches. Its pixel fetcher is
                    // replayed separately when rendering raster effects.
                    // Pending writes, STAT delays and DMA stay on the dot path;
                    // the end-of-transfer fallback also latches offscreen OBJs.
                    // Preserve size captures after raster writes in case KEY0
                    // changes to compatibility rendering later in the line.
                    if !self.mode3_obj_size_stable {
                        self.capture_obj_sizes_for_run::<false>(remaining);
                    }
                    self.mode_clock += remaining;
                    #[cfg(feature = "ppu-trace")]
                    if let Some(timer) = self.debug_lcd_enable_timer.as_mut() {
                        *timer += remaining as u64;
                    }
                    return false;
                }
                MODE_TRANSFER
                    if BATCH_TRANSFER
                        && self.is_dmg_mode()
                        && remaining != 0
                        && self.mode_clock.saturating_add(remaining)
                            < self.last_transfer_event()
                        && remaining <= self.dmg_fifo_run_limit() =>
                {
                    self.advance_dmg_fifo_run(remaining);
                    return false;
                }
                MODE_TRANSFER
                    if BATCH_TRANSFER
                        && self.is_dmg_mode()
                        && remaining != 0
                        && self.mode_clock.saturating_add(remaining)
                            < self.last_transfer_event()
                        && remaining <= self.dmg_nonvisible_run_limit() =>
                {
                    self.advance_dmg_nonvisible_run(remaining);
                    return false;
                }
                MODE_TRANSFER
                    if BATCH_TRANSFER
                        && remaining >= 8
                        && !(1..=0xA0).contains(&self.oam_dma_current_dest)
                        && self.mode_clock.saturating_add(remaining)
                            < self.last_transfer_event() =>
                {
                    self.advance_transfer_run(remaining);
                    return false;
                }
                MODE_HBLANK => {
                    let target = self.next_hblank_event();
                    if !self.dmg_hblank_render_pending {
                        if self.mode_clock.saturating_add(remaining) < target {
                            self.mode_clock += remaining;
                            return false;
                        }
                    } else if self.mode_clock < self.tuning.dmg_hblank_render_delay {
                        let next_event = target.min(self.tuning.dmg_hblank_render_delay);
                        if self.mode_clock.saturating_add(remaining) < next_event {
                            self.mode_clock += remaining;
                            return false;
                        }
                    }
                }
                MODE_VBLANK => {
                    if self.mode_clock.saturating_add(remaining) < self.next_vblank_event() {
                        self.mode_clock += remaining;
                        return false;
                    }
                }
                MODE_OAM
                    if !self.oam_dma_contention_active()
                        && self.mode_clock.saturating_add(remaining) < MODE2_CYCLES =>
                {
                    self.mode_clock += remaining;
                    self.oam_scan_advance();
                    #[cfg(feature = "ppu-trace")]
                    if let Some(timer) = self.debug_lcd_enable_timer.as_mut() {
                        *timer += remaining as u64;
                    }
                    return false;
                }
                _ => {}
            }
        }

        let mut hblank_triggered = false;
        while remaining > 0 {
            let mut increment = 1u16;

            if self.stat_mode_delay == 0
                && self.pending_reg_write_count == 0
                && self.wy_compare_delay == 0
                && self.lyc_write_irq_delay == 0
            {
                match self.mode {
                    MODE_HBLANK => {
                        let mut next_event =
                            self.next_hblank_event().saturating_sub(self.mode_clock);
                        if self.dmg_hblank_render_pending
                            && self.mode_clock < self.tuning.dmg_hblank_render_delay
                        {
                            let render_in = self.tuning.dmg_hblank_render_delay - self.mode_clock;
                            next_event = next_event.min(render_in);
                        }
                        if next_event > 0 {
                            increment = next_event.min(remaining);
                        }
                    }
                    MODE_VBLANK => {
                        let next_event = self.next_vblank_event().saturating_sub(self.mode_clock);
                        if next_event > 0 {
                            increment = next_event.min(remaining);
                        }
                    }
                    MODE_OAM if !self.oam_dma_contention_active() => {
                        let next_event = MODE2_CYCLES.saturating_sub(self.mode_clock);
                        if next_event > 0 {
                            increment = next_event.min(remaining);
                        }
                    }
                    _ => {}
                }
            }

            remaining -= increment;
            if self.lyc_write_irq_delay > 0 {
                self.lyc_write_irq_delay -= 1;
                if self.lyc_write_irq_delay == 0 {
                    *if_reg |= 2;
                }
            }

            // Apply STAT mode-bit latency (one tick per dot).
            self.tick_stat_mode_delay();

            #[cfg(feature = "ppu-trace")]
            let mut debug_cycles_after = None;
            #[cfg(feature = "ppu-trace")]
            {
                if let Some(timer) = self.debug_lcd_enable_timer.as_mut() {
                    *timer += increment as u64;
                    debug_cycles_after = Some(*timer);
                }
            }

            if self.lcdc & 0x80 == 0 {
                self.advance_lcd_off(increment, if_reg);
                continue;
            }

            if !self.cgb()
                && let Some(prev_cycle) = self.dmg_startup_cycle
            {
                if prev_cycle < DMG_STARTUP_STAGE5_END {
                    let mut new_cycle = prev_cycle + increment;
                    if new_cycle > DMG_STARTUP_STAGE5_END {
                        new_cycle = DMG_STARTUP_STAGE5_END;
                    }
                    self.handle_dmg_startup(prev_cycle, new_cycle, if_reg);
                    if new_cycle >= DMG_STARTUP_STAGE5_END {
                        self.dmg_startup_cycle = None;
                    } else {
                        self.dmg_startup_cycle = Some(new_cycle);
                    }
                    self.refresh_stat_irq_if_dirty(if_reg);
                    continue;
                } else {
                    self.dmg_startup_cycle = None;
                    self.dmg_startup_stage = None;
                }
            }

            // LY and its comparison phase stay fixed throughout transfer.
            // LCDC/LYC writes update coincidence themselves, including delayed
            // writes below. Keep the original dot path as a test reference.
            if !BATCH_TRANSFER || self.mode != MODE_TRANSFER {
                self.update_lyc_compare();
            }

            self.mode_clock += increment;
            if self.wy_compare_delay > 0 {
                self.wy_compare_delay -= 1;
                if self.wy_compare_delay == 0 {
                    self.check_window_y();
                    self.update_window_restart(None);
                }
            }
            let new_lyc_match = self.tick_pending_reg_writes();

            match self.mode {
                MODE_HBLANK => {
                    // DMG blanks coincidence before the physical line ends.
                    // CGB retains the previous result until the new line;
                    // advancing its comparator here raises STAT too early.
                    if !self.cgb()
                        && !self.cgb_lcd_startup
                        && self.mode_clock + 4 >= self.mode0_target_cycles
                    {
                        self.ly_for_comparison = self.next_visible_ly();
                        self.update_lyc_compare();
                    }
                    // On CGB the next scanline's WY comparison is clocked
                    // before LY increments. Writes on the following dot
                    // cannot revoke a vertical match for the new line.
                    if self.cgb()
                        && !self.cgb_lcd_startup
                        && self.ly < 143
                        && self.mode_clock + 2 == self.mode0_target_cycles
                        && self.lcdc & 0x20 != 0
                        && self.wy == self.ly + 1
                    {
                        self.wy_matched = true;
                    }
                    if !self.cgb_lcd_startup
                        && self.mode_clock + self.oam_irq_lead() >= self.mode0_target_cycles
                    {
                        if self.ly == 143 {
                            let left = self.mode0_target_cycles.saturating_sub(self.mode_clock);
                            let vblank_lead = u16::from(self.switched_lcd_double_speed());
                            // Line 144 has an OAM interrupt pulse, without an
                            // OAM scan. CGB also samples the two sources that
                            // can inhibit the subsequent mode-1 edge here.
                            if left == 2 {
                                self.vblank_stat_blocked = self.stat & 0x28 != 0;
                            }
                            if left == self.oam_irq_lead()
                                && !self.stat_irq_line
                                && self.stat & 0x20 != 0
                            {
                                *if_reg |= 2;
                            }
                            if left == vblank_lead {
                                *if_reg |= 1;
                                let blocked = if self.cgb() {
                                    self.vblank_stat_blocked
                                } else {
                                    self.stat & 0x28 != 0
                                };
                                if self.stat & 0x10 != 0 {
                                    if !blocked {
                                        *if_reg |= 2;
                                    }
                                    self.stat_irq_line = true;
                                }
                            }
                        }
                        self.stat_irq_dirty = true;
                    }
                    if self.dmg_hblank_render_pending
                        && self.mode_clock >= self.tuning.dmg_hblank_render_delay
                    {
                        self.render_scanline();
                        self.dmg_hblank_render_pending = false;
                    }

                    let target = self.mode0_target_cycles;
                    if self.mode_clock >= target {
                        if self.dmg_hblank_render_pending {
                            self.render_scanline();
                            self.dmg_hblank_render_pending = false;
                        }
                        self.mode_clock -= target;
                        if self.cgb_lcd_startup {
                            self.cgb_lcd_startup = false;
                            self.set_mode(MODE_TRANSFER);
                            self.begin_mode3_line();
                            self.mode3_target_cycles = self.compute_mode3_cycles_for_line();
                            // The LCD-enable line is 454 dots on both DMG
                            // and CGB; subsequent scanlines last 456 dots.
                            let first_line_cycles = LINE_CYCLES - 2;
                            self.mode0_target_cycles = first_line_cycles
                                .saturating_sub(MODE2_CYCLES + self.mode3_target_cycles);
                            if self.is_dmg_mode() {
                                self.dmg_begin_transfer_line();
                                for _ in 0..(-self.mode3_render_offset()).max(0) {
                                    self.mode3_latch_sprite_attributes::<BATCH_TRANSFER>();
                                }
                            }
                            self.refresh_stat_irq_if_dirty(if_reg);
                            continue;
                        }
                        self.ly += 1;
                        self.ly_for_comparison = self.ly;
                        self.update_lyc_compare();
                        if self.ly == SCREEN_HEIGHT as u8 {
                            self.lcd_startup_blank = false;
                            self.frame_ready = true;
                            if let Some(sgb) = &mut self.sgb {
                                sgb.finish_frame(self.lcdc & 0x80 != 0);
                            }
                            self.set_mode(MODE_VBLANK);
                            #[cfg(feature = "ppu-trace")]
                            if let Some(after) = debug_cycles_after
                                && after <= 512
                            {
                                ppu_trace!("entering VBlank at ly={} @{}", self.ly, after);
                            }
                        } else {
                            self.set_mode(MODE_OAM);
                            self.update_lyc_compare();
                            #[cfg(feature = "ppu-trace")]
                            if let Some(after) = debug_cycles_after
                                && after <= 512
                            {
                                ppu_trace!(
                                    "transition -> MODE_OAM ly={} (after HBlank) @{}",
                                    self.ly,
                                    after
                                );
                            }
                        }
                    }
                }
                MODE_VBLANK => {
                    if self.cgb() {
                        let lead = self.lyc_irq_lead();
                        if self.ly == 153 && self.mode_clock + 2 == MODE1_CYCLES {
                            // Sample the outgoing VBlank enable before the
                            // final dot's STAT write and the first OAM pulse.
                            self.first_oam_masked_by_vblank = self.stat & 0x10 != 0;
                        }
                        if self.mode_clock + lead == MODE1_CYCLES
                            || (self.ly == 153
                                && self.mode_clock
                                    + 1
                                    + u16::from(self.switched_lcd_double_speed())
                                    == MODE1_CYCLES)
                            || (self.ly == 153 && self.mode_clock + lead == 8)
                        {
                            self.stat_irq_dirty = true;
                        }
                    }
                    self.update_lyc_compare();
                    // The line-153 comparator changes after readable LY has
                    // reset: DMG blanks the match at dot 4 and compares zero
                    // at dot 8; CGB retains its previous match until dot 8.
                    // These offsets use the physical PPU clock, whose line
                    // boundary follows the first CPU-visible LY transition.
                    // GBMicrotest observes both DMG edges, including writes
                    // of LYC=153 during the gap and an LYC=0 interrupt sled.
                    if self.ly == 153 && !self.cgb_line153_ly0_triggered && self.mode_clock >= 8 {
                        self.cgb_line153_ly0_triggered = true;
                        self.ly_for_comparison = 0;
                        self.update_lyc_compare();
                    }

                    if self.mode_clock >= MODE1_CYCLES {
                        self.mode_clock -= MODE1_CYCLES;
                        // Handle the transition from line 153's truncated timing
                        if self.cgb_line153_ly0_triggered {
                            // We already set ly_for_comparison=0 during the
                            // line 153 quirk; now transition to Mode 2
                            self.cgb_line153_ly0_triggered = false;
                            self.ly = 0;
                            self.frame_ready = false;
                            self.win_line_counter = 0;
                            self.wy_matched = false;
                            self.cgb_lcd_startup = false;
                            self.frame_counter = self.frame_counter.wrapping_add(1);
                            self.set_mode(MODE_OAM);
                            // ly_for_comparison already 0, no need to update
                        } else {
                            self.ly += 1;
                            self.ly_for_comparison = self.ly;
                            // Reset the line 153 trigger when entering line 153
                            if self.ly == 153 {
                                self.cgb_line153_ly0_triggered = false;
                            }
                            if self.ly > SCREEN_HEIGHT as u8 + VBLANK_LINES - 1 {
                                self.ly = 0;
                                self.ly_for_comparison = 0;
                                self.frame_ready = false;
                                self.win_line_counter = 0;
                                self.wy_matched = false;
                                self.cgb_lcd_startup = false;
                                self.frame_counter = self.frame_counter.wrapping_add(1);
                                self.set_mode(MODE_OAM);
                            }
                        }
                        self.update_lyc_compare();
                    }
                }
                MODE_OAM => {
                    self.oam_scan_advance();
                    if self.mode_clock >= MODE2_CYCLES {
                        self.mode_clock -= MODE2_CYCLES;
                        self.oam_scan_finalize();
                        self.dmg_hblank_render_pending = false;
                        self.set_mode(MODE_TRANSFER);
                        self.begin_mode3_line();
                        self.mode3_target_cycles = self.compute_mode3_cycles_for_line();
                        self.mode0_target_cycles = LINE_CYCLES
                            .saturating_sub(MODE2_CYCLES.saturating_add(self.mode3_target_cycles));
                        if self.is_dmg_mode() {
                            self.dmg_begin_transfer_line();
                            for _ in 0..(-self.mode3_render_offset()).max(0) {
                                self.mode3_latch_sprite_attributes::<BATCH_TRANSFER>();
                            }
                        }
                        if self.dmg_post_startup_line2 {
                            self.dmg_post_startup_line2 = false;
                        }
                        #[cfg(feature = "ppu-trace")]
                        if let Some(after) = debug_cycles_after
                            && after <= 512
                        {
                            ppu_trace!(
                                "entering MODE3 ly={} mode_clock={} @{}",
                                self.ly,
                                self.mode_clock,
                                after
                            );
                        }
                    }
                }
                MODE_TRANSFER => {
                    self.mode3_latch_sprite_attributes::<BATCH_TRANSFER>();
                    let target = self.mode3_target_cycles;
                    if self.mode_clock == self.hblank_irq_dot() {
                        self.stat_irq_dirty = true;
                    }
                    if self.mode_clock >= target {
                        // Complete the deferred renderer dots before replaying
                        // this line, without advancing the bus or IRQ clocks.
                        let offset = self.mode3_render_offset();
                        for _ in 0..offset.max(0) {
                            self.mode_clock += 1;
                            self.mode3_latch_sprite_attributes::<BATCH_TRANSFER>();
                        }
                        self.mode_clock -= offset.max(0) as u16;
                        self.complete_stable_obj_rows();
                        self.mode_clock -= target;
                        self.render_scanline();
                        self.dmg_hblank_render_pending = false;
                        self.set_mode(MODE_HBLANK);
                        hblank_triggered = true;
                        #[cfg(feature = "ppu-trace")]
                        if let Some(after) = debug_cycles_after
                            && after <= 512
                        {
                            ppu_trace!(
                                "entering HBlank ly={} mode_clock={} @{}",
                                self.ly,
                                self.mode_clock,
                                after
                            );
                        }
                    }
                }
                _ => {}
            }

            #[cfg(feature = "ppu-trace")]
            {
                if self.debug_prev_mode != self.mode {
                    if let Some(after) = debug_cycles_after
                        && after <= 512
                    {
                        ppu_trace!(
                            "mode {} -> {} at {} cycles (ly={})",
                            self.debug_prev_mode,
                            self.mode,
                            after,
                            self.ly
                        );
                    }
                    self.debug_prev_mode = self.mode;
                }
            }

            if new_lyc_match && self.lyc_eq_ly && self.ly_for_comparison == self.lyc {
                // Sample after the line transition on this dot. A newly
                // written match reaches IF two dots after the register latch.
                let mut request = 0;
                self.refresh_stat_irq_if_dirty(&mut request);
                if request != 0 {
                    self.lyc_write_irq_delay = 2;
                }
            } else {
                self.refresh_stat_irq_if_dirty(if_reg);
            }
        }
        hblank_triggered
    }

    fn render_dmg_static_scanline(&mut self) {
        let row_base = self.ly as usize * SCREEN_WIDTH;
        let track_bg_zero = self.sprite_count > 0;
        // After a window start, clearing WIN_EN can insert color ID 0 at
        // WX-7 when that position coincides with a BG tile boundary. The BG
        // stream (but not OBJs) is delayed by one pixel, even if the insertion
        // happens left of the visible screen. This latch lasts for the frame.
        // See nitro2k01/little-things-gb's windesync-validate hardware capture.
        let glitch_x = (!self.cgb()
            && self.wy_matched
            && self.mode3_lcdc_base & 0x20 == 0
            && self.mode3_wx_base <= 166
            && (self.mode3_wx_base & 7) == 7 - (self.mode3_scx_base & 7))
            .then_some(i16::from(self.mode3_wx_base) - 7);
        let bg_enabled = (self.mode3_lcdc_base & 0x01) != 0;
        let lcdc = self.mode3_lcdc_base;
        let bg_map_base = if (lcdc & 0x08) != 0 {
            BG_MAP_1_BASE
        } else {
            BG_MAP_0_BASE
        };
        let bg_tile_data_unsigned = (lcdc & 0x10) != 0;
        let scx = self.mode3_scx_base as u16;
        let scy = self.mode3_scy_base as u16;
        let bgp = self.dmg_line_bgp_base;

        if bg_enabled {
            let py = (self.ly as u16).wrapping_add(scy) & 0xFF;
            let tile_row = ((py / 8) as usize) & 31;
            let tile_y = (py % 8) as usize;
            self.render_dmg_static_tile_span(
                0,
                glitch_x.map_or(SCREEN_WIDTH, |x| x.max(0) as usize),
                row_base,
                bg_map_base,
                tile_row,
                tile_y,
                scx,
                true,
                bg_tile_data_unsigned,
                bgp,
                track_bg_zero,
            );
            if let Some(x) = glitch_x {
                let start = (x + 1).max(0) as usize;
                self.render_dmg_static_tile_span(
                    start,
                    SCREEN_WIDTH,
                    row_base,
                    bg_map_base,
                    tile_row,
                    tile_y,
                    scx.wrapping_add(start as u16).wrapping_sub(1),
                    true,
                    bg_tile_data_unsigned,
                    bgp,
                    track_bg_zero,
                );
                if x >= 0 {
                    if x as usize == SCREEN_WIDTH - 1 {
                        self.dmg_final_bg_color = (!self.cgb()).then_some(0);
                    }
                    self.framebuffer[row_base + x as usize] =
                        self.dmg_bg_color_table[usize::from(bgp) * 4];
                    if track_bg_zero {
                        self.line_color_zero[x as usize] = true;
                    }
                }
            }
        }

        let mut window_drawn = false;
        if (lcdc & 0x20) != 0
            && self.mode3_wy_match_dot == Some(0)
            && self.mode3_wx_base <= WINDOW_X_MAX
        {
            let window_map_base = if (lcdc & 0x40) != 0 {
                BG_MAP_1_BASE
            } else {
                BG_MAP_0_BASE
            };
            let wx_reg = self.mode3_wx_base;
            let window_origin_x = wx_reg as i16 - 7;
            let start_x = wx_reg.saturating_sub(7) as u16;
            let window_y = self.win_line_counter as usize;

            if bg_enabled {
                self.render_dmg_static_tile_span(
                    start_x as usize,
                    SCREEN_WIDTH,
                    row_base,
                    window_map_base,
                    window_y / 8,
                    window_y % 8,
                    start_x.wrapping_add_signed(-window_origin_x),
                    false,
                    bg_tile_data_unsigned,
                    bgp,
                    track_bg_zero,
                );
            }
            window_drawn = true;
        }

        if window_drawn {
            self.win_line_counter = self.win_line_counter.wrapping_add(1);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn render_dmg_static_tile_span(
        &mut self,
        screen_start: usize,
        screen_end: usize,
        row_base: usize,
        map_base: usize,
        tile_row: usize,
        tile_y: usize,
        pixel_x_start: u16,
        wrap_x: bool,
        bg_tile_data_unsigned: bool,
        bgp: u8,
        track_bg_zero: bool,
    ) {
        let mut screen_x = screen_start;
        let mut pixel_x = pixel_x_start;
        while screen_x < screen_end {
            let source_x = if wrap_x { pixel_x & 0xFF } else { pixel_x };
            let tile_col = if wrap_x {
                ((source_x / 8) as usize) & 31
            } else {
                (source_x / 8) as usize
            };
            let tile_x = (source_x % 8) as usize;
            let tile_index = self.vram_read_for_render(0, map_base + tile_row * 32 + tile_col);
            let addr_lo =
                Self::bg_tile_row_plane_addr(tile_index, tile_y, bg_tile_data_unsigned, false);
            let addr_hi =
                Self::bg_tile_row_plane_addr(tile_index, tile_y, bg_tile_data_unsigned, true);
            let lo = self.vram_read_for_render(0, addr_lo);
            let hi = self.vram_read_for_render(0, addr_hi);
            let run_len = (8 - tile_x).min(screen_end - screen_x);
            if screen_x + run_len == SCREEN_WIDTH {
                let bit = 8 - tile_x - run_len;
                self.dmg_final_bg_color =
                    (!self.cgb()).then_some(((hi >> bit) & 1) * 2 + ((lo >> bit) & 1));
            }
            // BGP is part of the tag; runtime DMG/compatibility colors are
            // invalidated when their color table changes. Bit 24 separates
            // this interpretation from CGB's palette/flip tag bits.
            let key = u32::from(lo) | (u32::from(hi) << 8) | (u32::from(bgp) << 16) | (1 << 24);
            if track_bg_zero {
                self.copy_cached_tile_row::<true>(key, row_base, screen_x, tile_x, run_len);
            } else {
                self.copy_cached_tile_row::<false>(key, row_base, screen_x, tile_x, run_len);
            }
            screen_x += run_len;
            pixel_x = pixel_x.wrapping_add(run_len as u16);
        }
    }

    fn render_cgb_static_line(&mut self) {
        if self.sprite_count > 0 {
            self.render_cgb_static_scanline::<true>();
        } else {
            self.render_cgb_static_scanline::<false>();
        }
    }

    fn render_cgb_static_scanline<const TRACK_PRIORITY: bool>(&mut self) {
        let lcdc = self.mode3_lcdc_base;
        let row_base = self.ly as usize * SCREEN_WIDTH;
        let window_start = if lcdc & 0x20 != 0 && self.wy_matched && self.wx <= WINDOW_X_MAX {
            usize::from(self.wx.saturating_sub(7))
        } else {
            SCREEN_WIDTH
        };
        if TRACK_PRIORITY {
            self.cgb_line_obj_enabled.fill(lcdc & 0x02 != 0);
        }
        let bg_map = if lcdc & 0x08 != 0 {
            BG_MAP_1_BASE
        } else {
            BG_MAP_0_BASE
        };
        self.render_cgb_static_span::<TRACK_PRIORITY>(
            0..window_start,
            row_base,
            bg_map,
            self.scx,
            self.ly.wrapping_add(self.scy),
        );
        if window_start < SCREEN_WIDTH {
            let win_map = if lcdc & 0x40 != 0 {
                BG_MAP_1_BASE
            } else {
                BG_MAP_0_BASE
            };
            // Match the existing CGB fetcher: WX <= 7 starts with window pixel
            // zero, and activating the window discards BG fine-scroll/fifo data.
            self.render_cgb_static_span::<TRACK_PRIORITY>(
                window_start..SCREEN_WIDTH,
                row_base,
                win_map,
                0,
                self.win_line_counter,
            );
            self.win_line_counter = self.win_line_counter.wrapping_add(1);
        }
    }

    fn render_cgb_static_span<const TRACK_PRIORITY: bool>(
        &mut self,
        screen: std::ops::Range<usize>,
        row_base: usize,
        map_base: usize,
        mut source_x: u8,
        source_y: u8,
    ) {
        let mut x = screen.start;
        let map_row = map_base + usize::from(source_y / 8) * 32;
        while x < screen.end {
            let tile_x = usize::from(source_x & 7);
            let map_addr = map_row + usize::from(source_x / 8);
            let tile = self.vram_read_for_render(0, map_addr);
            let attr = self.vram_read_for_render(1, map_addr);
            let tile_y = usize::from(if attr & 0x40 != 0 {
                7 - (source_y & 7)
            } else {
                source_y & 7
            });
            let bank = usize::from((attr >> 3) & 1);
            let addr =
                Self::bg_tile_row_plane_addr(tile, tile_y, self.mode3_lcdc_base & 0x10 != 0, false);
            let lo = self.vram_read_for_render(bank, addr);
            let hi = self.vram_read_for_render(bank, addr + 1);
            let key = u32::from(lo)
                | (u32::from(hi) << 8)
                | (u32::from(attr & 7) << 16)
                | (u32::from(attr & 0x20) << 14);
            let run = (8 - tile_x).min(screen.end - x);
            self.copy_cached_tile_row::<TRACK_PRIORITY>(key, row_base, x, tile_x, run);
            if TRACK_PRIORITY {
                self.line_priority[x..x + run].fill(attr & 0x80 != 0);
            }
            source_x = source_x.wrapping_add(run as u8);
            x += run;
        }
    }

    #[inline]
    fn copy_cached_tile_row<const TRACK_ZERO: bool>(
        &mut self,
        key: u32,
        row_base: usize,
        x: usize,
        tile_x: usize,
        run: usize,
    ) {
        let slot = ((key ^ (key >> 6) ^ (key >> 12)) as usize) & (TILE_ROW_CACHE_LEN - 1);
        if self.tile_row_cache[slot].key != key {
            self.decode_cached_tile_row(slot, key);
        }
        let row = &self.tile_row_cache[slot];
        if run == 8 {
            self.framebuffer[row_base + x..row_base + x + 8].copy_from_slice(&row.pixels);
            if TRACK_ZERO {
                self.line_color_zero[x..x + 8].copy_from_slice(&row.color_zero);
            }
        } else {
            self.framebuffer[row_base + x..row_base + x + run]
                .copy_from_slice(&row.pixels[tile_x..tile_x + run]);
            if TRACK_ZERO {
                self.line_color_zero[x..x + run]
                    .copy_from_slice(&row.color_zero[tile_x..tile_x + run]);
            }
        }
    }

    #[inline(never)]
    fn decode_cached_tile_row(&mut self, slot: usize, key: u32) {
        let lo = key as u8;
        let hi = (key >> 8) as u8;
        let dmg = key & (1 << 24) != 0;
        let colors = if dmg {
            let start = ((key >> 16) & 255) as usize * 4;
            &self.dmg_bg_color_table[start..start + 4]
        } else {
            let start = ((key >> 16) & 7) as usize * 4;
            &self.cgb_bg_color_table[start..start + 4]
        };
        let flipped = !dmg && key & (1 << 19) != 0;
        let row = &mut self.tile_row_cache[slot];
        for x in 0..8 {
            let bit = if flipped { x } else { 7 - x };
            let color = ((hi >> bit) & 1) << 1 | ((lo >> bit) & 1);
            row.pixels[x] = colors[usize::from(color)];
            row.color_zero[x] = color == 0;
        }
        row.key = key;
    }

    fn switched_lcd_double_speed(&self) -> bool {
        self.cgb_double_speed && !self.cgb_lcd_started_double_speed
    }

    fn oam_irq_lead(&self) -> u16 {
        if self.cgb_double_speed && !self.cgb_lcd_started_double_speed {
            3
        } else {
            2
        }
    }

    pub(crate) fn hblank_dma_request_dot(&self) -> u16 {
        u16::from(!self.cgb_double_speed || self.cgb_lcd_started_double_speed)
    }

    // The CPU and LCD retain their relative dot phase across STOP.
    // Restarting the LCD in double speed aligns it to the new M-cycle.
    fn cgb_register_phase(&self) -> u16 {
        if !self.cgb() {
            0
        } else if !self.cgb_double_speed {
            2
        } else {
            u16::from(self.cgb_lcd_started_double_speed)
        }
    }

    fn take_carried_window(&mut self) -> bool {
        // The transfer-start latch samples WIN_EN three dots into mode 3.
        std::mem::take(&mut self.dmg_window_start_pending)
            && self.mode3_lcdc_events[..self.mode3_lcdc_event_count]
                .iter()
                .take_while(|e| e.bus_dot.unwrap_or(e.t) <= 3)
                .last()
                .map_or(self.mode3_lcdc_base, |e| e.val)
                & 0x20
                != 0
    }

    fn needs_dot_fetcher(&self) -> bool {
        self.mode3_lcdc_event_count != 0
            || self.mode3_scx_event_count != 0
            || self.mode3_scy_event_count != 0
            || self.mode3_wx_event_count != 0
            || self.mode3_wy_event_count != 0
            || self.dmg_bgp_event_count != 0
            || self.dmg_obp0_event_count != 0
            || self.dmg_obp1_event_count != 0
    }

    fn scroll_at_dot(base: u8, events: &[Mode3RegEvent], dot: u16) -> u8 {
        events
            .iter()
            .rev()
            .find(|e| e.bus_dot.unwrap_or(e.t) <= dot)
            .map_or(base, |e| e.val)
    }

    /// Replay tile fetches and pixel output when CPU writes change the scanline.
    /// An OBJ waits for the BG high plane before taking the VRAM bus. The
    /// FIFO cannot advance the LCD while either fetcher is serving that OBJ.
    fn render_scanline_with_dot_fetcher<const TRACE: bool>(
        &mut self,
        trace: &mut Vec<SgbLcdEvent>,
    ) {
        let mut window = self.take_carried_window();
        let native = self.is_cgb_native_mode();
        let latch_y = self.cgb() && self.cgb_revision().supports_de_window();
        let mut lcdc = self.mode3_lcdc_base;
        let mut lcdc_events = self.mode3_lcdc_events[..self.mode3_lcdc_event_count]
            .iter()
            .peekable();
        let mut gate_events = lcdc_events.clone();
        let mut bg_gate = lcdc & 1 != 0;
        let mut obj_events = lcdc_events.clone();
        let mut window_events = lcdc_events.clone();
        let mut win_gate = lcdc & 0x20 != 0;
        let mut inhibit_window_insertion = false;
        let mut output_events = obj_events.clone();
        let mut output_gate = lcdc & 2 != 0;
        let mut obj_enabled = lcdc & 2 != 0;
        let early_rise = !self.cgb() && self.dmg_revision() == DmgRevision::RevB;
        let mut tile_glitch_dot = None;
        let mut plane_address = 0;
        let mut plane_tileset = false;
        let mut vram_latch = self.tile_data_latch;
        let scx_events = &self.mode3_scx_events[..self.mode3_scx_event_count];
        let scy_events = &self.mode3_scy_events[..self.mode3_scy_event_count];
        let mut fifo = PixelFifo::<u8>::new();
        if !self.cgb() {
            // The first name and both bitplanes are fetched twice. Pixels
            // from the initial fetch fill the FIFO during the hidden SCX
            // discard, before the visible copy of the first tile is fetched.
            let y = self.ly.wrapping_add(self.mode3_scy_base);
            let map = if lcdc & 8 == 0 {
                BG_MAP_0_BASE
            } else {
                BG_MAP_1_BASE
            } + usize::from(y / 8) * 32
                + usize::from(self.mode3_scx_base / 8);
            let tile = self.vram_read_for_render(0, map);
            let plane =
                Self::bg_tile_row_plane_addr(tile, usize::from(y & 7), lcdc & 0x10 != 0, false);
            let lo = self.vram_read_for_render(0, plane);
            let hi = self.vram_read_for_render(0, plane + 1);
            for bit in (0..8).rev() {
                fifo.push_back(((hi >> bit) & 1) * 2 + ((lo >> bit) & 1));
            }
            if TRACE {
                for (dot, address) in [(0, map), (2, plane), (4, plane + 1)] {
                    trace.push(SgbLcdEvent::VramRead {
                        dot,
                        address: address as u16,
                    });
                }
            }
        } else {
            for _ in 0..8 {
                fifo.push_back(0);
            }
        }
        let mut first_pop = true;

        let mut objects = self.line_sprites;
        let count = self.sprite_count;
        objects[..count].sort_unstable_by_key(|s| (s.x, s.oam_index));
        let mut row_data = [(0u8, 0u8, false); TOTAL_SPRITES];
        let obj_plane_phase = if self.cgb() {
            -(self.cgb_register_phase() as i16)
        } else {
            2
        };
        let mut next_obj = 0;
        let mut obj_dots = 0;
        let mut position: i16 = -16;
        let mut lcd_x = 0usize;
        let mut window_fetch_started = window;
        let mut phase = 0;
        let mut tile = 0;
        let mut attr = 0;
        let mut name_y = 0;
        let mut planes = [0; 2];
        let mut window_col = i16::from(window);
        let mut window_rows = u8::from(window);
        let mut window_line = self.win_line_counter;
        let wx_events = &self.mode3_wx_events[..self.mode3_wx_event_count];
        let line = usize::from(self.ly) * SCREEN_WIDTH;
        for t in 4..LINE_CYCLES {
            while let Some(ev) = lcdc_events.next_if(|ev| {
                ev.bus_dot.unwrap_or(ev.t) + self.cgb_register_phase()
                    <= t + 1 + u16::from(!self.cgb())
            }) {
                if self.cgb() && (lcdc ^ ev.val) & 0x10 != 0 {
                    tile_glitch_dot = Some(t);
                }
                lcdc = ev.val;
            }
            // The DMG output gate samples LCDC separately from the tile address
            // bus. On CPU B a rising edge reaches this gate one dot early.
            while let Some(ev) = gate_events.next_if(|ev| {
                ev.bus_dot.unwrap_or(ev.t) + u16::from(self.is_cgb_dmg_compat_mode())
                    <= t + u16::from(
                        !self.is_cgb_dmg_compat_mode()
                            && (position == 0 || (early_rise && ev.val & 1 != 0)),
                    )
            }) {
                bg_gate = ev.val & 1 != 0;
            }
            while let Some(ev) = output_events
                .next_if(|ev| ev.bus_dot.unwrap_or(ev.t) <= t + u16::from(position == 0))
            {
                output_gate = ev.val & 2 != 0;
            }
            let prev_gate = win_gate;
            while let Some(ev) = window_events
                .next_if(|ev| ev.bus_dot.unwrap_or(ev.t) + self.cgb_register_phase() <= t + 1)
            {
                if win_gate && ev.val & 0x20 == 0 && window_fetch_started {
                    inhibit_window_insertion = true;
                }
                win_gate = ev.val & 0x20 != 0;
            }
            let scx = Self::scroll_at_dot(self.mode3_scx_base, scx_events, t);
            // Window activation and the DMG late-match LCD clock hold follow
            // SameBoy v1.0.2 Core/display.c (Lior Halphon, MIT/Expat).
            // WX is latched one dot before the position comparator.
            let wx_t = t - 1;
            let wx = Self::scroll_at_dot(self.mode3_wx_base, wx_events, wx_t);
            let wx_changed = wx_events.iter().any(|e| e.bus_dot.unwrap_or(e.t) == wx_t);
            let late_match =
                !self.cgb() && wx < 166 && !wx_changed && position + 6 == i16::from(wx);
            let fractional_wx_zero = wx == 0 && scx & 7 != 0;
            if (native || lcdc & 1 != 0)
                && self.mode3_wy_match_dot.is_some_and(|start| t >= start)
                && (position == i16::from(wx) - 7
                    || (fractional_wx_zero && position == -16)
                    || late_match)
                && obj_dots == 0
                && !fifo.is_empty()
            {
                if !self.cgb() && wx == 166 {
                    self.dmg_window_start_pending = true;
                    if !window && win_gate {
                        window_rows = window_rows.wrapping_add(1);
                    }
                } else if !window && win_gate {
                    window = true;
                    window_fetch_started = true;
                    if late_match && (prev_gate || self.dmg_revision() == DmgRevision::RevB) {
                        lcd_x = lcd_x.saturating_sub(1);
                    }
                    window_line = self.win_line_counter.wrapping_add(window_rows);
                    window_rows = window_rows.wrapping_add(1);
                    window_col = 0;
                    fifo.clear();
                    phase = 0;
                    if fractional_wx_zero {
                        continue;
                    }
                }
            }
            // A new WX match on a window tile-name read inserts color zero.
            if window
                && !window_fetch_started
                && phase == 0
                && fifo.len() == 8
                && position + 7 == i16::from(wx)
            {
                fifo.push_front(0);
            }
            // WIN_EN drives the map address at the start of each tile fetch.
            // Pixels already in the FIFO finish shifting after the falling edge.
            if phase == 0 && lcdc & 0x20 == 0 {
                window = false;
            }
            let y = if window {
                window_line
            } else {
                self.ly
                    .wrapping_add(Self::scroll_at_dot(self.mode3_scy_base, scy_events, t + 1))
            };
            // DMG gates the fetcher itself with OBJ_EN. Turning it off
            // releases the bus and misses objects whose X match passes.
            while let Some(ev) = obj_events.next_if(|ev| ev.bus_dot.unwrap_or(ev.t) <= t + 1) {
                obj_enabled = ev.val & 2 != 0;
            }
            if !self.cgb() && !obj_enabled {
                obj_dots = 0;
                while next_obj < count && position.max(-8) == objects[next_obj].x {
                    next_obj += 1;
                }
            }
            let x_match = next_obj < count && position.max(-8) == objects[next_obj].x;
            if obj_dots == 0 && x_match && phase >= 5 && !fifo.is_empty() {
                next_obj += 1;
                obj_dots = 6;
            }
            if obj_dots != 0 {
                obj_dots -= 1;
                if matches!(obj_dots, 2 | 0) {
                    let sprite = objects[next_obj - 1];
                    let at = t.saturating_add_signed(obj_plane_phase);
                    let control = self.mode3_lcdc_events[..self.mode3_lcdc_event_count]
                        .iter()
                        .rev()
                        .find(|ev| ev.bus_dot.unwrap_or(ev.t) <= at)
                        .map_or(self.mode3_lcdc_base, |ev| ev.val);
                    let high = obj_dots == 0;
                    let addr = self.compute_obj_row_addr_from_lcdc(
                        sprite.y,
                        sprite.tile,
                        sprite.flags,
                        control,
                    );
                    let data = self.vram_read_for_render(
                        usize::from(native && sprite.flags & 8 != 0),
                        addr + usize::from(high),
                    );
                    let row = &mut row_data[sprite.oam_index];
                    if high {
                        row.1 = data;
                        row.2 = true;
                        vram_latch = data;
                    } else {
                        row.0 = data;
                    }
                }
                // The two initial OBJ clocks overlap the end of a BG fetch.
                if obj_dots < 4 {
                    continue;
                }
            } else if !x_match && let Some(pixel) = fifo.pop_front() {
                if TRACE {
                    if first_pop {
                        trace.push(SgbLcdEvent::StartClock(t + 2));
                        first_pop = false;
                    } else if position > 0 {
                        trace.push(SgbLcdEvent::ShiftClock(t + 2));
                    }
                }
                if position < -8 {
                    let next_scx = Self::scroll_at_dot(self.mode3_scx_base, scx_events, t + 1);
                    if position & 7 == i16::from(scx & 7)
                        && (self.cgb() || (scx ^ next_scx) & 7 == 0)
                    {
                        position = -8;
                    } else if position == -9 {
                        position = -17;
                    }
                }
                window_fetch_started = false;
                if position >= 0 {
                    let x = lcd_x;
                    lcd_x += 1;
                    let id = if !native && !bg_gate { 0 } else { pixel & 3 };
                    if x == SCREEN_WIDTH - 1 {
                        self.dmg_final_bg_color =
                            (!self.cgb() && t + 1 >= self.mode3_target_cycles).then_some(id);
                    }
                    self.framebuffer[line + x] = if native {
                        self.cgb_bg_color_from_color_id((pixel >> 2) & 7, id)
                    } else {
                        let bgp = self.dmg_bgp_at_dot(t + 1, x);
                        self.dmg_bg_color_table[usize::from(bgp) * 4 + usize::from(id)]
                    };
                    if self.dmg_obp0_event_count != 0 || self.dmg_obp1_event_count != 0 {
                        // Palette RAM drives the LCD on the dot after the FIFO pop.
                        self.dmg_line_mode3_t_at_pixel[x] = t + 1;
                    }
                    // In native CGB mode LCDC.0 drops BG priority at the
                    // pixel mux, leaving the actual color on the LCD.
                    self.line_color_zero[x] = id == 0 || (native && lcdc & 1 == 0);
                    self.line_priority[x] = pixel & 0x80 != 0;
                    self.cgb_line_obj_enabled[x] = if self.cgb() {
                        lcdc & 2 != 0
                    } else {
                        output_gate
                    };
                }
                position += 1;
                if lcd_x == SCREEN_WIDTH {
                    break;
                }
            }

            match phase {
                0 => {
                    name_y = y;
                    let scx = Self::scroll_at_dot(
                        self.mode3_scx_base,
                        scx_events,
                        (t + 1).saturating_sub(self.cgb_register_phase()),
                    );
                    let col = if window {
                        window_col
                    } else if position < -8 {
                        i16::from(scx >> 3)
                    } else {
                        (i16::from(scx) + position + 8
                            - i16::from(self.cgb() && !x_match && obj_dots == 0))
                            >> 3
                    };
                    let map_bit = if window { 0x40 } else { 0x08 };
                    let base = if lcdc & map_bit == 0 {
                        BG_MAP_0_BASE
                    } else {
                        BG_MAP_1_BASE
                    };
                    let addr = base + usize::from(y >> 3) * 32 + (col & 31) as usize;
                    tile = self.vram_read_for_render(0, addr);
                    if TRACE {
                        trace.push(SgbLcdEvent::VramRead {
                            dot: t + 2,
                            address: addr as u16,
                        });
                    }
                    attr = if native {
                        self.vram_read_for_render(1, addr)
                    } else {
                        0
                    };
                }
                2 | 4 => {
                    let row = if latch_y { name_y } else { y };
                    let row = usize::from((if attr & 0x40 != 0 { !row } else { row }) & 7);
                    let high = phase == 4;
                    plane_tileset = lcdc & 0x10 != 0;
                    plane_address = Self::bg_tile_row_plane_addr(tile, row, plane_tileset, high);
                    if TRACE {
                        trace.push(SgbLcdEvent::VramRead {
                            dot: t + 2,
                            address: plane_address as u16,
                        });
                    }
                }
                _ => {}
            }
            if matches!(phase, 3 | 5) {
                let high = phase == 5;
                let bank = usize::from(attr & 8 != 0);
                let data = self.vram_read_for_render(bank, plane_address);
                let conflict = tile_glitch_dot == Some(t);
                planes[usize::from(high)] = if !conflict {
                    data
                } else if !plane_tileset {
                    vram_latch
                } else if self.cgb_revision() == CgbRevision::RevD {
                    // On revision D the data bus stays on VRAM. The
                    // new pattern table drives A12 and both plane strobes
                    // read the low byte when TILE_SEL falls.
                    let signed_base = if tile < 0x80 { 0x1000 } else { 0 };
                    self.vram_read_for_render(bank, (plane_address | signed_base) & !1)
                } else if tile & 0x80 == 0 {
                    tile
                } else {
                    data
                };
                if plane_tileset && (high || conflict) {
                    vram_latch = data;
                }
            }
            if phase >= 5 {
                if !fifo.is_empty() {
                    phase = 6;
                    continue;
                }
                // On DMG a latched WY match still reaches the FIFO push
                // comparator with WIN_EN clear. If WX matches the next
                // output position, one color-zero pixel precedes this tile.
                if !self.cgb()
                    && !inhibit_window_insertion
                    && !win_gate
                    && self.mode3_wy_match_dot.is_some_and(|start| t >= start)
                    && position == i16::from(wx) - 7
                {
                    fifo.push_back(0);
                    phase = 6;
                    continue;
                }
                if window {
                    window_col += 1;
                }
                for i in 0..8 {
                    let bit = if attr & 0x20 == 0 { 7 - i } else { i };
                    let id = ((planes[0] >> bit) & 1) | (((planes[1] >> bit) & 1) << 1);
                    fifo.push_back(id | ((attr & 7) << 2) | (attr & 0x80));
                }
                phase = 0;
                continue;
            }
            phase += 1;
        }
        self.win_line_counter = self.win_line_counter.wrapping_add(window_rows);
        self.tile_data_latch = vram_latch;
        if self.mode3_obj_data_stable {
            for sprite in &mut self.line_sprites[..self.sprite_count] {
                (sprite.obj_lo, sprite.obj_hi, sprite.obj_data_valid) = row_data[sprite.oam_index];
            }
        }
    }

    // Independent scalar reference for the static tile-row cache.
    #[cfg(test)]
    fn render_bg_window_scanline_lcdc_fetcher_dots(&mut self) {
        #[derive(Clone, Copy, Default)]
        struct FifoPixel {
            color_id: u8,
            palette: u8,
            priority: bool,
        }

        let mut lcdc_cur = self.mode3_lcdc_base;
        let mut event_idx = 0usize;
        let events = &self.mode3_lcdc_events[..self.mode3_lcdc_event_count];

        let scx = if self.mode3_scx_event_count > 0 {
            self.mode3_scx_base
        } else {
            self.scx
        };
        let scy = self.scy;
        let ly = self.ly;
        let row_base = ly as usize * SCREEN_WIDTH;
        let track_sprite_priority = self.sprite_count > 0;

        // At most eight queued pixels can receive another eight-pixel row.
        // The shared 32-slot FIFO therefore needs no allocation or growth.
        let mut fifo = PixelFifo::<FifoPixel>::new();

        let mut out_x: usize = 0;
        let mut discard: u8 = scx & 7;

        let mut fetcher_step: u8 = 0;
        let mut fetcher_subdot: u8 = 0;
        let mut tile_fetch_index: u16 = 0;

        let mut cur_tile: u8 = 0;
        let mut cur_attr: u8 = 0;
        let mut cur_lo: u8 = 0;
        let mut cur_hi: u8 = 0;
        let mut tile_data_glitch_t = None;
        let bg_y = ly.wrapping_add(scy);
        let bg_tile_row = ((bg_y / 8) & 31) as usize;
        let bg_tile_y_raw = (bg_y & 7) as usize;

        let mut window_active = false;
        let mut window_drawn = false;
        let wx = self.wx;
        let window_eligible = self.wy_matched && wx <= WINDOW_X_MAX;
        let window_tile_y_raw = (self.win_line_counter & 7) as usize;
        let window_tile_row = ((self.win_line_counter / 8) & 31) as usize;

        // The first BG name/data/push sequence follows four startup dots.
        // A left-edge OBJ fetch adds six more dots. Replacing the startup
        // delay with the OBJ delay loses four dots and misaligns the TILE_SEL
        // bitplane writes in cgb-acid-hell after an LYC-triggered HALT.
        let mut stall_dots: u8 = 4;
        if (self.mode3_lcdc_base & 0x02) != 0
            && self.sprite_count > 0
            && self.line_sprites[..self.sprite_count]
                .iter()
                .any(|s| s.x <= 0)
        {
            stall_dots += 6;
        }

        // In the real hardware the pixel pipeline always produces 160 output pixels.
        // Our simplified fetcher model can under-produce if the mode 3 duration is
        // shortened or if we start late (e.g. due to SCX discard + FIFO warmup).
        // If we leave pixels untouched, stale framebuffer content shows up as a
        // right-edge strip that looks like tearing during scrolling.
        let max_dots = self
            .mode3_target_cycles
            .max(MODE3_CYCLES)
            .saturating_add(64);

        let mut t: u16 = 0;
        while out_x < SCREEN_WIDTH && t < max_dots {
            while event_idx < events.len() && events[event_idx].t == t {
                let old = lcdc_cur;
                lcdc_cur = events[event_idx].val;

                if ((old ^ lcdc_cur) & 0x10) != 0 {
                    let old_sel = (old & 0x10) != 0;
                    let new_sel = (lcdc_cur & 0x10) != 0;

                    // On CGB hardware a falling TILE_SEL edge coincident with
                    // a bitplane read substitutes the tile number for that byte.
                    // It can affect either plane (AGE), and must not carry over
                    // into a later fetch (cgb-acid-hell).
                    if self.cgb() && old_sel && !new_sel {
                        tile_data_glitch_t = Some(t);
                    }
                }

                event_idx += 1;
            }

            if !window_active
                && window_eligible
                && (lcdc_cur & 0x20) != 0
                && out_x < SCREEN_WIDTH
                && (out_x as i16 + 7) >= wx as i16
            {
                window_active = true;
                window_drawn = true;
                // The window layer is not affected by SCX fine-scroll.
                // If the window starts at or before X=0 (WX<=7), applying the
                // background discard here causes the window to appear to lag and
                // "catch up" when SCX changes.
                discard = 0;
                fifo.clear();
                fetcher_step = 0;
                fetcher_subdot = 0;
                tile_fetch_index = 0;
                cur_tile = 0;
                cur_attr = 0;
                cur_lo = 0;
                cur_hi = 0;
                tile_data_glitch_t = None;
            }

            if stall_dots > 0 {
                stall_dots -= 1;
            } else if fifo.len() <= 8 {
                if fetcher_subdot == 1 {
                    let tile_map_base = if window_active {
                        if lcdc_cur & 0x40 != 0 {
                            BG_MAP_1_BASE
                        } else {
                            BG_MAP_0_BASE
                        }
                    } else if lcdc_cur & 0x08 != 0 {
                        BG_MAP_1_BASE
                    } else {
                        BG_MAP_0_BASE
                    };

                    let tile_row = if window_active {
                        window_tile_row
                    } else {
                        bg_tile_row
                    };

                    let tile_col = if window_active {
                        (tile_fetch_index & 31) as usize
                    } else {
                        // Fine-scroll discard is latched at line start, but
                        // each tile address samples SCX again. Preserve the
                        // carry when a write also changes its low three bits.
                        let fetch_scx = Self::mode3_reg_value_at_t(
                            scx,
                            &self.mode3_scx_events,
                            self.mode3_scx_event_count,
                            t,
                        );
                        let pixel = i32::from(fetch_scx) - i32::from(scx & 7)
                            + i32::from(tile_fetch_index) * 8
                            + i32::from(!self.cgb());
                        ((pixel >> 3) & 31) as usize
                    };

                    let map_addr = tile_map_base + tile_row * 32 + tile_col;

                    macro_rules! cgb_tile_plane_addr {
                        ($high:expr) => {{
                            let tile_y_raw = if window_active {
                                window_tile_y_raw
                            } else {
                                bg_tile_y_raw
                            };
                            let tile_y = if (cur_attr & 0x40) != 0 {
                                7usize.saturating_sub(tile_y_raw)
                            } else {
                                tile_y_raw
                            };
                            let bank = if (cur_attr & 0x08) != 0 { 1 } else { 0 };
                            let addr = Self::bg_tile_row_plane_addr(
                                cur_tile,
                                tile_y,
                                (lcdc_cur & 0x10) != 0,
                                $high,
                            );
                            (bank, addr)
                        }};
                    }

                    match fetcher_step {
                        0 => {
                            cur_tile = self.vram_read_for_render(0, map_addr);
                            cur_attr = if self.is_cgb_native_mode() {
                                self.vram_read_for_render(1, map_addr)
                            } else {
                                0
                            };
                        }
                        1 => {
                            let (bank, addr) = cgb_tile_plane_addr!(false);
                            cur_lo = if tile_data_glitch_t == Some(t) {
                                cur_tile
                            } else {
                                self.vram_read_for_render(bank, addr)
                            };
                        }
                        2 => {
                            let (bank, addr) = cgb_tile_plane_addr!(true);
                            cur_hi = if tile_data_glitch_t == Some(t) {
                                cur_tile
                            } else {
                                self.vram_read_for_render(bank, addr)
                            };
                            tile_data_glitch_t = None;
                        }
                        3 => {
                            let palette = cur_attr & 0x07;
                            let priority = (cur_attr & 0x80) != 0;
                            let x_flip = (cur_attr & 0x20) != 0;
                            for i in 0..8u8 {
                                let bit = if x_flip { i } else { 7 - i };
                                let color_id = (((cur_hi >> bit) & 1) << 1) | ((cur_lo >> bit) & 1);
                                fifo.push_back(FifoPixel {
                                    color_id,
                                    palette,
                                    priority,
                                });
                            }
                            tile_fetch_index = tile_fetch_index.wrapping_add(1);
                        }
                        _ => {}
                    }
                }

                fetcher_subdot ^= 1;
                if fetcher_subdot == 0 {
                    fetcher_step = (fetcher_step + 1) % 4;
                }
            }

            if let Some(pix) = fifo.pop_front() {
                if discard > 0 {
                    discard -= 1;
                } else if out_x < SCREEN_WIDTH {
                    if track_sprite_priority {
                        self.cgb_line_obj_enabled[out_x] = (lcdc_cur & 0x02) != 0;
                    }
                    let color = if self.is_cgb_native_mode() {
                        self.cgb_bg_color_from_color_id(pix.palette, pix.color_id)
                    } else {
                        self.dmg_bg_color_table
                            [usize::from(self.dmg_line_bgp_base) * 4 + usize::from(pix.color_id)]
                    };
                    self.framebuffer[row_base + out_x] = color;
                    if out_x == SCREEN_WIDTH - 1 {
                        self.dmg_final_bg_color = (!self.cgb()).then_some(pix.color_id);
                    }
                    if track_sprite_priority {
                        self.line_priority[out_x] = pix.priority;
                        self.line_color_zero[out_x] = pix.color_id == 0;
                    }
                    out_x += 1;

                    if window_active {
                        window_drawn = true;
                    }
                }
            }
            if out_x >= SCREEN_WIDTH {
                break;
            }

            t = t.saturating_add(1);
        }

        if window_drawn {
            self.win_line_counter = self.win_line_counter.wrapping_add(1);
        }
    }

    fn dmg_startup_stage_bounds(stage: usize) -> (u16, u16) {
        match stage {
            0 => (0, DMG_STARTUP_STAGE0_END),
            1 => (DMG_STARTUP_STAGE0_END, DMG_STARTUP_STAGE1_END),
            2 => (DMG_STARTUP_STAGE1_END, DMG_STARTUP_STAGE2_END),
            3 => (DMG_STARTUP_STAGE2_END, DMG_STARTUP_STAGE3_END),
            4 => (DMG_STARTUP_STAGE3_END, DMG_STARTUP_STAGE4_END),
            5 => (DMG_STARTUP_STAGE4_END, DMG_STARTUP_STAGE5_END),
            _ => (DMG_STARTUP_STAGE5_END, DMG_STARTUP_STAGE5_END),
        }
    }

    fn dmg_startup_stage_for_cycle(cycle: u16) -> usize {
        if cycle < DMG_STARTUP_STAGE0_END {
            0
        } else if cycle < DMG_STARTUP_STAGE1_END {
            1
        } else if cycle < DMG_STARTUP_STAGE2_END {
            2
        } else if cycle < DMG_STARTUP_STAGE3_END {
            3
        } else if cycle < DMG_STARTUP_STAGE4_END {
            4
        } else if cycle < DMG_STARTUP_STAGE5_END {
            5
        } else {
            6
        }
    }

    fn handle_dmg_startup(&mut self, mut prev_cycle: u16, mut new_cycle: u16, _if_reg: &mut u8) {
        if new_cycle > DMG_STARTUP_STAGE5_END {
            new_cycle = DMG_STARTUP_STAGE5_END;
        }

        while prev_cycle < new_cycle {
            let stage = Self::dmg_startup_stage_for_cycle(prev_cycle);
            self.dmg_startup_stage = Some(stage);
            let (stage_start, stage_end) = Self::dmg_startup_stage_bounds(stage);
            let segment_end = new_cycle.min(stage_end);
            if prev_cycle == stage_start {
                self.update_lyc_compare();
                #[cfg(feature = "ppu-trace")]
                ppu_trace!(
                    "startup stage={} start ly={} lyc={} lyc_eq_ly={} stat={:02X}",
                    stage,
                    self.ly,
                    self.lyc,
                    self.lyc_eq_ly,
                    (self.stat & 0x78)
                        | 0x80
                        | (self.mode & 0x03)
                        | if self.lyc_eq_ly { 0x04 } else { 0 }
                );
            }
            #[cfg(feature = "ppu-trace")]
            ppu_trace!(
                "startup segment prev={} end={} stage={} ly={}",
                prev_cycle,
                segment_end,
                stage,
                self.ly
            );

            match stage {
                0 => {
                    self.set_mode(MODE_HBLANK);
                    self.mode_clock = segment_end - stage_start;
                    if segment_end == stage_end {
                        self.set_mode(MODE_TRANSFER);
                        self.mode_clock = 0;
                    }
                }
                1 => {
                    self.set_mode(MODE_TRANSFER);
                    self.mode_clock = segment_end - stage_start;
                    if segment_end == stage_end {
                        self.render_scanline();
                        self.set_mode(MODE_HBLANK);
                        self.mode_clock = 0;
                    }
                }
                2 => {
                    self.set_mode(MODE_HBLANK);
                    self.mode_clock = segment_end - stage_start;
                    if self.ly == 0
                        && prev_cycle < DMG_STAGE2_LY1_TICK
                        && segment_end >= DMG_STAGE2_LY1_TICK
                    {
                        self.ly = 1;
                        self.ly_for_comparison = 1;
                        self.dmg_startup_cycle = Some(DMG_STAGE2_LY1_TICK);
                        self.update_lyc_compare();
                        #[cfg(feature = "ppu-trace")]
                        ppu_trace!("startup ly->1 at {}", DMG_STAGE2_LY1_TICK);
                    }
                    if segment_end == stage_end {
                        self.set_mode(MODE_OAM);
                        self.mode_clock = 0;
                        self.dmg_startup_cycle = Some(segment_end);
                        self.update_lyc_compare();
                    }
                }
                3 => {
                    self.set_mode(MODE_OAM);
                    self.mode_clock = segment_end - stage_start;
                    if self.ly == 0
                        && prev_cycle < DMG_STAGE2_LY1_TICK
                        && segment_end >= DMG_STAGE2_LY1_TICK
                    {
                        self.ly = 1;
                        self.ly_for_comparison = 1;
                        self.update_lyc_compare();
                        #[cfg(feature = "ppu-trace")]
                        ppu_trace!("startup ly->1 at {}", DMG_STAGE2_LY1_TICK);
                    }
                    if segment_end == stage_end {
                        self.set_mode(MODE_TRANSFER);
                        self.mode_clock = 0;
                    }
                }
                4 => {
                    self.set_mode(MODE_TRANSFER);
                    self.mode_clock = segment_end - stage_start;
                    if segment_end == stage_end {
                        self.render_scanline();
                        self.set_mode(MODE_HBLANK);
                        self.mode_clock = 0;
                    }
                }
                5 => {
                    self.set_mode(MODE_HBLANK);
                    self.mode_clock = segment_end - stage_start;
                    if self.ly == 1
                        && prev_cycle < DMG_STAGE5_LY2_TICK
                        && segment_end >= DMG_STAGE5_LY2_TICK
                    {
                        self.ly = 2;
                        self.ly_for_comparison = 2;
                        self.update_lyc_compare();
                        self.dmg_post_startup_line2 = true;
                        #[cfg(feature = "ppu-trace")]
                        ppu_trace!("startup ly->2 at {}", DMG_STAGE5_LY2_TICK);
                    }
                    if segment_end == stage_end {
                        self.set_mode(MODE_OAM);
                        self.mode_clock = 0;
                        self.dmg_startup_stage = None;
                    }
                }
                _ => {}
            }

            prev_cycle = segment_end;
            self.dmg_startup_cycle = Some(segment_end);
        }

        if new_cycle < DMG_STARTUP_STAGE5_END {
            self.dmg_startup_stage = Some(Self::dmg_startup_stage_for_cycle(new_cycle));
        } else {
            self.dmg_startup_stage = None;
        }
    }

    fn update_stat_irq(&mut self, if_reg: &mut u8) {
        self.sample_stat_irq(if_reg, false);
    }

    fn sample_stat_irq(&mut self, if_reg: &mut u8, lcd_clock: bool) {
        let match_line = if self.cgb_double_speed
            && self.mode == MODE_HBLANK
            && !self.cgb_lcd_startup
            && self.mode_clock + self.lyc_irq_lead() >= self.mode0_target_cycles
        {
            Some(self.next_visible_ly())
        } else if self.cgb_double_speed && self.mode == MODE_VBLANK {
            if self.ly < 153 && self.mode_clock + self.lyc_irq_lead() >= MODE1_CYCLES {
                Some(self.ly + 1)
            } else if self.ly == 153 && self.mode_clock + self.lyc_irq_lead() >= 8 {
                Some(0)
            } else {
                None
            }
        } else {
            None
        };
        // The previous LYC drops out of the interrupt gate before the
        // physical counter advances. STAT.2 has a separate read latch.
        let previous_match_closed = self.cgb()
            && match self.mode {
                MODE_HBLANK => {
                    !self.cgb_lcd_startup
                        && self.mode_clock + 2 >= self.mode0_target_cycles
                        && self.lyc != self.next_visible_ly()
                        // FF45 drives the comparator input during the write,
                        // before the new register value is available for reads.
                        && !self.pending_reg_writes[..self.pending_reg_write_count].iter().any(|write|
                            write.addr == 0xff45 && write.val == self.next_visible_ly()
                        )
                }
                MODE_VBLANK if self.ly == 153 => (6..8).contains(&self.mode_clock),
                MODE_VBLANK => self.mode_clock + self.lyc_irq_lead() >= MODE1_CYCLES,
                _ => false,
            };
        let compare = self.held_lyc_irq_match.unwrap_or(self.lyc_eq_ly) && !previous_match_closed;
        let coincidence = (compare || match_line == Some(self.lyc)) && self.stat & 0x40 != 0;
        let mode_signal = match self.mode {
            _ if !self.lcd_enabled() => false,
            MODE_HBLANK => {
                // The LCD-enable interval reads as mode 0, but does not
                // assert the HBlank source. Coincidence can still assert STAT.
                let next_oam = self.mode_clock + self.oam_irq_lead() >= self.mode0_target_cycles;
                if self.cgb_lcd_startup {
                    false
                } else if !next_oam {
                    self.stat & 0x08 != 0
                } else if self.ly == 143 {
                    let left = self.mode0_target_cycles.saturating_sub(self.mode_clock);
                    if self.switched_lcd_double_speed() && left <= 1 {
                        self.stat & 0x10 != 0
                    } else {
                        self.stat & 0x08 != 0 && (!self.cgb() || left > 2 || self.stat_irq_line)
                    }
                } else {
                    // On DMG the HBlank source still drives the shared STAT
                    // line on the first dot of the OAM pulse. Switching the
                    // enabled source on this dot leaves the line high.
                    self.stat & 0x20 != 0
                        || (!self.cgb()
                            && self.mode_clock + 2 == self.mode0_target_cycles
                            && self.stat_irq_line
                            && self.stat & 0x08 != 0)
                }
            }
            MODE_TRANSFER if self.mode_clock >= self.hblank_irq_dot() => self.stat & 0x08 != 0,
            MODE_VBLANK
                if self.cgb()
                    && self.ly == 153
                    && self.mode_clock + 1 + u16::from(self.switched_lcd_double_speed())
                        >= MODE1_CYCLES =>
            {
                let oam = self.switched_lcd_double_speed()
                    && self.stat & 0x20 != 0
                    && (self.mode_clock + 1 >= MODE1_CYCLES || self.stat_irq_line);
                // The comparator input sees a pending write on the dot
                // before FF45 latches. A simultaneous VBlank release leaves
                // the shared line high until the new coincidence takes over.
                let lyc_handoff = self.stat_irq_line
                    && self.stat & 0x50 == 0x50
                    && self.pending_reg_writes[..self.pending_reg_write_count]
                        .iter()
                        .any(|w| w.addr == 0xff45 && w.val == 0 && w.delay == 1);
                oam || lyc_handoff
            }
            MODE_VBLANK => {
                self.stat & 0x10 != 0
                    && (!self.cgb()
                        || self.ly != 153
                        || self.mode_clock + 2 < MODE1_CYCLES
                        || self.stat_irq_line)
            }
            // The mode-2 source is an entry pulse, not a level lasting
            // through OAM scan. Enabling it halfway through mode 2 must
            // wait for the next scanline (AGE stat-int).
            MODE_OAM => {
                self.mode_clock == 0
                    && (lcd_clock || !self.cgb())
                    && self.stat & 0x20 != 0
                    && (!self.cgb()
                        || self.ly != 0
                        || self.stat & 0x10 == 0
                        || (!self.cgb_double_speed && !self.first_oam_masked_by_vblank))
            }
            _ => false,
        };
        let glitch_pending = if self.is_cgb_native_mode() {
            false
        } else {
            self.dmg_mode2_vblank_irq_pending
        };
        let glitch = glitch_pending && self.stat & 0x20 != 0;
        self.dmg_mode2_vblank_irq_pending = false;
        let current = coincidence || mode_signal;
        let masked_hblank = self.hblank_stat_blocked
            && lcd_clock
            && self.stat & 8 != 0
            && ((self.mode == MODE_HBLANK && self.mode_clock == 0)
                || (self.mode == MODE_TRANSFER && self.mode_clock == self.hblank_irq_dot()));
        if (current && !self.stat_irq_line && !masked_hblank) || glitch {
            *if_reg |= 0x02;
        }
        self.stat_irq_line = (current && self.mode != MODE_OAM) || coincidence || glitch;
        self.stat_irq_dirty = false;
    }
}

impl Default for Ppu {
    fn default() -> Self {
        Self::new(Model::default())
    }
}

#[cfg(test)]
#[path = "../tests/unit/ppu/mode3_timing_tests.rs"]
mod mode3_timing_tests;

#[cfg(test)]
#[path = "../tests/unit/ppu/lcd_off_frame_timing_tests.rs"]
mod lcd_off_frame_timing_tests;

#[cfg(test)]
#[path = "../tests/unit/ppu/step_fast_path_tests.rs"]
mod step_fast_path_tests;

#[cfg(test)]
#[path = "../tests/unit/ppu/ppu.rs"]
mod ppu_tests;
