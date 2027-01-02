#![deny(unsafe_code)]

mod cheats;
mod handles;
#[allow(unsafe_code)] // Edition 2024 requires unsafe(no_mangle) on JNI exports.
mod jni_bridge;
mod library;
mod prints;

mod save_states;

#[cfg(test)]
mod tests;

use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};

use jni::sys::jint;
use vibe_emu_core::{
    audio_queue::AudioConsumer,
    cartridge::Cartridge,
    gameboy::{Buttons, FrameSource, GameBoy, Player, RunStop, normalize_boot_rom},
    hardware::Model,
    serial::NullLinkPort,
};
use vibe_emu_frontend::{
    audio::{FastForwardAudio, Playback, Speed},
    firmware::BootFallback,
    machine::{EmulationMode, Revisions},
    network_link,
    palette::{self, Palette},
};
use vibe_emu_mobile::{MobileAdapter, MobileLinkPort, MobileSettings};

const FB_WIDTH: usize = 160;
const FB_HEIGHT: usize = 144;
const AUDIO_RATE: u32 = 44_100;
const FB_PIXELS: usize = FB_WIDTH * FB_HEIGHT;

fn opaque_pixel(pixel: u32) -> jint {
    (0xFF00_0000u32 | pixel) as jint
}

struct EmulatorHandle {
    gb: Box<GameBoy>,
    cheats: vibe_emu_frontend::cheats::Session,
    revisions: Revisions,
    frame: Vec<u32>,
    argb: Vec<i32>,
    state_previews: [Vec<jint>; 12],
    keep_clock_running_on_load: bool,
    cable: network_link::Cable,
    link_clock: Option<network_link::Clock>,
    mobile: Option<Arc<Mutex<MobileAdapter>>>,
    printer: Option<vibe_emu_frontend::prints::Notifications>,
    achievements: vibe_emu_achievements::Session,
    emulation_mode: EmulationMode,
    dmg_palette: Palette,
    boot_fallback: BootFallback,
    bootroms: [Option<Vec<u8>>; 7],
    show_border: bool,
    playback: Playback,
    audio_speed: Speed,
    fast_forward_audio: FastForwardAudio,
    audio: AudioConsumer,
}

impl EmulatorHandle {
    fn new(emulation_mode: EmulationMode) -> Self {
        let revisions = Revisions::default();
        let mut gb = Box::new(GameBoy::new(emulation_mode.model(None, revisions)));
        let (playback, audio) = Playback::attach(&mut gb, AUDIO_RATE);
        Self {
            gb,
            cheats: Default::default(),
            revisions,
            frame: vec![0; FB_PIXELS],
            argb: vec![0; FB_PIXELS],
            state_previews: std::array::from_fn(|_| Vec::new()),
            keep_clock_running_on_load: vibe_emu_frontend::Preferences::default()
                .keep_clock_running_on_load,
            mobile: None,
            printer: None,
            achievements: Default::default(),
            cable: Default::default(),
            link_clock: None,
            emulation_mode,
            dmg_palette: palette::CLASSIC,
            boot_fallback: BootFallback::Skip,
            bootroms: std::array::from_fn(|_| None),
            show_border: true,
            playback,
            audio_speed: Speed::Percent(100),
            fast_forward_audio: FastForwardAudio::default(),
            audio,
        }
    }

    fn start_link(&mut self, listen: bool, host: &str, port: u16, four: bool) -> bool {
        if self.gb.cartridge().is_none()
            || self.peripheral_attached()
            || self.cable.status().in_use()
        {
            return false;
        }
        let Some(request) = network_link::Request::network(listen, host, port) else {
            return false;
        };
        // Connecting is a menu action. The player will publish its actual
        // foreground and playback state on the first poll.
        if four {
            self.cable.start_room(request, true);
        } else {
            self.cable.start(request, true);
        }
        self.cable.status().in_use()
    }

    fn poll_link(&mut self, paused: bool) -> &network_link::Status {
        self.cable.set_paused(paused);
        self.cable.poll(&mut self.gb, &mut self.link_clock);
        self.cable.status()
    }

    fn disconnect_link(&mut self) {
        self.cable.disconnect(&mut self.gb, &mut self.link_clock);
    }

    fn peripheral_attached(&self) -> bool {
        self.mobile.is_some() || self.printer.is_some()
    }

    fn detach_peripheral(&mut self) {
        self.disable_printer();
        self.disable_mobile_adapter();
    }

    fn enable_mobile_adapter(&mut self, config_path: PathBuf, settings: MobileSettings) -> bool {
        if self.printer.is_some() || self.cable.status().in_use() {
            return false;
        }
        let Ok(config) = settings.config() else {
            return false;
        };
        self.disable_mobile_adapter();
        let Ok(adapter) = MobileAdapter::connect_std(config_path, &config) else {
            return false;
        };
        let adapter = Arc::new(Mutex::new(adapter));
        self.gb
            .replace_link(Box::new(MobileLinkPort::new(adapter.clone())));
        self.mobile = Some(adapter);
        true
    }

    fn disable_mobile_adapter(&mut self) {
        if let Some(adapter) = self.mobile.take() {
            if let Ok(mut locked) = adapter.lock() {
                let _ = locked.stop();
            }
            self.gb.replace_link(Box::new(NullLinkPort::default()));
        }
    }

    fn boot_image(
        &self,
        model: Model,
    ) -> Result<Option<Vec<u8>>, vibe_emu_core::gameboy::BootRomError> {
        self.boot_fallback
            .resolve(model, self.bootroms[bootrom_index(model)].clone())
    }

    fn load_cart(&mut self, cart: Cartridge, restoring: bool) -> bool {
        let Ok(startup) = self
            .emulation_mode
            .start(Some(cart), self.revisions, |model, _| {
                self.boot_image(model).map_err(|error| error.to_string())
            })
        else {
            return false;
        };
        self.disconnect_link();
        self.disable_printer();
        let port = self.gb.take_link();
        self.achievements = vibe_emu_achievements::Session::for_launch(restoring);
        self.gb = startup.machine;
        self.cheats = Default::default();
        self.attach_audio();
        self.gb.replace_link(port);
        self.set_dmg_palette(self.dmg_palette);
        self.copy_frame();
        true
    }

    fn load_rom(&mut self, rom: Vec<u8>) -> bool {
        Cartridge::try_from_bytes(rom).is_ok_and(|cart| self.save() && self.load_cart(cart, false))
    }

    fn load_rom_from_file(&mut self, path: PathBuf, restoring: bool) -> bool {
        // Flush before reading when reloading the same save path.
        if !self.save() {
            return false;
        }
        let Ok(cart) = Cartridge::from_file(&path) else {
            return false;
        };
        if !self.load_cart(cart, restoring) {
            return false;
        }
        // Each library entry owns a private copy of rom.gb and its own list.
        // Attach before the first instruction, including for a prepared resume.
        if self
            .achievements
            .rules()
            .allows(vibe_emu_frontend::Action::Cheats)
            && let Some(root) = path.parent()
        {
            self.cheats =
                vibe_emu_frontend::cheats::Session::open(&root.join("cheats"), &mut self.gb);
        }
        true
    }

    fn reset(&mut self) {
        self.disconnect_link();
        // Start with fresh paper on reset. The player reapplies its device.
        self.disable_printer();
        self.gb.restart_game();
        self.achievements.reset();

        self.attach_audio();
        self.set_dmg_palette(self.dmg_palette);
        self.copy_frame();
    }

    fn set_dmg_palette(&mut self, colors: Palette) {
        self.dmg_palette = colors;
        if !self.gb.model().is_cgb() {
            self.gb.set_dmg_palette(colors);
        }
    }

    fn set_boot_rom(&mut self, mode: usize, data: Vec<u8>) -> bool {
        let Some(slot) = self.bootroms.get_mut(mode) else {
            return false;
        };
        // CGB, AGB0, and AGB use the color boot image layout.
        let model = Model::from_cgb_flag(matches!(mode, 1 | 5 | 6));
        let Ok(data) = normalize_boot_rom(model, data) else {
            return false;
        };
        *slot = Some(data);
        true
    }

    fn clear_boot_rom(&mut self, mode: usize) {
        if let Some(slot) = self.bootroms.get_mut(mode) {
            *slot = None;
        }
    }

    fn set_player_input(&mut self, player: usize, state: u8) {
        if let Some(player) = Player::from_index(player) {
            vibe_emu_frontend::input::set_buttons(
                &mut self.gb,
                player,
                Buttons::from_active_low(state),
            );
        }
    }

    fn frame_source(&self) -> FrameSource {
        if self.show_border {
            FrameSource::Display
        } else {
            FrameSource::GameArea
        }
    }

    fn dimensions(&self) -> (usize, usize) {
        self.gb.frame(self.frame_source()).dimensions()
    }

    fn copy_frame(&mut self) {
        let view = self.gb.frame(self.frame_source());
        self.frame.clear();
        for row in view.rows() {
            self.frame.extend_from_slice(row);
        }
        self.argb.resize(self.frame.len(), 0);
    }

    /// Convert for presentation without changing the raw frame, cartridge
    /// palette, or any save-state preview pixels.
    fn prepare_argb(&mut self, colors: palette::CgbColors) {
        let pixels = colors.pixels(
            self.gb.model().is_cgb(),
            self.dmg_palette,
            self.frame.len() == 256 * 224,
            self.frame.iter().copied(),
        );
        for (dst, pixel) in self.argb.iter_mut().zip(pixels) {
            *dst = opaque_pixel(pixel);
        }
    }

    fn set_input(&mut self, state: u8) {
        self.set_player_input(0, state);
    }

    fn attach_audio(&mut self) {
        (self.playback, self.audio) = Playback::attach(&mut self.gb, AUDIO_RATE);
    }

    fn run_frame(&mut self) -> bool {
        if !self.advance_frame() {
            return false;
        }
        self.copy_frame();
        true
    }

    /// Return true only for a newly completed frame. An outstanding cable
    /// request can keep the previous LCD image on screen for several ticks.
    fn advance_frame(&mut self) -> bool {
        if self
            .link_clock
            .as_ref()
            .is_some_and(network_link::Clock::waiting_for_reply)
        {
            return false;
        }
        let mut remaining = 2 * 70_224;
        while remaining > 0 {
            if let Some(clock) = self.link_clock.as_mut()
                && !clock.ready(std::time::Duration::from_millis(2))
            {
                return false;
            }
            let result = if self.link_clock.is_some() {
                self.gb.run_until_frame(remaining)
            } else {
                self.gb.run_unlinked(remaining)
            };
            if let Some(clock) = self.link_clock.as_mut() {
                clock.advance(&mut self.gb, result.dots);
            }
            match result.stop {
                RunStop::Frame => {
                    self.playback.submit(
                        self.audio_speed,
                        self.fast_forward_audio,
                        self.gb.take_cartridge_tone(),
                    );
                    self.achievements.frame(&self.gb);
                    return true;
                }
                RunStop::Serial => remaining = remaining.saturating_sub(result.dots),
                _ => return false,
            }
        }
        false
    }

    fn save(&mut self) -> bool {
        self.gb
            .flush_battery()
            .inspect_err(|error| eprintln!("Battery flush failed: {error}"))
            .is_ok()
    }
}

// JNI boot IDs preserve the original DMG=0 and CGB=1 values.
fn bootrom_index(model: Model) -> usize {
    match model {
        Model::Dmg(_) => 0,
        Model::Cgb(_) => 1,
        Model::Mgb => 2,
        Model::Sgb => 3,
        Model::Sgb2 => 4,
        Model::Agb0 => 5,
        Model::Agb => 6,
    }
}
