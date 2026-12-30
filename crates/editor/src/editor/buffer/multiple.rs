//! Standard editor multiple carets. Convert pointer columns or keys to ranges,
//! then edit from the bottom up so every offset refers to the same rope.
//! The primary cursor stays active and one checkpoint covers the whole operation.
use super::DocumentBuffer;
use crate::editor::keymap::{Outcome, adjacent};
use egui::{Event, ImeEvent, Key};

impl DocumentBuffer {
    pub fn toggle_caret(&mut self, at: usize) {
        let at = at.min(self.line_end(self.rope.char_to_line(at)));
        if let Some(i) = self
            .secondary
            .iter()
            .position(|r| r.start <= at && at <= r.end)
        {
            self.secondary.remove(i);
        } else if !(self.selected().start..=self.selected().end).contains(&at) {
            self.secondary.push(at..at);
        }
    }

    pub fn select_columns(&mut self, a: usize, z: usize) {
        let first = self.rope.char_to_line(a);
        let last = self.rope.char_to_line(z);
        let x = a - self.line_range(first).start;
        let y = z - self.line_range(last).start;
        self.secondary.clear();
        for line in first.min(last)..=first.max(last) {
            let start = self.line_range(line).start;
            let end = self.line_end(line);
            let (anchor, caret) = ((start + x).min(end), (start + y).min(end));
            if line == last {
                self.cursor = caret;
                self.selection = Some(anchor);
            } else {
                self.secondary.push(anchor.min(caret)..anchor.max(caret));
            }
        }
    }

    pub fn multiple_input(&mut self, event: &Event) -> Option<Outcome> {
        let mut key = None;
        if let Event::Key {
            key: k,
            pressed: true,
            modifiers: m,
            ..
        } = event
        {
            key = Some(*k);
            if m.ctrl && m.alt && !m.shift && matches!(k, Key::ArrowUp | Key::ArrowDown) {
                let down = *k == Key::ArrowDown;
                let edge = if down { usize::max } else { usize::min };
                let at = self
                    .secondary
                    .iter()
                    .fold(self.cursor, |a, r| edge(a, r.end));
                let here = self.rope.char_to_line(at);
                let line = here.saturating_add_signed(if down { 1 } else { -1 });
                if line < self.rope.len_lines() && line != here {
                    let target = self.line_range(line).start + self.column();
                    self.toggle_caret(target.min(self.line_end(line)));
                }
                return Some(Outcome::Handled);
            }
        }
        if self.secondary.is_empty() {
            return None;
        }
        let text = match (event, key) {
            (Event::Text(t) | Event::Paste(t) | Event::Ime(ImeEvent::Commit(t)), _) => t.as_str(),
            (Event::Copy | Event::Cut, _) | (_, Some(Key::Backspace | Key::Delete)) => "",
            (_, Some(Key::Enter)) => self.newline(),
            (_, Some(Key::Escape)) => {
                self.secondary.clear();
                self.selection = None;
                return Some(Outcome::Handled);
            }
            _ => return None,
        };
        let primary = self.selected();
        let mut ranges = self.secondary.clone();
        ranges.push(primary.clone());
        ranges.sort_by_key(|r| r.start);
        let result = if matches!(event, Event::Copy | Event::Cut) {
            let copy = Outcome::Copy(
                ranges
                    .iter()
                    .map(|r| self.rope.slice(r.clone()).to_string())
                    .collect::<Vec<_>>()
                    .join(self.newline()),
            );
            if matches!(event, Event::Copy) {
                return Some(copy);
            }
            copy
        } else {
            Outcome::Handled
        };
        let lines: Vec<_> = text.lines().collect();
        let distribute = matches!(event, Event::Paste(_)) && lines.len() == ranges.len();
        let mut delta = 0isize;
        let mut extra = Vec::new();
        let mut edits = Vec::new();
        let mut cursor = self.cursor;
        for (i, mut r) in ranges.into_iter().enumerate() {
            let main = r == primary;
            if r.is_empty() {
                match key {
                    Some(Key::Backspace) => r.start = adjacent(self, r.start, false),
                    Some(Key::Delete) => r.end = adjacent(self, r.end, true),
                    _ => {}
                }
            }
            let insert = if distribute { lines[i] } else { text };
            delta += insert.chars().count() as isize - r.len() as isize;
            let pos = r.end.saturating_add_signed(delta);
            if main {
                cursor = pos;
            } else {
                extra.push(pos..pos);
            }
            if !r.is_empty() || !insert.is_empty() {
                edits.push((r, insert));
            }
        }
        if !edits.is_empty() {
            self.checkpoint();
        }
        for (r, t) in edits.into_iter().rev() {
            self.edit(r, t);
        }
        self.move_to(cursor, false);
        extra.dedup();
        extra.retain(|r| r.start != self.cursor);
        self.secondary = extra;
        Some(result)
    }
}

#[test]
fn rectangles_clip_short_lines_and_paste_by_row() {
    use crate::editor::buffer::BufferKind;
    let mut b = DocumentBuffer::new(None, BufferKind::Document, "ç ã\r\né\r\n🙂bc");
    b.select_columns(1, 11);
    b.multiple_input(&Event::Paste("X\nY\nZ".into()));
    assert_eq!(b.rope().to_string(), "çX\r\néY\r\n🙂Z");
    b.undo();
    assert_eq!(b.rope().to_string(), "ç ã\r\né\r\n🙂bc");
    b.toggle_caret(5);
    b.toggle_caret(5);
    assert!(b.secondary.is_empty());
}
