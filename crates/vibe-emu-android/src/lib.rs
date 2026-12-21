#![deny(unsafe_code)]

mod handles;
#[allow(unsafe_code)] // Edition 2024 requires unsafe(no_mangle) on JNI exports.
mod jni_bridge;
mod library;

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
use vibe_emu_frontend::firmware::BootFallback;
use vibe_emu_mobile::{MobileAdapter, MobileLinkPort, MobileSettings};

const FB_WIDTH: usize = 160;
const FB_HEIGHT: usize = 144;
const FB_PIXELS: usize = FB_WIDTH * FB_HEIGHT;

const NEUTRAL_DMG_PALETTE: [u32; 4] = [0x00E0F8D0, 0x0088C070, 0x00346856, 0x00081820];
const DEFAULT_DMG_PALETTE: [u32; 4] = [0x009BBC0F, 0x008BAC0F, 0x00306230, 0x000F380F];

#[repr(i32)]
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
enum EmulationMode {
    Auto = 0,
    ForceDmg = 1,
    ForceCgb = 2,
    ForceMgb = 3,
    ForceSgb = 4,
    ForceSgb2 = 5,
    ForceAgb0 = 6,
    ForceAgb = 7,
    CgbSgb = 8,
    CgbInitialBorder = 9,
    AutoPreferCgb = 10,
    AutoPreferSgb = 11,
}

impl EmulationMode {
    fn from_jint(value: jint) -> Self {
        match value {
            1 => Self::ForceDmg,
            2 => Self::ForceCgb,
            3 => Self::ForceMgb,
            4 => Self::ForceSgb,
            5 => Self::ForceSgb2,
            6 => Self::ForceAgb0,
            7 => Self::ForceAgb,
            8 => Self::CgbSgb,
            9 => Self::CgbInitialBorder,
            10 => Self::AutoPreferCgb,
            11 => Self::AutoPreferSgb,
            _ => Self::Auto,
        }
    }

    fn model(self, rom: &[u8]) -> Model {
        let cgb = rom_prefers_cgb(rom);
        let sgb = rom.get(0x146) == Some(&3) && rom.get(0x14b) == Some(&0x33);
        match self {
            Self::ForceDmg => Model::from_cgb_flag(false),
            Self::ForceCgb | Self::CgbSgb | Self::CgbInitialBorder => Model::from_cgb_flag(true),
            Self::ForceMgb => Model::Mgb,
            Self::ForceSgb => Model::Sgb,
            Self::ForceSgb2 => Model::Sgb2,
            Self::ForceAgb0 => Model::Agb0,
            Self::ForceAgb => Model::Agb,
            Self::AutoPreferSgb if sgb => Model::Sgb,
            Self::AutoPreferCgb if sgb && !cgb => Model::Sgb,
            _ => Model::from_cgb_flag(cgb),
        }
    }
}

fn opaque_pixel(pixel: u32) -> jint {
    (0xFF00_0000u32 | pixel) as jint
}

struct EmulatorHandle {
    gb: GameBoy,
    frame: Vec<u32>,
    argb: Vec<i32>,
    state_previews: [Vec<jint>; 12],
    mobile: Option<Arc<Mutex<MobileAdapter>>>,
    emulation_mode: EmulationMode,
    dmg_neutral_palette: bool,
    boot_fallback: BootFallback,
    bootroms: [Option<Vec<u8>>; 7],
    show_border: bool,
    audio: AudioConsumer,
}

impl EmulatorHandle {
    fn new(emulation_mode: EmulationMode) -> Self {
        let mut gb = GameBoy::new(emulation_mode.model(&[]));
        let audio = gb.enable_audio(44_100);
        Self {
            gb,
            frame: vec![0; FB_PIXELS],
            argb: vec![0; FB_PIXELS],
            state_previews: std::array::from_fn(|_| Vec::new()),
            mobile: None,
            emulation_mode,
            dmg_neutral_palette: false,
            boot_fallback: BootFallback::Skip,
            bootroms: std::array::from_fn(|_| None),
            show_border: true,
            audio,
        }
    }

    fn enable_mobile_adapter(&mut self, config_path: PathBuf, settings: MobileSettings) -> bool {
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
        if let Some(adapter) = self.mobile.take()
            && let Ok(mut locked) = adapter.lock()
        {
            let _ = locked.stop();
        }

        self.gb.replace_link(Box::new(NullLinkPort::default()));
    }

    fn boot_image(
        &self,
        model: Model,
    ) -> Result<Option<Vec<u8>>, vibe_emu_core::gameboy::BootRomError> {
        self.boot_fallback
            .resolve(model, self.bootroms[bootrom_index(model)].clone())
    }

    fn load_cart(&mut self, cart: Cartridge) -> bool {
        let model = self.emulation_mode.model(cart.rom());
        let Ok(boot) = self.boot_image(model) else {
            return false;
        };

        let Ok(mut machine) = GameBoy::with_cartridge(model, cart, boot) else {
            return false;
        };
        if self.emulation_mode == EmulationMode::CgbSgb {
            machine.enable_sgb_extensions();
        }
        if self.emulation_mode == EmulationMode::CgbInitialBorder {
            let Ok(donor) = self.boot_image(Model::Sgb) else {
                return false;
            };
            machine.borrow_sgb_border(donor.as_deref(), 600);
        }
        let port = self.gb.take_link();
        self.gb = machine;
        self.audio = self.gb.enable_audio(44_100);
        self.gb.replace_link(port);
        self.set_dmg_neutral_palette(self.dmg_neutral_palette);
        self.copy_frame();
        true
    }

    fn load_rom(&mut self, rom: Vec<u8>) -> bool {
        Cartridge::try_from_bytes(rom).is_ok_and(|cart| self.save() && self.load_cart(cart))
    }

    fn load_rom_from_file(&mut self, path: PathBuf) -> bool {
        // Flush before reading when reloading the same save path.
        if !self.save() {
            return false;
        }
        match Cartridge::from_file(&path) {
            Ok(cart) => self.load_cart(cart),
            Err(_) => false,
        }
    }

    fn reset(&mut self) {
        if self.gb.has_boot_rom() {
            self.gb.reset_power_on();
        } else {
            self.gb.reset();
        }

        self.audio = self.gb.enable_audio(44_100);
        self.set_dmg_neutral_palette(self.dmg_neutral_palette);
        self.copy_frame();
    }

    fn set_dmg_neutral_palette(&mut self, enabled: bool) {
        self.dmg_neutral_palette = enabled;

        if !self.gb.model().is_cgb() {
            self.gb.set_dmg_palette(if enabled {
                NEUTRAL_DMG_PALETTE
            } else {
                DEFAULT_DMG_PALETTE
            });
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
            self.gb.set_buttons(player, Buttons::from_active_low(state));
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

    fn set_input(&mut self, state: u8) {
        self.set_player_input(0, state);
    }

    fn run_frame(&mut self) -> bool {
        if !self.advance_frame() {
            return false;
        }
        self.copy_frame();
        true
    }

    fn advance_frame(&mut self) -> bool {
        let mut remaining = 2 * 70_224;
        while remaining > 0 {
            let result = self.gb.run_until_frame(remaining);
            match result.stop {
                RunStop::Frame => return true,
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

fn rom_prefers_cgb(rom: &[u8]) -> bool {
    if rom.len() <= 0x143 {
        return false;
    }
    matches!(rom[0x143], 0x80 | 0xC0)
}
