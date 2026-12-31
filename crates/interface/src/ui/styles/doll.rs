//! Doll: a toy box. Glossy plastic buttons with a thick base, lace under the main bar, a
//! satin ribbon for a status line, gift wrap behind the panes, hearts for switches and
//! window buttons, and icons that are stickers.
//!
//! Plastic is three pieces: a darker base two points lower, the body, and a white shine
//! on the upper half. Everything else is made of circles and of one heart.
use super::{
    ButtonKind,
    graphic::{Bar, Brush, FLOATING, Look, MODERN_LOOK, Skin, Touch, contrast, knob_center},
    materials::{self, Material},
};
use crate::{
    theme::Palette,
    ui::{fonts, icons::Set},
};
use egui::{Color32, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2, pos2, vec2};

pub struct Doll;

static LOOK: Look = Look {
    id: "doll",
    name: "Doll",
    about: "A toy box: glossy plastic, lace, ribbons and hearts",
    themes: ["Doll Night", "Doll Day"],
    is_light: true,
    icons: Set::Stickers,
    font: fonts::ROUND,
    radius: 16,
    gap: 10.,
    bar: 64.,
    side: 54.,
    tool: 38.,
    tab: 44.,
    controls: "own",
    place: FLOATING,
    is_decorated: true,
    ..MODERN_LOOK
};

/// A heart around `center`, `size` wide.
fn heart(center: Pos2, size: f32) -> Vec<Pos2> {
    // x = 16 sin³t; y = 13 cos t − 5 cos 2t − 2 cos 3t − cos 4t.
    let point = |i: usize| {
        let t = i as f32 / 28. * std::f32::consts::TAU;
        let x = 16. * t.sin().powi(3);
        let y = 13. * t.cos() - 5. * (2. * t).cos() - 2. * (3. * t).cos() - (4. * t).cos();
        center + vec2(x, -y - 2.5) * (size / 32.)
    };
    (0..28).map(point).collect()
}

fn paint_heart(b: Brush, center: Pos2, size: f32, fill: Color32) {
    // A concave outline: each half is filled from the axis.
    let points = heart(center, size);
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(center + vec2(0., size * 0.05), fill);
    for point in &points {
        mesh.colored_vertex(*point, fill);
    }
    let count = points.len() as u32;
    for i in 0..count {
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % count);
    }
    b.painter.add(mesh);
    // The same colour around it softens the edge of the mesh.
    b.painter
        .add(Shape::closed_line(points, Stroke::new(1., fill)));
}

/// A shine with four points.
fn sparkle(center: Pos2, size: f32, fill: Color32) -> Shape {
    let point = |i: usize| {
        let long = if i.is_multiple_of(2) {
            size
        } else {
            size * 0.24
        };
        let angle = std::f32::consts::FRAC_PI_4 * i as f32;
        center + long * vec2(angle.sin(), -angle.cos())
    };
    // The outline is concave: two crossed diamonds have the same shape.
    let points: Vec<_> = (0..8).map(point).collect();
    let tall = vec![
        points[0], points[1], points[3], points[4], points[5], points[7],
    ];
    let wide = vec![
        points[2], points[3], points[5], points[6], points[7], points[1],
    ];
    Shape::Vec(vec![
        Shape::convex_polygon(tall, fill, Stroke::NONE),
        Shape::convex_polygon(wide, fill, Stroke::NONE),
    ])
}

/// A piece of plastic.
fn plastic(rect: Rect, radius: f32, color: Color32) -> Vec<Shape> {
    let base = color.lerp_to_gamma(Color32::from_rgb(120, 10, 70), 0.35);
    let body = rect.with_max_y(rect.bottom() - 2.5);
    let mut shine = body.shrink2(vec2(radius.min(body.height() / 2.) * 0.7, 2.5));
    shine.max.y = shine.min.y + body.height() * 0.3;
    vec![
        Shape::rect_filled(rect, radius, base),
        Shape::rect_filled(body, radius, color),
        Shape::rect_filled(shine, shine.height() / 2., Color32::from_white_alpha(110)),
    ]
}

/// A row of stitches.
fn stitches(b: Brush, x: egui::Rangef, y: f32, color: Color32) {
    let line = [pos2(x.min, y), pos2(x.max, y)];
    let stroke = Stroke::new(1.5, color);
    b.painter.extend(Shape::dashed_line(&line, stroke, 6., 4.));
}

/// The pink of the plastic, lighter than the accent colour.
fn candy(p: Palette) -> Color32 {
    p.accent.lerp_to_gamma(
        Color32::from_rgb(255, 170, 214),
        if p.is_dark() { 0.2 } else { 0.55 },
    )
}

fn paper(p: Palette) -> Color32 {
    if p.is_dark() {
        p.panel.lerp_to_gamma(p.accent, 0.25).to_opaque()
    } else {
        Color32::WHITE
    }
}

impl Skin for Doll {
    fn look(&self) -> &'static Look {
        &LOOK
    }
    fn button_radius(&self, chosen: u8) -> u8 {
        chosen.min(14)
    }
    fn window(&self, ctx: &egui::Context, p: Palette, _: Rect, rect: Rect, fill: Color32) -> Shape {
        let strength = if p.is_dark() { 0.07 } else { 0.5 };
        materials::cover(
            ctx,
            rect,
            Material::Hearts,
            Color32::WHITE.gamma_multiply(strength),
            fill,
        )
    }
    fn scene(&self, b: Brush, rect: Rect) {
        let [top, bottom] = [b.p.frame, b.p.frame.lerp_to_gamma(b.p.accent, 0.35)];
        let mut background = self.window(b.painter.ctx(), b.p, rect, rect, top);
        if let Shape::Vec(layers) = &mut background {
            layers[0] = materials::blend(rect, [top, top, bottom, bottom]);
        }
        b.painter.add(background);
        // Clouds of cotton along the floor, two rows deep.
        for (row, (size, color)) in [(74., 0.55), (56., 0.9)].into_iter().enumerate() {
            let white = paper(b.p).gamma_multiply(color);
            let mut x = rect.left() - 20. * row as f32;
            let mut i = row;
            while x < rect.right() + size {
                let radius = size * [1., 0.76, 0.9, 0.7, 1.1][i % 5];
                let y = rect.bottom() + 14. - row as f32 * 6.;
                b.painter.circle_filled(pos2(x, y), radius, white);
                x += radius * 1.25;
                i += 1;
            }
        }
        let shine = Color32::from_white_alpha(210);
        for (x, y, size) in [
            (0.06, 0.16, 16.),
            (0.12, 0.3, 9.),
            (0.92, 0.2, 18.),
            (0.86, 0.36, 10.),
            (0.95, 0.52, 8.),
            (0.04, 0.6, 11.),
        ] {
            let at = rect.min + vec2(x * rect.width(), y * rect.height());
            b.painter.add(sparkle(at, size, shine));
        }
    }
    fn bar(&self, b: Brush, rect: Rect, bar: Bar) {
        match bar {
            Bar::Top => {
                let cloth = rect.with_max_y(rect.bottom() - 9.);
                let [top, bottom] = if b.p.is_dark() {
                    [
                        b.p.frame.lerp_to_gamma(b.p.accent, 0.3),
                        b.p.frame.lerp_to_gamma(b.p.accent, 0.12),
                    ]
                } else {
                    [candy(b.p), candy(b.p).lerp_to_gamma(Color32::WHITE, 0.4)]
                };
                b.painter
                    .add(materials::blend(cloth, [top, top, bottom, bottom]));
                // Lace: half circles with a hole each, under a seam.
                let lace = paper(b.p);
                let mut x = rect.left() + 8.;
                while x < rect.right() + 8. {
                    let at = pos2(x, cloth.bottom() - 1.);
                    b.painter.circle_filled(at, 9., lace);
                    b.painter
                        .circle_filled(at + vec2(0., 3.8), 2., b.p.accent.gamma_multiply(0.6));
                    x += 16.;
                }
                let band = Rect::from_min_max(
                    pos2(rect.left(), cloth.bottom() - 6.),
                    pos2(rect.right(), cloth.bottom()),
                );
                b.painter.rect_filled(band, 0., lace);
                stitches(b, rect.x_range(), band.center().y, b.p.accent);
            }
            Bar::Left => {}
            Bar::Status => {
                b.painter.rect_filled(rect, 0., b.p.accent);
                let shine = rect.with_max_y(rect.top() + rect.height() * 0.4);
                b.painter
                    .rect_filled(shine, 0., Color32::from_white_alpha(34));
                let thread = contrast(b.p.accent).gamma_multiply(0.75);
                stitches(b, rect.x_range(), rect.top() + 3., thread);
                stitches(b, rect.x_range(), rect.bottom() - 3., thread);
            }
        }
    }
    fn status_ink(&self, p: Palette) -> Color32 {
        contrast(p.accent)
    }
    fn head(&self, b: Brush, rect: Rect) {
        let row = rect.shrink2(vec2(14., 0.));
        stitches(
            b,
            row.x_range(),
            rect.bottom() - 1.,
            b.p.accent.gamma_multiply(0.7),
        );
    }
    fn pane_line(&self, p: Palette) -> Stroke {
        Stroke::new(2., candy(p))
    }
    /// A white border outside the pink one, as a cut sticker.
    fn pane(&self, b: Brush, rect: Rect, radius: f32) {
        let line = Stroke::new(3., paper(b.p));
        b.painter
            .rect_stroke(rect, radius, line, StrokeKind::Outside);
    }
    fn button(&self, b: Brush, rect: Rect, kind: ButtonKind, touch: Touch, radius: f32) {
        let color = match (kind, touch) {
            (ButtonKind::Primary, _) | (_, Touch::On) => b.p.accent,
            _ => paper(b.p).lerp_to_gamma(candy(b.p), 0.45),
        };
        let color = if touch == Touch::Hover {
            color.lerp_to_gamma(Color32::WHITE, 0.2)
        } else {
            color
        };
        let radius = if radius > 0. { rect.height() / 2. } else { 0. };
        b.painter.extend(plastic(rect, radius, color));
    }
    fn button_text(&self, p: Palette, kind: ButtonKind) -> Color32 {
        match kind {
            ButtonKind::Primary => contrast(p.accent),
            _ => p.fg,
        }
    }
    fn tool(&self, b: Brush, rect: Rect, touch: Touch) {
        if touch != Touch::Rest {
            let color = if touch == Touch::On {
                candy(b.p)
            } else {
                paper(b.p).gamma_multiply(0.75)
            };
            b.painter.rect_filled(rect, rect.height() * 0.36, color);
        }
    }
    /// A round charm; the one that is open shines.
    fn side_tool(&self, b: Brush, rect: Rect, touch: Touch) {
        let radius = rect.height() / 2.;
        if touch == Touch::Rest {
            b.painter
                .circle_filled(rect.center(), radius - 1., paper(b.p).gamma_multiply(0.6));
            return;
        }
        let color = if touch == Touch::On {
            candy(b.p)
        } else {
            paper(b.p)
        };
        b.painter.extend(plastic(rect, radius, color));
        if touch == Touch::On {
            let at = rect.right_top() + vec2(-3., 5.);
            b.painter.add(sparkle(at, 7., Color32::WHITE));
        }
    }
    fn track(&self, b: Brush, rect: Rect) {
        let half = rect.height() / 2.;
        b.painter.rect_filled(rect, half, paper(b.p));
        let line = Stroke::new(1.5, candy(b.p));
        b.painter.rect_stroke(rect, half, line, StrokeKind::Inside);
    }
    fn knob(&self, b: Brush, rect: Rect) {
        let place = rect.shrink(3.);
        b.painter
            .extend(plastic(place, place.height() / 2., candy(b.p)));
    }
    fn field(&self, b: Brush, rect: Rect, is_hovered: bool) {
        let line = if is_hovered { b.p.accent } else { candy(b.p) };
        b.painter.rect(
            rect,
            rect.height() / 2.,
            paper(b.p).lerp_to_gamma(b.p.bg, 0.4),
            Stroke::new(1.5, line),
            StrokeKind::Inside,
        );
    }
    fn switch_size(&self) -> Vec2 {
        vec2(42., 23.)
    }
    fn switch(&self, b: Brush, rect: Rect, on: f32) {
        let half = rect.height() / 2.;
        let off = b.p.raised;
        b.painter
            .extend(plastic(rect, half, off.lerp_to_gamma(b.p.accent, on)));
        let center = knob_center(rect, on) - vec2(0., 1.);
        let shade = Color32::from_black_alpha(40);
        paint_heart(b, center + vec2(0., 1.5), 19., shade);
        paint_heart(b, center, 18., Color32::WHITE);
    }
    fn row(&self, b: Brush, rect: Rect, is_lit: bool) {
        if !is_lit {
            return;
        }
        let half = rect.height() / 2.;
        b.painter
            .rect_filled(rect, half, candy(b.p).gamma_multiply(0.55));
    }
    fn tree_row(&self, b: Brush, rect: Rect) {
        self.row(b, rect.shrink2(vec2(8., 1.)), true);
    }
    fn tab_track(&self, _: &egui::Context, rect: Rect, p: Palette) -> Shape {
        let row = rect.shrink2(vec2(10., 0.));
        let line = [row.left_bottom(), row.right_bottom()].map(|at| at - vec2(0., 1.));
        let stroke = Stroke::new(1.5, p.accent.gamma_multiply(0.5));
        Shape::Vec(Shape::dashed_line(&line, stroke, 6., 4.))
    }
    fn tab(&self, _: &egui::Context, rect: Rect, p: Palette, touch: Touch) -> Shape {
        let tag = rect.shrink2(vec2(2., 6.));
        let half = tag.height() / 2.;
        match touch {
            Touch::Rest => Shape::Noop,
            Touch::Hover => Shape::rect_filled(tag, half, candy(p).gamma_multiply(0.3)),
            Touch::On => {
                let color = if p.is_dark() {
                    p.panel.lerp_to_gamma(p.accent, 0.45)
                } else {
                    candy(p).lerp_to_gamma(Color32::WHITE, 0.25)
                };
                Shape::Vec(plastic(tag, half, color.to_opaque()))
            }
        }
    }
    /// A star to pin and three hearts.
    fn window_button(&self, b: Brush, slot: Rect, index: usize, lit: f32, seen: f32) {
        const COLORS: [(u8, u8, u8); 4] = [
            (178, 120, 240),
            (255, 190, 60),
            (64, 200, 160),
            (240, 50, 120),
        ];
        let (r, g, blue) = COLORS[index];
        let color = Color32::from_rgb(r, g, blue).gamma_multiply(seen);
        let center = slot.center();
        let size = 23. + 3. * lit;
        paint_heart(b, center, size + 5., Color32::WHITE.gamma_multiply(seen));
        paint_heart(b, center, size, color);
        let shine = Color32::from_white_alpha((150. * seen) as u8);
        b.painter
            .circle_filled(center + vec2(-size * 0.22, -size * 0.2), 2., shine);
    }
    fn window_ink(&self, _: Palette, _: usize, lit: f32) -> Color32 {
        Color32::from_white_alpha((lit * 255.) as u8)
    }
    fn visuals(&self, style: &mut egui::Style, p: Palette) {
        let v = &mut style.visuals;
        v.window_stroke = Stroke::new(2., candy(p));
        v.window_shadow.color = p.accent.gamma_multiply(0.35);
        v.popup_shadow.color = v.window_shadow.color;
    }
}

#[test]
fn hearts_and_sparkles_stay_in_their_place() {
    let center = pos2(50., 50.);
    let points = heart(center, 32.);
    let around = Rect::from_points(&points);
    assert!((around.width() - 32.).abs() < 1.5 && around.height() < 34.);
    assert!(around.center().distance(center) < 3., "{around:?}");
    let shine = sparkle(center, 10., Color32::WHITE).visual_bounding_rect();
    assert!(Rect::from_center_size(center, Vec2::splat(24.)).contains_rect(shine));
}
