//! Move and paint the caret on the visual rows of the last measured editor window.
//! A source offset at a soft break has two screen positions. Keep the side chosen by
//! the key or pointer, and the original x coordinate during vertical motion.
use super::*;
use crate::editor::folding::Projection;
use std::sync::Arc;

pub(super) struct Rows {
    pub text: ropey::Rope,
    pub galley: Arc<egui::Galley>,
    pub view: Projection,
    pub cursor: Cursor,
}

#[derive(Clone, Copy, Default)]
pub(super) struct Cursor {
    source: usize,
    trailing: bool,
    goal: Option<f32>,
}

impl Cursor {
    pub fn hit(source: usize, cursor: CCursor) -> Self {
        Self {
            source,
            trailing: !cursor.prefer_next_row,
            goal: None,
        }
    }

    pub fn visible(self, view: &Projection, source: usize) -> CCursor {
        CCursor {
            prefer_next_row: source != self.source || !self.trailing,
            ..CCursor::new(view.visible(source))
        }
    }
}

impl Rows {
    pub fn cursor_for(&self, buffer: &DocumentBuffer) -> Cursor {
        if self.cursor.source == buffer.cursor && buffer.same_revision(&self.text) {
            self.cursor
        } else {
            Cursor::default()
        }
    }

    fn step(&mut self, buffer: &mut DocumentBuffer, key: Key, extend: bool) -> bool {
        if matches!(key, Key::Home | Key::End | Key::ArrowLeft | Key::ArrowRight) {
            // Even Home on an empty line starts a new column, at the same offset.
            self.cursor.goal = None;
        }
        if !buffer.same_revision(&self.text) || self.view.hidden(buffer.cursor) {
            return false;
        }
        let cursor = self.cursor_for(buffer);
        let here = cursor.visible(&self.view, buffer.cursor);
        let galley = &self.galley;
        let (target, goal) = match key {
            Key::ArrowUp => galley.cursor_up_one_row(&here, cursor.goal),
            Key::ArrowDown => galley.cursor_down_one_row(&here, cursor.goal),
            Key::Home | Key::End => {
                let row = galley.layout_from_cursor(here).row;
                let starts_inside = row > 0 && !galley.rows[row - 1].ends_with_newline;
                let ends_inside =
                    row + 1 < galley.rows.len() && !galley.rows[row].ends_with_newline;
                if !starts_inside && !ends_inside {
                    // Keep smart Home on an unwrapped, indented line.
                    return false;
                }
                let edge = if key == Key::Home {
                    galley.cursor_begin_of_row(&here)
                } else {
                    galley.cursor_end_of_row(&here)
                };
                (edge, None)
            }
            _ => return false,
        };
        // egui returns no horizontal goal at the edge of the measured window.
        if goal.is_none() && matches!(key, Key::ArrowUp | Key::ArrowDown) {
            return false;
        }
        let source = self.view.source(usize::from(target.index));
        if self.view.hidden(source) {
            return false;
        }
        buffer.move_to(source, extend);
        self.cursor = Cursor {
            goal,
            ..Cursor::hit(buffer.cursor, target)
        };
        true
    }
}

impl Texterm {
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
        let vim = self.config.editor_mode == "vim";
        if matches!(key, Key::PageUp | Key::PageDown)
            && !modifiers.command
            && !modifiers.alt
            && (!vim || self.vim.mode == VimMode::Insert)
        {
            // Two lines stay on the screen, so as not to lose the place.
            let shown = self.editor_rect.height() / self.layout_cache.base_height().max(1.);
            let lines = (shown as isize).saturating_sub(2).max(1);
            let offset = if *key == Key::PageUp { -lines } else { lines };
            self.buffers[self.active].vertical(offset, modifiers.shift);
            self.scroll_rows += offset as i32;
            self.reveal_cursor = true;
            return true;
        }
        if modifiers.ctrl
            || modifiers.alt
            || modifiers.command
            || vim && self.vim.mode == VimMode::Command
        {
            return false;
        }
        let extend = modifiers.shift || vim && self.vim.mode == VimMode::Visual;
        let buffer = &mut self.buffers[self.active];
        let Some(rows) = &mut self.rows else {
            return false;
        };
        if !rows.step(buffer, *key, extend) {
            return false;
        }
        if vim {
            self.vim.start_navigation(buffer, modifiers.shift);
        }
        self.reveal_cursor = true;
        true
    }

    /// Vim's gj and gk use the same rows as the arrows. Without wrapping, or
    /// outside the measured window, the remaining steps are ordinary lines.
    pub(super) fn vim_rows(&mut self, mut offset: isize) {
        let key = if offset < 0 {
            Key::ArrowUp
        } else {
            Key::ArrowDown
        };
        let buffer = &mut self.buffers[self.active];
        let extend = self.vim.mode == VimMode::Visual;
        if let Some(rows) = &mut self.rows {
            while offset != 0 && rows.step(buffer, key, extend) {
                offset -= offset.signum();
            }
        }
        if offset != 0 {
            buffer.vertical(offset, extend);
        }
    }
}
