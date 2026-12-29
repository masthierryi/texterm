//! Points out, while writing, what is not going to compile.
//!
//! The idea: few errors and certain ones, the environment that does not close, the brace
//! left over, the repeated label, instead of opinions about style. It runs off the screen
//! and the answer is valid only for the text that asked. In: the text. Out: `Diagnostic`
//! with the stretch.
#[cfg(test)]
use super::buffer::BufferKind;
use super::buffer::DocumentBuffer;
use crate::{
    i18n::Strings,
    latex::{LITERAL_ENVIRONMENTS, url_length},
};
use std::{
    ops::Range,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
/// A problem found while typing or by the compiler.
#[derive(Clone, Debug, PartialEq)]
pub struct Diagnostic {
    pub path: Option<PathBuf>,
    pub line: usize,
    pub column: usize,
    pub warning: bool,
    pub message: String,
    pub compiler: bool,
    pub length: usize,
    /// The package that `\\usepackage` has to load to solve it.
    pub package: Option<&'static str>,
}

impl Diagnostic {
    pub fn target(&self, main: Option<&Path>) -> Option<PathBuf> {
        let path = self.path.as_ref()?;
        if path.is_absolute() {
            return Some(path.clone());
        }
        let nested = main.and_then(Path::parent).map(|dir| dir.join(path));
        nested
            .map(|p| {
                if !p.is_file() && p.extension().is_none() && p.with_extension("tex").is_file() {
                    p.with_extension("tex")
                } else {
                    p
                }
            })
            .filter(|p| p.is_file() || !path.is_file())
            .or_else(|| Some(path.clone()))
    }
    pub fn position(&self, b: &DocumentBuffer) -> usize {
        let line = self.line.saturating_sub(1).min(b.rope().len_lines() - 1);
        b.line_range(line)
            .start
            .saturating_add(self.column.saturating_sub(1))
            .min(b.line_end(line))
    }
    pub fn source<'a>(&self, s: &'a Strings) -> &'a str {
        if self.compiler {
            &s.compiler_source
        } else {
            &s.lint
        }
    }
    pub fn severity<'a>(&self, s: &'a Strings) -> &'a str {
        if self.warning { &s.warning } else { &s.error }
    }

    pub fn location(&self, base: Option<&Path>) -> String {
        let file = self
            .path
            .as_deref()
            .map(|p| {
                base.and_then(|root| p.strip_prefix(root).ok())
                    .unwrap_or(p)
                    .to_string_lossy()
                    .replace('\\', "/")
            })
            .unwrap_or_default();
        if self.compiler && self.column == 1 {
            format!("{file}:{}", self.line)
        } else {
            format!("{file}:{}:{}", self.line, self.column)
        }
    }

    pub fn formatted(&self, s: &Strings, base: Option<&Path>) -> String {
        format!(
            "[{}] {}: {}",
            self.severity(s),
            self.location(base),
            self.message.trim()
        )
    }
}

type Span = Range<usize>;
#[derive(Default)]
pub struct Analyzer {
    /// Grows whenever the problems may have changed.
    pub revision: u64,
    source: Option<ropey::Rope>,
    due: Option<Instant>,
    issues: Vec<(Span, bool, String)>,
    pairs: Vec<(Span, Span)>,
}
/// The next sign that opens or closes something, from `from` on: an environment (with the
/// name), a command of one character, a whole comment, `$`, `$$` or a parenthesis.
///
/// A regular expression would say the same in one line, but it keeps the captures of each
/// parenthesis of the document: 28.7 ms to check 1 MB, against 3.8 ms like this.
fn token(text: &str, mut from: usize) -> Option<(Span, Option<&str>)> {
    let bytes = text.as_bytes();
    loop {
        from += bytes[from..].iter().position(|b| {
            matches!(
                b,
                b'\\' | b'%' | b'$' | b'{' | b'}' | b'(' | b')' | b'[' | b']'
            )
        })?;
        let rest = &text[from + 1..];
        let (length, name) = match bytes[from] {
            b'%' => (rest.find(['\r', '\n']).unwrap_or(rest.len()), None),
            b'$' => (rest.starts_with('$') as usize, None),
            b'\\' => match (environment(rest), rest.chars().next()) {
                (Some((length, name)), _) => (length, Some(name)),
                (_, None | Some('\r' | '\n')) => {
                    from += 1;
                    continue;
                }
                (_, Some(c)) => (c.len_utf8(), None),
            },
            _ => (0, None),
        };
        return Some((from..from + 1 + length, name));
    }
}

/// The size and the name in `begin{name}` or `end{name}`.
fn environment(s: &str) -> Option<(usize, &str)> {
    let after = s.strip_prefix("begin").or_else(|| s.strip_prefix("end"))?;
    let name = after.trim_start_matches([' ', '\t']).strip_prefix('{')?;
    let end = name.find(['{', '}', '%', '\r', '\n'])?;
    let is_name = end > 0 && name[end..].starts_with('}');
    is_name.then(|| (s.len() - name.len() + end + 1, &name[..end]))
}

impl Analyzer {
    pub fn update(&mut self, ctx: &egui::Context, b: &DocumentBuffer, s: &Strings) {
        if !b.is_latex() {
            if self.source.is_some() {
                *self = Self {
                    revision: self.revision + 1,
                    ..Default::default()
                };
            }
            return;
        }
        if self
            .source
            .as_ref()
            .is_none_or(|old| !old.is_instance(b.rope()))
        {
            self.source = Some(b.rope().clone());
            self.revision += 1;
            self.issues.clear();
            self.pairs.clear();
            if b.rope().len_bytes() <= 32 * 1024 {
                self.due = None;
                self.scan(b, s);
            } else {
                self.due = Some(Instant::now() + Duration::from_millis(150));
            }
        }
        if let Some(due) = self.due {
            if due > Instant::now() {
                ctx.request_repaint_after(due.saturating_duration_since(Instant::now()));
                return;
            }
            self.due = None;
            self.scan(b, s);
        }
    }
    pub fn scan(&mut self, b: &DocumentBuffer, s: &Strings) {
        self.revision += 1;
        self.pairs.clear();
        self.issues.clear();
        let text = b.rope().to_string();
        let mut environments: Vec<(&str, Span)> = Vec::new();
        let mut stacks: std::collections::HashMap<&str, Vec<Span>> = Default::default();
        // Goes on reading *after* each literal stretch. Filtering the captures of the
        // whole document would let a '%' inside \verb swallow the true closing.
        let mut cursor = 0;
        // Where the last stretch ended, in bytes and in characters: the signs come in
        // order, and counting from there costs less than asking the rope.
        let mut known = (0, 0);
        let mut chars = |byte: usize| {
            known = (byte, known.1 + text[known.0..byte].chars().count());
            known.1
        };
        while let Some((found, name)) = token(&text, cursor) {
            cursor = found.end;
            let token = &text[found.clone()];
            if let Some(length) = url_length(&text[found.start..]) {
                cursor = found.start + length;
                continue;
            }
            if token == r"\v"
                && let Some(rest) = text[found.end..].strip_prefix("erb")
            {
                let rest = rest.strip_prefix('*').unwrap_or(rest);
                if let Some(delim) = rest
                    .chars()
                    .next()
                    .filter(|c| !c.is_alphabetic() && !c.is_whitespace())
                    && let Some(end) = rest[delim.len_utf8()..]
                        .lines()
                        .next()
                        .and_then(|s| s.find(delim))
                {
                    cursor = text.len() - rest.len() + end + 2 * delim.len_utf8();
                    continue;
                }
            }
            if token.starts_with('%') {
                continue;
            }
            let span = chars(found.start)..chars(found.end);
            if let Some(name) = name {
                self.pairs.push((
                    span.end - name.chars().count() - 2..span.end - name.chars().count() - 1,
                    span.end - 1..span.end,
                ));
                if token.starts_with(r"\begin") {
                    if LITERAL_ENVIRONMENTS.contains(&name) {
                        let close = format!(r"\end{{{name}}}");
                        cursor = text[cursor..]
                            .find(&close)
                            .map_or(text.len(), |offset| cursor + offset);
                    }
                    environments.push((name, span));
                } else if let Some((open, left)) = environments.pop() {
                    if open == name {
                        self.pairs.push((left, span))
                    } else {
                        self.issues.push((
                            span,
                            false,
                            s.mismatch
                                .replace("{expected}", &format!("\\end{{{open}}}"))
                                .replace("{token}", token),
                        ))
                    }
                } else {
                    self.issues
                        .push((span, false, s.orphan.replace("{token}", token)))
                }
                continue;
            }
            let opening = match token {
                "}" => "{",
                "]" => "[",
                ")" => "(",
                r"\]" => r"\[",
                r"\)" => r"\(",
                "$" | "$$" if stacks.get(token).is_some_and(|v| !v.is_empty()) => token,
                "{" | "[" | "(" | r"\[" | r"\(" | "$" | "$$" => {
                    stacks.entry(token).or_default().push(span);
                    continue;
                }
                _ => continue,
            };
            if let Some(left) = stacks.entry(opening).or_default().pop() {
                self.pairs.push((left, span))
            } else if !matches!(token, "]" | ")") {
                self.issues
                    .push((span, false, s.orphan.replace("{token}", token)))
            }
        }
        for (_, span) in environments {
            let token = b.rope().slice(span.clone()).to_string();
            self.issues
                .push((span, false, s.unclosed.replace("{token}", &token)))
        }
        for (token, spans) in stacks {
            if matches!(token, "[" | "(") {
                continue;
            }
            for span in spans {
                self.issues
                    .push((span, token != "{", s.unclosed.replace("{token}", token)))
            }
        }
        self.issues.sort_by_key(|issue| issue.0.start);
    }
    pub fn diagnostics(&self, b: &DocumentBuffer) -> Vec<Diagnostic> {
        self.issues
            .iter()
            .map(|(span, warning, message)| {
                let line = b.rope().char_to_line(span.start);
                Diagnostic {
                    path: b.path.clone(),
                    line: line + 1,
                    column: span.start - b.line_range(line).start + 1,
                    warning: *warning,
                    message: message.clone(),
                    compiler: false,
                    length: span.len(),
                    package: None,
                }
            })
            .collect()
    }
    pub fn paint(
        &self,
        ui: &egui::Ui,
        out: &egui::text_edit::TextEditOutput,
        cursor: usize,
        view: &super::folding::Projection,
        p: crate::theme::Palette,
    ) {
        let pos = |i| {
            out.galley
                .pos_from_cursor(egui::text::CCursor::new(view.visible(i)))
                .translate(out.galley_pos.to_vec2())
        };
        let rect = |span: &Span| pos(span.start).union(pos(span.end));
        for (left, right) in &self.pairs {
            if [left, right]
                .iter()
                .any(|r| r.start <= cursor && cursor <= r.end)
            {
                for span in [left, right] {
                    if view.hidden(span.start) {
                        continue;
                    }
                    ui.painter()
                        .rect_filled(rect(span), 1., p.accent.gamma_multiply(0.3));
                }
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    /// What `token` reads, told by a regular expression: shorter, and slower.
    fn by_pattern(text: &str) -> Vec<(Span, Option<&str>)> {
        let pattern = concat!(
            r"\\(?:begin|end)[ \t]*\{([^{}%\r\n]+)\}|\\[^\r\n]",
            r"|%[^\r\n]*|\${1,2}|[{}()\[\]]"
        );
        let pattern = regex::Regex::new(pattern).unwrap();
        let found = pattern.captures_iter(text);
        found
            .map(|c| (c.get(0).unwrap().range(), c.get(1).map(|m| m.as_str())))
            .collect()
    }

    fn by_hand(text: &str) -> Vec<(Span, Option<&str>)> {
        let step = |last: &(Span, Option<&str>)| last.0.end;
        std::iter::successors(token(text, 0), |last| token(text, step(last))).collect()
    }

    #[test]
    fn tokens_are_the_ones_of_the_pattern() {
        let pieces = [
            r"\begin",
            r"\end",
            "{",
            "}",
            "%",
            "$",
            "$$",
            "\\",
            "\n",
            "\r\n",
            " ",
            "\t",
            "ç ã é 🙂",
            "a",
            "[",
            ")",
        ];
        let mut seed = 7u64;
        for _ in 0..20_000 {
            let text: String = (0..12)
                .map(|_| {
                    seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
                    pieces[(seed >> 33) as usize % pieces.len()]
                })
                .collect();
            assert_eq!(by_hand(&text), by_pattern(&text), "{text:?}");
        }
    }

    /// `cargo test --release -p texterm-editor scan_speed -- --ignored --nocapture`
    #[test]
    #[ignore = "measures"]
    fn scan_speed() {
        let chapter = include_str!("../../../../examples/thesis_benchmark/chapters/theory.tex");
        let text = chapter.repeat(1_000_000 / chapter.len());
        let b = DocumentBuffer::new(None, BufferKind::Document, &text);
        let mut analyzer = Analyzer::default();
        for name in ["scan", "again"] {
            let start = Instant::now();
            analyzer.scan(&b, &Strings::default());
            println!("{name}: {} bytes in {:?}", text.len(), start.elapsed());
        }
        let start = Instant::now();
        let tokens = by_pattern(&text).len();
        println!("pattern: {tokens} tokens in {:?}", start.elapsed());
        let start = Instant::now();
        let tokens = by_hand(&text).len();
        println!("by hand: {tokens} tokens in {:?}", start.elapsed());
    }

    #[test]
    fn percent_inside_an_address_is_not_a_comment() {
        let mut analyzer = Analyzer::default();
        for code in [
            r"\url{https://a.b/x%20y}",
            r"\href[pdfnewwindow]{https://a.b/ação%2Fé}{texto {aninhado}}",
            r"\path{C:\%TEMP%\x} \nolinkurl{a%b}",
        ] {
            let buffer = DocumentBuffer::new(None, BufferKind::Document, code);
            analyzer.scan(&buffer, &Strings::default());
            assert!(analyzer.diagnostics(&buffer).is_empty(), "{code}");
        }
        let broken = DocumentBuffer::new(None, BufferKind::Document, r"\url{https://a.b/x%20y");
        analyzer.scan(&broken, &Strings::default());
        assert_eq!(analyzer.diagnostics(&broken).len(), 1);
    }

    #[test]
    fn literal_percent_and_escaped_braces_do_not_shift_the_unclosed_group() {
        let mut analyzer = Analyzer::default();
        for code in [
            r"{a{b}\verb|%}|} \{ \} % {",
            r"$x_{\{a\}}$ \% {nested{ok}} % }",
            r"\begin{lstlisting}% { \end{lstlisting}",
            r"\begin{verbatim} } { \end{verbatim}",
            r"\\{balanced} \verb*🙂%{🙂",
        ] {
            let text = format!("{code}\r\nç ã é 🙂 {{outer {{inner}}\r\n% }}");
            let b = DocumentBuffer::new(None, BufferKind::Document, &text);
            analyzer.scan(&b, &Strings::default());
            let diagnostics = analyzer.diagnostics(&b);
            assert_eq!(diagnostics.len(), 1, "{code}");
            let d = &diagnostics[0];
            assert_eq!((d.line, d.column, d.length), (2, 9, 1), "{code}");
        }
    }

    #[test]
    fn environment_math_and_escaped_delimiters() {
        let b = DocumentBuffer::new(
            None,
            BufferKind::Document,
            "α \\begin{align}\n\\end{cases} % $ {\n\\end{extra}\n\\begin{figure}\n\\{ \\$ { \\(",
        );
        let mut analyzer = Analyzer::default();
        analyzer.scan(&b, &Strings::default());
        assert_eq!(analyzer.issues.len(), 5);
        assert_eq!(analyzer.issues.iter().filter(|i| i.1).count(), 1);
        assert_eq!(
            b.rope().slice(analyzer.issues[0].0.clone()).to_string(),
            r"\end{cases}"
        );
        let b = DocumentBuffer::new(
            None,
            BufferKind::Document,
            r"\begin{align} $$x$$ \[y\] \(z\) $w$ {a} \end{align}",
        );
        let mut analyzer = Analyzer::default();
        analyzer.scan(&b, &Strings::default());
        assert!(analyzer.issues.is_empty());
    }
}
