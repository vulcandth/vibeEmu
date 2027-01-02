mod inspection;
pub(super) use inspection::Inspection;
mod registers;
mod tabs;

use super::*;
use develop_layout::Panel;
use egui_dock::{DockArea, DockState, TabViewer};

impl Panel {
    pub(super) fn window_inset(self) -> i8 {
        if self == Self::Game { 0 } else { 6 }
    }
}

struct Viewer<'a> {
    app: &'a mut VibeEmuApp,
    snapshot: Option<&'a Arc<UiSnapshot>>,
    floating: bool,
    buttons: Vec<(Panel, egui::Response)>,
}

impl<'a> Viewer<'a> {
    fn pane(&mut self, ui: &mut egui::Ui, tab: &mut Panel) {
        egui::ScrollArea::new(self.scroll_bars(tab))
            .id_salt(*tab)
            .show(ui, |ui| self.ui(ui, tab));
    }

    fn floating_bar(&mut self, ui: &mut egui::Ui, tab: Panel) {
        let preview = tab == Panel::Game;
        let detail = !preview || ui.available_width() >= 440.0;
        if preview {
            ui.add_space(3.0);
        }
        if ui.button("Dock in Develop").clicked() {
            self.app.develop_layout.pending_float = Some(tab);
            self.app.develop_layout.pending_focus = Some(tab);
        }
        if preview {
            self.app.draw_playback_state(ui, detail, None);
            if self.app.current_rom_path.is_some() {
                self.app.preview.zoom.menu(ui, desktop::Zoom::WIDTH);
            }
        }
        if preview && self.app.achievements.has_notice() {
            self.app
                .achievements
                .draw_notice(ui, ui.available_rect_before_wrap());
        } else if detail {
            self.app
                .draw_debugger_status(ui, self.app.debugger_status());
        }
    }

    fn new(app: &'a mut VibeEmuApp, snapshot: Option<&'a Arc<UiSnapshot>>, floating: bool) -> Self {
        Self {
            app,
            snapshot,
            floating,
            buttons: Vec::new(),
        }
    }
}

impl TabViewer for Viewer<'_> {
    type Tab = Panel;

    fn title(&mut self, tab: &mut Panel) -> egui::WidgetText {
        tab.title().into()
    }

    fn id(&mut self, tab: &mut Panel) -> egui::Id {
        egui::Id::unique(("develop-panel", *tab))
    }

    fn scroll_bars(&self, tab: &Panel) -> [bool; 2] {
        match tab {
            Panel::Registers => [true, true],
            _ => [false, false],
        }
    }

    fn on_tab_button(&mut self, tab: &mut Panel, response: &egui::Response) {
        self.buttons.push((*tab, response.clone()));
    }

    fn ui(&mut self, ui: &mut egui::Ui, tab: &mut Panel) {
        let preview = self.floating && *tab == Panel::Game;
        let full = preview
            && self.app.current_rom_path.is_some()
            && ui.ctx().viewport_id() != egui::ViewportId::ROOT
            && self.app.fullscreen(ui.ctx());
        if preview {
            if !full {
                // Like Play, leave the exact remaining area for the LCD.
                ui.spacing_mut().item_spacing.y = 0.;
                ui.allocate_ui_with_layout(
                    egui::vec2(ui.available_width(), desktop::BAR),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| self.floating_bar(ui, *tab),
                );
            }
        } else if self.floating {
            ui.horizontal(|ui| self.floating_bar(ui, *tab));
        }
        self.app.inspection.draw(*tab);
        // The game and stop rules do not depend on a debugger sample.
        match (*tab, self.snapshot) {
            (Panel::Game, _) if self.app.current_rom_path.is_some() => {
                if preview {
                    ui.painter().rect_filled(
                        ui.available_rect_before_wrap(),
                        0.,
                        egui::Color32::BLACK,
                    );
                } else {
                    ui.horizontal(|ui| {
                        self.app.preview.zoom.menu(ui, desktop::Zoom::WIDTH);
                    });
                }
                let mode = if full {
                    display::PictureMode::FullscreenPreview
                } else {
                    display::PictureMode::Preview
                };
                let response = self.app.draw_picture(ui, mode);
                crate::desktop::menu::context_menu(&response, |ui| self.app.draw_game_actions(ui));
            }
            (Panel::Game, _) => self.app.draw_empty_game(ui),
            (Panel::Watchpoints, _) => self.app.draw_watchpoints_content(ui),
            (_, None) => self.app.wait_for_inspection(ui),
            (Panel::Disassembly, Some(snapshot)) => {
                self.app.draw_disassembly_pane(ui, snapshot, self.floating)
            }
            (Panel::Registers, Some(snapshot)) => self.app.draw_state_panes(ui, snapshot),
            (Panel::Memory, Some(snapshot)) => self.app.draw_memory_viewer(ui, snapshot),
            (Panel::Events | Panel::Profiler, Some(snapshot)) => {
                self.app.draw_analysis(ui, *tab, snapshot)
            }
            (Panel::Video, Some(snapshot)) => self.app.draw_video(ui, snapshot),
            (Panel::Sound, Some(snapshot)) => self.app.draw_sound(ui, snapshot),
        }
    }
}

impl VibeEmuApp {
    /// A restore, reset or cartridge change invalidates historical selections
    /// and open register edits, even when a detached inspector stays open.
    pub(super) fn clear_debug_history(&mut self) {
        self.analysis = Default::default();
        self.sound.thaw();
        self.stopwatch_start = None;
        self.value_editor = None;
        self.debugger_snapshot = None;
        self.inspection = Default::default();
        self.memory.preview = None;
    }

    pub(super) fn wait_for_inspection(&self, ui: &egui::Ui) {
        if self.current_rom_path.is_some() {
            ui.ctx().request_repaint_after(FRAME_TIME);
        }
    }

    pub(super) fn draw_debugger_window(&mut self, ctx: &egui::Context) {
        if desktop::Window::new(*VIEWPORT_DEBUGGER, "Debugger", [920.0, 650.0])
            .min([580.0, 430.0])
            .tool(6)
            .show(ctx, |ui| {
                self.draw_debugger_content(ui);
                self.draw_value_editor(ui.ctx());
            })
        {
            self.show_debugger = false;
        }
    }

    pub(super) fn draw_debugger_content(&mut self, ui: &mut egui::Ui) {
        if ui.ctx().input(|i| i.focused) {
            self.handle_shortcuts(&ui.ctx().clone());
        }

        let Some(snapshot) = self.debugger_snapshot.clone() else {
            self.inspection.draw(Panel::Disassembly);
            self.inspection.draw(Panel::Memory);
            self.wait_for_inspection(ui);
            return;
        };

        self.draw_debugger_toolbar(ui);
        let snapshot = self.debugger_snapshot.clone().unwrap_or(snapshot);
        ui.separator();

        let spacing = ui.spacing().item_spacing.y;
        let status = self.debugger_status();
        let footer = if status.is_empty() {
            0.0
        } else {
            ui.text_style_height(&egui::TextStyle::Body) + spacing
        };
        let available = ui.available_height() - footer;
        // At minimum size reserve the register rows, dot counter and
        // breakpoint field before distributing extra height to memory.
        let controls = 6. * ui.text_style_height(&egui::TextStyle::Monospace).max(18.)
            + 6. * ui.spacing().interact_size.y;
        let memory_height = (available * 0.35)
            .min(available - controls - 2.0 * spacing - 6.0)
            .clamp(90.0, 280.0);
        let separator = ui.spacing().item_spacing.x;
        let top_height = (available - memory_height - 2.0 * spacing - 6.0).max(80.0);
        let (top, _) = ui.allocate_exact_size(
            egui::vec2(ui.available_width(), top_height),
            egui::Sense::hover(),
        );
        // Give the instruction listing the extra width. Register names and
        // values have a fixed width, even when the debugger is maximized.
        let mut code = top;
        code.max.x -= (top.width() * 0.34).clamp(238.0, 320.0) + separator;
        let mut registers = top;
        registers.min.x = code.right() + separator;
        let mut viewer = Viewer::new(self, Some(&snapshot), false);
        for (mut panel, rect) in [(Panel::Disassembly, code), (Panel::Registers, registers)] {
            let mut pane = ui.new_child(egui::UiBuilder::new().id_salt(panel).max_rect(rect));
            pane.shrink_clip_rect(rect);
            viewer.pane(&mut pane, &mut panel);
        }
        ui.separator();
        let size = egui::vec2(
            ui.available_width(),
            (ui.available_height() - footer).max(0.0),
        );
        ui.allocate_ui(size, |ui| viewer.pane(ui, &mut Panel::Memory));
        self.draw_debugger_status(ui, status);
    }

    fn draw_watchpoints_content(&mut self, ui: &mut egui::Ui) {
        let changes = self.watchpoints.draw(ui, &self.debugger_state);
        if changes.updated {
            self.apply_watchpoints();
        }
        if let Some(addr) = changes.memory {
            self.show_memory(ui.ctx(), addr);
        }
    }

    pub(super) fn apply_watchpoints(&self) {
        if let Ok(mut gb) = self.gb.lock() {
            gb.set_watchpoints(self.watchpoints.points());
        }
    }

    /// A link follows the existing debugger pane in a combined window. Other
    /// tools may need to select a dock tab or bring a floating window forward.
    fn reveal_debug_panel(&mut self, ctx: &egui::Context, panel: Panel) {
        if ctx.viewport_id() != *VIEWPORT_DEBUGGER && ctx.viewport_id() != panel_viewport(panel) {
            self.develop_layout.pending_focus = Some(panel);
        }
        ctx.request_repaint();
    }

    pub(super) fn show_code(
        &mut self,
        ctx: &egui::Context,
        point: BreakpointSpec,
        snapshot: &UiSnapshot,
    ) {
        // Invalid historical addresses should explain the bank mismatch
        // without interrupting a running game or a recording.
        if !self.paused && point.inspectable(snapshot) {
            self.pause_for(DebuggerPauseReason::Inspection);
        }
        if self.debugger_state.go_to(point, snapshot) {
            self.reveal_debug_panel(ctx, Panel::Disassembly);
        }
    }

    pub(super) fn show_memory(&mut self, ctx: &egui::Context, addr: u16) {
        self.show_memory_range(ctx, addr..=addr);
    }

    pub(super) fn show_memory_point(
        &mut self,
        ctx: &egui::Context,
        point: BreakpointSpec,
        live: &UiSnapshot,
    ) {
        self.select_memory_point(point, live);
        self.reveal_debug_panel(ctx, Panel::Memory);
    }

    pub(super) fn show_memory_range(
        &mut self,
        ctx: &egui::Context,
        range: std::ops::RangeInclusive<u16>,
    ) {
        self.select_memory_range(range);
        self.reveal_debug_panel(ctx, Panel::Memory);
    }

    /// Tools open at full size without disturbing the dock behind them.
    pub(super) fn inspect_panel(&mut self, ctx: &egui::Context, panel: Panel) {
        self.open_panel(ctx, panel);
        if !self.develop_layout.is_detached(panel) {
            self.develop_layout.maximized = Some(panel);
        }
    }

    /// Following a link never replaces the player or duplicates a floating tool.
    pub(super) fn open_panel(&mut self, ctx: &egui::Context, panel: Panel) {
        if self.ui_config.preferences.workspace == Workspace::Play {
            self.develop_layout.set_detached(panel, true);
        }
        if self.develop_layout.is_detached(panel) {
            desktop::window::focus(ctx, panel_viewport(panel));
        } else {
            self.develop_layout.reveal(panel);
            desktop::window::focus(ctx, egui::ViewportId::ROOT);
        }
        ctx.request_repaint();
    }

    pub(super) fn draw_develop_workspace(&mut self, ui: &mut egui::Ui) {
        if self.current_rom_path.is_some() {
            self.draw_debugger_toolbar(ui);
            // A hidden or compact status bar must still explain a break.
            if self.paused
                && (!self.chrome().status || ui.available_width() <= 600.0)
                && let Some(
                    DebuggerPauseReason::Watchpoint { .. }
                    | DebuggerPauseReason::Breakpoint { .. }
                    | DebuggerPauseReason::Fault,
                ) = self.debugger_state.pause_reason()
            {
                ui.horizontal(|ui| {
                    ui.add_space(6.0);
                    self.draw_debugger_status(ui, self.debugger_status());
                });
            }
        }
        // Toolbar actions may have stepped or edited the machine during this frame.
        let snapshot = self
            .current_rom_path
            .as_ref()
            .and(self.debugger_snapshot.clone());
        if self
            .develop_layout
            .maximized
            .is_some_and(|p| !self.develop_layout.visible(p) || self.develop_layout.is_detached(p))
        {
            self.develop_layout.maximized = None;
        }
        if let Some(mut panel) = self.develop_layout.maximized {
            egui::Frame::NONE.inner_margin(6).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.strong(panel.title());
                    if ui.button("Restore layout").clicked() {
                        self.develop_layout.maximized = None;
                    }
                    if ui.button("Undock").clicked() {
                        self.develop_layout.pending_float = Some(panel);
                    }
                });
                let mut viewer = Viewer::new(self, snapshot.as_ref(), false);
                viewer.pane(ui, &mut panel);
            });
        } else if ui.available_width() < 780.0 || ui.available_height() < 420.0 {
            // Compact navigation does not modify the saved desktop docking arrangement.
            let visible: Vec<_> = Panel::ALL
                .into_iter()
                .filter(|p| self.develop_layout.visible(*p) && !self.develop_layout.is_detached(*p))
                .collect();
            if !visible.contains(&self.develop_layout.compact_panel)
                && let Some(panel) = visible.first()
            {
                self.develop_layout.compact_panel = *panel;
            }
            ui.horizontal_wrapped(|ui| {
                for panel in &visible {
                    ui.selectable_value(
                        &mut self.develop_layout.compact_panel,
                        *panel,
                        panel.title(),
                    );
                }
            });
            if visible.is_empty() {
                ui.label(
                    "Reopen panels from View > Develop panels, or reset the workspace layout.",
                );
            } else {
                let mut panel = self.develop_layout.compact_panel;
                let mut viewer = Viewer::new(self, snapshot.as_ref(), false);
                viewer.pane(ui, &mut panel);
            }
        } else {
            let mut dock = std::mem::replace(&mut self.develop_layout.dock, DockState::new(vec![]));
            let mut viewer = Viewer::new(self, snapshot.as_ref(), false);
            DockArea::new(&mut dock)
                .show_leaf_close_all_buttons(false)
                .show_leaf_collapse_buttons(false)
                .draggable_tabs(false)
                .tab_context_menus(false)
                .style(dock_style(ui))
                .show_inside(ui, &mut viewer);
            let buttons = viewer.buttons;
            self.develop_layout.dock = dock;
            tabs::finish(ui, &mut self.develop_layout, buttons);
        }
        self.apply_panel_window_changes(ui.ctx());
    }

    pub(super) fn apply_panel_window_changes(&mut self, ctx: &egui::Context) {
        if let Some(panel) = self.develop_layout.pending_float.take() {
            let docking = self.develop_layout.is_detached(panel);
            self.develop_layout.toggle_floating(panel);
            if docking
                && self.develop_layout.pending_focus == Some(panel)
                && self.ui_config.preferences.workspace == Workspace::Play
            {
                self.dispatch_action(ctx, Action::Develop);
            }
        }
        if let Some(panel) = self.develop_layout.pending_focus.take() {
            // An explicit jump transfers input along with the selection.
            // The source (a chart cursor, for example) may still be visible.
            ctx.memory_mut(|m| m.stop_text_input());
            self.open_panel(ctx, panel);
        }
        if let Err(error) = self.develop_layout.save(false) {
            self.problem = Some(Problem::Layout(error.to_string()));
        }
    }

    pub(super) fn draw_detached_tool(&mut self, ui: &mut egui::Ui, mut panel: Panel) {
        let ctx = ui.ctx().clone();
        let player = panel == Panel::Game && ctx.viewport_id() != egui::ViewportId::ROOT;
        if player {
            self.handle_file_drop(&ctx);
            self.draw_drop_target(ui);
        }
        if ctx.input(|i| i.focused) {
            if player {
                self.handle_player_input(&ctx);
            } else {
                self.handle_shortcuts(&ctx);
            }
        }
        let snapshot = self
            .current_rom_path
            .as_ref()
            .and(self.debugger_snapshot.clone());
        let mut viewer = Viewer::new(self, snapshot.as_ref(), true);
        viewer.pane(ui, &mut panel);
        self.draw_value_editor(&ctx);
    }

    pub(super) fn draw_detached_panels(&mut self, ctx: &egui::Context) {
        let panels = self.develop_layout.floating_panels().to_vec();
        if panels.is_empty() {
            return;
        }
        for panel in panels {
            let size = match panel {
                Panel::Game => desktop::Chrome::PREVIEW
                    .play_size(self.frame_dimensions(), self.ui_config.play_scale())
                    .into(),
                Panel::Events => [1000.0, 740.0],
                Panel::Profiler => [1000.0, 580.0],
                Panel::Video => [860.0, 500.0],
                Panel::Sound => [760.0, 510.0],
                Panel::Watchpoints => [620.0, 300.0],
                _ => [720.0, 520.0],
            };
            let min = if panel == Panel::Game {
                desktop::Chrome::PREVIEW.min_size().into()
            } else {
                [320.0, 240.0]
            };
            let id = panel_viewport(panel);
            if desktop::Window::new(id, format!("{} - vibeEmu", panel.title()), size)
                .min(min)
                .tool(panel.window_inset())
                .show(ctx, |ui| self.draw_detached_tool(ui, panel))
            {
                // Closing a tool returns it to its previous dock.
                self.develop_layout.pending_float = Some(panel);
            }
            self.apply_panel_window_changes(ctx);
        }
    }
}

pub(super) fn panel_viewport(panel: Panel) -> egui::ViewportId {
    egui::ViewportId::from_hash_of(("develop-native-panel", panel))
}

fn dock_style(ui: &egui::Ui) -> egui_dock::Style {
    let mut s = egui_dock::Style::from_egui(ui.style());
    let v = ui.visuals();
    let edge = v.window_stroke.color;
    s.dock_area_padding = Some(egui::Margin::ZERO);
    s.main_surface_border_stroke = egui::Stroke::NONE;
    s.tab_bar.height = 26.0;
    s.tab_bar.inner_margin = egui::Margin::ZERO;
    s.tab_bar.bg_fill = v.panel_fill;
    s.tab_bar.hline_color = edge;
    s.tab.tab_body.inner_margin = egui::Margin::same(6);
    s.tab.tab_body.stroke = egui::Stroke::NONE;
    s.tab.tab_body.bg_fill = v.extreme_bg_color;
    s.tab.tab_body.corner_radius = egui::CornerRadius::ZERO;
    s.separator.width = 3.0;
    s.separator.color_idle = edge;
    s.separator.color_hovered = v.hyperlink_color;
    s.tab.inactive.bg_fill = v.panel_fill;
    s.tab.inactive.text_color = v.weak_text_color();
    s.tab.inactive.outline_color = v.panel_fill;
    for tab in [&mut s.tab.active, &mut s.tab.focused] {
        tab.corner_radius = egui::CornerRadius::ZERO;
        tab.text_color = v.text_color();
        tab.bg_fill = v.extreme_bg_color;
        tab.outline_color = edge;
    }
    s.tab.focused.text_color = v.hyperlink_color;
    s
}
