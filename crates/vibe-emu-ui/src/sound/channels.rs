//! One set of channel controls and destinations for the grid and compact rows.
use super::{Mix, Snapshot, scope::Scope};
use crate::desktop::{self, TraceColor};
use eframe::egui::{Align, Layout, RichText, Ui, vec2};
use std::ops::RangeInclusive;

pub(super) enum Link {
    Memory(RangeInclusive<u16>),
    Watch(RangeInclusive<u16>),
    Writes(RangeInclusive<u16>),
}

struct Channel {
    title: &'static str,
    color: TraceColor,
    registers: RangeInclusive<u16>,
}

const CHANNELS: [Channel; 4] = [
    Channel {
        title: "Pulse 1",
        color: TraceColor::Cyan,
        registers: 0xff10..=0xff14,
    },
    Channel {
        title: "Pulse 2",
        color: TraceColor::Lime,
        registers: 0xff16..=0xff19,
    },
    Channel {
        title: "Wave",
        color: TraceColor::Amber,
        registers: 0xff1a..=0xff1e,
    },
    Channel {
        title: "Noise",
        color: TraceColor::Violet,
        registers: 0xff20..=0xff23,
    },
];

impl Channel {
    fn menu(&self, scope: &Scope, link: &mut Option<Link>) {
        desktop::menu::context_menu(&scope.response, |ui| {
            if ui.button("Show registers in Memory").clicked() {
                *link = Some(Link::Memory(self.registers.clone()));
            }
            if self.registers.contains(&0xff1a) && ui.button("Show wave RAM").clicked() {
                *link = Some(Link::Memory(0xff30..=0xff3f));
            }
            if ui.button("Filter writes in Event Viewer").clicked() {
                *link = Some(Link::Writes(self.registers.clone()));
            }
            if ui.button("Watch writes…").clicked() {
                *link = Some(Link::Watch(self.registers.clone()));
            }
        });
    }

    fn show(
        &self,
        ui: &mut Ui,
        ch: usize,
        data: &Snapshot,
        mix: &mut Mix,
        sample: Option<u8>,
        compact: bool,
    ) -> Scope {
        let ink = self.color.ink(ui);
        let mut controls = |ui: &mut Ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                mix.controls(ui, ch);
            });
        };
        let title = |ui: &mut Ui| {
            ui.strong(self.title).on_hover_ui(|ui| {
                ui.label(data.detail(ch));
                ui.label(data.register_detail(ch));
                ui.label(format!("Level {}/15   {}", data.levels[ch], data.route(ch)));
                ui.weak("Right-click the trace for registers and write events.");
            });
        };
        if compact {
            let height = ui.available_height();
            let labels = desktop::button_width(ui, &["Mute     Solo"], 90.0) + 20.0;
            return ui
                .horizontal_centered(|ui| {
                    ui.allocate_ui_with_layout(
                        vec2(labels, height),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.spacing_mut().item_spacing.y = 0.0;
                            ui.scope(|ui| {
                                ui.spacing_mut().interact_size.y = 16.0;
                                ui.horizontal(|ui| {
                                    title(ui);
                                    if let Some(value) = sample {
                                        ui.colored_label(ink, value.to_string());
                                    } else {
                                        ui.weak(data.route(ch));
                                    }
                                });
                            });
                            ui.horizontal(controls);
                        },
                    );
                    Scope::allocate(ui, height, ink, self.title)
                })
                .inner;
        }
        ui.horizontal(|ui| {
            title(ui);
            if let Some(value) = sample {
                ui.colored_label(ink, format!("Value {value}"));
            }
            controls(ui);
        });
        let height =
            ui.available_height() - ui.spacing().item_spacing.y - ui.spacing().interact_size.y;
        let scope = Scope::allocate(ui, height, ink, self.title);
        ui.horizontal(|ui| {
            ui.label(RichText::new(data.detail(ch)).color(ink))
                .on_hover_text(data.register_detail(ch));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.weak(data.route(ch))
                    .on_hover_text("Stereo routing in NR51");
                ui.label(format!("{}/15", data.levels[ch]))
                    .on_hover_text(data.register_detail(ch));
            });
        });
        scope
    }
}

pub(super) fn layout(
    ui: &mut Ui,
    data: &Snapshot,
    mix: &mut Mix,
    sample: Option<[u8; 4]>,
    link: &mut Option<Link>,
) -> Vec<Scope> {
    let width = ui.available_width().max(244.0);
    let height = ui.available_height();
    let columns = if width >= 1040.0 && height < 300.0 {
        4
    } else if width >= 526.0 {
        2
    } else {
        1
    };
    let rows = 4 / columns;
    let compact = height < 98.0 * rows as f32;
    let gap = if compact {
        vec2(8.0, 2.0)
    } else {
        vec2(16.0, 10.0)
    };
    let min = if compact { 40.0 } else { 92.0 };
    let cell = vec2(
        ((width + gap.x) / columns as f32 - gap.x).floor(),
        ((height + gap.y) / rows as f32 - gap.y).floor().max(min),
    );
    let mut scopes = Vec::with_capacity(4);
    let spacing = ui.spacing().item_spacing;
    ui.spacing_mut().item_spacing = gap;
    for row in 0..rows {
        ui.horizontal_top(|ui| {
            for col in 0..columns {
                let ch = row * columns + col;
                ui.allocate_ui_with_layout(cell, Layout::top_down(Align::Min), |ui| {
                    ui.spacing_mut().item_spacing = spacing;
                    let channel = &CHANNELS[ch];
                    let scope = ui
                        .push_id(ch, |ui| {
                            channel.show(ui, ch, data, mix, sample.map(|s| s[ch]), compact)
                        })
                        .inner;
                    channel.menu(&scope, link);
                    scopes.push(scope);
                });
            }
        });
    }
    scopes
}
