//! Neovim-inspired terminal look (lazy.nvim, telescope, which-key, lualine,
//! bufferline, neo-tree): monospace cells, sharp 1 px boxes with titles in the
//! top rule, reverse-video `PmenuSel` rows, `[✓]` / `[x]` text indicators, a
//! solid lualine mode block and flat surfaces without shadows.
use super::{
    ButtonKind, Geometry, Marker, PanelLayout, RowLook, StyleParamSpec, TUI, TUI_SCHEMA, UiStyle,
    outline, table,
};
use crate::{config::Config, theme::Palette};
use egui::{
    Align2, Color32, FontId, Painter, Rect, Response, RichText, Sense, Shape, Stroke, Ui,
    layers::ShapeIdx, vec2,
};
use toml::Value;

pub struct Tui;

/// Width of one terminal cell in points for a monospace font of `size`.
fn cell(size: f32) -> f32 {
    size * 0.6
}

/// Writes ` title ` over the top border of `rect`, like a Neovim float title.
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
    fn id(&self) -> &str {
        TUI
    }
    fn geometry(&self) -> Geometry {
        Geometry {
            layout: PanelLayout::DockedGrid,
            button_radius: 0,
            card_gap: 0.,
        }
    }
    fn schema(&self) -> &'static [StyleParamSpec] {
        TUI_SCHEMA
    }
    fn defaults(&self) -> toml::Table {
        table(&[
            ("border_width", Value::Float(1.)),
            ("workspace_padding", Value::Float(10.)),
            ("padding_border", Value::Boolean(true)),
            ("toolbar_buttons", Value::String("ascii".into())),
            ("tab_sizing", Value::String("fit_text".into())),
            ("tab_width_ch", Value::Integer(18)),
            // Fixed: a terminal has no rounding, activity bar or elevation.
            ("corner_radius", Value::Integer(0)),
            ("show_activity_bar", Value::Boolean(false)),
            ("panel_elevation", Value::Float(0.)),
        ])
    }
    fn button_radius(&self, _: &Config) -> u8 {
        0
    }
    fn visuals(&self, style: &mut egui::Style, p: Palette, _: &Config) {
        let v = &mut style.visuals;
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
        // Reverse video for the open menu title, like a selected Pmenu entry.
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
            .monospace()
            .strong()
            .color(crate::theme::palette(c).accent);
        ui.add(
            egui::Label::new(label)
                .selectable(false)
                .sense(Sense::click()),
        )
        .on_hover_cursor(egui::CursorIcon::PointingHand)
    }
    /// lualine mode segment: a solid accent rectangle with the mode in caps.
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
    fn status_divider(&self, ui: &mut Ui, p: Palette) {
        let height = ui.available_height();
        let (rect, _) = ui.allocate_exact_size(vec2(1., height), Sense::hover());
        ui.painter()
            .vline(rect.center().x, rect.y_range(), (1., p.border));
    }
    fn toggle(&self, ui: &mut Ui, p: Palette, label: &str, value: bool) -> bool {
        let mark = if value { "[x]" } else { "[ ]" };
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.;
            let mark = ui.add(
                egui::Label::new(RichText::new(mark).monospace().color(p.accent))
                    .selectable(false)
                    .sense(Sense::click()),
            );
            let text = ui.add(
                egui::Label::new(label)
                    .selectable(false)
                    .sense(Sense::click()),
            );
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
            .fill(p.bg)
            .stroke((1., p.border))
            .corner_radius(0)
            .shadow(egui::Shadow::NONE)
    }
    fn popup_frame(&self, style: &egui::Style, p: Palette) -> egui::Frame {
        self.modal_frame(style, p)
            .inner_margin(egui::Margin::symmetric(2, 8))
    }
    fn popup_title(&self, painter: &Painter, rect: Rect, p: Palette, title: &str) {
        border_title(painter, rect, p, title, FontId::monospace(12.));
    }
    /// Pmenu row: a fixed indicator column (`[✓]`, `[ ]`, `*`) keeps labels
    /// cell-aligned; the cursor row is a reverse-video `PmenuSel` bar.
    fn paint_row(
        &self,
        painter: &Painter,
        rect: Rect,
        p: Palette,
        highlighted: bool,
        selected: bool,
        check: Option<Option<bool>>,
    ) -> RowLook {
        let size = (rect.height() - 8.).max(10.);
        if highlighted {
            painter.rect_filled(rect, 0., p.accent);
        }
        let text = if highlighted {
            p.bg
        } else if selected {
            p.accent
        } else {
            p.fg
        };
        let mark = match check {
            Some(Some(true)) => "[✓]",
            Some(Some(false)) => "[ ]",
            Some(None) => "[~]",
            None if selected => " * ",
            None => "",
        };
        if !mark.is_empty() {
            painter.text(
                rect.left_center() + vec2(6., 0.),
                Align2::LEFT_CENTER,
                mark,
                FontId::monospace(size),
                if highlighted { p.bg } else { p.accent },
            );
        }
        RowLook {
            text,
            inset: 6. + cell(size) * 4.,
        }
    }
    fn default_ui_font(&self) -> (&'static str, egui::FontFamily) {
        ("Iosevka", egui::FontFamily::Monospace)
    }
    fn terminal_labels(&self) -> bool {
        true
    }
    /// bufferline: tabs sit on one rule that spans the whole bar.
    fn paint_tab_track(&self, painter: &Painter, _: ShapeIdx, rect: Rect, p: Palette) {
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
        let fill = if active {
            p.selection
        } else if hovered {
            p.accent.gamma_multiply(0.12)
        } else {
            Color32::TRANSPARENT
        };
        painter.set(behind, Shape::rect_filled(rect, 0., fill));
        if active {
            // The `▎` indicator of the current buffer.
            painter.vline(rect.left() + 1., rect.y_range(), (2., p.accent));
        }
        painter.vline(rect.right() + 1.5, rect.y_range(), (1., p.border));
    }
    fn tab_text(&self, p: Palette, active: bool) -> Color32 {
        if active { p.accent } else { p.muted }
    }
    fn paint_marker(&self, painter: &Painter, rect: Rect, p: Palette, kind: Marker, hovered: bool) {
        let color = if hovered || kind == Marker::Plus {
            p.accent
        } else {
            p.muted
        };
        let center = rect.center();
        let rect = Rect::from_center_size(center, vec2(11., 11.));
        outline(painter, rect, 0, color);
        match kind {
            Marker::Close => {
                for y in [-2., 2.] {
                    let d = vec2(2., y);
                    painter.line_segment([center - d, center + d], (1., color));
                }
            }
            Marker::Minus | Marker::Plus => {
                painter.hline(center.x - 2.5..=center.x + 2.5, center.y, (1., color));
                if kind == Marker::Plus {
                    painter.vline(center.x, center.y - 2.5..=center.y + 2.5, (1., color));
                }
            }
        }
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
    /// neo-tree row: sharp cursor line, `│` indent guides and `▾`/`▸` folders.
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
