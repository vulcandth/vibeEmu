use super::GameBoy;
use crate::{
    audio_queue::AudioConsumer,
    cartridge::Cartridge,
    hardware::Model,
    ppu::{SCREEN_HEIGHT, SCREEN_WIDTH},
    serial::LinkPort,
};
use std::fmt;

/// A rejected boot image. The model determines which address ranges are mapped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BootRomError {
    /// Requested console and revision.
    pub model: Model,
    /// Number of bytes supplied by the caller.
    pub length: usize,
}

impl fmt::Display for BootRomError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sizes = if self.model.is_cgb() {
            "2048 or 2304"
        } else {
            "256"
        };
        write!(
            f,
            "Invalid {:?} boot ROM size: {} bytes (expected {sizes})",
            self.model, self.length
        )
    }
}

impl std::error::Error for BootRomError {}

/// Validate a boot image for the selected hardware, expanding the omitted
/// cartridge-header page in compact CGB/AGB dumps. This checks image size only.
/// An expanded image can be passed to this function again.
pub fn normalize_boot_rom(model: Model, mut image: Vec<u8>) -> Result<Vec<u8>, BootRomError> {
    match (model.is_cgb(), image.len()) {
        (false, 0x100) | (true, 0x900) => {}
        (true, 0x800) => {
            image.splice(0x100..0x100, [0; 0x100]);
        }
        (_, length) => return Err(BootRomError { model, length }),
    }
    Ok(image)
}

/// Which view of the emulated display to borrow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameSource {
    /// Original 160×144 LCD pixels before SGB host colorization.
    Lcd,
    /// Complete display including an SGB border when present.
    Display,
    /// Center 160×144 of the composed display, retaining SGB palettes and masks.
    GameArea,
}

/// Borrowed row-major 0x00RRGGBB pixels. The top byte carries no alpha.
/// The machine can advance or reset after the borrow ends.
#[derive(Clone, Copy, Debug)]
pub struct FrameView<'a> {
    pixels: &'a [u32],
    stride: usize,
    x: usize,
    y: usize,
    width: usize,
    height: usize,
    number: u64,
}

impl<'a> FrameView<'a> {
    /// Visible width and height in pixels.
    pub fn dimensions(self) -> (usize, usize) {
        (self.width, self.height)
    }
    /// Distance in pixels between successive row starts in the backing image.
    pub fn stride(self) -> usize {
        self.stride
    }
    /// Completed-frame counter at the time of inspection. Reset or restore may rewind it.
    pub fn number(self) -> u64 {
        self.number
    }
    /// Visible rows in display order, excluding the cropped border and padding.
    pub fn rows(self) -> impl ExactSizeIterator<Item = &'a [u32]> {
        self.pixels
            .chunks_exact(self.stride)
            .skip(self.y)
            .take(self.height)
            .map(move |row| &row[self.x..self.x + self.width])
    }
}

/// Zero-based controller port. Normal Game Boy input uses player one.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Player {
    /// Built-in joypad or first SGB controller.
    One,
    /// Second SGB controller.
    Two,
    /// Third SGB controller.
    Three,
    /// Fourth SGB controller.
    Four,
}

impl Player {
    /// Convert a zero-based host controller index, rejecting indices above three.
    pub fn from_index(index: usize) -> Option<Self> {
        [Self::One, Self::Two, Self::Three, Self::Four]
            .get(index)
            .copied()
    }
}

/// An individual joypad switch, in hardware bit order.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    /// D-pad right.
    Right,
    /// D-pad left.
    Left,
    /// D-pad up.
    Up,
    /// D-pad down.
    Down,
    /// A button.
    A,
    /// B button.
    B,
    /// Select button.
    Select,
    /// Start button.
    Start,
}

/// A complete set of pressed buttons. The default releases all switches.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Buttons(u8);

impl Buttons {
    /// Convert an active-low hardware mask (cleared bits denote pressed buttons).
    pub const fn from_active_low(state: u8) -> Self {
        Self(!state)
    }
    /// Return the set with one button pressed or released.
    pub const fn with(self, button: Button, pressed: bool) -> Self {
        let mask = 1 << button as u8;
        Self(if pressed {
            self.0 | mask
        } else {
            self.0 & !mask
        })
    }
    /// Return the active-low hardware encoding in Right/Left/Up/Down/A/B/Select/Start order.
    pub const fn active_low(self) -> u8 {
        !self.0
    }
}

impl GameBoy {
    /// Construct a machine with a cartridge. Supply a boot image to start at
    /// power-on, or `None` to initialize the header-dependent post-boot state.
    ///
    /// # Errors
    /// Returns a size error for a boot image incompatible with the model.
    pub fn with_cartridge(
        model: Model,
        cart: Cartridge,
        boot: Option<Vec<u8>>,
    ) -> Result<Self, BootRomError> {
        let mut machine = if let Some(image) = boot {
            let image = normalize_boot_rom(model, image)?;
            let mut gb = Self::new_power_on(model);
            gb.mmu.load_boot_rom(image);
            gb
        } else {
            Self::new(model)
        };
        machine.load_cart(cart);
        Ok(machine)
    }
    /// Hardware family and revision selected at construction.
    pub fn model(&self) -> Model {
        self.model
    }
    /// Elapsed LCD dot periods, including HALT and STOP. Double CPU speed does
    /// not double this counter. Use the model clock for wall-time conversion.
    pub fn elapsed_dots(&self) -> u64 {
        self.cpu.cycles
    }
    /// Borrow a frame without clearing its completion flag or allocating pixels.
    pub fn frame(&self, source: FrameSource) -> FrameView<'_> {
        let ppu = &self.mmu.ppu;
        let (pixels, stride, height) = if source == FrameSource::Lcd {
            (&ppu.framebuffer()[..], SCREEN_WIDTH, SCREEN_HEIGHT)
        } else {
            let (width, height) = ppu.display_dimensions();
            (ppu.display_framebuffer(), width, height)
        };
        let (width, visible_height) = if source == FrameSource::GameArea {
            (SCREEN_WIDTH, SCREEN_HEIGHT)
        } else {
            (stride, height)
        };
        FrameView {
            pixels,
            stride,
            x: (stride - width) / 2,
            y: (height - visible_height) / 2,
            width,
            height: visible_height,
            number: ppu.frames(),
        }
    }
    /// Deliver the complete controller state now, including selected JOYP falling-edge interrupts.
    pub fn set_buttons(&mut self, player: Player, buttons: Buttons) {
        self.mmu.input.update_player_state(
            player as usize,
            buttons.active_low(),
            &mut self.mmu.if_reg,
        );
    }
    /// Set the four 0x00RRGGBB colors used to display DMG shades.
    pub fn set_dmg_palette(&mut self, colors: [u32; 4]) {
        self.mmu.ppu.set_dmg_palette(colors);
    }
    /// Connect a new stereo sample queue at the requested sample rate in Hz.
    /// Move the returned consumer to the host audio callback.
    pub fn enable_audio(&mut self, sample_rate: u32) -> AudioConsumer {
        self.mmu.apu.enable_output(sample_rate)
    }
    /// Disconnect audio output. Emulated sound hardware continues to run.
    pub fn disable_audio(&mut self) {
        self.mmu.apu.disable_output();
    }
    /// Replace the serial endpoint and return its predecessor for reuse.
    pub fn replace_link(&mut self, port: Box<dyn LinkPort>) -> Box<dyn LinkPort> {
        let previous = self.mmu.serial.take_port();
        self.mmu.serial.connect(port);
        previous
    }
    /// Outgoing byte awaiting clocks from an external serial master.
    pub fn pending_external_byte(&self) -> Option<u8> {
        self.mmu.serial.pending_external_clock_outgoing()
    }
    /// Deliver external clock pulses, including the interrupt on transfer completion.
    pub fn clock_link(&mut self, pulses: u8) {
        self.mmu
            .serial
            .external_clock_pulse(pulses, &mut self.mmu.if_reg);
    }
    /// Flush the current cartridge's file-backed SRAM and RTC. Memory-only
    /// cartridges have no files to flush. Each replacement is atomic per file.
    pub fn flush_battery(&mut self) -> std::io::Result<()> {
        if let Some(cart) = self.mmu.cart.as_mut() {
            cart.save_ram()?;
        }
        Ok(())
    }
}
