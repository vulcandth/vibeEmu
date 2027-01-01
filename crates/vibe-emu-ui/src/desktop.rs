//! Shared spacing, typography and small command artwork for desktop windows.
use eframe::egui::{
    self, Atom, Color32, CornerRadius, FontId, Margin, Rect, Shape, Stroke, Style, TextStyle, Ui,
    vec2,
};

mod controls;
#[cfg(any(target_os = "macos", test))]
pub mod edit;
mod grid;
mod zoom;
pub use controls::{
    actions, choice, dialog_button, dropdown, entry, field_label, field_width, labeled,
    labeled_column, modal, navigation_key, options, readout, step_button, submitted, toolbar,
    trailing_button, triangle, widget_key,
};
pub use grid::{GridCursor, move_row};
pub use zoom::{ImageView, Zoom};
pub mod menu;
pub mod paths;
pub mod renderer;
pub mod table;
pub mod window;
pub use window::{Window, footer};

/// Keep singular counts consistent in the status bar, inspectors and dialogs.
pub fn count(n: impl std::fmt::Display + PartialEq + From<u8>, one: &str, many: &str) -> String {
    let unit = if n == 1u8.into() { one } else { many };
    format!("{n} {unit}")
}

/// Leave ordinary controls static. A player can select and copy a
/// diagnostic to include it in a report.
pub fn error(ui: &mut Ui, text: impl Into<String>) {
    let message = egui::RichText::new(text).color(ui.visuals().error_fg_color);
    ui.add(egui::Label::new(message).selectable(true));
}

pub const PROPERTY_GAP: f32 = 16.0;

/// Keep the control column aligned across grids separated by headings or help text.
pub fn label_width(ui: &Ui, labels: &[&str]) -> f32 {
    labels
        .iter()
        .map(|label| text_width(ui, TextStyle::Body, label).ceil())
        .fold(0.0, f32::max)
}

/// Share a label width across related settings, including when the
/// user changes a selection and a different set of controls appears.
#[derive(Clone, Copy)]
pub struct PropertyColumns(f32);

impl PropertyColumns {
    pub fn new(ui: &Ui, labels: &[&str]) -> Self {
        Self(
            labels
                .iter()
                .map(|s| controls::field_width(ui, s))
                .fold(0.0, f32::max),
        )
    }

    pub fn grid(self, id: &str) -> egui::Grid {
        properties(id).min_col_width(self.0)
    }

    pub fn field_offset(self) -> f32 {
        self.0 + PROPERTY_GAP
    }
}

/// Consistent columns for labeled settings, device controls and information.
pub fn properties(id: &str) -> egui::Grid {
    egui::Grid::new(id)
        .num_columns(2)
        .spacing([PROPERTY_GAP, 6.0])
        .min_row_height(23.0)
}

pub const APP_ID: &str = "com.vibeemu.vibeemu";
pub const BAR: f32 = 24.0;
pub const DEVELOP: egui::Vec2 = egui::vec2(1100.0, 760.0);
pub const MIN_WIDTH: f32 = 320.0;

/// Convert the core’s packed 0xRRGGBB colors for every LCD and tile view.
pub fn rgb(pixel: u32) -> Color32 {
    Color32::from_rgb((pixel >> 16) as u8, (pixel >> 8) as u8, pixel as u8)
}

/// Shared trace colors with separate contrast targets for light and dark plots.
#[derive(Clone, Copy)]
pub enum TraceColor {
    Lime,
    Violet,
    Cyan,
    Amber,
    Pink,
}

impl TraceColor {
    pub fn ink(self, ui: &Ui) -> Color32 {
        self.color(ui.visuals().dark_mode)
    }

    pub fn color(self, dark_mode: bool) -> Color32 {
        let (light, dark) = match self {
            Self::Lime => ([65, 118, 0], [153, 224, 88]),
            Self::Violet => ([85, 55, 160], [177, 150, 255]),
            Self::Cyan => ([0, 108, 135], [99, 212, 229]),
            Self::Amber => ([143, 102, 0], [255, 202, 80]),
            Self::Pink => ([166, 48, 107], [255, 137, 199]),
        };
        let [r, g, b] = if dark_mode { dark } else { light };
        Color32::from_rgb(r, g, b)
    }
}

/// Use identical alternating rows in data tables and inspector lists.
pub fn stripe(ui: &Ui, row: usize) -> Color32 {
    if row.is_multiple_of(2) {
        ui.visuals().faint_bg_color
    } else {
        Color32::TRANSPARENT
    }
}

/// Paint row-wide hover and selection even when only one cell has text.
pub fn paint_row(ui: &Ui, row: usize, response: &egui::Response, selected: bool) {
    let fill = if selected {
        ui.visuals().selection.bg_fill
    } else if response.hovered() {
        ui.visuals().widgets.hovered.weak_bg_fill
    } else {
        stripe(ui, row)
    };
    ui.painter().rect_filled(response.rect, 0, fill);
}

/// Use the same font and unwrapped advance for labels, controls and menus.
pub fn text_width(ui: &Ui, style: TextStyle, text: &str) -> f32 {
    let font = style.resolve(ui.style());
    ui.fonts_mut(|f| {
        f.layout_no_wrap(text.to_owned(), font, Color32::WHITE)
            .size()
            .x
    })
}

/// Size compact layouts relative to the current font. Increasing text size
/// should make a toolbar reclaim its padding just like narrowing a window.
pub fn width_in_ems(ui: &Ui, width: f32) -> f32 {
    width / TextStyle::Button.resolve(ui.style()).size
}

/// In a wrapping toolbar the whole next line may be available, but using
/// it for optional details would take a row away from the view below.
pub fn fits_inline(ui: &Ui, label: &str) -> bool {
    text_width(ui, TextStyle::Body, label).ceil() <= ui.available_rect_before_wrap().width()
}

/// Measure the widest caption in a group so a translated or wider system
/// font does not shift the last button in a column.
pub fn button_width(ui: &Ui, labels: &[&str], minimum: f32) -> f32 {
    let pad = 2.0 * ui.spacing().button_padding.x;
    labels
        .iter()
        .map(|text| text_width(ui, TextStyle::Button, text).ceil() + pad)
        .fold(minimum, f32::max)
}

/// Space for a flexible field followed by a row of buttons. Measure with
/// this toolbar's font, padding and spacing, including compact layouts.
pub fn room_before_buttons(ui: &Ui, labels: &[&str]) -> f32 {
    let buttons = labels
        .iter()
        .map(|label| button_width(ui, &[label], 0.0) + ui.spacing().item_spacing.x)
        .sum::<f32>();
    ui.available_rect_before_wrap().width() - buttons
}

/// Include the trigger arrow when reserving a stable width for a selection.
pub fn dropdown_width<T, S: AsRef<str>, const N: usize>(
    ui: &Ui,
    choices: &[(T, S); N],
    minimum: f32,
) -> f32 {
    let labels = choices.each_ref().map(|(_, label)| label.as_ref());
    let arrow = ui.spacing().icon_width + ui.spacing().icon_spacing;
    (button_width(ui, &labels, 0.0) + arrow).max(minimum)
}

/// Insets owned by the emulator window. AppKit owns its own menu bar.
#[derive(Clone, Copy)]
pub struct Chrome {
    pub menu: bool,
    pub status: bool,
    min_width: f32,
}

impl Chrome {
    pub fn normal(native_menu: bool, status: bool) -> Self {
        Self {
            menu: !native_menu,
            status,
            min_width: MIN_WIDTH,
        }
    }

    /// The detached preview has one bar for docking and playback.
    pub const PREVIEW: Self = Self {
        menu: false,
        status: true,
        min_width: MIN_WIDTH,
    };

    /// In a picture-only window no in-window menus or status fields
    /// compete with the Game Boy for the available width.
    pub const PICTURE: Self = Self {
        menu: false,
        status: false,
        min_width: 160.0,
    };

    pub fn height(self) -> f32 {
        BAR * (u8::from(self.menu) + u8::from(self.status)) as f32
    }
    pub fn play_size(self, (w, h): (usize, usize), scale: usize) -> egui::Vec2 {
        vec2((w * scale) as f32, (h * scale) as f32 + self.height()).max(vec2(self.min_width, 0.0))
    }
    pub fn min_size(self) -> egui::Vec2 {
        vec2(self.min_width, 144.0 + self.height())
    }
}

/// Keep separators *inside* the requested height. A single extra point of
/// outer margin can turn a full 2× picture into a centered 1× picture.
pub fn menu_panel(ui: &mut Ui, draw: impl FnOnce(&mut Ui)) {
    egui::Panel::top("menu_bar")
        .show_separator_line(false)
        .frame(egui::Frame::NONE.fill(ui.visuals().panel_fill))
        .show(ui, draw);
}

pub fn status_panel(ui: &mut Ui, draw: impl FnOnce(&mut Ui)) {
    egui::Panel::bottom("status_bar")
        .show_separator_line(false)
        .frame(egui::Frame::NONE.fill(ui.visuals().panel_fill))
        .exact_size(BAR)
        .show(ui, |ui| {
            // A 2× player can be narrower than 24 em with the Mac type
            // scale. Use the small system size for this bar alone.
            if width_in_ems(ui, ui.available_width()) < 24.0 {
                let small = TextStyle::Small.resolve(ui.style()).size;
                typography(ui.style_mut(), small);
            }
            draw(ui);
        });
}

pub fn fit(area: egui::Vec2, (width, height): (usize, usize), integer: bool) -> f32 {
    let fit = (area.x / width as f32).min(area.y / height as f32);
    // Fractional monitor scales can leave a fraction of a point unused.
    if integer && fit >= 1.0 {
        (fit + 0.001).floor()
    } else {
        fit.max(0.01)
    }
}

pub fn install(ctx: &egui::Context) {
    ctx.set_fonts(system_fonts().next().unwrap_or_default());
    let os = ctx.os();
    ctx.all_styles_mut(|s| style(s, os));
}

/// The app takes the first available face. Layout tests can exercise the
/// same list through the last fallback, even on a fully provisioned host.
/// Read installed fonts in place, without copying OS fonts into a build.
pub(super) fn system_fonts() -> impl Iterator<Item = egui::FontDefinitions> {
    use egui::FontFamily::{Monospace, Proportional};
    let (ui, code) = font_candidates();
    let read = |path| std::fs::read(path).ok().map(egui::FontData::from_owned);
    let mono = code.into_iter().find_map(read).map(std::sync::Arc::new);
    ui.into_iter()
        .filter_map(read)
        .map(|face| std::sync::Arc::new(interface_face(face)))
        .map(Some)
        .chain([None])
        .map(move |face| {
            let mut fonts = egui::FontDefinitions::default();
            for (family, data) in [(Proportional, face), (Monospace, mono.clone())] {
                if let Some(data) = data {
                    let id = format!("system-{family:?}");
                    fonts.font_data.insert(id.clone(), data);
                    fonts.families.entry(family).or_default().insert(0, id);
                }
            }
            fonts
        })
}

fn interface_face(face: egui::FontData) -> egui::FontData {
    // AppKit normally selects optical size and weight. The raw variable
    // font is rendered by egui, which doesn't get that selection for free.
    #[cfg(target_os = "macos")]
    {
        let mut face = face;
        face.tweak.coords.push(b"opsz", MAC_BODY);
        face.tweak.coords.push(b"wght", 440.0);
        face
    }
    #[cfg(not(target_os = "macos"))]
    face
}

fn font_candidates() -> (Vec<std::path::PathBuf>, Vec<std::path::PathBuf>) {
    #[cfg(windows)]
    let (ui, code) = {
        let root = std::env::var_os("WINDIR").map(std::path::PathBuf::from);
        let windows = |file: &str| {
            root.as_ref()
                .map(|r| r.join("Fonts").join(file))
                .into_iter()
                .collect()
        };
        (windows("segoeui.ttf"), windows("consola.ttf"))
    };
    #[cfg(target_os = "macos")]
    let (ui, code) = (
        vec![
            "/System/Library/Fonts/SFNS.ttf".into(),
            "/System/Library/Fonts/SFNSText.ttf".into(),
            "/System/Library/Fonts/LucidaGrande.ttc".into(),
        ],
        vec![
            "/System/Library/Fonts/SFNSMono.ttf".into(),
            "/System/Library/Fonts/Menlo.ttc".into(),
        ],
    );
    #[cfg(target_os = "linux")]
    let (ui, code) = {
        let paths = |names: &[&str]| {
            names
                .iter()
                .map(|file| std::path::Path::new("/usr/share/fonts").join(file))
                .collect()
        };
        (
            paths(&[
                "opentype/cantarell/Cantarell-Regular.otf",
                "truetype/ubuntu/Ubuntu-R.ttf",
                "truetype/noto/NotoSans-Regular.ttf",
                "truetype/dejavu/DejaVuSans.ttf",
            ]),
            paths(&[
                "truetype/ubuntu/UbuntuMono-R.ttf",
                "truetype/dejavu/DejaVuSansMono.ttf",
                "truetype/liberation2/LiberationMono-Regular.ttf",
            ]),
        )
    };
    #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
    let (ui, code) = (vec![], vec![]);
    (ui, code)
}

pub(crate) fn typography(s: &mut Style, body: f32) {
    for role in [TextStyle::Body, TextStyle::Button] {
        s.text_styles.insert(role, FontId::proportional(body));
    }
    s.text_styles
        .insert(TextStyle::Heading, FontId::proportional(body + 3.0));
    s.text_styles
        .insert(TextStyle::Monospace, FontId::monospace(body + 1.0));
    s.text_styles
        .insert(TextStyle::Small, FontId::proportional(body - 1.0));
}

const MAC_BODY: f32 = 14.0;

pub(crate) fn platform_typography(s: &mut Style, os: egui::os::OperatingSystem) {
    typography(
        s,
        if os == egui::os::OperatingSystem::Mac {
            MAC_BODY
        } else {
            13.0
        },
    );
}

fn style(s: &mut Style, os: egui::os::OperatingSystem) {
    platform_typography(s, os);
    // Static controls do not start a text-selection drag. Enable selection
    // where the text is the content (documents, diagnostics and About).
    s.interaction.selectable_labels = false;
    s.animation_time = 0.0; // The popup background must be opaque with its first row.
    s.spacing.button_padding = vec2(8.0, 2.0);
    s.spacing.interact_size.y = 22.0;
    s.spacing.item_spacing = vec2(6.0, 4.0);
    s.spacing.window_margin = Margin::same(12);
    // egui uses the popup frame for both menus and tooltips. Menu rows
    // supply their own inset. Tooltips need breathing room around the text.
    let em = s.text_styles[&TextStyle::Body].size;
    s.spacing.menu_margin = Margin::symmetric((em * 0.6).round() as i8, (em * 0.32).round() as i8);
    s.spacing.scroll = egui::style::ScrollStyle::solid();
    s.spacing.scroll.bar_width = 12.0;
    let v = &mut s.visuals;
    let dark = v.dark_mode;
    let color = |light: [u8; 3], night: [u8; 3]| {
        let [r, g, b] = if dark { night } else { light };
        Color32::from_rgb(r, g, b)
    };
    let text = color([28, 34, 40], [225, 229, 234]);
    let edge = color([182, 188, 196], [75, 80, 88]);
    let outline = color([133, 142, 153], [105, 114, 124]);
    let fill = color([249, 250, 252], [54, 59, 66]);
    let hover = color([223, 238, 253], [45, 68, 90]);
    let blue = color([0, 96, 176], [103, 186, 255]);
    v.panel_fill = color([240, 242, 245], [36, 39, 44]);
    v.window_fill = color([249, 250, 251], [40, 44, 50]);
    v.extreme_bg_color = color([255, 255, 255], [24, 27, 31]);
    v.text_edit_bg_color = Some(v.extreme_bg_color);
    v.faint_bg_color = color([233, 237, 242], [44, 48, 54]);
    v.weak_text_color = Some(color([83, 93, 105], [166, 176, 188]));
    v.hyperlink_color = blue;
    v.warn_fg_color = color([146, 83, 0], [255, 196, 101]);
    v.error_fg_color = color([175, 36, 49], [255, 134, 139]);
    v.selection.bg_fill = color([189, 220, 251], [30, 82, 128]);
    v.selection.stroke = Stroke::new(1.0, blue);
    v.window_stroke = Stroke::new(1.0, edge);
    v.menu_corner_radius = CornerRadius::same(3);
    v.window_corner_radius = CornerRadius::same(4);
    v.disabled_alpha = 0.52;
    v.slider_trailing_fill = true;
    let w = &mut v.widgets;
    w.noninteractive.bg_stroke = Stroke::new(1.0, edge);
    w.noninteractive.fg_stroke.color = text;
    for (widget, bg, border) in [
        (&mut w.inactive, fill, outline),
        (&mut w.hovered, hover, blue),
        (&mut w.open, hover, blue),
        (&mut w.active, v.selection.bg_fill, blue),
    ] {
        widget.bg_fill = bg;
        widget.weak_bg_fill = bg;
        widget.bg_stroke = Stroke::new(1.0, border);
        widget.fg_stroke.color = text;
        widget.expansion = 0.0;
        widget.corner_radius = CornerRadius::same(3);
    }
    // Slider tracks and scrollbar thumbs use the strong fill. Give them
    // sufficient contrast against both a white list and a gray panel.
    w.inactive.bg_fill = color([184, 193, 204], [84, 92, 102]);
    w.hovered.bg_fill = color([107, 160, 208], [98, 143, 184]);
}

pub fn focus_and_select(response: &egui::Response, value: &str) {
    response.request_focus();
    if let Some(mut state) = egui::TextEdit::load_state(&response.ctx, response.id) {
        state
            .cursor
            .set_char_range(Some(egui::text::CCursorRange::select_all_str(value)));
        state.store(&response.ctx, response.id);
    }
}

const MENU_MARGIN: Margin = Margin::symmetric(0, 2);

pub fn menu_frame(ui: &Ui) -> egui::Frame {
    egui::Frame::menu(ui.style()).inner_margin(MENU_MARGIN)
}

pub fn popup(s: &mut Style) {
    egui::containers::menu::menu_style(s);
    s.spacing.menu_margin = MENU_MARGIN;
    s.spacing.item_spacing = vec2(5.0, 0.0);
    s.spacing.interact_size.y = BAR;
    s.spacing.button_padding = vec2(8.0, 1.0);
    s.spacing.icon_width = 16.0;
    s.spacing.icon_spacing = 5.0;
    for w in [
        &mut s.visuals.widgets.hovered,
        &mut s.visuals.widgets.open,
        &mut s.visuals.widgets.active,
    ] {
        w.corner_radius = CornerRadius::same(2);
    }
}

pub fn bar_style(s: &mut Style) {
    egui::containers::menu::menu_style(s);
    s.spacing.menu_margin = MENU_MARGIN;
    s.spacing.interact_size.y = BAR;
    s.spacing.item_spacing = egui::Vec2::ZERO;
    s.spacing.button_padding = vec2(6.0, 0.0);
    for w in [
        &mut s.visuals.widgets.hovered,
        &mut s.visuals.widgets.open,
        &mut s.visuals.widgets.active,
    ] {
        w.corner_radius = CornerRadius::ZERO;
    }
}

/// Painted in logical points so a command has the same silhouette at each DPI.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Blank,
    Previous,
    Next,
    Open,
    Play,
    FastForward,
    Pause,
    Help,
    NextFrame,
    StepInto,
    StepOver,
    StepOut,
    RunTo,
    Breakpoint,
    Events,
    Profile,
    Trophy,
    Cheats,
    Check,
    Save,
    Camera,
    Speaker,
    Muted,
}

impl Icon {
    pub const SIZE: f32 = 16.0;

    /// A decorative icon next to a label without a second click target.
    pub fn show(self, ui: &mut Ui) {
        let (rect, _) = ui.allocate_exact_size(egui::Vec2::splat(Self::SIZE), egui::Sense::hover());
        self.paint(ui, rect, ui.visuals().text_color());
    }

    pub fn atom(self) -> Atom<'static> {
        Atom::paint(egui::Vec2::splat(Self::SIZE), move |ui, args| {
            self.paint(ui, args.rect, args.fallback_text_color);
        })
    }

    /// Prefer the caption to the decorative icon if a later control
    /// would otherwise move to a new row with this font.
    pub fn button_before<'a>(self, ui: &Ui, label: &'a str, reserve: f32) -> egui::Button<'a> {
        let gap = ui.spacing().icon_spacing;
        let full = button_width(ui, &[label], 0.0) + Self::SIZE + gap;
        if full + reserve <= ui.available_rect_before_wrap().width() {
            egui::Button::new((self.atom(), label)).gap(gap)
        } else {
            egui::Button::new(label)
        }
    }

    pub(super) fn paint(self, ui: &Ui, rect: Rect, fg: Color32) {
        let p = ui.painter();
        let pt = |x, y| rect.min + vec2(x, y);
        let block = |x, y, w, h, c| {
            p.rect_filled(Rect::from_min_size(pt(x, y), vec2(w, h)), 1.0, c);
        };
        let line = |a, b, c| {
            p.line_segment([a, b], Stroke::new(1.65, c));
        };
        let polygon = |points, c| {
            p.add(Shape::convex_polygon(points, c, Stroke::NONE));
        };
        let dark = ui.visuals().dark_mode;
        // All atom, menu and toolbar icons share this painter. Preserve
        // luminance and alpha so disabled details also work on light themes.
        let ink = |c: Color32| {
            if ui.is_enabled() {
                return c;
            }
            let [r, g, b, a] = c.to_array();
            let y = (54 * u16::from(r) + 183 * u16::from(g) + 19 * u16::from(b) + 128) >> 8;
            Color32::from_rgba_premultiplied(y as u8, y as u8, y as u8, a)
        };
        let blue = ui.visuals().hyperlink_color;
        let green = if dark {
            Color32::from_rgb(99, 213, 152)
        } else {
            Color32::from_rgb(19, 137, 77)
        };
        let amber = if dark {
            Color32::from_rgb(255, 190, 72)
        } else {
            Color32::from_rgb(206, 123, 17)
        };
        let red = if dark {
            Color32::from_rgb(255, 114, 125)
        } else {
            Color32::from_rgb(205, 45, 70)
        };
        let [fg, blue, green, amber, red] = [fg, blue, green, amber, red].map(ink);
        match self {
            Self::Blank => {}
            Self::Previous | Self::Next => {
                let (a, b) = if self == Self::Next {
                    (6.0, 10.0)
                } else {
                    (10.0, 6.0)
                };
                line(pt(a, 3.0), pt(b, 8.0), fg);
                line(pt(b, 8.0), pt(a, 13.0), fg);
            }
            Self::Check => {
                line(pt(2.5, 8.0), pt(6.0, 11.5), blue);
                line(pt(6.0, 11.5), pt(13.5, 4.0), blue);
            }
            Self::Open => {
                block(1.0, 2.0, 6.0, 4.0, amber);
                block(1.0, 4.0, 12.5, 9.5, amber);
                block(3.0, 5.0, 9.0, 6.0, Color32::WHITE);
                polygon(
                    vec![pt(3.5, 7.0), pt(15.5, 7.0), pt(13.0, 14.0), pt(1.0, 14.0)],
                    ink(Color32::from_rgb(248, 175, 54)),
                );
            }
            Self::Save => {
                block(1.5, 1.5, 13.0, 13.0, blue);
                block(4.0, 1.5, 7.0, 5.0, ink(ui.visuals().extreme_bg_color));
                block(4.0, 9.0, 8.0, 5.5, Color32::from_gray(222));
                block(8.5, 2.0, 1.5, 3.5, blue);
            }
            Self::Camera => {
                block(1.0, 4.0, 14.0, 9.0, fg);
                block(5.0, 2.0, 6.0, 3.0, fg);
                p.circle_filled(pt(8.0, 8.5), 3.5, ink(ui.visuals().extreme_bg_color));
                p.circle_filled(pt(8.0, 8.5), 2.0, blue);
            }
            Self::Speaker | Self::Muted => {
                block(1.0, 6.0, 4.0, 5.0, fg);
                polygon(
                    vec![pt(4.0, 6.0), pt(9.0, 2.0), pt(9.0, 14.5), pt(4.0, 11.0)],
                    fg,
                );
                if self == Self::Muted {
                    line(pt(11.0, 6.0), pt(15.0, 10.0), red);
                    line(pt(15.0, 6.0), pt(11.0, 10.0), red);
                } else {
                    line(pt(12.0, 5.0), pt(14.0, 8.0), blue);
                    line(pt(14.0, 8.0), pt(12.0, 11.0), blue);
                }
            }
            Self::FastForward => {
                for x in [1.0, 8.0] {
                    polygon(vec![pt(x, 2.5), pt(x + 7.0, 8.0), pt(x, 13.5)], green);
                }
            }
            Self::Play | Self::RunTo => {
                polygon(vec![pt(3.0, 2.0), pt(13.0, 8.0), pt(3.0, 14.0)], green);
                if self == Self::RunTo {
                    block(13.0, 2.0, 2.0, 12.0, fg);
                }
            }
            Self::Pause => {
                block(3.0, 2.0, 3.8, 12.0, amber);
                block(9.2, 2.0, 3.8, 12.0, amber);
            }
            Self::Help => {
                p.circle_filled(rect.center(), 7.0, blue);
                p.text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    "?",
                    FontId::proportional(13.0),
                    ink(ui.visuals().extreme_bg_color),
                );
            }
            Self::NextFrame => {
                block(1.0, 2.0, 14.0, 12.0, blue);
                block(2.5, 3.5, 11.0, 9.0, ink(ui.visuals().extreme_bg_color));
                polygon(vec![pt(6.0, 5.0), pt(11.0, 8.0), pt(6.0, 11.0)], blue);
            }
            Self::StepInto | Self::StepOut => {
                let arrow = |x, y| pt(x, if self == Self::StepOut { 16.0 - y } else { y });
                line(arrow(8.0, 1.5), arrow(8.0, 9.0), blue);
                polygon(
                    vec![arrow(3.5, 6.0), arrow(12.5, 6.0), arrow(8.0, 11.0)],
                    blue,
                );
                block(3.0, 13.0, 10.0, 2.0, fg);
            }
            Self::StepOver => {
                p.add(Shape::line(
                    vec![
                        pt(1.0, 9.0),
                        pt(3.0, 5.0),
                        pt(6.0, 3.5),
                        pt(9.0, 3.5),
                        pt(12.5, 6.0),
                    ],
                    Stroke::new(1.7, blue),
                ));
                polygon(vec![pt(8.2, 7.0), pt(14.2, 3.4), pt(14.0, 10.0)], blue);
                p.circle_filled(pt(8.0, 12.0), 2.1, fg);
            }
            Self::Breakpoint => {
                p.circle_filled(rect.center(), 5.0, red);
                p.circle_filled(pt(6.5, 6.5), 1.4, Color32::from_white_alpha(128));
            }
            Self::Events => {
                for (i, c) in [amber, blue, green].into_iter().enumerate() {
                    let y = 3.0 + 5.0 * i as f32;
                    line(
                        pt(1.0, y),
                        pt(15.0, y),
                        ink(ui.visuals().window_stroke.color),
                    );
                    block([3.0, 9.0, 6.0][i], y - 2.0, 4.0, 4.0, c);
                }
            }
            Self::Cheats => {
                for (x, edge) in [(5.0, 1.5), (11.0, 14.5)] {
                    line(pt(x, 4.0), pt(edge, 8.0), blue);
                    line(pt(edge, 8.0), pt(x, 12.0), blue);
                }
                line(pt(9.3, 2.5), pt(6.7, 13.5), fg);
            }
            Self::Trophy => {
                for x in [1.5, 14.5] {
                    let side = if x < 8.0 { 4.5 } else { 11.5 };
                    p.add(Shape::line(
                        vec![pt(side, 3.5), pt(x, 3.5), pt(x, 6.0), pt(side, 8.0)],
                        Stroke::new(1.25, amber),
                    ));
                }
                polygon(
                    vec![
                        pt(3.5, 1.5),
                        pt(12.5, 1.5),
                        pt(11.5, 7.5),
                        pt(8.0, 10.5),
                        pt(4.5, 7.5),
                    ],
                    amber,
                );
                block(7.0, 9.0, 2.0, 4.0, amber);
                block(4.0, 12.5, 8.0, 2.0, amber);
            }
            Self::Profile => {
                block(1.0, 8.5, 3.8, 5.5, blue);
                block(6.0, 2.0, 3.8, 12.0, green);
                block(11.0, 5.5, 3.8, 8.5, amber);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disabled_command_icons_are_grayscale_in_both_themes() {
        for visuals in [egui::Visuals::dark(), egui::Visuals::light()] {
            let ctx = egui::Context::default();
            ctx.set_visuals(visuals);
            for enabled in [true, false] {
                let mut output = ctx.run_ui(Default::default(), |ui| {
                    ui.horizontal(|ui| {
                        for icon in [
                            Icon::Open,
                            Icon::StepInto,
                            Icon::RunTo,
                            Icon::Breakpoint,
                            Icon::Profile,
                        ] {
                            ui.add_enabled(enabled, egui::Button::new(icon.atom()).frame(false));
                        }
                    });
                });
                output.textures_delta.clear();
                let mut colored = false;
                let mut painted = 0;
                for primitive in ctx.tessellate(output.shapes, output.pixels_per_point) {
                    if let egui::epaint::Primitive::Mesh(mesh) = primitive.primitive {
                        for vertex in mesh.vertices {
                            let [r, g, b, a] = vertex.color.to_array();
                            if a != 0 {
                                painted += 1;
                                colored |= r != g || r != b;
                            }
                        }
                    }
                }
                assert!(painted > 40);
                assert_eq!(colored, enabled);
            }
        }
    }

    #[test]
    fn counts_use_the_singular_only_for_one() {
        assert_eq!(count(0usize, "event", "events"), "0 events");
        assert_eq!(count(1u64, "event", "events"), "1 event");
        assert_eq!(count(3u32, "entry", "entries"), "3 entries");
    }

    #[test]
    fn fixed_scales_leave_the_whole_display_area() {
        for screen in [(160, 144), (256, 224)] {
            for n in 1..=6 {
                assert_eq!(
                    Chrome::PICTURE.play_size(screen, n),
                    vec2((screen.0 * n) as f32, (screen.1 * n) as f32)
                );
                for status in [false, true] {
                    for native_menu in [false, true] {
                        let chrome = Chrome::normal(native_menu, status);
                        let size = chrome.play_size(screen, n);
                        let bars =
                            if native_menu { 0.0 } else { BAR } + if status { BAR } else { 0.0 };
                        assert!(size.x >= (screen.0 * n) as f32);
                        assert_eq!(size.y - bars, (screen.1 * n) as f32);
                        assert_eq!(chrome.min_size().y - bars, 144.0);
                    }
                }
            }
        }
    }
}
