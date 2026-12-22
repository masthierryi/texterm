//! Word-level search on a prepared SyncTeX / PDF pair. Preparation is independent
//! of the click. No PDFium handles or viewer state are needed during alignment.
use super::{
    Candidate, PrecisionLevel, SourceChar, SyncLayer, SyncResult, build_state,
    paths::{canonical_source, input_path},
    pdf_words::{self, ClickedPdfContext, PageWords, WordBox},
    projector::{ProjectedToken, TokenKind, project_band},
    remap::{Remap, Snapshot},
    synctex_parser::{Index, Kind, Node, Pair, Tree},
};
use crate::editor::buffer::{BufferKind, DocumentBuffer};
use egui::Pos2;
use pdfium_render::prelude::PdfRect;
use std::{
    collections::BTreeMap,
    io,
    ops::Range,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

#[path = "fallback.rs"]
pub mod fallback;

const BUDGET: Duration = Duration::from_millis(50);
const RADII: [usize; 6] = [0, 2, 6, 16, 32, 64];
const MARGIN_DELTA: i32 = 4;
pub(crate) const MIN_CONFIDENCE: f32 = 0.60;
const MATCH: i32 = 8;
const GAP: i32 = 3;
const TARGET: i32 = 3;

pub struct Aligner {
    has_errors: bool,
    index: Index,
    pages: Vec<Option<PageWords>>,
    sources: BTreeMap<u32, Source>,
}

/// Native PDF rectangles, including both halves of a discretionary break.
#[derive(Debug)]
pub struct Highlight {
    pub has_errors: bool,
    pub is_stale: bool,
    pub confidence: f32,
    pub page: usize,
    pub quads: Vec<PdfRect>,
}

struct Source {
    path: PathBuf,
    stale: bool,
    starts: Vec<usize>,
    boundaries: Vec<usize>,
    break_inputs: BTreeMap<usize, u32>,
    snapshot: Snapshot,
    remap: Option<Remap>,
    tokens: Vec<ProjectedToken>,
}

impl Source {
    fn new(path: PathBuf, raw: &str, stale: bool) -> Self {
        Self::compiled(path, Snapshot::new(raw), stale)
    }

    fn compiled(path: PathBuf, snapshot: Snapshot, stale: bool) -> Self {
        let lf = &snapshot.text;
        let mut offset = 0;
        let mut starts = Vec::new();
        let mut boundaries = Vec::new();
        for line in lf.split('\n') {
            starts.push(offset);
            offset += line.chars().count() + 1;
            let trimmed = line.trim();
            if trimmed.is_empty()
                || [
                    r"\part",
                    r"\chapter",
                    r"\section",
                    r"\subsection",
                    r"\subsubsection",
                    r"\paragraph",
                    r"\subparagraph",
                    r"\par",
                    r"\input",
                    r"\include",
                ]
                .iter()
                .any(|cmd| {
                    trimmed
                        .strip_prefix(cmd)
                        .is_some_and(|rest| !rest.starts_with(char::is_alphabetic))
                })
            {
                boundaries.push(starts.len() - 1);
            }
        }
        starts.push(offset);
        let tokens = project_band(lf, 0..offset);
        Self {
            path,
            stale,
            starts,
            boundaries,
            break_inputs: BTreeMap::new(),
            snapshot,
            remap: None,
            tokens,
        }
    }

    fn line(&self, pos: usize) -> usize {
        self.starts.partition_point(|&s| s <= pos).saturating_sub(1)
    }

    fn update(&mut self, buffer: &DocumentBuffer) {
        self.update_rope(buffer.rope());
    }

    fn update_rope(&mut self, rope: &ropey::Rope) {
        let diff = self.snapshot.compare(rope);
        self.remap = diff.is_stale.then_some(diff);
    }

    fn limits(&self, line: usize) -> Range<usize> {
        let paragraph = match self.boundaries.binary_search(&line) {
            Ok(i) => self.boundaries[i]..self.boundaries[i] + 1,
            Err(i) => {
                let lo = if i == 0 {
                    0
                } else {
                    self.boundaries[i - 1] + 1
                };
                lo..self
                    .boundaries
                    .get(i)
                    .copied()
                    .unwrap_or(self.starts.len() - 1)
            }
        };
        paragraph.start.max(line.saturating_sub(64))..paragraph.end.min(line + 65)
    }

    fn band(&self, lines: Range<usize>) -> Range<usize> {
        let at = |line: usize| {
            self.tokens
                .partition_point(|t| t.raw_char_start < self.starts[line])
        };
        at(lines.start)..at(lines.end)
    }
}

impl Aligner {
    /// Prepare one immutable source revision per input. Never resolve a basename
    /// in a different directory or substitute the current buffer for a missing tag.
    pub fn new(
        index: Index,
        pages: Vec<PageWords>,
        root: &Path,
        buffers: &[DocumentBuffer],
    ) -> io::Result<Self> {
        Self::prepare(
            index,
            pages.into_iter().map(Some).collect(),
            root,
            root,
            buffers,
            None,
        )
    }

    fn prepare(
        index: Index,
        pages: Vec<Option<PageWords>>,
        root: &Path,
        dir: &Path,
        buffers: &[DocumentBuffer],
        captured: Option<(build_state::Sources, bool)>,
    ) -> io::Result<Self> {
        let root = if root.as_os_str().is_empty() {
            Path::new(".")
        } else {
            root
        };
        let mut sources = BTreeMap::new();
        let mut tags = BTreeMap::new();
        for (&tag, name) in &index.inputs {
            if !name
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("tex"))
            {
                continue;
            }
            let path = input_path(dir, name)?;
            let Ok(canonical) = canonical_source(root, &path) else {
                continue;
            };
            let open = buffers.iter().find(|b| {
                b.kind == BufferKind::Tex
                    && b.path
                        .as_ref()
                        .is_some_and(|p| p.canonicalize().ok().as_ref() == Some(&canonical))
            });
            let path = open.and_then(|b| b.path.clone()).unwrap_or(path);
            let disk = std::fs::read_to_string(&canonical)?;
            let saved = captured.as_ref().and_then(|(s, _)| s.get(&canonical));
            let mut source = match saved {
                Some(s) => Source::compiled(path, s.clone(), false),
                None => Source::new(path, &disk, false),
            };
            if let Some(buffer) = open {
                source.update(buffer);
            } else if saved.is_some() {
                source.update_rope(&ropey::Rope::from_str(&disk));
            }
            tags.insert(canonical, tag);
            sources.insert(tag, source);
        }
        for (&tag, source) in &mut sources {
            for (line, child) in super::paths::break_inputs(root, dir, &source.snapshot.text) {
                if let Some(&id) = tags.get(&child)
                    && id != tag
                {
                    source.break_inputs.insert(line, id);
                }
            }
        }
        Ok(Self {
            has_errors: captured.is_some_and(|(_, e)| e),
            index,
            pages,
            sources,
        })
    }

    pub fn load(main: &Path, buffers: &[DocumentBuffer]) -> io::Result<Self> {
        fallback::load(main, buffers, None, None, None)
    }

    /// Interactive inverse search needs only the clicked page, even for a thesis.
    pub(crate) fn load_viewed(
        main: &Path,
        buffers: &[DocumentBuffer],
        page: Option<usize>,
        project_root: Option<&Path>,
        revision: Option<&build_state::Revision>,
    ) -> io::Result<Self> {
        fallback::load(main, buffers, page, project_root, revision)
    }
}

// First isolate a row in the enclosing vertical list / column. A large page
// wrapper must not win over a nested paragraph box on the same baseline.
fn contains(n: &Node, p: Pos2) -> bool {
    let (x, y) = (f64::from(p.x), f64::from(p.y));
    x >= n.x + n.width.min(0.) - 1.
        && x <= n.x + n.width.max(0.) + 1.
        && y >= n.y - n.height - 2.
        && y <= n.y + n.depth + 2.
}

fn row_at(tree: &Tree, point: Pos2, deadline: Instant) -> Option<usize> {
    // A vbox can be overfull, and unrelated empty overlay boxes can contain
    // the pointer. Only compare columns on the ancestry of a hit row.
    let mut best = None;
    let mut key = (f64::INFINITY, f64::INFINITY);
    for &id in &tree.horizontal {
        if Instant::now() >= deadline {
            return None;
        }
        let row = &tree.nodes[id];
        if !contains(row, point) {
            continue;
        }
        let mut parent = row.parent;
        let mut area = f64::INFINITY;
        while let Some(p) = parent {
            let node = &tree.nodes[p];
            if node.kind == Kind::VBox && contains(node, point) {
                area = node.width.abs() * (node.height + node.depth).abs();
                break;
            }
            parent = node.parent;
        }
        let distance = (row.y - (row.height - row.depth) * 0.5 - f64::from(point.y)).abs();
        if (area, distance) <= key {
            key = (area, distance);
            best = Some(id);
        }
    }
    best
}

struct Band {
    tag: u32,
    line: usize,
    mean: f64,
    weight: usize,
    fraction: f64,
}

// x records mark glyph run ends. Right skips often refer to the *next*
// input or the paragraph terminator. Do not let those vote for a source.
fn leaf_band(tree: &Tree, row: usize, x: f64, deadline: Instant) -> Option<Band> {
    let bounds = &tree.nodes[row];
    let mut leaves = Vec::new();
    let start = tree.leaves.partition_point(|&i| i <= row);
    for &id in &tree.leaves[start..] {
        if Instant::now() >= deadline {
            return None;
        }
        let node = &tree.nodes[id];
        if node.parent.is_none_or(|p| p < row) {
            break;
        }
        if node.parent == Some(row)
            && node.source.is_some()
            && matches!(node.kind, Kind::Boundary | Kind::Glue | Kind::Kern)
            && (node.kind == Kind::Boundary || node.x < bounds.x + bounds.width - 0.5)
        {
            leaves.push(node);
        }
    }
    let has_runs = leaves.iter().any(|n| n.kind == Kind::Boundary);
    let anchor = leaves
        .iter()
        .filter(|n| !has_runs || n.kind == Kind::Boundary)
        .min_by(|a, b| {
            (a.x < x - 0.5)
                .cmp(&(b.x < x - 0.5))
                .then_with(|| (a.x - x).abs().total_cmp(&(b.x - x).abs()))
        })?
        .source?;
    let mut votes = BTreeMap::new();
    let mut sum = 0.;
    let mut weight = 0;
    for n in leaves {
        if Instant::now() >= deadline {
            return None;
        }
        let s = n.source?;
        if s.tag != anchor.tag {
            continue;
        }
        let line = s.line as usize - 1;
        *votes.entry(line).or_insert(0) += 1;
        sum += line as f64;
        weight += 1;
    }
    let line = votes
        .into_iter()
        .max_by_key(|&(line, count)| (count, line + 1 == anchor.line as usize))?
        .0;
    Some(Band {
        tag: anchor.tag,
        line,
        mean: sum / weight as f64,
        weight,
        fraction: ((x - bounds.x) / bounds.width.max(1.)).clamp(0., 1.),
    })
}

// A bounded edit-distance-one check. Longer tokens still participate in
// ordinary equality. No allocation or quadratic work on malformed glyph runs.
fn near(a: &str, b: &str) -> bool {
    if a.len().max(b.len()) > 96 || a.len().min(b.len()) < 4 || a.len().abs_diff(b.len()) > 4 {
        return false;
    }
    let (mut left, mut right) = (a.chars(), b.chars());
    let mut same = 0;
    loop {
        match (left.next(), right.next()) {
            (Some(x), Some(y)) if x == y => same += 1,
            (Some(x), Some(y)) => {
                return same + left.clone().count().min(right.clone().count()) >= 4
                    && (left.clone().eq(right.clone())
                        || std::iter::once(x).chain(left.clone()).eq(right.clone())
                        || left.eq(std::iter::once(y).chain(right)));
            }
            _ => return same >= 4 && left.next().is_none() && right.next().is_none(),
        }
    }
}

// Lexicographic scores keep spelling bonuses secondary to folded alignment.
#[derive(Clone, Copy, Default, Debug, Eq, PartialEq, Ord, PartialOrd)]
struct Score(i32, i32);

impl std::ops::Add for Score {
    type Output = Self;
    fn add(self, other: Self) -> Self {
        Self(self.0 + other.0, self.1 + other.1)
    }
}

fn similarity(word: &WordBox, token: &ProjectedToken) -> Score {
    if token.token_kind == TokenKind::Word && !word.folded_key.is_empty() {
        if word.folded_key == token.folded_key {
            return Score(MATCH, i32::from(word.exact_key == token.exact_key));
        }
        if near(&word.folded_key, &token.folded_key) {
            return Score(4, 0);
        }
    }
    Score(-5, 0)
}

struct Slice<'a> {
    words: Vec<(&'a WordBox, i32)>,
    focus: usize,
}

impl<'a> Slice<'a> {
    fn new(ctx: &ClickedPdfContext<'a>) -> Self {
        let mut words = Vec::new();
        let target = &ctx.target_line_words;
        // Only a word at a line break can appear in two adjacent lists.
        words.extend(
            ctx.prev_line_words
                .iter()
                .copied()
                .filter(|w| !std::ptr::eq(*w, target[0]))
                .map(|w| (w, 1)),
        );
        let focus = words.len() + ctx.clicked_word_idx;
        words.extend(target.iter().map(|&w| (w, TARGET)));
        words.extend(
            ctx.next_line_words
                .iter()
                .copied()
                .filter(|w| !std::ptr::eq(*w, target[target.len() - 1]))
                .map(|w| (w, 1)),
        );
        Self { words, focus }
    }

    // Split the DP at the required diagonal through the clicked word. The
    // all-zero first row makes the outside source gap free on each side.
    // A single rolling row per direction scores *all* anchors in O(P*S).
    fn scores(&self, tokens: &[ProjectedToken], deadline: Instant) -> Option<Vec<Score>> {
        let mut left = side(&self.words[..self.focus], tokens, false, deadline)?;
        let right = side(&self.words[self.focus + 1..], tokens, true, deadline)?;
        left.pop();
        for (i, token) in tokens.iter().enumerate() {
            if i % 128 == 0 && Instant::now() >= deadline {
                return None;
            }
            let s = similarity(self.words[self.focus].0, token);
            left[i] = if s.0 > 0 {
                left[i] + Score(s.0 * TARGET, s.1) + right[tokens.len() - i - 1]
            } else {
                Score(i32::MIN, 0)
            };
        }
        Some(left)
    }

    // With a fixed source cursor we need only the final cell on each
    // side. More skipped tokens than the total possible match gain / GAP
    // cannot beat the all-deletions path, even on a very long source line.
    fn at_cursor(&self, tokens: &[ProjectedToken], i: usize, deadline: Instant) -> Option<Score> {
        let edge = |words: &[(&WordBox, i32)], src: &[ProjectedToken], reverse: bool| {
            let weight: i32 = words.iter().map(|(_, w)| w).sum();
            let n = src
                .len()
                .min(words.len() + ((MATCH + GAP) * weight / GAP) as usize);
            let part = if reverse {
                &src[..n]
            } else {
                &src[src.len() - n..]
            };
            side(words, part, reverse, deadline)?.last().copied()
        };
        let left = edge(&self.words[..self.focus], &tokens[..i], false)?;
        let right = edge(&self.words[self.focus + 1..], &tokens[i + 1..], true)?;
        let anchor = similarity(self.words[self.focus].0, &tokens[i]);
        Some(left + Score(anchor.0 * TARGET, anchor.1) + right)
    }

    fn confidence(score: Score, anchor: i32, total: i32) -> f32 {
        // Normalize against deleting every PDF word. A lone exact anchor is
        // useful even when adjacent lines belong to unrelated paragraphs.
        let context = (score.0 + total * GAP) as f32 / ((MATCH + GAP) * total) as f32;
        0.6 * anchor as f32 / MATCH as f32 + 0.4 * context.clamp(0., 1.)
    }
}

fn side(
    pdf: &[(&WordBox, i32)],
    src: &[ProjectedToken],
    reverse: bool,
    deadline: Instant,
) -> Option<Vec<Score>> {
    let mut row = Vec::with_capacity(src.len() + 1);
    for i in 0..=src.len() {
        if i % 256 == 0 && Instant::now() >= deadline {
            return None;
        }
        row.push(Score::default());
    }
    let index = |i: usize, len: usize| if reverse { len - i - 1 } else { i };
    for p in 0..pdf.len() {
        let (word, weight) = pdf[index(p, pdf.len())];
        let mut diag = row[0];
        let gap = Score(-GAP * weight, 0);
        row[0] = diag + gap;
        for j in 0..src.len() {
            if j % 128 == 0 && Instant::now() >= deadline {
                return None;
            }
            let s = similarity(word, &src[index(j, src.len())]);
            let old = row[j + 1];
            row[j + 1] = (diag + Score(s.0 * weight, s.1))
                .max(old + gap)
                .max(row[j] + Score(-GAP, 0));
            diag = old;
        }
    }
    Some(row)
}

#[derive(Clone, Copy)]
struct Ranked {
    token: usize,
    score: Score,
    confidence: f32,
    distance: f64,
}

fn margin(best: &[Ranked]) -> bool {
    !best.is_empty() && (best.len() == 1 || best[0].score.0 - best[1].score.0 >= MARGIN_DELTA)
}

fn rank(
    slice: &Slice<'_>,
    source: &Source,
    range: Range<usize>,
    fraction: f64,
    deadline: Instant,
) -> Option<Vec<Ranked>> {
    let tokens = &source.tokens[range.clone()];
    let scores = slice.scores(tokens, deadline)?;
    let total: i32 = slice.words.iter().map(|(_, w)| w).sum();
    let mut best = Vec::with_capacity(4);
    for (i, score) in scores.into_iter().enumerate() {
        if i % 128 == 0 && Instant::now() >= deadline {
            return None;
        }
        if score.0 == i32::MIN {
            continue;
        }
        let t = &tokens[i];
        let line = source.line(t.raw_char_start);
        let width = source.starts[line + 1] - source.starts[line];
        let pos = (t.raw_char_start + t.raw_char_end - 2 * source.starts[line]) as f64
            / (2 * width) as f64;
        let similarity = similarity(slice.words[slice.focus].0, t).0;
        let confidence = Slice::confidence(score, similarity, total);
        let hit = Ranked {
            token: range.start + i,
            score,
            confidence,
            distance: (pos - fraction).abs(),
        };
        let at = best.partition_point(|b: &Ranked| {
            b.score > score || (b.score == score && b.distance <= hit.distance)
        });
        if at < 3 {
            best.insert(at, hit);
            best.truncate(3);
        }
    }
    Some(best)
}

fn resolve(
    source: &Source,
    band: &Band,
    limits: Range<usize>,
    pdf: &Slice<'_>,
    errors: bool,
    deadline: Instant,
) -> SyncResult {
    let line = band.line.min(source.starts.len() - 2);
    let mut best = Vec::new();
    let mut previous = None;
    let mut timeout = false;
    for radius in RADII {
        if limits.is_empty() {
            break;
        }
        let lines = limits.start.max(band.line.saturating_sub(radius))
            ..limits.end.min(band.line + radius + 1);
        if lines.is_empty() {
            continue;
        }
        let Some(next) = rank(
            pdf,
            source,
            source.band(lines.clone()),
            band.fraction,
            deadline,
        ) else {
            timeout = true;
            break;
        };
        best = next;
        let winner = margin(&best).then(|| best[0].token);
        if lines == limits || (radius > 2 && winner.is_some() && previous == winner) {
            break;
        }
        previous = winner;
    }
    let mut result = SyncResult {
        file: source.path.clone(),
        line,
        char_start: source.starts[line],
        char_end: source.starts[line],
        precision: PrecisionLevel::Ambiguous,
        confidence: 0.,
        layer: SyncLayer::SyncTexBox,
        is_stale: source.stale,
        has_errors: errors,
        candidates: Vec::new(),
    };
    for b in &best {
        let t = &source.tokens[b.token];
        result.candidates.push(Candidate {
            file: source.path.clone(),
            line: source.line(t.raw_char_start),
            char_start: t.raw_char_start,
            char_end: t.raw_char_end,
            confidence: b.confidence,
        });
    }
    if timeout || Instant::now() >= deadline || best.is_empty() {
        return result;
    }
    let first = best[0];
    let top = &result.candidates[0];
    let distinct = margin(&best)
        || (best[1].score.0 == first.score.0
            && (first.score.1 > best[1].score.1
                || (best[1].distance - first.distance > 0.2
                    && result.candidates.iter().all(|c| c.line == top.line))));
    if !distinct || first.confidence < MIN_CONFIDENCE {
        return result;
    }
    result.line = top.line;
    result.char_start = top.char_start;
    result.char_end = top.char_end;
    result.confidence = first.confidence;
    result.layer = SyncLayer::ProjectedMatch;
    result.precision = if source.tokens[first.token].folded_key == pdf.words[pdf.focus].0.folded_key
    {
        PrecisionLevel::ExactSourceSpan
    } else {
        PrecisionLevel::WordApprox
    };
    // Preserve ranked alternatives for stale and error-state review.
    result
}

impl Aligner {
    /// Keep the projection tied to the PDF. Only the edit map changes.
    pub fn update(&mut self, buffer: &DocumentBuffer) {
        for src in self.sources.values_mut() {
            if buffer.path.as_ref() == Some(&src.path) {
                src.update(buffer);
            }
        }
    }

    pub fn inverse(&self, page: usize, point: Pos2, has_errors: bool) -> Option<SyncResult> {
        let deadline = Instant::now() + BUDGET;
        let ctx = self.page(page)?.at_point(point)?;
        if self.index.pages.is_empty() {
            return fallback::projected(
                self.sources.values(),
                &ctx,
                self.pages.len(),
                has_errors || self.has_errors,
                deadline,
            );
        }
        let tree = self.index.pages.get(&(page as u32 + 1))?;
        let row = row_at(tree, point, deadline)?;
        let band = leaf_band(tree, row, point.x.into(), deadline)?;
        let mut source = self.sources.get(&band.tag)?;
        let pdf = Slice::new(&ctx);
        let errors = has_errors || self.has_errors;
        let mut hit = resolve(
            source,
            &band,
            source.limits(band.line),
            &pdf,
            errors,
            deadline,
        );
        // A shipout can tag even the middle of a child word with the parent's
        // break line. Never search unrelated tags or override local evidence.
        if hit.candidates.is_empty()
            && let Some(child) = source
                .break_inputs
                .get(&band.line)
                .and_then(|id| self.sources.get(id))
            && let Some(last) = child.tokens.last()
        {
            let line = child.line(last.raw_char_start);
            let tail = line.saturating_sub(6)..line + 1;
            let retry = resolve(child, &Band { line, ..band }, tail, &pdf, errors, deadline);
            if retry.precision == PrecisionLevel::ExactSourceSpan {
                source = child;
                hit = retry;
            }
        }
        if let Some(diff) = &source.remap {
            let mapped = diff.to_live(hit.char_start..hit.char_end);
            hit.is_stale = true;
            hit.layer = SyncLayer::DiffRemapped;
            hit.line = mapped.line;
            hit.char_start = mapped.chars.start;
            hit.char_end = mapped.chars.end;
            hit.confidence *= mapped.confidence;
            if hit.confidence < MIN_CONFIDENCE {
                hit.precision = PrecisionLevel::Ambiguous;
            }
            for candidate in &mut hit.candidates {
                let pos = diff.to_live(candidate.char_start..candidate.char_end);
                candidate.line = pos.line;
                candidate.char_start = pos.chars.start;
                candidate.char_end = pos.chars.end;
                candidate.confidence *= pos.confidence;
            }
        }
        fallback::degrade(&mut hit, self.has_errors, !self.index.complete);
        Some(hit)
    }

    pub(crate) fn page(&self, page: usize) -> Option<&PageWords> {
        self.pages.get(page)?.as_ref()
    }

    /// Cursor is a normalized LF scalar, never a UTF-8 index. Score the same
    /// anchored diagonal as inverse search, fixing the source end this time.
    pub fn forward(&self, file: &Path, cursor: SourceChar) -> Option<Highlight> {
        let deadline = Instant::now() + BUDGET;
        let (&tag, source) = self.sources.iter().find(|(_, s)| s.path == file)?;
        let (cursor, confidence) = if let Some(diff) = &source.remap {
            let hit = diff.to_snapshot(cursor.0..cursor.0);
            if hit.confidence == 0. {
                return None;
            }
            (SourceChar(hit.chars.start), hit.confidence)
        } else {
            (cursor, 1.)
        };
        let i = source
            .tokens
            .partition_point(|t| t.raw_char_end <= cursor.0);
        let token = source.tokens.get(i)?;
        if cursor.0 < token.raw_char_start || token.token_kind != TokenKind::Word {
            return None;
        }
        let line = source.line(token.raw_char_start);
        let limits = source.limits(line);
        let range = source.band(limits.clone());
        let mut best: Option<(_, usize, &WordBox, f32)> = None;
        let mut tied = false;
        for (&sheet, tree) in &self.index.pages {
            let page = sheet as usize - 1;
            let Some(words) = self.page(page) else {
                continue;
            };
            let window = (tag, limits.start as u32 + 1)..=(tag, limits.end as u32);
            if tree.by_line.range(window).next().is_none() {
                continue;
            }
            for word in &words.words {
                if Instant::now() >= deadline {
                    return None;
                }
                let anchor = similarity(word, token).0;
                if anchor <= 0 {
                    continue;
                }
                for quad in &word.quads {
                    let point = words.center(quad);
                    let Some(row) = row_at(tree, point, deadline) else {
                        continue;
                    };
                    let Some(band) = leaf_band(tree, row, point.x.into(), deadline) else {
                        continue;
                    };
                    if band.tag != tag || !limits.contains(&band.line) {
                        continue;
                    }
                    let Some(ctx) = words.at_point(point) else {
                        continue;
                    };
                    if !std::ptr::eq(ctx.target_line_words[ctx.clicked_word_idx], word) {
                        continue;
                    }
                    let slice = Slice::new(&ctx);
                    let score = slice.at_cursor(
                        &source.tokens[range.clone()],
                        i - range.start,
                        deadline,
                    )?;
                    let weight: i32 = slice.words.iter().map(|(_, w)| w).sum();
                    let quality_score = Slice::confidence(score, anchor, weight);
                    if quality_score < MIN_CONFIDENCE {
                        continue;
                    }
                    // Normalize across PDF windows of different lengths. List
                    // labels and item bodies can share a source link. Prefer
                    // the closest mean line, then the more substantial box.
                    let quality = (
                        i64::from(score.0) * 1000 / i64::from(weight),
                        score.1,
                        -((band.mean - line as f64).abs() * 1000.) as i64,
                        band.weight,
                    );
                    match best {
                        Some((q, _, _, _)) if q > quality => {}
                        Some((q, _, w, _)) if q == quality => tied |= !std::ptr::eq(w, word),
                        _ => {
                            best = Some((quality, page, word, quality_score));
                            tied = false;
                        }
                    }
                }
            }
        }
        let (_, page, word, score) = best?;
        (!tied && Instant::now() < deadline).then(|| Highlight {
            has_errors: self.has_errors,
            page,
            quads: word.quads.clone(),
            is_stale: source.stale || source.remap.is_some() || self.has_errors,
            confidence: confidence * score * if self.index.complete { 1. } else { 0.5 },
        })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::super::pdf_words::tests::page;
    use super::*;
    use egui::pos2;

    fn search(text: &str, pdf: &str, point: Pos2, line: usize, deadline: Instant) -> SyncResult {
        let source = Source::new("sub.tex".into(), text, false);
        let band = Band {
            tag: 1,
            line,
            weight: 1,
            mean: line as f64,
            fraction: 0.5,
        };
        let words = page(pdf);
        let ctx = words.at_point(point).unwrap();
        resolve(
            &source,
            &band,
            source.limits(band.line),
            &Slice::new(&ctx),
            false,
            deadline,
        )
    }

    #[test]
    fn free_source_ends_context_and_folded_spelling() {
        let text = format!(
            "ç ã é 🙂 {} inicio ruido fim inicio ruído fim sobra",
            "eco ".repeat(250)
        );
        let hit = search(
            &text,
            "inicio ruido fim",
            pos2(40., 6.),
            0,
            Instant::now() + BUDGET,
        );
        assert_eq!(hit.precision, PrecisionLevel::ExactSourceSpan);
        assert_eq!(
            hit.char_start,
            text.split("ruido").next().unwrap().chars().count()
        );
        assert_eq!(hit.char_end, hit.char_start + 5);
        let hit = search(
            "antes exemplo depois",
            "antes exernplo depois",
            pos2(40., 6.),
            0,
            Instant::now() + BUDGET,
        );
        assert_eq!(hit.precision, PrecisionLevel::Ambiguous);
        let hit = search(
            "antes exemplo depois",
            "antes exenplo depois",
            pos2(40., 6.),
            0,
            Instant::now() + BUDGET,
        );
        assert_eq!(hit.precision, PrecisionLevel::WordApprox);
    }

    #[test]
    fn ties_timeouts_and_boundaries_abstain() {
        let p = pos2(5., 6.);
        let query = |text: &str| search(text, "eco", p, 0, Instant::now() + BUDGET);
        let hit = query("eco\neco\neco\neco");
        assert_eq!(hit.precision, PrecisionLevel::Ambiguous);
        assert_eq!(hit.candidates.len(), 3);
        assert!(hit.candidates.iter().all(|c| c.file == hit.file));
        assert_eq!(query("inicio\n\neco").precision, PrecisionLevel::Ambiguous);
        assert_eq!(
            query("inicio\n\\section{eco}").precision,
            PrecisionLevel::Ambiguous
        );
        assert_eq!(
            query(&format!("{}eco", "%\n".repeat(65))).precision,
            PrecisionLevel::Ambiguous
        );
        assert_eq!(query(&format!("{}eco", "%\n".repeat(64))).line, 64);
        assert_eq!(
            search("eco", "eco", p, 0, Instant::now()).precision,
            PrecisionLevel::Ambiguous
        );
    }

    pub(crate) fn fixture(pdf: &str, nodes: &str, text: &str) -> Aligner {
        let map = format!(
            "SyncTeX Version:1\nInput:1:main.tex\nInput:2:sub.tex\nUnit:65536\nContent:\n{{1\n[1,8:0,100:200,100,0\n{nodes}]\n}}1\n"
        );
        let mut index = Index::parse(map.as_bytes()).unwrap();
        // Synthetic geometry represents a published map.
        index.complete = true;
        let sources = BTreeMap::from([
            (1, Source::new("main.tex".into(), "eco", false)),
            (2, Source::new("sub.tex".into(), text, false)),
        ]);
        Aligner {
            has_errors: false,
            index,
            pages: vec![Some(page(pdf))],
            sources,
        }
    }

    #[test]
    fn nested_main_resolves_relative_tags_within_project_only() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("project");
        let base = root.join("book");
        std::fs::create_dir_all(&base).unwrap();
        std::fs::write(base.join("main.tex"), "\\input{../child}\n\\clearpage").unwrap();
        std::fs::write(root.join("child.tex"), "ç ã é 🙂\r\neco").unwrap();
        std::fs::write(dir.path().join("outside.tex"), "eco").unwrap();
        let map = "SyncTeX Version:1\nInput:1:main.tex\nInput:2:../child.tex\nInput:3:../../outside.tex\nUnit:65536\nContent:\n{1\n(2,2:0,10:80,8,0\nx2,2:15,10\n)\n}1\n";
        let index = Index::parse(map.as_bytes()).unwrap();
        let engine =
            Aligner::prepare(index, vec![Some(page("eco"))], &root, &base, &[], None).unwrap();
        assert!(!engine.sources.contains_key(&3));
        assert_eq!(engine.sources[&1].break_inputs.get(&1), Some(&2));
        let hit = engine.inverse(0, pos2(5., 6.), false).unwrap();
        assert_eq!(
            hit.file.canonicalize().unwrap(),
            root.join("child.tex").canonicalize().unwrap()
        );
        assert_eq!(hit.char_start..hit.char_end, 8..11);
    }

    #[test]
    fn shipout_checks_only_the_preceding_child_tail() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let child = root.join("sec_sync_sub_crlf.tex");
        let raw = "ç ã é 🙂\r\n\\begin{itemize}\r\n\\item Outra palavra\r\n\\end{itemize}\r\n\\section{Ultima Palavra sem Escape}\r\n";
        std::fs::write(&child, raw).unwrap();
        let query = |include: &str, gap: &str, cmd: &str| {
            let text = format!(
                "{}{include}\n{gap}\n{cmd}\n\n\\section{{Ultima Palavra sem Escape}}",
                "\n".repeat(29)
            );
            std::fs::write(root.join("main.tex"), text).unwrap();
            let map = "SyncTeX Version:1\nInput:1:main.tex\nInput:2:sec_sync_sub_crlf.tex\nUnit:65536\nContent:\n{1\n(2,5:0,10:190,8,0\nx2,5:50,10\nx1,32:84,10\nx2,5:100,10\n)\n}1\n";
            let mut index = Index::parse(map.as_bytes()).unwrap();
            index.complete = true;
            Aligner::new(index, vec![page("2 Ultima Palavra sem Escape")], root, &[])
                .unwrap()
                .inverse(0, pos2(66., 6.), false)
                .unwrap()
        };
        for (include, cmd) in [
            (r"\input{sec_sync_sub_crlf}", r"\clearpage"),
            (r"\include{sec_sync_sub_crlf.tex}", r"\end{document}"),
        ] {
            let hit = query(include, "", cmd);
            assert_eq!(hit.file, child);
            assert_eq!(hit.line, 4);
            assert_eq!(hit.precision, PrecisionLevel::ExactSourceSpan);
            assert!(hit.confidence > 0.8);
            let lf = raw.replace("\r\n", "\n");
            assert_eq!(
                lf.chars()
                    .skip(hit.char_start)
                    .take(hit.char_end - hit.char_start)
                    .collect::<String>(),
                "Palavra"
            );
        }
        for (include, gap, cmd) in [
            (r"\input{sec_sync_sub_crlf}", "intervening", r"\clearpage"),
            (r"\input{wrong/sec_sync_sub_crlf}", "", r"\newpage"),
            (r"\input{sec_sync_sub_crlf}", "", r"\clearpageextra"),
        ] {
            assert!(query(include, gap, cmd).candidates.is_empty());
        }
    }

    #[test]
    fn broken_build_remaps_committed_source_even_when_original_is_clean() {
        let mut engine = fixture("eco", "(2,1:0,10:80,8,0\nx2,1:15,10\n)\n", "eco");
        engine.has_errors = true;
        let at = pos2(5., 6.);
        let clean = engine.inverse(0, at, false).unwrap();
        assert!(clean.is_stale && clean.has_errors);
        let live = DocumentBuffer::new(Some("sub.tex".into()), BufferKind::Tex, "ç ã é 🙂\r\neco");
        engine.update(&live);
        let hit = engine.inverse(0, at, false).unwrap();
        assert_eq!((hit.line, hit.char_start, hit.char_end), (1, 8, 11));
        assert!(hit.is_stale && hit.has_errors);
        assert_eq!(hit.layer, SyncLayer::DiffRemapped);
    }

    #[test]
    fn overflowing_row_uses_its_own_column_despite_empty_overlay() {
        let engine = fixture(
            "eco",
            "[1,1:0,30:80,5,0\n(2,1:0,10:80,8,0\nx2,1:15,10\n)\n]\n[1,1:0,10:30,10,0\n]\n",
            "eco",
        );
        let hit = engine.inverse(0, pos2(5., 6.), false).unwrap();
        assert_eq!(hit.file, Path::new("sub.tex"));
        assert_eq!(hit.precision, PrecisionLevel::ExactSourceSpan);
    }

    #[test]
    fn paragraph_limits_use_the_revision_of_the_line_number() {
        let mut engine = fixture("eco", "(2,3:0,10:80,8,0\nx2,3:15,10\n)\n", "eco\n\neco");
        let mut buffer = DocumentBuffer::new(Some("sub.tex".into()), BufferKind::Tex, "eco\n\neco");
        buffer.replace(0..0, "um\ndois\n");
        engine.update(&buffer);
        let hit = engine.inverse(0, pos2(5., 6.), false).unwrap();
        assert_eq!(hit.line, 4);
        assert!(hit.is_stale);
        assert_eq!(hit.precision, PrecisionLevel::ExactSourceSpan);
    }

    #[test]
    fn columns_tags_and_right_skip() {
        let engine = fixture(
            "eco       eco",
            "(1,1:0,10:20,8,0\nx1,1:15,10\n)\n(1,1:48,10:40,8,0\nx2,1:65,10\nk1,1:88,10:23\ng1,1:88,10\n)\n",
            "eco",
        );
        let hit = engine.inverse(0, pos2(55., 6.), false).unwrap();
        assert_eq!(hit.file, Path::new("sub.tex"));
        let forward = engine.forward(&hit.file, SourceChar(1)).unwrap();
        assert_eq!(forward.quads, engine.page(0).unwrap().words[1].quads);
        let mut engine = engine;
        engine.sources.remove(&2);
        assert!(engine.inverse(0, pos2(55., 6.), false).is_none());
    }

    #[test]
    fn item_prefers_stronger_line_evidence_and_abstains_on_equal_boxes() {
        let nodes =
            "(2,1:0,10:80,8,0\nx2,1:15,10\n)\n(2,1:0,22:80,8,0\nx2,1:15,22\ng2,1:18,22\n)\n";
        let engine = fixture("eco\neco", nodes, r"\item eco");
        let hit = engine.forward(Path::new("sub.tex"), SourceChar(7)).unwrap();
        assert_eq!(hit.quads, engine.page(0).unwrap().words[1].quads);
        let tied = fixture("eco\neco", &nodes.replace("g2,1:18,22\n", ""), r"\item eco");
        assert!(tied.forward(Path::new("sub.tex"), SourceChar(7)).is_none());
    }

    #[test]
    fn forward_wrap_returns_both_original_quads() {
        let engine = fixture(
            "inter-\nnacional",
            "(1,1:0,10:80,8,0\nx2,2:30,10\n)\n(1,1:0,22:80,8,0\nx2,2:40,22\n)\n",
            "\u{feff}ç ã é 🙂\r\ninter\\-nacional",
        );
        for y in [6., 18.] {
            let hit = engine.inverse(0, pos2(5., y), true).unwrap();
            assert_eq!((hit.char_start, hit.char_end), (8, 23));
            assert!(hit.has_errors);
        }
        let hit = engine
            .forward(Path::new("sub.tex"), SourceChar(17))
            .unwrap();
        assert_eq!(hit.page, 0);
        assert_eq!(hit.quads.len(), 2);
        assert_eq!(hit.quads, engine.page(0).unwrap().words[0].quads);
    }
}
