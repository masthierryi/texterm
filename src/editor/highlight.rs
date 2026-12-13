use std::sync::LazyLock;

use egui::{FontId, TextFormat, text::LayoutJob};
use regex::Regex;

use super::buffer::BufferKind;

static TEX: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r#"(?P<comment>%[^\r\n]*)|(?P<envcommand>\\(?:begin|end))(?P<space>[ \t]*)\{(?P<name>[^{}\r\n]*)\}|(?P<math>\${1,2}|\\[()\[\]])|(?P<command>\\(?:[A-Za-z@]+\*?|[^\r\n]))|(?P<brace>[{}\[\]()])|(?P<number>\d+(?:\.\d+)?)|(?P<literal>"[^"\r\n]*")"#,
    )
});
static SNIPPETS: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r#"(?P<comment>^[ \t]*#[^\r\n]*)|(?P<tabstop>\$(?:[0-9]+|\{(?:VISUAL|[0-9]+)(?::[^}\r\n]*)?\}))|(?P<environment>\b(?:math|env)\([^)\r\n]*\))|(?P<keyword>^[ \t]*(?:context|snippet|endsnippet)\b)|(?P<literal>"(?:\\.|[^"\\\r\n])*")|(?P<flag>\s+[biwrAtmse!]+\s*$)"#,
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
        BufferKind::Tex => &*TEX,
        BufferKind::Snippets => &*SNIPPETS,
    };
    let mut job = LayoutJob::default();
    let format = |color| TextFormat {
        font_id: font.clone(),
        color,
        ..Default::default()
    };
    for line in text.split_inclusive('\n') {
        if kind == BufferKind::Tex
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
        BufferKind::Tex,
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
    width_px: u32,
    font_size_bits: u32,
    family: egui::FontFamily,
    scale: f32,
    palette: crate::theme::Palette,
    kind: BufferKind,
}

// Unmeasured lines occupy one row. Store only measured height differences in
// a sparse Fenwick tree so changing the font does not visit the whole file.
#[derive(Default)]
pub struct Viewport {
    source: Option<ropey::Rope>,
    key: Option<LayoutKey>,
    gaps: Vec<super::folding::Gap>,
    lines: usize,
    row: f32,
    heights: HashMap<usize, f32>,
    sums: HashMap<usize, f32>,
    layouts: HashMap<usize, Arc<Galley>>,
    window: Option<(Range<usize>, Arc<Galley>)>,
    pub extent: f32,
    pub scroll: f32,
}
impl Viewport {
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
        let key = LayoutKey {
            width_px: (width * scale).round() as u32,
            font_size_bits: font.size.to_bits(),
            family: font.family.clone(),
            scale,
            palette,
            kind: b.kind,
        };
        if self.key.as_ref() == Some(&key)
            && self.source.as_ref().is_some_and(|s| b.same_revision(s))
            && self.gaps == view.gaps
        {
            return None;
        }
        let anchor = self.at(self.scroll);
        let offset = (self.scroll - self.top(anchor)).max(0.) / self.row.max(1.);
        let row = ui.fonts_mut(|f| f.row_height(font));
        let lines = view.display_line(b.rope.len_lines());
        *self = Self {
            source: Some(b.rope.clone()),
            key: Some(key),
            gaps: view.gaps.clone(),
            lines,
            row,
            scroll: (anchor.min(lines - 1) as f32 + offset.min(0.99)) * row,
            ..Default::default()
        };
        Some(self.scroll)
    }
    pub fn top(&self, mut line: usize) -> f32 {
        let mut y = line as f32 * self.row;
        while line != 0 {
            y += self.sums.get(&line).copied().unwrap_or(0.);
            line &= line - 1;
        }
        y
    }
    pub fn height(&self) -> f32 {
        self.top(self.lines)
    }
    pub fn at(&self, y: f32) -> usize {
        let (mut lo, mut hi) = (0, self.lines);
        while lo + 1 < hi {
            let mid = (lo + hi) / 2;
            if self.top(mid) <= y {
                lo = mid
            } else {
                hi = mid
            }
        }
        lo
    }
    fn measure(&mut self, line: usize, height: f32) {
        let old = self.heights.get(&line).copied().unwrap_or(self.row);
        if old == height {
            return;
        }
        self.heights.insert(line, height);
        let mut i = line + 1;
        while i <= self.lines {
            *self.sums.entry(i).or_default() += height - old;
            i += i & i.wrapping_neg();
        }
    }
    pub fn range(&self, viewport: Rect) -> Range<usize> {
        self.at(viewport.top()).saturating_sub(10)
            ..(self.at(viewport.bottom()) + 11).min(self.lines)
    }
    pub fn layout(
        &mut self,
        ui: &Ui,
        b: &DocumentBuffer,
        view: &Projection,
        range: Range<usize>,
        font: &FontId,
        cards: &[crate::preview::renderer::Card],
    ) -> Arc<Galley> {
        if let Some((old, galley)) = &self.window
            && old == &range
        {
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
        for line in range.clone() {
            let source = view.source_line(line);
            let galley = self
                .layouts
                .entry(line)
                .or_insert_with(|| {
                    let text = view.line_text(b, source);
                    let mut job = layout(&text, b.kind, font, palette);
                    if text.is_empty() {
                        job.append("", 0., TextFormat::simple(font.clone(), palette.fg));
                    }
                    if let Ok(index) = cards.binary_search_by_key(&source, |card| card.start) {
                        for section in &mut job.sections {
                            section.format.line_height = Some(cards[index].height);
                            section.format.color = egui::Color32::TRANSPARENT;
                        }
                    }
                    job.wrap.max_width = width;
                    ui.painter().layout_job(job)
                })
                .clone();
            self.extent = self.extent.max(galley.size().x);
            self.measure(line, galley.size().y);
            if !paragraphs.is_empty() {
                merged.text.push('\n');
            }
            merged.text.push_str(galley.text());
            paragraphs.push(galley);
        }
        let galley = Arc::new(Galley::concat(Arc::new(merged), &paragraphs, scale));
        self.window = Some((range, galley.clone()));
        galley
    }
}

#[test]
fn large_document_shapes_only_the_window_and_reuses_lines() {
    let ctx = egui::Context::default();
    let mut b = DocumentBuffer::new(
        None,
        BufferKind::Tex,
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
            let start = b.rope.line_to_char(range.start);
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
