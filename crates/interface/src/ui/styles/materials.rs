//! The materials of the styles: small images repeated over a surface.
//!
//! The idea: a material is an SVG in white that takes its colour when painted, so it
//! follows whatever theme is in use. Each image is made once and is the same in every
//! machine. In: a rectangle and a colour. Out: a shape.
use egui::{Color32, Context, Rect, Shape, TextureHandle, TextureOptions, pos2};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Material {
    /// Squares of 8 points, and a stronger line every five of them.
    Grid,
    /// Hearts and dots of a gift wrap.
    Hearts,
    /// Large squares with a white edge and a shine, as the glass of a world of cubes.
    Glass,
}

/// The drawing of a material and its side in points.
fn drawing(material: Material) -> (&'static str, f32) {
    match material {
        Material::Grid => (
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 40 40"><path d="M8.5 0v40M16.5 0v40M24.5 0v40M32.5 0v40M0 8.5h40M0 16.5h40M0 24.5h40M0 32.5h40" stroke="#fff" stroke-opacity=".38"/><path d="M.5 0v40M0 .5h40" stroke="#fff"/></svg>"##,
            40.,
        ),
        Material::Hearts => (
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 48"><g fill="#fff"><path id="h" d="M12 17c-4-3-6-5-6-7.600a3 3 0 0 1 6-.9 3 3 0 0 1 6 .9c0 2.600-2 4.600-6 7.600z"/><path transform="translate(24 24)" d="M12 17c-4-3-6-5-6-7.600a3 3 0 0 1 6-.9 3 3 0 0 1 6 .9c0 2.600-2 4.600-6 7.600z"/><circle cx="36" cy="12" r="2"/><circle cx="12" cy="36" r="2"/></g></svg>"##,
            48.,
        ),
        Material::Glass => (
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><path d="M1 1h62v62H1z" fill="none" stroke="#fff" stroke-width="2"/><path d="M10 22h4v-4h4v-4h4v-4h4v4h-4v4h-4v4h-4v4h-4zM42 50h4v-4h4v-4h4v4h-4v4h-4v4h-4z" fill="#fff" fill-opacity=".7"/></svg>"##,
            64.,
        ),
    }
}

fn texture(ctx: &Context, material: Material) -> TextureHandle {
    let id = egui::Id::new(("material", material));
    if let Some(texture) = ctx.data(|d| d.get_temp::<TextureHandle>(id)) {
        return texture;
    }
    let (svg, side) = drawing(material);
    let px = (side * ctx.pixels_per_point()).round() as u32;
    let image = super::rasterize(svg.as_bytes(), px).unwrap_or_default();
    let name = format!("{material:?}");
    let texture = ctx.load_texture(name, image, TextureOptions::LINEAR_REPEAT);
    ctx.data_mut(|d| d.insert_temp(id, texture.clone()));
    texture
}

/// Covers `rect`. The pattern starts at the corner of the window, so that neighbours
/// continue it without a seam. Only `fill` lets the light of a translucent window through.
pub fn cover(ctx: &Context, rect: Rect, material: Material, tint: Color32, fill: Color32) -> Shape {
    let (_, side) = drawing(material);
    let uv = Rect::from_min_max(
        pos2(rect.left() / side, rect.top() / side),
        pos2(rect.right() / side, rect.bottom() / side),
    );
    Shape::Vec(vec![
        Shape::rect_filled(rect, 0., fill),
        Shape::image(texture(ctx, material).id(), rect, uv, tint),
    ])
}

/// Four colours, one per corner, that blend over `rect`.
pub fn blend(rect: Rect, corners: [Color32; 4]) -> Shape {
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
    Shape::mesh(mesh)
}

#[test]
fn materials_have_ink_and_air() {
    for material in [Material::Grid, Material::Hearts, Material::Glass] {
        let (svg, side) = drawing(material);
        let image = super::rasterize(svg.as_bytes(), side as u32).unwrap();
        let ink = image.pixels.iter().filter(|p| p.a() > 0).count();
        assert!(ink > 50 && ink < image.pixels.len(), "{material:?}: {ink}");
    }
}

/// A faint window still shows its pattern: only the colour under it lets light through.
#[test]
fn patterns_do_not_fade_with_the_window() {
    let rect = Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::splat(80.));
    let tint = Color32::from_white_alpha(60);
    for opacity in [1., 0.2] {
        let fill = Color32::BLACK.gamma_multiply(opacity);
        let Shape::Vec(layers) = cover(&Context::default(), rect, Material::Grid, tint, fill)
        else {
            panic!("missing pattern")
        };
        assert!(matches!(&layers[0], Shape::Rect(r) if r.fill == fill));
        assert!(matches!(&layers[1], Shape::Mesh(m) if m.vertices[0].color == tint));
    }
}
