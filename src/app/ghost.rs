//! Shows the suggestion of the AI as if it were already in the text.
//!
//! The idea: it wraps as the text wraps, and what comes after opens space; the suggestion
//! is measured with the same font and what was already drawn is pushed down. Accepting
//! makes nothing jump. In: the suggested text and the cursor. Out: the drawing and how
//! much the rest went down.
use super::*;
use crate::theme::Palette;
use egui::{
    Shape, Vec2,
    layers::{PaintList, ShapeIdx},
};

/// Where the text of the editor is on the screen.
pub(super) struct Page<'a> {
    /// The first shape of the editor in its layer.
    pub first: ShapeIdx,
    /// What is in sight.
    pub clip: Rect,
    /// The left edge of the text, and its width when it wraps.
    pub left: f32,
    pub width: Option<f32>,
    pub caret: Rect,
    /// The right edge of the text after the cursor, on the same line.
    pub row_end: f32,
    pub font: &'a FontId,
    pub palette: Palette,
}

/// Moves what was drawn inside `region`, up to the edges of `pane`. The rest stays, cut
/// at the edge of the region.
fn shift(list: &mut PaintList, first: ShapeIdx, pane: Rect, region: Rect, delta: Vec2) {
    let entries: Vec<_> = list.all_entries().skip(first.0).cloned().collect();
    for index in 0..entries.len() {
        list.reset_shape(ShapeIdx(first.0 + index));
    }
    for entry in entries {
        let clip = entry.clip_rect;
        let moved = clip.intersect(region);
        let drawn = entry.shape.visual_bounding_rect();
        if !moved.is_positive() || !drawn.intersects(moved) {
            list.add(clip, entry.shape);
            continue;
        }
        let row = Rect::from_x_y_ranges(clip.x_range(), region.y_range());
        for rest in [
            Rect::from_min_max(clip.min, pos2(clip.right(), region.top())),
            Rect::from_min_max(row.min, pos2(region.left(), row.bottom())),
            Rect::from_min_max(pos2(region.right(), row.top()), row.max),
            Rect::from_min_max(pos2(clip.left(), region.bottom()), clip.max),
        ] {
            let rest = rest.intersect(clip);
            if rest.is_positive() && drawn.intersects(rest) {
                list.add(rest, entry.shape.clone());
            }
        }
        let mut shape = entry.shape;
        shape.translate(delta);
        list.add(moved.translate(delta).intersect(pane), shape);
    }
}

/// Gives back how much the text went up to open space.
pub(super) fn paint(ui: &Ui, page: &Page<'_>, text: &str) -> f32 {
    let palette = page.palette;
    let color = palette.fg.lerp_to_gamma(palette.bg, 0.5);
    let is_last = page.row_end <= page.caret.left() + 1.;
    let row = page.caret.height();
    let layout = |leading: f32| {
        let mut job = egui::text::LayoutJob::default();
        let format = egui::TextFormat {
            font_id: page.font.clone(),
            italics: true,
            color,
            line_height: Some(row),
            ..Default::default()
        };
        job.append(text, leading, format);
        job.wrap.max_width = page.width.unwrap_or(f32::INFINITY);
        // When not even the first word fits beside the cursor, egui leaves the first row
        // empty and without height, and the next one would cover the line being written.
        job.first_row_min_height = row;
        ui.painter().layout_job(job)
    };
    let beside = layout(page.caret.left() - page.left);
    let first = beside.rows.first().map_or(0., |row| row.rect().right());
    let grown = page.left + first - page.caret.left();
    let right = page.width.map_or(f32::INFINITY, |width| page.left + width);
    let fits = beside.rows.len() == 1 && page.row_end + grown <= right;
    let layer = ui.layer_id();
    let move_down = |from: f32, by: f32| {
        let region = Rect::from_min_max(pos2(page.clip.left(), from), page.clip.max);
        ui.ctx()
            .graphics_mut(|g| shift(g.entry(layer), page.first, page.clip, region, vec2(0., by)));
    };
    let (galley, mut place) = if is_last || fits {
        if fits && !is_last {
            // The rest of the line goes to the right.
            let end = pos2(page.clip.right(), page.caret.bottom());
            let region = Rect::from_min_max(page.caret.left_top(), end);
            ui.ctx().graphics_mut(|g| {
                shift(
                    g.entry(layer),
                    page.first,
                    page.clip,
                    region,
                    vec2(grown, 0.),
                )
            });
        }
        (beside, pos2(page.left, page.caret.top()))
    } else {
        (layout(0.), pos2(page.left, page.caret.bottom()))
    };
    let bottom = place.y + galley.size().y;
    let more = bottom - page.caret.bottom();
    if more > 0.5 {
        move_down(page.caret.bottom(), more);
    }
    // Near the end of the panel, everything goes up to show it.
    let hidden = bottom + 2. - page.clip.bottom();
    let up = hidden.min(page.caret.top() - page.clip.top()).max(0.);
    let up = if more > 0.5 { up } else { 0. };
    if up > 0. {
        ui.ctx().graphics_mut(|g| {
            shift(
                g.entry(layer),
                page.first,
                page.clip,
                page.clip,
                vec2(0., -up),
            );
        });
        place.y -= up;
    }
    let painter = ui.painter().with_clip_rect(page.clip);
    let end = galley.rows.last().map_or(Pos2::ZERO, |row| {
        let rect = row.rect();
        pos2(rect.right(), rect.center().y)
    });
    if fits && !is_last {
        // The mark of the current line stays below it.
        let gap = Rect::from_min_size(page.caret.left_top(), vec2(grown, row));
        painter.rect_filled(gap, 0., palette.line);
    }
    painter.galley(place, galley, color);
    // The key that accepts it, where the text ends.
    if fits && !is_last {
        return up;
    }
    let small = FontId::new(page.font.size * 0.78, page.font.family.clone());
    let key = painter.layout_no_wrap("Tab".into(), small, palette.soft);
    let middle = place + end.to_vec2() + vec2(12., 0.);
    let area = Rect::from_min_size(middle - vec2(0., key.size().y * 0.5), key.size());
    let around = area.expand2(vec2(4., 1.));
    if around.right() < page.clip.right() {
        let line = (1., palette.border);
        painter.add(Shape::rect_stroke(
            around,
            3.,
            line,
            egui::StrokeKind::Outside,
        ));
        painter.galley(area.min, key, palette.soft);
    }
    up
}

#[test]
fn what_is_moved_keeps_its_order_and_the_rest_stays() {
    let mut list = PaintList::default();
    let clip = Rect::from_min_size(Pos2::ZERO, vec2(100., 100.));
    let square = |rect| Shape::rect_filled(rect, 0., egui::Color32::RED);
    list.add(clip, Shape::Noop);
    let first = list.next_idx();
    list.add(clip, square(clip));
    let below = Rect::from_min_size(pos2(10., 60.), vec2(20., 10.));
    list.add(clip, square(below));
    let above = Rect::from_min_size(pos2(10., 10.), vec2(20., 10.));
    list.add(clip, square(above));
    let region = Rect::from_min_max(pos2(0., 50.), clip.max);
    shift(&mut list, first, clip, region, vec2(0., 20.));
    let drawn: Vec<_> = list
        .all_entries()
        .filter(|entry| entry.shape != Shape::Noop)
        .map(|entry| (entry.clip_rect, entry.shape.visual_bounding_rect().min))
        .collect();
    let top = Rect::from_min_max(clip.min, pos2(100., 50.));
    let bottom = Rect::from_min_max(pos2(0., 70.), clip.max);
    assert_eq!(
        drawn,
        [
            (top, pos2(0., 0.)),
            (bottom, pos2(0., 20.)),
            (bottom, pos2(10., 80.)),
            (clip, pos2(10., 10.)),
        ]
    );
}
