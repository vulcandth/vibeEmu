//! Interactive frontend and deterministic replay through the same device loop.
use crate::{benchmark::Session, console::bottom_text};
use ctru::prelude::*;
use serde_json::json;
use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use vibe_emu_3ds::{
    device::{self, Ticket},
    frontend::{self, StateStore},
    menu::{self, Icon, Layout, Row, View},
    playback::Audio,
    preferences::{self, Settings},
    presentation::Presenter,
    protocol::{Bundle, sha256},
    system::{self, DisplayCadence},
    telemetry::Worker,
    video::Scale,
};
use vibe_emu_core::cartridge::Cartridge;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Screen {
    Game,
    Menu,
    Library,
    Settings,
    States,
    System,
    Video,
    Audio,
    Link,
    BootModels,
    BootFiles(usize),
    Complete,
}
impl Screen {
    fn id(self) -> &'static str {
        match self {
            Self::Game => "game",
            Self::Menu => "menu",
            Self::Library => "library",
            Self::Settings => "settings",
            Self::States => "states",
            Self::System => "system",
            Self::Video => "video",
            Self::Audio => "audio",
            Self::Link => "link",
            Self::BootModels => "boot_models",
            Self::BootFiles(_) => "boot_files",
            Self::Complete => "complete",
        }
    }
    fn adjustable(self) -> bool {
        matches!(
            self,
            Self::System | Self::Video | Self::Audio | Self::States
        )
    }
    fn parent(self) -> Option<Self> {
        match self {
            Self::BootFiles(_) => Some(Self::BootModels),
            Self::BootModels => Some(Self::System),
            Self::System | Self::Video | Self::Audio | Self::Link => Some(Self::Settings),
            Self::Settings | Self::States => Some(Self::Menu),
            _ => None,
        }
    }
}
const BOOT_ACTIONS: [&str; 7] = [
    "boot_dmg",
    "boot_mgb",
    "boot_sgb",
    "boot_sgb2",
    "boot_cgb",
    "boot_agb0",
    "boot_agb",
];
struct Player {
    session: Session,
    path: Option<PathBuf>,
    store: StateStore,
    rom_hash: String,
    audio: Option<Audio>,
    presenter: Option<Presenter>,
    output_frame: u64,
    last_buttons: u8,
    state_hash: Option<String>,
    battery_hash: String,
    undo: Option<Vec<u8>>,
    screenshot_path: Option<String>,
    cadence: DisplayCadence,
}
impl Player {
    fn prepare(
        rom: &[u8],
        path: Option<&Path>,
        script: Option<&Bundle>,
        settings: &Settings,
    ) -> Result<Session, String> {
        let session = if let Some(b) = script {
            Session::new(rom, &b.config.workload, b.config.frames, b.config.warmup)
        } else {
            Session::live_configured(
                if let Some(p) = &path {
                    Cartridge::from_file(p).map_err(|e| e.to_string())?
                } else {
                    Cartridge::from_bytes(rom.to_vec())
                },
                &settings.system,
                Path::new(system::BOOT_ROOT),
            )
            .map_err(|e| e.to_string())?
        };
        Ok(session)
    }
    fn new(
        rom: &[u8],
        path: Option<PathBuf>,
        script: Option<&Bundle>,
        settings: &Settings,
    ) -> Result<Self, String> {
        let session = Self::prepare(rom, path.as_deref(), script, settings)?;
        Self::from_session(rom, path, session, settings)
    }
    fn from_session(
        rom: &[u8],
        path: Option<PathBuf>,
        session: Session,
        settings: &Settings,
    ) -> Result<Self, String> {
        let warmup = session.warmup;
        let battery_hash = sha256(&session.gb.mmu.cart.as_ref().unwrap().ram);
        let mut player = Self {
            session,
            path,
            store: StateStore::new(Path::new(frontend::SAVE_ROOT), rom),
            rom_hash: sha256(rom),
            audio: Some(Audio::new()?),
            presenter: Some(Presenter::new(warmup)?),
            output_frame: 0,
            last_buttons: 0xff,
            state_hash: None,
            battery_hash,
            undo: None,
            screenshot_path: None,
            cadence: DisplayCadence::default(),
        };
        player.configure(settings)?;
        Ok(player)
    }
    fn configure(&mut self, settings: &Settings) -> Result<(), String> {
        self.store
            .select(settings.state_slot)
            .map_err(|e| e.to_string())?;
        if let Some(a) = &self.audio {
            a.configure(settings.volume, settings.muted, settings.mono);
        }
        if let Some(p) = &mut self.presenter {
            p.scale = settings.scale;
            p.filter = settings.filter;
            p.sgb_border = settings.sgb_border;
        }
        Ok(())
    }
    fn pause(&self, paused: bool) {
        if let Some(link) = &self.session.link {
            link.command(if paused {
                vibe_emu_link::LinkCommand::NotifyPause
            } else {
                vibe_emu_link::LinkCommand::NotifyResume
            });
        }
        if let Some(a) = &self.audio {
            a.pause(paused);
        }
        if let Some(p) = &self.presenter {
            p.pause(paused);
        }
    }
    fn battery(&mut self) -> Result<(), String> {
        if let Some(path) = &self.path {
            frontend::backup_battery(path).map_err(|e| e.to_string())?;
            self.session
                .gb
                .mmu
                .cart
                .as_mut()
                .unwrap()
                .save_ram()
                .map_err(|e| e.to_string())?;
            let ram = &self.session.gb.mmu.cart.as_ref().unwrap().ram;
            let save_path = path.with_extension("sav");
            if save_path.exists() && fs::read(&save_path).map_err(|e| e.to_string())? != *ram {
                return Err("Battery save readback verification failed".into());
            }
            self.battery_hash = sha256(ram);
            for ext in ["sav", "rtc"] {
                let p = path.with_extension(ext);
                if p.exists() {
                    fs::File::open(p)
                        .and_then(|f| f.sync_all())
                        .map_err(|e| e.to_string())?;
                }
            }
        }
        Ok(())
    }
    fn save(&mut self) -> Result<(), String> {
        let b = self.session.gb.save_state().map_err(|e| e.to_string())?;
        self.store.save(&b).map_err(|e| e.to_string())?;
        self.state_hash = Some(sha256(&b));
        Ok(())
    }
    fn load(&mut self) -> Result<(), String> {
        let b = self.store.load().map_err(|e| e.to_string())?;
        let previous = self.session.gb.save_state().map_err(|e| e.to_string())?;
        self.restore(&b)?;
        self.undo = Some(previous);
        Ok(())
    }
    fn undo_load(&mut self) -> Result<(), String> {
        let bytes = self.undo.clone().ok_or("No state load to undo")?;
        let previous = self.session.gb.save_state().map_err(|e| e.to_string())?;
        self.restore(&bytes)?;
        self.undo = Some(previous);
        Ok(())
    }
    fn restore(&mut self, b: &[u8]) -> Result<(), String> {
        if self.session.link.is_some() {
            return Err("Disconnect the link cable before loading a state".into());
        }
        self.session.restore(b).map_err(|e| e.to_string())?;
        self.state_hash = Some(sha256(b));
        // Discard queued output from the abandoned timeline, never replay it after load.
        self.audio.take();
        self.presenter.take();
        self.audio = Some(Audio::new()?);
        self.presenter = Some(Presenter::new(0)?);
        self.output_frame = 0;
        self.cadence = DisplayCadence::default();
        self.pause(true);
        Ok(())
    }
}
fn rows(screen: Screen, s: &Settings, boot_files: &[String]) -> Vec<(Row, &'static str)> {
    let item = |label, value, icon, key| (Row::new(label, value, icon), key);
    match screen {
        Screen::Menu => vec![
            item("Resume game", "".into(), Icon::Play, "resume"),
            item(
                "Save states",
                format!("Slot {}", s.state_slot + 1),
                Icon::Save,
                "states",
            ),
            item("Settings", "".into(), Icon::Settings, "settings"),
            item("Take screenshot", "".into(), Icon::Camera, "capture_file"),
            item("Game library", "".into(), Icon::Game, "library"),
            item("Reset game", "".into(), Icon::Reset, "reset"),
            item("Save game data", "".into(), Icon::Save, "save_battery"),
            item("Save and exit", "".into(), Icon::Exit, "return_launcher"),
        ],
        Screen::Settings => vec![
            item("System & boot", "".into(), Icon::Game, "system"),
            item("Video", "".into(), Icon::Game, "video"),
            item("Audio", "".into(), Icon::Audio, "audio"),
            item("Link cable", "".into(), Icon::Game, "link"),
            item("Back", "".into(), Icon::Back, "back"),
        ],
        Screen::System => vec![
            item(
                "Hardware",
                s.system.hardware.label().into(),
                Icon::Game,
                "hardware",
            ),
            item(
                "DMG revision",
                format!("{:?}", s.system.dmg_revision).replace("Rev", ""),
                Icon::Settings,
                "dmg_revision",
            ),
            item(
                "CGB revision",
                format!("{:?}", s.system.cgb_revision).replace("Rev", ""),
                Icon::Settings,
                "cgb_revision",
            ),
            item(
                "AGB revision",
                if s.system.agb_original {
                    "Original"
                } else {
                    "Revised"
                }
                .into(),
                Icon::Settings,
                "agb_revision",
            ),
            item("Boot ROMs", "".into(), Icon::Game, "boot_roms"),
            item("Restart with settings", "".into(), Icon::Reset, "reset"),
            item("Back", "".into(), Icon::Back, "back"),
        ],
        Screen::BootModels => system::BOOT_FAMILIES
            .iter()
            .enumerate()
            .map(|(i, name)| {
                (
                    Row::new(
                        format!("{name} boot"),
                        s.system.boot_roms[i].as_deref().unwrap_or("Skip"),
                        Icon::Game,
                    ),
                    BOOT_ACTIONS[i],
                )
            })
            .chain(std::iter::once(item("Back", "".into(), Icon::Back, "back")))
            .collect(),
        Screen::BootFiles(_) => {
            std::iter::once(item("Skip boot ROM", "".into(), Icon::Game, "boot_select"))
                .chain(
                    boot_files
                        .iter()
                        .map(|name| (Row::new(name, "", Icon::Game), "boot_select")),
                )
                .collect()
        }
        Screen::Video => vec![
            item("Display size", s.scale.label().into(), Icon::Game, "scale"),
            item(
                "Display filter",
                s.filter.label().into(),
                Icon::Game,
                "filter",
            ),
            item(
                "SGB border",
                if s.sgb_border { "Show" } else { "Hide" }.into(),
                Icon::Game,
                "sgb_border",
            ),
            item("Back", "".into(), Icon::Back, "back"),
        ],
        Screen::Link => vec![
            item(
                "Peer IPv4",
                s.link_host.clone(),
                Icon::Settings,
                "link_host",
            ),
            item("Port", s.link_port.to_string(), Icon::Settings, "link_port"),
            item("Join peer", "".into(), Icon::Game, "link_connect"),
            item("Host connection", "".into(), Icon::Game, "link_listen"),
            item("Disconnect", "".into(), Icon::Back, "link_disconnect"),
            item("Back", "".into(), Icon::Back, "back"),
        ],
        Screen::Audio => vec![
            item("Volume", format!("{}%", s.volume), Icon::Audio, "volume"),
            item(
                "Mute",
                if s.muted { "On" } else { "Off" }.into(),
                Icon::Audio,
                "mute",
            ),
            item(
                "Sound",
                if s.mono { "Mono" } else { "Stereo" }.into(),
                Icon::Audio,
                "mono",
            ),
            item("Back", "".into(), Icon::Back, "back"),
        ],
        Screen::States => vec![
            item(
                "Save slot",
                format!("{} / 10", s.state_slot + 1),
                Icon::Save,
                "slot",
            ),
            item("Save here", "".into(), Icon::Save, "save_state"),
            item("Load this slot", "".into(), Icon::Load, "load_state"),
            item("Undo last load", "".into(), Icon::Back, "undo_load"),
            item("Back", "".into(), Icon::Back, "back"),
        ],
        _ => Vec::new(),
    }
}
#[allow(clippy::too_many_arguments)]
fn make_view(
    screen: Screen,
    selection: usize,
    entries: &[frontend::RomEntry],
    settings: &Settings,
    player: Option<&Player>,
    message: &str,
    error: Option<&str>,
    network: &str,
    boot_files: &[String],
) -> Option<View> {
    if matches!(screen, Screen::Game | Screen::Complete) && error.is_none() && network.is_empty() {
        return Some(View {
            layout: Layout::Playing,
            title: "Now playing".into(),
            subtitle: player
                .and_then(|p| p.session.gb.mmu.cart.as_ref())
                .map_or("vibeEmu".into(), |c| c.title.clone()),
            rows: Vec::new(),
            selected: 0,
            notice: String::new(),
            error: false,
            footer: String::new(),
        });
    }
    let title = match screen {
        Screen::Game | Screen::Complete => "Connection",
        Screen::Menu => "Paused",
        Screen::Library => "Game library",
        Screen::Settings => "Settings",
        Screen::States => "Save states",
        Screen::System => "System & boot",
        Screen::Video => "Video",
        Screen::Audio => "Audio",
        Screen::Link => "Link cable",
        Screen::BootModels => "Boot ROMs",
        Screen::BootFiles(_) => "Choose boot ROM",
    };
    let subtitle = match screen {
        Screen::Library => format!("{} games  /  SD card /roms/gb", entries.len()),
        Screen::Settings => "Preferences saved automatically".into(),
        Screen::Link => player
            .and_then(|p| p.session.link.as_ref())
            .map_or("BGB protocol / same Wi-Fi network".into(), |l| {
                l.status.clone()
            }),
        Screen::States => "Left / Right to change slot".into(),
        Screen::System | Screen::BootModels => "Applies on next reset or game load".into(),
        Screen::BootFiles(i) => format!("{}: SD /3ds/vibe-emu/bootroms", system::BOOT_FAMILIES[i]),
        Screen::Video | Screen::Audio => "Preferences saved automatically".into(),
        _ => player
            .and_then(|p| p.session.gb.mmu.cart.as_ref())
            .map_or("Choose a game to begin".into(), |c| c.title.clone()),
    };
    let items = if screen == Screen::Library {
        entries
            .iter()
            .map(|e| {
                // Managed filenames contain a hash suffix; the title is the useful UI label.
                let name = e.path.file_stem().unwrap_or_default().to_string_lossy();
                let label = name
                    .rsplit_once('-')
                    .filter(|(_, suffix)| {
                        suffix.len() == 12 && suffix.bytes().all(|b| b.is_ascii_hexdigit())
                    })
                    .map_or(name.as_ref(), |(title, _)| title);
                Row::new(
                    label,
                    if e.path
                        .extension()
                        .is_some_and(|x| x.eq_ignore_ascii_case("gbc"))
                    {
                        "GBC"
                    } else {
                        "GB"
                    },
                    Icon::Game,
                )
            })
            .collect()
    } else {
        rows(screen, settings, boot_files)
            .into_iter()
            .map(|(r, _)| r)
            .collect()
    };
    Some(View {
        layout: Layout::List,
        title: if error.is_some() {
            "Unable to continue".into()
        } else {
            title.into()
        },
        subtitle,
        rows: items,
        selected: selection,
        notice: error
            .unwrap_or(if !message.is_empty() {
                message
            } else {
                network
            })
            .into(),
        error: error.is_some()
            || (matches!(screen, Screen::Game | Screen::Complete) && !network.is_empty()),
        footer: if screen.adjustable() {
            "A Change   B Back   Left/Right Adjust"
        } else if screen.parent().is_some() {
            "A Select   B Back   Touch to select"
        } else {
            "A Select   B Resume   Touch to select"
        }
        .into(),
    })
}

fn held(hid: &Hid) -> u8 {
    let k = hid.keys_held();
    frontend::buttons(
        [
            KeyPad::RIGHT,
            KeyPad::LEFT,
            KeyPad::UP,
            KeyPad::DOWN,
            KeyPad::A,
            KeyPad::B,
            KeyPad::SELECT,
            KeyPad::START,
        ]
        .map(|b| k.intersects(b)),
    )
}
fn import_rom(rom: &[u8]) -> Result<PathBuf, String> {
    let root = Path::new(frontend::ROM_ROOT);
    fs::create_dir_all(root).map_err(|e| e.to_string())?;
    let title: String = Cartridge::from_bytes(rom.to_vec())
        .title
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == ' ' || *c == '-')
        .take(22)
        .collect();
    let path = root.join(format!("{title}-{}.gbc", &sha256(rom)[..12]));
    if !path.exists() {
        fs::write(&path, rom).map_err(|e| e.to_string())?;
    }
    if fs::read(&path).map_err(|e| e.to_string())? != rom {
        return Err("Imported ROM verification failed".into());
    }
    Ok(path)
}

pub fn run(
    gfx: &Gfx,
    hid: &mut Hid,
    apt: &Apt,
    managed: Option<&(Ticket, Bundle)>,
    builtin: &[u8],
    new_model: bool,
    local_ip: Option<&str>,
) {
    let online = local_ip.is_some();
    let scripted = managed.is_some_and(|(_, b)| {
        matches!(
            b.config.workload.as_str(),
            "frontend_test" | "frontend_scaled"
        )
    });
    let rom = managed.map_or(builtin, |(_, b)| b.rom.as_slice());
    let release_rom_hash = sha256(rom);
    let mut network_error = if online {
        String::new()
    } else {
        "Telemetry offline".into()
    };
    let mut error = None;
    let mut settings = if scripted {
        Settings {
            scale: if managed.unwrap().1.config.workload == "frontend_scaled" {
                Scale::FullHeight
            } else {
                Scale::Native
            },
            ..Settings::default()
        }
    } else {
        match Settings::load(Path::new(preferences::ROOT)) {
            Ok(s) => s,
            Err(e) => {
                error = Some(format!("Settings: {e}"));
                Settings::default()
            }
        }
    };
    let default_path = if scripted {
        None
    } else {
        match import_rom(rom) {
            Ok(p) => Some(p),
            Err(e) => {
                error = Some(e);
                None
            }
        }
    };
    let mut entries = match frontend::library(Path::new(frontend::ROM_ROOT)) {
        Ok(entries) => entries,
        Err(e) => {
            error = Some(format!("ROM library: {e}"));
            Vec::new()
        }
    };
    let mut player = if scripted {
        match Player::new(rom, None, managed.map(|(_, b)| b), &settings) {
            Ok(p) => Some(p),
            Err(e) => {
                error = Some(e);
                None
            }
        }
    } else {
        None
    };
    let mut screen = if scripted {
        Screen::Game
    } else {
        Screen::Library
    };
    let mut selection = 0usize;
    let mut boot_files = Vec::new();
    let mut message = String::new();
    let mut last_view: Option<View> = None;
    let mut bottom_draws = 0u64;
    let mut worker = if online {
        match Worker::new(
            env!("VIBE3DS_SERVER").parse().unwrap(),
            env!("VIBE3DS_TOKEN").into(),
        ) {
            Ok(w) => Some(w),
            Err(e) => {
                network_error = format!("Telemetry worker: {e}");
                None
            }
        }
    } else {
        None
    };
    let mut updated = Instant::now() - Duration::from_secs(10);
    let mut command_ack = 0u64;
    let mut action_result = String::new();
    let mut capture = false;
    let mut capture_pending = false;
    let mut state_chunk = None;
    let mut memory_probe = None;
    let mut completed = false;
    let boot = unsafe { ctru_sys::svcGetSystemTick() };
    let mut generation = 0u64;
    let mut frozen = None;
    let mut pcm = Vec::with_capacity(2048);
    let mut exit = false;
    let mut test_input: Option<(u8, u16)> = None;
    while apt.main_loop() && !exit {
        if let Some(p) = &mut player
            && let Some(link) = &mut p.session.link
        {
            link.poll(&mut p.session.gb);
            if let Some(port) = link.status.strip_prefix("Listening on ") {
                link.status = format!("Listening {}:{port}", local_ip.unwrap_or("?"));
            }
        }
        let mut action = None;
        let mut arguments = serde_json::Value::Null;
        if let Some(reply) = worker.as_mut().and_then(Worker::poll) {
            match reply.result {
                Ok(r) => {
                    network_error.clear();
                    state_chunk = None;
                    memory_probe = None;
                    capture_pending = false;
                    if let Some(c) = r.get("command") {
                        let id = c["id"].as_u64().unwrap_or(0);
                        if id > command_ack {
                            command_ack = id;
                            action = c["action"].as_str().map(str::to_owned);
                            arguments = c.get("arguments").cloned().unwrap_or_default();
                        }
                    }
                }
                Err(e) => {
                    network_error = format!("Telemetry: {e}");
                    capture |= capture_pending;
                    capture_pending = false;
                }
            }
        }
        hid.scan_input();
        let keys = hid.keys_down();
        if keys.contains(KeyPad::X) {
            action = Some(
                if screen != Screen::Menu {
                    "menu"
                } else {
                    "resume"
                }
                .into(),
            );
        }
        if screen != Screen::Game {
            if keys.intersects(KeyPad::UP) {
                action = Some("up".into());
            }
            if keys.intersects(KeyPad::DOWN) {
                action = Some("down".into());
            }
            if keys.contains(KeyPad::A) {
                action = Some("confirm".into());
            }
            if keys.contains(KeyPad::B) {
                action = Some("back".into());
            }
        }
        if keys.contains(KeyPad::TOUCH)
            && let Some(view) = &last_view
        {
            let (x, y) = hid.touch_position();
            if let Some(index) = view.hit(x, y) {
                selection = index;
                action = Some("confirm".into());
            }
        }
        if keys.intersects(KeyPad::LEFT) && screen.adjustable() {
            action = Some("decrease".into());
        }
        if keys.intersects(KeyPad::RIGHT) && screen.adjustable() {
            action = Some("increase".into());
        }
        if let Some(mut a) = action {
            let backwards = a == "decrease";
            if matches!(a.as_str(), "confirm" | "increase" | "decrease")
                && !matches!(screen, Screen::Library | Screen::Game | Screen::Complete)
                && let Some((_, key)) = rows(screen, &settings, &boot_files).get(selection)
            {
                a = (*key).into();
            }
            let mut result: Result<(), String> = Ok(());
            match a.as_str() {
                "pause" | "menu" => {
                    if let Some(p) = &mut player {
                        p.pause(true);
                        if !scripted {
                            result = p.battery();
                        }
                    }
                    screen = Screen::Menu;
                    selection = 0;
                }
                "back" if screen.parent().is_some() => {
                    screen = screen.parent().unwrap();
                    selection = 0;
                }
                "resume" | "back" => {
                    if let Some(p) = &player
                        && !completed
                    {
                        screen = Screen::Game;
                        p.pause(false);
                    }
                }
                "up" | "down" => {
                    let count = if screen == Screen::Library {
                        entries.len()
                    } else {
                        rows(screen, &settings, &boot_files).len()
                    };
                    if count > 0 {
                        selection = if a == "down" {
                            (selection + 1) % count
                        } else {
                            (selection + count - 1) % count
                        };
                    }
                }
                "settings" | "states" | "system" | "video" | "audio" | "link" | "boot_roms"
                    if !scripted =>
                {
                    if let Some(p) = &mut player {
                        p.pause(true);
                        result = p.battery();
                    }
                    screen = match a.as_str() {
                        "settings" => Screen::Settings,
                        "states" => Screen::States,
                        "system" => Screen::System,
                        "video" => Screen::Video,
                        "audio" => Screen::Audio,
                        "link" => Screen::Link,
                        _ => Screen::BootModels,
                    };
                    if a == "boot_roms" {
                        match system::boot_catalog(Path::new(system::BOOT_ROOT)) {
                            Ok(files) => boot_files = files,
                            Err(e) => result = Err(e.to_string()),
                        }
                    }
                    selection = 0;
                }
                key if !scripted && BOOT_ACTIONS.contains(&key) => {
                    screen =
                        Screen::BootFiles(BOOT_ACTIONS.iter().position(|a| *a == key).unwrap());
                    selection = 0;
                }
                "link_host" | "link_port" if !scripted => {
                    if let Some(p) = &player {
                        p.pause(true);
                    }
                    screen = Screen::Link;
                    result = (|| {
                        let value = if let Some(value) = arguments["value"].as_str() {
                            value.to_owned()
                        } else if arguments.get("value").is_some() {
                            return Err("Host and port values must be strings".into());
                        } else {
                            use ctru::applets::swkbd::{Button, SoftwareKeyboard};
                            let mut keyboard = SoftwareKeyboard::default();
                            match keyboard
                                .launch(apt, gfx)
                                .map_err(|e| format!("Keyboard: {e:?}"))?
                            {
                                (text, Button::Right) => text,
                                _ => return Ok(()),
                            }
                        };
                        if a == "link_host" {
                            let ip: std::net::Ipv4Addr =
                                value.parse().map_err(|_| "Enter an IPv4 address")?;
                            settings.link_host = ip.to_string();
                        } else {
                            let port: u16 = value.parse().map_err(|_| "Port must be 1 to 65535")?;
                            if port == 0 {
                                return Err("Port must be 1 to 65535".into());
                            }
                            settings.link_port = port;
                        }
                        settings
                            .save(Path::new(preferences::ROOT))
                            .map_err(|e| e.to_string())
                    })();
                    last_view = None;
                }
                "link_connect" | "link_listen" | "link_disconnect" if !scripted => {
                    result = (|| {
                        if !online {
                            return Err("Wi-Fi unavailable".into());
                        }
                        let p = player.as_mut().ok_or("Load a game before connecting")?;
                        p.pause(true);
                        screen = Screen::Link;
                        if a == "link_disconnect" {
                            if let Some(link) = p.session.link.take() {
                                link.command(vibe_emu_link::LinkCommand::Disconnect);
                                drop(link);
                            }
                            drop(p.session.gb.mmu.serial.take_port());
                        } else {
                            let link = p
                                .session
                                .link
                                .get_or_insert_with(vibe_emu_link::driver::Driver::new);
                            link.status = if a == "link_listen" {
                                "Starting listener"
                            } else {
                                "Connecting"
                            }
                            .into();
                            link.command(if a == "link_listen" {
                                vibe_emu_link::LinkCommand::Listen {
                                    port: settings.link_port,
                                }
                            } else {
                                vibe_emu_link::LinkCommand::Connect {
                                    host: settings.link_host.clone(),
                                    port: settings.link_port,
                                }
                            });
                        }
                        if let Some(link) = &p.session.link {
                            link.command(vibe_emu_link::LinkCommand::NotifyPause);
                        }
                        Ok(())
                    })();
                }
                "install_boot" if !scripted && managed.is_some() => {
                    result = (|| {
                        let name = arguments["name"].as_str().ok_or("Boot filename missing")?;
                        let family = arguments["family"]
                            .as_u64()
                            .filter(|i| *i < 7)
                            .ok_or("Boot family missing")?
                            as usize;
                        let hex = arguments["hex"].as_str().ok_or("Boot data missing")?;
                        if !matches!(hex.len(), 512 | 4096 | 4608) || !hex.is_ascii() {
                            return Err("Boot data size invalid".into());
                        }
                        let data: Vec<u8> = hex
                            .as_bytes()
                            .as_chunks::<2>()
                            .0
                            .iter()
                            .map(|b| {
                                u8::from_str_radix(std::str::from_utf8(b).unwrap(), 16)
                                    .map_err(|_| "Boot data is not hex".to_owned())
                            })
                            .collect::<Result<_, _>>()?;
                        let digest = arguments["sha256"].as_str().ok_or("Boot digest missing")?;
                        system::install_boot(
                            Path::new(system::BOOT_ROOT),
                            name,
                            family,
                            &data,
                            digest,
                        )
                        .map_err(|e| e.to_string())?;
                        boot_files = system::boot_catalog(Path::new(system::BOOT_ROOT))
                            .map_err(|e| e.to_string())?;
                        Ok(())
                    })();
                }
                "boot_select" if !scripted && matches!(screen, Screen::BootFiles(_)) => {
                    let Screen::BootFiles(index) = screen else {
                        unreachable!()
                    };
                    let old = settings.clone();
                    if selection == 0 {
                        settings.system.boot_roms[index] = None;
                    } else if let Some(name) = boot_files.get(selection - 1) {
                        match system::read_boot(Path::new(system::BOOT_ROOT), name, index) {
                            Ok(_) => settings.system.boot_roms[index] = Some(name.clone()),
                            Err(e) => result = Err(e.to_string()),
                        }
                    } else {
                        result = Err("Choose a boot ROM first".into());
                    }
                    if result.is_ok() {
                        result = settings
                            .save(Path::new(preferences::ROOT))
                            .map_err(|e| e.to_string());
                    }
                    if result.is_err() {
                        settings = old;
                    } else {
                        screen = Screen::BootModels;
                        selection = index;
                    }
                }
                "scale" | "filter" | "sgb_border" | "volume" | "mute" | "mono" | "slot"
                | "hardware" | "dmg_revision" | "cgb_revision" | "agb_revision"
                    if !scripted =>
                {
                    if let Some(p) = &player {
                        p.pause(true);
                    }
                    screen = match a.as_str() {
                        "slot" => Screen::States,
                        "scale" | "filter" | "sgb_border" => Screen::Video,
                        "volume" | "mute" | "mono" => Screen::Audio,
                        _ => Screen::System,
                    };
                    let old = settings.clone();
                    match a.as_str() {
                        "filter" => settings.filter = settings.filter.cycle(backwards),
                        "sgb_border" => settings.sgb_border = !settings.sgb_border,
                        "hardware" => {
                            settings.system.hardware = settings.system.hardware.cycle(backwards)
                        }
                        "dmg_revision" => settings.system.cycle_dmg_revision(backwards),
                        "cgb_revision" => settings.system.cycle_cgb_revision(backwards),
                        "agb_revision" => {
                            settings.system.agb_original = !settings.system.agb_original
                        }
                        "scale" => {
                            settings.scale = if settings.scale == Scale::Native {
                                Scale::FullHeight
                            } else {
                                Scale::Native
                            }
                        }
                        "volume" => {
                            settings.volume = if backwards {
                                if settings.volume == 0 {
                                    100
                                } else {
                                    settings.volume.saturating_sub(10)
                                }
                            } else {
                                if settings.volume >= 100 {
                                    0
                                } else {
                                    settings.volume + 10
                                }
                            }
                        }
                        "mute" => settings.muted = !settings.muted,
                        "mono" => settings.mono = !settings.mono,
                        _ => {
                            settings.state_slot = if backwards {
                                (settings.state_slot + 9) % 10
                            } else {
                                (settings.state_slot + 1) % 10
                            }
                        }
                    }
                    result = settings
                        .save(Path::new(preferences::ROOT))
                        .map_err(|e| e.to_string());
                    if result.is_err() {
                        settings = old;
                    }
                }
                "library" if !scripted => {
                    if let Some(p) = &mut player {
                        p.pause(true);
                        result = p.battery();
                    }
                    if result.is_ok() {
                        screen = Screen::Library;
                        selection = 0;
                        match frontend::library(Path::new(frontend::ROM_ROOT)) {
                            Ok(e) => entries = e,
                            Err(e) => result = Err(e.to_string()),
                        }
                    }
                }
                "confirm" | "play" | "reset" if !scripted => {
                    let path = if a == "play" {
                        default_path.clone()
                    } else if a == "reset" {
                        player.as_ref().and_then(|p| p.path.clone())
                    } else if screen == Screen::Library {
                        entries.get(selection).map(|e| e.path.clone())
                    } else {
                        None
                    };
                    if let Some(path) = path {
                        if let Some(p) = &mut player {
                            p.pause(true);
                            result = p.battery();
                        }
                        if result.is_ok() {
                            match frontend::read_rom(&path) {
                                Ok(data) => {
                                    match Player::prepare(&data, Some(&path), None, &settings) {
                                        Ok(session) => {
                                            // Validate and build the new machine before dropping the current
                                            // one; a missing/invalid boot file must not destroy live progress.
                                            player.take();
                                            match Player::from_session(
                                                &data,
                                                Some(path),
                                                session,
                                                &settings,
                                            ) {
                                                Ok(p) => {
                                                    player = Some(p);
                                                    screen = Screen::Game;
                                                    generation += 1;
                                                    frozen = None;
                                                    completed = false;
                                                }
                                                Err(e) => result = Err(e),
                                            }
                                        }
                                        Err(e) => result = Err(e),
                                    }
                                }
                                Err(e) => result = Err(e.to_string()),
                            }
                        }
                    } else {
                        result = Err("Choose a ROM first".into());
                    }
                }
                "save_state" | "load_state" | "undo_load" | "save_battery" | "capture_file"
                    if !scripted =>
                {
                    if let Some(p) = &mut player {
                        p.pause(true);
                        if screen != Screen::States {
                            screen = Screen::Menu;
                        }
                        result = match a.as_str() {
                            "save_state" => p.save(),
                            "load_state" => p.load(),
                            "undo_load" => p.undo_load(),
                            "capture_file" => vibe_emu_3ds::capture::save(
                                Path::new(vibe_emu_3ds::capture::ROOT),
                                &p.rom_hash,
                                p.session.display_pixels(),
                            )
                            .map(|path| {
                                p.screenshot_path = Some(path.to_string_lossy().into_owned());
                            })
                            .map_err(|e| e.to_string()),
                            _ => p.battery(),
                        };
                    } else {
                        result = Err("No game loaded".into());
                    }
                }
                // Read only the selected save slot for harness backup/diagnosis.
                // Bounded chunks keep requests below the telemetry size limit.
                "state_chunk" if !scripted && managed.is_some() => {
                    result = (|| {
                        let p = player.as_mut().ok_or("No game loaded")?;
                        p.pause(true);
                        screen = Screen::Menu;
                        let bytes = p.store.load().map_err(|e| e.to_string())?;
                        let offset = arguments["offset"]
                            .as_u64()
                            .filter(|&n| n < bytes.len() as u64)
                            .ok_or("Invalid state offset")?
                            as usize;
                        let end = (offset + 131072).min(bytes.len());
                        use std::fmt::Write;
                        let mut hex = String::with_capacity((end - offset) * 2);
                        for byte in &bytes[offset..end] {
                            write!(hex, "{byte:02x}").unwrap();
                        }
                        state_chunk = Some(json!({"offset":offset,"length":bytes.len(),
                            "sha256":sha256(&bytes),"hex":hex}));
                        Ok(())
                    })();
                }
                "memory_probe" if !scripted && managed.is_some() => {
                    result = (|| {
                        let p = player.as_mut().ok_or("No game loaded")?;
                        let address = arguments["address"].as_u64().ok_or("Missing address")?;
                        let length = arguments["length"].as_u64().ok_or("Missing length")?;
                        memory_probe =
                            Some(frontend::memory_probe(&mut p.session.gb, address, length)?);
                        Ok(())
                    })();
                }
                "test_input" if !scripted && managed.is_some() => {
                    result = (|| {
                        let buttons = arguments["buttons"]
                            .as_u64()
                            .filter(|&n| n <= 255)
                            .ok_or("Invalid buttons")? as u8;
                        let frames = arguments["frames"]
                            .as_u64()
                            .filter(|&n| n > 0 && n <= 600)
                            .ok_or("Invalid frame count")?
                            as u16;
                        test_input = Some((buttons, frames));
                        Ok(())
                    })();
                }
                "screenshot" => capture = true,
                "return_launcher" => {
                    if let Some(p) = &mut player {
                        p.pause(true);
                        if !scripted {
                            result = p.battery();
                        }
                    }
                    if result.is_ok() {
                        if managed.is_some() {
                            result = device::return_to_launcher();
                        }
                        exit = result.is_ok();
                    }
                }
                _ => result = Err("Action unavailable in this mode".into()),
            }
            if result.is_ok()
                && let Some(p) = &mut player
            {
                result = p.configure(&settings);
            }
            action_result = match result {
                Ok(()) => {
                    error = None;
                    message = match a.as_str() {
                        "save_state" => "State saved and verified",
                        "load_state" => "State loaded - B to resume",
                        "undo_load" => "Previous position restored",
                        "capture_file" => "Screenshot saved to SD card",
                        "save_battery" => "Battery save written",
                        _ => "",
                    }
                    .into();
                    format!("{a}: ok")
                }
                Err(e) => {
                    if let Some(p) = &player {
                        p.pause(true);
                    }
                    screen = Screen::Menu;
                    error = Some(e.clone());
                    format!("{a}: {e}")
                }
            };
            updated = Instant::now() - Duration::from_secs(10);
        }
        if exit {
            break;
        }
        if screen == Screen::Game
            && error.is_none()
            && let Some(p) = &mut player
        {
            let buttons = if scripted {
                managed.unwrap().1.input[p.session.frame as usize]
            } else if let Some((buttons, left)) = test_input.as_mut() {
                let buttons = *buttons;
                if !p.session.frame_in_progress() {
                    *left -= 1;
                    if *left == 0 {
                        test_input = None;
                    }
                }
                buttons
            } else {
                held(hid)
            };
            let measured = p.session.frame >= p.session.warmup;
            p.last_buttons = buttons;
            let finished = p.session.step_with_audio(buttons, Some(&mut pcm));
            let present = finished && p.cadence.present(p.session.gb.model);
            if present {
                p.output_frame += 1;
            }
            let output = (|| {
                p.audio
                    .as_mut()
                    .ok_or("Audio unavailable")?
                    .write(&pcm, measured)?;
                if present {
                    p.presenter
                        .as_mut()
                        .ok_or("Display unavailable")?
                        .push(p.output_frame, p.session.display_pixels())?;
                }
                Ok::<_, String>(())
            })();
            if let Err(e) = output {
                p.pause(true);
                error = Some(e);
                screen = Screen::Menu;
            }
            if !finished {
                // Keep input, pause/exit and telemetry responsive during a
                // transport wait without spinning or advancing guest clocks.
                std::thread::sleep(Duration::from_millis(1));
            }
            if p.session.complete() {
                p.audio.as_ref().unwrap().begin_finish();
                if let Err(e) = p
                    .presenter
                    .as_ref()
                    .unwrap()
                    .finish(p.output_frame)
                    .and_then(|_| p.audio.as_ref().unwrap().finish())
                {
                    error = Some(e);
                }
                frozen = Some(p.session.report());
                completed = true;
                screen = Screen::Complete;
                capture = true;
                updated = Instant::now() - Duration::from_secs(10);
            }
        }
        let static_unchanged = matches!(screen, Screen::Game | Screen::Complete)
            && error.is_none()
            && network_error.is_empty()
            && last_view.as_ref().is_some_and(|v| {
                v.layout == Layout::Playing
                    && player
                        .as_ref()
                        .and_then(|p| p.session.gb.mmu.cart.as_ref())
                        .is_some_and(|c| c.title == v.subtitle)
            });
        if !static_unchanged {
            let view = make_view(
                screen,
                selection,
                &entries,
                &settings,
                player.as_ref(),
                &message,
                error.as_deref(),
                &network_error,
                &boot_files,
            );
            if view != last_view {
                let canvas = view
                    .as_ref()
                    .map_or_else(|| menu::Canvas::new(0), View::render);
                crate::console::bottom_graphics(gfx, &canvas);
                last_view = view;
                bottom_draws += 1;
            }
        }
        if updated.elapsed() >= Duration::from_secs(1)
            && !worker.as_ref().is_some_and(Worker::pending)
        {
            if let Some(w) = &mut worker {
                let report = player
                    .as_ref()
                    .map(|p| frozen.clone().unwrap_or_else(|| p.session.report()));
                let report = report
                    .map(|r| serde_json::to_value(r).unwrap())
                    .unwrap_or_else(|| json!({"workload":"play","phase":"library","frame":0}));
                let mut payload = json!({"build":env!("VIBE3DS_BUILD"),"run_id":format!("frontend-{boot}-{generation}"),"rom_sha256":release_rom_hash,"new_model":new_model,"speedup_requested":true,"launch_mode":if managed.is_some(){"managed_3dsx"}else{"standalone"},"paused":screen!=Screen::Game && !completed,"command_ack":command_ack,"report":report,"frontend":true,"screen":screen.id(),"bottom_mode":if last_view.is_none(){"blank"}else if error.is_some() || !network_error.is_empty(){"error"}else if last_view.as_ref().is_some_and(|v|v.layout==Layout::Playing){"hint"}else{"menu"},"bottom_draws":bottom_draws,"action_result":action_result,"playback_error":error,"paced":true,"library_count":entries.len()});
                payload["settings"] = serde_json::to_value(&settings).unwrap();
                payload["selection"] = selection.into();
                if let Some(chunk) = &state_chunk {
                    payload["state_chunk"] = chunk.clone();
                }
                if let Some(probe) = &memory_probe {
                    payload["memory_probe"] = probe.clone();
                }
                if capture {
                    use std::fmt::Write;
                    let canvas = last_view
                        .as_ref()
                        .map_or_else(|| menu::Canvas::new(0), View::render);
                    let mut rgb = String::with_capacity(320 * 240 * 6);
                    for p in canvas.pixels {
                        write!(rgb, "{:06x}", p & 0xffffff).unwrap();
                    }
                    payload["bottom_rgb_hex"] = rgb.into();
                }
                if let Some(p) = &player {
                    payload["link"] = p.session.link.as_ref().map(|l| json!({"status":l.status,"connected":l.connected(),"remote_paused":l.remote_paused()})).into();
                    if p.session.gb.mmu.cart.as_ref().is_some_and(|c| {
                        c.title.starts_with("VIBE LINK") || c.title.starts_with("VIBE TEST")
                    }) {
                        payload["link_probe"] = json!(p.session.gb.mmu.wram[0][..33]);
                    }
                    payload["serial_sb"] = p.session.gb.mmu.serial.read(0xff01).into();
                    payload["serial_sc"] = p.session.gb.mmu.serial.read(0xff02).into();
                    if capture {
                        payload["submitted_bgr_sha256"] = p
                            .presenter
                            .as_ref()
                            .and_then(Presenter::submitted_hash)
                            .into();
                    }
                    payload["model"] = format!("{:?}", p.session.gb.model).into();
                    payload["clock_hz"] = p.session.gb.model.clock_hz().into();
                    payload["boot_mapped"] = p.session.gb.mmu.boot_mapped.into();
                    payload["boot_sha256"] =
                        p.session.gb.mmu.boot_rom.as_deref().map(sha256).into();
                    let (width, height) =
                        vibe_emu_3ds::video::source_dimensions(p.session.display_pixels());
                    payload["frame_width"] = width.into();
                    payload["frame_height"] = height.into();
                    payload["undo_available"] = p.undo.is_some().into();
                    payload["screenshot_path"] = p.screenshot_path.clone().into();
                    payload["active_rom_sha256"] = p.rom_hash.clone().into();
                    payload["game_buttons"] = p.last_buttons.into();
                    payload["machine_cycles"] = p.session.gb.cpu.cycles.into();
                    payload["state_sha256"] = p.state_hash.clone().into();
                    payload["battery_ram_sha256"] = p.battery_hash.clone().into();
                    payload["audio_playback"] = p
                        .audio
                        .as_ref()
                        .map_or(serde_json::Value::Null, Audio::stats);
                    if let Some(v) = &p.presenter {
                        payload["presentation_frames"] = v.measured.into();
                        payload["presentation_ms_total"] = v.draw_ms.into();
                        for (k, v) in v.stats().as_object().unwrap() {
                            payload[k] = v.clone();
                        }
                    }
                    if capture {
                        use std::fmt::Write;
                        let mut rgb = String::with_capacity(160 * 144 * 6);
                        for p in p.session.display_pixels() {
                            write!(rgb, "{:06x}", p & 0xffffff).unwrap();
                        }
                        payload["frame_rgb_hex"] = rgb.into();
                    }
                }
                if let Some((t, b)) = managed {
                    payload["deployment_id"] = t.deployment_id.into();
                    payload["config_sha256"] = t.release.config.sha256.clone().into();
                    payload["input_sha256"] = t.release.input.sha256.clone().into();
                    payload["executable_sha256"] = t.release.executable.sha256.clone().into();
                    payload["run_config"] = serde_json::to_value(&b.config).unwrap();
                }
                if w.submit(payload) {
                    capture_pending = capture;
                    capture = false;
                }
            }
            updated = Instant::now();
        }
        if screen != Screen::Game {
            gfx.wait_for_vblank();
        }
    }
    if let Some(p) = &mut player
        && !exit
        && !scripted
        && let Err(e) = p.battery()
    {
        bottom_text(&format!("Save failed: {e}"));
        while apt.main_loop() {
            hid.scan_input();
            if hid.keys_down().contains(KeyPad::A) && p.battery().is_ok() {
                break;
            }
            gfx.wait_for_vblank();
        }
    }
}
