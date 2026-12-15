//! Neovim-inspired terminal look: sharp corners, 1 px box borders with titles
//! in the top rule, bracketed ASCII labels, `> Option` selection bars, a
//! `lualine`-style status bar and flat surfaces without shadows.
use super::{
    ButtonKind, Geometry, PanelLayout, RowLook, StyleParamSpec, TUI, TUI_SCHEMA, UiStyle, outline,
    table,
};
use crate::{config::Config, theme::Palette};
use egui::{Align2, FontId, Painter, Rect, Response, RichText, Sense, Ui, vec2};
use toml::Value;

pub struct Tui;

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
            tab_radius: 0,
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
        v.window_stroke = egui::Stroke::new(1., p.border);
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
    /// `lualine` mode block: a solid accent rectangle with the mode in caps.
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
    /// Telescope-style row: the cursor row is an inverse accent bar led by `>`.
    fn paint_row(
        &self,
        painter: &Painter,
        rect: Rect,
        p: Palette,
        highlighted: bool,
        selected: bool,
    ) -> RowLook {
        let font = FontId::monospace((rect.height() - 8.).max(10.));
        if highlighted {
            painter.rect_filled(rect, 0., p.accent);
            painter.text(
                rect.left_center() + vec2(6., 0.),
                Align2::LEFT_CENTER,
                ">",
                font,
                p.bg,
            );
        }
        RowLook {
            text: if highlighted {
                p.bg
            } else if selected {
                p.accent
            } else {
                p.fg
            },
            inset: 20.,
        }
    }
}
