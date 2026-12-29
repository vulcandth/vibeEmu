//! Index the few constructs emitted by our own documentation and cargo-about
//! templates. In particular, fenced license text bypasses markup processing.
use super::{Document, Find, Ui, egui, find::Hit};
use egui::{TextStyle, text::CCursor};

#[derive(Debug, PartialEq, Eq)]
enum Kind {
    Heading,
    Subheading,
    Prose,
    Verbatim,
    Link(String),
    Section(usize),
}

pub(super) struct Block {
    kind: Kind,
    pub text: String,
}

impl Block {
    fn new(kind: Kind, text: impl Into<String>) -> Self {
        Self {
            kind,
            text: text.into(),
        }
    }

    fn style(&self, ui: &Ui) -> egui::TextFormat {
        let style = match self.kind {
            Kind::Heading => TextStyle::Heading,
            Kind::Verbatim => TextStyle::Monospace,
            _ => TextStyle::Body,
        };
        let mut font_id = style.resolve(ui.style());
        let color = match self.kind {
            Kind::Heading => {
                font_id.size += 4.0;
                ui.visuals().strong_text_color()
            }
            Kind::Subheading => {
                font_id.size += 2.0;
                ui.visuals().strong_text_color()
            }
            Kind::Link(_) | Kind::Section(_) => ui.visuals().hyperlink_color,
            _ => ui.visuals().text_color(),
        };
        egui::TextFormat {
            font_id,
            color,
            ..Default::default()
        }
    }
}

#[derive(Default)]
pub(super) struct Book {
    pub pages: Vec<Vec<Block>>,
    pub titles: Vec<(usize, String)>,
}

impl Book {
    pub fn new(document: Document) -> Self {
        let mut book = Self::default();
        let body = document.body().replace("\r\n", "\n");
        match document {
            Document::License => {
                book.start(document.title());
                book.push(Block::new(Kind::Verbatim, body));
            }
            Document::Author => {
                book.start(document.title());
                for text in body.split("\n\n") {
                    book.push(Block::new(Kind::Prose, text));
                }
            }
            Document::Guide => {
                for section in body.split("\n## ").skip(1) {
                    let (title, body) = section.split_once('\n').expect("a help topic has a body");
                    book.start(title);
                    for text in body.trim_matches('\n').split("\n\n") {
                        book.push(if let Some(heading) = text.strip_prefix("### ") {
                            Block::new(Kind::Subheading, heading)
                        } else if let Some(example) = text.strip_prefix("    ") {
                            Block::new(Kind::Verbatim, example.replace("\n    ", "\n"))
                        } else {
                            Block::new(Kind::Prose, text.replace('\n', " "))
                        });
                    }
                }
            }
            Document::Notices => book.notices(&body),
        }
        book
    }

    fn start(&mut self, title: &str) {
        self.titles.push((self.pages.len(), title.to_owned()));
        self.pages.push(vec![Block::new(Kind::Heading, title)]);
    }

    pub fn section(&self, title: &str) -> Option<usize> {
        self.titles
            .iter()
            .find_map(|(page, name)| (name == title).then_some(*page))
    }

    fn push(&mut self, block: Block) {
        self.pages
            .last_mut()
            .expect("a chapter must be open")
            .push(block);
    }

    fn notices(&mut self, body: &str) {
        let mut lines = body.lines().peekable();
        let mut parent = None;
        while let Some(line) = lines.next() {
            if let Some(title) = line.strip_prefix("## ") {
                parent = Some(self.pages.len());
                self.start(title);
            } else if let Some(title) = line.strip_prefix("### ") {
                let page = self.pages.len();
                if let Some(parent) = parent {
                    // The dependency index already includes a count for each
                    // license. Link each row to the first notice in its group.
                    let index = &mut self.pages[parent];
                    if let Some(entry) = index.iter_mut().find(|b| {
                        b.text == title
                            || b.text
                                .strip_prefix(title)
                                .is_some_and(|s| s.starts_with(" ("))
                    }) {
                        if entry.kind == Kind::Prose {
                            entry.kind = Kind::Section(page);
                        }
                    } else {
                        index.push(Block::new(Kind::Section(page), title));
                    }
                }
                self.start(title);
            } else if self.pages.is_empty() || line.is_empty() || line.starts_with("<a id=") {
                // The file header and internal anchors are replaced by navigation.
                continue;
            } else if line.starts_with("```") {
                let text = lines
                    .by_ref()
                    .take_while(|s| *s != "```")
                    .collect::<Vec<_>>()
                    .join("\n");
                self.push(Block::new(Kind::Verbatim, text));
            } else if let Some((name, url)) =
                line.strip_prefix("- [").and_then(|s| s.split_once("]("))
            {
                if url.starts_with("https://") && url.ends_with(')') {
                    self.push(Block::new(
                        Kind::Link(url[..url.len() - 1].to_owned()),
                        name,
                    ));
                } else {
                    // A count in the report's Rust dependency index.
                    let count = url.split_once(") ").map_or("", |(_, count)| count);
                    self.push(Block::new(Kind::Prose, format!("{name} {count}")));
                }
            } else if let Some(row) = line.strip_prefix('|') {
                if row.trim_start().starts_with("---") {
                    continue;
                }
                let cells = row
                    .trim_end_matches('|')
                    .split('|')
                    .map(|cell| prose(cell.trim()))
                    .collect::<Vec<_>>();
                self.push(Block::new(Kind::Prose, cells.join("  ·  ")));
            } else {
                let mut paragraph = line.to_owned();
                while lines.peek().is_some_and(|s| {
                    !s.is_empty() && !s.starts_with(['#', '|', '<']) && !s.starts_with("```")
                }) {
                    paragraph.push(' ');
                    paragraph.push_str(lines.next().unwrap());
                }
                self.push(Block::new(Kind::Prose, prose(&paragraph)));
            }
        }
        // Multiple packages can select the same SPDX license with distinct
        // copyright notices. Disambiguate sections with a package name.
        for ((_, title), blocks) in self.titles.iter_mut().zip(&self.pages) {
            let mut packages = blocks.iter().filter(|b| matches!(b.kind, Kind::Link(_)));
            if let Some(first) = packages.next() {
                let others = packages.count();
                let suffix = if others > 0 {
                    format!(" + {others}")
                } else {
                    String::new()
                };
                *title = format!("{title} · {}{suffix}", first.text);
            }
        }
    }

    pub fn license_start(&self, page: usize) -> Option<usize> {
        self.pages[page]
            .iter()
            .position(|b| b.kind == Kind::Verbatim)
    }

    pub fn draw(
        &self,
        ui: &mut Ui,
        page: usize,
        find: &Find,
        target: Option<Hit>,
        start: Option<usize>,
    ) -> Option<usize> {
        let mut jump = None;
        ui.spacing_mut().item_spacing.y = 8.0;
        for (index, block) in self.pages[page].iter().enumerate() {
            if block.kind == Kind::Subheading {
                ui.add_space(4.0);
            }
            let format = block.style(ui);
            let mut job = find.highlight(page, index, &block.text, format);
            job.wrap.max_width = ui.available_width();
            let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
            let response = match &block.kind {
                Kind::Link(url) => ui.hyperlink_to(galley.clone(), url),
                Kind::Section(section) => {
                    let link = ui.link(galley.clone());
                    if link.clicked() {
                        jump = Some(*section);
                    }
                    link
                }
                _ => ui.add(egui::Label::new(galley.clone()).selectable(true)),
            };
            if start == Some(index) {
                response.scroll_to_me_animation(
                    Some(egui::Align::Min),
                    egui::style::ScrollAnimation::none(),
                );
            }
            if let Some(hit) = target.filter(|hit| hit.page == page && hit.block == index) {
                let cursor = CCursor::new(block.text[..hit.offset].chars().count());
                let rect = galley
                    .pos_from_cursor(cursor)
                    .translate(response.rect.min.to_vec2());
                ui.scroll_to_rect_animation(
                    rect,
                    Some(egui::Align::Center),
                    egui::style::ScrollAnimation::none(),
                );
            }
        }
        jump
    }
}

fn prose(text: &str) -> String {
    // Only applies to explanatory text outside the legal notices.
    let mut text = text.replace('`', "");
    while let Some(start) = text.find('[')
        && let Some(end) = text[start..].find("](").map(|n| n + start)
        && let Some(close) = text[end..].find(')').map(|n| n + end)
    {
        text.replace_range(end..=close, "");
        text.remove(start);
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_example_in_the_condition_guide_parses() {
        let book = Book::new(Document::Guide);
        let topic = book
            .pages
            .iter()
            .find(|page| page[0].text == super::super::CONDITION_SYNTAX)
            .unwrap();
        let mut examples = 0;
        for block in topic.iter().filter(|block| block.kind == Kind::Verbatim) {
            for line in block.text.lines() {
                assert_eq!(line, line.trim());
                crate::ui::condition::Condition::parse(line).expect(line);
                examples += 1;
            }
        }
        assert!(matches!(topic[1].kind, Kind::Verbatim));
        assert!(examples >= 8);
    }

    #[test]
    fn help_renders_with_the_bundled_fonts() {
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(Default::default(), |ui| {
            let font = egui::TextStyle::Body.resolve(ui.style());
            let chars: std::collections::BTreeSet<_> = Document::Guide
                .body()
                .chars()
                .filter(|c| !c.is_ascii())
                .collect();
            for c in chars {
                assert!(
                    ui.fonts_mut(|fonts| fonts.has_glyph(&font, c)),
                    "Missing help glyph {c:?}"
                );
            }
        });
        out.textures_delta.clear();
    }

    #[test]
    fn indexes_link_to_their_sections_and_prose_reflows() {
        let book = Book::new(Document::Notices);
        let index = |name: &str| book.pages.iter().position(|p| p[0].text == name).unwrap();
        let mobile = &book.pages[index("libmobile")];
        assert!(mobile[1].text.contains("It selects bundled"));
        assert!(mobile[1].text.contains("mobile-system"));
        assert_eq!(mobile[2].kind, Kind::Section(index("Address parser")));
        assert_eq!(
            mobile[3].kind,
            Kind::Section(index("GNU Lesser General Public License v3"))
        );
        let rust = &book.pages[index("Rust dependencies")];
        for entry in &rust[2..] {
            let Kind::Section(page) = entry.kind else {
                panic!("Missing link for {}", entry.text)
            };
            assert!(entry.text.starts_with(&book.pages[page][0].text));
            assert!(book.license_start(page).is_some());
        }
    }

    #[test]
    fn every_notice_and_the_original_build_inputs_are_available_offline() {
        let source = Document::Notices.body().replace("\r\n", "\n");
        let book = Book::new(Document::Notices);
        let notices = book
            .pages
            .iter()
            .flatten()
            .filter(|block| block.kind == Kind::Verbatim)
            .map(|b| b.text.as_str())
            .collect::<Vec<_>>();
        assert!(notices.len() > 10);
        let sources = source
            .split("```text\n")
            .skip(1)
            .map(|s| s.split_once("\n```").unwrap().0)
            .collect::<Vec<_>>();
        assert_eq!(notices.len(), sources.len());
        for (body, source) in notices.into_iter().zip(sources) {
            assert_eq!(body, source);
        }
        for name in ["SameBoy", "libmobile", "egui ", "eframe ", "wgpu "] {
            assert!(
                book.pages
                    .iter()
                    .flatten()
                    .any(|b| b.text.starts_with(name)),
                "{name}"
            );
        }
        for document in [Document::Author, Document::Guide, Document::License] {
            assert!(!Book::new(document).pages.is_empty());
        }
        assert!(Document::Author.body().contains("I will never claim"));
        assert!(Document::License.body().contains("MIT License"));
    }
}
