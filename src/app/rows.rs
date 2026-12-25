//! Up, down, Home and End inside a line that wraps on the screen.
//!
//! The idea: the key walks through what is seen, not through the lines of the file; the
//! measured text of the previous frame says what is above and below. In: the key and the
//! drawing. Out: the cursor.
use super::*;
use crate::editor::folding::Projection;
use std::sync::Arc;

/// The text as it was drawn the last time.
pub(super) struct Rows {
    pub text: ropey::Rope,
    pub galley: Arc<egui::Galley>,
    pub view: Projection,
}

/// Where the key leads, or `None` when the line does not wrap there and the common
/// movement by lines is valid. `goal` keeps the column of the first.
pub(super) fn move_by_row(
    rows: &Rows,
    key: Key,
    cursor: usize,
    goal: &mut Option<f32>,
) -> Option<usize> {
    if !rows.view.contains(cursor) {
        return None;
    }
    let galley = &rows.galley;
    let here = CCursor::new(rows.view.visible(cursor));
    let place = galley.layout_from_cursor(here);
    let continues = |row: usize| galley.rows.get(row).is_some_and(|r| !r.ends_with_newline);
    let starts_inside = place.row > 0 && continues(place.row - 1);
    let ends_inside = continues(place.row) && place.row + 1 < galley.rows.len();
    let target = match key {
        Key::ArrowUp | Key::ArrowDown => {
            let is_up = key == Key::ArrowUp;
            if !(if is_up { starts_inside } else { ends_inside }) {
                return None;
            }
            let row = &galley.rows[if is_up { place.row - 1 } else { place.row + 1 }];
            let x = *goal.get_or_insert_with(|| galley.pos_from_cursor(here).left());
            galley.cursor_from_pos(vec2(x, row.rect().center().y))
        }
        Key::Home if starts_inside && usize::from(place.column) > 0 => {
            galley.cursor_begin_of_row(&here)
        }
        Key::End if ends_inside => {
            // The end of a wrapped line is also the beginning of the next.
            let end = galley.cursor_end_of_row(&here);
            let last = CCursor::new(usize::from(end.index).saturating_sub(1));
            if usize::from(last.index) <= usize::from(here.index) {
                return None;
            }
            last
        }
        _ => return None,
    };
    let target = rows.view.source(usize::from(target.index));
    (target != cursor).then_some(target)
}

impl Texterm {
    /// Takes care of the key when the cursor is on a wrapped line.
    pub(super) fn move_on_screen(&mut self, event: &Event) -> bool {
        let Event::Key {
            key,
            pressed: true,
            modifiers,
            ..
        } = event
        else {
            return false;
        };
        if matches!(key, Key::PageUp | Key::PageDown) && !modifiers.command && !modifiers.alt {
            // Two lines stay on the screen, so as not to lose the place.
            let shown = self.editor_rect.height() / self.layout_cache.base_height().max(1.);
            let lines = (shown as isize).saturating_sub(2).max(1);
            let offset = if *key == Key::PageUp { -lines } else { lines };
            self.buffers[self.active].vertical(offset, modifiers.shift);
            self.scroll_rows += offset as i32;
            self.reveal_cursor = true;
            return true;
        }
        if !matches!(key, Key::ArrowUp | Key::ArrowDown | Key::Home | Key::End) {
            self.row_goal = None;
            return false;
        }
        if modifiers.ctrl || modifiers.alt || modifiers.command || !self.config.word_wrap {
            return false;
        }
        let buffer = &mut self.buffers[self.active];
        let Some(rows) = self
            .rows
            .as_ref()
            .filter(|r| r.text.is_instance(buffer.rope()))
        else {
            return false;
        };
        let target = move_by_row(rows, *key, buffer.cursor, &mut self.row_goal);
        if matches!(key, Key::Home | Key::End) {
            self.row_goal = None;
        }
        let Some(target) = target else {
            return false;
        };
        buffer.move_to(target.min(buffer.len()), modifiers.shift);
        self.reveal_cursor = true;
        true
    }
}

#[test]
fn a_wrapped_line_is_walked_row_by_row() {
    let ctx = Context::default();
    let text = "ação palavra outra 😀 palavra\nfim";
    let mut found = Vec::new();
    ctx.run_ui(Default::default(), |ui| {
        if !found.is_empty() {
            return;
        }
        let mut buffer = DocumentBuffer::new(None, BufferKind::Document, text);
        let view = Projection::new(&mut buffer);
        let font = FontId::monospace(12.);
        let width = ui.fonts_mut(|f| f.glyph_width(&font, 'a')) * 14.;
        let galley = ui
            .painter()
            .layout(text.into(), font, egui::Color32::WHITE, width);
        let rows = Rows {
            text: buffer.rope().clone(),
            galley,
            view,
        };
        let mut goal = None;
        let down = move_by_row(&rows, Key::ArrowDown, 2, &mut goal).unwrap();
        let up = move_by_row(&rows, Key::ArrowUp, down, &mut goal).unwrap();
        let last = text
            .find("\nfim")
            .map(|b| text[..b].chars().count())
            .unwrap();
        found = vec![
            down > 2 && up == 2,
            move_by_row(&rows, Key::ArrowDown, last, &mut None).is_none(),
            move_by_row(&rows, Key::ArrowUp, 1, &mut None).is_none(),
            move_by_row(&rows, Key::Home, 1, &mut None).is_none(),
            move_by_row(&rows, Key::End, 1, &mut None).is_some_and(|end| end > 1 && end < last),
        ];
    })
    .textures_delta
    .clear();
    assert_eq!(found, [true; 5]);
}
