use std::sync::LazyLock;

use egui::{FontId, TextFormat, text::LayoutJob};
use regex::Regex;

use super::buffer::BufferKind;

static TEX: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r#"(?P<comment>%[^\r\n]*)|(?P<envcommand>\\(?:begin|end))(?P<space>[ \t]*)\{(?P<name>[^{}%\r\n]*)\}|(?P<math>\${1,2}|\\[()\[\]])|(?P<command>\\(?:[A-Za-z@]+\*?|[^\r\n]))|(?P<brace>[{}\[\]()])|(?P<number>\d+(?:\.\d+)?)|(?P<literal>"(?:\\[^\r\n]|[^"\\%\r\n])*")"#,
    )
});
static SNIPPETS: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r#"(?P<comment>^[ \t]*#[^\r\n]*)|(?P<tabstop>\$(?:[0-9]+|\{(?:VISUAL|[0-9]+)(?::[^}\r\n]*)?\}))|(?P<environment>\b(?:math|env|comment|tabular)\([^)\r\n]*\))|(?P<keyword>^[ \t]*(?:context|snippet|endsnippet)\b)|(?P<literal>"(?:\\.|[^"\\\r\n])*")|(?P<flag>\s+[biwrAtmse!]+\s*$)"#,
    )
});
static KEYS: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r#"(?P<comment>#[^\r\n]*)|(?P<environment>\[\[?[\w.]+\]\]?)|(?P<literal>"(?:\\.|[^"\\])*"|'[^']*')|(?P<keyword>\w+\s*=)"#,
    )
});
fn pattern(source: &str) -> Regex {
    Regex::new(source).expect("Valid syntax pattern")
}

pub fn layout(text: &str, kind: BufferKind, font: &FontId, p: crate::theme::Palette) -> LayoutJob {
    let pattern = match kind {
        BufferKind::Recipes | BufferKind::Themes | BufferKind::Keybinds => &*KEYS,
        BufferKind::Document => &*TEX,
        BufferKind::Snippets => &*SNIPPETS,
    };
    let mut job = LayoutJob::default();
    let format = |color| TextFormat {
        font_id: font.clone(),
        color,
        ..Default::default()
    };
    for line in text.split_inclusive('\n') {
        if kind == BufferKind::Document
            && !line.as_bytes().iter().any(|c| {
                matches!(
                    c,
                    b'\\' | b'%' | b'$' | b'{' | b'}' | b'[' | b']' | b'(' | b')' | b'0'
                        ..=b'9' | b'"'
                )
            })
        {
            job.append(line, 0., format(p.fg));
            continue;
        }
        let mut tail = 0;
        for token in pattern.captures_iter(line) {
            let matched = token.get(0).expect("The complete match is present");
            if tail < matched.start() {
                job.append(&line[tail..matched.start()], 0.0, format(p.fg));
            }
            if let Some(cmd) = token.name("envcommand") {
                for (part, color) in [
                    (cmd.as_str(), p.command),
                    (&token["space"], p.fg),
                    ("{", p.brace),
                    (&token["name"], p.environment),
                    ("}", p.brace),
                ] {
                    job.append(part, 0., format(color));
                }
                tail = matched.end();
                continue;
            }
            let color = [
                ("command", p.command),
                ("brace", p.brace),
                ("math", p.math),
                ("number", p.number),
                ("literal", p.string),
                ("comment", p.comment),
                ("environment", p.environment),
                ("flag", p.number),
                ("tabstop", p.number),
            ]
            .into_iter()
            .find(|(key, _)| token.name(key).is_some())
            .map_or(p.keyword, |(_, color)| color);
            job.append(matched.as_str(), 0.0, format(color));
            tail = matched.end();
        }
        job.append(&line[tail..], 0.0, format(p.fg));
    }
    job
}

#[test]
fn closed_environment_keeps_distinct_spans() {
    let p = crate::theme::palette(&Default::default());
    let job = layout(
        r"\begin{equation}",
        BufferKind::Document,
        &FontId::monospace(14.),
        p,
    );
    let spans: Vec<_> = job
        .sections
        .iter()
        .filter(|s| !s.byte_range.is_empty())
        .map(|s| {
            (
                &job.text[usize::from(s.byte_range.start)..usize::from(s.byte_range.end)],
                s.format.color,
            )
        })
        .collect();
    assert_eq!(
        spans,
        vec![
            (r"\begin", p.command),
            ("{", p.brace),
            ("equation", p.environment),
            ("}", p.brace)
        ]
    );
}

use super::{buffer::DocumentBuffer, folding::Projection};
use egui::{Galley, Rect, Ui};
use std::{collections::HashMap, ops::Range, sync::Arc};

#[derive(PartialEq)]
struct LayoutKey {
    comment_opacity: f32,
    preview: bool,
    width_px: u32,
    font_size_bits: u32,
    family: egui::FontFamily,
    scale: f32,
    palette: crate::theme::Palette,
    kind: BufferKind,
}

use super::heights::{CoveredLines, HeightMap};

// Unmeasured lines occupy one row. Shape only the visible window and overscan.
#[derive(Default)]
pub struct Viewport {
    inline_item: Option<(usize, Arc<str>)>,
    pub comment_opacity: Option<f32>,
    active_line: usize,
    source: Option<ropey::Rope>,
    key: Option<LayoutKey>,
    gaps: Arc<Vec<super::folding::Gap>>,
    lines: usize,
    row: f32,
    map: HeightMap,
    layouts: HashMap<usize, Arc<Galley>>,
    window: Option<(Range<usize>, Arc<Galley>)>,
    pub extent: f32,
    pub scroll: f32,
}
impl Viewport {
    // Replacing egui's font atlas invalidates glyph UVs even if the editor
    // family and size are unchanged. Keep the map to recover the scroll anchor.
    pub fn fonts_reloaded(&mut self) {
        self.key = None;
        self.layouts.clear();
        self.window = None;
    }

    pub fn prepare(
        &mut self,
        ui: &Ui,
        b: &DocumentBuffer,
        view: &Projection,
        width: f32,
        font: &FontId,
        palette: crate::theme::Palette,
    ) -> Option<f32> {
        let scale = ui.ctx().pixels_per_point();
        let comment_opacity = if view.preview {
            self.comment_opacity.unwrap_or(0.45)
        } else {
            1.
        };
        if self.inline_item != view.inline_item || view.preview && self.active_line != b.line() {
            self.inline_item.clone_from(&view.inline_item);
            self.layouts.remove(&view.display_line(self.active_line));
            self.layouts.remove(&view.display_line(b.line()));
            self.window = None;
        }
        let previous_line = std::mem::replace(&mut self.active_line, b.line());
        let key = LayoutKey {
            comment_opacity,
            preview: view.preview,
            width_px: (width * scale).round() as u32,
            font_size_bits: font.size.to_bits(),
            family: font.family.clone(),
            scale,
            palette,
            kind: b.kind,
        };
        let same_style = self.key.as_ref() == Some(&key);
        let lines = view.display_line(b.rope().len_lines());
        let same_source = self.source.as_ref().is_some_and(|s| b.same_revision(s));
        if same_style && same_source && self.gaps == view.gaps {
            return None;
        }
        // A line split and its undo are inverse edits. Keep the measured
        // prefix and suffix in both directions, even outside the viewport.
        let first = previous_line.min(self.active_line);
        let removed = previous_line - first;
        let inserted = self.active_line - first;
        if same_style
            && lines != self.lines
            && self.lines + inserted == lines + removed
            && let Some(old) = &self.source
            && old.len_lines() + inserted == b.rope().len_lines() + removed
            && old.line_to_char(first) == b.rope().line_to_char(first)
        {
            let row = view.display_line(first);
            if row + removed < self.lines
                && Projection::source_line_in(&self.gaps, row + removed) == previous_line
                && view.display_line(self.active_line) == row + inserted
            {
                self.map.replace_rows(row + 1, removed, inserted);
                self.lines = lines;
            }
        }
        // Character offsets can shift without moving the displayed rows. Keep
        // measured heights as estimates until those rows are visible again.
        if same_style && self.lines == lines {
            self.source = Some(b.rope().clone());
            self.gaps.clone_from(&view.gaps);
            self.window = None;
            self.extent = 0.;
            return None;
        }
        let anchor = self.at(self.scroll);
        let source_line = Projection::source_line_in(&self.gaps, anchor);
        let offset = (self.scroll - self.top(anchor)).max(0.) / self.row.max(1.);
        let row = (ui.fonts_mut(|f| f.row_height(font)) * scale).round() / scale;
        let anchor = view.display_line(source_line).min(lines - 1);
        let layouts = if same_style {
            std::mem::take(&mut self.layouts)
        } else {
            HashMap::new()
        };
        *self = Self {
            inline_item: view.inline_item.clone(),
            active_line: b.line(),
            comment_opacity: self.comment_opacity,
            source: Some(b.rope().clone()),
            key: Some(key),
            gaps: view.gaps.clone(),
            lines,
            row,
            map: HeightMap::new(lines, row),
            layouts,
            scroll: (anchor as f32 + offset) * row,
            ..Default::default()
        };
        Some(self.scroll)
    }
    pub fn top(&self, line: usize) -> f32 {
        self.map.top(line)
    }
    pub fn height(&self) -> f32 {
        self.top(self.lines)
    }
    pub fn at(&self, y: f32) -> usize {
        self.map.at(y)
    }
    pub fn base_height(&self) -> f32 {
        self.row
    }
    pub fn range(&self, viewport: Rect) -> Range<usize> {
        let first = self.at(viewport.top());
        let last = self.at(viewport.bottom());
        if let Some((range, _)) = &self.window
            && range.start <= first.saturating_sub(2)
            && range.end >= (last + 3).min(self.lines)
        {
            return range.clone();
        }
        first.saturating_sub(10)..(last + 11).min(self.lines)
    }
    pub fn layout(
        &mut self,
        ui: &Ui,
        b: &DocumentBuffer,
        view: &Projection,
        range: Range<usize>,
        font: &FontId,
        covered: &[CoveredLines],
    ) -> Arc<Galley> {
        let mut changed = false;
        for card in covered {
            let start = view.display_line(card.start);
            let end = view.display_line(card.end);
            let height = self.map.block_line(end, start, end, card.height);
            // A long block may enter the viewport halfway through. Discard
            // wrapped source heights across its entire span on first entry.
            if self
                .window
                .as_ref()
                .is_none_or(|(old, _)| old.end <= start || old.start > end)
            {
                for line in start..end {
                    self.map.set(line, self.row);
                }
            }
            if self
                .layouts
                .get(&end)
                .is_some_and(|g| g.job.sections[0].format.line_height != Some(height))
            {
                self.layouts.remove(&end);
                changed = true;
            }
            self.map.set(end, height);
            self.extent = self.extent.max(card.width);
        }
        if let Some((old, galley)) = &self.window
            && old == &range
            && !changed
        {
            self.map.commit();
            return galley.clone();
        }
        let key = self.key.as_ref().unwrap();
        let scale = key.scale;
        let palette = key.palette;
        let width = if key.width_px == u32::MAX {
            f32::INFINITY
        } else {
            key.width_px as f32 / scale
        };
        self.layouts.retain(|line, _| range.contains(line));
        let mut paragraphs = Vec::with_capacity(range.len());
        let mut merged = LayoutJob::default();
        merged.wrap.max_width = width;
        merged.keep_trailing_whitespace = true;
        for line in range.clone() {
            let source = view.source_line(line);
            let height = covered
                .get(covered.partition_point(|c| c.end < source))
                .filter(|c| c.start <= source)
                .map(|c| {
                    self.map.block_line(
                        line,
                        view.display_line(c.start),
                        view.display_line(c.end),
                        c.height,
                    )
                });
            let mut text = None;
            if self.window.is_none()
                && let Some(old) = self.layouts.get(&line)
            {
                let current = view.line_text(b, source);
                if old.text() != current
                    || old.job.sections[0].format.line_height != height.or(Some(self.row))
                    || (old.job.sections[0].format.color == egui::Color32::TRANSPARENT)
                        != height.is_some()
                {
                    self.layouts.remove(&line);
                    text = Some(current);
                }
            }
            let galley = self
                .layouts
                .entry(line)
                .or_insert_with(|| {
                    let text = text.unwrap_or_else(|| view.line_text(b, source));
                    let mut colors = palette;
                    if source != self.active_line && key.preview {
                        colors.comment = colors.comment.gamma_multiply(key.comment_opacity);
                    }
                    let mut job = layout(&text, b.kind, font, colors);
                    job.keep_trailing_whitespace = true;
                    if text.is_empty() {
                        job.append("", 0., TextFormat::simple(font.clone(), palette.fg));
                    }
                    // Keep wrapped baselines stable when syntax spans and fallback glyphs change.
                    for section in &mut job.sections {
                        section.format.line_height = Some(height.unwrap_or(self.row));
                        if height.is_some() {
                            section.format.color = egui::Color32::TRANSPARENT;
                        }
                    }
                    job.wrap.max_width = width;
                    ui.painter().layout_job(job)
                })
                .clone();
            self.extent = self.extent.max(galley.size().x);
            self.map.set(line, height.unwrap_or(galley.size().y));
            if line != range.start {
                merged.append("\n", 0., TextFormat::simple(font.clone(), palette.fg));
            }
            for section in &galley.job.sections {
                merged.append(
                    &galley.text()[usize::from(section.byte_range.start)
                        ..usize::from(section.byte_range.end)],
                    section.leading_space,
                    section.format.clone(),
                );
            }
            paragraphs.push(galley);
        }
        self.map.commit();
        let galley = Arc::new(Galley::concat(Arc::new(merged), &paragraphs, scale));
        self.window = Some((range, galley.clone()));
        galley
    }
}

#[test]
fn comments_start_at_any_unescaped_percent() {
    let p = crate::theme::palette(&Default::default());
    for line in [
        r"%=====",
        r"x%foo",
        r"\%x%foo",
        r"\\%foo",
        r#""a%foo""#,
        r"\begin{a%foo}",
    ] {
        let job = layout(line, BufferKind::Document, &FontId::monospace(14.), p);
        let comment = job
            .sections
            .iter()
            .find(|s| s.format.color == p.comment)
            .unwrap();
        assert_eq!(
            usize::from(comment.byte_range.start),
            line.rfind('%').unwrap()
        );
        assert_eq!(usize::from(comment.byte_range.end), line.len());
    }
}

#[test]
fn typing_and_small_scroll_steps_reuse_wrapped_rows() {
    let ctx = egui::Context::default();
    let mut b = DocumentBuffer::new(
        None,
        BufferKind::Document,
        &"alpha beta gamma delta epsilon\n".repeat(90),
    );
    let mut cache = Viewport::default();
    let palette = crate::theme::palette(&Default::default());
    ctx.run_ui(Default::default(), |ui| {
        let font = FontId::monospace(14.);
        let view = Projection::new(&mut b);
        cache.prepare(ui, &b, &view, 110., &font, palette);
        let rect = Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(110., 200.));
        let range = cache.range(rect);
        let galley = cache.layout(ui, &b, &view, range.clone(), &font, &[]);
        assert_eq!(
            galley.rows.iter().filter(|r| r.ends_with_newline).count(),
            range.len() - 1
        );
        let shifted = cache.range(rect.translate(egui::vec2(0., 30.)));
        assert_eq!(shifted, range);
        let old = cache.layouts[&1].clone();
        cache.scroll = cache.top(3) + cache.row * 1.5;
        let y = cache.scroll;
        let pos = b.rope().line_to_char(4);
        b.replace(pos..pos, "x");
        let view = Projection::new(&mut b);
        assert!(cache.prepare(ui, &b, &view, 110., &font, palette).is_none());
        cache.layout(ui, &b, &view, range, &font, &[]);
        assert_eq!(cache.scroll, y);
        assert_eq!(cache.at(y), 3);
        assert!(Arc::ptr_eq(&old, &cache.layouts[&1]));
        assert!(cache.layouts[&4].text().starts_with("xalpha"));
    })
    .textures_delta
    .clear();
}

#[test]
fn large_document_shapes_only_the_window_and_reuses_lines() {
    let ctx = egui::Context::default();
    let mut b = DocumentBuffer::new(
        None,
        BufferKind::Document,
        &"Test \\textbf{word} Ω\n".repeat(50000),
    );
    let mut view = Projection::new(&mut b);
    let mut cache = Viewport::default();
    let palette = crate::theme::palette(&Default::default());
    ctx.run_ui(Default::default(), |ui| {
        for size in [14., 18.] {
            let font = FontId::monospace(size);
            assert!(cache.prepare(ui, &b, &view, 140., &font, palette).is_some());
            let y = cache.top(25000);
            let viewport = Rect::from_min_size(egui::pos2(0., y), egui::vec2(140., 400.));
            let range = cache.range(viewport);
            assert_eq!(range.start, 24990);
            let galley = cache.layout(ui, &b, &view, range.clone(), &font, &[]);
            assert_eq!(cache.layouts.len(), range.len());
            assert!(range.len() < 65);
            assert!(cache.prepare(ui, &b, &view, 140., &font, palette).is_none());
            let again = cache.layout(ui, &b, &view, range.clone(), &font, &[]);
            assert!(Arc::ptr_eq(&galley, &again));
            let start = b.rope().line_to_char(range.start);
            view.window(start, galley.text().chars().count());
            assert_eq!(view.source(view.visible(start + 12)), start + 12);
            let first = cache.layouts[&(range.start + 1)].clone();
            cache.layout(ui, &b, &view, range.start + 1..range.end + 1, &font, &[]);
            assert!(Arc::ptr_eq(&first, &cache.layouts[&(range.start + 1)]));
        }
    })
    .textures_delta
    .clear();
}
