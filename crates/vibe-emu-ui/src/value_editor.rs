//! Shared validated editor for machine values and breakpoint conditions.
use super::*;
use crate::ui::condition::Condition;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Target {
    Register(RegisterId),
    Byte(u16),
}

impl Target {
    fn title(self) -> String {
        match self {
            Self::Register(reg) => format!("Edit {reg:?}"),
            Self::Byte(address) => format!("Edit byte at ${address:04X}"),
        }
    }
    fn hint(self) -> Option<&'static str> {
        match self {
            Self::Register(RegisterId::AF) => Some("The low four flag bits are always zero."),
            Self::Byte(..=0x7fff) => Some("ROM changes last until you reload the game."),
            Self::Byte(0xa000..=0xbfff) => Some("This can change the in-game save."),
            Self::Byte(0xff00..=0xff7f | 0xffff) => {
                Some("Writing to this register can trigger hardware actions.")
            }
            _ => None,
        }
    }
    fn parse(self, text: &str) -> Option<u16> {
        match self {
            Self::Register(_) => ui::address::hex_word(text),
            Self::Byte(_) => ui::address::hex_byte(text).map(u16::from),
        }
    }
}

enum Field {
    Value(Target),
    Breakpoint(BreakpointSpec),
}

enum Change {
    Value(Target, u16),
    Condition(BreakpointSpec, Option<Condition>),
}

impl Field {
    fn title(&self, debugger: &DebuggerState) -> String {
        match *self {
            Self::Value(target) => target.title(),
            Self::Breakpoint(bp) => format!("Breakpoint at {}", debugger.breakpoint_label(bp)),
        }
    }

    fn read(&self, text: &str) -> Result<Change, &'static str> {
        match *self {
            Self::Value(target) => {
                target
                    .parse(text)
                    .map(|v| Change::Value(target, v))
                    .ok_or(match target {
                        Target::Register(_) => "Enter a hex value in the range 0000–FFFF.",
                        Target::Byte(_) => "Enter a hex value in the range 00–FF.",
                    })
            }
            Self::Breakpoint(bp) => {
                let condition = if text.trim().is_empty() {
                    None
                } else {
                    Some(Condition::parse(text)?)
                };
                Ok(Change::Condition(bp, condition))
            }
        }
    }

    fn input(&self, ui: &mut egui::Ui, text: &mut String, syntax: &mut bool) -> egui::Response {
        let edit = desktop::entry(text).font(egui::TextStyle::Monospace);
        match self {
            Self::Value(_) => {
                ui.horizontal(|ui| {
                    ui.label("Hex value");
                    ui.add(edit.desired_width(86.0))
                })
                .inner
            }
            Self::Breakpoint(_) => {
                ui.horizontal(|ui| {
                    ui.label("Break if");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .link(if *syntax {
                                "Hide syntax"
                            } else {
                                "Condition syntax"
                            })
                            .clicked()
                        {
                            *syntax = !*syntax;
                        }
                    });
                });
                ui.add(
                    edit.desired_width(ui.available_width())
                        .hint_text("Break on every visit"),
                )
            }
        }
    }
}

pub(super) struct Editor {
    field: Field,
    text: String,
    owner: egui::ViewportId,
    focus: bool,
    syntax: bool,
    error: Option<String>,
}

impl Editor {
    pub fn new(ctx: &egui::Context, target: Target, value: u16) -> Self {
        let text = match target {
            Target::Register(_) => format!("{value:04X}"),
            Target::Byte(_) => format!("{value:02X}"),
        };
        Self::open(ctx, Field::Value(target), text)
    }

    fn open(ctx: &egui::Context, field: Field, text: String) -> Self {
        Self {
            field,
            text,
            owner: desktop::window::active(ctx),
            focus: true,
            syntax: false,
            error: None,
        }
    }

    pub fn belongs_to(&self, ctx: &egui::Context) -> bool {
        ctx.viewport_id() == self.owner
    }

    pub fn owner_exists(&self, ctx: &egui::Context) -> bool {
        self.owner == egui::ViewportId::ROOT
            || ctx.input(|i| i.raw.viewports.contains_key(&self.owner))
    }

    fn prompt(
        &mut self,
        ctx: &egui::Context,
        debugger: &DebuggerState,
    ) -> Option<Result<Change, ()>> {
        let modal = desktop::modal(ctx, egui::Id::unique("edit_machine_value")).show(ctx, |ui| {
            let width = if self.syntax { 406.0 } else { 304.0 };
            ui.set_width((ctx.content_rect().width() - 36.0).clamp(188.0, width));
            ui.add(
                egui::Label::new(egui::RichText::new(self.field.title(debugger)).strong())
                    .truncate(),
            );
            ui.add_space(2.0);
            let response = self.field.input(ui, &mut self.text, &mut self.syntax);
            if std::mem::take(&mut self.focus) {
                desktop::focus_and_select(&response, &self.text);
            }
            if response.changed() {
                self.error = None;
            }
            let parsed = self.field.read(&self.text);
            let enter = desktop::submitted(&response);
            let warning = self
                .error
                .as_deref()
                .or_else(|| parsed.as_ref().err().copied());
            if let Some(error) = warning {
                ui.colored_label(ui.visuals().error_fg_color, error);
                if enter {
                    response.request_focus();
                }
            } else if let Field::Value(target) = self.field
                && let Some(hint) = target.hint()
            {
                ui.weak(hint);
            }
            if self.syntax {
                help::guide_topic(
                    ui,
                    help::CONDITION_SYNTAX,
                    (ctx.content_rect().height() - 218.0).clamp(42.0, 290.0),
                );
            }
            match desktop::actions(ui, "Apply", parsed.is_ok(), "Cancel") {
                Some(false) => Some(Err(())),
                Some(true) => parsed.ok().map(Ok),
                None if enter => parsed.ok().map(Ok),
                None => None,
            }
        });
        if !modal.should_close() {
            return modal.inner;
        }
        if std::mem::take(&mut self.syntax) {
            self.focus = true;
            None
        } else {
            Some(Err(()))
        }
    }
}

impl VibeEmuApp {
    pub(super) fn edit_breakpoint(&mut self, ctx: &egui::Context, bp: BreakpointSpec) {
        let text = self
            .debugger_state
            .condition(&bp)
            .unwrap_or_default()
            .to_owned();
        self.value_editor = Some(Editor::open(ctx, Field::Breakpoint(bp), text));
    }

    pub(super) fn draw_value_editor(&mut self, ctx: &egui::Context) {
        let Some(editor) = self.value_editor.as_mut() else {
            return;
        };
        if self.loading.is_some() || (!self.paused && matches!(editor.field, Field::Value(_))) {
            self.value_editor = None;
            return;
        }
        if !editor.belongs_to(ctx) {
            return;
        }
        match editor.prompt(ctx, &self.debugger_state) {
            None => return,
            Some(Err(())) => {}
            Some(Ok(Change::Condition(bp, condition))) => {
                self.debugger_state.set_condition(bp, condition)
            }
            Some(Ok(Change::Value(target, value))) => {
                if let Err(message) = self.apply_edit(ctx, target, value) {
                    if let Some(editor) = self.value_editor.as_mut() {
                        editor.error = Some(message);
                        editor.focus = true;
                    }
                    return;
                }
            }
        }
        self.value_editor = None;
    }

    pub(super) fn apply_edit(
        &mut self,
        ctx: &egui::Context,
        target: Target,
        value: u16,
    ) -> Result<(), String> {
        if self.loading.is_some() {
            return Err("Finish switching games before editing.".into());
        }
        if !self.paused {
            return Err("Pause before editing.".into());
        }
        let mut gb = self
            .gb
            .lock()
            .map_err(|_| "Could not access the emulator.")?;
        match target {
            Target::Byte(address) => gb
                .edit()
                .write(
                    address,
                    u8::try_from(value).map_err(|_| "Expected one byte.")?,
                )
                .map_err(|e| e.to_string())?,
            Target::Register(RegisterId::PC) => {
                gb.edit().jump(value);
                self.debugger_state.repositioned();
            }
            Target::Register(reg) => gb.edit().set_register(reg, value),
        }
        self.debugger_snapshot = Some(Arc::new(UiSnapshot::from_gb(&gb, true)));
        ctx.request_repaint();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edit_hints_appear_only_for_targets_with_special_behavior() {
        assert_eq!(Target::Register(RegisterId::PC).hint(), None);
        assert!(Target::Register(RegisterId::AF).hint().is_some());
        for addr in [0x8000, 0x9fff, 0xc000, 0xfe00, 0xff80, 0xfffe] {
            assert_eq!(Target::Byte(addr).hint(), None);
        }
        for addr in [0, 0x7fff, 0xa000, 0xbfff, 0xff00, 0xff7f, 0xffff] {
            assert!(Target::Byte(addr).hint().is_some());
        }
    }

    #[test]
    fn byte_and_word_edits_validate_width_and_use_the_same_prefixes() {
        for text in ["FF", "$ff", "0xFF", " ff "] {
            assert_eq!(Target::Byte(0xc000).parse(text), Some(255));
            assert_eq!(Target::Register(RegisterId::PC).parse(text), Some(255));
        }
        assert_eq!(Target::Byte(0).parse("100"), None);
        assert_eq!(Target::Register(RegisterId::PC).parse("100"), Some(256));
        for bad in ["-1", "", "10000", "GG"] {
            assert_eq!(Target::Register(RegisterId::PC).parse(bad), None);
        }
    }
}
