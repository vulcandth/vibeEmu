//! Optional diagnostics for the CPU bus, LCD registers and DMG sprite fetches.
//! All records use the host's log sink. Observing a transition must never
//! advance a clock, read a CPU-facing register or change a checkpoint.
use super::{OamBugAccess, Ppu, SCREEN_HEIGHT};
use std::ops::RangeInclusive;
use std::sync::OnceLock;

fn enabled(key: &str) -> bool {
    std::env::var(key).is_ok_and(|s| {
        let s = s.trim();
        !(s.is_empty() || s == "0" || s.eq_ignore_ascii_case("false"))
    })
}

fn frames(prefix: &str) -> RangeInclusive<u64> {
    let bound = |suffix| {
        std::env::var(format!("{prefix}_FRAME_{suffix}"))
            .ok()?
            .trim()
            .parse()
            .ok()
    };
    bound("MIN").unwrap_or(0)..=bound("MAX").unwrap_or(u64::MAX)
}

fn lines(spec: &str) -> [bool; SCREEN_HEIGHT] {
    let mut selected = [false; SCREEN_HEIGHT];
    for item in spec.split(',') {
        let (first, last) = item.split_once('-').unwrap_or((item, item));
        if let (Ok(a), Ok(b)) = (first.trim().parse::<usize>(), last.trim().parse::<usize>()) {
            let bounds = a.min(b)..=a.max(b).min(SCREEN_HEIGHT - 1);
            if let Some(range) = selected.get_mut(bounds) {
                range.fill(true);
            }
        }
    }
    selected
}

struct Filter {
    lines: [bool; SCREEN_HEIGHT],
    frames: RangeInclusive<u64>,
}

impl Filter {
    fn load(prefix: &str, switch: &str) -> Self {
        let lines = if enabled(switch) {
            std::env::var(format!("{prefix}_LINES"))
                .map(|s| lines(&s))
                .unwrap_or([true; SCREEN_HEIGHT])
        } else {
            [false; SCREEN_HEIGHT]
        };
        Self {
            lines,
            frames: frames(prefix),
        }
    }

    fn matches(&self, ppu: &Ppu) -> bool {
        self.lines.get(usize::from(ppu.ly)) == Some(&true)
            && self.frames.contains(&ppu.frame_counter)
    }
}

struct Settings {
    lcdc: bool,
    oam: bool,
    frames: RangeInclusive<u64>,
    lcd: Filter,
    scx: Filter,
    sprites: Filter,
}

fn settings() -> &'static Settings {
    static SETTINGS: OnceLock<Settings> = OnceLock::new();
    SETTINGS.get_or_init(|| Settings {
        lcdc: enabled("VIBEEMU_TRACE_LCDC"),
        oam: enabled("VIBEEMU_TRACE_OAMBUG"),
        frames: frames("VIBEEMU_TRACE"),
        lcd: Filter::load(
            "VIBEEMU_TRACE_LCD_REG_WRITES",
            "VIBEEMU_TRACE_LCD_REG_WRITES_ALL",
        ),
        scx: Filter::load("VIBEEMU_TRACE_SCX_WRITES", "VIBEEMU_TRACE_SCX_WRITES_ALL"),
        sprites: Filter::load("VIBEEMU_TRACE_OBJ_DEBUG", "VIBEEMU_TRACE_OBJ_DEBUG"),
    })
}

impl Ppu {
    pub(crate) fn trace_lcdc_write(&self, pc: Option<u16>, old: u8, new: u8) {
        if settings().lcdc {
            core_trace!(target: "vibe_emu_core::lcdc",
                "LCDC write pc={pc:04X?} old={old:02X} new={new:02X} ly={} mode={} dot={}",
                self.ly, self.mode, self.mode_clock);
        }
    }

    pub(super) fn trace_oam_row(&self, addr: u16, access: OamBugAccess, row: usize) {
        if settings().oam {
            core_trace!(target: "vibe_emu_core::oambug",
                "addr={addr:04X} access={access:?} row={row} ly={} mode_clock={}", self.ly, self.mode_clock);
        }
    }

    pub(super) fn trace_register(&self, addr: u16, old: u8, new: u8) {
        let cfg = settings();
        let (tag, filter) = if addr == 0xff43 {
            ("SCXWR", &cfg.scx)
        } else {
            ("LCDWR", &cfg.lcd)
        };
        if filter.matches(self) && cfg.frames.contains(&self.frame_counter) {
            core_trace!(target: "vibe_emu_core::ppu",
                "{tag} frame={} ly={} mode={} mode_clock={} mode3_target={} reg={addr:04X} old={old:02X} new={new:02X} scx={} wx={} wy={} lcdc={:02X}",
                self.frame_counter, self.ly, self.mode, self.mode_clock,
                self.mode3_target_cycles, self.scx, self.wx, self.wy, self.lcdc);
        }
    }

    pub(super) fn trace_sprites(&self) {
        let cfg = settings();
        if !cfg.sprites.matches(self) || !cfg.frames.contains(&self.frame_counter) {
            return;
        }
        core_trace!(target: "vibe_emu_core::ppu",
            "OBJDBG_LINE frame={} ly={} scx={} mode3_target={} lcdc_base={:02X} lcdc_now={:02X}",
            self.frame_counter, self.ly, self.scx, self.mode3_target_cycles, self.mode3_lcdc_base, self.lcdc);
        for ev in &self.mode3_lcdc_events[..self.mode3_lcdc_event_count] {
            core_trace!(target: "vibe_emu_core::ppu",
                "OBJDBG_EVT t={} x={} val={:02X} fetcher_state={} bg_fifo={}",
                ev.t, ev.x, ev.val, ev.fetcher_state, ev.bg_fifo);
        }
        for s in &self.line_sprites[..self.sprite_count] {
            core_trace!(target: "vibe_emu_core::ppu",
                "OBJDBG_SPR oam={} x={} y={} tile={:02X} flags={:02X} fetched={} valid={} fetch_t={:?} row={:04X?} lo={:02X} hi={:02X}",
                s.oam_index, s.x, s.y, s.tile, s.flags, s.fetched, s.obj_data_valid,
                s.fetch_t_valid.then_some(s.fetch_t), s.obj_row_valid.then_some(s.obj_row_addr), s.obj_lo, s.obj_hi);
        }
    }
}
