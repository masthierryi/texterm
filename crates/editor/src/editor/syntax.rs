//! What changes from one format to another when editing.
//!
//! The idea: where the mathematics and the code are, which are the marks of bold, how a
//! list continues: questions with one answer for each format, all here, so that the rest
//! of the editor does not ask which language it is in. In: the text and a position. Out:
//! the place, the marks or the colors.
use super::buffer::{BufferKind, DocumentBuffer};
use crate::format::Format;
use regex::Regex;
use ropey::Rope;
use std::{ops::Range, sync::LazyLock};

/// Which color table a line uses.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Syntax {
    Latex,
    Bibtex,
    Typst,
    Markdown,
    /// Inside a code block, or the header of a Markdown file.
    Code,
    Plain,
    Settings,
}
impl DocumentBuffer {
    pub fn syntax(&self) -> Syntax {
        match self.kind {
            BufferKind::Document => match self.format() {
                Format::Latex if self.is_bibliography() => Syntax::Bibtex,
                Format::Latex => Syntax::Latex,
                Format::Typst => Syntax::Typst,
                Format::Markdown => Syntax::Markdown,
                Format::Plain => Syntax::Plain,
            },
            _ => Syntax::Settings,
        }
    }
}

/// The lines between ``` marks, with them, and a YAML header.
pub fn code_lines(rope: &Rope, format: Format) -> Vec<Range<usize>> {
    crate::format::code_lines(rope.lines().map(Into::into), format)
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Place {
    Text,
    Math,
    Code,
    Comment,
}

/// What kind of place a position is in. LaTeX reads everything that comes before it; the
/// others, the paragraph.
pub fn place(b: &DocumentBuffer, at: usize) -> Place {
    let format = b.format();
    let is = |expression| crate::snippets::context::eval_context(expression, b.rope(), at);
    if format == Format::Latex {
        return if is("comment()") {
            Place::Comment
        } else if is("math()") {
            Place::Math
        } else {
            Place::Text
        };
    }
    if format == Format::Plain {
        return Place::Text;
    }
    let line = b.rope().char_to_line(at);
    if code_lines(b.rope(), format)
        .iter()
        .any(|code| code.contains(&line))
    {
        return Place::Code;
    }
    let is_blank = |line: usize| b.rope().line(line).chars().all(char::is_whitespace);
    let first = (0..line)
        .rev()
        .find(|&line| is_blank(line))
        .map_or(0, |line| line + 1);
    let text = b.rope().slice(b.rope().line_to_char(first)..at).to_string();
    let mut rest = text.as_str();
    let (mut is_math, mut is_code, mut previous) = (false, false, ' ');
    while let Some(c) = rest.chars().next() {
        let mut next = c.len_utf8();
        match c {
            '\\' if !is_code => next += rest[1..].chars().next().map_or(0, char::len_utf8),
            '`' if !is_math => is_code = !is_code,
            '$' if !is_code => {
                is_math = !is_math;
                next += usize::from(rest.starts_with("$$"));
            }
            '/' if format == Format::Typst
                && !is_code
                && rest.starts_with("//")
                && previous != ':' =>
            {
                match rest.find('\n') {
                    Some(end) => next = end,
                    None => return Place::Comment,
                }
            }
            _ => {}
        }
        previous = c;
        rest = &rest[next..];
    }
    match (is_code, is_math) {
        (true, _) => Place::Code,
        (_, true) => Place::Math,
        _ => Place::Text,
    }
}

/// What goes around the text. Only LaTeX closes with a brace.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Style {
    Bold,
    Italic,
    Color,
}
pub fn marks(format: Format, style: Style, is_math: bool) -> Option<(&'static str, &'static str)> {
    use Style::*;
    Some(match (format, style, is_math) {
        (Format::Latex | Format::Markdown, Bold, true) => (r"\mathbf{", "}"),
        (Format::Latex | Format::Markdown, Italic, true) => (r"\mathit{", "}"),
        (Format::Latex | Format::Markdown, Color, true) => (r"{\color{red}", "}"),
        (Format::Latex, Bold, _) => (r"\textbf{", "}"),
        (Format::Latex, Italic, _) => (r"\textit{", "}"),
        (Format::Latex, Color, _) => (r"\textcolor{red}{", "}"),
        (Format::Typst, Bold, true) => ("bold(", ")"),
        (Format::Typst, Italic, true) => ("italic(", ")"),
        (Format::Typst, Color, true) => ("#text(fill: red)[$", "$]"),
        (Format::Typst, Bold, _) => ("*", "*"),
        (Format::Typst, Italic, _) => ("_", "_"),
        (Format::Typst, Color, _) => ("#text(fill: red)[", "]"),
        (Format::Markdown, Bold, _) => ("**", "**"),
        (Format::Markdown, Italic, _) => ("_", "_"),
        (Format::Markdown, Color, _) | (Format::Plain, ..) => return None,
    })
}

pub(super) fn escaped(text: &str, byte: usize) -> bool {
    text.as_bytes()[..byte]
        .iter()
        .rev()
        .take_while(|&&value| value == b'\\')
        .count()
        % 2
        != 0
}

/// The pair of equal marks (`**`, `_`) around a stretch of the paragraph, in characters:
/// with the marks and without them.
pub fn between(
    b: &DocumentBuffer,
    range: &Range<usize>,
    mark: &str,
) -> Option<(Range<usize>, Range<usize>)> {
    let sign = mark.chars().next()?;
    let line = b.line_range(b.rope().char_to_line(range.start));
    let end = b.line_range(b.rope().char_to_line(range.end)).end;
    let text: Vec<char> = b.rope().slice(line.start..end).chars().collect();
    let mut open = None;
    let mut at = 0;
    while at < text.len() {
        let run = text[at..].iter().take_while(|c| **c == sign).count();
        // `*` is not one of the two of `**`, and `***` has both.
        let is_mark = run == mark.len() || run == 3 && mark.len() < 3;
        if is_mark && (at == 0 || text[at - 1] != '\\') {
            match open.take() {
                None => open = Some(at),
                Some(start) => {
                    let (from, to) = (line.start + start, line.start + at);
                    let outer = from..to + mark.len();
                    let inner = from + mark.len()..to;
                    if inner.start <= range.start && range.end <= inner.end || *range == outer {
                        return Some((outer, inner));
                    }
                }
            }
        }
        at += run.max(1);
    }
    None
}

/// The next item of a list or quote: what Enter writes, or `None` when the line is not
/// one. An item without text ends the list: `Some("")`.
pub fn next_item(line: &str, format: Format) -> Option<String> {
    static ITEM: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"^([ \t]*)((?:>[ \t]?)*)(?:([-*+])|(\d+)([.)]))?([ \t]+)?(\[[ xX]\][ \t]+)?(.*)$",
        )
        .unwrap()
    });
    let found = ITEM.captures(line)?;
    let part = |i| found.get(i).map_or("", |m| m.as_str());
    let (indent, quote, sign, number) = (part(1), part(2), part(3), part(4));
    let is_sign = match format {
        Format::Markdown => !sign.is_empty() && !part(6).is_empty(),
        // In Typst, `*` starts bold.
        Format::Typst => matches!(sign, "-" | "+") && !part(6).is_empty(),
        _ => return None,
    };
    let is_number = !number.is_empty() && !part(6).is_empty();
    if format == Format::Typst && !quote.is_empty() || !is_sign && !is_number && quote.is_empty() {
        return None;
    }
    if part(8).trim().is_empty() {
        return Some(String::new());
    }
    let mark = if is_number {
        format!("{}{}", number.parse::<u64>().unwrap_or(0) + 1, part(5))
    } else {
        sign.to_owned()
    };
    let task = if part(7).is_empty() { "" } else { "[ ] " };
    let space = if is_sign || is_number { part(6) } else { "" };
    Some(format!("{indent}{quote}{mark}{space}{task}"))
}

/// The parts that are not running text: code, mathematics, names and addresses. In
/// characters and in order, for the spell checker.
pub fn not_prose(chars: &[char], format: Format) -> Vec<Range<usize>> {
    if format == Format::Typst {
        return typst_code(chars);
    }
    static CODE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            r"(?m)\A---\r?\n(?s:.*?)\n(?:---|\.\.\.)\s*$",
            r"|^[ \t]*```(?s:.*?)(?:^[ \t]*```|\z)|^[ \t]*~~~(?s:.*?)(?:^[ \t]*~~~|\z)",
            r"|`[^`\n]*`|\$\$(?s:.*?)\$\$|\$[^$\n]+\$|<!--(?s:.*?)-->|<[^>\n]*>",
            r"|\]\([^)\n]*\)|^\[[^\]\n]+\]:.*$|https?://\S+|\{[^}\n]*\}|@[\w:.-]+",
            r"|\\[A-Za-z]+",
        ))
        .unwrap()
    });
    let text: String = chars.iter().collect();
    let (mut at, mut count) = (0, 0);
    let mut position = |byte: usize| {
        count += text[at..byte].chars().count();
        at = byte;
        count
    };
    let found = CODE.find_iter(&text);
    found
        .map(|part| position(part.start())..position(part.end()))
        .collect()
}

/// The code of Typst goes from `#` to the end of the call or of the line. What is between
/// `[` and `]` is text again.
fn typst_code(chars: &[char]) -> Vec<Range<usize>> {
    let mut is_code = vec![false; chars.len()];
    // What closes each open part: `]` has text inside; the others, code.
    let mut open: Vec<char> = Vec::new();
    let word = |from: usize| -> usize {
        let part = |c: &&char| c.is_alphanumeric() || matches!(c, '_' | '-' | '.');
        chars[from.min(chars.len())..]
            .iter()
            .take_while(part)
            .count()
    };
    // Like a word, but `eq:first` is only one.
    let label = |from: usize| -> usize {
        let mut end = from + word(from);
        while end > from && chars.get(end) == Some(&':') && word(end + 1) > 0 {
            end += 1 + word(end + 1);
        }
        end - from
    };
    let find = |from: usize, marks: &str| -> usize {
        let marks: Vec<char> = marks.chars().collect();
        let rest = chars.get(from..).unwrap_or_default();
        let at = rest.windows(marks.len()).position(|part| part == marks);
        at.map_or(chars.len(), |at| from + at + marks.len())
    };
    let mut i = 0;
    while i < chars.len() {
        let in_code = open.last().is_some_and(|close| *close != ']');
        let starts = |text: &str| {
            text.chars()
                .enumerate()
                .all(|(n, c)| chars.get(i + n) == Some(&c))
        };
        let c = chars[i];
        let end = match c {
            '\\' => i + 2,
            _ if starts("```") => find(i + 3, "```"),
            '`' => find(i + 1, "`"),
            '$' => find(i + 1, "$"),
            '"' if in_code => find(i + 1, "\""),
            _ if starts("//") && (i == 0 || chars[i - 1] != ':') => find(i, "\n") - 1,
            _ if starts("/*") => find(i + 2, "*/"),
            _ if starts("https://") || starts("http://") => {
                let part = |c: &&char| !c.is_whitespace() && !matches!(c, ')' | ']' | '"');
                i + chars[i..].iter().take_while(part).count()
            }
            '@' => i + 1 + label(i + 1),
            '<' if !in_code => match label(i + 1) {
                0 => i,
                size if chars.get(i + 1 + size) == Some(&'>') => i + size + 2,
                _ => i,
            },
            _ => i,
        }
        .min(chars.len());
        if end > i {
            is_code[i..end].fill(true);
            i = end;
            continue;
        }
        is_code[i] = in_code;
        if !in_code && c == '#' {
            let size = word(i + 1);
            let name: String = chars[i + 1..i + 1 + size].iter().collect();
            is_code[i..=i + size].fill(true);
            i += size + 1;
            let is_line = matches!(
                &*name,
                "set" | "show" | "let" | "import" | "include" | "if" | "for" | "while" | "return"
            );
            match chars.get(i) {
                _ if is_line => open.push('\n'),
                Some('(') => {
                    open.push(')');
                    i += 1;
                }
                Some('{') => {
                    open.push('}');
                    i += 1;
                }
                _ => {}
            }
            continue;
        }
        i += 1;
        if open.last() == Some(&c) {
            open.pop();
            // `#a().b(…)` continua.
            let is_text = open.last().is_none_or(|close| *close == ']');
            if c == ')' && is_text && chars.get(i) == Some(&'.') {
                let size = word(i);
                if chars.get(i + size) == Some(&'(') {
                    is_code[i..i + size].fill(true);
                    open.push(')');
                    i += size + 1;
                }
            }
            continue;
        }
        match c {
            '[' => open.push(']'),
            '(' if in_code => open.push(')'),
            '{' if in_code => open.push('}'),
            _ => {}
        }
    }
    let mut ranges = Vec::new();
    let mut start = 0;
    for part in is_code.chunk_by(|a, b| a == b) {
        if part[0] {
            ranges.push(start..start + part.len());
        }
        start += part.len();
    }
    ranges
}

#[cfg(test)]
mod tests {
    use super::*;

    fn buffer(name: &str, text: &str) -> DocumentBuffer {
        DocumentBuffer::new(Some(name.into()), BufferKind::Document, text)
    }

    #[test]
    fn places_of_markdown_and_typst() {
        let text = "# Título\n\nCusta \\$5 e `$x` e $a^2|$ fim|\n\n```tex\n$b|\n```\n\n100% é 🙂 $$\nc|\n$$";
        let expected = [Place::Math, Place::Text, Place::Code, Place::Math];
        let mut places = Vec::new();
        let clean = text.replace('|', "");
        let b = buffer("ação.md", &clean);
        for (i, (at, _)) in text.match_indices('|').enumerate() {
            places.push(place(&b, text[..at].chars().count() - i));
        }
        assert_eq!(places, expected);
        let b = buffer("a.typ", "https://a.br $x$ // $y\n$z");
        assert_eq!(place(&b, 21), Place::Comment);
        assert_eq!(place(&b, b.len()), Place::Math);
        assert_eq!(place(&b, 12), Place::Text);
    }

    #[test]
    fn prose_is_told_from_code() {
        let words = |text: &str, format| {
            let chars: Vec<char> = text.chars().collect();
            let code = not_prose(&chars, format);
            let is_prose = |i: usize| !code.iter().any(|range| range.contains(&i));
            let kept = (0..chars.len()).map(|i| if is_prose(i) { chars[i] } else { ' ' });
            let kept: String = kept.collect();
            let kept = kept
                .split(|c: char| !c.is_alphanumeric())
                .filter(|w| !w.is_empty());
            kept.collect::<Vec<_>>().join(" ")
        };
        let text = "#set text(lang: \"pt\")\n#show heading: it => {\n  upper(it)\n}\n= Título ção\n#align(center, block(width: 5cm)[*Oi* 🙂 #emph[lá]])\n#datetime.today().display(\"[day]\") fim $x y$ @chave <rótulo> a < b // nota\n#let f(x) = [corpo $a$ de #x]\n`cru` último \\#nada";
        assert_eq!(
            words(text, Format::Typst),
            "Título ção Oi lá fim a b corpo de último nada"
        );
        let text = "---\ntitle: a\n---\n# Título 100% ção\n```rust\nfn a() {}\n```\nVeja [aqui](um/dois.md) `x` $a$ e [@silva; p. 3]{.x} https://a.br <b>oi</b> 🙂\n\n[^1]: nota\n$$\nx\n$$\nfim";
        assert_eq!(
            words(text, Format::Markdown),
            "Título 100 ção Veja aqui e p 3 oi fim"
        );
        for text in ["#", "#(", "\"", "$", "\\", "<", "//", "#a.", "`", "@"] {
            words(text, Format::Typst);
            words(text, Format::Markdown);
        }
    }

    #[test]
    fn code_and_headers_are_found() {
        let text = "---\ntitle: ç\n---\n```rust\n---\n```\n```um``` texto\n~~~\n```\n";
        let rope = Rope::from_str(text);
        assert_eq!(code_lines(&rope, Format::Markdown), [0..3, 3..6, 7..10]);
        assert!(code_lines(&rope, Format::Latex).is_empty());
    }

    #[test]
    fn lists_go_on_and_end() {
        for (line, next) in [
            ("- ação", Some("- ")),
            ("  9. 🙂", Some("  10. ")),
            ("- [x] feito", Some("- [ ] ")),
            ("> citação", Some("> ")),
            ("- ", Some("")),
            ("texto", None),
            ("-sem espaço", None),
            ("*negrito* no começo", None),
        ] {
            let found = next_item(line, Format::Markdown);
            assert_eq!(found.as_deref(), next, "{line}");
        }
        assert_eq!(next_item("+ é", Format::Typst).as_deref(), Some("+ "));
        assert_eq!(next_item("* é", Format::Typst), None);
        assert_eq!(next_item("- é", Format::Latex), None);
    }

    #[test]
    fn marks_are_found_around_the_cursor() {
        let b = buffer("a.md", "um **ção é** e _🙂 x_ ***os dois***");
        let at = |text: &str| {
            let whole = b.rope().to_string();
            let start = whole[..whole.find(text).unwrap()].chars().count();
            start..start + text.chars().count()
        };
        let (outer, inner) = between(&b, &at("é"), "**").unwrap();
        assert_eq!((outer, inner), (at("**ção é**"), at("ção é")));
        assert!(between(&b, &at("é"), "*").is_none());
        assert!(between(&b, &at("um"), "**").is_none());
        assert!(between(&b, &at("🙂"), "_").is_some());
        assert!(between(&b, &at("dois"), "**").is_some());
    }
}
