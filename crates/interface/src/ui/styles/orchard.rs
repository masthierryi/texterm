//! Orchard: glass over a soft light. Panes float with a shadow, the side bar is a dock,
//! what is pressed is a pill and the icons are coloured tiles.
//!
//! The light behind the window is one mesh of four colours; the glass is white with
//! transparency over it, never a blur, so it costs nothing to draw.
use super::{
    ButtonKind,
    graphic::{Bar, Brush, Look, MODERN_LOOK, Skin, Touch, contrast, knob_center, shadow},
    materials,
};
use crate::{theme::Palette, ui::icons::Set};
use egui::{Color32, Rect, Shape, Stroke, StrokeKind, Vec2, vec2};

pub struct Orchard;

static LOOK: Look = Look {
    id: "orchard",
    name: "Orchard",
    about: "Glass over a soft light, floating panes and a dock of colored tiles",
    themes: ["Orchard Dark", "Orchard Light"],
    icons: Set::Tiles,
    radius: 14,
    gap: 10.,
    bar: 56.,
    side: 52.,
    tool: 36.,
    tab: 42.,
    controls: "mac",
    controls_side: "left",
    ..MODERN_LOOK
};

/// White over the light: `strength` from 0 to 1.
fn glass(p: Palette, strength: f32) -> Color32 {
    let most = if p.is_dark() { 44. } else { 190. };
    Color32::from_white_alpha((most * strength) as u8)
}

/// A piece of glass: its surface and the light on its edge.
fn pane_of_glass(b: Brush, rect: Rect, radius: f32, strength: f32) {
    b.painter.rect_filled(rect, radius, glass(b.p, strength));
    let edge = Stroke::new(1., glass(b.p, 0.8));
    b.painter
        .rect_stroke(rect, radius, edge, StrokeKind::Inside);
}

/// A solid piece that rests on the window.
fn raised(p: Palette, rect: Rect, radius: f32) -> Shape {
    let white = if p.is_dark() { 0.2 } else { 1. };
    let fill = p.bg.lerp_to_gamma(Color32::WHITE, white).to_opaque();
    Shape::Vec(vec![
        shadow(1, 4, 70).as_shape(rect, radius).into(),
        Shape::rect_filled(rect, radius, fill),
    ])
}

#[test]
fn pane_corners_cover_square_child_fills() {
    let ctx = egui::Context::default();
    let p = crate::theme::palette(&crate::config::Config::default());
    let mut out = ctx.run_ui(Default::default(), |ui| {
        Orchard.pane(
            Brush {
                p,
                painter: ui.painter(),
            },
            Rect::from_min_size(egui::Pos2::ZERO, vec2(200., 100.)),
            14.,
        );
    });
    out.textures_delta.clear();
    assert!(out.shapes.iter().any(|s| matches!(s.shape, Shape::Mesh(_))));
}

impl Skin for Orchard {
    fn look(&self) -> &'static Look {
        &LOOK
    }
    fn button_radius(&self, chosen: u8) -> u8 {
        chosen.min(9)
    }
    fn window(
        &self,
        _: &egui::Context,
        p: Palette,
        whole: Rect,
        rect: Rect,
        fill: Color32,
    ) -> Shape {
        let light = |r, g, blue| {
            let amount = if p.is_dark() { 0.36 } else { 0.42 };
            p.frame.lerp_to_gamma(Color32::from_rgb(r, g, blue), amount)
        };
        let corners = [
            light(150, 92, 246),
            light(64, 140, 255),
            light(255, 120, 168),
            light(48, 196, 200),
        ];
        let [nw, ne, sw, se] = corners;
        let colors = [
            rect.left_top(),
            rect.right_top(),
            rect.left_bottom(),
            rect.right_bottom(),
        ]
        .map(|at| {
            let uv = (at - whole.min) / whole.size();
            nw.lerp_to_gamma(ne, uv.x)
                .lerp_to_gamma(sw.lerp_to_gamma(se, uv.x), uv.y)
                .gamma_multiply(fill.a() as f32 / 255.)
        });
        materials::blend(rect, colors)
    }
    fn bar(&self, b: Brush, rect: Rect, bar: Bar) {
        if bar == Bar::Left {
            let mut dock = rect.shrink2(vec2(5., 0.));
            dock.min.y += 2.;
            dock.max.y -= 2.;
            pane_of_glass(b, dock, 14., 0.5);
        }
    }
    fn status_ink(&self, p: Palette) -> Color32 {
        p.fg
    }
    fn head(&self, _: Brush, _: Rect) {}
    fn pane(&self, b: Brush, rect: Rect, radius: f32) {
        // Cover square fills painted by children after the pane background.
        b.painter.add(crate::ui::widgets::corner_masks(
            rect, radius, b.p.frame, [true; 4],
        ));
        b.painter
            .rect_stroke(rect, radius, (1., glass(b.p, 0.55)), StrokeKind::Inside);
    }
    fn pane_shadow(&self, p: Palette) -> Option<egui::Shadow> {
        Some(shadow(5, 18, if p.is_dark() { 120 } else { 48 }))
    }
    fn button(&self, b: Brush, rect: Rect, kind: ButtonKind, touch: Touch, radius: f32) {
        let radius = if radius > 0. { rect.height() / 2. } else { 0. };
        let fill = match (kind, touch) {
            (ButtonKind::Primary, _) | (_, Touch::On) => b.p.accent,
            _ => {
                b.painter.add(raised(b.p, rect, radius));
                Color32::TRANSPARENT
            }
        };
        b.painter.rect_filled(rect, radius, fill);
        if fill != Color32::TRANSPARENT {
            // Light on the upper half, as on a drop.
            let mut top = rect.shrink(1.);
            top.max.y = rect.center().y;
            let half = egui::CornerRadius {
                sw: 0,
                se: 0,
                ..egui::CornerRadius::same((radius - 1.).max(0.) as u8)
            };
            b.painter
                .rect_filled(top, half, Color32::from_white_alpha(38));
        }
        if touch == Touch::Hover {
            b.painter
                .rect_filled(rect, radius, Color32::from_white_alpha(26));
        }
    }
    fn tool(&self, b: Brush, rect: Rect, touch: Touch) {
        match touch {
            Touch::Rest => {}
            Touch::Hover => pane_of_glass(b, rect, 9., 0.55),
            Touch::On => pane_of_glass(b, rect, 9., 1.),
        }
    }
    /// In the dock what is open has a dot beside it.
    fn side_tool(&self, b: Brush, rect: Rect, touch: Touch) {
        if touch != Touch::Rest {
            b.painter.rect_filled(rect, 10., glass(b.p, 0.8));
        }
        if touch == Touch::On {
            let dot = rect.left_center() + vec2(2., 0.);
            b.painter.circle_filled(dot, 2.2, b.p.fg);
        }
    }
    fn track(&self, b: Brush, rect: Rect) {
        let shade = if b.p.is_dark() { 70 } else { 22 };
        let half = rect.height() / 2.;
        b.painter
            .rect_filled(rect, half, Color32::from_black_alpha(shade));
    }
    fn knob(&self, b: Brush, rect: Rect) {
        let knob = rect.shrink(2.5);
        b.painter.add(raised(b.p, knob, knob.height() / 2.));
    }
    fn field(&self, b: Brush, rect: Rect, is_hovered: bool) {
        let strength = if is_hovered { 0.9 } else { 0.55 };
        pane_of_glass(b, rect, rect.height() / 2., strength);
    }
    fn field_ink(&self, p: Palette) -> Color32 {
        p.fg.gamma_multiply(0.75)
    }
    fn switch_size(&self) -> Vec2 {
        vec2(36., 21.)
    }
    fn switch(&self, b: Brush, rect: Rect, on: f32) {
        let half = rect.height() / 2.;
        let track = b.p.raised.lerp_to_gamma(b.p.success, on);
        b.painter.rect_filled(rect, half, track);
        let place = Rect::from_center_size(knob_center(rect, on), Vec2::splat(rect.height() - 4.));
        b.painter
            .add(shadow(1, 3, 90).as_shape(place, half).to_owned());
        b.painter
            .circle_filled(place.center(), half - 2., Color32::WHITE);
    }
    fn row(&self, b: Brush, rect: Rect, is_lit: bool) {
        if !is_lit {
            return;
        }
        b.painter.rect_filled(rect, 7., b.p.accent);
    }
    fn row_ink(&self, p: Palette, is_lit: bool) -> Color32 {
        if is_lit { contrast(p.accent) } else { p.fg }
    }
    fn tree_row(&self, b: Brush, rect: Rect) {
        let row = rect.shrink2(vec2(8., 1.));
        b.painter
            .rect_filled(row, 8., b.p.accent.gamma_multiply(0.34));
    }
    fn tab_track(&self, _: &egui::Context, _: Rect, _: Palette) -> Shape {
        Shape::Noop
    }
    fn tab(&self, _: &egui::Context, rect: Rect, p: Palette, touch: Touch) -> Shape {
        let pill = rect.shrink2(vec2(2., 6.));
        match touch {
            Touch::Rest => Shape::Noop,
            Touch::Hover => Shape::rect_filled(pill, pill.height() / 2., p.fg.gamma_multiply(0.07)),
            Touch::On => raised(p, pill, pill.height() / 2.),
        }
    }
    fn visuals(&self, style: &mut egui::Style, p: Palette) {
        style.visuals.window_stroke = Stroke::new(1., glass(p, 0.55).to_opaque());
        style.visuals.window_stroke.color = p.strong;
    }
}
