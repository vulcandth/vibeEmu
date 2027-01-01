//! Player controls on the left, target speed and measured rate on the
//! right. Only the message between them uses the remaining width.
use super::*;
use egui::{Align, Layout, Rect, Ui, UiBuilder, vec2};

/// Reserve a column before drawing any of its contents. A change in the
/// width of one glyph must never move a button under the pointer.
fn column(ui: &mut Ui, rect: Rect, right: bool) -> Ui {
    let layout = if right {
        Layout::right_to_left(Align::Center)
    } else {
        Layout::left_to_right(Align::Center)
    };
    let mut child = ui.new_child(UiBuilder::new().max_rect(rect).layout(layout));
    child.shrink_clip_rect(rect);
    child.spacing_mut().button_padding.x = 3.0;
    child.spacing_mut().item_spacing.x = 4.0;
    child
}

fn divider(ui: &Ui, x: f32, rect: Rect) {
    ui.painter().vline(
        x,
        rect.top() + 3.0..=rect.bottom() - 3.0,
        ui.visuals().widgets.noninteractive.bg_stroke,
    );
}

impl VibeEmuApp {
    /// Keep the playback button, pause reason and stop menu consistent
    /// between the status bar and a floating Game preview.
    pub(crate) fn draw_playback_state(
        &mut self,
        ui: &mut Ui,
        show_detail: bool,
        slot: Option<egui::Vec2>,
    ) {
        let loaded = self.current_rom_path.is_some();
        let loading = self.loading.is_some();
        let suspended = loaded && !loading && self.focus_paused && !self.paused;
        let state = if suspended {
            "Inactive"
        } else if self.analysis.recording() {
            "Recording"
        } else if let Some(pending) = &self.loading {
            pending.status()
        } else if !loaded {
            "Ready"
        } else if self.paused {
            match self.debugger_state.pause_reason().filter(|_| !show_detail) {
                Some(DebuggerPauseReason::Breakpoint { .. }) => "Breakpoint",
                Some(reason) if reason.is_exception() => "Exception",
                Some(DebuggerPauseReason::Watchpoint { .. }) => "Watchpoint",
                Some(DebuggerPauseReason::Fault) => "CPU fault",
                Some(DebuggerPauseReason::Remote) => "Link paused",
                _ => "Paused",
            }
        } else if self.fast_forward {
            "Fast"
        } else {
            "Running"
        };
        if loaded && !loading {
            let icon = if self.paused || suspended {
                Icon::Pause
            } else if self.fast_forward && !self.analysis.recording() {
                Icon::FastForward
            } else {
                Icon::Play
            };
            let hint = self.pause_action_label();
            // The whole status cell is the target. The detached preview
            // shares this command but has no fixed cell reserved for it.
            let button = if let Some(size) = slot {
                egui::Button::new((icon.atom(), state, egui::Atom::grow())).min_size(size)
            } else {
                egui::Button::new((icon.atom(), state))
            };
            let response = ui
                .add(button.gap(3.0).frame_when_inactive(false))
                .on_hover_ui(|ui| {
                    if self.paused && !show_detail {
                        let status = self.debugger_status();
                        if !status.is_empty() {
                            ui.label(status);
                        }
                    }
                    ui.label(format!(
                        "{hint} ({})",
                        self.shortcut_text(ui.ctx(), Action::TogglePause)
                    ));
                });
            if self.paused
                && !show_detail
                && let Some(DebuggerPauseReason::Watchpoint { id, addr, .. }) =
                    self.debugger_state.pause_reason()
            {
                self.stop_menu(&response, id, addr);
            }
            if response.clicked() {
                self.dispatch_action(ui.ctx(), Action::TogglePause);
            }
        } else {
            ui.add_space(4.0);
            ui.label(state);
        }
    }

    fn sound_button(&mut self, ui: &mut Ui) {
        let sound = self.audio_controls.enabled();
        let icon = if sound { Icon::Speaker } else { Icon::Muted };
        let label = if sound { "Mute" } else { "Unmute" };
        if ui
            .add(egui::Button::new(icon.atom()).frame_when_inactive(false))
            .on_hover_text(format!(
                "{label} ({})",
                self.shortcut_text(ui.ctx(), Action::ToggleMute)
            ))
            .clicked()
        {
            self.dispatch_action(ui.ctx(), Action::ToggleMute);
        }
    }

    pub(crate) fn draw_status_bar(&mut self, ui: &mut Ui) {
        let loaded = self.current_rom_path.is_some();
        let notify = self.achievements.has_notice();
        let area = ui.available_rect_before_wrap();
        let show_detail = loaded
            && !notify
            && self.ui_config.preferences.workspace == Workspace::Develop
            && area.width() > 600.;
        let mut middle = area.shrink2(vec2(3., 0.));

        let state_width = desktop::label_width(
            ui,
            &[
                "Running",
                "Recording",
                "Watchpoint",
                "Breakpoint",
                "Link paused",
                "Exception",
            ],
        ) + Icon::SIZE
            + 3.
            + 8.;
        let (state, rest) = middle.split_left_right_at_x(middle.left() + state_width);
        let state = state.with_min_x(area.left());
        let mut playback = column(ui, state, false);
        playback.spacing_mut().button_padding.x = 5.0;
        self.draw_playback_state(&mut playback, show_detail, Some(state.size()));
        middle = rest;
        if loaded || !self.audio_controls.enabled() {
            let (sound, rest) = middle.split_left_right_at_x(middle.left() + Icon::SIZE + 8.);
            divider(ui, sound.left(), area);
            self.sound_button(&mut column(ui, sound.shrink2(vec2(1., 0.)), false));
            divider(ui, sound.right(), area);
            middle = rest;
        }
        if loaded {
            let fps_width = desktop::label_width(ui, &["8888.8 FPS", "0000.0 FPS"]) + 8.;
            let (rest, fps) = middle.split_left_right_at_x(middle.right() - fps_width);
            let mut field = column(ui, fps.shrink2(vec2(3., 0.)), true);
            self.draw_frame_rate(&mut field);
            divider(ui, fps.left(), area);
            middle = rest;
            let speed_width = desktop::label_width(ui, &["1000%", "Max"]) + 10.;
            // A two-times player has room for the badge and its name if
            // the brief unlock notice also uses the speed column.
            if !notify || middle.width() - speed_width >= 120. {
                let (rest, speed) = middle.split_left_right_at_x(middle.right() - speed_width);
                let mut field = column(ui, speed.shrink2(vec2(4., 0.)), true);
                match self.target_speed() {
                    Speed::Percent(percent) => field
                        .label(format!("{percent}%"))
                        .on_hover_text("Target speed"),
                    Speed::Unlimited => field.label("Max").on_hover_text("Unlimited fast-forward"),
                };
                divider(ui, speed.left(), area);
                middle = rest;
            }
        }
        if !middle.is_positive() {
            return;
        }
        if notify {
            self.achievements
                .draw_notice(ui, middle.shrink2(vec2(3., 0.)));
            return;
        }
        self.status_message(
            &mut column(ui, middle.shrink2(vec2(5., 0.)), false),
            show_detail,
        );
    }

    fn draw_frame_rate(&self, ui: &mut Ui) {
        let rate = self.current_fps;
        if self.paused || self.focus_paused || self.loading.is_some() {
            ui.label("0.0 FPS");
        } else if rate > 0. {
            let text = if rate >= 9999.95 {
                format!("{:.1}k FPS", rate / 1000.)
            } else {
                format!("{rate:.1} FPS")
            };
            ui.label(text).on_hover_text(format!(
                "{rate:.1} frames per second ({:.1}× normal speed)",
                rate / self.console.fps
            ));
        } else {
            ui.label("— FPS");
        }
    }

    fn status_message(&mut self, ui: &mut Ui, show_detail: bool) {
        if let Some((saved, label)) = self.recent_file(ui.ctx()) {
            saved.label(ui, label);
            return;
        }
        if let Some(detail) = &self.battery.failure {
            let text = egui::RichText::new("Unsaved").color(desktop::TraceColor::Amber.ink(ui));
            ui.add(egui::Label::new(text).truncate())
                .on_hover_text(detail);
            return;
        }
        let link = match self.serial_peripheral {
            SerialPeripheral::None => None,
            SerialPeripheral::MobileAdapter => Some("Mobile"),
            SerialPeripheral::LinkCable | SerialPeripheral::FourPlayer => Some(self.link_label()),
            SerialPeripheral::Printer => Some(self.gallery.label(ui.ctx())),
        };
        if let Some(link) = link {
            let printer = self.serial_peripheral == SerialPeripheral::Printer;
            let hint = if printer {
                "Open print gallery"
            } else {
                "Open peripheral settings"
            };
            if ui
                .add(egui::Button::new(link).truncate())
                .on_hover_text(hint)
                .clicked()
            {
                if printer {
                    self.gallery.open(ui.ctx());
                } else {
                    self.open_settings(ui.ctx(), OptionsTab::Peripherals);
                }
            }
        }
        if show_detail {
            let status = self.debugger_status();
            if !status.is_empty() {
                if link.is_some() {
                    ui.separator();
                }
                self.draw_debugger_status(ui, status);
                return;
            }
        }
        if let Some(path) = &self.current_rom_path {
            if link.is_some() {
                if ui.available_width() < 78. {
                    return;
                }
                ui.separator();
            }
            // Prefer the full title to a fragment followed by an ellipsis
            // when only the file extension would push it over the edge.
            let mut name = path.file_name().unwrap_or_default().to_string_lossy();
            if !desktop::fits_inline(ui, &name)
                && let Some(stem) = path.file_stem()
            {
                name = stem.to_string_lossy();
            }
            ui.add(egui::Label::new(egui::RichText::new(name).weak()).truncate())
                .on_hover_ui(|ui| {
                    ui.label(path.display().to_string());
                });
        }
    }

    fn recent_file(
        &self,
        ctx: &egui::Context,
    ) -> Option<(&desktop::paths::SavedFile, &'static str)> {
        // Both confirmations share one place. The latest action owns the
        // clickable path even if the previous notice has time left.
        [
            (self.battery.exported.as_ref(), "Save exported"),
            (self.last_screenshot.as_ref(), "Screenshot saved"),
        ]
        .into_iter()
        .filter_map(|(file, label)| file.filter(|f| f.recent(ctx)).map(|f| (f, label)))
        .max_by_key(|(file, _)| file.created)
    }
}
