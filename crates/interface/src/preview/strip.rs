//! The strip that shows the formula or the table being written.
//!
//! The idea: the editor shows code and the strip shows only that block, drawn by Fast
//! Mode on each letter; there is nothing to compile nor another window to look at. In:
//! the text and the cursor. Out: the height it wants and the drawing.
use super::renderer::{Card, Preview, Style};
use crate::{config::Config, editor::buffer::DocumentBuffer, i18n::Strings};
use ropey::Rope;
use std::{
    ops::Range,
    time::{Duration, Instant},
};

#[derive(Default)]
pub struct Strip {
    preview: Preview,
    source: Option<Rope>,
    due: Option<Instant>,
    ranges: Vec<Range<usize>>,
    current: Option<(usize, Card)>,
}

// All the delimiters are ASCII. Goes through the positions directly, without a text of
// the size of the document nor anything new for each environment.
fn blocks(
    text: ropey::RopeSlice<'_>,
    has_comments: bool,
) -> impl Iterator<Item = Range<usize>> + '_ {
    const PAIRS: [(&str, &str); 11] = [
        (r"\[", r"\]"),
        (r"\begin{equation}", r"\end{equation}"),
        (r"\begin{equation*}", r"\end{equation*}"),
        (r"\begin{align}", r"\end{align}"),
        (r"\begin{align*}", r"\end{align*}"),
        (r"\begin{gather}", r"\end{gather}"),
        (r"\begin{gather*}", r"\end{gather*}"),
        (r"\begin{tabular}", r"\end{tabular}"),
        (r"\begin{tabular*}", r"\end{tabular*}"),
        (r"\begin{table}", r"\end{table}"),
        (r"\begin{table*}", r"\end{table*}"),
    ];
    let mut chars = text.chars().enumerate().peekable();
    std::iter::from_fn(move || {
        let mut open: Option<(usize, &str)> = None;
        while let Some((at, ch)) = chars.next() {
            if ch == '%' && has_comments {
                chars.find(|(_, c)| matches!(c, '\n' | '\r'));
                continue;
            }
            if matches!(ch, '\r' | '\n') && matches!(open, Some((_, "$"))) {
                open = None;
            }
            if !matches!(ch, '\\' | '$') {
                continue;
            }
            let matches = |token: &str| {
                text.get_slice(at..at + token.len())
                    .is_some_and(|s| s == token)
            };
            // After an incomplete formula, resumes at a new one. A table with a tabular
            // inside still owns the whole stretch.
            if (ch == '\\' || ch == '$' && matches("$$"))
                && open.is_some_and(|(_, close)| !close.contains("tab"))
                && (PAIRS.iter().any(|(token, _)| matches(token))
                    || ch == '$' && !matches!(open, Some((_, "$$"))))
            {
                open = None;
            }
            if let Some((start, close)) = open {
                if close.starts_with(ch) && matches(close) {
                    for _ in 1..close.len() {
                        chars.next();
                    }
                    return Some(start..at + close.len());
                }
            } else {
                let pair = if ch == '$' {
                    if chars.peek().is_some_and(|&(_, c)| c == '$') {
                        Some(("$$", "$$"))
                    } else {
                        Some(("$", "$"))
                    }
                } else if chars.peek().is_some_and(|&(_, c)| matches!(c, 'b' | '[')) {
                    PAIRS.into_iter().find(|(token, _)| matches(token))
                } else {
                    None
                };
                if let Some((token, close)) = pair {
                    for _ in 1..token.len() {
                        chars.next();
                    }
                    open = Some((at, close));
                    continue;
                }
            }
            if ch == '\\' {
                chars.next();
            }
        }
        None
    })
}
pub(crate) fn style<'a>(c: &Config, s: &'a Strings) -> Style<'a> {
    Style {
        left: [true; 5],
        palette: crate::theme::palette(c),
        font: egui::FontId::monospace(c.editor_font_size),
        mono: egui::FontId::monospace(c.editor_font_size),
        strings: s,
        root: None,
        parent: None,
        wrap: true,
        is_page: false,
        comment_opacity: 1.,
        project_revision: 0,
        files: &[],
    }
}
impl Strip {
    fn update(&mut self, b: &DocumentBuffer, now: Instant) -> bool {
        if !b.format().has_fast_mode() {
            return false;
        }
        let has_comments = b.is_latex();
        if self.source.as_ref().is_none_or(|old| !b.same_revision(old)) {
            // Keeps the old drawing while typing only if the same block still contains
            // the cursor, even if its size changes.
            if let (Some((id, _)), Some(old)) = (&self.current, &self.source) {
                let range = &mut self.ranges[*id];
                let end = range
                    .end
                    .saturating_add(b.rope().len_chars())
                    .saturating_sub(old.len_chars());
                if range.start < b.cursor
                    && b.cursor < end
                    && b.rope()
                        .get_slice(range.start..end)
                        .is_some_and(|s| blocks(s, has_comments).next() == Some(0..s.len_chars()))
                {
                    range.end = end;
                } else {
                    self.current = None;
                }
            }
            self.source = Some(b.rope().clone());
            self.due = Some(now + Duration::from_millis(100));
        }
        if let Some(due) = self.due {
            if now < due {
                return self.current.as_ref().is_some_and(|(i, _)| {
                    let r = &self.ranges[*i];
                    r.start < b.cursor && b.cursor < r.end
                });
            }
            self.ranges.clear();
            self.ranges.extend(blocks(b.rope().slice(..), has_comments));
            self.current = None;
            self.due = None;
        }
        let i = self.ranges.partition_point(|r| r.end <= b.cursor);
        let Some(range) = self.ranges.get(i).filter(|r| r.start < b.cursor) else {
            return false;
        };
        if self.current.as_ref().is_none_or(|(id, _)| *id != i) {
            let mut text = b.rope().slice(range.clone()).to_string();
            if text.starts_with('$') && !text.starts_with("$$") {
                text = format!("${}$", text);
            }
            let Some(card) = self.preview.snippet(&text) else {
                return false;
            };
            self.current = Some((i, card));
        }
        true
    }

    /// The height the formula or table under the cursor asks for at this width, or
    /// nothing when there is none. `chosen` is the height the person dragged: it only
    /// gives room, and the drawing keeps the size of the letters of the editor.
    pub fn height(
        &mut self,
        ui: &egui::Ui,
        b: &DocumentBuffer,
        c: &Config,
        s: &Strings,
        width: f32,
        chosen: Option<f32>,
    ) -> Option<f32> {
        let now = Instant::now();
        let visible = self.update(b, now);
        if let Some(due) = self.due {
            ui.ctx()
                .request_repaint_after(due.saturating_duration_since(now));
        }
        if !visible {
            return None;
        }
        let (_, card) = self.current.as_mut()?;
        let row = c.editor_font_size * 1.35;
        self.preview.measure(
            ui,
            std::slice::from_mut(card),
            &style(c, s),
            width.max(1.),
            row,
        );
        Some(chosen.unwrap_or((card.height + 6.).clamp(22., 132.)))
    }

    /// Draws what `height` measured.
    pub fn paint(&mut self, ui: &mut egui::Ui, c: &Config) {
        let Some((_, card)) = &mut self.current else {
            return;
        };
        ui.set_clip_rect(ui.clip_rect().intersect(ui.max_rect()));
        egui::ScrollArea::both()
            .min_scrolled_height(0.)
            .show(ui, |ui| {
                let size = egui::vec2(ui.available_width().max(card.width()), card.height);
                let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                card.paint(ui, rect, c);
            });
    }
}

#[test]
fn broken_iteration_does_not_consume_the_next_display() {
    let text = Rope::from_str("ç ã é 🙂 \\foreach \\k in {1,2} { $x_{\r\n\\[broken{\r\n\\[a+b\\]");
    let range = blocks(text.slice(..), true).next().unwrap();
    assert_eq!(text.slice(range), r"\[a+b\]");
}

#[test]
fn live_blocks_are_character_ranges() {
    let text = "ç ã é 🙂 \\$ % $skip$\r\n$x$ $$y$$ \\[a\\]\r\n\\begin{align*}a&=2\\end{align*}\\begin{table}\\begin{tabular}{l}x\\end{tabular}\\end{table}";
    let rope = Rope::from_str(text);
    let ranges: Vec<_> = blocks(rope.slice(..), true).collect();
    assert_eq!(ranges.len(), 5);
    assert_eq!(rope.slice(ranges[0].clone()).to_string(), "$x$");
    assert!(
        rope.slice(ranges[4].clone())
            .to_string()
            .ends_with(r"\end{table}")
    );
}
#[test]
fn debounce_keeps_live_math_and_hides_immediately_on_exit() {
    use crate::editor::buffer::BufferKind;
    let mut b = DocumentBuffer::new(None, BufferKind::Document, "ç ã é 🙂\r\n$x$");
    let mut strip = Strip::default();
    let t = Instant::now();
    let ms = Duration::from_millis;
    b.move_to(b.len() - 1, false);
    assert!(!strip.update(&b, t));
    assert!(!strip.update(&b, t + ms(99)));
    assert!(strip.update(&b, t + ms(100)));
    b.replace(b.cursor..b.cursor, "+1");
    assert!(strip.update(&b, t + ms(101)));
    assert_eq!(strip.due, Some(t + ms(201)));
    b.move_to(b.len(), false);
    assert!(!strip.update(&b, t + ms(102)));
    b.move_to(b.len() - 1, false);
    assert!(strip.update(&b, t + ms(201)));
    b.replace(b.len() - 1..b.len(), "");
    assert!(!strip.update(&b, t + ms(202)));
}

#[test]
fn live_environments_ignore_escaped_dollars_and_commented_ends() {
    for name in ["equation", "align", "gather", "tabular", "table"] {
        let text =
            format!("\\$ % $ignore$\r\n\\begin{{{name}}}ç % \\end{{{name}}}\r\n🙂\\end{{{name}}}");
        let rope = Rope::from_str(&text);
        let start = rope.line_to_char(1);
        let mut ranges = blocks(rope.slice(..), true);
        assert_eq!(ranges.next(), Some(start..rope.len_chars()));
        assert_eq!(ranges.next(), None);
    }
}

#[test]
fn wave_b_layout_and_plain_outline() {
    use crate::editor::{buffer::BufferKind, folding::Projection};
    let mut b = DocumentBuffer::new(
        None,
        BufferKind::Document,
        include_str!("../../../../tests/fixtures/wave_b.tex"),
    );
    b.move_to(b.len(), false);
    let mut preview = Preview::default();
    let mut view = Projection::new(&mut b);
    let mut cards = preview.cards(&b, &mut view).to_vec();
    let ctx = egui::Context::default();
    ctx.run_ui(Default::default(), |ui| {
        preview.measure(
            ui,
            &mut cards,
            &style(&Config::default(), &Strings::default()),
            360.,
            18.,
        );
        assert_eq!(cards[0].source_target(1., cards[0].height), None);
        assert!(
            cards
                .iter()
                .all(|c| c.height.is_finite() && c.height >= 18.)
        );
        assert!(
            cards
                .iter()
                .any(|c| c.start == 4 && c.end == 16 && c.height >= 90.)
        );
    })
    .textures_delta
    .clear();
}

#[test]
fn a_dragged_strip_keeps_the_size_of_the_drawing() {
    use crate::editor::buffer::BufferKind;
    let mut b = DocumentBuffer::new(None, BufferKind::Document, r"ç 🙂 \[\frac{a}{b}\]");
    b.move_to(b.len() - 3, false);
    let (config, strings) = (Config::default(), Strings::default());
    let mut strip = Strip::default();
    let ctx = egui::Context::default();
    strip.update(&b, Instant::now());
    std::thread::sleep(Duration::from_millis(110));
    ctx.run_ui(Default::default(), |ui| {
        let mut drawn = |chosen| {
            let height = strip.height(ui, &b, &config, &strings, 400., chosen);
            assert!(height.is_some_and(|height| chosen.is_none_or(|own| own == height)));
            let card = &strip.current.as_ref().unwrap().1;
            (card.width(), card.height)
        };
        let natural = drawn(None);
        for chosen in [300., 90., 40.] {
            assert_eq!(drawn(Some(chosen)), natural, "{chosen}");
        }
        assert_eq!(drawn(None), natural);
    })
    .textures_delta
    .clear();
}
