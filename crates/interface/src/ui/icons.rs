//! Os ícones da interface gráfica: traços em uma grade de 24, em `data/icons.txt`.
//!
//! O resvg desenha cada um uma vez por tamanho, em branco, e o egui o tinge na
//! hora de pintar: trocar de tema não refaz textura nenhuma. O traço de 1,75 a
//! 18 pontos dá 1,3, a espessura da haste da letra ao lado.
use egui::{Color32, Context, Painter, Rect, Vec2, pos2};

const ICONS: &str = include_str!("../../data/icons.txt");

/// O tamanho do ícone dentro de qualquer botão.
pub const SIZE: f32 = 18.;

/// Nome, se é cheio, e os elementos SVG de cada linha.
fn entries() -> impl Iterator<Item = (&'static str, bool, &'static str)> {
    let lines = ICONS.lines().filter(|line| !line.starts_with('#'));
    lines
        .filter_map(|line| line.split_once(" | "))
        .map(|(name, shapes)| {
            let is_filled = name.starts_with('*');
            (name.trim_start_matches(['*', '+']), is_filled, shapes)
        })
}

fn svg(name: &str) -> Option<String> {
    let (_, is_filled, shapes) = entries().find(|(known, ..)| *known == name)?;
    let fill = if is_filled { "#fff" } else { "none" };
    Some(format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 24 24\"><g fill=\"{fill}\" \
         stroke=\"#fff\" stroke-width=\"1.75\" stroke-linecap=\"round\" \
         stroke-linejoin=\"round\">{shapes}</g></svg>"
    ))
}

fn texture(ctx: &Context, name: &str, size: f32) -> Option<egui::TextureHandle> {
    let px = (size * ctx.pixels_per_point()).round().max(1.) as u32;
    let id = egui::Id::new(("icon", name, px));
    if let Some(texture) = ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)) {
        return Some(texture);
    }
    let image = super::styles::rasterize(svg(name)?.as_bytes(), px)?;
    let texture = ctx.load_texture(name, image, Default::default());
    ctx.data_mut(|d| d.insert_temp(id, texture.clone()));
    Some(texture)
}

/// Desenha um ícone no meio de `rect`.
pub fn paint(painter: &Painter, rect: Rect, name: &str, size: f32, color: Color32) {
    let Some(texture) = texture(painter.ctx(), name, size) else {
        debug_assert!(false, "no icon called {name}");
        return;
    };
    // Pixels inteiros mantêm nítidas as linhas finas.
    let scale = painter.ctx().pixels_per_point();
    let snap = |v: f32| (v * scale).round() / scale;
    let corner = rect.center() - Vec2::splat(size / 2.);
    let place = Rect::from_min_size(pos2(snap(corner.x), snap(corner.y)), Vec2::splat(size));
    let whole = Rect::from_min_max(pos2(0., 0.), pos2(1., 1.));
    painter.image(texture.id(), place, whole, color);
}

#[test]
fn every_icon_draws_something() {
    for (name, ..) in entries() {
        let image = super::styles::rasterize(svg(name).unwrap().as_bytes(), 32)
            .unwrap_or_else(|| panic!("{name} is not an SVG"));
        let ink = image.pixels.iter().filter(|p| p.a() > 100).count();
        assert!(ink > 14 && ink < 700, "{name}: {ink} pixels");
    }
    assert!(svg("no such icon").is_none());
}
