use eframe::egui;
use vibe_emu_core::watchpoints::{Watchpoint, WatchpointHit, WatchpointTrigger};

/// Signal a change to the machine's rules only when the selected rule changes.
pub(crate) fn enable_button(
    ui: &mut egui::Ui,
    selected: Option<&mut Watchpoint>,
    enabled: bool,
) -> egui::Response {
    let mut response = ui.button(if enabled { "Enable" } else { "Disable" });
    if response.clicked()
        && let Some(point) = selected
        && point.enabled != enabled
    {
        point.enabled = enabled;
        response.mark_changed();
    }
    response
}

#[derive(Debug, Default, Clone)]
pub struct WatchpointsState {
    watchpoints: Vec<Watchpoint>,
    selected: Option<usize>,
    pending_sync: bool,
    status_line: Option<String>,
}

#[derive(Debug, Default, Clone)]
pub struct WatchpointsUiActions {
    pub watchpoints_updated: bool,
    pub watchpoints: Vec<Watchpoint>,
}

impl WatchpointsState {
    pub fn take_actions(&mut self) -> WatchpointsUiActions {
        let updated = std::mem::take(&mut self.pending_sync);
        WatchpointsUiActions {
            watchpoints_updated: updated,
            watchpoints: if updated {
                self.watchpoints.clone()
            } else {
                Vec::new()
            },
        }
    }

    pub fn note_watchpoint_hit(&mut self, hit: &WatchpointHit) {
        let label = match hit.trigger {
            WatchpointTrigger::Read => "read",
            WatchpointTrigger::Write => "write",
            WatchpointTrigger::Execute => "execute",
            WatchpointTrigger::Jump => "jump",
        };
        self.status_line = Some(format!("Watchpoint hit: {} at {:04X}", label, hit.addr));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vibe_emu_core::{Cartridge, GameBoy};

    #[test]
    fn clicking_disable_and_enable_updates_the_running_watchpoint() {
        let mut rom = vec![0; 0x8000];
        rom[0x100..0x102].copy_from_slice(&[0x18, 0xfe]); // JR back to the watchpoint.
        let mut gb = GameBoy::default();
        gb.load_cart(Cartridge::from_bytes(rom));
        let mut points = vec![Watchpoint {
            id: 1,
            enabled: true,
            range: 0x100..=0x100,
            on_execute: true,
            on_jump: false,
            on_read: false,
            on_write: false,
            value_match: None,
            message: None,
        }];
        gb.set_watchpoints(points.clone());
        assert_eq!(gb.step().hit.unwrap().id, 1);

        let ctx = egui::Context::default();
        let mut draw = |events, gb: &mut GameBoy| {
            let mut changed = false;
            let mut centers = [egui::Pos2::ZERO; 2];
            ctx.run_ui(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ui| {
                    ui.horizontal(|ui| {
                        for (i, enabled) in [false, true].into_iter().enumerate() {
                            let response = enable_button(ui, points.first_mut(), enabled);
                            centers[i] = response.rect.center();
                            changed |= response.changed();
                        }
                    });
                    if changed {
                        gb.set_watchpoints(points.clone());
                    }
                },
            )
            .textures_delta
            .clear();
            (centers, changed)
        };
        let (centers, _) = draw(vec![], &mut gb);
        for (button, expect_change, expect_hit) in
            [(0, true, false), (0, false, false), (1, true, true)]
        {
            let pos = centers[button];
            let mut changed = false;
            for pressed in [true, false] {
                let events = vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: Default::default(),
                    },
                ];
                changed |= draw(events, &mut gb).1;
            }
            assert_eq!(changed, expect_change);
            assert_eq!(gb.step().hit.is_some(), expect_hit);
        }
    }
}
