use super::*;
use egui::{Align2, Color32, FontId, Rect, Sense, Stroke, pos2, vec2};
use recorder::{Access, Event, Trace};
use std::collections::HashSet;
use vibe_emu_core::watchpoints::WatchpointTrigger;

mod cursor;
mod raster;
use cursor::Pick;
mod sources;
mod table;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Source {
    Lcd,
    Video,
    Sound,
    Timer,
    Interrupt,
    Mapper,
    Io,
    Memory,
}

impl Source {
    const ALL: [Self; 8] = [
        Self::Lcd,
        Self::Video,
        Self::Sound,
        Self::Timer,
        Self::Interrupt,
        Self::Mapper,
        Self::Io,
        Self::Memory,
    ];

    fn of(event: &Event) -> Self {
        if matches!(
            event.access,
            Access::Interrupt { .. } | Access::Halt(_) | Access::Break { .. }
        ) {
            return Self::Interrupt;
        }
        match event.address {
            0xff40..=0xff4b | 0xff4f | 0xff51..=0xff55 | 0xff68..=0xff6c => Self::Lcd,
            0x8000..=0x9fff | 0xfe00..=0xfe9f => Self::Video,
            0xff10..=0xff14
            | 0xff16..=0xff1e
            | 0xff20..=0xff26
            | 0xff30..=0xff3f
            | 0xff76..=0xff77 => Self::Sound,
            0xff01..=0xff02 | 0xff04..=0xff07 => Self::Timer,
            0xffff | 0xff0f => Self::Interrupt,
            0..=0x7fff if matches!(event.access, Access::Write(_)) => Self::Mapper,
            0xff00..=0xff7f => Self::Io,
            _ => Self::Memory,
        }
    }

    fn label(self) -> &'static str {
        [
            "LCD",
            "VRAM / OAM",
            "Audio",
            "Timer / serial",
            "CPU / interrupts",
            "Mapper",
            "Other I/O",
            "Memory",
        ][self as usize]
    }

    fn color(self, ui: &egui::Ui) -> Color32 {
        let colors = if ui.visuals().dark_mode {
            [
                [108, 196, 255],
                [110, 218, 175],
                [220, 150, 255],
                [255, 190, 84],
                [255, 111, 133],
                [230, 215, 128],
                [180, 191, 215],
                [106, 220, 230],
            ]
        } else {
            [
                [0, 91, 169],
                [0, 116, 67],
                [126, 46, 168],
                [150, 76, 0],
                [191, 25, 55],
                [122, 100, 0],
                [73, 85, 116],
                [0, 108, 124],
            ]
        };
        let [r, g, b] = colors[self as usize];
        Color32::from_rgb(r, g, b)
    }
}

fn register(e: &Event) -> &'static str {
    if matches!(e.access, Access::Break { .. }) {
        return "Break";
    }
    if matches!(e.access, Access::Halt(_)) {
        return "HALT";
    }
    if let Access::Interrupt { .. } = e.access {
        return match e.address {
            0x40 => "VBlank IRQ",
            0x48 => "STAT IRQ",
            0x50 => "Timer IRQ",
            0x58 => "Serial IRQ",
            0x60 => "Joypad IRQ",
            _ => "Canceled",
        };
    }
    match e.address {
        0xff30..=0xff3f => "Wave",
        0xfe00..=0xfe9f => "OAM",
        0x8000..=0x9fff => "VRAM",
        0..=0x7fff if matches!(e.access, Access::Write(_)) => "Mapper",
        0..=0x7fff => "ROM",
        0xa000..=0xbfff => "SRAM",
        0xc000..=0xfdff => "WRAM",
        0xff80..=0xfffe => "HRAM",
        0xfea0..=0xfeff => "Unusable",
        _ => ui::ports::name(e.address).unwrap_or("I/O"),
    }
}

fn values(e: &Event) -> (&'static str, Option<u8>, Option<u8>) {
    let (operation, value) = match e.access {
        Access::Read(v) => ("Read", Some(v)),
        Access::Write(v) => ("Write", Some(v)),
        Access::Dma { value, .. } => ("DMA", Some(value)),
        Access::Halt(state) => (if state { "Halt" } else { "Wake" }, Some(u8::from(state))),
        Access::Interrupt { .. } => ("IRQ", None),
        Access::Break { trigger, value, .. } => (
            match trigger {
                WatchpointTrigger::Read => "Read",
                WatchpointTrigger::Write => "Write",
                WatchpointTrigger::Execute => "Exec",
                WatchpointTrigger::Jump => "Jump",
            },
            value,
        ),
    };
    (operation, e.previous, value)
}

fn details(e: &Event, debugger: &DebuggerState) -> String {
    match e.access {
        Access::Break { id, .. } => {
            exceptions::label(id).map_or_else(|| format!("Watchpoint {id}"), str::to_owned)
        }
        Access::Dma { src, .. } => format!("Copy from ${src:04X}"),
        Access::Interrupt {
            return_pc,
            entry_dots,
        } => {
            format!("Return to ${return_pc:04X}  ·  Entry {entry_dots} dots")
        }
        Access::Halt(state) => if state { "CPU halted" } else { "CPU resumed" }.into(),
        _ => e
            .source
            .map(|point| profile::label(debugger, point))
            .unwrap_or_else(|| "Interrupt entry".into()),
    }
}

fn event_detail(e: &Event, debugger: &DebuggerState) -> String {
    let (op, old, value) = values(e);
    let byte = |v: u8| format!("${v:02X}");
    let change = match (old, value) {
        (Some(a), Some(b)) => format!("{} to {}", byte(a), byte(b)),
        (_, Some(v)) => byte(v),
        _ => String::new(),
    };
    let pos = e
        .beam
        .map(|(y, x)| format!("Line {y}  ·  Dot {x}"))
        .unwrap_or_else(|| "LCD off".into());
    let pc = e
        .source
        .map(|p| format!("  ·  {}", format_address(p)))
        .unwrap_or_default();
    format!(
        "{pos}{pc}\n{op}  {}  ${:04X}  {change}\n{}",
        register(e),
        e.address,
        details(e, debugger)
    )
}

const FRAME: egui::Vec2 = vec2(456.0, 154.0);

/// A movable window into the 456 dots × 154 lines of a hardware frame.
#[derive(Clone, Copy, Debug)]
struct TimingView {
    scale: f32,
    offset: egui::Vec2,
}

impl Default for TimingView {
    fn default() -> Self {
        Self {
            scale: 1.0,
            offset: egui::Vec2::ZERO,
        }
    }
}

impl TimingView {
    fn constrain(&mut self) {
        self.offset = self
            .offset
            .max(egui::Vec2::ZERO)
            .min(FRAME - FRAME / self.scale);
    }

    fn center(&mut self, at: egui::Vec2) {
        self.offset = at - FRAME * 0.5 / self.scale;
        self.constrain();
    }

    fn zoom(&mut self, multiplier: f32, at: egui::Vec2) {
        // Keep the timing under the mouse fixed unless we hit an edge.
        let old = self.scale;
        self.scale = (old * multiplier).clamp(1.0, 16.0);
        self.offset = at - (at - self.offset) * (old / self.scale);
        self.constrain();
    }
}

fn pixel_center(line: u8, dot: u16) -> egui::Vec2 {
    vec2(f32::from(dot) + 0.5, f32::from(line) + 0.5)
}

fn coordinates(e: &Event) -> Option<egui::Vec2> {
    e.beam.map(|(ly, dot)| pixel_center(ly, dot))
}

pub struct Viewer {
    view: TimingView,
    plot_only: bool,
    frame: usize,
    selected: Option<Pick>,
    mark: Option<(u64, Event)>,
    sources: [bool; 8],
    hidden: HashSet<&'static str>,
    integer: bool,
    show_lcd: bool,
    previous_frame: bool,
    reads: bool,
    writes: bool,
    filter: String,
    raster: Option<raster::Texture>,
    scroll_to_selection: bool,
    last_table: Option<(egui::Id, usize)>,
}

impl Default for Viewer {
    fn default() -> Self {
        Self {
            view: TimingView::default(),
            plot_only: false,
            frame: 0,
            selected: None,
            mark: None,
            sources: [true; 8],
            hidden: HashSet::new(),
            integer: false,
            show_lcd: true,
            previous_frame: false,
            reads: false,
            writes: true,
            filter: String::new(),
            raster: None,
            scroll_to_selection: false,
            last_table: None,
        }
    }
}

fn split_panel(ui: &mut egui::Ui, width: f32, left: impl FnOnce(&mut egui::Ui)) -> Rect {
    let rect = ui.available_rect_before_wrap();
    let (a, mut b) = rect.split_left_right_at_x(rect.left() + width);
    ui.scope_builder(egui::UiBuilder::new().max_rect(a), left);
    ui.painter()
        .vline(b.left() + 4.0, b.y_range(), ui.visuals().window_stroke);
    b.min.x += 9.0;
    b
}

impl Viewer {
    /// Follow a channel link without replacing a recording or disturbing
    /// unrelated source selections.
    pub(super) fn filter_audio_writes(&mut self, range: RangeInclusive<u16>) {
        self.filter = address_label(&range);
        for name in range.filter_map(ui::ports::name) {
            self.enable_member(Source::Sound, name);
        }
        self.writes = true;
        self.reads = false;
        self.plot_only = false;
        self.selected = None;
        self.mark = None;
    }

    pub(super) fn reveal_stop(&mut self, index: usize, trace: &Trace) {
        self.set_frame(index);
        self.previous_frame = false;
        self.plot_only = false;
        self.enable_member(Source::Interrupt, "Break");
        let Some((i, event)) = trace.events.iter().enumerate().next_back() else {
            return;
        };
        let search = self.filter.trim().to_ascii_uppercase();
        if !self.visible(event, &search, address_range(&search).as_ref()) {
            self.filter.clear();
        }
        self.selected = Some(Pick::Event(i));
        self.scroll_to_selection = true;
        if let Some(at) = coordinates(event) {
            self.view.center(at);
        }
    }

    pub fn new_report(&mut self, report: &Report) {
        self.view = TimingView::default();
        self.mark = None;
        self.previous_frame = false;
        self.set_frame(report.traces.len().saturating_sub(1));
    }

    fn set_frame(&mut self, n: usize) {
        self.frame = n;
        self.selected = None;
        self.raster = None;
        self.scroll_to_selection = false;
    }

    pub fn selected(&self) -> bool {
        self.selected.is_some()
    }

    pub fn advance(&mut self, report: &Report) {
        self.mark = None;
        self.frame = report
            .traces
            .len()
            .saturating_sub(if self.previous_frame { 2 } else { 1 });
        self.selected = None;
    }

    fn visible(&self, e: &Event, search: &str, range: Option<&RangeInclusive<u16>>) -> bool {
        if !self.sources[Source::of(e) as usize] || self.hidden.contains(register(e)) {
            return false;
        }
        if matches!(e.access, Access::Read(_)) && !self.reads
            || matches!(e.access, Access::Write(_) | Access::Dma { .. }) && !self.writes
        {
            return false;
        }
        search.is_empty()
            || range.is_some_and(|r| r.contains(&e.address))
            || register(e).to_ascii_uppercase().contains(search)
            || matches!(e.access, Access::Break { id, .. } if exceptions::label(id)
                .is_some_and(|name| name.to_ascii_uppercase().contains(search)))
    }

    fn search(&mut self, ui: &mut egui::Ui) {
        ui.add(
            crate::desktop::entry(&mut self.filter)
                .hint_text("Register or address")
                .desired_width(132.0),
        )
        .on_hover_text("Filter by name, hex address or range (e.g. SCX, FF43 or FF40-FF4B)");
        if !self.filter.is_empty() && ui.small_button("Clear filter").clicked() {
            self.filter.clear();
        }
    }

    fn access_switches(&mut self, ui: &mut egui::Ui) {
        ui.checkbox(&mut self.reads, "Reads");
        ui.checkbox(&mut self.writes, "Writes");
    }

    fn display_switches(&mut self, ui: &mut egui::Ui) {
        ui.checkbox(&mut self.show_lcd, "LCD")
            .on_hover_text("Show LCD pixels at their transfer dots");
        ui.checkbox(&mut self.integer, "Integer scale")
            .on_hover_text("Fit a whole number of points per dot when possible");
    }

    fn filters(&mut self, ui: &mut egui::Ui, report: &Report, sidebar: bool) {
        let width = ui.available_width();
        let compact = !sidebar && (width < 680.0 || ui.available_height() < 155.0);
        desktop::toolbar(ui, desktop::width_in_ems(ui, width) < 23.0, |ui| {
            let next = self.frame + 1 < report.traces.len();
            if desktop::step_button(
                ui,
                desktop::Icon::Previous,
                self.frame > 0,
                "Previous frame",
            )
            .clicked()
            {
                self.set_frame(self.frame - 1);
                self.previous_frame = true;
            }
            let frame = &report.traces[self.frame];
            frame_readout(ui, frame.number, frame.partial(), width < 440.0);
            if desktop::step_button(ui, desktop::Icon::Next, next, "Next frame").clicked() {
                self.set_frame(self.frame + 1);
                self.previous_frame = self.frame + 1 < report.traces.len();
            }
            ui.separator();
            if !compact {
                self.access_switches(ui);
            }
            let inline_search = !compact || width >= 500.0;
            if !sidebar {
                let title = if !inline_search && !self.filter.is_empty() {
                    "Filtered"
                } else {
                    "Sources"
                };
                desktop::options(ui, title, if compact { 224.0 } else { 188.0 }, |ui| {
                    let height = (ui.ctx().content_rect().height() - 32.0).clamp(140.0, 380.0);
                    ui.set_height(height);
                    if compact {
                        ui.horizontal(|ui| self.access_switches(ui));
                        ui.horizontal(|ui| self.display_switches(ui));
                        if !inline_search {
                            ui.horizontal_wrapped(|ui| self.search(ui));
                        }
                        ui.separator();
                    }
                    self.source_tree(ui);
                })
                .on_hover_text("Choose events, filter by address and configure the chart");
            }
            if inline_search {
                self.search(ui);
                ui.separator();
            }
            self.zoom_menu(ui, &report.traces[self.frame]);
            if !compact {
                self.display_switches(ui);
            }
            if ui.available_rect_before_wrap().width() > 270.0 {
                ui.separator();
                raster::legend(ui);
            }
        });
    }

    fn zoom_menu(&mut self, ui: &mut egui::Ui, trace: &Trace) {
        let zoom = self.view.scale;
        if crate::desktop::dropdown(
            ui,
            "event_zoom",
            64.0,
            &mut self.view.scale,
            &[1, 2, 4, 8, 16].map(|n| (n as f32, format!("{n}×"))),
        )
        .on_hover_text("Zoom on the selected event. Scroll over the chart to zoom and drag to pan.")
        .changed()
        {
            let center = self
                .selected
                .and_then(|pick| pick.point(trace))
                .unwrap_or(self.view.offset + FRAME * 0.5 / zoom);
            self.view.center(center);
        }
    }

    pub fn draw(
        &mut self,
        ui: &mut egui::Ui,
        report: &Report,
        debugger: &DebuggerState,
        intent: &mut Option<Intent>,
    ) {
        if report.traces.is_empty() {
            ui.label("No CPU time elapsed. Resume past the breakpoint or step before recording.");
            return;
        }
        let sidebar = ui.available_width() >= 680.0 && ui.available_height() >= 400.0;
        self.filters(ui, report, sidebar);
        let trace = &report.traces[self.frame];
        let search = self.filter.trim().to_ascii_uppercase();
        let range = address_range(&search);
        let indices: Vec<_> = trace
            .events
            .iter()
            .enumerate()
            .filter_map(|(i, e)| self.visible(e, &search, range.as_ref()).then_some(i))
            .collect();
        if self
            .selected
            .and_then(Pick::index)
            .is_some_and(|i| indices.binary_search(&i).is_err())
        {
            self.selected = None;
        }
        if trace.dropped != 0 {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                format!(
                    "{} omitted from this frame. Try a smaller ROM range.",
                    crate::desktop::count(trace.dropped, "event", "events")
                ),
            );
        }

        let width = ui.available_width();
        let height = ui.available_height();
        if sidebar {
            let plot_height = ((width - 44.0) * FRAME.y / FRAME.x + 25.0).min(height - 176.0);
            ui.allocate_ui(vec2(width, plot_height.max(80.0)), |ui| {
                self.plot(ui, trace, &indices, debugger, intent);
            });
            ui.separator();
            let right = split_panel(ui, 188.0, |ui| self.source_tree(ui));
            ui.scope_builder(egui::UiBuilder::new().max_rect(right), |ui| {
                self.table(ui, trace, &indices, debugger, intent);
            });
        } else if width >= 800.0 {
            let left = (width - 420.0).min((height - 25.0).max(80.0) * FRAME.x / FRAME.y + 44.0);
            let right = split_panel(ui, left, |ui| {
                self.plot(ui, trace, &indices, debugger, intent)
            });
            ui.scope_builder(egui::UiBuilder::new().max_rect(right), |ui| {
                self.table(ui, trace, &indices, debugger, intent);
            });
        } else {
            if height > 210.0 {
                ui.allocate_ui(vec2(width, (height * 0.48).min(width * 0.36)), |ui| {
                    self.plot(ui, trace, &indices, debugger, intent);
                });
            } else {
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.plot_only, false, "Events");
                    ui.selectable_value(&mut self.plot_only, true, "Chart");
                });
                if self.plot_only {
                    self.cursor_bar(ui, trace, &indices, intent);
                    self.plot(ui, trace, &indices, debugger, intent);
                    return;
                }
            }
            self.table(ui, trace, &indices, debugger, intent);
        }
    }

    fn event_menu(
        &mut self,
        ui: &mut egui::Ui,
        frame: u64,
        e: &Event,
        debugger: &DebuggerState,
        intent: &mut Option<Intent>,
    ) {
        if let Some(point) = e.source {
            address_menu(ui, point, debugger, intent);
        }
        if ui.button("Show Address in Memory").clicked() {
            *intent = Some(Intent::Memory(e.address));
        }
        if matches!(e.access, Access::Read(_) | Access::Write(_))
            && ui.button("Watch This Address…").clicked()
        {
            *intent = Some(Intent::Watch(
                e.address,
                matches!(e.access, Access::Write(_)),
            ));
        }
        if ui.button("Set Measurement Start").clicked() {
            self.mark = Some((frame, *e));
        }
        if ui.button("Copy Event Details").clicked() {
            ui.ctx().copy_text(event_detail(e, debugger));
        }
        if ui.button("Filter to This Address").clicked() {
            self.filter = format!("{:04X}", e.address);
        }
    }

    pub fn export(
        &self,
        out: &mut impl Write,
        report: &Report,
        visible_only: bool,
    ) -> std::io::Result<()> {
        writeln!(
            out,
            "frame,machine_dot,line,dot,pc,access,address,register,value,return_pc,previous,dma_source,irq_entry_dots,break_rule"
        )?;
        let search = self.filter.trim().to_ascii_uppercase();
        let range = address_range(&search);
        for (n, trace) in report.traces.iter().enumerate() {
            if visible_only && n != self.frame {
                continue;
            }
            for e in &trace.events {
                if visible_only && !self.visible(e, &search, range.as_ref()) {
                    continue;
                }
                let (line, dot) = e
                    .beam
                    .map(|(ly, x)| (ly.to_string(), x.to_string()))
                    .unwrap_or_default();
                let pc = e.source.map(format_address).unwrap_or_default();
                let (op, value, ret) = match e.access {
                    Access::Break { trigger, value, .. } => (
                        match trigger {
                            WatchpointTrigger::Read => "break_read",
                            WatchpointTrigger::Write => "break_write",
                            WatchpointTrigger::Execute => "break_execute",
                            WatchpointTrigger::Jump => "break_jump",
                        },
                        value.map(|v| format!("{v:02X}")).unwrap_or_default(),
                        String::new(),
                    ),
                    Access::Read(v) => ("read", format!("{v:02X}"), String::new()),
                    Access::Write(v) => ("write", format!("{v:02X}"), String::new()),
                    Access::Dma { value, .. } => ("dma", format!("{value:02X}"), String::new()),
                    Access::Halt(state) => (
                        if state { "halt" } else { "wake" },
                        format!("{:02X}", u8::from(state)),
                        String::new(),
                    ),
                    Access::Interrupt { return_pc, .. } => {
                        ("interrupt", String::new(), format!("{return_pc:04X}"))
                    }
                };
                let previous = e.previous.map(|v| format!("{v:02X}")).unwrap_or_default();
                let src = if let Access::Dma { src, .. } = e.access {
                    format!("{src:04X}")
                } else {
                    String::new()
                };
                let entry = if let Access::Interrupt { entry_dots, .. } = e.access {
                    entry_dots.to_string()
                } else {
                    String::new()
                };
                let rule = if let Access::Break { id, .. } = e.access {
                    exceptions::key(id).map_or_else(|| format!("watchpoint_{id}"), str::to_owned)
                } else {
                    String::new()
                };
                writeln!(
                    out,
                    "{},{},{line},{dot},{pc},{op},{:04X},{},{value},{ret},{previous},{src},{entry},{rule}",
                    trace.number,
                    e.dot,
                    e.address,
                    register(e)
                )?;
            }
        }
        Ok(())
    }
}

/// Leave space for the frame count on both sides of the compact breakpoint.
/// A live session crosses three digits in under 17 seconds at normal speed.
fn frame_readout(ui: &mut egui::Ui, number: u64, partial: bool, compact: bool) {
    let suffix = if partial { " (partial)" } else { "" };
    let label = format!("Frame {number}{suffix}");
    if compact {
        let text = if partial {
            format!("#{number}*")
        } else if number >= 1000 {
            format!("#{number}")
        } else {
            label.clone()
        };
        desktop::readout(ui, text, &["Frame 888", "#88888888*"]).on_hover_text(label);
    } else {
        desktop::readout(ui, label, &["Frame 88888888 (partial)"]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changing_frame_numbers_never_move_the_next_button() {
        egui::__run_test_ui(|ui| {
            for compact in [false, true] {
                let mut previous = None;
                for (frame, partial) in [
                    (1, false),
                    (9, true),
                    (999, false),
                    (1000, false),
                    (27995, true),
                    (12345678, false),
                    (12345678, true),
                ] {
                    let x = ui
                        .horizontal_wrapped(|ui| {
                            frame_readout(ui, frame, partial, compact);
                            desktop::step_button(ui, desktop::Icon::Next, true, "Next frame")
                                .rect
                                .left()
                        })
                        .inner;
                    assert_eq!(*previous.get_or_insert(x), x);
                }
            }
        });
    }

    #[test]
    fn chart_zoom_stays_on_the_cursor_and_pan_cannot_leave_the_frame() {
        let mut view = TimingView::default();
        let cursor = vec2(234.5, 93.5);
        let original = (cursor - view.offset) * view.scale;
        for _ in 0..6 {
            view.zoom(2.0, cursor);
            assert_eq!((cursor - view.offset) * view.scale, original);
        }
        assert_eq!(view.scale, 16.0);
        view.center(FRAME);
        assert_eq!(view.offset + FRAME / view.scale, FRAME);
        view.center(vec2(-200.0, -14.0));
        assert_eq!(view.offset, egui::Vec2::ZERO);
        view.zoom(0.01, FRAME);
        assert_eq!(view.scale, 1.0);
        assert_eq!(view.offset, egui::Vec2::ZERO);
    }

    #[test]
    fn visible_csv_respects_frame_operation_and_register_filters() {
        let mut report = Report::default();
        let write = Event {
            dot: 500,
            previous: Some(0x22),
            beam: Some((1, 44)),
            source: Some(BreakpointSpec {
                addr: 0x4567,
                bank: BankMatch::Rom(3),
            }),
            address: 0xff43,
            access: Access::Write(0xc2),
        };
        for number in [55, 56] {
            report.traces.push_back(Trace {
                number,
                events: vec![
                    write,
                    Event {
                        address: 0xff42,
                        ..write
                    },
                    Event {
                        access: Access::Read(0x45),
                        ..write
                    },
                ],
                ..Default::default()
            });
        }
        let mut viewer = Viewer {
            filter: "scx".to_owned(),
            ..Default::default()
        };
        viewer.new_report(&report);
        let mut out = vec![];
        viewer.export(&mut out, &report, true).unwrap();
        let visible = String::from_utf8(out).unwrap();
        assert_eq!(visible.lines().count(), 2);
        assert_eq!(
            visible.lines().nth(1),
            Some("56,500,1,44,03:4567,write,FF43,SCX,C2,,22,,,")
        );
        let mut out = vec![];
        viewer.export(&mut out, &report, false).unwrap();
        assert_eq!(String::from_utf8(out).unwrap().lines().count(), 7);
    }

    #[test]
    fn reveal_stop_and_audio_links_preserve_unrelated_source_filters() {
        let mut viewer = Viewer {
            filter: "SCX".into(),
            sources: [false; 8],
            ..Default::default()
        };
        viewer.enable_member(Source::Lcd, "SCX");
        let stop = Event {
            dot: 504,
            previous: None,
            beam: Some((1, 48)),
            source: None,
            address: 0xff43,
            access: Access::Break {
                id: 7,
                trigger: WatchpointTrigger::Write,
                value: Some(1),
            },
        };
        let mut report = Report::default();
        report.traces.push_back(Trace {
            number: 4,
            events: vec![stop],
            ..Default::default()
        });
        viewer.reveal_stop(0, &report.traces[0]);
        // The SCX alias matches the watched address and should survive.
        assert_eq!(viewer.filter, "SCX");
        viewer.filter = "SCY".into();
        viewer.reveal_stop(0, &report.traces[0]);
        assert!(viewer.filter.is_empty());
        assert_eq!(viewer.selected, Some(Pick::Event(0)));
        assert!(viewer.visible(&stop, "BREAK", None));
        assert!(!viewer.visible(
            &Event {
                access: Access::Halt(true),
                ..stop
            },
            "",
            None
        ));
        let mut csv = Vec::new();
        viewer.export(&mut csv, &report, true).unwrap();
        let export = String::from_utf8(csv).unwrap();
        assert_eq!(
            export.lines().nth(1),
            Some("4,504,1,48,,break_write,FF43,Break,01,,,,,watchpoint_7")
        );
        viewer.filter_audio_writes(0xff10..=0xff14);
        let write = |address| Event {
            address,
            access: Access::Write(1),
            ..stop
        };
        assert!(viewer.visible(&write(0xff12), "", None));
        assert!(!viewer.visible(&write(0xff24), "", None));
        assert!(viewer.visible(&write(0xff43), "", None));
        assert!(!viewer.visible(&write(0xff40), "", None));
    }

    #[test]
    fn reads_can_be_revealed_and_filtered_by_name_or_bus_range() {
        let mut viewer = Viewer::default();
        let event = Event {
            dot: 10,
            previous: None,
            beam: None,
            source: None,
            address: 0xff44,
            access: Access::Read(111),
        };
        assert!(!viewer.visible(&event, "", None));
        viewer.reads = true;
        assert!(viewer.visible(&event, "LY", None));
        assert!(viewer.visible(&event, "FF40-FF45", Some(&(0xff40..=0xff45))));
        assert!(!viewer.visible(&event, "DMA", None));
        viewer.sources[Source::Lcd as usize] = false;
        assert!(!viewer.visible(&event, "", None));
    }
}
