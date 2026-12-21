use super::*;
use vibe_emu_core::state_store::{Slot, StateStore};

fn snapshot_label(model: Model, dots: u64) -> String {
    let system = match model {
        Model::Dmg(_) => "Game Boy",
        Model::Cgb(_) => "Game Boy Color",
        Model::Mgb => "Game Boy Pocket",
        Model::Sgb => "Super Game Boy",
        Model::Sgb2 => "Super Game Boy 2",
        Model::Agb0 | Model::Agb => "Game Boy Advance",
    };
    let seconds = dots / u64::from(model.clock_hz());
    format!(
        "{system} · {}:{:02}:{:02}",
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60,
    )
}

impl EmulatorHandle {
    pub(crate) fn state_operation(
        &mut self,
        root: &std::path::Path,
        operation: i32,
        slot: i32,
        path: &std::path::Path,
    ) -> serde_json::Value {
        // Never show an old image for a deleted, unreadable or incompatible slot.
        self.state_previews.iter_mut().for_each(Vec::clear);
        let result = (|| -> std::io::Result<_> {
            if operation == 0 {
                match std::fs::metadata(root) {
                    Ok(metadata) if !metadata.is_dir() => {
                        return Err(std::io::Error::other("State directory is not a folder"));
                    }
                    Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
                    _ => {}
                }
            }
            let slot = match slot {
                1..=10 => Slot::Number(slot as u8),
                11 => Slot::Quick,
                12 => Slot::Recovery,
                _ => return Err(std::io::Error::other("Invalid state slot")),
            };
            let store = StateStore::new(root, &self.gb)?;
            match operation {
                0 => {}
                1 => store.save(&self.gb, slot)?,
                2 => store.load(&mut self.gb, slot)?,
                3 => store.import(&mut self.gb, path)?,
                4 => store.export(&self.gb, path)?,
                _ => return Err(std::io::Error::other("Invalid state operation")),
            }
            if matches!(operation, 2 | 3) {
                self.audio = self.gb.enable_audio(44_100);
                for player in 0..4 {
                    self.gb.restore_buttons(
                        crate::Player::from_index(player).unwrap(),
                        crate::Buttons::default(),
                    );
                }
                self.copy_frame();
            }
            let rows: Vec<_> = Slot::ALL.into_iter().map(|s| {
                let id = match s { Slot::Number(n) => n, Slot::Quick => 11, Slot::Recovery => 12 };
                let mut present = false;
                let mut created = 0;
                let (description, available) = match store.metadata(s) {
                    Ok(Some(m)) => {
                        present = true;
                        created = m.created_unix;
                        // A header alone cannot establish machine/boot compatibility.
                        match vibe_emu_core::state_store::read(&store.path(s)?)
                            .and_then(|bytes| self.gb.prepare_state(&bytes)) {
                            Ok(snapshot) => {
                                // We already decode for validation. Reuse that frame, without advancing
                                // either game, opening a second copy or writing sidecar files.
                                let preview = &mut self.state_previews[usize::from(id) - 1];
                                let frame = snapshot.frame(FrameSource::GameArea);
                                for row in frame.rows() {
                                    preview.extend(row.iter().copied().map(super::opaque_pixel));
                                }
                                (snapshot_label(m.model, m.cycles), true)
                            }
                            Err(e) => (format!("Unavailable: {e}"), false),
                        }
                    }
                    Ok(None) => ("Empty".into(), false),
                    Err(e) => {
                        // An unreadable store must not look like "no saves" at launch.
                        present = true;
                        (format!("Unavailable: {e}"), false)
                    }
                };
                Ok(serde_json::json!({"slot": id, "label": s.label(), "description": description,
                    "available": available, "present": present, "created_unix": created}))
            }).collect::<std::io::Result<_>>()?;
            Ok(rows)
        })();
        match result {
            Ok(rows) => serde_json::json!({"ok": true, "message": if matches!(operation, 2 | 3) {
                "State loaded, including cartridge SRAM. Recovery contains the pre-load state."
            } else { "Ready. Save states include all cartridge SRAM." }, "rows": rows}),
            Err(e) => serde_json::json!({"ok": false, "message": e.to_string()}),
        }
    }
}
