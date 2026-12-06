//! Cycle-accurate Game Boy / Game Boy Color emulation core.
//!
//! This crate contains the platform-agnostic emulator logic (CPU/MMU/PPU/APU/etc).
//! Frontends (desktop UI, mobile) live in separate crates and drive the core via
//! the [`gameboy`] facade.

//!
//! Use [`GameBoy::step`] for one CPU boundary, [`GameBoy::run_for_dots`] for
//! a bounded interval, and [`GameBoy::inspect`] for side-effect-free reads.
//! [`debug`] describes physical memory, register edits and per-machine observations.
//! [`save_state`] is the portable checkpoint interface. Filesystem-backed slots
//! are available with the default `state-store` feature.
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
#![allow(non_snake_case)]
#![allow(dead_code)]
#![warn(missing_docs)]

/// Diagnostic logging infrastructure for the emulator core.
pub mod diagnostics;

pub mod debug;

/// Semantic version of this `vibe-emu-core` crate.
///
/// # Examples
///
/// ```rust
/// use vibe_emu_core::VERSION;
///
/// assert!(!VERSION.is_empty());
/// ```
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[allow(unused_macros)]
macro_rules! core_trace {
	(target: $target:expr, $($arg:tt)*) => {{
		if crate::diagnostics::has_log_sink() {
			crate::diagnostics::emit(crate::diagnostics::Level::Trace, $target, format_args!($($arg)*));
		}
	}};
}

#[allow(unused_macros)]
macro_rules! core_info {
	(target: $target:expr, $($arg:tt)*) => {{
		if crate::diagnostics::has_log_sink() {
			crate::diagnostics::emit(crate::diagnostics::Level::Info, $target, format_args!($($arg)*));
		}
	}};
}

#[allow(unused_macros)]
macro_rules! core_warn {
	(target: $target:expr, $($arg:tt)*) => {{
		if crate::diagnostics::has_log_sink() {
			crate::diagnostics::emit(crate::diagnostics::Level::Warn, $target, format_args!($($arg)*));
		}
	}};
}

/// Audio Processing Unit (APU) emulation.
mod apu;

/// Lock-free audio ring buffer used by the APU.
pub mod audio_queue;

/// Cartridge mappers (MBC) and ROM/RAM/RTC handling.
pub mod cartridge;
mod cgb_boot;
mod persistence;

/// LR35902 CPU core.
mod cpu;

/// High-level facade that wires the CPU and MMU into a single machine.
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

/// Optional debugger watchpoints (read/write/execute/jump).
pub mod watchpoints;

/// Pixel Processing Unit (PPU) emulation.
mod ppu;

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
#[path = "../tests/common/mod.rs"]
mod common;
#[cfg(test)]
#[path = "../tests/integration/hardware_tests.rs"]
mod hardware_tests;
#[cfg(test)]
#[path = "../tests/common/sgb_rom.rs"]
mod sgb_rom;
