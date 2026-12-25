//! The materials of the styles: small images repeated over a surface.
//!
//! The idea: a pixel material is grey and gets its colour when painted, so stone, dirt
//! and planks follow whatever theme is in use. The others are SVG in white, tinted the
//! same way. Each image is made once, by code, and is the same in every machine; none
//! was copied from a game or a brand. In: a rectangle and a colour. Out: a shape.
use egui::{
    Color32, ColorImage, Context, Painter, Rect, TextureHandle, TextureOptions, pos2, vec2,
};

/// One pixel of the pixel materials, in points.
pub const PIXEL: f32 = 3.;
const SIDE: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Material {
    Stone,
    Dirt,
    Planks,
    /// The uneven lower edge of a layer of grass; only its upper half has colour.
    Grass,
    /// Squares of 8 points, and a stronger line every five of them.
    Grid,
    /// Hearts and dots of a gift wrap.
    Hearts,
}

/// A value from 0 to 1 that depends only on the place.
fn noise(x: usize, y: usize, seed: u32) -> f32 {
    let mut v = (x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA77);
    v ^= seed.wrapping_mul(0xC2B2_AE3D);
    v = (v ^ (v >> 15)).wrapping_mul(0x2C1B_3C6D);
    v = (v ^ (v >> 12)).wrapping_mul(0x297A_2D39);
    ((v ^ (v >> 15)) & 0xFFFF) as f32 / 65535.
}

/// How light a pixel is, in the four or five steps of a hand made tile.
fn light(material: Material, x: usize, y: usize) -> f32 {
    match material {
        Material::Stone => {
            // Wide flat patches, a few cracks and some loose pixels.
            let patch = noise(x / 4, y / 2, 7) * 0.7 + noise((x + 2) / 5, (y + 1) / 3, 3) * 0.3;
            let step = [0.84, 0.9, 0.95, 1.][(patch * 3.99) as usize];
            step - if noise(x, y, 11) > 0.93 { 0.1 } else { 0. }
        }
        Material::Dirt => {
            let grain = noise(x, y, 5) * 0.6 + noise(x / 2, y / 2, 9) * 0.4;
            [0.8, 0.88, 0.93, 1.][(grain * 3.99) as usize]
        }
        Material::Planks => {
            let board = y / 4;
            let joint = (board * 7 + 3) % SIDE;
            if y % 4 == 3 {
                return 0.72;
            }
            if x == joint {
                return 0.78;
            }
            let fibre = noise(x / 5 + board * 3, y, 13);
            [0.9, 0.95, 1.][(fibre * 2.99) as usize]
        }
        Material::Grass => [0.86, 0.93, 1.][(noise(x, y, 17) * 2.99) as usize],
        Material::Grid | Material::Hearts => 1.,
    }
}

fn pixels(material: Material) -> ColorImage {
    // How far down each column of grass goes, in pixels.
    const BLADES: [usize; SIDE] = [3, 4, 3, 2, 4, 3, 2, 3, 4, 4, 2, 3, 3, 4, 2, 3];
    let pixel = |i: usize| {
        let (x, y) = (i % SIDE, i / SIDE);
        if material == Material::Grass && y >= BLADES[x] {
            return Color32::TRANSPARENT;
        }
        Color32::from_gray((light(material, x, y) * 255.) as u8)
    };
    ColorImage::new([SIDE, SIDE], (0..SIDE * SIDE).map(pixel).collect())
}

/// The drawing of a material that is not made of pixels, and its side in points.
fn drawing(material: Material) -> Option<(&'static str, f32)> {
    match material {
        Material::Grid => Some((
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 40 40"><path d="M8.5 0v40M16.5 0v40M24.5 0v40M32.5 0v40M0 8.5h40M0 16.5h40M0 24.5h40M0 32.5h40" stroke="#fff" stroke-opacity=".38"/><path d="M.5 0v40M0 .5h40" stroke="#fff"/></svg>"##,
            40.,
        )),
        Material::Hearts => Some((
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 48"><g fill="#fff"><path id="h" d="M12 17c-4-3-6-5-6-7.600a3 3 0 0 1 6-.9 3 3 0 0 1 6 .9c0 2.600-2 4.600-6 7.600z"/><path transform="translate(24 24)" d="M12 17c-4-3-6-5-6-7.600a3 3 0 0 1 6-.9 3 3 0 0 1 6 .9c0 2.600-2 4.600-6 7.600z"/><circle cx="36" cy="12" r="2"/><circle cx="12" cy="36" r="2"/></g></svg>"##,
            48.,
        )),
        _ => None,
    }
}

fn texture(ctx: &Context, material: Material) -> TextureHandle {
    let id = egui::Id::new(("material", material));
    if let Some(texture) = ctx.data(|d| d.get_temp::<TextureHandle>(id)) {
        return texture;
    }
    let texture = match drawing(material) {
        Some((svg, side)) => {
            let px = (side * ctx.pixels_per_point()).round() as u32;
            let image = super::rasterize(svg.as_bytes(), px).unwrap_or_default();
            ctx.load_texture(
                format!("{material:?}"),
                image,
                TextureOptions::LINEAR_REPEAT,
            )
        }
        None => {
            let options = TextureOptions::NEAREST_REPEAT;
            ctx.load_texture(format!("{material:?}"), pixels(material), options)
        }
    };
    ctx.data_mut(|d| d.insert_temp(id, texture.clone()));
    texture
}

/// Covers `rect`. The pattern starts at the corner of the window, so that neighbours
/// continue it without a seam.
pub fn cover(painter: &Painter, rect: Rect, material: Material, tint: Color32) {
    let side = drawing(material).map_or(PIXEL * SIDE as f32, |(_, side)| side);
    let uv = Rect::from_min_max(
        pos2(rect.left() / side, rect.top() / side),
        pos2(rect.right() / side, rect.bottom() / side),
    );
    painter.image(texture(painter.ctx(), material).id(), rect, uv, tint);
}

/// The grass that hangs from `y`, along `x`.
pub fn grass(painter: &Painter, x: egui::Rangef, y: f32, tint: Color32) {
    let height = 4. * PIXEL;
    let rect = Rect::from_min_size(pos2(x.min, y), vec2(x.span(), height));
    let side = PIXEL * SIDE as f32;
    let uv = Rect::from_min_max(pos2(x.min / side, 0.), pos2(x.max / side, 0.25));
    let texture = texture(painter.ctx(), Material::Grass);
    painter.image(texture.id(), rect, uv, tint);
}

/// Four colours, one per corner, that blend over `rect`.
pub fn blend(painter: &Painter, rect: Rect, corners: [Color32; 4]) {
    let mut mesh = egui::Mesh::default();
    let places = [
        rect.left_top(),
        rect.right_top(),
        rect.left_bottom(),
        rect.right_bottom(),
    ];
    for (place, color) in places.into_iter().zip(corners) {
        mesh.colored_vertex(place, color);
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 2, 3);
    painter.add(mesh);
}

#[test]
fn materials_repeat_and_vary() {
    for material in [
        Material::Stone,
        Material::Dirt,
        Material::Planks,
        Material::Grass,
    ] {
        let image = pixels(material);
        assert_eq!(image.pixels, pixels(material).pixels);
        let tones: std::collections::HashSet<_> = image.pixels.iter().map(|p| p.r()).collect();
        assert!((3..9).contains(&tones.len()), "{material:?}: {tones:?}");
    }
    for material in [Material::Grid, Material::Hearts] {
        let (svg, side) = drawing(material).unwrap();
        let image = super::rasterize(svg.as_bytes(), side as u32).unwrap();
        let ink = image.pixels.iter().filter(|p| p.a() > 0).count();
        assert!(ink > 50 && ink < image.pixels.len(), "{material:?}: {ink}");
    }
}
