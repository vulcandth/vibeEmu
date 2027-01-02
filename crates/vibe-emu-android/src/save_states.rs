use super::*;
use vibe_emu_core::state_store::{Slot, StateStore};
use vibe_emu_frontend::{
    machine::model_label,
    states::{Request, SlotInfo, load_clock},
};

fn snapshot_label(model: Model, dots: u64) -> String {
    let system = model_label(model);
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
            if self.cable.status().in_use() {
                return Err(std::io::Error::other(
                    "Disconnect from network play before using save states.",
                ));
            }
            if self.peripheral_attached() {
                return Err(std::io::Error::other(
                    "Disconnect the serial device before using save states.",
                ));
            }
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
            let store = StateStore::new(root, &self.gb)?
                .with_clock(load_clock(self.keep_clock_running_on_load));
            let request = match operation {
                0 => Request::List,
                1 => Request::Save(slot),
                2 => Request::Load(slot),
                3 => Request::Import(path.to_owned()),
                4 => Request::Export(path.to_owned()),
                _ => return Err(std::io::Error::other("Invalid state operation")),
            };
            if self
                .achievements
                .state_operation(&request, &store, &mut self.gb)?
            {
                self.attach_audio();
                self.copy_frame();
            }
            let rows: Vec<_> = Slot::ALL.into_iter().enumerate().map(|(index, s)| {
                let row = SlotInfo::inspect(&store, s, &self.gb, |meta, snapshot| {
                    // Use the validated frame without advancing or installing it.
                    let preview = &mut self.state_previews[index];
                    for line in snapshot.frame(FrameSource::GameArea).rows() {
                        preview.extend(line.iter().copied().map(super::opaque_pixel));
                    }
                    snapshot_label(meta.model, meta.cycles)
                });
                serde_json::json!({"slot": index + 1, "label": s.label(), "description": row.description,
                    "available": row.available, "present": row.present, "created_unix": row.created_unix})
            }).collect();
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
