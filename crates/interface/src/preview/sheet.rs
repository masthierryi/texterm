//! The sheet of Fast Mode: the text in one column, on paper, with the breaks.
//!
//! The idea: the sheet is only the background. The text is still the one of the editor,
//! with the same lines and the same measure, and so nothing is laid out again: a page
//! break is a taller line, and the gap between two sheets is the piece of it that is not
//! painted. Only TeX knows where the page would end by itself; here appear the breaks the
//! person wrote.
//!
//! In: the column of the text and the visible break lines. Out: the frames.
use crate::config::Config;
use egui::{Rangef, Rect, Shape, Stroke, StrokeKind, pos2};

/// From the text to the edge of the sheet.
pub const MARGIN: f32 = 32.;
/// Between one sheet and the next.
const GAP: f32 = 20.;
/// The height of a break line: the end of a sheet and the beginning of another.
pub const BREAK: f32 = 2. * MARGIN + GAP;

pub fn shapes(text: Rect, breaks: &[Rangef], clip: Rect, c: &Config) -> Shape {
    let palette = crate::theme::palette(c);
    let radius = crate::ui::styles::active(c).button_radius(c);
    let (left, right) = (text.left() - MARGIN, text.right() + MARGIN);
    let mut top = text.top() - MARGIN;
    // The paper is always the lightest: in a light theme, the desk gets darker.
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
