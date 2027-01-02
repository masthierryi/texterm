//! Measures and draws the blocks of Fast Mode in the middle of the text.
//!
//! The idea: a card takes exactly the lines of the code it draws, and disappears when the
//! cursor enters them; that is why seeing and editing are the same screen. Only what is
//! in sight is measured, and a drawing is valid until the block, the width or the theme
//! changes.
//!
//! In: the blocks and the projection of the lines. Out: cards with height and shapes.

pub(super) mod rich;
use super::parser::{ColumnPart, LabelKind, LabelTarget, Metadata};
use super::{
    math::{Formula, MathCache},
    parser::{
        ColAlign, Cut, InlineSpan, Kind, Parser, TabularRow, equation_rows, inline, is_numbered,
    },
};
use crate::{
    editor::{
        buffer::DocumentBuffer,
        folding::{Gap, Projection},
        heights::CoveredLines,
        highlight,
        syntax::Syntax,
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
    sync::{Arc, LazyLock, mpsc},
};

/// How much larger than the text a formula is. The letters of STIX are 0.47 high and the ones
/// of the editor 0.55, and thinner: at 1.17 both have the same height and the formula still
/// looks smaller. With letters of 14 points these are 18 and 19.5.
const INLINE: f32 = 1.3;
const DISPLAY: f32 = 1.4;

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
    is_page: bool,
    root: Option<PathBuf>,
    parent: Option<PathBuf>,
}
#[derive(Default)]
pub struct Preview {
    parser: Parser,
    bibliography: HashMap<Vec<String>, Vec<String>>,
    projection: Option<PreviewProjection>,
    math: MathCache,
    images: HashMap<String, Option<Picture>>,
    dimensions: Option<DrawingKey>,
    drawings: HashMap<usize, CachedDrawing>,
}
type CachedDrawing = (Arc<Kind>, Arc<Metadata>, Arc<Drawing>);
struct PreviewProjection {
    shared: Option<(usize, Arc<str>)>,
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
    /// The letter of the code, which on the sheet is not the one of the text.
    pub mono: FontId,
    pub strings: &'a Strings,
    pub root: Option<&'a Path>,
    pub parent: Option<PathBuf>,
    pub wrap: bool,
    /// On sheets, with the page breaks between them.
    pub is_page: bool,
    pub comment_opacity: f32,
    pub project_revision: u64,
    pub files: &'a [PathBuf],
}
impl Preview {
    /// Reads all blocks of a fixed example for a read-only preview.
    pub fn examples(&mut self, text: &str) -> Vec<Card> {
        self.parser.is_reading = true;
        self.parser
            .parse(&ropey::Rope::from_str(text))
            .iter()
            .map(|b| Card {
                start: b.start_line,
                end: b.end_line,
                height: 0.,
                kind: b.kind.clone(),
                meta: b.meta.clone(),
                drawing: None,
            })
            .collect()
    }
    /// Only to read: no line shows its code for being under the cursor, and a paragraph
    /// is a single text.
    pub fn only_read(&mut self) {
        self.parser.is_reading = true;
    }
    pub(super) fn snippet(&mut self, text: &str) -> Option<Card> {
        let b = self.parser.parse(&ropey::Rope::from_str(text)).first()?;
        Some(Card {
            start: b.start_line,
            end: b.end_line,
            height: 0.,
            kind: b.kind.clone(),
            meta: b.meta.clone(),
            drawing: None,
        })
    }
    pub fn project_cards(
        &mut self,
        b: &DocumentBuffer,
        view: &mut Projection,
        root: Option<&Path>,
        revision: u64,
    ) -> Arc<[Card]> {
        if self.parser.set_document(b.path.as_deref(), root, revision) {
            self.projection = None;
        }
        self.cards(b, view)
    }
    pub fn cards(&mut self, b: &DocumentBuffer, view: &mut Projection) -> Arc<[Card]> {
        if !b.format().has_fast_mode() {
            return Arc::default();
        }
        if self.parser.set_format(b.format()) {
            self.projection = None;
        }
        view.preview = true;
        let selection = b.selected();
        let first = b.rope().char_to_line(selection.start);
        let last = b.rope().char_to_line(selection.end);
        let (first, last) = match self.parser.is_reading {
            true => (usize::MAX, usize::MAX),
            false => (first, last),
        };
        if let Some(cache) = &self.projection
            && b.same_revision(&cache.source)
            && cache.selected_lines == (first, last)
            && cache
                .shared
                .as_ref()
                .is_none_or(|(cursor, _)| *cursor == b.cursor)
            && cache.folds == view.gaps
        {
            view.inline_item = cache.shared.as_ref().map(|(_, text)| (first, text.clone()));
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
        for block in self.parser.parse(b.rope()) {
            if changed && let Kind::FigureBlock { images, .. } = &*block.kind {
                paths.extend(images.iter().map(|image| image.path.as_str()));
            }
            let start = block.start_line;
            let end = block.end_line;
            if view.overlaps_fold(start, end) {
                continue;
            }
            if start <= last && end >= first {
                // The projection reserves whole lines of the code. The marks and the
                // indentation come from the complete list when only the lines of the
                // chosen item are opened.
                if let Kind::ListBlock { ordered, items } = &*block.kind {
                    let same_line = &items[items.partition_point(|item| start + item.line < first)
                        ..items.partition_point(|item| start + item.line <= first)];
                    let shared = if same_line.len() > 1 && first == last {
                        let origin = b.rope().line_to_char(first);
                        let line = b.rope().slice(origin..b.line_end(first)).to_string();
                        super::parser::shared_list_row(&line, b.cursor - origin, same_line).map(
                            |(index, text)| {
                                view.inline_item = Some((first, text.into()));
                                (
                                    first,
                                    start + same_line[index].item_end.unwrap_or(first - start),
                                )
                            },
                        )
                    } else {
                        None
                    };
                    let (raw_start, raw_end) = shared
                        .or_else(|| {
                            items.iter().rev().find_map(|item| {
                                let end = start + item.item_end?;
                                (start + item.line <= first && first <= end)
                                    .then_some((start + item.line, end.max(last)))
                            })
                        })
                        .unwrap_or((first, last));
                    let mut row = start;
                    let mut remaining = items.as_slice();
                    while row <= end {
                        // An item of several lines may end on the same physical line as
                        // the next mark. The connected group is consumed whole before
                        // moving on, and no item falls on an empty line further ahead.
                        let mut through = row;
                        let mut count = 0;
                        for item in remaining {
                            if start + item.line > through {
                                break;
                            }
                            through = through.max(start + item.last).min(end);
                            count += 1;
                        }
                        let (here, rest) = remaining.split_at(count);
                        remaining = rest;
                        if through < raw_start || row > raw_end {
                            let mut group = here.to_vec();
                            for item in &mut group {
                                item.line = start + item.line - row;
                            }
                            cards.push(Card {
                                start: row,
                                end: through,
                                height: 0.,
                                kind: Arc::new(Kind::ListBlock {
                                    ordered: *ordered,
                                    items: group,
                                }),
                                meta: block.meta.clone(),
                                drawing: None,
                            });
                        }
                        row = through + 1;
                    }
                }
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
            shared: view
                .inline_item
                .as_ref()
                .map(|(_, text)| (b.cursor, text.clone())),
            source: b.rope().clone(),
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
            is_page: style.is_page,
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
        let mut arrived = false;
        for picture in self.images.values_mut() {
            arrived |= picture.as_mut().is_some_and(|p| p.receive(ui.ctx()));
        }
        if arrived {
            for picture in self.images.values_mut() {
                // A faulty file appears as a missing one.
                picture.take_if(|p| p.loading.is_none() && p.texture.is_none());
            }
            self.drawings.clear();
        }
        let mut builder = Builder {
            is_reading: self.parser.is_reading,
            alignment: None,
            ui,
            style,
            base,
            ppp,
            math: &mut self.math,
            images: &mut self.images,
            labels: &self.parser.labels,
            note: 1,
            next_equation: 1,
            bibliography: &mut self.bibliography,
        };
        // Keeps only what is in sight. The formulas, which are expensive, have their own
        // cache.
        let mut visible = HashMap::new();
        for card in cards {
            let id = card.start;
            builder.alignment = card.meta.alignment;
            builder.note = card.meta.first_note;
            builder.next_equation = card.meta.first_equation;
            let (_, _, drawing) = visible.entry(id).or_insert_with(|| {
                self.drawings
                    .remove(&id)
                    .filter(|(old, meta, _)| Arc::ptr_eq(old, &card.kind) && meta == &card.meta)
                    .unwrap_or_else(|| {
                        (
                            card.kind.clone(),
                            card.meta.clone(),
                            Arc::new(builder.block(
                                &card.kind,
                                width,
                                &card.meta,
                                (card.end + 1 - card.start) as f32 * base,
                            )),
                        )
                    })
            });
            card.height = if drawing.size.y <= base && !style.is_page {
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
    pub fn covered_lines(&self) -> CoveredLines {
        CoveredLines {
            start: self.start,
            end: self.end,
            width: self.width(),
            height: self.height,
        }
    }
    pub fn outline_targets(&self) -> impl Iterator<Item = usize> + '_ {
        self.drawing
            .iter()
            .filter(|_| matches!(&*self.kind, Kind::Outline(_)))
            .flat_map(|d| d.links.iter().map(|(_, line)| *line))
    }
    pub fn source_target(&self, y: f32, height: f32) -> Option<usize> {
        let drawing = self.drawing.as_ref()?;
        let y = y - (height - drawing.size.y).max(0.) * 0.5;
        drawing
            .links
            .iter()
            .find_map(|(range, line)| range.contains(&y).then_some(self.start + line))
    }
    /// Whether a sheet ends here and another starts.
    pub fn ends_page(&self) -> bool {
        matches!(&*self.kind, Kind::Divider(Cut::Page))
    }
    pub fn width(&self) -> f32 {
        self.drawing.as_ref().map_or(0., |d| d.size.x)
    }
    fn has_subfigures(&self) -> bool {
        matches!(&*self.kind, Kind::FigureBlock { images, .. } if images.iter().any(|item| item.sub))
    }
    pub fn bounded(&self) -> bool {
        matches!(
            &*self.kind,
            Kind::ListingBlock { .. } | Kind::TikzPlaceholder { .. }
        )
    }
    // Resolves the click against the text as it was laid out, with wrapped lines and
    // centered captions. The map is only made when the pointer needs it.
    pub fn accent_target(&self, b: &DocumentBuffer, point: Vec2, height: f32) -> Option<usize> {
        let drawing = self.drawing.as_ref()?;
        if !matches!(
            &*self.kind,
            Kind::Section { .. }
                | Kind::TextParagraph { .. }
                | Kind::ListBlock { .. }
                | Kind::FigureBlock { .. }
                | Kind::TikzPlaceholder { .. }
                | Kind::ListingBlock { .. }
                | Kind::TableBlock { .. }
                | Kind::Algorithm { .. }
        ) {
            return None;
        }
        let start = b.rope().line_to_char(self.start);
        let source = b.rope().slice(start..b.line_end(self.end)).to_string();
        if !source.contains('\\') {
            return None;
        }
        let (glyphs, spans): (Vec<_>, Vec<_>) = super::parser::projected_chars(&source).unzip();
        if !spans.iter().any(|span| span.len() > 1) {
            return None;
        }
        let point = point - vec2(0., (height - drawing.size.y).max(0.) * 0.5);
        let mut from = 0;
        for (offset, part) in &drawing.parts {
            let Part::Shape(Shape::Text(run)) = part else {
                continue;
            };
            // Synthetic bold draws a second copy one pixel to the right.
            if run.pos != Pos2::ZERO {
                continue;
            }
            let text: Vec<_> = run.galley.text().trim_end().chars().collect();
            if text.is_empty() {
                continue;
            }
            let Some(index) = glyphs[from..].windows(text.len()).position(|w| w == text) else {
                continue;
            };
            let begin = from + index;
            from = begin + text.len();
            let local = point - *offset;
            if Rect::from_min_size(Pos2::ZERO, run.galley.size()).contains(local.to_pos2()) {
                let col = usize::from(run.galley.cursor_from_pos(local).index);
                return Some(
                    start
                        + if col >= text.len() {
                            spans[from - 1].end
                        } else {
                            spans[begin + col].start
                        },
                );
            }
        }
        None
    }
    fn surface_alpha(&self, c: &crate::config::Config) -> f32 {
        if c.fast_blocks_inherit
            && matches!(
                &*self.kind,
                Kind::ListingBlock { .. } | Kind::FigureBlock { .. } | Kind::TikzPlaceholder { .. }
            )
        {
            c.window_opacity.min(0.5)
        } else {
            c.block_alpha()
        }
    }
    pub fn paint(&self, ui: &Ui, rect: Rect, c: &crate::config::Config) {
        let Some(drawing) = &self.drawing else {
            return;
        };
        let ppp = ui.ctx().pixels_per_point();
        let rect = if self.bounded() {
            Rect::from_min_max(
                (rect.min * ppp).round() / ppp,
                (rect.max * ppp).round() / ppp,
            )
        } else {
            rect
        };
        let clip = ui.clip_rect().intersect(rect);
        if !clip.is_positive() {
            return;
        }
        let painter = ui.painter().with_clip_rect(clip);
        // The map of heights may reserve more lines than the images need.
        if self.has_subfigures() {
            painter.rect_stroke(
                rect,
                crate::ui::styles::active(c).button_radius(c),
                (1. / ppp, crate::theme::palette(c).border),
                egui::StrokeKind::Inside,
            );
        }
        let radius = if self.bounded() {
            crate::ui::styles::active(c).button_radius(c)
        } else {
            3
        };
        let origin = rect.min.to_vec2() + vec2(0., (rect.height() - drawing.size.y).max(0.) * 0.5);
        for (offset, part) in &drawing.parts {
            let delta = ((origin + *offset) * ppp).round() / ppp;
            match part {
                Part::Surface(rect, fill) => {
                    let rect = rect.translate(delta);
                    painter.rect_filled(
                        rect,
                        radius,
                        fill.to_opaque().gamma_multiply(self.surface_alpha(c)),
                    );
                    painter.add(crate::ui::styles::backdrop::grain(ui.ctx(), rect, c));
                }
                Part::Shape(shape) => {
                    if clip.intersects(shape.visual_bounding_rect().translate(delta)) {
                        let mut shape = shape.clone();
                        if self.bounded()
                            && let Shape::Rect(r) = &mut shape
                            && r.stroke.width > 0.
                        {
                            r.corner_radius = radius.into();
                        }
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
    Surface(Rect, C),
    Tip(Vec2, String),
    Shape(Shape),
    Math(Arc<Formula>, f32),
}
#[derive(Default)]
struct Drawing {
    size: Vec2,
    parts: Vec<(Vec2, Part)>,
    links: Vec<(std::ops::Range<f32>, usize)>,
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
    fn bounded_frame(mut self, width: f32, pad: f32, p: Palette, stroke: f32) -> Self {
        // A single letter that is too large cannot push the frame out of the window.
        self.size.x = self.size.x.min((width - 2. * pad).max(0.));
        self.frame(width, pad, p, stroke)
    }
    fn frame(self, width: f32, pad: f32, p: Palette, stroke: f32) -> Self {
        let mut out = Self::default();
        out.place(self, pad, pad);
        out.size = vec2(width.max(out.size.x + pad), out.size.y + pad);
        let rect = Rect::from_min_size(Pos2::ZERO, out.size);
        out.parts
            .insert(0, (Vec2::ZERO, Part::Surface(rect, p.surface)));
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
    is_reading: bool,
    alignment: Option<bool>,
    ui: &'a Ui,
    style: &'a Style<'a>,
    base: f32,
    ppp: f32,
    labels: &'a HashMap<String, LabelTarget>,
    note: usize,
    next_equation: usize,
    bibliography: &'a mut HashMap<Vec<String>, Vec<String>>,
    math: &'a mut MathCache,
    images: &'a mut HashMap<String, Option<Picture>>,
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
        // The synthetic weight keeps the measures of the family chosen for the editor.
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
            math_fallback(raw, &self.style.mono, self.style.palette),
            false,
        );
        if raw.split('\\').skip(1).any(|tail| {
            let command = tail
                .split(|c: char| !c.is_ascii_alphabetic())
                .next()
                .unwrap_or("");
            matches!(command, "k" | "numexpr" | "foreach")
        }) {
            return run;
        }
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
            self.style.font.size * if display { DISPLAY } else { INLINE },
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
                links: vec![],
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
                InlineSpan::Text(text) | InlineSpan::Source(text) => text,
                InlineSpan::Comment(text) => {
                    f.color = p.comment.gamma_multiply(self.style.comment_opacity);
                    text
                }
                InlineSpan::Styled(cmd, children) => {
                    match cmd.as_str() {
                        "fbox" => {
                            let drawing = self
                                .flow(children, (width - 8.).max(1.), f.color, bold, heading)
                                .frame(0., 4., p, 1. / self.ppp);
                            out.push(Run {
                                baseline: self.base * 0.8 + 4.,
                                drawing,
                                math: true,
                            });
                            continue;
                        }
                        "spacing" => f.color = p.comment.gamma_multiply(self.style.comment_opacity),
                        "textbf" | "text" | "mbox" | "hbox" | "textsc" | "textsf" | "textrm"
                        | "textup" | "textmd" | "textnormal" => {}
                        "textit" | "emph" | "textsl" => f.italics = true,
                        "sout" | "st" => f.strikethrough = Stroke::new(1. / self.ppp, f.color),
                        "hl" => f.background = p.selection,
                        "textsuperscript" | "textsubscript" => {
                            let raise = if cmd == "textsuperscript" { 0.35 } else { -0.2 };
                            let raise = raise * f.font_id.size;
                            f.font_id.size *= 0.7;
                            let mut small = vec![];
                            self.runs(children, &f, bold, heading, width, &mut small);
                            out.extend(small.into_iter().map(|mut run| {
                                run.baseline += raise;
                                run
                            }));
                            continue;
                        }
                        "texttt" => f.background = p.surface,
                        "underline" | "uline" => f.underline = Stroke::new(1. / self.ppp, f.color),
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
                // Who gives a line of its own to the displayed formula is `body`.
                InlineSpan::RawMath(raw) | InlineSpan::Display(_, raw) => {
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
                if matches!(span, InlineSpan::Source(_)) {
                    job = highlight::layout(chunk, Syntax::Latex, &f.font_id, p);
                } else {
                    job.append(chunk, 0., f.clone());
                }
                let run = self.text(job, bold);
                if run.drawing.size.x <= width {
                    out.push(run);
                } else {
                    // A path or a long word without a break cannot cover the neighbor
                    // cell.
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
        self.flow_in(self.style.font.clone(), spans, width, color, bold, heading)
    }
    fn flow_in(
        &mut self,
        font: FontId,
        spans: &[InlineSpan],
        width: f32,
        color: C,
        bold: bool,
        heading: bool,
    ) -> Drawing {
        let mut runs = vec![];
        self.runs(
            spans,
            &TextFormat::simple(font, color),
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
        // A common baseline gives fractions and subscripts the space they actually take.
        // In the titles, common text stays on its own line.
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

    /// Running text, with the displayed formulas on lines of their own.
    fn body(&mut self, spans: &[InlineSpan], width: f32) -> Drawing {
        let ink = self.style.palette.fg;
        let is_display = |span: &InlineSpan| matches!(span, InlineSpan::Display(..));
        if !spans.iter().any(is_display) {
            return self.flow(spans, width, ink, false, false);
        }
        let mut d = Drawing::default();
        for part in spans.chunk_by(|a, b| !is_display(a) && !is_display(b)) {
            let drawing = if let [InlineSpan::Display(env, source)] = part {
                let next = &mut self.next_equation;
                let rows = equation_rows(source, env, is_numbered(env), next, &mut HashMap::new());
                self.equations(env, width, &rows).unwrap_or_else(|| {
                    let mut job = math_fallback(source, &self.style.mono, self.style.palette);
                    job.wrap.max_width = width;
                    self.text(job, false).drawing
                })
            } else {
                self.flow(part, width, ink, false, false)
            };
            let gap = if d.size.y > 0. { self.base * 0.25 } else { 0. };
            d.place(drawing, 0., d.size.y + gap);
        }
        d
    }
    fn badge(&self, d: &mut Drawing, label: &str, inner: f32) -> f32 {
        let p = self.style.palette;
        let mut job = LayoutJob::default();
        job.append(
            label,
            0.,
            TextFormat::simple(self.style.font.clone(), p.accent),
        );
        job.wrap.max_width = (inner - 12.).max(1.);
        let text = self.text(job, false).drawing;
        let mut badge = Drawing {
            size: text.size + vec2(12., 2.),
            ..Default::default()
        };
        badge.shape(Shape::rect_filled(
            Rect::from_min_size(Pos2::ZERO, badge.size),
            8.,
            p.selection,
        ));
        badge.place(text, 6., 1.);
        let width = badge.size.x;
        let x = (inner - width).max(0.);
        d.place(badge, x, 0.);
        width
    }
    fn block(&mut self, kind: &Kind, width: f32, meta: &Metadata, span: f32) -> Drawing {
        let p = self.style.palette;
        let s = self.style.strings;
        let px = 1. / self.ppp;
        let mut d = Drawing::default();
        let pad = (8. + px).min(width * 0.5);
        let inner = (width - 2. * pad).max(1.);
        match kind {
            // Paper does not say what it leaves out.
            Kind::PreambleHidden { .. } if self.is_reading => d.size = vec2(1., px),
            Kind::PreambleHidden { line_count } => {
                let text = s.preamble_card.replace("{count}", &line_count.to_string());
                d.parts.push((
                    Vec2::ZERO,
                    Part::Surface(
                        Rect::from_min_size(Pos2::ZERO, vec2(width, self.base)),
                        p.surface,
                    ),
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
            // On the sheet, a title is known by its size.
            Kind::Section { level, title, .. } if self.style.is_page => {
                let grown = [1.7, 1.7, 1.4, 1.2, 1.][usize::from(*level).min(4)];
                let mut font = self.style.font.clone();
                font.size = (font.size * grown).round();
                d.place(self.flow_in(font, title, width, p.fg, true, false), 0., 0.);
                d.size.y += self.base * 0.3;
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
            Kind::TextParagraph { spans }
                if self.style.is_page && matches!(spans.as_slice(), [InlineSpan::Marker]) =>
            {
                d.size = vec2(1., px);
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
                if !meta.rows.is_empty()
                    && let Some(drawing) = self.equations(env_name, width, &meta.rows)
                {
                    return drawing;
                }
                let raw = if meta.equation_source.is_empty() {
                    latex
                } else {
                    &meta.equation_source
                };
                let mut job = math_fallback(raw, &self.style.mono, p);
                if self.style.wrap {
                    job.wrap.max_width = width;
                }
                return self.text(job, false).drawing;
            }
            Kind::Outline(entries) => {
                for (_, level, title) in entries {
                    let x = f32::from(level.saturating_sub(2)) * self.base;
                    let y = d.size.y;
                    let text = self.flow(title, (width - x).max(1.), p.fg, *level == 2, false);
                    d.place(text, x, y);
                    d.size.y = d.size.y.max(y + self.base);
                }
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
                    let indent = item.depth as f32 * self.base;
                    let x = mark.size.x + 16. + indent;
                    let body = self.body(&item.body, (width - x).max(1.));
                    let y = d.size.y;
                    d.place(mark, 8. + indent, y);
                    d.place(body, x, y);
                    d.links.push((y..d.size.y, item.line));
                }
            }
            Kind::TikzPlaceholder { caption } => {
                // In a short environment, reduces the slack before growing to fit a
                // wrapped caption or a large letter.
                let pad = pad.min(((span - 3. * self.base - 4.) * 0.5).max(px));
                let inner = (width - 2. * pad).max(1.);
                let badge_width = self.badge(&mut d, "TikZ", inner);
                let label = caption
                    .as_deref()
                    .map(|text| self.body(&inline(text), inner));
                let height = (span - 2. * pad).max(label.as_ref().map_or(d.size.y, |l| {
                    if l.size.x + 2. * badge_width < inner {
                        d.size.y.max(l.size.y)
                    } else {
                        2. * d.size.y + l.size.y
                    }
                }));
                if let Some(label) = label {
                    d.size.y = (height - label.size.y) * 0.5;
                    d.centered(label, inner);
                }
                d.size.y = height;
                return d.bounded_frame(width, pad, p, px);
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
                    self.badge(&mut d, language, inner);
                }
                let digits = code.lines().count().to_string().len().max(2);
                let indent = self.plain(&"0".repeat(digits), p.muted, false).size.x + 12.;
                for (i, line) in code.lines().enumerate() {
                    let y = d.size.y;
                    let n = self.plain(&(i + 1).to_string(), p.comment, false);
                    let x = (indent - n.size.x - 12.).max(0.);
                    d.place(n, x, y);
                    let mut job = code_job(line, self.style);
                    // A listing is a card with a limit even when the text does not wrap.
                    job.wrap.max_width = (inner - indent).max(1.);
                    job.wrap.break_anywhere = true;
                    d.place(self.text(job, false).drawing, indent, y);
                }
                if let Some(label) = caption {
                    d.aligned(self.body(&inline(label), inner), inner, self.left(4));
                }
                return d.bounded_frame(width, pad, p, px);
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
                        let image = self.images.entry(item.path.clone()).or_insert_with(|| {
                            Picture::open(self.ui.ctx(), self.style, &item.path)
                        });
                        if let Some(image) = image {
                            let size = image.size;
                            let size = size * (available / size.x).min(220. / size.y);
                            let slot = Rect::from_min_size(Pos2::ZERO, vec2(available, size.y));
                            cell.parts
                                .push((Vec2::ZERO, Part::Surface(slot, p.surface)));
                            if let Some(texture) = &image.texture {
                                cell.shape(Shape::image(
                                    texture.id(),
                                    Rect::from_min_size(pos2((available - size.x) * 0.5, 0.), size),
                                    Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                                    C::WHITE,
                                ));
                            }
                            cell.size = vec2(available, size.y);
                            cell.shape(Shape::rect_stroke(
                                slot,
                                3.,
                                (px, p.border),
                                egui::StrokeKind::Inside,
                            ));
                        } else {
                            let label = s.missing_picture.replace("{path}", &item.path);
                            let mut job = LayoutJob::default();
                            job.append(
                                &label,
                                0.,
                                TextFormat::simple(self.style.font.clone(), p.comment),
                            );
                            job.wrap.max_width = (available - 12.).max(1.);
                            job.wrap.max_rows = 3;
                            let text = self.text(job, false).drawing;
                            let h = (self.base * 4.).max(text.size.y + 12.);
                            let rect = Rect::from_min_size(Pos2::ZERO, vec2(available, h));
                            cell.parts
                                .push((Vec2::ZERO, Part::Surface(rect, p.surface)));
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
    let mut job = highlight::layout(raw, Syntax::Latex, font, palette);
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
        font_id: style.mono.clone(),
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
/// A figure. The size is known at once; the pixels are decoded off the screen.
struct Picture {
    size: Vec2,
    name: String,
    loading: Option<mpsc::Receiver<egui::ColorImage>>,
    texture: Option<egui::TextureHandle>,
}

impl Picture {
    fn open(ctx: &egui::Context, style: &Style, file: &str) -> Option<Self> {
        let (path, (width, height)) = find_image(style, file)?;
        let name = path.to_string_lossy().into_owned();
        let (send, loading) = mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            if let Ok(image) = image::open(&path) {
                let pixels = image.thumbnail(1200, 900).to_rgba8();
                let size = [pixels.width() as usize, pixels.height() as usize];
                let _ = send.send(egui::ColorImage::from_rgba_unmultiplied(size, &pixels));
            }
            drop(send);
            ctx.request_repaint();
        });
        Some(Self {
            size: vec2(width as f32, height as f32),
            name,
            loading: Some(loading),
            texture: None,
        })
    }

    /// Receives the decoded pixels. Gives back whether the decoding ended.
    fn receive(&mut self, ctx: &egui::Context) -> bool {
        match self.loading.as_ref().map(mpsc::Receiver::try_recv) {
            Some(Ok(image)) => {
                let options = egui::TextureOptions::LINEAR;
                self.texture = Some(ctx.load_texture(&self.name, image, options));
            }
            Some(Err(mpsc::TryRecvError::Disconnected)) => {}
            Some(Err(mpsc::TryRecvError::Empty)) | None => return false,
        }
        self.loading = None;
        true
    }
}

fn find_image(style: &Style, file: &str) -> Option<(PathBuf, (u32, u32))> {
    let relative = Path::new(file);
    if relative.is_absolute() || file.starts_with(['\\', '/']) || file.contains(':') {
        return None;
    }
    let extensions: &[&str] = if relative.extension().is_some() {
        &[""]
    } else {
        &["", "png", "jpg", "jpeg"]
    };
    [style.root, style.parent.as_deref()]
        .into_iter()
        .flatten()
        .flat_map(|base| {
            extensions.iter().map(move |extension| {
                let path = base.join(relative);
                match *extension {
                    "" => path,
                    _ => path.with_extension(extension),
                }
            })
        })
        .find_map(|path| image::image_dimensions(&path).ok().map(|size| (path, size)))
}

#[cfg(test)]
use crate::editor::buffer::BufferKind;
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown_has_cards_and_typst_has_none() {
        let text = "# Ação 🙂\n\n- um\n- dois\n\n$$\nx\n$$\nfim";
        let mut preview = Preview::default();
        let mut cards = |name: &str| -> Vec<(usize, usize)> {
            let path = Some(PathBuf::from(name));
            let mut b = DocumentBuffer::new(path, BufferKind::Document, text);
            b.move_to(b.len(), false);
            let mut view = Projection::new(&mut b);
            let cards = preview.cards(&b, &mut view);
            cards.iter().map(|card| (card.start, card.end)).collect()
        };
        assert_eq!(cards("a.md"), [(0, 0), (2, 3), (5, 7)]);
        assert_eq!(cards("a.typ"), []);
        // The same text in LaTeX has other blocks.
        assert_eq!(cards("a.tex"), [(0, 0), (2, 2), (3, 3), (5, 7)]);
        assert_eq!(cards("a.md"), [(0, 0), (2, 3), (5, 7)]);
    }

    #[test]
    fn fast_sync_unfolds_and_roundtrips_accent_boundaries() {
        use crate::line_endings::normalize_source_lf;
        let raw = "\u{feff}ç ã é 🙂\r\n\\section{Start}\r\nantes \\c{c}\\~ao depois\r\n\r\nend";
        let mut b = DocumentBuffer::new(None, BufferKind::Document, raw);
        let (lf, map) = normalize_source_lf(raw);
        let word = r"\c{c}\~ao";
        let word_start = lf[..lf.find(word).unwrap()].chars().count();
        let span = map.to_editor_char_offset(word_start).unwrap()
            ..map
                .to_editor_char_offset(word_start + word.chars().count())
                .unwrap();
        b.seed_shared_text("accent-review").unwrap();
        b.create_review(span.clone(), "check accent").unwrap();
        let anchored = b.reviews().pop().unwrap().span.unwrap();
        assert_eq!(anchored, span);
        b.collapsed.insert(1);
        let folded = Projection::new(&mut b);
        assert_eq!(
            folded.display_line(b.rope().char_to_line(anchored.start)),
            1
        );
        crate::compiler::synctex::apply_jump(&mut b, span.clone(), true);
        let mut view = Projection::new(&mut b);
        Preview::default().project_cards(&b, &mut view, None, 0);
        let selected = b.rope().slice(b.selected()).to_string();
        assert_eq!(selected, r"\c{c}\~ao");
        let glyphs = super::super::parser::projected_chars(&selected).collect::<Vec<_>>();
        assert_eq!(glyphs.iter().map(|p| p.0).collect::<String>(), "ção");
        for (_, range) in glyphs {
            for i in [range.start, range.end] {
                let pos = span.start + i;
                assert_eq!(view.source(view.visible(pos)), pos);
                assert_eq!(map.from_editor_char_offset(pos), Some(word_start + i));
            }
        }
    }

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
            mono: FontId::monospace(14.),
            strings: &strings,
            root: None,
            parent: None,
            wrap: false,
            is_page: false,
        };
        ctx.run_ui(Default::default(), |ui| {
            let mut builder = Builder {
                is_reading: false,
                alignment: None, ui, style: &style, base: 16., ppp: 2.,
                math: &mut MathCache::default(), images: &mut HashMap::new(),
                labels: &HashMap::new(), note: 1, next_equation: 1, bibliography: &mut HashMap::new(),
            };
let literal=r"\vspace{99em}";
let loose=builder.body(&super::super::parser::inline(literal),300.);
assert!(loose.size.y<32.);
assert!(loose.parts.iter().any(|(_,part)|matches!(part,Part::Shape(Shape::Text(t)) if t.galley.text()==literal && t.galley.job.sections[0].format.color==style.palette.comment.gamma_multiply(style.comment_opacity))));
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
            for raw in [r"$\k$",r"$\numexpr 2$",r"$\foreach \x in {1,2}$"] {
                let fallback = builder.fallback(raw);
                assert!(!fallback.drawing.parts.iter().any(|(_,part)|matches!(part, Part::Shape(Shape::Path(_)))));
            }
        }).textures_delta.clear();
    }

    #[test]
    fn overlapping_list_rows_never_invert_height_ranges() {
        let mut preview = Preview::default();
        for text in [
            "",
            "x",
            "\\",
            "\\item",
            "\\begin{itemize}\n\\item\n",
            "\\begin{itemize}\r\n\\item ç ã é 🙂\r\ncontinued \\item two\r\n\\end{itemize}",
        ] {
            let mut b = DocumentBuffer::new(None, BufferKind::Document, text);
            // With line 0 active, the old loop emitted 1..=2 and then 3..=2.
            for pos in 0..=b.len() {
                b.move_to(pos, false);
                let mut view = Projection::new(&mut b);
                let cards = preview.cards(&b, &mut view);
                let mut map = crate::editor::heights::HeightMap::new(b.rope().len_lines(), 18.);
                assert!(cards.windows(2).all(|w| w[0].end < w[1].start));
                for c in cards.iter() {
                    let start = view.display_line(c.start);
                    let end = view.display_line(c.end);
                    map.set(end, map.block_line(end, start, end, 54., false));
                    assert!(start <= end);
                    assert!(!(c.start..=c.end).contains(&b.line()));
                }
                map.commit();
                assert!((0..b.rope().len_lines()).all(|line| map.top(line + 1) > map.top(line)));
            }
        }
    }

    #[test]
    fn same_row_items_switch_at_unicode_character_boundaries() {
        let text = "\\begin{enumerate}\r\n\\item ç ã é 🙂 \\item two\r\n\\end{enumerate}";
        let mut b = DocumentBuffer::new(None, BufferKind::Document, text);
        let mut preview = Preview::default();
        for (pos, visible) in [
            (b.rope().line_to_char(1) + 6, r"\item ç"),
            (b.line_end(1), r"\item two"),
        ] {
            b.move_to(pos, false);
            let mut view = Projection::new(&mut b);
            preview.cards(&b, &mut view);
            let row = view.line_text(&b, 1);
            assert!(row.contains(visible));
            assert_eq!(row.matches(r"\item").count(), 1);
            assert_eq!(row.chars().count() + 1, b.rope().line(1).len_chars());
            assert_eq!(view.source(view.visible(pos)), pos);
        }
    }

    #[test]
    fn active_child_keeps_parent_and_siblings_rendered() {
        let text = r"\begin{itemize}
\item ç ã é 🙂
\begin{enumerate}
\item one
continued
\item two
\end{enumerate}
after child
\item three
\end{itemize}"
            .replace('\n', "\r\n");
        let mut b = DocumentBuffer::new(None, BufferKind::Document, &text);
        b.move_to(b.rope().line_to_char(4), false);
        let mut projection = Projection::new(&mut b);
        let cards = Preview::default().cards(&b, &mut projection);
        for line in [1, 5, 7, 8] {
            assert!(cards.iter().any(|c| c.start == line
                && matches!(&*c.kind,Kind::ListBlock{items,..} if items.len()==1)));
        }
        assert!(!cards.iter().any(|c| c.start <= 4 && c.end >= 3));
        assert_eq!(projection.line_text(&b, 3), "\\item one\r");
        assert_eq!(projection.source(projection.visible(b.cursor)), b.cursor);
        assert!(cards.windows(2).all(|w| w[0].end < w[1].start));
        b.move_to(b.rope().line_to_char(7), false);
        let mut projection = Projection::new(&mut b);
        let cards = Preview::default().cards(&b, &mut projection);
        assert!(!cards.iter().any(|c| (1..=7).contains(&c.start)));
        assert!(cards.iter().any(|c| c.start == 8));
    }

    #[test]
    fn listing_picture_and_tikz_inherit_at_most_half_opacity() {
        for source in [
            r"\begin{lstlisting}x\end{lstlisting}",
            r"\includegraphics{missing.png}",
            r"\begin{tikzpicture}\end{tikzpicture}",
        ] {
            let card = Preview::default().snippet(source).unwrap();
            let mut config = crate::config::Config::default();
            assert_eq!(card.surface_alpha(&config), 0.5);
            config.window_opacity = 0.35;
            assert_eq!(card.surface_alpha(&config), 0.35);
            config.fast_blocks_inherit = false;
            config.fast_blocks_opacity = 0.8;
            assert_eq!(card.surface_alpha(&config), 0.8);
        }
    }

    #[test]
    fn measured_equations_listings_tikz_and_outline() {
        let mut b = DocumentBuffer::new(
            None,
            BufferKind::Document,
            include_str!("../../../../tests/fixtures/preview_regressions.tex"),
        );
        let mut preview = Preview::default();
        let mut view = Projection::new(&mut b);
        let mut cards = preview.cards(&b, &mut view).to_vec();
        let strings = Strings::default();
        let style = Style {
            left: [false; 5],
            comment_opacity: 0.45,
            project_revision: 0,
            files: &[],
            palette: crate::theme::palette(&Default::default()),
            font: FontId::monospace(14.),
            mono: FontId::monospace(14.),
            strings: &strings,
            root: None,
            parent: None,
            wrap: false,
            is_page: false,
        };
        egui::Context::default().run_ui(Default::default(), |ui| {
            let width = 210.;
            preview.measure(ui, &mut cards, &style, width, 18.);
            let mut seen = [false; 5];
            for card in &cards {
                let drawing = card.drawing.as_ref().unwrap();
                let parts = &drawing.parts;
                let math = parts.iter().any(|(_, part)| matches!(part, Part::Math(..)));
                match &*card.kind {
                    Kind::DisplayMath { env_name, .. } if env_name == "align" => {
                        assert!(!math);
                        assert!(parts.iter().any(|(_, part)| matches!(part, Part::Shape(Shape::Text(t)) if t.galley.text() == card.meta.equation_source)));
                        seen[0] = true;
                    }
                    Kind::DisplayMath { .. } => {
                        assert!(math);
                        assert!(!parts.iter().any(|(_,part)| matches!(part, Part::Shape(Shape::Path(_)))));
                        seen[1] = true;
                    }
                    Kind::ListingBlock { .. } => {
                        assert!(card.width() <= width);
                        assert!(parts.iter().any(|(_,part)| matches!(part, Part::Shape(Shape::Rect(r)) if r.rect.right() <= width && r.stroke.width > 0.)));
                        seen[2] = true;
                    }
                    Kind::TikzPlaceholder { .. } => {
                        for label in ["TikZ", "Diagram"] {
                            assert!(parts.iter().any(|(_,part)| matches!(part, Part::Shape(Shape::Text(t)) if t.galley.text() == label)));
                        }
                        assert!(parts.iter().any(|(_,part)| matches!(part, Part::Surface(..))));
                        seen[3] = true;
                    }
                    Kind::Outline(entries) => {
                        assert!(!entries.is_empty() && !parts.is_empty());
                        assert!(card.outline_targets().next().is_none());
                        assert_eq!(card.source_target(1., card.height), None);
                        seen[4] = true;
                    }
                    _ => {}
                }
            }
            assert!(seen.into_iter().all(|v| v), "{seen:?}");
        }).textures_delta.clear();
    }

    #[test]
    fn projected_rows_match_the_gutter_at_fractional_scale() {
        let ctx = egui::Context::default();
        ctx.set_pixels_per_point(1.5);
        let mut b = DocumentBuffer::new(
            None,
            BufferKind::Document,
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
            mono: FontId::monospace(14.),
            strings: &strings,
            root: None,
            parent: None,
            wrap: false,
            is_page: false,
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
            let covered: Vec<_> = cards.iter().map(Card::covered_lines).collect();
            let galley = cache.layout(ui, &b, &view, 0..11, &style.font, &covered);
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
            b.move_to(b.rope().line_to_char(4), false);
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
        let mut b = DocumentBuffer::new(None, BufferKind::Document, &source);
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
            mono: FontId::monospace(14.),
            strings: &Strings::default(),
            root: None,
            parent: None,
            wrap: false,
            is_page: false,
        };
        ctx.run_ui(Default::default(),|ui|{
            preview.measure(ui,&mut cards,&style,780.,18.);
            let parts=|i:usize|&cards[i].drawing.as_ref().unwrap().parts;
            assert!(parts(0).iter().any(|(_,part)|matches!(part,Part::Math(..))));
            assert!(cards[1].has_subfigures());
            assert!(!cards[0].has_subfigures());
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
            BufferKind::Document,
            "edit\n\\begin{align}\na&=b\\\\ c&=d\\label{second}\\\\ e&=f\\\\g&=h\n\\end{align}\n\\bibliography{refs}\nnext",
        );
        let mut preview = Preview::default();
        let mut view = Projection::new(&mut b);
        let mut cards = preview.cards(&b, &mut view).to_vec();
        let style = Style {
            left: [false; 5],
            font: FontId::monospace(14.),
            mono: FontId::monospace(14.),
            palette: crate::theme::palette(&Default::default()),
            strings: &Strings::default(),
            root: Some(root.path()),
            parent: None,
            wrap: false,
            is_page: false,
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
            let covered: Vec<_> = cards.iter().map(Card::covered_lines).collect();
            let galley = cache.layout(ui, &b, &view, 0..6, &style.font, &covered);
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
            BufferKind::Document,
            "\\documentclass{book}\r\n\\usepackage{a}\r\n\\begin{document}\r\nα\r\nβ",
        );
        b.move_to(b.len(), false);
        let mut preview = Preview::default();
        let mut view = Projection::new(&mut b);
        preview.cards(&b, &mut view);
        assert_eq!(view.display_line(4), 3);
        assert_eq!(view.source_line(1), 2);
        assert_eq!(view.source(view.visible(b.cursor)), b.cursor);
        b.move_to(b.rope().line_to_char(1), false);
        let mut view = Projection::new(&mut b);
        preview.cards(&b, &mut view);
        assert_eq!(view.display_line(4), 4);
        assert!(view.line_text(&b, 0).starts_with(r"\documentclass"));
    }
}

#[test]
fn pictures_are_decoded_in_the_background() {
    let folder = tempfile::tempdir().unwrap();
    image::RgbaImage::new(4, 2)
        .save(folder.path().join("maçã.png"))
        .unwrap();
    let strings = Strings::default();
    let style = Style {
        left: [false; 5],
        comment_opacity: 0.45,
        project_revision: 0,
        files: &[],
        palette: crate::theme::palette(&Default::default()),
        font: FontId::monospace(14.),
        mono: FontId::monospace(14.),
        strings: &strings,
        root: Some(folder.path()),
        parent: None,
        wrap: false,
        is_page: false,
    };
    let ctx = egui::Context::default();
    assert!(Picture::open(&ctx, &style, "../maçã.png").is_none());
    let mut picture = Picture::open(&ctx, &style, "maçã").unwrap();
    assert_eq!(picture.size, vec2(4., 2.));
    while !picture.receive(&ctx) {
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    assert!(picture.texture.is_some());
}

#[test]
fn literal_folds_respect_comments_and_preserve_preview_rows() {
    let mut b = DocumentBuffer::new(
        None,
        BufferKind::Document,
        "a\n\\begin{tikzpicture}\n% \\end{tikzpicture}\n\\draw (0,0);\n\\end{tikzpicture}\n\\begin{lstlisting}\n% input\n\\end{lstlisting}\nlast",
    );
    assert_eq!(
        b.folds(),
        std::collections::BTreeMap::from([(1, 4), (5, 7)])
    );
    let mut view = Projection::new(&mut b);
    let mut preview = Preview::default();
    let cards = preview.cards(&b, &mut view);
    assert_eq!(cards[0].end, 4);
    for i in 0..9 {
        assert_eq!(view.source_line(i), i);
        assert_eq!(view.display_line(i), i);
    }
    b.move_to(b.rope().line_to_char(6), false);
    b.toggle_fold();
    assert_eq!(b.line(), 5);
    let mut view = Projection::new(&mut b);
    let cards = preview.cards(&b, &mut view);
    assert!(cards.iter().all(|card| card.start != 5));
    assert_eq!(view.source_line(6), 8);
    b.toggle_fold();
    assert!(b.collapsed.is_empty());
}
