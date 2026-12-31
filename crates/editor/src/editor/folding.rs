//! Which lines appear: the folds and what Fast Mode hides.
//!
//! The idea: the screen does not show the text, it shows a projection of it, a list of
//! gaps between what is seen. Every calculation between a line of the text and a line of
//! the screen goes through it. Typing in a paragraph does not change the folds, and then
//! they are not computed again. In: the text. Out: `Projection`.
use crate::modules::Module;

#[cfg(test)]
use super::buffer::BufferKind;
use super::buffer::DocumentBuffer;
use crate::format::Format;
use regex::Regex;
use std::{
    collections::BTreeMap,
    sync::{Arc, LazyLock},
};
static HEADING: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^\s*\\(part|chapter|section|subsection|subsubsection|subsubsubsection|subsubsubsubsection|end\{document\})(?:\*?[\s\[{]|$)",
    )
    .unwrap()
});
fn literal_ends(text: &str, end: &str) -> bool {
    // A percent sign is a letter in a listing, but comments out what closes a TikZ.
    let Some((before, _)) = text.split_once(end) else {
        return false;
    };
    if end == r"\end{lstlisting}" {
        return true;
    }
    let mut escaped = false;
    for ch in before.chars() {
        if ch == '%' && !escaped {
            return false;
        }
        escaped = ch == '\\' && !escaped;
    }
    true
}
#[derive(Clone, PartialEq)]
pub(super) struct FoldOptions {
    levels: [bool; 7],
    comments: bool,
    listings: bool,
    tikz: bool,
    math: bool,
    figures: bool,
}
impl Default for FoldOptions {
    fn default() -> Self {
        Self::from(&crate::config::Config::default())
    }
}
impl From<&crate::config::Config> for FoldOptions {
    fn from(c: &crate::config::Config) -> Self {
        let awake = |on| on && c.has(Module::Folding);
        Self {
            levels: [
                awake(c.fold_part),
                awake(c.fold_chapter),
                awake(c.fold_section),
                awake(c.fold_subsection),
                awake(c.fold_subsubsection),
                awake(c.fold_subsubsubsection),
                awake(c.fold_subsubsubsubsection),
            ],
            comments: awake(c.fold_comments),
            listings: awake(c.fold_listings),
            tikz: awake(c.fold_tikz && c.has(Module::Tikz)),
            math: awake(c.fold_math),
            figures: awake(c.fold_figures),
        }
    }
}
impl DocumentBuffer {
    pub fn configure_folds(&mut self, c: &crate::config::Config) {
        let options = FoldOptions::from(c);
        if options != self.fold_options {
            self.fold_options = options;
            self.fold_cache = None;
            if !self.collapsed.is_empty() {
                let folds = self.cached_folds();
                self.collapsed.retain(|l| folds.contains_key(l));
            }
        }
    }
    pub fn folds(&self) -> BTreeMap<usize, usize> {
        let options = &self.fold_options;
        let mut environments: Vec<(String, usize)> = Vec::new();
        let mut ranges = BTreeMap::new();
        if self.format() != Format::Latex {
            return self.heading_folds();
        }
        let mut preamble = None;
        let mut last_content = None;
        let mut banner_start = None;
        let mut comments = None;
        let mut stack: Vec<(usize, usize)> = Vec::new();
        let mut literal: Option<(usize, String)> = None;
        for (line, text) in self.rope().lines().enumerate() {
            let text = std::borrow::Cow::from(text);
            let previous = last_content;
            let trimmed = text.trim();
            if options.comments && literal.is_none() && trimmed.starts_with('%') {
                let start = *comments.get_or_insert(line);
                if line > start {
                    ranges.insert(start, line);
                }
            } else {
                comments = None;
            }
            if trimmed.is_empty() {
                continue;
            }
            last_content = Some(line);
            if let Some((start, end)) = &literal {
                if literal_ends(&text, end) {
                    if (end == r"\end{lstlisting}" && options.listings)
                        || (end == r"\end{tikzpicture}" && options.tikz)
                        || (end == r"\end{comment}" && options.comments)
                    {
                        ranges.insert(*start, line);
                    }
                    literal = None;
                }
                continue;
            }
            if let Some(comment) = trimmed.strip_prefix('%') {
                let border = comment.trim();
                if banner_start.is_none()
                    && border.len() >= 3
                    && border
                        .bytes()
                        .all(|c| matches!(c, b'=' | b'-' | b'*' | b'%' | b'_' | b'#' | b'~' | b' '))
                {
                    banner_start = previous;
                }
                continue;
            }
            let before_banner = banner_start.take();
            if !trimmed.starts_with('\\') {
                continue;
            }
            if let Some(env) = crate::latex::LITERAL_ENVIRONMENTS
                .into_iter()
                .chain(["tikzpicture"])
                .find(|env| {
                    trimmed
                        .strip_prefix(r"\begin{")
                        .and_then(|s| s.strip_prefix(env))
                        .is_some_and(|s| s.starts_with('}'))
                })
            {
                let end = format!(r"\end{{{env}}}");
                if !literal_ends(&text, &end) {
                    literal = Some((line, end));
                }
                continue;
            }
            if let Some((name, rest)) = trimmed
                .strip_prefix(r"\begin{")
                .and_then(|s| s.split_once('}'))
            {
                if name == "document" && preamble.is_none() {
                    preamble = Some(line);
                }
                let base = name.trim_end_matches('*');
                if (options.math && crate::latex::display_math(name)
                    || options.figures
                        && matches!(
                            base,
                            "table" | "figure" | "tabular" | "tabularx" | "longtable"
                        ))
                    && !rest.contains(&format!(r"\end{{{name}}}"))
                {
                    environments.push((name.into(), line));
                }
            } else if let Some((name, _)) = trimmed
                .strip_prefix(r"\end{")
                .and_then(|s| s.split_once('}'))
                && let Some(i) = environments.iter().rposition(|(v, _)| v == name)
            {
                ranges.insert(environments[i].1, line);
                environments.truncate(i);
            }
            let Some(c) = HEADING.captures(&text) else {
                continue;
            };
            let level = match &c[1] {
                "part" => 1,
                "chapter" => 2,
                "section" => 3,
                "subsection" => 4,
                "subsubsection" => 5,
                "subsubsubsection" => 6,
                "subsubsubsubsection" => 7,
                _ => 0,
            };
            let previous = if level > 0 {
                before_banner.or(previous)
            } else {
                previous
            };
            while stack.last().is_some_and(|&(_, l)| l >= level) {
                let (start, _) = stack.pop().unwrap();
                if let Some(end) = previous
                    && end > start
                {
                    ranges.insert(start, end);
                }
            }
            if level > 0 && options.levels[level - 1] {
                stack.push((line, level));
            }
        }
        let last = last_content.unwrap_or(0);
        for (start, _) in stack {
            if last > start {
                ranges.insert(start, last);
            }
        }
        if let Some(line) = preamble.filter(|&line| line > 1) {
            ranges.insert(0, line - 1);
        }
        ranges
    }
    /// The titles of Markdown and Typst, up to the next of the same height, and the code
    /// blocks.
    fn heading_folds(&self) -> BTreeMap<usize, usize> {
        let format = self.format();
        let mut ranges = BTreeMap::new();
        if !matches!(format, Format::Markdown | Format::Typst) {
            return ranges;
        }
        let code = super::syntax::code_lines(self.rope(), format);
        if self.fold_options.listings {
            ranges.extend(code.iter().map(|lines| (lines.start, lines.end - 1)));
        }
        let mut stack: Vec<(usize, usize)> = Vec::new();
        let mut last = 0;
        for (line, text) in self.rope().lines().enumerate() {
            let text = std::borrow::Cow::from(text);
            if text.trim().is_empty() {
                continue;
            }
            let is_code = code.iter().any(|lines| lines.contains(&line));
            if let Some(depth) = crate::format::heading(&text, format).filter(|_| !is_code) {
                while let Some((start, _)) = stack.pop_if(|(_, other)| *other >= depth) {
                    if last > start {
                        ranges.insert(start, last);
                    }
                }
                // `#` is a section, as in the levels of LaTeX.
                let level = (depth + 1).min(6);
                if self.fold_options.levels[level] {
                    stack.push((line, depth));
                }
            }
            last = line;
        }
        for (start, _) in stack {
            if last > start {
                ranges.insert(start, last);
            }
        }
        ranges
    }
    // Editing common text does not change the folds nor the separators. Care with blank
    // lines, comment bands and the end of literal environments.
    pub(super) fn ordinary_line(&self, line: usize) -> bool {
        let text = std::borrow::Cow::from(self.rope().line(line));
        let body = text.trim_start();
        !body.is_empty()
            && !body.starts_with(['%', '\\'])
            && !body.contains(r"\end{")
            && (self.is_latex() || !body.starts_with(['#', '=', '`', '~', '-']))
    }
    pub(super) fn cached_folds(&mut self) -> Arc<BTreeMap<usize, usize>> {
        if let Some((source, map)) = &self.fold_cache
            && self.same_revision(source)
        {
            return map.clone();
        }
        let map = Arc::new(self.folds());
        self.fold_cache = Some((self.rope().clone(), map.clone()));
        map
    }
    pub fn toggle_fold(&mut self) {
        let line = self.line();
        if let Some((&start, _)) = self
            .cached_folds()
            .range(..=line)
            .rev()
            .find(|&(_, end)| *end >= line)
            && !self.collapsed.remove(&start)
        {
            self.collapsed.insert(start);
            self.move_to(self.line_end(start), false);
        }
    }
    pub fn fold_all(&mut self) {
        let folds = self.cached_folds();
        self.collapsed = folds.keys().copied().collect();
        if let Some((&start, _)) = folds
            .iter()
            .find(|&(a, b)| *a < self.line() && self.line() <= *b)
        {
            self.move_to(self.line_end(start), false);
        }
    }
}
// In a folded title, the last character in sight comes before the hidden body.

#[derive(Clone, PartialEq, Eq)]
pub struct Gap {
    start: usize,
    end: usize,
    display: usize,
    line: usize,
    last: usize,
    projected: usize,
    preview: bool,
}
#[derive(Clone)]
pub struct Projection {
    // A list line half code, half drawing. It has as many characters as the one of the
    // text.
    pub inline_item: Option<(usize, Arc<str>)>,
    pub folds: Arc<BTreeMap<usize, usize>>,
    pub gaps: Arc<Vec<Gap>>,
    base: usize,
    length: usize,
    pub preview: bool,
}
impl Projection {
    pub fn new(b: &mut DocumentBuffer) -> Self {
        let folds = b.cached_folds();
        let cursor = b.line();
        b.collapsed.retain(|start| {
            folds
                .get(start)
                .is_some_and(|end| cursor <= *start || cursor > *end)
        });
        let mut view = Self {
            inline_item: None,
            folds,
            gaps: Arc::default(),
            base: 0,
            length: b.len(),
            preview: false,
        };
        for &line in &b.collapsed {
            if view.gaps.last().is_some_and(|g| line <= g.last) {
                continue;
            }
            let last = view.folds[&line];
            Arc::make_mut(&mut view.gaps).push(Gap {
                start: b.line_end(line),
                end: b.line_end(last),
                display: 0,
                line,
                last,
                projected: 0,
                preview: false,
            });
        }
        view.index();
        view
    }
    /// The whole text, with no fold closed: paper has none.
    pub fn unfolded(b: &mut DocumentBuffer) -> Self {
        Self {
            inline_item: None,
            folds: b.cached_folds(),
            gaps: Arc::default(),
            base: 0,
            length: b.len(),
            preview: false,
        }
    }
    fn index(&mut self) {
        let (mut chars, mut lines) = (0, 0);
        for gap in Arc::make_mut(&mut self.gaps) {
            gap.display = gap.start - chars;
            gap.projected = gap.line - lines;
            chars += gap.end - gap.start;
            lines += gap.last - gap.line;
        }
    }
    pub fn overlaps_fold(&self, first: usize, last: usize) -> bool {
        self.gaps
            .get(self.gaps.partition_point(|g| g.last < first))
            .is_some_and(|g| g.line <= last)
    }
    // Only the folds and the preamble remove line breaks. The other drawn lines keep
    // their cursor position, even in the middle of a block.
    pub fn reserve(
        &mut self,
        bounds: &[(usize, usize)],
        blocks: impl IntoIterator<Item = (usize, usize, bool)>,
    ) {
        let gaps = Arc::make_mut(&mut self.gaps);
        for (first, end_line, collapse) in blocks {
            for line in first..=if collapse { first } else { end_line } {
                let last = if collapse { end_line } else { line };
                let start = bounds[line].0 + 1;
                let end = bounds[last].1;
                if start <= end {
                    gaps.push(Gap {
                        line,
                        last,
                        start,
                        end,
                        display: 0,
                        projected: 0,
                        preview: true,
                    });
                }
            }
        }
        gaps.sort_by_key(|gap| gap.start);
        self.index();
    }
    pub fn display_line(&self, line: usize) -> usize {
        let index = self.gaps.partition_point(|g| g.line < line);
        if index == 0 {
            return line;
        }
        let g = &self.gaps[index - 1];
        g.projected + line.saturating_sub(g.last)
    }
    pub fn source_line(&self, line: usize) -> usize {
        Self::source_line_in(&self.gaps, line)
    }
    pub(super) fn source_line_in(gaps: &[Gap], line: usize) -> usize {
        let index = gaps.partition_point(|g| g.projected < line);
        if index == 0 {
            return line;
        }
        let g = &gaps[index - 1];
        g.last + (line - g.projected)
    }
    pub fn line_text(&self, b: &DocumentBuffer, line: usize) -> String {
        let gap = self
            .gaps
            .binary_search_by_key(&line, |g| g.line)
            .ok()
            .map(|idx| &self.gaps[idx]);
        let mut text =
            if let Some((_, text)) = self.inline_item.as_ref().filter(|(row, _)| *row == line) {
                text.to_string()
            } else if gap.is_some_and(|g| g.preview) {
                " ".to_owned()
            } else {
                b.rope()
                    .slice(b.rope().line_to_char(line)..b.line_end(line))
                    .to_string()
            };
        let last = gap.map_or(line, |g| g.last);
        if b.rope().get_char(b.line_end(last)) == Some('\r') {
            text.push('\r');
        }
        text
    }
    #[cfg(test)]
    fn text(&self, b: &DocumentBuffer) -> String {
        (0..self.display_line(b.rope().len_lines()))
            .map(|i| self.line_text(b, self.source_line(i)))
            .collect::<Vec<_>>()
            .join("\n")
    }
    fn global(&self, i: usize) -> usize {
        let index = self.gaps.partition_point(|g| g.start < i);
        if index == 0 {
            return i;
        }
        let gap = &self.gaps[index - 1];
        gap.display + i.saturating_sub(gap.end)
    }
    pub fn window(&mut self, start: usize, len: usize) {
        self.base = self.global(start);
        self.length = len;
    }
    pub fn contains(&self, i: usize) -> bool {
        (self.base..=self.base + self.length).contains(&self.global(i))
    }
    pub fn visible(&self, i: usize) -> usize {
        self.global(i).saturating_sub(self.base).min(self.length)
    }
    pub fn source(&self, i: usize) -> usize {
        let i = i + self.base;
        let index = self.gaps.partition_point(|g| g.display < i);
        if index == 0 {
            return i;
        }
        let gap = &self.gaps[index - 1];
        gap.end + (i - gap.display)
    }
    pub fn hidden(&self, i: usize) -> bool {
        let index = self.gaps.partition_point(|gap| gap.start < i);
        !self.contains(i)
            || (index > 0 && i <= self.gaps[index - 1].end)
            || self
                .gaps
                .get(index)
                .is_some_and(|g| g.preview && g.start.saturating_sub(1) <= i)
    }
}
#[test]
fn preamble_ends_before_document() {
    let mut b = DocumentBuffer::new(
        None,
        BufferKind::Document,
        "% \\begin{document}\n\\documentclass{article}\n\n\\begin{document}\nbody",
    );
    assert_eq!(b.folds().get(&0), Some(&2));
    b.move_to(21, false);
    b.toggle_fold();
    assert!(b.collapsed.contains(&0));
    assert_eq!(Projection::new(&mut b).display_line(3), 1);
}

#[test]
fn nested_projection() {
    let mut b = DocumentBuffer::new(
        None,
        BufferKind::Document,
        "\\section*{A}\r\nα\r\n\\subsection{B}\r\ntext\r\n\\section{C}\r\nmore\r\n\\end{document}",
    );
    b.fold_all();
    let view = Projection::new(&mut b);
    assert_eq!(
        view.text(&b),
        "\\section*{A}\r\n\\section{C}\r\n\\end{document}"
    );
    for i in 0..=view.text(&b).chars().count() {
        assert_eq!(view.visible(view.source(i)), i);
    }
}

#[test]
fn changing_fold_categories_invalidates_cached_ranges() {
    let mut b = DocumentBuffer::new(
        None,
        BufferKind::Document,
        "\\section{First}\n\\begin{align*}\nx\n\\end{align*}\n\\begin{comment}\ny\n\\end{comment}",
    );
    b.fold_all();
    assert!(b.collapsed.contains(&0));
    b.configure_folds(&crate::config::Config {
        fold_section: false,
        fold_math: true,
        fold_comments: true,
        ..Default::default()
    });
    assert_eq!(b.collapsed.iter().copied().collect::<Vec<_>>(), [4]);
    assert_eq!(*b.cached_folds(), BTreeMap::from([(1, 3), (4, 6)]));
}
#[test]
fn independent_deep_headings_and_comment_blocks() {
    let mut b = DocumentBuffer::new(
        None,
        BufferKind::Document,
        "\\subsubsection{A}\n\\subsubsubsection{B}\n\\subsubsubsubsection{C}\n% one\n% two\nbody",
    );
    b.configure_folds(&crate::config::Config {
        fold_subsubsubsection: false,
        ..Default::default()
    });
    assert_eq!(b.folds(), BTreeMap::from([(0, 5), (2, 5), (3, 4)]));
}
#[test]
fn literal_folds_and_preview_offsets() {
    let mut b = DocumentBuffer::new(
        None,
        BufferKind::Document,
        "a\n\\begin{lstlisting}\n\\section{ignored}\n\\end{lstlisting}\n\\begin{tikzpicture}\nx\n\\end{tikzpicture}\nafter",
    );
    assert_eq!(b.folds(), BTreeMap::from([(1, 3), (4, 6)]));
    b.move_to(b.len(), false);
    b.fold_all();
    let mut view = Projection::new(&mut b);
    view.reserve(&[(0, 1)], [(0, 0, false)]);
    assert_eq!(view.source(view.visible(b.cursor)), b.cursor);
    assert!(!view.text(&b).contains("ignored"));
}

#[test]
fn separator_lines_remain_outside_nested_folds() {
    let mut b = DocumentBuffer::new(
        None,
        BufferKind::Document,
        "\\section{A}\r\n\\subsection{B}\r\nbody\r\n  \r\n\r\n\\section*{C}",
    );
    assert_eq!(b.folds(), BTreeMap::from([(0, 2), (1, 2)]));
    b.fold_all();
    assert_eq!(
        Projection::new(&mut b).text(&b),
        "\\section{A}\r\n  \r\n\r\n\\section*{C}"
    );
}

#[test]
fn crlf_section_banner_and_separator_stay_visible() {
    let text = "\\section{First}\r\nBody\r\n\r\n \t\r\n% ====\r\n\\section{Next}\r\nMore\r\n\r\n\\end{document}";
    let mut b = DocumentBuffer::new(None, BufferKind::Document, text);
    assert_eq!(b.folds(), BTreeMap::from([(0, 1), (5, 6)]));
    b.toggle_fold();
    let view = Projection::new(&mut b);
    assert_eq!(
        view.text(&b),
        "\\section{First}\r\n\r\n \t\r\n% ====\r\n\\section{Next}\r\nMore\r\n\r\n\\end{document}"
    );
    for line in 2..=5 {
        let offset = b.rope().line_to_char(line);
        assert!(!view.hidden(offset));
        assert_eq!(view.source(view.visible(offset)), offset);
    }
}
#[test]
fn banner_and_fold_follow_blank_line_edits() {
    for nl in ["\n", "\r\n"] {
        let text = [r"\section{A}", "body", "%=====", r"\section{B}", "second"].join(nl);
        let mut b = DocumentBuffer::new(None, BufferKind::Document, &text);
        b.fold_all();
        let before = [r"\section{A}", "%=====", r"\section{B}"].join(nl);
        assert_eq!(Projection::new(&mut b).text(&b), before);
        let start = b.line_end(2);
        b.replace(start..start, nl);
        let view = Projection::new(&mut b);
        assert_eq!(
            view.text(&b),
            [r"\section{A}", "%=====", "", r"\section{B}"].join(nl)
        );
        for (display, line) in [0, 2, 3, 4].into_iter().enumerate() {
            assert_eq!(view.source_line(display), line);
            assert_eq!(view.display_line(line), display);
        }
        b.undo();
        assert_eq!(Projection::new(&mut b).text(&b), before);
        b.redo();
        b.replace(start..start + nl.len(), "");
        assert_eq!(Projection::new(&mut b).text(&b), before);
    }
}

#[test]
fn decorative_banners_survive_nested_folds() {
    for border in ["% ----", "% ****", "% ===="] {
        let text = format!(
            "\\chapter{{A}}\n\\section{{A}}\nBody\n% trailing note\n\n{border}\n% Next chapter\n{border}\n\\chapter*{{B}}"
        );
        let b = DocumentBuffer::new(None, BufferKind::Document, &text);
        assert_eq!(b.folds(), BTreeMap::from([(0, 3), (1, 3), (5, 7)]));
    }
}

#[test]
fn headings_of_markdown_and_typst_fold() {
    let text = "# Ação\n\ntexto\n## B\n```\n# não\n```\n\n# 🙂\nfim\n";
    let b = DocumentBuffer::new(Some("a.md".into()), BufferKind::Document, text);
    assert_eq!(b.folds(), BTreeMap::from([(0, 6), (3, 6), (4, 6), (8, 9)]));
    let b = DocumentBuffer::new(
        Some("a.typ".into()),
        BufferKind::Document,
        "= A\nx\n== B\ny",
    );
    assert_eq!(b.folds(), BTreeMap::from([(0, 3), (2, 3)]));
}
