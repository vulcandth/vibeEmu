//! Route egui's per-window keys to commands, the game and its controllers.
//! egui-winit reports physical left/right shifts and suppresses synthetic
//! presses on focus changes before these events reach the active window.
use super::*;

impl VibeEmuApp {
    pub(super) fn update_focus_pause(&mut self, ctx: &egui::Context) {
        let suspend =
            self.ui_config.preferences.pause_on_focus_loss && !desktop::window::app_focused(ctx);
        if self.focus_paused != suspend {
            self.focus_paused = suspend;
            self.update_link_pause();
            self.reset_frame_rate(Instant::now());
            self.update_suspension();
        }
    }

    pub(super) fn handle_input(&mut self, ctx: &egui::Context) {
        self.update_focus_pause(ctx);
        // An immediate viewport is drawn later in the same pass. Let the
        // focused preview sample its own keys and controllers exactly once.
        let game = develop_layout::Panel::Game;
        if self.develop_layout.is_detached(game)
            && !ctx.input(|i| i.focused)
            && desktop::window::active(ctx) == develop::panel_viewport(game)
        {
            return;
        }
        self.handle_player_input(ctx);
    }

    pub(super) fn handle_player_input(&mut self, ctx: &egui::Context) {
        if self.loading.is_some() || self.quit != rom::Quit::Idle || self.commands_blocked() {
            self.release_gameplay_input();
            return;
        }
        let focused = ctx.input(|i| i.focused);
        if focused && !egui::Popup::is_any_open(ctx) {
            if ctx.viewport_id() == egui::ViewportId::ROOT
                && (!ctx.egui_wants_keyboard_input() || self.show_game_menu)
                && shortcuts::consume(ctx, egui::Modifiers::NONE, egui::Key::Escape)
            {
                // Escape backs out of the innermost layer first. Older
                // profiles bound it to Quit, even by default.
                if self.show_game_menu {
                    self.dispatch_action(ctx, Action::ToggleMenu);
                } else if self.ui_config.window_size.is_fullscreen() {
                    self.dispatch_action(ctx, Action::ToggleFullscreen);
                } else if ctx.input(|i| i.viewport().fullscreen != Some(true)) {
                    // A second key event can precede the compositor's
                    // acknowledgement of the windowed size.
                    let action = if self.picture_only || !self.keybinds.escape_quits() {
                        Action::ToggleMenu
                    } else {
                        Action::Quit
                    };
                    self.dispatch_action(ctx, action);
                }
            }
            self.handle_shortcuts(ctx);
        }
        if ctx.egui_wants_keyboard_input()
            || egui::Popup::is_any_open(ctx)
            || ctx.input(|i| shortcuts::command_modified(i.modifiers))
            || self.show_options
            || self.show_game_menu
            || self.states.open
            || self.states.pending.is_some()
            || (!focused && !self.ui_config.preferences.background_controllers)
        {
            self.release_gameplay_input();
            return;
        }

        #[cfg(not(target_os = "android"))]
        let (pads, pad_ff) = if let Some(gamepad) = &mut self.gamepad {
            let rumble = self.ui_config.cartridge_rumble && !self.paused && !self.focus_paused;
            let sample =
                gamepad.sample(self.console.multiplayer, &self.ui_config.controller, rumble);
            // Unlike keyboard events, gilrs events don't wake a paused window.
            // Keep sampling only when a connected pad can affect an inspector.
            if (self.paused || self.focus_paused)
                && gamepad.connected()
                && self.debug_menu_visible()
            {
                ctx.request_repaint_after_for(INPUT_POLL_INTERVAL, egui::ViewportId::ROOT);
            }
            sample
        } else {
            ([0xff; 4], false)
        };
        #[cfg(target_os = "android")]
        let (pads, pad_ff) = ([0xff; 4], false);
        if !focused {
            self.set_gameplay_input(0xff, pads, pad_ff);
            return;
        }
        ctx.input(|input| {
            let fast_forward = pad_ff
                || self
                    .keybinds
                    .key(RebindTarget::FastForward)
                    .is_some_and(|key| input.key_down(key));
            // Preserve the actual event order without inventing a duration
            // for a tap. A controller can keep a released key's button down.
            for event in &input.events {
                let next = self.keybinds.joypad_event(self.keyboard_state, event);
                if next != self.keyboard_state {
                    self.set_gameplay_input(next, pads, fast_forward);
                }
            }
            // Reconcile held keys after focus changes or consumed shortcuts.
            self.set_gameplay_input(self.keybinds.joypad_state(input), pads, fast_forward);
        });
    }

    pub(super) fn release_gameplay_input(&mut self) {
        #[cfg(not(target_os = "android"))]
        if let Some(pad) = &mut self.gamepad {
            pad.stop_rumble();
        }
        self.set_gameplay_input(0xff, [0xff; 4], false);
    }

    /// Play, the detached preview and focus changes share active-low edge detection.
    pub(super) fn set_gameplay_input(
        &mut self,
        keyboard: u8,
        mut pads: [u8; 4],
        fast_forward: bool,
    ) {
        self.keyboard_state = keyboard;
        pads[0] &= keyboard;
        let [state, extra @ ..] = pads.map(|v| !vibe_emu_frontend::neutralize_opposites(!v));
        if extra != self.sgb_joypad_states {
            self.sgb_joypad_states = extra;
            let _ = self.emu_tx.send(EmuCommand::UpdateSgbInput(extra));
        }
        if state != self.joypad_state {
            self.joypad_state = state;
            let _ = self.emu_tx.send(EmuCommand::UpdateInput {
                state,
                at: Instant::now(),
            });
        }

        if fast_forward != self.fast_forward {
            self.fast_forward = fast_forward;
            self.apply_speed();
        }
    }
}
