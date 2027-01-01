//! A modeless album. The printer has its own writer, so only a new picture
//! or an explicit action here needs a directory scan.
use super::*;
use egui::{ColorImage, TextureHandle, Ui, vec2};
use std::{collections::VecDeque, io, path::Path};
use vibe_emu_core::printer::Sheet;
use vibe_emu_frontend::prints::{Album, Entry, Notifications};

static ID: LazyLock<egui::ViewportId> = LazyLock::new(|| egui::ViewportId::from_hash_of("prints"));

pub(super) struct Gallery {
    album: Album,
    events: Option<Notifications>,
    open: bool,
    starred: bool,
    zoom: desktop::Zoom,
    list: Vec<Entry>,
    selected: Option<u64>,
    reveal: bool,
    pictures: VecDeque<(u64, Result<Picture, String>)>,
    deleting: Option<u64>,
    problem: Option<String>,
    saved: Option<desktop::paths::SavedFile>,
    exported: Option<desktop::paths::SavedFile>,
}

#[derive(Clone)]
struct Picture {
    full: TextureHandle,
    thumb: TextureHandle,
}

// A half-size nearest lookup can fall between four dots, and drivers disagree
// on which one wins. Average the original paper dots once when caching a
// picture, including on long rolls where more than two rows map to one.
fn thumbnail(image: &ColorImage) -> ColorImage {
    let [w, h] = image.resolution();
    let width = (w * 72 / h).clamp(1, 80);
    let height = (h * 80 / w).clamp(1, 72);
    let mut gray = Vec::with_capacity(width * height);
    for y in 0..height {
        for x in 0..width {
            let mut sum = 0u32;
            let mut count = 0;
            for row in y * h / height..(y + 1) * h / height {
                let offset = row * w;
                let slice = &image.pixels()[offset + x * w / width..offset + (x + 1) * w / width];
                count += slice.len() as u32;
                sum += slice.iter().map(|p| u32::from(p.r())).sum::<u32>();
            }
            gray.push(((sum + count / 2) / count) as u8);
        }
    }
    ColorImage::from_gray([width, height], &gray)
}

fn date(id: u64) -> String {
    desktop::paths::utc_time(id / 1_000_000)
}

impl VibeEmuApp {
    pub(super) fn connect_printer(&mut self) {
        self.disconnect_serial_peripheral();
        match self.gallery.album.connect() {
            Ok((port, events)) => {
                self.gb.lock().unwrap().replace_link(Box::new(port));
                self.gallery.events = Some(events);
                self.gallery.problem = None;
            }
            Err(error) => self.gallery.error("connect to printer", error),
        }
    }

    pub(super) fn printer_settings(&mut self, ui: &mut Ui) {
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            ui.strong(if self.gallery.attached() {
                "Ready to print"
            } else {
                "Disconnected"
            });
            if !self.gallery.attached() && ui.button("Retry").clicked() {
                self.connect_printer();
            }
            if ui.button("Print gallery…").clicked() {
                self.gallery.open(ui.ctx());
            }
        });
        if let Some(error) = &self.gallery.problem {
            crate::desktop::error(ui, error);
        }
        if self.gallery.attached() {
            ui.weak("Disconnect to use save states.");
        }
        desktop::paths::row(ui, "Print folder", self.gallery.album.folder());
    }

    pub(super) fn draw_print_gallery(&mut self, ctx: &egui::Context) {
        if !self.gallery.open {
            return;
        }
        let mut settings = false;
        let close = desktop::Window::new(*ID, "Print gallery", [548.0, 708.0])
            .min([362.0, 334.0])
            .escape(self.gallery.deleting.is_none())
            .show(ctx, |ui| settings = self.gallery.contents(ui));
        if settings {
            self.open_settings(ctx, OptionsTab::Peripherals);
        }
        if close || !self.gallery.open {
            self.gallery.open = false;
            self.gallery.deleting = None;
            self.gallery.pictures.clear();
        }
    }
}

impl Gallery {
    pub(super) fn new(folder: PathBuf) -> Self {
        Self {
            album: Album::new(folder),
            events: None,
            open: false,
            starred: false,
            zoom: desktop::Zoom::default(),
            list: Vec::new(),
            selected: None,
            reveal: false,
            pictures: VecDeque::new(),
            deleting: None,
            problem: None,
            saved: None,
            exported: None,
        }
    }

    pub(super) fn attached(&self) -> bool {
        self.events.is_some()
    }

    pub(super) fn detached(&mut self) {
        self.drain();
        self.events = None;
    }

    fn error(&mut self, operation: &str, error: impl std::fmt::Display) {
        self.problem = Some(format!("Could not {operation}. {error}"));
    }

    pub(super) fn label(&self, ctx: &egui::Context) -> &'static str {
        if self.problem.is_some() {
            "Check printer"
        } else if self.saved.as_ref().is_some_and(|f| f.recent(ctx)) {
            "Print saved"
        } else {
            "Printer"
        }
    }

    pub(super) fn poll(&mut self, ctx: &egui::Context) {
        if self.attached() {
            self.drain();
            if self.events.as_ref().is_some_and(Notifications::pending) {
                // A cartridge can pause or stop right as it finishes a sheet.
                ctx.request_repaint_after(Duration::from_millis(80));
            }
        }
    }

    fn drain(&mut self) {
        while let Some(event) = self.events.as_ref().and_then(Notifications::take) {
            match event {
                Ok(id) => {
                    self.saved = Some(desktop::paths::SavedFile::new(self.album.path(id)));
                    self.pictures.retain(|(key, _)| *key != id);
                    if self.open {
                        let follow = !self.starred
                            && self.deleting.is_none()
                            && self.selected == self.list.first().map(|p| p.id);
                        self.refresh(if follow { Some(id) } else { self.selected });
                    } else if !self.starred {
                        self.selected = Some(id);
                    }
                }
                Err(e) => self.error("save print", e),
            }
        }
    }

    pub(super) fn open(&mut self, ctx: &egui::Context) {
        desktop::window::focus(ctx, *ID);
        self.open = true;
        self.pictures.clear();
        self.refresh(self.selected);
    }

    fn refresh(&mut self, wanted: Option<u64>) {
        match self.album.entries() {
            Ok(mut list) => {
                if self.starred {
                    list.retain(|p| p.favorite);
                }
                let idx = self.index().unwrap_or_default();
                self.selected = wanted
                    .filter(|&id| list.iter().any(|p| p.id == id))
                    .or_else(|| {
                        list.get(idx.min(list.len().saturating_sub(1)))
                            .map(|p| p.id)
                    });
                self.list = list;
                self.reveal = true;
            }
            Err(e) => self.error("read the gallery", e),
        }
    }

    fn index(&self) -> Option<usize> {
        let id = self.selected?;
        self.list
            .binary_search_by_key(&std::cmp::Reverse(id), |p| std::cmp::Reverse(p.id))
            .ok()
    }

    fn image(&self, id: u64) -> io::Result<ColorImage> {
        let pixels = self.album.pixels(id)?;
        Ok(ColorImage::from_gray(
            [Sheet::WIDTH, pixels.len() / Sheet::WIDTH],
            &pixels,
        ))
    }

    fn texture(&mut self, ctx: &egui::Context, id: u64) -> Result<Picture, String> {
        let cell = if let Some(pos) = self.pictures.iter().position(|p| p.0 == id) {
            self.pictures.remove(pos).unwrap()
        } else {
            let result = self
                .image(id)
                .map(|image| Picture {
                    thumb: ctx.load_texture(
                        format!("thumb-{id}"),
                        thumbnail(&image),
                        egui::TextureOptions::LINEAR,
                    ),
                    full: ctx.load_texture(
                        format!("print-{id}"),
                        image,
                        egui::TextureOptions::NEAREST,
                    ),
                })
                .map_err(|e| e.to_string());
            (id, result)
        };
        let out = cell.1.clone();
        self.pictures.push_front(cell);
        self.pictures.truncate(18);
        out
    }

    fn export(&self, id: u64, path: &Path) -> io::Result<()> {
        // Never truncate a managed print if the player chooses its own
        // file in Save As. Resolve existing symlinks before comparing.
        let resolved = path.canonicalize();
        let dest = resolved.as_deref().unwrap_or(path);
        if let Some(folder) = dest.parent()
            && folder.canonicalize()? == self.album.folder().canonicalize()?
            && dest
                .file_name()
                .is_some_and(|s| s.to_string_lossy().to_lowercase().starts_with("print-"))
        {
            return Err(io::Error::other(
                "Choose a different name or folder for this copy.",
            ));
        }
        std::fs::write(path, self.album.png(id)?)
    }

    fn commands(&mut self, ui: &mut Ui, entry: Entry, readable: bool) {
        let id = entry.id;
        ui.horizontal_wrapped(|ui| {
            if ui
                .selectable_label(entry.favorite, "Favorite")
                .on_hover_text("Keep this print in Favorites")
                .clicked()
            {
                match self.album.set_favorite(id, !entry.favorite) {
                    Ok(()) => self.refresh(Some(id)),
                    Err(e) => self.error("update favorite", e),
                }
            }
            if ui
                .add_enabled(readable, egui::Button::new("Copy image"))
                .clicked()
            {
                match self.image(id) {
                    Ok(image) => ui.ctx().copy_image(image),
                    Err(e) => self.error("copy print", e),
                }
            }
            if ui
                .add_enabled(readable, egui::Button::new("Export PNG…"))
                .clicked()
                && let Some(path) = FileDialog::new()
                    .add_filter("PNG", &["png"])
                    .set_file_name(format!("vibeEmu-{id}.png"))
                    .save_file()
            {
                match self.export(id, &path) {
                    Ok(()) => self.exported = Some(desktop::paths::SavedFile::new(path)),
                    Err(e) => self.error("export print", e),
                }
            }
            if ui.button("Delete…").clicked() {
                self.deleting = Some(id);
            }
        });
    }

    fn confirm_delete(&mut self, ctx: &egui::Context) {
        let Some(id) = self.deleting else {
            return;
        };
        let dialog = desktop::modal(ctx, egui::Id::unique("remove-print")).show(ctx, |ui| {
            ui.set_width(270.0);
            ui.strong("Delete this print?");
            ui.label(format!("This deletes the gallery PNG from {}.", date(id)));
            desktop::actions(ui, "Delete", true, "Cancel")
        });
        if dialog.inner == Some(true) {
            match self.album.remove(id) {
                Ok(()) => {
                    self.pictures.retain(|entry| entry.0 != id);
                    self.refresh(None);
                }
                Err(e) => self.error("delete print", e),
            }
        }
        if dialog.inner.is_some() || dialog.should_close() {
            self.deleting = None;
        }
    }

    fn toolbar(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            let previous = self.starred;
            ui.selectable_value(&mut self.starred, false, "All prints");
            ui.selectable_value(&mut self.starred, true, "Favorites");
            if self.starred != previous {
                self.refresh(self.selected);
            }
            let Some(index) = self.index() else {
                return;
            };
            let last = self.list.len() - 1;
            let key = |key| {
                self.deleting.is_none()
                    && ui.input(|i| i.focused)
                    && !ui.ctx().egui_wants_keyboard_input()
                    && shortcuts::consume(ui.ctx(), egui::Modifiers::NONE, key)
            };
            let back = key(egui::Key::ArrowLeft);
            let next = key(egui::Key::ArrowRight);
            ui.separator();
            let newer = ui
                .add_enabled(index > 0, egui::Button::new("Newer"))
                .on_hover_text("Previous print (Left)")
                .clicked();
            crate::desktop::readout(
                ui,
                format!("{} / {}", index + 1, last + 1),
                &["8888 / 8888"],
            );
            let older = ui
                .add_enabled(index < last, egui::Button::new("Older"))
                .on_hover_text("Next print (Right)")
                .clicked();
            let target = if back || newer {
                index.saturating_sub(1)
            } else if next || older {
                (index + 1).min(last)
            } else {
                index
            };
            if index != target {
                self.selected = Some(self.list[target].id);
                self.reveal = true;
            }
        });
    }

    fn filmstrip(&mut self, ui: &mut Ui) {
        if self.list.len() < 2 {
            return;
        }
        let pitch = 96.0;
        let count = self.list.len();
        let selected = self.index();
        let mut area = egui::ScrollArea::horizontal().max_height(96.0);
        if std::mem::take(&mut self.reveal)
            && let Some(i) = selected
        {
            area = area.horizontal_scroll_offset(
                ((i as f32 + 0.5) * pitch - ui.available_width() / 2.0).max(0.0),
            );
        }
        area.show_viewport(ui, |ui, viewport| {
            ui.set_min_size(vec2(pitch * count as f32, 86.0));
            let origin = ui.min_rect().min;
            let first = (viewport.min.x / pitch).max(0.0) as usize;
            let end = ((viewport.max.x / pitch).ceil() as usize).min(count);
            for i in first..end {
                let id = self.list[i].id;
                let rect = egui::Rect::from_min_size(
                    origin + vec2(pitch * i as f32, 1.0),
                    vec2(90.0, 82.0),
                );
                let button = match self.texture(ui.ctx(), id) {
                    Ok(picture) => egui::Button::image(egui::Image::new(&picture.thumb)),
                    Err(_) => egui::Button::new("?"),
                };
                if ui
                    .put(rect, button.selected(Some(i) == selected))
                    .on_hover_text(date(id))
                    .clicked()
                {
                    self.selected = Some(id);
                }
            }
        });
    }

    fn preview(&mut self, ui: &mut Ui, id: u64, tex: &TextureHandle) {
        // Fit short prints on whole physical pixels even at fractional OS
        // scale. Let tall rolls scroll, keeping the text large enough to read.
        let dims = tex.resolution_vec2();
        let ppp = ui.ctx().pixels_per_point();
        let room = ui.available_size();
        let width = (room.x - 18.0) * ppp / dims.x;
        let height = room.y * ppp / dims.y;
        let scale = if dims.y > 192.0 {
            width
        } else {
            width.min(height.max((2.0 * ppp).floor()))
        };
        let fit = scale.floor().clamp(1.0, 12.0) / ppp;
        if ui.rect_contains_pointer(ui.available_rect_before_wrap()) {
            self.zoom.gesture(ui, fit, false);
        }
        let size = dims * self.zoom.fixed().unwrap_or(fit);
        egui::ScrollArea::both()
            .id_salt(("paper", id))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let canvas = room.max(size);
                let (rect, _) = ui.allocate_exact_size(canvas, egui::Sense::hover());
                ui.painter()
                    .rect_filled(rect, 3.0, ui.visuals().faint_bg_color);
                let pos = ((rect.center() - size / 2.0).to_vec2() * ppp).round() / ppp;
                let paper = egui::Rect::from_min_size(pos.to_pos2(), size);
                egui::Image::new((tex.id(), size)).paint_at(ui, paper);
            });
    }

    pub(super) fn contents(&mut self, ui: &mut Ui) -> bool {
        let mut settings = false;
        if desktop::footer(ui, |ui| {
            if ui.button("Refresh").clicked() {
                self.pictures.clear();
                self.refresh(self.selected);
            }
            settings = ui.button("Peripherals…").clicked();
        }) {
            self.open = false;
        }
        self.toolbar(ui);
        ui.separator();
        if let Some(problem) = &self.problem {
            let remove = ui
                .horizontal(|ui| {
                    let button = ui.button("Dismiss").clicked();
                    crate::desktop::error(ui, problem);
                    button
                })
                .inner;
            if remove {
                self.problem = None;
            }
        }
        let Some(index) = self.index() else {
            ui.vertical_centered(|ui| {
                ui.add_space(24.0);
                if self.starred {
                    ui.strong("No favorites yet");
                } else {
                    ui.strong("No prints yet");
                    if !self.attached() {
                        ui.label("Choose Game Boy Printer in Peripherals.");
                    }
                }
            });
            return settings;
        };
        let entry = self.list[index].clone();
        let id = entry.id;
        let result = self.texture(ui.ctx(), id);
        self.commands(ui, entry, result.is_ok());
        self.filmstrip(ui);
        if let Some(current) = self.selected {
            let result = if id == current {
                result
            } else {
                self.texture(ui.ctx(), current)
            };
            match result {
                Ok(Picture { full: tex, .. }) => {
                    ui.horizontal_wrapped(|ui| {
                        ui.weak(date(current));
                        ui.separator();
                        ui.label(format!(
                            "{} × {} px",
                            tex.resolution()[0],
                            tex.resolution()[1]
                        ));
                        self.zoom.menu(ui, desktop::Zoom::WIDTH);
                        if let Some(file) = self.exported.as_ref().filter(|f| f.recent(ui.ctx())) {
                            ui.separator();
                            file.label(ui, "PNG exported");
                        }
                    });
                    self.preview(ui, current, &tex);
                }
                Err(message) => {
                    crate::desktop::error(ui, format!("Could not open this print. {message}"));
                }
            }
        }
        self.confirm_delete(ui.ctx());
        settings
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn thumbnails_average_all_dots_and_fit_long_rolls() {
        let mut pixels = vec![0; 160 * 144];
        pixels[0] = 255;
        pixels[161] = 85;
        let card = thumbnail(&ColorImage::from_gray([160, 144], &pixels));
        assert_eq!(card.resolution(), [80, 72]);
        assert_eq!(card.pixels()[0].r(), 85);
        assert_eq!(card.pixels()[1].r(), 0);
        for (height, width) in [(288, 40), (4608, 2)] {
            let dots = vec![170; 160 * height];
            let roll = thumbnail(&ColorImage::from_gray([160, height], &dots));
            assert_eq!(roll.resolution(), [width, 72]);
            assert!(roll.pixels().iter().all(|p| p.r() == 170));
        }
    }

    #[test]
    fn export_leaves_managed_prints_untouched() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("prints");
        fs::create_dir(&folder).unwrap();
        let gallery = Gallery::new(folder);
        let path = gallery.album.path(5);
        let mut bytes = Vec::new();
        capture::write_png(
            &mut bytes,
            Sheet::WIDTH as u32,
            16,
            png::ColorType::Grayscale,
            &[85; 160 * 16],
        )
        .unwrap();
        fs::write(&path, &bytes).unwrap();
        let other = gallery.album.path(6);
        fs::write(&other, b"kept").unwrap();
        assert!(gallery.export(5, &path).is_err());
        assert!(gallery.export(5, &other).is_err());
        assert_eq!(fs::read(other).unwrap(), b"kept");
        let dest = dir.path().join("print-5.png");
        gallery.export(5, &dest).unwrap();
        assert_eq!(fs::read(&dest).unwrap(), bytes);
        assert_eq!(fs::read(&path).unwrap(), bytes);
        assert!(gallery.export(6, &dest).is_err());
        assert_eq!(fs::read(&dest).unwrap(), bytes);
    }
}
