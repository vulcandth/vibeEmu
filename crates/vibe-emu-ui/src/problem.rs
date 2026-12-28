//! User-facing failures and the relevant recovery action, shared by all
//! entry points (menu, shortcut, file drop and command line).
use super::*;

#[derive(Debug)]
pub(super) enum Problem {
    Rom(String),
    System(String),
    Screenshot(String),
    Battery { detail: String, quitting: bool },
    SaveFile(String),
    ConfirmImport { path: PathBuf, restore: bool },
    Controls(String),
    Layout(String),
    Edit(String),
}

impl Problem {
    fn title(&self) -> &'static str {
        match self {
            Self::Rom(_) => "Could not open the ROM",
            Self::System(_) => "Could not start the emulator",
            Self::Screenshot(_) => "Could not save the screenshot",
            Self::Battery { .. } => "Could not save game progress",
            Self::SaveFile(_) => "Could not transfer the in-game save",
            Self::ConfirmImport { restore: true, .. } => "Restore previous save?",
            Self::ConfirmImport { .. } => "Import in-game save?",
            Self::Controls(_) => "Could not save the key bindings",
            Self::Layout(_) => "Could not save the workspace layout",
            Self::Edit(_) => "Could not apply the edit",
        }
    }

    pub fn detail(&self) -> &str {
        match self {
            Self::ConfirmImport { .. } => {
                "The game will restart. Your current in-game save will be kept as a backup."
            }
            Self::SaveFile(s)
            | Self::Rom(s)
            | Self::System(s)
            | Self::Screenshot(s)
            | Self::Controls(s)
            | Self::Layout(s)
            | Self::Edit(s)
            | Self::Battery { detail: s, .. } => s,
        }
    }

    fn settings(&self) -> Option<OptionsTab> {
        match self {
            Self::System(_) => Some(OptionsTab::System),
            Self::Screenshot(_) => Some(OptionsTab::Capture),
            _ => None,
        }
    }

    fn owner(&self, settings_open: bool) -> egui::ViewportId {
        if settings_open && matches!(self, Self::Controls(_) | Self::System(_)) {
            *VIEWPORT_OPTIONS
        } else {
            egui::ViewportId::ROOT
        }
    }
}

impl VibeEmuApp {
    pub(super) fn draw_problem(&mut self, ctx: &egui::Context) {
        let Some(problem) = self.problem.as_ref() else {
            return;
        };
        if ctx.viewport_id() != problem.owner(self.show_options) {
            return;
        }
        let settings = problem
            .settings()
            .filter(|tab| !self.show_options || *tab != self.options_tab);
        let quitting = matches!(problem, Problem::Battery { quitting: true, .. });
        let mut save_copy = false;
        let response = desktop::modal(ctx, egui::Id::unique("operation_error")).show(ctx, |ui| {
            ui.set_width((ctx.content_rect().width() - 36.0).clamp(196.0, 420.0));
            ui.heading(problem.title());
            let extra = if matches!(problem, Problem::Battery { .. }) {
                132.0
            } else {
                94.0
            };
            egui::ScrollArea::vertical()
                .max_height((ctx.content_rect().height() - extra).max(32.0))
                .show(ui, |ui| {
                    if let Problem::ConfirmImport {
                        path,
                        restore: false,
                    } = problem
                    {
                        ui.label(path.file_name().unwrap_or_default().to_string_lossy());
                    }
                    ui.add(egui::Label::new(problem.detail()).selectable(true));
                });
            if matches!(problem, Problem::Battery { .. }) {
                save_copy = ui
                    .button(if quitting {
                        "Save a copy and quit…"
                    } else {
                        "Save a copy…"
                    })
                    .clicked();
            }
            if let Problem::ConfirmImport { restore, .. } = problem {
                desktop::actions(
                    ui,
                    if *restore {
                        "Restore and restart"
                    } else {
                        "Import and restart"
                    },
                    true,
                    "Cancel",
                )
            } else if quitting {
                desktop::actions(ui, "Quit without saving", true, "Cancel")
            } else if settings.is_some() {
                desktop::actions(ui, "Settings…", true, "Close")
            } else {
                desktop::dismiss_button(ui, "Close").then_some(false)
            }
        });
        if save_copy {
            match self.export_copy() {
                Ok(false) => (),
                Ok(true) => {
                    self.problem = None;
                    if let Some(change) = self.battery.retry.take() {
                        self.complete_change(change, ctx);
                    }
                }
                Err(e) => {
                    self.problem = Some(Problem::Battery {
                        detail: e.to_string(),
                        quitting,
                    })
                }
            }
            return;
        }
        if response.inner == Some(true) {
            if let Problem::ConfirmImport { path, .. } = problem {
                self.begin_rom_change(rom::Change::Import(path.clone()));
            } else if quitting {
                self.confirm_quit(ctx);
            } else if let Some(tab) = settings {
                self.open_settings(ctx, tab);
            }
        }
        if response.should_close() || response.inner.is_some() {
            self.problem = None;
            self.battery.retry = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recovery_actions_match_the_failed_operation() {
        assert_eq!(
            Problem::Screenshot(String::new()).settings(),
            Some(OptionsTab::Capture)
        );
        assert_eq!(
            Problem::System(String::new()).settings(),
            Some(OptionsTab::System)
        );
        assert_eq!(Problem::Rom(String::new()).settings(), None);
        let controls = Problem::Controls(String::new());
        assert_eq!(controls.owner(true), *VIEWPORT_OPTIONS);
        assert_eq!(controls.owner(false), egui::ViewportId::ROOT);
    }
}
