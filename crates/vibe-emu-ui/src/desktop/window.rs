//! Shared host for desktop dialogs and secondary inspector windows. egui
//! supplies the embedded window itself when the backend lacks native ones.
use super::*;
use egui::{Context, Pos2, Vec2, ViewportBuilder, ViewportClass, ViewportId};

/// Keyboard input belongs to the active window, but automatic pause is
/// app-wide. Keep the machine running while a floating inspector has focus.
pub fn app_focused(ctx: &Context) -> bool {
    let current = ctx.viewport_id();
    ctx.input(|i| {
        i.focused
            || i.raw
                .viewports
                .iter()
                .any(|(id, info)| *id != current && info.focused == Some(true))
    })
}

/// AppKit sends menu commands through the root, even when a separate
/// debugger window owns the selection. Direct events use their own viewport.
pub fn active(ctx: &Context) -> ViewportId {
    let id = ctx.viewport_id();
    if id != ViewportId::ROOT {
        return id;
    }
    ctx.input(|i| {
        i.raw
            .viewports
            .iter()
            .find_map(|(id, info)| (info.focused == Some(true)).then_some(*id))
    })
    .unwrap_or(id)
}

/// A command that reopens a secondary window should raise it if it already
/// exists. A newly created viewport will receive focus from the host.
pub fn focus(ctx: &Context, id: ViewportId) {
    if ctx.input(|i| i.raw.viewports.contains_key(&id)) {
        ctx.send_viewport_cmd_to(id, egui::ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd_to(id, egui::ViewportCommand::Focus);
    }
}

pub struct Window {
    id: ViewportId,
    title: String,
    size: Vec2,
    min: Vec2,
    escape: bool,
    inset: i8,
}

impl Window {
    pub fn new(id: ViewportId, title: impl Into<String>, size: [f32; 2]) -> Self {
        Self {
            id,
            title: title.into(),
            size: size.into(),
            min: vec2(320.0, 230.0),
            escape: true,
            inset: 12,
        }
    }

    pub fn min(mut self, min: [f32; 2]) -> Self {
        self.min = min.into();
        self
    }

    pub fn tool(mut self, inset: i8) -> Self {
        self.escape = false;
        self.inset = inset;
        self
    }

    pub fn escape(mut self, enabled: bool) -> Self {
        self.escape = enabled;
        self
    }

    fn builder(&self, ctx: &Context) -> ViewportBuilder {
        let mut builder = ViewportBuilder::default()
            .with_title(&self.title)
            .with_app_id(APP_ID)
            .with_min_inner_size(self.min)
            .with_clamp_size_to_monitor_size(true);
        // Only propose a position at creation. Moving a parent or resizing a
        // child should never drag a tool back to its original location.
        if ctx.input(|i| i.raw.viewports.contains_key(&self.id)) {
            return builder;
        }
        builder = builder.with_inner_size(self.size);
        if !ctx.embed_viewports()
            && let Some((size, pos)) = ctx.input(|i| {
                let vp = i.viewport();
                let outer = vp.outer_rect?;
                let chrome = vp
                    .inner_rect
                    .map(|r| outer.size() - r.size())
                    .unwrap_or(vec2(0.0, 32.0))
                    .max(Vec2::ZERO);
                let monitor = vp.monitor_size?;
                let size = self
                    .size
                    .min(monitor - chrome - vec2(32.0, 64.0))
                    .max(self.min);
                Some((size, center(outer, size + chrome, monitor)))
            })
        {
            builder = builder.with_inner_size(size).with_position(pos);
        }
        builder
    }

    fn close_requested(&self, ui: &mut Ui, class: ViewportClass) -> bool {
        let system_close = ui.input(|i| i.viewport().close_requested());
        // A native tool can enter fullscreen independently of Play
        // (for example via the green button on macOS). Back out of the
        // active viewport before treating Escape as dialog dismissal.
        let fullscreen = class != ViewportClass::EmbeddedWindow
            && ui.input(|i| i.viewport().fullscreen == Some(true));
        let escape = (self.escape || fullscreen)
            && !egui::Popup::is_any_open(ui.ctx())
            && !ui.ctx().egui_wants_keyboard_input()
            && ui.input(|i| i.focused)
            && crate::shortcuts::consume(ui.ctx(), egui::Modifiers::NONE, egui::Key::Escape);
        if escape && fullscreen {
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
        }
        system_close || (escape && !fullscreen)
    }

    /// True when the host requested dismissal. Content may close itself too.
    pub fn show(&self, ctx: &Context, mut content: impl FnMut(&mut Ui)) -> bool {
        ctx.show_viewport_immediate(self.id, self.builder(ctx), |ui, class| {
            if self.close_requested(ui, class) {
                return true;
            }
            if class == ViewportClass::EmbeddedWindow {
                egui::Frame::NONE
                    .inner_margin(self.inset)
                    .show(ui, &mut content);
            } else {
                panel(ui, self.inset, &mut content);
            }
            #[cfg(target_os = "macos")]
            {
                // AppKit resolves shortcuts through the root window. Keep
                // the key window's text focus available after its egui pass.
                let editing = crate::shortcuts::editing_text(ui.ctx());
                ui.ctx()
                    .data_mut(|d| d.insert_temp(self.id.0.with("editing"), editing));
            }
            false
        })
    }
}

pub fn panel(ui: &mut Ui, inset: i8, content: impl FnOnce(&mut Ui)) {
    egui::CentralPanel::default()
        .frame(egui::Frame::central_panel(ui.style()).inner_margin(inset))
        .show(ui, content);
}

fn center(owner: Rect, size: Vec2, monitor: Vec2) -> Pos2 {
    let origin = owner.center() - size * 0.5;
    // egui reports the monitor size, but no origin. Preserve secondary
    // monitor coordinates (including negative positions) when known.
    if Rect::from_min_size(Pos2::ZERO, monitor).contains(owner.center()) {
        let max = (monitor - size - vec2(8.0, 48.0)).max(Vec2::ZERO);
        origin.clamp(Pos2::ZERO, max.to_pos2()).round()
    } else {
        origin.round()
    }
}

/// Keep actions anchored even when the content scrolls. The leading area
/// is for dialog-specific commands such as Restore defaults.
pub fn footer(ui: &mut Ui, leading: impl FnOnce(&mut Ui)) -> bool {
    egui::Panel::bottom("dialog-footer")
        .show_separator_line(false)
        .frame(egui::Frame::NONE)
        .show(ui, |ui| {
            ui.add_space(2.0);
            ui.separator();
            ui.add_space(2.0);
            ui.spacing_mut().interact_size.y = BAR;
            ui.horizontal(|ui| {
                leading(ui);
                dismiss_button(ui, "Close")
            })
            .inner
        })
        .inner
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::pos2;
    #[test]
    fn escape_exits_a_native_tools_fullscreen_before_dismissing_it() {
        let id = ViewportId::from_hash_of("child");
        for tool in [true, false] {
            let window = Window::new(id, "Inspector", [600., 420.]).escape(!tool);
            for fullscreen in [true, false] {
                let mut input = egui::RawInput {
                    viewport_id: id,
                    events: vec![egui::Event::Key {
                        key: egui::Key::Escape,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: egui::Modifiers::NONE,
                    }],
                    ..Default::default()
                };
                input.viewports.entry(id).or_default().fullscreen = Some(fullscreen);
                let mut output = Context::default().run_ui(input, |ui| {
                    assert_eq!(
                        window.close_requested(ui, ViewportClass::Immediate),
                        !tool && !fullscreen
                    );
                });
                output.textures_delta.clear();
                assert_eq!(
                    output.viewport_output[&id]
                        .commands
                        .contains(&egui::ViewportCommand::Fullscreen(false)),
                    fullscreen
                );
            }
        }
    }

    #[test]
    fn dialogs_center_over_the_owner_and_keep_the_title_bar_reachable() {
        let monitor = vec2(1920.0, 1080.0);
        let size = vec2(700.0, 552.0);
        let owner = |x, y| Rect::from_center_size(pos2(x, y), vec2(320.0, 336.0));
        assert_eq!(
            center(owner(740.0, 490.0), size, monitor),
            pos2(390.0, 214.0)
        );
        assert_eq!(center(owner(160.0, 168.0), size, monitor), Pos2::ZERO);
        assert_eq!(
            center(owner(-860.0, 650.0), size, monitor),
            pos2(-1210.0, 374.0)
        );
    }
}
