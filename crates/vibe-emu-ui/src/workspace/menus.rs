//! Both the native menu and the in-window menu resolve this command tree.
use super::*;
use develop_layout::Panel;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MainMenu {
    File,
    Emulation,
    View,
    States,
    Tools,
    Debug,
    Help,
}

impl MainMenu {
    pub(crate) const ALL: [Self; 7] = [
        Self::File,
        Self::Emulation,
        Self::View,
        Self::States,
        Self::Tools,
        Self::Debug,
        Self::Help,
    ];

    pub(super) fn mnemonic(self) -> egui::Key {
        use egui::Key;
        match self {
            Self::File => Key::F,
            Self::Emulation => Key::E,
            Self::View => Key::V,
            Self::States => Key::S,
            Self::Tools => Key::T,
            Self::Debug => Key::D,
            Self::Help => Key::H,
        }
    }

    pub(crate) fn title(self) -> &'static str {
        match self {
            Self::File => "File",
            Self::Emulation => "Emulation",
            Self::View => "View",
            Self::States => "States",
            Self::Tools => "Tools",
            Self::Debug => "Debug",
            Self::Help => "Help",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Command {
    Action(Action),
    #[cfg(any(target_os = "macos", test))]
    CloseTool(egui::ViewportId),
    Recent(PathBuf),
    ClearHistory,
    Battery(battery::Action),
    PinCurrent,
    Speed(u16),
    Settings(OptionsTab),
    Scale(WindowSize),
    Fit,
    Border,
    Status,
    TogglePanel(Panel),
    ResetLayout,
    Inspect(Panel),
    ToggleDebugger,
    PrintGallery,
    Achievements,
    CheckUpdates,
    Troubleshooting,
    Read(help::Document),
    OpenUrl(&'static str),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Entry {
    Separator,
    Branch(&'static str, Vec<Entry>),
    Item {
        label: String,
        command: Command,
        enabled: bool,
        icon: Icon,
    },
}

impl Entry {
    /// Only the front document or tool owns Command-W. Bind the tool's
    /// identity when building the menu, never a late "close key window"
    /// action which can quit the player after a focus change.
    #[cfg(any(target_os = "macos", test))]
    pub(crate) fn native_close(items: &mut [Self], front: egui::ViewportId) {
        if front != egui::ViewportId::ROOT
            && let Some(close) = items.iter_mut().find(|entry| {
                matches!(
                    entry,
                    Self::Item {
                        command: Command::Action(Action::CloseRom),
                        ..
                    }
                )
            })
        {
            *close = Self::item("Close Window", Command::CloseTool(front));
        }
    }

    /// AppKit's fullscreen action belongs to the key window, which may
    /// be an inspector. None means that window cannot enter fullscreen.
    #[cfg(any(target_os = "macos", test))]
    pub(crate) fn native_fullscreen(items: &mut [Self], fullscreen: Option<bool>) {
        for item in items {
            if let Self::Item {
                label,
                enabled,
                command: Command::Action(Action::ToggleFullscreen),
                icon,
            } = item
            {
                *label = if fullscreen == Some(true) {
                    "Exit Full Screen"
                } else {
                    "Enter Full Screen"
                }
                .into();
                *enabled &= fullscreen.is_some();
                *icon = Icon::Blank;
            }
        }
    }

    /// AppKit resolves key equivalents before the text field or binding
    /// editor sees them. Include these states in the native menu snapshot.
    #[cfg(any(target_os = "macos", test))]
    pub(crate) fn restrict_input(items: &mut [Self], blocked: bool, editing: bool) {
        if !blocked && !editing {
            return;
        }
        for item in items {
            match item {
                Self::Separator => {}
                Self::Branch(_, children) => Self::restrict_input(children, blocked, editing),
                Self::Item {
                    command, enabled, ..
                } => {
                    let suppress = editing && conflicts_with_editor(command);
                    *enabled &= !blocked && !suppress;
                }
            }
        }

        fn conflicts_with_editor(command: &Command) -> bool {
            let Command::Action(action) = command else {
                return false;
            };
            shortcuts::defaults(true)
                .iter()
                .any(|(candidate, shortcut)| {
                    action == candidate && !shortcuts::while_editing(*action, shortcut)
                })
        }
    }

    fn settings(tab: OptionsTab) -> Self {
        Self::item(format!("{}…", tab.label()), Command::Settings(tab))
    }

    /// AppKit owns the system actions below this part of the application menu.
    #[cfg(any(target_os = "macos", test))]
    pub(crate) fn application() -> [Self; 5] {
        [
            Self::item("About vibeEmu", Command::Action(Action::About)),
            Self::item("Check for Updates…", Command::CheckUpdates),
            Self::Separator,
            Self::item("Settings…", Command::Action(Action::Settings)),
            Self::settings(OptionsTab::Controls),
        ]
    }

    fn item(label: impl Into<String>, command: Command) -> Self {
        Self::Item {
            label: label.into(),
            command,
            enabled: true,
            icon: Icon::Blank,
        }
    }
    fn enabled(mut self, yes: bool) -> Self {
        if let Self::Item { enabled, .. } = &mut self {
            *enabled = yes;
        }
        self
    }
    fn icon(mut self, value: Icon) -> Self {
        if let Self::Item { icon, .. } = &mut self {
            *icon = value;
        }
        self
    }
    fn checked(self, checked: bool) -> Self {
        self.icon(if checked { Icon::Check } else { Icon::Blank })
    }
}

impl VibeEmuApp {
    pub(crate) fn debug_menu_visible(&self) -> bool {
        RA_RULES.allows(Action::Develop)
            && (self.ui_config.preferences.workspace == Workspace::Develop
                || self.show_debugger
                || !self.develop_layout.floating_panels().is_empty())
    }

    pub(crate) fn action_entry(&self, label: &str, action: Action) -> Entry {
        Entry::item(label, Command::Action(action))
            .icon(self.action_icon(action))
            .enabled(self.action_enabled(action))
    }

    fn recent_entries(&self) -> Vec<Entry> {
        let cfg = &self.ui_config;
        let mut items = Vec::new();
        let can_load = self.action_enabled(Action::OpenRom);
        for path in cfg.pinned_roms.iter().chain(
            cfg.recent_roms
                .iter()
                .filter(|p| !cfg.pinned_roms.contains(p)),
        ) {
            let label = path.file_name().unwrap_or_default().to_string_lossy();
            items.push(
                Entry::item(label, Command::Recent(path.clone()))
                    .checked(cfg.pinned_roms.contains(path))
                    .enabled(can_load),
            );
        }
        if !items.is_empty() {
            items.push(Entry::Separator);
        }
        if let Some(path) = &self.current_rom_path {
            items.push(Entry::item(
                if cfg.pinned_roms.contains(path) {
                    "Unpin ROM"
                } else {
                    "Pin ROM"
                },
                Command::PinCurrent,
            ));
        }
        items.push(
            Entry::item("Clear List", Command::ClearHistory)
                .enabled(cfg.recent_roms.iter().any(|p| !cfg.pinned_roms.contains(p))),
        );
        items
    }

    fn view_entries(&self) -> Vec<Entry> {
        use Entry::{Branch, Separator};
        let item = |name: &str, cmd| Entry::item(name, cmd);
        let preferences = &self.ui_config.preferences;
        let mut items = vec![
            self.action_entry("Play", Action::Play),
            self.action_entry("Develop", Action::Develop),
            Separator,
            self.action_entry("Fullscreen", Action::ToggleFullscreen)
                .checked(self.ui_config.window_size.is_fullscreen()),
        ];
        if preferences.workspace == Workspace::Play {
            items.push(self.action_entry("Picture Only", Action::PictureOnly));
            items.push(Branch(
                "Window Scale",
                WindowSize::SCALES
                    .into_iter()
                    .enumerate()
                    .map(|(i, size)| {
                        let command = if self.ui_config.adjacent_scale(true) == Some(size) {
                            Command::Action(Action::IncreaseScale)
                        } else if self.ui_config.adjacent_scale(false) == Some(size) {
                            Command::Action(Action::DecreaseScale)
                        } else {
                            Command::Scale(size)
                        };
                        Entry::item(format!("{}×", i + 1), command)
                            .checked(self.ui_config.window_size == size)
                    })
                    .collect(),
            ));
            items.push(
                item("Fit to Screen", Command::Fit)
                    .checked(self.ui_config.window_size == WindowSize::FullscreenStretched),
            );
        }
        items
            .push(item("Show SGB Border", Command::Border).checked(self.ui_config.show_sgb_border));
        items.push(item("Status Bar", Command::Status).checked(preferences.show_status));
        if preferences.workspace == Workspace::Develop {
            items.push(Separator);
            items.push(Branch(
                "Develop Panels",
                Panel::ALL
                    .into_iter()
                    .map(|p| {
                        item(p.title(), Command::TogglePanel(p))
                            .checked(self.develop_layout.visible(p))
                    })
                    .collect(),
            ));
            items.push(item("Reset Layout", Command::ResetLayout));
        }
        items
    }

    /// AppKit groups preferences, updates, About and Quit in the application menu.
    pub(crate) fn entries(&self, menu: MainMenu, native: bool) -> Vec<Entry> {
        use Entry::{Branch, Separator};
        let action = |name: &str, a| self.action_entry(name, a);
        match menu {
            MainMenu::File => {
                let mut items = vec![
                    action("Open ROM…", Action::OpenRom),
                    Branch("Recent ROMs", self.recent_entries()),
                    action("Reload ROM", Action::ReloadRom),
                    action("Close ROM", Action::CloseRom),
                ];
                if self.battery.session.is_some() {
                    let ready = self.action_enabled(Action::CloseRom);
                    let can_import = ready && !self.serial_in_use() && !RA_RULES.hardcore();
                    items.extend([
                        Separator,
                        Entry::item(
                            "Export In-Game Save (.sav)…",
                            Command::Battery(battery::Action::Export),
                        )
                        .enabled(ready),
                        Entry::item(
                            "Import In-Game Save (.sav)…",
                            Command::Battery(battery::Action::Import),
                        )
                        .enabled(can_import),
                    ]);
                    if self.battery.can_restore() {
                        items.push(
                            Entry::item(
                                "Restore Previous Save…",
                                Command::Battery(battery::Action::Restore),
                            )
                            .enabled(can_import),
                        );
                    }
                }
                if !native {
                    items.extend([Separator, action("Exit", Action::Quit)]);
                }
                items
            }
            MainMenu::Emulation => {
                let speed = self.ui_config.preferences.speed_percent;
                let mut speeds: Vec<_> = [25, 50, 100, 150, 200, 400]
                    .into_iter()
                    .filter(|&n| RA_RULES.speed(Speed::Percent(n)) == Speed::Percent(n))
                    .map(|n| Entry::item(format!("{n}%"), Command::Speed(n)).checked(speed == n))
                    .collect();
                let custom = ![25, 50, 100, 150, 200, 400].contains(&speed);
                let label = if custom {
                    format!("{speed}%…")
                } else {
                    "Custom…".to_owned()
                };
                speeds.push(
                    Entry::item(label, Command::Settings(OptionsTab::General)).checked(custom),
                );
                let mut items = vec![
                    action(self.pause_action_label(), Action::TogglePause),
                    action("Reset", Action::Reset),
                    Branch("Speed", speeds),
                    Entry::settings(OptionsTab::System),
                ];
                if !native {
                    items.push(Entry::settings(OptionsTab::Controls));
                }
                items.extend([
                    Separator,
                    action("Mute", Action::ToggleMute),
                    action(&self.cheats.menu_label(), Action::Cheats),
                    Entry::item("Achievements…", Command::Achievements)
                        .enabled(
                            (self.current_rom_path.is_some() || self.achievements.has_account())
                                && self.loading.is_none(),
                        )
                        .icon(Icon::Trophy),
                ]);
                items
            }
            MainMenu::View => self.view_entries(),
            MainMenu::States => vec![
                action("Save States…", Action::SaveStates),
                action("Quick Save", Action::QuickSave),
                action("Quick Load", Action::QuickLoad),
                action("Undo Load", Action::UndoLoad),
            ],
            MainMenu::Tools => {
                let mut items = Vec::new();
                if !native {
                    items.push(action("Settings…", Action::Settings));
                }
                items.extend([
                    action("Capture Screenshot", Action::Screenshot),
                    Entry::item("Print Gallery…", Command::PrintGallery),
                    Entry::settings(OptionsTab::Peripherals),
                    Separator,
                ]);
                if !RA_RULES.allows(Action::Develop) {
                    items.pop(); // No divider without the inspector entries.
                    return items;
                }
                for panel in Panel::INSPECTORS {
                    let icon = match panel {
                        Panel::Events => Icon::Events,
                        Panel::Profiler => Icon::Profile,
                        Panel::Sound => Icon::Speaker,
                        _ => Icon::Blank,
                    };
                    items.push(Entry::item(panel.tool_name(), Command::Inspect(panel)).icon(icon));
                }
                items.push(
                    Entry::item("Detached Debugger", Command::ToggleDebugger)
                        .checked(self.show_debugger),
                );
                items
            }
            MainMenu::Debug => {
                let mut items = Vec::new();
                for &(a, label) in shortcuts::DEBUG_COMMANDS {
                    if matches!(
                        a,
                        Action::StepInto
                            | Action::JumpToCursor
                            | Action::ToggleBreakpoint
                            | Action::GoToAddress
                    ) {
                        items.push(Separator);
                    }
                    items.push(action(label, a));
                    if a == Action::EditBreakpoint {
                        items.push(Entry::settings(OptionsTab::Exceptions));
                    }
                }
                items
            }
            MainMenu::Help => {
                let mut items = vec![
                    action("vibeEmu Help", Action::Help),
                    Entry::item("Troubleshooting…", Command::Troubleshooting),
                    Separator,
                ];
                if !native {
                    items.push(Entry::item("Check for Updates…", Command::CheckUpdates));
                }
                items.extend([
                    Entry::item("Project Website…", Command::OpenUrl(APP_WEBSITE_URL)),
                    Entry::item("View Releases…", Command::OpenUrl(APP_RELEASES_URL)),
                    Entry::item("Discord Community…", Command::OpenUrl(APP_DISCORD_URL)),
                    Separator,
                    Entry::item("From the Author…", Command::Read(help::Document::Author)),
                    Entry::item(
                        "Third-Party Licenses…",
                        Command::Read(help::Document::Notices),
                    ),
                ]);
                if !native {
                    items.push(action("About vibeEmu…", Action::About));
                }
                items
            }
        }
    }

    pub(crate) fn draw_commands(&mut self, ui: &mut egui::Ui, menu: MainMenu) {
        let items = self.entries(menu, false);
        self.draw_entries(ui, &items);
    }

    fn draw_entries(&mut self, ui: &mut egui::Ui, entries: &[Entry]) {
        let separators = entries
            .iter()
            .filter(|e| matches!(e, Entry::Separator))
            .count();
        desktop::menu::fit_rows(ui, entries.len() - separators, separators);
        for entry in entries {
            match entry {
                Entry::Separator => {
                    ui.add(egui::Separator::default().spacing(desktop::menu::SEPARATOR));
                }
                Entry::Branch(title, children) => {
                    submenu(ui, title, |ui| self.draw_entries(ui, children));
                }
                Entry::Item {
                    label,
                    command,
                    enabled,
                    icon,
                } => {
                    let key = match command {
                        Command::Action(a) => self.shortcut_text(ui.ctx(), *a),
                        _ => String::new(),
                    };
                    let button = command_button(ui, label, &key, *icon);
                    let button = if matches!(command, Command::Recent(_)) {
                        button.truncate()
                    } else {
                        button
                    };
                    let mut response = ui.add_enabled(*enabled, button);
                    response = match command {
                        Command::Recent(path) => response.on_hover_text(path.display().to_string()),
                        Command::ClearHistory => {
                            response.on_hover_text("Clear unpinned ROMs from the list")
                        }
                        Command::PinCurrent => response.on_hover_text(
                            if self
                                .current_rom_path
                                .as_ref()
                                .is_some_and(|path| self.ui_config.pinned_roms.contains(path))
                            {
                                "Unpin the current ROM"
                            } else {
                                "Keep the current ROM at the top of the list"
                            },
                        ),
                        Command::Action(Action::PictureOnly) => response
                            .on_hover_text("Hide the bars and fit the window to the picture. Right-click the picture to restore the menus."),
                        Command::Fit => response
                            .on_hover_text("Fill the screen while preserving the aspect ratio"),
                        _ => response,
                    };
                    if response.clicked() {
                        ui.close();
                        self.dispatch_command(ui.ctx(), command.clone());
                    }
                }
            }
        }
    }

    pub(crate) fn dispatch_command(&mut self, ctx: &egui::Context, command: Command) {
        if !RA_RULES.allows(Action::Develop)
            && matches!(
                command,
                Command::TogglePanel(_)
                    | Command::ResetLayout
                    | Command::Inspect(_)
                    | Command::ToggleDebugger
                    | Command::Settings(OptionsTab::Developer | OptionsTab::Exceptions)
            )
        {
            return;
        }
        match command {
            Command::Action(action) => self.dispatch_action(ctx, action),
            #[cfg(any(target_os = "macos", test))]
            Command::CloseTool(front) => {
                if front != egui::ViewportId::ROOT && desktop::window::active(ctx) == front {
                    ctx.send_viewport_cmd_to(front, egui::ViewportCommand::Close);
                }
            }
            Command::Battery(action) => self.battery_command(action),
            Command::Recent(path) => {
                if self.action_enabled(Action::OpenRom) {
                    self.pending_rom_load = Some(path);
                }
            }
            Command::ClearHistory => {
                self.ui_config
                    .recent_roms
                    .retain(|p| self.ui_config.pinned_roms.contains(p));
                self.save_ui_config();
            }
            Command::PinCurrent => {
                if let Some(path) = self.current_rom_path.clone() {
                    let pinned = &mut self.ui_config.pinned_roms;
                    if pinned.contains(&path) {
                        pinned.retain(|p| p != &path);
                    } else {
                        pinned.push(path);
                    }
                    self.save_ui_config();
                }
            }
            Command::Speed(percent) => {
                if RA_RULES.speed(Speed::Percent(percent)) != Speed::Percent(percent) {
                    return;
                }
                self.ui_config.preferences.speed_percent = percent;
                self.apply_speed();
                self.save_ui_config();
            }
            Command::Settings(tab) => self.open_settings(ctx, tab),
            Command::Scale(size) => self.set_window_size(ctx, size),
            Command::Fit => {
                let size = if self.ui_config.window_size == WindowSize::FullscreenStretched {
                    self.ui_config.windowed_size()
                } else {
                    WindowSize::FullscreenStretched
                };
                self.set_window_size(ctx, size);
            }
            Command::Border | Command::Status => {
                if command == Command::Border {
                    self.ui_config.show_sgb_border ^= true;
                } else {
                    self.ui_config.preferences.show_status ^= true;
                }
                self.save_ui_config();
                if self.ui_config.preferences.workspace == Workspace::Play {
                    self.apply_window_scale(ctx);
                }
            }
            Command::TogglePanel(p) => self
                .develop_layout
                .set_visible(p, !self.develop_layout.visible(p)),
            Command::ResetLayout => {
                self.develop_layout.reset();
                self.show_debugger = false;
            }
            Command::Inspect(p) => self.inspect_panel(ctx, p),
            Command::ToggleDebugger => self.show_debugger ^= true,
            Command::PrintGallery => self.gallery.open(ctx),
            Command::Achievements => {
                if (self.current_rom_path.is_some() || self.achievements.has_account())
                    && self.loading.is_none()
                {
                    self.achievements.open(ctx);
                }
            }
            Command::CheckUpdates => self.updates.open(ctx),
            Command::Troubleshooting => self.open_troubleshooting(ctx),
            Command::Read(doc) => self.open_document(ctx, doc),
            Command::OpenUrl(url) => ctx.open_url(egui::OpenUrl::new_tab(url)),
        }
    }
}
