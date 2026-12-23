//! What changes from one format to another while editing: where the math and
//! the code are, the marks of bold and italic, the lists and the colors.
use super::buffer::{BufferKind, DocumentBuffer};
use crate::format::Format;
use regex::Regex;
use ropey::Rope;
use std::{ops::Range, sync::LazyLock};

/// Which table of colors a line uses.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Syntax {
    Latex,
    Typst,
    Markdown,
    /// Inside a block of code, or the header of a Markdown file.
    Code,
    Plain,
    Snippets,
    Settings,
}
impl DocumentBuffer {
    pub fn syntax(&self) -> Syntax {
        match self.kind {
            BufferKind::Snippets => Syntax::Snippets,
            BufferKind::Recipes | BufferKind::Themes | BufferKind::Keybinds => Syntax::Settings,
            BufferKind::Document => match self.format() {
                Format::Latex => Syntax::Latex,
                Format::Typst => Syntax::Typst,
                Format::Markdown => Syntax::Markdown,
                Format::Plain => Syntax::Plain,
            },
        }
    }
}

/// The lines between ``` marks, marks included, and a YAML header.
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

/// What a position is in. LaTeX reads all that comes before it; the others,
/// the paragraph.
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

/// The pair of equal marks (`**`, `_`) around a range of the paragraph, in
/// characters: with the marks and without them.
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

/// The next item of a list or of a quote: what Enter writes, or `None` when
/// the line is not one. An item without text ends the list: `Some("")`.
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
        // In Typst `*` starts bold text.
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
