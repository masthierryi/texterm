//! Finds the table, the matrix or the formula that a window of the Insert menu reopens.
//!
//! The idea: the cursor is enough. The piece around it is found in the three formats and
//! is only opened when the window reads all of it: what it would write back wrong stays in
//! the text. A formula that is just a matrix goes to the grid, and only the matrix is
//! replaced, so the marks and the label around it stay. In: the text and the selection.
//! Out: which window opens, and over what.
use super::{
    equation::Equation,
    table::{MATRICES, Table},
    table_code::{self, call},
};
use crate::{editor::keymap::Tool, format::Format, latex::enclosing};
use std::ops::Range;

#[derive(Debug, PartialEq)]
pub enum Found {
    /// The window starts empty, or with the selection as it is.
    Nothing,
    /// The window that reads this stretch, in bytes.
    Piece(Tool, Range<usize>),
    /// There is something here, and the window would lose a part of it.
    Unreadable,
}

/// `has_grid` says whether the window of tables and matrices may open.
pub fn reopen(
    tool: Tool,
    text: &str,
    selected: Range<usize>,
    format: Format,
    has_grid: bool,
) -> Found {
    let at = selected.start;
    let is_cursor = selected.is_empty();
    let formula = match is_cursor {
        true => formula_around(text, at, format),
        false => Some(selected),
    };
    let alone = formula
        .clone()
        .filter(|_| has_grid)
        .and_then(|range| lone_matrix(text, range, format));
    match tool {
        Tool::Table if is_cursor => {
            if let Some(range) = table_code::around(text, at, format) {
                if Table::read(&text[range.clone()], format).is_some() {
                    return Found::Piece(tool, range);
                }
                // In Markdown a line with a bar may be only a sentence.
                if format != Format::Markdown {
                    return Found::Unreadable;
                }
            }
            match matrix_around(text, at, format, formula) {
                Some(range) if Table::matrix_in(&text[range.clone()], format).is_some() => {
                    Found::Piece(tool, range)
                }
                Some(_) => Found::Unreadable,
                None => Found::Nothing,
            }
        }
        Tool::Table => alone.map_or(Found::Nothing, |range| Found::Piece(tool, range)),
        Tool::Equation => match (alone, formula) {
            (Some(range), _) => Found::Piece(Tool::Table, range),
            (None, Some(range)) if Equation::read(&text[range.clone()], format).is_some() => {
                Found::Piece(tool, range)
            }
            (None, Some(_)) => Found::Unreadable,
            (None, None) => Found::Nothing,
        },
        _ => Found::Nothing,
    }
}

/// The formula around a byte, with its marks and, in Typst, with its label.
fn formula_around(text: &str, at: usize, format: Format) -> Option<Range<usize>> {
    if format == Format::Latex {
        let names = ["equation", "align"].iter();
        let outer = names.filter_map(|name| enclosing(text, at, &[name]));
        if let Some(range) = outer.max_by_key(Range::len) {
            return Some(range);
        }
    }
    let mut start = 0;
    while start <= at {
        let rest = &text[start..];
        let skip = |mark: &str| {
            let end = rest[mark.len()..].find(mark);
            end.map_or(rest.len(), |end| end + 2 * mark.len())
        };
        let line = || rest.find('\n').unwrap_or(rest.len());
        let is_typst = format == Format::Typst;
        let close = match rest.chars().next()? {
            '\\' if format == Format::Latex && rest.starts_with("\\[") => "\\]",
            '\\' if format == Format::Latex && rest.starts_with("\\(") => "\\)",
            '\\' => {
                let next = rest[1..].chars().next();
                start += 1 + next.map_or(0, char::len_utf8);
                continue;
            }
            '%' if format == Format::Latex => {
                start += line().max(1);
                continue;
            }
            '/' if is_typst && rest.starts_with("//") && !text[..start].ends_with(':') => {
                start += line();
                continue;
            }
            '/' if is_typst && rest.starts_with("/*") => {
                start += rest.find("*/").map_or(rest.len(), |end| end + 2);
                continue;
            }
            '`' if format != Format::Latex => {
                start += skip(if rest.starts_with("```") { "```" } else { "`" });
                continue;
            }
            '$' if !is_typst && rest.starts_with("$$") => "$$",
            '$' => "$",
            c => {
                start += c.len_utf8();
                continue;
            }
        };
        let size = closed(rest, close).filter(|size| {
            let inside = &rest[close.len()..size - close.len()];
            // Money and a lost `$` are not the beginning of a formula.
            let is_split = inside.lines().skip(1).any(|line| line.trim().is_empty())
                && !inside.trim().is_empty();
            let is_price = format == Format::Markdown
                && close == "$"
                && (inside.starts_with(char::is_whitespace)
                    || inside.ends_with(char::is_whitespace)
                    || rest[*size..].starts_with(|c: char| c.is_ascii_digit()));
            !(close == "$" && !is_typst && is_split || is_price)
        });
        let Some(mut size) = size else {
            start += close.len();
            continue;
        };
        if is_typst
            && let Some(label) = rest[size..].trim_start_matches(' ').strip_prefix('<')
            && let Some(end) = label.find('>')
            && !label[..end].contains(char::is_whitespace)
        {
            size = rest.len() - label.len() + end + 1;
        }
        if at <= start + size {
            return Some(start..start + size);
        }
        start += size;
    }
    None
}

/// The size of what goes from the opening mark to `close`. `\$` does not close.
fn closed(text: &str, close: &str) -> Option<usize> {
    let mut at = close.len();
    while let Some(c) = text[at..].chars().next() {
        if text[at..].starts_with(close) {
            return Some(at + close.len());
        }
        at += c.len_utf8();
        if c == '\\' {
            at += text[at..].chars().next().map_or(0, char::len_utf8);
        }
    }
    None
}

/// The innermost matrix around a byte.
fn matrix_around(
    text: &str,
    at: usize,
    format: Format,
    formula: Option<Range<usize>>,
) -> Option<Range<usize>> {
    if format != Format::Typst {
        return enclosing(text, at, &MATRICES);
    }
    let formula = formula?;
    let calls = ["mat(", "cases(", "vec("].iter().flat_map(|name| {
        let found = text[formula.clone()].match_indices(name);
        found.map(|(start, name)| (formula.start + start, name.len()))
    });
    let ranges = calls.filter_map(|(start, name)| {
        let is_part = text[..start].ends_with(|c: char| c.is_alphanumeric() || c == '.');
        let (_, rest) = call(&text[start + name - 1..])?;
        let end = text.len() - rest.len();
        (!is_part && (start..=end).contains(&at)).then_some(start..end)
    });
    ranges.min_by_key(Range::len)
}

/// The matrix of a formula that has nothing else.
fn lone_matrix(text: &str, formula: Range<usize>, format: Format) -> Option<Range<usize>> {
    let whole = &text[formula.clone()];
    let mut inside = whole.trim();
    if format == Format::Typst && inside.ends_with('>') {
        inside = inside.rsplit_once('<')?.0.trim_end();
    }
    for (open, close) in [("$$", "$$"), ("$", "$"), ("\\[", "\\]"), ("\\(", "\\)")] {
        let inner = inside.strip_prefix(open);
        if let Some(inner) = inner.and_then(|rest| rest.strip_suffix(close)) {
            inside = inner.trim();
            break;
        }
    }
    if format == Format::Latex
        && let Some(inner) = inside.strip_prefix("\\begin{equation}")
        && let Some(mut inner) = inner.strip_suffix("\\end{equation}")
    {
        if let Some(label) = inner.trim_start().strip_prefix("\\label{") {
            inner = label.split_once('}')?.1;
        }
        inside = inner.trim();
    }
    Table::matrix_in(inside, format)?;
    let start = formula.start + whole.find(inside)?;
    Some(start..start + inside.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The `|` in the text is the cursor.
    fn found(tool: Tool, text: &str, format: Format) -> (Option<Tool>, String) {
        let at = text.find('‸').unwrap();
        let text = text.replace('‸', "");
        match reopen(tool, &text, at..at, format, true) {
            Found::Piece(tool, range) => (Some(tool), text[range].to_owned()),
            Found::Nothing => (None, String::new()),
            Found::Unreadable => (None, "unreadable".into()),
        }
    }

    #[test]
    fn formulas_reopen_in_every_format() {
        use Format::*;
        for (format, text, piece) in [
            (Typst, "Ação 🙂 $x^2‸$ e $y$.", "$x^2$"),
            (
                Typst,
                "= A\n\n$ a &= b‸ \\ &= c $ <eq:é>\n",
                "$ a &= b \\ &= c $ <eq:é>",
            ),
            (Typst, "`$` // $\n$ fr‸ac(1, 2) $", "$ frac(1, 2) $"),
            (Markdown, "Custa $5 e $x_‸1$ 🙂", "$x_1$"),
            (Markdown, "ção\n\n$$\nx‸\n$$\n", "$$\nx\n$$"),
            (Latex, "% $\né \\[ x‸ \\] $y$", "\\[ x \\]"),
            (Latex, "é $x$ $y‸$", "$y$"),
            (
                Latex,
                "\\begin{align}\na &= ‸b\n\\end{align}",
                "\\begin{align}\na &= b\n\\end{align}",
            ),
        ] {
            let expected = (Some(Tool::Equation), piece.to_owned());
            assert_eq!(found(Tool::Equation, text, format), expected, "{text}");
        }
        for (format, text) in [
            (Typst, "um $x$ dois ‸ três"),
            (Markdown, "Custa $5 ou ‸ $6"),
            (Markdown, "`$x‸$`"),
            (Latex, "\\$5 e ‸ \\$6"),
        ] {
            assert_eq!(found(Tool::Equation, text, format).0, None, "{text}");
        }
        let lost = found(Tool::Equation, "$ #f(1)‸ + 1 $", Typst);
        assert_eq!(lost, (None, "unreadable".into()));
    }

    #[test]
    fn a_matrix_goes_to_the_grid_and_the_rest_stays() {
        use Format::*;
        let latex = "\\begin{pmatrix}\n  1 & 2 \\\\\n  3 & 4\n\\end{pmatrix}";
        let typst = "mat(delim: \"[\", 1, 2; 3, 4)";
        for (format, text, piece) in [
            (Latex, format!("\\[\n{latex}‸\n\\]"), latex),
            (
                Latex,
                format!("\\begin{{equation}}\\label{{eq:é}}\n‸{latex}\n\\end{{equation}}"),
                latex,
            ),
            (Markdown, format!("$${latex}‸$$"), latex),
            (Typst, format!("ação $ {typst}‸ $ <eq:m>"), typst),
        ] {
            for tool in [Tool::Equation, Tool::Table] {
                let expected = (Some(Tool::Table), piece.to_owned());
                assert_eq!(found(tool, &text, format), expected, "{text}");
            }
        }
        // With something else in the formula, each window opens its part.
        let text = format!("$ A = {} $", typst.replace("3, 4", "3‸, 4"));
        assert_eq!(found(Tool::Table, &text, Typst).1, typst);
        assert_eq!(found(Tool::Equation, &text, Typst).0, Some(Tool::Equation));
        // The grid has no lines inside a matrix, and would lose it.
        let text = "$\\begin{pmatrix} 1 \\\\ \\hline 2‸ \\end{pmatrix}$";
        assert_eq!(found(Tool::Table, text, Latex).1, "unreadable");
        assert_eq!(found(Tool::Equation, text, Latex).0, Some(Tool::Equation));
        // Without the grid, the formula is still a formula.
        let text = format!("$ {typst} $");
        let whole = Found::Piece(Tool::Equation, 0..text.len());
        assert_eq!(reopen(Tool::Equation, &text, 4..4, Typst, false), whole);
    }

    #[test]
    fn a_matrix_comes_back_the_same() {
        for (format, text) in [
            (
                Format::Typst,
                "mat(delim: \"(\", 1, frac(1, 2); f(x\\, y), 4)",
            ),
            (Format::Typst, "cases(1 & x > 0, 0 & \"senão 🙂\")"),
            (
                Format::Markdown,
                "\\begin{bmatrix}\n  1 & 2\n\\end{bmatrix}",
            ),
        ] {
            let table = Table::open(text, format);
            assert_eq!(table.insertion().text, text);
        }
    }
}
