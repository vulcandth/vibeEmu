//! vibeEmu as a libretro v1 core. The frontend owns one session per
//! loaded library and serializes calls, including access to memory buffers.
//! Handles never borrow cartridge or save data from the host after a call.
#![deny(unsafe_op_in_unsafe_fn)]

mod abi;
mod host;
mod memory;
mod session;

use abi::*;
use host::Host;
use session::{CAPACITY, Output, Session};
use std::{
    ffi::{c_char, c_void},
    panic::{AssertUnwindSafe, catch_unwind},
    ptr, slice,
    sync::{LazyLock, Mutex, MutexGuard},
};

struct Runtime {
    host: Host,
    session: Option<Session>,
    failed: bool,
    active: [bool; 4],
    output: Output,
    set_rumble: Option<SetRumble>,
    strength: u16,
}

impl Default for Runtime {
    fn default() -> Self {
        Self {
            host: Host::default(),
            session: None,
            failed: false,
            active: [true; 4],
            output: Output::default(),
            set_rumble: None,
            strength: 0,
        }
    }
}

impl Runtime {
    fn running(&mut self) -> Option<&mut Session> {
        if self.failed {
            None
        } else {
            self.session.as_mut()
        }
    }
}

fn runtime() -> MutexGuard<'static, Runtime> {
    static STATE: LazyLock<Mutex<Runtime>> = LazyLock::new(Default::default);
    STATE.lock().unwrap_or_else(|poison| {
        let mut state = poison.into_inner();
        // A frontend can cache descriptor pointers until unload. Stop
        // running the faulty machine, but retain all published memory.
        state.failed = true;
        STATE.clear_poison();
        state
    })
}

// Never unwind across C. A poisoned session stays inert until unload.
fn guarded<T: Default>(f: impl FnOnce() -> T) -> T {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or_else(|_| {
        rumble(0);
        T::default()
    })
}

#[unsafe(no_mangle)]
extern "C" fn retro_api_version() -> u32 {
    1
}

#[unsafe(no_mangle)]
extern "C" fn retro_get_region() -> u32 {
    0
} // NTSC

#[unsafe(no_mangle)]
extern "C" fn retro_set_environment(callback: Option<Environment>) {
    let host = {
        let mut state = runtime();
        state.host.environment = callback;
        state.host
    };
    host.register();
}

macro_rules! register {
    ($name:ident, $field:ident, $ty:ty) => {
        #[unsafe(no_mangle)]
        extern "C" fn $name(callback: Option<$ty>) {
            runtime().host.$field = callback;
        }
    };
}

register!(retro_set_video_refresh, video, Video);
register!(retro_set_audio_sample, sample, Sample);
register!(retro_set_audio_sample_batch, batch, Batch);
register!(retro_set_input_poll, poll, Poll);
register!(retro_set_input_state, input, Input);

// The cartridge has one motor. Route it to the first RetroPad and
// release the lock before any callback, including a stop on teardown.
fn rumble(strength: u16) {
    let callback = {
        let mut state = runtime();
        if state.strength == strength {
            return;
        }
        state.strength = strength;
        state.set_rumble
    };
    if let Some(set) = callback {
        // SAFETY: The optional function is valid between init and deinit.
        unsafe { set(0, RUMBLE_STRONG, strength) };
    }
}

#[unsafe(no_mangle)]
extern "C" fn retro_set_controller_port_device(port: u32, device: u32) {
    let enabled = matches!(device & 0xff, JOYPAD | ANALOG);
    if let Some(active) = runtime().active.get_mut(port as usize) {
        *active = enabled;
    }
    if port == 0 && !enabled {
        rumble(0);
    }
}

#[unsafe(no_mangle)]
extern "C" fn retro_init() {
    let host = runtime().host;
    let set_rumble = host.rumble_interface();
    let mut state = runtime();
    state.active = [true; 4];
    state.set_rumble = set_rumble;
}

#[unsafe(no_mangle)]
extern "C" fn retro_deinit() {
    rumble(0);
    *runtime() = Runtime::default();
}

#[unsafe(no_mangle)]
unsafe extern "C" fn retro_get_system_info(out: *mut Info) {
    if !out.is_null() {
        let version = concat!(env!("CARGO_PKG_VERSION"), "\0");
        // SAFETY: The ABI provides writable storage. All three pointers
        // refer to static, zero-terminated strings in this library.
        unsafe {
            out.write(Info {
                name: c"vibeEmu".as_ptr(),
                version: version.as_ptr().cast(),
                extensions: c"gb|gbc|dmg|sgb".as_ptr(),
                need_fullpath: false,
                block_extract: false,
            })
        }
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn retro_get_system_av_info(out: *mut Av) {
    if !out.is_null() {
        let av = runtime().running().map(|s| s.av()).unwrap_or_default();
        // SAFETY: The frontend supplies an output object of the C layout.
        unsafe { out.write(av) }
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn retro_load_game(game: *const Game) -> bool {
    guarded(|| {
        // SAFETY: The non-null input struct and content live for this call.
        let Some(game) = (unsafe { game.as_ref() }) else {
            return false;
        };
        if game.data.is_null() || !(0x150..=32 * 1024 * 1024).contains(&game.size) {
            return false;
        }
        let host = {
            let state = runtime();
            if state.session.is_some() || state.failed {
                return false;
            }
            state.host
        };
        // SAFETY: libretro supplies size readable bytes for in-memory loads.
        let bytes = unsafe { slice::from_raw_parts(game.data.cast::<u8>(), game.size) };
        let Some(session) = Session::new(bytes, host.options()) else {
            return false;
        };
        let ports = session.ports;
        let tilt = session.uses_tilt();
        let map = session.memory.descriptors();
        runtime().session = Some(session);
        host.advertise(ports, tilt, &map);
        true
    })
}

#[unsafe(no_mangle)]
extern "C" fn retro_unload_game() {
    rumble(0);
    let mut state = runtime();
    state.session = None;
    state.failed = false;
    state.output = Output::default();
}

#[unsafe(no_mangle)]
extern "C" fn retro_reset() {
    rumble(0);
    guarded(|| {
        if let Some(session) = runtime().running() {
            session.reset();
        }
    })
}

#[unsafe(no_mangle)]
extern "C" fn retro_run() {
    guarded(|| {
        let (host, active, ports, motion) = {
            let state = runtime();
            if state.failed {
                return;
            }
            let Some(session) = &state.session else {
                return;
            };
            (state.host, state.active, session.ports, session.uses_tilt())
        };
        let buttons = host.buttons(active, ports);
        let tilt = if motion && active[0] {
            host.tilt()
        } else {
            [0.0; 2]
        };
        let output = {
            let mut state = runtime();
            let mut output = std::mem::take(&mut state.output);
            let Some(session) = state.running() else {
                return;
            };
            session.run(buttons, tilt, &mut output);
            output
        };
        rumble(if active[0] { output.rumble } else { 0 });
        host.present(&output);
        runtime().output = output;
    })
}

#[unsafe(no_mangle)]
extern "C" fn retro_serialize_size() -> usize {
    if runtime().running().is_some() {
        CAPACITY
    } else {
        0
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn retro_serialize(data: *mut c_void, size: usize) -> bool {
    guarded(|| {
        if data.is_null() || size < CAPACITY {
            return false;
        }
        let Some(bytes) = runtime().running().and_then(Session::save) else {
            return false;
        };
        if bytes.len() > CAPACITY {
            return false;
        }
        let out = data.cast::<u8>();
        // SAFETY: The caller supplies at least CAPACITY writable bytes,
        // distinct from our own allocation. Initialize padding for rewind.
        unsafe {
            ptr::copy_nonoverlapping(bytes.as_ptr(), out, bytes.len());
            out.add(bytes.len()).write_bytes(0, CAPACITY - bytes.len());
        }
        true
    })
}

#[unsafe(no_mangle)]
unsafe extern "C" fn retro_unserialize(data: *const c_void, size: usize) -> bool {
    guarded(|| {
        if data.is_null() || size > CAPACITY {
            return false;
        }
        // SAFETY: The frontend owns this read-only buffer for the call.
        let bytes = unsafe { slice::from_raw_parts(data.cast::<u8>(), size) };
        let loaded = runtime().running().is_some_and(|s| s.load(bytes));
        if loaded {
            rumble(0);
        }
        loaded
    })
}

fn memory(id: u32) -> (*mut c_void, usize) {
    runtime()
        .session
        .as_ref()
        .map(|s| s.memory.get(id))
        .unwrap_or_default()
}

#[unsafe(no_mangle)]
extern "C" fn retro_get_memory_data(id: u32) -> *mut c_void {
    memory(id).0
}

#[unsafe(no_mangle)]
extern "C" fn retro_get_memory_size(id: u32) -> usize {
    memory(id).1
}

// The v1 ABI requires this symbol even without special content.
#[unsafe(no_mangle)]
extern "C" fn retro_load_game_special(_kind: u32, _games: *const Game, _count: usize) -> bool {
    false
}

#[unsafe(no_mangle)]
extern "C" fn retro_cheat_reset() {
    guarded(|| {
        if let Some(session) = runtime().running() {
            session.clear_cheats();
        }
    });
}

#[unsafe(no_mangle)]
unsafe extern "C" fn retro_cheat_set(index: u32, enabled: bool, code: *const c_char) {
    guarded(|| {
        if let Some(session) = runtime().running() {
            let input = if enabled && !code.is_null() {
                // SAFETY: libretro supplies a terminated string for this call.
                // Parse it now. No pointer to the host's text survives the call.
                unsafe { std::ffi::CStr::from_ptr(code) }.to_str().ok()
            } else {
                None
            };
            session.set_cheat(index, input);
        }
    });
}

#[cfg(test)]
mod tests;
