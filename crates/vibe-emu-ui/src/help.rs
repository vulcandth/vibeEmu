//! Offline reference, project credits and the notices shipped in every binary.
use super::*;
use egui::{Key, Modifiers, Ui};

mod book;
mod find;
mod updates;
use book::Book;
use find::Find;
pub(crate) use updates::Updates;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Document {
    Guide,
    Author,
    License,
    Notices,
}

impl Document {
    fn title(self) -> &'static str {
        match self {
            Self::Guide => "vibeEmu Help",
            Self::Author => "From the author",
            Self::License => "vibeEmu license",
            Self::Notices => "Third-party licenses",
        }
    }

    fn body(self) -> &'static str {
        match self {
            Self::Guide => include_str!("../../../docs/HELP.md"),
            Self::Author => include_str!(concat!(env!("OUT_DIR"), "/author.txt")),
            Self::License => include_str!("../LICENSE"),
            Self::Notices => include_str!("../THIRD_PARTY_LICENSES.md"),
        }
    }
}

impl VibeEmuApp {
    pub(super) fn open_document(&mut self, ctx: &egui::Context, doc: Document) {
        if self
            .reader
            .as_ref()
            .is_none_or(|reader| reader.document != doc)
        {
            self.reader = Some(Reader::new(doc));
        }
        desktop::window::focus(ctx, *VIEWPORT_READER);
        self.show_game_menu = false;
    }

    /// Non-modal tools can leave the editor visible while the player
    /// reads the same searchable, offline guide used by the Help menu.
    pub(super) fn open_guide_topic(&mut self, ctx: &egui::Context, title: &str) {
        self.open_document(ctx, Document::Guide);
        if let Some(reader) = &mut self.reader
            && let Some(page) = reader.book.section(title)
        {
            reader.go_to_section(page);
        }
    }

    pub(super) fn draw_document_window(&mut self, ctx: &egui::Context) {
        let Some(reader) = self.reader.as_mut() else {
            return;
        };
        let mut closed = false;
        closed |= desktop::Window::new(*VIEWPORT_READER, reader.document.title(), [712.0, 536.0])
            .min([394.0, 266.0])
            .escape(!reader.find.open)
            .show(ctx, |ui| closed = reader.contents(ui));
        if closed {
            self.reader = None;
        }
    }

    pub(super) fn open_troubleshooting(&mut self, ctx: &egui::Context) {
        // Take one snapshot so the clipboard always matches the preview.
        let model = self
            .current_rom_path
            .as_ref()
            .and_then(|_| self.gb.lock().ok().map(|gb| gb.model()));
        self.troubleshooting = Some(vibe_emu_frontend::machine::troubleshooting(
            APP_VERSION,
            &self.renderer,
            model,
        ));
        desktop::window::focus(ctx, *VIEWPORT_SUPPORT);
    }

    pub(super) fn draw_troubleshooting(&mut self, ctx: &egui::Context) {
        if self.troubleshooting.is_none() {
            return;
        }
        if desktop::Window::new(*VIEWPORT_SUPPORT, "Troubleshooting", [370.0, 198.0])
            .min([318.0, 176.0])
            .show(ctx, |ui| self.draw_support_content(ui))
        {
            self.troubleshooting = None;
        }
    }

    pub(super) fn draw_support_content(&mut self, ui: &mut Ui) {
        let Some(preview) = self.troubleshooting.as_ref() else {
            return;
        };
        let close = desktop::footer(ui, |ui| {
            if ui.button("Copy troubleshooting info").clicked() {
                ui.ctx().copy_text(preview.clone());
            }
        });
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.add(egui::Label::new(egui::RichText::new(preview).monospace()).selectable(true));
            ui.add_space(6.0);
            ui.hyperlink_to(
                "Report a problem on GitHub",
                concat!(env!("CARGO_PKG_REPOSITORY"), "/issues"),
            );
        });
        if close {
            self.troubleshooting = None;
        }
    }

    pub(super) fn draw_about_window(&mut self, ctx: &egui::Context) {
        if desktop::Window::new(*VIEWPORT_ABOUT, format!("About {APP_NAME}"), [504.0, 390.0])
            .show(ctx, |ui| self.draw_about_content(ui))
        {
            self.show_about = false;
        }
    }

    pub(super) fn draw_about_content(&mut self, ui: &mut Ui) {
        if desktop::footer(ui, |ui| {
            if ui.button("Third-party licenses…").clicked() {
                self.open_document(ui.ctx(), Document::Notices);
            }
        }) {
            self.show_about = false;
        }
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.style_mut().interaction.selectable_labels = true;
            ui.horizontal(|ui| {
                if let Some(logo) = self.logo(ui, 56.0) {
                    ui.add(logo);
                    ui.add_space(4.0);
                }
                ui.vertical(|ui| {
                    let text_height = ui.text_style_height(&egui::TextStyle::Heading)
                        + ui.text_style_height(&egui::TextStyle::Body)
                        + ui.spacing().item_spacing.y;
                    ui.add_space(((56.0 - text_height) / 2.0).max(0.0));
                    ui.heading(format!("{APP_NAME} {APP_VERSION}"));
                    ui.label("Game Boy and Game Boy Color emulator");
                });
            });
            ui.add_space(4.0);
            ui.separator();
            ui.add_space(4.0);
            ui.heading("A note from Vulcandth");
            ui.label("I started vibeEmu for fun, to learn Rust and to see how far I could get with vibe coding. I described what I wanted and an AI agent wrote much of the code.");
            ui.add_space(4.0);
            ui.label("SameBoy and BGB inspired me. I hope you’ll try them both. Their authors put years of research and a lot of heart into understanding the Game Boy. Passing a test ROM tells me how vibeEmu handled one case. I’d never use those results to rank their work.");
            ui.horizontal_wrapped(|ui| {
                ui.hyperlink_to("SameBoy by Lior Halphon", "https://sameboy.github.io/");
                ui.label("·");
                ui.hyperlink_to("BGB by beware", "https://bgb.bircd.org/");
            });
            if ui.link("Read the full author’s note").clicked() {
                self.open_document(ui.ctx(), Document::Author);
            }
            ui.add_space(4.0);
            ui.separator();
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.hyperlink_to("vibeEmu on GitHub", APP_GITHUB_URL);
                ui.label("·");
                if ui.link(format!("{APP_LICENSE} license")).clicked() {
                    self.open_document(ui.ctx(), Document::License);
                }
            });
            if cfg!(feature = "mobile-bundled") {
                ui.label("Includes libmobile under LGPL-3.0-or-later.");
            }
        });
    }
}

pub(super) const CONDITION_SYNTAX: &str = "Breakpoint conditions";
pub(super) const CHEAT_FORMATS: &str = "Cheat codes";

/// Keep contextual help inside the modal that requested it. A second
/// window could open behind the modal when egui embeds child viewports.
pub(super) fn guide_topic(ui: &mut Ui, title: &'static str, height: f32) {
    let guide = guide();
    let Some(index) = guide.section(title) else {
        ui.label("See vibeEmu Help.");
        return;
    };
    egui::Frame::group(ui.style())
        .fill(ui.visuals().extreme_bg_color)
        .inner_margin(8)
        .corner_radius(2)
        .show(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt(title)
                .min_scrolled_height(40.0)
                .max_height(height)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    guide.draw(ui, index, &Find::default(), None, None);
                });
        });
}

fn guide() -> std::sync::Arc<Book> {
    static GUIDE: std::sync::OnceLock<std::sync::Arc<Book>> = std::sync::OnceLock::new();
    GUIDE
        .get_or_init(|| std::sync::Arc::new(Book::new(Document::Guide)))
        .clone()
}

/// A single document window keeps Find and navigation consistent. Opening the
/// same document twice preserves the reader's place and search.
pub(super) struct Reader {
    pub(super) document: Document,
    book: std::sync::Arc<Book>,
    find: Find,
    page: usize,
    reset_scroll: bool,
}

impl Reader {
    pub(super) fn new(document: Document) -> Self {
        Self {
            document,
            book: if document == Document::Guide {
                guide()
            } else {
                std::sync::Arc::new(Book::new(document))
            },
            find: Find::default(),
            page: 0,
            reset_scroll: true,
        }
    }

    pub(super) fn contents(&mut self, ui: &mut Ui) -> bool {
        let ctx = ui.ctx().clone();
        let find_key = egui::KeyboardShortcut::new(Modifiers::COMMAND, Key::F);
        let mut find = shortcuts::consume(&ctx, find_key.modifiers, find_key.logical_key);
        let close = desktop::footer(ui, |ui| {
            find |= ui
                .button("Find…")
                .on_hover_text(ctx.format_shortcut(&find_key))
                .clicked();
            if ui
                .button("Copy all")
                .on_hover_text("Copy the complete document as plain text")
                .clicked()
            {
                ctx.copy_text(self.document.body().to_owned());
            }
        });
        if find {
            self.find.focus();
        }
        // Align the two navigation pairs, including with a wider system font.
        let last = if self.document == Document::Notices {
            "License text"
        } else {
            "Done"
        };
        let gap = ui.spacing().item_spacing.x;
        let arrows = 2.0 * (16.0 + 2.0 * ui.spacing().button_padding.x + gap);
        let fields =
            (ui.available_width() - arrows - gap - desktop::button_width(ui, &[last], 0.0))
                .floor()
                .clamp(120.0, 420.0);
        if let Some(result) = self.find.controls(ui, &self.book, fields) {
            self.page = result.page;
        }
        let start = self.navigation(ui, fields);
        let target = self.find.take_target();
        let bottom = ui.available_size();
        egui::Frame::group(ui.style())
            .fill(ui.visuals().extreme_bg_color)
            .inner_margin(8)
            .corner_radius(2)
            .show(ui, |ui| {
                ui.set_min_size((bottom - egui::Vec2::splat(18.0)).max(egui::Vec2::ZERO));
                let mut scroll = egui::ScrollArea::vertical()
                    .id_salt(self.document.title())
                    .auto_shrink([false, false]);
                if std::mem::take(&mut self.reset_scroll) {
                    scroll = scroll.vertical_scroll_offset(0.0);
                }
                scroll.show(ui, |ui| {
                    if let Some(page) = self.book.draw(ui, self.page, &self.find, target, start) {
                        self.go_to_section(page);
                    }
                    if self.document == Document::Author {
                        ui.separator();
                        ui.horizontal_wrapped(|ui| {
                            for (name, url) in [
                                ("SameBoy", "https://sameboy.github.io/"),
                                ("BGB", "https://bgb.bircd.org/"),
                                ("mGBA", "https://mgba.io/"),
                                ("Emulicious", "https://emulicious.net/"),
                            ] {
                                ui.hyperlink_to(name, url);
                            }
                        });
                    }
                });
            });
        close
    }

    fn go_to_section(&mut self, page: usize) {
        self.page = page;
        self.reset_scroll = true;
        self.find.reposition(page, 0);
    }

    fn navigation(&mut self, ui: &mut Ui, width: f32) -> Option<usize> {
        if self.book.titles.len() <= 1 {
            return None;
        }
        let mut start = None;
        let old = self.page;
        ui.horizontal(|ui| {
            let has_license = self.document == Document::Notices;
            desktop::dropdown(ui, "Section", width, &mut self.page, &self.book.titles);
            let last = self.book.titles.len() - 1;
            for (icon, enabled, tooltip) in [
                (desktop::Icon::Previous, self.page != 0, "Previous section"),
                (desktop::Icon::Next, self.page < last, "Next section"),
            ] {
                if desktop::step_button(ui, icon, enabled, tooltip).clicked() {
                    if icon == desktop::Icon::Previous {
                        self.page -= 1;
                    } else {
                        self.page += 1;
                    }
                }
            }
            if has_license {
                let block = self.book.license_start(self.page);
                if ui
                    .add_enabled(block.is_some(), egui::Button::new("License text"))
                    .on_hover_text("Skip to the license in this section")
                    .clicked()
                {
                    start = block;
                }
            }
        });
        if self.page != old {
            self.go_to_section(self.page);
        } else if let Some(block) = start {
            self.find.reposition(self.page, block);
        }
        start
    }
}
