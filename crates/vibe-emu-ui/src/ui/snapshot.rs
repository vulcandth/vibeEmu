use vibe_emu_core::gameboy::GameBoy;

pub use vibe_emu_core::debug::CpuSnapshot;
use vibe_emu_core::{
    cartridge::{MapperKind, Mbc6Mapping},
    debug::Region,
    gameboy::{BankMatch, FrameSource},
};

#[derive(Clone, Debug, Default)]
pub struct PpuSnapshot {
    pub frame_counter: u64,
    pub native_color: bool,
    pub dmg_colors: [u32; 4],
    pub cgb: bool,

    pub lcdc: u8,
    pub stat: u8,
    pub scy: u8,
    pub scx: u8,
    pub ly: u8,
    pub bgp: u8,
    pub obp0: u8,
    pub obp1: u8,

    pub vram0: Vec<u8>,
    pub vram1: Vec<u8>,
    pub oam: Vec<u8>,
    pub framebuffer: Vec<u32>,

    /// CGB BG palette colors as 0x00RRGGBB.
    pub cgb_bg_colors: [[u32; 4]; 8],
    /// CGB OBJ palette colors as 0x00RRGGBB.
    pub cgb_ob_colors: [[u32; 4]; 8],
}

impl PpuSnapshot {
    pub fn vram_bank(&self, bank: usize) -> &[u8] {
        match bank {
            0 => &self.vram0,
            _ => &self.vram1,
        }
    }

    pub fn obp(&self, which: u8) -> u8 {
        match which {
            0 => self.obp0,
            _ => self.obp1,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct UiSnapshot {
    pub cpu: CpuSnapshot,
    pub sound: Option<std::sync::Arc<crate::sound::Snapshot>>,
    pub ppu: PpuSnapshot,
    pub debugger: DebuggerSnapshot,
}

/// A physical ROM page shown in one CPU address window, without an MBC write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RomWindow {
    pub bank: u16,
    start: usize,
    size: usize,
}

impl RomWindow {
    pub fn contains(self, addr: u16) -> bool {
        (self.start..self.start + self.size).contains(&usize::from(addr))
    }

    fn offset(self) -> usize {
        usize::from(self.bank) * self.size
    }
}

#[derive(Clone, Debug)]
pub struct DebuggerSnapshot {
    pub paused: bool,
    pub if_reg: u8,
    pub ie_reg: u8,
    pub active_rom_bank: u16,
    pub lower_rom_bank: u16,
    rom: Option<(MapperKind, usize)>,
    pub(crate) preview: Option<RomWindow>,
    pub mbc6: Option<Mbc6Mapping>,
    pub boot_mapped: bool,
    pub stack_base: u16,
    pub stack_bytes: Vec<u8>,
    pub cgb_mode: bool,
    pub vram_bank: u8,
    pub wram_bank: u8,
    pub sram_bank: u8,
    pub sram_enabled: bool,

    /// Passive $0000-$FFFF memory image for the debugger. This is used for the virtualized
    /// full-address-space disassembly view.
    pub mem_image: Option<Box<[u8; 0x10000]>>,
}

impl Default for DebuggerSnapshot {
    fn default() -> Self {
        Self {
            paused: true,
            if_reg: 0,
            ie_reg: 0,
            active_rom_bank: 1,
            lower_rom_bank: 0,
            rom: None,
            preview: None,
            mbc6: None,
            boot_mapped: false,
            stack_base: 0,
            stack_bytes: vec![0; 0x40],
            cgb_mode: false,
            vram_bank: 0,
            wram_bank: 1,
            sram_bank: 0,
            sram_enabled: false,
            mem_image: None,
        }
    }
}

impl DebuggerSnapshot {
    pub fn previewing(&self, addr: u16) -> bool {
        self.preview.is_some_and(|w| w.contains(addr))
    }

    /// Resolve the current cartridge independently of the boot ROM overlay.
    /// A flash window has no ROM bank, even when its page number matches.
    pub fn rom_bank(&self, address: u16) -> Option<u16> {
        if let Some(window) = self.preview.filter(|w| w.contains(address)) {
            return Some(window.bank);
        }
        match address {
            0..=0x3fff => Some(self.lower_rom_bank),
            0x4000..=0x7fff => match self.mbc6 {
                Some(map) => {
                    let i = usize::from(address >= 0x6000);
                    (!map.flash[i]).then_some(map.pages[i].into())
                }
                None => Some(self.active_rom_bank),
            },
            _ => None,
        }
    }

    pub fn rom_label(&self, address: u16) -> String {
        if let Some(bank) = self.rom_bank(address) {
            format!("RO{bank:02X}")
        } else if let Some(map) = self.mbc6.filter(|m| m.flash_enabled) {
            format!("FL{:02X}", map.pages[usize::from(address >= 0x6000)])
        } else {
            "FL--".into()
        }
    }

    pub fn ram_bank(&self, address: u16) -> u8 {
        self.mbc6.map_or(self.sram_bank, |map| {
            map.ram[usize::from(address >= 0xb000)]
        })
    }

    pub fn rom_windows(&self) -> [Option<u16>; 3] {
        [0, 0x4000, 0x6000].map(|address| self.rom_bank(address))
    }
}

impl UiSnapshot {
    /// Validate the requested byte, including partial last banks. A debugger
    /// address must never silently wrap modulo the cartridge size.
    pub(crate) fn rom_window(&self, bank: u16, addr: u16) -> Option<RomWindow> {
        if addr >= 0x8000 {
            return None;
        }
        let (mapper, len) = self.debugger.rom?;
        let size = mapper.rom_bank_size(addr);
        let start = usize::from(addr) / size * size;
        let window = RomWindow { bank, start, size };
        (window.offset() + (usize::from(addr) - start) < len).then_some(window)
    }

    /// Only the listing and hex grid use this copy. The CPU, register panel
    /// and execution commands always use the original snapshot.
    pub(crate) fn with_rom_window(&self, window: RomWindow, rom: &[u8]) -> Option<Self> {
        let page = rom.get(window.offset()..)?;
        let count = page.len().min(window.size);
        let mut view = self.clone();
        let dbg = &mut view.debugger;
        let bytes = &mut dbg.mem_image.as_mut()?[window.start..window.start + window.size];
        bytes[..count].copy_from_slice(&page[..count]);
        bytes[count..].fill(0xff);
        dbg.preview = Some(window);
        if window.start == 0 {
            dbg.boot_mapped = false;
        }
        Some(view)
    }

    pub fn at_pc(&self, addr: u16) -> bool {
        addr == self.cpu.pc && !self.debugger.previewing(addr)
    }

    pub fn breakpoint_bank(&self, addr: u16) -> BankMatch {
        if self.debugger.boot_mapped
            && (addr < 0x100 || (self.debugger.cgb_mode && (0x200..0x900).contains(&addr)))
        {
            return BankMatch::Boot;
        }
        self.debugger
            .rom_bank(addr)
            .map_or(BankMatch::Any, BankMatch::Rom)
    }

    /// RGBDS usually identifies $D000–DFFF as WRAMX, banks 1–7.
    /// With rgblink -w, WRAM0 spans the full 8 KiB and uses bank 0
    /// for the upper half too. Accept that alias only in physical bank 1.
    /// Prefer the physical bank when a file has both spellings.
    pub fn symbol_banks(&self, addr: u16) -> impl Iterator<Item = u16> {
        let bank = match self.breakpoint_bank(addr) {
            BankMatch::Boot => None,
            BankMatch::Rom(bank) => Some(bank),
            BankMatch::Any if addr < 0x8000 => None,
            BankMatch::Any => Some(match addr {
                0x8000..=0x9fff => self.debugger.vram_bank.into(),
                0xa000..=0xbfff => self.debugger.ram_bank(addr).into(),
                0xd000..=0xdfff => self.debugger.wram_bank.max(1).into(),
                _ => 0,
            }),
        };
        let unbanked = bank == Some(1) && matches!(addr, 0xd000..=0xdfff);
        bank.into_iter().chain(unbanked.then_some(0))
    }

    pub fn rom_range_bank(&self, start: u16, end: u16) -> Option<u16> {
        if start > end
            || (start >> 14) != (end >> 14)
            || (self.debugger.mbc6.is_some() && start < 0x6000 && end >= 0x6000)
        {
            return None;
        }
        // Even if both ends map to ROM0, the CGB boot ROM can cover
        // part of the interval between them.
        if self.debugger.boot_mapped && self.debugger.cgb_mode && start < 0x900 && end >= 0x200 {
            return None;
        }
        match self.breakpoint_bank(start) {
            BankMatch::Rom(bank) => Some(bank),
            _ => None,
        }
    }

    /// Capture passive inspection data; this must never perform CPU bus reads.
    pub fn from_gb(gb: &GameBoy, paused: bool) -> Self {
        Self::capture(gb, paused, true)
    }

    /// Host input can change JOYP and request an interrupt without advancing
    /// a single dot. A press and release between paints can change only IF.
    pub(crate) fn matches_stopped(&self, gb: &GameBoy, paused: bool) -> bool {
        let Some(image) = &self.debugger.mem_image else {
            return false;
        };
        let view = gb.inspect();
        self.debugger.paused == paused
            && self.cpu.dots == gb.elapsed_dots()
            && image[0xff00] == view.peek(0xff00)
            && self.debugger.if_reg == view.timer().requested
            && self.ppu.dmg_colors == view.dmg_palette()
            && self.sound.is_some() == view.audio_monitor().is_some()
    }

    /// A graphics or sound inspector does not need a 64 KiB debugger read.
    pub(crate) fn capture(gb: &GameBoy, paused: bool, memory: bool) -> Self {
        let view = gb.inspect();
        let cpu = view.cpu();
        let video = view.video();
        let colors = |object| {
            std::array::from_fn(|i| view.color_palette(object, i as u8).unwrap_or_default())
        };
        let ppu_snap = PpuSnapshot {
            frame_counter: gb.frame(FrameSource::Lcd).number(),
            native_color: video.native_color,
            dmg_colors: view.dmg_palette(),
            cgb: gb.model().is_cgb(),
            lcdc: view.peek(0xff40),
            stat: view.peek(0xff41),
            scy: view.peek(0xff42),
            scx: view.peek(0xff43),
            ly: view.peek(0xff44),
            bgp: view.peek(0xff47),
            obp0: view.peek(0xff48),
            obp1: view.peek(0xff49),
            vram0: view.region(Region::VideoRam(0)).unwrap().to_vec(),
            vram1: view
                .region(Region::VideoRam(1))
                .map_or_else(|| vec![0; 0x2000], |bytes| bytes.to_vec()),
            oam: view.region(Region::Oam).unwrap().to_vec(),
            framebuffer: gb
                .frame(FrameSource::Lcd)
                .contiguous_pixels()
                .unwrap()
                .to_vec(),
            cgb_bg_colors: colors(false),
            cgb_ob_colors: colors(true),
        };
        let bank_at = |addr, fallback| match view.rom_mapping(addr) {
            Some(BankMatch::Rom(bank)) => bank,
            _ => fallback,
        };
        let active_rom_bank = bank_at(0x4000, 1);
        let lower_rom_bank = bank_at(0x100, 0);
        let mapper = view.mapper();
        let sram_bank = mapper.map_or(0, |m| m.ram_selector);
        let sram_enabled = mapper.is_some_and(|m| m.ram_enabled);
        let cgb_mode = gb.model().is_cgb();
        let vram_bank = video.bank;
        let wram_bank = view.wram_bank();
        let mem_image = memory.then(|| {
            let mut image = Box::new([0u8; 0x10000]);
            view.read(0, &mut image[..]);
            image
        });
        let stack_base = cpu.sp;
        let mut stack_bytes = vec![0; 0x40];
        view.read(stack_base, &mut stack_bytes);

        let dbg = DebuggerSnapshot {
            paused,
            if_reg: view.timer().requested,
            ie_reg: view.timer().enabled,
            lower_rom_bank,
            rom: gb.cartridge().map(|c| (c.mapper_kind(), c.rom().len())),
            preview: None,
            mbc6: gb.cartridge().and_then(|cart| cart.mbc6_mapping()),
            boot_mapped: view.boot_mapped(),
            active_rom_bank,
            stack_base,
            stack_bytes,
            cgb_mode,
            vram_bank,
            wram_bank,
            sram_bank,
            sram_enabled,
            mem_image,
        };

        Self {
            cpu,
            sound: crate::sound::Snapshot::capture(gb).map(std::sync::Arc::new),
            ppu: ppu_snap,
            debugger: dbg,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vibe_emu_core::{cartridge::Cartridge, hardware::Model, watchpoints::Watchpoint};

    #[test]
    fn mbc6_breakpoints_symbols_and_memory_use_the_correct_window() {
        let mut bytes = vec![0; 0x10000];
        bytes[0x147] = 0x20;
        bytes[0x5fff] = 0x22;
        bytes[0xe000] = 0x77;
        bytes[0xffff] = 0x7f;
        // ROM B = 5, SRAM B = 6, then select flash B.
        bytes[0x100..0x114].copy_from_slice(&[
            0x3e, 5, 0xea, 0, 0x30, 0x3e, 6, 0xea, 0, 8, 0x3e, 1, 0xea, 0, 0x0c, 0x3e, 8, 0xea, 0,
            0x38,
        ]);
        let mut gb = GameBoy::new(Model::default());
        gb.load_cart(Cartridge::try_from_bytes(bytes).unwrap());
        for _ in 0..4 {
            gb.step();
        }
        let snap = UiSnapshot::from_gb(&gb, true);
        assert_eq!(snap.breakpoint_bank(0x5fff), BankMatch::Rom(2));
        assert_eq!(snap.breakpoint_bank(0x6000), BankMatch::Rom(5));
        assert_eq!(snap.debugger.rom_label(0x6000), "RO05");
        assert_eq!(snap.rom_range_bank(0x5fff, 0x6000), None);
        assert_eq!(snap.symbol_banks(0xafff).next(), Some(0));
        assert_eq!(snap.symbol_banks(0xb000).next(), Some(6));
        for _ in 0..4 {
            gb.step();
        }
        let snap = UiSnapshot::from_gb(&gb, true);
        assert_eq!(snap.breakpoint_bank(0x6000), BankMatch::Any);
        assert_eq!(snap.symbol_banks(0x6000).next(), None);
        assert_eq!(snap.debugger.rom_label(0x6000), "FL05");
        let page = snap.rom_window(7, 0x7976).unwrap();
        let view = snap
            .with_rom_window(page, gb.cartridge().unwrap().rom())
            .unwrap();
        assert_eq!(view.debugger.rom_windows(), [Some(0), Some(2), Some(7)]);
        let image = view.debugger.mem_image.as_ref().unwrap();
        assert_eq!(
            [image[0x5fff], image[0x6000], image[0x7fff]],
            [0x22, 0x77, 0x7f]
        );
        assert_eq!(view.rom_range_bank(0x5fff, 0x6000), None);
        assert_eq!(gb.inspect().rom_mapping(0x6000), None);
    }

    #[test]
    fn inactive_bank_reads_patched_rom_and_bounds_partial_pages() {
        let mut bytes = vec![0; 0x104 * 0x4000 + 0x313];
        bytes[0x147] = 0x19;
        bytes[0x100..0x105].copy_from_slice(&[0x3e, 2, 0xea, 0, 0x20]);
        *bytes.last_mut().unwrap() = 0x42;
        let mut gb = GameBoy::with_cartridge(
            Model::default(),
            Cartridge::try_from_bytes(bytes).unwrap(),
            None,
        )
        .unwrap();
        gb.edit().write(0x7976, 0x3e).unwrap();
        gb.step();
        gb.step();
        let snap = UiSnapshot::from_gb(&gb, true);
        let rom = gb.cartridge().unwrap().rom();
        let view = snap
            .with_rom_window(snap.rom_window(1, 0x7976).unwrap(), rom)
            .unwrap();
        assert_eq!(view.debugger.mem_image.unwrap()[0x7976], 0x3e);
        assert_eq!(snap.breakpoint_bank(0x7976), BankMatch::Rom(2));
        assert_eq!(snap.debugger.mem_image.as_ref().unwrap()[0x7976], 0);
        let view = snap
            .with_rom_window(snap.rom_window(0x104, 0x4312).unwrap(), rom)
            .unwrap();
        assert_eq!(view.breakpoint_bank(0x4312), BankMatch::Rom(0x104));
        assert_eq!(
            &view.debugger.mem_image.unwrap()[0x4312..=0x4313],
            &[0x42, 0xff]
        );
        assert!(snap.rom_window(0x104, 0x4313).is_none());
        assert!(snap.rom_window(0xffff, 0x4000).is_none());
        assert!(snap.rom_window(1, 0x8000).is_none());
    }

    #[test]
    fn repeated_inspection_does_not_change_execution_or_fire_watchpoints() {
        for model in [Model::default(), Model::Cgb(Default::default())] {
            let make_machine = || {
                let mut gb = GameBoy::new(model);
                let mut rom = vec![0; 0x8000];
                rom[0x143] = 0x80;
                // Repeatedly increment WRAM while video/audio hardware runs.
                rom[0x100..0x109]
                    .copy_from_slice(&[0xFA, 0x00, 0xC0, 0x3C, 0xEA, 0x00, 0xC0, 0x18, 0xF7]);
                gb.load_cart(Cartridge::from_bytes(rom));
                gb.set_watchpoints(vec![Watchpoint {
                    id: 1,
                    enabled: true,
                    range: 0xFE00..=0xFFFF,
                    on_read: true,
                    on_write: false,
                    on_execute: false,
                    on_jump: false,
                    value_match: None,
                    message: None,
                }]);
                gb
            };
            let mut inspected = make_machine();
            let mut reference = make_machine();
            for step in 0..5000 {
                assert_eq!(inspected.step(), reference.step());
                if step % 97 == 0 {
                    UiSnapshot::from_gb(&inspected, step % 2 == 0);
                }
            }
            // Compare private device and bus state as well as displayed registers.
            let time = std::time::UNIX_EPOCH;
            assert_eq!(
                inspected.save_state_at(time).unwrap(),
                reference.save_state_at(time).unwrap()
            );
            for addr in 0xFF00..=0xFFFF {
                assert_eq!(
                    inspected.inspect().peek(addr),
                    reference.inspect().peek(addr),
                    "register {addr:04X}"
                );
            }
        }
    }
}
