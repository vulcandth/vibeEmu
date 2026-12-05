//! Cross-device tests that exercise private scheduling and state transitions.
#[path = "boot_handoff_state.rs"]
mod boot_handoff_state;
#[path = "channel_activation.rs"]
mod channel_activation;
#[path = "clock_batch.rs"]
mod clock_batch;
#[path = "debugger_memory.rs"]
mod debugger_memory;
#[path = "halt_batch.rs"]
mod halt_batch;
#[path = "mmu.rs"]
mod mmu_tests;
#[path = "model_boot.rs"]
mod model_boot;
#[path = "peripheral_batch.rs"]
mod peripheral_batch;
#[cfg(feature = "state-store")]
#[path = "save_states.rs"]
mod save_states;
#[path = "sgb.rs"]
mod sgb;
#[path = "state_buffers.rs"]
mod state_buffers;
