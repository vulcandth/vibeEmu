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
            self.reset_frame_rate(Instant::now());
            let _ = self.emu_tx.send(EmuCommand::SuspendForFocus(suspend));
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
            || ctx.input(|i| i.modifiers.command || i.modifiers.alt || i.modifiers.ctrl)
            || self.show_options
            || self.show_game_menu
            || self.states.open
            || self.states.pending.is_some()
            || (!focused && !self.ui_config.preferences.background_controllers)
        {
            self.release_gameplay_input();
            return;
        }

        let mut new_state = 0xFFu8;
        let mut new_fast_forward = false;

        ctx.input(|i| {
            if !focused {
                return;
            }
            new_state = self.keybinds.joypad_state(i);
            new_fast_forward = self
                .keybinds
                .key(RebindTarget::FastForward)
                .is_some_and(|key| i.key_down(key));
        });

        #[cfg(not(target_os = "android"))]
        if let Some(gamepad) = &mut self.gamepad {
            let (pad_states, pad_ff) = gamepad.sample(self.console.multiplayer);
            new_state &= pad_states[0];
            let extra = [pad_states[1], pad_states[2], pad_states[3]]
                .map(|state| !vibe_emu_frontend::neutralize_opposites(!state));
            if extra != self.sgb_joypad_states {
                self.sgb_joypad_states = extra;
                let _ = self.emu_tx.send(EmuCommand::UpdateSgbInput(extra));
            }
            new_fast_forward |= pad_ff;
        }

        new_state = !vibe_emu_frontend::neutralize_opposites(!new_state);
        if new_state != self.joypad_state {
            self.joypad_state = new_state;
            let _ = self.emu_tx.send(EmuCommand::UpdateInput {
                state: new_state,
                at: Instant::now(),
            });
        }

        if new_fast_forward != self.fast_forward {
            self.fast_forward = new_fast_forward;
            self.apply_speed();
        }
    }
}
