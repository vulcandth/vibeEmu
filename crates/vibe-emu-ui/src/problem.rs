//! User-facing failures and the relevant recovery action, shared by all
//! entry points (menu, shortcut, file drop and command line).
use super::*;

#[derive(Debug)]
pub(super) enum Problem {
    Rom(String),
    System(String),
    Screenshot(String),
    Battery { detail: String, change: rom::Change },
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
            Self::Battery { .. } => "Could not write the in-game save",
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
        let mut save_copy = false;
        let mut discard = false;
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
            if let Problem::Battery { change, .. } = problem {
                // Keep the destructive action apart from all recovery buttons.
                ui.horizontal(|ui| {
                    let label = match change {
                        rom::Change::Quit => "Quit without saving",
                        _ => "Close without saving",
                    };
                    discard = ui.add(desktop::dialog_button(label)).clicked();
                    save_copy = desktop::trailing_button(ui, "Save As…");
                });
                desktop::actions(ui, "Retry", true, "Cancel")
            } else if let Problem::ConfirmImport { restore, .. } = problem {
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
            } else if settings.is_some() {
                desktop::actions(ui, "Settings…", true, "Close")
            } else {
                desktop::trailing_button(ui, "Close").then_some(false)
            }
        });
        if save_copy {
            let result = self.export_copy();
            self.finish_alternate_save(ctx, result);
            return;
        }
        if (discard || response.inner == Some(true)) && matches!(problem, Problem::Battery { .. }) {
            if let Some(Problem::Battery { change, .. }) = self.problem.take() {
                if discard {
                    self.complete_change(change, ctx);
                } else {
                    self.begin_rom_change(change);
                }
            }
            return;
        }
        if response.inner == Some(true) {
            if let Problem::ConfirmImport { path, .. } = problem {
                self.begin_rom_change(rom::Change::Import(path.clone()));
            } else if let Some(tab) = settings {
                self.open_settings(ctx, tab);
            }
        }
        if response.should_close() || response.inner.is_some() {
            self.problem = None;
        }
    }

    // Keep the pending operation with the dialog. Canceling the picker or
    // choosing another unwritable destination must never close the game.
    pub(super) fn finish_alternate_save(
        &mut self,
        ctx: &egui::Context,
        result: std::io::Result<bool>,
    ) {
        let Some(Problem::Battery { detail, .. }) = self.problem.as_mut() else {
            return;
        };
        match result {
            Ok(false) => (),
            Err(error) => *detail = error.to_string(),
            Ok(true) => {
                if let Some(Problem::Battery { change, .. }) = self.problem.take() {
                    self.complete_change(change, ctx);
                }
            }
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
