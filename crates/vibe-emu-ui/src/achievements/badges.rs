//! Only rows that reach the clip rectangle request a texture. Leave a slot
//! free for a newly earned badge even while the player scrolls the list.
use super::*;
use egui::{Rect, TextureHandle, TextureOptions};
use std::collections::HashMap;
use vibe_emu_frontend::image::RgbaImage;

const CAPACITY: usize = 80;
const LIST_REQUESTS: usize = 3;
const RETRY: Duration = Duration::from_secs(45);

#[derive(Default)]
pub(super) struct Badges {
    cache: HashMap<String, Entry>,
    pending: Vec<(String, mpsc::Receiver<Option<RgbaImage>>)>,
}

struct Entry {
    texture: Option<TextureHandle>,
    used: Instant,
    retry: Instant,
}

impl Badges {
    #[cfg(test)]
    pub(super) fn sample(&mut self, ctx: &egui::Context, name: &str) {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../vibe-emu-achievements/tests/fixtures")
            .join(name);
        let image = vibe_emu_frontend::image::read_icon(&std::fs::read(path).unwrap(), 64).unwrap();
        self.insert(ctx, name.to_owned(), Some(image));
    }

    fn insert(&mut self, ctx: &egui::Context, name: String, image: Option<RgbaImage>) {
        if self.cache.len() >= CAPACITY
            && let Some((old, _)) = self.cache.iter().min_by_key(|(_, e)| e.used)
        {
            self.cache.remove(&old.clone());
        }
        let texture = image.map(|image| {
            let pixels = egui::ColorImage::from_rgba_unmultiplied(
                [image.width as usize, image.height as usize],
                &image.rgba,
            );
            ctx.load_texture(&name, pixels, TextureOptions::LINEAR)
        });
        let now = Instant::now();
        self.cache.insert(
            name,
            Entry {
                texture,
                used: now,
                retry: now + RETRY,
            },
        );
    }

    fn poll(&mut self, ctx: &egui::Context) {
        for i in (0..self.pending.len()).rev() {
            let image = match self.pending[i].1.try_recv() {
                Ok(image) => image,
                Err(mpsc::TryRecvError::Empty) => continue,
                Err(mpsc::TryRecvError::Disconnected) => None,
            };
            let (file, _) = self.pending.swap_remove(i);
            self.insert(ctx, file, image);
        }
    }

    fn texture(
        &mut self,
        ctx: &egui::Context,
        file: &str,
        priority: bool,
    ) -> Option<egui::TextureId> {
        if file.is_empty() {
            return None;
        }
        self.poll(ctx);
        if let Some(entry) = self.cache.get_mut(file) {
            entry.used = Instant::now();
            if entry.texture.is_some() || entry.used < entry.retry {
                return entry.texture.as_ref().map(TextureHandle::id);
            }
        }
        if self.pending.len() >= LIST_REQUESTS + usize::from(priority)
            || self.pending.iter().any(|(key, _)| key == file)
        {
            return None;
        }
        let (tx, rx) = mpsc::sync_channel(1);
        let name = file.to_owned();
        let repaint = ctx.clone();
        let viewport = ctx.viewport_id();
        let spawned = thread::Builder::new()
            .name("achievement-badge".into())
            .spawn(move || {
                let image = vibe_emu_achievements::fetch_badge(&name);
                if tx.send(image).is_ok() {
                    repaint.request_repaint_of(viewport);
                    repaint.request_repaint_of(egui::ViewportId::ROOT);
                }
            });
        if spawned.is_ok() {
            self.pending.push((file.to_owned(), rx));
        } else {
            self.insert(ctx, file.to_owned(), None);
        }
        None
    }

    pub fn paint(&mut self, ui: &Ui, rect: Rect, file: &str, earned: bool, priority: bool) {
        if !ui.is_rect_visible(rect) {
            return;
        }
        let painter = ui.painter_at(rect);
        if let Some(texture) = self.texture(ui.ctx(), file, priority) {
            painter.image(
                texture,
                rect,
                Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.)),
                Color32::WHITE,
            );
        } else {
            let fill = if earned {
                Color32::from_rgb(49, 46, 39)
            } else {
                ui.visuals().faint_bg_color
            };
            painter.rect_filled(rect, 4., fill);
            let glyph = Rect::from_center_size(rect.center(), vec2(16., 16.));
            desktop::Icon::Trophy.paint(ui, glyph, ui.visuals().text_color());
        }
    }
}
