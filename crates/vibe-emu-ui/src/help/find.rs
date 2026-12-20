//! Locate matches across all sections, using byte offsets into the original
//! blocks. Cursor positions are converted to characters only when scrolling.
use super::{Book, Key, Modifiers, Ui, desktop, egui, shortcuts};
use egui::{Color32, TextFormat, text::LayoutJob};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Hit {
    pub page: usize,
    pub block: usize,
    pub offset: usize,
}

#[derive(Default)]
pub(super) struct Find {
    pub open: bool,
    focus: bool,
    query: String,
    matches: Vec<Hit>,
    current: Option<usize>,
    start: usize,
    target: Option<Hit>,
}

impl Find {
    pub fn focus(&mut self) {
        self.open = true;
        self.focus = true;
    }

    fn search(&mut self, book: &Book) {
        self.matches.clear();
        self.start = 0;
        let query = self.query.to_ascii_lowercase();
        if !query.is_empty() {
            for (page, blocks) in book.pages.iter().enumerate() {
                for (block, paragraph) in blocks.iter().enumerate() {
                    // ASCII folding preserves byte offsets even in notices with
                    // non-ASCII names, punctuation or license text.
                    let lower = paragraph.text.to_ascii_lowercase();
                    self.matches
                        .extend(lower.match_indices(&query).map(|(offset, _)| Hit {
                            page,
                            block,
                            offset,
                        }));
                }
            }
        }
        self.target = self.matches.first().copied();
        self.current = self.target.map(|_| 0);
    }

    /// Browsing to a different section detaches the match counter. The next
    /// search starts from that position, even when this page has no matches.
    pub fn reposition(&mut self, page: usize, block: usize) {
        self.current = None;
        self.target = None;
        self.start = self
            .matches
            .partition_point(|h| (h.page, h.block) < (page, block));
    }

    fn step(&mut self, forward: bool) {
        let count = self.matches.len();
        if count > 0 {
            let index = if forward {
                self.current.map_or(self.start, |i| i + 1)
            } else {
                self.current.unwrap_or(self.start) + count - 1
            } % count;
            self.current = Some(index);
            self.target = Some(self.matches[index]);
        }
    }

    pub fn take_target(&mut self) -> Option<Hit> {
        self.target.take()
    }

    pub fn controls(&mut self, ui: &mut Ui, book: &Book, fields: f32) -> Option<Hit> {
        if !self.open {
            return None;
        }
        let ctx = ui.ctx().clone();
        let keys = !egui::Popup::is_any_open(&ctx);
        let mut close = keys && shortcuts::consume(&ctx, Modifiers::NONE, Key::Escape);
        let mut previous = keys
            && (shortcuts::consume(&ctx, Modifiers::SHIFT, Key::Enter)
                || shortcuts::consume(&ctx, Modifiers::SHIFT, Key::F3));
        let mut next = keys
            && (shortcuts::consume(&ctx, Modifiers::NONE, Key::Enter)
                || shortcuts::consume(&ctx, Modifiers::NONE, Key::F3));
        ui.horizontal(|ui| {
            let width = (fields - 84.0 - ui.spacing().item_spacing.x).max(36.0);
            let search = ui.add(
                desktop::entry(&mut self.query)
                    .desired_width(width)
                    .hint_text("Find in document"),
            );
            if std::mem::take(&mut self.focus) {
                desktop::focus_and_select(&search, &self.query);
            }
            if search.changed() {
                self.search(book);
            }
            let any = !self.matches.is_empty();
            let count = if let Some(current) = self.current {
                format!("{} of {}", current + 1, self.matches.len())
            } else if any {
                desktop::count(self.matches.len(), "match", "matches")
            } else if self.query.is_empty() {
                String::new()
            } else {
                "No matches".to_owned()
            };
            ui.add_sized([84.0, 22.0], egui::Label::new(count).truncate());
            previous |= desktop::step_button(
                ui,
                desktop::Icon::Previous,
                any,
                "Previous match (Shift+Enter)",
            )
            .clicked();
            next |=
                desktop::step_button(ui, desktop::Icon::Next, any, "Next match (Enter)").clicked();
            close |= ui
                .button("Done")
                .on_hover_text("Hide Find (Escape)")
                .clicked();
            if close {
                search.surrender_focus();
            } else if previous || next {
                self.step(next);
                search.request_focus();
            }
        });
        if close {
            self.open = false;
            self.target = None;
        }
        self.target
    }

    pub fn highlight(
        &self,
        page: usize,
        block: usize,
        text: &str,
        format: TextFormat,
    ) -> LayoutJob {
        let mut job = LayoutJob::default();
        let mut end = 0;
        if self.open {
            let first = self
                .matches
                .partition_point(|hit| (hit.page, hit.block) < (page, block));
            for (index, hit) in self
                .matches
                .iter()
                .enumerate()
                .skip(first)
                .take_while(|(_, hit)| (hit.page, hit.block) == (page, block))
            {
                if hit.offset > end {
                    job.append(&text[end..hit.offset], 0.0, format.clone());
                }
                let mut selected = format.clone();
                selected.background = if Some(index) == self.current {
                    Color32::from_rgb(255, 169, 59)
                } else {
                    Color32::from_rgb(255, 236, 147)
                };
                selected.color = Color32::from_gray(23);
                end = hit.offset + self.query.len();
                job.append(&text[hit.offset..end], 0.0, selected);
            }
        }
        if end < text.len() {
            job.append(&text[end..], 0.0, format);
        }
        job
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::help::Document;

    #[test]
    fn manual_navigation_restarts_at_the_current_section() {
        let book = Book::new(Document::Notices);
        let mut find = Find {
            query: "license".to_owned(),
            ..Default::default()
        };
        find.search(&book);
        let page = 4;
        find.reposition(page, 0);
        assert_eq!(find.current, None);
        assert!(find.take_target().is_none());
        find.step(true);
        assert_eq!(find.take_target().unwrap().page, page);
        find.reposition(page, 0);
        find.step(false);
        assert!(find.take_target().unwrap().page < page);
        find.reposition(0, 0);
        find.step(false);
        assert_eq!(find.take_target(), find.matches.last().copied());
    }

    #[test]
    fn search_reaches_the_end_and_wraps_in_both_directions() {
        let book = Book::new(Document::Notices);
        let mut find = Find::default();
        find.focus();
        for query in [
            "Lior Halphon",
            "LIBMOBILE",
            "egui ",
            "COPYRIGHT",
            "zlib",
            "©",
        ] {
            find.query = query.to_owned();
            find.search(&book);
            let first = find.take_target().expect(query);
            find.step(false);
            let last = find.take_target().unwrap();
            assert!(last.page >= first.page);
            let block = &book.pages[last.page][last.block];
            assert!(block.text[last.offset..last.offset + query.len()].eq_ignore_ascii_case(query));
            let job = find.highlight(last.page, last.block, &block.text, Default::default());
            assert_eq!(job.text, block.text);
            find.step(true);
            assert_eq!(find.take_target(), Some(first));
        }
        find.query.clear();
        find.search(&book);
        find.step(true);
        assert!(find.take_target().is_none());
    }
}
