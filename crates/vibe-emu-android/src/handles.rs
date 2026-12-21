//! Java owns opaque positive IDs. The registry lock protects the ID counter and table.
//! Frame, audio and filesystem work take the individual emulator's lock.
use super::{EmulationMode, EmulatorHandle};
use std::{
    collections::HashMap,
    sync::{Arc, LazyLock, Mutex},
};

type Entry = Arc<Mutex<Option<Box<EmulatorHandle>>>>;

#[derive(Default)]
struct Registry {
    last_id: i64,
    entries: HashMap<i64, Entry>,
}

static REGISTRY: LazyLock<Mutex<Registry>> = LazyLock::new(Mutex::default);

pub(super) fn create(mode: EmulationMode) -> Option<i64> {
    let entry = Arc::new(Mutex::new(Some(Box::new(EmulatorHandle::new(mode)))));
    let mut registry = REGISTRY.lock().ok()?;
    // Refuse exhaustion rather than reassigning a stale Java handle.
    let id = registry.last_id.checked_add(1)?;
    registry.last_id = id;
    registry.entries.insert(id, entry);
    Some(id)
}

pub(super) fn with<T>(id: i64, f: impl FnOnce(&mut EmulatorHandle) -> T) -> Option<T> {
    let entry = REGISTRY.lock().ok()?.entries.get(&id).cloned()?;
    entry.lock().ok()?.as_deref_mut().map(f)
}

fn remove(id: i64) -> Option<Box<EmulatorHandle>> {
    let entry = REGISTRY.lock().ok()?.entries.remove(&id)?;
    // Wait for an in-flight call. A lookup that raced removal will either have
    // finished before this take, or observe the empty entry afterwards.
    entry.lock().ok()?.take()
}

pub(super) fn destroy(id: i64) {
    if let Some(mut emulator) = remove(id) {
        emulator.disable_mobile_adapter();
        emulator.save();
    }
}

pub(super) fn discard(id: i64) {
    // A canceled or already flushed machine must not write to the cartridge
    // file again. A live connection still needs its normal shutdown.
    if let Some(mut emulator) = remove(id) {
        emulator.disable_mobile_adapter();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removing_an_id_retires_outstanding_lookups() {
        let id = create(EmulationMode::Auto).unwrap();
        let entry = REGISTRY.lock().unwrap().entries[&id].clone();
        std::thread::scope(|threads| {
            let active_call = entry.lock().unwrap();
            let close = threads.spawn(move || discard(id));
            // Hold the emulator lock through invalidation to model a JNI call
            // in progress and a second caller that already looked up the ID.
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
            while !REGISTRY
                .try_lock()
                .is_ok_and(|registry| !registry.entries.contains_key(&id))
            {
                assert!(std::time::Instant::now() < deadline);
                std::thread::yield_now();
            }
            assert!(active_call.is_some());
            assert!(with(id, |_| ()).is_none());
            assert!(!close.is_finished());
            drop(active_call);
            close.join().unwrap();
        });
        assert!(entry.lock().unwrap().is_none());
    }
}
