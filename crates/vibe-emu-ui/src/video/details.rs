use super::atlas::outline;
use super::*;

pub(super) fn property(ui: &mut Ui, label: &str, value: impl ToString) {
    ui.label(label);
    ui.monospace(value.to_string());
    ui.end_row();
}

fn flags(a: Attributes) -> String {
    let mut labels = vec![];
    if a.x_flip {
        labels.push("X flip");
    }
    if a.y_flip {
        labels.push("Y flip");
    }
    if a.priority {
        labels.push(if a.source == Source::Obj {
            "Behind BG"
        } else {
            "Priority"
        });
    }
    if labels.is_empty() {
        "None".into()
    } else {
        labels.join(", ")
    }
}

fn palette_button(ui: &mut Ui, ppu: &PpuSnapshot, attrs: Attributes) -> bool {
    let colors = attrs.colors(ppu).map(color);
    let text = format!("{} {}", attrs.source.name(), attrs.palette);
    let chip = egui::Atom::paint(vec2(48.0, 14.0), move |ui, args| {
        for (n, c) in colors.into_iter().enumerate() {
            let rect =
                Rect::from_min_size(args.rect.min + vec2(12.0 * n as f32, 0.0), vec2(12.0, 14.0));
            ui.painter().rect_filled(rect, 0, c);
        }
    });
    let response = ui.button((chip, text));
    response.on_hover_text("Inspect this palette").clicked()
}

fn preview(ui: &mut Ui, id: egui::TextureId, uv: Rect, aspect: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(88.0, 88.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 0, ui.visuals().faint_bg_color);
    let size = vec2(80.0 * aspect.min(1.0), 80.0 / aspect.max(1.0));
    p.image(
        id,
        Rect::from_center_size(rect.center(), size),
        uv,
        Color32::WHITE,
    );
}

impl Viewer {
    fn object_screen(&mut self, ui: &mut Ui, ppu: &PpuSnapshot, index: usize) {
        let (rect, response) = ui.allocate_exact_size(vec2(160.0, 144.0), Sense::click());
        let p = ui.painter();
        p.image(
            self.cache.screen.id(),
            rect,
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            Color32::WHITE,
        );
        let bounds = model::ObjectBounds::at(ppu, index);
        if bounds.overlaps_lcd() {
            let sprite = Rect::from_min_size(
                rect.min + vec2(bounds.x as f32, bounds.y as f32),
                vec2(8.0, bounds.height as f32),
            );
            outline(&p.with_clip_rect(p.clip_rect().intersect(rect)), sprite);
        }
        if let Some(point) = response
            .hover_pos()
            .or_else(|| response.interact_pointer_pos())
        {
            let at = point - rect.min;
            if let Some(next) = model::ObjectBounds::pick(ppu, index, at.x as i16, at.y as i16) {
                if response.clicked() {
                    self.select(Tab::Objects, next);
                }
                response
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(format!(
                        "Select sprite {next}. Click again to cycle through overlaps."
                    ));
            } else {
                response.on_hover_text("Click a sprite to inspect its OAM entry. The outline follows its bounds, even if it is hidden.");
            }
        }
    }

    pub(super) fn details(
        &mut self,
        ui: &mut Ui,
        snapshot: &UiSnapshot,
        sheet: Sheet,
    ) -> Option<u16> {
        let ppu = &snapshot.ppu;
        let grid = sheet.grid(ppu);
        let cell = self.cells[self.tab as usize].selected;
        let (title, tile, reference) = match sheet {
            Sheet::Map(map, set) => {
                let r = Reference::map(ppu, map.base(ppu.lcdc) + cell, set);
                (
                    format!("Map cell ({}, {})", cell % 32, cell / 32),
                    r.tile,
                    Some(r),
                )
            }
            Sheet::Objects => {
                let r = Reference::object(ppu, cell);
                (format!("Sprite {cell}"), r.tile, Some(r))
            }
            Sheet::Tiles => {
                let tile = Tile::from_cell(cell, grid.columns);
                (
                    format!("Tile ${:02X}  ·  Bank {}", tile.index, tile.bank),
                    tile,
                    None,
                )
            }
        };
        let attr = reference
            .map(|r| r.attrs)
            .or_else(|| self.cache.usage().first(tile));
        let mut memory = None;
        let image = sheet == Sheet::Objects;
        let room = ui.available_width();
        let side = image && room >= 472.0;
        ui.horizontal_wrapped(|ui| {
            ui.strong(title);
            if let Some(r) = reference {
                ui.monospace(format!("${:04X}", r.address));
            }
        });
        ui.horizontal_top(|ui| {
            preview(
                ui,
                self.cache.texture.id(),
                grid.uv(cell),
                8.0 / grid.height as f32,
            );
            ui.add_space(4.0);
            ui.vertical(|ui| {
                if side {
                    ui.set_width(room - 282.0);
                }
                egui::Grid::new(("graphics-properties", self.tab as u8))
                    .spacing([9.0, 1.0])
                    .min_col_width(36.0)
                    .show(ui, |ui| {
                        property(ui, "VRAM", tile.label());
                        if let Some(r) = reference {
                            property(ui, "Tile ID", format!("${:02X}", r.raw_tile));
                            if image || ppu.native_color {
                                property(ui, "Attributes", format!("${:02X}", r.raw_attr));
                            }
                        }
                        if image {
                            let bounds = model::ObjectBounds::at(ppu, cell);
                            property(
                                ui,
                                "OAM X, Y",
                                format!("{}, {}", bounds.x + 8, bounds.y + 16),
                            );
                            let position = if bounds.overlaps_lcd() {
                                format!("{}, {}", bounds.x, bounds.y)
                            } else {
                                format!("{}, {} (off)", bounds.x, bounds.y)
                            };
                            property(ui, "Screen", position);
                        }
                        if let Some(a) = attr {
                            if image || ppu.native_color {
                                property(ui, "Flags", flags(a));
                            }
                            desktop::field_label(
                                ui,
                                if reference.is_some() {
                                    "Palette"
                                } else {
                                    "First use"
                                },
                            );
                            if palette_button(ui, ppu, a) {
                                self.palette = (a.source, a.palette, 0);
                                self.tab = Tab::Palettes;
                            }
                            ui.end_row();
                        } else {
                            property(ui, "First use", "Unused");
                        }
                    });
            });
            if side {
                self.object_screen(ui, ppu, cell);
            }
        });
        ui.horizontal_wrapped(|ui| {
            if reference.is_some() && ui.button("Show tile").clicked() {
                self.show_tile(ppu, tile);
            }
            let address = reference.map_or_else(|| tile.address(), |r| r.address);
            let mapped = reference.is_some() || snapshot.debugger.vram_bank as usize == tile.bank;
            let target = match sheet {
                Sheet::Map(..) if snapshot.debugger.vram_bank != 0 => "Attributes",
                Sheet::Map(..) => "Map",
                Sheet::Objects => "OAM",
                Sheet::Tiles => "Tile",
            };
            if ui
                .add_enabled(mapped, egui::Button::new("Go to memory"))
                .on_hover_text(format!("{target} ${address:04X}"))
                .on_disabled_hover_text("The CPU is mapped to a different VRAM bank.")
                .clicked()
            {
                memory = Some(address);
            }
            if ui
                .button("Copy address")
                .on_hover_text(tile.label())
                .clicked()
            {
                ui.ctx().copy_text(tile.label());
            }
        });
        if self.display == Display::Usage {
            Self::legend(ui, ppu, sheet);
        }
        match sheet {
            Sheet::Map(map, set) => {
                let base = map.base(ppu.lcdc) + 0x8000;
                let tiles = if set.signed(ppu.lcdc) {
                    "$8800"
                } else {
                    "$8000"
                };
                ui.weak(format!(
                    "Map ${base:04X}  ·  Tiles {tiles}  ·  SCX {}  ·  SCY {}",
                    ppu.scx, ppu.scy
                ));
            }
            Sheet::Objects if !side => self.object_screen(ui, ppu, cell),
            Sheet::Tiles => self.references(ui, tile),
            _ => {}
        }
        memory
    }

    fn legend(ui: &mut Ui, ppu: &PpuSnapshot, sheet: Sheet) {
        ui.separator();
        ui.label("Palette usage");
        let sources: &[Source] = match sheet {
            Sheet::Map(..) => &[Source::Bg],
            Sheet::Objects => &[Source::Obj],
            Sheet::Tiles => &[Source::Bg, Source::Obj],
        };
        for &source in sources {
            ui.horizontal(|ui| {
                ui.add_sized([28.0, 20.0], egui::Label::new(source.name()));
                ui.spacing_mut().item_spacing.x = 1.0;
                for n in 0..source.palettes(ppu) {
                    let c = color(colors::swatch(source, n));
                    let (r, _) = ui.allocate_exact_size(vec2(20.0, 18.0), Sense::hover());
                    ui.painter().rect_filled(r, 0, c);
                    let text = if c.intensity() > 0.55 {
                        Color32::BLACK
                    } else {
                        Color32::WHITE
                    };
                    ui.painter().text(
                        r.center(),
                        Align2::CENTER_CENTER,
                        n.to_string(),
                        egui::TextStyle::Small.resolve(ui.style()),
                        text,
                    );
                }
            });
        }
    }

    fn references(&mut self, ui: &mut Ui, tile: Tile) {
        let refs = self.cache.usage().references(tile);
        ui.separator();
        if refs.is_empty() {
            ui.weak("No map or sprite references.");
            return;
        }
        ui.strong(format!("References ({})", refs.len()))
            .on_hover_text(
                "Both maps and all OAM records, including entries outside the visible picture.",
            );
        let mut jump = None;
        egui::ScrollArea::vertical()
            .id_salt(("references", tile.cell(32)))
            .max_height(ui.available_height().clamp(80.0, 360.0))
            .show_rows(ui, 21.0, refs.len(), |ui, range| {
                for r in &refs[range] {
                    let label = if r.attrs.source == Source::Bg {
                        let offset = r.address & 0x3ff;
                        format!("Map ({:2}, {:2})", offset % 32, offset / 32)
                    } else {
                        format!("Sprite {:2}   ", (r.address - 0xfe00) / 4)
                    };
                    let title = format!(
                        "${:04X}  {label}  {} {}",
                        r.address,
                        r.attrs.source.name(),
                        r.attrs.palette
                    );
                    let button =
                        egui::Button::selectable(false, egui::RichText::new(&title).monospace())
                            .min_size(vec2(ui.available_width(), 21.0))
                            .truncate();
                    if ui.add(button).on_hover_text(&title).clicked() {
                        jump = Some(*r);
                    }
                }
            });
        if let Some(r) = jump {
            self.show_reference(r);
        }
    }
}
