//! Play and the debugger share the same picture. Keep the last uploaded
//! texture until the frame, crop or an active display filter changes.
use super::*;
use vibe_emu_frontend::palette::{CgbColors, Palette};

/// The worker, mailbox and player each own one picture. Only swap vectors
/// while holding the lock. A slow or hidden window can miss presentations,
/// but its next paint must see the newest picture and the full frame count.
#[derive(Default, Clone)]
pub(super) struct Frames(Arc<Mutex<Pending>>);

#[derive(Default)]
struct Pending {
    pixels: Vec<u32>,
    count: u64,
    rumble_sum: u64,
    stop: Option<DebuggerPauseReason>,
    repaint: Option<egui::Context>,
    next_present: Option<Instant>,
}

impl Pending {
    fn wake_delay(&mut self, now: Instant, accelerated: bool) -> Duration {
        if !accelerated {
            self.next_present = None;
            return Duration::ZERO;
        }
        // Use the intended presentation time, not the actual time the last
        // repaint woke up. Timer jitter would otherwise accumulate every
        // frame. Input-driven paints and long stalls rebase the schedule.
        let due = self.next_present.unwrap_or(now);
        self.next_present = Some(if due < now || due > now + FRAME_TIME {
            now + FRAME_TIME
        } else {
            due + FRAME_TIME
        });
        due.saturating_duration_since(now).min(FRAME_TIME)
    }
}

impl Frames {
    pub fn connect(&self, ctx: &egui::Context) {
        let mut pending = self.0.lock().unwrap();
        // The machine may already have run during graphics initialization.
        // The initial Screen reads those pixels directly. Do not attribute
        // startup frames to the first half-second of interactive playback.
        pending.count = 0;
        pending.rumble_sum = 0;
        pending.repaint = Some(ctx.clone());
    }

    pub fn publish(&self, pixels: &mut Vec<u32>, accelerated: bool, rumble: u16) {
        let mut pending = self.0.lock().unwrap();
        std::mem::swap(pixels, &mut pending.pixels);
        pending.count += 1;
        pending.rumble_sum += u64::from(rumble);
        // Coalesce redraws when the worker outruns the monitor. Never call
        // egui while holding either the mailbox or the machine lock.
        if pending.count == 1
            && let Some(ctx) = pending.repaint.clone()
        {
            let delay = pending.wake_delay(Instant::now(), accelerated);
            drop(pending);
            // egui schedules two passes for an immediate request. A nonzero
            // delay requests just one, even on high refresh rate displays.
            ctx.request_repaint_after_for(
                delay.max(Duration::from_micros(1)),
                egui::ViewportId::ROOT,
            );
        }
    }

    pub fn stop(&self, reason: DebuggerPauseReason) {
        // Never block the worker on a full presentation queue. In particular,
        // a step or a breakpoint can finish while the player is minimized.
        self.0.lock().unwrap().stop = Some(reason);
        self.wake();
    }

    /// A stopped machine can still change without publishing a picture.
    /// Release the mailbox before notifying egui, as in `publish`.
    pub fn wake(&self) {
        let ctx = self.0.lock().unwrap().repaint.clone();
        if let Some(ctx) = ctx {
            ctx.request_repaint_of(egui::ViewportId::ROOT);
        }
    }

    pub fn receive(&self, screen: &mut Screen) -> (u64, Option<DebuggerPauseReason>, Option<u16>) {
        let mut pending = self.0.lock().unwrap();
        let count = std::mem::take(&mut pending.count);
        if count != 0 {
            screen.swap(&mut pending.pixels);
        }
        // Coalesce motor pulses too. An extra UI pass with no new frame
        // must not be mistaken for the game turning the motor off.
        let sum = std::mem::take(&mut pending.rumble_sum);
        let strength = (count != 0).then(|| sum.div_ceil(count) as u16);
        (count, pending.stop.take(), strength)
    }

    pub fn discard(&self) {
        let mut pending = self.0.lock().unwrap();
        pending.count = 0;
        pending.rumble_sum = 0;
        pending.stop = None;
        pending.next_present = None;
    }
}

#[derive(Default)]
pub(super) struct Screen {
    pixels: Vec<u32>,
    texture: Option<egui::TextureHandle>,
    uploaded: Option<Options>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Options {
    border: bool,
    filter: VideoFilterConfig,
    colors: CgbColors,
    cgb: bool,
    shades: Palette,
    scale: usize,
}

impl Screen {
    pub fn new(pixels: Vec<u32>) -> Self {
        Self {
            pixels,
            ..Self::default()
        }
    }

    pub fn swap(&mut self, next: &mut Vec<u32>) {
        std::mem::swap(&mut self.pixels, next);
        self.uploaded = None;
    }

    pub fn refresh(&mut self, gb: &GameBoy) {
        gb.frame(FrameSource::Display).copy_to(&mut self.pixels);
        self.uploaded = None;
    }

    fn view(&self, border: bool) -> Picture<'_> {
        let sgb = self.pixels.len() == 256 * 224;
        // The 160 × 144 LCD is centered in the 256 × 224 SGB picture.
        let (offset, width, height) = match (sgb, border) {
            (true, true) => (0, 256, 224),
            (true, false) => (40 * 256 + 48, 160, 144),
            (false, _) => (0, 160, 144),
        };
        Picture {
            pixels: &self.pixels[offset..],
            stride: if sgb { 256 } else { 160 },
            width,
            height,
        }
    }

    fn texture(&mut self, ctx: &egui::Context, options: Options) -> &egui::TextureHandle {
        if self.uploaded != Some(options) {
            let image = self.view(options.border).image(options);
            match &mut self.texture {
                Some(tex) => tex.set(image, egui::TextureOptions::NEAREST),
                None => {
                    self.texture = Some(ctx.load_texture(
                        "gb_framebuffer",
                        image,
                        egui::TextureOptions::NEAREST,
                    ))
                }
            }
            self.uploaded = Some(options);
        }
        self.texture.as_ref().unwrap()
    }

    #[cfg(test)]
    pub fn handle(&self) -> &egui::TextureHandle {
        self.texture.as_ref().unwrap()
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum PictureMode {
    Play,
    Preview,
    FullscreenPreview,
}

impl VibeEmuApp {
    pub(super) fn picture(&self) -> Picture<'_> {
        self.screen.view(self.ui_config.show_sgb_border)
    }

    pub(super) fn frame_dimensions(&self) -> (usize, usize) {
        self.picture().dimensions()
    }

    pub(super) fn draw_picture(&mut self, ui: &mut egui::Ui, mode: PictureMode) -> egui::Response {
        let (width, height) = self.frame_dimensions();
        let area = ui.available_rect_before_wrap();
        let pixels = egui::vec2(width as f32, height as f32);
        let (factor, rect, uv, response) = if mode == PictureMode::Preview {
            let (crop, response) = self.preview.interact(ui, area, pixels);
            (crop.scale, crop.rect, crop.uv, response)
        } else {
            let integer = mode == PictureMode::FullscreenPreview
                || self.ui_config.window_size.use_integer_scaling();
            let factor = desktop::fit(area.size(), (width, height), integer);
            let rect = egui::Rect::from_center_size(area.center(), pixels * factor);
            let response = ui.allocate_rect(rect, egui::Sense::click());
            (
                factor,
                rect,
                egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.)),
                response,
            )
        };
        let filter = self.ui_config.video_filter;
        // The nearest sampler on the texture can expand the original pixels
        // at any scale. Only per-axis interpolation and patterns need a
        // larger CPU image, sized for the pane actually showing the game.
        let scale = if filter == VideoFilterConfig::default() {
            1
        } else {
            factor.round().clamp(1.0, WindowSize::SCALES.len() as f32) as usize
        };
        let texture = self.screen.texture(
            ui.ctx(),
            Options {
                border: self.ui_config.show_sgb_border,
                filter,
                colors: self.ui_config.cgb_colors,
                cgb: self.console.cgb,
                shades: self.console.dmg_palette,
                scale,
            },
        );
        ui.painter()
            .image(texture.id(), rect, uv, egui::Color32::WHITE);
        // A detached preview has its own bar unless it is full-screen.
        let detached = ui.ctx().viewport_id() != egui::ViewportId::ROOT;
        if self.achievements.has_notice()
            && if detached {
                mode == PictureMode::FullscreenPreview
            } else {
                !self.chrome().status
            }
        {
            self.achievements.draw_in_margin(ui, area, rect);
        }
        if self.paused
            && self
                .debugger_state
                .pause_reason()
                .is_some_and(DebuggerPauseReason::resume_on_picture_click)
            && !self.commands_blocked()
            && !self.show_game_menu
            && self.action_enabled(Action::TogglePause)
        {
            // Use the same resume path as F9, including the one-instruction
            // pass through a breakpoint and the link cable notification.
            if response.clicked() {
                self.dispatch_action(ui.ctx(), Action::TogglePause);
            }
            return response
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text("Click to resume");
        }
        // Play and the detached preview both fill a player window. A
        // double click in the dock should not enlarge the entire debugger.
        if response.double_clicked()
            && self.ui_config.preferences.double_click_fullscreen
            && (ui.ctx().viewport_id() != egui::ViewportId::ROOT
                || self.ui_config.preferences.workspace == Workspace::Play)
        {
            self.dispatch_action(ui.ctx(), Action::ToggleFullscreen);
        }
        response
    }
}

/// The same cropped, unfiltered pixels feed the renderer and PNG capture.
pub(super) struct Picture<'a> {
    pixels: &'a [u32],
    stride: usize,
    width: usize,
    height: usize,
}

impl Picture<'_> {
    pub fn dimensions(&self) -> (usize, usize) {
        (self.width, self.height)
    }

    pub fn pixels(&self) -> impl Iterator<Item = u32> + '_ {
        self.pixels
            .chunks(self.stride)
            .take(self.height)
            .flat_map(|row| row[..self.width].iter().copied())
    }

    fn pixel(&self, x: usize, y: usize) -> u32 {
        self.pixels[y * self.stride + x]
    }

    fn image(&self, options: Options) -> egui::ColorImage {
        let scale = options.scale;
        let filter = options.filter;
        let (src_width, src_height) = self.dimensions();
        let pixels = || {
            options.colors.pixels(
                options.cgb,
                options.shades,
                self.width == 256,
                self.pixels(),
            )
        };
        if scale == 1 && filter.effect == DisplayEffect::None {
            let pixels = pixels().map(desktop::rgb).collect();
            return egui::ColorImage::new([src_width, src_height], pixels);
        }
        if options.cgb && options.colors != CgbColors::Unfiltered {
            // Map each source color once, before scaling. Interpolating
            // first would introduce extra luma thresholds between pixels.
            let pixels = pixels().collect::<Vec<_>>();
            return Picture {
                pixels: &pixels,
                stride: src_width,
                width: src_width,
                height: src_height,
            }
            .scaled(filter, scale);
        }
        self.scaled(filter, scale)
    }

    fn scaled(&self, filter: VideoFilterConfig, scale: usize) -> egui::ColorImage {
        let (src_width, src_height) = self.dimensions();
        let out_width = src_width * scale;
        let out_height = src_height * scale;

        let horizontal_linear = filter.horizontal == AxisFilter::Linear && scale > 1;
        let vertical_linear = filter.vertical == AxisFilter::Linear && scale > 1;

        let mut pixels = Vec::with_capacity(out_width * out_height);
        for out_y in 0..out_height {
            let src_y = out_y / scale;
            let sub_y = out_y % scale;
            let src_y_next = (src_y + 1).min(src_height - 1);

            for out_x in 0..out_width {
                let src_x = out_x / scale;
                let sub_x = out_x % scale;
                let src_x_next = (src_x + 1).min(src_width - 1);

                let top_left = self.pixel(src_x, src_y);
                let top_right = self.pixel(src_x_next, src_y);
                let bottom_left = self.pixel(src_x, src_y_next);
                let bottom_right = self.pixel(src_x_next, src_y_next);

                let top = if horizontal_linear {
                    Self::lerp_rgb(top_left, top_right, sub_x, scale)
                } else {
                    top_left
                };
                let bottom = if horizontal_linear {
                    Self::lerp_rgb(bottom_left, bottom_right, sub_x, scale)
                } else {
                    bottom_left
                };

                let rgb = if vertical_linear {
                    Self::lerp_rgb(top, bottom, sub_y, scale)
                } else {
                    top
                };

                let rgb = Self::apply_display_effect(rgb, filter.effect, out_x, out_y);
                pixels.push(desktop::rgb(rgb));
            }
        }
        egui::ColorImage::new([out_width, out_height], pixels)
    }

    fn lerp_rgb(a: u32, b: u32, t_num: usize, t_den: usize) -> u32 {
        if t_den == 0 || t_num == 0 {
            return a;
        }
        if t_num >= t_den {
            return b;
        }

        let t_num_u32 = t_num as u32;
        let t_den_u32 = t_den as u32;
        let inv = t_den_u32 - t_num_u32;

        let r = ((((a >> 16) & 0xFF) * inv + ((b >> 16) & 0xFF) * t_num_u32 + (t_den_u32 / 2))
            / t_den_u32) as u8;
        let g = ((((a >> 8) & 0xFF) * inv + ((b >> 8) & 0xFF) * t_num_u32 + (t_den_u32 / 2))
            / t_den_u32) as u8;
        let blue =
            (((a & 0xFF) * inv + (b & 0xFF) * t_num_u32 + (t_den_u32 / 2)) / t_den_u32) as u8;

        (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(blue)
    }

    fn darken_rgb(rgb: u32, factor: u16) -> u32 {
        let factor = factor.min(256);
        let r = ((((rgb >> 16) & 0xFF) * u32::from(factor) + 128) / 256) as u8;
        let g = ((((rgb >> 8) & 0xFF) * u32::from(factor) + 128) / 256) as u8;
        let blue = (((rgb & 0xFF) * u32::from(factor) + 128) / 256) as u8;
        (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(blue)
    }

    fn apply_display_effect(rgb: u32, effect: DisplayEffect, x: usize, y: usize) -> u32 {
        match effect {
            DisplayEffect::None => rgb,
            DisplayEffect::Scanlines => {
                if y % 2 == 1 {
                    Self::darken_rgb(rgb, 205)
                } else {
                    rgb
                }
            }
            DisplayEffect::LcdGrid => {
                let odd_x = x % 2 == 1;
                let odd_y = y % 2 == 1;
                let factor = if odd_x && odd_y {
                    190
                } else if odd_x || odd_y {
                    225
                } else {
                    256
                };
                Self::darken_rgb(rgb, factor)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rumble_includes_skipped_frames_but_never_survives_a_discard() {
        let frames = Frames::default();
        let mut screen = Screen::default();
        let mut pixels = Vec::new();
        frames.publish(&mut pixels, true, u16::MAX);
        frames.publish(&mut pixels, true, 0);
        assert_eq!(frames.receive(&mut screen).2, Some(32768));
        assert_eq!(frames.receive(&mut screen).2, None);
        frames.publish(&mut pixels, true, u16::MAX);
        frames.discard();
        frames.publish(&mut pixels, false, 0);
        assert_eq!(frames.receive(&mut screen).2, Some(0));
    }

    #[test]
    fn cgb_colors_are_applied_before_scaling_without_changing_source_pixels_or_sgb() {
        let source = [0, 0xffffff];
        let mut options = Options {
            border: false,
            cgb: true,
            filter: VideoFilterConfig::default(),
            colors: CgbColors::DmgPalette,
            shades: [0x0000ff, 0, 0, 0xff0000],
            scale: 1,
        };
        let view = Picture {
            pixels: &source,
            width: 2,
            height: 1,
            stride: 160,
        };
        assert_eq!(
            view.image(options).pixels(),
            [desktop::rgb(0xff0000), desktop::rgb(0x0000ff)]
        );
        options.scale = 2;
        options.filter.horizontal = AxisFilter::Linear;
        let image = view.image(options);
        let middle = Picture::lerp_rgb(0xff0000, 0x0000ff, 1, 2);
        assert_eq!(image.pixels()[1], desktop::rgb(middle));
        assert_eq!(view.pixels().collect::<Vec<_>>(), source);
        options.scale = 1;
        options.cgb = false;
        let sgb = Picture {
            stride: 256,
            ..view
        };
        assert_eq!(
            sgb.image(options).pixels(),
            [desktop::rgb(0), desktop::rgb(0xffffff)]
        );
    }

    #[test]
    fn accelerated_presentations_recover_from_timer_jitter_and_window_stalls() {
        let mut pending = Pending::default();
        let start = Instant::now();
        let overhead = Duration::from_millis(1);
        assert_eq!(pending.wake_delay(start, true), Duration::ZERO);
        for i in 0..120 {
            let now = start + i * FRAME_TIME + overhead;
            assert_eq!(pending.wake_delay(now, true), FRAME_TIME - overhead);
        }
        let late = start + Duration::from_secs(10);
        assert_eq!(pending.wake_delay(late, true), Duration::ZERO);
        assert_eq!(
            pending.wake_delay(late + overhead, true),
            FRAME_TIME - overhead
        );
        assert_eq!(
            pending.wake_delay(late + overhead * 2, false),
            Duration::ZERO
        );
        assert!(pending.next_present.is_none());
    }
}
