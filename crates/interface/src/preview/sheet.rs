//! A folha do modo Fast: o texto em uma coluna, sobre papel, com as quebras.
//!
//! Ideia central: a folha é só o fundo. O texto continua sendo o do editor, com
//! as mesmas linhas e a mesma medida, e por isso nada é diagramado de novo: uma
//! quebra de página é uma linha mais alta, e o vão entre duas folhas é o pedaço
//! dela que não se pinta. Onde a página acabaria sozinha só o TeX sabe; aqui
//! aparecem as quebras que a pessoa escreveu.
//!
//! Entra: a coluna do texto e as linhas de quebra visíveis. Sai: as molduras.
use crate::config::Config;
use egui::{Rangef, Rect, Shape, Stroke, StrokeKind, pos2};

/// Do texto à borda da folha.
pub const MARGIN: f32 = 32.;
/// Entre uma folha e a seguinte.
const GAP: f32 = 20.;
/// A altura de uma linha de quebra: o fim de uma folha e o começo de outra.
pub const BREAK: f32 = 2. * MARGIN + GAP;

pub fn shapes(text: Rect, breaks: &[Rangef], clip: Rect, c: &Config) -> Shape {
    let palette = crate::theme::palette(c);
    let radius = crate::ui::styles::active(c).button_radius(c);
    let (left, right) = (text.left() - MARGIN, text.right() + MARGIN);
    let mut top = text.top() - MARGIN;
    // O papel é sempre o mais claro: em um tema claro, a mesa escurece.
    let mut sheets = Vec::new();
    let paper = match palette.is_dark() {
        true => palette.surface,
        false => {
            sheets.push(Shape::rect_filled(clip, 0., palette.surface));
            palette.bg
        }
    };
    let ends = breaks.iter().map(|b| (b.min + MARGIN, b.max - MARGIN));
    for (bottom, next) in ends.chain([(text.bottom() + MARGIN, 0.)]) {
        let sheet = Rect::from_min_max(pos2(left, top), pos2(right, bottom));
        if sheet.intersects(clip) {
            let border = Stroke::new(1., palette.border);
            sheets.push(Shape::rect_filled(sheet, radius, paper));
            sheets.push(Shape::rect_stroke(
                sheet,
                radius,
                border,
                StrokeKind::Inside,
            ));
        }
        top = next;
    }
    Shape::Vec(sheets)
}

#[test]
fn a_break_ends_one_sheet_and_starts_another() {
    let text = Rect::from_min_max(pos2(100., 50.), pos2(500., 1000.));
    let breaks = [Rangef::new(300., 300. + BREAK)];
    let Shape::Vec(shapes) = shapes(text, &breaks, Rect::EVERYTHING, &Config::default()) else {
        panic!("a group of shapes")
    };
    let sheets: Vec<_> = shapes
        .iter()
        .step_by(2)
        .map(Shape::visual_bounding_rect)
        .collect();
    assert_eq!(sheets.len(), 2);
    assert_eq!((sheets[0].top(), sheets[0].bottom()), (18., 332.));
    assert_eq!((sheets[1].top(), sheets[1].bottom()), (352., 1032.));
    assert_eq!((sheets[0].left(), sheets[0].right()), (68., 532.));
}
