//! Terminal look: sharp corners, 1 px box borders, bracketed ASCII labels and
//! flat surfaces without elevation.
use super::{Geometry, PanelLayout, StyleParamSpec, TUI, TUI_SCHEMA, UiStyle, outline, table};
use crate::{config::Config, theme::Palette};
use egui::{Painter, Rect, Response, RichText, Ui};
use toml::Value;

pub struct Tui;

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
    fn paint_button(
        &self,
        painter: &Painter,
        rect: Rect,
        p: Palette,
        _: &Config,
        hovered: bool,
        selected: bool,
    ) {
        if hovered {
            painter.rect_filled(rect, 0, p.accent.gamma_multiply(0.25));
        }
        if selected {
            painter.rect_filled(rect.shrink(1.), 0, p.accent.gamma_multiply(0.2));
        }
        outline(painter, rect, 0, p.border);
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
                .sense(egui::Sense::click()),
        )
        .on_hover_cursor(egui::CursorIcon::PointingHand)
    }
    fn toggle(&self, ui: &mut Ui, p: Palette, label: &str, value: bool) -> bool {
        let mark = if value { "[x]" } else { "[ ]" };
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.;
            let mark = ui.add(
                egui::Label::new(RichText::new(mark).monospace().color(p.accent))
                    .selectable(false)
                    .sense(egui::Sense::click()),
            );
            let text = ui.add(
                egui::Label::new(label)
                    .selectable(false)
                    .sense(egui::Sense::click()),
            );
            mark.widget_info(|| {
                egui::WidgetInfo::selected(egui::WidgetType::Checkbox, true, value, label)
            });
            mark.clicked() || text.clicked()
        })
        .inner
    }
    fn card(&self, c: &Config) -> egui::Frame {
        egui::Frame::new()
            .stroke((1., crate::theme::palette(c).border))
            .inner_margin(egui::Margin::symmetric(10, 8))
    }
}
