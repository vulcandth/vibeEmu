//! One nearest-neighbor texture per sheet. The preview samples the same
//! texture, so zooming a tile cannot change its palette or orientation.
use super::{PpuSnapshot, colors, model::*};
use eframe::egui::{self, Color32, ColorImage, TextureHandle, TextureId};

pub(super) use crate::desktop::rgb as color;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(super) enum Display {
    #[default]
    Paletted,
    Gray,
    Usage,
}

impl Display {
    fn palette(self, ppu: &PpuSnapshot, attr: Option<Attributes>) -> [u32; 4] {
        match (self, attr) {
            (Self::Paletted, Some(a)) => a.colors(ppu),
            (Self::Paletted, None) if !ppu.native_color => Attributes::default().colors(ppu),
            (Self::Paletted, None) | (Self::Gray, _) => colors::GRAY,
            (Self::Usage, None) => colors::UNUSED,
            (Self::Usage, Some(a)) => {
                let swatch = colors::swatch(a.source, a.palette);
                std::array::from_fn(|i| colors::shade(swatch, i))
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Sheet {
    Map(Map, TileSet),
    Tiles,
    Objects,
}

#[derive(Copy, Clone)]
pub(super) struct Grid {
    pub columns: usize,
    pub rows: usize,
    pub height: usize,
}

impl Grid {
    pub fn size(self) -> [usize; 2] {
        [self.columns * 8, self.rows * self.height]
    }
    pub fn uv(self, index: usize) -> egui::Rect {
        let size = egui::vec2(1.0 / self.columns as f32, 1.0 / self.rows as f32);
        egui::Rect::from_min_size(
            egui::pos2(
                (index % self.columns) as f32 * size.x,
                (index / self.columns) as f32 * size.y,
            ),
            size,
        )
    }
}

impl Sheet {
    pub fn grid(self, ppu: &PpuSnapshot) -> Grid {
        match self {
            Self::Map(..) => Grid {
                columns: 32,
                rows: 32,
                height: 8,
            },
            Self::Tiles => Grid {
                columns: if ppu.cgb { 32 } else { 16 },
                rows: 24,
                height: 8,
            },
            Self::Objects => Grid {
                columns: 8,
                rows: 5,
                height: sprite_height(ppu),
            },
        }
    }
    fn render(self, ppu: &PpuSnapshot, usage: &Usage, display: Display) -> ColorImage {
        let grid = self.grid(ppu);
        let mut image = ColorImage::filled(grid.size(), Color32::TRANSPARENT);
        for i in 0..grid.columns * grid.rows {
            let item = match self {
                Self::Map(map, set) => Some(Reference::map(ppu, map.base(ppu.lcdc) + i, set)),
                Self::Objects => Some(Reference::object(ppu, i)),
                Self::Tiles => None,
            };
            let tile = Tile::from_cell(i, grid.columns);
            let attr = item.map(|r| r.attrs).or_else(|| usage.first(tile));
            let palette = display.palette(ppu, attr).map(color);
            let left = i % grid.columns * 8;
            let top = i / grid.columns * grid.height;
            for y in 0..grid.height {
                for x in 0..8 {
                    let index = match item {
                        Some(r) => r.color_index(ppu, x, y),
                        None => tile.color_index(ppu, x, y),
                    };
                    if index != 0 || self != Self::Objects {
                        image[(left + x, top + y)] = palette[index];
                    }
                }
            }
        }
        image
    }
}

#[derive(Default)]
pub(super) struct Texture(Option<TextureHandle>);

impl Texture {
    fn update(&mut self, ctx: &egui::Context, image: ColorImage) {
        let options = egui::TextureOptions::NEAREST;
        match &mut self.0 {
            Some(t) => t.set(image, options),
            None => self.0 = Some(ctx.load_texture("video", image, options)),
        }
    }
    pub fn id(&self) -> TextureId {
        self.0.as_ref().expect("upload before paint").id()
    }
}

/// The frame number alone misses debugger edits, per-instruction steps
/// and restored states. Scrolling or changing LY doesn't redraw the tiles.
fn same_graphics(a: &PpuSnapshot, b: &PpuSnapshot) -> bool {
    a.cgb == b.cgb
        && a.native_color == b.native_color
        && a.lcdc == b.lcdc
        && a.bgp == b.bgp
        && a.obp0 == b.obp0
        && a.obp1 == b.obp1
        && a.dmg_colors == b.dmg_colors
        && a.cgb_bg_colors == b.cgb_bg_colors
        && a.cgb_ob_colors == b.cgb_ob_colors
        && a.vram0 == b.vram0
        && a.vram1 == b.vram1
        && a.oam == b.oam
}

#[derive(Default)]
pub(super) struct Cache {
    last: Option<(Sheet, PpuSnapshot, Usage)>,
    display: Display,
    pub texture: Texture,
    pub screen: Texture,
}

impl Cache {
    pub fn refresh(
        &mut self,
        ctx: &egui::Context,
        ppu: &PpuSnapshot,
        sheet: Sheet,
        display: Display,
    ) {
        let same = self.display == display
            && self
                .last
                .as_ref()
                .is_some_and(|(kind, old, _)| *kind == sheet && same_graphics(ppu, old));
        if sheet == Sheet::Objects
            && self
                .last
                .as_ref()
                .is_none_or(|(kind, old, _)| *kind != sheet || old.framebuffer != ppu.framebuffer)
        {
            let pixels = ppu.framebuffer.iter().copied().map(color).collect();
            self.screen.update(ctx, ColorImage::new([160, 144], pixels));
            if same && let Some((_, old, _)) = &mut self.last {
                old.framebuffer.clone_from(&ppu.framebuffer);
            }
        }
        if !same {
            let usage = Usage::collect(ppu);
            self.texture.update(ctx, sheet.render(ppu, &usage, display));
            self.display = display;
            self.last = Some((sheet, ppu.clone(), usage));
        }
    }
    pub fn usage(&self) -> &Usage {
        &self.last.as_ref().expect("refresh before inspection").2
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn color_modes_use_assigned_palettes_and_preserve_sprite_transparency() {
        let mut ppu = PpuSnapshot {
            lcdc: 0x10,
            bgp: 0xe4,
            obp0: 0xe4,
            dmg_colors: [0xffffff, 0x123456, 0x808080, 0],
            vram0: vec![0; 8192],
            oam: vec![0; 160],
            ..Default::default()
        };
        ppu.vram0[0] = 0x80;
        let usage = Usage::collect(&ppu);
        for (sheet, source) in [
            (Sheet::Map(Map::Background, TileSet::Auto), Source::Bg),
            (Sheet::Tiles, Source::Bg),
            (Sheet::Objects, Source::Obj),
        ] {
            for (display, expected) in [
                (Display::Paletted, 0x123456),
                (Display::Gray, colors::GRAY[1]),
                (Display::Usage, colors::shade(colors::swatch(source, 0), 1)),
            ] {
                let image = sheet.render(&ppu, &usage, display);
                assert_eq!(image[(0, 0)], color(expected), "{sheet:?} {display:?}");
                assert_eq!(image[(1, 0)].a() == 0, sheet == Sheet::Objects);
            }
        }
    }

    #[test]
    fn same_frame_edits_invalidate_graphics_but_a_scroll_change_does_not() {
        let mut ppu = PpuSnapshot {
            lcdc: 0x10,
            bgp: 0xe4,
            dmg_colors: colors::GRAY,
            vram0: vec![0; 8192],
            oam: vec![0; 160],
            ..Default::default()
        };
        let first = ppu.clone();
        ppu.scx = 7;
        assert!(same_graphics(&first, &ppu));
        let map = Sheet::Map(Map::Background, TileSet::Auto);
        let usage = Usage::collect(&ppu);
        ppu.vram0[0] = 0x80;
        assert!(!same_graphics(&first, &ppu));
        let image = map.render(&ppu, &usage, Display::Paletted);
        assert_eq!(image[(0, 0)], color(colors::GRAY[1]));
        assert_eq!(image[(1, 0)], Color32::WHITE);
        let before = ppu.clone();
        ppu.bgp = 0;
        assert!(!same_graphics(&before, &ppu));
        let gray = Sheet::Tiles.render(&ppu, &usage, Display::Gray);
        assert_eq!(gray[(0, 0)], color(colors::GRAY[1]));
        let objects = Sheet::Objects.render(&ppu, &usage, Display::Paletted);
        assert_eq!(objects[(1, 0)], Color32::TRANSPARENT);
    }
}
