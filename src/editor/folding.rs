use super::buffer::{BufferKind, DocumentBuffer};
use regex::Regex;
use std::{collections::BTreeMap, sync::LazyLock};
static HEADING: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^\s*\\(part|chapter|section|subsection|subsubsection|end\{document\})(?:\*?[\s\[{]|$)",
    )
    .unwrap()
});
impl DocumentBuffer {
    pub fn folds(&self) -> BTreeMap<usize, usize> {
        let mut ranges = BTreeMap::new();
        if self.kind != BufferKind::Tex {
            return ranges;
        }
        let mut last_content = None;
        let mut banner_start = None;
        let mut stack: Vec<(usize, usize)> = Vec::new();
        let mut literal: Option<(usize, String)> = None;
        for (line, text) in self.rope.lines().enumerate() {
            let text = std::borrow::Cow::from(text);
            let previous = last_content;
            let trimmed = text.trim();
            if trimmed.is_empty() {
                continue;
            }
            last_content = Some(line);
            if let Some((start, end)) = &literal {
                if text.contains(end) {
                    ranges.insert(*start, line);
                    literal = None;
                }
                continue;
            }
            if let Some(comment) = trimmed.strip_prefix('%') {
                let border = comment.trim();
                if previous.is_some_and(|last| line > last + 1)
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
            if let Some(env) = ["lstlisting", "tikzpicture"]
                .into_iter()
                .find(|env| text.trim_start().starts_with(&format!(r"\begin{{{env}}}")))
            {
                let end = format!(r"\end{{{env}}}");
                if !text.contains(&end) {
                    literal = Some((line, end));
                }
                continue;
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
            if level > 0 {
                stack.push((line, level));
            }
        }
        let last = last_content.unwrap_or(0);
        for (start, _) in stack {
            if last > start {
                ranges.insert(start, last);
            }
        }
        ranges
    }
    pub fn toggle_fold(&mut self) {
        let line = self.line();
        if let Some((&start, _)) = self
            .folds()
            .range(..=line)
            .rev()
            .find(|&(_, end)| *end >= line)
        {
            if !self.collapsed.remove(&start) {
                self.collapsed.insert(start);
                self.move_to(self.line_end(start), false);
            }
        }
    }
    pub fn fold_all(&mut self) {
        let folds = self.folds();
        self.collapsed = folds.keys().copied().collect();
        if let Some((&start, _)) = folds
            .iter()
            .find(|&(a, b)| *a < self.line() && self.line() <= *b)
        {
            self.move_to(self.line_end(start), false);
        }
    }
}
// At a collapsed heading, the last visible character precedes the hidden body.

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
pub struct Projection {
    pub folds: std::sync::Arc<BTreeMap<usize, usize>>,
    pub gaps: Vec<Gap>,
    base: usize,
    length: usize,
}
impl Projection {
    pub fn new(b: &mut DocumentBuffer) -> Self {
        let folds = if let Some((source, map)) = &b.fold_cache
            && b.same_revision(source)
        {
            map.clone()
        } else {
            let map = std::sync::Arc::new(b.folds());
            b.fold_cache = Some((b.rope.clone(), map.clone()));
            map
        };
        let cursor = b.line();
        b.collapsed.retain(|start| {
            folds
                .get(start)
                .is_some_and(|end| cursor <= *start || cursor > *end)
        });
        let mut view = Self {
            folds,
            gaps: vec![],
            base: 0,
            length: b.len(),
        };
        for &line in &b.collapsed {
            if view.gaps.last().is_some_and(|g| line <= g.last) {
                continue;
            }
            let last = view.folds[&line];
            view.gaps.push(Gap {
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
    fn index(&mut self) {
        let (mut chars, mut lines) = (0, 0);
        for gap in &mut self.gaps {
            gap.display = gap.start - chars;
            gap.projected = gap.line - lines;
            chars += gap.end - gap.start;
            lines += gap.last - gap.line;
        }
    }
    pub fn reserve(&mut self, b: &DocumentBuffer, blocks: &[(usize, usize)]) {
        if blocks.is_empty() {
            return;
        }
        for &(line, last) in blocks {
            let start = b.rope.line_to_char(line) + 1;
            let end = b.line_end(last);
            if start <= end {
                self.gaps.push(Gap {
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
        self.gaps.sort_by_key(|gap| gap.start);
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
        let index = self.gaps.partition_point(|g| g.projected < line);
        if index == 0 {
            return line;
        }
        let g = &self.gaps[index - 1];
        g.last + (line - g.projected)
    }
    pub fn line_text(&self, b: &DocumentBuffer, line: usize) -> String {
        let gap = self
            .gaps
            .binary_search_by_key(&line, |g| g.line)
            .ok()
            .map(|idx| &self.gaps[idx]);
        let mut text = if gap.is_some_and(|g| g.preview) {
            " ".to_owned()
        } else {
            b.rope
                .slice(b.rope.line_to_char(line)..b.line_end(line))
                .to_string()
        };
        let last = gap.map_or(line, |g| g.last);
        if b.rope.get_char(b.line_end(last)) == Some('\r') {
            text.push('\r');
        }
        text
    }
    #[cfg(test)]
    fn text(&self, b: &DocumentBuffer) -> String {
        (0..self.display_line(b.rope.len_lines()))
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
        !self.contains(i) || (index > 0 && i <= self.gaps[index - 1].end)
    }
}
#[test]
fn nested_projection() {
    let mut b = DocumentBuffer::new(
        None,
        BufferKind::Tex,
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
fn literal_folds_and_preview_offsets() {
    let mut b = DocumentBuffer::new(
        None,
        BufferKind::Tex,
        "a\n\\begin{lstlisting}\n\\section{ignored}\n\\end{lstlisting}\n\\begin{tikzpicture}\nx\n\\end{tikzpicture}\nafter",
    );
    assert_eq!(b.folds(), BTreeMap::from([(1, 3), (4, 6)]));
    b.move_to(b.len(), false);
    b.fold_all();
    let mut view = Projection::new(&mut b);
    view.reserve(&b, &[(0, 0)]);
    assert_eq!(view.source(view.visible(b.cursor)), b.cursor);
    assert!(!view.text(&b).contains("ignored"));
}

#[test]
fn separator_lines_remain_outside_nested_folds() {
    let mut b = DocumentBuffer::new(
        None,
        BufferKind::Tex,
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
    let mut b = DocumentBuffer::new(None, BufferKind::Tex, text);
    assert_eq!(b.folds(), BTreeMap::from([(0, 1), (5, 6)]));
    b.toggle_fold();
    let view = Projection::new(&mut b);
    assert_eq!(
        view.text(&b),
        "\\section{First}\r\n\r\n \t\r\n% ====\r\n\\section{Next}\r\nMore\r\n\r\n\\end{document}"
    );
    for line in 2..=5 {
        let offset = b.rope.line_to_char(line);
        assert!(!view.hidden(offset));
        assert_eq!(view.source(view.visible(offset)), offset);
    }
}
#[test]
fn decorative_banners_survive_nested_folds() {
    for border in ["% ----", "% ****", "% ===="] {
        let text = format!(
            "\\chapter{{A}}\n\\section{{A}}\nBody\n% trailing note\n\n{border}\n% Next chapter\n{border}\n\\chapter*{{B}}"
        );
        let b = DocumentBuffer::new(None, BufferKind::Tex, &text);
        assert_eq!(b.folds(), BTreeMap::from([(0, 3), (1, 3)]));
    }
}
