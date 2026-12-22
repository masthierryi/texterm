//! The graphical style. The window is built like today's IntelliJ: rounded
//! panes ("islands") over a frame of another shade, a main toolbar, bars of
//! tool window buttons on both sides, and pills for the open tabs.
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

/// Over buttons and rows under the pointer.
pub fn hover_fill(p: Palette) -> Color32 {
    p.fg.gamma_multiply(0.08)
}

/// Text inputs and dropdown fields.
fn field_fill(p: Palette) -> Color32 {
    if p.is_dark() {
        p.bg.lerp_to_gamma(Color32::BLACK, 0.12)
    } else {
        p.bg.lerp_to_gamma(Color32::WHITE, 0.6)
    }
}

fn dialog_fill(p: Palette) -> Color32 {
    p.panel.to_opaque()
}

fn shadow(blur: u8, alpha: u8) -> egui::Shadow {
    egui::Shadow {
        offset: [0, 4],
        blur,
        spread: 0,
        color: Color32::from_black_alpha(alpha),
    }
}

/// A checkmark in the 26 pt check column starting at `left`.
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
    let family = egui::TextStyle::Body.resolve(ui.style()).family;
    let font = egui::FontId::new(c.ui_font_size * 0.92, family);
    // Narrow bars ellipsize the label instead of overflowing its neighbours.
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width((ui.available_width() - 20.).max(0.));
    let galley = ui.painter().layout_job(job);
    let height = ui.available_height().max(galley.size().y + 4.);
    let width = (galley.size().x + 20.).min(ui.available_width().max(0.));
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    if response.hovered() {
        ui.painter()
            .rect_filled(rect.shrink2(vec2(0., 2.)), 5., hover_fill(p));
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
            button_radius: 6,
            card_gap: 0.,
        }
    }
    fn schema(&self) -> &'static [StyleParamSpec] {
        MODERN_SCHEMA
    }
    fn defaults(&self) -> toml::Table {
        table(&[
            ("corner_radius", Value::Integer(10)),
            ("pin_window_controls", Value::Boolean(true)),
            ("sidebar_width", Value::Float(250.)),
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
        c.corner_radius.min(6)
    }
    fn visuals(&self, style: &mut egui::Style, p: Palette, c: &Config) {
        let radius = egui::CornerRadius::same(self.button_radius(c));
        style.spacing.interact_size.y = self.row_height(c);
        style.spacing.button_padding = vec2(8., 3.);
        style.spacing.menu_margin = egui::Margin::same(5);
        let v = &mut style.visuals;
        v.window_corner_radius = egui::CornerRadius::same(c.corner_radius.min(12));
        v.menu_corner_radius = egui::CornerRadius::same(c.corner_radius.min(8));
        v.window_shadow = shadow(32, 90);
        v.popup_shadow = shadow(18, 70);
        v.window_stroke = Stroke::new(1., p.border);
        v.panel_fill = Color32::TRANSPARENT;
        // Menus and every other popup share this surface.
        v.window_fill = p.surface.to_opaque();
        v.extreme_bg_color = field_fill(p);
        v.slider_trailing_fill = true;
        v.weak_text_color = Some(p.soft);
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
        // Slider rails and check boxes stand out; fields sink in.
        v.widgets.inactive.bg_fill = p.surface.lerp_to_gamma(p.fg, 0.22);
        v.widgets.inactive.weak_bg_fill = field_fill(p);
        v.widgets.inactive.fg_stroke.color = p.fg;
        v.widgets.hovered.weak_bg_fill = hover_fill(p);
        v.widgets.open.weak_bg_fill = hover_fill(p);
        v.widgets.hovered.bg_fill = p.fg.gamma_multiply(0.8);
        v.widgets.active.bg_fill = p.accent;
        v.widgets.active.corner_radius = radius;
        // Only what has the focus gets a ring.
        v.widgets.active.bg_stroke = Stroke::new(1.5, p.accent);
        v.selection.stroke = Stroke::new(1.5, p.accent);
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
            ButtonKind::Primary if hovered => p.accent.lerp_to_gamma(p.fg, 0.16),
            ButtonKind::Primary => p.accent,
            _ if selected => p.accent.gamma_multiply(0.26),
            _ if hovered => hover_fill(p),
            _ => Color32::TRANSPARENT,
        };
        painter.rect_filled(rect, radius, fill);
        if kind == ButtonKind::Secondary {
            let color = if selected {
                p.accent
            } else {
                p.border
                    .lerp_to_gamma(p.fg, if hovered { 0.3 } else { 0.12 })
            };
            painter.rect_stroke(rect, radius, (1., color), egui::StrokeKind::Inside);
        }
    }
    fn button_text(&self, p: Palette, kind: ButtonKind) -> Color32 {
        match kind {
            ButtonKind::Primary => contrast(p.accent),
            ButtonKind::Secondary => p.fg,
            ButtonKind::Icon => p.soft,
        }
    }
    fn button_label(&self, label: &str) -> String {
        unbracket(label).to_owned()
    }
    fn badge(&self, ui: &mut Ui, c: &Config, text: &str) -> Response {
        let p = crate::theme::palette(c);
        status_item(ui, c, &unbracket(text).replace("] [", " "), p.soft)
    }
    fn mode_block(&self, ui: &mut Ui, c: &Config, text: &str) -> Response {
        let p = crate::theme::palette(c);
        status_item(ui, c, text, p.soft)
    }
    fn toggle(&self, ui: &mut Ui, p: Palette, label: &str, value: bool) -> bool {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.;
            let (rect, switch) = ui.allocate_exact_size(vec2(28., 16.), Sense::click());
            let on = ui.ctx().animate_bool(switch.id, value);
            let track = if value {
                p.accent
            } else {
                p.surface.lerp_to_gamma(p.fg, 0.22)
            };
            ui.painter().rect_filled(rect, 8., track);
            let x = egui::lerp(rect.left() + 8.0..=rect.right() - 8., on);
            ui.painter().circle_filled(
                pos2(x, rect.center().y),
                5.5,
                if value {
                    contrast(p.accent)
                } else {
                    contrast(p.fg).lerp_to_gamma(p.fg, if p.is_dark() { 0.75 } else { 0. })
                },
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
    /// A title with a line to the right, and the controls set in below it.
    fn section(&self, ui: &mut Ui, c: &Config, title: &str, body: &mut dyn FnMut(&mut Ui)) {
        let p = crate::theme::palette(c);
        ui.add_space(14.);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 10.;
            let font = crate::ui::fonts::strong(ui.ctx(), c.ui_font_size);
            ui.label(egui::RichText::new(title).font(font).color(p.fg));
            let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.), Sense::hover());
            ui.painter()
                .hline(line.x_range(), line.center().y, (1., p.border));
        });
        egui::Frame::new()
            .inner_margin(egui::Margin {
                left: 14,
                right: 4,
                top: 8,
                bottom: 6,
            })
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 10.;
                body(ui);
            });
    }
    fn modal_frame(&self, style: &egui::Style, p: Palette) -> egui::Frame {
        egui::Frame::popup(style)
            .fill(dialog_fill(p))
            .inner_margin(16)
            .stroke(Stroke::new(1., p.border))
            .corner_radius(style.visuals.window_corner_radius)
            .shadow(style.visuals.window_shadow)
    }
    /// Identical to the menu bar's dropdowns (egui's menu frame from `visuals`).
    fn popup_frame(&self, style: &egui::Style, _: Palette) -> egui::Frame {
        egui::Frame::menu(style)
    }
    fn row_height(&self, c: &Config) -> f32 {
        (c.ui_font_size * 1.75).round().max(20.)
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
            painter.rect_filled(rect, 5., p.selection);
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
        2.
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
        (crate::ui::fonts::INTER, egui::FontFamily::Proportional)
    }
    fn terminal_labels(&self) -> bool {
        false
    }
    /// Tabs float on the pane: the track itself draws nothing.
    fn paint_tab_track(
        &self,
        _: &Painter,
        _: ShapeIdx,
        _: Rect,
        _: Palette,
        _: Option<Rect>,
        _: u8,
    ) {
    }
    /// The open tab is a tinted pill, and the one under the pointer a gray one.
    fn paint_tab(
        &self,
        painter: &Painter,
        behind: ShapeIdx,
        rect: Rect,
        p: Palette,
        active: bool,
        hovered: bool,
    ) {
        let pill = rect.shrink2(vec2(0., (rect.height() * 0.12).round()));
        let (fill, stroke) = if active {
            let line = Stroke::new(1., p.accent.gamma_multiply(0.45));
            (p.accent.gamma_multiply(0.16), line)
        } else if hovered {
            (hover_fill(p), Stroke::NONE)
        } else {
            return;
        };
        painter.set(
            behind,
            egui::epaint::RectShape::new(pill, 6., fill, stroke, egui::StrokeKind::Inside),
        );
    }
    fn tab_text(&self, p: Palette, active: bool) -> Color32 {
        if active { p.fg } else { p.soft }
    }
    fn paint_marker(&self, painter: &Painter, rect: Rect, p: Palette, kind: Marker, hovered: bool) {
        let center = rect.center();
        if hovered {
            painter.rect_filled(
                Rect::from_center_size(center, vec2(16., 16.)),
                4.,
                hover_fill(p),
            );
        }
        let color = if hovered { p.fg } else { p.soft };
        let stroke = Stroke::new(1.2, color);
        match kind {
            Marker::Close => {
                for y in [-3., 3.] {
                    let d = vec2(3., y);
                    painter.line_segment([center - d, center + d], stroke);
                }
            }
            // What is open points down, and what is folded points right.
            Marker::Minus | Marker::Plus => {
                let turn = |x: f32, y: f32| {
                    if kind == Marker::Minus {
                        vec2(x, y)
                    } else {
                        vec2(y, -x)
                    }
                };
                let points = [turn(-3.5, -1.5), turn(0., 2.), turn(3.5, -1.5)];
                painter.add(Shape::line(points.map(|d| center + d).to_vec(), stroke));
            }
        }
    }
    /// An info glyph instead of bracketed `[?]` text.
    fn paint_info(&self, painter: &Painter, rect: Rect, p: Palette, hovered: bool) {
        let color = if hovered { p.accent } else { p.soft };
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
            painter.rect_filled(
                rect.shrink2(vec2(4., 0.)),
                5.,
                p.accent.gamma_multiply(0.18),
            );
        }
        for level in 0..depth {
            let x = (rect.left() + 16. + level as f32 * 13.).round() + 0.5;
            painter.vline(x, rect.y_range(), (1., p.border.gamma_multiply(0.6)));
        }
        let indent = depth as f32 * 13.;
        if let Some(expanded) = folder {
            let c = rect.left_center() + vec2(indent + 16., 0.);
            let points = if expanded {
                vec![c + vec2(-3.5, -1.5), c + vec2(0., 2.), c + vec2(3.5, -1.5)]
            } else {
                vec![c + vec2(-1.5, -3.5), c + vec2(2., 0.), c + vec2(-1.5, 3.5)]
            };
            painter.add(Shape::line(points, Stroke::new(1.3, p.soft)));
        }
        indent + 34.
    }
    fn has_shell(&self) -> bool {
        true
    }
    fn tab_height(&self, c: &Config) -> f32 {
        (c.ui_font_size * 2.6).round().max(28.)
    }
    fn window_fill(&self, p: Palette) -> Color32 {
        p.frame
    }
    /// Recessed fields keep a crisp hairline that brightens on hover.
    fn field_stroke(&self, p: Palette) -> Option<(Stroke, Stroke)> {
        Some((
            Stroke::new(1., p.border),
            Stroke::new(1., p.border.lerp_to_gamma(p.fg, 0.35)),
        ))
    }
    fn setting_row_hover(&self, p: Palette) -> Option<Color32> {
        Some(p.fg.gamma_multiply(0.04))
    }
    fn pane_frame(&self, c: &Config, p: Palette) -> Option<PaneFrame> {
        // A translucent window keeps translucent panes.
        let alpha = c.window_opacity.clamp(0., 1.);
        let contrast = (c.panel_elevation * 2.).clamp(0., 1.);
        Some(PaneFrame {
            gap: 6.,
            radius: f32::from(c.corner_radius.min(12)),
            fill: p.bg.to_opaque().gamma_multiply(alpha),
            panel: p
                .bg
                .lerp_to_gamma(p.panel, contrast)
                .to_opaque()
                .gamma_multiply(alpha),
            stroke: Stroke::new(1., p.border.gamma_multiply(0.7)),
        })
    }
}

#[test]
fn only_the_open_tab_is_a_pill() {
    let ctx = egui::Context::default();
    let c = Config {
        ui_style: MODERN.into(),
        ..Config::default()
    };
    let p = crate::theme::palette(&c);
    let mut open = Rect::NOTHING;
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        crate::ui::widgets::sync_style(ui.ctx(), &c);
        crate::ui::widgets::tab_bar(ui, p, |ui| {
            crate::ui::widgets::tab(ui, p, "intro.tex", false);
            open = crate::ui::widgets::tab(ui, p, "main.tex", true).rect;
            crate::ui::widgets::tab(ui, p, "refs.bib", false);
        });
    });
    output.textures_delta.clear();
    let outlined: Vec<_> = output
        .shapes
        .iter()
        .filter_map(|item| match &item.shape {
            Shape::Rect(rect) if rect.stroke.width > 0. => Some(rect.rect),
            _ => None,
        })
        .collect();
    assert_eq!(outlined.len(), 1);
    assert!(open.contains_rect(outlined[0]));
}

#[test]
fn panes_differ_from_the_frame_and_follow_the_opacity() {
    for (name, p) in crate::theme::all() {
        let c = Config {
            ui_style: MODERN.into(),
            theme: name.clone(),
            ..Config::default()
        };
        let frame = Modern.pane_frame(&c, p).unwrap();
        assert_ne!(frame.fill, Modern.window_fill(p), "{name}");
        assert_eq!(frame.fill.a(), 255);
        let clear = Config {
            window_opacity: 0.4,
            ..c
        };
        assert_eq!(Modern.pane_frame(&clear, p).unwrap().panel.a(), 102);
    }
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
