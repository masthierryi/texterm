//! Inserts a snippet and follows its stops.
//!
//! The idea: the stops are stretches of the document that move with the edits; the ones
//! with the same number are mirrors, and writing in one writes in the others. A snippet
//! inside another stacks. Everything enters the same transaction of who typed: a single
//! undo removes all. In: the letter that completed the trigger. Out: the text and the
//! cursor at the first stop.
use crate::{
    config::Config,
    editor::{buffer::DocumentBuffer, clipboard_image},
    i18n::Strings,
};
use std::{
    io,
    ops::Range,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use super::{
    context::eval_context,
    parser::{Definition, Expansion},
};
use crate::{
    editor::syntax::{Place, place},
    format::Format,
};
use ropey::Rope;

// The occurrences stay in the order of the document, also when neighboring empty fields
// are at the same position. Navigation uses the number.
struct Frame {
    image_label: bool,
    fields: Vec<(u32, Range<usize>)>,
    order: Vec<usize>,
    current: usize,
    length: usize,
}
impl Frame {
    fn active(&self) -> &Range<usize> {
        &self.fields[self.order[self.current]].1
    }
    fn resize(&mut self, index: usize, delta: isize) {
        self.fields[index].1.end = self.fields[index].1.end.saturating_add_signed(delta);
        for (_, r) in &mut self.fields[index + 1..] {
            r.start = r.start.saturating_add_signed(delta);
            r.end = r.end.saturating_add_signed(delta);
        }
    }
    fn sync(&mut self, b: &mut DocumentBuffer) -> bool {
        let index = self.order[self.current];
        let delta = b.len() as isize - self.length as isize;
        let before = self.active();
        let Some(end) = before.end.checked_add_signed(delta) else {
            return false;
        };
        let selected = b.selected();
        if selected.start < before.start || selected.end > end || end > b.len() {
            return false;
        }
        self.resize(index, delta);
        let number = self.fields[index].0;
        let mut value = None;
        for i in index + 1..self.fields.len() {
            let label = self.image_label && number == 1 && self.fields[i].0 == 4;
            if !label && self.fields[i].0 != number {
                continue;
            }
            let mirror = self.fields[i].1.clone();
            if mirror.end > b.len() {
                return false;
            }
            let value =
                value.get_or_insert_with(|| b.rope().slice(self.active().clone()).to_string());
            let stem;
            let value = if label {
                stem = Path::new(&value.replace('\\', "/"))
                    .file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
                &stem
            } else {
                &*value
            };
            if b.rope().slice(mirror.clone()) != value.as_str() {
                let saved = (b.cursor, b.selection);
                let change = value.chars().count() as isize - mirror.len() as isize;
                // Joins the undo transaction of the edit that caused it.
                b.edit(mirror, value);
                (b.cursor, b.selection) = saved;
                self.resize(i, change);
            }
        }
        self.length = b.len();
        true
    }
}

#[derive(Clone, Default)]
pub struct SnippetSession {
    pub stashed_visual: Option<String>,
}
pub struct Tabstops {
    frames: Vec<Frame>,
}
impl Tabstops {
    /// Moves fields when a dependency is inserted before or inside the snippet.
    pub fn inserted(&mut self, at: usize, count: usize) {
        for frame in &mut self.frames {
            for (_, range) in &mut frame.fields {
                if at <= range.start {
                    range.start += count;
                    range.end += count;
                } else if at < range.end {
                    range.end += count;
                }
            }
            frame.length += count;
        }
    }

    pub fn mirrors_active(&self, range: Range<usize>) -> bool {
        let frame = self.frames.last().unwrap();
        let index = frame.order[frame.current];
        *frame.active() == range
            && frame
                .fields
                .iter()
                .skip(index + 1)
                .any(|(n, _)| *n == frame.fields[index].0)
    }

    pub fn ranges(&self) -> impl Iterator<Item = &Range<usize>> {
        self.frames
            .iter()
            .flat_map(|frame| frame.fields.iter().map(|(_, range)| range))
    }

    /// Resolves each occurrence in the same order as ranges(), with the mirrors and the
    /// levels above. A mirror never takes the place of a deleted main field.
    pub fn rebase(
        &mut self,
        length: usize,
        mut resolve: impl FnMut() -> Option<Range<usize>>,
    ) -> bool {
        for frame in &mut self.frames {
            let mut indices = Vec::with_capacity(frame.fields.len());
            let mut kept = 0;
            frame.fields.retain_mut(|(_, range)| {
                let mapped = resolve().filter(|r| r.start <= r.end && r.end <= length);
                indices.push(mapped.as_ref().map(|_| kept));
                if let Some(mapped) = mapped {
                    *range = mapped;
                    kept += 1;
                    true
                } else {
                    false
                }
            });
            let Some(active) = indices[frame.order[frame.current]] else {
                // The active field is gone. Who calls discards this session.
                return false;
            };
            frame.order = frame.order.iter().filter_map(|&i| indices[i]).collect();
            frame.current = frame.order.iter().position(|&i| i == active).unwrap();
            frame.length = length;
        }
        true
    }

    pub fn start(
        b: &mut DocumentBuffer,
        active: Range<usize>,
        remaining: Vec<Range<usize>>,
    ) -> Self {
        let last = remaining.len();
        let fields = std::iter::once(active)
            .chain(remaining)
            .enumerate()
            .map(|(i, r)| (if i == last { 0 } else { i as u32 + 1 }, r))
            .collect();
        Self::new(b, fields)
    }
    /// Starts a session from the absolute character ranges of an expanded template.
    pub fn new(b: &mut DocumentBuffer, mut fields: Vec<(u32, Range<usize>)>) -> Self {
        if !fields.iter().any(|(n, _)| *n == 0) {
            fields.push((0, b.cursor..b.cursor));
        }
        let mut order = std::collections::BTreeMap::new();
        for (i, (n, _)) in fields.iter().enumerate() {
            order.entry((*n == 0, *n)).or_insert(i);
        }
        let frame = Frame {
            image_label: false,
            fields,
            order: order.into_values().collect(),
            current: 0,
            length: b.len(),
        };
        select(b, frame.active());
        Self {
            frames: vec![frame],
        }
    }
    pub fn sync(&mut self, b: &mut DocumentBuffer) -> bool {
        // The mirrors above come after the child, and their edits never move it. Each
        // level measures only what changes inside its active field.
        for i in (0..self.frames.len()).rev() {
            if !self.frames[i].sync(b) {
                return false;
            }
        }
        for f in &mut self.frames {
            f.length = b.len();
        }
        true
    }
    pub fn finished(&self) -> bool {
        self.frames.len() == 1 && self.frames[0].current + 1 == self.frames[0].order.len()
    }
    pub fn advance(&mut self, b: &mut DocumentBuffer) -> bool {
        self.navigate(b, false)
    }
    pub fn navigate(&mut self, b: &mut DocumentBuffer, back: bool) -> bool {
        if !self.sync(b) {
            return false;
        }
        let f = self.frames.last_mut().unwrap();
        if back {
            f.current = f.current.saturating_sub(1);
        } else if f.current + 1 < f.order.len() {
            f.current += 1;
        } else {
            return false;
        }
        if f.fields[f.order[f.current]].0 == 4 {
            f.image_label = false;
        }
        select(b, f.active());
        if f.current + 1 == f.order.len() && self.frames.len() > 1 {
            self.frames.pop();
        }
        true
    }
}
fn select(b: &mut DocumentBuffer, r: &Range<usize>) {
    b.move_to(r.start, false);
    b.move_to(r.end, !r.is_empty());
}
fn fraction(prefix: &str, start: usize) -> Option<(usize, Expansion)> {
    let numerator = prefix.strip_suffix('/')?;
    if !numerator.ends_with(')') {
        return None;
    }
    let mut depth = 0usize;
    for (i, c) in numerator.char_indices().rev() {
        if !matches!(c, '(' | ')')
            || numerator[..i]
                .bytes()
                .rev()
                .take_while(|b| *b == b'\\')
                .count()
                % 2
                != 0
        {
            continue;
        }
        if c == ')' {
            depth += 1;
            continue;
        }
        depth = depth.checked_sub(1)?;
        if depth == 0 {
            let start = start + numerator[..i].chars().count();
            let expr = &numerator[i + 1..numerator.len() - 1];
            let text = format!(r"\frac{{{expr}}}{{}}");
            let stop = start + text.chars().count() - 1;
            return Some((
                start,
                Expansion {
                    text,
                    fields: vec![(1, stop..stop)],
                },
            ));
        }
    }
    None
}

/// Whether the word at the cursor can be expanded with Tab in its current context.
pub(super) fn tab_at(defs: &[Definition], b: &DocumentBuffer) -> bool {
    let format = b.format();
    if format == Format::Plain || !b.selected().is_empty() {
        return false;
    }
    let word = |c: char| c.is_alphanumeric() || c == '_';
    let mut start = b.cursor;
    let mut end = b.cursor;
    while start > 0 && b.rope().get_char(start - 1).is_some_and(word) {
        start -= 1;
    }
    while b.rope().get_char(end).is_some_and(word) {
        end += 1;
    }
    if start == end {
        return false;
    }
    let around = (format != Format::Latex).then(|| place(b, start));
    if matches!(around, Some(Place::Code | Place::Comment)) {
        return false;
    }
    let other = Rope::from_str(if around == Some(Place::Math) { "$" } else { "" });
    let line = b.rope().line_to_char(b.rope().char_to_line(start));
    let prefix = b.rope().slice(line..end).to_string();
    let before_name = prefix.trim_end_matches(|c: char| c.is_ascii_alphabetic());
    if before_name.len() < prefix.len() && before_name.ends_with('\\') {
        return false;
    }
    defs.iter().filter(|d| !d.automatic).any(|d| {
        (d.format == format
            || d.format == Format::Latex
                && format == Format::Markdown
                && around == Some(Place::Math))
            && d.matches(
                &prefix,
                b.rope(),
                line,
                (format != Format::Latex).then_some(&other),
            )
            .is_some_and(|(at, _)| at == start)
    })
}

pub(super) fn expand(
    defs: &[Definition],
    b: &mut DocumentBuffer,
    auto: bool,
    limit: usize,
) -> Option<Tabstops> {
    let selected = b.selected();
    let format = b.format();
    if format == Format::Plain
        || auto && (!selected.is_empty() || b.snippet_session.stashed_visual.is_some())
    {
        return None;
    }
    let line_start = b.rope().line_to_char(b.rope().char_to_line(selected.start));
    let first = line_start.max(limit);
    if first > selected.start {
        return None;
    }
    let prefix = b.rope().slice(first..selected.start).to_string();
    // Markdown only has LaTeX in mathematics, and Typst does not have it.
    let around = (format != Format::Latex).then(|| place(b, selected.start));
    if matches!(around, Some(Place::Code | Place::Comment)) {
        return None;
    }
    let is_math = around == Some(Place::Math);
    let other = Rope::from_str(if is_math { "$" } else { "" });
    let is_latex_math = || {
        format == Format::Latex
            && eval_context("math() and not comment()", b.rope(), selected.start - 1)
            || format == Format::Markdown && is_math
    };
    let balanced = if auto && prefix.ends_with(")/") && is_latex_math() {
        fraction(&prefix, first)
    } else {
        None
    };
    let mut image_label = false;
    let (start, expansion) = if let Some(found) = balanced {
        found
    } else {
        // `\al` is the beginning of `\alpha`, and not of a snippet called `al`.
        let before_name = prefix.trim_end_matches(|c: char| c.is_ascii_alphabetic());
        let is_command = before_name.len() < prefix.len() && before_name.ends_with('\\');
        let name = first + before_name.chars().count();
        // Prefers the longest trigger, and then the one written first.
        let (start, def, groups) = defs
            .iter()
            .filter(|d| !auto || d.automatic)
            .filter(|d| {
                d.format == format
                    || d.format == Format::Latex && format == Format::Markdown && is_math
            })
            .filter_map(|d| {
                let around = (format != Format::Latex).then_some(&other);
                let (start, groups) = d.matches(&prefix, b.rope(), first, around)?;
                if is_command && start >= name {
                    return None;
                }
                Some((start, d, groups))
            })
            .min_by_key(|(start, _, _)| *start)?;
        image_label = matches!(def.trigger.as_str(), "img" | "fig")
            && def.body.contains(r"\label{fig:${4:image}}");
        let indent: String = b
            .rope()
            .slice(line_start..start)
            .chars()
            .take_while(|c| matches!(c, ' ' | '\t'))
            .collect();
        let join = format!("{}{indent}", b.newline());
        let visual = if def.body.contains("${VISUAL}") {
            b.snippet_session
                .stashed_visual
                .take()
                .unwrap_or_else(|| b.rope().slice(selected.clone()).to_string())
        } else {
            String::new()
        };
        (start, def.render(groups.as_ref(), &visual, &join, start))
    };
    b.replace(start..selected.end, &expansion.text);
    let mut session = Tabstops::new(b, expansion.fields);
    session.frames[0].image_label = image_label;
    Some(session)
}

// Called exactly once for each typed character, never over generated text.
pub(super) fn after_input(
    defs: &[Definition],
    b: &mut DocumentBuffer,
    session: &mut Option<Tabstops>,
    automatic: bool,
) {
    if session.as_mut().is_some_and(|s| !s.sync(b)) {
        *session = None;
    }
    if !automatic {
        return;
    }
    let limit = session
        .as_ref()
        .map_or(0, |s| s.frames.last().unwrap().active().start);
    if let Some(mut child) = expand(defs, b, true, limit) {
        if let Some(parent) = session.as_mut() {
            if !parent.sync(b) {
                *session = None;
                return;
            }
            if !child.finished() {
                // The mirrors above may grow while the child is installed.
                child.frames[0].length = b.len();
                parent.frames.extend(child.frames);
            }
        } else if !child.finished() {
            *session = Some(child);
        }
    }
}

// The path comes before the common stops, because leaving it writes a file.
pub struct Figure {
    original: DocumentBuffer,
    root: PathBuf,
    pixels: arboard::ImageData<'static>,
    path: Range<usize>,
    width: Range<usize>,
    caption: Option<Range<usize>>,
    label: Option<Range<usize>>,
    end: usize,
    length: usize,
}
impl Figure {
    pub fn insert(
        b: &mut DocumentBuffer,
        root: &Path,
        c: &Config,
        s: &Strings,
        pixels: arboard::ImageData<'static>,
    ) -> Self {
        let original = b.clone();
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let stem = format!("img_{stamp}");
        let dir = c.image_default_dir.replace('\\', "/");
        let name = match dir.trim_end_matches('/') {
            "" => format!("{stem}.png"),
            dir => format!("{dir}/{stem}.png"),
        };
        let code = crate::editor::pieces::figure(b.format(), &name, c, s);
        let start = b.selected().start;
        let moved = |range: Range<usize>| {
            // A line may end with two characters.
            let before = code.text.chars().take(range.start);
            let lines = before.filter(|c| *c == '\n').count() * (b.newline().len() - 1);
            range.start + start + lines..range.end + start + lines
        };
        let [path, width] = [code.path.clone(), code.width.clone()].map(moved);
        let [caption, label] = [code.caption.clone(), code.label.clone()].map(|r| r.map(moved));
        let text = code.text.replace('\n', b.newline());
        b.replace(b.selected(), &text);
        let end = b.cursor;
        b.move_to(path.end - 4 - stem.len(), false);
        b.move_to(path.end - 4, true);
        Self {
            original,
            root: root.into(),
            pixels,
            path,
            width,
            caption,
            label,
            end,
            length: b.len(),
        }
    }
    pub fn cancel(self, b: &mut DocumentBuffer) {
        b.rollback(self.original);
    }
    pub fn contains(&self, b: &DocumentBuffer) -> bool {
        let r = b.selected();
        r.start >= self.path.start && r.end <= self.path.end
    }
    pub fn select(&self, b: &mut DocumentBuffer) {
        b.move_to(self.path.start, false);
        b.move_to(self.path.end, true);
    }
    pub fn sync(&mut self, b: &mut DocumentBuffer) -> bool {
        let delta = b.len() as isize - self.length as isize;
        let end = self.path.end.saturating_add_signed(delta);
        if end < self.path.start
            || end > b.len()
            || b.selected().start < self.path.start
            || b.selected().end > end
        {
            return false;
        }
        self.path.end = end;
        let start = self.path.start;
        let spans = [
            Some(&mut self.width),
            self.caption.as_mut(),
            self.label.as_mut(),
        ];
        for span in spans.into_iter().flatten().filter(|r| r.start > start) {
            span.start = span.start.saturating_add_signed(delta);
            span.end = span.end.saturating_add_signed(delta);
        }
        if let Some(span) = &mut self.label {
            let path = b
                .rope()
                .slice(self.path.clone())
                .to_string()
                .replace('\\', "/");
            let stem = Path::new(&path).file_stem().unwrap_or_default();
            let stem = crate::editor::pieces::label_for(&stem.to_string_lossy());
            if b.rope().slice(span.clone()) != stem.as_str() {
                let cursor = (b.cursor, b.selection);
                b.edit(span.clone(), &stem);
                span.end = b.cursor;
                (b.cursor, b.selection) = cursor;
            }
        }
        self.end = self
            .end
            .saturating_add_signed(b.len() as isize - self.length as isize);
        self.length = b.len();
        true
    }
    fn name(&self, b: &DocumentBuffer) -> io::Result<String> {
        let raw = b.rope().slice(self.path.clone()).to_string();
        let mut name = raw.trim().replace('\\', "/");
        if name.is_empty()
            || name.ends_with('/')
            || name
                .rsplit('/')
                .next()
                .is_some_and(|v| matches!(v, "." | ".." | ".png"))
        {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        if !name.to_ascii_lowercase().ends_with(".png") {
            name.push_str(".png");
        }
        Ok(name)
    }
    pub fn conflict(&self, b: &DocumentBuffer) -> io::Result<clipboard_image::Conflict> {
        clipboard_image::Conflict::new(&self.root, self.name(b)?)
    }
    pub fn commit(&mut self, b: &mut DocumentBuffer) -> io::Result<Tabstops> {
        self.resolve(b, None, false)
    }
    pub fn resolve(
        &mut self,
        b: &mut DocumentBuffer,
        rename: Option<&str>,
        overwrite: bool,
    ) -> io::Result<Tabstops> {
        let raw = b.rope().slice(self.path.clone()).to_string();
        let mut name = self.name(b)?;
        if let Some(filename) = rename {
            let filename = filename.trim();
            if filename.contains(['\\', '/', ':'])
                || matches!(filename, "" | "." | "..")
                || filename.eq_ignore_ascii_case(".png")
            {
                return Err(io::ErrorKind::InvalidInput.into());
            }
            let dir = name.rsplit_once('/').map(|(dir, _)| dir);
            name = dir.map_or_else(|| filename.to_owned(), |dir| format!("{dir}/{filename}"));
            if !name.to_ascii_lowercase().ends_with(".png") {
                name.push_str(".png");
            }
        }
        if let Some(created) = clipboard_image::save(&self.root, &name, &self.pixels, overwrite)? {
            b.track_image(created);
        }
        if name != raw {
            b.edit(self.path.clone(), &name);
            self.sync(b);
        }
        let parts = [
            Some(&self.width),
            self.caption.as_ref(),
            self.label.as_ref(),
        ];
        let mut parts: Vec<_> = parts.into_iter().flatten().cloned().collect();
        parts.sort_by_key(|range| range.start);
        let first = parts.remove(0);
        parts.push(self.end..self.end);
        Ok(Tabstops::start(b, first, parts))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::buffer::BufferKind;
    use crate::editor::{
        keymap::{StandardKeyHandler, VimKeyHandler, VimMode},
        snippets::handle,
    };
    use crate::snippets::store::SnippetStore;

    fn buffer(text: &str) -> DocumentBuffer {
        let mut b = DocumentBuffer::new(None, BufferKind::Document, text);
        b.move_to(b.len(), false);
        b
    }
    fn type_in(
        store: &SnippetStore,
        b: &mut DocumentBuffer,
        session: &mut Option<Tabstops>,
        text: &str,
    ) {
        handle(
            &mut StandardKeyHandler::default(),
            &egui::Event::Text(text.into()),
            b,
            &Config::default(),
            store,
            session,
        );
    }
    #[test]
    fn default_pack_expands_literals_regex_and_postfix_commands() {
        let store = SnippetStore::shipped();
        assert_eq!(
            store.reference().count(),
            crate::snippets::store::DEFAULT
                .lines()
                .filter(|l| l.trim_start().starts_with("{ on = "))
                .count()
        );
        for (input, expected) in [
            ("mk", "$$"),
            ("  beg", "  \\begin{}\n  \t\n  \\end{}"),
            ("$a_", "$a_{}"),
            ("not beg", "not beg"),
            ("xsr", "xsr"),
            ("$xsr", "$x^2"),
            ("$a12", "$a_{12}"),
            ("$5/", "$\\frac{5}{}"),
            ("$xbar", "$\\overline{x}"),
            ("$xddot", "$\\ddot{x}"),
            ("$<->", "$\\leftrightarrow "),
            ("$dint", "$\\int_{a}^{b} \\,dx"),
            ("% mk", "% mk"),
            (r"$\text{xsr", r"$\text{xsr}"),
        ] {
            let mut b = buffer(if input.starts_with('$') { "$" } else { "" });
            type_in(&store, &mut b, &mut None, input.trim_start_matches('$'));
            assert_eq!(b.rope().to_string(), expected, "{input}");
        }
    }
    #[test]
    fn nested_fields_and_parent_mirrors_track_unicode_and_reverse_navigation() {
        let store = super::super::store::DEFAULT.replace(
            "[tex]\n",
            "[tex]\nMine = [{ on = 'wrap', options = 'bA', to = '[$1] $1 ($2)$0' }]\n",
        );
        let store = SnippetStore::parse(&store).unwrap();
        let mut b = buffer("");
        let mut session = None;
        type_in(&store, &mut b, &mut session, "wrapmk//xsr");
        assert_eq!(b.rope().to_string(), r"[$\frac{x^2}{}$] $\frac{x^2}{}$ ()");
        assert!(session.as_mut().unwrap().advance(&mut b));
        type_in(&store, &mut b, &mut session, "β");
        let stops = session.as_mut().unwrap();
        assert!(stops.navigate(&mut b, true));
        assert_eq!(b.rope().slice(b.selected()), "x^2");
        assert!(stops.advance(&mut b));
        assert_eq!(b.rope().slice(b.selected()), "β");
        assert!(stops.advance(&mut b)); // Leaves the fraction.
        assert_eq!(b.rope().char(b.cursor), '$');
        assert!(stops.advance(&mut b)); // Leaves the formula.
        assert_eq!(b.rope().char(b.cursor), ']');
        assert!(stops.advance(&mut b));
        type_in(&store, &mut b, &mut session, "δ");
        assert_eq!(
            b.rope().to_string(),
            r"[$\frac{x^2}{β}$] $\frac{x^2}{β}$ (δ)"
        );
        let stops = session.as_mut().unwrap();
        assert!(stops.advance(&mut b));
        assert!(stops.finished());
        assert_eq!(b.cursor, b.len());
    }
    #[test]
    fn balanced_fraction_is_a_single_undo_transaction() {
        let store = SnippetStore::shipped();
        let mut b = buffer("$λ + (a + (b + c))");
        let mut session = None;
        type_in(&store, &mut b, &mut session, "/");
        assert_eq!(b.rope().to_string(), r"$λ + \frac{a + (b + c)}{}");
        assert_eq!(b.cursor, b.len() - 1);
        b.undo();
        assert_eq!(b.rope().to_string(), "$λ + (a + (b + c))/");
        b.redo();
        assert_eq!(b.rope().to_string(), r"$λ + \frac{a + (b + c)}{}");
        for text in ["(x)/", "$x)/", "$a\n(b))/"] {
            assert!(store.expand(&mut buffer(text), true).is_none());
        }
    }
    #[test]
    fn visual_defaults_mirrors_and_quoted_flags() {
        let store = SnippetStore::parse(
            "[tex]\nx = [{ on = 'wrap', options = 'w', to = '# ${VISUAL} ${1:été}/$1/$0' }]",
        )
        .unwrap();
        let mut b = buffer("wrapαβ");
        let changes = b.trace_mutations();
        b.move_to(4, true);
        let mut stops = store.expand(&mut b, false).unwrap();
        assert_eq!(b.rope().to_string(), "# αβ été/été/");
        b.insert("新", 4);
        assert!(stops.sync(&mut b));
        assert_eq!(b.rope().to_string(), "# αβ 新/新/");
        let edits = changes.try_iter().collect::<Vec<_>>();
        assert_eq!(edits.len(), 3);
        assert_eq!(edits[0].2, 0..6);
        assert_eq!(edits[2].3, "新");
        assert!(
            edits
                .iter()
                .all(|edit| edit.0 == crate::editor::buffer::MutationOrigin::LocalUser)
        );
        b.undo();
        assert_eq!(b.rope().to_string(), "# αβ été/été/");
        b.undo();
        assert_eq!(b.rope().to_string(), "wrapαβ");
        assert!(store.expand(&mut buffer("xwrap"), false).is_none());
        let mut b = buffer("wrap");
        store.expand(&mut b, false).unwrap();
        assert_eq!(b.rope().to_string(), "#  été/été/");
    }
    #[test]
    fn vim_insert_and_escape_and_disabled_snippets() {
        let store = SnippetStore::shipped();
        let mut vim = VimKeyHandler::default();
        let mut b = buffer("");
        let mut session = None;
        let mut config = Config::default();
        handle(
            &mut vim,
            &egui::Event::Text("imkxsr".into()),
            &mut b,
            &config,
            &store,
            &mut session,
        );
        assert_eq!(b.rope().to_string(), "$x^2$");
        assert!(session.is_some());
        handle(
            &mut vim,
            &egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            },
            &mut b,
            &config,
            &store,
            &mut session,
        );
        assert_eq!(vim.mode, VimMode::Normal);
        assert!(session.is_none());
        handle(
            &mut vim,
            &egui::Event::Text("u".into()),
            &mut b,
            &config,
            &store,
            &mut session,
        );
        assert_eq!(b.rope().to_string(), "$xsr$");
        config.modules.set(crate::modules::Module::Snippets, false);
        handle(
            &mut StandardKeyHandler::default(),
            &egui::Event::Text("sr".into()),
            &mut b,
            &config,
            &store,
            &mut session,
        );
        assert_eq!(b.rope().to_string(), "$xsrsr$");
    }
    #[test]
    fn image_path_initializes_an_editable_label() {
        let mut b = buffer("img");
        let mut session = SnippetStore::shipped().expand(&mut b, false).unwrap();
        assert_eq!(b.rope().slice(b.selected()), "images/image.png");
        b.replace(b.selected(), "images/plot.png");
        for _ in 0..3 {
            assert!(session.advance(&mut b));
        }
        assert_eq!(b.rope().slice(b.selected()), "plot");
        b.replace(b.selected(), "alternate");
        assert!(session.advance(&mut b));
        assert!(b.rope().to_string().contains("images/plot.png"));
    }
    fn pixels() -> arboard::ImageData<'static> {
        arboard::ImageData {
            width: 1,
            height: 1,
            bytes: vec![1, 2, 3, 255].into(),
        }
    }
    #[test]
    fn deferred_image_and_mirrored_fields() {
        let root = tempfile::tempdir().unwrap();
        let mut b = DocumentBuffer::new(None, BufferKind::Document, "a\r\nb");
        let mut f = Figure::insert(
            &mut b,
            root.path(),
            &Config::default(),
            &Strings::default(),
            pixels(),
        );
        assert!(b.rope().slice(b.selected()).to_string().starts_with("img_"));
        f.select(&mut b);
        b.replace(b.selected(), "figures/plot");
        assert!(f.sync(&mut b));
        assert!(b.rope().to_string().contains(r"\label{fig:plot}"));
        assert!(!root.path().join("figures").exists());
        let mut stops = f.commit(&mut b).unwrap();
        assert_eq!(
            image::open(root.path().join("figures/plot.png"))
                .unwrap()
                .to_rgba8()
                .as_raw(),
            &[1, 2, 3, 255]
        );
        assert_eq!(b.rope().slice(b.selected()), "0.5");
        assert!(
            b.rope()
                .to_string()
                .contains(r"width=0.5\linewidth]{figures/plot.png}")
        );
        b.replace(b.selected(), "3cm");
        assert!(stops.advance(&mut b));
        assert_eq!(b.rope().slice(b.selected()), "Caption");
        assert!(stops.advance(&mut b));
        assert_eq!(b.rope().slice(b.selected()), "plot");
        assert!(stops.advance(&mut b));
        assert_eq!(b.rope().slice(b.cursor..), "a\r\nb");
    }
    #[test]
    fn pictures_pasted_in_typst_and_markdown() {
        for (name, finished) in [
            (
                "a.typ",
                "#figure(\n    image(\"figs/ação.png\", width: 50%),\n    caption: [Caption],\n) <fig:ação>",
            ),
            ("a.md", "![Caption](figs/ação.png){width=50%}"),
        ] {
            let root = tempfile::tempdir().unwrap();
            let path = root.path().join(name);
            let mut b = DocumentBuffer::new(Some(path), BufferKind::Document, "");
            let (c, s) = (Config::default(), Strings::default());
            let mut f = Figure::insert(&mut b, root.path(), &c, &s, pixels());
            f.select(&mut b);
            b.replace(b.selected(), "figs/ação");
            assert!(f.sync(&mut b));
            let mut stops = f.commit(&mut b).unwrap();
            assert_eq!(b.rope().to_string(), finished);
            let mut seen = vec![b.rope().slice(b.selected()).to_string()];
            assert!(stops.advance(&mut b));
            seen.push(b.rope().slice(b.selected()).to_string());
            seen.sort();
            assert_eq!(seen, ["50%", "Caption"]);
        }
    }
    #[test]
    fn cancel_restores_selection_and_writes_nothing() {
        let root = tempfile::tempdir().unwrap();
        let mut b = DocumentBuffer::new(None, BufferKind::Document, "original");
        let changes = b.trace_mutations();
        b.move_to(4, true);
        let f = Figure::insert(
            &mut b,
            root.path(),
            &Config::default(),
            &Strings::default(),
            pixels(),
        );
        f.cancel(&mut b);
        use crate::editor::buffer::MutationOrigin::*;
        assert_eq!(changes.try_recv().unwrap().0, LocalUser);
        let (origin, revision, _, text) = changes.try_recv().unwrap();
        assert_eq!((origin, revision, text.as_str()), (Rollback, 2, "original"));
        assert_eq!(b.rope().slice(b.selected()), "orig");
        assert!(!b.dirty);
        assert_eq!(root.path().read_dir().unwrap().count(), 0);
    }

    fn pending(b: &mut DocumentBuffer, root: &Path) -> Figure {
        let mut f = Figure::insert(b, root, &Config::default(), &Strings::default(), pixels());
        f.select(b);
        b.replace(b.selected(), "images/a.png");
        assert!(f.sync(b));
        f
    }
    #[test]
    fn conflict_rename_tracks_only_new_files() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        std::fs::create_dir(root.join("images")).unwrap();
        for name in ["a.png", "a_1.png"] {
            std::fs::write(root.join("images").join(name), "original").unwrap();
        }
        let mut b = DocumentBuffer::new(None, BufferKind::Document, "");
        let mut f = pending(&mut b, root);
        assert_eq!(
            f.commit(&mut b).err().unwrap().kind(),
            io::ErrorKind::AlreadyExists
        );
        let conflict = f.conflict(&b).unwrap();
        assert_eq!(conflict.filename, "a_2.png");
        assert!(f.resolve(&mut b, Some("a_1.png"), false).is_err());
        assert!(f.resolve(&mut b, Some("../unsafe"), false).is_err());
        f.resolve(&mut b, Some(&conflict.filename), false).unwrap();
        assert_eq!(b.rope().slice(b.selected()), "0.5");
        assert!(b.rope().to_string().contains(r"\label{fig:a_2}"));
        assert!(b.rope().to_string().contains("images/a_2.png"));
        assert_eq!(b.session_created_images.len(), 1);
        b.discard_images().unwrap();
        assert!(!root.join("images/a_2.png").exists());
        assert_eq!(
            std::fs::read(root.join("images/a.png")).unwrap(),
            b"original"
        );
        assert_eq!(
            std::fs::read(root.join("images/a_1.png")).unwrap(),
            b"original"
        );
    }
    #[test]
    fn overwrite_is_not_owned_by_the_buffer() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        std::fs::create_dir(root.join("images")).unwrap();
        let path = root.join("images/a.png");
        std::fs::write(&path, "original").unwrap();
        let mut b = DocumentBuffer::new(None, BufferKind::Document, "");
        let mut f = pending(&mut b, root);
        f.resolve(&mut b, None, true).unwrap();
        assert_eq!(b.rope().slice(b.selected()), "0.5");
        assert!(b.session_created_images.is_empty());
        b.discard_images().unwrap();
        assert_eq!(
            image::open(path).unwrap().to_rgba8().as_raw(),
            &[1, 2, 3, 255]
        );
    }
    #[test]
    fn save_promotes_references_and_removes_undone_images() {
        for keep in [true, false] {
            let tmp = tempfile::tempdir().unwrap();
            let root = tmp.path();
            let mut b = DocumentBuffer::new(None, BufferKind::Document, "");
            pending(&mut b, root).commit(&mut b).unwrap();
            if !keep {
                b.undo();
                b.undo();
            }
            assert!(b.save_to(root.join("missing/main.tex")).is_err());
            assert_eq!(b.session_created_images.len(), 1);
            b.save_to(root.join("main.tex")).unwrap();
            assert!(b.session_created_images.is_empty());
            b.discard_images().unwrap();
            assert_eq!(root.join("images/a.png").exists(), keep);
        }
    }
}
