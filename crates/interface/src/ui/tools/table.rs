//! Edits a table or a matrix as a grid, merged cells included, and writes its
//! LaTeX. `grid.rs` draws the cells and follows the keyboard and the pointer.
use super::{Answer, Desk, Insertion, Panel, formula_button, paint_formula, tool_button};
use crate::{
    i18n::tr,
    ui::{dialogs::*, widgets},
};
use egui::Event;
use std::ops::RangeInclusive;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Cell {
    pub text: String,
    pub columns: usize,
    pub rows: usize,
}
impl Default for Cell {
    fn default() -> Self {
        Self {
            text: String::new(),
            columns: 1,
            rows: 1,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Mode {
    Table,
    /// One of `MATRICES`.
    Matrix(usize),
}
/// The environments of `amsmath`, by what is around the numbers.
const MATRICES: [&str; 7] = [
    "pmatrix", "bmatrix", "Bmatrix", "vmatrix", "Vmatrix", "matrix", "cases",
];

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Lines {
    /// `booktabs`: a rule above, below and under the header.
    Books,
    All,
    None,
}

type Sheet = (Vec<Vec<Cell>>, Vec<char>);

pub struct Table {
    pub(super) mode: Mode,
    pub(super) cells: Vec<Vec<Cell>>,
    /// `l`, `c` or `r`.
    pub(super) columns: Vec<char>,
    pub(super) lines: Lines,
    pub(super) has_header: bool,
    is_float: bool,
    caption: String,
    label: String,
    /// Where the selection started and where it is now: row, column.
    pub(super) selected: [(usize, usize); 2],
    pub(super) typing: Option<super::grid::Typing>,
    pub(super) held: Option<super::grid::Held>,
    pub(super) undo: Vec<Sheet>,
    pub(super) redo: Vec<Sheet>,
    /// Where a run of Tabs began: Enter goes back to this column.
    pub(super) row_start: Option<usize>,
    /// The grid takes the keyboard in the next frame.
    pub(super) wants_focus: bool,
    /// The selection moved and must be on the screen.
    pub(super) wants_view: bool,
    /// What the text bar had is already in `undo`.
    is_bar_kept: bool,
}

/// The most a grid holds; larger tables belong in a file.
pub(super) const LIMIT: usize = 60;

impl Table {
    fn new(rows: usize, columns: usize) -> Self {
        Self {
            mode: Mode::Table,
            cells: vec![vec![Cell::default(); columns]; rows],
            columns: vec!['c'; columns],
            lines: Lines::Books,
            has_header: true,
            is_float: true,
            caption: String::new(),
            label: String::new(),
            selected: [(0, 0); 2],
            typing: None,
            held: None,
            undo: vec![],
            redo: vec![],
            row_start: None,
            wants_focus: true,
            wants_view: false,
            is_bar_kept: false,
        }
    }

    /// Opens the table selected in the editor, or pasted rows, or an empty one.
    pub fn open(selection: &str) -> Self {
        Self::parse(selection)
            .or_else(|| Self::parse_matrix(selection))
            .or_else(|| {
                let mut table = Self::new(1, 1);
                table.paste(selection).then_some(table)
            })
            .unwrap_or_else(|| Self::new(3, 3))
    }

    pub(super) fn area(&self) -> (RangeInclusive<usize>, RangeInclusive<usize>) {
        let [a, b] = self.selected;
        (a.0.min(b.0)..=a.0.max(b.0), a.1.min(b.1)..=a.1.max(b.1))
    }

    /// The cell that covers a position. Merged cells cover their neighbors.
    pub(super) fn owner(&self, row: usize, column: usize) -> (usize, usize) {
        for r in 0..=row {
            for c in 0..=column {
                let cell = &self.cells[r][c];
                if r + cell.rows > row
                    && c + cell.columns > column
                    && (cell.rows, cell.columns) != (1, 1)
                {
                    return (r, c);
                }
            }
        }
        (row, column)
    }

    fn split(&mut self) {
        let (rows, columns) = self.area();
        for r in rows {
            for c in columns.clone() {
                let (r, c) = self.owner(r, c);
                self.cells[r][c].rows = 1;
                self.cells[r][c].columns = 1;
            }
        }
    }

    fn merge(&mut self) {
        self.split();
        let (rows, columns) = self.area();
        let mut words = Vec::new();
        for r in rows.clone() {
            for c in columns.clone() {
                let text = std::mem::take(&mut self.cells[r][c].text);
                if !text.trim().is_empty() {
                    words.push(text.trim().to_owned());
                }
            }
        }
        let corner = (*rows.start(), *columns.start());
        self.cells[corner.0][corner.1] = Cell {
            text: words.join(" "),
            rows: rows.count(),
            columns: columns.count(),
        };
        self.selected = [corner; 2];
    }

    /// Splits what the change would cut, then changes the size.
    fn resize(&mut self, rows: usize, columns: usize) {
        let (rows, columns) = (rows.clamp(1, LIMIT), columns.clamp(1, LIMIT));
        for (r, row) in self.cells.iter_mut().enumerate() {
            for (c, cell) in row.iter_mut().enumerate() {
                if r + cell.rows > rows || c + cell.columns > columns {
                    (cell.rows, cell.columns) = (1, 1);
                }
            }
            row.resize(columns, Cell::default());
        }
        self.cells.resize(rows, vec![Cell::default(); columns]);
        self.columns.resize(columns, 'c');
        for place in &mut self.selected {
            *place = (place.0.min(rows - 1), place.1.min(columns - 1));
        }
    }

    pub(super) fn insert_row(&mut self, at: usize) {
        for r in 0..at.min(self.cells.len()) {
            for cell in &mut self.cells[r] {
                if r + cell.rows > at {
                    cell.rows += 1;
                }
            }
        }
        let row = vec![Cell::default(); self.columns.len()];
        self.cells.insert(at, row);
    }

    pub(super) fn insert_column(&mut self, at: usize) {
        for row in &mut self.cells {
            for (c, cell) in row.iter_mut().enumerate() {
                if c < at && c + cell.columns > at {
                    cell.columns += 1;
                }
            }
            row.insert(at, Cell::default());
        }
        let align = self.columns[at.saturating_sub(1)];
        self.columns.insert(at, align);
    }

    pub(super) fn remove(&mut self, is_row: bool) {
        self.split();
        let (rows, columns) = self.area();
        let (range, count) = if is_row {
            (rows, self.cells.len())
        } else {
            (columns, self.columns.len())
        };
        if range.clone().count() >= count {
            return;
        }
        // A merged cell that crosses the removed part loses its shape.
        for (r, row) in self.cells.iter_mut().enumerate() {
            for (c, cell) in row.iter_mut().enumerate() {
                let (start, length) = if is_row {
                    (r, cell.rows)
                } else {
                    (c, cell.columns)
                };
                if start <= *range.end() && start + length > *range.start() {
                    (cell.rows, cell.columns) = (1, 1);
                }
            }
        }
        if is_row {
            self.cells.drain(range);
        } else {
            for row in &mut self.cells {
                row.drain(range.clone());
            }
            self.columns.drain(range);
        }
        self.resize(self.cells.len(), self.columns.len());
    }

    /// Puts what was copied from anywhere at the selected cell.
    pub(super) fn paste_over(&mut self, text: &str) {
        let place = self.area();
        let place = (*place.0.start(), *place.1.start());
        self.selected = [place; 2];
        let lines: Vec<&str> = text.trim_end().lines().collect();
        let marks = |mark: char| lines.iter().map(move |line| line.matches(mark).count());
        let is_number = |line: &&str| {
            let digits = line.trim().trim_start_matches('-').replacen(',', "", 1);
            !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit() || c == '.')
        };
        // Commas make columns only when every line has as many of them.
        let has_columns = text.contains('\t')
            || lines.len() > 1
                && !lines.iter().all(is_number)
                && ['|', ';', ','].into_iter().any(|mark| {
                    let first = marks(mark).next().unwrap_or(0);
                    first > 0 && marks(mark).all(|count| count == first)
                });
        if has_columns && self.paste(text) {
            let size = self.pasted_size(text);
            self.selected[1] = (
                (place.0 + size.0).min(self.cells.len()) - 1,
                (place.1 + size.1).min(self.columns.len()) - 1,
            );
            return;
        }
        let rows = place.0 + lines.len();
        self.resize(self.cells.len().max(rows), self.columns.len());
        for (row, line) in self.cells[place.0..].iter_mut().zip(&lines) {
            row[place.1].text = escape(line.trim());
        }
        self.selected[1] = (rows.min(self.cells.len()) - 1, place.1);
    }

    fn pasted_size(&self, text: &str) -> (usize, usize) {
        let mut sheet = Self::new(1, 1);
        sheet.paste(text);
        (sheet.cells.len(), sheet.columns.len())
    }

    /// Fills the grid from a spreadsheet, CSV or `|` rows. The selected cell
    /// receives the first value.
    fn paste(&mut self, text: &str) -> bool {
        let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
        let Some(first) = lines.first() else {
            return false;
        };
        let Some(mark) = ['\t', '|', ';', ',']
            .into_iter()
            .find(|m| first.contains(*m))
        else {
            return false;
        };
        let rows: Vec<Vec<String>> = lines
            .iter()
            .map(|line| line.trim_matches(|c| c == '|' || c == ' ').split(mark))
            // The `|---|---|` line of Markdown.
            .filter(|cells| {
                !cells
                    .clone()
                    .all(|c| !c.is_empty() && c.trim().chars().all(|c| "-:".contains(c)))
            })
            .map(|cells| cells.map(|c| escape(c.trim().trim_matches('"'))).collect())
            .collect();
        let (top, left) = self.selected[0];
        let width = rows.iter().map(Vec::len).max().unwrap_or(0);
        self.resize(
            self.cells.len().max(top + rows.len()),
            self.columns.len().max(left + width),
        );
        for (r, row) in rows.into_iter().enumerate() {
            for (c, text) in row.into_iter().enumerate() {
                if let Some(cell) = self
                    .cells
                    .get_mut(top + r)
                    .and_then(|row| row.get_mut(left + c))
                {
                    cell.text = text;
                }
            }
        }
        true
    }

    /// Reads a `tabular`, with or without the `table` around it.
    fn parse(text: &str) -> Option<Self> {
        let body_start = text.find("\\begin{tabular}")? + "\\begin{tabular}".len();
        let end = text.find("\\end{tabular}")?;
        let mut rest = text.get(body_start..end)?.trim_start();
        if rest.starts_with('[') {
            rest = rest.split_once(']')?.1;
        }
        let (specification, body) = argument(rest)?;
        let columns: Vec<char> = plain_columns(specification);
        if columns.is_empty() || columns.len() > LIMIT {
            return None;
        }
        let mut table = Self::new(1, columns.len());
        table.lines = if body.contains("rule") {
            Lines::Books
        } else if specification.contains('|') || body.contains("\\hline") {
            Lines::All
        } else {
            Lines::None
        };
        table.columns = columns;
        table.is_float = text.contains("\\begin{table}");
        let command = |name: &str| {
            let at = text.find(name)? + name.len();
            Some(argument(&text[at..])?.0.to_owned())
        };
        table.caption = command("\\caption").unwrap_or_default();
        table.label = command("\\label").unwrap_or_default();
        table.has_header = body.contains("\\midrule") || body.contains("\\textbf");
        table.cells.clear();
        for line in split_top(body, "\\\\") {
            let line = remove_rules(line);
            if line.trim().is_empty() {
                continue;
            }
            let mut row = vec![Cell::default(); table.columns.len()];
            let mut column = 0;
            for text in split_top(&line, "&") {
                let mut cell = Cell {
                    text: text.trim().to_owned(),
                    ..Default::default()
                };
                if let Some(rest) = cell.text.strip_prefix("\\multicolumn") {
                    let (count, rest) = argument(rest)?;
                    let (_, rest) = argument(rest)?;
                    cell.columns = count.trim().parse().ok()?;
                    cell.text = argument(rest)?.0.trim().to_owned();
                }
                if let Some(rest) = cell.text.strip_prefix("\\multirow") {
                    let (count, rest) = argument(rest)?;
                    let (_, rest) = argument(rest)?;
                    cell.rows = count.trim().parse().ok()?;
                    cell.text = argument(rest)?.0.trim().to_owned();
                }
                if let Some(bold) = cell.text.strip_prefix("\\textbf")
                    && table.cells.is_empty()
                    && let Some((inner, "")) = argument(bold)
                {
                    cell.text = inner.to_owned();
                }
                let width = cell.columns;
                *row.get_mut(column)? = cell;
                column += width;
            }
            table.cells.push(row);
        }
        let rows = table.cells.len();
        if rows == 0 || rows > LIMIT {
            return None;
        }
        table.resize(rows, table.columns.len());
        Some(table)
    }

    /// Reads a matrix, alone or between `$`.
    fn parse_matrix(text: &str) -> Option<Self> {
        let (kind, body) = MATRICES.iter().enumerate().find_map(|(i, name)| {
            let (_, rest) = text.split_once(&format!("\\begin{{{name}}}"))?;
            Some((i, rest.split_once(&format!("\\end{{{name}}}"))?.0))
        })?;
        let rows: Vec<Vec<String>> = split_top(body, "\\\\")
            .into_iter()
            .map(remove_rules)
            .filter(|line| !line.trim().is_empty())
            .map(|line| {
                let cells = split_top(&line, "&");
                cells.iter().map(|cell| cell.trim().to_owned()).collect()
            })
            .collect();
        let columns = rows.iter().map(Vec::len).max()?;
        if rows.len() > LIMIT || columns > LIMIT {
            return None;
        }
        let mut table = Self::new(rows.len(), columns);
        table.mode = Mode::Matrix(kind);
        for (cells, texts) in table.cells.iter_mut().zip(rows) {
            for (cell, text) in cells.iter_mut().zip(texts) {
                cell.text = text;
            }
        }
        Some(table)
    }

    /// The matrix as one formula. `empty` fills the cells without text.
    fn matrix(&self, kind: usize, empty: &str) -> String {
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

    fn insertion(&self) -> Insertion {
        if let Mode::Matrix(kind) = self.mode {
            return Insertion {
                text: self.matrix(kind, ""),
                packages: vec!["amsmath"],
                is_math: true,
                ..Default::default()
            };
        }
        let mut packages = Vec::new();
        let bar = if self.lines == Lines::All { "|" } else { "" };
        let columns: Vec<String> = self.columns.iter().map(char::to_string).collect();
        let columns = format!("{bar}{}{bar}", columns.join(bar));
        let count = self.columns.len();
        let mut body = String::new();
        let rule = |name: &str| match self.lines {
            Lines::Books => format!("\\{name}rule\n"),
            Lines::All => "\\hline\n".into(),
            Lines::None => String::new(),
        };
        body += &rule("top");
        for r in 0..self.cells.len() {
            let mut line: Vec<String> = Vec::new();
            let mut c = 0;
            while c < count {
                let (top, left) = self.owner(r, c);
                let cell = &self.cells[top][left];
                let mut text = if top == r {
                    cell.text.trim().to_owned()
                } else {
                    String::new()
                };
                let is_bold = wrapped(&text, "\\textbf").is_some();
                if r == 0 && self.has_header && !text.is_empty() && !is_bold {
                    text = format!("\\textbf{{{text}}}");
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
            if r + 1 == self.cells.len() {
                body += &rule("bottom");
            } else if self.lines == Lines::All {
                body += &self.partial_rule(r + 1);
            } else if r == 0 && self.has_header {
                body += &rule("mid");
            }
        }
        if self.lines == Lines::Books {
            packages.push("booktabs");
        }
        packages.sort_unstable();
        packages.dedup();
        let mut text = format!("\\begin{{tabular}}{{{columns}}}\n{body}\\end{{tabular}}");
        if self.is_float {
            let caption = format!("  \\caption{{{}}}\n", self.caption.trim());
            let label = match self.label.trim() {
                "" => String::new(),
                label => format!("  \\label{{{label}}}\n"),
            };
            let text_in = text.replace('\n', "\n  ");
            text = format!(
                "\\begin{{table}}[htbp]\n  \\centering\n{caption}{label}  {text_in}\n\\end{{table}}"
            );
        }
        Insertion {
            text,
            packages,
            ..Default::default()
        }
    }

    /// `\hline`, or `\cline` pieces around the cells merged downwards.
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

/// What is inside when the whole text is one `\textbf{…}`.
pub(super) fn wrapped<'a>(text: &'a str, command: &str) -> Option<&'a str> {
    let (inside, rest) = argument(text.trim().strip_prefix(command)?)?;
    rest.is_empty().then_some(inside)
}

/// `{inside} rest`, minding inner braces.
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

/// `|l|p{3cm}|` has the columns `l` and `l`.
fn plain_columns(specification: &str) -> Vec<char> {
    let mut columns = Vec::new();
    let mut depth = 0;
    for c in specification.chars() {
        match c {
            '{' => depth += 1,
            '}' => depth -= 1,
            'l' | 'c' | 'r' if depth == 0 => columns.push(c),
            'p' | 'm' | 'b' | 'X' | 'S' if depth == 0 => columns.push('l'),
            _ => {}
        }
    }
    columns
}

/// Splits outside of braces. `\&` is a character, not a mark.
fn split_top<'a>(text: &'a str, mark: &str) -> Vec<&'a str> {
    let mut parts = Vec::new();
    let (mut depth, mut start, mut i) = (0, 0, 0);
    while i < text.len() {
        let rest = &text[i..];
        if depth == 0 && rest.starts_with(mark) {
            parts.push(&text[start..i]);
            i += mark.len();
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

fn remove_rules(line: &str) -> String {
    static RULE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"\\(?:hline|toprule|midrule|bottomrule|cline\{[^}]*\}|cmidrule(?:\([^)]*\))?\{[^}]*\})|^\s*\[[^\]]*\]").unwrap()
    });
    RULE.replace_all(line, "").into_owned()
}

/// Text from a spreadsheet, made safe for LaTeX.
fn escape(text: &str) -> String {
    let mut result = String::new();
    for c in text.chars() {
        if matches!(c, '&' | '%' | '#' | '_' | '$') {
            result.push('\\');
        }
        result.push(c);
    }
    result
}

impl Table {
    /// Buttons that change the selected cells.
    fn tools(&mut self, ui: &mut egui::Ui, config: &crate::config::Config) {
        let (rows, columns) = self.area();
        let many = rows.clone().count() * columns.clone().count() > 1;
        let (r, c) = self.selected[0];
        let is_merged = self.cells[r][c].rows * self.cells[r][c].columns > 1;
        let is_table = self.mode == Mode::Table;
        let mut chosen = "";
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 3.;
            let mut button = |ui: &mut egui::Ui, icon, name, tip, is_enabled, is_on| {
                // A disabled part does not go to the next line by itself.
                if ui.available_size_before_wrap().x < widgets::tool_width(ui, config, name) {
                    ui.end_row();
                }
                let button = ui.add_enabled_ui(is_enabled, |ui| {
                    tool_button(ui, config, icon, name, tip, is_on).clicked()
                });
                if button.inner {
                    chosen = icon;
                }
            };
            button(
                ui,
                "undo",
                "Undo",
                "Undo (Ctrl+Z)",
                !self.undo.is_empty(),
                false,
            );
            button(
                ui,
                "redo",
                "Redo",
                "Redo (Ctrl+Y)",
                !self.redo.is_empty(),
                false,
            );
            if is_table {
                ui.separator();
                button(ui, "bold", "B", "Bold (Ctrl+B)", true, false);
                button(ui, "italic", "I", "Italic (Ctrl+I)", true, false);
                ui.separator();
                for (align, icon, name, tip) in [
                    ('l', "align_left", "Left", "Align the columns to the left"),
                    ('c', "align_center", "Center", "Center the columns"),
                    (
                        'r',
                        "align_right",
                        "Right",
                        "Align the columns to the right",
                    ),
                ] {
                    let is_on = columns.clone().all(|c| self.columns[c] == align);
                    button(ui, icon, name, tip, true, is_on);
                }
                ui.separator();
                button(
                    ui,
                    "merge",
                    "Merge",
                    "Merge the selected cells",
                    many,
                    false,
                );
                button(
                    ui,
                    "split",
                    "Split",
                    "Split the merged cell",
                    is_merged,
                    false,
                );
            }
            ui.separator();
            let has_room = (self.cells.len() < LIMIT, self.columns.len() < LIMIT);
            let (tip, name) = ("Insert row below", "+ Row");
            button(ui, "add_row", name, tip, has_room.0, false);
            let (tip, name) = ("Insert column to the right", "+ Column");
            button(ui, "add_column", name, tip, has_room.1, false);
            let (tip, name) = ("Delete the selected rows", "− Row");
            button(
                ui,
                "delete_row",
                name,
                tip,
                rows.clone().count() < self.cells.len(),
                false,
            );
            let (tip, name) = ("Delete the selected columns", "− Column");
            let is_part = columns.clone().count() < self.columns.len();
            button(ui, "delete_column", name, tip, is_part, false);
        });
        if chosen.is_empty() {
            return;
        }
        self.leave(false);
        self.wants_focus = true;
        match chosen {
            "undo" => return self.step_back(false),
            "redo" => return self.step_back(true),
            "bold" => return self.restyle("\\textbf"),
            "italic" => return self.restyle("\\textit"),
            _ => self.keep(),
        }
        match chosen {
            "merge" => self.merge(),
            "split" => self.split(),
            "add_row" => self.insert_row(rows.end() + 1),
            "add_column" => self.insert_column(columns.end() + 1),
            "delete_row" => self.remove(true),
            "delete_column" => self.remove(false),
            _ => {
                let align = match chosen {
                    "align_left" => 'l',
                    "align_right" => 'r',
                    _ => 'c',
                };
                self.columns[columns].fill(align);
            }
        }
    }

    /// The name of the selected cell and all of its text, as in a spreadsheet.
    fn text_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let (r, c) = self.owner(self.selected[0].0, self.selected[0].1);
            let name = format!("{}{}", super::grid::column_name(c), r + 1);
            let size = egui::vec2(40., ui.spacing().interact_size.y);
            ui.add_sized(size, egui::Label::new(egui::RichText::new(name).strong()));
            let before = (self.cells.clone(), self.columns.clone());
            let field = egui::TextEdit::singleline(&mut self.cells[r][c].text)
                .id(egui::Id::new("table_text"))
                .hint_text(tr("Text of the cell; LaTeX works here"))
                .desired_width(f32::INFINITY);
            let field = ui.add(field);
            if field.gained_focus() {
                self.typing = None;
            }
            if field.changed() && self.typing.is_none() {
                // One step back for each visit to the field.
                if !self.is_bar_kept {
                    self.undo.push(before);
                    self.redo.clear();
                }
                self.is_bar_kept = true;
            }
            if field.lost_focus() {
                self.is_bar_kept = false;
                self.wants_focus |= ui.input(|i| i.key_pressed(egui::Key::Enter));
            }
        });
    }

    fn table_settings(&mut self, ui: &mut egui::Ui, desk: &Desk<'_>) {
        ui.horizontal_wrapped(|ui| {
            for (lines, name, tip) in [
                (
                    Lines::Books,
                    "Book rules",
                    "Rules above, below and under the header",
                ),
                (Lines::All, "All lines", "A line around every cell"),
                (Lines::None, "No lines", "Only the text"),
            ] {
                let is_on = self.lines == lines;
                let button = widgets::choice_button(ui, desk.config, name, is_on);
                if button.on_hover_text(tr(tip)).clicked() {
                    self.lines = lines;
                }
            }
        });
        widgets::toggle(ui, "Header row in bold", &mut self.has_header);
        widgets::toggle(ui, "Floating table with caption", &mut self.is_float);
        if self.is_float {
            ui.horizontal(|ui| {
                let label = 130.;
                ui.add(
                    egui::TextEdit::singleline(&mut self.caption)
                        .hint_text(&desk.strings.figure_caption)
                        .desired_width((ui.available_width() - label - 16.).max(80.)),
                );
                ui.add(
                    egui::TextEdit::singleline(&mut self.label)
                        .hint_text("tab:…")
                        .desired_width(label),
                );
            });
        }
    }

    fn matrix_settings(&mut self, ui: &mut egui::Ui, desk: &mut Desk<'_>, kind: usize) {
        let config = desk.config.clone();
        let side = config.ui_font_size * 2.9;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(3., 3.);
            for (i, name) in MATRICES.iter().enumerate() {
                let sample = format!(r"\begin{{{name}}} a & b \\ c & d \end{{{name}}}");
                let button = formula_button(ui, desk.math, &sample, side);
                if i == kind {
                    let color = crate::theme::palette(&config).accent;
                    let place = button.rect.shrink(1.);
                    ui.painter()
                        .rect_stroke(place, 4., (2., color), egui::StrokeKind::Inside);
                }
                if button.on_hover_text(*name).clicked() {
                    self.mode = Mode::Matrix(i);
                }
            }
            ui.separator();
            for (name, tip) in [
                ("Identity", "Ones in the diagonal, zeros in the rest"),
                ("Zeros", "Zeros in the selected cells, or in all of them"),
                (
                    "a_ij",
                    "A letter with the row and the column in the selected cells, or in all of them",
                ),
            ] {
                let button = widgets::tool_text(ui, &config, name).on_hover_text(tr(tip));
                if button.clicked() {
                    self.fill(name);
                }
            }
        });
        let (area, _) =
            ui.allocate_exact_size(egui::vec2(ui.available_width(), 110.), egui::Sense::hover());
        ui.painter()
            .rect_filled(area, 3., ui.visuals().extreme_bg_color);
        let latex = self.matrix(kind, r"\square").replace('\n', " ");
        let size = config.ui_font_size * 1.4;
        if !paint_formula(ui, desk.math, area.shrink(8.), &latex, size, true) {
            let font = egui::TextStyle::Body.resolve(ui.style());
            let color = ui.visuals().warn_fg_color;
            let text = tr("The formula is not complete yet");
            let middle = egui::Align2::CENTER_CENTER;
            ui.painter().text(area.center(), middle, text, font, color);
        }
    }

    /// Fills the selected cells, or all of them when only one is selected.
    fn fill(&mut self, name: &str) {
        self.leave(false);
        self.keep();
        let (mut rows, mut columns) = self.area();
        if rows.clone().count() * columns.clone().count() == 1 {
            (rows, columns) = (0..=self.cells.len() - 1, 0..=self.columns.len() - 1);
        }
        let (top, left) = (*rows.start(), *columns.start());
        for r in rows {
            for c in columns.clone() {
                self.cells[r][c].text = match name {
                    "Identity" if r - top == c - left => "1".into(),
                    "Identity" | "Zeros" => "0".into(),
                    _ => format!("a_{{{}{}}}", r + 1, c + 1),
                };
            }
        }
    }
}

impl Panel for Table {
    fn show(&mut self, ctx: &egui::Context, desk: &mut Desk<'_>) -> Option<Answer> {
        let config = desk.config.clone();
        // A paste with several cells fills the grid instead of one field.
        let pasted = self.typing.is_some().then(|| {
            ctx.input_mut(|i| {
                let at = i.events.iter().position(|e| {
                    matches!(e, Event::Paste(text) if text.contains('\t') || text.trim().contains('\n'))
                })?;
                match i.events.remove(at) {
                    Event::Paste(text) => Some(text),
                    _ => None,
                }
            })
        });
        if let Some(text) = pasted.flatten() {
            self.leave(false);
            self.keep();
            self.paste_over(&text);
        }
        let screen = ctx.content_rect().size();
        let width = (screen.x - 60.).min(860.);
        let modal = sized_modal(ctx, &config, "table", tr("Table"), width, |ui| {
            ui.horizontal(|ui| {
                let is_table = self.mode == Mode::Table;
                let table = widgets::choice_button(ui, &config, "Table", is_table);
                if table.clicked() {
                    self.mode = Mode::Table;
                    self.wants_focus = true;
                }
                let matrix = widgets::choice_button(ui, &config, "Matrix", !is_table);
                if matrix.clicked() && is_table {
                    self.leave(false);
                    self.mode = Mode::Matrix(0);
                    self.wants_focus = true;
                }
                ui.separator();
                let (mut rows, mut columns) = (self.cells.len(), self.columns.len());
                ui.label(tr("Rows"));
                ui.add(egui::DragValue::new(&mut rows).range(1..=LIMIT));
                ui.label(tr("Columns"));
                ui.add(egui::DragValue::new(&mut columns).range(1..=LIMIT));
                if (rows, columns) != (self.cells.len(), self.columns.len()) {
                    self.leave(false);
                    self.keep();
                    self.resize(rows, columns);
                }
            });
            self.tools(ui, &config);
            self.text_bar(ui);
            let others = if self.mode == Mode::Table { 400. } else { 480. };
            egui::ScrollArea::both()
                .max_height((screen.y - others).clamp(130., 420.))
                .auto_shrink([false, true])
                .show(ui, |ui| self.grid(ui, &config, desk.math));
            ui.weak(tr(
                "Type over a cell · Enter goes down, Tab goes right · drag to select · right click for more · paste from a spreadsheet",
            ));
            match self.mode {
                Mode::Table => self.table_settings(ui, desk),
                Mode::Matrix(kind) => self.matrix_settings(ui, desk, kind),
            }
            egui::CollapsingHeader::new(tr("LaTeX code"))
                .id_salt("table_code")
                .show(ui, |ui| {
                    let code = self.insertion().text;
                    egui::ScrollArea::vertical()
                        .id_salt("table_code")
                        .max_height(110.)
                        .show(ui, |ui| {
                            let mut code = code.as_str();
                            ui.add(
                                egui::TextEdit::multiline(&mut code)
                                    .code_editor()
                                    .desired_width(f32::INFINITY),
                            );
                        });
                });
            Footer {
                primary: "Insert",
                cancel: &desk.strings.cancel,
                ..Default::default()
            }
            .modal_footer(ui, &config)
        });
        match modal.inner {
            Some(Choice::Primary) => {
                self.leave(false);
                Some(Answer::Insert(self.insertion()))
            }
            Some(_) => Some(Answer::Close),
            // Esc or a click outside must not lose what was typed.
            None => (modal.should_close() && self.undo.is_empty()).then_some(Answer::Close),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Table {
        let mut table = Table::new(1, 1);
        assert!(table.paste("Local\tMaré\t\nBelém\t3,1\tç & ã\nSoure\t2,9\t10%"));
        table
    }

    #[test]
    fn merged_cells_write_and_read_back() {
        let mut table = sample();
        table.selected = [(0, 1), (0, 2)];
        table.merge();
        table.selected = [(1, 0), (2, 0)];
        table.merge();
        table.caption = "Marés do {norte}".into();
        table.label = "tab:mares".into();
        let written = table.insertion();
        assert_eq!(written.packages, ["booktabs", "multirow"]);
        assert!(
            written
                .text
                .contains("\\textbf{Local} & \\multicolumn{2}{c}{\\textbf{Maré}} \\\\")
        );
        assert!(
            written
                .text
                .contains("\\multirow{2}{*}{Belém Soure} & 3,1 & ç \\& ã \\\\")
        );
        assert!(written.text.contains("\n   & 2,9 & 10\\% \\\\"));
        let read = Table::open(&written.text);
        assert_eq!((&read.cells, &read.caption), (&table.cells, &table.caption));
        assert_eq!(read.insertion(), written);
        for lines in [Lines::All, Lines::None] {
            table.lines = lines;
            let written = table.insertion();
            assert_eq!(Table::open(&written.text).cells, table.cells);
            assert_eq!(written.text.contains("\\cline{2-3}"), lines == Lines::All);
        }
    }

    #[test]
    fn a_matrix_fills_again_over_what_it_had() {
        let mut table = Table::new(2, 2);
        table.mode = Mode::Matrix(0);
        for (name, text) in [
            ("Identity", ["1", "0"]),
            ("Zeros", ["0", "0"]),
            ("a_ij", ["a_{11}", "a_{12}"]),
        ] {
            table.fill(name);
            assert_eq!([&*table.cells[0][0].text, &*table.cells[0][1].text], text);
        }
        table.selected = [(1, 0), (1, 1)];
        table.fill("Zeros");
        assert_eq!(table.cells[0][0].text, "a_{11}");
        assert_eq!(table.cells[1][1].text, "0");
    }

    #[test]
    fn rows_and_columns_move_with_merged_cells() {
        let mut table = sample();
        table.selected = [(0, 0), (1, 1)];
        table.merge();
        table.insert_row(1);
        table.insert_column(1);
        assert_eq!((table.cells[0][0].rows, table.cells[0][0].columns), (3, 3));
        table.selected = [(1, 1); 2];
        table.remove(true);
        assert_eq!((table.cells.len(), table.cells[0][0].rows), (3, 1));
        table.resize(1, 1);
        assert_eq!(table.cells[0][0].text, "Local Maré Belém 3,1");
        assert_eq!(Table::open("texto comum").cells.len(), 3);
        assert_eq!(
            Table::open("| a | b |\n|---|---|\n| 1 | 2 |").cells.len(),
            2
        );
    }
}
