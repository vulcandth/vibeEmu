//! Save and resume a machine from a versioned byte buffer.
//!
//! A checkpoint includes RAM, flash, EEPROM and the clock's fractional
//! progress. Loading one can rewind in-game saves and MBC6 downloads.
//! The next [`GameBoy::flush_battery`] writes the restored storage and clock
//! to the current save path. To exchange battery data with other emulators,
//! use [`GameBoy::export_sav`].
//!
//! ```
//! use std::time::UNIX_EPOCH;
//! use vibe_emu_core::{Cartridge, GameBoy, Model, save_state};
//!
//! # fn main() -> std::io::Result<()> {
//! let mut gb = GameBoy::new(Model::default());
//! gb.load_cart(Cartridge::from_bytes(vec![0; 32 * 1024]));
//! let initial = gb.save_state_at(UNIX_EPOCH)?;
//! let header = save_state::metadata(&initial)?;
//! assert_eq!(header.version, save_state::VERSION);
//! assert_eq!(header.cycles, 0);
//!
//! gb.step();
//! let after_step = gb.save_state_at(UNIX_EPOCH)?;
//! gb.load_state(&initial)?;
//! gb.step();
//! assert_eq!(gb.save_state_at(UNIX_EPOCH)?, after_step);
//! # Ok(())
//! # }
//! ```

use crate::{cartridge::BatteryClock, gameboy::GameBoy, hardware::Model};
use checksum::sha256;
use std::io;

mod checksum;
pub(crate) mod json;

const MAGIC: &[u8; 8] = b"VIBESTAT";
/// Format version written by [`GameBoy::save_state`]. Independent of the
/// package version in [`crate::VERSION`]. Read a checkpoint with [`metadata`]
/// before displaying its details. [`GameBoy::load_state`] also checks that
/// the checkpoint matches the current machine and cartridge.
pub const VERSION: u32 = 1;
/// Upper bound for imported files, including JSON payload and header.
pub const MAX_STATE_BYTES: usize = 16 * 1024 * 1024;
/// Maximum size of the optional frontend record before JSON encoding.
/// The complete file must also fit in [`MAX_STATE_BYTES`].
pub const MAX_FRONTEND_BYTES: usize = 1024 * 1024;
const HEADER_LEN: usize = 44;

/// Portable metadata shown by state browsers. Timestamps are UTC Unix seconds.
#[derive(Debug, Clone)]
pub struct Metadata {
    /// State format version.
    pub version: u32,
    /// Save time as UTC Unix seconds.
    pub created_unix: u64,
    /// Cartridge header title.
    pub title: String,
    /// SHA-256 identity of all ROM bytes.
    pub rom_sha256: String,
    /// Hardware model and revision.
    pub model: Model,
    /// Elapsed LCD dot periods at capture, including CGB double-speed execution.
    pub cycles: u64,
}

// The wire layout is private. Only the validated loader may install a decoded
// machine, after checking its ROM identity, hardware and host resources.
state_fields!(Metadata {
    version,
    created_unix,
    title,
    rom_sha256,
    model,
    cycles
});
state_fields!(GameBoy { cpu, mmu, model });

struct DecodedSnapshot {
    metadata: Metadata,
    boot_sha256: Option<String>,
    machine: Box<GameBoy>,
    frontend: Vec<u8>,
}

state_fields!(DecodedSnapshot { metadata, boot_sha256 = default, machine, frontend = default });

#[cfg(test)]
pub(crate) fn test_bytes(value: &impl json::State) -> Vec<u8> {
    let mut out = String::new();
    value.write(&mut out);
    out.into_bytes()
}

#[cfg(test)]
pub(crate) fn test_decode_boxed<T: json::State + Send>(data: &[u8]) -> Box<T> {
    // Use the same stack as a full restore for large components like the PPU.
    on_decoder_stack(|| json::decode(data)).unwrap()
}

#[cfg(test)]
pub(crate) fn test_value(value: &impl json::State) -> serde_json::Value {
    serde_json::from_slice(&test_bytes(value)).unwrap()
}

pub(crate) fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

/// Content identity of the currently loaded ROM (including debugger patches).
///
/// # Errors
///
/// Fails if the machine has no cartridge.
pub fn rom_identity(gb: &GameBoy) -> io::Result<String> {
    Ok(digest(&loaded_cartridge(gb)?.rom))
}

fn loaded_cartridge(gb: &GameBoy) -> io::Result<&crate::Cartridge> {
    gb.cartridge().ok_or_else(|| invalid("No ROM loaded"))
}

fn digest(bytes: &[u8]) -> String {
    sha256(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

fn payload(bytes: &[u8]) -> io::Result<&[u8]> {
    if bytes.len() < HEADER_LEN || bytes.len() > MAX_STATE_BYTES || &bytes[..8] != MAGIC {
        return Err(invalid("Not a vibeEmu save state, or file size is invalid"));
    }
    if bytes[8..12] != VERSION.to_le_bytes() {
        return Err(invalid("Unsupported save-state version"));
    }
    let payload = &bytes[HEADER_LEN..];
    if sha256(payload) != bytes[12..HEADER_LEN] {
        return Err(invalid("Save-state checksum failed"));
    }
    Ok(payload)
}

/// Read a checkpoint's metadata without constructing a machine.
///
/// This reads the full payload to verify the checksum. It skips decoding
/// the hardware fields. Use [`GameBoy::prepare_state`] to check that this
/// particular machine can restore the state.
///
/// # Errors
///
/// Rejects invalid headers, lengths, checksums and malformed metadata.
pub fn metadata(bytes: &[u8]) -> io::Result<Metadata> {
    struct Header {
        metadata: Metadata,
    }
    state_fields!(Header { metadata });
    let header: Header = json::decode(payload(bytes)?)?;
    Ok(header.metadata)
}

// Large fixed PPU/SGB arrays pass by value. Give the decoder its own stack
// and borrow the payload until the job finishes, including on a failed load.
fn on_decoder_stack<T: Send>(decode: impl FnOnce() -> io::Result<T> + Send) -> io::Result<T> {
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .name("state-decoder".into())
            .stack_size(16 * 1024 * 1024)
            .spawn_scoped(scope, decode)?
            .join()
            .map_err(|_| invalid("State decoder failed"))?
    })
}

#[test]
fn decoder_failure_is_reported_to_the_host() {
    let result = on_decoder_stack::<()>(|| panic!("decoder worker failed"));
    assert_eq!(result.unwrap_err().kind(), io::ErrorKind::InvalidData);
}

impl GameBoy {
    /// Capture the entire machine at an instruction boundary, including SRAM,
    /// RTC fractions, pending hardware events, and SGB/hybrid border state.
    /// ROM bytes, host audio buffers, observer callbacks, debugger rules and
    /// filesystem paths are excluded. The envelope has a host creation time.
    ///
    /// # Errors
    /// Returns an error without an installed cartridge, with an external link
    /// endpoint that cannot be represented by a portable stub, or when the
    /// encoded payload exceeds the format limit.
    pub fn save_state(&self) -> io::Result<Vec<u8>> {
        self.save_state_at(std::time::SystemTime::now())
    }

    /// Capture a checkpoint with a caller-selected creation time. Supply the
    /// same time when comparing serialized checkpoints of identical machines.
    /// The timestamp is stored in whole Unix seconds, saturating at zero for
    /// instants before the epoch. Saving and ordinary loads never advance
    /// a cartridge clock. A state store can opt into catch-up on load with
    /// [`BatteryClock::CatchUpTo`].
    ///
    /// # Errors
    /// Returns the same validation and encoding errors as [`Self::save_state`].
    pub fn save_state_at(&self, created: std::time::SystemTime) -> io::Result<Vec<u8>> {
        self.encode_snapshot(created, &[])
    }

    pub(crate) fn encode_snapshot(
        &self,
        created: std::time::SystemTime,
        frontend: &[u8],
    ) -> io::Result<Vec<u8>> {
        if frontend.len() > MAX_FRONTEND_BYTES {
            return Err(invalid("Frontend data exceeds the save-state limit"));
        }
        if !self.mmu.serial.state_supported() {
            return Err(invalid(
                "Disconnect link cable / Mobile Adapter before using save states",
            ));
        }
        let cart = loaded_cartridge(self)?;
        let metadata = Metadata {
            version: VERSION,
            created_unix: created
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs(),
            title: cart.title.clone(),
            rom_sha256: digest(&cart.rom),
            model: self.model,
            cycles: self.cpu.cycles,
        };
        let boot_sha256 = self.mmu.boot_rom.as_deref().map(digest);
        let mut encoded = String::from("{");
        json::field(&mut encoded, "metadata", &metadata);
        json::field(&mut encoded, "boot_sha256", &boot_sha256);
        json::field(&mut encoded, "machine", self);
        // Older readers skip unknown fields. Keep byte-for-byte compatibility
        // for callers that only save the emulated machine.
        if !frontend.is_empty() {
            json::field(&mut encoded, "frontend", &frontend.to_vec());
        }
        encoded.push('}');
        let payload = encoded.as_bytes();
        if payload.len() > MAX_STATE_BYTES - HEADER_LEN {
            return Err(invalid("Save state exceeds size limit"));
        }
        let mut bytes = Vec::with_capacity(HEADER_LEN + payload.len());
        bytes.extend_from_slice(MAGIC);
        bytes.extend_from_slice(&VERSION.to_le_bytes());
        bytes.extend_from_slice(&sha256(payload));
        bytes.extend_from_slice(payload);
        Ok(bytes)
    }

    /// Decode and check a state without mutating this machine or its battery file.
    /// The returned candidate has no cheats, host resources or persistence paths.
    /// It can be stepped independently with the same ROM and boot image.
    /// Any optional frontend record is size-checked and discarded.
    /// For a monochrome game on CGB, an older state without a border inherits
    /// the current machine's [borrowed border](Self::borrow_sgb_border).
    ///
    /// # Errors
    /// Rejects malformed or incompatible data, including a different ROM
    /// hash, boot ROM, hardware revision, SGB mode, or invalid device state.
    /// The current machine needs a cartridge and a portable serial endpoint.
    /// A failure to start the decoder thread also returns an error.
    pub fn prepare_state(&self, bytes: &[u8]) -> io::Result<Box<GameBoy>> {
        self.prepare_snapshot(bytes, BatteryClock::Emulated)
            .map(|(machine, _)| machine)
    }

    pub(crate) fn prepare_snapshot(
        &self,
        bytes: &[u8],
        clock: BatteryClock,
    ) -> io::Result<(Box<GameBoy>, Vec<u8>)> {
        if !self.mmu.serial.state_supported() {
            return Err(invalid(
                "Disconnect link cable / Mobile Adapter before loading a state",
            ));
        }
        let data = payload(bytes)?;
        let snapshot: DecodedSnapshot = on_decoder_stack(|| json::decode(data))?;
        if snapshot.frontend.len() > MAX_FRONTEND_BYTES {
            return Err(invalid("Frontend data exceeds the save-state limit"));
        }
        let mut next = snapshot.machine;
        let current = loaded_cartridge(self)?;
        if snapshot.metadata.version != VERSION
            || snapshot.metadata.rom_sha256 != digest(&current.rom)
        {
            return Err(invalid(
                "Save state belongs to a different ROM or format version",
            ));
        }
        // Earlier players skipped border capture for monochrome games. Reuse
        // the static border around the saved LCD without attaching a live host.
        if self.model.is_cgb()
            && !current.supports_cgb()
            && next.mmu.ppu.sgb.is_none()
            && let Some(sgb) = self.mmu.ppu.sgb.as_deref()
            && !sgb.is_command_host()
            && let Some(border) = sgb.border()
        {
            next.mmu.ppu.set_sgb_border(border);
        }
        if snapshot.metadata.model != self.model
            || next.model != self.model
            || snapshot.boot_sha256 != self.mmu.boot_rom.as_deref().map(digest)
            || next.mmu.ppu.sgb.as_ref().map(|s| s.is_command_host())
                != self.mmu.ppu.sgb.as_ref().map(|s| s.is_command_host())
        {
            return Err(invalid(
                "Save state uses a different hardware model, boot ROM or SGB mode",
            ));
        }
        let cart = next
            .mmu
            .cart
            .as_mut()
            .ok_or_else(|| invalid("State has no cartridge"))?;
        if !cart.validate_state(current, self.model)
            || !next.cpu.validate_state()
            || !next.mmu.validate_state(self.model)
        {
            return Err(invalid("Save state contains invalid machine data"));
        }
        next.mmu.cart.as_mut().unwrap().rom = current.rom.clone();
        if next.cpu.stopped && std::mem::take(&mut next.cpu.stop_vram_blocked) {
            next.mmu.ppu.restore_legacy_stop();
        }
        next.mmu.sync_joypad_player();
        next.mmu.boot_rom = self.mmu.boot_rom.clone();
        // The candidate owns its own RTC. Never add the time already applied
        // to the current machine when opening the battery file.
        if let BatteryClock::CatchUpTo(now) = clock
            && snapshot.metadata.created_unix != 0
        {
            let now = now
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs();
            let seconds = now.saturating_sub(snapshot.metadata.created_unix);
            next.advance_cartridge_clock(std::time::Duration::from_secs(seconds));
        }
        Ok((next, snapshot.frontend))
    }

    /// Restore a checked state atomically in memory. Callers needing durable
    /// undo should persist [`Self::save_state`] before calling this method.
    /// A successful restore retains audio output, the monitor mix, battery
    /// file paths, cheats, watchpoint and exception rules, and CPU, trace and serial
    /// observers. It clears the monitor history and any pending hit, restores
    /// the saved portable link stub and leaves battery files untouched.
    /// It ignores optional frontend data, just like [`Self::prepare_state`].
    /// [Unwritten RAM tracking](crate::debug::Inspector::tracking_ram_writes)
    /// resumes at the next reset if enabled.
    ///
    /// # Errors
    /// See [`Self::prepare_state`] for compatibility and validation failures.
    /// The current machine and its host connections survive any failure.
    pub fn load_state(&mut self, bytes: &[u8]) -> io::Result<()> {
        let next = self.prepare_state(bytes)?;
        self.install_state(*next);
        Ok(())
    }

    pub(crate) fn install_state(&mut self, mut next: GameBoy) {
        let current = self.mmu.cart.as_mut().unwrap();
        let restored = next.mmu.cart.as_mut().unwrap();
        restored.inherit_save_path(current);
        restored.cheats = std::mem::take(&mut current.cheats);
        next.mmu.take_host_state(&mut self.mmu);
        next.mmu.watchpoints.forget_ram_history();
        *self = next;
    }
}
