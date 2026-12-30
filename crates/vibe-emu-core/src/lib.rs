//! Run Game Boy and Game Boy Color software from Rust.
//!
//! Start with [`Cartridge::try_from_bytes`] or [`Cartridge::from_file`], select
//! a [`Model`] and call [`GameBoy::with_cartridge`]. The host provides user
//! input, audio playback and display. The core uses only the standard library.
//!
//! - For a player, use [`GameBoy::run_until_frame`] and check [`gameboy::RunStop`].
//!   Pace the host with the elapsed LCD dots and [`Model::clock_hz`].
//! - For a debugger, use [`GameBoy::step`] or [`GameBoy::run_until`] and inspect
//!   state with [`GameBoy::inspect`]. See [`debug`] for memory and register edits.
//! - [Trace a scroll write](GameBoy::set_trace_observer), [inspect sound channels](GameBoy::set_audio_monitor)
//!   or [stop on a hardware exception](GameBoy::set_exception_watchpoints).
//!   These per-machine tools work with default features disabled.
//! - Exchange a game's battery save with [`GameBoy::export_sav`] and
//!   [`GameBoy::import_sav`]. Use [`GameBoy::save_state`] and [`GameBoy::load_state`]
//!   to resume the complete machine, including cartridge RAM.
//!
//! The default `state-store` feature adds filesystem slots with undo. Buffer
//! APIs work with default features disabled. The optional `cpu-trace`,
//! `apu-trace` and `ppu-trace` features send trace records to a
//! [`diagnostics::LogSink`].
//!
//! ## Play a frame
#![doc = "```"]
#![doc = include_str!("../examples/play.rs")]
#![doc = "```"]
//! ## Debug and repeat a write
#![doc = "```"]
#![doc = include_str!("../examples/debug.rs")]
#![doc = "```"]
#![forbid(unsafe_code)]
#![warn(missing_docs)]

#[macro_use]
#[path = "save_state/schema.rs"]
mod schema;

/// Diagnostic logging infrastructure for the emulator core.
pub mod diagnostics;

pub mod debug;

/// Semantic version of this `vibe-emu-core` crate.
///
/// A frontend can report this string alongside its own application version.
/// Use [`save_state::VERSION`] for the checkpoint format.
///
/// # Examples
///
/// ```rust
/// use vibe_emu_core::VERSION;
///
/// assert!(!VERSION.is_empty());
/// ```
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

// Look up the sink once and only evaluate arguments when logging is enabled.
macro_rules! core_log {
    ($level:ident, target: $target:expr, $($arg:tt)*) => {{
        if let Some(sink) = $crate::diagnostics::log_sink() {
            sink.log($crate::diagnostics::Level::$level, $target, format_args!($($arg)*));
        }
    }};
}

#[allow(unused_macros)]
macro_rules! core_trace {
    ($($arg:tt)*) => { core_log!(Trace, $($arg)*) };
}

macro_rules! core_info {
    ($($arg:tt)*) => { core_log!(Info, $($arg)*) };
}

macro_rules! core_warn {
    ($($arg:tt)*) => { core_log!(Warn, $($arg)*) };
}

/// Audio Processing Unit (APU) emulation.
mod apu;

/// Lock-free audio ring buffer used by the APU.
pub mod audio_queue;

/// Cartridge mappers (MBC) and ROM/RAM/RTC handling.
pub mod cartridge;
mod cgb_boot;
pub mod cheats;
mod persistence;

/// LR35902 CPU core.
mod cpu;

/// Machine setup, controls, video frames and execution stops.
pub mod gameboy;

pub use cartridge::Cartridge;
pub use gameboy::GameBoy;
pub use hardware::Model;

/// Hardware revisions and revision-specific quirks.
pub mod hardware;

/// Joypad input register and edge-triggered interrupt behavior.
mod input;

/// Memory map and hardware plumbing.
mod mmu;

/// Optional address watchpoints and hardware exception rules.
pub mod watchpoints;

/// Pixel Processing Unit (PPU) emulation.
mod ppu;

pub mod four_player;
pub mod printer;

/// Serial unit and link cable plumbing.
pub mod serial;

/// Divider/timer unit.
mod timer;

/// Super Game Boy host hardware.
mod sgb;

/// Versioned, validated machine snapshots.
pub mod save_state;

/// Durable save-state slots and recovery (the default `state-store` feature).
#[cfg(feature = "state-store")]
pub mod state_store;

#[cfg(test)]
extern crate self as vibe_emu_core;
#[cfg(test)]
#[expect(
    dead_code,
    reason = "the ROM runners and the unit tests share only part of this harness"
)]
#[path = "../tests/common/mod.rs"]
mod common;
#[cfg(test)]
#[path = "../tests/integration/hardware_tests.rs"]
mod hardware_tests;
#[cfg(test)]
#[path = "../tests/common/sgb_rom.rs"]
mod sgb_rom;
