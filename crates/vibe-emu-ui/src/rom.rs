//! ROM changes are two-phase. Pause and flush on the emulation thread at
//! a frame boundary, then read the new cartridge on a large-stack loader.
//! All paths, including an OS close request, leave the old machine in place
//! if the save fails.
use super::*;
use std::path::Path;

/// Keep command-line paths usable when the next session starts in a
/// different working directory. Preserve symlinks and avoid Windows' UNC
/// prefix from canonicalization, which would also change the displayed path.
pub(super) fn absolute_path(path: PathBuf) -> PathBuf {
    std::path::absolute(&path).unwrap_or(path)
}

#[derive(Debug)]
pub(super) enum Change {
    Open(PathBuf),
    Import(PathBuf),
    Close,
    Quit,
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub(super) enum Quit {
    #[default]
    Idle,
    Requested,
    Ready,
}

pub(super) struct Loaded {
    machine: Box<GameBoy>,
    path: PathBuf,
    config: LoadConfig,
    battery: Option<battery::Session>,
    cheats: cheats::Panel,
}

pub(super) enum Pending {
    Saving(Change, mpsc::Receiver<Result<(), String>>),
    Opening(mpsc::Receiver<Result<Loaded, Problem>>),
}

impl Pending {
    pub fn status(&self) -> &'static str {
        match self {
            Self::Saving(..) => "Saving…",
            Self::Opening(..) => "Loading…",
        }
    }
}

/// Startup, File/Open, drag and drop and model reloads use the same errors.
pub(super) fn read_machine(
    path: Option<&Path>,
    config: &LoadConfig,
) -> Result<(Box<GameBoy>, Option<battery::Session>), Problem> {
    let (cartridge, battery) = match path {
        Some(path) => {
            let (cart, battery) = battery::Session::load(path)
                .map_err(|e| Problem::Rom(format!("{}\n{e}", path.display())))?;
            (Some(cart), battery)
        }
        None => (None, None),
    };
    Ok((
        create_machine(cartridge, config).map_err(Problem::System)?,
        battery,
    ))
}

impl VibeEmuApp {
    pub(super) fn restore_live_input(&self, gb: &mut GameBoy) {
        for (port, state) in std::iter::once(self.joypad_state)
            .chain(self.sgb_joypad_states)
            .enumerate()
        {
            vibe_emu_frontend::input::restore_buttons(
                gb,
                Player::from_index(port).unwrap(),
                Buttons::from_active_low(state),
            );
        }
    }

    /// Only successful loads should update history or replace debugger symbols.
    pub(super) fn remember_rom(&mut self, path: PathBuf) {
        let recent = &mut self.ui_config.recent_roms;
        if recent.first() != Some(&path) {
            recent.retain(|p| p != &path);
            recent.insert(0, path.clone());
            recent.truncate(MAX_RECENT_ROMS);
            self.save_ui_config();
        }
        self.debugger_state.load_symbols_for_rom_path(Some(&path));
        self.current_rom_path = Some(path);
    }

    pub(super) fn begin_rom_change(&mut self, change: Change) {
        if self.loading.is_some() || self.states.pending.is_some() || self.quit == Quit::Ready {
            return;
        }
        self.value_editor = None;
        self.show_game_menu = false;
        self.pending_rom_load = None;
        self.release_gameplay_input();
        self.pause();
        if self.current_rom_path.is_none()
            && let Change::Open(path) = change
        {
            self.start_loader(path);
            return;
        }
        // Ordered with SetPaused. No CPU, DMA or pending debugger command can
        // alter SRAM between this acknowledgement and re-reading the file.
        let (tx, rx) = mpsc::channel();
        let import = if let Change::Import(path) = &change {
            Some(path.clone())
        } else {
            None
        };
        if matches!(self.problem, Some(Problem::Battery { .. })) {
            self.problem = None;
        }
        let _ = self.emu_tx.send(EmuCommand::FlushBattery(battery::Work {
            session: self.battery.session.clone(),
            import,
            reply: tx,
        }));
        self.loading = Some(Pending::Saving(change, rx));
    }

    fn start_loader(&mut self, path: PathBuf) {
        let path = absolute_path(path);
        let config = self.load_config();
        let (tx, rx) = mpsc::channel();
        match thread::Builder::new()
            .name("rom-loader".into())
            .stack_size(ROM_LOADER_STACK_SIZE)
            .spawn(move || {
                let result =
                    read_machine(Some(&path), &config).map(|(mut machine, battery)| Loaded {
                        cheats: cheats::Panel::load(&mut machine),
                        machine,
                        battery,
                        path,
                        config,
                    });
                let _ = tx.send(result);
            }) {
            Ok(_) => self.loading = Some(Pending::Opening(rx)),
            Err(e) => self.problem = Some(Problem::Rom(e.to_string())),
        }
    }

    pub(super) fn handle_close_request(&mut self, ctx: &egui::Context) {
        if self.quit == Quit::Ready {
            return;
        }
        if ctx.input(|i| i.viewport().close_requested()) {
            if self.current_rom_path.is_none() && self.loading.is_none() {
                self.quit = Quit::Ready;
                return;
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            if !matches!(self.loading, Some(Pending::Saving(Change::Quit, _))) {
                self.quit = Quit::Requested;
            }
        }
        if self.quit == Quit::Requested && self.loading.is_none() && self.states.pending.is_none() {
            self.quit = Quit::Idle;
            self.begin_rom_change(Change::Quit);
        }
    }

    pub(super) fn confirm_quit(&mut self, ctx: &egui::Context) {
        self.quit = Quit::Ready;
        ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Close);
    }

    pub(super) fn poll_rom_change(&mut self, ctx: &egui::Context) {
        use mpsc::TryRecvError::{Disconnected, Empty};
        match self.loading.take() {
            Some(Pending::Saving(change, rx)) => {
                let result = match rx.try_recv() {
                    Ok(result) => result,
                    Err(Empty) => {
                        self.loading = Some(Pending::Saving(change, rx));
                        return;
                    }
                    Err(Disconnected) => {
                        Err("The emulation thread stopped unexpectedly.".to_owned())
                    }
                };
                if let Err(detail) = result {
                    let quitting = matches!(change, Change::Quit) || self.quit == Quit::Requested;
                    self.quit = Quit::Idle;
                    if matches!(change, Change::Import(_)) {
                        self.problem = Some(Problem::SaveFile(detail));
                    } else {
                        let detail = self.battery.write_error(detail);
                        self.battery.failure = Some(detail.clone());
                        self.problem = Some(Problem::Battery {
                            detail,
                            change: if quitting { Change::Quit } else { change },
                        });
                    }
                    return;
                }
                self.battery.flushed();
                self.complete_change(change, ctx);
            }
            Some(Pending::Opening(rx)) => match rx.try_recv() {
                Err(Empty) => self.loading = Some(Pending::Opening(rx)),
                Err(Disconnected) => {
                    self.problem = Some(Problem::Rom("The ROM loader stopped unexpectedly.".into()))
                }
                Ok(Err(problem)) => self.problem = Some(problem),
                Ok(Ok(loaded)) => self.install_rom(loaded),
            },
            None => {}
        }
    }

    pub(super) fn complete_change(&mut self, change: Change, ctx: &egui::Context) {
        match change {
            Change::Open(path) => self.start_loader(path),
            Change::Close => self.close_rom(),
            Change::Quit => self.confirm_quit(ctx),
            Change::Import(_) => {
                self.dispatch_action(ctx, Action::Reset);
                self.start_run(Default::default(), execution::RunMode::Continue);
            }
        }
    }

    fn close_rom(&mut self) {
        self.battery = battery::Panel::new(None);
        crash_report::set_rom(None);
        self.disconnect_serial_peripheral();
        self.current_rom_path = None;
        self.cheats = Default::default();
        self.playback.stop();
        // Release the old cartridge and save path even when the player stays open.
        if let Ok(mut gb) = self.gb.lock() {
            self.achievements.detach(&self.emu_tx);
            **gb = GameBoy::default();
        }
        self.screen = Default::default();
        self.debugger_state.load_symbols_for_rom_path(None);
        self.clear_session();
    }

    fn clear_session(&mut self) {
        self.frames.discard();
        self.memory = Default::default();
        self.states = Default::default();
        self.last_screenshot = None;
        self.sound = Default::default();
        self.clear_debug_history();
        self.reset_frame_rate(Instant::now());
    }

    fn install_rom(&mut self, loaded: Loaded) {
        let Loaded {
            mut machine,
            battery,
            cheats,
            config,
            path,
        } = loaded;
        if let Some(palette) = self.ui_config.dmg_palette {
            machine.set_dmg_palette(palette);
        }
        {
            let Ok(mut gb) = self.gb.lock() else {
                self.problem = Some(Problem::Rom(
                    "The emulation thread stopped unexpectedly.".into(),
                ));
                return;
            };
            crash_report::set_rom(Some(&path));
            crash_report::record(&mut machine, "ROM loaded");
            // A network session belongs to one game. Keep the Mobile Adapter
            // across a model change, but never forward a pending network byte.
            self.link
                .disconnect(&mut gb, &mut self.link_clock.lock().unwrap());
            machine.replace_link(gb.take_link());
            if RA_RULES.allows(Action::Develop) {
                machine.set_watchpoints(self.watchpoints.points());
            }
            self.ui_config.exceptions.install(&mut machine);
            self.console = Console::from_machine(&machine);
            // Drop the old achievement mailbox under the machine lock.
            // Even an in-flight sign-in can no longer see the new cartridge.
            self.achievements.detach(&self.emu_tx);
            *gb = machine;
            self.playback.attach();
            self.restore_live_input(&mut gb);
            self.screen.refresh(&gb);
        }
        self.clear_session();
        // Keep a roll within one game. Closing the previous cartridge also
        // releases the Mobile Adapter, so restore it on the next open.
        if self.mobile_adapter.is_none() {
            self.activate_serial_peripheral();
        }
        self.battery = battery::Panel::new(battery);
        self.cheats = cheats;
        self.active_load_config = config;
        self.remember_rom(path);
        self.debugger_state.resume();
        self.paused = false;
        self.update_suspension();
        self.apply_speed();
        let _ = self.emu_tx.send(EmuCommand::SetPaused(false));
    }
}
