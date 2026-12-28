//! Native application and window menus. AppKit owns the responder chain for
//! window operations. Emulation commands cross into egui on the next pass.
use std::sync::mpsc;

use super::{APP_NAME, Action, VibeEmuApp, desktop::Icon, egui, shortcuts};
use crate::desktop::edit::{Edit, Router};
use crate::workspace::menus::{Command, Entry, MainMenu};
use objc2::{
    DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{NSObject, Sel},
    sel,
};
use objc2_app_kit::{NSApplication, NSEventModifierFlags as Flags, NSMenu, NSMenuItem};
use objc2_foundation::NSString;

/// A detached inspector must stay visible alongside the player even when
/// the user normally prefers to open documents in one tabbed window.
pub(super) fn configure_windows() {
    if let Some(mtm) = MainThreadMarker::new() {
        objc2_app_kit::NSWindow::setAllowsAutomaticWindowTabbing(false, mtm);
    }
}

#[derive(Clone)]
enum Event {
    Invoke(Command),
    Clipboard(Edit),
}

impl Event {
    fn action(&self) -> Option<Action> {
        match self {
            Self::Invoke(Command::Action(action)) => Some(*action),
            Self::Invoke(Command::CloseTool(_)) => Some(Action::CloseRom),
            _ => None,
        }
    }
}

struct Callback {
    ctx: egui::Context,
    sender: mpsc::Sender<Event>,
    event: Event,
}

define_class!(
    // SAFETY: A main-thread-only NSObject subclass without custom layout or
    // ownership conventions. The ivars live until AppKit releases the object.
    #[unsafe(super(NSObject))]
    #[name = "VibeEmuMenuAction"]
    #[thread_kind = MainThreadOnly]
    #[ivars = Callback]
    struct MenuAction;
    impl MenuAction {
        // SAFETY: This selector is used only by the NSMenuItem below. AppKit
        // supplies that item as the sender and expects no return value.
        #[unsafe(method(vibeEmuInvoke:))]
        fn invoke(&self, _sender: &NSMenuItem) {
            let state = self.ivars();
            if let Some(action) = state.event.action()
                && !shortcuts::repeats(action)
                && let Some(e) = NSApplication::sharedApplication(self.mtm()).currentEvent()
                && e.r#type() == objc2_app_kit::NSEventType::KeyDown && e.isARepeat()
            {
                return;
            }
            if state.sender.send(state.event.clone()).is_ok() {
                state.ctx.request_repaint_of(egui::ViewportId::ROOT);
            }
        }
    }
);

/// NSMenuItem has a weak target. A section retains its own receivers until
/// all its menu items are removed, including items in nested submenus.
struct Section {
    root: Retained<NSMenu>,
    targets: Vec<Retained<MenuAction>>,
    entries: Vec<Entry>,
}

impl Section {
    fn new(root: Retained<NSMenu>) -> Self {
        Self {
            root,
            targets: Vec::new(),
            entries: Vec::new(),
        }
    }

    fn replace(&mut self, factory: &Actions, entries: Vec<Entry>) {
        if self.entries == entries {
            return;
        }
        self.root.removeAllItems();
        self.targets.clear();
        factory.populate(&self.root, &entries, &mut self.targets);
        self.entries = entries;
    }
}

struct Actions {
    ctx: egui::Context,
    tx: mpsc::Sender<Event>,
}

impl Actions {
    fn add(
        &self,
        menu: &NSMenu,
        targets: &mut Vec<Retained<MenuAction>>,
        title: &str,
        event: Event,
    ) -> Retained<NSMenuItem> {
        let mtm = menu.mtm();
        let item = NSMenuItem::new(mtm);
        item.setTitle(&NSString::from_str(title));
        if let Some(action) = event.action()
            && let Some((_, binding)) = shortcuts::defaults(true)
                .iter()
                .find(|(key, _)| *key == action)
            && let Some(key) = shortcuts::appkit_key(binding.logical_key)
        {
            let mut flags = Flags::empty();
            flags.set(Flags::Command, binding.modifiers.command);
            flags.set(Flags::Control, binding.modifiers.ctrl);
            flags.set(Flags::Shift, binding.modifiers.shift);
            flags.set(Flags::Option, binding.modifiers.alt);
            set_key(&item, &key.to_string(), flags);
        }
        // Leave the target nil so AppKit routes the standard View action
        // to the front window. Use the shared key equivalent above.
        if matches!(
            event,
            Event::Invoke(Command::Action(Action::ToggleFullscreen))
        ) {
            // SAFETY: NSWindow accepts this one-sender AppKit action.
            unsafe {
                item.setAction(Some(sel!(toggleFullScreen:)));
            }
            menu.addItem(&item);
            return item;
        }
        let allocated = MenuAction::alloc(mtm).set_ivars(Callback {
            ctx: self.ctx.clone(),
            sender: self.tx.clone(),
            event,
        });
        // SAFETY: NSObject's designated initializer accepts the freshly
        // allocated instance. Target and selector agree with invoke above.
        unsafe {
            let target: Retained<MenuAction> = msg_send![super(allocated), init];
            item.setTarget(Some(&target));
            item.setAction(Some(sel!(vibeEmuInvoke:)));
            targets.push(target);
        }
        menu.addItem(&item);
        item
    }

    fn populate(&self, menu: &NSMenu, entries: &[Entry], targets: &mut Vec<Retained<MenuAction>>) {
        menu.setAutoenablesItems(false);
        self.append(menu, entries, targets);
    }

    // The application menu has native actions (Hide, Services, …) below
    // our own commands. Keep AppKit validation enabled for those items.
    fn append(&self, menu: &NSMenu, entries: &[Entry], targets: &mut Vec<Retained<MenuAction>>) {
        for entry in entries {
            match entry {
                Entry::Separator => menu.addItem(&NSMenuItem::separatorItem(menu.mtm())),
                Entry::Branch(title, items) => self.populate(&branch(menu, title), items, targets),
                Entry::Item {
                    label,
                    command,
                    enabled,
                    icon,
                } => {
                    let item = self.add(menu, targets, label, Event::Invoke(command.clone()));
                    item.setEnabled(*enabled);
                    if *icon == Icon::Check {
                        item.setState(1);
                    }
                    if let Command::Recent(path) = command {
                        item.setToolTip(Some(&NSString::from_str(&path.to_string_lossy())));
                    }
                }
            }
        }
    }
}

fn branch(parent: &NSMenu, label: &str) -> Retained<NSMenu> {
    let title = NSString::from_str(label);
    let menu = NSMenu::initWithTitle(NSMenu::alloc(parent.mtm()), &title);
    let item = NSMenuItem::new(parent.mtm());
    item.setTitle(&title);
    item.setSubmenu(Some(&menu));
    parent.addItem(&item);
    menu
}

fn set_key(item: &NSMenuItem, key: &str, flags: Flags) {
    item.setKeyEquivalent(&NSString::from_str(key));
    item.setKeyEquivalentModifierMask(flags);
}

/// System selectors deliberately use a nil target so the key window receives
/// Minimize and Zoom, even when a debugger tool is in front of the game.
fn system(menu: &NSMenu, name: &str, selector: Sel, key: &str, flags: Flags) {
    let item = NSMenuItem::new(menu.mtm());
    item.setTitle(&NSString::from_str(name));
    // SAFETY: Only standard one-sender AppKit action selectors are passed here.
    unsafe {
        item.setAction(Some(selector));
    }
    set_key(&item, key, flags);
    menu.addItem(&item);
}

pub(super) struct MenuBar {
    actions: Actions,
    rx: mpsc::Receiver<Event>,
    _fixed_targets: Vec<Retained<MenuAction>>,
    edit: Vec<(Edit, Retained<NSMenuItem>)>,
    debug: Retained<NSMenuItem>,
    dynamic: Vec<(MainMenu, Section)>,
}

impl MenuBar {
    pub(super) fn install(ctx: &egui::Context) -> Option<Self> {
        let mtm = MainThreadMarker::new()?;
        let app = NSApplication::sharedApplication(mtm);
        let (tx, rx) = mpsc::channel();
        ctx.add_plugin(Router::default());
        let actions = Actions {
            ctx: ctx.clone(),
            tx,
        };
        let mut fixed = Vec::new();
        let bar = NSMenu::new(mtm);

        let application = branch(&bar, APP_NAME);
        actions.append(&application, &Entry::application(), &mut fixed);
        application.addItem(&NSMenuItem::separatorItem(mtm));
        app.setServicesMenu(Some(&branch(&application, "Services")));
        application.addItem(&NSMenuItem::separatorItem(mtm));
        system(
            &application,
            "Hide vibeEmu",
            sel!(hide:),
            "h",
            Flags::Command,
        );
        system(
            &application,
            "Hide Others",
            sel!(hideOtherApplications:),
            "h",
            Flags::Option | Flags::Command,
        );
        system(
            &application,
            "Show All",
            sel!(unhideAllApplications:),
            "",
            Flags::empty(),
        );
        application.addItem(&NSMenuItem::separatorItem(mtm));
        actions.add(
            &application,
            &mut fixed,
            "Quit vibeEmu",
            Event::Invoke(Command::Action(Action::Quit)),
        );

        let mut dynamic = Vec::new();
        let mut edit_items = Vec::new();
        for name in MainMenu::ALL {
            if name == MainMenu::Help {
                let window = branch(&bar, "Window");
                system(
                    &window,
                    "Minimize",
                    sel!(performMiniaturize:),
                    "m",
                    Flags::Command,
                );
                system(&window, "Zoom", sel!(performZoom:), "", Flags::empty());
                window.addItem(&NSMenuItem::separatorItem(mtm));
                system(
                    &window,
                    "Bring All to Front",
                    sel!(arrangeInFront:),
                    "",
                    Flags::empty(),
                );
                app.setWindowsMenu(Some(&window));
            }
            let menu = branch(&bar, name.title());
            if name == MainMenu::Help {
                app.setHelpMenu(Some(&menu));
            }
            dynamic.push((name, Section::new(menu)));
            if name == MainMenu::File {
                let edit = branch(&bar, "Edit");
                edit.setAutoenablesItems(false);
                for (title, key, op) in [
                    ("Cut", "x", Edit::Cut),
                    ("Copy", "c", Edit::Copy),
                    ("Paste", "v", Edit::Paste),
                ] {
                    let item = actions.add(&edit, &mut fixed, title, Event::Clipboard(op));
                    set_key(&item, key, Flags::Command);
                    item.setEnabled(false);
                    edit_items.push((op, item));
                }
            }
        }
        let debug = bar.itemWithTitle(&NSString::from_str(MainMenu::Debug.title()))?;
        app.setMainMenu(Some(&bar));
        Some(Self {
            actions,
            rx,
            _fixed_targets: fixed,
            edit: edit_items,
            dynamic,
            debug,
        })
    }
}

impl VibeEmuApp {
    pub(super) fn handle_native_commands(&mut self, ctx: &egui::Context) {
        while let Some(event) = self.menu.as_ref().and_then(|m| m.rx.try_recv().ok()) {
            match event {
                Event::Invoke(_) if self.commands_blocked() => {}
                // A focus change can race the native menu's key equivalent.
                Event::Invoke(Command::Action(Action::CloseRom))
                    if crate::desktop::window::active(ctx) != egui::ViewportId::ROOT => {}
                Event::Invoke(command) => self.dispatch_command(ctx, command),
                Event::Clipboard(cmd) => {
                    let focused = crate::desktop::window::active(ctx);
                    if !Router::availability(ctx, focused).allows(cmd) {
                        continue;
                    }
                    let event = match cmd {
                        Edit::Cut => egui::Event::Cut,
                        Edit::Copy => egui::Event::Copy,
                        Edit::Paste => {
                            use objc2_app_kit::{NSPasteboard, NSPasteboardTypeString};
                            // SAFETY: this is AppKit's immutable plain-text type.
                            // Read only when the player invokes Paste in an editor.
                            let pasteboard = NSPasteboard::generalPasteboard();
                            let Some(text) =
                                pasteboard.stringForType(unsafe { NSPasteboardTypeString })
                            else {
                                continue;
                            };
                            let text = text.to_string().replace("\r\n", "\n");
                            if text.is_empty() {
                                continue;
                            }
                            egui::Event::Paste(text)
                        }
                    };
                    Router::send(ctx, focused, event);
                }
            }
        }
    }

    pub(super) fn refresh_native_menu(&mut self) {
        let Some(mut bar) = self.menu.take() else {
            return;
        };
        // Keep Command-F and F3 available to Find in a focused reader or
        // Settings window. AppKit processes key equivalents before egui.
        let active = crate::desktop::window::active(&bar.actions.ctx);
        let blocked = self.commands_blocked();
        let edit = Router::availability(&bar.actions.ctx, active);
        for (command, item) in &bar.edit {
            let enabled = edit.allows(*command);
            if item.isEnabled() != enabled {
                item.setEnabled(enabled);
            }
        }
        let editing = edit.editing;
        let debugging = active == egui::ViewportId::ROOT
            || active == *crate::VIEWPORT_DEBUGGER
            || self
                .develop_layout
                .floating_panels()
                .iter()
                .any(|&panel| crate::develop::panel_viewport(panel) == active);
        for (name, section) in &mut bar.dynamic {
            let visible = *name != MainMenu::Debug || (debugging && self.debug_menu_visible());
            if *name == MainMenu::Debug && bar.debug.isHidden() == visible {
                bar.debug.setHidden(!visible);
            }
            let mut entries = if visible {
                self.entries(*name, true)
            } else {
                Vec::new()
            };
            if *name == MainMenu::File {
                Entry::native_close(&mut entries, active);
            }
            if *name == MainMenu::View {
                use objc2_app_kit::{
                    NSWindowCollectionBehavior as Behavior, NSWindowStyleMask as Style,
                };
                let app = NSApplication::sharedApplication(bar.debug.mtm());
                let fullscreen = app.keyWindow().and_then(|window| {
                    let style = window.styleMask();
                    let full = style.contains(Style::FullScreen);
                    let can_enter = style.contains(Style::Resizable)
                        && !window
                            .collectionBehavior()
                            .contains(Behavior::FullScreenNone);
                    (full || can_enter).then_some(full)
                });
                Entry::native_fullscreen(&mut entries, fullscreen);
            }
            Entry::restrict_input(&mut entries, blocked, editing);
            section.replace(&bar.actions, entries);
        }
        self.menu = Some(bar);
    }
}
