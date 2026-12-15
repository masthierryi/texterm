//! VS Code-inspired look: no outlined boxes. Borderless flat controls with
//! surface hover highlights, accent primary buttons, shadowed rounded popups,
//! flat Settings sections split by thin dividers, sliding switches, an
//! activity bar and a solid status bar.
use super::{
    ButtonKind, Geometry, MODERN, MODERN_SCHEMA, PanelLayout, RowLook, StyleParamSpec, UiStyle,
    table, unbracket,
};
use crate::{config::Config, theme::Palette};
use egui::{Color32, Painter, Pos2, Rect, Response, Sense, Stroke, Ui, pos2, vec2};
use toml::Value;

pub struct Modern;

/// Width of the activity bar in points.
pub const ACTIVITY_WIDTH: f32 = 42.;

/// Black or white, whichever reads better on `fill`.
fn contrast(fill: Color32) -> Color32 {
    let [r, g, b, _] = fill.to_array();
    let luma = 0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32;
    if luma > 150. {
        Color32::from_gray(20)
    } else {
        Color32::WHITE
    }
}

fn shadow(blur: u8, alpha: u8) -> egui::Shadow {
    egui::Shadow {
        offset: [0, 4],
        blur,
        spread: 0,
        color: Color32::from_black_alpha(alpha),
    }
}

/// A borderless clickable status bar item with a hover highlight.
fn status_item(ui: &mut Ui, c: &Config, text: &str, color: Color32) -> Response {
    let p = crate::theme::palette(c);
    let font = egui::FontId::proportional(c.ui_font_size * 0.9);
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font, color);
    let height = ui.available_height().max(galley.size().y + 4.);
    let (rect, response) =
        ui.allocate_exact_size(vec2(galley.size().x + 14., height), Sense::click());
    if response.hovered() {
        ui.painter()
            .rect_filled(rect, 3., p.selection.gamma_multiply(0.7));
    }
    ui.painter()
        .galley(rect.center() - galley.size() * 0.5, galley, color);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, text));
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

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
    fn button_radius(&self, c: &Config) -> u8 {
        c.corner_radius.clamp(4, 6)
    }
    fn visuals(&self, style: &mut egui::Style, p: Palette, c: &Config) {
        let radius = egui::CornerRadius::same(self.button_radius(c));
        let v = &mut style.visuals;
        v.window_corner_radius = egui::CornerRadius::same(8);
        v.menu_corner_radius = radius;
        v.window_shadow = shadow(18, 70);
        v.popup_shadow = shadow(12, 60);
        v.window_stroke = Stroke::NONE;
        // Inputs read as filled fields instead of outlined boxes.
        v.extreme_bg_color = p.surface;
        for w in [
            &mut v.widgets.noninteractive,
            &mut v.widgets.inactive,
            &mut v.widgets.hovered,
            &mut v.widgets.open,
        ] {
            w.corner_radius = radius;
            w.bg_stroke = Stroke::NONE;
            w.expansion = 0.;
        }
        v.widgets.inactive.bg_fill = p.surface;
        v.widgets.inactive.weak_bg_fill = p.surface;
        v.widgets.active.corner_radius = radius;
        // Focus is the only outline: a thin accent ring.
        v.widgets.active.bg_stroke = Stroke::new(1., p.accent);
        v.selection.stroke = Stroke::new(1., p.accent);
    }
    fn paint_button(
        &self,
        painter: &Painter,
        rect: Rect,
        p: Palette,
        c: &Config,
        kind: ButtonKind,
        hovered: bool,
        selected: bool,
    ) {
        let radius = self.button_radius(c);
        let fill = match kind {
            ButtonKind::Primary if hovered => p.accent.lerp_to_gamma(Color32::WHITE, 0.14),
            ButtonKind::Primary => p.accent,
            _ if selected => p.accent.gamma_multiply(0.28),
            _ if hovered => p.selection,
            ButtonKind::Secondary => p.surface,
            ButtonKind::Icon => Color32::TRANSPARENT,
        };
        painter.rect_filled(rect, radius, fill);
    }
    fn button_text(&self, p: Palette, kind: ButtonKind) -> Color32 {
        match kind {
            ButtonKind::Primary => contrast(p.accent),
            ButtonKind::Secondary => p.fg,
            ButtonKind::Icon => p.accent,
        }
    }
    fn button_label(&self, label: &str) -> String {
        unbracket(label).to_owned()
    }
    fn badge(&self, ui: &mut Ui, c: &Config, text: &str) -> Response {
        let p = crate::theme::palette(c);
        status_item(ui, c, &unbracket(text).replace("] [", " "), p.fg)
    }
    fn mode_block(&self, ui: &mut Ui, c: &Config, text: &str) -> Response {
        let p = crate::theme::palette(c);
        status_item(ui, c, text, p.accent)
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
            ui.painter().rect_filled(rect, 8., track);
            let x = egui::lerp(rect.left() + 8.0..=rect.right() - 8., on);
            ui.painter().circle_filled(
                pos2(x, rect.center().y),
                5.5,
                if value { contrast(p.accent) } else { p.fg },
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
    /// Flat section: a thin rule, a title, then the body. No card cage.
    fn section(&self, ui: &mut Ui, c: &Config, title: &str, body: &mut dyn FnMut(&mut Ui)) {
        let p = crate::theme::palette(c);
        ui.add_space(10.);
        let rect = ui.available_rect_before_wrap();
        ui.painter().hline(
            rect.x_range(),
            rect.top(),
            (1., p.border.gamma_multiply(0.6)),
        );
        ui.add_space(10.);
        ui.label(egui::RichText::new(title).strong().color(p.fg));
        ui.add_space(4.);
        egui::Frame::new()
            .inner_margin(egui::Margin {
                left: 4,
                right: 4,
                top: 0,
                bottom: 4,
            })
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                body(ui);
            });
    }
    fn modal_frame(&self, style: &egui::Style, p: Palette) -> egui::Frame {
        egui::Frame::popup(style)
            .fill(p.bg)
            .stroke(Stroke::NONE)
            .corner_radius(8)
            .shadow(shadow(24, 90))
    }
    fn popup_frame(&self, style: &egui::Style, p: Palette) -> egui::Frame {
        egui::Frame::popup(style)
            .fill(p.bg.lerp_to_gamma(p.surface, 0.6))
            .stroke(Stroke::NONE)
            .corner_radius(6)
            .shadow(shadow(12, 70))
            .inner_margin(4)
    }
    /// Hover highlight row with a checkmark column for the active item.
    fn paint_row(
        &self,
        painter: &Painter,
        rect: Rect,
        p: Palette,
        highlighted: bool,
        selected: bool,
    ) -> RowLook {
        if highlighted {
            painter.rect_filled(rect, 4., p.selection);
        }
        if selected {
            let at = |x: f32, y: f32| rect.left_center() + vec2(x, y);
            painter.add(egui::Shape::line(
                vec![at(8., 0.), at(11.5, 3.5), at(18., -4.)],
                Stroke::new(1.6, p.accent),
            ));
        }
        RowLook {
            text: p.fg,
            inset: 26.,
        }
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
        if response.hovered() {
            ui.painter()
                .rect_filled(rect.shrink(4.), 4., p.selection.gamma_multiply(0.6));
        }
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
