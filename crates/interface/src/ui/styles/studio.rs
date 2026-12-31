//! Studio: a drawing office. A grid behind the window, a ruler under the main bar, crop
//! marks at the corners of the panes, cut corners in the buttons and a full status line.
//!
//! Everything is straight and dense: the accent colour marks edges, never surfaces,
//! except the status line and the main action.
use super::{
    ButtonKind,
    graphic::{Bar, Brush, FLOATING, Look, MODERN_LOOK, Skin, Touch, contrast},
    materials::{self, Material},
};
use crate::{theme::Palette, ui::icons::Set};
use egui::{Color32, Rect, Shape, Stroke, StrokeKind, Vec2, pos2, vec2};

pub struct Studio;

static LOOK: Look = Look {
    id: "studio",
    name: "Studio",
    about: "A drawing office: grid, ruler, crop marks and straight edges",
    themes: ["Studio Dark", "Studio Light"],
    icons: Set::Drafting,
    radius: 0,
    gap: 8.,
    bar: 50.,
    side: 52.,
    tool: 36.,
    tab: 34.,
    controls: "own",
    place: FLOATING,
    is_decorated: true,
    ..MODERN_LOOK
};

/// A rectangle with its lower right corner cut.
fn cut(rect: Rect, size: f32) -> Vec<egui::Pos2> {
    vec![
        rect.left_top(),
        rect.right_top(),
        pos2(rect.right(), rect.bottom() - size),
        pos2(rect.right() - size, rect.bottom()),
        rect.left_bottom(),
    ]
}

impl Skin for Studio {
    fn look(&self) -> &'static Look {
        &LOOK
    }
    fn button_radius(&self, chosen: u8) -> u8 {
        chosen.min(4)
    }
    fn window(&self, ctx: &egui::Context, p: Palette, _: Rect, rect: Rect, fill: Color32) -> Shape {
        let strength = if p.is_dark() { 0.16 } else { 0.2 };
        materials::cover(
            ctx,
            rect,
            Material::Grid,
            p.accent.gamma_multiply(strength),
            fill,
        )
    }
    fn bar(&self, b: Brush, rect: Rect, bar: Bar) {
        match bar {
            // A ruler: ten points to a mark, a hundred to a number.
            Bar::Top => {
                let ink = b.p.accent.gamma_multiply(0.75);
                let font = egui::FontId::monospace(8.);
                let count = (rect.width() / 10.) as usize;
                for i in 0..=count {
                    let x = (rect.left() + i as f32 * 10.).round() + 0.5;
                    let tall = match i {
                        _ if i % 10 == 0 => 9.,
                        _ if i % 5 == 0 => 6.,
                        _ => 3.,
                    };
                    let y = rect.bottom() - tall..=rect.bottom();
                    b.painter.vline(x, y, (1., ink));
                    if i % 10 == 0 && i > 0 {
                        let at = pos2(x + 2., rect.bottom() - 10.);
                        let text = (i * 10).to_string();
                        b.painter.text(
                            at,
                            egui::Align2::LEFT_TOP,
                            text,
                            font.clone(),
                            ink.gamma_multiply(0.7),
                        );
                    }
                }
                b.painter
                    .hline(rect.x_range(), rect.bottom() - 0.5, (1., ink));
            }
            Bar::Left => {
                b.painter
                    .vline(rect.right() - 0.5, rect.y_range(), (1., b.p.border));
            }
            Bar::Status => {
                b.painter.rect_filled(rect, 0., b.p.accent);
            }
        }
    }
    fn status_ink(&self, p: Palette) -> Color32 {
        contrast(p.accent)
    }
    fn head(&self, b: Brush, rect: Rect) {
        b.painter
            .rect_filled(rect, 0., b.p.accent.gamma_multiply(0.1));
        b.painter
            .hline(rect.x_range(), rect.bottom() - 0.5, (1., b.p.border));
        let mark = Rect::from_min_size(rect.min, vec2(3., rect.height()));
        b.painter.rect_filled(mark, 0., b.p.accent);
    }
    fn title(&self, text: &str) -> String {
        text.to_uppercase()
    }
    fn pane_line(&self, p: Palette) -> Stroke {
        Stroke::new(1., p.border)
    }
    /// Crop marks, in the space around the pane.
    fn pane(&self, b: Brush, rect: Rect, _: f32) {
        let line = Stroke::new(1., b.p.accent);
        let outside = rect.expand(3.5);
        for (corner, x, y) in [
            (outside.left_top(), 1., 1.),
            (outside.right_top(), -1., 1.),
            (outside.left_bottom(), 1., -1.),
            (outside.right_bottom(), -1., -1.),
        ] {
            let corner = pos2(corner.x.round() + 0.5, corner.y.round() + 0.5);
            b.painter
                .line_segment([corner, corner + vec2(10. * x, 0.)], line);
            b.painter
                .line_segment([corner, corner + vec2(0., 10. * y)], line);
        }
    }
    fn button(&self, b: Brush, rect: Rect, kind: ButtonKind, touch: Touch, _: f32) {
        let points = cut(rect, 8.);
        let (fill, line) = match (kind, touch) {
            (ButtonKind::Primary, Touch::Hover) => (b.p.hot, b.p.hot),
            (ButtonKind::Primary, _) => (b.p.accent, b.p.accent),
            (_, Touch::On) => (b.p.accent.gamma_multiply(0.25), b.p.accent),
            (_, Touch::Hover) => (b.p.accent.gamma_multiply(0.12), b.p.accent),
            _ => (b.p.bg, b.p.strong),
        };
        b.painter
            .add(Shape::convex_polygon(points, fill, Stroke::new(1., line)));
    }
    fn tool(&self, b: Brush, rect: Rect, touch: Touch) {
        let strength = match touch {
            Touch::Rest => return,
            Touch::Hover => 0.12,
            Touch::On => 0.24,
        };
        let line = Stroke::new(1., b.p.accent.gamma_multiply(strength * 3.));
        let fill = b.p.accent.gamma_multiply(strength);
        b.painter.rect(rect, 0., fill, line, StrokeKind::Inside);
    }
    fn side_tool(&self, b: Brush, rect: Rect, touch: Touch) {
        self.tool(b, rect, touch);
        if touch == Touch::On {
            let mark = Rect::from_min_size(rect.min - vec2(6., 0.), vec2(4., rect.height()));
            b.painter.rect_filled(mark, 0., b.p.accent);
        }
    }
    fn track(&self, b: Brush, rect: Rect) {
        let line = Stroke::new(1., b.p.strong);
        b.painter.rect(rect, 0., b.p.bg, line, StrokeKind::Inside);
    }
    fn knob(&self, b: Brush, rect: Rect) {
        b.painter
            .rect_filled(rect, 0., b.p.accent.gamma_multiply(0.24));
        let mut line = rect;
        line.min.y = line.max.y - 3.;
        b.painter.rect_filled(line, 0., b.p.accent);
    }
    fn field(&self, b: Brush, rect: Rect, is_hovered: bool) {
        let line = Stroke::new(1., if is_hovered { b.p.accent } else { b.p.strong });
        b.painter.rect(rect, 0., b.p.bg, line, StrokeKind::Inside);
    }
    fn switch_size(&self) -> Vec2 {
        vec2(32., 16.)
    }
    fn switch(&self, b: Brush, rect: Rect, on: f32) {
        let line = Stroke::new(1., b.p.muted.lerp_to_gamma(b.p.accent, on));
        let fill = b.p.bg.lerp_to_gamma(b.p.accent, on * 0.3);
        b.painter.rect(rect, 0., fill, line, StrokeKind::Inside);
        let left = egui::lerp(rect.left() + 3.0..=rect.right() - 13., on);
        let knob = Rect::from_min_size(pos2(left, rect.top() + 3.), vec2(10., 10.));
        let ink = b.p.soft.lerp_to_gamma(b.p.accent, on);
        b.painter.rect_filled(knob, 0., ink);
    }
    fn row(&self, b: Brush, rect: Rect, is_lit: bool) {
        if !is_lit {
            return;
        }
        b.painter
            .rect_filled(rect, 0., b.p.accent.gamma_multiply(0.26));
        let mark = Rect::from_min_size(rect.min, vec2(3., rect.height()));
        b.painter.rect_filled(mark, 0., b.p.accent);
    }
    fn tree_row(&self, b: Brush, rect: Rect) {
        self.row(b, rect, true);
    }
    fn tab(&self, _: &egui::Context, rect: Rect, p: Palette, touch: Touch) -> Shape {
        let edge = Shape::vline(rect.right() - 0.5, rect.y_range(), (1., p.border));
        let strength = match touch {
            Touch::Rest => return edge,
            Touch::Hover => 0.1,
            Touch::On => 0.2,
        };
        let mut line = rect;
        line.max.y = line.min.y + 3.;
        let line = if touch == Touch::On {
            Shape::rect_filled(line, 0., p.accent)
        } else {
            Shape::Noop
        };
        let fill = Shape::rect_filled(rect, 0., p.accent.gamma_multiply(strength));
        Shape::Vec(vec![fill, edge, line])
    }
    /// The whole height of the bar, as wide as they fit; close is red.
    fn window_button(&self, b: Brush, slot: Rect, index: usize, lit: f32, _: f32) {
        let fill = if index == 3 {
            b.p.error
        } else {
            b.p.accent.gamma_multiply(0.3)
        };
        b.painter.rect_filled(slot, 0., fill.gamma_multiply(lit));
    }
    fn window_ink(&self, p: Palette, index: usize, lit: f32) -> Color32 {
        let hot = if index == 3 { Color32::WHITE } else { p.fg };
        p.soft.lerp_to_gamma(hot, lit)
    }
    fn visuals(&self, style: &mut egui::Style, p: Palette) {
        style.visuals.window_stroke = Stroke::new(1., p.accent);
    }
}
