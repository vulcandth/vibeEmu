//! Notifications use existing chrome or the bars around the picture. Never
//! add a panel, reserve input, resize the image or paint into the LCD.
use super::*;
use egui::{Align2, FontId, Rect, pos2};

const GOLD: Color32 = Color32::from_rgb(255, 208, 113);
const INK: Color32 = Color32::from_rgb(29, 38, 55);

fn margin(area: Rect, lcd: Rect) -> Option<Rect> {
    let below = area.bottom() - lcd.bottom();
    let side = area.right() - lcd.right();
    if below >= 58. && area.width() >= 174. {
        let center = pos2(area.center().x, lcd.bottom() + below * 0.5);
        Some(Rect::from_center_size(
            center,
            vec2((area.width() - 12.).min(338.), 50.),
        ))
    } else if side >= 84. && area.height() >= 104. {
        let width = (side - 12.).min(288.);
        let height = if width >= 174. { 50. } else { 92. };
        let right = area.right() - ((side - width) * 0.5).clamp(6., 24.);
        Some(Rect::from_min_size(
            pos2(right - width, area.bottom() - height - 6.),
            vec2(width, height),
        ))
    } else if below >= desktop::BAR + 4. && area.width() >= 110. {
        Some(Rect::from_center_size(
            pos2(area.center().x, lcd.bottom() + below * 0.5),
            vec2((area.width() - 8.).min(338.), desktop::BAR),
        ))
    } else {
        None
    }
}

impl Panel {
    pub fn has_notice(&self) -> bool {
        self.notice.is_some() || self.indicator.is_some()
    }

    // At an exact fit with the status bar hidden there is no safe space for
    // a banner. A native title change also works for picture-only windows.
    pub fn title_fallback(&self, ctx: &egui::Context, status: bool) {
        let title = self
            .notice
            .as_ref()
            .map(|(n, _)| n)
            .or(self.indicator.as_ref())
            .filter(|_| !status)
            .map(|n| n.message.as_str());
        let id = egui::Id::unique("achievement-title");
        let changed = ctx.data_mut(|data| {
            let current = data.get_temp::<String>(id);
            if current.as_deref() == title {
                return false;
            }
            if let Some(title) = title {
                data.insert_temp(id, title.to_owned());
            } else {
                data.remove::<String>(id);
            }
            true
        });
        if changed {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.map_or_else(
                || APP_NAME.to_owned(),
                |text| format!("{text} — {APP_NAME}"),
            )));
        }
    }

    pub fn draw_in_margin(&mut self, ui: &Ui, area: Rect, lcd: Rect) {
        if self.has_notice()
            && let Some(rect) = margin(area.intersect(ui.clip_rect()), lcd)
        {
            self.draw_notice(ui, rect);
        }
    }

    pub fn draw_notice(&mut self, ui: &Ui, area: Rect) {
        let (notice, left) = if let Some((notice, until)) = &self.notice {
            (notice, until.saturating_duration_since(Instant::now()))
        } else if let Some(indicator) = &self.indicator {
            (indicator, NOTICE_TIME)
        } else {
            return;
        };
        let area = area.intersect(ui.clip_rect());
        if area.width() < 26. || area.height() < 18. {
            return;
        }
        if left.is_zero() {
            return;
        }
        let remaining = (left.as_secs_f32() / NOTICE_TIME.as_secs_f32()).min(1.);
        let compact = area.height() < 44.;
        let stacked = !compact && area.width() < 174.;
        let size = if compact {
            vec2(area.width().min(410.), 22.)
        } else {
            area.size()
        };
        let rect = Rect::from_center_size(area.center(), size).intersect(area);
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, if compact { 5. } else { 9. }, INK);
        let mut content = rect.shrink2(vec2(if compact { 4. } else { 7. }, 1.));
        if let Some(unlock) = &notice.unlock {
            let dim = if compact { 18. } else { 36. };
            let center = if stacked {
                pos2(rect.center().x, rect.top() + 24.)
            } else {
                pos2(content.left() + dim * 0.5, rect.center().y)
            };
            self.badges.paint(
                ui,
                Rect::from_center_size(center, vec2(dim, dim)),
                &unlock.badge,
                true,
                true,
            );
            if stacked {
                content.min.y = center.y + dim * 0.5 + 2.;
            } else {
                content.min.x += dim + 6.;
            }
        }
        let label = |bounds: Rect, text: &str, color: Color32, size: f32, rows: usize| {
            if bounds.width() < 8. {
                return;
            }
            let mut job = egui::text::LayoutJob::simple(
                text.into(),
                FontId::proportional(size),
                color,
                bounds.width(),
            );
            job.wrap.max_rows = rows;
            job.halign = if stacked { Align::Center } else { Align::Min };
            let galley = painter.layout_job(job);
            let anchor = if stacked {
                bounds.center()
            } else {
                bounds.left_center()
            };
            let alignment = if stacked {
                Align2::CENTER_CENTER
            } else {
                Align2::LEFT_CENTER
            };
            // Centered rows already have a negative origin in the galley.
            // Translate the actual bounds, not the layout's reference point.
            let origin =
                alignment.anchor_size(anchor, galley.size()).min - galley.rect.min.to_vec2();
            painter.galley(origin, galley, color);
        };
        if let Some(unlock) = &notice.unlock {
            if compact {
                let pts = format!("{} pts", unlock.points);
                let width = painter
                    .layout_no_wrap(pts.clone(), FontId::proportional(12.), GOLD)
                    .size()
                    .x;
                if content.width() > width + 68. {
                    content.max.x -= 3.;
                    painter.text(
                        content.right_center(),
                        Align2::RIGHT_CENTER,
                        pts,
                        FontId::proportional(12.),
                        GOLD,
                    );
                    content.max.x -= width + 7.;
                }
                let prefix = "Unlocked";
                let font = FontId::proportional(12.);
                let tag = painter
                    .layout_no_wrap(prefix.into(), font.clone(), GOLD)
                    .size()
                    .x;
                if content.width() > tag + 68. {
                    painter.text(
                        content.left_center(),
                        Align2::LEFT_CENTER,
                        prefix,
                        font,
                        GOLD,
                    );
                    content.min.x += tag + 6.;
                }
                label(content, &unlock.title, Color32::WHITE, 13., 1);
            } else {
                let meta = if content.width() >= 112. {
                    format!("Unlocked · {} pts", unlock.points)
                } else {
                    format!("{} pts", unlock.points)
                };
                let mut heading = content;
                heading.max.y = heading.min.y + if stacked { 15. } else { 21. };
                label(heading, &meta, GOLD, 12., 1);
                content.min.y = heading.max.y - 2.;
                content.max.y -= if stacked { 3. } else { 5. };
                label(
                    content,
                    &unlock.title,
                    Color32::WHITE,
                    if stacked { 12. } else { 14. },
                    if stacked { 2 } else { 1 },
                );
            }
        } else {
            label(
                content,
                &notice.message,
                Color32::WHITE,
                13.,
                if compact {
                    1
                } else if stacked {
                    5
                } else {
                    2
                },
            );
        }
        // A quiet countdown keeps a burst of unlocks distinguishable.
        if notice.indicator {
            return;
        }
        let start = rect.left_bottom() + vec2(5., -2.);
        painter.rect_filled(
            Rect::from_min_size(start, vec2((rect.width() - 10.) * remaining, 1.5)),
            1.,
            GOLD,
        );
        ui.ctx().request_repaint_after(Duration::from_millis(50));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn popup_fits_outside_both_native_picture_shapes() {
        for (w, h) in [(160., 144.), (256., 224.)] {
            for extra_x in [0., 16., 60., 84., 120., 180., 300., 600.] {
                for extra_y in [0., 20., 28., 58., 160.] {
                    let lcd = Rect::from_min_size(pos2(extra_x, extra_y), vec2(w, h));
                    let area = lcd.expand2(vec2(extra_x, extra_y));
                    if let Some(bounds) = margin(area, lcd) {
                        assert!(area.contains_rect(bounds));
                        assert!(!bounds.intersects(lcd));
                    } else {
                        assert!(extra_x < 84. && extra_y < 28.);
                    }
                }
            }
        }
    }
}
