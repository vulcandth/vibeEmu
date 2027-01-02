#[cfg(not(target_os = "android"))]
mod controller;
#[cfg(not(target_os = "android"))]
pub(crate) use controller::PadEditor;
mod controls;
mod peripherals;
use super::*;
pub(crate) use controls::KeyCapture;

use desktop::{PropertyColumns, choice, properties};
#[cfg(not(target_os = "android"))]
use vibe_emu_frontend::ControlsPage;
use vibe_emu_frontend::palette::{CLASSIC, CgbColors, GREYSCALE, PRESETS, interpolate};

/// Preview both results, including a displaced binding that will be cleared.
/// One-letter keys can have exactly the same name as a Game Boy button.
fn confirm_reassignment(
    ui: &mut egui::Ui,
    input_heading: &str,
    rows: [(&str, &str); 2],
    confirm: &str,
) -> Option<bool> {
    egui::Grid::new("binding_preview")
        .num_columns(2)
        .spacing(egui::vec2(18., 4.))
        .show(ui, |ui| {
            ui.strong("Action");
            ui.strong(input_heading);
            ui.end_row();
            for (action, input) in rows {
                ui.label(action);
                ui.label(input);
                ui.end_row();
            }
        });
    desktop::actions(ui, confirm, true, "Cancel")
}

impl VibeEmuApp {
    pub(super) fn capturing_control(&self) -> bool {
        #[cfg(not(target_os = "android"))]
        if self.pad_editor.capture.is_some() {
            return true;
        }
        self.rebinding.is_some()
    }

    pub(super) fn cancel_control_capture(&mut self) {
        self.rebinding = None;
        #[cfg(not(target_os = "android"))]
        {
            self.pad_editor.capture = None;
        }
    }

    pub(super) fn draw_options_window(&mut self, ctx: &egui::Context) {
        if desktop::Window::new(*VIEWPORT_OPTIONS, "Settings", [700.0, 520.0])
            .escape(!self.capturing_control() && self.problem.is_none())
            .show(ctx, |ui| {
                let ctx = ui.ctx().clone();
                self.draw_options_content(ui, &ctx);
                self.draw_problem(&ctx);
            })
        {
            self.show_options = false;
            self.cancel_control_capture();
        }
    }

    pub(super) fn apply_appearance(&self, ctx: &egui::Context) {
        use vibe_emu_frontend::Theme;
        // Keyboard zoom belongs to the Play window. Scaling all egui
        // viewports for one frame here would fight the saved interface scale.
        ctx.options_mut(|options| options.zoom_with_keyboard = false);
        ctx.set_zoom_factor(self.ui_config.preferences.ui_scale);
        ctx.set_theme(match self.ui_config.preferences.theme {
            Theme::System => egui::ThemePreference::System,
            Theme::Light => egui::ThemePreference::Light,
            Theme::Dark => egui::ThemePreference::Dark,
        });
    }

    pub(super) fn draw_options_content(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        self.capture_key(ctx);
        let previous = self.ui_config.preferences.clone();
        let previous_border = self.ui_config.show_sgb_border;
        let previous_category = self.options_tab;
        let wide = ui.available_width() >= 600.0;
        ui.horizontal(|ui| {
            let search = ui.add(
                crate::desktop::entry(&mut self.settings_search)
                    .desired_width((ui.available_width() - 64.0).min(246.0))
                    .hint_text("Search settings"),
            );
            // Only change tabs as the query changes. A manual selection
            // must still stick while a search is active.
            #[cfg(not(target_os = "android"))]
            if search.changed()
                && let Some(page) = ControlsPage::for_search(&self.settings_search)
            {
                self.pad_editor.selected = page;
            }
            if !self.capturing_control()
                && shortcuts::consume(ui.ctx(), egui::Modifiers::COMMAND, egui::Key::F)
            {
                search.request_focus();
            }
            if ui
                .add_enabled(!self.settings_search.is_empty(), egui::Button::new("Clear"))
                .clicked()
            {
                self.settings_search.clear();
                search.request_focus();
            }
        });
        let categories: Vec<_> = OptionsTab::ALL
            .into_iter()
            .filter(|cat| {
                RA_RULES.allows(Action::Develop)
                    || !matches!(cat, OptionsTab::Developer | OptionsTab::Exceptions)
            })
            .filter(|cat| match cat {
                OptionsTab::Exceptions => exceptions::matches(&self.settings_search),
                _ => cat.matches(&self.settings_search),
            })
            .collect();
        if let Some(&first) = categories.first()
            && !categories.contains(&self.options_tab)
        {
            self.options_tab = first;
        }
        ui.separator();
        if desktop::footer(ui, |ui| {
            if !categories.is_empty()
                && matches!(
                    self.options_tab,
                    OptionsTab::General
                        | OptionsTab::Audio
                        | OptionsTab::Video
                        | OptionsTab::Controls
                        | OptionsTab::Developer
                        | OptionsTab::Exceptions
                )
                && ui
                    .button("Restore defaults")
                    .on_hover_text(format!("Restore {} defaults", self.options_tab.label()))
                    .clicked()
            {
                self.restore_category_defaults();
            }
        }) {
            self.show_options = false;
        }

        if categories.is_empty() {
            ui.label("No matching settings.");
        } else if wide {
            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(
                    egui::vec2(144.0, ui.available_height()),
                    egui::Layout::top_down_justified(egui::Align::Min),
                    |ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        ui.spacing_mut().interact_size.y = 26.0;
                        egui::ScrollArea::vertical()
                            .id_salt("settings_categories")
                            .show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                for &cat in &categories {
                                    ui.selectable_value(&mut self.options_tab, cat, cat.label());
                                }
                            });
                    },
                );
                ui.separator();
                ui.add_space(4.0);
                self.draw_settings_body(ui, wide);
            });
        } else {
            let choices: Vec<_> = categories.iter().map(|cat| (*cat, cat.label())).collect();
            desktop::dropdown(
                ui,
                "settings_category",
                ui.available_width(),
                &mut self.options_tab,
                &choices,
            );
            self.draw_settings_body(ui, wide);
        }
        if previous_category != self.options_tab
            || !self.show_options
            || !categories.contains(&self.options_tab)
        {
            self.cancel_control_capture();
        }
        if previous != self.ui_config.preferences {
            self.ui_config.preferences.normalize();
            self.audio_controls.set(&self.ui_config.preferences);
            if previous.speed_percent != self.ui_config.preferences.speed_percent
                || previous.fast_forward_percent != self.ui_config.preferences.fast_forward_percent
                || previous.fast_forward_unlimited
                    != self.ui_config.preferences.fast_forward_unlimited
            {
                self.apply_speed();
            }
            self.save_ui_config();
        }
        if (previous.show_status != self.ui_config.preferences.show_status
            || previous_border != self.ui_config.show_sgb_border)
            && self.ui_config.preferences.workspace == Workspace::Play
        {
            self.apply_window_scale(ctx);
        }
    }

    fn draw_settings_body(&mut self, ui: &mut egui::Ui, wide: bool) {
        egui::ScrollArea::both()
            .id_salt(("settings_content", self.options_tab.label()))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.vertical(|ui| {
                    ui.set_max_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 6.0;
                    if wide {
                        ui.heading(self.options_tab.label());
                        ui.add_space(2.0);
                    }
                    self.draw_settings_category(ui);
                });
            });
    }

    fn draw_settings_category(&mut self, ui: &mut egui::Ui) {
        match self.options_tab {
            OptionsTab::Controls => {
                self.draw_control_settings(ui);
            }
            OptionsTab::System => self.draw_system_settings(ui),
            OptionsTab::Exceptions => self.draw_exception_settings(ui),
            OptionsTab::Video => self.draw_video_settings(ui),
            OptionsTab::General => {
                use vibe_emu_frontend::Theme;
                let p = &mut self.ui_config.preferences;
                let columns = PropertyColumns::new(
                    ui,
                    &["Theme", "Interface scale", "Normal speed", "Fast-forward"],
                );
                columns.grid("appearance").show(ui, |ui| {
                    choice(
                        ui,
                        "Theme",
                        &mut p.theme,
                        &[
                            (Theme::System, "System"),
                            (Theme::Light, "Light"),
                            (Theme::Dark, "Dark"),
                        ],
                    );
                    let mut scale = (p.ui_scale * 100.0).round() as i32;
                    let before = scale;
                    desktop::field_label(ui, "Interface scale");
                    ui.horizontal(|ui| {
                        if ui
                            .add(
                                egui::DragValue::new(&mut scale)
                                    .suffix("%")
                                    .speed(0.5)
                                    .range(75..=250)
                                    .update_while_editing(false),
                            )
                            .changed()
                            && scale != before
                        {
                            p.ui_scale = scale as f32 / 100.0;
                        }
                        if ui
                            .add_enabled(p.ui_scale != 1.0, egui::Button::new("Reset"))
                            .clicked()
                        {
                            p.ui_scale = 1.0;
                        }
                    });
                    ui.end_row();
                });
                ui.checkbox(&mut p.show_status, "Show status bar");
                ui.checkbox(
                    &mut p.double_click_fullscreen,
                    "Double-click the game to toggle fullscreen",
                );
                ui.separator();
                ui.strong("Emulation");
                columns.grid("speed").show(ui, |ui| {
                    desktop::field_label(ui, "Normal speed");
                    let minimum = if RA_RULES.hardcore() { 100 } else { 1 };
                    ui.add(egui::Slider::new(&mut p.speed_percent, minimum..=400).suffix("%"));
                    ui.end_row();
                    desktop::field_label(ui, "Fast-forward");
                    ui.horizontal(|ui| {
                        ui.add_enabled(
                            !p.fast_forward_unlimited,
                            egui::Slider::new(&mut p.fast_forward_percent, 100..=1000).suffix("%"),
                        );
                        ui.checkbox(&mut p.fast_forward_unlimited, "Unlimited")
                            .on_hover_text("Run as fast as possible while holding fast-forward.");
                    });
                    ui.end_row();
                });
                ui.checkbox(
                    &mut p.pause_on_focus_loss,
                    "Pause when switching to another app",
                );
                ui.checkbox(
                    &mut p.keep_clock_running_on_load,
                    "Keep clock running on load",
                );
                ui.checkbox(
                    &mut p.background_controllers,
                    "Accept controller input in the background",
                );
            }
            OptionsTab::Audio => {
                let mut enabled = self.audio_controls.enabled();
                if ui.checkbox(&mut enabled, "Enable sound").changed() {
                    self.audio_controls.set_enabled(enabled);
                    self.persist_runtime_settings();
                }
                let output = self.playback.settings();
                ui.ctx().request_repaint_after(Duration::from_millis(400));
                let mut choices = vec![(None, "System default")];
                choices.extend(
                    output
                        .devices
                        .iter()
                        .map(|(id, name)| (Some(id.as_str()), name.as_str())),
                );
                let mut selected = self.ui_config.output_device.as_deref();
                if selected.is_some() && !choices.iter().any(|(id, _)| *id == selected) {
                    choices.push((selected, "Disconnected"));
                }
                let columns =
                    PropertyColumns::new(ui, &["Device", "Volume", "Output", "Fast-forward"]);
                let width = (ui.available_width() - columns.field_offset()).clamp(96., 300.);
                let before = selected;
                columns.grid("audio").show(ui, |ui| {
                    let label = desktop::field_label(ui, "Device");
                    desktop::dropdown(ui, "output-device", width, &mut selected, &choices)
                        .labelled_by(label.id);
                    ui.end_row();
                    desktop::field_label(ui, "Volume");
                    ui.add(
                        egui::Slider::new(&mut self.ui_config.preferences.volume, 0..=100)
                            .suffix("%"),
                    );
                    ui.end_row();
                    choice(
                        ui,
                        "Output",
                        &mut self.ui_config.preferences.mono,
                        &[(false, "Stereo"), (true, "Mono")],
                    );
                    choice(
                        ui,
                        "Fast-forward",
                        &mut self.ui_config.preferences.fast_forward_audio,
                        &[
                            (FastForwardAudio::KeepPitch, "Keep pitch"),
                            (FastForwardAudio::SpeedUp, "Speed up audio"),
                            (FastForwardAudio::Mute, "Mute"),
                        ],
                    );
                });
                if selected != before {
                    self.ui_config.output_device = selected.map(str::to_owned);
                    self.playback.select(self.ui_config.output_device.clone());
                    self.save_ui_config();
                }
                match output.status {
                    audio::Status::Fallback => {
                        ui.weak("Device unavailable. Using system default.");
                    }
                    audio::Status::Unavailable => {
                        ui.weak("No audio output available.");
                    }
                    _ => {}
                }
            }
            OptionsTab::Capture => {
                desktop::paths::row(ui, "Screenshot folder", &self.screenshot_output_dir());
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Choose folder…").clicked()
                        && let Some(path) = FileDialog::new().pick_folder()
                    {
                        self.ui_config.screenshot_directory = Some(path);
                        self.save_ui_config();
                    }
                    if ui
                        .add_enabled(
                            self.ui_config.screenshot_directory.is_some(),
                            egui::Button::new("Use default"),
                        )
                        .clicked()
                    {
                        self.ui_config.screenshot_directory = None;
                        self.save_ui_config();
                    }
                });
                ui.separator();
                self.action_button(ui, "Capture PNG", Action::Screenshot);
                if let Some(file) = &self.last_screenshot {
                    desktop::paths::row(ui, "Last screenshot", &file.path);
                }
            }
            OptionsTab::Peripherals => {
                self.draw_peripherals(ui);
            }
            OptionsTab::Files => {
                for (name, path) in [
                    ("Settings", self.ui_config_path.clone()),
                    ("Key bindings", self.keybinds_path.clone()),
                    ("Save states", self.ui_config_path.with_file_name("states")),
                    ("Prints", desktop::paths::prints()),
                ] {
                    desktop::paths::row(ui, name, &path);
                }
            }
            OptionsTab::Developer => {
                ui.horizontal(|ui| {
                    ui.strong("Disassembly");
                    self.disassembly_columns_button(ui);
                });
                let previous = self.ui_config.debugger_colors.clone();
                ui.checkbox(
                    &mut self.ui_config.debugger_colors.enabled,
                    "Highlight instructions and operands",
                );
                egui::Grid::new("syntax_colors")
                    .num_columns(3)
                    .spacing([12.0, 5.0])
                    .show(ui, |ui| {
                        for (index, (label, role)) in [
                            ("Opcode / mnemonic", ui::highlight::Role::Opcode),
                            ("8-bit operand", ui::highlight::Role::Operand8),
                            ("16-bit operand", ui::highlight::Role::Operand16),
                            ("Register / condition", ui::highlight::Role::Register),
                            ("Symbol", ui::highlight::Role::Symbol),
                        ]
                        .into_iter()
                        .enumerate()
                        {
                            let color = self.ui_config.debugger_colors.color(ui, role);
                            let mut rgb = [color.r(), color.g(), color.b()];
                            let key = index.to_string();
                            desktop::field_label(ui, label);
                            if ui.color_edit_button_srgb(&mut rgb).changed() {
                                self.ui_config
                                    .debugger_colors
                                    .custom
                                    .insert(key.clone(), rgb);
                            }
                            if ui
                                .add_enabled(
                                    self.ui_config.debugger_colors.custom.contains_key(&key),
                                    egui::Button::new("Use theme"),
                                )
                                .clicked()
                            {
                                self.ui_config.debugger_colors.custom.remove(&key);
                            }
                            ui.end_row();
                        }
                    });
                if previous != self.ui_config.debugger_colors {
                    self.save_ui_config();
                }
                ui.separator();
                ui.strong("Detached windows");
                ui.checkbox(&mut self.show_debugger, "Debugger");
                for panel in develop_layout::Panel::INSPECTORS {
                    let mut open = self.develop_layout.is_detached(panel);
                    if ui.checkbox(&mut open, panel.tool_name()).changed() {
                        self.develop_layout.set_detached(panel, open);
                    }
                }
                ui.horizontal_wrapped(|ui| {
                    self.action_button(ui, "Open Develop", Action::Develop);
                    if ui
                        .add_enabled(
                            self.current_rom_path.is_some(),
                            egui::Button::new("Reload symbols"),
                        )
                        .clicked()
                    {
                        self.reload_symbols();
                    }
                });
            }
        }
    }

    fn restore_category_defaults(&mut self) {
        let defaults = vibe_emu_frontend::Preferences::default();
        match self.options_tab {
            OptionsTab::General => {
                let p = &mut self.ui_config.preferences;
                p.theme = defaults.theme;
                p.ui_scale = defaults.ui_scale;
                p.pause_on_focus_loss = defaults.pause_on_focus_loss;
                p.keep_clock_running_on_load = defaults.keep_clock_running_on_load;
                p.background_controllers = defaults.background_controllers;
                p.show_status = defaults.show_status;
                p.double_click_fullscreen = defaults.double_click_fullscreen;
                p.speed_percent = defaults.speed_percent;
                p.fast_forward_percent = defaults.fast_forward_percent;
                p.fast_forward_unlimited = defaults.fast_forward_unlimited;
            }
            OptionsTab::Developer => {
                self.ui_config.debugger_colors = Default::default();
                self.ui_config.disassembly_columns = Default::default();
            }
            OptionsTab::Exceptions => {
                self.ui_config.exceptions = Default::default();
                self.apply_exceptions();
            }
            OptionsTab::Audio => {
                self.ui_config.output_device = None;
                self.playback.select(None);
                self.ui_config.preferences.volume = 100;
                self.ui_config.preferences.mono = false;
                self.ui_config.preferences.fast_forward_audio = defaults.fast_forward_audio;
                self.audio_controls.set_enabled(true);
            }
            OptionsTab::Video => {
                self.ui_config.video_filter = VideoFilterConfig::default();
                self.ui_config.cgb_colors = CgbColors::default();
                self.ui_config.show_sgb_border = true;
                self.set_monochrome_palette(None);
            }
            OptionsTab::Controls => {
                #[cfg(not(target_os = "android"))]
                if self.pad_editor.selected == ControlsPage::Controller {
                    self.ui_config.controller = Default::default();
                    self.ui_config.cartridge_rumble = UiConfig::default().cartridge_rumble;
                    self.persist_runtime_settings();
                    return;
                }
                self.save_bindings(KeyBindings::default());
            }
            _ => {}
        }
        self.persist_runtime_settings();
    }

    fn draw_control_settings(&mut self, ui: &mut egui::Ui) {
        #[cfg(not(target_os = "android"))]
        {
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(
                    &mut self.pad_editor.selected,
                    ControlsPage::Keyboard,
                    "Keyboard",
                );
                ui.selectable_value(
                    &mut self.pad_editor.selected,
                    ControlsPage::Controller,
                    "Controller",
                );
                if self.pad_editor.selected == ControlsPage::Controller {
                    ui.separator();
                    if ui
                        .checkbox(&mut self.ui_config.cartridge_rumble, "Cartridge rumble")
                        .changed()
                    {
                        self.persist_runtime_settings();
                    }
                }
            });
            ui.separator();
            if self.pad_editor.selected == ControlsPage::Controller {
                self.controller_controls(ui);
                return;
            }
        }
        self.keyboard_controls(ui);
        if self.keybinds.escape_quits() {
            ui.colored_label(ui.visuals().warn_fg_color, "Escape quits in windowed mode.");
        }
        ui.separator();
        self.draw_shortcuts_reference(ui);
    }

    fn draw_system_settings(&mut self, ui: &mut egui::Ui) {
        use EmulationMode::*;
        let before = (
            self.emulation_mode,
            self.ui_config.dmg_revision,
            self.ui_config.cgb_revision,
        );
        let columns = PropertyColumns::new(
            ui,
            &["System", "DMG revision", "CGB revision", "Empty slots"],
        );
        columns.grid("machine_settings").show(ui, |ui| {
            choice(
                ui,
                "System",
                &mut self.emulation_mode,
                &[
                    (Auto, "Automatic (DMG / CGB)"),
                    (AutoPreferCgb, "Automatic, prefer CGB"),
                    (AutoPreferSgb, "Automatic, prefer SGB"),
                    (ForceDmg, "Game Boy (DMG)"),
                    (ForceMgb, "Game Boy Pocket (MGB)"),
                    (ForceCgb, "Game Boy Color (CGB)"),
                    (ForceSgb, "Super Game Boy"),
                    (ForceSgb2, "Super Game Boy 2"),
                    (ForceCgbSgb, "SGB + CGB"),
                    (CgbInitialSgbBorder, "CGB + initial SGB border"),
                    (ForceAgb0, "Game Boy Advance (AGB0)"),
                    (ForceAgb, "Game Boy Advance (AGB)"),
                ],
            );
            choice(
                ui,
                "DMG revision",
                &mut self.ui_config.dmg_revision,
                &[(0, "0"), (1, "A"), (2, "B"), (3, "C")],
            );
            choice(
                ui,
                "CGB revision",
                &mut self.ui_config.cgb_revision,
                &[(0, "0"), (1, "A"), (2, "B"), (3, "C"), (4, "D"), (5, "E")],
            );
        });
        if before
            != (
                self.emulation_mode,
                self.ui_config.dmg_revision,
                self.ui_config.cgb_revision,
            )
        {
            self.persist_runtime_settings();
        }
        if self.emulation_mode == CgbInitialSgbBorder {
            ui.weak("Static border only. SGB multiplayer is unavailable.");
        } else if self.emulation_mode == ForceCgbSgb {
            ui.weak("SGB audio and uploaded SNES programs are unsupported.");
        }
        ui.separator();
        ui.strong("Boot ROMs");
        let before = self.ui_config.boot_fallback;
        columns.grid("boot_default").show(ui, |ui| {
            choice(
                ui,
                "Empty slots",
                &mut self.ui_config.boot_fallback,
                &[
                    (BootFallback::BuiltIn, "Built-in vibeEmu ROM"),
                    (BootFallback::Skip, "Skip boot"),
                ],
            );
        });
        if self.ui_config.boot_fallback != before {
            self.save_ui_config();
        }
        let empty_slot = match self.ui_config.boot_fallback {
            BootFallback::BuiltIn => "Built-in",
            BootFallback::Skip => "Skip boot",
        };
        if self.boot != BootOverrides::default() {
            ui.horizontal_wrapped(|ui| {
                ui.label(if self.boot.skip {
                    "Skipping boot for this session."
                } else {
                    "Command-line boot ROM overrides are active."
                });
                if ui.button("Use saved settings").clicked() {
                    self.boot = BootOverrides::default();
                }
            });
        }
        // Keep file pickers on the same axis as the dropdowns. On a phone-sized
        // window shorten only the slot column so the actions stay in view.
        let room = desktop::room_before_buttons(ui, &["Browse…", "Clear"]);
        let short = ui_config::BOOT_MODELS
            .iter()
            .map(|(label, _)| desktop::field_width(ui, label))
            .fold(0.0, f32::max);
        let column = columns
            .field_offset()
            .min(room - 94.0)
            .max(short + ui.spacing().item_spacing.x);
        let field_width = (room - column).max(32.0);
        let mut errors = Vec::new();
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            for (index, (label, model)) in ui_config::BOOT_MODELS.into_iter().enumerate() {
                desktop::labeled_column(
                    ui,
                    label,
                    column - ui.spacing().item_spacing.x,
                    ui.available_width() - column,
                    |ui| {
                        let input = &mut self.bootrom_paths[index];
                        let mut changed = ui
                            .add_sized(
                                [field_width, 22.0],
                                crate::desktop::entry(input)
                                    .hint_text(empty_slot)
                                    .desired_width(field_width),
                            )
                            .changed();
                        if ui.button("Browse…").clicked()
                            && let Some(path) = FileDialog::new().pick_file()
                        {
                            *input = path.to_string_lossy().into_owned();
                            changed = true;
                        }
                        if ui
                            .add_enabled(!input.is_empty(), egui::Button::new("Clear"))
                            .clicked()
                        {
                            input.clear();
                            changed = true;
                        }
                        if let Some(path) = Self::optional_path_from_input(input) {
                            let validation = std::fs::metadata(&path)
                                .map_err(|e| e.to_string())
                                .and_then(|meta| {
                                    let size = meta.len();
                                    if (model.is_cgb() && matches!(size, 0x800 | 0x900))
                                        || (!model.is_cgb() && size == 0x100)
                                    {
                                        Ok(())
                                    } else {
                                        Err(format!(
                                            "Unexpected boot ROM size ({})",
                                            desktop::count(size, "byte", "bytes")
                                        ))
                                    }
                                });
                            if let Err(e) = validation {
                                errors.push(format!("{label} — {e}"));
                            }
                        }
                        if changed {
                            self.persist_bootrom_paths();
                        }
                    },
                );
            }
        });
        for error in errors {
            crate::desktop::error(ui, error);
        }
        if self.current_rom_path.is_some() && self.load_config() != self.active_load_config {
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(
                        self.loading.is_none() && self.states.pending.is_none(),
                        egui::Button::new("Apply and reload ROM"),
                    )
                    .clicked()
                {
                    self.pending_rom_load = self.current_rom_path.clone();
                }
                if ui.button("Discard changes").clicked() {
                    let active = self.active_load_config.clone();
                    self.emulation_mode = active.emulation_mode;
                    self.dmg_neutral = active.dmg_neutral;
                    self.boot = active.boot;
                    self.ui_config.boot_fallback = active.boot_fallback;
                    self.ui_config.dmg_revision = active.dmg_revision;
                    self.ui_config.cgb_revision = active.cgb_revision;
                    self.bootrom_paths = active.bootrom_paths.each_ref().map(|p| {
                        p.as_ref()
                            .map(|p| p.to_string_lossy().into_owned())
                            .unwrap_or_default()
                    });
                    self.persist_bootrom_paths();
                    self.persist_runtime_settings();
                }
            });
        }
    }

    /// A settings window should remain draggable even if the worker is
    /// busy. Keep the last sample during a frame, including after a restore.
    pub(super) fn settings_sample(&mut self) -> Console {
        if let Ok(gb) = self.gb.try_lock() {
            self.console = Console::from_machine(&gb);
        }
        self.console
    }

    fn set_monochrome_palette(&mut self, palette: Option<[u32; 4]>) {
        self.ui_config.dmg_palette = palette;
        let colors = palette.unwrap_or(if self.dmg_neutral { GREYSCALE } else { CLASSIC });
        if let Ok(mut gb) = self.gb.lock() {
            gb.set_dmg_palette(colors);
            self.console.dmg_palette = colors;
        }
    }

    fn draw_video_settings(&mut self, ui: &mut egui::Ui) {
        ui.strong("Monochrome palette");
        let mut palette = self.settings_sample().dmg_palette;
        let original = palette;
        ui.horizontal_wrapped(|ui| {
            for (name, colors) in PRESETS {
                if ui.button(name).clicked() {
                    palette = colors;
                }
            }
            if ui
                .button("Interpolate")
                .on_hover_text("Blend the two middle shades from the lightest and darkest colors")
                .clicked()
            {
                palette = interpolate(palette[0], palette[3]);
            }
        });
        ui.horizontal(|ui| {
            for color in &mut palette {
                let mut rgb = [(*color >> 16) as u8, (*color >> 8) as u8, *color as u8];
                if ui.color_edit_button_srgb(&mut rgb).changed() {
                    *color =
                        (u32::from(rgb[0]) << 16) | (u32::from(rgb[1]) << 8) | u32::from(rgb[2]);
                }
            }
        });
        if original != palette {
            self.set_monochrome_palette(Some(palette));
            self.save_ui_config();
        }
        ui.separator();
        ui.strong("Display filter");
        let filter = &mut self.ui_config.video_filter;
        let previous = (*filter, self.ui_config.cgb_colors);
        properties("filters").show(ui, |ui| {
            use AxisFilter::{Linear, Nearest};
            let mut sampling = (filter.horizontal, filter.vertical);
            choice(
                ui,
                "Sampling",
                &mut sampling,
                &[
                    ((Nearest, Nearest), "Nearest neighbor"),
                    ((Linear, Nearest), "Horizontal blur"),
                    ((Nearest, Linear), "Vertical blur"),
                    ((Linear, Linear), "Bilinear"),
                ],
            );
            (filter.horizontal, filter.vertical) = sampling;
            choice(
                ui,
                "Screen effect",
                &mut filter.effect,
                &[
                    (DisplayEffect::None, "None"),
                    (DisplayEffect::Scanlines, "Scanlines"),
                    (DisplayEffect::LcdGrid, "LCD grid"),
                ],
            );
            choice(
                ui,
                "CGB colors",
                &mut self.ui_config.cgb_colors,
                &[
                    (CgbColors::Unfiltered, "Unfiltered"),
                    (CgbColors::Lcd, "Game Boy Color LCD"),
                    (CgbColors::DmgPalette, "DMG palette"),
                ],
            );
        });
        ui.separator();
        let border = ui.checkbox(&mut self.ui_config.show_sgb_border, "Show SGB border");
        if border.changed() || (*filter, self.ui_config.cgb_colors) != previous {
            self.save_ui_config();
            ui.ctx().request_repaint_of(egui::ViewportId::ROOT);
        }
    }
}
