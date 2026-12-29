//! Shared validated editor for machine values and breakpoint conditions.
use super::*;
use crate::ui::condition::Condition;

#[derive(Clone, Copy)]
enum Field {
    Register(RegisterId),
    Memory(u16),
    Breakpoint(BreakpointSpec),
}

pub(super) enum Edit {
    Register(RegisterId, u16),
    Memory {
        range: std::ops::RangeInclusive<u16>,
        bytes: Vec<u8>,
    },
}

impl Edit {
    fn hint(&self) -> Option<&'static str> {
        match self {
            Self::Register(RegisterId::AF, _) => Some("The low four flag bits are always zero."),
            Self::Register(..) => None,
            Self::Memory { range, .. } => {
                let (&address, &last) = (range.start(), range.end());
                if address <= 0xbfff && last >= 0xa000 {
                    Some("This can change the in-game save.")
                } else if (address <= 0xff7f && last >= 0xff00) || last == 0xffff {
                    Some("Writes to I/O registers can trigger hardware actions.")
                } else if address <= 0x7fff {
                    Some("ROM changes last until you reload the game.")
                } else {
                    None
                }
            }
        }
    }
}

enum Change {
    Value(Edit),
    Condition(BreakpointSpec, Option<Condition>),
}

impl Field {
    fn title(self, debugger: &DebuggerState) -> String {
        match self {
            Self::Register(reg) => format!("Edit {reg:?}"),
            Self::Memory(address) => format!("Edit bytes at ${address:04X}"),
            Self::Breakpoint(bp) => format!("Breakpoint at {}", debugger.breakpoint_label(bp)),
        }
    }

    fn read(self, text: &str) -> Result<Change, &'static str> {
        match self {
            Self::Register(reg) => ui::address::hex_word(text)
                .map(|v| Change::Value(Edit::Register(reg, v)))
                .ok_or("Enter a hex value in the range 0000–FFFF."),
            Self::Memory(address) => {
                let bytes =
                    ui::address::hex_bytes(text).ok_or("Enter hex bytes such as 3E 2A C9.")?;
                if bytes.len() > usize::from(u16::MAX - address) + 1 {
                    return Err("The edit extends past $FFFF.");
                }
                let last = address + (bytes.len() - 1) as u16;
                Ok(Change::Value(Edit::Memory {
                    range: address..=last,
                    bytes,
                }))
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

    fn input(self, ui: &mut egui::Ui, text: &mut String, syntax: &mut bool) -> egui::Response {
        let edit = desktop::entry(text).font(egui::TextStyle::Monospace);
        match self {
            Self::Register(_) => {
                ui.horizontal(|ui| {
                    desktop::field_label(ui, "Hex value");
                    ui.add(edit.desired_width(86.0))
                })
                .inner
            }
            Self::Memory(_) => {
                ui.label("Hex bytes");
                ui.add(
                    edit.desired_width(ui.available_width())
                        .hint_text("3E 2A C9"),
                )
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
    pub fn register(ctx: &egui::Context, reg: RegisterId, value: u16) -> Self {
        Self::open(ctx, Field::Register(reg), format!("{value:04X}"))
    }

    pub fn memory(ctx: &egui::Context, start: u16, bytes: &[u8]) -> Self {
        Self::open(ctx, Field::Memory(start), ui::disasm::format_bytes(bytes))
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
            let width = if self.syntax || matches!(self.field, Field::Memory(_)) {
                406.0
            } else {
                304.0
            };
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
                crate::desktop::error(ui, error);
                if enter {
                    response.request_focus();
                }
            } else if let Ok(Change::Value(edit)) = &parsed {
                if let Edit::Memory { range, bytes } = edit
                    && bytes.len() > 1
                {
                    ui.monospace(format!(
                        "${:04X}–${:04X}  ·  {} bytes",
                        range.start(),
                        range.end(),
                        bytes.len()
                    ));
                }
                if let Some(hint) = edit.hint() {
                    ui.weak(hint);
                }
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
        if self.loading.is_some() || (!self.paused && !matches!(editor.field, Field::Breakpoint(_)))
        {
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
            Some(Ok(Change::Value(edit))) => {
                if let Err(message) = self.apply_edit(ctx, edit) {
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

    pub(super) fn apply_edit(&mut self, ctx: &egui::Context, edit: Edit) -> Result<(), String> {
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
        let mut written = None;
        match edit {
            Edit::Memory { range, bytes } => {
                gb.edit()
                    .write_bytes(*range.start(), &bytes)
                    .map_err(|e| e.to_string())?;
                written = Some(range);
            }
            Edit::Register(RegisterId::PC, value) => {
                gb.edit().jump(value);
                self.debugger_state.repositioned();
            }
            Edit::Register(reg, value) => gb.edit().set_register(reg, value),
        }
        self.debugger_snapshot = Some(Arc::new(UiSnapshot::from_gb(&gb, true)));
        drop(gb);
        if let Some(range) = written {
            self.select_memory_range(range);
        }
        ctx.request_repaint();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edit_hints_consider_the_entire_range() {
        assert_eq!(Edit::Register(RegisterId::PC, 0).hint(), None);
        assert!(Edit::Register(RegisterId::AF, 0).hint().is_some());
        for addr in [0x8000, 0x9fff, 0xc000, 0xfe00, 0xff80, 0xfffe] {
            let Change::Value(edit) = Field::Memory(addr).read("fe").unwrap() else {
                panic!()
            };
            assert_eq!(edit.hint(), None);
        }
        for addr in [0, 0x7fff, 0x9fff, 0xa000, 0xbfff, 0xff00, 0xff7f, 0xfffe] {
            let Change::Value(edit) = Field::Memory(addr).read("00 01").unwrap() else {
                panic!()
            };
            assert!(edit.hint().is_some());
        }
    }

    #[test]
    fn byte_sequences_never_wrap_and_registers_keep_their_single_word_format() {
        for text in ["FF", "$ff", "0xFF", " ff "] {
            assert!(
                matches!(Field::Memory(0xc000).read(text), Ok(Change::Value(Edit::Memory {bytes, ..})) if bytes == [255])
            );
            assert!(matches!(
                Field::Register(RegisterId::PC).read(text),
                Ok(Change::Value(Edit::Register(_, 255)))
            ));
        }
        assert!(Field::Memory(0xffff).read("00").is_ok());
        assert!(Field::Memory(0xffff).read("12 34").is_err());
        assert!(Field::Memory(0xfffe).read("1234").is_ok());
        assert!(Field::Memory(0).read("100").is_err());
        assert!(matches!(
            Field::Register(RegisterId::PC).read("100"),
            Ok(Change::Value(Edit::Register(_, 256)))
        ));
        for bad in ["-1", "", "10000", "GG", "12 34"] {
            assert!(Field::Register(RegisterId::PC).read(bad).is_err());
        }
    }
}
