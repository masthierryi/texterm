//! Edits a table or a matrix as a grid, with merged cells. `grid.rs` draws the cells and
//! follows the keyboard and the pointer; `table_code.rs` reads and writes the code. In: the
//! table under the cursor, a pasted one or none. Out: its code, in the format of the document.
use super::{Answer, Desk, Panel, formula_area, formula_button, sign, signed, tool_button};
use crate::{
    config::Config,
    format::Format,
    i18n::{message, tr},
    ui::{dialogs::*, shell, widgets, window_controls},
};
use egui::{Event, vec2};
use std::ops::{Range, RangeInclusive};

pub(super) use super::table_code::{COLORS, plain};

/// Bold, italic and underline.
pub(super) const STYLES: usize = 3;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Cell {
    /// In the language of the document.
    pub text: String,
    pub styles: [bool; STYLES],
    /// One of `COLORS`.
    pub fill: Option<usize>,
    pub columns: usize,
    pub rows: usize,
    /// Arguments of `table.cell` in Typst that the window does not show.
    pub options: Vec<String>,
}
impl Default for Cell {
    fn default() -> Self {
        Self {
            text: String::new(),
            styles: [false; STYLES],
            fill: None,
            columns: 1,
            rows: 1,
            options: vec![],
        }
    }
}

/// What a table of Typst says that the window does not show, to be written again. Each
/// one is worth while what it is about does not change.
#[derive(Default)]
pub(super) struct Kept {
    /// For how many columns and which width.
    pub columns: Option<(usize, Width, String)>,
    pub align: String,
    /// The columns that `align` gave.
    pub aligned: Vec<char>,
    pub stroke: String,
    pub arguments: Vec<String>,
    pub figure: Vec<String>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Mode {
    Table,
    /// One of `MATRICES`.
    Matrix(usize),
}
/// The environments of `amsmath`, by what there is around the numbers.
pub(super) const MATRICES: [&str; 7] = [
    "pmatrix", "bmatrix", "Bmatrix", "vmatrix", "Vmatrix", "matrix", "cases",
];

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Lines {
    /// `booktabs`: a line above, one below and one under the header.
    Books,
    All,
    /// Only between the rows.
    Rows,
    None,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Width {
    /// As wide as the text of the cells.
    Natural,
    /// The whole line, with cells that wrap.
    Line,
    /// Continues on the next page.
    Pages,
}

type Sheet = (Vec<Vec<Cell>>, Vec<char>);

pub struct Table {
    pub(super) format: Format,
    pub(super) mode: Mode,
    pub(super) cells: Vec<Vec<Cell>>,
    /// `l`, `c` or `r`.
    pub(super) columns: Vec<char>,
    pub(super) lines: Lines,
    pub(super) width: Width,
    pub(super) has_header: bool,
    pub(super) is_float: bool,
    pub(super) is_caption_below: bool,
    pub(super) caption: String,
    pub(super) label: String,
    pub(super) kept: Kept,
    /// Where the selection started and where it is now: row, column.
    pub(super) selected: [(usize, usize); 2],
    pub(super) typing: Option<super::grid::Typing>,
    pub(super) held: Option<super::grid::Held>,
    pub(super) undo: Vec<Sheet>,
    pub(super) redo: Vec<Sheet>,
    /// Where a series of Tabs started: Enter goes back to this column.
    pub(super) row_start: Option<usize>,
    /// The grid takes the keyboard in the next frame.
    pub(super) wants_focus: bool,
    /// The height of the window without the grid, measured in the last frame.
    around: f32,
    /// The selection moved and has to be on the screen.
    pub(super) wants_view: bool,
    /// What the text bar had is already in `undo`.
    is_bar_kept: bool,
}

/// The most a grid keeps; a larger table belongs to a file.
pub(super) const LIMIT: usize = 60;

impl Table {
    pub(super) fn new(rows: usize, columns: usize, format: Format) -> Self {
        Self {
            format,
            mode: Mode::Table,
            cells: vec![vec![Cell::default(); columns]; rows],
            columns: vec!['c'; columns],
            lines: Lines::Books,
            width: Width::Natural,
            has_header: true,
            is_float: true,
            is_caption_below: false,
            caption: String::new(),
            label: String::new(),
            kept: Kept::default(),
            selected: [(0, 0); 2],
            typing: None,
            held: None,
            undo: vec![],
            redo: vec![],
            row_start: None,
            wants_focus: true,
            around: 460.,
            wants_view: false,
            is_bar_kept: false,
        }
    }

    /// Opens the table selected in the editor, or pasted lines, or an empty one.
    pub fn open(selection: &str, format: Format) -> Self {
        Self::read(selection, format)
            .or_else(|| Self::from_rows(selection, format))
            .unwrap_or_else(|| Self::new(3, 3, format))
    }

    pub(super) fn area(&self) -> (RangeInclusive<usize>, RangeInclusive<usize>) {
        let [a, b] = self.selected;
        (a.0.min(b.0)..=a.0.max(b.0), a.1.min(b.1)..=a.1.max(b.1))
    }

    /// The cell that covers a position. Merged ones cover their neighbors.
    pub(super) fn owner(&self, row: usize, column: usize) -> (usize, usize) {
        for (r, cells) in self.cells.iter().take(row + 1).enumerate() {
            for (c, cell) in cells.iter().take(column + 1).enumerate() {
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

    /// Markdown has no merged cells.
    pub(super) fn split_all(&mut self) {
        for cell in self.cells.iter_mut().flatten() {
            (cell.rows, cell.columns) = (1, 1);
        }
    }

    fn merge(&mut self) {
        self.split();
        let (rows, columns) = self.area();
        let corner = (*rows.start(), *columns.start());
        let first = self.cells[corner.0][corner.1].clone();
        let mut words = Vec::new();
        for r in rows.clone() {
            for c in columns.clone() {
                let text = std::mem::take(&mut self.cells[r][c]).text;
                if !text.trim().is_empty() {
                    words.push(text.trim().to_owned());
                }
            }
        }
        self.cells[corner.0][corner.1] = Cell {
            text: words.join(" "),
            rows: rows.count(),
            columns: columns.count(),
            ..first
        };
        self.selected = [corner; 2];
    }

    /// Splits what the change would cut, and then changes the size.
    pub(super) fn resize(&mut self, rows: usize, columns: usize) {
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

    /// Splits the merged cells that cross the edges of these rows or columns.
    fn cut(&mut self, range: &Range<usize>, is_row: bool) {
        for (r, row) in self.cells.iter_mut().enumerate() {
            for (c, cell) in row.iter_mut().enumerate() {
                let (start, end) = if is_row {
                    (r, r + cell.rows)
                } else {
                    (c, c + cell.columns)
                };
                let is_apart = end <= range.start || start >= range.end;
                let is_inside = start >= range.start && end <= range.end;
                if !is_apart && !is_inside {
                    (cell.rows, cell.columns) = (1, 1);
                }
            }
        }
    }

    /// The chosen rows or columns, and how many they are.
    fn chosen(&self, is_row: bool) -> (Range<usize>, usize) {
        let (rows, columns) = self.area();
        let (range, count) = if is_row {
            (rows, self.cells.len())
        } else {
            (columns, self.columns.len())
        };
        (*range.start()..range.end() + 1, count)
    }

    pub(super) fn remove(&mut self, is_row: bool) {
        let (range, count) = self.chosen(is_row);
        if range.len() >= count {
            return;
        }
        self.cut(&range, is_row);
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

    /// Trades places with the row or column before or after.
    pub(super) fn shift(&mut self, is_row: bool, is_forward: bool) {
        let (range, count) = self.chosen(is_row);
        if if is_forward {
            range.end == count
        } else {
            range.start == 0
        } {
            return;
        }
        let all = if is_forward {
            range.start..range.end + 1
        } else {
            range.start - 1..range.end
        };
        self.cut(&range, is_row);
        self.cut(&all, is_row);
        let turn = if is_forward { 1 } else { range.len() };
        if is_row {
            self.cells[all].rotate_right(turn);
        } else {
            for row in &mut self.cells {
                row[all.clone()].rotate_right(turn);
            }
            self.columns[all].rotate_right(turn);
        }
        for place in &mut self.selected {
            let index = if is_row { &mut place.0 } else { &mut place.1 };
            *index = if is_forward { *index + 1 } else { *index - 1 };
        }
    }

    /// Repeats the chosen rows or columns after themselves.
    pub(super) fn duplicate(&mut self, is_row: bool) {
        let (range, count) = self.chosen(is_row);
        if count + range.len() > LIMIT {
            return;
        }
        self.cut(&range, is_row);
        if is_row {
            let copy = self.cells[range.clone()].to_vec();
            self.cells.splice(range.end..range.end, copy);
        } else {
            for row in &mut self.cells {
                let copy = row[range.clone()].to_vec();
                row.splice(range.end..range.end, copy);
            }
            let copy = self.columns[range.clone()].to_vec();
            self.columns.splice(range.end..range.end, copy);
        }
    }

    pub(super) fn transpose(&mut self) {
        let cells = std::mem::take(&mut self.cells);
        self.cells = (0..self.columns.len())
            .map(|c| {
                let turned = cells.iter().map(|row| {
                    let mut cell = row[c].clone();
                    std::mem::swap(&mut cell.rows, &mut cell.columns);
                    cell
                });
                turned.collect()
            })
            .collect();
        self.columns = vec!['c'; cells.len()];
        self.selected = self.selected.map(|(r, c)| (c, r));
    }

    /// Sorts the rows by the chosen column. The header stays. Numbers go by their value,
    /// before the words.
    pub(super) fn sort(&mut self, is_reversed: bool) {
        let column = self.selected[0].1;
        let first = usize::from(self.has_header && self.mode == Mode::Table);
        self.cut(&(0..first), true);
        for row in self.cells.iter_mut().skip(first) {
            for cell in row.iter_mut() {
                cell.rows = 1;
            }
        }
        let format = self.format;
        let key = |row: &Vec<Cell>| {
            let text = plain(format, &row[column].text).trim().to_lowercase();
            let digits: String = text.chars().filter(|c| !" %$€R".contains(*c)).collect();
            let number = match digits.contains(',') {
                true => digits.replace('.', "").replace(',', "."),
                false => digits,
            };
            (number.parse::<f64>().ok(), text)
        };
        self.cells[first..].sort_by(|a, b| {
            let (a, b) = (key(a), key(b));
            let order = match (a.0, b.0) {
                (Some(x), Some(y)) => x.total_cmp(&y),
                (x, y) => y.is_some().cmp(&x.is_some()).then(a.1.cmp(&b.1)),
            };
            if is_reversed { order.reverse() } else { order }
        });
    }

    /// Puts in the chosen cell what was copied from anywhere. The code of a table takes
    /// the place of all the cells.
    pub(super) fn paste_over(&mut self, text: &str) {
        if let Some(table) = Self::read(text, self.format) {
            let (undo, redo) = (
                std::mem::take(&mut self.undo),
                std::mem::take(&mut self.redo),
            );
            *self = Self {
                undo,
                redo,
                ..table
            };
            return;
        }
        let place = self.area();
        let place = (*place.0.start(), *place.1.start());
        let rows = split_rows(text, self.format);
        let width = rows.iter().map(Vec::len).max().unwrap_or(1);
        self.resize(
            self.cells.len().max(place.0 + rows.len()),
            self.columns.len().max(place.1 + width),
        );
        let last = (
            (place.0 + rows.len().max(1)).min(self.cells.len()) - 1,
            (place.1 + width).min(self.columns.len()) - 1,
        );
        for (row, texts) in self.cells[place.0..].iter_mut().zip(rows) {
            for (cell, text) in row[place.1..].iter_mut().zip(texts) {
                cell.text = text;
            }
        }
        self.selected = [place, last];
    }

    /// A spreadsheet or CSV table; `None` for a common text.
    fn from_rows(text: &str, format: Format) -> Option<Self> {
        let rows = split_rows(text, format);
        let width = rows.iter().map(Vec::len).max()?;
        if width < 2 {
            return None;
        }
        let mut table = Self::new(rows.len().min(LIMIT), width.min(LIMIT), format);
        table.paste_over(text);
        table.selected = [(0, 0); 2];
        Some(table)
    }

    /// Reads a spreadsheet file, or a document with a table.
    fn import(&mut self) -> std::io::Result<()> {
        let Some(dialog) = crate::desktop::file_dialog() else {
            return Ok(());
        };
        let file = dialog
            .add_filter(
                "CSV, TSV, LaTeX, Typst, Markdown",
                &["csv", "tsv", "txt", "tex", "typ", "md"],
            )
            .pick_file();
        let Some(file) = file else { return Ok(()) };
        let bytes = std::fs::read(file)?;
        let text = String::from_utf8_lossy(&bytes);
        self.keep();
        self.selected = [(0, 0); 2];
        self.paste_over(text.trim_start_matches('\u{feff}'));
        Ok(())
    }
}

/// The rows and cells of a copied text: spreadsheet, CSV or lines with `|`. Commas only
/// make columns when every line has the same number of them.
fn split_rows(text: &str, format: Format) -> Vec<Vec<String>> {
    let lines: Vec<&str> = text.trim_end().lines().collect();
    let count = |mark: char| lines.iter().map(move |line| fields(line, mark).len());
    let is_number = |line: &&str| {
        let digits = line.trim().trim_start_matches('-').replacen(',', "", 1);
        !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit() || c == '.')
    };
    let has_columns = |mark: char| {
        let first = count(mark).next().unwrap_or(1);
        first > 1 && count(mark).all(|count| count == first)
    };
    let mark = if text.contains('\t') {
        Some('\t')
    } else if lines.iter().all(is_number) {
        None
    } else {
        ['|', ';', ','].into_iter().find(|mark| has_columns(*mark))
    };
    let clean = |text: &str| super::table_code::escape(format, text.trim());
    let rows = lines.iter().map(|line| match mark {
        Some(mark) => fields(line, mark).iter().map(|cell| clean(cell)).collect(),
        None => vec![clean(line)],
    });
    // The `|---|---|` line of Markdown.
    let is_rule = |row: &Vec<String>| {
        row.len() > 1
            && row
                .iter()
                .all(|c| !c.is_empty() && c.chars().all(|c| "-:".contains(c)))
    };
    rows.filter(|row| !is_rule(row)).collect()
}

/// The parts of a CSV line. A separator between quotes is text.
fn fields(line: &str, mark: char) -> Vec<String> {
    let line = match mark {
        '|' => line.trim().trim_matches('|'),
        _ => line,
    };
    let mut fields = vec![String::new()];
    let mut in_quotes = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        let field = fields.last_mut().unwrap();
        match c {
            '"' if in_quotes && chars.peek() == Some(&'"') => {
                chars.next();
                field.push('"');
            }
            '"' if in_quotes => in_quotes = false,
            '"' if field.trim().is_empty() => {
                field.clear();
                in_quotes = true;
            }
            c if c == mark && !in_quotes => fields.push(String::new()),
            c => field.push(c),
        }
    }
    fields
}

impl Table {
    /// The buttons that change the chosen cells.
    fn tools(&mut self, ui: &mut egui::Ui, config: &Config) {
        let (rows, columns) = self.area();
        let many = rows.clone().count() * columns.clone().count() > 1;
        let (r, c) = self.selected[0];
        let cell = &self.cells[r][c];
        let (is_merged, styles) = (cell.rows * cell.columns > 1, cell.styles);
        let is_table = self.mode == Mode::Table;
        let is_markdown = self.format == Format::Markdown;
        let mut chosen = "";
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 3.;
            let mut button = |ui: &mut egui::Ui, icon, name, tip, is_enabled, is_on| {
                let label = signed(config, sign(icon), name);
                // A deleted part does not go to the line below by itself.
                if ui.available_size_before_wrap().x < widgets::tool_width(ui, config, &label) {
                    ui.end_row();
                }
                let button = ui.add_enabled_ui(is_enabled, |ui| {
                    tool_button(ui, config, icon, name, tip, is_on).clicked()
                });
                if button.inner {
                    chosen = icon;
                }
            };
            let (can_undo, can_redo) = (!self.undo.is_empty(), !self.redo.is_empty());
            button(ui, "undo", "Undo", "Undo (Ctrl+Z)", can_undo, false);
            button(ui, "redo", "Redo", "Redo (Ctrl+Y)", can_redo, false);
            if is_table {
                ui.separator();
                for (icon, name, tip, is_on) in [
                    ("bold", "B", "Bold (Ctrl+B)", styles[0]),
                    ("italic", "I", "Italic (Ctrl+I)", styles[1]),
                    ("underline", "U", "Underline (Ctrl+U)", styles[2]),
                ] {
                    button(ui, icon, name, tip, true, is_on);
                }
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
                let (merge, split) = if is_markdown {
                    let tip = "Markdown tables have no merged cells";
                    (tip, tip)
                } else {
                    ("Merge the selected cells", "Split the merged cell")
                };
                let can_merge = many && !is_markdown;
                button(ui, "merge", "Merge", merge, can_merge, false);
                button(ui, "split", "Split", split, is_merged, false);
            }
            ui.separator();
            let has_room = (self.cells.len() < LIMIT, self.columns.len() < LIMIT);
            let (tip, name) = ("Insert row below", "+ Row");
            button(ui, "add_row", name, tip, has_room.0, false);
            let (tip, name) = ("Insert column to the right", "+ Column");
            button(ui, "add_column", name, tip, has_room.1, false);
            let (tip, name) = ("Delete the selected rows", "− Row");
            let is_part = rows.clone().count() < self.cells.len();
            button(ui, "delete_row", name, tip, is_part, false);
            let (tip, name) = ("Delete the selected columns", "− Column");
            let is_part = columns.clone().count() < self.columns.len();
            button(ui, "delete_column", name, tip, is_part, false);
            ui.separator();
            if is_table && !is_markdown {
                let color =
                    tool_button(ui, config, "palette", "Color", "Color of the cells", false);
                widgets::dropdown(&color).show(|ui| self.colors(ui));
            }
            let more = tool_button(
                ui,
                config,
                "more",
                "More",
                "Rows, columns and sorting",
                false,
            );
            widgets::dropdown(&more).show(|ui| self.menu(ui));
        });
        if chosen.is_empty() {
            return;
        }
        self.leave(false);
        self.wants_focus = true;
        match chosen {
            "undo" => return self.step_back(false),
            "redo" => return self.step_back(true),
            "bold" => return self.restyle(0),
            "italic" => return self.restyle(1),
            "underline" => return self.restyle(2),
            _ => self.keep(),
        }
        match chosen {
            "merge" => self.merge(),
            "split" => self.split(),
            "add_row" => self.insert_row(rows.end() + 1),
            "add_column" => self.insert_column(columns.end() + 1),
            "delete_row" => self.remove(true),
            "delete_column" => self.remove(false),
            "align_left" => self.columns[columns].fill('l'),
            "align_right" => self.columns[columns].fill('r'),
            _ => self.columns[columns].fill('c'),
        }
    }

    fn colors(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            for color in std::iter::once(None).chain((0..COLORS.len()).map(Some)) {
                let (rect, response) = ui.allocate_exact_size(vec2(22., 22.), egui::Sense::click());
                let line = ui.style().interact(&response).fg_stroke;
                let place = rect.shrink(2.);
                match color {
                    Some(color) => {
                        let [r, g, b] = COLORS[color].2;
                        let fill = egui::Color32::from_rgb(r, g, b);
                        ui.painter().rect_filled(place, 3., fill);
                    }
                    None => {
                        let ends = [place.left_bottom(), place.right_top()];
                        ui.painter().line_segment(ends, line);
                    }
                }
                let inside = egui::StrokeKind::Inside;
                ui.painter().rect_stroke(place, 3., line, inside);
                let name = color.map_or("No color", |color| COLORS[color].0);
                if response.on_hover_text(tr(name)).clicked() {
                    self.leave(false);
                    self.keep();
                    let (rows, columns) = self.area();
                    for row in &mut self.cells[rows] {
                        for cell in &mut row[columns.clone()] {
                            cell.fill = color;
                        }
                    }
                    self.wants_focus = true;
                    ui.close();
                }
            }
        });
    }

    /// `3 × 4`: the size is pointed at on a squared sheet.
    fn size_picker(&mut self, ui: &mut egui::Ui, config: &Config) {
        const SHOWN: (usize, usize) = (10, 12);
        const SIDE: f32 = 19.;
        let size = (self.cells.len(), self.columns.len());
        ui.label(tr("Size"));
        let button = widgets::tool_text(ui, config, &format!("{} × {}", size.0, size.1));
        let button = button.on_hover_text(tr("Rows and columns"));
        let mut wanted = size;
        widgets::dropdown(&button).show(|ui| {
            let sheet = vec2(SHOWN.1 as f32, SHOWN.0 as f32) * SIDE;
            let (rect, response) = ui.allocate_exact_size(sheet, egui::Sense::click());
            let pointed = response.hover_pos().map(|at| {
                let at = ((at - rect.min) / SIDE).floor();
                let index = |at: f32, count: usize| (at.max(0.) as usize).min(count - 1) + 1;
                (index(at.y, SHOWN.0), index(at.x, SHOWN.1))
            });
            let shown = pointed.unwrap_or(size);
            let p = crate::theme::palette(config);
            for r in 0..SHOWN.0 {
                for c in 0..SHOWN.1 {
                    let corner = rect.min + vec2(c as f32, r as f32) * SIDE;
                    let square = egui::Rect::from_min_size(corner, vec2(SIDE, SIDE)).shrink(1.5);
                    let fill = match r < shown.0 && c < shown.1 {
                        true => p.accent.gamma_multiply(0.45),
                        false => p.surface,
                    };
                    let inside = egui::StrokeKind::Inside;
                    ui.painter().rect(square, 2., fill, (1., p.border), inside);
                }
            }
            ui.horizontal(|ui| {
                let (mut rows, mut columns) = shown;
                ui.label(tr("Rows"));
                let changed = ui
                    .add(egui::DragValue::new(&mut rows).range(1..=LIMIT))
                    .changed();
                ui.label(tr("Columns"));
                let field = egui::DragValue::new(&mut columns).range(1..=LIMIT);
                if ui.add(field).changed() || changed {
                    wanted = (rows, columns);
                }
            });
            if response.clicked()
                && let Some(pointed) = pointed
            {
                wanted = pointed;
                ui.close();
            }
        });
        if wanted != size {
            self.leave(false);
            self.keep();
            self.resize(wanted.0, wanted.1);
            self.wants_focus = true;
        }
    }

    /// The name of the chosen cell and its whole text, as in a spreadsheet.
    fn text_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let (r, c) = self.owner(self.selected[0].0, self.selected[0].1);
            let name = format!("{}{}", super::grid::column_name(c), r + 1);
            let size = egui::vec2(40., ui.spacing().interact_size.y);
            ui.add_sized(size, egui::Label::new(egui::RichText::new(name).strong()));
            let before = (self.cells.clone(), self.columns.clone());
            // A matrix is drawn from its LaTeX, in a document of any format.
            let language = match self.mode {
                Mode::Table => self.format.name(),
                Mode::Matrix(_) => Format::Latex.name(),
            };
            let hint = message(
                tr("Text of the cell; {format} works here"),
                "format",
                language,
            );
            let field = widgets::field(ui, &mut self.cells[r][c].text)
                .id(egui::Id::new("table_text"))
                .hint_text(hint)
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

    /// The lines, the width and the caption. Choices of a single one stay in segments and
    /// what turns on and off, in switches.
    fn table_settings(&mut self, ui: &mut egui::Ui, desk: &Desk<'_>) {
        let config = &*desk.config;
        let height = widgets::row_height(ui);
        // The style of a Markdown document draws all the tables alike.
        if self.format != Format::Markdown {
            const RULES: [(Lines, &str, (&str, &str)); 4] = [
                (
                    Lines::Books,
                    "=-=",
                    ("Book", "Rules above, below and under the header"),
                ),
                (Lines::All, "+++", ("Grid", "Rules around every cell")),
                (
                    Lines::Rows,
                    "---",
                    ("Horizontal", "Lines between the rows only"),
                ),
                (Lines::None, "", ("No rules", "Text only")),
            ];
            const WIDTHS: [(Width, &str, (&str, &str)); 3] = [
                (
                    Width::Natural,
                    ">-<",
                    ("Content", "As wide as the text of the cells"),
                ),
                (
                    Width::Line,
                    "|-|",
                    ("Page", "As wide as the text of the page; long cells wrap"),
                ),
                (
                    Width::Pages,
                    "|:|",
                    (
                        "Several pages",
                        "Long tables continue on the next page and repeat the header",
                    ),
                ),
            ];
            ui.horizontal_wrapped(|ui| {
                ui.label(tr("Rules"));
                let now = RULES.iter().position(|(v, ..)| *v == self.lines);
                let labels = RULES.map(|(_, sign, (name, _))| signed(config, sign, name));
                let names = std::array::from_fn::<_, 4, _>(|i| (labels[i].as_str(), RULES[i].2.1));
                let picked =
                    shell::segmented(ui, config, "rules", &names, now.unwrap_or(0), height);
                if let Some(i) = picked {
                    self.lines = RULES[i].0;
                }
                ui.add_space(12.);
                ui.label(tr("Width"));
                // A Typst table continues on the next page by itself.
                let count = if self.format == Format::Typst { 2 } else { 3 };
                let now = WIDTHS.iter().position(|(v, ..)| *v == self.width);
                let labels = WIDTHS.map(|(_, sign, (name, _))| signed(config, sign, name));
                let names = std::array::from_fn::<_, 3, _>(|i| (labels[i].as_str(), WIDTHS[i].2.1));
                let names = &names[..count];
                let picked = shell::segmented(ui, config, "width", names, now.unwrap_or(0), height);
                if let Some(i) = picked {
                    self.width = WIDTHS[i].0;
                }
            });
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 16.;
            widgets::toggle(ui, "Header", &mut self.has_header);
            widgets::toggle(ui, "Caption", &mut self.is_float);
            if self.is_float && self.format != Format::Markdown {
                widgets::toggle(ui, "Caption below", &mut self.is_caption_below);
            }
        });
        if self.is_float {
            ui.horizontal(|ui| {
                let has_label = self.format != Format::Markdown;
                let label = if has_label { 130. } else { 0. };
                let width = (ui.available_width() - label - 32.).max(80.);
                let caption = widgets::field(ui, &mut self.caption)
                    .hint_text(&desk.strings.figure_caption)
                    .desired_width(width);
                ui.add(caption);
                if has_label {
                    let label = widgets::field(ui, &mut self.label)
                        .hint_text("tab:…")
                        .desired_width(f32::INFINITY);
                    ui.add(label);
                }
            });
        }
    }

    fn matrix_settings(&mut self, ui: &mut egui::Ui, desk: &mut Desk<'_>, kind: usize) {
        let config = desk.config.clone();
        let side = config.ui_font_size * 4.;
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
            for (sign, name, tip) in [
                (
                    "1\\0",
                    "Identity",
                    "Ones in the diagonal, zeros in the rest",
                ),
                (
                    "0 0",
                    "Zeros",
                    "Zeros in the selected cells, or in all of them",
                ),
                (
                    "",
                    "a_ij",
                    "A letter with the row and the column in the selected cells, or in all of them",
                ),
            ] {
                let label = signed(&config, sign, name);
                let button = widgets::tool_text(ui, &config, &label).on_hover_text(tr(tip));
                if button.clicked() {
                    self.fill(name);
                }
            }
        });
        let latex = self.matrix(kind, r"\square").replace('\n', " ");
        formula_area(ui, desk, &latex, "");
    }

    /// Fills the chosen cells, or all of them when only one is chosen.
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

    /// The code, always in sight, to read, select and copy.
    fn code_panel(&self, ui: &mut egui::Ui, config: &Config, height: f32) {
        use crate::editor::{highlight, syntax::Syntax};
        let p = crate::theme::palette(config);
        let code = self.insertion().text;
        ui.horizontal(|ui| {
            let title = message(tr("{format} code"), "format", self.format.name());
            ui.strong(title);
            if widgets::tool_text(ui, config, "Copy").clicked() {
                ui.ctx().copy_text(code.clone());
            }
        });
        let syntax = match self.format {
            Format::Typst => Syntax::Typst,
            Format::Markdown => Syntax::Markdown,
            _ => Syntax::Latex,
        };
        let font = egui::FontId::monospace(config.ui_font_size * 0.92);
        egui::Frame::new()
            .fill(p.bg.to_opaque())
            .stroke((1., p.border))
            .inner_margin(6.)
            .show(ui, |ui| {
                egui::ScrollArea::both()
                    .id_salt("table_code")
                    .max_height(height)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let job = highlight::layout(&code, syntax, &font, p);
                        ui.add(egui::Label::new(job).extend().selectable(true));
                    });
            });
    }
}

impl Panel for Table {
    fn show(&mut self, ctx: &egui::Context, desk: &mut Desk<'_>) -> Option<Answer> {
        let config = desk.config.clone();
        // Pasting several cells fills the grid instead of a field.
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
        let width = (screen.x - 60.).min(1120.);
        // The code stays beside the grid where both fit.
        let is_wide = width >= 900.;
        let free = window_controls::free(ctx, &config).y;
        let height = (free - self.around).clamp(120., 440.);
        let (mut failed, mut used) = (None, height);
        let modal = sized_modal(ctx, &config, "table", tr("Table"), width, |ui| {
            ui.horizontal_wrapped(|ui| {
                let now = usize::from(self.mode != Mode::Table);
                let modes = [("[#]", "Table"), ("( )", "Matrix")];
                let [table, matrix] = modes.map(|(sign, name)| signed(&config, sign, name));
                let modes = [(table.as_str(), ""), (matrix.as_str(), "")];
                let height = widgets::row_height(ui);
                match shell::segmented(ui, &config, "table_mode", &modes, now, height) {
                    Some(0) => {
                        self.mode = Mode::Table;
                        self.wants_focus = true;
                    }
                    Some(_) => {
                        self.leave(false);
                        self.mode = Mode::Matrix(0);
                        self.wants_focus = true;
                    }
                    None => {}
                }
                ui.add_space(8.);
                self.size_picker(ui, &config);
                ui.add_space(8.);
                let tip = "A CSV file, or a LaTeX, Typst or Markdown file with a table";
                let import = widgets::tool_text(ui, &config, "Import…").on_hover_text(tr(tip));
                if import.clicked() {
                    self.leave(false);
                    failed = self.import().err();
                }
            });
            self.tools(ui, &config);
            self.text_bar(ui);
            let grid = |table: &mut Self, ui: &mut egui::Ui, math: &mut _| {
                egui::ScrollArea::both()
                    .max_height(height)
                    .auto_shrink([false, !is_wide])
                    .show(ui, |ui| table.grid(ui, &config, math))
                    .inner_rect
                    .height()
            };
            if is_wide {
                ui.horizontal_top(|ui| {
                    let code = ui.available_width() * 0.36;
                    ui.vertical(|ui| {
                        ui.set_width(ui.available_width() - code - 12.);
                        used = grid(self, ui, desk.math);
                    });
                    ui.vertical(|ui| {
                        let title = ui.spacing().interact_size.y + ui.spacing().item_spacing.y;
                        self.code_panel(ui, &config, height - title - 14.);
                    });
                });
            } else {
                used = grid(self, ui, desk.math);
            }
            ui.weak(tr(
                "Enter moves down · Tab moves right · Drag to select · Right-click for options · Accepts data pasted from spreadsheets and table code",
            ));
            match self.mode {
                Mode::Table => self.table_settings(ui, desk),
                Mode::Matrix(kind) => self.matrix_settings(ui, desk, kind),
            }
            if !is_wide && screen.y >= 760. {
                self.code_panel(ui, &config, 76.);
            }
            Footer {
                primary: "Insert",
                cancel: &desk.strings.cancel,
                ..Default::default()
            }
            .modal_footer(ui, &config)
        });
        self.around = modal.response.rect.height() - used;
        if let Some(error) = failed {
            let title = &desk.strings.open_error;
            return Some(Answer::Failed(message(title, "error", &error.to_string())));
        }
        match modal.inner {
            Some(Choice::Primary) => {
                self.leave(false);
                Some(Answer::Insert(self.insertion()))
            }
            Some(_) => Some(Answer::Close),
            // Esc and a click outside do not lose what was written; the X is a choice.
            None => (modal.response.should_close() || modal.should_close() && self.undo.is_empty())
                .then_some(Answer::Close),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Table {
        Table::open(
            "Local\tMaré\t\nBelém\t3,1\tç & ã\nSoure\t2,9\t10%",
            Format::Latex,
        )
    }

    /// Tables with all the options of Typst.
    fn samples(format: Format) -> Vec<Table> {
        let mut all = Vec::new();
        for lines in [Lines::Books, Lines::All, Lines::Rows, Lines::None] {
            for (width, below) in [(Width::Natural, false), (Width::Line, true)] {
                let mut table = sample();
                table.format = format;
                for cell in table.cells.iter_mut().flatten() {
                    cell.text =
                        super::super::table_code::escape(format, &plain(Format::Latex, &cell.text));
                }
                table.selected = [(0, 1), (0, 2)];
                table.merge();
                table.selected = [(1, 0), (2, 0)];
                table.merge();
                table.cells[1][0].fill = Some(1);
                table.cells[1][1].styles = [true, true, true];
                table.columns = vec!['l', 'c', 'r'];
                table.caption = "Marés do norte".into();
                table.label = "tab:marés".into();
                (table.lines, table.width, table.is_caption_below) = (lines, width, below);
                all.push(table);
            }
        }
        all
    }
    impl Table {
        pub(in super::super) fn samples() -> Vec<String> {
            let samples = samples(Format::Typst).into_iter().enumerate();
            let code = samples.map(|(i, mut table)| {
                table.label = format!("tab:{i}");
                table.insertion().text
            });
            code.collect()
        }
    }

    /// The table around a byte, when the window opens it.
    fn table_around(text: &str, at: usize, format: Format) -> Option<Range<usize>> {
        use super::super::reopen::{Found, reopen};
        match reopen(
            crate::editor::keymap::Tool::Table,
            text,
            at..at,
            format,
            true,
        ) {
            Found::Piece(_, range) => Some(range),
            _ => None,
        }
    }

    #[test]
    fn a_typst_table_written_by_hand_keeps_what_the_window_does_not_show() {
        let text = "#figure(\n  table(\n    columns: (auto, 2fr),\n    align: (left, center + horizon),\n    stroke: 0.5pt + gray,\n    inset: 8pt,\n    fill: (_, y) => if y == 0 { gray },\n    table.header([*Ação*], [*🙂*]),\n    [a], table.cell(fill: rgb(\"#eee\"), align: right)[$x, y$],\n  ),\n  caption: [Marés],\n  placement: auto,\n) <tab:a>";
        assert_eq!(Table::open(text, Format::Typst).insertion().text, text);
        // Both ways of writing a header, and a formula as a cell.
        let text = "#table(columns: 2, table.header[A][B], $x$, [b])";
        let table = Table::open(text, Format::Typst);
        assert_eq!((table.has_header, table.cells.len()), (true, 2));
        assert_eq!(table.cells[1][0].text, "$x$");
        // A column more, and the widths of before no longer apply.
        let mut table = Table::open("#table(columns: (auto, 2fr), [a], [b])", Format::Typst);
        table.insert_column(1);
        assert!(table.insertion().text.contains("columns: (1fr, 1fr, 1fr)"));
    }

    #[test]
    fn typst_tables_write_and_read_back() {
        for table in samples(Format::Typst) {
            let text = table.insertion().text;
            let read = Table::open(&text, Format::Typst);
            assert_eq!(read.cells, table.cells, "{text}");
            assert_eq!(read.insertion().text, text);
            // The cursor in any part of it opens the whole of it.
            let document = format!("Olá ção\n\n{text}\n\nFim (a).");
            let start = document.find("#figure").unwrap();
            for word in ["columns", "Soure", "Marés do", "<tab"] {
                let at = document.find(word).unwrap();
                let found = table_around(&document, at, Format::Typst);
                assert_eq!(found, Some(start..start + text.len()), "{word}");
            }
            assert_eq!(table_around(&document, 3, Format::Typst), None);
        }
        // Code that generates cells cannot be opened, and stays as it is.
        let text = "#table(columns: 2, ..rows.map(r => [#r]))";
        assert_eq!(table_around(text, 9, Format::Typst), None);
        let table = Table::open(
            "#table(columns: (auto, 1fr) , [a (b], [\"c], table.cell(rowspan: 2)[x], [y], [z])",
            Format::Typst,
        );
        assert_eq!((table.cells.len(), table.lines), (3, Lines::All));
        assert_eq!(table.cells[0][1].text, "\"c");
        assert_eq!(table.cells[2][1].text, "z");
    }

    #[test]
    fn markdown_tables_write_and_read_back() {
        let text = "| Local | Maré   |   R$ |\n| ----- | :----: | ---: |\n| Belém | **3,1** | a\\|b |\n\n: Marés";
        let table = Table::open(text, Format::Markdown);
        assert_eq!(table.columns, ['l', 'c', 'r']);
        assert_eq!(
            (table.cells[1][1].styles[0], &*table.cells[1][2].text),
            (true, "a\\|b")
        );
        let written = table.insertion().text;
        assert!(
            written.contains("| Belém | **3,1** | a\\|b |") && written.ends_with("\n\n: Marés")
        );
        assert_eq!(Table::open(&written, Format::Markdown).cells, table.cells);
        let document = format!("Texto.\n\n{written}\n\nOutro.");
        let at = document.find("Belém").unwrap();
        let found = table_around(&document, at, Format::Markdown).unwrap();
        assert_eq!(&document[found], written);
    }

    #[test]
    fn a_table_goes_from_one_format_to_another() {
        let latex = "\\begin{tabularx}{\\linewidth}{l>{\\centering\\arraybackslash}X}\n\\toprule\n\\textbf{A \\& B} & \\textbf{\\%} \\\\\n\\midrule\n$\\frac{1}{2}$ é & 5 \\$ \\\\\n\\bottomrule\n\\end{tabularx}";
        let table = Table::open(latex, Format::Latex);
        assert_eq!(
            (table.width, &*table.columns),
            (Width::Line, &['l', 'c'][..])
        );
        let mut grid = Table::new(3, 3, Format::Typst);
        grid.paste_over(latex);
        let text = grid.insertion().text;
        assert!(text.contains("table.header([*A & B*], [*%*])"), "{text}");
        assert!(text.contains("[$frac(1, 2)$ é], [5 \\$]"), "{text}");
        let mut grid = Table::new(3, 3, Format::Markdown);
        grid.paste_over(latex);
        assert!(grid.insertion().text.contains("| $\\frac{1}{2}$ é |"));
        let mut grid = Table::new(3, 3, Format::Latex);
        grid.paste_over("| a_b | $x_1$ |\n|--|--|\n| 1 | 5% |");
        assert_eq!(grid.cells[0][0].text, "a\\_b");
        assert_eq!(
            (&*grid.cells[0][1].text, &*grid.cells[1][1].text),
            ("$x_1$", "5\\%")
        );
    }

    #[test]
    fn long_tables_and_colors_read_back() {
        for (lines, width, below) in [
            (Lines::Books, Width::Pages, false),
            (Lines::Rows, Width::Pages, true),
            (Lines::All, Width::Line, true),
        ] {
            let mut table = sample();
            (table.lines, table.width, table.is_caption_below) = (lines, width, below);
            table.cells[1][1].fill = Some(6);
            table.cells[2][0].styles = [false, true, true];
            table.caption = "Marés".into();
            table.label = "tab:m".into();
            let written = table.insertion();
            assert!(written.packages.contains(&"colortbl"));
            let read = Table::open(&written.text, Format::Latex);
            assert_eq!(read.cells, table.cells, "{}", written.text);
            assert_eq!(read.insertion(), written);
        }
    }

    #[test]
    fn rows_and_columns_move_sort_and_turn() {
        let mut table = Table::open("Cidade\tMaré\nç\t10\nb\t9,5\na\t-1", Format::Latex);
        let first = |table: &Table, c: usize| -> String {
            table
                .cells
                .iter()
                .map(|row| &*row[c].text)
                .collect::<Vec<_>>()
                .join(" ")
        };
        table.selected = [(1, 1); 2];
        table.sort(false);
        assert_eq!(first(&table, 1), "Maré -1 9,5 10");
        table.sort(true);
        assert_eq!(first(&table, 0), "Cidade ç b a");
        table.selected = [(2, 0), (3, 0)];
        table.shift(true, false);
        assert_eq!(
            (first(&table, 0), table.selected),
            ("Cidade b a ç".into(), [(1, 0), (2, 0)])
        );
        table.shift(true, true);
        assert_eq!(first(&table, 0), "Cidade ç b a");
        table.selected = [(0, 1); 2];
        table.shift(false, false);
        assert_eq!(first(&table, 0), "Maré 10 9,5 -1");
        table.duplicate(false);
        assert_eq!(first(&table, 1), "Maré 10 9,5 -1");
        table.transpose();
        assert_eq!((table.cells.len(), table.columns.len()), (3, 4));
        assert_eq!(first(&table, 0), "Maré Maré Cidade");
        // The edges do nothing.
        table.selected = [(0, 0), (2, 3)];
        for is_row in [true, false] {
            table.shift(is_row, true);
            table.shift(is_row, false);
            table.remove(is_row);
        }
        assert_eq!(first(&table, 0), "Maré Maré Cidade");
    }

    #[test]
    fn quoted_fields_of_a_csv_keep_their_commas() {
        let table = Table::open("\"Belém, PA\",\"diz \"\"oi\"\"\"\n1,2", Format::Latex);
        assert_eq!(table.cells[0][0].text, "Belém, PA");
        assert_eq!(table.cells[0][1].text, "diz \"oi\"");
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
        let read = Table::open(&written.text, Format::Latex);
        assert_eq!((&read.cells, &read.caption), (&table.cells, &table.caption));
        assert_eq!(read.insertion(), written);
        for lines in [Lines::All, Lines::None] {
            table.lines = lines;
            let written = table.insertion();
            assert_eq!(Table::open(&written.text, Format::Latex).cells, table.cells);
            assert_eq!(written.text.contains("\\cline{2-3}"), lines == Lines::All);
        }
    }

    #[test]
    fn a_matrix_fills_again_over_what_it_had() {
        let mut table = Table::new(2, 2, Format::Latex);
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
        assert_eq!(Table::open("texto comum", Format::Latex).cells.len(), 3);
        assert_eq!(
            Table::open("| a | b |\n|---|---|\n| 1 | 2 |", Format::Latex)
                .cells
                .len(),
            2
        );
    }
}
