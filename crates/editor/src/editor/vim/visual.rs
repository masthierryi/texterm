//! Convert inclusive Vim endpoints to character ranges for painting and editing.
//! Mouse ranges are already half-open. Keyboard selections include the last character.
//! A block produces one clipped range per logical line.
use super::{DocumentBuffer, Range, VimKeyHandler, VimMode, first_text};

pub(super) fn toggle(b: &DocumentBuffer, range: Range<usize>) -> String {
    let mut result = String::new();
    for c in b.rope().slice(range).chars() {
        if c.is_lowercase() {
            result.extend(c.to_uppercase());
        } else {
            result.extend(c.to_lowercase());
        }
    }
    result
}

impl VimKeyHandler {
    pub fn visual_ranges(&self, b: &DocumentBuffer) -> Vec<Range<usize>> {
        let mut range = b.selected();
        let first = b.rope().char_to_line(range.start);
        let last = b.rope().char_to_line(range.end);
        if self.block {
            let a = range.start - b.line_range(first).start;
            let z = range.end - b.line_range(last).start;
            return (first..=last)
                .map(|i| {
                    let start = b.line_range(i).start;
                    let end = b.line_end(i);
                    (start + a.min(z)).min(end)..(start + a.max(z) + 1).min(end)
                })
                .collect();
        }
        if self.linewise {
            range = b.line_range(first).start..b.line_range(last).end;
        } else if !self.pointer && range.end < b.line_end(last) {
            range.end += 1;
        }
        vec![range]
    }

    pub(super) fn visual_edit(&mut self, b: &mut DocumentBuffer, key: char, width: usize) {
        let ranges = self.visual_ranges(b);
        let start = ranges[0].start;
        let line = b.rope().char_to_line(start);
        if matches!(key, '<' | '>') {
            b.move_to(start, false);
            b.move_to(ranges.last().unwrap().end, true);
            b.indent_lines(width, key == '<');
            b.move_to(first_text(b, line), false);
        } else {
            if key != '~' {
                self.register_linewise = self.linewise;
                self.register = ranges
                    .iter()
                    .map(|r| b.rope().slice(r.clone()).to_string())
                    .collect::<Vec<_>>()
                    .join(b.newline());
                if self.linewise && !self.register.ends_with('\n') {
                    self.register.push_str(b.newline());
                }
                self.save_register(key == 'y');
            }
            if key != 'y' {
                for (i, r) in ranges
                    .into_iter()
                    .rev()
                    .filter(|r| !r.is_empty())
                    .enumerate()
                {
                    let text = if key == '~' {
                        toggle(b, r.clone())
                    } else {
                        String::new()
                    };
                    if i == 0 {
                        b.replace(r, &text);
                    } else {
                        b.edit(r, &text);
                    }
                }
            }
            b.move_to(start, false);
        }
        self.reset();
        if key == 'c' {
            self.mode = VimMode::Insert;
        }
    }
}
