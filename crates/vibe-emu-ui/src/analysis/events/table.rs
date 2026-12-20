//! Fixed columns with a pinned header. Only format the events in the viewport.
use super::*;

use crate::desktop::table::{Column, Columns};

pub(super) const HEIGHT: f32 = 20.0;
const COLUMNS: [Column; 9] = [
    Column::mono("Line", 35.0),
    Column::mono("Dot", 34.0),
    Column::text("Event", 89.0),
    Column::text("Op", 45.0),
    Column::mono("Addr", 51.0),
    Column::mono("Old", 36.0),
    Column::mono("Value", 49.0),
    Column::mono("PC", 86.0),
    Column::text("Details", 185.0),
];

// Keep the bus value visible at the minimum window width. The PC
// remains reachable by scrolling and in each event's hover details.
const COMPACT: [Column; 8] = [
    Column::mono("Line", 34.0),
    Column::mono("Dot", 32.0),
    Column::text("Event", 56.0),
    Column::text("Op", 42.0),
    Column::mono("Addr", 43.0),
    Column::mono("Old", 32.0),
    Column::mono("Value", 45.0),
    COLUMNS[7],
];

fn cells(e: &Event, debugger: &DebuggerState, wide: bool) -> [String; 9] {
    let (op, old, value) = values(e);
    let byte = |v: u8| format!("{v:02X}");
    let (line, dot) = e
        .beam
        .map(|(y, x)| (y.to_string(), x.to_string()))
        .unwrap_or_default();
    let address = if matches!(e.access, Access::Halt(_)) {
        String::new()
    } else {
        format!("{:04X}", e.address)
    };
    [
        line,
        dot,
        register(e).into(),
        op.into(),
        address,
        old.map(byte).unwrap_or_default(),
        value.map(byte).unwrap_or_default(),
        e.source.map(format_address).unwrap_or_default(),
        if wide {
            details(e, debugger)
        } else {
            String::new()
        },
    ]
}

impl Viewer {
    pub(super) fn table(
        &mut self,
        ui: &mut egui::Ui,
        trace: &Trace,
        indices: &[usize],
        debugger: &DebuggerState,
        intent: &mut Option<Intent>,
    ) {
        self.cursor_bar(ui, trace, indices, intent);
        if indices.is_empty() {
            ui.label("No matching events. Try enabling reads or changing the filter.");
            return;
        }
        ui.spacing_mut().item_spacing.y = 0.0;
        let width = ui.available_width();
        let wide = width >= 565.0;
        let compact = width < 430.0;
        let table = Columns {
            columns: if wide {
                &COLUMNS
            } else if compact {
                &COMPACT
            } else {
                &COLUMNS[..8]
            },
            inset: 11.0,
            height: HEIGHT,
        };
        let header = table.reserve_header(ui);
        let mut scroll = egui::ScrollArea::both()
            // While stepping, expose the latest bus access. ScrollArea
            // releases the bottom edge as soon as the user scrolls up.
            .stick_to_bottom(!trace.reached_end && self.selected.is_none())
            .auto_shrink([false, false])
            .id_salt("event_rows");
        // Docking, maximizing and changing viewports can all create a
        // different scroll area. Bring the same event back into view once.
        let viewport = (
            ui.make_persistent_id("event_rows"),
            (ui.available_height() / HEIGHT) as usize,
        );
        let moved = self.last_table.replace(viewport) != Some(viewport);
        if (std::mem::take(&mut self.scroll_to_selection) || moved)
            && let Some(i) = self.selected.and_then(Pick::index)
            && let Ok(n) = indices.binary_search(&i)
        {
            let above = (ui.available_height() * 0.5 / HEIGHT).floor() as usize;
            scroll = scroll.vertical_scroll_offset(n.saturating_sub(above) as f32 * HEIGHT);
        }
        let scroll = scroll.show_rows(ui, HEIGHT, indices.len(), |ui, rows| {
            let width = ui
                .available_width()
                .max(if compact { 375.0 } else { 430.0 });
            for row in rows {
                let i = indices[row];
                let e = &trace.events[i];
                let (rect, response) = ui.allocate_exact_size(vec2(width, HEIGHT), Sense::click());
                if response.clicked() || response.secondary_clicked() {
                    self.pick(ui, trace, Pick::Event(i), false);
                }
                if response.double_clicked()
                    && let Some(pc) = e.source
                {
                    *intent = Some(Intent::Code(pc));
                }
                crate::desktop::paint_row(
                    ui,
                    row,
                    &response,
                    self.selected == Some(Pick::Event(i)),
                );
                let stripe =
                    Rect::from_min_size(rect.min + vec2(1.0, 1.0), vec2(5.0, HEIGHT - 2.0));
                ui.painter()
                    .rect_filled(stripe, 0.0, Source::of(e).ink(ui, register(e)));
                table.row(ui, rect, &cells(e, debugger, wide), true);
                crate::desktop::menu::context_menu(&response, |ui| {
                    self.event_menu(ui, trace.number, e, debugger, intent)
                });
                response.on_hover_text(event_detail(e, debugger));
            }
        });
        table.header(ui, header, &scroll);
    }
}
