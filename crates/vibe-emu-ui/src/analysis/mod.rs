//! Two coordinated views of one recording. A report is handed to the UI only
//! after the observer is removed. Drawing or sorting never locks the emulator.
mod events;
mod profile;

use super::*;
use crate::ui::address::{address_label, address_range};
use develop_layout::Panel;
use recorder::{Plan, Report};
use std::io::Write;
use std::{ops::RangeInclusive, sync::atomic::AtomicUsize};

// The recording and frame controls share the same narrow pane. Wrapping
// either row takes a line of height away from the chart.
fn tight_toolbar(ui: &egui::Ui) -> bool {
    desktop::width_in_ems(ui, ui.available_width()) < 26.0
}

struct Pending {
    progress: Arc<AtomicUsize>,
    reply: mpsc::Receiver<Report>,
    stopping: bool,
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum EventMode {
    #[default]
    Live,
    Frozen,
    Recording,
}

pub(super) struct Analysis {
    mode: EventMode,
    feed: Option<recorder::Live>,
    recent: Report,
    viewer_drawn: bool,
    pending: Option<Pending>,
    report: Option<Report>,
    frames: [usize; 2],
    pause_after: bool,
    watch: String,
    events: events::Viewer,
    profile: profile::Viewer,
    feedback: Option<Feedback>,
}

impl Default for Analysis {
    fn default() -> Self {
        Self {
            mode: Default::default(),
            feed: None,
            recent: Default::default(),
            viewer_drawn: false,
            pending: None,
            report: None,
            frames: [1, 60],
            pause_after: true,
            watch: String::new(),
            events: Default::default(),
            profile: Default::default(),
            feedback: None,
        }
    }
}

enum Feedback {
    Error(String),
    Export {
        events: bool,
        file: desktop::paths::SavedFile,
    },
}

enum Intent {
    Start(Plan),
    Stop,
    Code(BreakpointSpec),
    Memory(u16),
    Watch(u16, bool),
    Break(BreakpointSpec),
    Condition(BreakpointSpec),
}

fn format_address(point: BreakpointSpec) -> String {
    format!("{:02X}:{:04X}", point.bank, point.addr)
}

fn address_menu(
    ui: &mut egui::Ui,
    point: BreakpointSpec,
    debugger: &DebuggerState,
    intent: &mut Option<Intent>,
) {
    if ui.button("Go to Disassembly").clicked() {
        *intent = Some(Intent::Code(point));
    }
    let action = if debugger.has_breakpoint(&point) == Some(true) {
        "Disable Breakpoint"
    } else {
        "Set Breakpoint"
    };
    if ui.button(action).clicked() {
        *intent = Some(Intent::Break(point));
    }
    if ui
        .button(crate::shortcuts::debug_label(crate::Action::EditBreakpoint))
        .clicked()
    {
        *intent = Some(Intent::Condition(point));
    }
    if ui.button("Copy Address").clicked() {
        ui.ctx().copy_text(format_address(point));
    }
}

fn duration(frames: usize) -> String {
    if frames == 0 {
        "Until stopped".into()
    } else {
        frame_count(frames)
    }
}

fn frame_count(frames: usize) -> String {
    crate::desktop::count(frames, "frame", "frames")
}

fn recorded(report: &Report) -> String {
    let partial = report.traces.back().is_some_and(|trace| !trace.reached_end);
    match (report.frames, partial) {
        (0, true) => "Partial frame".into(),
        (0, false) => "No time recorded".into(),
        (count, true) => format!("Recorded {} + partial", frame_count(count)),
        (count, false) => format!("Recorded {}", frame_count(count)),
    }
}

impl Analysis {
    /// Describe the data on screen, independently of either tool's
    /// duration selector, which sets up the next recording.
    pub(super) fn capture_status(&self) -> String {
        self.report.as_ref().map(recorded).unwrap_or_default()
    }

    pub(super) fn latest_trace(&self) -> Option<&recorder::Trace> {
        match self.mode {
            EventMode::Recording => self.report.as_ref()?,
            _ => &self.recent,
        }
        .traces
        .back()
    }

    /// Only offer a link for the actual paused boundary. A frozen view
    /// or an older recording can contain a previous hit of the same rule.
    pub(super) fn has_stop(&self, dot: u64, id: u32) -> bool {
        self.latest_trace()
            .and_then(|trace| trace.events.last())
            .is_some_and(|e| {
                e.dot == dot
                    && matches!(e.access, recorder::Access::Break { id: saved, .. } if saved == id)
            })
    }

    pub(super) fn reveal_stop(&mut self) {
        let report = if self.mode == EventMode::Recording {
            let Some(data) = &self.report else { return };
            data
        } else {
            self.mode = EventMode::Frozen;
            &self.recent
        };
        if let Some(trace) = report.traces.back() {
            self.events.reveal_stop(report.traces.len() - 1, trace);
        }
    }

    pub(super) fn filter_audio_writes(&mut self, range: RangeInclusive<u16>) {
        self.events.filter_audio_writes(range);
    }

    pub(super) fn time_from(&mut self, point: BreakpointSpec) {
        self.profile.time_from(point);
    }

    /// Only request observation on frames where the viewer was actually
    /// drawn. Hidden dock tabs and ordinary Play keep the normal fast path.
    pub fn sync_live(&mut self, tx: &mpsc::Sender<EmuCommand>) {
        let visible = std::mem::take(&mut self.viewer_drawn);
        let active = visible && self.mode == EventMode::Live && !self.recording();
        if self.feed.is_some() != active {
            self.feed = active.then(recorder::Live::default);
            let _ = tx.send(EmuCommand::LiveEvents(self.feed.clone()));
        }
    }

    pub(super) fn step(&self, gb: &mut GameBoy) -> vibe_emu_core::gameboy::StepResult {
        if let Some(feed) = &self.feed
            && self.mode == EventMode::Live
            && !self.recording()
        {
            return feed.step(gb);
        }
        debug_run::step_instruction(gb, GameBoy::step)
    }

    pub fn recording(&self) -> bool {
        self.pending.is_some()
    }

    pub fn poll(&mut self, ctx: &egui::Context, debugger: &mut DebuggerState) {
        if let Some(feed) = &self.feed
            && self.mode == EventMode::Live
            && feed.drain(&mut self.recent)
        {
            self.events.advance(&self.recent);
        }
        let Some(pending) = &self.pending else {
            return;
        };
        let report = match pending.reply.try_recv() {
            Ok(report) => report,
            Err(mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(Duration::from_millis(33));
                return;
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                self.pending = None;
                self.feedback = Some(Feedback::Error("Recording interrupted.".into()));
                return;
            }
        };
        self.pending = None;
        let code = report
            .code
            .iter()
            .filter_map(|(point, stats)| {
                let BankMatch::Rom(bank) = point.bank else {
                    return None;
                };
                Some(ui::code_data::ExecutedInstruction {
                    bank,
                    addr: point.addr,
                    len: ui::code_data::sm83_instr_len(stats.bytes[0]),
                })
            })
            .collect::<Vec<_>>();
        debugger.note_executed_instructions(&code);
        // If the machine pauses at the end of a recording, switching back
        // to Live should show that frame until execution advances again.
        self.recent.traces = report.traces.iter().rev().take(2).rev().cloned().collect();
        self.mode = EventMode::Recording;
        self.events.new_report(&report);
        self.profile.new_report();
        self.report = Some(report);
    }

    fn source_switch(&mut self, ui: &mut egui::Ui, compact: bool) {
        let mut live = self.mode == EventMode::Live;
        if ui
            .checkbox(&mut live, "Live")
            .on_hover_text(
                "Follow the latest frame while running. Turn off to hold the displayed frames.",
            )
            .changed()
        {
            self.mode = if live {
                EventMode::Live
            } else {
                EventMode::Frozen
            };
            self.events.new_report(&self.recent);
        }
        if !compact {
            self.show_recording(ui);
        }
        ui.separator();
    }

    fn show_recording(&mut self, ui: &mut egui::Ui) {
        if self.mode != EventMode::Recording
            && let Some(report) = self.report.as_ref()
            && ui.button("Show recording").clicked()
        {
            self.mode = EventMode::Recording;
            self.events.new_report(report);
        }
    }

    fn begin(&mut self, frames: usize, watch: Option<RangeInclusive<u16>>) -> Intent {
        let (tx, rx) = mpsc::channel();
        let progress = Arc::new(AtomicUsize::new(0));
        self.pending = Some(Pending {
            progress: progress.clone(),
            reply: rx,
            stopping: false,
        });
        self.feedback = None;
        Intent::Start(Plan {
            frames,
            options: self.profile.options.clone(),
            pause_after: self.pause_after,
            watch,
            progress,
            reply: tx,
        })
    }

    fn recording_options(&mut self, ui: &mut egui::Ui, events: bool, valid: bool) {
        ui.checkbox(&mut self.pause_after, "Pause at end");
        if !events {
            ui.checkbox(&mut self.profile.options.nest_interrupts,"Nest IRQs")
                .on_hover_text("Include interrupt handlers in the interrupted routine on the next recording. By default they have separate roots.");
        }
        if events || !self.watch.is_empty() {
            ui.separator();
            let text = crate::desktop::entry(&mut self.watch)
                .hint_text("ROM range")
                .desired_width(102.0);
            desktop::labeled(ui, "Include", 102.0, |ui| ui.add(text)).on_hover_text("Also capture ROM reads and instruction fetches in this hex range on the next recording, e.g. 0200-023F.");
            if !valid {
                crate::desktop::error(ui, "Use 0000–7FFF");
            }
        }
    }

    /// Reuse the recording summary area so a successful export never moves
    /// the chart or its active row. Errors remain visible below the controls.
    fn show_export(&self, ui: &mut egui::Ui, events: bool) -> bool {
        if let Some(Feedback::Export {
            events: source,
            file,
        }) = &self.feedback
            && *source == events
            && file.recent(ui.ctx())
            && desktop::fits_inline(ui, "CSV saved")
        {
            file.label(ui, "CSV saved");
            true
        } else {
            false
        }
    }

    fn record_bar(
        &mut self,
        ui: &mut egui::Ui,
        events: bool,
        enabled: bool,
        debugger: &DebuggerState,
    ) -> Option<Intent> {
        let compact = ui.available_width() < 680.0 || ui.available_height() < 190.0;
        desktop::toolbar(ui, tight_toolbar(ui), |ui| {
            if let Some(pending) = &mut self.pending {
                return pending.controls(ui);
            }
            if events {
                self.source_switch(ui, compact);
            }
            let index = usize::from(!events);
            let watch = address_range(&self.watch).filter(|r| *r.end() < 0x8000);
            let valid = self.watch.trim().is_empty() || watch.is_some();
            let choices = [1, 10, 60, 300, 0].map(|n| (n, duration(n)));
            let duration_width = desktop::dropdown_width(ui, &choices, 112.0);
            // Reserve the widest state, including feedback on an invalid
            // range, so changing a choice never moves the Options button.
            let reserve = if compact {
                duration_width
                    + desktop::button_width(ui, &["Options!"], 0.0)
                    + 2.0 * ui.spacing().item_spacing.x
            } else {
                0.0
            };
            let rec = desktop::Icon::Breakpoint.button_before(ui, "Record", reserve);
            let start = ui
                .add_enabled(enabled && valid, rec)
                .on_hover_text("Run and collect events and profile data. Breakpoints still apply.")
                .on_disabled_hover_text(if valid {
                    "Open a ROM to record"
                } else {
                    "Check the ROM range in recording options"
                })
                .clicked();
            desktop::dropdown(
                ui,
                "duration",
                duration_width,
                &mut self.frames[index],
                &choices,
            )
            .on_hover_text("Duration of the next recording");
            let mut controls = |ui: &mut egui::Ui| {
                if compact && events {
                    self.show_recording(ui);
                }
                self.recording_options(ui, events, valid);
                self.report_actions(ui, events, debugger, compact);
            };
            if compact {
                desktop::options(
                    ui,
                    if valid { "Options" } else { "Options!" },
                    224.0,
                    |ui| {
                        egui::ScrollArea::vertical()
                            .auto_shrink([false, true])
                            .show(ui, controls);
                    },
                )
                .on_hover_text("Recording options, results and CSV export");
                if !self.show_export(ui, events) && ui.available_rect_before_wrap().width() > 140.0
                {
                    if events && self.mode == EventMode::Frozen {
                        ui.weak("Frozen");
                    } else if (!events || self.mode == EventMode::Recording)
                        && let Some(report) = &self.report
                    {
                        let text = recorded(report);
                        if desktop::fits_inline(ui, &text) {
                            ui.weak(text);
                        }
                    }
                }
            } else {
                controls(ui);
            }
            start.then(|| self.begin(self.frames[index], watch))
        })
        .inner
    }

    fn report_actions(
        &mut self,
        ui: &mut egui::Ui,
        events: bool,
        debugger: &DebuggerState,
        compact: bool,
    ) {
        let live = events && self.mode != EventMode::Recording;
        if (live && self.recent.traces.is_empty()) || (!live && self.report.is_none()) {
            return;
        }
        ui.separator();
        // Place variable-length feedback after the buttons so they stay
        // under the pointer when the confirmation disappears.
        self.exports(ui, events, debugger, compact);
        if !live
            && ui
                .button("Clear")
                .on_hover_text("Discard the shared recording")
                .clicked()
        {
            self.clear_recording();
            return;
        }
        if !compact && self.show_export(ui, events) {
            return;
        }
        if live {
            if self.mode == EventMode::Frozen {
                ui.label("Frozen");
            }
        } else if let Some(report) = &self.report {
            let summary = format!("{}  ·  {} dots", recorded(report), report.dots);
            let interrupts = if report.nest_interrupts {
                "Nested IRQs"
            } else {
                "Separate IRQs"
            };
            ui.add(egui::Label::new(summary).truncate()).on_hover_text(format!(
                "{interrupts}. Elapsed dots include idle time. A stop can leave a partial frame."
            ));
        }
    }

    fn clear_recording(&mut self) {
        self.report = None;
        self.mode = EventMode::Live;
        self.feedback = None;
        self.events.new_report(&self.recent);
        self.profile.new_report();
    }

    fn exports(
        &mut self,
        ui: &mut egui::Ui,
        events: bool,
        debugger: &DebuggerState,
        compact: bool,
    ) {
        let mut export = None;
        if events {
            let mut choices = |ui: &mut egui::Ui| {
                for (label, visible_only) in
                    [("Visible Events…", true), ("All Retained Frames…", false)]
                {
                    if ui.button(label).clicked() {
                        export = Some(visible_only);
                        ui.close();
                    }
                }
            };
            if compact {
                ui.strong("Export CSV");
                choices(ui);
            } else {
                desktop::menu::menu_button(ui, "Export CSV", choices);
            }
        } else if ui
            .button("Export CSV…")
            .on_hover_text("Save the sorted, filtered profile")
            .clicked()
        {
            export = Some(true);
        }
        if let Some(visible_only) = export {
            self.feedback = match self.export(events, visible_only, debugger) {
                Ok(Some(path)) => Some(Feedback::Export {
                    events,
                    file: desktop::paths::SavedFile::new(path),
                }),
                Ok(None) => None,
                Err(e) => Some(Feedback::Error(format!("Could not export: {e}"))),
            };
        }
    }

    fn export(
        &mut self,
        events: bool,
        visible_only: bool,
        debugger: &DebuggerState,
    ) -> std::io::Result<Option<PathBuf>> {
        let report = if events && self.mode != EventMode::Recording {
            &self.recent
        } else if let Some(report) = &self.report {
            report
        } else {
            return Ok(None);
        };
        let name = if events { "events.csv" } else { "profile.csv" };
        let Some(path) = FileDialog::new()
            .add_filter("CSV", &["csv"])
            .set_file_name(name)
            .save_file()
        else {
            return Ok(None);
        };
        let mut out = BufWriter::new(std::fs::File::create(&path)?);
        if events {
            self.events.export(&mut out, report, visible_only)?;
        } else {
            self.profile.ensure_rows(report, debugger);
            self.profile.export(&mut out, report)?;
        }
        out.flush()?;
        Ok(Some(path))
    }

    fn draw(
        &mut self,
        ui: &mut egui::Ui,
        panel: Panel,
        debugger: &DebuggerState,
        snapshot: &UiSnapshot,
        enabled: bool,
    ) -> Option<Intent> {
        let events = panel == Panel::Events;
        self.viewer_drawn |= events && enabled;
        let mut intent = self.record_bar(ui, events, enabled, debugger);
        if let Some(Feedback::Error(error)) = &self.feedback {
            crate::desktop::error(ui, error);
        }
        if events && self.mode != EventMode::Recording {
            if !self.recent.traces.is_empty() {
                self.events.draw(ui, &self.recent, debugger, &mut intent);
                if self.events.selected() {
                    self.mode = EventMode::Frozen;
                }
            } else if !self.recording() {
                ui.separator();
                ui.weak("Waiting for a frame…");
            }
        } else if events {
            if let Some(report) = &self.report {
                self.events.draw(ui, report, debugger, &mut intent);
            }
        } else {
            self.profile
                .draw(ui, self.report.as_ref(), debugger, snapshot, &mut intent);
        }
        intent
    }
}

impl VibeEmuApp {
    pub(super) fn reload_symbols(&mut self) {
        self.debugger_state.reload_symbols();
        self.analysis.profile.new_report();
    }

    pub(super) fn draw_analysis(&mut self, ui: &mut egui::Ui, panel: Panel, snapshot: &UiSnapshot) {
        let enabled = self.action_enabled(Action::TogglePause);
        let Some(intent) = self
            .analysis
            .draw(ui, panel, &self.debugger_state, snapshot, enabled)
        else {
            return;
        };
        match intent {
            Intent::Start(plan) => {
                self.start_run(Default::default(), execution::RunMode::Record(plan))
            }
            Intent::Stop => {
                let _ = self.emu_tx.send(EmuCommand::EndCapture);
            }
            Intent::Condition(point) => self.edit_breakpoint(ui.ctx(), point),
            Intent::Break(point) => self.debugger_state.toggle_breakpoint(point),
            Intent::Code(point) => self.show_code(ui.ctx(), point, snapshot),
            Intent::Memory(addr) => self.show_memory(ui.ctx(), addr),
            Intent::Watch(addr, write) => self.prepare_watchpoint(addr..=addr, write),
        }
    }
}

impl Pending {
    fn controls(&mut self, ui: &mut egui::Ui) -> Option<Intent> {
        let stop = ui
            .add_enabled(!self.stopping, egui::Button::new("Stop recording"))
            .clicked();
        self.stopping |= stop;
        ui.spinner();
        let count = frame_count(self.progress.load(Ordering::Relaxed));
        ui.label(format!("{count} recorded"));
        stop.then_some(Intent::Stop)
    }
}
