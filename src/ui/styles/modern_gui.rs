//! VS Code-inspired look: no outlined boxes. Borderless flat controls with
//! surface hover highlights, accent primary buttons, shadowed rounded popups,
//! flat Settings sections split by thin dividers, sliding switches, an
//! activity bar and a solid status bar.
use super::{
    ButtonKind, Geometry, MODERN, MODERN_SCHEMA, Marker, PanelLayout, RowLook, StyleParamSpec,
    UiStyle, table, unbracket,
};
use crate::{config::Config, theme::Palette};
use egui::{
    Color32, Painter, Pos2, Rect, Response, Sense, Shape, Stroke, Ui, layers::ShapeIdx, pos2, vec2,
};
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

/// A VS Code checkmark in the 26 pt check column starting at `left`.
fn checkmark(painter: &Painter, left: Pos2, color: Color32) {
    let at = |x: f32, y: f32| left + vec2(x, y);
    painter.add(Shape::line(
        vec![at(8., 0.), at(11.5, 3.5), at(18., -4.)],
        Stroke::new(1.6, color),
    ));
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
    /// Settings block: a slightly raised rounded card with a clean title.
    fn section(&self, ui: &mut Ui, c: &Config, title: &str, body: &mut dyn FnMut(&mut Ui)) {
        let p = crate::theme::palette(c);
        ui.add_space(8.);
        egui::Frame::new()
            .fill(p.surface.gamma_multiply(0.7))
            .corner_radius(8)
            .inner_margin(egui::Margin::symmetric(16, 14))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(egui::RichText::new(title).strong().color(p.fg));
                ui.add_space(6.);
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
    /// Rounded hover row with a checkmark column for the active item.
    fn paint_row(
        &self,
        painter: &Painter,
        rect: Rect,
        p: Palette,
        highlighted: bool,
        selected: bool,
        check: Option<Option<bool>>,
    ) -> RowLook {
        if highlighted {
            painter.rect_filled(rect.shrink2(vec2(2., 0.)), 4., p.selection);
        }
        let at = |x: f32, y: f32| rect.left_center() + vec2(x, y);
        match check {
            Some(Some(true)) => checkmark(painter, at(0., 0.), p.accent),
            Some(None) => {
                painter.circle_filled(at(13., 0.), 2.5, p.accent);
            }
            _ if selected => checkmark(painter, at(0., 0.), p.accent),
            _ => {}
        }
        RowLook {
            text: p.fg,
            inset: 26.,
        }
    }
    fn default_ui_font(&self) -> (&'static str, egui::FontFamily) {
        ("Segoe UI", egui::FontFamily::Proportional)
    }
    fn terminal_labels(&self) -> bool {
        false
    }
    /// A recessed track behind the tabs; no outlines.
    fn paint_tab_track(&self, painter: &Painter, behind: ShapeIdx, rect: Rect, p: Palette) {
        let _ = p;
        painter.set(
            behind,
            Shape::rect_filled(rect, 0., Color32::from_black_alpha(46)),
        );
    }
    /// Flat tab: the active one takes the editor surface and a 2 px accent top.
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
            p.bg
        } else if hovered {
            Color32::from_white_alpha(10)
        } else {
            Color32::TRANSPARENT
        };
        painter.set(behind, Shape::rect_filled(rect, 0., fill));
        if active {
            painter.hline(rect.x_range(), rect.top() + 1., (2., p.accent));
        }
    }
    fn tab_text(&self, p: Palette, active: bool) -> Color32 {
        if active { p.fg } else { p.muted }
    }
    fn close_on_hover(&self) -> bool {
        true
    }
    fn paint_marker(&self, painter: &Painter, rect: Rect, p: Palette, kind: Marker, hovered: bool) {
        let center = rect.center();
        if hovered {
            painter.rect_filled(
                Rect::from_center_size(center, vec2(16., 16.)),
                4.,
                p.selection,
            );
        }
        let color = if hovered { p.fg } else { p.muted };
        let stroke = Stroke::new(1.3, color);
        match kind {
            Marker::Close => {
                for y in [-3.5, 3.5] {
                    let d = vec2(3.5, y);
                    painter.line_segment([center - d, center + d], stroke);
                }
            }
            Marker::Minus | Marker::Plus => {
                painter.hline(center.x - 4.0..=center.x + 4., center.y, stroke);
                if kind == Marker::Plus {
                    painter.vline(center.x, center.y - 4.0..=center.y + 4., stroke);
                }
            }
        }
    }
    /// An info glyph instead of bracketed `[?]` text.
    fn paint_info(&self, painter: &Painter, rect: Rect, p: Palette, hovered: bool) {
        let color = if hovered { p.accent } else { p.muted };
        let center = rect.center();
        painter.circle_stroke(center, 6.5, Stroke::new(1.2, color));
        painter.circle_filled(center + vec2(0., -3.), 1., color);
        painter.vline(
            center.x,
            center.y - 1.0..=center.y + 3.5,
            Stroke::new(1.4, color),
        );
    }
    /// Explorer row: rounded highlight, faint guides and a vector chevron.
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
            painter.rect_filled(rect, 3., p.line);
        }
        for level in 0..depth {
            let x = rect.left() + 10. + level as f32 * 13.;
            painter.vline(x, rect.y_range(), (1., p.border.gamma_multiply(0.35)));
        }
        let indent = depth as f32 * 13.;
        if let Some(expanded) = folder {
            let c = rect.left_center() + vec2(indent + 10., 0.);
            let points = if expanded {
                vec![c + vec2(-3.5, -1.5), c + vec2(0., 2.), c + vec2(3.5, -1.5)]
            } else {
                vec![c + vec2(-1.5, -3.5), c + vec2(2., 0.), c + vec2(-1.5, 3.5)]
            };
            painter.add(Shape::line(points, Stroke::new(1.4, p.muted)));
        }
        indent + 28.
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
    bottom_inset: f32,
) -> Option<Activity> {
    let p = crate::theme::palette(c);
    let mut area = ui.max_rect();
    // The gear stays above the status bar row, which owns the bottom edge.
    area.max.y = (area.max.y - bottom_inset).max(area.min.y);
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
            |ui| result = activity_bar(ui, &c, &items, 0.),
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

#[test]
fn modern_tabs_and_markers_have_no_outlines() {
    let ctx = egui::Context::default();
    let c = Config {
        ui_style: MODERN.into(),
        ..Config::default()
    };
    let p = crate::theme::palette(&c);
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        crate::ui::widgets::sync_style(ui.ctx(), &c);
        crate::ui::widgets::tab_bar(ui, p, |ui| {
            crate::ui::widgets::tab(ui, p, "main.tex", true);
            crate::ui::widgets::tab(ui, p, "intro.tex", false);
        });
    });
    output.textures_delta.clear();
    let lines: Vec<_> = output
        .shapes
        .iter()
        .filter_map(|item| match &item.shape {
            egui::Shape::LineSegment { stroke, .. } => Some(*stroke),
            egui::Shape::Rect(rect) if rect.stroke.width > 0. => Some(rect.stroke.into()),
            _ => None,
        })
        .collect();
    // Only the 2 px accent rule on top of the active tab.
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert_eq!((lines[0].width, lines[0].color), (2., p.accent.into()));
    assert_eq!(Modern.default_ui_font().1, egui::FontFamily::Proportional);
    assert!(!Modern.terminal_labels());
}
