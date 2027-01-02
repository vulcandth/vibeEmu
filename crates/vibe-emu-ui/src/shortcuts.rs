//! One shortcut table for input, menu hints and the controls reference.
use super::*;
use egui::{Key, KeyboardShortcut, Modifiers};

pub const DEBUG_COMMANDS: &[(Action, &str)] = &[
    (Action::TogglePause, "Run / Pause"),
    (Action::RunNoBreak, "Run Ignoring Breaks"),
    (Action::StepInto, "Step Into"),
    (Action::StepOver, "Step Over"),
    (Action::StepOut, "Step Out"),
    (Action::StepFrame, "Next Frame"),
    (Action::RunToCursor, "Run to Cursor"),
    (Action::RunToCursorNoBreak, "Run to Cursor Ignoring Breaks"),
    (Action::JumpToCursor, "Jump to Cursor"),
    (Action::CallCursor, "Call Cursor"),
    (Action::JumpStack, "Jump to Stack Return Address"),
    (Action::ToggleBreakpoint, "Toggle Breakpoint"),
    (Action::EditBreakpoint, "Breakpoint Condition…"),
    (Action::GoToAddress, "Go to Address or Symbol…"),
    (Action::FindMemory, "Find in Memory…"),
    (Action::ReloadSymbols, "Reload Symbols"),
];

/// Shared by the Debug menu, disassembly context menu and keyboard reference.
pub fn debug_label(action: Action) -> &'static str {
    DEBUG_COMMANDS
        .iter()
        .find(|(key, _)| *key == action)
        .expect("debug action missing a label")
        .1
}

type Bindings = Vec<(Action, KeyboardShortcut)>;

/// The menu bar, key capture and gameplay all consult the same immutable set.
pub fn defaults(mac: bool) -> &'static [(Action, KeyboardShortcut)] {
    use std::sync::LazyLock;
    static MAC: LazyLock<Bindings> = LazyLock::new(|| bindings(true));
    static OTHER: LazyLock<Bindings> = LazyLock::new(|| bindings(false));
    if mac { &MAC } else { &OTHER }
}

fn bindings(mac: bool) -> Bindings {
    let command = Modifiers::COMMAND;
    let shift_command = command | Modifiers::SHIFT;
    let mut bindings = vec![
        (
            Action::QuickSave,
            KeyboardShortcut::new(Modifiers::NONE, Key::F5),
        ),
        (
            Action::QuickLoad,
            KeyboardShortcut::new(Modifiers::SHIFT, Key::F5),
        ),
        (Action::UndoLoad, KeyboardShortcut::new(command, Key::F5)),
        (Action::OpenRom, KeyboardShortcut::new(command, Key::O)),
        (
            Action::ReloadRom,
            KeyboardShortcut::new(shift_command, Key::R),
        ),
        (Action::CloseRom, KeyboardShortcut::new(command, Key::W)),
        (Action::Reset, KeyboardShortcut::new(command, Key::R)),
        (Action::Cheats, KeyboardShortcut::new(command, Key::K)),
        (
            Action::ToggleMute,
            KeyboardShortcut::new(if mac { shift_command } else { command }, Key::M),
        ),
        (Action::Settings, KeyboardShortcut::new(command, Key::Comma)),
        (
            Action::Help,
            if mac {
                KeyboardShortcut::new(shift_command, Key::Slash)
            } else {
                KeyboardShortcut::new(Modifiers::NONE, Key::F1)
            },
        ),
        (Action::Quit, KeyboardShortcut::new(command, Key::Q)),
        // Layouts differ on whether Shift is required and whether the
        // platform reports '+' or '='. Advertise just the primary binding.
        (
            Action::IncreaseScale,
            KeyboardShortcut::new(command, Key::Plus),
        ),
        (
            Action::IncreaseScale,
            KeyboardShortcut::new(command, Key::Equals),
        ),
        (
            Action::IncreaseScale,
            KeyboardShortcut::new(shift_command, Key::Plus),
        ),
        (
            Action::IncreaseScale,
            KeyboardShortcut::new(shift_command, Key::Equals),
        ),
        (
            Action::DecreaseScale,
            KeyboardShortcut::new(command, Key::Minus),
        ),
        (Action::Play, KeyboardShortcut::new(command, Key::Num1)),
        (Action::Develop, KeyboardShortcut::new(command, Key::Num2)),
        (
            Action::PictureOnly,
            KeyboardShortcut::new(command, Key::Num3),
        ),
        (
            Action::TogglePause,
            if mac {
                KeyboardShortcut::new(command, Key::P)
            } else {
                KeyboardShortcut::new(Modifiers::NONE, Key::F9)
            },
        ),
        (
            Action::RunNoBreak,
            KeyboardShortcut::new(Modifiers::SHIFT, Key::F9),
        ),
        (
            Action::StepInto,
            KeyboardShortcut::new(Modifiers::NONE, Key::F7),
        ),
        (
            Action::StepOver,
            KeyboardShortcut::new(Modifiers::NONE, Key::F3),
        ),
        (
            Action::StepOut,
            KeyboardShortcut::new(Modifiers::NONE, Key::F8),
        ),
        (
            Action::StepFrame,
            KeyboardShortcut::new(Modifiers::SHIFT, Key::F7),
        ),
        (
            Action::RunToCursor,
            KeyboardShortcut::new(Modifiers::NONE, Key::F4),
        ),
        (
            Action::RunToCursorNoBreak,
            KeyboardShortcut::new(Modifiers::SHIFT, Key::F4),
        ),
        (
            Action::JumpToCursor,
            KeyboardShortcut::new(Modifiers::NONE, Key::F6),
        ),
        (
            Action::CallCursor,
            KeyboardShortcut::new(Modifiers::SHIFT, Key::F6),
        ),
        (Action::GoToAddress, KeyboardShortcut::new(command, Key::G)),
        (Action::FindMemory, KeyboardShortcut::new(command, Key::F)),
        (Action::JumpStack, KeyboardShortcut::new(command, Key::F8)),
        (
            Action::ToggleBreakpoint,
            KeyboardShortcut::new(Modifiers::NONE, Key::F2),
        ),
        (
            Action::EditBreakpoint,
            KeyboardShortcut::new(Modifiers::SHIFT, Key::F2),
        ),
        (
            Action::ReloadSymbols,
            KeyboardShortcut::new(shift_command, Key::L),
        ),
    ];
    if !mac {
        bindings.push((Action::About, KeyboardShortcut::new(command, Key::Slash)));
    }
    bindings.push((
        Action::ToggleFullscreen,
        if mac {
            KeyboardShortcut::new(command | Modifiers::CTRL, Key::F)
        } else {
            KeyboardShortcut::new(Modifiers::NONE, Key::F11)
        },
    ));
    bindings
}

/// A gameplay binding is a single key. Modified application shortcuts
/// such as Ctrl+O leave the plain letter available for the game.
pub(super) fn reserved(key: Key, mac: bool) -> bool {
    matches!(
        key,
        Key::ControlLeft
            | Key::ControlRight
            | Key::AltLeft
            | Key::AltRight
            | Key::SuperLeft
            | Key::SuperRight
    ) || (!mac && key == Key::F10)
        || defaults(mac)
            .iter()
            .any(|(_, chord)| chord.modifiers == Modifiers::NONE && chord.logical_key == key)
}

/// AppKit uses literal characters for key equivalents and the Unicode
/// function-key range starting at NSF1FunctionKey (U+F704).
#[cfg(any(target_os = "macos", test))]
pub(super) fn appkit_key(key: Key) -> Option<char> {
    match key {
        Key::Plus => return Some('+'),
        Key::Minus => return Some('-'),
        Key::Equals => return Some('='),
        Key::Comma => return Some(','),
        Key::Slash => return Some('/'),
        _ => {}
    }
    let name = key.name();
    if name.len() == 1 {
        return name.chars().next().map(|c| c.to_ascii_lowercase());
    }
    let function = name.strip_prefix('F')?.parse::<u32>().ok()?;
    if (1..=35).contains(&function) {
        char::from_u32(0xf703 + function)
    } else {
        None
    }
}

/// A held key may step through a routine. Repeating commands that toggle
/// a setting or replace a saved state would make the result unpredictable.
pub(super) fn repeats(action: Action) -> bool {
    matches!(
        action,
        Action::StepInto | Action::StepOver | Action::StepOut | Action::StepFrame
    )
}

pub(super) fn consume(ctx: &egui::Context, modifiers: Modifiers, key: Key) -> bool {
    let repeat = matches!(
        key,
        Key::ArrowUp
            | Key::ArrowDown
            | Key::ArrowLeft
            | Key::ArrowRight
            | Key::PageUp
            | Key::PageDown
            | Key::F3
    );
    ctx.input_mut(|i| consume_exact(i, &KeyboardShortcut::new(modifiers, key), repeat))
}

fn consume_exact(input: &mut egui::InputState, shortcut: &KeyboardShortcut, repeat: bool) -> bool {
    // egui's consume_shortcut deliberately ignores extra Shift/Alt modifiers.
    // F9 and Shift+F9 are different commands. On macOS Control is a
    // distinct physical modifier even with Command held (⌘F vs ⌃⌘F).
    // On Windows/Linux egui reports Control as both ctrl and command.
    let mut consumed = false;
    input.events.retain(|event| {
        let matches = matches!(event,
            egui::Event::Key { key, pressed: true, modifiers, .. }
            if *key == shortcut.logical_key
                && (!modifiers.mac_cmd || modifiers.ctrl == shortcut.modifiers.ctrl)
                && modifiers.matches_exact(shortcut.modifiers));
        consumed |= matches && (repeat || !matches!(event, egui::Event::Key { repeat: true, .. }));
        !matches
    });
    consumed
}

pub(super) fn command_modified(m: Modifiers) -> bool {
    m.command || m.ctrl || m.alt || m.mac_cmd
}

/// A key press belongs to one window even if the backend embeds several
/// inspectors in a single input pass. Resolve shared profile bindings before
/// consuming the event. Held joypad buttons use keys_down independently.
fn consume_bindings<const N: usize>(
    input: &mut egui::InputState,
    keys: [Option<Key>; N],
) -> [bool; N] {
    let mut pressed = [false; N];
    if command_modified(input.modifiers) {
        return pressed;
    }
    input.events.retain(|event| {
        let egui::Event::Key {
            key,
            pressed: true,
            repeat,
            modifiers,
            ..
        } = event
        else {
            return true;
        };
        if command_modified(*modifiers) {
            return true;
        }
        let matches = keys.map(|binding| binding == Some(*key));
        if !repeat {
            for (hit, matched) in pressed.iter_mut().zip(matches) {
                *hit |= matched;
            }
        }
        !matches.contains(&true)
    });
    pressed
}

pub(super) fn editing_text(ctx: &egui::Context) -> bool {
    // The event cursor and dock tabs also accept keyboard focus.
    // Navigation must not swallow the debugger's function keys.
    ctx.memory(|m| m.focused())
        .is_some_and(|id| egui::TextEdit::load_state(ctx, id).is_some())
}

pub(super) fn while_editing(action: Action, shortcut: &KeyboardShortcut) -> bool {
    // The debugger must stay stopped while its address or value is being
    // edited, including when AppKit owns Command-P.
    shortcut.modifiers.command
        && !matches!(
            action,
            Action::TogglePause | Action::IncreaseScale | Action::DecreaseScale
        )
        && !action.is_debugger()
}

impl VibeEmuApp {
    pub(super) fn shortcut_text(&self, ctx: &egui::Context, action: Action) -> String {
        let mac = ctx.os() == egui::os::OperatingSystem::Mac;
        match action {
            Action::IncreaseScale => return if mac { "⌘+" } else { "Ctrl++" }.to_owned(),
            Action::DecreaseScale => return if mac { "⌘−" } else { "Ctrl+−" }.to_owned(),
            _ => {}
        }
        if action == Action::About && !mac {
            return "Ctrl+/".to_owned();
        }
        if action == Action::Settings {
            return if mac { "⌘," } else { "Ctrl+," }.to_owned();
        }
        if action == Action::Screenshot {
            return self
                .keybinds
                .key(RebindTarget::Screenshot)
                .map_or_else(String::new, |key| keybinds::caption(key).into());
        }
        defaults(mac)
            .iter()
            .find(|(a, _)| *a == action)
            .map_or_else(String::new, |(_, shortcut)| ctx.format_shortcut(shortcut))
    }

    pub(super) fn action_enabled(&self, action: Action) -> bool {
        if !RA_RULES.allows(action) {
            return false;
        }
        if self.states.pending.is_some() && (action.requires_game() || action == Action::OpenRom) {
            return false;
        }
        if !action.available(self.current_rom_path.is_some(), self.loading.is_some()) {
            return false;
        }
        if self.serial_in_use()
            && matches!(
                action,
                Action::QuickSave | Action::QuickLoad | Action::UndoLoad
            )
        {
            return false;
        }
        if matches!(action, Action::IncreaseScale | Action::DecreaseScale) {
            return self
                .ui_config
                .adjacent_scale(action == Action::IncreaseScale)
                .is_some();
        }
        if action == Action::PictureOnly {
            return self.ui_config.preferences.workspace == Workspace::Play
                && !self.ui_config.window_size.is_fullscreen();
        }
        if !action.is_debugger() {
            return true;
        }
        if !self.debug_menu_visible() {
            return false;
        }
        // Single-step advances the CPU synchronously on this thread.
        if self.link.status().peer_paused() && matches!(action, Action::StepInto | Action::StepOver)
        {
            return false;
        }
        if !self.paused
            && !matches!(
                action,
                Action::ReloadSymbols | Action::GoToAddress | Action::FindMemory
            )
        {
            return false;
        }
        // Run to Cursor waits for the bank. Jump and Call would instead
        // execute unrelated code at the same address in the active bank.
        if matches!(action, Action::JumpToCursor | Action::CallCursor) {
            return self.debugger_state.cursor().is_some_and(|point| {
                self.debugger_snapshot
                    .as_ref()
                    .is_some_and(|s| point.mapped(s))
            });
        }
        !matches!(
            action,
            Action::RunToCursor
                | Action::RunToCursorNoBreak
                | Action::ToggleBreakpoint
                | Action::EditBreakpoint
        ) || self.debugger_state.cursor().is_some()
    }

    /// Modal editors and key capture own input even when a native menu
    /// delivers its command to a different viewport.
    pub(super) fn commands_blocked(&self) -> bool {
        self.value_editor.is_some() || self.problem.is_some() || self.capturing_control()
    }

    pub(super) fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        if self.commands_blocked() || egui::Popup::is_any_open(ctx) {
            return;
        }
        let editing = editing_text(ctx);
        // Modified shortcuts remain available in text fields. Unmodified F keys
        // do not execute while editing values or rebinding gameplay input.
        for &(action, shortcut) in defaults(ctx.os() == egui::os::OperatingSystem::Mac) {
            // AppKit handles the key window's toggleFullScreen: action.
            // A disabled item (e.g. a fixed-size dialog) must not fall
            // through and toggle the player instead.
            #[cfg(target_os = "macos")]
            if matches!(action, Action::ToggleFullscreen | Action::CloseRom) && self.menu.is_some()
            {
                continue;
            }
            if editing && !while_editing(action, &shortcut) {
                continue;
            }
            if self.action_enabled(action)
                && ctx.input_mut(|i| consume_exact(i, &shortcut, repeats(action)))
            {
                self.dispatch_action(ctx, action);
            }
        }
        if !editing {
            self.handle_bound_commands(ctx);
        }
    }

    /// The player and inspector windows share Pause and Screenshot. Only
    /// the main player owns the optional single-key Quit binding.
    fn handle_bound_commands(&mut self, ctx: &egui::Context) {
        let widget = ctx.egui_wants_keyboard_input();
        let binding = |target| {
            self.keybinds
                .key(target)
                .filter(|key| !widget || !desktop::widget_key(*key))
        };
        let quit = binding(RebindTarget::Quit).filter(|key| {
            ctx.viewport_id() == egui::ViewportId::ROOT && !widget && *key != Key::Escape
        });
        let pause = binding(RebindTarget::Pause);
        let capture = binding(RebindTarget::Screenshot)
            .filter(|_| !self.show_game_menu && !self.show_options && !self.states.open);
        let [quit, pause, capture] = ctx.input_mut(|i| consume_bindings(i, [quit, pause, capture]));
        if quit {
            self.dispatch_action(ctx, Action::Quit);
        } else if pause {
            self.dispatch_action(ctx, Action::TogglePause);
        }
        if capture {
            self.dispatch_action(ctx, Action::Screenshot);
        }
    }

    pub(super) fn draw_shortcuts_reference(&self, ui: &mut egui::Ui) {
        ui.strong("Application shortcuts");
        egui::Grid::new("application_shortcuts")
            .num_columns(2)
            .spacing([16.0, 4.0])
            .striped(true)
            .show(ui, |ui| {
                if ui.ctx().os() != egui::os::OperatingSystem::Mac {
                    ui.label("Open the menu bar");
                    ui.monospace("F10");
                    ui.end_row();
                    ui.label("Open a menu");
                    ui.monospace("Alt + first letter");
                    ui.end_row();
                }
                for (action, label) in [
                    (Action::OpenRom, "Open ROM"),
                    (Action::ReloadRom, "Reload ROM"),
                    (Action::CloseRom, "Close ROM"),
                    (Action::ToggleMute, "Mute / Unmute"),
                    (Action::Reset, "Reset"),
                    (Action::QuickSave, "Quick Save"),
                    (Action::QuickLoad, "Quick Load"),
                    (Action::UndoLoad, "Undo Load"),
                    (Action::Cheats, "Cheats"),
                    (Action::Settings, "Settings"),
                    (Action::Help, "vibeEmu Help"),
                    (Action::ToggleFullscreen, "Fullscreen"),
                    (Action::Play, "Play Workspace"),
                    (Action::Develop, "Develop Workspace"),
                    (Action::PictureOnly, "Picture Only"),
                    (Action::IncreaseScale, "Increase Window Scale"),
                    (Action::DecreaseScale, "Decrease Window Scale"),
                    (Action::Quit, "Quit"),
                ]
                .into_iter()
                .chain(DEBUG_COMMANDS.iter().copied())
                {
                    ui.label(label);
                    ui.monospace(self.shortcut_text(ui.ctx(), action));
                    ui.end_row();
                }
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn macos_window_shortcuts_are_left_to_the_front_window() {
        let shortcuts = defaults(true);
        for (_, shortcut) in shortcuts {
            assert!(appkit_key(shortcut.logical_key).is_some(), "{shortcut:?}");
        }
        assert_eq!(appkit_key(Key::F), Some('f'));
        assert_eq!(appkit_key(Key::F9), Some('\u{f70c}'));
        assert_eq!(appkit_key(Key::Comma), Some(','));
        assert_eq!(appkit_key(Key::Num2), Some('2'));
        for key in [Key::M, Key::H] {
            assert!(
                !shortcuts.iter().any(
                    |(_, shortcut)| *shortcut == KeyboardShortcut::new(Modifiers::COMMAND, key)
                )
            );
        }
        for (action, key) in [
            (Action::CloseRom, Key::W),
            (Action::TogglePause, Key::P),
            (Action::Cheats, Key::K),
        ] {
            assert!(shortcuts.contains(&(action, KeyboardShortcut::new(Modifiers::COMMAND, key))));
        }
        assert!(shortcuts.contains(&(
            Action::ToggleMute,
            KeyboardShortcut::new(Modifiers::COMMAND | Modifiers::SHIFT, Key::M)
        )));
        assert!(defaults(false).contains(&(
            Action::TogglePause,
            KeyboardShortcut::new(Modifiers::NONE, Key::F9)
        )));
        assert!(defaults(false).contains(&(
            Action::ToggleMute,
            KeyboardShortcut::new(Modifiers::COMMAND, Key::M)
        )));
    }
    #[test]
    fn each_shortcut_dispatches_only_its_exact_command() {
        for mac in [false, true] {
            let bindings = defaults(mac);
            for (expected, shortcut) in bindings {
                let mut modifiers = shortcut.modifiers;
                if modifiers.command {
                    if mac {
                        modifiers.mac_cmd = true;
                    } else {
                        modifiers.ctrl = true;
                    }
                }
                let mut input = egui::InputState::default();
                input.events.push(egui::Event::Key {
                    key: shortcut.logical_key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers,
                });
                let dispatched: Vec<_> = bindings
                    .iter()
                    .filter_map(|(action, candidate)| {
                        consume_exact(&mut input, candidate, repeats(*action)).then_some(*action)
                    })
                    .collect();
                assert_eq!(dispatched, vec![*expected]);
            }
        }
    }

    #[test]
    fn holding_a_shortcut_only_repeats_steps() {
        for &(action, shortcut) in defaults(false) {
            let mut input = egui::InputState::default();
            input.events.push(egui::Event::Key {
                key: shortcut.logical_key,
                physical_key: None,
                pressed: true,
                repeat: true,
                modifiers: shortcut.modifiers,
            });
            let fires = consume_exact(&mut input, &shortcut, repeats(action));
            assert_eq!(
                fires,
                matches!(
                    action,
                    Action::StepInto | Action::StepOver | Action::StepOut | Action::StepFrame
                ),
                "{action:?}"
            );
            assert!(input.events.is_empty(), "{action:?}");
        }
    }

    #[test]
    fn shortcuts_are_unique_on_each_platform_and_use_command() {
        for mac in [false, true] {
            let bindings = defaults(mac);
            for (n, (_, shortcut)) in bindings.iter().enumerate() {
                assert!(
                    !bindings[..n]
                        .iter()
                        .any(|(_, previous)| previous == shortcut)
                );
            }
            for action in [Action::OpenRom, Action::ToggleMute] {
                assert!(
                    bindings
                        .iter()
                        .find(|(a, _)| *a == action)
                        .unwrap()
                        .1
                        .modifiers
                        .command
                );
            }
        }
    }
}
