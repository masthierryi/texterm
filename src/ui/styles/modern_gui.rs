//! VS Code-inspired look: no outlined boxes. Borderless flat controls with
//! surface hover highlights, accent primary buttons, shadowed rounded popups,
//! Settings in elevated cards with recessed fields, sliding switches, a tab
//! strip on a recessed track, always-visible window controls and spacious
//! status bar items.
use super::{
    ButtonKind, Geometry, IconStyle, MODERN, MODERN_SCHEMA, Marker, PaneFrame, PanelLayout,
    RowLook, StyleParamSpec, UiStyle, table, unbracket,
};
use crate::{config::Config, theme::Palette};
use egui::{
    Color32, Painter, Pos2, Rect, Response, Sense, Shape, Stroke, Ui, layers::ShapeIdx, pos2, vec2,
};
use toml::Value;

pub struct Modern;

/// Top corner radius of the open tab.
const TAB_RADIUS: f32 = 4.;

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

fn dark(p: Palette) -> bool {
    let [r, g, b, _] = p.bg.to_array();
    0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32 <= 128.
}

/// Settings card surface, raised over the modal backdrop.
fn card_fill(p: Palette) -> Color32 {
    if dark(p) {
        p.bg.lerp_to_gamma(p.fg, 0.07)
    } else {
        p.bg
    }
}

/// Modal backdrop behind the cards.
fn modal_fill(p: Palette) -> Color32 {
    if dark(p) {
        p.bg
    } else {
        p.bg.lerp_to_gamma(p.fg, 0.05)
    }
}

/// Recessed fill of text inputs and dropdown fields.
fn field_fill(p: Palette) -> Color32 {
    if dark(p) {
        p.bg.lerp_to_gamma(Color32::BLACK, 0.3)
    } else {
        p.bg.lerp_to_gamma(p.fg, 0.08)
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
    // Narrow bars ellipsize the label instead of overflowing its neighbours.
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width((ui.available_width() - 20.).max(0.));
    let galley = ui.painter().layout_job(job);
    let height = ui.available_height().max(galley.size().y + 4.);
    let width = (galley.size().x + 20.).min(ui.available_width().max(0.));
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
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
            ("pin_window_controls", Value::Boolean(true)),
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
        style.spacing.interact_size.y = self.row_height(c);
        style.spacing.menu_margin = egui::Margin::same(4);
        let v = &mut style.visuals;
        v.window_corner_radius = egui::CornerRadius::same(8);
        v.menu_corner_radius = egui::CornerRadius::same(6);
        v.window_shadow = shadow(18, 70);
        v.popup_shadow = shadow(12, 70);
        v.window_stroke = Stroke::NONE;
        v.panel_fill = Color32::TRANSPARENT;
        // Menu bar dropdowns and every other popup share this surface.
        v.window_fill = p.bg.lerp_to_gamma(p.surface, 0.6).to_opaque();
        // Inputs read as recessed fields instead of outlined boxes.
        v.extreme_bg_color = field_fill(p);
        v.slider_trailing_fill = true;
        // Crisp primary labels, softer helper descriptions.
        v.weak_text_color = Some(p.fg.lerp_to_gamma(p.bg, 0.4));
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
        // Slider rails and check boxes in high contrast; fields recessed.
        v.widgets.inactive.bg_fill = p.border;
        v.widgets.inactive.weak_bg_fill = field_fill(p);
        v.widgets.inactive.fg_stroke.color = p.fg;
        v.widgets.hovered.bg_fill = p.fg.gamma_multiply(0.8);
        v.widgets.active.bg_fill = p.accent;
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
            ButtonKind::Secondary => p.bg.lerp_to_gamma(p.fg, 0.12),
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
    /// Settings block: an elevated rounded card with a clean title and room
    /// between its controls.
    fn section(&self, ui: &mut Ui, c: &Config, title: &str, body: &mut dyn FnMut(&mut Ui)) {
        let p = crate::theme::palette(c);
        ui.add_space(18.);
        egui::Frame::new()
            .fill(card_fill(p).to_opaque())
            .corner_radius(8)
            .shadow(shadow(8, 40))
            .inner_margin(egui::Margin::symmetric(18, 16))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 12.;
                ui.label(
                    egui::RichText::new(title)
                        .strong()
                        .size(c.ui_font_size * 1.1)
                        .color(p.fg),
                );
                ui.add_space(4.);
                body(ui);
            });
    }
    fn modal_frame(&self, style: &egui::Style, p: Palette) -> egui::Frame {
        egui::Frame::popup(style)
            .fill(modal_fill(p).to_opaque())
            .stroke(Stroke::NONE)
            .corner_radius(8)
            .shadow(shadow(24, 90))
    }
    /// Identical to the menu bar's dropdowns (egui's menu frame from `visuals`).
    fn popup_frame(&self, style: &egui::Style, _: Palette) -> egui::Frame {
        egui::Frame::menu(style)
    }
    fn row_height(&self, c: &Config) -> f32 {
        (c.ui_font_size * 1.6).round().max(18.)
    }
    fn row_look(&self, p: Palette, _: bool, _: bool, _: Option<Option<bool>>) -> RowLook {
        RowLook {
            text: p.fg,
            inset: 26.,
            mark: "",
            mark_color: p.accent,
            column: "",
        }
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
    ) {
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
    }
    fn status_gap(&self) -> f32 {
        3.
    }
    fn icon_padding(&self) -> f32 {
        2.
    }
    fn icon_style(&self) -> IconStyle {
        IconStyle::Vector
    }
    fn pinned_window_controls(&self, c: &Config) -> bool {
        c.pin_window_controls
    }
    fn default_ui_font(&self) -> (&'static str, egui::FontFamily) {
        let name = if cfg!(windows) {
            "Segoe UI"
        } else {
            "Proportional"
        };
        (name, egui::FontFamily::Proportional)
    }
    fn terminal_labels(&self) -> bool {
        false
    }
    /// VS Code tab strip: a recessed track with a thin bottom divider. The
    /// open tab is cut out of both, so it shows the pane surface below and
    /// merges into the content.
    fn paint_tab_track(
        &self,
        painter: &Painter,
        behind: ShapeIdx,
        rect: Rect,
        p: Palette,
        active: Option<Rect>,
        outer_radius: u8,
    ) {
        let track = Color32::from_black_alpha(46);
        let stroke = Stroke::new(1., p.border.gamma_multiply(0.7));
        let y = rect.bottom() - 0.5;
        let Some(tab) = active.map(|a| a.intersect(rect)).filter(Rect::is_positive) else {
            let corners = egui::CornerRadius {
                nw: outer_radius,
                ne: outer_radius,
                ..Default::default()
            };
            painter.set(behind, Shape::rect_filled(rect, corners, track));
            painter.hline(rect.x_range(), y, stroke);
            return;
        };
        let mut fill = Vec::new();
        // Mirror the same continuous shoulder on either side. At a pane
        // edge the pane's own rounded border already outlines the tab.
        for (edge, end, dir) in [
            (tab.left(), rect.left(), -1.),
            (tab.right(), rect.right(), 1.),
        ] {
            let space = (end - edge) * dir;
            if space <= 0.5 {
                continue;
            }
            let r = TAB_RADIUS
                .min(space)
                .min(tab.width() * 0.5)
                .min((rect.height() - 1.).max(0.) * 0.5);
            let band = Rect::from_two_pos(pos2(edge, rect.top()), pos2(end, rect.bottom()));
            let corners = if dir > 0. {
                egui::CornerRadius {
                    ne: outer_radius,
                    sw: r as u8,
                    ..Default::default()
                }
            } else {
                egui::CornerRadius {
                    nw: outer_radius,
                    se: r as u8,
                    ..Default::default()
                }
            };
            fill.push(Shape::rect_filled(band, corners, track));
            fill.push(crate::ui::widgets::corner_masks(
                tab,
                r,
                track,
                [dir < 0., dir > 0., false, false],
            ));
            let mut path = Vec::with_capacity(19);
            let top = rect.top() + 0.5;
            for step in 0..=8 {
                let (sin, cos) = (std::f32::consts::FRAC_PI_2 * step as f32 / 8.).sin_cos();
                path.push(pos2(edge - dir * r * (1. - sin), top + r * (1. - cos)));
            }
            for step in 0..=8 {
                let (sin, cos) = (std::f32::consts::FRAC_PI_2 * step as f32 / 8.).sin_cos();
                path.push(pos2(edge + dir * r * (1. - cos), y - r * (1. - sin)));
            }
            path.push(pos2(end, y));
            painter.add(Shape::line(path, stroke));
        }
        painter.set(behind, Shape::Vec(fill));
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
        let fill = if hovered && !active {
            p.fg.gamma_multiply(0.06)
        } else {
            Color32::TRANSPARENT
        };
        painter.set(behind, Shape::rect_filled(rect, 0., fill));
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
    fn raised_fill(&self, c: &Config, bg: Color32) -> Option<Color32> {
        // A black veil scaled by the backdrop alpha dims side surfaces without
        // turning a translucent window opaque.
        let k = 0.35 * c.panel_elevation.clamp(0., 1.) * bg.a() as f32;
        (k >= 1.).then(|| Color32::from_black_alpha(k as u8))
    }
    /// Recessed fields keep a crisp hairline that brightens on hover.
    fn field_stroke(&self, p: Palette) -> Option<(Stroke, Stroke)> {
        Some((
            Stroke::new(1., p.border),
            Stroke::new(1., p.border.lerp_to_gamma(p.fg, 0.35)),
        ))
    }
    fn setting_row_hover(&self, p: Palette) -> Option<Color32> {
        Some(p.fg.gamma_multiply(0.045))
    }
    /// VS Code workbench: rounded panes with a hairline border, a few pixels
    /// apart, lifted slightly above the darker workbench behind them.
    fn pane_frame(&self, c: &Config, p: Palette, bg: Color32) -> Option<PaneFrame> {
        // Scaled by the backdrop alpha so translucent windows stay translucent.
        let lift = (if dark(p) { 0.045 } else { 0.6 }) * bg.a() as f32;
        Some(PaneFrame {
            gap: 6.,
            radius: f32::from(c.corner_radius.min(12)),
            fill: Color32::from_white_alpha(lift as u8),
            stroke: Stroke::new(1., p.border.gamma_multiply(0.7)),
        })
    }
}

#[test]
fn modern_raised_fill_is_a_veil() {
    let c = Config::default();
    let veil = Modern.raised_fill(&c, Color32::from_gray(100)).unwrap();
    assert!(veil.r() == 0 && veil.a() > 0);
    let flat = Config {
        panel_elevation: 0.,
        ..Config::default()
    };
    assert!(Modern.raised_fill(&flat, Color32::from_gray(100)).is_none());
}

#[test]
fn modern_tabs_have_no_outlines_and_merge_into_the_pane() {
    let ctx = egui::Context::default();
    let c = Config {
        ui_style: MODERN.into(),
        ..Config::default()
    };
    let p = crate::theme::palette(&c);
    let mut active = Rect::NOTHING;
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        crate::ui::widgets::sync_style(ui.ctx(), &c);
        crate::ui::widgets::tab_bar(ui, p, |ui| {
            crate::ui::widgets::tab(ui, p, "intro.tex", false);
            active = crate::ui::widgets::tab(ui, p, "main.tex", true).rect;
            crate::ui::widgets::tab(ui, p, "refs.bib", false);
        });
    });
    output.textures_delta.clear();
    assert!(
        !output
            .shapes
            .iter()
            .any(|item| matches!(&item.shape, egui::Shape::Rect(rect) if rect.stroke.width > 0.))
    );
    let mut sides = 0;
    for item in &output.shapes {
        match &item.shape {
            Shape::LineSegment { stroke, .. } => assert_ne!(stroke.color, p.accent),
            Shape::Path(path) => {
                let points = &path.points;
                let end = *points.last().unwrap();
                let side = if end.x > active.right() {
                    active.right()
                } else {
                    active.left()
                };
                assert!(
                    points
                        .iter()
                        .any(|q| (q.x - side).abs() < 0.1 && q.y < end.y - 2.)
                );
                assert!(
                    points
                        .iter()
                        .any(|q| (q.x - side).abs() > 0.1 && q.y > end.y - 2. && q.y < end.y)
                );
                sides += 1;
            }
            _ => {}
        }
    }
    assert_eq!(sides, 2);
    assert_eq!(Modern.default_ui_font().1, egui::FontFamily::Proportional);
    #[cfg(windows)]
    assert_eq!(Modern.default_ui_font().0, "Segoe UI");
    #[cfg(not(windows))]
    assert_eq!(Modern.default_ui_font().0, "Proportional");
    assert!(!Modern.terminal_labels());
}

#[test]
fn status_items_ellipsize_instead_of_overlapping() {
    let ctx = egui::Context::default();
    let c = Config {
        ui_style: MODERN.into(),
        ..Config::default()
    };
    let mut rects = Vec::new();
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        ui.allocate_ui(vec2(120., 22.), |ui| {
            ui.horizontal(|ui| {
                for text in ["LuaLaTeX + Biber (full build)", "Ln 92, Col 1"] {
                    rects.push(Modern.badge(ui, &c, text).rect);
                }
            });
        });
    });
    output.textures_delta.clear();
    assert!(rects[0].width() <= 120.5, "{rects:?}");
    assert!(rects[1].left() >= rects[0].right() - 0.5, "{rects:?}");
    // The long label was cut with an ellipsis.
    assert!(output.shapes.iter().any(|s| matches!(
        &s.shape,
        egui::Shape::Text(t) if t.galley.elided
    )));
}
