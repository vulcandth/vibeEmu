mod routine;
mod table;
mod timing;
use super::*;
use egui::{Align2, Rect, TextStyle, pos2, vec2};
use recorder::Stats;
use std::collections::HashSet;

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Instructions,
    #[default]
    Routines,
    Calls,
    Callees,
    Tree,
    Timing,
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Column {
    Address,
    Name,
    Hits,
    #[default]
    Own,
    Total,
    Min,
    Mean,
    Peak,
    Share,
}

impl Column {
    fn label(self, mode: Mode) -> &'static str {
        match self {
            Self::Address => "Address",
            Self::Name => match mode {
                Mode::Instructions => "Instruction / symbol",
                Mode::Routines => "Routine",
                Mode::Tree => "Call tree",
                Mode::Timing => "Interval",
                Mode::Calls => "Call site and target",
                Mode::Callees => "Callee",
            },
            Self::Hits => {
                if mode == Mode::Instructions {
                    "Hits"
                } else {
                    "Entries"
                }
            }
            Self::Own => "Self dots",
            Self::Total => "Total dots",
            Self::Mean => "Mean",
            Self::Min => "Min",
            Self::Peak => "Max",
            Self::Share => "Self %",
        }
    }

    fn tip(self, mode: Mode) -> &'static str {
        match self {
            Self::Address => {
                "Double-click a row to inspect the recorded address. Right-click for breakpoint actions."
            }
            Self::Name => {
                "ROM bank and symbol at capture time. Calls include taken CALL, RST and interrupt entries."
            }
            Self::Hits if mode == Mode::Instructions => "Number of times the instruction ran.",
            Self::Hits => {
                "Observed entries, including partial routines already in progress when capture began."
            }
            Self::Own => {
                "LCD dots spent executing here, excluding callees. Interrupt entry time is part of the triggering CPU step."
            }
            Self::Total => "Includes callees. Nested totals overlap. Idle time is excluded.",
            Self::Mean => {
                "Mean LCD dots per hit or entry, including callees for routines and calls."
            }
            Self::Min => "Smallest observed cost of one execution or invocation, in LCD dots.",
            Self::Peak => "Largest observed cost of one execution or invocation, in LCD dots.",
            Self::Share => {
                "Percent of the full recording including idle. Bars compare each row to the hottest visible row."
            }
        }
    }
}

struct Row {
    pc: BreakpointSpec,
    caller: Option<BreakpointSpec>,
    label: String,
    stats: Stats,
    node: Option<usize>,
    matched: bool,
    depth: usize,
    has_children: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Key {
    pc: BreakpointSpec,
    caller: Option<BreakpointSpec>,
    node: Option<usize>,
}

impl Row {
    fn key(&self) -> Key {
        Key {
            pc: self.pc,
            caller: self.caller,
            node: self.node,
        }
    }
}

pub struct Viewer {
    mode: Mode,
    routine: Option<routine::Routine>,
    column: Column,
    descending: bool,
    filter: String,
    pub options: recorder::profiler::Options,
    rows: Option<Vec<Row>>,
    selected: Option<Key>,
    collapsed: HashSet<usize>,
    highest: u64,
    timing: timing::Timing,
}

impl Default for Viewer {
    fn default() -> Self {
        Self {
            mode: Default::default(),
            routine: None,
            column: Default::default(),
            descending: true,
            filter: String::new(),
            options: Default::default(),
            rows: None,
            selected: None,
            collapsed: HashSet::new(),
            highest: 1,
            timing: Default::default(),
        }
    }
}

pub(super) fn label(debugger: &DebuggerState, pc: BreakpointSpec) -> String {
    let bank = match pc.bank {
        BankMatch::Rom(n) => n,
        BankMatch::Any => 0,
        BankMatch::Boot => return String::new(),
    };
    let Some((name, offset)) = debugger
        .symbols()
        .and_then(|s| s.nearest_label_for(bank, pc.addr))
    else {
        return String::new();
    };
    let base = pc.addr - offset;
    let same_region = match pc.addr {
        0..=0x7fff => base / 0x4000 == pc.addr / 0x4000,
        0xff80..=0xfffe => base >= 0xff80,
        0xc000..=0xdfff => base / 0x1000 == pc.addr / 0x1000,
        _ => offset == 0,
    };
    if !same_region {
        String::new()
    } else if offset == 0 {
        name.to_owned()
    } else {
        format!("{name}+${offset:X}")
    }
}

fn named_address(debugger: &DebuggerState, pc: BreakpointSpec) -> String {
    let name = label(debugger, pc);
    if name.is_empty() {
        format_address(pc)
    } else {
        name
    }
}

impl Viewer {
    pub fn time_from(&mut self, point: BreakpointSpec) {
        self.new_report();
        self.mode = Mode::Timing;
        self.timing.start = format_address(point);
        self.timing.end.clear();
    }

    pub fn new_report(&mut self) {
        self.back();
        self.invalidate_selection();
    }

    fn invalidate_selection(&mut self) {
        self.rows = None;
        self.selected = None;
        self.collapsed.clear();
    }

    pub fn ensure_rows(&mut self, report: &Report, debugger: &DebuggerState) {
        if self.rows.is_none() && self.mode != Mode::Timing {
            self.rebuild(report, debugger);
        }
    }

    fn rebuild(&mut self, report: &Report, debugger: &DebuggerState) {
        let mut rows = Vec::new();
        let filter = self.filter.trim().trim_start_matches('$').to_lowercase();
        let mut append = |pc: BreakpointSpec,
                          caller: Option<BreakpointSpec>,
                          stats: Stats,
                          node: Option<usize>| {
            let name = match self.mode {
                Mode::Instructions => {
                    let (code, _, _) = ui::disasm::decode_sm83(&stats.bytes, pc.addr);
                    let symbol = label(debugger, pc);
                    if symbol.is_empty() {
                        code
                    } else {
                        format!("{code}   {symbol}")
                    }
                }
                Mode::Calls => format!(
                    "{} to {}",
                    named_address(debugger, caller.unwrap()),
                    named_address(debugger, pc)
                ),
                _ => named_address(debugger, pc),
            };
            let matched = filter.is_empty()
                || name.to_lowercase().contains(&filter)
                || format_address(pc).to_ascii_lowercase().contains(&filter)
                || caller.is_some_and(|c| format_address(c).to_ascii_lowercase().contains(&filter));
            if matched || node.is_some() {
                rows.push(Row {
                    pc,
                    caller,
                    stats,
                    label: name,
                    node,
                    matched,
                    depth: 0,
                    has_children: false,
                });
            }
        };
        let routine = self.routine.as_ref().map(|r| r.entry);
        match self.mode {
            Mode::Instructions => {
                if let Some(entry) = routine {
                    for (&(owner, pc), &row) in &report.routine_code {
                        if owner == entry {
                            append(pc, None, row, None)
                        }
                    }
                } else {
                    for (&pc, &row) in &report.code {
                        append(pc, None, row, None)
                    }
                }
            }
            Mode::Routines => {
                for (&pc, &row) in &report.routines {
                    append(pc, None, row, None)
                }
            }
            Mode::Calls => {
                for (&(parent, pc), &row) in &report.callers {
                    if routine.is_none_or(|entry| pc == entry) {
                        append(pc, Some(parent), row, None)
                    }
                }
            }
            Mode::Callees => {
                if let Some(entry) = routine {
                    for (pc, row) in routine::callees(report, entry) {
                        append(pc, None, row, None);
                    }
                }
            }
            Mode::Tree => {
                for (i, n) in report.paths.iter().enumerate() {
                    append(n.entry, None, n.stats, Some(i))
                }
            }
            Mode::Timing => {}
        }
        rows.sort_unstable_by(|a, b| {
            let order = match self.column {
                Column::Address => a.pc.cmp(&b.pc),
                Column::Name => a.label.cmp(&b.label),
                Column::Hits => a.stats.hits.cmp(&b.stats.hits),
                Column::Own | Column::Share => a.stats.own.cmp(&b.stats.own),
                Column::Total => a.stats.total.cmp(&b.stats.total),
                Column::Mean => a.stats.mean().total_cmp(&b.stats.mean()),
                Column::Min => a.stats.min.cmp(&b.stats.min),
                Column::Peak => a.stats.peak.cmp(&b.stats.peak),
            };
            (if self.descending {
                order.reverse()
            } else {
                order
            })
            .then_with(|| (a.pc, a.caller, a.node).cmp(&(b.pc, b.caller, b.node)))
        });
        if self.mode == Mode::Tree {
            rows = self.ordered_tree(report, rows, !filter.is_empty());
        }
        if self
            .selected
            .is_some_and(|key| !rows.iter().any(|row| row.key() == key))
        {
            self.selected = None;
        }
        self.highest = rows.iter().map(|r| r.stats.own).max().unwrap_or(0).max(1);
        self.rows = Some(rows);
    }

    /// Keep the path to a matching child, even when its parent is hidden
    /// by a filter or temporarily collapsed. Sort within each sibling list.
    fn ordered_tree(&self, report: &Report, rows: Vec<Row>, filtering: bool) -> Vec<Row> {
        let mut visible = vec![false; rows.len()];
        for row in &rows {
            visible[row.node.unwrap()] = row.matched;
        }
        // Parents are created first. Walking backwards handles every
        // ancestor without quadratic work on deeply nested recordings.
        for (i, node) in report.paths.iter().enumerate().rev() {
            if visible[i]
                && let Some(parent) = node.parent
            {
                visible[parent] = true;
            }
        }
        let mut roots = Vec::new();
        let mut children: Vec<Vec<Row>> = (0..rows.len()).map(|_| Vec::new()).collect();
        for row in rows.into_iter().rev() {
            let id = row.node.unwrap();
            if !visible[id] {
                continue;
            }
            match report.paths[id].parent {
                None => roots.push(row),
                Some(parent) => children[parent].push(row),
            }
        }
        let mut sorted = Vec::new();
        while let Some(mut row) = roots.pop() {
            let id = row.node.unwrap();
            row.has_children = !children[id].is_empty();
            if filtering || !self.collapsed.contains(&id) {
                for mut child in children[id].drain(..) {
                    child.depth = row.depth + 1;
                    roots.push(child);
                }
            }
            sorted.push(row);
        }
        sorted
    }

    fn tabs(&mut self, ui: &mut egui::Ui, tabs: &[(Mode, &str)]) {
        let previous = self.mode;
        if ui.max_rect().width() < 480.0 {
            desktop::dropdown(ui, "profile-mode", 108.0, &mut self.mode, tabs);
        } else {
            for &(mode, title) in tabs {
                ui.selectable_value(&mut self.mode, mode, title);
            }
        }
        if self.mode != previous {
            self.invalidate_selection();
            if self.mode == Mode::Tree {
                self.column = Column::Total;
                self.descending = true;
            } else if self.column == Column::Total {
                self.column = Column::Own;
            }
        }
    }

    fn mode_tabs(&mut self, ui: &mut egui::Ui) {
        self.tabs(
            ui,
            &[
                (Mode::Routines, "Routines"),
                (Mode::Tree, "Call tree"),
                (Mode::Calls, "Callers"),
                (Mode::Instructions, "Instructions"),
                (Mode::Timing, "Timing"),
            ],
        );
    }

    fn filters(&mut self, ui: &mut egui::Ui, report: &Report) {
        ui.separator();
        let compact = ui.max_rect().width() < 380.0;
        let entry = crate::desktop::entry(&mut self.filter)
            .hint_text(if compact {
                "Filter profile"
            } else {
                "Symbol, code or address"
            })
            .desired_width(if compact { 142.0 } else { 163.0 });
        let response = ui
            .add(entry)
            .on_hover_text("Filter by symbol, code or address");
        if response.changed() {
            self.rows = None;
        }
        if !self.filter.is_empty() && ui.button("Clear filter").clicked() {
            self.filter.clear();
            self.rows = None;
            response.request_focus();
        }
        if self.mode == Mode::Tree && self.filter.trim().is_empty() {
            let expand = !self.collapsed.is_empty();
            if ui
                .button(if expand { "Expand all" } else { "Collapse all" })
                .clicked()
            {
                if expand {
                    self.collapsed.clear();
                } else {
                    self.collapsed
                        .extend(report.paths.iter().filter_map(|n| n.parent));
                }
                self.rows = None;
            }
        }
        self.inspect_action(ui);
        ui.separator();
        let idle = 100.0 * report.idle as f64 / report.dots.max(1) as f64;
        let instructions =
            crate::desktop::count(report.instructions, "instruction", "instructions");
        let summary = format!("{instructions}  ·  {idle:.1}% idle");
        let expanded = format!("{summary}  ·  {} IRQ dots", report.irq_entry);
        let label = if crate::desktop::fits_inline(ui, &expanded) {
            expanded
        } else if crate::desktop::fits_inline(ui, &summary) {
            summary
        } else {
            format!("{idle:.1}% idle")
        };
        ui.add(egui::Label::new(label).extend()).on_hover_ui(|ui| {
            ui.strong(instructions);
            let width = report.dots.to_string().len();
            crate::desktop::properties("profile-time")
                .min_row_height(18.0)
                .spacing([12.0, 2.0])
                .show(ui, |ui| {
                    for (title, dots) in [
                        ("Instructions", report.dots - report.idle - report.irq_entry),
                        ("Interrupt entry", report.irq_entry),
                        ("Idle", report.idle),
                        ("Elapsed", report.dots),
                    ] {
                        ui.label(title);
                        ui.monospace(format!("{dots:>width$} dots"));
                        ui.end_row();
                    }
                });
            ui.separator();
            ui.label("Idle includes waits in HALT, STOP and DMA. IRQ time covers entry through vector selection. Handler instructions count as code.");
        });
    }

    pub fn draw(
        &mut self,
        ui: &mut egui::Ui,
        report: Option<&Report>,
        debugger: &DebuggerState,
        snapshot: &UiSnapshot,
        intent: &mut Option<Intent>,
    ) {
        ui.horizontal_wrapped(|ui| {
            if self.routine.is_some()
                && let Some(report) = report
            {
                self.routine_tabs(ui, debugger, report);
            } else {
                self.mode_tabs(ui);
            }
            if self.mode != Mode::Timing
                && let Some(report) = report
            {
                self.filters(ui, report);
            }
        });
        if self.mode == Mode::Timing {
            self.measure(ui, report, debugger, snapshot, intent);
        } else if let Some(report) = report {
            if report.limited {
                ui.colored_label(
                    ui.visuals().warn_fg_color,
                    "Profile capacity reached. Try a shorter recording.",
                );
            }
            self.table(ui, report, debugger, intent);
        } else {
            ui.separator();
            ui.label("Record a run to see which code uses the most time.");
            ui.weak("Choose Timing to measure an interval. The Event Viewer shares the last eight recorded frames.");
        }
    }

    pub fn export(&self, out: &mut impl Write, report: &Report) -> std::io::Result<()> {
        if self.mode == Mode::Timing {
            return timing::export(out, report);
        }
        let scope = self.routine.as_ref().map(|r| format_address(r.entry));
        if scope.is_some() {
            write!(out, "routine,")?;
        }
        writeln!(
            out,
            "address,call_site,hits,self_dots,total_dots,min_dots,mean_dots,max_dots,self_percent,node,parent,description"
        )?;
        for row in self.rows.iter().flatten() {
            if let Some(scope) = &scope {
                write!(out, "{scope},")?;
            }
            let stats = row.stats;
            // A ROM's symbol file can contain commas, quotes and strings that
            // a spreadsheet might otherwise interpret as a formula.
            let label = row.label.replace('"', "\"\"");
            let plain = if label.trim_start().starts_with(['=', '+', '-', '@']) {
                "'"
            } else {
                ""
            };
            writeln!(
                out,
                "{},{},{},{},{},{},{:.6},{},{:.6},{},{},\"{plain}{label}\"",
                format_address(row.pc),
                row.caller.map(format_address).unwrap_or_default(),
                stats.hits,
                stats.own,
                stats.total,
                stats.min,
                stats.mean(),
                stats.peak,
                100.0 * stats.own as f64 / report.dots.max(1) as f64,
                row.node.map(|n| n.to_string()).unwrap_or_default(),
                row.node
                    .and_then(|n| report.paths[n].parent)
                    .map(|n| n.to_string())
                    .unwrap_or_default()
            )?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tree_filter_reveals_the_path_to_a_child_then_restores_collapsed_nodes() {
        use crate::recorder::profiler::Node;
        let mut report = Report::default();
        for (addr, parent) in [
            (0x100, None),
            (0x110, Some(0)),
            (0x123, Some(1)),
            (0x130, Some(0)),
            (0x140, None),
        ] {
            report.paths.push(Node {
                entry: BreakpointSpec {
                    bank: BankMatch::Rom(0),
                    addr,
                },
                parent,
                stats: Stats::default(),
            });
        }
        let debugger = DebuggerState::default();
        let mut viewer = Viewer {
            mode: Mode::Tree,
            collapsed: HashSet::from([0, 1]),
            ..Default::default()
        };
        let mut rows = |filter: &str| {
            viewer.filter = filter.to_owned();
            viewer.rebuild(&report, &debugger);
            viewer
                .rows
                .take()
                .unwrap()
                .into_iter()
                .map(|r| (r.pc.addr, r.depth))
                .collect::<Vec<_>>()
        };
        assert_eq!(rows(""), [(0x100, 0), (0x140, 0)]);
        assert_eq!(rows("$0123"), [(0x100, 0), (0x110, 1), (0x123, 2)]);
        assert!(rows("no match").is_empty());
        assert_eq!(rows(""), [(0x100, 0), (0x140, 0)]);
    }

    #[test]
    fn stable_order_and_filter_preserve_distinct_rom_banks() {
        let mut report = Report {
            dots: 16,
            ..Default::default()
        };
        for bank in [5, 2] {
            report.code.insert(
                BreakpointSpec {
                    bank: BankMatch::Rom(bank),
                    addr: 0x4000,
                },
                Stats {
                    hits: 2,
                    own: 8,
                    total: 8,
                    peak: 4,
                    min: 4,
                    bytes: [0; 3],
                },
            );
        }
        let mut viewer = Viewer {
            mode: Mode::Instructions,
            ..Default::default()
        };
        let dbg = DebuggerState::default();
        viewer.rebuild(&report, &dbg);
        let mut output = vec![];
        viewer.export(&mut output, &report).unwrap();
        let text = String::from_utf8(output).unwrap();
        assert_eq!(
            text.lines().nth(1),
            Some("02:4000,,2,8,8,4,4.000000,4,50.000000,,,\"nop\"")
        );
        viewer.filter = "05:4000".into();
        viewer.rebuild(&report, &dbg);
        assert_eq!(viewer.rows.unwrap().len(), 1);
    }
}
