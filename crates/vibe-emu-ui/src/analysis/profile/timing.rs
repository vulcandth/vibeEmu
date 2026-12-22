//! Address-to-address timing counts elapsed time, including idle and IRQs.
//! This is independent of the inferred CALL/RET tree.
use super::*;
use recorder::profiler::{Interval, Measurement, Samples};

const LIMIT: usize = 32;

#[derive(Default)]
pub(super) struct Timing {
    pub start: String,
    pub end: String,
}

fn address_link(
    ui: &mut egui::Ui,
    point: BreakpointSpec,
    debugger: &DebuggerState,
    intent: &mut Option<Intent>,
) {
    let response = ui
        .link(named_address(debugger, point))
        .on_hover_text(format_address(point));
    if response.clicked() {
        *intent = Some(Intent::Code(point));
    }
    crate::desktop::menu::context_menu(&response, |ui| address_menu(ui, point, debugger, intent));
}

fn endpoint(
    ui: &mut egui::Ui,
    name: &str,
    field: &mut String,
    debugger: &DebuggerState,
) -> egui::Response {
    let cursor = debugger.cursor();
    let input = desktop::labeled_column(ui, name, 34.0, 140.0, |ui| {
        crate::ui::symbol_input::entry(ui, debugger, field, 140.0, "Address or symbol")
    })
    .on_hover_text(
        "Hex address, bank:address or RGBDS symbol. A bare address uses the current ROM mapping.",
    );
    let use_cursor = ui.add_enabled(cursor.is_some(), egui::Button::new("Use cursor"));
    if let Some(pc) = cursor {
        let address = format_address(pc);
        if use_cursor.on_hover_text(format!("Use {address}")).clicked() {
            *field = address;
        }
    } else {
        use_cursor.on_disabled_hover_text("Select an instruction in Disassembly first.");
    }
    input
}

impl Timing {
    fn candidate(&self, debugger: &DebuggerState, snapshot: &UiSnapshot) -> Option<Interval> {
        let parse = |s: &str| {
            debugger
                .parse_breakpoint_input(s, snapshot)
                .filter(|p| p.bank == BankMatch::Any || p.addr < 0x8000)
        };
        Some(Interval {
            start: parse(&self.start)?,
            end: parse(&self.end)?,
        })
    }

    fn configure(
        &mut self,
        ui: &mut egui::Ui,
        debugger: &DebuggerState,
        snapshot: &UiSnapshot,
        intervals: &mut Vec<Interval>,
    ) {
        ui.horizontal_wrapped(|ui| {
            let start = endpoint(ui, "Start", &mut self.start, debugger);
            let end = endpoint(ui, "End", &mut self.end, debugger).on_hover_text(
                "Stops before this instruction. Use the start address here to time a loop.",
            );
            let enter = crate::desktop::submitted(&end);
            if crate::desktop::submitted(&start) {
                crate::desktop::focus_and_select(&end, &self.end);
            }
            let candidate = self.candidate(debugger, snapshot);
            let duplicate = candidate.is_some_and(|v| intervals.contains(&v));
            let full = intervals.len() >= LIMIT;
            let valid = candidate.filter(|_| !duplicate && !full);
            let add = ui.add_enabled(valid.is_some(), egui::Button::new("Add interval"));
            if let Some(interval) = valid
                && (add.clicked() || enter)
            {
                intervals.push(interval);
                *self = Self::default();
                if enter {
                    start.request_focus();
                }
            } else if full {
                ui.weak(format!("{LIMIT} intervals configured"));
            } else if duplicate {
                ui.weak("Already added");
            } else if candidate.is_none()
                && !self.start.is_empty()
                && !self.end.is_empty()
                && !start.has_focus()
                && !end.has_focus()
            {
                ui.colored_label(ui.visuals().error_fg_color, "Unknown address or symbol");
            }
        });
    }
}

fn interval_links(
    ui: &mut egui::Ui,
    interval: Interval,
    debugger: &DebuggerState,
    intent: &mut Option<Intent>,
) {
    address_link(ui, interval.start, debugger, intent);
    ui.weak("to");
    address_link(ui, interval.end, debugger, intent);
}

impl Viewer {
    pub(super) fn measure(
        &mut self,
        ui: &mut egui::Ui,
        report: Option<&Report>,
        debugger: &DebuggerState,
        snapshot: &UiSnapshot,
        intent: &mut Option<Intent>,
    ) {
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .id_salt("profile-timing")
            .show(ui, |ui| {
                self.timing
                    .configure(ui, debugger, snapshot, &mut self.options.intervals);
                egui::ScrollArea::horizontal()
                    .id_salt("profile-results")
                    .auto_shrink([false, true])
                    .show(ui, |ui| self.results(ui, report, debugger, intent));
            });
    }

    fn results(
        &mut self,
        ui: &mut egui::Ui,
        report: Option<&Report>,
        debugger: &DebuggerState,
        intent: &mut Option<Intent>,
    ) {
        let list = &mut self.options.intervals;
        if !list.is_empty() {
            ui.separator();
            ui.strong("Next recording");
            list.retain(|v| {
                ui.horizontal(|ui| {
                    interval_links(ui, *v, debugger, intent);
                    !ui.button("Remove").clicked()
                })
                .inner
            });
        }
        let Some(report) = report else { return };
        if report.measurements.is_empty() {
            return;
        }
        ui.separator();
        ui.strong("Last recording");
        for (i, m) in report.measurements.iter().enumerate() {
            ui.horizontal(|ui| {
                interval_links(ui, m.interval, debugger, intent);
                ui.separator();
                ui.label(match m.dots.count {
                    0 => "No complete samples".to_owned(),
                    n => crate::desktop::count(n, "sample", "samples"),
                });
            });
            if m.dots.count != 0 {
                metrics(ui, i, m);
            }
        }
    }
}

fn units(m: &Measurement) -> [(&'static str, Samples, f64); 3] {
    [
        ("Dots", m.dots, 1.0),
        ("Instructions", m.instructions, 1.0),
        ("Scanlines", m.dots, 456.0),
    ]
}

fn metrics(ui: &mut egui::Ui, i: usize, m: &Measurement) {
    let width = (ui.available_width() / 5.0 - 16.0).clamp(96.0, 122.0);
    let right = |ui: &mut egui::Ui, text: egui::RichText| {
        ui.allocate_ui_with_layout(
            vec2(width, 22.0),
            egui::Layout::right_to_left(egui::Align::Center),
            |ui| ui.add(egui::Label::new(text).extend()),
        );
    };
    egui::Grid::new(("interval-results", i))
        .striped(true)
        .min_col_width(width)
        .spacing(vec2(14.0, 2.0))
        .show(ui, |ui| {
            ui.weak("Unit");
            for name in ["Min", "Mean", "Max", "Total"] {
                right(ui, egui::RichText::new(name).weak());
            }
            ui.end_row();
            for (unit, stats, divisor) in units(m) {
                let fmt = |v: u64| {
                    if divisor == 1.0 {
                        v.to_string()
                    } else {
                        format!("{:.3}", v as f64 / divisor)
                    }
                };
                ui.label(unit);
                for text in [
                    fmt(stats.min),
                    format!("{:.3}", stats.mean() / divisor),
                    fmt(stats.max),
                    fmt(stats.total),
                ] {
                    right(ui, egui::RichText::new(text).monospace());
                }
                ui.end_row();
            }
        });
}

pub(super) fn export(out: &mut impl Write, report: &Report) -> std::io::Result<()> {
    writeln!(out, "start,end,samples,unit,min,mean,max,total")?;
    for m in &report.measurements {
        for (unit, stats, divisor) in units(m) {
            let unit = unit.to_ascii_lowercase();
            write!(
                out,
                "{},{},{},{unit}",
                format_address(m.interval.start),
                format_address(m.interval.end),
                stats.count
            )?;
            if stats.count == 0 {
                writeln!(out, ",,,,")?;
            } else {
                writeln!(
                    out,
                    ",{:.6},{:.6},{:.6},{:.6}",
                    stats.min as f64 / divisor,
                    stats.mean() / divisor,
                    stats.max as f64 / divisor,
                    stats.total as f64 / divisor
                )?;
            }
        }
    }
    Ok(())
}
