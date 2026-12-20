//! Shared graphics inspector for the dock, native tool window and Play.
//! All links navigate the snapshot without changing the emulated VRAM bank.
mod atlas;
mod colors;
mod details;
mod graphics;
mod model;
mod palettes;

use crate::{
    VibeEmuApp, desktop,
    ui::snapshot::{PpuSnapshot, UiSnapshot},
};
use eframe::egui::{self, Align2, Color32, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use graphics::{Display, Sheet, color};
use model::{Attributes, Map, Reference, Source, Tile, TileSet};

#[derive(Debug, Default, PartialEq, Eq, Clone, Copy)]
enum Tab {
    #[default]
    Map,
    Tiles,
    Objects,
    Palettes,
}

#[derive(Default)]
struct Position {
    selected: usize,
    zoom: usize,
    grid: bool,
    reveal: bool,
}

pub(super) struct Viewer {
    tab: Tab,
    details_only: bool,
    map: Map,
    set: TileSet,
    viewport: bool,
    display: Display,
    cells: [Position; 3],
    palette: (Source, usize, usize),
    cache: graphics::Cache,
}

impl Default for Viewer {
    fn default() -> Self {
        Self {
            tab: Tab::Map,
            details_only: false,
            map: Map::Background,
            set: TileSet::Auto,
            viewport: true,
            display: Display::Paletted,
            cells: Default::default(),
            palette: (Source::Bg, 0, 0),
            cache: Default::default(),
        }
    }
}

/// Divide the available space between the grid and its inspector. Very
/// small windows give each view the whole pane and use the Details toggle.
fn regions(ui: &Ui, compact: bool, fit: bool, aspect: f32) -> (Rect, Option<Rect>) {
    let area = ui.available_rect_before_wrap();
    if compact {
        return (area, None);
    }
    if area.width() < 548.0 {
        let height = (area.height() * 0.54).min(area.width());
        let (grid, mut details) = area.split_top_bottom_at_y(area.top() + height);
        details.min.y += 6.0;
        return (grid, Some(details));
    }
    let max_width = (area.width() - 274.0).min(area.width() * 0.64);
    let width = if fit {
        max_width.min((area.height() * aspect).max(170.0))
    } else {
        max_width
    };
    let (grid, mut details) = area.split_left_right_at_x(area.left() + width);
    ui.painter().vline(
        details.left() + 5.0,
        details.y_range(),
        ui.visuals().window_stroke,
    );
    details.min.x += 12.0;
    (grid, Some(details))
}

impl Viewer {
    fn map_controls(&mut self, ui: &mut Ui) {
        let maps = [
            (Map::Background, "Background"),
            (Map::Window, "Window"),
            (Map::First, "$9800"),
            (Map::Second, "$9C00"),
        ];
        desktop::labeled(ui, "Map", 110.0, |ui| {
            desktop::dropdown(ui, "map", 110.0, &mut self.map, &maps)
        })
        .on_hover_text("Follow the LCDC background or window map, or select a fixed address.");
        let sets = [
            (TileSet::Auto, "Auto"),
            (TileSet::Signed, "$8800"),
            (TileSet::Unsigned, "$8000"),
        ];
        desktop::labeled(ui, "Tiles", 80.0, |ui| {
            desktop::dropdown(ui, "set", 80.0, &mut self.set, &sets)
        })
        .on_hover_text(
            "Auto follows LCDC bit 4. $8800 uses signed tile numbers relative to $9000.",
        );
        ui.checkbox(&mut self.viewport, "Viewport").on_hover_text(
            "Outline the 160 × 144 area starting at SCX and SCY, including wraparound.",
        );
    }

    fn tile_controls(&mut self, ui: &mut Ui, ppu: &PpuSnapshot) {
        let modes = [
            (Display::Paletted, "First palette"),
            (Display::Gray, "Grayscale"),
            (Display::Usage, "Palette usage"),
        ];
        desktop::labeled(ui, "Colors", 128.0, |ui| {
            desktop::dropdown(ui, "display", 128.0, &mut self.display, &modes)
        })
        .on_hover_text(
            "The first reference in either map sets the palette, then the first matching sprite.",
        );
        ui.label(if ppu.cgb { "Banks 0 and 1" } else { "Bank 0" });
    }

    fn controls(&mut self, ui: &mut Ui, ppu: &PpuSnapshot, compact: bool) {
        for (tab, title) in [
            (Tab::Map, "BG map"),
            (Tab::Tiles, "Tiles"),
            (Tab::Objects, "OAM"),
            (Tab::Palettes, "Palettes"),
        ] {
            if ui.selectable_value(&mut self.tab, tab, title).clicked() {
                self.details_only = false;
            }
        }
        if compact && self.tab != Tab::Palettes {
            ui.separator();
            ui.toggle_value(&mut self.details_only, "Details")
                .on_hover_text("Switch between the grid and the selected cell");
            if self.details_only {
                return;
            }
        } else {
            ui.separator();
        }
        match self.tab {
            Tab::Map => self.map_controls(ui),
            Tab::Tiles => self.tile_controls(ui, ppu),
            Tab::Objects => {
                let count = (0..40)
                    .filter(|&n| model::ObjectBounds::at(ppu, n).overlaps_lcd())
                    .count();
                ui.add(egui::Label::new(format!("{count} of 40 on screen  ·  8 × {}",model::sprite_height(ppu))).extend())
                        .on_hover_text("Dimmed entries are off screen. Priority and scanline limits can hide other sprites.");
            }
            Tab::Palettes => {
                ui.label(if ppu.native_color {
                    "Color"
                } else if ppu.cgb {
                    "Monochrome on Color"
                } else {
                    "Monochrome"
                });
                return;
            }
        }
        let pos = &mut self.cells[self.tab as usize];
        if self.tab != Tab::Objects {
            ui.checkbox(&mut pos.grid, "Grid");
        }
        ui.separator();
        let old_zoom = pos.zoom;
        desktop::dropdown(
            ui,
            "video zoom",
            66.0,
            &mut pos.zoom,
            &[
                (0, "Fit"),
                (1, "1×"),
                (2, "2×"),
                (3, "3×"),
                (4, "4×"),
                (6, "6×"),
                (8, "8×"),
            ],
        )
        .on_hover_text("Zoom the grid. Fit keeps all cells visible.");
        pos.reveal |= old_zoom != pos.zoom;
    }

    fn toolbar(&mut self, ui: &mut Ui, ppu: &PpuSnapshot, compact: bool) {
        ui.horizontal_wrapped(|ui| {
            if compact {
                // All four views and the Details toggle share a row at 320 pt.
                ui.spacing_mut().button_padding.x = 4.0;
                ui.spacing_mut().item_spacing.x = 4.0;
            }
            self.controls(ui, ppu, compact)
        });
        ui.separator();
    }

    fn draw(&mut self, ui: &mut Ui, snapshot: &UiSnapshot) -> Option<u16> {
        let ppu = &snapshot.ppu;
        let compact = ui.available_width() < 548.0 && ui.available_height() < 320.0;
        self.toolbar(ui, ppu, compact);
        let sheet = match self.tab {
            Tab::Map => Sheet::Map(self.map, self.set),
            Tab::Tiles => Sheet::Tiles(self.display),
            Tab::Objects => Sheet::Objects,
            Tab::Palettes => {
                self.palettes(ui, ppu);
                return None;
            }
        };
        self.cache.refresh(ui.ctx(), ppu, sheet);
        let grid = sheet.grid(ppu);
        let selected = &mut self.cells[self.tab as usize];
        selected.selected = selected.selected.min(grid.rows * grid.columns - 1);
        if compact && self.details_only {
            return self.scroll_details(ui, snapshot, sheet);
        }
        let aspect = if sheet == Sheet::Objects {
            1.42
        } else {
            grid.size()[0] as f32 / grid.size()[1] as f32
        };
        let (left, right) = regions(ui, compact, selected.zoom == 0, aspect);
        let open = ui
            .scope_builder(egui::UiBuilder::new().max_rect(left), |ui| {
                ui.shrink_clip_rect(left);
                self.atlas(ui, ppu, sheet)
            })
            .inner;
        let tab = self.tab;
        let memory = right.and_then(|rect| {
            ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
                ui.shrink_clip_rect(rect);
                self.scroll_details(ui, snapshot, sheet)
            })
            .inner
        });
        if open && self.tab == tab {
            let n = self.cells[tab as usize].selected;
            match sheet {
                Sheet::Map(map, set) => {
                    self.show_tile(ppu, Reference::map(ppu, map.base(ppu.lcdc) + n, set).tile)
                }
                Sheet::Objects => self.show_tile(ppu, Reference::object(ppu, n).tile),
                Sheet::Tiles(_) => {
                    let tile = Tile::from_cell(n, grid.columns);
                    if snapshot.debugger.vram_bank as usize == tile.bank {
                        return Some(tile.address());
                    }
                }
            }
        }
        memory
    }

    fn scroll_details(&mut self, ui: &mut Ui, snapshot: &UiSnapshot, sheet: Sheet) -> Option<u16> {
        egui::ScrollArea::vertical()
            .id_salt(("video-details", self.tab as u8))
            .auto_shrink([false, false])
            .show(ui, |ui| self.details(ui, snapshot, sheet))
            .inner
    }

    fn select(&mut self, tab: Tab, cell: usize) {
        if self.tab != tab {
            self.details_only = false;
        }
        self.tab = tab;
        let state = &mut self.cells[tab as usize];
        state.selected = cell;
        state.reveal = true;
    }

    fn show_tile(&mut self, ppu: &PpuSnapshot, tile: Tile) {
        let columns = Sheet::Tiles(self.display).grid(ppu).columns;
        self.select(Tab::Tiles, tile.cell(columns));
    }

    fn show_reference(&mut self, r: Reference) {
        if r.attrs.source == Source::Obj {
            self.select(Tab::Objects, usize::from(r.address - 0xfe00) / 4);
        } else {
            self.map = if r.address < 0x9c00 {
                Map::First
            } else {
                Map::Second
            };
            self.set = TileSet::Auto;
            self.select(Tab::Map, usize::from(r.address & 0x3ff));
        }
    }
}

impl VibeEmuApp {
    pub(super) fn draw_video(&mut self, ui: &mut Ui, snapshot: &UiSnapshot) {
        if let Some(addr) = self.vram_viewer.draw(ui, snapshot) {
            self.show_memory(ui.ctx(), addr);
        }
    }
}
