//! Keep the game's scale separate from the size of the development workspace.
use super::*;
use egui::{Context, Vec2, ViewportCommand as Command, ViewportId};

pub(super) struct Sizing {
    last_play: Option<Vec2>,
    develop: Vec2,
    fullscreen: Option<bool>,
    resize_pending: bool,
}

impl Default for Sizing {
    fn default() -> Self {
        Self {
            last_play: None,
            develop: desktop::DEVELOP,
            fullscreen: None,
            resize_pending: false,
        }
    }
}

impl VibeEmuApp {
    pub(super) fn chrome(&self) -> desktop::Chrome {
        if self.ui_config.preferences.workspace == Workspace::Play
            && self.current_rom_path.is_some()
            && (self.picture_only || self.ui_config.window_size.is_fullscreen())
        {
            // Borderless exact fits have neither a native title nor a free
            // margin. Keep the mode and live indicators off the LCD.
            return if RA_RULES.hardcore() {
                desktop::Chrome::PREVIEW
            } else {
                desktop::Chrome::PICTURE
            };
        }
        desktop::Chrome::normal(self.native_menu(), self.ui_config.preferences.show_status)
    }

    pub(super) fn native_menu(&self) -> bool {
        #[cfg(target_os = "macos")]
        {
            self.menu.is_some()
        }
        #[cfg(not(target_os = "macos"))]
        {
            false
        }
    }

    pub(super) fn remember_develop_size(&mut self, ctx: &Context) {
        if self.ui_config.preferences.workspace == Workspace::Develop
            && !self.ui_config.window_size.is_fullscreen()
            && let Some(size) = ctx.input(|i| {
                i.raw
                    .viewports
                    .get(&ViewportId::ROOT)?
                    .inner_rect
                    .map(|rect| rect.size())
            })
            && size.x >= desktop::MIN_WIDTH
            && size.y >= 144.0
        {
            self.sizing.develop = size;
        }
    }

    /// Only the main player remembers its scale across launches. Tool
    /// windows, including the detached game, use their own native state.
    pub(super) fn fullscreen(&self, ctx: &Context) -> bool {
        if ctx.viewport_id() == ViewportId::ROOT {
            self.ui_config.window_size.is_fullscreen()
        } else {
            ctx.input(|i| i.viewport().fullscreen == Some(true))
        }
    }

    pub(super) fn toggle_fullscreen(&mut self, ctx: &Context) {
        let enter = !self.fullscreen(ctx);
        if ctx.viewport_id() == ViewportId::ROOT {
            let size = if enter {
                WindowSize::Fullscreen
            } else {
                self.ui_config.windowed_size()
            };
            self.set_window_size(ctx, size);
        } else {
            ctx.send_viewport_cmd(Command::Fullscreen(enter));
        }
    }

    pub(super) fn set_window_size(&mut self, ctx: &Context, size: WindowSize) {
        let fullscreen = size.is_fullscreen();
        if fullscreen != self.ui_config.window_size.is_fullscreen() {
            // On Wayland even a redundant unset_fullscreen can prompt the
            // compositor to restore the *previous* size after a resize.
            ctx.send_viewport_cmd_to(ViewportId::ROOT, Command::Fullscreen(fullscreen));
            self.sizing.resize_pending = !fullscreen;
        }
        self.ui_config.set_window_size(size);
        self.apply_window_scale(ctx);
        self.persist_runtime_settings();
    }

    pub(super) fn apply_window_scale(&self, ctx: &Context) {
        let chrome = self.chrome();
        ctx.send_viewport_cmd_to(ViewportId::ROOT, Command::MinInnerSize(chrome.min_size()));
        if self.ui_config.window_size.is_fullscreen() || self.sizing.resize_pending {
            return;
        }
        let size = match self.ui_config.preferences.workspace {
            Workspace::Develop => self.sizing.develop,
            Workspace::Play => {
                chrome.play_size(self.frame_dimensions(), self.ui_config.play_scale())
            }
        };
        ctx.send_viewport_cmd_to(ViewportId::ROOT, Command::InnerSize(size));
    }

    /// Observe native resizes before dispatching this frame's menu commands.
    /// Their requested size takes effect on a later window event.
    pub(super) fn observe_window(&mut self, ctx: &Context, zoom_changed: bool) {
        let fullscreen = ctx.input(|i| i.viewport().fullscreen);
        if let Some(now) = fullscreen
            && let Some(last) = self.sizing.fullscreen.replace(now)
            && last != now
            && now != self.ui_config.window_size.is_fullscreen()
        {
            // The OS can change fullscreen independently, e.g. the green
            // title-bar button on macOS. Reflect it without sending it back.
            let size = if now {
                WindowSize::Fullscreen
            } else {
                self.ui_config.windowed_size()
            };
            self.ui_config.set_window_size(size);
            self.sizing.resize_pending = !now;
            self.apply_window_scale(ctx);
        }
        if zoom_changed {
            // Viewport commands use the current zoom. Wait until the new zoom
            // takes effect before converting the desired size to pixels.
            self.sizing.resize_pending = true;
            ctx.request_repaint();
            return;
        }
        if self.ui_config.window_size.is_fullscreen() || fullscreen == Some(true) {
            return;
        }
        let size = ctx.content_rect().size();
        if std::mem::take(&mut self.sizing.resize_pending) {
            // An immediate resize while leaving fullscreen can be discarded
            // by the compositor. The restored bounds also aren't a user resize.
            self.sizing.last_play = Some(size);
            self.apply_window_scale(ctx);
        } else if self.ui_config.preferences.workspace == Workspace::Play
            && self.sizing.last_play.replace(size) != Some(size)
            && self.chrome().min_size().x <= size.x
            && size.y >= 144.0
        {
            let bars = self.chrome().height();
            let scale = desktop::fit(size - egui::vec2(0.0, bars), self.frame_dimensions(), true);
            self.ui_config
                .set_window_size(WindowSize::from_scale(scale as usize));
        }
    }
}
