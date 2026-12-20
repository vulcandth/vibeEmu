//! A routine's instructions, incoming call sites and immediate callees all
//! use the main profile table. Preserve the caller's sort, selection and
//! expansion state so Back returns to precisely the same part of the tree.
use super::*;
use std::collections::BTreeMap;

pub(super) struct Routine {
    pub entry: BreakpointSpec,
    mode: Mode,
    column: Column,
    descending: bool,
    filter: String,
    collapsed: HashSet<usize>,
    selection: Key,
}

/// A given pair may occur under many different ancestors, including
/// recursion. Combine the immediate children and count each edge once.
pub(super) fn callees(report: &Report, entry: BreakpointSpec) -> BTreeMap<BreakpointSpec, Stats> {
    let mut totals = BTreeMap::<_, Stats>::new();
    for node in &report.paths {
        if node.parent.is_some_and(|p| report.paths[p].entry == entry) {
            totals.entry(node.entry).or_default().merge(node.stats);
        }
    }
    totals
}

impl Viewer {
    pub(super) fn can_inspect(&self) -> bool {
        self.routine.is_none() && matches!(self.mode, Mode::Routines | Mode::Tree | Mode::Calls)
    }

    pub(super) fn inspect_action(&mut self, ui: &mut egui::Ui) {
        if !self.can_inspect() {
            return;
        }
        let button = ui
            .add_enabled(
                self.selected.is_some(),
                egui::Button::new("Inspect routine"),
            )
            .on_hover_text(
                "Show the selected routine’s instructions, callers and callees across all paths",
            )
            .on_disabled_hover_text("Select a routine in the table first");
        if button.clicked()
            && let Some(selection) = self.selected
        {
            self.inspect(selection);
        }
    }

    pub(super) fn inspect(&mut self, selection: Key) {
        self.selected = None;
        self.routine = Some(Routine {
            entry: selection.pc,
            mode: self.mode,
            column: self.column,
            descending: self.descending,
            filter: std::mem::take(&mut self.filter),
            collapsed: std::mem::take(&mut self.collapsed),
            selection,
        });
        self.mode = Mode::Instructions;
        self.column = Column::Address;
        self.descending = false;
        self.rows = None;
    }

    pub(super) fn back(&mut self) {
        if let Some(old) = self.routine.take() {
            self.mode = old.mode;
            self.filter = old.filter;
            self.column = old.column;
            self.descending = old.descending;
            self.collapsed = old.collapsed;
            self.selected = Some(old.selection);
            self.rows = None;
        }
    }

    pub(super) fn routine_tabs(
        &mut self,
        ui: &mut egui::Ui,
        debugger: &DebuggerState,
        report: &Report,
    ) {
        let Some(routine) = &self.routine else { return };
        let entry = routine.entry;
        if ui
            .button((desktop::Icon::Previous.atom(), "Back"))
            .clicked()
        {
            self.back();
            return;
        }
        let name = named_address(debugger, entry);
        ui.strong(&name).on_hover_text(format_address(entry));
        if let Some(stats) = report.routines.get(&entry) {
            let count = desktop::count(stats.hits, "entry", "entries");
            ui.label(format!("{count}  ·  {} self dots", stats.own));
        }
        ui.separator();
        self.tabs(
            ui,
            &[
                (Mode::Instructions, "Instructions"),
                (Mode::Calls, "Callers"),
                (Mode::Callees, "Callees"),
            ],
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recorder::profiler::Node;

    #[test]
    fn inspection_exports_only_the_selected_entry_and_restores_the_tree() {
        let location = |addr| BreakpointSpec {
            bank: BankMatch::Rom(0),
            addr,
        };
        let a = location(0x100);
        let b = location(0x180);
        let shared = location(0x200);
        let key = Key {
            pc: a,
            caller: None,
            node: Some(5),
        };
        let mut viewer = Viewer {
            mode: Mode::Tree,
            column: Column::Total,
            descending: true,
            filter: "0100".into(),
            collapsed: HashSet::from([9]),
            selected: Some(key),
            ..Default::default()
        };
        let mut report = Report {
            dots: 24,
            ..Default::default()
        };
        for (entry, hits) in [(a, 2), (b, 4)] {
            report.routine_code.insert(
                (entry, shared),
                Stats {
                    hits,
                    own: hits * 4,
                    total: hits * 4,
                    min: 4,
                    peak: 4,
                    bytes: [0; 3],
                },
            );
        }
        viewer.inspect(key);
        viewer.rebuild(&report, &DebuggerState::default());
        let mut output = vec![];
        viewer.export(&mut output, &report).unwrap();
        let text = String::from_utf8(output).unwrap();
        assert!(text.starts_with("routine,address,call_site,"));
        assert_eq!(text.lines().count(), 2);
        assert!(
            text.lines()
                .nth(1)
                .unwrap()
                .starts_with("00:0100,00:0200,,2,8,8,")
        );
        viewer.back();
        assert!(viewer.mode == Mode::Tree && viewer.column == Column::Total && viewer.descending);
        assert!(viewer.selected == Some(key));
        assert_eq!(viewer.filter, "0100");
        assert_eq!(viewer.collapsed, HashSet::from([9]));
        assert!(viewer.rows.is_none());
        viewer.inspect(key);
        viewer.new_report();
        assert!(
            viewer.routine.is_none() && viewer.selected.is_none() && viewer.collapsed.is_empty()
        );
    }

    #[test]
    fn direct_callees_merge_across_ancestors_but_keep_banks_separate() {
        let mut report = Report::default();
        let loc = |bank, addr| BreakpointSpec {
            bank: BankMatch::Rom(bank),
            addr,
        };
        let a = loc(0, 0x300);
        let b = loc(1, 0x4000);
        let c = loc(2, 0x4000);
        for (entry, parent, dots) in [
            (a, None, 10),
            (b, Some(0), 50),
            (c, Some(1), 36),
            (a, Some(2), 12),
            (b, Some(3), 28),
            (c, Some(3), 20),
        ] {
            report.paths.push(Node {
                entry,
                parent,
                stats: Stats {
                    hits: 1,
                    own: 4,
                    total: dots,
                    min: dots,
                    peak: dots,
                    ..Default::default()
                },
            });
        }
        let rows = callees(&report, a);
        assert_eq!(rows.len(), 2);
        let s = rows[&b];
        assert_eq!(
            (s.hits, s.own, s.min, s.peak, s.mean()),
            (2, 8, 28, 50, 39.0)
        );
        assert_eq!(rows[&c].total, 20);
    }
}
