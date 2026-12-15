//! VS Code-like look: activity bar, elevated side surfaces, rounded controls,
//! pill badges, sliding switches and filled section cards.
use super::{
    Geometry, MODERN, MODERN_SCHEMA, PanelLayout, StyleParamSpec, UiStyle, outline, table,
    unbracket,
};
use crate::{config::Config, theme::Palette};
use egui::{Color32, Painter, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use toml::Value;

pub struct Modern;

/// Width of the activity bar in points.
pub const ACTIVITY_WIDTH: f32 = 42.;

impl UiStyle for Modern {
    fn id(&self) -> &str {
        MODERN
    }
    fn geometry(&self) -> Geometry {
        Geometry {
            layout: PanelLayout::DockedGrid,
            tab_radius: 6,
            button_radius: 4,
            card_gap: 0.,
        }
    }
    fn schema(&self) -> &'static [StyleParamSpec] {
        MODERN_SCHEMA
    }
    fn defaults(&self) -> toml::Table {
        table(&[
            ("corner_radius", Value::Integer(6)),
            ("show_activity_bar", Value::Boolean(true)),
            ("sidebar_width", Value::Float(220.)),
            ("panel_elevation", Value::Float(0.5)),
            ("tab_sizing", Value::String("fit_text".into())),
            ("tab_width_ch", Value::Integer(18)),
            ("scrollbar_behavior", Value::String("hover".into())),
            ("scrollbar_width", Value::Float(8.)),
            // Fixed: hairline dividers, edge-to-edge panels and vector toolbar icons.
            ("border_width", Value::Float(1.)),
            ("workspace_padding", Value::Float(0.)),
            ("padding_border", Value::Boolean(false)),
            ("toolbar_buttons", Value::String("filled".into())),
        ])
    }
    fn paint_button(
        &self,
        painter: &Painter,
        rect: Rect,
        p: Palette,
        c: &Config,
        hovered: bool,
        selected: bool,
    ) {
        let radius = self.button_radius(c);
        let fill = if selected {
            p.accent.gamma_multiply(0.28)
        } else if hovered {
            p.selection
        } else {
            p.surface
        };
        painter.rect_filled(rect, radius, fill);
        outline(
            painter,
            rect,
            radius,
            if hovered { p.accent } else { p.border },
        );
    }
    fn button_label(&self, label: &str) -> String {
        unbracket(label).to_owned()
    }
    fn badge(&self, ui: &mut Ui, c: &Config, text: &str) -> Response {
        let p = crate::theme::palette(c);
        let galley = ui.painter().layout_no_wrap(
            unbracket(text).replace("] [", " · "),
            egui::FontId::proportional((c.ui_font_size * 0.85).max(8.)),
            p.accent,
        );
        let size = galley.size() + vec2(14., 4.);
        let (rect, response) = ui.allocate_exact_size(size, Sense::click());
        let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
        let fill = p
            .accent
            .gamma_multiply(if response.hovered() { 0.3 } else { 0.18 });
        ui.painter().rect_filled(rect, rect.height() * 0.5, fill);
        ui.painter()
            .galley(rect.center() - galley.size() * 0.5, galley, p.accent);
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Button, true, unbracket(text))
        });
        response
    }
    fn toggle(&self, ui: &mut Ui, p: Palette, label: &str, value: bool) -> bool {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.;
            let (rect, switch) = ui.allocate_exact_size(vec2(28., 16.), Sense::click());
            let on = ui.ctx().animate_bool(switch.id, value);
            let track = if value {
                p.accent
            } else {
                p.surface.lerp_to_gamma(p.border, 0.6)
            };
            ui.painter().rect(
                rect,
                8.,
                track,
                Stroke::new(1., p.border),
                StrokeKind::Inside,
            );
            let x = egui::lerp(rect.left() + 8.0..=rect.right() - 8., on);
            ui.painter().circle_filled(
                pos2(x, rect.center().y),
                5.5,
                if value { p.bg } else { p.fg },
            );
            switch.widget_info(|| {
                egui::WidgetInfo::selected(egui::WidgetType::Checkbox, true, value, label)
            });
            let text = ui.add(
                egui::Label::new(label)
                    .selectable(false)
                    .sense(Sense::click()),
            );
            switch.clicked() || text.clicked()
        })
        .inner
    }
    fn card(&self, c: &Config) -> egui::Frame {
        let p = crate::theme::palette(c);
        egui::Frame::new()
            .fill(p.surface.gamma_multiply(0.55))
            .corner_radius(self.button_radius(c))
            .inner_margin(egui::Margin::symmetric(12, 10))
    }
    fn activity_bar(&self, c: &Config) -> bool {
        c.show_activity_bar
    }
    fn raised_fill(&self, c: &Config, bg: Color32) -> Option<Color32> {
        // A black veil scaled by the backdrop alpha dims side surfaces without
        // turning a translucent window opaque.
        let k = 0.35 * c.panel_elevation.clamp(0., 1.) * bg.a() as f32;
        (k >= 1.).then(|| Color32::from_black_alpha(k as u8))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Activity {
    Explorer,
    Git,
    Ai,
    Settings,
}

impl Activity {
    fn icon_name(self) -> &'static str {
        match self {
            Activity::Explorer => "explorer",
            Activity::Git => "git",
            Activity::Ai => "ai",
            Activity::Settings => "settings",
        }
    }
}

/// Paints the activity bar into `ui` (a left panel `ACTIVITY_WIDTH` wide).
/// `items` holds each entry, whether its view is open, and its tooltip;
/// `Settings` sits at the bottom. Returns the clicked entry.
pub fn activity_bar(
    ui: &mut Ui,
    c: &Config,
    items: &[(Activity, bool, String)],
) -> Option<Activity> {
    let p = crate::theme::palette(c);
    let area = ui.max_rect();
    let cell = vec2(area.width(), ACTIVITY_WIDTH);
    let mut top = area.top();
    let mut clicked = None;
    for (activity, open, tip) in items {
        let min = if *activity == Activity::Settings {
            pos2(area.left(), area.bottom() - cell.y)
        } else {
            let at = pos2(area.left(), top);
            top += cell.y;
            at
        };
        let rect = Rect::from_min_size(min, cell);
        let response = ui
            .interact(rect, ui.id().with(activity.icon_name()), Sense::click())
            .on_hover_text(tip);
        response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, tip));
        let color = if *open || response.hovered() {
            p.fg
        } else {
            p.muted
        };
        if *open {
            ui.painter().vline(
                rect.left() + 1.,
                rect.shrink2(vec2(0., 6.)).y_range(),
                Stroke::new(2., p.accent),
            );
        }
        let icon = rect.shrink((cell.x - 22.).max(0.) * 0.5);
        if let Some(texture) = super::icon(ui.ctx(), c, activity.icon_name(), 22.) {
            ui.painter().image(
                texture.id(),
                Rect::from_center_size(rect.center(), vec2(22., 22.)),
                Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                color,
            );
        } else {
            paint_icon(
                ui.painter(),
                *activity,
                Rect::from_center_size(icon.center(), vec2(22., 22.)),
                color,
            );
        }
        if response.clicked() {
            clicked = Some(*activity);
        }
    }
    clicked
}

/// Built-in vector icons on a 24-unit grid.
fn paint_icon(painter: &Painter, activity: Activity, rect: Rect, color: Color32) {
    let at = |x: f32, y: f32| rect.min + vec2(x, y) * (rect.width() / 24.);
    let scale = rect.width() / 24.;
    let stroke = Stroke::new(1.5, color);
    match activity {
        Activity::Explorer => {
            // Two stacked documents.
            painter.add(egui::Shape::line(
                vec![
                    at(8., 3.),
                    at(16., 3.),
                    at(20., 7.),
                    at(20., 18.),
                    at(8., 18.),
                    at(8., 3.),
                ],
                stroke,
            ));
            painter.add(egui::Shape::line(
                vec![
                    at(8., 7.),
                    at(4., 7.),
                    at(4., 21.),
                    at(15., 21.),
                    at(15., 18.),
                ],
                stroke,
            ));
        }
        Activity::Git => {
            for (x, y) in [(7., 5.), (7., 19.), (17., 8.)] {
                painter.circle_stroke(at(x, y), 2.4 * scale, stroke);
            }
            painter.line_segment([at(7., 7.4), at(7., 16.6)], stroke);
            painter.add(egui::Shape::line(
                vec![at(17., 10.4), at(17., 12.), at(9., 16.)],
                stroke,
            ));
        }
        Activity::Ai => {
            // Sparkle: a four-point star plus a small companion.
            let star = |cx: f32, cy: f32, r: f32| {
                let inner = r * 0.28;
                (0..8)
                    .map(|i| {
                        let radius = if i % 2 == 0 { r } else { inner };
                        let angle =
                            std::f32::consts::FRAC_PI_4 * i as f32 - std::f32::consts::FRAC_PI_2;
                        at(cx, cy) + egui::Vec2::angled(angle) * radius * scale
                    })
                    .collect::<Vec<_>>()
            };
            painter.add(egui::Shape::closed_line(star(10., 13., 8.), stroke));
            painter.add(egui::Shape::closed_line(star(18.5, 5.5, 3.5), stroke));
        }
        Activity::Settings => {
            let center = at(12., 12.);
            painter.circle_stroke(center, 3. * scale, stroke);
            painter.circle_stroke(center, 6.5 * scale, stroke);
            for i in 0..8 {
                let dir = egui::Vec2::angled(std::f32::consts::FRAC_PI_4 * i as f32);
                painter.line_segment(
                    [center + dir * 6.5 * scale, center + dir * 9.5 * scale],
                    Stroke::new(2.2, color),
                );
            }
        }
    }
}

#[test]
fn activity_bar_reports_clicks_and_keeps_settings_at_the_bottom() {
    let ctx = egui::Context::default();
    let c = Config::default();
    let items = [
        (Activity::Explorer, true, "Explorer".to_owned()),
        (Activity::Git, false, "Git".to_owned()),
        (Activity::Ai, false, "AI".to_owned()),
        (Activity::Settings, false, "Settings".to_owned()),
    ];
    let run = |events: Vec<egui::Event>| {
        let mut result = None;
        ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(ACTIVITY_WIDTH, 400.))),
                events,
                ..Default::default()
            },
            |ui| result = activity_bar(ui, &c, &items),
        )
        .textures_delta
        .clear();
        result
    };
    let click = |pos| {
        vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: Default::default(),
            },
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: Default::default(),
            },
        ]
    };
    run(vec![]);
    assert_eq!(run(click(pos2(21., 63.))), Some(Activity::Git));
    assert_eq!(run(click(pos2(21., 390.))), Some(Activity::Settings));
    let veil = Modern.raised_fill(&c, Color32::from_gray(100)).unwrap();
    assert!(veil.r() == 0 && veil.a() > 0);
    let flat = Config {
        panel_elevation: 0.,
        ..Config::default()
    };
    assert!(Modern.raised_fill(&flat, Color32::from_gray(100)).is_none());
}
