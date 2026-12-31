//! Host calls are synchronous. Keep them outside the core lock so the
//! frontend can query geometry and RAM from its callbacks.

use crate::{abi::*, session::Output};
use std::ffi::CStr;
use vibe_emu_core::gameboy::{Buttons, FrameSource};
use vibe_emu_frontend::{machine::EmulationMode, neutralize_opposites};

const MODEL: &CStr = c"vibeemu_model";
const BOOT: &CStr = c"vibeemu_startup";
const BORDER: &CStr = c"vibeemu_sgb_border";
// Game Boy P1 bit order, paired with libretro joypad IDs.
const BUTTONS: [(u32, &CStr); 8] = [
    (7, c"Right"),
    (6, c"Left"),
    (4, c"Up"),
    (5, c"Down"),
    (8, c"A"),
    (0, c"B"),
    (2, c"Select"),
    (3, c"Start"),
];

#[derive(Clone, Copy, Default)]
pub struct Host {
    pub environment: Option<Environment>,
    pub poll: Option<Poll>,
    pub input: Option<Input>,
    pub video: Option<Video>,
    pub sample: Option<Sample>,
    pub batch: Option<Batch>,
}

pub struct Options {
    pub mode: EmulationMode,
    pub boot: bool,
    pub source: FrameSource,
    pub xrgb: bool,
}

impl Host {
    // The command determines the exact type and extent of the object. All
    // callers keep the object and any nested pointers alive through the call.
    unsafe fn send<T>(&self, command: u32, data: *mut T) -> bool {
        self.environment.is_some_and(|callback| {
            // SAFETY: Registration guarantees the frontend callback remains valid.
            unsafe { callback(command, data.cast()) }
        })
    }

    pub fn register(&self) {
        let mut definitions = [
            Variable {
                key: MODEL.as_ptr(),
                value: c"Hardware (restart); Auto|Prefer Color|Prefer Super Game Boy|Game Boy|Pocket|Color|Super Game Boy|Super Game Boy 2|Advance".as_ptr(),
            },
            Variable {
                key: BOOT.as_ptr(),
                value: c"Startup (restart); Built-in|Skip".as_ptr(),
            },
            Variable {
                key: BORDER.as_ptr(),
                value: c"Super Game Boy border (restart); Show|Hide".as_ptr(),
            },
            Variable::default(),
        ];
        // SAFETY: The frontend copies this terminated list. Strings are static.
        unsafe { self.send(SET_VARIABLES, definitions.as_mut_ptr()) };
    }

    fn value(&self, key: &CStr) -> Vec<u8> {
        let mut option = Variable {
            key: key.as_ptr(),
            ..Variable::default()
        };
        // SAFETY: A successful GET_VARIABLE supplies a C string valid until
        // the next environment call. Copy it before querying another key.
        unsafe {
            if self.send(GET_VARIABLE, &mut option) && !option.value.is_null() {
                CStr::from_ptr(option.value).to_bytes().to_vec()
            } else {
                Vec::new()
            }
        }
    }

    pub fn options(&self) -> Options {
        let mode = match self.value(MODEL).as_slice() {
            b"Prefer Color" => EmulationMode::AutoPreferCgb,
            b"Prefer Super Game Boy" => EmulationMode::AutoPreferSgb,
            b"Game Boy" => EmulationMode::ForceDmg,
            b"Pocket" => EmulationMode::ForceMgb,
            b"Color" => EmulationMode::ForceCgb,
            b"Super Game Boy" => EmulationMode::ForceSgb,
            b"Super Game Boy 2" => EmulationMode::ForceSgb2,
            b"Advance" => EmulationMode::ForceAgb,
            _ => EmulationMode::Auto,
        };
        let source = if self.value(BORDER) == b"Hide" {
            FrameSource::GameArea
        } else {
            FrameSource::Display
        };
        let mut format = XRGB8888;
        Options {
            mode,
            boot: self.value(BOOT) != b"Skip",
            source,
            // SAFETY: SET_PIXEL_FORMAT reads one 32-bit enum. The default
            // format for an older frontend is 0RGB1555.
            xrgb: unsafe { self.send(SET_PIXEL_FORMAT, &mut format) },
        }
    }

    pub fn rumble_interface(&self) -> Option<SetRumble> {
        let mut interface = RumbleInterface::default();
        // SAFETY: The frontend fills this C struct synchronously during init.
        if unsafe { self.send(GET_RUMBLE_INTERFACE, &mut interface) } {
            interface.set_rumble_state
        } else {
            None
        }
    }

    pub fn advertise(&self, ports: usize, tilt: bool, descriptors: &[Descriptor]) {
        let mut controls: Vec<_> = (0..ports as u32)
            .flat_map(|port| {
                BUTTONS.map(|(id, name)| InputDescriptor {
                    port,
                    device: JOYPAD,
                    index: 0,
                    id,
                    description: name.as_ptr(),
                })
            })
            .collect();
        if tilt {
            for (id, name) in [(0, c"Tilt X"), (1, c"Tilt Y")] {
                controls.push(InputDescriptor {
                    port: 0,
                    device: ANALOG,
                    index: ANALOG_RIGHT,
                    id,
                    description: name.as_ptr(),
                });
            }
        }
        controls.push(InputDescriptor::default());
        let mut map = MemoryMap {
            descriptors: descriptors.as_ptr(),
            count: descriptors.len() as u32,
        };
        // SAFETY: Descriptors are copied synchronously. Pointers into the
        // session's memory are stable until unload. Control names are static.
        unsafe {
            self.send(SET_INPUT_DESCRIPTORS, controls.as_mut_ptr());
            let mut mapped = self.send(SET_MEMORY_MAPS, &mut map);
            self.send(SET_SUPPORT_ACHIEVEMENTS, &mut mapped);
        }
    }

    /// Sample the right RetroPad stick after the frame's single input poll.
    pub fn tilt(&self) -> [f32; 2] {
        let Some(input) = self.input else {
            return [0.0; 2];
        };
        [0, 1].map(|axis| {
            // SAFETY: Valid RetroPad port, stick and axis. No borrowed data.
            let value = unsafe { input(0, ANALOG, ANALOG_RIGHT, axis) };
            f32::from(value) / 32768.0
        })
    }

    pub fn buttons(&self, active: [bool; 4], ports: usize) -> [Buttons; 4] {
        if let Some(poll) = self.poll {
            // SAFETY: Registered for the current session.
            unsafe { poll() };
        }
        std::array::from_fn(|port| {
            let Some(input) = self.input.filter(|_| active[port] && port < ports) else {
                return Buttons::default();
            };
            let mut state = 0xff;
            for (bit, (id, _)) in BUTTONS.iter().enumerate() {
                // SAFETY: Valid joypad port and button index, no borrowed data.
                if unsafe { input(port as u32, JOYPAD, 0, *id) } != 0 {
                    state &= !(1 << bit);
                }
            }
            Buttons::from_active_low(!neutralize_opposites(!state))
        })
    }

    pub fn present(&self, output: &Output) {
        if let Some(video) = self.video {
            let (data, bytes) = if output.short.is_empty() {
                (output.pixels.as_ptr().cast(), 4)
            } else {
                (output.short.as_ptr().cast(), 2)
            };
            // SAFETY: The active buffer holds exactly width × height native
            // pixels in the negotiated format until the callback returns.
            unsafe {
                video(
                    data,
                    output.width,
                    output.height,
                    output.width as usize * bytes,
                )
            };
        }
        let mut samples = output.samples.as_slice();
        if let Some(batch) = self.batch {
            while !samples.is_empty() {
                // SAFETY: The interleaved buffer contains whole stereo frames.
                let count = unsafe { batch(samples.as_ptr(), samples.len() / 2) };
                if count == 0 || count >= samples.len() / 2 {
                    break;
                }
                samples = &samples[count * 2..];
            }
        } else if let Some(single) = self.sample {
            for pair in samples.as_chunks::<2>().0 {
                // SAFETY: The registered callback accepts two signed samples.
                unsafe { single(pair[0], pair[1]) };
            }
        }
    }
}
