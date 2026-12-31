//! One loaded cartridge. Scheduling follows the model clock, including
//! while the LCD is off or a link transfer keeps returning early.
use crate::{
    abi::{Av, Geometry, Timing},
    host::Options,
    memory::Memory,
};
use std::{collections::BTreeMap, time::UNIX_EPOCH};
use vibe_emu_core::{
    Cartridge, GameBoy,
    audio_queue::AudioConsumer,
    cheats::CheatCode,
    gameboy::{Buttons, FrameSource, Player, RunStop},
    save_state::MAX_STATE_BYTES,
};
use vibe_emu_frontend::{audio::CartridgeSpeaker, firmware::built_in, machine::Revisions};

const RATE: u32 = 48_000;
const DOTS: u64 = 70_224;
const HEADER: usize = 12;
const SIGNATURE: &[u8; 4] = b"VEL1";
// The ABI forbids increasing this size during play. The length of the
// portable state varies with live registers, RAM and any SGB transfer.
pub const CAPACITY: usize = HEADER + MAX_STATE_BYTES;

#[derive(Default)]
pub struct Output {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u32>,
    pub short: Vec<u16>,
    pub samples: Vec<i16>,
    pub rumble: u16,
}

impl Output {
    fn capture(&mut self, gb: &GameBoy, source: FrameSource, xrgb: bool) {
        let view = gb.frame(source);
        let (w, h) = view.dimensions();
        self.width = w as u32;
        self.height = h as u32;
        view.copy_to(&mut self.pixels);
        self.short.clear();
        if !xrgb {
            self.short.extend(self.pixels.iter().map(|&rgb| {
                (((rgb >> 9) & 0x7c00) | ((rgb >> 6) & 0x03e0) | ((rgb >> 3) & 31)) as u16
            }));
        }
    }
}

pub struct Session {
    gb: Box<GameBoy>,
    audio: AudioConsumer,
    speaker: CartridgeSpeaker,
    options: Options,
    overshoot: u64,
    cheats: BTreeMap<u32, Vec<CheatCode>>,
    pub ports: usize,
    pub memory: Memory,
}

impl Session {
    pub fn new(rom: &[u8], options: Options) -> Option<Self> {
        let cart = Cartridge::try_from_bytes(rom.to_vec()).ok()?;
        let mut gb = options
            .mode
            .start(Some(cart), Revisions::from_indices(2, 5), |model, _| {
                Ok(options.boot.then(|| built_in(model).to_vec()))
            })
            .ok()?
            .machine;
        let ports = if gb.model().is_sgb() { 4 } else { 1 };
        let audio = gb.enable_audio(RATE);
        let memory = Memory::new(&gb);
        Some(Self {
            gb,
            audio,
            speaker: CartridgeSpeaker::default(),
            options,
            overshoot: 0,
            cheats: BTreeMap::new(),
            ports,
            memory,
        })
    }

    pub fn clear_cheats(&mut self) {
        self.cheats.clear();
        self.gb.set_cheats(&[]);
    }

    pub fn set_cheat(&mut self, index: u32, input: Option<&str>) {
        // Indices can be sparse. Replacing a slot with malformed text must
        // neither keep a stale rule running nor apply half a group.
        if let Some(codes) = input.and_then(|s| vibe_emu_frontend::cheats::parse_group(s).ok()) {
            self.cheats.insert(index, codes);
        } else {
            self.cheats.remove(&index);
        }
        let codes: Vec<_> = self.cheats.values().flatten().copied().collect();
        self.gb.set_cheats(&codes);
    }

    pub fn av(&self) -> Av {
        let (width, height) = self.gb.frame(self.options.source).dimensions();
        Av {
            geometry: Geometry {
                width: width as u32,
                height: height as u32,
                max_width: 256,
                max_height: 224,
                aspect: width as f32 / height as f32,
            },
            timing: Timing {
                fps: f64::from(self.gb.model().clock_hz()) / DOTS as f64,
                sample_rate: f64::from(RATE),
            },
        }
    }

    pub fn uses_tilt(&self) -> bool {
        vibe_emu_frontend::input::uses_tilt(&self.gb)
    }

    pub fn run(&mut self, buttons: [Buttons; 4], tilt: [f32; 2], output: &mut Output) {
        self.memory.import(&mut self.gb);
        for (port, state) in buttons.into_iter().take(self.ports).enumerate() {
            self.gb
                .set_buttons(Player::from_index(port).unwrap(), state);
        }
        vibe_emu_frontend::input::set_tilt(&mut self.gb, tilt);
        let mut captured = false;
        let mut elapsed = self.overshoot;
        while elapsed < DOTS {
            let result = self.gb.run_unlinked(DOTS - elapsed);
            elapsed += result.dots;
            if result.frames != 0 {
                // Preserve the image at the presentation boundary. Remaining
                // dots may start drawing the next frame into the same buffer.
                output.capture(&self.gb, self.options.source, self.options.xrgb);
                captured = true;
            }
            if result.stop == RunStop::Fault {
                // A locked CPU still clocks the display, timer and audio.
                let idle = self.gb.step();
                elapsed += idle.dots;
                if idle.frames != 0 {
                    output.capture(&self.gb, self.options.source, self.options.xrgb);
                    captured = true;
                }
                if idle.dots == 0 {
                    break;
                }
            } else if result.dots == 0 {
                break;
            }
        }
        self.overshoot = elapsed.saturating_sub(DOTS);
        if !captured {
            output.capture(&self.gb, self.options.source, self.options.xrgb);
        }
        output.rumble = self.gb.take_rumble();
        output.samples.clear();
        self.speaker.trigger(self.gb.take_cartridge_tone());
        while let Some(sample) = self.audio.pop_stereo() {
            let (left, right) = self.speaker.mix(sample, RATE);
            output.samples.extend_from_slice(&[left, right]);
        }
        self.memory.refresh(&self.gb);
    }

    pub fn reset(&mut self) {
        self.memory.import(&mut self.gb);
        self.gb.restart_game();
        self.overshoot = 0;
        self.after_restart();
    }

    fn after_restart(&mut self) {
        self.speaker = CartridgeSpeaker::default();
        while self.audio.pop_stereo().is_some() {}
        self.memory.refresh(&self.gb);
    }

    pub fn save(&mut self) -> Option<Vec<u8>> {
        self.memory.import(&mut self.gb);
        let bytes = self.gb.save_state_at(UNIX_EPOCH).ok()?;
        let mut state = Vec::with_capacity(HEADER + bytes.len());
        state.extend_from_slice(SIGNATURE);
        state.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
        state.extend_from_slice(&(self.overshoot as u32).to_le_bytes());
        state.extend_from_slice(&bytes);
        Some(state)
    }

    pub fn load(&mut self, data: &[u8]) -> bool {
        if data.len() < HEADER || &data[..4] != SIGNATURE {
            return false;
        }
        let len = u32::from_le_bytes(data[4..8].try_into().unwrap()) as usize;
        let overshoot = u32::from_le_bytes(data[8..12].try_into().unwrap()) as u64;
        if overshoot >= DOTS || len > MAX_STATE_BYTES || len > data.len() - HEADER {
            return false;
        }
        if self.gb.load_state(&data[HEADER..HEADER + len]).is_err() {
            return false;
        }
        self.overshoot = overshoot;
        self.after_restart();
        true
    }
}
