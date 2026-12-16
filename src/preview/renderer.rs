#[path = "rich.rs"]
pub(super) mod rich;
use super::parser::{ColumnPart, LabelKind, LabelTarget, Metadata};
use super::{
    math::{Formula, MathCache},
    parser::{ColAlign, InlineSpan, Kind, Parser, TabularRow, inline},
};
use crate::{
    editor::{
        buffer::{BufferKind, DocumentBuffer},
        folding::{Gap, Projection},
        highlight,
    },
    i18n::Strings,
    theme::Palette,
};
use egui::{
    Color32 as C, FontId, Pos2, Rect, Shape, Stroke, TextFormat, Ui, Vec2, pos2, text::LayoutJob,
    vec2,
};
use regex::Regex;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, LazyLock},
};

// Offsets include a sentinel for the bottom edge of the last projected line.
// Batch measurements before updating the affected suffix, once per window.
#[derive(Default)]
pub struct HeightMap {
    line_heights: Vec<f32>,
    y_offsets: Vec<f32>,
    base: f32,
    dirty: usize,
}
impl HeightMap {
    pub fn new(lines: usize, base: f32) -> Self {
        Self {
            line_heights: vec![base; lines],
            y_offsets: (0..=lines).map(|i| i as f32 * base).collect(),
            base,
            dirty: lines,
        }
    }
    pub fn top(&self, line: usize) -> f32 {
        self.y_offsets.get(line).copied().unwrap_or_default()
    }
    pub fn at(&self, y: f32) -> usize {
        self.y_offsets
            .partition_point(|v| *v <= y)
            .saturating_sub(1)
            .min(self.line_heights.len().saturating_sub(1))
    }
    pub fn set(&mut self, line: usize, height: f32) {
        if self.line_heights[line] != height {
            self.line_heights[line] = height;
            self.dirty = self.dirty.min(line);
        }
    }
    pub fn block_line(&self, line: usize, start: usize, end: usize, height: f32) -> f32 {
        if line == end {
            self.base.max(height - (end - start) as f32 * self.base)
        } else {
            self.base
        }
    }
    pub fn commit(&mut self) {
        let mut sum = self.y_offsets[self.dirty] as f64;
        for i in self.dirty..self.line_heights.len() {
            sum += self.line_heights[i] as f64;
            self.y_offsets[i + 1] = sum as f32;
        }
        self.dirty = self.line_heights.len();
    }
}

#[derive(PartialEq)]
struct DrawingKey {
    left: [bool; 5],
    comment_opacity: f32,
    project_revision: u64,
    width: f32,
    scale: f32,
    font: FontId,
    palette: Palette,
    wrap: bool,
    root: Option<PathBuf>,
    parent: Option<PathBuf>,
}
#[derive(Default)]
pub struct Preview {
    parser: Parser,
    bibliography: HashMap<Vec<String>, Vec<String>>,
    projection: Option<PreviewProjection>,
    math: MathCache,
    images: HashMap<String, Option<egui::TextureHandle>>,
    dimensions: Option<DrawingKey>,
    drawings: HashMap<usize, CachedDrawing>,
}
type CachedDrawing = (Arc<Kind>, Arc<Metadata>, Arc<Drawing>);
struct PreviewProjection {
    source: ropey::Rope,
    selected_lines: (usize, usize),
    folds: Arc<Vec<Gap>>,
    gaps: Arc<Vec<Gap>>,
    cards: Arc<[Card]>,
}
#[derive(Clone)]
pub struct Card {
    pub start: usize,
    pub end: usize,
    pub height: f32,
    kind: Arc<Kind>,
    meta: Arc<Metadata>,
    drawing: Option<Arc<Drawing>>,
}
pub struct Style<'a> {
    pub left: [bool; 5],
    pub palette: Palette,
    pub font: FontId,
    pub strings: &'a Strings,
    pub root: Option<&'a Path>,
    pub parent: Option<PathBuf>,
    pub wrap: bool,
    pub comment_opacity: f32,
    pub project_revision: u64,
    pub files: &'a [PathBuf],
}
impl Preview {
    pub fn cards(&mut self, b: &DocumentBuffer, view: &mut Projection) -> Arc<[Card]> {
        if b.kind != BufferKind::Tex {
            return Arc::default();
        }
        view.preview = true;
        let selection = b.selected();
        let first = b.rope.char_to_line(selection.start);
        let last = b.rope.char_to_line(selection.end);
        if let Some(cache) = &self.projection
            && b.same_revision(&cache.source)
            && cache.selected_lines == (first, last)
            && cache.folds == view.gaps
        {
            view.gaps = cache.gaps.clone();
            return cache.cards.clone();
        }
        let changed = self
            .projection
            .as_ref()
            .is_none_or(|old| !b.same_revision(&old.source));
        let label_revision = self.parser.label_revision;
        let mut paths = std::collections::HashSet::new();
        let mut cards = vec![];
        for block in self.parser.parse(&b.rope) {
            if changed && let Kind::FigureBlock { images, .. } = &*block.kind {
                paths.extend(images.iter().map(|image| image.path.as_str()));
            }
            let start = block.start_line;
            let end = block.end_line;
            if start <= last && end >= first || view.overlaps_fold(start, end) {
                continue;
            }
            cards.push(Card {
                start,
                end,
                height: 0.,
                kind: block.kind.clone(),
                meta: block.meta.clone(),
                drawing: None,
            });
        }
        if changed {
            self.images.retain(|path, _| paths.contains(path.as_str()));
        }
        if label_revision != self.parser.label_revision {
            self.drawings.clear();
        }
        let folds = view.gaps.clone();
        view.reserve(
            &self.parser.line_bounds,
            cards.iter().map(|c| {
                (
                    c.start,
                    c.end,
                    matches!(&*c.kind, Kind::PreambleHidden { .. }),
                )
            }),
        );
        let cards: Arc<[Card]> = cards.into();
        self.projection = Some(PreviewProjection {
            source: b.rope.clone(),
            selected_lines: (first, last),
            folds,
            gaps: view.gaps.clone(),
            cards: cards.clone(),
        });
        cards
    }

    pub fn measure(&mut self, ui: &Ui, cards: &mut [Card], style: &Style, width: f32, base: f32) {
        let ppp = ui.ctx().pixels_per_point();
        let key = DrawingKey {
            left: style.left,
            comment_opacity: style.comment_opacity,
            project_revision: style.project_revision,
            width,
            scale: ppp,
            font: style.font.clone(),
            palette: style.palette,
            wrap: style.wrap,
            root: style.root.map(Path::to_owned),
            parent: style.parent.clone(),
        };
        if self.dimensions.as_ref() != Some(&key) {
            if self.dimensions.as_ref().is_some_and(|old| {
                old.root != key.root
                    || old.parent != key.parent
                    || old.project_revision != key.project_revision
            }) {
                self.images.clear();
                self.bibliography.clear();
            }
            self.drawings.clear();
            self.dimensions = Some(key);
        }
        let mut builder = Builder {
            alignment: None,
            ui,
            style,
            base,
            ppp,
            math: &mut self.math,
            images: &mut self.images,
            labels: &self.parser.labels,
            note: 1,
            bibliography: &mut self.bibliography,
        };
        // Retain the current viewport only. Expensive formula meshes have their own LRU.
        let mut visible = HashMap::new();
        for card in cards {
            let id = card.start;
            builder.alignment = card.meta.alignment;
            builder.note = card.meta.first_note;
            let (_, _, drawing) = visible.entry(id).or_insert_with(|| {
                self.drawings
                    .remove(&id)
                    .filter(|(old, meta, _)| Arc::ptr_eq(old, &card.kind) && meta == &card.meta)
                    .unwrap_or_else(|| {
                        (
                            card.kind.clone(),
                            card.meta.clone(),
                            Arc::new(builder.block(&card.kind, width, &card.meta)),
                        )
                    })
            });
            card.height = if drawing.size.y <= base {
                base
            } else {
                (drawing.size.y * ppp).ceil() / ppp
            };
            card.drawing = Some(drawing.clone());
        }
        self.drawings = visible;
    }
}
impl Card {
    pub fn width(&self) -> f32 {
        self.drawing.as_ref().map_or(0., |d| d.size.x)
    }
    pub fn paint(&self, ui: &Ui, rect: Rect) {
        let Some(drawing) = &self.drawing else {
            return;
        };
        let clip = ui.clip_rect().intersect(rect);
        if !clip.is_positive() {
            return;
        }
        let painter = ui.painter().with_clip_rect(clip);
        let ppp = ui.ctx().pixels_per_point();
        let origin = rect.min.to_vec2() + vec2(0., (rect.height() - drawing.size.y).max(0.) * 0.5);
        for (offset, part) in &drawing.parts {
            let delta = ((origin + *offset) * ppp).round() / ppp;
            match part {
                Part::Shape(shape) => {
                    if clip.intersects(shape.visual_bounding_rect().translate(delta)) {
                        let mut shape = shape.clone();
                        shape.translate(delta);
                        painter.add(shape);
                    }
                }
                Part::Tip(size, text) => {
                    let rect = Rect::from_min_size(delta.to_pos2(), *size).intersect(clip);
                    if rect.is_positive() {
                        ui.interact(
                            rect,
                            ui.id().with((
                                "note",
                                self.start,
                                offset.x.to_bits(),
                                offset.y.to_bits(),
                            )),
                            egui::Sense::hover(),
                        )
                        .on_hover_text(text);
                    }
                }
                Part::Math(formula, scale) => {
                    let transform = egui::emath::TSTransform {
                        scaling: *scale,
                        translation: delta,
                    };
                    for mut shape in formula.shapes.iter().cloned() {
                        shape.transform(transform);
                        painter.add(shape);
                    }
                }
            }
        }
    }
}

enum Part {
    Tip(Vec2, String),
    Shape(Shape),
    Math(Arc<Formula>, f32),
}
#[derive(Default)]
struct Drawing {
    size: Vec2,
    parts: Vec<(Vec2, Part)>,
}
impl Drawing {
    fn shape(&mut self, shape: Shape) {
        self.parts.push((Vec2::ZERO, Part::Shape(shape)));
    }
    fn place(&mut self, child: Self, x: f32, y: f32) {
        let offset = vec2(x, y);
        self.size = self.size.max(offset + child.size);
        self.parts
            .extend(child.parts.into_iter().map(|(p, s)| (p + offset, s)));
    }
    fn aligned(&mut self, child: Self, width: f32, left: bool) {
        if left {
            self.place(child, 0., self.size.y)
        } else {
            self.centered(child, width)
        }
    }
    fn centered(&mut self, child: Self, width: f32) {
        let x = ((width - child.size.x) * 0.5).max(0.);
        self.place(child, x, self.size.y);
    }
    fn frame(self, width: f32, pad: f32, p: Palette, stroke: f32) -> Self {
        let mut out = Self::default();
        out.place(self, pad, pad);
        out.size = vec2(width.max(out.size.x + pad), out.size.y + pad);
        let rect = Rect::from_min_size(Pos2::ZERO, out.size);
        out.parts.insert(
            0,
            (
                Vec2::ZERO,
                Part::Shape(Shape::rect_filled(rect, 3., p.surface)),
            ),
        );
        out.shape(Shape::rect_stroke(
            rect,
            3.,
            (stroke, p.border),
            egui::StrokeKind::Inside,
        ));
        out
    }
}

struct Builder<'a> {
    alignment: Option<bool>,
    ui: &'a Ui,
    style: &'a Style<'a>,
    base: f32,
    ppp: f32,
    labels: &'a HashMap<String, LabelTarget>,
    note: usize,
    bibliography: &'a mut HashMap<Vec<String>, Vec<String>>,
    math: &'a mut MathCache,
    images: &'a mut HashMap<String, Option<egui::TextureHandle>>,
}
struct Run {
    drawing: Drawing,
    baseline: f32,
    math: bool,
}
impl Builder<'_> {
    fn left(&self, index: usize) -> bool {
        self.alignment.unwrap_or(self.style.left[index])
    }
    fn text(&self, mut job: LayoutJob, bold: bool) -> Run {
        job.keep_trailing_whitespace = true;
        let g = self.ui.painter().layout_job(job);
        let baseline = g
            .rows
            .first()
            .and_then(|r| r.glyphs.first())
            .map_or(self.base * 0.8, |g| g.pos.y);
        let mut drawing = Drawing {
            size: g.size(),
            ..Default::default()
        };
        let color = self.style.palette.fg;
        drawing.shape(Shape::galley(Pos2::ZERO, g.clone(), color));
        // Synthetic weight preserves the configured editor family's cell metrics.
        if bold {
            drawing.shape(Shape::galley(pos2(1. / self.ppp, 0.), g, color));
        }
        Run {
            drawing,
            baseline,
            math: false,
        }
    }
    fn plain(&self, s: &str, color: C, bold: bool) -> Drawing {
        let mut job = LayoutJob::default();
        job.append(s, 0., TextFormat::simple(self.style.font.clone(), color));
        self.text(job, bold).drawing
    }
    fn fallback(&self, raw: &str) -> Run {
        let mut run = self.text(
            math_fallback(raw, &self.style.font, self.style.palette),
            false,
        );
        let step = (2. * self.ppp).round().max(1.) / self.ppp;
        let amplitude = (self.ppp.round().max(1.)) / self.ppp;
        let width = run.drawing.size.x;
        let y = run.drawing.size.y + amplitude;
        let points = (0..=(width / step).ceil() as usize)
            .map(|i| {
                pos2(
                    (i as f32 * step).min(width),
                    y + if i % 2 == 0 { -amplitude } else { amplitude },
                )
            })
            .collect();
        run.drawing.shape(Shape::line(
            points,
            Stroke::new(1.25 / self.ppp, self.style.palette.error),
        ));
        run.drawing.size.y += 2. * amplitude + 1. / self.ppp;
        run
    }
    fn formula(&mut self, latex: &str, display: bool, color: C, limit: Vec2) -> Option<Run> {
        let formula = self.math.get(
            latex,
            display,
            self.style.font.size + if display { 3. } else { 2. },
            color,
            self.ppp,
        )?;
        let scale = (limit.x / formula.size.x)
            .min(limit.y / formula.size.y)
            .min(1.);
        Some(Run {
            baseline: formula.baseline * scale,
            math: true,
            drawing: Drawing {
                size: formula.size * scale,
                parts: vec![(Vec2::ZERO, Part::Math(formula, scale))],
            },
        })
    }
    fn runs(
        &mut self,
        spans: &[InlineSpan],
        fmt: &TextFormat,
        bold: bool,
        heading: bool,
        width: f32,
        out: &mut Vec<Run>,
    ) {
        let p = self.style.palette;
        let s = self.style.strings;
        for span in spans {
            let mut f = fmt.clone();
            let text = match span {
                InlineSpan::Marker => {
                    f.color = p.accent;
                    f.font_id.size *= 0.67;
                    &s.document_marker
                }
                InlineSpan::Text(text) => text,
                InlineSpan::Comment(text) => {
                    f.color = p.comment.gamma_multiply(self.style.comment_opacity);
                    text
                }
                InlineSpan::Styled(cmd, children) => {
                    match cmd.as_str() {
                        "textbf" => {}
                        "textit" | "emph" => f.italics = true,
                        "texttt" => f.background = p.surface,
                        "underline" => f.underline = Stroke::new(1. / self.ppp, f.color),
                        _ => {
                            f.color = match cmd.strip_prefix("color:").unwrap_or("") {
                                "red" => p.error,
                                "blue" => p.command,
                                "green" => p.environment,
                                "orange" => p.warning,
                                "purple" => p.keyword,
                                "black" => C::BLACK,
                                "white" => C::WHITE,
                                _ => p.accent,
                            }
                        }
                    }
                    self.runs(children, &f, bold || cmd == "textbf", heading, width, out);
                    continue;
                }
                InlineSpan::Link(url, label) => {
                    f.color = p.accent;
                    f.underline = Stroke::new(1. / self.ppp, p.accent);
                    if label.is_empty() { url } else { label }
                }
                InlineSpan::RawMath(raw) => {
                    out.push(self.fallback(raw));
                    continue;
                }
                InlineSpan::Math(raw) => {
                    let latex = raw
                        .strip_prefix('$')
                        .and_then(|v| v.strip_suffix('$'))
                        .or_else(|| raw.strip_prefix(r"\(")?.strip_suffix(r"\)"))
                        .unwrap_or(raw);
                    let limit = if heading {
                        self.base - 2.
                    } else {
                        f32::INFINITY
                    };
                    let color = if fmt.color == p.fg { p.math } else { fmt.color };
                    out.push(
                        self.formula(latex, false, color, vec2(width, limit))
                            .unwrap_or_else(|| self.fallback(raw)),
                    );
                    continue;
                }
                InlineSpan::Pill { .. } | InlineSpan::Note { .. } => {
                    let label = match span {
                        InlineSpan::Pill { command, key } => {
                            rich::reference(command, key, self.labels, s)
                        }
                        InlineSpan::Note { footnote: true, .. } => {
                            let n = self.note;
                            self.note += 1;
                            s.footnote_badge.replace("{number}", &n.to_string())
                        }
                        _ => s.todo_badge.clone(),
                    };
                    let mut job = LayoutJob::default();
                    job.append(&label, 0., TextFormat::simple(f.font_id, p.accent));
                    let mut run = self.text(job, false);
                    let mut pill = Drawing::default();
                    pill.place(run.drawing, 4., 0.);
                    pill.size.x += 4.;
                    pill.parts.insert(
                        0,
                        (
                            Vec2::ZERO,
                            Part::Shape(Shape::rect_filled(
                                Rect::from_min_size(Pos2::ZERO, pill.size),
                                4.,
                                p.selection,
                            )),
                        ),
                    );
                    if let InlineSpan::Note { body, .. } = span {
                        pill.parts
                            .push((Vec2::ZERO, Part::Tip(pill.size, body.clone())));
                    }
                    run.drawing = pill;
                    out.push(run);
                    continue;
                }
            };
            for chunk in text.split_inclusive(|c: char| width.is_finite() && c.is_whitespace()) {
                let mut job = LayoutJob::default();
                job.append(chunk, 0., f.clone());
                let run = self.text(job, bold);
                if run.drawing.size.x <= width {
                    out.push(run);
                } else {
                    // A long unbroken path or word must not cover an adjacent cell.
                    let mut wrapped = LayoutJob::default();
                    wrapped.wrap.max_width = width;
                    wrapped.wrap.break_anywhere = true;
                    wrapped.keep_trailing_whitespace = true;
                    wrapped.append(chunk, 0., f.clone());
                    for row in &self.ui.painter().layout_job(wrapped).rows {
                        let mut job = LayoutJob::default();
                        let part: String = row.glyphs.iter().map(|glyph| glyph.chr).collect();
                        job.append(&part, 0., f.clone());
                        out.push(self.text(job, bold));
                    }
                }
            }
        }
    }
    fn flow(
        &mut self,
        spans: &[InlineSpan],
        width: f32,
        color: C,
        bold: bool,
        heading: bool,
    ) -> Drawing {
        let mut runs = vec![];
        self.runs(
            spans,
            &TextFormat::simple(self.style.font.clone(), color),
            bold,
            heading,
            width,
            &mut runs,
        );
        let mut drawing = Drawing::default();
        let mut row = vec![];
        let mut x = 0.;
        for run in runs {
            if !row.is_empty() && x + run.drawing.size.x > width {
                self.flush(&mut drawing, &mut row, heading);
                x = 0.;
            }
            x += run.drawing.size.x;
            row.push(run);
        }
        self.flush(&mut drawing, &mut row, heading);
        drawing
    }
    fn flush(&self, drawing: &mut Drawing, runs: &mut Vec<Run>, heading: bool) {
        let top = drawing.size.y;
        let mut height = self.base;
        let mut above = 0f32;
        let mut below = 0f32;
        for run in runs.iter() {
            if run.math {
                above = above.max(run.baseline);
                below = below.max(run.drawing.size.y - run.baseline);
            }
        }
        if !heading && above + below > 0. {
            height = height.max(above + below + 4.);
        }
        let text_baseline = runs
            .iter()
            .find(|r| !r.math)
            .map_or(self.base * 0.8, |r| r.baseline);
        // A shared baseline gives fractions and scripts room for their actual
        // ascent and depth. Keep ordinary text at its native baseline in headings.
        let baseline = if heading {
            text_baseline
        } else {
            ((height - self.base) * 0.5 + text_baseline)
                .min(height - below)
                .max(above)
        };
        let mut x = 0.;
        for run in runs.drain(..) {
            let w = run.drawing.size.x;
            let y = if heading && run.math {
                (baseline - run.baseline).clamp(0., (height - run.drawing.size.y).max(0.))
            } else {
                baseline - run.baseline
            };
            drawing.place(run.drawing, x, top + y);
            x += w;
        }
        drawing.size.y = drawing.size.y.max(top + height);
    }

    fn body(&mut self, spans: &[InlineSpan], width: f32) -> Drawing {
        self.flow(spans, width, self.style.palette.fg, false, false)
    }
    fn block(&mut self, kind: &Kind, width: f32, meta: &Metadata) -> Drawing {
        let p = self.style.palette;
        let s = self.style.strings;
        let px = 1. / self.ppp;
        let mut d = Drawing::default();
        let inner = (width - 16.).max(1.);
        match kind {
            Kind::PreambleHidden { line_count } => {
                let text = s.preamble_card.replace("{count}", &line_count.to_string());
                d.shape(Shape::rect_filled(
                    Rect::from_min_size(Pos2::ZERO, vec2(width, self.base)),
                    2.,
                    p.surface,
                ));
                d.place(self.plain(&text, p.comment, false), 5., 0.);
                d.size.y = self.base;
            }
            Kind::TitleBlock {
                title,
                author,
                date,
            } => {
                for (i, (value, strong)) in [(title, true), (author, false), (date, false)]
                    .into_iter()
                    .enumerate()
                {
                    if let Some(value) = value {
                        let left = if value.contains(r"\centering") {
                            false
                        } else if value.contains(r"\raggedright") {
                            true
                        } else {
                            self.left(i + 1)
                        };
                        d.aligned(
                            self.flow(
                                &inline(value),
                                width,
                                if strong { p.accent } else { p.fg },
                                strong,
                                false,
                            ),
                            width,
                            left,
                        );
                    }
                }
            }
            Kind::Section { level, title, .. } => {
                let prefix = match level {
                    0 | 1 => &s.part_prefix,
                    2 => &s.section_prefix,
                    3 => &s.subsection_prefix,
                    _ => &s.subsubsection_prefix,
                };
                let mark = self.plain(prefix, p.accent, true);
                let x = mark.size.x;
                d.place(mark, 0., 0.);
                d.place(self.flow(title, f32::INFINITY, p.accent, true, true), x, 0.);
                d.size.y = self.base;
            }
            Kind::TextParagraph { spans } if matches!(spans.as_slice(), [InlineSpan::Marker]) => {
                let radius = self.style.font.size * 0.15;
                d.shape(Shape::circle_filled(
                    pos2(5. + radius, self.base * 0.5),
                    radius,
                    p.accent,
                ));
                d.size = vec2(10. + 2. * radius, self.base);
            }
            Kind::TextParagraph { spans } => {
                return self.body(
                    spans,
                    if self.style.wrap {
                        width
                    } else {
                        f32::INFINITY
                    },
                );
            }
            Kind::DisplayMath {
                env_name, latex, ..
            } => {
                if meta.rows.is_empty() && !latex.trim().is_empty() {
                    return self.fallback(latex).drawing;
                }
                return self.equations(env_name, width, &meta.rows);
            }
            Kind::ListBlock { ordered, items } => {
                for (i, item) in items.iter().enumerate() {
                    let mark = if let Some(label) = &item.label {
                        self.flow(label, inner * 0.4, p.accent, true, false)
                    } else {
                        let label = if *ordered {
                            s.ordered_item.replace("{number}", &(i + 1).to_string())
                        } else {
                            s.bullet.clone()
                        };
                        self.plain(&label, p.accent, false)
                    };
                    let x = mark.size.x + 16.;
                    let body = self.body(&item.body, (width - x).max(1.));
                    let y = d.size.y;
                    d.place(mark, 8., y);
                    d.place(body, x, y);
                }
            }
            Kind::TikzPlaceholder { line_count } => {
                let text = s.tikz_card.replace("{count}", &line_count.to_string());
                return self.plain(&text, p.accent, false).frame(width, 5., p, px);
            }
            Kind::CalloutBlock { kind, title, body } => {
                let name = rich::theorem(kind, s);
                let name = meta
                    .number
                    .map_or_else(|| name.to_owned(), |num| rich::numbered(name, num, s));
                let mut heading = vec![InlineSpan::Text(name.clone())];
                if let Some(title) = title {
                    let template = s.callout_title.replace("{kind}", &name);
                    if let Some((before, after)) = template.split_once("{title}") {
                        heading = vec![InlineSpan::Text(before.into())];
                        heading.extend_from_slice(title);
                        heading.push(InlineSpan::Text(after.into()));
                    }
                }
                d.place(self.flow(&heading, inner, p.accent, true, false), 0., 0.);
                d.place(self.body(body, inner), 0., d.size.y + 3.);
                d = d.frame(width, 8., p, px);
                d.shape(Shape::rect_filled(
                    Rect::from_min_size(Pos2::ZERO, vec2(3. * px, d.size.y)),
                    0.,
                    p.accent,
                ));
            }
            Kind::ListingBlock {
                language,
                caption,
                code,
            } => {
                if let Some(language) = language {
                    let mut job = LayoutJob::default();
                    let mut fmt = TextFormat::simple(self.style.font.clone(), p.accent);
                    fmt.background = p.selection;
                    job.append(&format!(" {language} "), 0., fmt);
                    let badge = self.text(job, false).drawing;
                    let x = (inner - badge.size.x).max(0.);
                    d.place(badge, x, 0.);
                }
                let digits = code.lines().count().to_string().len().max(2);
                let indent = self.plain(&"0".repeat(digits), p.muted, false).size.x + 12.;
                for (i, line) in code.lines().enumerate() {
                    let y = d.size.y;
                    let n = self.plain(&(i + 1).to_string(), p.comment, false);
                    let x = (indent - n.size.x - 12.).max(0.);
                    d.place(n, x, y);
                    let mut job = code_job(line, self.style);
                    if self.style.wrap {
                        job.wrap.max_width = (inner - indent).max(1.);
                    }
                    d.place(self.text(job, false).drawing, indent, y);
                }
                if let Some(label) = caption {
                    d.aligned(self.body(&inline(label), inner), inner, self.left(4));
                }
                return d.frame(width, 8., p, px);
            }
            Kind::TabularBlock { alignments, rows } => {
                let count = rows
                    .iter()
                    .map(|row| match row {
                        TabularRow::Cells(c) => c.len(),
                        _ => 0,
                    })
                    .max()
                    .unwrap_or(0)
                    .max(alignments.len())
                    .max(1);
                let mut col_width = (width / count as f32).max(12.);
                let mut measured = vec![];
                let available = (col_width - 12.).max(1.);
                for row in rows {
                    let mut row_cells = vec![];
                    if let TabularRow::Cells(cells) = row {
                        for cell in cells {
                            let cell = self.body(cell, available);
                            col_width = col_width.max(cell.size.x + 12.);
                            row_cells.push(cell);
                        }
                    }
                    measured.push(row_cells);
                }
                d.size.x = col_width * count as f32;
                for (row, cells) in rows.iter().zip(measured) {
                    if let TabularRow::Rule(range) = row {
                        let (start, end) = range.unwrap_or((1, count));
                        let x0 = start.saturating_sub(1).min(count) as f32 * col_width;
                        let x1 = end.min(count) as f32 * col_width;
                        let y = d.size.y + px;
                        if x1 > x0 {
                            d.shape(Shape::line_segment(
                                [pos2(x0, y), pos2(x1, y)],
                                (px, p.comment),
                            ));
                        }
                        d.size.y += 2. * px;
                    } else {
                        let height = cells.iter().map(|c| c.size.y).fold(self.base, f32::max) + 6.;
                        let y = d.size.y;
                        for (i, cell) in cells.into_iter().enumerate() {
                            let spare = col_width - cell.size.x;
                            let x = i as f32 * col_width
                                + match alignments.get(i) {
                                    Some(ColAlign::Center) => spare * 0.5,
                                    Some(ColAlign::Right) => spare - 6.,
                                    _ => 6.,
                                };
                            let top = y + (height - cell.size.y) * 0.5;
                            d.place(cell, x, top);
                        }
                        d.size.y = y + height;
                    }
                }
            }
            Kind::FigureBlock { images, caption } => {
                for (r, row) in images.chunks(3).enumerate() {
                    let column = width / row.len() as f32;
                    let available = (column - 8.).max(1.);
                    let top = d.size.y + 4.;
                    for (i, item) in row.iter().enumerate() {
                        let mut cell = Drawing::default();
                        let image = self
                            .images
                            .entry(item.path.clone())
                            .or_insert_with(|| texture(self.ui, self.style, &item.path));
                        if let Some(image) = image {
                            let size = image.size_vec2();
                            let size = size * (available / size.x).min(220. / size.y);
                            cell.shape(Shape::image(
                                image.id(),
                                Rect::from_min_size(pos2((available - size.x) * 0.5, 0.), size),
                                Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                                C::WHITE,
                            ));
                            cell.size = vec2(available, size.y);
                        } else {
                            let label = s.missing_picture.replace("{path}", &item.path);
                            let mut job = LayoutJob::default();
                            job.append(
                                &label,
                                0.,
                                TextFormat::simple(self.style.font.clone(), p.comment),
                            );
                            job.wrap.max_width = (available - 12.).max(1.);
                            let text = self.text(job, false).drawing;
                            let h = (self.base * 4.).max(text.size.y + 12.);
                            let rect = Rect::from_min_size(Pos2::ZERO, vec2(available, h));
                            cell.shape(Shape::rect_filled(rect, 3., p.surface));
                            cell.shape(Shape::rect_stroke(
                                rect,
                                3.,
                                (px, p.border),
                                egui::StrokeKind::Inside,
                            ));
                            let offset = (rect.size() - text.size) * 0.5;
                            cell.place(text, offset.x.max(0.), offset.y);
                            cell.size = rect.size();
                        }
                        if item.sub {
                            let letter = (b'a' + ((3 * r + i) % 26) as u8) as char;
                            let text = s
                                .subcaption
                                .replace("{letter}", &letter.to_string())
                                .replace("{caption}", item.caption.as_deref().unwrap_or(""));
                            cell.size.y += 3.;
                            cell.centered(self.body(&inline(&text), available), available);
                        }
                        d.place(cell, column * i as f32 + 4., top);
                    }
                    d.size.y += 4.;
                }
                let label = rich::caption(&s.figure_name, meta.number, caption, s);
                d.aligned(self.body(&inline(&label), width), width, self.left(4));
            }
            _ => return self.rich_block(kind, width, meta),
        }
        d
    }
}
fn math_fallback(raw: &str, font: &FontId, palette: Palette) -> LayoutJob {
    let mut job = highlight::layout(raw, BufferKind::Tex, font, palette);
    for section in &mut job.sections {
        section.format.color = section.format.color.to_opaque();
        section.format.underline = Stroke::NONE;
    }
    job
}

fn code_job(code: &str, style: &Style) -> LayoutJob {
    static TOKEN: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"//.*|#.*|%.*|--.*|"[^"]*"|'[^']*'|\b(?:if|else|for|while|in|let|var|fn|def|function|end|class|return|use|import|from|int|float|void|const|pub|struct|true|false|async|match|break|continue)\b"#).unwrap()
    });
    let p = style.palette;
    let mut job = LayoutJob::default();
    let mut prev = 0;
    let fmt = |color| TextFormat {
        font_id: style.font.clone(),
        color,
        ..Default::default()
    };
    for token in TOKEN.find_iter(code) {
        job.append(&code[prev..token.start()], 0., fmt(p.fg));
        let color = match token.as_str().as_bytes()[0] {
            b'"' | b'\'' => p.string,
            b'/' | b'#' | b'%' | b'-' => p.comment,
            _ => p.keyword,
        };
        job.append(token.as_str(), 0., fmt(color));
        prev = token.end();
    }
    job.append(&code[prev..], 0., fmt(p.fg));
    job
}
fn texture(ui: &Ui, style: &Style, file: &str) -> Option<egui::TextureHandle> {
    let relative = Path::new(file);
    if relative.is_absolute() || file.starts_with(['\\', '/']) || file.contains(':') {
        return None;
    }
    for base in [style.root, style.parent.as_deref()].into_iter().flatten() {
        for ext in ["", "png", "jpg", "jpeg"] {
            if !ext.is_empty() && relative.extension().is_some() {
                break;
            }
            let mut path = base.join(relative);
            if !ext.is_empty() {
                path.set_extension(ext);
            }
            if let Ok(image) = image::open(&path) {
                let image = image.thumbnail(1200, 900).to_rgba8();
                let handle = ui.ctx().load_texture(
                    path.to_string_lossy(),
                    egui::ColorImage::from_rgba_unmultiplied(
                        [image.width() as usize, image.height() as usize],
                        image.as_raw(),
                    ),
                    egui::TextureOptions::LINEAR,
                );
                return Some(handle);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn incomplete_math_keeps_readable_syntax_colors() {
        let palette = crate::theme::palette(&Default::default());
        let raw = r"$\frac{1}{";
        let job = math_fallback(raw, &FontId::monospace(14.), palette);
        assert_eq!(job.text, raw);
        assert!(
            job.sections
                .iter()
                .all(|s| s.format.color.a() == 255 && s.format.underline == Stroke::NONE)
        );
        assert!(
            job.sections
                .iter()
                .any(|s| s.format.color == palette.command.to_opaque())
        );
    }
    #[test]
    fn malformed_math_paints_a_wave_in_the_error_color() {
        let ctx = egui::Context::default();
        let strings = Strings::default();
        let style = Style {
            left: [false; 5],
            comment_opacity: 0.45,
            project_revision: 0,
            files: &[],
            palette: crate::theme::palette(&Default::default()),
            font: FontId::monospace(14.),
            strings: &strings,
            root: None,
            parent: None,
            wrap: false,
        };
        ctx.run_ui(Default::default(), |ui| {
            let mut builder = Builder {
                alignment: None, ui, style: &style, base: 16., ppp: 2.,
                math: &mut MathCache::default(), images: &mut HashMap::new(),
                labels: &HashMap::new(), note: 1, bibliography: &mut HashMap::new(),
            };
            let raw = r"$\frac{1}{";
            let drawing = builder.body(&[InlineSpan::RawMath(raw.into())], 300.);
            let wave = drawing.parts.iter().find_map(|(_, part)| match part {
                Part::Shape(Shape::Path(path)) => Some(path),
                _ => None,
            }).unwrap();
            assert!(wave.points.len() >= 3);
            assert_ne!(wave.points[0].y, wave.points[1].y);
            assert_eq!(wave.points[0].y, wave.points[2].y);
            assert!(matches!(wave.stroke.color, egui::epaint::ColorMode::Solid(c) if c == style.palette.error));
            assert!(wave.points.iter().all(|point| point.y <= drawing.size.y));
        }).textures_delta.clear();
    }

    #[test]
    fn last_line_absorbs_only_the_excess_height() {
        let mut map = HeightMap::new(12, 16.);
        for (start, end, height) in [(0, 0, 16.), (2, 2, 34.), (4, 6, 40.), (7, 10, 240.)] {
            for line in start..=end {
                map.set(line, map.block_line(line, start, end, height));
            }
        }
        map.commit();
        assert_eq!(
            map.line_heights,
            [16., 16., 34., 16., 16., 16., 16., 16., 16., 16., 192., 16.]
        );
        assert_eq!(map.top(7) - map.top(4), 48.);
        assert_eq!(map.top(11) - map.top(7), 240.);
        for (i, edges) in map.y_offsets.windows(2).enumerate() {
            assert!(edges[0] < edges[1]);
            assert_eq!(map.at(edges[0]), i);
            assert_eq!(map.at(edges[1] - 0.1), i);
        }
        map.set(2, 16.);
        map.commit();
        assert_eq!(map.top(7), 112.);
    }

    #[test]
    fn projected_rows_match_the_gutter_at_fractional_scale() {
        let ctx = egui::Context::default();
        ctx.set_pixels_per_point(1.5);
        let mut b = DocumentBuffer::new(
            None,
            BufferKind::Tex,
            r"edit
\section{One $x$}
Before $\frac{\frac{a}{b}}{\frac{c}{d}}$ after
\begin{equation}
x+y
\end{equation}
\begin{figure}
\includegraphics{missing.png}
\caption{Caption}
\end{figure}
next",
        );
        let mut preview = Preview::default();
        let mut cache = highlight::Viewport::default();
        let strings = Strings::default();
        let style = Style {
            left: [false; 5],
            comment_opacity: 0.45,
            project_revision: 0,
            files: &[],
            palette: crate::theme::palette(&Default::default()),
            font: FontId::monospace(14.),
            strings: &strings,
            root: None,
            parent: None,
            wrap: false,
        };
        ctx.run_ui(Default::default(), |ui| {
            let mut view = Projection::new(&mut b);
            let mut cards = preview.cards(&b, &mut view).to_vec();
            assert_eq!(view.display_line(11), 11);
            cache.prepare(ui, &b, &view, f32::INFINITY, &style.font, style.palette);
            let base = cache.base_height();
            preview.measure(ui, &mut cards, &style, 500., base);
            let formula = |c: &Card| {
                c.drawing
                    .as_ref()
                    .unwrap()
                    .parts
                    .iter()
                    .find_map(|(_, part)| match part {
                        Part::Math(m, _) => Some(m.size.y),
                        _ => None,
                    })
                    .expect("Expected vector math")
            };
            assert!((cards[0].height - base).abs() < 0.01);
            assert!(cards[1].height > base);
            assert!((cards[1].height - formula(&cards[1]) - 4.).abs() < 1.);
            assert!(formula(&cards[2]) < 3. * base);
            assert!(cards[3].height > 4. * base);
            let galley = cache.layout(ui, &b, &view, 0..11, &style.font, &cards);
            assert_eq!(galley.rows.len(), 11);
            for (i, row) in galley.rows.iter().enumerate() {
                assert!(
                    (cache.top(i) - row.pos.y).abs() < 0.01,
                    "Row {i} has different offsets"
                );
                if !matches!(i, 2 | 9) {
                    assert!((row.size.y - base).abs() < 0.01);
                }
                assert_eq!(view.source_line(i), i);
            }
            assert!((cache.top(10) - cache.top(6) - cards[3].height).abs() < 0.01);
            b.move_to(b.rope.line_to_char(4), false);
            let mut view = Projection::new(&mut b);
            let cards = preview.cards(&b, &mut view);
            assert!(!cards.iter().any(|card| card.start == 3));
            assert_eq!(view.line_text(&b, 4), "x+y");
            assert_eq!(view.source(view.visible(b.cursor)), b.cursor);
        })
        .textures_delta
        .clear();
    }

    #[test]
    fn multiline_formula_and_five_image_grid_use_measured_rows() {
        let ctx = egui::Context::default();
        let mut source = String::from(
            "edit\n\\begin{align}\nx &= 1 \\\\ \\label{eq:x}\ny &= 2\n\\end{align}\n\\begin{figure}\n",
        );
        for i in 0..5 {
            source.push_str(&format!("\\begin{{subfigure}}{{.3\\linewidth}}\\includegraphics{{{i}.png}}\\caption{{{i}}}\\end{{subfigure}}\n"));
        }
        source.push_str("\\caption{Overview}\n\\end{figure}\n$\\frac{$");
        let mut b = DocumentBuffer::new(None, BufferKind::Tex, &source);
        let mut preview = Preview::default();
        let mut view = Projection::new(&mut b);
        let mut cards = preview.cards(&b, &mut view).to_vec();
        let style = Style {
            left: [false; 5],
            comment_opacity: 0.45,
            project_revision: 0,
            files: &[],
            palette: crate::theme::palette(&Default::default()),
            font: FontId::monospace(14.),
            strings: &Strings::default(),
            root: None,
            parent: None,
            wrap: false,
        };
        ctx.run_ui(Default::default(),|ui|{
            preview.measure(ui,&mut cards,&style,780.,18.);
            let parts=|i:usize|&cards[i].drawing.as_ref().unwrap().parts;
            assert!(parts(0).iter().any(|(_,part)|matches!(part,Part::Math(..))));
            let labels:Vec<_>=parts(1).iter().filter_map(|(pos,part)|{
                if let Part::Shape(Shape::Text(t))=part && t.galley.text().starts_with('(') {
                    Some((t.galley.text().trim(),pos.y))
                } else {None}
            }).collect();
            assert_eq!(labels.iter().map(|l|l.0).collect::<Vec<_>>(),["(a)","(b)","(c)","(d)","(e)"]);
            assert_eq!(labels[0].1,labels[2].1);
            assert!(labels[3].1>labels[2].1);
            assert_eq!(labels[3].1,labels[4].1);
            assert!(parts(2).iter().any(|(_,part)|matches!(part,Part::Shape(Shape::Text(t)) if t.galley.text()==r"$\frac{$")));
            let old=cards[1].drawing.clone().unwrap();
            preview.measure(ui,&mut cards,&style,780.,18.);
            assert!(Arc::ptr_eq(&old,cards[1].drawing.as_ref().unwrap()));
        }).textures_delta.clear();
    }

    #[test]
    fn labeled_equations_and_bibliography_expand_only_their_own_rows() {
        let ctx = egui::Context::default();
        let root = tempfile::tempdir().unwrap();
        std::fs::write(
            root.path().join("refs.bib"),
            "@book{a,author={A},title={An Example},year=2024}",
        )
        .unwrap();
        let mut b = DocumentBuffer::new(
            None,
            BufferKind::Tex,
            "edit\n\\begin{align}\na&=b\\\\ c&=d\\label{second}\\\\ e&=f\\\\g&=h\n\\end{align}\n\\bibliography{refs}\nnext",
        );
        let mut preview = Preview::default();
        let mut view = Projection::new(&mut b);
        let mut cards = preview.cards(&b, &mut view).to_vec();
        let style = Style {
            left: [false; 5],
            font: FontId::monospace(14.),
            palette: crate::theme::palette(&Default::default()),
            strings: &Strings::default(),
            root: Some(root.path()),
            parent: None,
            wrap: false,
            comment_opacity: 0.45,
            project_revision: 0,
            files: &[],
        };
        ctx.run_ui(Default::default(), |ui| {
            let mut cache = highlight::Viewport::default();
            cache.prepare(ui, &b, &view, f32::INFINITY, &style.font, style.palette);
            let base = cache.base_height();
            preview.measure(ui, &mut cards, &style, 640., base);
            let drawing = cards[0].drawing.as_ref().unwrap();
            let badges: Vec<_> = drawing
                .parts
                .iter()
                .filter_map(|(offset, part)| {
                    if let Part::Shape(Shape::Text(t)) = part
                        && t.galley.text() == "(2)"
                    {
                        Some(*offset)
                    } else {
                        None
                    }
                })
                .collect();
            assert_eq!(badges.len(), 1);
            assert!(badges[0].x > 580.);
            assert!(badges[0].y >= base && badges[0].y < 2. * base);
            let galley = cache.layout(ui, &b, &view, 0..6, &style.font, &cards);
            assert_eq!(cache.top(3) - cache.top(1), 2. * base);
            assert!(cache.top(4) - cache.top(1) >= drawing.size.y);
            assert!(cache.top(5) - cache.top(4) >= 2. * base);
            for (line, row) in galley.rows.iter().enumerate() {
                assert_eq!(cache.top(line), row.pos.y);
                assert_eq!(cache.top(line + 1), row.pos.y + row.size.y);
            }
        })
        .textures_delta
        .clear();
    }
    #[test]
    fn preamble_is_the_only_replacement_that_removes_rows() {
        let mut b = DocumentBuffer::new(
            None,
            BufferKind::Tex,
            "\\documentclass{book}\r\n\\usepackage{a}\r\n\\begin{document}\r\nα\r\nβ",
        );
        b.move_to(b.len(), false);
        let mut preview = Preview::default();
        let mut view = Projection::new(&mut b);
        preview.cards(&b, &mut view);
        assert_eq!(view.display_line(4), 3);
        assert_eq!(view.source_line(1), 2);
        assert_eq!(view.source(view.visible(b.cursor)), b.cursor);
        b.move_to(b.rope.line_to_char(1), false);
        let mut view = Projection::new(&mut b);
        preview.cards(&b, &mut view);
        assert_eq!(view.display_line(4), 4);
        assert!(view.line_text(&b, 0).starts_with(r"\documentclass"));
    }
}
