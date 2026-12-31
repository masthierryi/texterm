//! The look of a terminal, inspired by Neovim (lazy.nvim, telescope, which-key, lualine,
//! bufferline, neo-tree): a single line height in everything, `theme.bg` in every bar,
//! panel and window, straight boxes of 1 px, the chosen line in reverse video, `[x]` and
//! `[ ]` indicators in text, a solid block for the mode and no shadow.
use super::{
    ButtonKind, IconStyle, Marker, RowLook, StyleParamSpec, TUI_SCHEMA, UiStyle, outline, table,
};
use crate::{config::Config, theme::Palette};
use egui::{
    Align2, Color32, FontId, Painter, Rect, Response, RichText, Sense, Shape, Stroke, Ui,
    layers::ShapeIdx, vec2,
};
use toml::Value;

pub struct Tui;

/// Writes ` title ` over the top border of `rect`, as in a window of Neovim.
fn border_title(painter: &Painter, rect: Rect, p: Palette, title: &str, font: FontId) {
    if title.is_empty() {
        return;
    }
    let galley = painter.layout_no_wrap(format!(" {title} "), font, p.accent);
    let pos = rect.left_top() + vec2(10., -galley.size().y * 0.5);
    painter.rect_filled(Rect::from_min_size(pos, galley.size()), 0., p.bg);
    painter.galley(pos, galley, p.accent);
}

impl UiStyle for Tui {
    fn schema(&self) -> &'static [StyleParamSpec] {
        TUI_SCHEMA
    }
    fn defaults(&self) -> toml::Table {
        table(&[
            ("style_decorations", Value::Boolean(true)),
            ("border_width", Value::Float(1.)),
            ("workspace_padding", Value::Float(0.)),
            ("padding_border", Value::Boolean(false)),
            // Fixed: a terminal has no round corners, window buttons in sight nor
            // elevation.
            ("corner_radius", Value::Integer(0)),
            ("pin_window_controls", Value::Boolean(false)),
            ("window_controls_side", Value::String("right".into())),
            ("panel_elevation", Value::Float(0.)),
        ])
    }
    fn themes(&self) -> ([&'static str; 2], bool) {
        (["Terminal Dark", "Terminal Light"], false)
    }
    fn button_radius(&self, _: &Config) -> u8 {
        0
    }
    fn visuals(&self, style: &mut egui::Style, p: Palette, c: &Config) {
        // One line of the grid for each control, with the text in its middle.
        let row = self.row_height(c);
        style.spacing.interact_size.y = row;
        style.spacing.button_padding.y = 1.;
        style.spacing.menu_margin = egui::Margin::symmetric(1, 2);
        let v = &mut style.visuals;
        // The windows use the background of the editor, and not a lighter box.
        v.window_fill = p.bg.to_opaque();
        v.panel_fill = Color32::TRANSPARENT;
        v.extreme_bg_color = p.bg;
        // The visuals of egui persist when the style changes: undoes what Modern put
        // there.
        v.weak_text_color = None;
        v.slider_trailing_fill = false;
        v.window_corner_radius = egui::CornerRadius::ZERO;
        v.menu_corner_radius = egui::CornerRadius::ZERO;
        v.window_shadow = egui::Shadow::NONE;
        v.popup_shadow = egui::Shadow::NONE;
        v.window_stroke = Stroke::new(1., p.border);
        for w in [
            &mut v.widgets.noninteractive,
            &mut v.widgets.inactive,
            &mut v.widgets.hovered,
            &mut v.widgets.active,
            &mut v.widgets.open,
        ] {
            w.corner_radius = egui::CornerRadius::ZERO;
            w.expansion = 0.;
        }
        // Reverse video for the title of the open menu, as a chosen entry.
        v.widgets.open.weak_bg_fill = p.accent;
        v.widgets.open.fg_stroke.color = p.bg;
    }
    fn paint_button(
        &self,
        painter: &Painter,
        rect: Rect,
        p: Palette,
        _: &Config,
        kind: ButtonKind,
        hovered: bool,
        selected: bool,
    ) {
        if hovered {
            painter.rect_filled(rect, 0, p.accent.gamma_multiply(0.25));
        }
        if selected {
            painter.rect_filled(rect.shrink(1.), 0, p.accent.gamma_multiply(0.2));
        }
        let edge = if kind == ButtonKind::Primary {
            p.accent
        } else {
            p.border
        };
        outline(painter, rect, 0, edge);
    }
    fn button_label(&self, label: &str) -> String {
        if label.starts_with('[') {
            label.to_owned()
        } else {
            format!("[{label}]")
        }
    }
    fn badge(&self, ui: &mut Ui, c: &Config, text: &str) -> Response {
        let label = RichText::new(text)
            .font(FontId::monospace(c.ui_font_size))
            .strong()
            .color(crate::theme::palette(c).accent);
        ui.add(
            egui::Label::new(label)
                .extend()
                .selectable(false)
                .sense(Sense::click()),
        )
        .on_hover_cursor(egui::CursorIcon::PointingHand)
    }
    /// The stretch of the mode: a solid rectangle in the highlight color, with the mode
    /// in upper case.
    fn mode_block(&self, ui: &mut Ui, c: &Config, text: &str) -> Response {
        let p = crate::theme::palette(c);
        let font = FontId::monospace(c.ui_font_size);
        let galley = ui.painter().layout_no_wrap(text.to_uppercase(), font, p.bg);
        let height = ui.available_height().max(galley.size().y + 4.);
        let (rect, response) =
            ui.allocate_exact_size(vec2(galley.size().x + 16., height), Sense::click());
        let fill = if response.hovered() {
            p.accent.gamma_multiply(0.85)
        } else {
            p.accent
        };
        ui.painter().rect_filled(rect, 0., fill);
        ui.painter()
            .galley(rect.center() - galley.size() * 0.5, galley, p.bg);
        response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, text));
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    }
    fn toggle(&self, ui: &mut Ui, p: Palette, label: &str, value: bool) -> bool {
        let mark = if value { "[x]" } else { "[ ]" };
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.;
            let mark = RichText::new(mark).monospace().color(p.accent);
            let part = |text: egui::WidgetText| {
                let part = egui::Label::new(text).selectable(false);
                part.sense(Sense::click())
            };
            let (mark, text) = (part(mark.into()), part(label.into()));
            // The mark comes before the name also in a row that starts on the right.
            let (mark, text) = if ui.layout().prefer_right_to_left() {
                let text = ui.add(text);
                (ui.add(mark), text)
            } else {
                (ui.add(mark), ui.add(text))
            };
            mark.widget_info(|| {
                egui::WidgetInfo::selected(egui::WidgetType::Checkbox, true, value, label)
            });
            mark.clicked() || text.clicked()
        })
        .inner
    }
    fn section(&self, ui: &mut Ui, c: &Config, title: &str, body: &mut dyn FnMut(&mut Ui)) {
        let p = crate::theme::palette(c);
        ui.add_space(10.);
        let frame = egui::Frame::new()
            .fill(p.bg.to_opaque())
            .stroke((1., p.border))
            .inner_margin(egui::Margin {
                left: 10,
                right: 10,
                top: 12,
                bottom: 8,
            })
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                body(ui);
            });
        let font = egui::TextStyle::Body.resolve(ui.style());
        border_title(ui.painter(), frame.response.rect, p, title, font);
    }
    fn modal_frame(&self, style: &egui::Style, p: Palette) -> egui::Frame {
        egui::Frame::popup(style)
            .fill(style.visuals.window_fill)
            .stroke((1., p.border))
            .inner_margin(10)
            .corner_radius(0)
            .shadow(egui::Shadow::NONE)
    }
    /// The menus of the bar use this same frame (the menu one of egui, made by
    /// `visuals`), and every window of the style is equal.
    fn popup_frame(&self, style: &egui::Style, _: Palette) -> egui::Frame {
        egui::Frame::menu(style)
    }
    fn row_height(&self, c: &Config) -> f32 {
        (c.ui_font_size * 1.6).round().max(16.)
    }
    /// Menu line: a fixed column for the indicator (`[x]`, `[ ]`, `*`) keeps the names
    /// aligned to the cells; the line of the cursor is a bar in reverse video.
    fn row_look(
        &self,
        p: Palette,
        highlighted: bool,
        selected: bool,
        check: Option<Option<bool>>,
    ) -> RowLook {
        let text = if highlighted {
            p.bg
        } else if selected {
            p.accent
        } else {
            p.fg
        };
        RowLook {
            text,
            inset: 6.,
            mark: match check {
                Some(Some(true)) => "[x]",
                Some(Some(false)) => "[ ]",
                Some(None) => "[~]",
                None if selected => " * ",
                None => "",
            },
            mark_color: if highlighted { p.bg } else { p.accent },
            column: "[x] ",
        }
    }
    fn paint_row(
        &self,
        painter: &Painter,
        rect: Rect,
        p: Palette,
        highlighted: bool,
        _: bool,
        _: Option<Option<bool>>,
    ) {
        if highlighted {
            painter.rect_filled(rect, 0., p.accent);
        }
    }
    fn icon_style(&self) -> IconStyle {
        IconStyle::Ascii
    }
    fn default_ui_font(&self) -> (&'static str, egui::FontFamily) {
        ("Iosevka", egui::FontFamily::Monospace)
    }
    fn terminal_labels(&self) -> bool {
        true
    }
    fn window_controls(&self) -> &'static str {
        "dots"
    }
    /// The tabs: a transparent bar (`theme.bg` shows) over a line that crosses the whole
    /// width.
    fn paint_tab_track(
        &self,
        painter: &Painter,
        _: ShapeIdx,
        rect: Rect,
        p: Palette,
        _: Option<Rect>,
        _: u8,
    ) {
        painter.hline(rect.x_range(), rect.bottom() - 0.5, (1., p.border));
    }
    fn paint_tab(
        &self,
        painter: &Painter,
        behind: ShapeIdx,
        rect: Rect,
        p: Palette,
        active: bool,
        hovered: bool,
    ) {
        // The pointer only tints; borders, text and size never change.
        let fill = if hovered {
            p.fg.gamma_multiply(0.07)
        } else {
            Color32::TRANSPARENT
        };
        painter.set(behind, Shape::rect_filled(rect, 0., fill));
        if active {
            // bufferline's indicator, drawn as a top line.
            painter.hline(rect.x_range(), rect.top() + 1., (2., p.accent));
        }
        // The `│` divider after each tab.
        painter.vline(rect.right() + 1.5, rect.y_range(), (1., p.border));
    }
    fn paint_marker(&self, painter: &Painter, rect: Rect, p: Palette, kind: Marker, hovered: bool) {
        let color = if hovered { p.accent } else { p.muted };
        let text = match kind {
            Marker::Close => "x",
            Marker::Minus => "▾",
            Marker::Plus => "▸",
        };
        let font = FontId::monospace(11.);
        painter.text(rect.center(), Align2::CENTER_CENTER, text, font, color);
    }
    fn paint_info(&self, painter: &Painter, rect: Rect, p: Palette, hovered: bool) {
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            "[?]",
            FontId::monospace((rect.height() - 6.).max(9.)),
            if hovered { p.accent } else { p.muted },
        );
    }
    /// Tree line: a straight cursor, `│` guides and `▾`/`▸` folders.
    fn paint_tree_row(
        &self,
        painter: &Painter,
        rect: Rect,
        p: Palette,
        depth: usize,
        folder: Option<bool>,
        highlighted: bool,
    ) -> f32 {
        if highlighted {
            painter.rect_filled(rect, 0., p.line);
        }
        for level in 0..depth {
            let x = rect.left() + 10. + level as f32 * 13.;
            painter.vline(x, rect.y_range(), (1., p.border.gamma_multiply(0.7)));
        }
        let indent = depth as f32 * 13.;
        if let Some(expanded) = folder {
            painter.text(
                rect.left_center() + vec2(indent + 6., 0.),
                Align2::LEFT_CENTER,
                if expanded { "▾" } else { "▸" },
                FontId::monospace(12.),
                p.muted,
            );
        }
        indent + 26.
    }
}
