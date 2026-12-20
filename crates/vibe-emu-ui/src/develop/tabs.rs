//! One set of destinations for pointer and menu-driven docking. Work with the
//! finished dock so the hit test, preview and release use this frame's geometry.
use crate::{
    desktop,
    develop_layout::{DevelopLayout, Panel},
};
use eframe::egui::{self, PointerButton, Pos2, Rect, Response};
use egui_dock::{DockState, NodePath, Split, TabIndex, TabInsert, TabPath};

type Button = (Panel, Response);
type Destination = (NodePath, TabInsert);

pub(super) fn finish(ui: &egui::Ui, layout: &mut DevelopLayout, buttons: Vec<Button>) {
    let ctx = ui.ctx();
    let mut moving = None;
    for (panel, response) in &buttons {
        let Some(path) = layout.dock.find_tab(panel) else {
            continue;
        };
        if response.double_clicked() {
            layout.maximized = Some(*panel);
        }
        desktop::menu::context_menu(response, |ui| menu(ui, layout, *panel, path));
        if response.dragged_by(PointerButton::Primary)
            || response.drag_stopped_by(PointerButton::Primary)
        {
            moving = Some((*panel, path));
        } else {
            response
                .clone()
                .on_hover_cursor(egui::CursorIcon::Grab)
                .on_hover_text(
                    "Drag to rearrange. Double-click to maximize. Right-click for options.",
                );
        }
    }
    let Some((panel, path)) = moving else { return };
    let Some(pos) = ctx.pointer_interact_pos() else {
        return;
    };
    ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
    let Some((destination, preview)) = drop_target(&layout.dock, &buttons, path, pos) else {
        return;
    };
    if ui.input(|i| i.pointer.primary_released()) {
        place(layout, panel, destination);
        ctx.request_repaint();
    } else {
        let color = ui.visuals().hyperlink_color;
        ui.painter().rect(
            preview,
            0.0,
            color.gamma_multiply(0.17),
            (2.0, color),
            egui::StrokeKind::Inside,
        );
    }
}

fn place(layout: &mut DevelopLayout, panel: Panel, destination: Destination) {
    if let Some(source) = layout.dock.find_tab(&panel) {
        layout.dock.move_tab(source, destination);
        // Removing the final tab can renumber an entire subtree.
        layout.focus(panel);
    }
}

fn menu(ui: &mut egui::Ui, layout: &mut DevelopLayout, panel: Panel, path: TabPath) {
    let here = path.node_path();
    let count = layout.dock[here].tabs_count();
    let mut destination = None;
    if ui.button("Open in separate window").clicked() {
        layout.pending_float = Some(panel);
        ui.close();
    }
    if ui.button("Maximize panel").clicked() {
        layout.maximized = Some(panel);
        ui.close();
    }
    if count > 1 {
        ui.separator();
        for (label, index) in [
            ("Move tab left", path.tab.0.checked_sub(1)),
            (
                "Move tab right",
                (path.tab.0 + 1 < count).then_some(path.tab.0 + 1),
            ),
        ] {
            if ui
                .add_enabled(index.is_some(), egui::Button::new(label))
                .clicked()
            {
                destination = index.map(|i| (here, TabInsert::Insert(TabIndex(i))));
            }
        }
        for (label, side) in [("Split right", Split::Right), ("Split below", Split::Below)] {
            if ui.button(label).clicked() {
                destination = Some((here, TabInsert::Split(side)));
            }
        }
    }
    if layout.dock.iter_leaves().any(|(node, _)| node != here) {
        ui.separator();
        desktop::menu::text_submenu(ui, "Group with", |ui| {
            for (node, leaf) in layout.dock.iter_leaves() {
                if node != here && ui.button(leaf.tabs[leaf.active.0].title()).clicked() {
                    destination = Some((node, TabInsert::Append));
                    ui.close();
                }
            }
        });
    }
    ui.separator();
    if ui.button("Close panel").clicked() {
        layout.set_visible(panel, false);
        ui.close();
    } else if let Some(destination) = destination {
        place(layout, panel, destination);
        ui.close();
        ui.ctx().request_repaint();
    }
}

fn drop_target(
    dock: &DockState<Panel>,
    buttons: &[Button],
    from: TabPath,
    pos: Pos2,
) -> Option<(Destination, Rect)> {
    let (node, leaf) = dock
        .iter_leaves()
        .find(|(_, leaf)| leaf.rect.contains(pos))?;
    let same = node == from.node_path();
    if same && leaf.tabs.len() == 1 {
        return None;
    }
    if pos.y < leaf.viewport.top() {
        let mut edge = leaf.rect.left();
        let mut at = leaf.tabs.len();
        for (i, tab) in leaf.tabs.iter().enumerate() {
            let (_, response) = buttons.iter().find(|(panel, _)| panel == tab)?;
            if pos.x < response.rect.center().x {
                edge = response.rect.left();
                at = i;
                break;
            }
            edge = response.rect.right();
        }
        if same && from.tab.0 < at {
            at -= 1;
        }
        if same && from.tab.0 == at {
            return None;
        }
        let marker = Rect::from_x_y_ranges(
            edge - 1.5..=edge + 1.5,
            leaf.rect.top()..=leaf.viewport.top(),
        );
        return Some(((node, TabInsert::Insert(TabIndex(at))), marker));
    }
    let rect = leaf.viewport;
    let delta = (pos - rect.center()) / rect.size();
    let mut preview = rect;
    let insert = if delta.abs().max_elem() < 0.28 {
        if same {
            return None;
        }
        TabInsert::Append
    } else if delta.x.abs() > delta.y.abs() {
        if delta.x < 0.0 {
            preview.max.x = rect.center().x;
            TabInsert::Split(Split::Left)
        } else {
            preview.min.x = rect.center().x;
            TabInsert::Split(Split::Right)
        }
    } else if delta.y < 0.0 {
        preview.max.y = rect.center().y;
        TabInsert::Split(Split::Above)
    } else {
        preview.min.y = rect.center().y;
        TabInsert::Split(Split::Below)
    };
    Some(((node, insert), preview))
}
