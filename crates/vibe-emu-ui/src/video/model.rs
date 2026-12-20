//! One decoder for the tile map, tile banks and hardware objects. All
//! addresses here refer to the captured PPU banks, independent of VBK.
use super::PpuSnapshot as Ppu;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Map {
    #[default]
    Background,
    Window,
    First,
    Second,
}

impl Map {
    pub fn base(self, lcdc: u8) -> usize {
        let high = match self {
            Self::Background => lcdc & 0x08 != 0,
            Self::Window => lcdc & 0x40 != 0,
            Self::First => false,
            Self::Second => true,
        };
        if high { 0x1c00 } else { 0x1800 }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum TileSet {
    #[default]
    Auto,
    Signed,
    Unsigned,
}

impl TileSet {
    pub fn signed(self, lcdc: u8) -> bool {
        match self {
            Self::Auto => lcdc & 0x10 == 0,
            Self::Signed => true,
            Self::Unsigned => false,
        }
    }

    fn index(self, lcdc: u8, value: u8) -> usize {
        if self.signed(lcdc) {
            // $9000 is the origin for the signed tile numbers in $8800–97FF.
            (i16::from(value as i8) + 256) as usize
        } else {
            usize::from(value)
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Tile {
    pub bank: usize,
    pub index: usize,
}

impl Tile {
    pub fn address(self) -> u16 {
        0x8000 + self.index as u16 * 16
    }
    pub fn label(self) -> String {
        format!("{}:${:04X}", self.bank, self.address())
    }

    /// Tile banks are side by side, each with 16 columns and 24 rows.
    pub fn cell(self, columns: usize) -> usize {
        self.index / 16 * columns + self.bank * 16 + self.index % 16
    }

    pub fn from_cell(cell: usize, columns: usize) -> Self {
        Self {
            bank: cell % columns / 16,
            index: 16 * (cell / columns) + cell % 16,
        }
    }

    pub fn color_index(self, ppu: &Ppu, x: usize, y: usize) -> usize {
        let vram = ppu.vram_bank(self.bank);
        let row = 16 * self.index + 2 * y;
        let bit = 7 - x;
        let lo = vram[row] >> bit & 1;
        let hi = vram[row + 1] >> bit & 1;
        usize::from(lo | hi << 1)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Source {
    #[default]
    Bg,
    Obj,
}

impl Source {
    pub fn name(self) -> &'static str {
        match self {
            Self::Bg => "BG",
            Self::Obj => "OBJ",
        }
    }

    pub fn palettes(self, ppu: &Ppu) -> usize {
        if ppu.native_color {
            8
        } else if self == Self::Bg {
            1
        } else {
            2
        }
    }

    pub fn mapping(self, ppu: &Ppu, palette: usize) -> u8 {
        match self {
            Self::Bg => ppu.bgp,
            Self::Obj => ppu.obp(palette as u8),
        }
    }

    pub fn color(self, ppu: &Ppu, palette: usize, index: usize) -> u32 {
        // DMG software on a Color still goes through the monochrome
        // shade registers before using the boot ROM's colorized palettes.
        let shade = if ppu.native_color {
            index
        } else {
            usize::from(self.mapping(ppu, palette) >> (index * 2) & 3)
        };
        if !ppu.cgb {
            ppu.dmg_colors[shade]
        } else if self == Self::Bg {
            ppu.cgb_bg_colors[palette][shade]
        } else {
            ppu.cgb_ob_colors[palette][shade]
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Attributes {
    pub source: Source,
    pub palette: usize,
    pub x_flip: bool,
    pub y_flip: bool,
    pub priority: bool,
}

impl Attributes {
    fn decode(ppu: &Ppu, source: Source, attr: u8) -> Self {
        let palette = if ppu.native_color {
            usize::from(attr & 7)
        } else {
            usize::from(source == Source::Obj && attr & 0x10 != 0)
        };
        Self {
            source,
            palette,
            x_flip: attr & 0x20 != 0,
            y_flip: attr & 0x40 != 0,
            priority: attr & 0x80 != 0,
        }
    }
    pub fn colors(self, ppu: &Ppu) -> [u32; 4] {
        std::array::from_fn(|i| self.source.color(ppu, self.palette, i))
    }
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Reference {
    pub tile: Tile,
    pub attrs: Attributes,
    pub address: u16,
    pub raw_tile: u8,
    pub raw_attr: u8,
}

impl Reference {
    pub fn map(ppu: &Ppu, offset: usize, set: TileSet) -> Self {
        let raw_tile = ppu.vram0[offset];
        let raw_attr = if ppu.native_color {
            ppu.vram1[offset]
        } else {
            0
        };
        Self {
            tile: Tile {
                bank: usize::from(raw_attr & 8 != 0),
                index: set.index(ppu.lcdc, raw_tile),
            },
            attrs: Attributes::decode(ppu, Source::Bg, raw_attr),
            address: 0x8000 + offset as u16,
            raw_tile,
            raw_attr,
        }
    }
    pub fn object(ppu: &Ppu, index: usize) -> Self {
        let offset = index * 4;
        let raw_tile = ppu.oam[offset + 2];
        let raw_attr = ppu.oam[offset + 3];
        let tile = if ppu.lcdc & 4 != 0 {
            raw_tile & !1
        } else {
            raw_tile
        };
        Self {
            tile: Tile {
                bank: usize::from(ppu.native_color && raw_attr & 8 != 0),
                index: tile as usize,
            },
            attrs: Attributes::decode(ppu, Source::Obj, raw_attr),
            address: 0xfe00 + offset as u16,
            raw_tile,
            raw_attr,
        }
    }

    pub fn color_index(self, ppu: &Ppu, x: usize, y: usize) -> usize {
        let x = if self.attrs.x_flip { 7 - x } else { x };
        // An 8×16 object flips as one unit. y can select the lower tile.
        let height = if self.attrs.source == Source::Obj {
            sprite_height(ppu)
        } else {
            8
        };
        let y = if self.attrs.y_flip { height - 1 - y } else { y };
        self.tile.color_index(ppu, x, y)
    }
}

pub(super) fn sprite_height(ppu: &Ppu) -> usize {
    if ppu.lcdc & 4 != 0 { 16 } else { 8 }
}

/// OAM coordinates are biased. An entry can touch the edge of the LCD
/// without contributing a pixel. Priority, transparency and the 10-object
/// limit are separate, so a hit here only means a possible overlap.
#[derive(Clone, Copy, Debug)]
pub(super) struct ObjectBounds {
    pub x: i16,
    pub y: i16,
    pub height: i16,
}

impl ObjectBounds {
    pub fn at(ppu: &Ppu, n: usize) -> Self {
        Self {
            x: i16::from(ppu.oam[4 * n + 1]) - 8,
            y: i16::from(ppu.oam[4 * n]) - 16,
            height: sprite_height(ppu) as i16,
        }
    }

    pub fn overlaps_lcd(self) -> bool {
        self.x > -8 && self.x < 160 && self.y > -self.height && self.y < 144
    }

    fn contains(self, x: i16, y: i16) -> bool {
        (self.x..self.x + 8).contains(&x) && (self.y..self.y + self.height).contains(&y)
    }

    /// Cycle through every overlapping bounding box, even if an earlier
    /// sprite hides a later one or an object pixel is transparent.
    pub fn pick(ppu: &Ppu, current: usize, x: i16, y: i16) -> Option<usize> {
        if !(0..160).contains(&x) || !(0..144).contains(&y) {
            return None;
        }
        let start = if Self::at(ppu, current).contains(x, y) {
            current + 1
        } else {
            0
        };
        (start..start + 40)
            .map(|n| n % 40)
            .find(|&n| Self::at(ppu, n).contains(x, y))
    }
}

/// Index both maps and all OAM records once. A reference does not imply
/// that the tile is visible on screen. Favor BG when picking a palette.
pub(super) struct Usage(Vec<Vec<Reference>>);

impl Usage {
    pub fn collect(ppu: &Ppu) -> Self {
        let mut refs = vec![Vec::new(); 2 * 384];
        for offset in 0x1800..0x2000 {
            let r = Reference::map(ppu, offset, TileSet::Auto);
            refs[r.tile.cell(32)].push(r);
        }
        for index in 0..40 {
            let r = Reference::object(ppu, index);
            refs[r.tile.cell(32)].push(r);
            if sprite_height(ppu) == 16 {
                let next = Tile {
                    index: r.tile.index + 1,
                    ..r.tile
                };
                refs[next.cell(32)].push(r);
            }
        }
        Self(refs)
    }
    pub fn references(&self, tile: Tile) -> &[Reference] {
        &self.0[tile.cell(32)]
    }
    pub fn first(&self, tile: Tile) -> Option<Attributes> {
        self.references(tile).first().map(|r| r.attrs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn object_bounds_exclude_touching_edges_and_cycle_through_overlap() {
        let mut ppu = test_ppu_snapshot();
        ppu.oam.fill(0);
        ppu.lcdc &= !4;
        for (index, (x, y, overlap)) in [
            (0, 16, false),
            (1, 9, true),
            (8, 8, false),
            (167, 159, true),
            (168, 24, false),
            (12, 160, false),
            (8, 16, true),
            (8, 16, true),
        ]
        .into_iter()
        .enumerate()
        {
            ppu.oam[index * 4] = y;
            ppu.oam[index * 4 + 1] = x;
            assert_eq!(ObjectBounds::at(&ppu, index).overlaps_lcd(), overlap);
        }
        assert_eq!(ObjectBounds::pick(&ppu, 0, 0, 0), Some(1));
        assert_eq!(ObjectBounds::pick(&ppu, 1, 0, 0), Some(6));
        assert_eq!(ObjectBounds::pick(&ppu, 6, 0, 0), Some(7));
        assert_eq!(ObjectBounds::pick(&ppu, 7, 0, 0), Some(1));
        assert_eq!(ObjectBounds::pick(&ppu, 7, 8, 0), None);
        assert_eq!(ObjectBounds::pick(&ppu, 7, 160, 143), None);
        assert_eq!(ObjectBounds::pick(&ppu, 7, 159, 143), Some(3));
        ppu.lcdc |= 4;
        assert!(ObjectBounds::at(&ppu, 2).overlaps_lcd());
    }

    #[test]
    fn atlas_coordinates_round_trip_for_both_console_types() {
        for n in [16, 32] {
            for cell in 0..24 * n {
                let tile = Tile::from_cell(cell, n);
                assert!(tile.index < 384 && tile.bank < n / 16);
                assert_eq!(tile.cell(n), cell);
            }
        }
    }

    #[test]
    fn tall_object_flips_the_whole_pair_and_shares_the_reference() {
        let mut ppu = test_ppu_snapshot();
        ppu.lcdc |= 4;
        ppu.oam[2..4].copy_from_slice(&[7, 0x68]);
        ppu.vram1[7 * 16 + 14] = 1;
        let obj = Reference::object(&ppu, 0);
        assert_eq!(obj.tile, Tile { bank: 1, index: 6 });
        assert_eq!(obj.color_index(&ppu, 0, 0), 1);
        assert_eq!(obj.color_index(&ppu, 0, 8), 0);
        let usage = Usage::collect(&ppu);
        for index in [6, 7] {
            assert_eq!(usage.references(Tile { bank: 1, index })[0].address, 0xfe00);
        }
    }

    #[test]
    fn monochrome_compatibility_uses_shades_and_ignores_bank_and_map_attributes() {
        let mut ppu = test_ppu_snapshot();
        ppu.native_color = false;
        ppu.vram1[0x1c00] = 0xff;
        ppu.oam[3] = 0x1f;
        ppu.bgp = 0x0c;
        ppu.obp1 = 0x08;
        ppu.cgb_bg_colors[0][3] = 0x155445;
        ppu.cgb_ob_colors[1][2] = 0x56ac49;
        let bg = Reference::map(&ppu, 0x1c00, TileSet::Auto);
        assert_eq!(bg.attrs, Attributes::default());
        assert_eq!(bg.attrs.colors(&ppu)[1], 0x155445);
        let obj = Reference::object(&ppu, 0);
        assert_eq!(obj.tile.bank, 0);
        assert_eq!(obj.attrs.palette, 1);
        assert_eq!(obj.attrs.colors(&ppu)[1], 0x56ac49);
        ppu.cgb = false;
        ppu.dmg_colors[2] = 0x7722ee;
        assert_eq!(obj.attrs.colors(&ppu)[1], 0x7722ee);
    }
    fn test_ppu_snapshot() -> Ppu {
        Ppu {
            cgb: true,
            native_color: true,
            lcdc: 0x91,
            vram0: vec![0; 0x2000],
            vram1: vec![0; 0x2000],
            oam: vec![0; 160],
            ..Ppu::default()
        }
    }

    #[test]
    fn find_tile_usage_reads_bg_map_attributes() {
        let mut ppu = test_ppu_snapshot();
        ppu.vram0[0x1800] = 42;
        ppu.vram1[0x1800] = 0xED;

        assert_eq!(
            Usage::collect(&ppu).first(Tile { bank: 1, index: 42 }),
            Some(Attributes {
                source: Source::Bg,
                palette: 5,
                x_flip: true,
                y_flip: true,
                priority: true,
            })
        );
    }

    #[test]
    fn find_tile_usage_prefers_bg_map_before_oam() {
        let mut ppu = test_ppu_snapshot();
        ppu.vram0[0x1800] = 17;
        ppu.vram1[0x1800] = 0x03;
        ppu.oam[2] = 17;
        ppu.oam[3] = 0x84;

        assert_eq!(
            Usage::collect(&ppu).first(Tile { bank: 0, index: 17 }),
            Some(Attributes {
                source: Source::Bg,
                palette: 3,
                x_flip: false,
                y_flip: false,
                priority: false,
            })
        );
    }

    #[test]
    fn find_tile_usage_falls_back_to_oam() {
        let mut ppu = test_ppu_snapshot();
        ppu.oam[2] = 10;
        ppu.oam[3] = 0xCA;

        assert_eq!(
            Usage::collect(&ppu).first(Tile { bank: 1, index: 10 }),
            Some(Attributes {
                source: Source::Obj,
                palette: 2,
                x_flip: false,
                y_flip: true,
                priority: true,
            })
        );
    }

    #[test]
    fn effective_bg_tile_index_uses_signed_addressing_when_requested() {
        assert_eq!(TileSet::Auto.index(0x00, 0x00), 256);
        assert_eq!(TileSet::Auto.index(0x10, 0x80), 128);
    }
}
