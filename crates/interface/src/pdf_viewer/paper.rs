//! Aged paper: folds and stains in the margin of a page, without touching the PDF nor its
//! image.
//!
//! The idea: one translucent stain, mirrored in the four corners, that follows the zoom. In:
//! the edges of the sheet and its opacity. Out: drawings that take no clicks.
use egui::{Color32, Painter, Rect, TextureHandle, pos2, vec2};

fn stain() -> egui::ColorImage {
    let mut img = egui::ColorImage::filled([96, 96], Color32::TRANSPARENT);
    for y in 0..96 {
        for x in 0..96 {
            let grain = ((x * 177 + y * 357 + x * y * 41) % 37) as f32 / 37.;
            let d = (x + y) as f32 + grain * 3.;
            let edge = x.min(y) as f32;
            let shade = (1. - d / 115.).max(0.).powi(2) * 64. + (4. - edge).max(0.) * 10.;
            let fold = (d - 19. - ((x as f32) * 0.4).sin() * 2.).abs();
            let alpha = if fold < 1.5 {
                145.
            } else if d < 18. {
                102. + grain * 40.
            } else {
                shade * (0.8 + grain * 0.4)
            };
            img[(x, y)] = Color32::from_rgba_unmultiplied(
                146,
                87,
                30,
                (alpha * (1. - x.max(y) as f32 / 95.)) as u8,
            );
        }
    }
    img
}

pub(super) fn edges(p: &Painter, page: Rect, alpha: u8) {
    let id = egui::Id::new("aged_paper");
    let ctx = p.ctx();
    let texture = ctx
        .data(|d| d.get_temp::<TextureHandle>(id))
        .unwrap_or_else(|| {
            let handle = ctx.load_texture("aged_paper", stain(), egui::TextureOptions::LINEAR);
            ctx.data_mut(|d| d.insert_temp(id, handle.clone()));
            handle
        });
    let side = page.width().min(page.height()) * 0.19;
    let tint = Color32::from_white_alpha(alpha);
    for x in [0., 1.] {
        for y in [0., 1.] {
            let at = page.min + vec2(x * (page.width() - side), y * (page.height() - side));
            p.image(
                texture.id(),
                Rect::from_min_size(at, vec2(side, side)),
                Rect::from_min_max(pos2(x, y), pos2(1. - x, 1. - y)),
                tint,
            );
        }
    }
}

#[test]
fn fold_fades_before_reaching_the_text() {
    let paper = stain();
    assert!(paper[(0, 0)].a() > 80);
    for i in 0..96 {
        assert_eq!(paper[(i, 95)].a() + paper[(95, i)].a(), 0);
    }
}
