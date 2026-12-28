use super::*;
pub(crate) mod menus;
use desktop::{
    Icon,
    menu::{command_button, submenu},
};
use execution::RunMode;
use menus::MainMenu;
use vibe_emu_frontend::{Action, Workspace};

impl VibeEmuApp {
    pub(super) fn logo(&mut self, ui: &egui::Ui, side: f32) -> Option<egui::Image<'static>> {
        if self.logo_texture.is_none()
            && let Some(icon) = load_window_icon()
        {
            self.logo_texture = Some(ui.ctx().load_texture(
                "vibeEmu logo",
                egui::ColorImage::from_rgba_unmultiplied(
                    [icon.width as usize, icon.height as usize],
                    &icon.rgba,
                ),
                egui::TextureOptions::LINEAR,
            ));
        }
        let logo = self.logo_texture.as_ref()?;
        Some(egui::Image::new((logo.id(), egui::Vec2::splat(side))))
    }

    pub(super) fn draw_empty_game(&mut self, ui: &mut egui::Ui) {
        let area = ui.available_rect_before_wrap();
        let shortcut = self.shortcut_text(ui.ctx(), Action::OpenRom);
        let over = ui.input(|i| !i.raw.hovered_files.is_empty());
        let recent = self
            .ui_config
            .recent_roms
            .first()
            .cloned()
            .filter(|_| area.height() >= 208.0);
        let footer = if recent.is_some() { 102.0 } else { 72.0 };
        let side = (area.height() - footer - 24.0)
            .clamp(0.0, 144.0)
            .min(area.width());
        if over {
            ui.painter().rect_stroke(
                area.shrink(4.0),
                3.0,
                (2.0, ui.visuals().hyperlink_color),
                egui::StrokeKind::Inside,
            );
        }
        let top = ((area.height() - side - footer) / 2.0).max(0.0);
        ui.vertical_centered(|ui| {
            ui.add_space(top);
            if side > 18.0
                && let Some(logo) = self.logo(ui, side)
            {
                ui.add(logo);
                ui.add_space(8.0);
            }
            if self.loading.is_some() {
                ui.spinner();
                ui.label("Opening ROM…");
                return;
            }
            let open = egui::Button::new((Icon::Open.atom(), "Open ROM…"))
                .min_size(egui::vec2(124.0, 30.0));
            if ui
                .add_enabled(self.action_enabled(Action::OpenRom), open)
                .on_hover_text(format!("Open ROM ({shortcut})"))
                .clicked()
            {
                self.dispatch_action(ui.ctx(), Action::OpenRom);
            }
            ui.weak(if over {
                "Release to open"
            } else {
                "or drop a .gb or .gbc file here"
            });
            if let Some(path) = recent {
                ui.add_space(5.0);
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                if ui
                    .add(
                        egui::Button::new(format!("Recent: {name}"))
                            .truncate()
                            .frame_when_inactive(false),
                    )
                    .on_hover_text(path.display().to_string())
                    .clicked()
                {
                    self.pending_rom_load = Some(path);
                }
            }
        });
        if !self.chrome().status {
            let rect =
                egui::Rect::from_min_size(area.left_top(), egui::vec2(area.width(), desktop::BAR));
            self.achievements.draw_notice(ui, rect);
        }
    }

    /// Keep the playback button, pause reason and stop menu consistent
    /// between the status bar and a floating Game preview.
    pub(super) fn draw_playback_state(&mut self, ui: &mut egui::Ui, show_detail: bool) {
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
            } else {
                Icon::Play
            };
            let hint = self.pause_action_label();
            let response = ui
                .add(egui::Button::new((icon.atom(), state)).frame_when_inactive(false))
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

    pub(super) fn draw_status_bar(&mut self, ui: &mut egui::Ui) {
        let width = ui.available_width();
        let loaded = self.current_rom_path.is_some();
        let loading = self.loading.is_some();
        let notify = self.achievements.has_notice();
        let show_detail =
            !notify && self.ui_config.preferences.workspace == Workspace::Develop && width > 600.0;
        let speed_text = match self.target_speed() {
            Speed::Percent(percent) => format!("{percent}%"),
            Speed::Unlimited => "Max".to_owned(),
        };
        let link = match self.serial_peripheral {
            SerialPeripheral::None => None,
            SerialPeripheral::MobileAdapter => Some("Mobile"),
            SerialPeripheral::LinkCable | SerialPeripheral::FourPlayer => Some(self.link_label()),
            SerialPeripheral::Printer => Some(self.gallery.label(ui.ctx())),
        };
        let fps = if !self.paused && loaded && !loading && self.current_fps > 0.0 {
            format!("{:.1} FPS", self.current_fps)
        } else {
            String::new()
        };
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.add_space(3.0);
            self.draw_playback_state(ui, show_detail);
            if let Some(link) = link {
                ui.separator();
                if self.serial_peripheral == SerialPeripheral::Printer {
                    if ui
                        .button(link)
                        .on_hover_text("Open print gallery")
                        .clicked()
                    {
                        self.gallery.open(ui.ctx());
                    }
                } else {
                    ui.label(link);
                }
            }
            if show_detail {
                let status = self.debugger_status();
                if !status.is_empty() {
                    ui.separator();
                    ui.allocate_ui_with_layout(
                        egui::vec2(width * 0.46, desktop::BAR),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            self.draw_debugger_status(ui, status);
                        },
                    );
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(3.0);
                let just_saved = self.recent_file(ui.ctx()).is_some();
                if loaded && !notify {
                    // Keep the state, speed and mute controls accessible when
                    // the filename gives way to a brief confirmation.
                    let min_fps_room = if just_saved { 248.0 } else { 108.0 };
                    if !fps.is_empty() && ui.available_width() >= min_fps_room {
                        ui.label(fps).on_hover_text(format!(
                            "Emulated frames per second ({:.1}× normal speed)",
                            self.current_fps / self.console.fps,
                        ));
                        ui.separator();
                    }
                    if ui.available_width() >= 52.0 {
                        ui.label(&speed_text).on_hover_text(
                            if self.target_speed() != Speed::Unlimited {
                                "Target speed"
                            } else {
                                "Unlimited fast-forward"
                            },
                        );
                    }
                }
                if ui.available_width() >= 36.0
                    && (loaded || !self.sound_enabled.load(Ordering::Relaxed))
                {
                    let sound = self.sound_enabled.load(Ordering::Relaxed);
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
                if notify {
                    self.achievements
                        .draw_notice(ui, ui.available_rect_before_wrap());
                } else if let Some((saved, label)) = self.recent_file(ui.ctx()) {
                    ui.separator();
                    saved.label(ui, label);
                } else if ui.available_width() > 78.0
                    && let Some(path) = &self.current_rom_path
                {
                    ui.separator();
                    let name = path.file_name().unwrap_or_default().to_string_lossy();
                    ui.add(egui::Label::new(egui::RichText::new(name).weak()).truncate())
                        .on_hover_text(path.display().to_string());
                }
            });
        });
    }

    pub(super) fn action_button(&mut self, ui: &mut egui::Ui, label: &str, action: Action) {
        let shortcut = self.shortcut_text(ui.ctx(), action);
        let menu = egui::containers::menu::is_in_menu(ui);
        let icon = self.action_icon(action);
        let button = if menu {
            command_button(ui, label, &shortcut, icon)
        } else {
            egui::Button::new(label)
        };
        let response = ui.add_enabled(self.action_enabled(action), button);
        if response.clicked() {
            self.dispatch_action(ui.ctx(), action);
            if menu {
                ui.close();
            }
            self.show_game_menu = false;
        }
        if !menu && !shortcut.is_empty() {
            response.on_hover_text(format!("{label} ({shortcut})"));
        }
    }

    pub(super) fn action_icon(&self, action: Action) -> Icon {
        match action {
            Action::OpenRom => Icon::Open,
            Action::Help => Icon::Help,
            Action::TogglePause if self.paused_here() => Icon::Play,
            Action::TogglePause => Icon::Pause,
            Action::StepFrame => Icon::NextFrame,
            Action::StepInto => Icon::StepInto,
            Action::StepOver => Icon::StepOver,
            Action::StepOut => Icon::StepOut,
            Action::RunToCursor => Icon::RunTo,
            Action::QuickSave => Icon::Save,
            Action::Screenshot => Icon::Camera,
            Action::Cheats => Icon::Cheats,
            Action::ToggleBreakpoint => Icon::Breakpoint,
            Action::ToggleMute if !self.sound_enabled.load(Ordering::Relaxed) => Icon::Check,
            Action::Play if self.ui_config.preferences.workspace == Workspace::Play => Icon::Check,
            Action::Develop if self.ui_config.preferences.workspace == Workspace::Develop => {
                Icon::Check
            }
            Action::PictureOnly if self.picture_only => Icon::Check,
            _ => Icon::Blank,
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

    pub(super) fn dispatch_action(&mut self, ctx: &egui::Context, action: Action) {
        if !self.action_enabled(action) {
            return;
        }
        match action {
            Action::OpenRom => {
                if let Some(path) = FileDialog::new()
                    .add_filter("Game Boy ROMs", &["gb", "gbc"])
                    .pick_file()
                {
                    self.pending_rom_load = Some(path);
                }
            }
            Action::ReloadRom => self.pending_rom_load = self.current_rom_path.clone(),
            Action::CloseRom => self.begin_rom_change(rom::Change::Close),
            Action::TogglePause => {
                if self.paused_here() {
                    self.start_run(Default::default(), RunMode::Continue);
                } else {
                    self.pause();
                }
            }
            Action::Reset => {
                if self.link.status().in_use() {
                    self.detach_serial_peripheral();
                } else if self.serial_peripheral == SerialPeripheral::Printer {
                    self.connect_printer();
                }
                self.clear_debug_history();
                let _ = self.emu_tx.send(EmuCommand::Reset {
                    if_paused: self.debugger_state.pause_after_reposition(),
                });
                // The worker must see Reset before releasing a link pause.
                // Otherwise the old program can run and write another frame.
                self.sync_partner_pause();
            }
            Action::Cheats => self.cheats.open(ctx),
            Action::SaveStates => {
                desktop::window::focus(ctx, *VIEWPORT_STATES);
                self.states.open = true;
                self.start_state_operation(save_states::Request::List);
            }
            Action::QuickSave => self.start_state_operation(save_states::Request::Save(
                vibe_emu_core::state_store::Slot::Quick,
            )),
            Action::QuickLoad => self.start_state_operation(save_states::Request::Load(
                vibe_emu_core::state_store::Slot::Quick,
            )),
            Action::UndoLoad => self.start_state_operation(save_states::Request::Load(
                vibe_emu_core::state_store::Slot::Recovery,
            )),
            Action::Screenshot => self.capture_screenshot(ctx),
            Action::ToggleMute => {
                self.sound_enabled.fetch_xor(true, Ordering::Relaxed);
                self.persist_runtime_settings();
            }
            Action::ToggleFullscreen => self.toggle_fullscreen(ctx),
            Action::Settings => {
                desktop::window::focus(ctx, *VIEWPORT_OPTIONS);
                self.show_options = true;
                self.show_game_menu = false;
            }
            Action::Help => self.open_document(ctx, help::Document::Guide),
            Action::About => {
                desktop::window::focus(ctx, *VIEWPORT_ABOUT);
                self.show_about = true;
            }
            Action::PictureOnly => self.set_picture_only(ctx, !self.picture_only),
            Action::ToggleMenu => {
                if self.picture_only && !self.ui_config.window_size.is_fullscreen() {
                    self.set_picture_only(ctx, false);
                    return;
                }
                if self.show_options {
                    self.show_options = false;
                    self.cancel_control_capture();
                } else {
                    self.show_game_menu = !self.show_game_menu;
                }
                self.release_gameplay_input();
            }
            Action::Play | Action::Develop => {
                let workspace = if action == Action::Play {
                    Workspace::Play
                } else {
                    Workspace::Develop
                };
                if self.ui_config.preferences.workspace != workspace || self.picture_only {
                    self.picture_only = false;
                    self.show_game_menu = false;
                    if workspace == Workspace::Play {
                        self.remember_develop_size(ctx);
                    }
                    self.value_editor = None;
                    self.ui_config.preferences.workspace = workspace;
                    self.save_ui_config();
                    self.apply_window_scale(ctx);
                }
                if workspace == Workspace::Develop && !self.debugger_state.has_pending_target() {
                    self.debugger_state.request_scroll_to_pc();
                }
            }
            Action::Quit => {
                ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Close);
            }
            Action::RunNoBreak => self.start_run(
                debug_run::DebugRun {
                    ignore_breaks: true,
                    ..Default::default()
                },
                RunMode::Continue,
            ),
            Action::StepInto | Action::StepOver => self.step_instruction(action),
            Action::StepOut => self.step_out(),
            Action::StepFrame => self.start_run(Default::default(), RunMode::Frame),
            Action::RunToCursor | Action::RunToCursorNoBreak => {
                if let Some(cursor) = self.debugger_state.cursor() {
                    self.start_run(
                        debug_run::DebugRun {
                            target: Some(cursor.into()),
                            ignore_breaks: action == Action::RunToCursorNoBreak,
                            ..Default::default()
                        },
                        RunMode::Continue,
                    );
                }
            }
            Action::JumpToCursor | Action::CallCursor | Action::JumpStack => self.move_pc(action),
            Action::ToggleBreakpoint => {
                if let Some(cursor) = self.debugger_state.cursor() {
                    self.debugger_state.toggle_breakpoint(cursor);
                }
            }
            Action::EditBreakpoint => {
                if let Some(cursor) = self.debugger_state.cursor() {
                    self.edit_breakpoint(ctx, cursor);
                }
            }
            Action::GoToAddress | Action::FindMemory => {
                let panel = if action == Action::GoToAddress {
                    self.request_address_input();
                    develop_layout::Panel::Disassembly
                } else {
                    self.memory.find();
                    develop_layout::Panel::Memory
                };
                if desktop::window::active(ctx) != *VIEWPORT_DEBUGGER {
                    self.open_panel(ctx, panel);
                }
            }
            Action::ReloadSymbols => self.reload_symbols(),
        }
    }

    pub(super) fn set_picture_only(&mut self, ctx: &egui::Context, yes: bool) {
        self.picture_only = yes;
        self.show_game_menu = false;
        self.release_gameplay_input();
        self.apply_window_scale(ctx);
    }

    fn target_speed(&self) -> Speed {
        let prefs = &self.ui_config.preferences;
        if !self.fast_forward {
            Speed::Percent(prefs.speed_percent)
        } else if prefs.fast_forward_unlimited {
            Speed::Unlimited
        } else {
            Speed::Percent(prefs.fast_forward_percent)
        }
    }

    pub(super) fn apply_speed(&mut self) {
        self.reset_frame_rate(Instant::now());
        let _ = self.emu_tx.send(EmuCommand::SetSpeed(self.target_speed()));
    }

    pub(super) fn draw_menu_bar(&mut self, ui: &mut egui::Ui) {
        if self.commands_blocked() {
            ui.disable();
        }
        main_menu_bar(ui, self.debug_menu_visible(), |ui, menu| {
            self.draw_commands(ui, menu)
        });
    }

    pub(super) fn open_settings(&mut self, ctx: &egui::Context, tab: OptionsTab) {
        self.settings_search.clear();
        self.options_tab = tab;
        self.dispatch_action(ctx, Action::Settings);
    }

    fn pause_action_label(&self) -> &'static str {
        if self.paused_here() {
            "Resume"
        } else {
            "Pause"
        }
    }

    fn game_actions(&self, ctx: &egui::Context) -> [[(&'static str, Action); 2]; 4] {
        let play = self.ui_config.preferences.workspace == Workspace::Play;
        let primary = if self.current_rom_path.is_none() {
            ("Open ROM…", Action::OpenRom)
        } else {
            (self.pause_action_label(), Action::TogglePause)
        };
        let sound = if self.sound_enabled.load(Ordering::Relaxed) {
            "Mute"
        } else {
            "Unmute"
        };
        let screen = if self.fullscreen(ctx) {
            "Exit fullscreen"
        } else {
            "Fullscreen"
        };
        let workspace = if play {
            ("Develop", Action::Develop)
        } else {
            ("Play", Action::Play)
        };
        [
            [primary, ("Reset", Action::Reset)],
            [
                ("Save states…", Action::SaveStates),
                ("Screenshot", Action::Screenshot),
            ],
            [
                (sound, Action::ToggleMute),
                (screen, Action::ToggleFullscreen),
            ],
            [("Settings…", Action::Settings), workspace],
        ]
    }

    pub(super) fn draw_game_actions(&mut self, ui: &mut egui::Ui) {
        for (label, action) in self.game_actions(ui.ctx()).into_iter().flatten() {
            self.action_button(ui, label, action);
        }
    }

    pub(super) fn game_menu(&mut self, ctx: &egui::Context) {
        let actions = self.game_actions(ctx);
        let response = desktop::modal(ctx, egui::Id::unique("game_menu")).show(ctx, |ui| {
            // Keep all actions reachable at 1× even with the status bar hidden.
            egui::Grid::new("game_actions")
                .spacing([6.0, 5.0])
                .show(ui, |ui| {
                    for row in actions {
                        for (label, action) in row {
                            let response = ui.add_enabled(
                                self.action_enabled(action),
                                egui::Button::new(label).min_size(egui::vec2(126.0, 26.0)),
                            );
                            if response.clicked() {
                                self.show_game_menu = false;
                                self.dispatch_action(ui.ctx(), action);
                            }
                            let key = self.shortcut_text(ui.ctx(), action);
                            if !key.is_empty() {
                                response.on_hover_text(key);
                            }
                        }
                        ui.end_row();
                    }
                });
        });
        if response.should_close() {
            self.show_game_menu = false;
        }
    }
}

fn main_menu_bar(
    ui: &mut egui::Ui,
    show_debug: bool,
    mut content: impl FnMut(&mut egui::Ui, MainMenu),
) {
    use egui::containers::menu::{MenuBar, MenuConfig};
    MenuBar::new()
        .style(desktop::bar_style)
        .config(MenuConfig::new().style(desktop::popup))
        .ui(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                let titles = MainMenu::ALL
                    .into_iter()
                    .filter(|m| *m != MainMenu::Debug || show_debug);
                let width = titles
                    .clone()
                    .map(|m| desktop::text_width(ui, egui::TextStyle::Button, m.title()).ceil())
                    .sum::<f32>();
                let padding =
                    ((ui.available_width() - width) / (2 * titles.clone().count()) as f32).floor();
                ui.spacing_mut().button_padding.x = padding.clamp(2.0, 6.0);
                let active = ui.is_enabled()
                    && ui.input(|i| i.focused)
                    && ui.memory(|m| m.allows_interaction(ui.layer_id()));
                let navigate = active
                    .then(|| desktop::menu::bar_navigation(ui, titles.clone().map(MainMenu::title)))
                    .flatten();
                for (index, menu) in titles.enumerate() {
                    let activate = navigate == Some(index)
                        || active
                            && (shortcuts::consume(
                                ui.ctx(),
                                egui::Modifiers::ALT,
                                menu.mnemonic(),
                            ) || menu == MainMenu::File
                                && shortcuts::consume(
                                    ui.ctx(),
                                    egui::Modifiers::NONE,
                                    egui::Key::F10,
                                ));
                    desktop::menu::bar_item(ui, menu.title(), activate, |ui| content(ui, menu));
                }
            });
        });
}

#[cfg(test)]
fn menu_command_button<'a>(ui: &egui::Ui, label: &'a str, shortcut: &'a str) -> egui::Button<'a> {
    command_button(ui, label, shortcut, Icon::Blank)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn game_fits_exactly_inside_the_real_play_panels() {
        let ctx = egui::Context::default();
        desktop::install(&ctx);
        for status in [false, true] {
            for screen in [(160, 144), (256, 224)] {
                for n in 1..=6 {
                    let size = desktop::Chrome::normal(false, status).play_size(screen, n);
                    for _ in 0..2 {
                        let mut available = egui::Vec2::ZERO;
                        let mut output = ctx.run_ui(
                            egui::RawInput {
                                screen_rect: Some(egui::Rect::from_min_size(
                                    egui::Pos2::ZERO,
                                    size,
                                )),
                                ..Default::default()
                            },
                            |ui| {
                                desktop::menu_panel(ui, |ui| main_menu_bar(ui, false, |_, _| {}));
                                if status {
                                    desktop::status_panel(ui, |ui| {
                                        ui.horizontal_centered(|ui| {
                                            ui.label("Ready");
                                        });
                                    });
                                }
                                egui::CentralPanel::default()
                                    .frame(egui::Frame::NONE)
                                    .show(ui, |ui| available = ui.available_size());
                            },
                        );
                        output.textures_delta.clear();
                        assert_eq!(
                            available.y,
                            (screen.1 * n) as f32,
                            "{size:?}, status {status}, {screen:?}"
                        );
                        assert_eq!(desktop::fit(available, screen, true), n as f32);
                    }
                }
            }
        }
    }

    #[test]
    fn all_main_menus_remain_visible_and_open_after_resize() {
        for show_debug in [false, true] {
            for text_scale in [1.0, 1.5, 2.0] {
                let ctx = egui::Context::default();
                ctx.global_style_mut(|style| {
                    style.animation_time = 0.0;
                    for font in style.text_styles.values_mut() {
                        font.size *= text_scale;
                    }
                });
                let draw = |width, events| {
                    let mut output = ctx.run_ui(
                        egui::RawInput {
                            screen_rect: Some(egui::Rect::from_min_size(
                                egui::Pos2::ZERO,
                                egui::vec2(width, 400.0),
                            )),
                            events,
                            ..Default::default()
                        },
                        |ui| {
                            egui::Panel::top("menus").show(ui, |ui| {
                                main_menu_bar(ui, show_debug, |ui, menu| {
                                    let _ = ui.button(format!("{} commands", menu.title()));
                                });
                            });
                        },
                    );
                    // These layout tests inspect shapes without a GPU renderer.
                    output.textures_delta.clear();
                    output
                };
                // Resize the same live context down and back up, with Debug
                // both present and absent, rather than testing fresh layouts.
                for width in [640.0, 480.0, 320.0, 360.0, 1100.0, 320.0] {
                    draw(
                        width,
                        vec![egui::Event::Key {
                            key: egui::Key::Escape,
                            physical_key: None,
                            pressed: true,
                            repeat: false,
                            modifiers: Default::default(),
                        }],
                    );
                    draw(width, vec![]);
                    let output = draw(width, vec![]);
                    let mut triggers = Vec::new();
                    let mut first_row = None;
                    for menu in MainMenu::ALL {
                        if menu == MainMenu::Debug && !show_debug {
                            continue;
                        }
                        let text = output
                            .shapes
                            .iter()
                            .find_map(|shape| match &shape.shape {
                                egui::epaint::Shape::Text(text)
                                    if text.galley.text() == menu.title() =>
                                {
                                    Some((text.visual_bounding_rect(), shape.clip_rect, text.pos.y))
                                }
                                _ => None,
                            })
                            .unwrap_or_else(|| panic!("{menu:?} missing at {width}/{text_scale}"));
                        assert!(
                            text.0.left() >= 0.0 && text.0.right() <= width,
                            "{menu:?} off screen: {text:?}"
                        );
                        assert!(text.1.contains_rect(text.0), "{menu:?} clipped: {text:?}");
                        if !show_debug && text_scale == 1.0 {
                            let top = *first_row.get_or_insert(text.2);
                            assert!(
                                (text.2 - top).abs() < 1.0,
                                "normal Play menu must preserve the 2x game area"
                            );
                        }
                        if matches!(menu, MainMenu::States | MainMenu::Help) {
                            triggers.push((menu, text.0.center()));
                        }
                    }
                    for (menu, pos) in triggers {
                        for pressed in [true, false] {
                            draw(
                                width,
                                vec![
                                    egui::Event::PointerMoved(pos),
                                    egui::Event::PointerButton {
                                        pos,
                                        button: egui::PointerButton::Primary,
                                        pressed,
                                        modifiers: Default::default(),
                                    },
                                ],
                            );
                        }
                        draw(width, vec![]);
                        let output = draw(width, vec![]);
                        assert!(output.shapes.iter().any(|shape| matches!(&shape.shape,
                            egui::epaint::Shape::Text(text) if text.galley.text() == format!("{} commands", menu.title())
                                && shape.clip_rect.contains_rect(text.visual_bounding_rect())
                                && text.visual_bounding_rect().right() <= width)), "{menu:?} popup inaccessible at {width}/{text_scale}");
                        draw(
                            width,
                            vec![egui::Event::Key {
                                key: egui::Key::Escape,
                                physical_key: None,
                                pressed: true,
                                repeat: false,
                                modifiers: Default::default(),
                            }],
                        );
                        draw(width, vec![]);
                    }
                }
            }
        }
    }

    #[test]
    fn settings_menu_keeps_label_and_shortcut_visible_and_separated() {
        for width in [320.0, 1100.0] {
            let ctx = egui::Context::default();
            ctx.global_style_mut(|style| style.animation_time = 0.0);
            let draw = |events| {
                let mut trigger = egui::Rect::NOTHING;
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(width, 400.0),
                        )),
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        egui::MenuBar::new().ui(ui, |ui| {
                            ui.add_space(200.0);
                            trigger = ui
                                .menu_button("Settings", |ui| {
                                    ui.add(menu_command_button(ui, "Settings…", "Ctrl+Comma"));
                                })
                                .response
                                .rect;
                        });
                    },
                );
                output.textures_delta.clear();
                (trigger, output)
            };
            draw(vec![]);
            let (trigger, _) = draw(vec![]);
            for pressed in [true, false] {
                draw(vec![
                    egui::Event::PointerMoved(trigger.center()),
                    egui::Event::PointerButton {
                        pos: trigger.center(),
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: Default::default(),
                    },
                ]);
            }
            draw(vec![]);
            let (_, output) = draw(vec![]);
            let mut label = None;
            let mut shortcut = None;
            for clipped in output.shapes {
                if let egui::epaint::Shape::Text(text) = clipped.shape {
                    let bounds = text.visual_bounding_rect();
                    match text.galley.text() {
                        "Settings…" => label = Some((bounds, clipped.clip_rect)),
                        "Ctrl+Comma" => shortcut = Some((bounds, clipped.clip_rect)),
                        _ => {}
                    }
                }
            }
            let (label, label_clip) = label.expect("menu label rendered");
            let (shortcut, shortcut_clip) = shortcut.expect("shortcut rendered");
            assert!(
                label.right() + 10.0 <= shortcut.left(),
                "columns need a readable gap"
            );
            assert!(label_clip.contains_rect(label));
            assert!(shortcut_clip.contains_rect(shortcut));
            assert!(shortcut.right() <= width && label.left() >= 0.0);
        }
    }

    #[test]
    fn cascading_submenus_stay_beside_parent_at_both_window_edges() {
        for (width, menu_x) in [
            (320.0, 154.0),
            (360.0, 154.0),
            (514.0, 154.0),
            (1100.0, 900.0),
            (1100.0, 154.0),
        ] {
            let ctx = egui::Context::default();
            ctx.global_style_mut(|style| style.animation_time = 0.0);
            let viewport_width = std::cell::Cell::new(width);
            let draw = |events| {
                let mut rects = [egui::Rect::NOTHING; 6];
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(viewport_width.get(), 400.0),
                        )),
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        egui::MenuBar::new().ui(ui, |ui| {
                            ui.add_space(menu_x);
                            rects[0] = ui
                                .menu_button("Tools", |ui| {
                                    let _ = ui.button("Capture screenshot");
                                    let _ = ui.button("Mute / unmute");
                                    rects[1] = submenu(ui, "Peripherals", |ui| {
                                        let _ = ui.radio(false, "None");
                                        let _ = ui.radio(false, "Mobile Adapter");
                                        rects[5] = ui.radio(false, "Link Cable (Network)").rect;
                                        rects[4] = ui.clip_rect();
                                        rects[2] = ui.min_rect();
                                    })
                                    .rect;
                                    rects[3] = ui.button("Detached debugger").rect;
                                })
                                .response
                                .rect;
                        });
                    },
                );
                output.textures_delta.clear();
                rects
            };
            let click = |position| {
                for pressed in [true, false] {
                    draw(vec![
                        egui::Event::PointerMoved(position),
                        egui::Event::PointerButton {
                            pos: position,
                            button: egui::PointerButton::Primary,
                            pressed,
                            modifiers: Default::default(),
                        },
                    ]);
                }
            };
            draw(vec![]);
            let rects = draw(vec![]);
            click(rects[0].center());
            let rects = draw(vec![]);
            assert!(rects[1].is_positive(), "parent must open");
            click(rects[1].center());
            draw(vec![]);
            let rects = draw(vec![]);
            assert!(rects[2].is_positive(), "submenu must open");
            assert!(rects[3].is_positive(), "parent must stay open");
            assert!(
                !rects[2].intersects(rects[3]),
                "{width}: child overlaps sibling: {rects:?}"
            );
            assert!(
                rects[2].left() >= rects[1].right() || rects[2].right() <= rects[1].left(),
                "{width}: child must cascade beside parent: {rects:?}"
            );
            assert!(rects[2].left() >= 0.0 && rects[2].right() <= width);
            assert!(
                rects[2].width() < 250.0,
                "{width}: short submenu must remain compact: {rects:?}"
            );
            assert!(rects[4].contains_rect(rects[5]), "last row must be visible");
            if width == 1100.0 && menu_x == 154.0 {
                viewport_width.set(360.0);
                for _ in 0..3 {
                    draw(vec![]);
                }
                let resized = draw(vec![]);
                assert!(
                    resized[4].contains_rect(resized[5]),
                    "resizing must not clip wrapped rows: {resized:?}"
                );
            }
        }
    }
}
