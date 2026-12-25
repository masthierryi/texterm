//! Blocks: a world of cubes. The main bar is the sky over a line of grass, the side bar
//! is the earth under it, buttons are cut stone, the status line is wood, and the icons
//! are 16 by 16 pixels.
//!
//! Nothing has a round corner or a line thinner than a pixel of the style (`PIXEL`, 3
//! points, or 2 in the small pieces). Light comes from above and from the left. All
//! textures are made by `materials`; the landscape is made here, from a table of heights.
#[cfg(test)]
use super::graphic::contrast;
use super::{
    ButtonKind,
    graphic::{Bar, Brush, Look, MODERN_LOOK, Skin, Touch},
    materials::{self, Material, PIXEL},
};
use crate::{
    theme::Palette,
    ui::{fonts, icons::Set},
};
use egui::{Color32, Rect, Shape, Stroke, StrokeKind, Vec2, pos2, vec2};

pub struct Blocks;

static LOOK: Look = Look {
    id: "blocks",
    name: "Blocks",
    about: "A world of cubes: sky, grass, stone and wood, all in pixels",
    themes: ["Blocks Night", "Blocks Day"],
    is_light: true,
    icons: Set::Pixels,
    font: fonts::PIXEL,
    radius: 0,
    gap: 6.,
    bar: 64.,
    tool: 40.,
    controls: "own",
    ..MODERN_LOOK
};

const EDGE: Color32 = Color32::from_rgb(22, 18, 15);
const WOOD: Color32 = Color32::from_rgb(122, 84, 50);
const EARTH: Color32 = Color32::from_rgb(121, 85, 58);
const GRASS: Color32 = Color32::from_rgb(108, 184, 62);

/// Darker things at night, with the same hue.
fn at_night(p: Palette, color: Color32) -> Color32 {
    if p.is_dark() {
        color.lerp_to_gamma(Color32::from_rgb(14, 16, 34), 0.34)
    } else {
        color
    }
}

/// Light above and on the left, shade below and on the right, `size` wide: the piece
/// looks high, or sunken when `is_sunken`.
fn bevel(rect: Rect, fill: Color32, size: f32, is_sunken: bool) -> Vec<Shape> {
    let light = Color32::from_white_alpha(if is_sunken { 26 } else { 74 });
    let shade = Color32::from_black_alpha(if is_sunken { 120 } else { 96 });
    let (top, bottom) = if is_sunken {
        (shade, light)
    } else {
        (light, shade)
    };
    let bar = |a: egui::Pos2, b: egui::Pos2, color| {
        Shape::rect_filled(Rect::from_two_pos(a, b), 0., color)
    };
    let (min, max) = (rect.min, rect.max);
    vec![
        Shape::rect_filled(rect, 0., fill),
        bar(min, pos2(max.x, min.y + size), top),
        bar(pos2(min.x, min.y + size), pos2(min.x + size, max.y), top),
        bar(pos2(min.x + size, max.y - size), max, bottom),
        bar(
            pos2(max.x - size, min.y + size),
            pos2(max.x, max.y - size),
            bottom,
        ),
    ]
}

/// A cube of `material` seen from the front, with a black outline.
fn cube(b: Brush, rect: Rect, material: Material, tint: Color32) {
    b.painter.rect_filled(rect, 0., EDGE);
    let inside = rect.shrink(2.);
    materials::cover(b.painter, inside, material, tint);
    b.painter
        .extend(bevel(inside, Color32::TRANSPARENT, 2., false));
}

/// The place where one thing fits.
fn slot(b: Brush, rect: Rect, touch: Touch) {
    let stone = if b.p.is_dark() {
        Color32::from_rgb(66, 60, 58)
    } else {
        Color32::from_rgb(158, 150, 142)
    };
    b.painter.extend(bevel(rect, stone, 2., true));
    if touch != Touch::Rest {
        b.painter
            .rect_filled(rect.shrink(2.), 0., Color32::from_white_alpha(38));
    }
    if touch == Touch::On {
        let line = Stroke::new(3., Color32::WHITE);
        b.painter
            .rect_stroke(rect.expand(1.), 0., line, StrokeKind::Outside);
        let line = Stroke::new(1., EDGE);
        b.painter
            .rect_stroke(rect.expand(4.), 0., line, StrokeKind::Outside);
    }
}

fn sky(p: Palette) -> [Color32; 2] {
    if p.is_dark() {
        [Color32::from_rgb(16, 20, 46), Color32::from_rgb(44, 48, 92)]
    } else {
        [
            Color32::from_rgb(108, 178, 246),
            Color32::from_rgb(178, 220, 255),
        ]
    }
}

/// Clouds by day and stars by night, always in the same places.
fn above(b: Brush, rect: Rect, cell: f32) {
    let [top, bottom] = sky(b.p);
    materials::blend(b.painter, rect, [top, top, bottom, bottom]);
    let painter = b
        .painter
        .with_clip_rect(rect.intersect(b.painter.clip_rect()));
    let square = |x: f32, y: f32, w: f32, h: f32, color| {
        let min = rect.min + vec2(x, y) * cell;
        painter.rect_filled(Rect::from_min_size(min, vec2(w, h) * cell), 0., color);
    };
    let across = rect.width() / cell;
    let down = rect.height() / cell;
    if b.p.is_dark() {
        let mut state = 0x51_u32;
        for _ in 0..(across * down / 90.) as usize {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let x = (state >> 16) as f32 / 65536. * across;
            let y = (state & 0xFFFF) as f32 / 65536. * down * 0.85;
            let white = Color32::from_white_alpha(70 + (state >> 24) as u8 / 2);
            square(x.floor(), y.floor(), 1., 1., white);
        }
        return;
    }
    let white = Color32::from_white_alpha(150);
    let mut x = 6.;
    let mut i = 0_usize;
    while x < across {
        let y = [2., 7., 4., 9., 3.][i % 5] * down / 16.;
        let wide = [16., 10., 22., 12.][i % 4];
        square(x, y.floor(), wide, 2., white);
        square(x + 3., y.floor() - 2., wide - 7., 2., white);
        square(x + 5., y.floor() + 2., wide - 4., 1., white);
        x += wide + [18., 34., 12., 26., 40.][i % 5];
        i += 1;
    }
}

impl Skin for Blocks {
    fn look(&self) -> &'static Look {
        &LOOK
    }
    fn button_radius(&self, _: u8) -> u8 {
        0
    }
    fn window(&self, b: Brush, rect: Rect) {
        let stone = at_night(b.p, Color32::from_rgb(150, 146, 142));
        materials::cover(b.painter, rect, Material::Stone, stone);
    }
    fn scene(&self, b: Brush, rect: Rect) {
        above(b, rect, 6.);
        let cell = 48.;
        // The sun, or the moon.
        let round = Rect::from_min_size(rect.right_top() + vec2(-190., 60.), Vec2::splat(72.));
        let (disc, halo) = if b.p.is_dark() {
            (Color32::from_rgb(226, 230, 240), 20)
        } else {
            (Color32::from_rgb(255, 236, 130), 70)
        };
        b.painter
            .rect_filled(round.expand(12.), 0., Color32::from_white_alpha(halo));
        b.painter.rect_filled(round, 0., disc);
        const HEIGHTS: [usize; 18] = [2, 2, 3, 3, 2, 1, 1, 2, 2, 1, 1, 1, 2, 3, 4, 3, 3, 2];
        let columns = (rect.width() / cell).ceil() as usize;
        for i in 0..columns {
            let height = HEIGHTS[i % HEIGHTS.len()];
            let top = rect.bottom() - height as f32 * cell;
            let left = rect.left() + i as f32 * cell;
            let earth = Rect::from_min_max(pos2(left, top), pos2(left + cell, rect.bottom()));
            materials::cover(b.painter, earth, Material::Dirt, at_night(b.p, EARTH));
            if height > 2 {
                let stone = earth.with_min_y(top + 2. * cell);
                let grey = at_night(b.p, Color32::from_rgb(150, 146, 142));
                materials::cover(b.painter, stone, Material::Stone, grey);
            }
            materials::grass(b.painter, earth.x_range(), top, at_night(b.p, GRASS));
            // A tree here and there.
            if i % 7 == 3 && height < 4 {
                let trunk =
                    Rect::from_min_size(pos2(left + 18., top - 1.6 * cell), vec2(15., 1.6 * cell));
                materials::cover(b.painter, trunk, Material::Planks, at_night(b.p, WOOD));
                let leaves = at_night(b.p, Color32::from_rgb(74, 140, 52));
                for (x, y, w, h) in [(-0.8, -2.6, 2.6, 1.2), (-0.3, -3.3, 1.6, 0.8)] {
                    let min = pos2(left + x * cell, top + y * cell);
                    let place = Rect::from_min_size(min, vec2(w, h) * cell);
                    materials::cover(b.painter, place, Material::Dirt, leaves);
                }
            }
        }
    }
    fn bar(&self, b: Brush, rect: Rect, bar: Bar) {
        match bar {
            Bar::Top => {
                let ground = rect.with_min_y(rect.bottom() - 4. * PIXEL);
                above(b, rect.with_max_y(ground.top()), 3.);
                materials::cover(b.painter, ground, Material::Dirt, at_night(b.p, EARTH));
                materials::grass(
                    b.painter,
                    rect.x_range(),
                    ground.top(),
                    at_night(b.p, GRASS),
                );
            }
            Bar::Left => {
                materials::cover(b.painter, rect, Material::Dirt, at_night(b.p, EARTH));
                let edge = rect.with_min_x(rect.right() - 2.);
                b.painter.rect_filled(edge, 0., EDGE);
            }
            Bar::Status => {
                materials::cover(b.painter, rect, Material::Planks, at_night(b.p, WOOD));
                let edge = rect.with_max_y(rect.top() + 2.);
                b.painter.rect_filled(edge, 0., EDGE);
            }
        }
    }
    fn status_ink(&self, _: Palette) -> Color32 {
        Color32::from_rgb(255, 244, 218)
    }
    fn head(&self, b: Brush, rect: Rect) {
        let stone = b.p.panel.lerp_to_gamma(b.p.fg, 0.14);
        materials::cover(b.painter, rect, Material::Stone, stone);
        b.painter
            .extend(bevel(rect, Color32::TRANSPARENT, 2., false));
    }
    fn pane_line(&self, _: Palette) -> Stroke {
        Stroke::new(3., EDGE)
    }
    fn button(&self, b: Brush, rect: Rect, kind: ButtonKind, touch: Touch, _: f32) {
        let mut stone = match kind {
            ButtonKind::Primary => at_night(b.p, Color32::from_rgb(126, 205, 76)),
            _ => at_night(b.p, Color32::from_rgb(200, 196, 190)),
        };
        if touch == Touch::Hover {
            stone = stone.lerp_to_gamma(Color32::WHITE, 0.16);
        }
        cube(b, rect, Material::Stone, stone);
        if touch != Touch::Rest {
            let line = Stroke::new(2., Color32::WHITE);
            b.painter.rect_stroke(rect, 0., line, StrokeKind::Inside);
        }
    }
    fn button_text(&self, p: Palette, kind: ButtonKind) -> Color32 {
        match kind {
            ButtonKind::Icon => p.soft,
            _ if p.is_dark() => Color32::WHITE,
            _ => Color32::from_rgb(28, 23, 20),
        }
    }
    fn tool(&self, b: Brush, rect: Rect, touch: Touch) {
        if touch != Touch::Rest {
            slot(b, rect.shrink(2.), touch);
        }
    }
    fn side_tool(&self, b: Brush, rect: Rect, touch: Touch) {
        slot(b, rect.shrink(1.), touch);
    }
    fn track(&self, b: Brush, rect: Rect) {
        b.painter.rect_filled(rect, 0., EDGE);
        let stone = at_night(b.p, Color32::from_rgb(120, 116, 110));
        materials::cover(b.painter, rect.shrink(2.), Material::Stone, stone);
    }
    fn knob(&self, b: Brush, rect: Rect) {
        cube(
            b,
            rect,
            Material::Planks,
            at_night(b.p, WOOD.lerp_to_gamma(Color32::WHITE, 0.3)),
        );
    }
    fn field(&self, b: Brush, rect: Rect, is_hovered: bool) {
        let line = if is_hovered { Color32::WHITE } else { EDGE };
        b.painter
            .rect(rect, 0., b.p.bg, Stroke::new(2., line), StrokeKind::Inside);
    }
    fn track_ink(&self, p: Palette, is_on: bool) -> Color32 {
        self.status_ink(p)
            .gamma_multiply(if is_on { 1. } else { 0.7 })
    }
    fn switch_size(&self) -> Vec2 {
        vec2(40., 20.)
    }
    fn switch(&self, b: Brush, rect: Rect, on: f32) {
        let off = at_night(b.p, Color32::from_rgb(110, 104, 98));
        let groove = off.lerp_to_gamma(at_night(b.p, GRASS), on);
        b.painter.rect_filled(rect, 0., EDGE);
        b.painter.extend(bevel(rect.shrink(2.), groove, 2., true));
        let left = egui::lerp(rect.left()..=rect.right() - rect.height(), on);
        let block = Rect::from_min_size(pos2(left, rect.top()), Vec2::splat(rect.height()));
        cube(b, block, Material::Stone, Color32::from_rgb(196, 192, 186));
    }
    fn row(&self, b: Brush, rect: Rect) {
        b.painter.rect_filled(rect, 0., b.p.selection);
        let line = Stroke::new(2., Color32::from_white_alpha(200));
        b.painter.rect_stroke(rect, 0., line, StrokeKind::Inside);
    }
    fn tree_row(&self, b: Brush, rect: Rect) {
        self.row(b, rect.shrink2(vec2(4., 0.)));
    }
    fn tab_track(&self, _: &egui::Context, rect: Rect, _: Palette) -> Shape {
        Shape::hline(rect.x_range(), rect.bottom() - 1., (2., EDGE))
    }
    /// A sign: the open one is lighter and has grass on top.
    fn tab(&self, _: &egui::Context, rect: Rect, p: Palette, touch: Touch) -> Shape {
        let sign = rect.shrink2(vec2(1., 0.)).with_min_y(rect.top() + 5.);
        let fill = match touch {
            Touch::Rest => return Shape::Noop,
            Touch::Hover => p.panel,
            Touch::On => p.surface.lerp_to_gamma(p.fg, 0.06),
        };
        let mut shapes = vec![Shape::rect_filled(sign, 0., EDGE)];
        shapes.extend(bevel(sign.shrink(2.), fill.to_opaque(), 2., false));
        if touch == Touch::On {
            let grass = at_night(p, GRASS);
            let mut x = sign.left() + 2.;
            let mut i = 0;
            while x < sign.right() - 2. {
                let blade = [6., 9., 6., 3., 6., 9., 3.][i % 7];
                let wide = PIXEL.min(sign.right() - 2. - x);
                let place = Rect::from_min_size(pos2(x, sign.top() + 2.), vec2(wide, blade));
                shapes.push(Shape::rect_filled(place, 0., grass));
                x += PIXEL;
                i += 1;
            }
        }
        Shape::Vec(shapes)
    }
    fn tab_height(&self) -> f32 {
        42.
    }
    fn window_button(&self, b: Brush, slot: Rect, index: usize, lit: f32, seen: f32) {
        const COLORS: [(u8, u8, u8); 4] =
            [(74, 122, 222), (232, 178, 50), (92, 171, 55), (216, 70, 47)];
        let (r, g, blue) = COLORS[index];
        let color = Color32::from_rgb(r, g, blue).lerp_to_gamma(Color32::WHITE, lit * 0.3);
        let place = Rect::from_center_size(slot.center(), Vec2::splat(24.));
        b.painter.rect_filled(place, 0., EDGE.gamma_multiply(seen));
        let inside = place.shrink(2.);
        for shape in bevel(inside, color, 2., false) {
            let mut shape = shape;
            if let Shape::Rect(rect) = &mut shape {
                rect.fill = rect.fill.gamma_multiply(seen);
            }
            b.painter.add(shape);
        }
    }
    fn window_ink(&self, _: Palette, _: usize, _: f32) -> Color32 {
        EDGE
    }
    fn visuals(&self, style: &mut egui::Style, _: Palette) {
        let v = &mut style.visuals;
        v.window_stroke = Stroke::new(3., EDGE);
        v.window_shadow = egui::Shadow {
            offset: [6, 6],
            blur: 0,
            spread: 0,
            color: Color32::from_black_alpha(110),
        };
        v.popup_shadow = v.window_shadow;
    }
}

#[test]
fn text_reads_over_the_materials() {
    for name in LOOK.themes {
        let p = crate::theme::find(name).unwrap();
        let wood = at_night(p, WOOD);
        assert_eq!(contrast(wood), Color32::WHITE);
        let [top, bottom] = sky(p);
        for color in [top, bottom] {
            assert_eq!(contrast(color) == Color32::WHITE, p.is_dark(), "{name}");
        }
    }
}
