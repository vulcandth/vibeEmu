#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use std::path::PathBuf;
use vibe_emu_core::gameboy::{BankMatch, Breakpoint, RunStop};
use vibe_emu_core::gameboy::{Buttons, FrameSource, Player};
mod achievements;
mod analysis;
mod app_settings;
mod audio;
mod battery;
mod capture;
mod cheats;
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
#[cfg(windows)]
mod playback_priority;
mod print_gallery;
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
use vibe_emu_frontend::{
    Action, SettingsCategory as OptionsTab, Workspace, audio::FastForwardAudio,
    firmware::BootFallback,
};
mod input_timing;
use input_timing::{InputFrame, Speed};
#[cfg(not(target_os = "android"))]
mod gamepad;
mod keybinds;
mod keyboard;
use vibe_emu_frontend::network_link::{self, Status as LinkStatus};
mod ui;
mod ui_config;

use clap::{Parser, ValueEnum};
use eframe::egui;
use log::{debug, error, info, warn};
use rfd::FileDialog;
use std::io::BufWriter;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant};
use vibe_emu_core::serial::NullLinkPort;
use vibe_emu_core::{cartridge::Cartridge, gameboy::GameBoy, hardware::Model};
use vibe_emu_mobile::{MobileAdapter, MobileAdapterDevice, MobileLinkPort};

#[cfg(not(target_os = "android"))]
use gamepad::GamepadInput;

use keybinds::{KeyBindings, RebindTarget};
use ui::debugger::{BreakpointSpec, DebuggerPauseReason, DebuggerState};
use ui::snapshot::UiSnapshot;
use ui_config::{
    AxisFilter, DisplayEffect, EmulationMode, SerialPeripheralKind as SerialPeripheral, UiConfig,
    VideoFilterConfig, WindowSize,
};

const MAX_RECENT_ROMS: usize = 10;
const GB_FPS: f64 = input_timing::frame_rate(4_194_304);
const FRAME_TIME: Duration = Duration::from_nanos((1e9_f64 / GB_FPS) as u64);
const INPUT_POLL_INTERVAL: Duration = Duration::from_millis(50);
const APP_NAME: &str = "vibeEmu";
// Desktop always opens a cartridge with a fresh machine. There is no
// startup resume path. UI and worker apply the same immutable launch rules.
const RA_RULES: vibe_emu_achievements::Rules = vibe_emu_achievements::Rules::for_launch(false);
// The release workflows stamp the same version into the portable and installed builds.
const APP_VERSION: &str = match vibe_emu_frontend::PACKAGED_VERSION {
    Some(version) => version,
    None => env!("CARGO_PKG_VERSION"),
};
const APP_LICENSE: &str = env!("CARGO_PKG_LICENSE");
const APP_GITHUB_URL: &str = env!("CARGO_PKG_REPOSITORY");
const APP_RELEASES_URL: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/releases");
const APP_WEBSITE_URL: &str = "https://vulcandth.github.io/vibeEmu/";
const APP_DISCORD_URL: &str = "https://discord.gg/nPUXg3PdcX";
use std::sync::LazyLock;
static VIEWPORT_DEBUGGER: LazyLock<egui::ViewportId> =
    LazyLock::new(|| egui::ViewportId::from_hash_of("debugger"));
static VIEWPORT_OPTIONS: LazyLock<egui::ViewportId> =
    LazyLock::new(|| egui::ViewportId::from_hash_of("options"));
static VIEWPORT_SUPPORT: LazyLock<egui::ViewportId> =
    LazyLock::new(|| egui::ViewportId::from_hash_of("troubleshooting"));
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
#[command(name = APP_NAME, version = APP_VERSION)]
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

    /// Start at the cartridge entry, ignoring all boot ROMs for this session.
    #[arg(long, conflicts_with_all = ["bootrom", "sgb_bootrom"])]
    skip_boot: bool,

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

const PLAYER_LOGO: &[u8] = include_bytes!("../../../gfx/vibeEmu_512px.png");
#[cfg(any(target_os = "macos", test))]
const DOCK_ICON: &[u8] = include_bytes!("../../../gfx/app_icons/macos.png");
#[cfg(target_os = "macos")]
const APP_ICON: &[u8] = DOCK_ICON;
#[cfg(not(target_os = "macos"))]
const APP_ICON: &[u8] = PLAYER_LOGO;

fn load_icon(data: &[u8]) -> Option<egui::IconData> {
    let image = vibe_emu_frontend::image::read_icon(data, 1024)?;
    Some(egui::IconData {
        rgba: image.rgba,
        width: image.width,
        height: image.height,
    })
}

#[test]
fn macos_dock_has_a_solid_face_and_the_player_logo_keeps_its_transparency() {
    let dock = load_icon(DOCK_ICON).unwrap();
    assert_eq!((dock.width, dock.height), (1024, 1024));
    let alpha = |x: usize, y: usize| dock.rgba[(y * 1024 + x) * 4 + 3];
    assert_eq!(alpha(0, 0), 0);
    assert_eq!(alpha(512, 0), 0);
    for y in 180..844 {
        assert!((180..844).all(|x| alpha(x, y) == 255));
    }
    let logo = load_icon(PLAYER_LOGO).unwrap();
    assert_eq!((logo.width, logo.height), (512, 512));
    assert_eq!(logo.rgba[3], 0);
}

/// Always lock the Game Boy before its external clock, once per frame.
type LinkClock = Arc<Mutex<Option<network_link::Clock>>>;

/// Command-line choices never overwrite the saved boot settings.
#[derive(Clone, Default, PartialEq, Eq)]
struct BootOverrides {
    skip: bool,
    game: Option<Vec<u8>>,
    donor: Option<Vec<u8>>,
}

impl Args {
    fn boot_fallback(&self, saved: BootFallback) -> BootFallback {
        // Keep frame counts and PC-based scripts stable in headless mode.
        if self.headless {
            BootFallback::Skip
        } else {
            saved
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
struct LoadConfig {
    dmg_revision: u8,
    cgb_revision: u8,
    emulation_mode: EmulationMode,
    dmg_neutral: bool,
    boot: BootOverrides,
    boot_fallback: BootFallback,
    bootrom_paths: [Option<std::path::PathBuf>; 7],
}

fn configured_bootrom_data(
    config: &LoadConfig,
    model: Model,
    donor: bool,
) -> Result<Option<Vec<u8>>, String> {
    if config.boot.skip {
        return Ok(None);
    }
    let override_data = if donor {
        &config.boot.donor
    } else {
        &config.boot.game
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
    config
        .boot_fallback
        .resolve(model, data)
        .map_err(|error| error.to_string())
}

/// Shared by command-line startup and interactive loads so both paths use identical models and BIOSes.
fn create_machine(cart: Option<Cartridge>, config: &LoadConfig) -> Result<Box<GameBoy>, String> {
    use vibe_emu_frontend::machine::{BootTarget, Revisions};
    let revisions = Revisions::from_indices(config.dmg_revision, config.cgb_revision);
    let startup = config
        .emulation_mode
        .start(cart, revisions, |model, target| {
            configured_bootrom_data(config, model, target == BootTarget::Border)
        })?;
    if startup.border_missing {
        info!("No initial SGB border supplied within 600 frames, continuing in CGB mode");
    }
    let mut gb = startup.machine;
    if config.dmg_neutral {
        gb.set_dmg_palette(vibe_emu_frontend::palette::GREYSCALE);
    }
    Ok(gb)
}

// Constructors and initial-border capture can hold a second machine while
// assembling its PPU/MMU. Keep that work off the platform event-loop stack,
// including in debug builds, and transfer only boxed ownership to the UI.
const ROM_LOADER_STACK_SIZE: usize = 16 * 1024 * 1024;

/// Small values needed by the player and Settings without waiting for
/// the emulation thread. Clock and SGB host type are fixed until ROM load.
#[derive(Clone, Copy)]
struct Console {
    fps: f64,
    cgb: bool,
    dmg_palette: [u32; 4],
    tracking_ram_writes: bool,
    #[cfg(not(target_os = "android"))]
    multiplayer: bool,
}

impl Console {
    fn from_machine(gb: &GameBoy) -> Self {
        Self {
            fps: input_timing::frame_rate(gb.model().clock_hz()),
            cgb: gb.model().is_cgb(),
            dmg_palette: gb.inspect().dmg_palette(),
            tracking_ram_writes: gb.inspect().tracking_ram_writes(),
            #[cfg(not(target_os = "android"))]
            multiplayer: gb.inspect().sgb().is_some_and(|sgb| sgb.command_host),
        }
    }
}

enum EmuCommand {
    Achievements(achievements::Request),
    FlushBattery(battery::Work),
    State {
        request: save_states::Request,
        root: PathBuf,
        refresh_slots: bool,
        keep_clock_running: bool,
        reply: mpsc::Sender<save_states::Reply>,
    },
    SetPaused(bool),
    /// Temporarily stop advancing the machine without ending a debugger run.
    Suspend(bool),
    Run(debug_run::DebugRun, execution::RunMode),
    EndCapture,
    LiveEvents(Option<recorder::Live>),
    AudioMonitor(Option<[bool; 4]>),
    AudioOutput(Option<audio::Device>),
    Inspect {
        memory: bool,
        reply: mpsc::Sender<UiSnapshot>,
    },
    Reset {
        if_paused: DebuggerPauseReason,
    },
    SetSpeed(Speed),
    UpdateInput {
        state: u8,
        at: Instant,
    },
    UpdateSgbInput([u8; 3]),
    UpdateBreakpoints(Vec<ui::debugger::BreakpointRule>),
    Shutdown,
}

impl EmuCommand {
    // Keep all debug commands behind one worker-side gate, including
    // commands sent by detached windows or pending when a game is opened.
    // State requests receive a normal error reply from Session.
    fn allowed(&self, rules: vibe_emu_achievements::Rules) -> bool {
        match self {
            Self::Run(..)
            | Self::EndCapture
            | Self::LiveEvents(_)
            | Self::AudioMonitor(_)
            | Self::Inspect { .. }
            | Self::UpdateBreakpoints(_) => rules.allows(Action::Develop),
            Self::Achievements(_)
            | Self::FlushBattery(_)
            | Self::State { .. }
            | Self::SetPaused(_)
            | Self::Suspend(_)
            | Self::AudioOutput(_)
            | Self::Reset { .. }
            | Self::SetSpeed(_)
            | Self::UpdateInput { .. }
            | Self::UpdateSgbInput(_)
            | Self::Shutdown => true,
        }
    }
}

use vibe_emu_core::debug::Register as RegisterId;

struct EmuThreadChannels {
    rx: mpsc::Receiver<EmuCommand>,
    frames: display::Frames,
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
    speed: Speed,
    initial_paused: bool,
    channels: EmuThreadChannels,
    link_clock: LinkClock,
) {
    let EmuThreadChannels { rx, frames } = channels;
    let mut speed = RA_RULES.speed(speed);
    let mut frame_buf = Vec::new();
    let mut achievements = achievements::Worker::default();
    let mut playback = None;

    let mut paused = initial_paused;
    let mut suspended = false;
    let mut schedule: Option<InputFrame> = None;
    let mut interrupted = None;
    let mut execution = execution::Execution::default();
    let mut capture: Option<recorder::Recorder> = None;
    let mut live: Option<recorder::Recorder> = None;
    let mut input_queue = input_timing::InputQueue::default();
    let mut deferred_commands = std::collections::VecDeque::new();

    'worker: loop {
        let mut inspector_changed = false;
        while let Some(cmd) = deferred_commands.pop_front().or_else(|| rx.try_recv().ok()) {
            if !cmd.allowed(RA_RULES) {
                continue;
            }
            match cmd {
                EmuCommand::Achievements(request) => {
                    if let Ok(gb) = gb.lock() {
                        achievements.command(request, &gb, &frames);
                    }
                }
                EmuCommand::FlushBattery(work) => {
                    // The pause command immediately preceding this in the
                    // queue completes the last frame before SRAM is flushed.
                    work.run(&gb);
                }
                EmuCommand::Suspend(value) => {
                    // A window losing focus or a link partner stopping
                    // must preserve the current breakpoint target and recording.
                    suspended = value;
                    schedule = None;
                }
                EmuCommand::SetPaused(p) => {
                    debug!("[emu] SetPaused({p})");
                    paused = p;
                    if let Some(session) = capture.take() {
                        session.finish();
                    }
                    execution.cancel();
                    schedule = None;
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
                    schedule = None;
                }
                EmuCommand::EndCapture => {
                    if let Some(session) = capture.take()
                        && session.finish()
                    {
                        paused = true;
                        execution.cancel();
                        frames.stop(DebuggerPauseReason::Capture);
                    }
                }
                EmuCommand::LiveEvents(feed) => live = feed.map(recorder::Recorder::live),
                EmuCommand::Inspect { memory, reply } => {
                    if let Ok(gb) = gb.lock() {
                        let _ = reply.send(UiSnapshot::capture(&gb, paused, memory));
                    }
                }
                EmuCommand::AudioOutput(device) => {
                    if let Ok(mut gb) = gb.lock() {
                        playback = match device {
                            Some(device) => device.attach(&mut gb),
                            None => {
                                gb.disable_audio();
                                None
                            }
                        };
                    }
                }
                EmuCommand::AudioMonitor(muted) => {
                    if let Ok(mut gb) = gb.lock() {
                        gb.set_audio_monitor(muted);
                        inspector_changed = true;
                    }
                }
                EmuCommand::State {
                    request,
                    root,
                    refresh_slots,
                    keep_clock_running,
                    reply,
                } => {
                    let result = match gb.lock() {
                        Ok(mut gb) => {
                            if RA_RULES.allows_state(&request) {
                                inspector_changed |= input_queue.apply_all(&mut gb);
                            }
                            let result = save_states::execute(
                                &mut gb,
                                achievements.state_session(),
                                &root,
                                request,
                                refresh_slots,
                                keep_clock_running,
                            );
                            if result.restored {
                                capture = None;
                                live = None;
                                execution.cancel();
                                input_queue = input_timing::InputQueue::default();
                                schedule = None;
                            }
                            result
                        }
                        Err(e) => save_states::Reply::error(e.to_string()),
                    };
                    let _ = reply.send(result);
                }
                EmuCommand::Reset { if_paused } => {
                    capture = None;
                    live = None;
                    execution.cancel();
                    info!("[reset] emu-thread reset start");
                    if let Ok(mut gb) = gb.lock() {
                        input_queue.apply_all(&mut gb);
                        gb.restart_game();
                        achievements.reset();
                        schedule = None;
                        drop(gb);
                        if paused {
                            frames.stop(if_paused);
                        }
                        info!("[reset] emu-thread reset complete");
                    } else {
                        error!("[reset] emu-thread failed to lock gb for reset");
                    }
                }
                EmuCommand::SetSpeed(s) => {
                    speed = RA_RULES.speed(s);
                    schedule = None;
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
                        inspector_changed = true;
                    }
                }
                EmuCommand::UpdateBreakpoints(bps) => execution.update(bps),
                EmuCommand::Shutdown => {
                    return;
                }
            }
        }

        #[cfg(windows)]
        playback_priority::set_active(
            !paused && !suspended && !speed.accelerated() && !execution.stepping_frame(),
        );
        if paused || suspended {
            if let Ok(mut gb) = gb.lock() {
                inspector_changed |= input_queue.apply_all(&mut gb);
                achievements.tick(&gb, false, &frames);
            }
            // The UI may have sampled the machine before we processed its
            // commands. Wake it after the last change and outside the lock.
            if inspector_changed {
                frames.wake();
            }
            // A signed-in client still needs to process HTTP responses
            // and retries. A signed-out player sleeps until its next command.
            let command = if achievements.active() {
                match rx.recv_timeout(Duration::from_millis(100)) {
                    Ok(cmd) => cmd,
                    Err(mpsc::RecvTimeoutError::Timeout) => continue,
                    Err(mpsc::RecvTimeoutError::Disconnected) => return,
                }
            } else {
                let Ok(command) = rx.recv() else { return };
                command
            };
            deferred_commands.push_back(command);
            continue;
        }

        // A loaded machine's clock is fixed until a resume or speed change.
        // Keep the same deadline across inspector commands and timestamped
        // input. A single debugger frame never needs to wait on playback.
        if schedule.is_none() {
            interrupted = None;
        }
        let input_frame = *schedule.get_or_insert_with(|| {
            let hz = gb
                .lock()
                .map(|gb| gb.model().clock_hz())
                .unwrap_or(4_194_304);
            let rate = if execution.stepping_frame() {
                Speed::Unlimited
            } else {
                speed
            };
            InputFrame::new(Instant::now(), hz, rate)
        });
        match input_frame.wait(&rx) {
            Ok(Some(command)) => {
                deferred_commands.push_back(command);
                continue;
            }
            Err(_) => return,
            Ok(None) => {}
        }
        // Service a pause or reset received in the last sleep before
        // executing any more instructions.
        poll_frame_commands(&rx, &mut deferred_commands, &mut input_queue);
        if !deferred_commands.is_empty() {
            continue;
        }
        schedule = Some(input_frame.next(Instant::now()));

        let mut pause_event = None;
        let mut rumble = 0;

        if let Ok(mut gb) = gb.lock() {
            let mut clock = link_clock.lock().unwrap();
            if clock
                .as_ref()
                .is_some_and(network_link::Clock::waiting_for_reply)
            {
                drop(clock);
                drop(gb);
                // Normal playback already waited for the next frame. Even
                // unlimited speed must yield to the network and UI threads.
                if input_frame.fast {
                    thread::sleep(Duration::from_millis(1));
                }
                continue;
            }
            crash_report::record(&mut gb, "frame begin");
            let frame_count_before = gb.frame(FrameSource::Display).number();
            let frame_start_dots = interrupted.take().unwrap_or_else(|| gb.elapsed_dots());
            if live.as_ref().is_some_and(recorder::Recorder::disconnected) {
                live = None;
            }
            if let Some(session) = capture.as_mut().or(live.as_mut()) {
                session.begin_frame(&mut gb);
            }

            while gb.frame(FrameSource::Display).number() == frame_count_before {
                if let Some(link) = clock.as_mut()
                    && !link.ready(Duration::from_millis(2))
                {
                    // No more emulated time until the adapter supplies the
                    // next packet. Release both locks to service the UI. A
                    // retry keeps this frame's input clock and trace intact.
                    if let Some(session) = capture.as_mut().or(live.as_mut()) {
                        session.wait_for_link(&mut gb);
                    }
                    interrupted = Some(frame_start_dots);
                    schedule = Some(input_frame);
                    drop(clock);
                    drop(gb);
                    thread::sleep(Duration::from_millis(1));
                    continue 'worker;
                }
                poll_frame_commands(&rx, &mut deferred_commands, &mut input_queue);
                let elapsed = gb.elapsed_dots() - frame_start_dots;
                input_queue.apply_due(&mut gb, elapsed, input_frame);
                let input_budget = input_queue.budget(elapsed, input_frame);
                let before = gb.elapsed_dots();
                pause_event = if let Some(session) = capture.as_mut().or(live.as_mut()) {
                    session.slice(&mut gb, &mut execution, input_budget.into())
                } else {
                    execution.slice(&mut gb, input_budget.into()).1
                };
                if let Some(link) = clock.as_mut() {
                    let elapsed = gb.elapsed_dots() - before;
                    link.advance(&mut gb, elapsed);
                }
                if pause_event.is_some() {
                    break;
                }
            }
            let complete = gb.frame(FrameSource::Display).number() != frame_count_before;
            if let Some(audio) = &mut playback {
                audio.submit(speed, gb.take_cartridge_tone());
            }
            rumble = gb.take_rumble();
            achievements.tick(&gb, complete, &frames);
            if let Some(session) = capture.as_mut().or(live.as_mut()) {
                let done = session.end_frame(&mut gb, complete);
                if (done || pause_event.is_some())
                    && let Some(session) = capture.take()
                    && session.finish()
                    && pause_event.is_none()
                {
                    pause_event = Some(DebuggerPauseReason::Capture);
                }
            }
            if pause_event.is_none() {
                gb.frame(FrameSource::Display).copy_to(&mut frame_buf);
            }
        }

        if let Some(reason) = pause_event {
            paused = true;
            execution.cancel();
            frames.stop(reason);
        } else {
            frames.publish(&mut frame_buf, speed.accelerated(), rumble);
        }
    }
}

struct VibeEmuApp {
    #[cfg(target_os = "macos")]
    menu: Option<macos::MenuBar>,
    battery: battery::Panel,
    states: save_states::StateUi,
    cheats: cheats::Panel,
    gallery: print_gallery::Gallery,
    achievements: achievements::Panel,
    gb: Arc<Mutex<Box<GameBoy>>>,
    emu_tx: mpsc::Sender<EmuCommand>,
    frames: display::Frames,
    playback: audio::Playback,

    ui_config_path: std::path::PathBuf,
    ui_config: UiConfig,

    screen: display::Screen,
    preview: desktop::ImageView,
    initial_surface: Option<eframe::SurfaceConfig>,
    logo_texture: Option<egui::TextureHandle>,
    paused: bool,
    current_rom_path: Option<std::path::PathBuf>,
    keybinds: KeyBindings,
    keybinds_path: std::path::PathBuf,
    keyboard_state: u8,
    joypad_state: u8,
    sgb_joypad_states: [u8; 3],
    fast_forward: bool,
    console: Console,
    pending_rom_load: Option<std::path::PathBuf>,

    #[cfg(not(target_os = "android"))]
    gamepad: Option<GamepadInput>,
    #[cfg(not(target_os = "android"))]
    pad_editor: app_settings::PadEditor,

    show_debugger: bool,
    show_options: bool,
    updates: help::Updates,
    renderer: String,
    troubleshooting: Option<String>,
    show_about: bool,
    reader: Option<help::Reader>,

    show_game_menu: bool,
    // Session-only. Always launch with the menu and the user's chosen status bar.
    picture_only: bool,
    focus_paused: bool,
    worker_suspended: bool,
    develop_layout: develop_layout::DevelopLayout,
    settings_search: String,
    audio_controls: Arc<audio::OutputControls>,

    active_load_config: LoadConfig,

    // Options window state
    emulation_mode: EmulationMode,
    boot: BootOverrides,
    bootrom_paths: [String; 7],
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
    inspection: develop::Inspection,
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
    link: network_link::Cable,
    link_clock: LinkClock,

    // Status bar state
    last_screenshot: Option<desktop::paths::SavedFile>,
    last_fps_update: std::time::Instant,
    frame_count_since_update: u64,
    current_fps: f64,
}

impl VibeEmuApp {
    fn persist_runtime_settings(&mut self) {
        self.ui_config.sound_enabled = self.audio_controls.enabled();
        self.ui_config.emulation_mode = self.emulation_mode;
        self.save_ui_config();
    }

    #[allow(clippy::too_many_arguments)]
    fn new(
        cc: &eframe::CreationContext<'_>,
        gb: Arc<Mutex<Box<GameBoy>>>,
        emu_tx: mpsc::Sender<EmuCommand>,
        frames: display::Frames,
        rom_path: Option<std::path::PathBuf>,
        keybinds: KeyBindings,
        keybinds_path: std::path::PathBuf,
        load_config: LoadConfig,
        ui_config_path: std::path::PathBuf,
        ui_config: UiConfig,
        mobile_config_path: PathBuf,
        link_clock: LinkClock,
    ) -> Self {
        desktop::install(&cc.egui_ctx);
        let paused = rom_path.is_none();
        if paused {
            let _ = emu_tx.send(EmuCommand::SetPaused(true));
        }

        let active_load_config = load_config.clone();
        let LoadConfig {
            dmg_revision: _,
            cgb_revision: _,
            emulation_mode,
            dmg_neutral,
            boot,
            boot_fallback: _,
            bootrom_paths,
        } = load_config;

        let audio_controls = Arc::new(audio::OutputControls::default());
        audio_controls.set_enabled(ui_config.sound_enabled);
        audio_controls.set(&ui_config.preferences);
        // An offscreen test context has no native window or host devices.
        let native = cc.winit_window().is_some();
        if native {
            frames.connect(&cc.egui_ctx);
        }
        let playback = audio::Playback::new(
            native,
            emu_tx.clone(),
            ui_config.output_device.clone(),
            audio_controls.clone(),
        );

        if let Some(palette) = ui_config.dmg_palette
            && let Ok(mut gb) = gb.lock()
        {
            gb.set_dmg_palette(palette);
        }
        let (console, framebuffer) = gb
            .lock()
            .map(|gb| {
                (
                    Console::from_machine(&gb),
                    gb.frame(FrameSource::Display)
                        .contiguous_pixels()
                        .unwrap()
                        .to_vec(),
                )
            })
            .expect("the emulator must be available at startup");
        let mut app = Self {
            gb,
            emu_tx,
            frames,
            playback,

            develop_layout: develop_layout::DevelopLayout::load(
                ui_config_path.with_file_name("workspace.json"),
            ),
            states: Default::default(),
            cheats: Default::default(),
            battery: battery::Panel::new(None),
            ui_config_path,
            ui_config,
            screen: display::Screen::new(framebuffer),
            preview: desktop::ImageView::default(),
            initial_surface: None,
            logo_texture: None,
            paused,
            current_rom_path: None,
            keybinds,
            keybinds_path,
            keyboard_state: 0xff,
            joypad_state: 0xff,
            sgb_joypad_states: [0xff; 3],
            fast_forward: false,
            console,
            pending_rom_load: None,

            #[cfg(not(target_os = "android"))]
            gamepad: native.then(GamepadInput::try_new).flatten(),
            #[cfg(not(target_os = "android"))]
            pad_editor: Default::default(),
            active_load_config,
            show_game_menu: false,
            picture_only: false,
            focus_paused: false,
            worker_suspended: false,
            settings_search: String::new(),
            audio_controls,
            show_debugger: false,
            show_options: false,
            updates: help::Updates::default(),
            renderer: if let Some(state) = &cc.wgpu_render_state {
                format!("wgpu ({:?})", state.adapter.get_info().backend)
            } else if cc.gl.is_some() {
                "OpenGL".into()
            } else {
                "Offscreen".into()
            },
            troubleshooting: None,
            show_about: false,
            reader: None,
            emulation_mode,
            boot,
            bootrom_paths: bootrom_paths.map(|p| {
                p.map(|p| p.to_string_lossy().into_owned())
                    .unwrap_or_default()
            }),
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
            inspection: Default::default(),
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
            gallery: print_gallery::Gallery::new(desktop::paths::prints()),
            achievements: achievements::Panel::default(),
            mobile_adapter: None,
            serial_peripheral: SerialPeripheral::None,
            link: Default::default(),
            link_clock,
            last_screenshot: None,
            last_fps_update: std::time::Instant::now(),
            frame_count_since_update: 0,
            current_fps: 0.0,
        };

        app.apply_persisted_serial_settings();
        app.apply_speed();

        if let Some(path) = rom_path {
            app.remember_rom(path);
            app.playback.attach();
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
            boot: self.boot.clone(),
            boot_fallback: self.ui_config.boot_fallback,
            bootrom_paths: self.ui_config.bootrom_paths(),
        }
    }

    fn apply_persisted_serial_settings(&mut self) {
        self.serial_peripheral = self.ui_config.serial.peripheral;

        self.activate_serial_peripheral();
    }

    fn activate_serial_peripheral(&mut self) {
        // Remembering a network device never opens a socket.
        match self.serial_peripheral {
            SerialPeripheral::Printer => self.connect_printer(),
            SerialPeripheral::MobileAdapter => self.connect_mobile_adapter(),
            SerialPeripheral::None | SerialPeripheral::LinkCable | SerialPeripheral::FourPlayer => {
            }
        }
    }

    fn persist_serial_settings(&mut self) {
        self.ui_config.serial.peripheral = self.serial_peripheral;
        self.save_ui_config();
    }

    /// Return the count of emulated frames, even when only one was painted.
    fn poll_frames(&mut self) -> u64 {
        if self.current_rom_path.is_none() {
            self.frames.discard();
            #[cfg(not(target_os = "android"))]
            if let Some(pad) = &mut self.gamepad {
                pad.stop_rumble();
            }
            return 0;
        }
        let (count, stop, rumble) = self.frames.receive(&mut self.screen);
        #[cfg(not(target_os = "android"))]
        if let Some(pad) = &mut self.gamepad {
            pad.queue_rumble(rumble);
        }
        self.cheats.sync(&self.gb);
        self.frame_count_since_update += count;
        if let Some(reason) = stop {
            self.note_debugger_stop(reason);
            if let Ok(gb) = self.gb.lock() {
                self.screen.refresh(&gb);
                self.debugger_snapshot = Some(Arc::new(UiSnapshot::from_gb(&gb, true)));
            }
        }

        self.poll_link_events();

        self.update_frame_rate(Instant::now());
        count
    }

    fn reset_frame_rate(&mut self, now: Instant) {
        self.current_fps = 0.;
        self.frame_count_since_update = 0;
        self.last_fps_update = now;
    }

    fn update_frame_rate(&mut self, now: Instant) {
        let elapsed = now.duration_since(self.last_fps_update);
        if self.paused || self.focus_paused || self.loading.is_some() {
            self.reset_frame_rate(now);
        } else if elapsed >= Duration::from_millis(500) {
            let sample = self.frame_count_since_update as f64 / elapsed.as_secs_f64();
            // Start a fresh sample when playback resumes or changes speed.
            self.current_fps = if self.current_fps == 0.0 {
                sample
            } else {
                (self.current_fps + sample) * 0.5
            };
            self.frame_count_since_update = 0;
            self.last_fps_update = now;
        }
    }

    fn paused_here(&self) -> bool {
        self.paused && self.debugger_state.pause_reason() != Some(DebuggerPauseReason::Remote)
    }

    fn local_pause(&self) -> bool {
        self.focus_paused || self.paused_here()
    }

    /// A temporary stop never cancels an in-flight debugger command. Only
    /// release the worker when both the window and the peer are ready.
    fn update_suspension(&mut self) {
        let suspended = self.focus_paused || self.link.status().peer_paused();
        if suspended != self.worker_suspended {
            self.worker_suspended = suspended;
            let _ = self.emu_tx.send(EmuCommand::Suspend(suspended));
        }
    }

    fn update_link_pause(&self) {
        self.link.set_paused(self.local_pause());
    }

    fn link_label(&self) -> &'static str {
        match self.link.status() {
            LinkStatus::Disconnected if self.serial_peripheral == SerialPeripheral::FourPlayer => {
                "Room off"
            }
            LinkStatus::Disconnected => "Link off",
            LinkStatus::Error(_) => "Link error",
            LinkStatus::Listening { .. } => "Listening",
            LinkStatus::Connecting => "Connecting",
            LinkStatus::Connected { peer_paused: true } => "Partner paused",
            LinkStatus::Connected { .. } => "Connected",
            LinkStatus::Room(_) if self.link.status().peer_paused() => "Room paused",
            LinkStatus::Room(room) => {
                ["Player 1", "Player 2", "Player 3", "Player 4"][room.player as usize]
            }
        }
    }

    fn poll_link_events(&mut self) {
        if self.link.changed()
            && let Ok(mut gb) = self.gb.lock()
        {
            self.link
                .poll(&mut gb, &mut self.link_clock.lock().unwrap());
        }
        // A modal operation can defer a change even after the worker
        // has delivered its last event. Reconcile again when it closes.
        self.sync_partner_pause();
    }

    fn sync_partner_pause(&mut self) {
        self.update_suspension();
        let peer_paused = self.link.status().peer_paused();
        if self.loading.is_some() || self.problem.is_some() || self.quit != rom::Quit::Idle {
            return;
        }
        if peer_paused && !self.paused {
            self.paused = true;
            self.debugger_state
                .set_pause_reason(DebuggerPauseReason::Remote);
        } else if !peer_paused
            && self.paused
            && self.debugger_state.pause_reason() == Some(DebuggerPauseReason::Remote)
        {
            self.paused = false;
            self.debugger_state.resume();
        }
    }

    fn disconnect_serial_peripheral(&mut self) {
        self.detach_serial_peripheral();
        self.sync_partner_pause();
    }

    fn detach_serial_peripheral(&mut self) {
        if let Ok(mut gb) = self.gb.lock() {
            self.link
                .disconnect(&mut gb, &mut self.link_clock.lock().unwrap());
            if self.mobile_adapter.take().is_some() || self.gallery.attached() {
                gb.replace_link(Box::new(NullLinkPort::default()));
            }
        }
        self.gallery.detached();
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

    fn is_rom_path(path: &std::path::Path) -> bool {
        path.extension()
            .and_then(|s| s.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("gb") || ext.eq_ignore_ascii_case("gbc"))
    }

    fn hovering_rom(&self, ctx: &egui::Context) -> bool {
        ctx.input(|i| {
            i.raw
                .hovered_files
                .iter()
                .any(|file| file.path.as_deref().is_none_or(Self::is_rom_path))
        }) && !self.commands_blocked()
            && self.action_enabled(Action::OpenRom)
    }

    fn draw_drop_target(&self, ui: &egui::Ui) {
        if self.hovering_rom(ui.ctx()) {
            let layer = egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("rom-drop"));
            ui.ctx().layer_painter(layer).rect_stroke(
                ui.ctx().content_rect().shrink(3.0),
                3.0,
                (2.0, ui.visuals().hyperlink_color),
                egui::StrokeKind::Inside,
            );
        }
    }

    fn handle_file_drop(&mut self, ctx: &egui::Context) {
        if self.commands_blocked() || !self.action_enabled(Action::OpenRom) {
            return;
        }
        let Some(rom_path) = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|file| file.path())
                .find(|path| Self::is_rom_path(path))
                .map(std::path::Path::to_owned)
        }) else {
            return;
        };
        ctx.request_repaint_of(egui::ViewportId::ROOT);
        self.pending_rom_load = Some(rom_path);
    }
}

impl eframe::App for VibeEmuApp {
    fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        if let Some(config) = self.initial_surface.take() {
            frame.set_wgpu_surface_config(config);
        }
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
        // A key pressed as a breakpoint arrives should act on the stop,
        // not replace it with a manual pause or lose the resume command.
        self.poll_frames();
        self.handle_input(ctx);
        self.handle_file_drop(ctx);
        let previous_dimensions = self.frame_dimensions();
        self.poll_rom_change(ctx);
        self.poll_state_operation();
        self.poll_battery(ctx);
        self.gallery.poll(ctx);
        self.achievements.poll(
            ctx,
            &self.emu_tx,
            self.current_rom_path.is_some() && self.loading.is_none(),
        );
        self.handle_close_request(ctx);
        if RA_RULES.allows(Action::Develop) {
            self.analysis.poll(ctx, &mut self.debugger_state);
            self.refresh_inspectors(ctx);
        }
        let playing = !self.paused
            && !self.focus_paused
            && self.current_rom_path.is_some()
            && self.states.pending.is_none();
        self.audio_controls.suppress(!playing || self.speed_muted());
        #[cfg(windows)]
        if frame.winit_window().is_some() {
            // Windows already favors the foreground window. Keep a visible
            // background player drawing the frames its worker delivers.
            playback_priority::set_active(
                playing
                    && !self.worker_suspended
                    && !self.target_speed().accelerated()
                    && !desktop::window::app_focused(ctx)
                    && ctx.input(|i| i.viewport().minimized != Some(true)),
            );
        }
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
        } else if (!self.paused && !self.focus_paused) || self.link.status().in_use() {
            // A link peer can resume us even when the CPU is stopped.
            // Frames wake the player. Keep polling controllers and link
            // commands when playing slowly or restoring a hidden window.
            ctx.request_repaint_after(INPUT_POLL_INTERVAL);
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let was_loading = self.loading.is_some();
        self.draw_save_states(&ctx);
        self.draw_cheats(&ctx);
        self.draw_print_gallery(&ctx);
        self.achievements.show(&ctx, &self.emu_tx);

        let play = !RA_RULES.allows(Action::Develop)
            || self.ui_config.preferences.workspace == Workspace::Play;
        let chrome = self.chrome();
        self.achievements.title_fallback(&ctx, chrome.status);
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
                    let response = self.draw_picture(ui, display::PictureMode::Play);
                    if response.secondary_clicked() {
                        self.dispatch_action(&ctx, Action::ToggleMenu);
                    }
                } else {
                    self.draw_empty_game(ui);
                }
            });

        self.draw_drop_target(ui);
        if RA_RULES.allows(Action::Develop) {
            self.draw_detached_panels(&ctx);
            if self.show_debugger {
                self.draw_debugger_window(&ctx);
                if self.develop_layout.pending_focus.is_some() {
                    self.apply_panel_window_changes(&ctx);
                }
            }
            self.draw_value_editor(&ctx);
        }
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

        self.updates.show(&ctx);
        self.draw_troubleshooting(&ctx);
        self.draw_document_window(&ctx);
        if RA_RULES.allows(Action::Develop) {
            self.analysis.sync_live(&self.emu_tx);
            self.sound.sync_live(&self.emu_tx);
        }
        // A menu command may have started a save after logic ran.
        if !was_loading && self.loading.is_some() {
            ctx.request_repaint();
        }
        self.sync_breakpoints();
        #[cfg(target_os = "macos")]
        self.refresh_native_menu();
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        #[cfg(not(target_os = "android"))]
        if let Some(pad) = &mut self.gamepad {
            pad.stop_rumble();
        }
        #[cfg(windows)]
        playback_priority::set_active(false);
        if let Err(error) = self.develop_layout.save(true) {
            log::error!("Could not save workspace layout: {error}");
        }
        self.persist_runtime_settings();
        if self.quit != rom::Quit::Ready
            && self.current_rom_path.is_some()
            && let Some(battery) = &self.battery.session
            && let Err(error) = battery.flush(&self.gb)
        {
            log::error!("Battery save failed: {error}");
        }
        let _ = self.emu_tx.send(EmuCommand::Shutdown);
        self.achievements.flush();
        // The worker can outlive the window and still hold the machine.
        // Remove its port here so the printer joins its writer before exit.
        self.detach_serial_peripheral();
    }
}

/// Run one complete PPU frame without requiring an observation after each instruction.
fn run_headless_frame(gb: &mut GameBoy) -> Result<(), &'static str> {
    let mut remaining = 2 * 70_224;
    while remaining > 0 {
        let result = gb.run_unlinked(remaining);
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
    let mut args = Args::parse();
    args.debug &= RA_RULES.allows(Action::Develop);
    crash_report::set_rom(args.rom.as_deref());
    init_logging(&args);

    let headless = args.headless;
    let rom_path = args.rom.clone().map(rom::absolute_path);

    let ui_config_path = ui_config::default_ui_config_path();
    let mut ui_config = ui_config::load_from_file(&ui_config_path);
    if !RA_RULES.allows(Action::Develop) {
        ui_config.preferences.workspace = Workspace::Play;
        ui_config.preferences.speed_percent = ui_config.preferences.speed_percent.max(100);
    } else if args.debug && !headless {
        ui_config.preferences.workspace = Workspace::Develop;
    }
    let mobile_config_path = args
        .mobile_config
        .clone()
        .unwrap_or_else(desktop::paths::mobile);
    if args.mobile {
        ui_config.serial.peripheral = SerialPeripheral::MobileAdapter;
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
        boot: BootOverrides {
            skip: args.skip_boot,
            game: read_override(&args.bootrom),
            donor: read_override(&args.sgb_bootrom),
        },
        boot_fallback: args.boot_fallback(ui_config.boot_fallback),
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
    let (mut gb, battery, initial_error) = match machine {
        Ok((gb, battery)) => (gb, battery, None),
        Err(e) => {
            error!("{}", e.detail());
            if headless {
                std::process::exit(1);
            }
            (Box::<GameBoy>::default(), None, Some(e))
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
            let frames =
                (s as f64 * input_timing::frame_rate(gb.model().clock_hz())).ceil() as usize;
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
    // Keep GUI preferences out of headless runs. Apply saved codes before
    // the worker can fetch even the first instruction of the cartridge.
    let cheats = cheats::Panel::load(&mut gb);
    let gb = Arc::new(Mutex::new(gb));
    let link_clock = LinkClock::default();

    let (to_emu_tx, to_emu_rx) = mpsc::channel();
    let frames = display::Frames::default();
    let worker_frames = frames.clone();
    let emu_gb = Arc::clone(&gb);
    let speed = RA_RULES.speed(Speed::Percent(ui_config.preferences.speed_percent));
    let initial_paused = args.debug || rom_path.is_none() || initial_error.is_some();
    let emu_clock = link_clock.clone();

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
                    frames: worker_frames,
                },
                emu_clock,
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
    let mut native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(APP_NAME)
            .with_app_id(desktop::APP_ID)
            .with_fullscreen(ui_config.window_size.is_fullscreen())
            .with_inner_size(initial_size)
            .with_min_inner_size(chrome.min_size())
            .with_icon(load_icon(APP_ICON).unwrap_or_default()),
        ..Default::default()
    };
    let surface = desktop::renderer::configure(&mut native_options);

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
                frames,
                rom_path_clone,
                keybinds,
                keybinds_path,
                load_config.clone(),
                ui_config_path.clone(),
                ui_config.clone(),
                mobile_config_path,
                link_clock,
            );
            #[cfg(target_os = "macos")]
            {
                app.menu = macos::MenuBar::install(&cc.egui_ctx);
                if app.menu.is_none() {
                    app.apply_window_scale(&cc.egui_ctx);
                }
            }
            app.achievements
                .configure(ui_config_path.with_file_name("retroachievements.enabled"));
            app.initial_surface = surface.get().copied();
            app.battery = battery::Panel::new(battery);
            app.cheats = cheats;
            app.problem = initial_error;
            app.paused = initial_paused;
            if args.debug && app.current_rom_path.is_some() {
                app.debugger_state
                    .set_pause_reason(DebuggerPauseReason::Inspection);
            }
            // Report the actual context after graphics and the player are ready.
            info!("Player initialized with {}", app.renderer);
            Ok(Box::new(app))
        }),
    ) {
        // Finder and Windows GUI builds have no visible console, and
        // release builds disable logging unless the user requests it.
        eprintln!("{APP_NAME} {APP_VERSION} could not run the desktop player: {e}");
        #[cfg(any(target_os = "macos", windows))]
        rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Error)
            .set_title(format!("{APP_NAME} {APP_VERSION}"))
            .set_description(format!("Could not run the desktop player.\n\n{e}"))
            .show();
        std::process::exit(1);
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
    fn headless_and_skip_boot_keep_startup_explicit() {
        use super::*;
        let saved = UiConfig::default().boot_fallback;
        let args = Args::try_parse_from(["vibeemu"]).unwrap();
        assert_eq!(args.boot_fallback(saved), BootFallback::BuiltIn);
        assert_eq!(args.boot_fallback(BootFallback::Skip), BootFallback::Skip);
        let headless = Args::try_parse_from(["vibeemu", "--headless", "demo.gb"]).unwrap();
        assert_eq!(headless.boot_fallback(saved), BootFallback::Skip);
        assert!(
            Args::try_parse_from(["vibeemu", "--skip-boot"])
                .unwrap()
                .skip_boot
        );
        for flag in ["--bootrom", "--sgb-bootrom"] {
            assert!(Args::try_parse_from(["vibeemu", "--skip-boot", flag, "rom.bin"]).is_err());
        }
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
            boot: BootOverrides::default(),
            boot_fallback: BootFallback::BuiltIn,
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
        config.boot.game = Some(vec![0xa5; 0x800]);
        let data = configured_bootrom_data(&config, Model::from_cgb_flag(true), false)
            .unwrap()
            .unwrap();
        assert_eq!(data.len(), 0x900);
        assert_eq!(data[0x100], 0);
        assert_eq!(data[0x200], 0xa5);
        config.boot.donor = Some(vec![0x37; 0x100]);
        assert_eq!(
            configured_bootrom_data(&config, Model::Sgb, true)
                .unwrap()
                .unwrap()[0],
            0x37
        );
        assert!(configured_bootrom_data(&config, Model::Sgb, false).is_err());
        config.boot.game = None;
        config.boot.donor = None;
        config.bootrom_paths[2] = Some(directory.join("missing.bin"));
        assert!(configured_bootrom_data(&config, Model::Sgb, true).is_err());
        config.emulation_mode = EmulationMode::CgbInitialSgbBorder;
        config.boot.skip = true;
        assert!(
            configured_bootrom_data(&config, Model::Sgb, true)
                .unwrap()
                .is_none()
        );
        assert!(
            configured_bootrom_data(&config, Model::Mgb, false)
                .unwrap()
                .is_none()
        );
        config.boot.skip = false;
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
        tx.send(EmuCommand::Reset {
            if_paused: super::DebuggerPauseReason::Inspection,
        })
        .unwrap();
        tx.send(EmuCommand::UpdateInput { state: 0xFD, at })
            .unwrap();
        let mut deferred = std::collections::VecDeque::new();
        let mut input = crate::input_timing::InputQueue::default();
        poll_frame_commands(&rx, &mut deferred, &mut input);
        let mut gb = vibe_emu_core::GameBoy::default();
        gb.edit().write(0xff00, 0x20).unwrap();
        input.apply_all(&mut gb);
        assert_eq!(gb.inspect().peek(0xff00) & 0xF, 0xE);
        assert!(matches!(
            deferred.pop_front(),
            Some(EmuCommand::Reset { .. })
        ));
        assert!(matches!(
            deferred.pop_front(),
            Some(EmuCommand::UpdateInput { state: 0xFD, .. })
        ));
        assert!(deferred.is_empty());
    }
}
