//! Edits a table as a grid, merged cells included, and writes its LaTeX.
use super::{Answer, Desk, Insertion, Panel};
use crate::{
    i18n::tr,
    ui::{dialogs::*, widgets},
};
use egui::{Event, Key, Modifiers};
use std::ops::RangeInclusive;

#[derive(Clone, Debug, PartialEq)]
struct Cell {
    text: String,
    columns: usize,
    rows: usize,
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
enum Lines {
    /// `booktabs`: a rule above, below and under the header.
    Books,
    All,
    None,
}

pub struct Table {
    cells: Vec<Vec<Cell>>,
    /// `l`, `c` or `r`.
    columns: Vec<char>,
    lines: Lines,
    has_header: bool,
    is_float: bool,
    caption: String,
    label: String,
    /// Where the selection started and where it is now: row, column.
    selected: [(usize, usize); 2],
}

/// The most a grid holds; larger tables belong in a file.
const LIMIT: usize = 60;

impl Table {
    fn new(rows: usize, columns: usize) -> Self {
        Self {
            cells: vec![vec![Cell::default(); columns]; rows],
            columns: vec!['c'; columns],
            lines: Lines::Books,
            has_header: true,
            is_float: true,
            caption: String::new(),
            label: String::new(),
            selected: [(0, 0); 2],
        }
    }

    /// Opens the table selected in the editor, or pasted rows, or an empty one.
    pub fn open(selection: &str) -> Self {
        Self::parse(selection)
            .or_else(|| {
                let mut table = Self::new(1, 1);
                table.paste(selection).then_some(table)
            })
            .unwrap_or_else(|| Self::new(3, 3))
    }

    fn area(&self) -> (RangeInclusive<usize>, RangeInclusive<usize>) {
        let [a, b] = self.selected;
        (a.0.min(b.0)..=a.0.max(b.0), a.1.min(b.1)..=a.1.max(b.1))
    }

    /// The cell that covers a position. Merged cells cover their neighbors.
    fn owner(&self, row: usize, column: usize) -> (usize, usize) {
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

    fn insert_row(&mut self, at: usize) {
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

    fn insert_column(&mut self, at: usize) {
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

    fn remove(&mut self, is_row: bool) {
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

    fn insertion(&self) -> Insertion {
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
                if r == 0 && self.has_header && !text.is_empty() {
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

    fn grid(&mut self, ui: &mut egui::Ui) {
        let columns = self.columns.len();
        let gap = 2.;
        let height = ui.text_style_height(&egui::TextStyle::Body) + 10.;
        let width = ((ui.available_width() - gap * columns as f32) / columns as f32).max(64.);
        let size = egui::vec2(width, height);
        let whole =
            (size + egui::Vec2::splat(gap)) * egui::vec2(columns as f32, self.cells.len() as f32);
        let (area, _) = ui.allocate_exact_size(whole, egui::Sense::hover());
        let (rows, chosen) = self.area();
        let extend = ui.input(|i| i.modifiers.shift);
        for r in 0..self.cells.len() {
            for c in 0..columns {
                if self.owner(r, c) != (r, c) {
                    continue;
                }
                let (text_rows, text_columns) = (self.cells[r][c].rows, self.cells[r][c].columns);
                let corner =
                    area.min + (size + egui::Vec2::splat(gap)) * egui::vec2(c as f32, r as f32);
                let span = egui::vec2(text_columns as f32, text_rows as f32);
                let rect = egui::Rect::from_min_size(
                    corner,
                    size * span + egui::Vec2::splat(gap) * (span - egui::Vec2::splat(1.)),
                );
                let align = match self.columns[c] {
                    _ if text_columns > 1 => egui::Align::Center,
                    'l' => egui::Align::Min,
                    'r' => egui::Align::Max,
                    _ => egui::Align::Center,
                };
                let field = egui::TextEdit::singleline(&mut self.cells[r][c].text)
                    .id(egui::Id::new(("table_cell", r, c)))
                    .horizontal_align(align)
                    .vertical_align(egui::Align::Center)
                    .margin(egui::vec2(4., 2.));
                let response = ui.put(rect, field);
                if response.clicked() || response.gained_focus() {
                    if !extend {
                        self.selected[0] = (r, c);
                    }
                    self.selected[1] = (r, c);
                }
                if rows.contains(&r) && chosen.contains(&c) {
                    let color = ui.visuals().selection.stroke.color;
                    ui.painter()
                        .rect_stroke(rect, 2., (1.5, color), egui::StrokeKind::Inside);
                }
            }
        }
    }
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

impl Panel for Table {
    fn show(&mut self, ctx: &egui::Context, desk: &mut Desk<'_>) -> Option<Answer> {
        let config = desk.config.clone();
        // A paste with several cells fills the grid instead of one field.
        let pasted = ctx.input_mut(|i| {
            let at = i.events.iter().position(|e| {
                matches!(e, Event::Paste(text) if text.contains('\t') || text.trim().contains('\n'))
            })?;
            match i.events.remove(at) {
                Event::Paste(text) => Some(text),
                _ => None,
            }
        });
        if let Some(text) = pasted {
            self.paste(&text);
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter)) {
            let row = (self.selected[0].0 + 1).min(self.cells.len() - 1);
            let place = self.owner(row, self.selected[0].1);
            self.selected = [place; 2];
            ctx.memory_mut(|m| m.request_focus(egui::Id::new(("table_cell", place.0, place.1))));
        }
        let modal = modal_shell(ctx, &config, "table", tr("Table"), |ui| {
            let tool =
                |ui: &mut egui::Ui, name: &str| widgets::tool_text(ui, &config, name).clicked();
            ui.horizontal_wrapped(|ui| {
                let (mut rows, mut columns) = (self.cells.len(), self.columns.len());
                ui.label(tr("Rows"));
                ui.add(egui::DragValue::new(&mut rows).range(1..=LIMIT));
                ui.label(tr("Columns"));
                ui.add(egui::DragValue::new(&mut columns).range(1..=LIMIT));
                if (rows, columns) != (self.cells.len(), self.columns.len()) {
                    self.resize(rows, columns);
                }
                let (rows, columns) = self.area();
                let many = rows.clone().count() * columns.clone().count() > 1;
                if many && tool(ui, "Merge") {
                    self.merge();
                }
                let (r, c) = self.selected[0];
                if self.cells[r][c].rows * self.cells[r][c].columns > 1 && tool(ui, "Split") {
                    self.split();
                }
                if tool(ui, "+ Row") && self.cells.len() < LIMIT {
                    self.insert_row(rows.end() + 1);
                }
                if tool(ui, "+ Column") && self.columns.len() < LIMIT {
                    self.insert_column(columns.end() + 1);
                }
                if tool(ui, "− Row") {
                    self.remove(true);
                }
                if tool(ui, "− Column") {
                    self.remove(false);
                }
                for (align, name) in [('l', "Left"), ('c', "Center"), ('r', "Right")] {
                    let on = columns.clone().all(|c| self.columns.get(c) == Some(&align));
                    if widgets::choice_button(ui, &config, name, on).clicked() {
                        for c in columns.clone() {
                            self.columns[c] = align;
                        }
                    }
                }
            });
            egui::ScrollArea::both()
                .max_height(260.)
                .auto_shrink([false, true])
                .show(ui, |ui| self.grid(ui));
            ui.weak(tr(
                "Shift+click selects several cells · paste rows from a spreadsheet",
            ));
            ui.horizontal_wrapped(|ui| {
                for (lines, name) in [
                    (Lines::Books, "Book rules"),
                    (Lines::All, "All lines"),
                    (Lines::None, "No lines"),
                ] {
                    if widgets::choice_button(ui, &config, name, self.lines == lines).clicked() {
                        self.lines = lines;
                    }
                }
            });
            widgets::toggle(ui, "Header row in bold", &mut self.has_header);
            widgets::toggle(ui, "Floating table with caption", &mut self.is_float);
            if self.is_float {
                let hint = &desk.strings.figure_caption;
                ui.add(
                    egui::TextEdit::singleline(&mut self.caption)
                        .hint_text(hint)
                        .desired_width(f32::INFINITY),
                );
                ui.add(egui::TextEdit::singleline(&mut self.label).hint_text("tab:…"));
            }
            Footer {
                primary: "Insert",
                cancel: &desk.strings.cancel,
                ..Default::default()
            }
            .modal_footer(ui, &config)
        });
        match modal.inner {
            Some(Choice::Primary) => Some(Answer::Insert(self.insertion())),
            Some(_) => Some(Answer::Close),
            None => modal.should_close().then_some(Answer::Close),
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
