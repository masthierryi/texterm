//! The grid of the table window. It works like a spreadsheet: type over a
//! cell, move with the arrows, Tab and Enter, select by dragging, by the
//! headers or with Shift, copy, paste and undo.
use super::{
    paint_formula,
    table::{Cell, LIMIT, Lines, Mode, Table, wrapped},
};
use crate::{
    config::Config,
    i18n::tr,
    preview::math::MathCache,
    theme::{self, Palette},
    ui::widgets,
};
use egui::{
    Align2, Event, EventFilter, FontId, Id, Key, Pos2, Rect, Sense, Stroke, Ui, Vec2, pos2, vec2,
};

const GRID: &str = "table_grid";
const FIELD: &str = "table_cell";
/// The strip with a `+` after the last column and the last row.
const PLUS: f32 = 20.;

/// A cell whose text is being typed.
pub(super) struct Typing {
    before: String,
    /// Started by typing over the cell: the arrows leave it, as in a spreadsheet.
    is_quick: bool,
}

/// What the pointer holds since it was pressed.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Held {
    Cells,
    Rows,
    Columns,
}

/// Where everything is on the screen.
struct Places {
    /// Left edge of each column, and the right edge of the last.
    x: Vec<f32>,
    y: Vec<f32>,
    /// Where the headers end. They stay in view while the cells scroll.
    head: Pos2,
    head_size: Vec2,
}
impl Places {
    fn rect(&self, rows: std::ops::Range<usize>, columns: std::ops::Range<usize>) -> Rect {
        Rect::from_min_max(
            pos2(self.x[columns.start], self.y[rows.start]),
            pos2(self.x[columns.end], self.y[rows.end]),
        )
    }
    /// The row and the column nearest to a point.
    fn cell(&self, at: Pos2) -> (usize, usize) {
        let find = |edges: &[f32], v: f32| {
            let after = edges.partition_point(|edge| *edge <= v);
            after.saturating_sub(1).min(edges.len() - 2)
        };
        (find(&self.y, at.y), find(&self.x, at.x))
    }
}

/// `A`, `B`… `Z`, `AA`: the name of a column.
pub(super) fn column_name(mut index: usize) -> String {
    let mut name = String::new();
    loop {
        name.insert(0, char::from(b'A' + (index % 26) as u8));
        if index < 26 {
            return name;
        }
        index = index / 26 - 1;
    }
}

impl Table {
    /// Keeps the table as it is now, for Ctrl+Z.
    pub(super) fn keep(&mut self) {
        if self.undo.len() == 100 {
            self.undo.remove(0);
        }
        self.undo.push((self.cells.clone(), self.columns.clone()));
        self.redo.clear();
    }

    pub(super) fn step_back(&mut self, is_redo: bool) {
        self.leave(false);
        let (from, to) = if is_redo {
            (&mut self.redo, &mut self.undo)
        } else {
            (&mut self.undo, &mut self.redo)
        };
        let Some((cells, columns)) = from.pop() else {
            return;
        };
        to.push((
            std::mem::replace(&mut self.cells, cells),
            std::mem::replace(&mut self.columns, columns),
        ));
        for place in &mut self.selected {
            place.0 = place.0.min(self.cells.len() - 1);
            place.1 = place.1.min(self.columns.len() - 1);
        }
    }

    fn current(&mut self) -> &mut Cell {
        let (r, c) = self.owner(self.selected[0].0, self.selected[0].1);
        &mut self.cells[r][c]
    }

    /// Opens the selected cell. `text` takes the place of what it had.
    pub(super) fn enter(&mut self, text: Option<&str>) {
        self.leave(false);
        self.keep();
        let (r, c) = self.owner(self.selected[0].0, self.selected[0].1);
        self.selected = [(r, c); 2];
        let cell = &mut self.cells[r][c];
        let before = cell.text.clone();
        if let Some(text) = text {
            cell.text = text.to_owned();
        }
        self.typing = Some(Typing {
            before,
            is_quick: text.is_some(),
        });
    }

    /// Closes the field of the cell, with what it had before when `is_undone`.
    pub(super) fn leave(&mut self, is_undone: bool) {
        let Some(typing) = self.typing.take() else {
            return;
        };
        if is_undone {
            self.current().text = typing.before.clone();
        }
        if self.current().text == typing.before {
            self.undo.pop();
        }
        self.wants_focus = true;
    }

    /// Moves the selection, or only its end.
    fn step(&mut self, down: isize, right: isize, extends: bool) {
        self.row_start = None;
        let (r, c) = self.selected[usize::from(extends)];
        let mut place = (r, c);
        if !extends {
            let (top, left) = self.owner(r, c);
            let cell = &self.cells[top][left];
            // Over a merged cell, one step leaves all of it.
            place = (
                if down > 0 { top + cell.rows - 1 } else { top },
                if right > 0 {
                    left + cell.columns - 1
                } else {
                    left
                },
            );
        }
        let place = (
            place
                .0
                .saturating_add_signed(down)
                .min(self.cells.len() - 1),
            place
                .1
                .saturating_add_signed(right)
                .min(self.columns.len() - 1),
        );
        if extends {
            self.selected[1] = place;
        } else {
            self.selected = [self.owner(place.0, place.1); 2];
        }
        self.wants_view = true;
    }

    /// Tab goes on in the next row; after the last cell there is a new one.
    fn next_cell(&mut self) {
        let (r, c) = self.selected[0];
        let start = self.row_start.unwrap_or(c);
        let end = c + self.cells[r][c].columns;
        if end < self.columns.len() {
            self.step(0, 1, false);
            self.row_start = Some(start);
            return;
        }
        self.start_row();
        self.selected = [self.owner(self.selected[0].0, 0); 2];
    }

    /// Goes down, to a new row after the last one, where the Tabs began.
    fn start_row(&mut self) {
        let (r, c) = self.selected[0];
        if r + self.cells[r][c].rows == self.cells.len() && self.cells.len() < LIMIT {
            self.keep();
            self.insert_row(self.cells.len());
        }
        let start = self.row_start;
        self.step(1, 0, false);
        if let Some(column) = start {
            self.selected = [self.owner(self.selected[0].0, column); 2];
        }
    }

    /// The selection as rows of a spreadsheet.
    fn copy(&self) -> String {
        let (rows, columns) = self.area();
        let line = |r: usize| {
            let cells = columns.clone().map(|c| plain(&self.cells[r][c].text));
            cells.collect::<Vec<_>>().join("\t")
        };
        rows.map(line).collect::<Vec<_>>().join("\n")
    }

    pub(super) fn clear(&mut self) {
        self.keep();
        let (rows, columns) = self.area();
        for r in rows {
            for c in columns.clone() {
                self.cells[r][c].text.clear();
            }
        }
    }

    /// `\textbf{…}` around every selected cell, or out of all of them.
    pub(super) fn restyle(&mut self, command: &str) {
        self.leave(false);
        self.keep();
        let (rows, columns) = self.area();
        let places: Vec<_> = rows
            .flat_map(|r| columns.clone().map(move |c| (r, c)))
            .filter(|&(r, c)| !self.cells[r][c].text.trim().is_empty())
            .collect();
        let is_on = |cell: &Cell| wrapped(&cell.text, command).is_some();
        let all_on = places.iter().all(|&(r, c)| is_on(&self.cells[r][c]));
        for (r, c) in places {
            let text = &mut self.cells[r][c].text;
            if all_on {
                *text = wrapped(text, command).unwrap_or_default().to_owned();
            } else if wrapped(text, command).is_none() {
                *text = format!("{command}{{{}}}", text.trim());
            }
        }
    }

    /// Whether this key closes the open cell.
    fn closes(&self, event: &Event) -> bool {
        let Some(typing) = &self.typing else {
            return false;
        };
        let Event::Key {
            key, pressed: true, ..
        } = event
        else {
            return false;
        };
        let is_arrow = matches!(
            key,
            Key::ArrowUp | Key::ArrowDown | Key::ArrowLeft | Key::ArrowRight
        );
        matches!(key, Key::Escape | Key::Enter | Key::Tab) || typing.is_quick && is_arrow
    }

    /// Puts text in the open cell when its field cannot: keys that arrive
    /// together, such as a letter and Tab, are handled in their order.
    fn write(&mut self, ctx: &egui::Context, typed: &str) {
        let id = Id::new(FIELD);
        let cursor = ctx
            .memory(|m| m.has_focus(id))
            .then(|| egui::TextEdit::load_state(ctx, id)?.cursor.char_range())
            .flatten()
            .map(|range| range.primary.index.0);
        let text = &mut self.current().text;
        let place = cursor.and_then(|at| text.char_indices().nth(at));
        text.insert_str(place.map_or(text.len(), |(at, _)| at), typed);
    }

    /// Handles one event. False leaves it to others.
    fn press(&mut self, event: &Event, ctx: &egui::Context) -> bool {
        if self.typing.is_some() {
            if let Event::Text(text) = event {
                self.write(ctx, text);
                return true;
            }
            if !self.closes(event) {
                return false;
            }
            let is_escape = matches!(
                event,
                Event::Key {
                    key: Key::Escape,
                    ..
                }
            );
            self.leave(is_escape);
            if is_escape {
                return true;
            }
            if let Event::Key {
                key: Key::Enter,
                modifiers,
                ..
            } = event
            {
                if modifiers.shift {
                    self.step(-1, 0, false);
                } else {
                    self.start_row();
                }
                return true;
            }
            // Tab and the arrows go on as without a field.
        }
        let (key, modifiers) = match event {
            Event::Text(text) if !text.trim().is_empty() => {
                self.enter(Some(text));
                return true;
            }
            Event::Copy => {
                ctx.copy_text(self.copy());
                return true;
            }
            Event::Cut => {
                ctx.copy_text(self.copy());
                self.clear();
                return true;
            }
            Event::Paste(text) => {
                self.keep();
                self.paste_over(text);
                return true;
            }
            Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } => (*key, *modifiers),
            _ => return false,
        };
        let last = (self.cells.len() - 1, self.columns.len() - 1);
        let shift = modifiers.shift;
        if modifiers.command {
            match key {
                Key::Z => self.step_back(shift),
                Key::Y => self.step_back(true),
                Key::A => self.selected = [(0, 0), last],
                Key::B if self.mode == Mode::Table => self.restyle("\\textbf"),
                Key::I if self.mode == Mode::Table => self.restyle("\\textit"),
                Key::ArrowUp => self.step(-(LIMIT as isize), 0, shift),
                Key::ArrowDown => self.step(LIMIT as isize, 0, shift),
                Key::ArrowLeft => self.step(0, -(LIMIT as isize), shift),
                Key::ArrowRight => self.step(0, LIMIT as isize, shift),
                _ => return false,
            }
            return true;
        }
        match key {
            Key::ArrowUp => self.step(-1, 0, shift),
            Key::ArrowDown => self.step(1, 0, shift),
            Key::ArrowLeft => self.step(0, -1, shift),
            Key::ArrowRight => self.step(0, 1, shift),
            Key::Home => self.step(0, -(LIMIT as isize), shift),
            Key::End => self.step(0, LIMIT as isize, shift),
            Key::PageUp => self.step(-10, 0, shift),
            Key::PageDown => self.step(10, 0, shift),
            Key::Tab if shift => self.step(0, -1, false),
            Key::Tab => self.next_cell(),
            Key::Enter if shift => self.step(-1, 0, false),
            Key::Enter | Key::F2 => self.enter(None),
            Key::Delete => self.clear(),
            Key::Backspace => self.enter(Some("")),
            _ => return false,
        }
        true
    }

    fn places(&self, ui: &Ui, font: &FontId) -> (Places, Vec2) {
        let row = ui.text_style_height(&egui::TextStyle::Body) + 10.;
        let head = vec2(34., (row * 0.85).round());
        let least = if self.mode == Mode::Table { 72. } else { 52. };
        let mut widths: Vec<f32> = vec![least; self.columns.len()];
        for cells in &self.cells {
            for (width, cell) in widths.iter_mut().zip(cells) {
                if cell.columns == 1 && !cell.text.is_empty() {
                    let text = ui.painter().layout_no_wrap(
                        cell.text.clone(),
                        font.clone(),
                        egui::Color32::WHITE,
                    );
                    *width = width.max((text.size().x + 16.).min(260.));
                }
            }
        }
        // A small table uses the whole window.
        let free = ui.available_width() - head.x - PLUS - widths.iter().sum::<f32>();
        let extra = (free / widths.len() as f32).clamp(0., 240.);
        let edges = |start: f32, sizes: &mut dyn Iterator<Item = f32>| {
            let mut edge = start;
            let mut edges = vec![edge];
            for size in sizes {
                edge += size.round();
                edges.push(edge);
            }
            edges
        };
        let x = edges(head.x, &mut widths.iter().map(|w| w + extra));
        let y = edges(head.y, &mut self.cells.iter().map(|_| row));
        let size = vec2(x[x.len() - 1] + PLUS, y[y.len() - 1] + PLUS);
        let places = Places {
            x,
            y,
            head: Pos2::ZERO,
            head_size: head,
        };
        (places, size)
    }

    pub(super) fn grid(&mut self, ui: &mut Ui, config: &Config, math: &mut MathCache) {
        let p = theme::palette(config);
        let id = Id::new(GRID);
        let ctx = ui.ctx().clone();
        let is_focused = ui.memory(|m| m.has_focus(id));
        if is_focused {
            ui.memory_mut(|m| {
                let filter = EventFilter {
                    tab: true,
                    horizontal_arrows: true,
                    vertical_arrows: true,
                    escape: false,
                };
                m.set_focus_lock_filter(id, filter);
            });
        }
        let is_field_enough =
            self.typing.is_some() && !ui.input(|i| i.events.iter().any(|e| self.closes(e)));
        if (is_focused || self.typing.is_some() || self.wants_focus) && !is_field_enough {
            let mut events = ui.input_mut(|i| std::mem::take(&mut i.events));
            events.retain(|event| !self.press(event, &ctx));
            // What came during the frame goes after what was not used.
            ui.input_mut(|i| {
                events.append(&mut i.events);
                i.events = events;
            });
        }
        let font = egui::TextStyle::Body.resolve(ui.style());
        let (mut places, size) = self.places(ui, &font);
        let (area, _) = ui.allocate_exact_size(size, Sense::hover());
        let head = places.head_size;
        for x in &mut places.x {
            *x += area.left();
        }
        for y in &mut places.y {
            *y += area.top();
        }
        places.head = area.min.max(ui.clip_rect().min) + head;
        let response = ui.interact(area, id, Sense::click_and_drag());
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Other, true, tr("Table cells"))
        });
        let size = (self.cells.len(), self.columns.len());
        self.point(ui, &response, &places);
        if size != (self.cells.len(), self.columns.len()) {
            // `places` has no room for the new row or column: measure again.
            ui.ctx().request_discard("the table has another size");
            return;
        }
        if std::mem::take(&mut self.wants_focus) && self.typing.is_none() {
            response.request_focus();
        }
        if std::mem::take(&mut self.wants_view) {
            let (r, c) = self.selected[1];
            let mut seen = places.rect(r..r + 1, c..c + 1);
            seen.min -= head;
            ui.scroll_to_rect(seen, None);
        }
        self.paint(ui, &places, p, &font, math);
        self.field(ui, &places, &font);
        response.context_menu(|ui| self.menu(ui));
    }

    /// Follows the pointer: selects, opens a cell, adds rows and columns.
    fn point(&mut self, ui: &Ui, response: &egui::Response, places: &Places) {
        let last = (self.cells.len() - 1, self.columns.len() - 1);
        let (right, bottom) = (places.x[last.1 + 1], places.y[last.0 + 1]);
        let Some(at) = response.hover_pos().or(response.interact_pointer_pos()) else {
            if !ui.input(|i| i.pointer.any_down()) {
                self.held = None;
            }
            return;
        };
        let place = places.cell(at);
        let (on_top, on_side) = (at.y < places.head.y, at.x < places.head.x);
        let is_after = at.x >= right || at.y >= bottom;
        let (pressed, down, second, shift) = ui.input(|i| {
            (
                i.pointer.primary_pressed(),
                i.pointer.primary_down(),
                i.pointer.secondary_pressed(),
                i.modifiers.shift,
            )
        });
        if response.hovered() && !on_top && !on_side && !is_after {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Cell);
        }
        if pressed && response.contains_pointer() {
            self.leave(false);
            self.row_start = None;
            self.wants_focus = true;
            if is_after && !on_top && !on_side {
                self.keep();
                if at.x >= right && self.columns.len() < LIMIT {
                    self.insert_column(self.columns.len());
                } else if at.y >= bottom && self.cells.len() < LIMIT {
                    self.insert_row(self.cells.len());
                }
                return;
            }
            let (held, start, end) = match (on_top, on_side) {
                (true, true) => (Held::Cells, (0, 0), last),
                (true, false) => (Held::Columns, (0, place.1), (last.0, place.1)),
                (false, true) => (Held::Rows, (place.0, 0), (place.0, last.1)),
                (false, false) => (Held::Cells, place, place),
            };
            self.held = (!(on_top && on_side)).then_some(held);
            if !shift {
                self.selected[0] = start;
            }
            self.selected[1] = end;
        } else if down && let Some(held) = self.held {
            let end = match held {
                Held::Cells => place,
                Held::Rows => (place.0, last.1),
                Held::Columns => (last.0, place.1),
            };
            if self.selected[1] != end {
                self.selected[1] = end;
                self.wants_view = true;
            }
        } else {
            self.held = None;
        }
        if second && response.contains_pointer() && !is_after {
            self.leave(false);
            let (rows, columns) = self.area();
            let is_inside =
                (on_side || columns.contains(&place.1)) && (on_top || rows.contains(&place.0));
            if !is_inside {
                self.selected = match (on_top, on_side) {
                    (true, _) => [(0, place.1), (last.0, place.1)],
                    (_, true) => [(place.0, 0), (place.0, last.1)],
                    _ => [place; 2],
                };
            }
        }
        if response.double_clicked() && !on_top && !on_side && !is_after {
            self.enter(None);
        }
    }

    fn paint(&self, ui: &Ui, places: &Places, p: Palette, font: &FontId, math: &mut MathCache) {
        let (rows, columns) = self.area();
        let clip = ui.clip_rect();
        let inside = clip.intersect(Rect::from_min_max(places.head, clip.max));
        let cells = ui.painter().with_clip_rect(inside);
        let is_table = self.mode == Mode::Table;
        let count = (self.cells.len(), self.columns.len());
        let all = places.rect(0..count.0, 0..count.1);
        for (r, row) in self.cells.iter().enumerate() {
            for (c, cell) in row.iter().enumerate() {
                if self.owner(r, c) != (r, c) {
                    continue;
                }
                let rect = places.rect(r..r + cell.rows, c..c + cell.columns);
                if !rect.intersects(inside) {
                    continue;
                }
                let is_header = is_table && self.has_header && r == 0;
                let fill = if is_header { p.surface } else { p.bg };
                cells.rect(rect, 0., fill, (1., p.border), egui::StrokeKind::Middle);
                let is_first = (r, c) == self.selected[0];
                if rows.contains(&r) && columns.contains(&c) && !is_first {
                    cells.rect_filled(rect, 0., p.accent.gamma_multiply(0.16));
                }
                self.paint_text(ui, &cells, rect, (r, c), (p.fg, font), math);
            }
        }
        if is_table {
            let line = |y: f32, width: f32| {
                let ends = [pos2(all.left(), y), pos2(all.right(), y)];
                cells.line_segment(ends, Stroke::new(width, p.fg));
            };
            match self.lines {
                Lines::Books => {
                    line(all.top() + 1., 2.);
                    line(all.bottom(), 2.);
                    if self.has_header {
                        line(places.y[1], 1.2);
                    }
                }
                Lines::All => {
                    for &y in &places.y {
                        line(y, 1.);
                    }
                    for &x in &places.x {
                        let ends = [pos2(x, all.top()), pos2(x, all.bottom())];
                        cells.line_segment(ends, Stroke::new(1., p.fg));
                    }
                }
                Lines::None => {}
            }
        }
        let chosen = self.outline(places);
        cells.rect_stroke(chosen, 1., (2., p.accent), egui::StrokeKind::Middle);

        // `+` after the last column and the last row.
        let hover = ui.input(|i| i.pointer.hover_pos());
        for strip in [
            Rect::from_min_max(all.right_top(), pos2(all.right() + PLUS, all.bottom())),
            Rect::from_min_max(all.left_bottom(), pos2(all.right(), all.bottom() + PLUS)),
        ] {
            let is_hot = hover.is_some_and(|at| strip.contains(at) && inside.contains(at));
            let strip = strip.shrink(2.);
            if is_hot {
                cells.rect_filled(strip, 3., p.surface);
            }
            let color = if is_hot { p.fg } else { p.soft };
            cells.text(
                strip.center(),
                Align2::CENTER_CENTER,
                "+",
                font.clone(),
                color,
            );
        }

        // The headers, over what scrolled under them.
        let small = FontId::new(font.size * 0.85, font.family.clone());
        let label = |rect: Rect, text: String, is_on: bool| {
            let fill = if is_on {
                p.panel.lerp_to_gamma(p.accent, 0.3)
            } else {
                p.panel
            };
            let painter = ui.painter();
            painter.rect(rect, 0., fill, (1., p.border), egui::StrokeKind::Middle);
            let color = if is_on { p.fg } else { p.soft };
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                text,
                small.clone(),
                color,
            );
        };
        let corner = places.head - places.head_size;
        for c in 0..count.1 {
            let rect =
                Rect::from_x_y_ranges(places.x[c]..=places.x[c + 1], corner.y..=places.head.y);
            if rect.right() > places.head.x && rect.left() < clip.right() {
                label(rect, column_name(c), columns.contains(&c));
            }
        }
        for r in 0..count.0 {
            let rect =
                Rect::from_x_y_ranges(corner.x..=places.head.x, places.y[r]..=places.y[r + 1]);
            if rect.bottom() > places.head.y && rect.top() < clip.bottom() {
                label(rect, (r + 1).to_string(), rows.contains(&r));
            }
        }
        label(
            Rect::from_min_max(corner, places.head),
            String::new(),
            false,
        );
    }

    fn outline(&self, places: &Places) -> Rect {
        let (rows, columns) = self.area();
        let mut outline = Rect::NOTHING;
        for r in rows {
            for c in columns.clone() {
                let (top, left) = self.owner(r, c);
                let cell = &self.cells[top][left];
                outline |= places.rect(top..top + cell.rows, left..left + cell.columns);
            }
        }
        outline
    }

    fn paint_text(
        &self,
        ui: &Ui,
        cells: &egui::Painter,
        rect: Rect,
        (r, c): (usize, usize),
        (color, font): (egui::Color32, &FontId),
        math: &mut MathCache,
    ) {
        let cell = &self.cells[r][c];
        let text = cell.text.trim();
        if text.is_empty() {
            return;
        }
        let formula = if self.mode == Mode::Table {
            let inside = text.strip_prefix('$').and_then(|t| t.strip_suffix('$'));
            inside.filter(|inside| !inside.contains('$'))
        } else {
            Some(text)
        };
        let area = rect.shrink2(vec2(6., 3.));
        if let Some(formula) = formula {
            let inside = ui.clip_rect().intersect(cells.clip_rect());
            if inside.contains_rect(area)
                && paint_formula(ui, math, area, formula, font.size * 1.1, false)
            {
                return;
            }
        }
        let mut text = text;
        let is_header = self.mode == Mode::Table && self.has_header && r == 0;
        let (mut is_bold, mut is_italic) = (is_header, false);
        loop {
            if let Some(inner) = wrapped(text, "\\textbf") {
                (text, is_bold) = (inner, true);
            } else if let Some(inner) = wrapped(text, "\\textit") {
                (text, is_italic) = (inner, true);
            } else {
                break;
            }
        }
        let format = egui::TextFormat {
            font_id: font.clone(),
            color,
            italics: is_italic,
            ..Default::default()
        };
        let mut job = egui::text::LayoutJob::default();
        job.append(&plain(text), 0., format);
        job.wrap.max_width = area.width();
        job.wrap.max_rows = 1;
        job.wrap.break_anywhere = true;
        let galley = cells.layout_job(job);
        let free = area.width() - galley.size().x;
        let x = match self.columns[c] {
            _ if cell.columns > 1 => free * 0.5,
            'l' => 0.,
            'r' => free,
            _ => free * 0.5,
        };
        let y = (area.height() - galley.size().y) * 0.5;
        let pixel = 1. / ui.ctx().pixels_per_point();
        let place = ((area.min + vec2(x, y)) / pixel).round() * pixel;
        cells.galley(place, galley.clone(), color);
        if is_bold {
            cells.galley(place + vec2(pixel, 0.), galley, color);
        }
    }

    /// The text field over the open cell.
    fn field(&mut self, ui: &mut Ui, places: &Places, font: &FontId) {
        if self.typing.is_none() {
            return;
        }
        let (r, c) = self.selected[0];
        let (rows, columns) = (self.cells[r][c].rows, self.cells[r][c].columns);
        let mut rect = places.rect(r..r + rows, c..c + columns);
        let text = &mut self.cells[r][c].text;
        let width = ui
            .painter()
            .layout_no_wrap(text.clone(), font.clone(), egui::Color32::WHITE)
            .size()
            .x;
        // A long text gets room to be read.
        rect.max.x = rect.max.x.max(rect.min.x + (width + 24.).min(380.));
        let id = Id::new(FIELD);
        let is_open = ui.memory(|m| m.has_focus(id));
        if !is_open {
            use egui::text::{CCursor, CCursorRange};
            let mut state = egui::TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
            let end = CCursor::new(text.chars().count());
            state.cursor.set_char_range(Some(CCursorRange::one(end)));
            state.store(ui.ctx(), id);
            ui.memory_mut(|m| m.request_focus(id));
        }
        ui.put(
            rect,
            egui::TextEdit::singleline(text)
                .id(id)
                .lock_focus(true)
                .font(font.clone())
                .vertical_align(egui::Align::Center)
                .margin(vec2(6., 2.)),
        );
    }

    fn menu(&mut self, ui: &mut Ui) {
        use widgets::{divider, item, row};
        let names = [
            "Insert row above",
            "Insert row below",
            "Insert column to the left",
            "Insert column to the right",
            "Delete the selected columns",
        ];
        widgets::popup_width(ui, &names);
        ui.set_min_width(widgets::row_width(ui, tr("Copy"), "Ctrl+C").max(ui.min_size().x));
        let (rows, columns) = self.area();
        let mut done = false;
        for (name, keys) in [("Cut", "Ctrl+X"), ("Copy", "Ctrl+C")] {
            if row(ui, name, keys, None).clicked() {
                ui.ctx().copy_text(self.copy());
                if name == "Cut" {
                    self.clear();
                }
                done = true;
            }
        }
        if row(ui, "Paste", "Ctrl+V", None).clicked() {
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::RequestPaste);
            done = true;
        }
        if row(ui, "Clear", "Del", None).clicked() {
            self.clear();
            done = true;
        }
        divider(ui);
        for (i, name) in names[..4].iter().enumerate() {
            let is_full = if i < 2 {
                self.cells.len()
            } else {
                self.columns.len()
            } >= LIMIT;
            if item(ui, name).clicked() && !is_full {
                self.keep();
                match i {
                    0 => self.insert_row(*rows.start()),
                    1 => self.insert_row(rows.end() + 1),
                    2 => self.insert_column(*columns.start()),
                    _ => self.insert_column(columns.end() + 1),
                }
                done = true;
            }
        }
        divider(ui);
        for (is_row, name) in [(true, "Delete the selected rows"), (false, names[4])] {
            if item(ui, name).clicked() {
                self.keep();
                self.remove(is_row);
                done = true;
            }
        }
        if done {
            self.wants_focus = true;
            ui.close();
        }
    }
}

/// `10\%` is `10%` for a spreadsheet and for the eyes.
fn plain(text: &str) -> String {
    let mut plain = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        let is_escape = c == '\\' && chars.peek().is_some_and(|next| "&%#_$".contains(*next));
        if !is_escape {
            plain.push(c);
        }
    }
    plain
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::Modifiers;

    fn press(table: &mut Table, key: Key, modifiers: Modifiers) {
        let event = Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        };
        assert!(table.press(&event, &Default::default()), "{key:?}");
    }

    #[test]
    fn keys_work_like_in_a_spreadsheet() {
        let mut table = Table::open("");
        let ctx = egui::Context::default();
        table.press(&Event::Text("ç".into()), &ctx);
        table.press(&Event::Text("ã 🙂".into()), &ctx);
        assert!(table.typing.is_some());
        // Tab closes the cell and goes on, even in the same frame.
        press(&mut table, Key::Tab, Modifiers::NONE);
        assert_eq!(table.cells[0][0].text, "çã 🙂");
        assert_eq!(table.selected[0], (0, 1));
        press(&mut table, Key::ArrowDown, Modifiers::SHIFT);
        press(&mut table, Key::ArrowRight, Modifiers::SHIFT);
        assert_eq!(table.area(), (0..=1, 1..=2));
        table.press(&Event::Paste("1\t2\n3\t10%".into()), &ctx);
        assert_eq!(table.cells[1][2].text, "10\\%");
        table.selected = [(0, 0), (1, 2)];
        assert_eq!(table.copy(), "çã 🙂\t1\t2\n\t3\t10%");
        press(&mut table, Key::Delete, Modifiers::NONE);
        assert_eq!(table.copy(), "\t\t\n\t\t");
        press(&mut table, Key::Z, Modifiers::COMMAND);
        assert_eq!(table.cells[0][0].text, "çã 🙂");
        press(&mut table, Key::Y, Modifiers::COMMAND);
        assert_eq!(table.cells[0][0].text, "");
        press(&mut table, Key::Z, Modifiers::COMMAND);
        press(&mut table, Key::Z, Modifiers::COMMAND);
        assert_eq!(table.cells[1][2].text, "");
        // Enter goes back to where the Tabs began.
        table.selected = [(0, 1); 2];
        press(&mut table, Key::Tab, Modifiers::NONE);
        press(&mut table, Key::F2, Modifiers::NONE);
        press(&mut table, Key::Enter, Modifiers::NONE);
        assert_eq!(table.selected[0], (1, 1));
        // After the last cell comes a new row.
        table.selected = [(2, 2); 2];
        press(&mut table, Key::Tab, Modifiers::NONE);
        assert_eq!((table.cells.len(), table.selected[0]), (4, (3, 0)));
    }

    #[test]
    fn bold_goes_in_and_out_of_the_selection() {
        let mut table = Table::open("a\té\nb\t🙂");
        table.selected = [(0, 0), (1, 1)];
        table.restyle("\\textbf");
        assert_eq!(table.cells[1][1].text, "\\textbf{🙂}");
        table.restyle("\\textit");
        table.restyle("\\textit");
        table.restyle("\\textbf");
        assert_eq!(table.copy(), "a\té\nb\t🙂");
        // Text that only starts bold is not all bold.
        assert_eq!(wrapped("\\textbf{a} b", "\\textbf"), None);
    }

    #[test]
    fn the_plus_signs_and_the_menu_keep_the_grid_on_the_screen() {
        let mut table = Table::open("");
        let ctx = egui::Context::default();
        let mut math = MathCache::default();
        let config = Config::default();
        let mut frame = |table: &mut Table, events| {
            let mut size = Vec2::ZERO;
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1600., 900.))),
                events,
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                size = table
                    .places(ui, &egui::TextStyle::Body.resolve(ui.style()))
                    .1;
                table.grid(ui, &config, &mut math);
            });
            output.textures_delta.clear();
            size
        };
        let press = |at, pressed| {
            vec![
                Event::PointerMoved(at),
                Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                },
            ]
        };
        for count in 1..4 {
            for is_column in [true, false] {
                let size = frame(&mut table, vec![]);
                let middle = size * 0.5;
                let at = if is_column {
                    pos2(size.x - PLUS * 0.5, middle.y)
                } else {
                    pos2(middle.x, size.y - PLUS * 0.5)
                };
                frame(&mut table, press(at, true));
                frame(&mut table, press(at, false));
            }
            let size = (table.cells.len(), table.columns.len());
            assert_eq!(size, (3 + count, 3 + count));
        }
        press_undo(&mut table, 6);
        frame(&mut table, vec![]);
        assert_eq!((table.cells.len(), table.columns.len()), (3, 3));
    }

    fn press_undo(table: &mut Table, times: usize) {
        for _ in 0..times {
            press(table, Key::Z, Modifiers::COMMAND);
        }
    }

    #[test]
    fn columns_have_the_names_of_a_spreadsheet() {
        let names = [0, 25, 26, 51, 52, 701].map(column_name);
        assert_eq!(names, ["A", "Z", "AA", "AZ", "BA", "ZZ"]);
    }
}
