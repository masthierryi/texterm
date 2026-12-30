//! The colors of the text and the drawing of the lines that appear.
//!
//! The idea: only what is in the window is measured, plus some slack. Each measured line
//! is kept until it changes; typing redoes one. The color comes from a simple reader of
//! one line at a time, which does not need the whole document to be right.
//!
//! In: the document and the visible part. Out: the text measured and colored (`Galley`).
use std::sync::LazyLock;

use egui::{FontId, TextFormat, text::LayoutJob};
use regex::Regex;

use super::syntax::Syntax;

static TEX: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r#"(?P<comment>%[^\r\n]*)|(?P<envcommand>\\(?:begin|end))(?P<space>[ \t]*)\{(?P<name>[^{}%\r\n]*)\}|(?P<math>\${1,2}|\\[()\[\]])|(?P<command>\\(?:[A-Za-z@]+\*?|[^\r\n]))|(?P<brace>[{}\[\]()])|(?P<number>\d+(?:\.\d+)?)|(?P<literal>"(?:\\[^\r\n]|[^"\\%\r\n])*")"#,
    )
});
static BIBTEX: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r#"(?P<comment>^\s*%[^\r\n]*)|(?P<entry>@[A-Za-z]+)(?P<space>\s*)(?P<open>[{(])(?P<key>[^,\s{}()]*)|(?P<field>^\s*[A-Za-z][\w-]*|,\s*[A-Za-z][\w-]*)(?P<equals>\s*=)|(?P<function>\\(?:[A-Za-z]+|[^\r\n]))|(?P<brace>[{}()])|(?P<number>\b\d+\b)|(?P<text>")"#,
    )
});
static KEYS: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r#"(?P<comment>#[^\r\n]*)|(?P<environment>\[\[?[\w.]+\]\]?)|(?P<literal>"(?:\\.|[^"\\])*"|'[^']*')|(?P<keyword>\w+\s*=)"#,
    )
});
static TYPST: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r#"(?P<command>^\s*=+\s[^\r\n]*)|(?P<link>https?://[^\s\])]+)|(?P<comment>//[^\r\n]*|/\*.*?\*/)|(?P<literal>`[^`\r\n]*`)|(?P<keyword>#(?:let|set|show|import|include|if|else|for|while|context|return|break|continue)\b|^\s*(?:[-+]|\d+\.)\s|\b(?:none|auto|true|false)\b)|(?P<function>#?[A-Za-z_][\w-]*(?:\.[A-Za-z_][\w-]*)*[(\[]|#[A-Za-z_][\w-]*(?:\.[A-Za-z_][\w-]*)*)|(?P<environment><[\w:.-]+>|@[\w:.-]*\w)|(?P<math>\$)|(?P<strong>\*[^*\r\n]+\*)|(?P<emphasis>\b_[^_\r\n]+_\b)|(?P<brace>[{}\[\]()])|(?P<number>\b\d+(?:\.\d+)?(?:pt|cm|mm|em|fr|in|deg|%)?)|(?P<text>"[^"\r\n]*")"#,
    )
});
static MARKDOWN: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r#"(?P<command>^\s{0,3}#{1,6}\s[^\r\n]*)|(?P<comment><!--.*?-->|^\s*(?:-{3,}|\*{3,}|_{3,})\s*$|^\s*(?:>\s?)+)|(?P<literal>`+[^`\r\n]*`+)|(?P<keyword>^\s*(?:[-*+]|\d+[.)])\s(?:\[[ xX]\]\s)?)|(?P<link>!?\[[^\]\r\n]*\]\([^)\r\n]*\)|https?://[^\s)>]+)|(?P<environment>\[?-?@[\w:.-]*\w\]?|\[\^[^\]\r\n]+\])|(?P<strong>\*\*[^*\r\n]+\*\*|__[^_\r\n]+__)|(?P<emphasis>\*[^*\s][^*\r\n]*\*|\b_[^_\r\n]+_\b)|(?P<math>\${1,2})|(?P<function>\\(?:[A-Za-z]+|[^\r\n]))|(?P<brace>\||</?[A-Za-z][^>\r\n]*>)"#,
    )
});
fn pattern(source: &str) -> Regex {
    Regex::new(source).expect("Valid syntax pattern")
}

pub fn layout(text: &str, syntax: Syntax, font: &FontId, p: crate::theme::Palette) -> LayoutJob {
    let pattern = match syntax {
        Syntax::Settings => &*KEYS,
        Syntax::Latex => &*TEX,
        Syntax::Bibtex => &*BIBTEX,
        Syntax::Typst => &*TYPST,
        Syntax::Markdown => &*MARKDOWN,
        Syntax::Code | Syntax::Plain => {
            let is_mark = syntax == Syntax::Code
                && text.trim_start().starts_with(['`', '~', '-'])
                && text.trim_start().chars().take(3).all(|c| "`~-".contains(c));
            let color = match syntax {
                Syntax::Code if is_mark => p.comment,
                Syntax::Code => p.string,
                _ => p.fg,
            };
            return LayoutJob::simple(text.to_owned(), font.clone(), color, f32::INFINITY);
        }
    };
    let mut job = LayoutJob::default();
    let format = |color| TextFormat {
        font_id: font.clone(),
        color,
        ..Default::default()
    };
    for line in text.split_inclusive('\n') {
        if syntax == Syntax::Latex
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
        while let Some(token) = pattern.captures_at(line, tail) {
            let matched = token.get(0).expect("The complete match is present");
            if tail < matched.start() {
                job.append(&line[tail..matched.start()], 0.0, format(p.fg));
            }
            if syntax == Syntax::Latex
                && token.name("command").is_some()
                && let Some(len) = crate::latex::url_length(&line[matched.start()..])
            {
                tail = matched.start() + len;
                job.append(matched.as_str(), 0., format(p.command));
                job.append(&line[matched.end()..tail], 0., format(p.string));
                continue;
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
            if let (Some(entry), Some(key)) = (token.name("entry"), token.name("key")) {
                for (part, color) in [
                    (entry.as_str(), p.command),
                    (&token["space"], p.fg),
                    (&token["open"], p.brace),
                    (key.as_str(), p.environment),
                ] {
                    job.append(part, 0., format(color));
                }
                tail = matched.end();
                continue;
            }
            if let Some(field) = token.name("field") {
                job.append(field.as_str(), 0., format(p.keyword));
                job.append(&token["equals"], 0., format(p.fg));
                tail = matched.end();
                continue;
            }
            if token.name("text").is_some() && !line.contains(['#', '(', ':']) {
                // Quotes in running text are quotes, and not a string of code.
                job.append(matched.as_str(), 0., format(p.fg));
                tail = matched.end();
                continue;
            }
            let color = [
                ("command", p.command),
                ("function", p.command),
                ("link", p.string),
                ("strong", p.fg),
                ("emphasis", p.fg),
                ("text", p.string),
                ("brace", p.brace),
                ("math", p.math),
                ("number", p.number),
                ("literal", p.string),
                ("comment", p.comment),
                ("environment", p.environment),
            ]
            .into_iter()
            .find(|(key, _)| token.name(key).is_some())
            .map_or(p.keyword, |(_, color)| color);
            let mut format = format(color);
            format.italics = token.name("emphasis").is_some();
            if token.name("strong").is_some() {
                // egui has no bold: strong text gets a color.
                format.color = p.environment;
            }
            job.append(matched.as_str(), 0.0, format);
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
        Syntax::Latex,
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
    is_tight: bool,
    width_px: u32,
    font_size_bits: u32,
    family: egui::FontFamily,
    scale: f32,
    palette: crate::theme::Palette,
    syntax: Syntax,
}

use super::heights::{CoveredLines, HeightMap};

// A line that was not measured takes one. Only what is in the window is laid out, with
// some slack.
#[derive(Default)]
pub struct Viewport {
    inline_item: Option<(usize, Arc<str>)>,
    pub comment_opacity: Option<f32>,
    /// A block takes only what it draws, without the lines of its code.
    pub is_tight: bool,
    active_line: usize,
    source: Option<ropey::Rope>,
    key: Option<LayoutKey>,
    gaps: Arc<Vec<super::folding::Gap>>,
    lines: usize,
    row: f32,
    map: HeightMap,
    layouts: HashMap<usize, Arc<Galley>>,
    /// The lines between ``` marks: a mark above changes the lines below.
    code: Vec<Range<usize>>,
    window: Option<(Range<usize>, Arc<Galley>)>,
    pub extent: f32,
    pub scroll: f32,
}
impl Viewport {
    // Replacing the font atlas of egui invalidates the drawings even if the family and
    // the size are the same. The map stays, to recover the scrolling.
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
        if !self.source.as_ref().is_some_and(|s| b.same_revision(s)) {
            let code = super::syntax::code_lines(b.rope(), b.format());
            if code != self.code {
                self.code = code;
                self.layouts.clear();
                self.window = None;
            }
        }
        let previous_line = std::mem::replace(&mut self.active_line, b.line());
        let key = LayoutKey {
            comment_opacity,
            preview: view.preview,
            is_tight: self.is_tight,
            width_px: (width * scale).round() as u32,
            font_size_bits: font.size.to_bits(),
            family: font.family.clone(),
            scale,
            palette,
            syntax: b.syntax(),
        };
        let same_style = self.key.as_ref() == Some(&key);
        let lines = view.display_line(b.rope().len_lines());
        let same_source = self.source.as_ref().is_some_and(|s| b.same_revision(s));
        if same_style && same_source && self.gaps == view.gaps {
            return None;
        }
        // Splitting a line and undoing that are inverse edits. The measures of the
        // beginning and the end are valid both ways, also outside the window.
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
        // The positions may move without the lines of the screen moving. The measured
        // heights stay as an estimate until the lines appear again.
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
            is_tight: self.is_tight,
            source: Some(b.rope().clone()),
            key: Some(key),
            gaps: view.gaps.clone(),
            lines,
            row,
            map: HeightMap::new(lines, row),
            layouts,
            code: std::mem::take(&mut self.code),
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
            let height = self
                .map
                .block_line(end, start, end, card.height, self.is_tight);
            // A long block may enter the window halfway. When it enters, the heights of
            // wrapped code of its whole extent are forgotten.
            if self
                .window
                .as_ref()
                .is_none_or(|(old, _)| old.end <= start || old.start > end)
            {
                for line in start..end {
                    self.map.set(line, self.row);
                }
            }
            if self.is_tight {
                for line in start..end {
                    self.map.set(line, height);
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
        let code = &self.code;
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
                        self.is_tight,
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
                    let is_code = code.iter().any(|lines| lines.contains(&source));
                    let syntax = if is_code { Syntax::Code } else { key.syntax };
                    let mut colors = palette;
                    if source != self.active_line && key.preview {
                        colors.comment = colors.comment.gamma_multiply(key.comment_opacity);
                    }
                    let mut job = layout(&text, syntax, font, colors);
                    job.keep_trailing_whitespace = true;
                    if text.is_empty() {
                        job.append("", 0., TextFormat::simple(font.clone(), palette.fg));
                    }
                    // Keeps the baselines in place when the colors or the fallback
                    // letters change.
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
        let job = layout(line, Syntax::Latex, &FontId::monospace(14.), p);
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
        super::buffer::BufferKind::Document,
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
        super::buffer::BufferKind::Document,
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

#[test]
fn every_format_has_its_colors_and_keeps_the_text() {
    let p = crate::theme::palette(&Default::default());
    let color = |line: &str, syntax, piece: &str| {
        let job = layout(line, syntax, &FontId::monospace(14.), p);
        assert_eq!(job.text, line);
        let at = line.find(piece).unwrap();
        let section = job.sections.iter().find(|s| {
            (usize::from(s.byte_range.start)..usize::from(s.byte_range.end)).contains(&at)
        });
        section.unwrap().format.color
    };
    use Syntax::*;
    for (line, syntax, piece, expected) in [
        ("# Ação 🙂", Markdown, "Ação", p.command),
        ("- item `código` $x$", Markdown, "- ", p.keyword),
        ("- item `código` $x$", Markdown, "`código`", p.string),
        ("100% de 5 é texto", Markdown, "% de", p.fg),
        ("\\alpha não é comentário % aqui", Markdown, "% aqui", p.fg),
        ("= Título", Typst, "Título", p.command),
        ("#set text(lang: \"pt\")", Typst, "#set", p.keyword),
        ("#set text(lang: \"pt\")", Typst, "\"pt\"", p.string),
        ("disse \"não\" // ç", Typst, "\"não\"", p.fg),
        ("disse \"não\" // ç", Typst, "// ç", p.comment),
        ("https://a.br é 🙂", Typst, "//", p.string),
        ("50% \\section", Plain, "% ", p.fg),
        (
            "@Article{souza:é, title = {Ação}, year=2024}",
            Bibtex,
            "@Article",
            p.command,
        ),
        (
            "@Article{souza:é, title = {Ação}, year=2024}",
            Bibtex,
            "souza:é",
            p.environment,
        ),
        ("  author = {A 🙂 and B 100%},", Bibtex, "author", p.keyword),
        ("  author = {A 🙂 and B 100%},", Bibtex, "%}", p.fg),
        ("  year=2024", Bibtex, "2024", p.number),
        ("let x = 1;", Code, "x", p.string),
    ] {
        assert_eq!(color(line, syntax, piece), expected, "{line}: {piece}");
    }
}

#[test]
fn url_percent_ends_at_the_address() {
    let p = crate::theme::palette(&Default::default());
    for cmd in [r"\url", r"\nolinkurl", r"\path", r"\href[pdfnewwindow]"] {
        let line = format!(r"🙂 {cmd} {{a%20çãé%2F}}{{label}} \url{{b%c}} \textbf{{ok}}% real");
        let job = layout(&line, Syntax::Latex, &FontId::monospace(14.), p);
        assert_eq!(job.text, line);
        let comment = job
            .sections
            .iter()
            .find(|s| s.format.color == p.comment)
            .unwrap();
        assert_eq!(
            usize::from(comment.byte_range.start),
            line.rfind('%').unwrap()
        );
    }
}
