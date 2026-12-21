//! Keep a stable listing while the other inspectors sample a running machine.
use super::*;

#[derive(Default)]
pub(crate) struct Inspection {
    /// A single immutable mapping, instruction image and PC until the next stop.
    /// Both docked and detached listings share it.
    pub(crate) listing: Option<Arc<UiSnapshot>>,
    drawn: Panes,
    last: Option<Instant>,
    pending: Option<mpsc::Receiver<UiSnapshot>>,
}

#[derive(Default)]
struct Panes {
    memory: bool,
    code: bool,
    live: bool,
}

impl Inspection {
    pub(super) fn draw(&mut self, panel: Panel) {
        match panel {
            Panel::Disassembly => self.drawn.code = true,
            Panel::Memory => self.drawn.memory = true,
            Panel::Video | Panel::Sound => self.drawn.live = true,
            _ => {}
        }
    }
}

impl VibeEmuApp {
    /// A visible memory grid needs the address space. A video or audio probe
    /// only needs the cheap device readings and mapping for navigation.
    pub(crate) fn refresh_inspectors(&mut self, ctx: &egui::Context) {
        if self.current_rom_path.is_none() || !self.debug_menu_visible() {
            self.inspection = Inspection::default();
            // Keep the last stop available to the Play status menu. Discard
            // older running data so reopening a tool takes a new sample.
            if !self.paused {
                self.debugger_snapshot = None;
            }
            return;
        }
        let inspection = &mut self.inspection;
        let drawn = std::mem::take(&mut inspection.drawn);
        let stopped = self.paused || self.focus_paused;
        if self.paused {
            inspection.listing = None;
        }
        if stopped {
            inspection.pending = None;
        } else if let Some(reply) = inspection.pending.take() {
            match reply.try_recv() {
                Ok(snapshot) => {
                    self.debugger_snapshot = Some(Arc::new(snapshot));
                    inspection.last = Some(Instant::now());
                }
                Err(mpsc::TryRecvError::Empty) => {
                    inspection.pending = Some(reply);
                    ctx.request_repaint_after(FRAME_TIME);
                    return;
                }
                Err(mpsc::TryRecvError::Disconnected) => {}
            }
        }

        let memory = stopped || drawn.memory || (drawn.code && inspection.listing.is_none());
        let snapshot = self.debugger_snapshot.as_ref();
        let needs_image = memory && snapshot.is_none_or(|s| s.debugger.mem_image.is_none());
        // Registers, stack and the hex grid remain readable at a lower
        // cadence. Graphics and sound can follow every displayed picture.
        if !stopped
            && !drawn.live
            && !needs_image
            && snapshot.is_some()
            && inspection
                .last
                .is_some_and(|t| t.elapsed() < Duration::from_millis(30))
        {
            return;
        }

        if let Ok(gb) = self.gb.try_lock() {
            if stopped
                && snapshot.is_some_and(|s| {
                    s.debugger.paused == self.paused
                        && s.cpu.dots == gb.elapsed_dots()
                        && s.debugger.mem_image.is_some()
                        && s.ppu.dmg_colors == gb.inspect().dmg_palette()
                        && s.sound.is_some() == gb.inspect().audio_monitor().is_some()
                })
            {
                return;
            }
            self.debugger_snapshot = Some(Arc::new(UiSnapshot::capture(&gb, self.paused, memory)));
            inspection.last = Some(Instant::now());
        } else {
            // At unlimited speed the worker may immediately reacquire the
            // machine on every frame. Ask it for one sample at a boundary
            // instead of stalling input or starving a newly opened viewer.
            if !stopped {
                let (send, recv) = mpsc::channel();
                if self
                    .emu_tx
                    .send(EmuCommand::Inspect {
                        memory,
                        reply: send,
                    })
                    .is_ok()
                {
                    inspection.pending = Some(recv);
                }
            }
            ctx.request_repaint_after(FRAME_TIME);
        }
    }
}
