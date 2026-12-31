//! Reads and writes the code of a table.
//!
//! The idea: the window works with a grid of cells; here are its three languages,
//! `tabular` and its relatives in LaTeX, `#table` in Typst and lines with `|` in
//! Markdown. What cannot be read makes the window not open the table, instead of losing a
//! piece on writing. In: code or cells. Out: the other.
use super::{
    Insertion,
    table::{Cell, LIMIT, Lines, MATRICES, Mode, STYLES, Table, Width},
};
use crate::{format::Format, typst_math};
use std::ops::Range;

/// The colors of a cell, with the names in LaTeX and in Typst.
pub(super) const COLORS: [(&str, &str, [u8; 3]); 8] = [
    ("gray", "gray", [128, 128, 128]),
    ("red", "red", [255, 65, 54]),
    ("orange", "orange", [255, 133, 27]),
    ("yellow", "yellow", [255, 220, 0]),
    ("green", "green", [46, 204, 64]),
    ("cyan", "aqua", [57, 204, 204]),
    ("blue", "blue", [0, 116, 217]),
    ("violet", "purple", [177, 13, 201]),
];
/// Arguments of `table` and of `figure` in Typst that the window does not show. They go
/// back to the text as they came.
const KEPT: [&str; 6] = [
    "inset",
    "fill",
    "gutter",
    "column-gutter",
    "row-gutter",
    "rows",
];
const FIGURE: [&str; 7] = [
    "kind",
    "supplement",
    "placement",
    "scope",
    "gap",
    "numbering",
    "outlined",
];
const TABULARS: [&str; 5] = ["tabularx", "tabular*", "tabular", "longtable", "tblr"];

/// Bold, italic and underline, as each format writes them.
fn marks(format: Format, style: usize) -> (&'static str, &'static str) {
    match format {
        Format::Typst => [("*", "*"), ("_", "_"), ("#underline[", "]")][style],
        Format::Markdown => [("**", "**"), ("_", "_"), ("[", "]{.underline}")][style],
        _ => [
            ("\\textbf{", "}"),
            ("\\textit{", "}"),
            ("\\underline{", "}"),
        ][style],
    }
}

/// The characters that mean something to the format.
fn specials(format: Format) -> &'static str {
    match format {
        Format::Typst => "\\*_#$@<[]`~",
        Format::Markdown => "\\*_$<[]`|~^",
        _ => "&%#_$",
    }
}

/// The text of a spreadsheet, without danger to the format.
pub(super) fn escape(format: Format, text: &str) -> String {
    let mut result = String::new();
    for c in text.chars() {
        if specials(format).contains(c) {
            result.push('\\');
        }
        result.push(c);
    }
    result
}

/// `10\%` is `10%` for a spreadsheet and for the eyes.
pub(super) fn plain(format: Format, text: &str) -> String {
    let mut plain = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        let next = chars.peek().copied();
        if c == '\\' && next.is_some_and(|next| specials(format).contains(next)) {
            plain.extend(chars.next());
        } else {
            plain.push(c);
        }
    }
    plain
}

/// The text of a cell of one format, written in another. LaTeX formulas become Typst;
/// there is no way back.
fn translate(text: &str, from: Format, to: Format) -> String {
    if from == to {
        return text.to_owned();
    }
    let dollars = split_outside(text, |rest| usize::from(rest.starts_with('$')));
    let count = dollars.len();
    let parts = dollars.into_iter().enumerate().map(|(i, part)| {
        if i % 2 == 0 {
            escape(to, &plain(from, part))
        } else if i + 1 == count {
            format!("\\${}", escape(to, &plain(from, part)))
        } else if to == Format::Typst {
            format!("${}$", typst_math::from_latex(part))
        } else {
            format!("${part}$")
        }
    });
    parts.collect()
}

/// Splits where `mark` says the size of a mark, outside braces. What comes after `\` is a
/// character, and not a mark.
fn split_outside(text: &str, mark: impl Fn(&str) -> usize) -> Vec<&str> {
    let mut parts = Vec::new();
    let (mut depth, mut start, mut i) = (0, 0, 0);
    while i < text.len() {
        let rest = &text[i..];
        let length = if depth == 0 { mark(rest) } else { 0 };
        if length > 0 {
            parts.push(&text[start..i]);
            i += length;
            start = i;
            continue;
        }
        let mut length = rest.chars().next().map_or(1, char::len_utf8);
        match rest.as_bytes()[0] {
            b'{' => depth += 1,
            b'}' => depth -= 1,
            b'\\' => length += rest[1..].chars().next().map_or(0, char::len_utf8),
            _ => {}
        }
        i += length;
    }
    parts.push(&text[start..]);
    parts
}
fn split_top<'a>(text: &'a str, mark: &str) -> Vec<&'a str> {
    split_outside(text, |rest| {
        if rest.starts_with(mark) {
            mark.len()
        } else {
            0
        }
    })
}

/// What there is inside when the whole text is between these marks.
fn wrapped<'a>(text: &'a str, (open, close): (&str, &str)) -> Option<&'a str> {
    if close == "}" {
        let (inside, rest) = argument(text.strip_prefix(open.trim_end_matches('{'))?)?;
        return rest.trim().is_empty().then_some(inside);
    }
    let inside = text.strip_prefix(open)?.strip_suffix(close)?;
    let is_whole = !inside.is_empty()
        && split_top(inside, close).len() == 1
        && !(open == "_" && inside.starts_with('_') || open == "*" && inside.starts_with('*'));
    is_whole.then_some(inside)
}

/// `{inside} rest`, counting the inner braces.
fn argument(text: &str) -> Option<(&str, &str)> {
    let text = text.trim_start();
    let mut depth = 0;
    let mut escaped = false;
    for (i, c) in text.char_indices() {
        match c {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some((&text[1..i], &text[i + 1..]));
                }
            }
            _ if depth == 0 => return None,
            _ => {}
        }
    }
    None
}

/// `|l|p{3cm}|>{\centering}X|` has the columns `l`, `l` and `c`.
fn plain_columns(mut text: &str) -> Vec<char> {
    let mut columns = Vec::new();
    let mut before = "";
    while let Some(c) = text.chars().next() {
        if c == '{' {
            let Some((inside, rest)) = argument(text) else {
                break;
            };
            (before, text) = (inside, rest);
            continue;
        }
        text = &text[c.len_utf8()..];
        match c {
            _ if "pmbXSl".contains(c) && before.contains("centering") => columns.push('c'),
            _ if "pmbXSl".contains(c) && before.contains("raggedleft") => columns.push('r'),
            'c' | 'r' => columns.push(c),
            'l' | 'p' | 'm' | 'b' | 'X' | 'S' => columns.push('l'),
            _ => continue,
        }
        before = "";
    }
    columns
}

fn remove_rules(line: &str) -> String {
    static RULE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"\\(?:hline|toprule|midrule|bottomrule|endhead|endfirsthead|cline\{[^}]*\}|cmidrule(?:\([^)]*\))?\{[^}]*\})|^\s*\[[^\]]*\]").unwrap()
    });
    RULE.replace_all(line, "").into_owned()
}

impl Cell {
    /// Removes from the text bold, italic, underline and color.
    fn from_code(format: Format, code: &str) -> Self {
        let mut cell = Self::default();
        let mut text = code.trim();
        if format == Format::Latex
            && let Some(rest) = text.strip_prefix("\\cellcolor")
            && let Some((name, rest)) = argument(rest)
        {
            let name = name.split('!').next().unwrap_or_default();
            cell.fill = COLORS.iter().position(|(latex, ..)| *latex == name);
            text = rest.trim();
        }
        while let Some((style, inside)) =
            (0..STYLES).find_map(|style| Some((style, wrapped(text, marks(format, style))?)))
        {
            cell.styles[style] = true;
            text = inside;
        }
        cell.text = text.to_owned();
        cell
    }

    fn code(&self, format: Format, is_bold: bool) -> String {
        let mut text = self.text.trim().to_owned();
        if text.is_empty() {
            return text;
        }
        for style in (0..STYLES).rev() {
            if self.styles[style] || style == 0 && is_bold {
                let (open, close) = marks(format, style);
                text = format!("{open}{text}{close}");
            }
        }
        text
    }
}

impl Table {
    /// Reads a table or a matrix written in any of the formats.
    pub(super) fn read(text: &str, format: Format) -> Option<Self> {
        let mut found = None;
        if TABULARS
            .iter()
            .any(|name| text.contains(&format!("\\begin{{{name}}}")))
        {
            found = Self::read_tabular(text).map(|table| (table, Format::Latex));
        } else if text.contains("table(") {
            found = Self::read_typst(text).map(|table| (table, Format::Typst));
        } else if let Some(table) = Self::matrix_in(text.trim().trim_matches('$').trim(), format) {
            found = Some((table, format));
        } else if let Some(table) = Self::read_matrix(text) {
            found = Some((table, format));
        } else if let Some(table) = Self::read_pipes(text) {
            found = Some((table, Format::Markdown));
        }
        let (mut table, from) = found?;
        for cell in table.cells.iter_mut().flatten() {
            cell.text = translate(&cell.text, from, format);
        }
        table.caption = translate(&table.caption, from, format);
        table.format = format;
        if format == Format::Markdown {
            table.split_all();
        }
        Some(table)
    }

    fn read_tabular(text: &str) -> Option<Self> {
        let (name, start) = TABULARS.iter().find_map(|name| {
            let mark = format!("\\begin{{{name}}}");
            Some((*name, text.find(&mark)? + mark.len()))
        })?;
        let end = text.find(&format!("\\end{{{name}}}"))?;
        let mut rest = text.get(start..end)?.trim_start();
        if rest.starts_with('[') {
            rest = rest.split_once(']')?.1;
        }
        if matches!(name, "tabularx" | "tabular*") {
            rest = argument(rest)?.1;
        }
        let (specification, body) = argument(rest)?;
        let columns = plain_columns(specification);
        if columns.is_empty() || columns.len() > LIMIT {
            return None;
        }
        let mut table = Self::new(1, columns.len(), Format::Latex);
        table.lines = if body.contains("rule") {
            Lines::Books
        } else if specification.contains('|') {
            Lines::All
        } else if body.contains("\\hline") {
            Lines::Rows
        } else {
            Lines::None
        };
        table.width = match name {
            "tabularx" | "tabular*" => Width::Line,
            "longtable" => Width::Pages,
            _ => Width::Natural,
        };
        table.columns = columns;
        table.is_float = text.contains("\\begin{table}") || name == "longtable";
        let command = |name: &str| {
            let at = text.find(name)?;
            Some((argument(&text[at + name.len()..])?.0.to_owned(), at))
        };
        let caption = command("\\caption");
        // Below, there are lines before it.
        table.is_caption_below = caption
            .as_ref()
            .is_some_and(|(_, at)| *at > start && text[start..*at].contains("\\\\"));
        table.caption = caption.map(|(caption, _)| caption).unwrap_or_default();
        table.label = command("\\label").map(|(l, _)| l).unwrap_or_default();
        table.has_header = body.contains("\\midrule") || body.contains("\\textbf");
        table.cells.clear();
        for line in split_top(body, "\\\\") {
            let line = remove_rules(line);
            let is_title = line.trim_start().starts_with("\\caption");
            if line.trim().is_empty() || is_title {
                continue;
            }
            let mut row = vec![Cell::default(); table.columns.len()];
            let mut column = 0;
            for text in split_top(&line, "&") {
                let mut code = text.trim();
                let (mut columns, mut rows) = (1, 1);
                if let Some(rest) = code.strip_prefix("\\multicolumn") {
                    let (count, rest) = argument(rest)?;
                    columns = count.trim().parse().ok()?;
                    code = argument(argument(rest)?.1)?.0.trim();
                }
                if let Some(rest) = code.strip_prefix("\\multirow") {
                    let (count, rest) = argument(rest)?;
                    rows = count.trim().parse().ok()?;
                    code = argument(argument(rest)?.1)?.0.trim();
                }
                let mut cell = Cell::from_code(Format::Latex, code);
                (cell.columns, cell.rows) = (columns, rows);
                // The header is already bold.
                cell.styles[0] &= !(table.has_header && table.cells.is_empty());
                *row.get_mut(column)? = cell;
                column += columns;
            }
            table.cells.push(row);
        }
        table.finish()
    }

    /// The last step of every reader: a size that fits.
    fn finish(mut self) -> Option<Self> {
        let (rows, columns) = (self.cells.len(), self.columns.len());
        if rows == 0 || rows > LIMIT || columns == 0 || columns > LIMIT {
            return None;
        }
        self.resize(rows, columns);
        Some(self)
    }

    /// Reads a text that is only a matrix, and that the grid would write back the same. The
    /// cells stay in LaTeX, as the window of formulas.
    pub(super) fn matrix_in(text: &str, format: Format) -> Option<Self> {
        let latex = match format {
            Format::Typst => typst_math::to_latex(text)?,
            _ => text.to_owned(),
        };
        let table = Self::read_matrix(&latex)?;
        let Mode::Matrix(kind) = table.mode else {
            return None;
        };
        let bare = |text: &str| -> String {
            let text: String = text.chars().filter(|c| !c.is_whitespace()).collect();
            text.replace("\\\\\\end", "\\end")
        };
        (bare(&table.matrix(kind, "")) == bare(&latex)).then_some(table)
    }

    /// Reads a matrix, alone or between `$`.
    fn read_matrix(text: &str) -> Option<Self> {
        let (kind, body) = MATRICES.iter().enumerate().find_map(|(i, name)| {
            let (_, rest) = text.split_once(&format!("\\begin{{{name}}}"))?;
            Some((i, rest.split_once(&format!("\\end{{{name}}}"))?.0))
        })?;
        let rows: Vec<Vec<Cell>> = split_top(body, "\\\\")
            .into_iter()
            .map(remove_rules)
            .filter(|line| !line.trim().is_empty())
            .map(|line| {
                let cell = |text: &str| Cell {
                    text: text.trim().to_owned(),
                    ..Default::default()
                };
                split_top(&line, "&").into_iter().map(cell).collect()
            })
            .collect();
        let columns = rows.iter().map(Vec::len).max()?;
        let mut table = Self::new(1, columns, Format::Latex);
        table.mode = Mode::Matrix(kind);
        table.cells = rows;
        table.finish()
    }

    /// Reads the `|` lines of Markdown, and the caption after them.
    fn read_pipes(text: &str) -> Option<Self> {
        let mut lines = text.lines().map(str::trim).filter(|line| !line.is_empty());
        let split = |line: &str| -> Vec<String> {
            let line = line.strip_prefix('|').unwrap_or(line);
            let line = line
                .strip_suffix('|')
                .filter(|line| !line.ends_with('\\'))
                .unwrap_or(line);
            let cells = split_top(line, "|").into_iter();
            cells.map(|cell| cell.trim().to_owned()).collect()
        };
        let first = split(lines.next()?);
        let marks = split(lines.next()?);
        let is_mark = |cell: &String| cell.contains('-') && cell.chars().all(|c| "-:".contains(c));
        if first.len() != marks.len() || !marks.iter().all(is_mark) {
            return None;
        }
        let mut table = Self::new(1, marks.len(), Format::Markdown);
        table.columns = marks
            .iter()
            .map(|mark| match (mark.starts_with(':'), mark.ends_with(':')) {
                (true, true) => 'c',
                (false, true) => 'r',
                _ => 'l',
            })
            .collect();
        table.is_float = false;
        table.has_header = first.iter().any(|cell| !cell.is_empty());
        table.cells.clear();
        let cells = |line: Vec<String>| {
            let mut cells: Vec<_> = line
                .iter()
                .map(|code| Cell::from_code(Format::Markdown, code))
                .collect();
            cells.resize(marks.len(), Cell::default());
            cells
        };
        if table.has_header {
            table.cells.push(cells(first.clone()));
        }
        for line in lines {
            let caption = line.strip_prefix("Table:").or(line.strip_prefix(':'));
            if let Some(caption) = caption {
                table.caption = caption.trim().to_owned();
                table.is_float = true;
            } else if line.contains('|') {
                table.cells.push(cells(split(line)));
            }
        }
        table.finish()
    }

    /// Reads what `typst_code` writes, and the similar tables people write.
    fn read_typst(text: &str) -> Option<Self> {
        let at = text.find("table(")? + "table".len();
        let (arguments, _) = call(&text[at..])?;
        let named = |name: &str, text: &str| -> Option<String> {
            let part = text.trim().strip_prefix(name)?.trim_start();
            Some(part.strip_prefix(':')?.trim().to_owned())
        };
        // `[a][b]` after a call are arguments too.
        let blocks = |mut rest: &str| -> Option<Vec<String>> {
            let mut parts = Vec::new();
            while rest.starts_with('[') {
                let (_, after) = call(rest)?;
                parts.push(rest[..rest.len() - after.len()].to_owned());
                rest = after;
            }
            Some(parts)
        };
        let mut table = Self::new(1, 1, Format::Typst);
        table.lines = Lines::All;
        table.has_header = false;
        let mut aligns: Vec<char> = Vec::new();
        let mut cells: Vec<Cell> = Vec::new();
        let letter = |name: &str| match name.trim() {
            name if name.starts_with("right") => 'r',
            name if name.starts_with("center") => 'c',
            _ => 'l',
        };
        let mut waiting: Vec<String> = arguments.iter().map(|a| a.to_string()).collect();
        waiting.reverse();
        while let Some(part) = waiting.pop() {
            let part = part.trim();
            if part.is_empty() {
            } else if let Some(value) = named("columns", part) {
                let written = value.clone();
                let count = match value.strip_prefix('(') {
                    Some(_) => {
                        table.width = match value.contains("fr") {
                            true => Width::Line,
                            false => Width::Natural,
                        };
                        let list = call(&value)?;
                        let count = list.0.iter().filter(|part| !part.trim().is_empty());
                        let times = list.1.trim().strip_prefix('*');
                        count.count() * times.and_then(|n| n.trim().parse().ok()).unwrap_or(1)
                    }
                    None => value.parse().ok()?,
                };
                table.columns = vec!['l'; count.clamp(1, LIMIT)];
                table.kept.columns = Some((table.columns.len(), table.width, written));
            } else if let Some(value) = named("align", part) {
                if value.contains("=>") {
                    return None;
                }
                table.kept.align = value.clone();
                aligns = match value.starts_with('(') {
                    true => call(&value)?.0.iter().map(|name| letter(name)).collect(),
                    false => vec![letter(&value)],
                };
            } else if let Some(value) = named("stroke", part) {
                table.lines = match value.as_str() {
                    "none" => Lines::None,
                    value if value.contains("x: none") => Lines::Rows,
                    _ => {
                        table.kept.stroke = value;
                        table.lines
                    }
                };
            } else if part.starts_with("table.hline") {
                table.lines = Lines::Books;
            } else if let Some(rest) = part.strip_prefix("table.header") {
                table.has_header = true;
                let (inside, rest) = match rest.starts_with('(') {
                    true => call(rest)?,
                    false => (vec![], rest),
                };
                let mut inside: Vec<_> = inside.into_iter().map(str::to_owned).collect();
                inside.extend(blocks(rest)?);
                waiting.extend(inside.into_iter().rev());
            } else if let Some(rest) = part.strip_prefix("table.cell") {
                let (options, body) = if rest.starts_with('(') {
                    call(rest)?
                } else {
                    (vec![], rest)
                };
                let mut cell = Cell::from_code(Format::Typst, content(body)?);
                for option in options {
                    if let Some(count) = named("colspan", option) {
                        cell.columns = count.parse().ok()?;
                    } else if let Some(count) = named("rowspan", option) {
                        cell.rows = count.parse().ok()?;
                    } else if let Some(color) = named("fill", option)
                        && let Some(known) = COLORS
                            .iter()
                            .position(|(_, typst, _)| color == format!("{typst}.lighten(80%)"))
                    {
                        cell.fill = Some(known);
                    } else if !option.trim().is_empty() {
                        cell.options.push(option.trim().to_owned());
                    }
                }
                cells.push(cell);
            } else if part.starts_with('[') {
                cells.push(Cell::from_code(Format::Typst, content(part)?));
            } else if part.len() > 1 && part.starts_with('$') && part.ends_with('$') {
                cells.push(Cell::from_code(Format::Typst, part));
            } else if KEPT.iter().any(|name| named(name, part).is_some()) {
                table.kept.arguments.push(part.to_owned());
            } else {
                // Code that generates cells: only Typst knows what comes out.
                return None;
            }
        }
        let count = table.columns.len();
        for (i, column) in table.columns.iter_mut().enumerate() {
            *column = aligns.get(i % aligns.len().max(1)).copied().unwrap_or('l');
        }
        table.kept.aligned = table.columns.clone();
        // Each cell goes to the first place no other covers.
        table.cells.clear();
        let mut taken: Vec<Vec<bool>> = Vec::new();
        let mut at = 0;
        for mut cell in cells {
            cell.columns = cell.columns.clamp(1, count);
            loop {
                while taken.len() <= at / count {
                    taken.push(vec![false; count]);
                    table.cells.push(vec![Cell::default(); count]);
                }
                if !taken[at / count][at % count] {
                    break;
                }
                at += 1;
            }
            let (row, column) = (at / count, at % count);
            cell.columns = cell.columns.min(count - column);
            for r in row..row + cell.rows.clamp(1, LIMIT) {
                while taken.len() <= r {
                    taken.push(vec![false; count]);
                    table.cells.push(vec![Cell::default(); count]);
                }
                taken[r][column..column + cell.columns].fill(true);
            }
            if row == 0 && table.has_header {
                cell.styles[0] = false;
            }
            table.cells[row][column] = cell;
        }
        let figure = text.find("figure(").filter(|start| *start < at);
        table.is_float = figure.is_some();
        for part in match figure {
            Some(start) => call(&text[start + "figure".len()..])?.0,
            None => vec![],
        } {
            let part = part.trim();
            if let Some(value) = named("caption", part) {
                table.is_caption_below = !value.contains("position: top");
                let body = value.find('[').and_then(|at| content(&value[at..]));
                table.caption = body?.trim().to_owned();
            } else if FIGURE.iter().any(|name| named(name, part).is_some()) {
                table.kept.figure.push(part.to_owned());
            } else if !part.is_empty() && !part.starts_with("table(") {
                return None;
            }
        }
        let label = text.trim_end().strip_suffix('>');
        let label = label.and_then(|text| text.rsplit_once('<'));
        table.label = label.map(|(_, label)| label.to_owned()).unwrap_or_default();
        table.finish()
    }

    /// The matrix in a formula. `empty` fills the cells without text.
    pub(super) fn matrix(&self, kind: usize, empty: &str) -> String {
        let name = MATRICES[kind];
        let rows = self.cells.iter().map(|row| {
            let cells = row.iter().map(|cell| match cell.text.trim() {
                "" => empty,
                text => text,
            });
            format!("  {}", cells.collect::<Vec<_>>().join(" & "))
        });
        let rows = rows.collect::<Vec<_>>().join(" \\\\\n");
        format!("\\begin{{{name}}}\n{rows}\n\\end{{{name}}}")
    }

    pub(super) fn insertion(&self) -> Insertion {
        let (text, packages) = match (self.mode, self.format) {
            (Mode::Matrix(kind), Format::Typst) => {
                (typst_math::from_latex(&self.matrix(kind, "{}")), vec![])
            }
            (Mode::Matrix(kind), _) => (self.matrix(kind, ""), vec!["amsmath"]),
            (_, Format::Typst) => (self.typst_code(), vec![]),
            (_, Format::Markdown) => (self.markdown_code(), vec![]),
            _ => self.latex_code(),
        };
        Insertion {
            text,
            packages,
            is_math: self.mode != Mode::Table,
            ..Default::default()
        }
    }

    fn markdown_code(&self) -> String {
        let count = self.columns.len();
        let mut rows: Vec<Vec<String>> = Vec::new();
        if !self.has_header {
            rows.push(vec![String::new(); count]);
        }
        for row in &self.cells {
            let code = |cell: &Cell| cell.code(Format::Markdown, false).replace('\n', " ");
            rows.push(row.iter().map(code).collect());
        }
        let size = |text: &String| text.chars().count();
        let widths: Vec<usize> = (0..count)
            .map(|c| {
                rows.iter()
                    .map(|row| size(&row[c]))
                    .max()
                    .unwrap_or(0)
                    .max(3)
            })
            .collect();
        let line = |cells: Vec<String>| format!("| {} |\n", cells.join(" | "));
        let mut text = String::new();
        for (r, row) in rows.iter().enumerate() {
            let cells = row.iter().zip(&widths).zip(&self.columns);
            let cells = cells.map(|((text, width), align)| {
                let free = width - size(text);
                let left = match align {
                    'r' => free,
                    'c' => free / 2,
                    _ => 0,
                };
                format!("{}{text}{}", " ".repeat(left), " ".repeat(free - left))
            });
            text += &line(cells.collect());
            if r == 0 {
                let marks = widths.iter().zip(&self.columns);
                let marks = marks.map(|(width, align)| match align {
                    'r' => format!("{}:", "-".repeat(width - 1)),
                    'c' => format!(":{}:", "-".repeat(width - 2)),
                    _ => "-".repeat(*width),
                });
                text += &line(marks.collect());
            }
        }
        if self.is_float && !self.caption.trim().is_empty() {
            text += &format!("\n: {}\n", self.caption.trim());
        }
        text.trim_end().to_owned()
    }

    fn typst_code(&self) -> String {
        let count = self.columns.len();
        let name = |align: &char| match align {
            'r' => "right",
            'c' => "center",
            _ => "left",
        };
        let columns = match self.width {
            width
                if let Some((columns, kept, code)) = &self.kept.columns
                    && (*columns, *kept) == (count, width) =>
            {
                code.clone()
            }
            Width::Line if count == 1 => "(1fr,)".to_owned(),
            Width::Line => format!("({})", vec!["1fr"; count].join(", ")),
            _ => count.to_string(),
        };
        let align = if !self.kept.align.is_empty() && self.kept.aligned == self.columns {
            self.kept.align.clone()
        } else if self.columns.iter().all(|align| *align == self.columns[0]) {
            name(&self.columns[0]).to_owned()
        } else {
            let names: Vec<_> = self.columns.iter().map(name).collect();
            format!("({})", names.join(", "))
        };
        let mut lines = vec![format!("columns: {columns},"), format!("align: {align},")];
        match self.lines {
            Lines::All if self.kept.stroke.is_empty() => {}
            Lines::All => lines.push(format!("stroke: {},", self.kept.stroke)),
            Lines::Rows => lines.push("stroke: (x: none, y: 0.5pt),".into()),
            _ => lines.push("stroke: none,".into()),
        }
        lines.extend(self.kept.arguments.iter().map(|part| format!("{part},")));
        let has_rules = self.lines == Lines::Books;
        if has_rules {
            lines.push("table.hline(),".into());
        }
        for r in 0..self.cells.len() {
            let mut row: Vec<String> = Vec::new();
            for c in (0..count).filter(|c| self.owner(r, *c) == (r, *c)) {
                let cell = &self.cells[r][c];
                let body = format!("[{}]", cell.code(Format::Typst, r == 0 && self.has_header));
                let mut options = Vec::new();
                if cell.columns > 1 {
                    options.push(format!("colspan: {}", cell.columns));
                }
                if cell.rows > 1 {
                    options.push(format!("rowspan: {}", cell.rows));
                }
                if let Some(color) = cell.fill {
                    options.push(format!("fill: {}.lighten(80%)", COLORS[color].1));
                }
                let kept = cell.options.iter();
                let kept = kept.filter(|part| cell.fill.is_none() || !part.starts_with("fill"));
                options.extend(kept.cloned());
                row.push(match options.is_empty() {
                    true => body,
                    false => format!("table.cell({}){body}", options.join(", ")),
                });
            }
            let row = row.join(", ");
            // A header repeats on each page, and no cell can leave it.
            let is_header = r == 0 && self.has_header;
            if is_header && self.cells[0].iter().all(|cell| cell.rows == 1) {
                lines.push(format!("table.header({row}),"));
            } else if !row.is_empty() {
                lines.push(format!("{row},"));
            }
            if is_header && has_rules && self.cells.len() > 1 {
                lines.push("table.hline(stroke: 0.5pt),".into());
            }
        }
        if has_rules {
            lines.push("table.hline(),".into());
        }
        if !self.is_float {
            return format!("#table(\n  {}\n)", lines.join("\n  "));
        }
        let caption = match (self.caption.trim(), self.is_caption_below) {
            ("", _) => String::new(),
            (caption, true) => format!("  caption: [{caption}],\n"),
            (caption, false) => {
                format!("  caption: figure.caption(position: top)[{caption}],\n")
            }
        };
        let label = match self.label.trim() {
            "" => String::new(),
            label => format!(" <{label}>"),
        };
        let table = lines.join("\n    ");
        let kept = self.kept.figure.iter().map(|part| format!("  {part},\n"));
        let kept: String = kept.collect();
        format!("#figure(\n  table(\n    {table}\n  ),\n{caption}{kept}){label}")
    }

    fn latex_code(&self) -> (String, Vec<&'static str>) {
        let mut packages = Vec::new();
        let bar = if self.lines == Lines::All { "|" } else { "" };
        let columns: Vec<&str> = self
            .columns
            .iter()
            .map(|align| match (align, self.width) {
                ('c', Width::Line) => ">{\\centering\\arraybackslash}X",
                ('r', Width::Line) => ">{\\raggedleft\\arraybackslash}X",
                (_, Width::Line) => "X",
                ('c', _) => "c",
                ('r', _) => "r",
                _ => "l",
            })
            .collect();
        let columns = format!("{bar}{}{bar}", columns.join(bar));
        let count = self.columns.len();
        let rule = |name: &str| match self.lines {
            Lines::Books => format!("\\{name}rule\n"),
            Lines::All | Lines::Rows => "\\hline\n".into(),
            Lines::None => String::new(),
        };
        let is_long = self.width == Width::Pages;
        let mut body = rule("top");
        for r in 0..self.cells.len() {
            let mut line: Vec<String> = Vec::new();
            let mut c = 0;
            while c < count {
                let (top, left) = self.owner(r, c);
                let cell = &self.cells[top][left];
                let mut text = String::new();
                if top == r {
                    text = cell.code(Format::Latex, r == 0 && self.has_header);
                }
                if let Some(color) = cell.fill {
                    let space = if text.is_empty() { "" } else { " " };
                    text = format!("\\cellcolor{{{}!20}}{space}{text}", COLORS[color].0);
                    packages.extend(["xcolor", "colortbl"]);
                }
                if cell.rows > 1 && top == r {
                    text = format!("\\multirow{{{}}}{{*}}{{{text}}}", cell.rows);
                    packages.push("multirow");
                }
                if cell.columns > 1 {
                    let left_bar = if left == 0 { bar } else { "" };
                    text = format!(
                        "\\multicolumn{{{}}}{{{left_bar}c{bar}}}{{{text}}}",
                        cell.columns
                    );
                }
                line.push(text);
                c = left + cell.columns.max(1);
            }
            body += &format!("{} \\\\\n", line.join(" & "));
            let is_header = r == 0 && self.has_header;
            if r + 1 == self.cells.len() {
                body += &rule("bottom");
            } else if matches!(self.lines, Lines::All | Lines::Rows) {
                body += &self.partial_rule(r + 1);
            } else if is_header {
                body += &rule("mid");
            }
            if is_header && is_long {
                body += "\\endhead\n";
            }
        }
        if self.lines == Lines::Books {
            packages.push("booktabs");
        }
        let caption = self.caption.trim();
        let label = match self.label.trim() {
            "" => String::new(),
            label => format!("\\label{{{label}}}"),
        };
        if is_long {
            packages.push("longtable");
        }
        if self.width == Width::Line {
            packages.push("tabularx");
        }
        packages.sort_unstable();
        packages.dedup();
        // First `xcolor`, which `colortbl` uses.
        packages.sort_by_key(|name| *name != "xcolor");
        let (name, before) = match self.width {
            Width::Natural => ("tabular", ""),
            Width::Line => ("tabularx", "{\\linewidth}"),
            Width::Pages => {
                let title = format!("\\caption{{{caption}}}{label} \\\\\n");
                let title = if self.is_float { title } else { String::new() };
                let (above, below) = match self.is_caption_below {
                    true => (String::new(), title),
                    false => (title, String::new()),
                };
                let text = format!(
                    "\\begin{{longtable}}{{{columns}}}\n{above}{body}{below}\\end{{longtable}}"
                );
                return (text, packages);
            }
        };
        let text = format!("\\begin{{{name}}}{before}{{{columns}}}\n{body}\\end{{{name}}}");
        if !self.is_float {
            return (text, packages);
        }
        let text = format!("  {}\n", text.replace('\n', "\n  "));
        let mut title = format!("  \\caption{{{caption}}}\n");
        if !label.is_empty() {
            title += &format!("  {label}\n");
        }
        let body = match self.is_caption_below {
            true => text + &title,
            false => title + &text,
        };
        let text = format!("\\begin{{table}}[htbp]\n  \\centering\n{body}\\end{{table}}");
        (text, packages)
    }

    /// `\hline`, or pieces of `\cline` around the cells merged downwards.
    fn partial_rule(&self, row: usize) -> String {
        let is_open = |c: usize| self.owner(row, c).0 == row;
        let count = self.columns.len();
        if (0..count).all(is_open) {
            return "\\hline\n".into();
        }
        let mut text = String::new();
        let mut c = 0;
        while c < count {
            let start = c;
            while c < count && is_open(c) {
                c += 1;
            }
            if c > start {
                text += &format!("\\cline{{{}-{c}}}", start + 1);
            }
            c += 1;
        }
        text + "\n"
    }
}

/// `(a, b)rest` of Typst: the parts between commas, and what comes after. Inside `[…]`
/// only the brackets count, because the rest is text.
pub(super) fn call(text: &str) -> Option<(Vec<&str>, &str)> {
    let mut parts = Vec::new();
    let mut open: Vec<char> = Vec::new();
    let (mut start, mut escaped, mut in_text) = (1, false, false);
    for (i, c) in text.char_indices() {
        let in_content = open.last() == Some(&'[');
        match c {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '"' if !in_content => in_text = !in_text,
            _ if in_text => {}
            '(' | '{' if in_content => {}
            ')' | '}' if in_content => {}
            '(' | '[' | '{' => open.push(c),
            ')' | ']' | '}' => {
                open.pop()?;
                if open.is_empty() {
                    parts.push(&text[start..i]);
                    return Some((parts, &text[i + 1..]));
                }
            }
            ',' if open.len() == 1 && !in_content => {
                parts.push(&text[start..i]);
                start = i + 1;
            }
            _ if open.is_empty() => return None,
            _ => {}
        }
    }
    None
}
/// The text between `[` and its `]`.
fn content(text: &str) -> Option<&str> {
    let text = text.trim();
    let (_, rest) = call(text)?;
    text.get(1..text.len() - rest.len() - 1)
}

/// The table around a byte of the text, with the caption.
pub(super) fn around(text: &str, at: usize, format: Format) -> Option<Range<usize>> {
    match format {
        Format::Latex => {
            let names = ["table", "table*", "longtable", "tabular", "tabularx"];
            let found = names
                .iter()
                .filter_map(|name| crate::latex::enclosing(text, at, &[name]));
            found.max_by_key(Range::len)
        }
        Format::Markdown => {
            let mut start = text[..at].rfind('\n').map_or(0, |at| at + 1);
            let is_row = |line: &str| line.trim_start().starts_with('|') || line.contains(" | ");
            let line_at = |start: usize| text[start..].split_inclusive('\n').next();
            if !is_row(line_at(start)?) {
                return None;
            }
            while start > 0 {
                let before = text[..start - 1].rfind('\n').map_or(0, |at| at + 1);
                if !is_row(&text[before..start]) {
                    break;
                }
                start = before;
            }
            let mut end = start;
            while let Some(line) = line_at(end).filter(|line| is_row(line)) {
                end += line.len();
            }
            let mut rest = end;
            while let Some(line) = line_at(rest).filter(|line| line.trim().is_empty()) {
                rest += line.len();
            }
            if let Some(line) = line_at(rest).filter(|line| line.starts_with(':')) {
                end = rest + line.len();
            }
            Some(start..start + text[start..end].trim_end().len())
        }
        Format::Typst => {
            let calls = text
                .match_indices("#figure(")
                .chain(text.match_indices("#table("));
            let found = calls.filter_map(|(start, name)| {
                let open = start + name.len() - 1;
                let (_, rest) = call(&text[open..])?;
                let mut end = text.len() - rest.len();
                if let Some(label) = rest.trim_start_matches(' ').strip_prefix('<')
                    && let Some(size) = label
                        .find('>')
                        .filter(|size| !label[..*size].contains('\n'))
                {
                    end = text.len() - label.len() + size + 1;
                }
                let is_table = text[start..end].contains("table(");
                ((start..=end).contains(&at) && is_table).then_some(start..end)
            });
            found.max_by_key(Range::len)
        }
        Format::Plain => None,
    }
}
