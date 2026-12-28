//! Debug commands shared by Develop and the detached debugger.
use super::*;
use desktop::Icon;
use develop_layout::Panel;

impl VibeEmuApp {
    /// The synchronous step button and asynchronous worker stops share
    /// the same presentation, including revealing an exception in Play.
    pub(super) fn note_debugger_stop(&mut self, reason: DebuggerPauseReason) {
        self.paused = true;
        self.debugger_state.set_pause_reason(reason);
        self.update_link_pause();
        if reason.is_exception()
            && !self.show_debugger
            && !self.develop_layout.is_detached(Panel::Disassembly)
        {
            if self.ui_config.preferences.workspace == Workspace::Play {
                self.show_debugger = true;
            } else {
                self.develop_layout.reveal(Panel::Disassembly);
            }
        }
    }

    pub(super) fn draw_debugger_toolbar(&mut self, ui: &mut egui::Ui) {
        let wide = ui.available_width() >= 806.0;
        let tiny = ui.available_width() < 530.0;
        egui::Frame::NONE
            .fill(ui.visuals().panel_fill)
            .inner_margin(egui::Margin::symmetric(3, 2))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 1.0;
                    ui.spacing_mut().button_padding = egui::vec2(5.0, 1.0);
                    for action in [
                        Action::TogglePause,
                        Action::StepInto,
                        Action::StepOver,
                        Action::StepOut,
                        Action::StepFrame,
                        Action::RunToCursor,
                        Action::ToggleBreakpoint,
                    ] {
                        let label = match action {
                            Action::TogglePause if self.paused_here() => "Run",
                            Action::TogglePause => "Pause",
                            Action::ToggleBreakpoint => "Breakpoint",
                            _ => shortcuts::debug_label(action),
                        };
                        if matches!(action, Action::StepInto | Action::RunToCursor) {
                            ui.separator();
                        }
                        let icon = self.action_icon(action);
                        let button = if action == Action::TogglePause {
                            let gap = ui.spacing().icon_spacing;
                            let width =
                                desktop::button_width(ui, &["Run", "Pause"], 0.) + Icon::SIZE + gap;
                            egui::Button::new((icon.atom(), label))
                                .gap(gap)
                                .min_size(egui::vec2(width, 0.))
                        } else if wide {
                            egui::Button::new((icon.atom(), label))
                        } else {
                            egui::Button::new(icon.atom())
                        };
                        let response = ui
                            .add_enabled(
                                self.action_enabled(action),
                                button.frame_when_inactive(false),
                            )
                            .on_hover_text(format!(
                                "{label} ({})",
                                self.shortcut_text(ui.ctx(), action)
                            ));
                        if response.clicked() {
                            self.dispatch_action(ui.ctx(), action);
                        }
                    }
                    ui.separator();
                    for (panel, icon) in [
                        (Panel::Events, Icon::Events),
                        (Panel::Profiler, Icon::Profile),
                    ] {
                        let button = if tiny {
                            egui::Button::new(icon.atom())
                        } else {
                            egui::Button::new((icon.atom(), panel.title()))
                        };
                        let response = ui.add(button.frame_when_inactive(false));
                        if tiny {
                            response.clone().on_hover_text(panel.title());
                        }
                        if response.clicked() {
                            self.inspect_panel(ui.ctx(), panel);
                        }
                    }
                    if !self.native_menu() && ui.ctx().viewport_id() != egui::ViewportId::ROOT {
                        desktop::menu::menu_button(ui, "Debug", |ui| {
                            self.draw_commands(ui, workspace::menus::MainMenu::Debug)
                        });
                    }
                });
            });
    }

    /// Render the same stop description in the workspace, combined debugger
    /// and floating inspectors. A diagnostic doubles as a link to its rules.
    pub(super) fn draw_debugger_status(&mut self, ui: &mut egui::Ui, status: String) {
        if status.is_empty() {
            return;
        }
        let Some(DebuggerPauseReason::Watchpoint { id, addr, .. }) =
            self.debugger_state.pause_reason().filter(|_| self.paused)
        else {
            ui.add(egui::Label::new(status).truncate());
            return;
        };
        let help = exceptions::help(id);
        let mut text = egui::RichText::new(&status);
        if help.is_some() {
            text = text.color(ui.visuals().warn_fg_color);
        }
        let response = ui
            .add(
                egui::Label::new(text)
                    .truncate()
                    .sense(egui::Sense::click()),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_ui(|ui| {
                ui.strong(&status);
                if let Some(help) = help {
                    ui.label(help);
                    ui.weak("Click for exception settings. Right-click for more actions.");
                } else {
                    ui.weak("Click to inspect memory. Right-click for more actions.");
                }
            });
        if response.clicked() {
            if help.is_some() {
                self.open_settings(ui.ctx(), OptionsTab::Exceptions);
            } else {
                self.show_memory(ui.ctx(), addr);
            }
        }
        self.stop_menu(&response, id, addr);
    }

    /// Attach the same stop actions to Play's short status button and
    /// every debugger window. Keep primary click available for Resume.
    pub(super) fn stop_menu(&mut self, response: &egui::Response, id: u32, addr: u16) {
        desktop::menu::context_menu(response, |ui| {
            if self
                .debugger_snapshot
                .as_ref()
                .is_some_and(|s| self.analysis.has_stop(s.cpu.dots, id))
                && ui.button("Show Stop in Event Viewer").clicked()
            {
                self.analysis.reveal_stop();
                self.inspect_panel(ui.ctx(), Panel::Events);
            }
            if ui.button(format!("Show ${addr:04X} in Memory")).clicked() {
                self.show_memory(ui.ctx(), addr);
            }
            if ui.button("Copy Stop Details").clicked() {
                ui.ctx().copy_text(self.debugger_status());
            }
            self.stop_rule_menu(ui, id);
        });
    }

    fn stop_rule_menu(&mut self, ui: &mut egui::Ui, id: u32) {
        let exception = exceptions::kind(id).is_some();
        let (enabled, name, edit) = if exception {
            (
                self.exception_enabled(id),
                "Exception",
                "Exception Settings…",
            )
        } else if let Some(watch) = self.watchpoints.get(id) {
            (watch.enabled, "Watchpoint", "Edit Watchpoint…")
        } else {
            // The hit outlives a rule deleted while paused.
            return;
        };
        ui.separator();
        let action = if enabled { "Disable" } else { "Enable" };
        if ui.button(format!("{action} This {name}")).clicked() {
            if exception {
                self.set_exception_enabled(id, !enabled);
            } else if self.watchpoints.set_enabled(id, !enabled) {
                self.apply_watchpoints();
            }
        }
        if ui.button(edit).clicked() {
            if exception {
                self.open_settings(ui.ctx(), OptionsTab::Exceptions);
            } else if self.watchpoints.reveal(id) {
                self.inspect_panel(ui.ctx(), Panel::Watchpoints);
            }
        }
    }

    pub(super) fn debugger_status(&self) -> String {
        let mut parts = Vec::new();
        if self.paused
            && let Some(reason) = self.debugger_state.pause_reason()
        {
            let reason = match reason {
                DebuggerPauseReason::Manual | DebuggerPauseReason::Inspection => String::new(),
                DebuggerPauseReason::Remote => "Paused by the link partner".to_owned(),
                DebuggerPauseReason::Step => "Step complete".to_owned(),
                DebuggerPauseReason::Frame => "Frame complete".to_owned(),
                DebuggerPauseReason::Capture => self.analysis.capture_status(),
                DebuggerPauseReason::Fault => "CPU locked  ·  Reset or jump to continue".to_owned(),
                DebuggerPauseReason::Breakpoint { bank, addr } => {
                    format!(
                        "Breakpoint {}",
                        self.debugger_state
                            .breakpoint_label(BreakpointSpec { bank, addr })
                    )
                }
                DebuggerPauseReason::Watchpoint {
                    id,
                    trigger,
                    addr,
                    value,
                    pc,
                } => {
                    if let Some(description) = exceptions::describe(id, trigger, addr, value, pc) {
                        description
                    } else {
                        let data = value.map(|v| format!(" ${v:02X}")).unwrap_or_default();
                        let origin = pc.map(|v| format!(" at PC ${v:04X}")).unwrap_or_default();
                        let label = self
                            .watchpoints
                            .get(id)
                            .and_then(|point| point.message.as_deref())
                            .map(|s| format!("{s}  ·  "))
                            .unwrap_or_default();
                        format!("{label}{trigger:?}{data} @ ${addr:04X}{origin}")
                    }
                }
            };
            if !reason.is_empty() {
                parts.push(reason);
            }
        }
        if let Some(status) = self.debugger_state.status_line() {
            parts.push(status.to_owned());
        }
        parts.join("   ·   ")
    }

    pub(super) fn breakpoint_editor(&mut self, ui: &mut egui::Ui, snapshot: &UiSnapshot) {
        ui.horizontal(|ui| {
            ui.strong("Breakpoints");
            if self.debugger_state.all_breakpoints().next().is_some()
                && ui.small_button("Clear all").clicked()
            {
                self.debugger_state.clear_breakpoints();
            }
        });
        let invalid = ui
            .horizontal(|ui| {
                let edit = crate::ui::symbol_input::entry(
                    ui,
                    &self.debugger_state,
                    &mut self.add_breakpoint_input,
                    139.0,
                    "Address or symbol",
                )
                .on_hover_text("Hex address, bank:address, *:address or an RGBDS symbol");
                let point = self
                    .debugger_state
                    .parse_breakpoint_input(&self.add_breakpoint_input, snapshot);
                let add = ui.add_enabled(point.is_some(), egui::Button::new("Add"));
                if (add.clicked() || crate::desktop::submitted(&edit))
                    && let Some(bp) = point
                {
                    self.debugger_state.add_breakpoint(bp);
                    self.add_breakpoint_input.clear();
                }
                point.is_none() && !edit.has_focus()
            })
            .inner;
        if invalid && !self.add_breakpoint_input.is_empty() {
            ui.colored_label(ui.visuals().warn_fg_color, "Unknown symbol or address");
        }
        let entries: Vec<_> = self
            .debugger_state
            .all_breakpoints()
            .map(|(&bp, &en)| (bp, en))
            .collect();
        if entries.is_empty() {
            return;
        }
        egui::ScrollArea::vertical()
            .id_salt("bp_list")
            .max_height(86.0)
            .show(ui, |ui| {
                ui.spacing_mut().interact_size.y = 22.0;
                for (bp, enabled) in entries {
                    ui.horizontal(|ui| self.breakpoint_row(ui, snapshot, bp, enabled));
                }
            });
    }

    fn breakpoint_row(
        &mut self,
        ui: &mut egui::Ui,
        snapshot: &UiSnapshot,
        bp: BreakpointSpec,
        mut enabled: bool,
    ) {
        let label = self.debugger_state.breakpoint_label(bp);
        ui.spacing_mut().item_spacing.x = 4.0;
        let toggle = ui.add(egui::Checkbox::without_text(&mut enabled));
        toggle.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::Role::CheckBox,
                true,
                enabled,
                format!("Enable {label}"),
            )
        });
        if toggle.on_hover_text("Enable breakpoint").changed() {
            self.debugger_state.toggle_breakpoint(bp);
        }
        let condition = self.debugger_state.condition(&bp);
        let title = condition.map_or_else(|| label.clone(), |c| format!("{label}\nBreak if {c}"));
        let mut text = egui::RichText::new(&label).monospace();
        if !enabled {
            text = text.weak();
        }
        let width = (ui.available_width() - 62.0).max(72.0);
        let link = ui.add_sized(
            [width, 22.0],
            egui::Button::new((text, egui::Atom::grow()))
                .frame_when_inactive(false)
                .truncate()
                .gap(0.0),
        );
        let edit = ui
            .add(
                egui::Button::new("if")
                    .selected(condition.is_some())
                    .min_size(egui::vec2(26.0, 22.0)),
            )
            .on_hover_text(condition.unwrap_or("Edit breakpoint condition"));
        let remove = ui
            .add(egui::Button::new("×").min_size(egui::vec2(22.0, 22.0)))
            .on_hover_text("Remove breakpoint");
        if edit.clicked() {
            self.edit_breakpoint(ui.ctx(), bp);
        } else if remove.clicked() {
            self.debugger_state.remove_breakpoint(&bp);
        } else if link.on_hover_text(title).clicked() {
            self.show_code(ui.ctx(), bp, snapshot);
        }
    }
}
