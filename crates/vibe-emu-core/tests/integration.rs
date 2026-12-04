#[path = "integration/bgb_protocol.rs"]
mod bgb_protocol;
#[path = "integration/boot_handoff_state.rs"]
mod boot_handoff_state;
#[path = "integration/bootrom_download.rs"]
mod bootrom_download;
#[path = "integration/channel_activation.rs"]
mod channel_activation;
#[path = "integration/clock_batch.rs"]
mod clock_batch;
pub mod common;
#[path = "integration/debugger_memory.rs"]
mod debugger_memory;
#[path = "integration/gambatte_harness.rs"]
mod gambatte_harness;
#[path = "integration/halt_batch.rs"]
mod halt_batch;
#[path = "integration/mmu.rs"]
mod mmu;
#[path = "integration/model_boot.rs"]
mod model_boot;
#[path = "integration/peripheral_batch.rs"]
mod peripheral_batch;
#[cfg(feature = "state-store")]
#[path = "integration/save_states.rs"]
mod save_states;
#[path = "integration/sgb.rs"]
mod sgb;
#[path = "common/sgb_rom.rs"]
mod sgb_rom;
#[path = "integration/state_buffers.rs"]
mod state_buffers;
#[path = "integration/version_api.rs"]
mod version_api;
