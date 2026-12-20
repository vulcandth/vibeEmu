#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use std::path::PathBuf;
use vibe_emu_core::gameboy::{BankMatch, Breakpoint, RunStop};
use vibe_emu_core::gameboy::{Buttons, FrameSource, Player};
mod analysis;
mod app_settings;
mod audio;
mod capture;
mod crash_report;
mod debug_controls;
mod debug_run;
mod desktop;
mod develop;
mod develop_layout;
mod disassembly;
mod display;
mod exceptions;
mod execution;
mod help;
#[cfg(target_os = "macos")]
mod macos;
mod memory;
mod problem;
mod recorder;
mod rom;
use problem::Problem;
mod save_states;
mod shortcuts;
mod sound;
mod value_editor;
mod video;
#[cfg(test)]
mod visual_tests;
mod window_sizing;
mod workspace;
use vibe_emu_frontend::{Action, SettingsCategory as OptionsTab, Workspace};
mod input_timing;
mod keybinds;
mod keyboard;
mod network_link;
mod ui;
mod ui_config;

use clap::{Parser, ValueEnum};
use eframe::{egui, egui_wgpu, wgpu};
use log::{debug, error, info, warn};
use rfd::FileDialog;
use std::io::{BufWriter, Cursor};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant};
use vibe_emu_core::serial::NullLinkPort;
use vibe_emu_core::{cartridge::Cartridge, gameboy::GameBoy, hardware::Model};
use vibe_emu_mobile::{MobileAdapter, MobileAdapterDevice, MobileLinkPort};

#[cfg(not(target_os = "android"))]
use gilrs::{Axis as GamepadAxis, Button as GamepadButton, GamepadId, Gilrs};

use crossbeam_channel as cb;
use keybinds::{KeyBindings, RebindTarget};
use network_link::{LinkCommand, LinkEvent};
use ui::debugger::{BreakpointSpec, DebuggerPauseReason, DebuggerState};
use ui::snapshot::UiSnapshot;
use ui_config::{
    AxisFilter, DisplayEffect, EmulationMode, SerialPeripheralKind, UiConfig, VideoFilterConfig,
    WindowSize,
};

const MAX_RECENT_ROMS: usize = 10;
const GB_FPS: f64 = 59.7275;
const FRAME_TIME: Duration = Duration::from_nanos((1e9_f64 / GB_FPS) as u64);
const APP_NAME: &str = "vibeEmu";
const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
const APP_LICENSE: &str = env!("CARGO_PKG_LICENSE");
const APP_GITHUB_URL: &str = "https://github.com/vulcandth/vibeEmu";
#[cfg(not(target_os = "android"))]
struct GamepadInput {
    gilrs: Gilrs,
    active: Option<GamepadId>,
    players: [Option<GamepadId>; 4],
    axis_deadzone: f32,
}

#[cfg(not(target_os = "android"))]
impl GamepadInput {
    fn try_new() -> Option<Self> {
        let gilrs = Gilrs::new().ok()?;
        Some(Self {
            gilrs,
            active: None,
            players: [None; 4],
            axis_deadzone: 0.45,
        })
    }

    fn sample(&mut self, multiplayer: bool) -> ([u8; 4], bool) {
        while let Some(ev) = self.gilrs.next_event() {
            self.active = Some(ev.id);
        }
        for slot in &mut self.players {
            if slot.is_some_and(|id| !self.gilrs.gamepad(id).is_connected()) {
                *slot = None;
            }
        }
        for (id, _) in self.gilrs.gamepads().filter(|(_, gp)| gp.is_connected()) {
            if !self.players.contains(&Some(id))
                && let Some(slot) = self.players.iter_mut().find(|slot| slot.is_none())
            {
                *slot = Some(id);
            }
        }
        let mut states = [0xff; 4];
        let mut fast_forward = false;
        if multiplayer {
            for (player, id) in self.players.iter().enumerate() {
                if let Some(id) = id {
                    let (state, fast) = self.sample_pad(*id);
                    states[player] = state;
                    if player == 0 {
                        fast_forward = fast;
                    }
                }
            }
        } else if let Some(id) = self
            .active
            .filter(|&id| self.gilrs.gamepad(id).is_connected())
            .or_else(|| self.players.iter().flatten().next().copied())
        {
            (states[0], fast_forward) = self.sample_pad(id);
        }
        (states, fast_forward)
    }

    fn sample_pad(&self, id: GamepadId) -> (u8, bool) {
        let gp = self.gilrs.gamepad(id);

        let mut state = 0xFFu8;

        let pressed =
            |btn: GamepadButton| gp.button_data(btn).map(|d| d.is_pressed()).unwrap_or(false);

        if pressed(GamepadButton::DPadRight) {
            state &= !0x01;
        }
        if pressed(GamepadButton::DPadLeft) {
            state &= !0x02;
        }
        if pressed(GamepadButton::DPadUp) {
            state &= !0x04;
        }
        if pressed(GamepadButton::DPadDown) {
            state &= !0x08;
        }

        if pressed(GamepadButton::South) {
            state &= !0x10;
        }
        if pressed(GamepadButton::East) {
            state &= !0x20;
        }
        if pressed(GamepadButton::Select) {
            state &= !0x40;
        }
        if pressed(GamepadButton::Start) {
            state &= !0x80;
        }

        if let Some(x) = gp.axis_data(GamepadAxis::LeftStickX).map(|d| d.value()) {
            if x > self.axis_deadzone {
                state &= !0x01;
            } else if x < -self.axis_deadzone {
                state &= !0x02;
            }
        }
        if let Some(y) = gp.axis_data(GamepadAxis::LeftStickY).map(|d| d.value()) {
            if y < -self.axis_deadzone {
                state &= !0x04;
            } else if y > self.axis_deadzone {
                state &= !0x08;
            }
        }

        let fast_forward =
            pressed(GamepadButton::RightTrigger) || pressed(GamepadButton::RightTrigger2);

        (state, fast_forward)
    }
}

use std::sync::LazyLock;
static VIEWPORT_DEBUGGER: LazyLock<egui::ViewportId> =
    LazyLock::new(|| egui::ViewportId::from_hash_of("debugger"));
static VIEWPORT_OPTIONS: LazyLock<egui::ViewportId> =
    LazyLock::new(|| egui::ViewportId::from_hash_of("options"));
static VIEWPORT_ABOUT: LazyLock<egui::ViewportId> =
    LazyLock::new(|| egui::ViewportId::from_hash_of("about"));
static VIEWPORT_STATES: LazyLock<egui::ViewportId> =
    LazyLock::new(|| egui::ViewportId::from_hash_of("save_states"));
static VIEWPORT_READER: LazyLock<egui::ViewportId> =
    LazyLock::new(|| egui::ViewportId::from_hash_of("document"));

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
enum LogLevelArg {
    Off,
    Error,
    Warn,
    Info,
    Debug,
    Trace,
}

impl LogLevelArg {
    fn as_filter_str(self) -> &'static str {
        match self {
            LogLevelArg::Off => "off",
            LogLevelArg::Error => "error",
            LogLevelArg::Warn => "warn",
            LogLevelArg::Info => "info",
            LogLevelArg::Debug => "debug",
            LogLevelArg::Trace => "trace",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
enum MobileDeviceArg {
    Blue,
    Yellow,
    Green,
    Red,
}

impl From<MobileDeviceArg> for MobileAdapterDevice {
    fn from(value: MobileDeviceArg) -> Self {
        match value {
            MobileDeviceArg::Blue => MobileAdapterDevice::Blue,
            MobileDeviceArg::Yellow => MobileAdapterDevice::Yellow,
            MobileDeviceArg::Green => MobileAdapterDevice::Green,
            MobileDeviceArg::Red => MobileAdapterDevice::Red,
        }
    }
}

#[derive(Parser)]
struct Args {
    /// ROM file to open. Required for --headless.
    rom: Option<std::path::PathBuf>,

    /// Force the original Game Boy model.
    #[arg(long, conflicts_with = "cgb")]
    dmg: bool,

    /// Use a neutral grayscale palette for monochrome games.
    #[arg(long)]
    dmg_neutral: bool,

    /// Force the Game Boy Color model.
    #[arg(long, conflicts_with = "dmg")]
    cgb: bool,

    /// Select hardware, overriding automatic cartridge detection.
    #[arg(long, value_parser = ["dmg", "mgb", "sgb", "sgb2", "cgb", "cgb-sgb", "sgb-cgb", "cgb-sgb-border", "auto-cgb", "auto-sgb", "agb0", "agb"], conflicts_with_all = ["dmg", "cgb"])]
    model: Option<String>,

    /// Run this boot ROM for the selected hardware.
    #[arg(long)]
    bootrom: Option<std::path::PathBuf>,

    /// SGB boot ROM for the initial-border donor (independent of --bootrom).
    #[arg(long)]
    sgb_bootrom: Option<std::path::PathBuf>,

    /// Open the Develop workspace and pause before the first instruction.
    #[arg(long)]
    debug: bool,

    /// Set the default log filter. RUST_LOG takes precedence.
    #[arg(long, value_enum)]
    log_level: Option<LogLevelArg>,

    /// Run the ROM without a window or audio output.
    #[arg(long)]
    headless: bool,

    /// Run this many frames in headless mode (default 600).
    #[arg(long)]
    frames: Option<usize>,

    /// Run this many emulated seconds, rounded up to whole frames. Overrides --frames.
    #[arg(long)]
    seconds: Option<u64>,

    /// Ignored. Use --frames or --seconds in headless mode.
    #[arg(long)]
    cycles: Option<u64>,

    /// Attach the Mobile Adapter GB and apply any adapter overrides below.
    #[arg(long)]
    mobile: bool,

    /// Override the adapter profile path (default mobile.config).
    #[arg(long)]
    mobile_config: Option<std::path::PathBuf>,

    /// Select the adapter color with --mobile.
    #[arg(long, value_enum)]
    mobile_device: Option<MobileDeviceArg>,

    /// Set unmetered service with --mobile. Pass =false for metered service.
    #[arg(long, num_args = 0..=1, default_missing_value = "true", require_equals = true)]
    mobile_unmetered: Option<bool>,

    /// Primary DNS address for --mobile, optionally including a port.
    #[arg(long)]
    mobile_dns1: Option<String>,

    /// Secondary DNS address for --mobile, optionally including a port.
    #[arg(long)]
    mobile_dns2: Option<String>,

    /// Relay address for --mobile, optionally including a port.
    #[arg(long)]
    mobile_relay: Option<String>,

    /// Listening port for direct calls with --mobile.
    #[arg(long)]
    mobile_p2p_port: Option<u16>,

    /// Ignored. Use --log-level to configure application logs.
    #[arg(long)]
    mobile_diag: bool,

    /// Read desktop keyboard shortcuts from this file.
    #[arg(long)]
    keybinds: Option<std::path::PathBuf>,
}

fn init_logging(args: &Args) {
    let default_filter = if let Some(level) = args.log_level {
        level.as_filter_str()
    } else if cfg!(debug_assertions) {
        LogLevelArg::Info.as_filter_str()
    } else {
        LogLevelArg::Off.as_filter_str()
    };

    let mut logger =
        env_logger::Builder::from_env(env_logger::Env::default().default_filter_or(default_filter));
    logger.filter_module("wgpu", log::LevelFilter::Warn);
    logger.filter_module("wgpu_core", log::LevelFilter::Warn);
    logger.filter_module("wgpu_hal", log::LevelFilter::Off);
    logger.filter_module("naga", log::LevelFilter::Warn);
    logger.filter_module("egui_wgpu", log::LevelFilter::Warn);
    logger.format_timestamp_millis().init();

    struct CoreLogForwarder;

    impl vibe_emu_core::diagnostics::LogSink for CoreLogForwarder {
        fn log(
            &self,
            level: vibe_emu_core::diagnostics::Level,
            target: &'static str,
            args: std::fmt::Arguments,
        ) {
            match level {
                vibe_emu_core::diagnostics::Level::Trace => {
                    log::trace!(target: target, "{}", args);
                }
                vibe_emu_core::diagnostics::Level::Info => {
                    log::info!(target: target, "{}", args);
                }
                vibe_emu_core::diagnostics::Level::Warn => {
                    log::warn!(target: target, "{}", args);
                }
            }
        }
    }

    let _ = vibe_emu_core::diagnostics::try_set_log_sink(Box::new(CoreLogForwarder));
}

fn load_window_icon() -> Option<egui::IconData> {
    let icon_data = include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../gfx/vibeEmu_512px.png"
    ));
    let cursor = Cursor::new(&icon_data[..]);
    let mut decoder = png::Decoder::new(cursor);
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    let buffer_size = reader.output_buffer_size()?;
    let mut buf = vec![0; buffer_size];
    let info = reader.next_frame(&mut buf).ok()?;
    let data = &buf[..info.buffer_size()];
    let pixel_count = info.width as usize * info.height as usize;
    let mut rgba = Vec::with_capacity(pixel_count * 4);
    match reader.info().color_type {
        png::ColorType::Rgba => rgba.extend_from_slice(data),
        png::ColorType::Rgb => {
            for chunk in data.as_chunks::<3>().0 {
                rgba.extend_from_slice(&[chunk[0], chunk[1], chunk[2], 0xFF]);
            }
        }
        png::ColorType::Grayscale => {
            for &g in data {
                rgba.extend_from_slice(&[g, g, g, 0xFF]);
            }
        }
        png::ColorType::GrayscaleAlpha => {
            for chunk in data.as_chunks::<2>().0 {
                rgba.extend_from_slice(&[chunk[0], chunk[0], chunk[0], chunk[1]]);
            }
        }
        _ => return None,
    }
    Some(egui::IconData {
        rgba,
        width: info.width,
        height: info.height,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
enum SerialPeripheral {
    #[default]
    None,
    MobileAdapter,
    LinkCable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
enum LinkCableState {
    #[default]
    Disconnected,
    Listening,
    Connecting,
    Connected,
}

#[derive(Clone, PartialEq, Eq)]
struct LoadConfig {
    dmg_revision: u8,
    cgb_revision: u8,
    emulation_mode: EmulationMode,
    dmg_neutral: bool,
    bootrom_override: Option<Vec<u8>>,
    bootrom_paths: [Option<std::path::PathBuf>; 7],
    sgb_bootrom_override: Option<Vec<u8>>,
}

fn configured_bootrom_data(
    config: &LoadConfig,
    model: Model,
    donor: bool,
) -> Result<Option<Vec<u8>>, String> {
    let override_data = if donor {
        &config.sgb_bootrom_override
    } else {
        &config.bootrom_override
    };
    let data = if let Some(data) = override_data {
        Some(data.clone())
    } else {
        let index = match model {
            Model::Dmg(_) => 0,
            Model::Mgb => 1,
            Model::Sgb => 2,
            Model::Sgb2 => 3,
            Model::Cgb(_) => 4,
            Model::Agb0 => 5,
            Model::Agb => 6,
        };
        config.bootrom_paths[index]
            .as_ref()
            .map(|path| {
                std::fs::read(path)
                    .map_err(|e| format!("Cannot read {model:?} boot ROM {}: {e}", path.display()))
            })
            .transpose()?
    };
    data.map(|bytes| vibe_emu_core::gameboy::normalize_boot_rom(model, bytes))
        .transpose()
        .map_err(|error| error.to_string())
}

/// Shared by command-line startup and interactive loads so both paths use identical models and BIOSes.
fn create_machine(cart: Option<Cartridge>, config: &LoadConfig) -> Result<Box<GameBoy>, String> {
    let model = cart.as_ref().map_or_else(
        || config.emulation_mode.model(false),
        |cart| config.emulation_mode.model_for_cart(cart),
    );
    use vibe_emu_core::hardware::{CgbRevision, DmgRevision};
    let model = match model {
        Model::Dmg(_) => Model::Dmg(
            [
                DmgRevision::Rev0,
                DmgRevision::RevA,
                DmgRevision::RevB,
                DmgRevision::RevC,
            ][usize::from(config.dmg_revision.min(3))],
        ),
        Model::Cgb(_) => Model::Cgb(
            [
                CgbRevision::Rev0,
                CgbRevision::RevA,
                CgbRevision::RevB,
                CgbRevision::RevC,
                CgbRevision::RevD,
                CgbRevision::RevE,
            ][usize::from(config.cgb_revision.min(5))],
        ),
        model => model,
    };
    let boot = configured_bootrom_data(config, model, false)?;
    // Keep machine ownership on the heap across startup, loader messages and
    // UI replacement. Returning GameBoy by value creates several large stack
    // temporaries, overflowing the Windows main thread before the window opens.
    let mut gb = match cart {
        Some(cart) => {
            Box::new(GameBoy::with_cartridge(model, cart, boot).map_err(|error| error.to_string())?)
        }
        None => Box::new(GameBoy::from_boot_rom(model, boot).map_err(|error| error.to_string())?),
    };
    if config.emulation_mode == EmulationMode::ForceCgbSgb {
        gb.enable_sgb_extensions();
    }
    if config.emulation_mode == EmulationMode::CgbInitialSgbBorder
        && gb
            .cartridge()
            .is_some_and(|c| c.supports_cgb() && c.supports_sgb())
    {
        let boot = configured_bootrom_data(config, Model::Sgb, true)?;
        if !gb.borrow_sgb_border(boot.as_deref(), 600) {
            info!("No initial SGB border supplied within 600 frames; continuing in CGB mode");
        }
    }
    if config.dmg_neutral {
        gb.set_dmg_palette([0xffffff, 0xaaaaaa, 0x555555, 0]);
    }
    Ok(gb)
}

// Constructors and initial-border capture can hold a second machine while
// assembling its PPU/MMU. Keep that work off the platform event-loop stack,
// including in debug builds, and transfer only boxed ownership to the UI.
const ROM_LOADER_STACK_SIZE: usize = 16 * 1024 * 1024;

#[derive(Clone, Copy)]
struct Speed {
    factor: f32,
    fast: bool,
}

enum EmuCommand {
    FlushBattery(mpsc::Sender<Result<(), String>>),
    State(
        save_states::Request,
        PathBuf,
        mpsc::Sender<save_states::Reply>,
    ),
    SetPaused(bool),
    /// Temporarily stop advancing the machine without ending a debugger run.
    SuspendForFocus(bool),
    Run(debug_run::DebugRun, execution::RunMode),
    EndCapture,
    LiveEvents(Option<recorder::Live>),
    AudioMonitor(Option<[bool; 4]>),
    Reset,
    SetSpeed(Speed),
    UpdateInput {
        state: u8,
        at: Instant,
    },
    UpdateSgbInput([u8; 3]),
    UpdateBreakpoints(Vec<ui::debugger::BreakpointRule>),
    Shutdown,
}

use vibe_emu_core::debug::Register as RegisterId;

enum EmuEvent {
    Frame(Vec<u32>),
    Stopped(DebuggerPauseReason),
}

struct EmuThreadChannels {
    rx: mpsc::Receiver<EmuCommand>,
    frame_tx: cb::Sender<EmuEvent>,
    frame_pool_tx: cb::Sender<Vec<u32>>,
    frame_pool_rx: cb::Receiver<Vec<u32>>,
}

fn poll_frame_commands(
    rx: &mpsc::Receiver<EmuCommand>,
    deferred: &mut std::collections::VecDeque<EmuCommand>,
    input: &mut input_timing::InputQueue,
) {
    while let Ok(command) = rx.try_recv() {
        if !deferred.is_empty() {
            // A reset/pause/register edit must retain its order relative to
            // later button edges, even though controls wait for this frame.
            deferred.push_back(command);
            continue;
        }
        match command {
            EmuCommand::UpdateInput { state, at } => input.push(at, state),
            other => deferred.push_back(other),
        }
    }
}

fn run_emulator_thread(
    gb: Arc<Mutex<Box<GameBoy>>>,
    mut speed: Speed,
    initial_paused: bool,
    channels: EmuThreadChannels,
    signals: network_link::Signals,
) {
    let network_link::Signals {
        external_clock_pending,
        slave_ready,
        timestamp: link_timestamp,
    } = signals;
    let EmuThreadChannels {
        rx,
        frame_tx,
        frame_pool_tx,
        frame_pool_rx,
    } = channels;

    let mut paused = initial_paused;
    let mut suspended = false;
    let mut next_frame = Instant::now() + FRAME_TIME;
    let mut execution = execution::Execution::default();
    let mut capture: Option<recorder::Recorder> = None;
    let mut live: Option<recorder::Recorder> = None;
    let mut cumulative_bgb_timestamp: u32 = 0;
    let mut input_queue = input_timing::InputQueue::default();
    let mut deferred_commands = std::collections::VecDeque::new();

    loop {
        while let Some(cmd) = deferred_commands.pop_front().or_else(|| rx.try_recv().ok()) {
            match cmd {
                EmuCommand::FlushBattery(reply) => {
                    // The pause command immediately preceding this in the
                    // queue completes the last frame before SRAM is flushed.
                    let _ = reply.send(rom::flush_battery(&gb));
                }
                EmuCommand::SuspendForFocus(value) => {
                    // Native window activation can briefly leave all viewports
                    // unfocused. Preserve the run target and any recording.
                    suspended = value;
                    next_frame = Instant::now() + FRAME_TIME;
                }
                EmuCommand::SetPaused(p) => {
                    debug!("[emu] SetPaused({p})");
                    paused = p;
                    if let Some(session) = capture.take() {
                        session.finish();
                    }
                    execution.cancel();
                    next_frame = Instant::now() + FRAME_TIME;
                }
                EmuCommand::Run(run, mode) => {
                    if let Some(session) = capture.take() {
                        session.finish();
                    }
                    execution.begin(run, matches!(mode, execution::RunMode::Frame));
                    if let execution::RunMode::Record(plan) = mode {
                        capture = Some(recorder::Recorder::new(plan));
                    }
                    paused = false;
                    next_frame = Instant::now() + FRAME_TIME;
                }
                EmuCommand::EndCapture => {
                    if let Some(session) = capture.take()
                        && session.finish()
                    {
                        paused = true;
                        execution.cancel();
                        let _ = frame_tx.send(EmuEvent::Stopped(DebuggerPauseReason::Capture));
                    }
                }
                EmuCommand::LiveEvents(feed) => live = feed.map(recorder::Recorder::live),
                EmuCommand::AudioMonitor(muted) => {
                    if let Ok(mut gb) = gb.lock() {
                        gb.set_audio_monitor(muted);
                    }
                }
                EmuCommand::State(request, root, reply) => {
                    let result = match gb.lock() {
                        Ok(mut gb) => {
                            input_queue.apply_all(&mut gb);
                            let result = save_states::execute(&mut gb, &root, request);
                            if result.restored {
                                capture = None;
                                live = None;
                                execution.cancel();
                                for player in 0..4 {
                                    gb.restore_buttons(
                                        Player::from_index(player).unwrap(),
                                        Buttons::default(),
                                    );
                                }
                                input_queue = input_timing::InputQueue::default();
                                next_frame = Instant::now() + FRAME_TIME;
                            }
                            result
                        }
                        Err(e) => save_states::Reply::error(e.to_string()),
                    };
                    let _ = reply.send(result);
                }
                EmuCommand::Reset => {
                    capture = None;
                    live = None;
                    execution.cancel();
                    info!("[reset] emu-thread reset start");
                    if let Ok(mut gb) = gb.lock() {
                        input_queue.apply_all(&mut gb);
                        if gb.has_boot_rom() {
                            gb.reset_power_on();
                        } else {
                            gb.reset();
                        }
                        next_frame = Instant::now() + FRAME_TIME;
                        if paused {
                            let _ =
                                frame_tx.try_send(EmuEvent::Stopped(DebuggerPauseReason::Manual));
                        }
                        info!("[reset] emu-thread reset complete");
                    } else {
                        error!("[reset] emu-thread failed to lock gb for reset");
                    }
                }
                EmuCommand::SetSpeed(s) => {
                    speed = s;
                    next_frame = Instant::now()
                        + Duration::from_secs_f64(1.0 / (GB_FPS * speed.factor as f64));
                }
                EmuCommand::UpdateInput { state, at } => {
                    input_queue.push(at, state);
                }
                EmuCommand::UpdateSgbInput(states) => {
                    if let Ok(mut gb) = gb.lock() {
                        for (player, state) in states.into_iter().enumerate() {
                            gb.set_buttons(
                                Player::from_index(player + 1).unwrap(),
                                Buttons::from_active_low(state),
                            );
                        }
                    }
                }
                EmuCommand::UpdateBreakpoints(bps) => execution.update(bps),
                EmuCommand::Shutdown => {
                    return;
                }
            }
        }

        if paused || suspended {
            if let Ok(mut gb) = gb.lock() {
                input_queue.apply_all(&mut gb);
            }
            std::thread::sleep(Duration::from_millis(10));
            continue;
        }

        let clock_hz = gb
            .lock()
            .map(|gb| gb.model().clock_hz())
            .unwrap_or(4_194_304);
        let frame_duration =
            Duration::from_secs_f64(70_224.0 / (f64::from(clock_hz) * speed.factor as f64));
        let input_frame = input_timing::InputFrame {
            start: next_frame - frame_duration,
            duration: frame_duration,
            fast: speed.fast,
        };

        if !speed.fast {
            let now = Instant::now();
            if now < next_frame {
                std::thread::sleep(next_frame - now);
            }

            // Advance next_frame by the frame duration, keeping a fixed schedule.
            // Allow catching up from small delays (up to ~3 frames behind) naturally,
            // only reset if we fall too far behind to prevent runaway catch-up.
            next_frame += frame_duration;
            let max_behind = frame_duration * 3;
            if next_frame + max_behind < Instant::now() {
                next_frame = Instant::now();
            }
        } else {
            // Fast forward: run as fast as possible, reset timing when we exit fast mode
            next_frame = Instant::now() + frame_duration;
        }
        // Include transitions received during the pacing sleep. Their host
        // timestamps locate them within the frame about to be emulated.
        poll_frame_commands(&rx, &mut deferred_commands, &mut input_queue);

        if !deferred_commands.is_empty() {
            // Dispatch a pause requested during the pacing sleep before advancing.
            // Keep the original deadline for inspector and controller changes.
            next_frame -= frame_duration;
            continue;
        }

        let mut frame_buf = frame_pool_rx
            .try_recv()
            .unwrap_or_else(|_| vec![0u32; 160 * 144]);

        let mut pause_event = None;

        if let Ok(mut gb) = gb.lock() {
            crash_report::record(&mut gb, "frame begin");
            let frame_count_before = gb.frame(FrameSource::Display).number();
            let frame_start_dots = gb.elapsed_dots();
            if live.as_ref().is_some_and(recorder::Recorder::disconnected) {
                live = None;
            }
            if let Some(session) = capture.as_mut().or(live.as_mut()) {
                session.begin_frame(&mut gb);
            }

            let mut ext_clock_active = false;
            let mut ext_clock_bits_remaining: u8 = 0;
            let mut ext_clock_cycle_accum: u32 = 0;
            let mut ext_clock_dot_cycles_per_bit: u32 = 512;

            while gb.frame(FrameSource::Display).number() == frame_count_before {
                poll_frame_commands(&rx, &mut deferred_commands, &mut input_queue);
                let elapsed = gb.elapsed_dots() - frame_start_dots;
                input_queue.apply_due(&mut gb, elapsed, input_frame);
                let input_budget = input_queue.budget(elapsed, input_frame);
                let prev_dot_div = gb.inspect().timer().dot_div;
                pause_event = if let Some(session) = capture.as_mut().or(live.as_mut()) {
                    session.slice(&mut gb, &mut execution, input_budget.into())
                } else {
                    execution.slice(&mut gb, input_budget.into()).1
                };
                let dot_div_delta = gb.inspect().timer().dot_div.wrapping_sub(prev_dot_div) as u32;
                // Update cumulative timestamp for BGB protocol (2 MiHz = dot_div / 2)
                // BGB expects a 31-bit timestamp that grows continuously, not a wrapped 16-bit value
                cumulative_bgb_timestamp = cumulative_bgb_timestamp.wrapping_add(dot_div_delta / 2);
                let bgb_ts = cumulative_bgb_timestamp & 0x7FFF_FFFF;
                link_timestamp.store(bgb_ts, std::sync::atomic::Ordering::Release);

                // Update slave ready state for the network thread
                if let Some(byte) = gb.pending_external_byte() {
                    slave_ready.set_ready(byte);
                } else {
                    slave_ready.set_not_ready();
                }

                // Poll for pending external clock transfers (link cable slave mode)
                // Check if the network received a byte from master AND the game has set up
                // an external clock transfer
                let ext_pending = external_clock_pending.is_pending();
                let has_transfer = gb.pending_external_byte().is_some();
                if ext_pending && has_transfer {
                    if !ext_clock_active {
                        ext_clock_active = true;
                        ext_clock_bits_remaining = 8;
                        ext_clock_cycle_accum = 0;
                        ext_clock_dot_cycles_per_bit =
                            external_clock_pending.dot_cycles_per_bit().max(1);
                        log::debug!(
                            "External clock transfer armed; pacing clock pulses at {} dot cycles/bit",
                            ext_clock_dot_cycles_per_bit
                        );
                    }

                    ext_clock_cycle_accum = ext_clock_cycle_accum.saturating_add(dot_div_delta);

                    while ext_clock_bits_remaining != 0
                        && ext_clock_cycle_accum >= ext_clock_dot_cycles_per_bit
                    {
                        ext_clock_cycle_accum -= ext_clock_dot_cycles_per_bit;
                        gb.clock_link(1);

                        if !gb.pending_external_byte().is_some() {
                            break;
                        }

                        ext_clock_bits_remaining = ext_clock_bits_remaining.saturating_sub(1);
                    }

                    if !gb.pending_external_byte().is_some() || ext_clock_bits_remaining == 0 {
                        ext_clock_active = false;
                        ext_clock_bits_remaining = 0;
                        ext_clock_cycle_accum = 0;
                        ext_clock_dot_cycles_per_bit = 512;
                        external_clock_pending.clear();
                        log::debug!("External clock transfer completed");
                    }
                } else {
                    // Reset pacing state if the pending flag clears or the transfer disappears.
                    ext_clock_active = false;
                    ext_clock_bits_remaining = 0;
                    ext_clock_cycle_accum = 0;
                    ext_clock_dot_cycles_per_bit = 512;
                }
                if pause_event.is_some() {
                    break;
                }
            }
            if let Some(session) = capture.as_mut().or(live.as_mut()) {
                let complete = gb.frame(FrameSource::Display).number() != frame_count_before;
                let done = session.end_frame(&mut gb, complete);
                if (done || pause_event.is_some())
                    && let Some(session) = capture.take()
                    && session.finish()
                    && pause_event.is_none()
                {
                    pause_event = Some(EmuEvent::Stopped(DebuggerPauseReason::Capture));
                }
            }
            gb.frame(FrameSource::Display).copy_to(&mut frame_buf);
        }

        if let Some(event) = pause_event {
            paused = true;
            execution.cancel();
            let _ = frame_pool_tx.try_send(frame_buf);
            let _ = frame_tx.send(event);
            continue;
        }

        if let Err(error) = frame_tx.try_send(EmuEvent::Frame(frame_buf))
            && let EmuEvent::Frame(frame) = error.into_inner()
        {
            // Fast-forward can outrun presentation. Reuse the skipped frame.
            let _ = frame_pool_tx.try_send(frame);
        }
    }
}

struct VibeEmuApp {
    #[cfg(target_os = "macos")]
    menu: Option<macos::MenuBar>,
    states: save_states::StateUi,
    gb: Arc<Mutex<Box<GameBoy>>>,
    emu_tx: mpsc::Sender<EmuCommand>,
    frame_rx: cb::Receiver<EmuEvent>,
    frame_pool_tx: cb::Sender<Vec<u32>>,
    _audio_stream: Option<cpal::Stream>,

    sound_enabled: Arc<AtomicBool>,

    ui_config_path: std::path::PathBuf,
    ui_config: UiConfig,

    screen: display::Screen,
    logo_texture: Option<egui::TextureHandle>,
    paused: bool,
    current_rom_path: Option<std::path::PathBuf>,
    keybinds: KeyBindings,
    keybinds_path: std::path::PathBuf,
    joypad_state: u8,
    sgb_joypad_states: [u8; 3],
    fast_forward: bool,
    pending_rom_load: Option<std::path::PathBuf>,

    #[cfg(not(target_os = "android"))]
    gamepad: Option<GamepadInput>,

    show_debugger: bool,
    show_options: bool,
    show_about: bool,
    reader: Option<help::Reader>,

    show_game_menu: bool,
    // Session-only. Always launch with the menu and the user's chosen status bar.
    picture_only: bool,
    focus_paused: bool,
    develop_layout: develop_layout::DevelopLayout,
    settings_search: String,
    audio_controls: Arc<audio::OutputControls>,

    active_load_config: LoadConfig,

    // Options window state
    emulation_mode: EmulationMode,
    bootrom_override: Option<Vec<u8>>,
    bootrom_paths: [String; 7],
    sgb_bootrom_override: Option<Vec<u8>>,
    dmg_neutral: bool,
    loading: Option<rom::Pending>,
    quit: rom::Quit,
    problem: Option<Problem>,
    sizing: window_sizing::Sizing,
    rebinding: Option<app_settings::KeyCapture>,
    options_tab: OptionsTab,

    // Debugger state
    analysis: analysis::Analysis,
    sound: sound::Viewer,
    debugger_snapshot: Option<Arc<UiSnapshot>>,
    debugger_state: DebuggerState,
    add_breakpoint_input: String,
    goto_disasm_input: String,

    // VRAM Viewer state
    vram_viewer: video::Viewer,

    // Watchpoints window state
    watchpoints: ui::watchpoints::WatchpointsState,

    // Register editing popup state
    stopwatch_start: Option<u64>,
    value_editor: Option<value_editor::Editor>,

    // Memory viewer state
    memory: memory::State,

    // Mobile Adapter state
    mobile_config_path: PathBuf,
    mobile_error: Option<String>,
    mobile_adapter: Option<Arc<Mutex<MobileAdapter>>>,

    // Serial peripheral state
    serial_peripheral: SerialPeripheral,
    link_cable_state: LinkCableState,
    link: Option<network_link::Session>,
    link_signals: network_link::Signals,
    link_host: String,
    link_port: String,

    // Status bar state
    last_screenshot: Option<desktop::paths::SavedFile>,
    last_fps_update: std::time::Instant,
    frame_count_since_update: u64,
    current_fps: f64,
}

impl VibeEmuApp {
    fn persist_runtime_settings(&mut self) {
        self.ui_config.sound_enabled = self.sound_enabled.load(Ordering::Relaxed);
        self.ui_config.emulation_mode = self.emulation_mode;
        self.save_ui_config();
    }

    #[allow(clippy::too_many_arguments)]
    fn new(
        cc: &eframe::CreationContext<'_>,
        gb: Arc<Mutex<Box<GameBoy>>>,
        emu_tx: mpsc::Sender<EmuCommand>,
        frame_rx: cb::Receiver<EmuEvent>,
        frame_pool_tx: cb::Sender<Vec<u32>>,
        rom_path: Option<std::path::PathBuf>,
        keybinds: KeyBindings,
        keybinds_path: std::path::PathBuf,
        load_config: LoadConfig,
        ui_config_path: std::path::PathBuf,
        ui_config: UiConfig,
        mobile_config_path: PathBuf,
        link_signals: network_link::Signals,
    ) -> Self {
        desktop::install(&cc.egui_ctx);
        let paused = rom_path.is_none();
        if paused {
            let _ = emu_tx.send(EmuCommand::SetPaused(true));
        }

        let sound_enabled = Arc::new(AtomicBool::new(ui_config.sound_enabled));

        let active_load_config = load_config.clone();
        let LoadConfig {
            dmg_revision: _,
            cgb_revision: _,
            emulation_mode,
            dmg_neutral,
            bootrom_override,
            bootrom_paths,
            sgb_bootrom_override,
        } = load_config;

        let audio_controls = Arc::new(audio::OutputControls::default());
        audio_controls.set(ui_config.preferences.volume, ui_config.preferences.mono);
        // An offscreen test context has no native window or host devices.
        let native = cc.winit_window().is_some();
        let audio_stream = if native && let Ok(mut gb_lock) = gb.lock() {
            audio::start_stream(
                &mut gb_lock,
                true,
                sound_enabled.clone(),
                audio_controls.clone(),
            )
        } else {
            None
        };

        if let Some(palette) = ui_config.dmg_palette
            && let Ok(mut gb) = gb.lock()
        {
            gb.set_dmg_palette(palette);
        }
        let framebuffer = gb
            .lock()
            .map(|gb| {
                gb.frame(FrameSource::Display)
                    .contiguous_pixels()
                    .unwrap()
                    .to_vec()
            })
            .unwrap_or_else(|_| vec![0; 160 * 144]);
        let mut app = Self {
            gb,
            emu_tx,
            frame_rx,
            frame_pool_tx,
            _audio_stream: audio_stream,

            sound_enabled,

            develop_layout: develop_layout::DevelopLayout::load(
                ui_config_path.with_file_name("workspace.json"),
            ),
            states: Default::default(),
            ui_config_path,
            ui_config,
            screen: display::Screen::new(framebuffer),
            logo_texture: None,
            paused,
            current_rom_path: None,
            keybinds,
            keybinds_path,
            joypad_state: 0xFF,
            sgb_joypad_states: [0xff; 3],
            fast_forward: false,
            pending_rom_load: None,

            #[cfg(not(target_os = "android"))]
            gamepad: native.then(GamepadInput::try_new).flatten(),
            active_load_config,
            show_game_menu: false,
            picture_only: false,
            focus_paused: false,
            settings_search: String::new(),
            audio_controls,
            show_debugger: false,
            show_options: false,
            show_about: false,
            reader: None,
            emulation_mode,
            bootrom_override,
            bootrom_paths: bootrom_paths.map(|p| {
                p.map(|p| p.to_string_lossy().into_owned())
                    .unwrap_or_default()
            }),
            sgb_bootrom_override,
            dmg_neutral,
            loading: None,
            problem: None,
            quit: Default::default(),
            sizing: window_sizing::Sizing::default(),
            rebinding: None,
            #[cfg(target_os = "macos")]
            menu: None,
            options_tab: OptionsTab::default(),
            analysis: Default::default(),
            sound: Default::default(),
            debugger_snapshot: None,
            debugger_state: DebuggerState::default(),
            add_breakpoint_input: String::new(),
            goto_disasm_input: String::new(),
            vram_viewer: video::Viewer::default(),
            watchpoints: Default::default(),
            stopwatch_start: None,
            value_editor: None,
            memory: memory::State::default(),
            mobile_config_path,
            mobile_error: None,
            mobile_adapter: None,
            serial_peripheral: SerialPeripheral::None,
            link_cable_state: LinkCableState::Disconnected,
            link: None,
            link_signals,
            link_host: "127.0.0.1".to_string(),
            link_port: "5000".to_string(),
            last_screenshot: None,
            last_fps_update: std::time::Instant::now(),
            frame_count_since_update: 0,
            current_fps: 0.0,
        };

        app.apply_persisted_serial_settings();
        app.apply_speed();

        if let Some(path) = rom_path {
            app.remember_rom(path);
        }

        app
    }

    fn save_ui_config(&self) {
        if let Err(e) = ui_config::save_to_file(&self.ui_config_path, &self.ui_config) {
            log::warn!(
                "Failed to save UI config {}: {e}",
                self.ui_config_path.display()
            );
        }
    }

    fn optional_path_from_input(path_input: &str) -> Option<std::path::PathBuf> {
        let trimmed = path_input.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(std::path::PathBuf::from(trimmed))
        }
    }

    fn persist_bootrom_paths(&mut self) {
        self.ui_config.set_bootrom_paths(
            self.bootrom_paths
                .each_ref()
                .map(|p| Self::optional_path_from_input(p)),
        );
        self.save_ui_config();
    }

    fn load_config(&self) -> LoadConfig {
        LoadConfig {
            dmg_revision: self.ui_config.dmg_revision,
            cgb_revision: self.ui_config.cgb_revision,
            emulation_mode: self.emulation_mode,
            dmg_neutral: self.dmg_neutral,
            bootrom_override: self.bootrom_override.clone(),
            sgb_bootrom_override: self.sgb_bootrom_override.clone(),
            bootrom_paths: self.ui_config.bootrom_paths(),
        }
    }

    fn apply_persisted_serial_settings(&mut self) {
        self.link_host = self.ui_config.serial.link_host.clone();
        self.link_port = self.ui_config.serial.link_port.clone();

        self.serial_peripheral = match self.ui_config.serial.peripheral {
            SerialPeripheralKind::None => SerialPeripheral::None,
            SerialPeripheralKind::MobileAdapter => SerialPeripheral::MobileAdapter,
            SerialPeripheralKind::LinkCable => SerialPeripheral::LinkCable,
        };

        self.activate_serial_peripheral();
    }

    fn activate_serial_peripheral(&mut self) {
        match self.serial_peripheral {
            SerialPeripheral::None => {}
            SerialPeripheral::MobileAdapter => self.connect_mobile_adapter(),
            SerialPeripheral::LinkCable => {
                self.link
                    .get_or_insert_with(|| network_link::Session::spawn(self.link_signals.clone()));
            }
        }
    }

    fn persist_serial_settings(&mut self) {
        self.ui_config.serial.peripheral = match self.serial_peripheral {
            SerialPeripheral::None => SerialPeripheralKind::None,
            SerialPeripheral::MobileAdapter => SerialPeripheralKind::MobileAdapter,
            SerialPeripheral::LinkCable => SerialPeripheralKind::LinkCable,
        };
        self.ui_config.serial.link_host = self.link_host.clone();
        self.ui_config.serial.link_port = self.link_port.clone();
        self.save_ui_config();
    }

    fn discard_frames(&self) {
        for event in self.frame_rx.try_iter() {
            if let EmuEvent::Frame(frame) = event {
                let _ = self.frame_pool_tx.try_send(frame);
            }
        }
    }

    fn poll_frames(&mut self) {
        if self.current_rom_path.is_none() {
            self.discard_frames();
            return;
        }
        while let Ok(evt) = self.frame_rx.try_recv() {
            match evt {
                EmuEvent::Frame(mut frame) => {
                    self.screen.swap(&mut frame);
                    let _ = self.frame_pool_tx.try_send(frame);
                    self.frame_count_since_update += 1;
                }
                EmuEvent::Stopped(reason) => {
                    self.note_debugger_stop(reason);
                    if let Ok(gb) = self.gb.lock() {
                        self.screen.refresh(&gb);
                        self.debugger_snapshot = Some(Arc::new(UiSnapshot::from_gb(&gb, true)));
                    }
                    if let Some(link) = &self.link {
                        let _ = link.commands.send(LinkCommand::NotifyPause);
                    }
                }
            }
        }

        self.poll_link_events();

        self.update_frame_rate(Instant::now());
    }

    fn update_frame_rate(&mut self, now: Instant) {
        let elapsed = now.duration_since(self.last_fps_update);
        if self.paused || self.focus_paused || self.loading.is_some() {
            self.current_fps = 0.0;
        } else if elapsed >= Duration::from_secs(1) {
            let sample = self.frame_count_since_update as f64 / elapsed.as_secs_f64();
            // Seed the average from a full second of play. Time spent paused
            // must not show up as dropped frames when the game resumes.
            self.current_fps = if self.current_fps == 0.0 {
                sample
            } else {
                self.current_fps * 0.7 + sample * 0.3
            };
        } else {
            return;
        }
        self.frame_count_since_update = 0;
        self.last_fps_update = now;
    }

    fn poll_link_events(&mut self) {
        if let Some(link) = &self.link {
            for event in link.events.try_iter() {
                match event {
                    LinkEvent::Listening { port } => {
                        info!("Link cable listening on port {}", port);
                        self.link_cable_state = LinkCableState::Listening;
                    }
                    LinkEvent::Connected => {
                        info!("Link cable connected");
                        self.link_cable_state = LinkCableState::Connected;
                        if let Ok(mut gb) = self.gb.lock() {
                            gb.replace_link(Box::new(link.port()));
                        }
                    }
                    LinkEvent::Disconnected => {
                        info!("Link cable disconnected");
                        self.link_cable_state = LinkCableState::Disconnected;
                        if let Ok(mut gb) = self.gb.lock() {
                            gb.replace_link(Box::new(NullLinkPort::default()));
                        }
                    }
                    LinkEvent::RemotePaused => {
                        if !self.paused {
                            info!("Remote emulator paused - pausing local");
                            self.paused = true;
                            let _ = self.emu_tx.send(EmuCommand::SetPaused(true));
                        }
                    }
                    LinkEvent::RemoteResumed => {
                        if self.paused
                            && self.loading.is_none()
                            && self.problem.is_none()
                            && self.quit == rom::Quit::Idle
                        {
                            info!("Remote emulator resumed - resuming local");
                            self.paused = false;
                            let _ = self.emu_tx.send(EmuCommand::SetPaused(false));
                        }
                    }
                    LinkEvent::SlaveTransferReady => {
                        // External clock pending is polled in the emu thread
                    }
                    LinkEvent::Error(msg) => {
                        warn!("Link cable error: {}", msg);
                        self.link_cable_state = LinkCableState::Disconnected;
                    }
                }
            }
        }
    }

    fn disconnect_serial_peripheral(&mut self) {
        self.link = None;
        self.link_cable_state = LinkCableState::Disconnected;
        self.mobile_adapter = None;

        if let Ok(mut gb) = self.gb.lock() {
            gb.replace_link(Box::new(NullLinkPort::default()));
        }
    }

    fn connect_mobile_adapter(&mut self) {
        let config = match self.ui_config.serial.mobile.config() {
            Ok(config) => config,
            Err(error) => {
                self.mobile_error = Some(error.to_owned());
                return;
            }
        };
        self.disconnect_serial_peripheral();
        match MobileAdapter::connect_std(self.mobile_config_path.clone(), &config) {
            Ok(adapter) => {
                let adapter = Arc::new(Mutex::new(adapter));
                self.gb
                    .lock()
                    .unwrap()
                    .replace_link(Box::new(MobileLinkPort::new(adapter.clone())));
                self.mobile_adapter = Some(adapter);
                self.mobile_error = None;
            }
            Err(error) => self.mobile_error = Some(error.to_string()),
        }
    }

    fn handle_file_drop(&mut self, ctx: &egui::Context) {
        let dropped_paths: Vec<std::path::PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|file| file.path().to_path_buf())
                .collect()
        });

        let Some(rom_path) = dropped_paths.into_iter().find(|path| {
            path.extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| matches!(ext.to_ascii_lowercase().as_str(), "gb" | "gbc"))
        }) else {
            return;
        };

        self.pending_rom_load = Some(rom_path);
    }
}

impl eframe::App for VibeEmuApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let zoom_changed = ctx.zoom_factor() != self.ui_config.preferences.ui_scale;
        self.apply_appearance(ctx);
        self.observe_window(ctx, zoom_changed);
        if self
            .value_editor
            .as_ref()
            .is_some_and(|editor| !editor.owner_exists(ctx))
        {
            self.value_editor = None;
        }
        #[cfg(target_os = "macos")]
        self.handle_native_commands(ctx);
        self.handle_input(ctx);
        self.handle_file_drop(ctx);
        let previous_dimensions = self.frame_dimensions();
        self.poll_rom_change(ctx);
        self.poll_state_operation();
        self.handle_close_request(ctx);
        self.poll_frames();
        self.analysis.poll(ctx, &mut self.debugger_state);
        // Use the same passive CPU, bus and LCD state in every inspector.
        // A busy worker can defer a refresh without stalling the UI.
        if self.current_rom_path.is_some() && self.debug_menu_visible() {
            if let Ok(gb) = self.gb.try_lock() {
                self.debugger_snapshot = Some(Arc::new(UiSnapshot::from_gb(&gb, self.paused)));
            } else {
                ctx.request_repaint_after(Duration::from_millis(16));
            }
        }
        self.audio_controls.suppress(
            self.paused
                || self.focus_paused
                || self.current_rom_path.is_none()
                || self.states.pending.is_some()
                || self.fast_forward
                || self.ui_config.preferences.speed_percent != 100,
        );
        if self.picture_only && (self.current_rom_path.is_none() || self.problem.is_some()) {
            // The launcher and recovery dialogs need the normal minimum width.
            self.set_picture_only(ctx, false);
        } else if previous_dimensions != self.frame_dimensions() {
            self.apply_window_scale(ctx);
        }

        if self.problem.is_none()
            && let Some(path) = self.pending_rom_load.take()
        {
            self.begin_rom_change(rom::Change::Open(path));
        }

        if self.loading.is_some() || self.quit == rom::Quit::Requested {
            // A minimized root may skip drawing but still needs to collect a
            // battery-flush acknowledgement and finish a pending OS close.
            ctx.request_repaint_after(Duration::from_millis(16));
        } else if !self.paused && !self.focus_paused {
            ctx.request_repaint();
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let was_loading = self.loading.is_some();
        self.draw_save_states(&ctx);

        let play = self.ui_config.preferences.workspace == Workspace::Play;
        let chrome = self.chrome();
        if chrome.menu {
            desktop::menu_panel(ui, |ui| self.draw_menu_bar(ui));
        }
        if chrome.status {
            desktop::status_panel(ui, |ui| self.draw_status_bar(ui));
        }
        egui::CentralPanel::default()
            .frame(
                egui::Frame::NONE.fill(if play && self.current_rom_path.is_some() {
                    egui::Color32::BLACK
                } else {
                    ui.visuals().extreme_bg_color
                }),
            )
            .show(ui, |ui| {
                if !play {
                    self.draw_develop_workspace(ui);
                    return;
                }
                if self.current_rom_path.is_some() {
                    let response =
                        self.draw_picture(ui, self.ui_config.window_size.use_integer_scaling());
                    if response.double_clicked()
                        && self.ui_config.preferences.double_click_fullscreen
                    {
                        self.dispatch_action(&ctx, Action::ToggleFullscreen);
                    }
                    if response.secondary_clicked() {
                        self.dispatch_action(&ctx, Action::ToggleMenu);
                    }
                } else {
                    self.draw_empty_game(ui);
                }
            });

        self.draw_detached_panels(&ctx);

        if self.show_debugger {
            self.draw_debugger_window(&ctx);
            if self.develop_layout.pending_focus.is_some() {
                self.apply_panel_window_changes(&ctx);
            }
        }

        self.draw_value_editor(&ctx);
        self.draw_problem(&ctx);
        if self.show_game_menu {
            self.game_menu(&ctx);
        }
        if self.show_options {
            self.draw_options_window(&ctx);
        }

        if self.show_about {
            self.draw_about_window(&ctx);
        }

        self.draw_document_window(&ctx);
        self.analysis.sync_live(&self.emu_tx);
        self.sound.sync_live(&self.emu_tx);
        // A menu command may have started a save after logic ran.
        if !was_loading && self.loading.is_some() {
            ctx.request_repaint();
        }
        self.sync_breakpoints();
        #[cfg(target_os = "macos")]
        self.refresh_native_menu();
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if let Err(error) = self.develop_layout.save(true) {
            log::error!("Could not save workspace layout: {error}");
        }
        self.persist_runtime_settings();
        if self.quit != rom::Quit::Ready
            && self.current_rom_path.is_some()
            && let Err(error) = rom::flush_battery(&self.gb)
        {
            log::error!("Battery save failed: {error}");
        }
        let _ = self.emu_tx.send(EmuCommand::Shutdown);
    }
}

/// Run one complete PPU frame without requiring an observation after each instruction.
fn run_headless_frame(gb: &mut GameBoy) -> Result<(), &'static str> {
    let mut remaining = 2 * 70_224;
    while remaining > 0 {
        let result = gb.run_until_frame(remaining);
        remaining = remaining.saturating_sub(result.dots);
        match result.stop {
            RunStop::Frame => return Ok(()),
            RunStop::Serial => {}
            RunStop::Fault => return Err("CPU faulted before completing a frame"),
            _ => break,
        }
    }
    Err("Frame deadline reached")
}

fn main() {
    crash_report::install(&ui_config::default_ui_config_path());
    let args = Args::parse();
    crash_report::set_rom(args.rom.as_deref());
    init_logging(&args);

    let headless = args.headless;
    let rom_path = args.rom.clone().map(rom::absolute_path);

    let ui_config_path = ui_config::default_ui_config_path();
    let mut ui_config = ui_config::load_from_file(&ui_config_path);
    if args.debug && !headless {
        ui_config.preferences.workspace = Workspace::Develop;
    }
    let mobile_config_path = args
        .mobile_config
        .clone()
        .unwrap_or_else(desktop::paths::mobile);
    if args.mobile {
        ui_config.serial.peripheral = SerialPeripheralKind::MobileAdapter;
        let settings = &mut ui_config.serial.mobile;
        if mobile_config_path.is_file()
            && let Ok(stored) =
                MobileAdapter::new_std(mobile_config_path.clone()).and_then(|a| a.settings())
        {
            *settings = stored;
        }
        if let Some(device) = args.mobile_device {
            settings.mobile_device = device.into();
        }
        if let Some(unmetered) = args.mobile_unmetered {
            settings.mobile_unmetered = unmetered;
        }
        if let Some(port) = args.mobile_p2p_port {
            settings.mobile_p2p_port = port;
        }
        if let Some(addr) = &args.mobile_dns1 {
            settings.mobile_dns1.clone_from(addr);
        }
        if let Some(addr) = &args.mobile_dns2 {
            settings.mobile_dns2.clone_from(addr);
        }
        if let Some(addr) = &args.mobile_relay {
            settings.mobile_relay.clone_from(addr);
        }
    }

    let emulation_mode = if let Some(model) = args.model.as_deref() {
        match model {
            "dmg" => EmulationMode::ForceDmg,
            "mgb" => EmulationMode::ForceMgb,
            "sgb" => EmulationMode::ForceSgb,
            "sgb2" => EmulationMode::ForceSgb2,
            "cgb" => EmulationMode::ForceCgb,
            "cgb-sgb" | "sgb-cgb" => EmulationMode::ForceCgbSgb,
            "cgb-sgb-border" => EmulationMode::CgbInitialSgbBorder,
            "auto-cgb" => EmulationMode::AutoPreferCgb,
            "auto-sgb" => EmulationMode::AutoPreferSgb,
            "agb0" => EmulationMode::ForceAgb0,
            "agb" => EmulationMode::ForceAgb,
            _ => unreachable!("clap validates model"),
        }
    } else if args.dmg {
        EmulationMode::ForceDmg
    } else if args.cgb {
        EmulationMode::ForceCgb
    } else {
        ui_config.emulation_mode
    };

    let read_override = |path: &Option<std::path::PathBuf>| {
        path.as_ref().map(|p| {
            std::fs::read(p).unwrap_or_else(|e| {
                error!("Cannot read boot ROM {}: {e}", p.display());
                std::process::exit(1);
            })
        })
    };
    let load_config = LoadConfig {
        dmg_revision: ui_config.dmg_revision,
        cgb_revision: ui_config.cgb_revision,
        emulation_mode,
        dmg_neutral: args.dmg_neutral,
        bootrom_override: read_override(&args.bootrom),
        sgb_bootrom_override: read_override(&args.sgb_bootrom),
        bootrom_paths: ui_config.bootrom_paths(),
    };

    if headless && rom_path.is_none() {
        error!("No ROM supplied (required for --headless)");
        std::process::exit(1);
    }
    let startup_config = load_config.clone();
    let startup_path = rom_path.clone();
    let machine = thread::Builder::new()
        .name("startup-loader".into())
        .stack_size(ROM_LOADER_STACK_SIZE)
        .spawn(move || rom::read_machine(startup_path.as_deref(), &startup_config))
        .expect("startup loader thread")
        .join()
        .expect("startup loader panicked");
    let (mut gb, initial_error) = match machine {
        Ok(gb) => (gb, None),
        Err(e) => {
            error!("{}", e.detail());
            if headless {
                std::process::exit(1);
            }
            (Box::<GameBoy>::default(), Some(e))
        }
    };

    crash_report::record(&mut gb, "startup");
    if headless {
        let gb = gb.as_mut();
        let mobile = if args.mobile {
            let result = ui_config
                .serial
                .mobile
                .config()
                .map_err(str::to_owned)
                .and_then(|config| {
                    MobileAdapter::connect_std(mobile_config_path.clone(), &config)
                        .map_err(|e| e.to_string())
                });
            match result {
                Ok(adapter) => {
                    let adapter = Arc::new(Mutex::new(adapter));
                    gb.replace_link(Box::new(MobileLinkPort::new(adapter.clone())));
                    Some(adapter)
                }
                Err(error) => {
                    error!("Mobile Adapter: {error}");
                    std::process::exit(1);
                }
            }
        } else {
            None
        };
        let mut last_number = None;
        let target_frames = if let Some(s) = args.seconds {
            let frames = (s as f64 * f64::from(gb.model().clock_hz()) / 70_224.0).ceil() as usize;
            info!("Running headless for {s} seconds (~{frames} frames)");
            frames
        } else {
            let frames = args.frames.unwrap_or(600);
            info!("Running headless for {frames} frames");
            frames
        };

        for _ in 0..target_frames {
            crash_report::record(gb, "headless frame");
            if let Err(err) = run_headless_frame(gb) {
                error!("Headless run failed: {err}");
                std::process::exit(1);
            }
            if let Some(adapter) = &mobile {
                let adapter = adapter.lock().unwrap();
                if adapter.phone_number() != last_number.as_deref() {
                    last_number = adapter.phone_number().map(str::to_owned);
                    if let Some(number) = &last_number {
                        println!("Mobile Adapter phone number: {number}");
                    }
                }
            }
        }

        info!("Headless run complete");
        return;
    }

    let keybinds_path = args
        .keybinds
        .clone()
        .unwrap_or_else(keybinds::default_keybinds_path);
    let keybinds = KeyBindings::load_from_file(&keybinds_path);

    ui_config.exceptions.install(&mut gb);
    let gb = Arc::new(Mutex::new(gb));
    let link_signals = network_link::Signals::default();

    let (to_emu_tx, to_emu_rx) = mpsc::channel();
    let (from_emu_frame_tx, from_emu_frame_rx) = cb::bounded(3);
    let (frame_pool_tx, frame_pool_rx) = cb::bounded::<Vec<u32>>(4);
    for _ in 0..4 {
        let _ = frame_pool_tx.send(vec![0u32; 160 * 144]);
    }

    let emu_gb = Arc::clone(&gb);
    let speed = Speed {
        factor: 1.0,
        fast: false,
    };
    let initial_paused = args.debug || rom_path.is_none() || initial_error.is_some();
    let frame_pool_tx_clone = frame_pool_tx.clone();
    let emu_signals = link_signals.clone();

    let _emu_handle = thread::Builder::new()
        .name("emulator".into())
        .stack_size(ROM_LOADER_STACK_SIZE)
        .spawn(move || {
            run_emulator_thread(
                emu_gb,
                speed,
                initial_paused,
                EmuThreadChannels {
                    rx: to_emu_rx,
                    frame_tx: from_emu_frame_tx,
                    frame_pool_tx,
                    frame_pool_rx,
                },
                emu_signals,
            );
        })
        .expect("emulator thread");

    let scale = ui_config.play_scale();
    let (width, height) = gb
        .lock()
        .map(|gb| {
            if ui_config.show_sgb_border {
                gb.frame(FrameSource::Display).dimensions()
            } else {
                (160, 144)
            }
        })
        .unwrap_or((160, 144));
    let chrome =
        desktop::Chrome::normal(cfg!(target_os = "macos"), ui_config.preferences.show_status);
    let initial_size = if ui_config.preferences.workspace == Workspace::Develop {
        desktop::DEVELOP
    } else {
        chrome.play_size((width, height), scale)
    };
    let mut wgpu_setup = egui_wgpu::WgpuSetupCreateNew::without_display_handle();

    // Lavapipe (software Vulkan on Linux VMs) doesn't fully implement
    // VK_EXT_debug_utils, which wgpu requests when the DEBUG flag is set.
    wgpu_setup
        .instance_descriptor
        .flags
        .remove(wgpu::InstanceFlags::DEBUG);

    // Mesa < 22.0 lavapipe returns empty surface formats on Wayland, causing a
    // black screen. Prefer the GL (llvmpipe) adapter when the only Vulkan
    // adapter is a software/CPU device, since llvmpipe handles surfaces
    // correctly via EGL even on old Mesa. Real GPUs still get Vulkan.
    wgpu_setup.native_adapter_selector = Some(Arc::new(
        |adapters: &[wgpu::Adapter], surface: Option<&wgpu::Surface<'_>>| {
            let mut ranked: Vec<_> = adapters.iter().collect();

            ranked.sort_by_key(|a| {
                let info = a.get_info();
                let is_software = info.device_type == wgpu::DeviceType::Cpu;

                let has_surface_formats = surface
                    .map(|s| !s.get_capabilities(a).formats.is_empty())
                    .unwrap_or(true);

                // (primary key, secondary key) — lower is better
                let backend_rank = match (info.backend, is_software) {
                    (wgpu::Backend::Vulkan, false) => 0,
                    (wgpu::Backend::Metal, _) => 0,
                    (wgpu::Backend::Dx12, false) => 0,
                    (wgpu::Backend::Gl, _) => 1,
                    (wgpu::Backend::Vulkan, true) => 2,
                    (wgpu::Backend::Dx12, true) => 2,
                    _ => 3,
                };

                // Adapters without surface formats are unusable for presentation
                let format_penalty: u8 = if has_surface_formats { 0 } else { 10 };
                backend_rank + format_penalty
            });

            for a in &ranked {
                let info = a.get_info();
                log::debug!(
                    "wgpu adapter candidate: {:?} backend={:?} type={:?}",
                    info.name,
                    info.backend,
                    info.device_type
                );
            }

            let selected = ranked
                .first()
                .map(|a| (*a).clone())
                .ok_or_else(|| "No suitable wgpu adapter found".to_owned());

            if let Ok(ref adapter) = selected {
                let info = adapter.get_info();
                log::info!(
                    "Selected wgpu adapter: {:?} ({:?})",
                    info.name,
                    info.backend
                );
            }

            selected
        },
    ));

    // Probe whether wgpu would land on a GL-backend software/virtual GPU.
    // In that scenario (e.g. VMware SVGA3D, llvmpipe) the wgpu GL present
    // path (offscreen renderbuffer + glBlitFramebuffer) often produces a
    // black screen on old Mesa. The glow renderer drives OpenGL directly
    // through glutin and works reliably in these environments.
    let renderer = {
        let probe_instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu_setup.instance_descriptor.backends,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        let adapters = pollster::block_on(
            probe_instance.enumerate_adapters(wgpu_setup.instance_descriptor.backends),
        );

        let best_is_gl_software = adapters
            .iter()
            .min_by_key(|a| {
                let info = a.get_info();
                match (info.backend, info.device_type) {
                    (
                        wgpu::Backend::Vulkan,
                        wgpu::DeviceType::DiscreteGpu | wgpu::DeviceType::IntegratedGpu,
                    ) => 0,
                    (wgpu::Backend::Metal, _) | (wgpu::Backend::Dx12, _) => 0,
                    _ => 1,
                }
            })
            .map(|a| {
                let info = a.get_info();
                let is_gl = info.backend == wgpu::Backend::Gl;
                let is_software = matches!(
                    info.device_type,
                    wgpu::DeviceType::Cpu | wgpu::DeviceType::Other
                );
                is_gl || is_software
            })
            .unwrap_or(true);

        if best_is_gl_software {
            log::info!("Best wgpu adapter is GL/software — using glow renderer for reliability");
            eframe::Renderer::Glow
        } else {
            eframe::Renderer::Wgpu
        }
    };

    let native_options = eframe::NativeOptions {
        renderer,
        viewport: egui::ViewportBuilder::default()
            .with_title(APP_NAME)
            .with_app_id(desktop::APP_ID)
            .with_fullscreen(ui_config.window_size.is_fullscreen())
            .with_inner_size(initial_size)
            .with_min_inner_size(chrome.min_size())
            .with_icon(load_window_icon().unwrap_or_default()),
        wgpu_options: egui_wgpu::WgpuConfiguration {
            wgpu_setup: egui_wgpu::WgpuSetup::CreateNew(wgpu_setup),
            ..Default::default()
        },
        ..Default::default()
    };

    let rom_path_clone = rom_path.filter(|_| initial_error.is_none());

    #[cfg(target_os = "macos")]
    macos::configure_windows();
    if let Err(e) = eframe::run_native(
        "vibeEmu",
        native_options,
        Box::new(move |cc| {
            let mut app = VibeEmuApp::new(
                cc,
                gb,
                to_emu_tx,
                from_emu_frame_rx,
                frame_pool_tx_clone,
                rom_path_clone,
                keybinds,
                keybinds_path,
                load_config.clone(),
                ui_config_path.clone(),
                ui_config.clone(),
                mobile_config_path,
                link_signals,
            );
            #[cfg(target_os = "macos")]
            {
                app.menu = macos::MenuBar::install(&cc.egui_ctx);
                if app.menu.is_none() {
                    app.apply_window_scale(&cc.egui_ctx);
                }
            }
            app.problem = initial_error;
            app.paused = initial_paused;
            Ok(Box::new(app))
        }),
    ) {
        error!("eframe error: {e}");
    }
}

/// Give each desktop test an exclusive profile. Do not reuse files from
/// an interrupted run or another process, even after its PID is recycled.
#[cfg(test)]
fn test_profile() -> tempfile::TempDir {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/ui-tests");
    std::fs::create_dir_all(&root).unwrap();
    tempfile::Builder::new()
        .prefix("profile-")
        .tempdir_in(root)
        .unwrap()
}

#[cfg(test)]
mod tests {

    #[test]
    fn headless_batching_matches_scalar_frame_execution() {
        use super::run_headless_frame;
        use vibe_emu_core::{cartridge::Cartridge, gameboy::GameBoy, hardware::Model};

        for model in [Model::default(), Model::Mgb, Model::from_cgb_flag(true)] {
            for lcdc in [0, 0x91] {
                let mut rom = vec![0; 0x8000];
                rom[0x143] = if model.is_cgb() { 0x80 } else { 0 };
                // Increment WRAM in a loop: LD HL,$C000; INC (HL); JP $0203.
                rom[0x200..0x207].copy_from_slice(&[0x21, 0x00, 0xc0, 0x34, 0xc3, 0x03, 0x02]);
                let machine = || {
                    let mut gb = GameBoy::new(model);
                    gb.load_cart(Cartridge::from_bytes(rom.clone()));
                    gb.edit()
                        .set_register(vibe_emu_core::debug::Register::PC, 0x200);
                    gb.edit().write(0xffff, 0).unwrap();
                    gb.edit().write(0xff40, lcdc).unwrap();
                    gb
                };
                let mut batched = machine();
                let mut scalar = machine();
                for _ in 0..3 {
                    run_headless_frame(&mut batched).unwrap();
                    let frame = scalar
                        .frame(vibe_emu_core::gameboy::FrameSource::Lcd)
                        .number();
                    while scalar.step().frames == 0 {}
                    assert_eq!(batched.elapsed_dots(), scalar.elapsed_dots());
                    assert_eq!(batched.inspect().cpu(), scalar.inspect().cpu());
                    assert_eq!(
                        batched.inspect().timer().requested,
                        scalar.inspect().timer().requested
                    );
                    for bank in 0..8 {
                        let region = vibe_emu_core::debug::Region::WorkRam(bank);
                        assert_eq!(
                            batched.inspect().region(region),
                            scalar.inspect().region(region)
                        );
                    }
                    assert_eq!(
                        batched.inspect().lcd_pixels(),
                        scalar.inspect().lcd_pixels()
                    );
                    assert_eq!(
                        batched
                            .frame(vibe_emu_core::gameboy::FrameSource::Lcd)
                            .number(),
                        frame + 1
                    );
                }
            }
        }
    }

    #[test]
    fn headless_fault_returns_error_instead_of_waiting_forever() {
        let mut gb = vibe_emu_core::gameboy::GameBoy::default();
        let mut rom = vec![0; 0x8000];
        rom[0x100] = 0xd3;
        gb.load_cart(vibe_emu_core::Cartridge::from_bytes(rom));
        assert!(super::run_headless_frame(&mut gb).is_err());
    }

    #[test]
    fn hardware_model_cli_selection() {
        use clap::Parser;
        for model in [
            "dmg",
            "mgb",
            "sgb",
            "sgb2",
            "cgb",
            "cgb-sgb",
            "sgb-cgb",
            "cgb-sgb-border",
            "auto-cgb",
            "auto-sgb",
            "agb0",
            "agb",
        ] {
            let args = super::Args::try_parse_from(["vibeemu", "--model", model]).unwrap();
            assert_eq!(args.model.as_deref(), Some(model));
            assert!(super::Args::try_parse_from(["vibeemu", "--model", model, "--cgb"]).is_err());
            assert!(super::Args::try_parse_from(["vibeemu", "--model", model, "--dmg"]).is_err());
        }
        assert!(super::Args::try_parse_from(["vibeemu", "--model", "invalid"]).is_err());
    }

    #[test]
    fn bootrom_selection_and_hybrid_load_paths() {
        use super::*;
        let profile = test_profile();
        let directory = profile.path();
        let paths = ui_config::BOOT_MODELS.map(|(label, model)| {
            let path = directory.join(format!("{label}.bin"));
            let data = vec![label.as_bytes()[0]; if model.is_cgb() { 0x900 } else { 0x100 }];
            std::fs::write(&path, data).unwrap();
            Some(path)
        });
        let mut config = LoadConfig {
            dmg_revision: 2,
            cgb_revision: 5,
            emulation_mode: EmulationMode::ForceDmg,
            dmg_neutral: false,
            bootrom_override: None,
            sgb_bootrom_override: None,
            bootrom_paths: paths,
        };
        for (mode, (label, model)) in [
            EmulationMode::ForceDmg,
            EmulationMode::ForceMgb,
            EmulationMode::ForceSgb,
            EmulationMode::ForceSgb2,
            EmulationMode::ForceCgb,
            EmulationMode::ForceAgb0,
            EmulationMode::ForceAgb,
        ]
        .into_iter()
        .zip(ui_config::BOOT_MODELS)
        {
            config.emulation_mode = mode;
            let data = configured_bootrom_data(&config, model, false)
                .unwrap()
                .unwrap();
            assert_eq!(data[0], label.as_bytes()[0]);
            let gb = create_machine(None, &config).unwrap();
            assert_eq!(gb.inspect().cpu().pc, 0);
            assert_eq!(
                gb.inspect()
                    .region(vibe_emu_core::debug::Region::Boot)
                    .unwrap(),
                &data
            );
        }
        config.emulation_mode = EmulationMode::ForceCgbSgb;
        assert!(
            create_machine(None, &config)
                .unwrap()
                .inspect()
                .sgb()
                .unwrap()
                .command_host
        );
        config.bootrom_override = Some(vec![0xa5; 0x800]);
        let data = configured_bootrom_data(&config, Model::from_cgb_flag(true), false)
            .unwrap()
            .unwrap();
        assert_eq!(data.len(), 0x900);
        assert_eq!(data[0x100], 0);
        assert_eq!(data[0x200], 0xa5);
        config.sgb_bootrom_override = Some(vec![0x37; 0x100]);
        assert_eq!(
            configured_bootrom_data(&config, Model::Sgb, true)
                .unwrap()
                .unwrap()[0],
            0x37
        );
        assert!(configured_bootrom_data(&config, Model::Sgb, false).is_err());
        config.bootrom_override = None;
        config.sgb_bootrom_override = None;
        config.bootrom_paths[2] = Some(directory.join("missing.bin"));
        assert!(configured_bootrom_data(&config, Model::Sgb, true).is_err());
        config.emulation_mode = EmulationMode::CgbInitialSgbBorder;
        // No SGB header: an unrelated missing donor ROM must not block CGB play.
        let gb = create_machine(Some(Cartridge::from_bytes(vec![0; 0x8000])), &config).unwrap();
        assert!(gb.inspect().sgb().is_none());
    }

    #[test]
    fn frame_polling_keeps_controls_before_later_input_edges() {
        use super::{EmuCommand, poll_frame_commands};
        let (tx, rx) = std::sync::mpsc::channel();
        let at = std::time::Instant::now();
        tx.send(EmuCommand::UpdateInput { state: 0xFE, at })
            .unwrap();
        tx.send(EmuCommand::Reset).unwrap();
        tx.send(EmuCommand::UpdateInput { state: 0xFD, at })
            .unwrap();
        let mut deferred = std::collections::VecDeque::new();
        let mut input = crate::input_timing::InputQueue::default();
        poll_frame_commands(&rx, &mut deferred, &mut input);
        let mut gb = vibe_emu_core::GameBoy::default();
        gb.edit().write(0xff00, 0x20).unwrap();
        input.apply_all(&mut gb);
        assert_eq!(gb.inspect().peek(0xff00) & 0xF, 0xE);
        assert!(matches!(deferred.pop_front(), Some(EmuCommand::Reset)));
        assert!(matches!(
            deferred.pop_front(),
            Some(EmuCommand::UpdateInput { state: 0xFD, .. })
        ));
        assert!(deferred.is_empty());
    }
}
