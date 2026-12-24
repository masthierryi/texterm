//! Aponta enquanto se escreve o que não vai compilar.
//!
//! Ideia central: poucos erros e certos, o ambiente que não fecha, a chave que sobra,
//! o rótulo repetido, em vez de opinião sobre estilo. Corre fora da tela e a resposta
//! vale só para o texto que a pediu. Entra: o texto. Sai: `Diagnostic` com o trecho.
#[cfg(test)]
use super::buffer::BufferKind;
use super::buffer::DocumentBuffer;
use crate::{
    i18n::Strings,
    latex::{LITERAL_ENVIRONMENTS, url_length},
};
use regex::Regex;
use std::{
    ops::Range,
    path::{Path, PathBuf},
    sync::LazyLock,
    time::{Duration, Instant},
};
/// Um problema achado ao digitar ou pelo compilador.
#[derive(Clone, Debug, PartialEq)]
pub struct Diagnostic {
    pub path: Option<PathBuf>,
    pub line: usize,
    pub column: usize,
    pub warning: bool,
    pub message: String,
    pub compiler: bool,
    pub length: usize,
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
    /// Cresce sempre que os problemas podem ter mudado.
    pub revision: u64,
    source: Option<ropey::Rope>,
    due: Option<Instant>,
    issues: Vec<(Span, bool, String)>,
    pairs: Vec<(Span, Span)>,
}
static TOKENS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\\(begin|end)[ \t]*\{([^{}%\r\n]+)\}|\\[^\r\n]|%[^\r\n]*|\${1,2}|[{}()\[\]]")
        .unwrap()
});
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
        // Continua a leitura *depois* de cada trecho literal. Filtrar as capturas do
        // documento inteiro deixaria um '%' dentro de \verb engolir o fechamento
        // verdadeiro.
        let mut cursor = 0;
        while let Some(cap) = TOKENS.captures_at(&text, cursor) {
            let m = cap.get(0).unwrap();
            cursor = m.end();
            let token = m.as_str();
            if let Some(length) = url_length(&text[m.start()..]) {
                cursor = m.start() + length;
                continue;
            }
            if token == r"\v"
                && let Some(rest) = text[m.end()..].strip_prefix("erb")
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
            let span = b.rope().byte_to_char(m.start())..b.rope().byte_to_char(m.end());
            if let Some(name) = cap.get(2) {
                let name = name.as_str();
                self.pairs.push((
                    span.end - name.chars().count() - 2..span.end - name.chars().count() - 1,
                    span.end - 1..span.end,
                ));
                if &cap[1] == "begin" {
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
