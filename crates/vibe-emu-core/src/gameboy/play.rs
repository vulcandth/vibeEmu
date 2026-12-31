use super::GameBoy;
pub use crate::ppu::{SCREEN_HEIGHT, SCREEN_WIDTH};
use crate::{audio_queue::AudioConsumer, cartridge::Cartridge, hardware::Model, serial::LinkPort};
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
///
/// # Errors
///
/// Monochrome models require 256 bytes. Color and Advance models accept
/// 2,048 bytes (compact) or 2,304 bytes (including the unmapped page).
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

/// Borrowed row-major `0x00RRGGBB` pixels. The top byte carries no alpha.
/// Call [`Self::rows`] to skip padding or [`Self::copy_to`] for an owned
/// copy that survives the next frame.
///
/// ```
/// use vibe_emu_core::{GameBoy, Model, gameboy::FrameSource};
///
/// let gb = GameBoy::new(Model::Sgb);
/// let area = gb.frame(FrameSource::GameArea);
/// assert_eq!(area.dimensions(), (160, 144));
/// assert_eq!(area.stride(), 256); // The border is still in the backing buffer.
/// let mut pixels = Vec::new();
/// area.copy_to(&mut pixels);
/// assert_eq!(pixels.len(), 160 * 144);
/// ```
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
    /// A contiguous visible pixel slice when the view has no row padding.
    pub fn contiguous_pixels(self) -> Option<&'a [u32]> {
        (self.width == self.stride)
            .then(|| &self.pixels[self.y * self.stride..(self.y + self.height) * self.stride])
    }

    /// Copy the visible pixels in row-major order, reusing caller-owned storage.
    pub fn copy_to(self, out: &mut Vec<u32>) {
        out.clear();
        if let Some(pixels) = self.contiguous_pixels() {
            out.extend_from_slice(pixels);
        } else {
            out.reserve(self.width * self.height);
            for row in self.rows() {
                out.extend_from_slice(row);
            }
        }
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
///
/// ```
/// use vibe_emu_core::gameboy::{Button, Buttons};
///
/// let keys = Buttons::default().with(Button::A, true).with(Button::Right, true);
/// assert_eq!(keys.active_low(), 0xee);
/// assert_eq!(keys.with(Button::Right, false), Buttons::from_active_low(0xef));
/// ```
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
    /// Return the active-low mask. Bits 0 through 7 correspond to Right,
    /// Left, Up, Down, A, B, Select and Start, respectively.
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
    ///
    /// # Examples
    ///
    /// Skipping startup preserves revision-specific differences. The first
    /// Game Boy leaves the registered symbol's tile-map cell blank.
    ///
    /// ```
    /// use vibe_emu_core::{Cartridge, GameBoy, Model, hardware::DmgRevision};
    ///
    /// let cart = Cartridge::from_bytes(vec![0; 32 * 1024]);
    /// let gb = GameBoy::with_cartridge(Model::Dmg(DmgRevision::Rev0), cart, None)?;
    /// assert_eq!(gb.inspect().cpu().pc, 0x0100);
    /// assert_eq!(gb.inspect().peek(0x9910), 0);
    /// # Ok::<(), vibe_emu_core::gameboy::BootRomError>(())
    /// ```
    pub fn with_cartridge(
        model: Model,
        cart: Cartridge,
        boot: Option<Vec<u8>>,
    ) -> Result<Self, BootRomError> {
        let mut machine = Self::from_boot_rom(model, boot)?;
        machine.load_cart(cart);
        Ok(machine)
    }
    /// Create an empty console in power-on state with a validated boot image,
    /// or post-boot state when `boot` is `None`. Insert a cartridge with [`Self::load_cart`].
    ///
    /// # Errors
    ///
    /// Fails if [`normalize_boot_rom`] rejects the supplied image size.
    pub fn from_boot_rom(model: Model, boot: Option<Vec<u8>>) -> Result<Self, BootRomError> {
        Ok(if let Some(image) = boot {
            let image = normalize_boot_rom(model, image)?;
            let mut gb = Self::new_power_on(model);
            gb.mmu.load_boot_rom(image);
            gb
        } else {
            Self::new(model)
        })
    }
    /// Hardware family and revision selected at construction.
    pub fn model(&self) -> Model {
        self.model
    }
    /// Elapsed LCD dot periods, including HALT and STOP. CPU double speed
    /// leaves the dot rate unchanged. Divide by [`Model::clock_hz`] for
    /// emulated seconds. Reset and state loads can move this counter back.
    pub fn elapsed_dots(&self) -> u64 {
        self.cpu.cycles
    }
    /// Installed cartridge metadata and persistence operations, if present.
    pub fn cartridge(&self) -> Option<&Cartridge> {
        self.mmu.cart.as_ref()
    }
    /// Capture the installed cartridge's portable `.sav` file, if it has
    /// battery storage or a clock. See [`Cartridge::export_sav`] for formats.
    pub fn export_sav(&self, timestamp: std::time::SystemTime) -> Option<Vec<u8>> {
        self.cartridge()?.export_sav(timestamp)
    }
    /// Apply a portable save to the installed cartridge. MBC6 imports can
    /// omit flash data. See [`Cartridge::import_sav`] for accepted layouts.
    ///
    /// # Errors
    /// Fails without changing RAM or clock if the cartridge is missing or
    /// [`Cartridge::import_sav`] rejects the file.
    pub fn import_sav(
        &mut self,
        save: &[u8],
        clock: crate::cartridge::BatteryClock,
    ) -> std::io::Result<()> {
        self.mmu
            .cart
            .as_mut()
            .ok_or_else(|| crate::save_state::invalid("No cartridge installed"))?
            .import_sav(save, clock)
    }
    /// Capture the installed cartridge's battery for host-managed persistence.
    pub fn export_battery(
        &self,
        timestamp: std::time::SystemTime,
    ) -> Option<crate::cartridge::BatteryImage> {
        self.cartridge()?.export_battery(timestamp)
    }
    /// Apply the separate RAM and clock buffers from [`Self::export_battery`].
    ///
    /// # Errors
    ///
    /// Fails if the cartridge is missing or the image is incompatible.
    pub fn import_battery(
        &mut self,
        image: &crate::cartridge::BatteryImage,
        clock: crate::cartridge::BatteryClock,
    ) -> std::io::Result<()> {
        self.mmu
            .cart
            .as_mut()
            .ok_or_else(|| crate::save_state::invalid("No cartridge installed"))?
            .import_battery(image, clock)
    }
    /// True when a boot image is installed, including after the overlay has been disabled.
    pub fn has_boot_rom(&self) -> bool {
        self.mmu.boot_rom.is_some()
    }
    /// Reconcile physical controller state after a restore without synthesizing a new button edge.
    pub fn restore_buttons(&mut self, player: Player, buttons: Buttons) {
        self.mmu
            .input
            .set_player_state(player as usize, buttons.active_low());
    }
    /// Select the DMG BGP write-dot sampling profile of the emulated LCD.
    pub fn set_dmg_bgp_write_sample(&mut self, sample: crate::hardware::DmgBgpWriteSample) {
        self.mmu.ppu.set_dmg_bgp_write_sample(sample);
    }
    /// Detach the current link endpoint, replacing it with an open cable.
    pub fn take_link(&mut self) -> Box<dyn LinkPort> {
        self.mmu.serial.take_port()
    }

    /// Borrow current display storage without allocating or consuming an event.
    /// At a frame stop it holds the completed image. Between frame stops the
    /// LCD working buffer can contain a partially rendered scanout. A borrow
    /// ends before the next mutable machine operation.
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
    /// Connect a new stereo queue at the host's sample rate in Hz. Move the
    /// returned consumer to the audio callback and drain it with
    /// [`AudioConsumer::pop_stereo`]. Each frame contains a signed 16-bit
    /// left and right sample. A full queue drops arriving frames.
    ///
    /// Calling this again redirects future samples to the new consumer. The
    /// previous consumer can still drain its queued frames. A rate of zero
    /// produces no samples. Calling this method clears the history of an
    /// active [audio monitor](Self::set_audio_monitor) and keeps its mute mix.
    pub fn enable_audio(&mut self, sample_rate: u32) -> AudioConsumer {
        self.mmu.apu.enable_output(sample_rate)
    }
    /// Disconnect stereo output. The emulated sound hardware and any
    /// [audio monitor](Self::set_audio_monitor) continue at the configured rate.
    pub fn disable_audio(&mut self) {
        self.mmu.apu.disable_output();
    }
    /// Replace the serial endpoint and return its predecessor for reuse.
    ///
    /// Attach a [Game Boy Printer](crate::printer::Printer), a link cable or
    /// another serial device. A custom endpoint normally blocks save states.
    /// To disconnect, pass a boxed [open line](crate::serial::NullLinkPort).
    pub fn replace_link(&mut self, port: Box<dyn LinkPort>) -> Box<dyn LinkPort> {
        let previous = self.mmu.serial.take_port();
        self.mmu.serial.connect(port);
        previous
    }
    /// Outgoing byte awaiting clocks from an external serial master.
    pub fn pending_external_byte(&self) -> Option<u8> {
        self.mmu.serial.pending_external_clock_outgoing()
    }
    /// Deliver up to `pulses` bits of an externally clocked serial transfer.
    /// The eighth accepted pulse completes the byte and requests the serial
    /// interrupt. Pulses have no effect in internal-clock mode or while the
    /// connected endpoint is still waiting for its incoming byte. A host can
    /// inspect [`Self::pending_external_byte`] before offering more pulses.
    pub fn clock_link(&mut self, pulses: u8) {
        self.mmu
            .serial
            .external_clock_pulse(pulses, &mut self.mmu.if_reg);
    }
    /// Atomically replace the file-backed cartridge's `.sav` with its
    /// battery storage and clock data. Does nothing for a memory-only or
    /// absent cartridge.
    ///
    /// # Errors
    ///
    /// Propagates filesystem errors while writing or replacing the save.
    pub fn flush_battery(&mut self) -> std::io::Result<()> {
        if let Some(cart) = self.mmu.cart.as_mut() {
            cart.save_ram()?;
        }
        Ok(())
    }
}
