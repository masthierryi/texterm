//! A grade da janela de tabela. Funciona como uma planilha: digita-se sobre uma célula,
//! anda-se com as setas, Tab e Enter, seleciona-se arrastando, pelos cabeçalhos ou com
//! Shift, copia-se, cola-se e desfaz-se.
use super::{
    paint_formula,
    table::{COLORS, Cell, LIMIT, Lines, Mode, Table, plain},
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
/// A faixa com um `+` depois da última coluna e da última linha.
const PLUS: f32 = 20.;

/// Uma célula cujo texto está sendo digitado.
pub(super) struct Typing {
    before: String,
    /// Começou digitando sobre a célula: as setas saem dela, como em uma planilha.
    is_quick: bool,
}

/// O que o ponteiro segura desde que foi apertado.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Held {
    Cells,
    Rows,
    Columns,
}

/// Onde está cada coisa na tela.
struct Places {
    /// A borda esquerda de cada coluna, e a direita da última.
    x: Vec<f32>,
    y: Vec<f32>,
    /// Onde terminam os cabeçalhos. Eles ficam à vista enquanto as células rolam.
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
    /// A linha e a coluna mais próximas de um ponto.
    fn cell(&self, at: Pos2) -> (usize, usize) {
        let find = |edges: &[f32], v: f32| {
            let after = edges.partition_point(|edge| *edge <= v);
            after.saturating_sub(1).min(edges.len() - 2)
        };
        (find(&self.y, at.y), find(&self.x, at.x))
    }
}

/// `A`, `B`… `Z`, `AA`: o nome de uma coluna.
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
    /// Guarda a tabela como está agora, para o Ctrl+Z.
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

    /// Abre a célula escolhida. `text` toma o lugar do que ela tinha.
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

    /// Fecha o campo da célula, com o que ela tinha antes quando `is_undone`.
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

    /// Move a seleção, ou só o fim dela.
    fn step(&mut self, down: isize, right: isize, extends: bool) {
        self.row_start = None;
        let (r, c) = self.selected[usize::from(extends)];
        let mut place = (r, c);
        if !extends {
            let (top, left) = self.owner(r, c);
            let cell = &self.cells[top][left];
            // Sobre uma célula mesclada, um passo sai dela inteira.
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

    /// O Tab continua na linha seguinte; depois da última célula há uma nova.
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

    /// Desce, para uma linha nova depois da última, onde os Tabs começaram.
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

    /// A seleção em linhas de planilha.
    fn copy(&self) -> String {
        let (rows, columns) = self.area();
        let line = |r: usize| {
            let cells = columns
                .clone()
                .map(|c| plain(self.format, &self.cells[r][c].text));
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

    /// Liga negrito, itálico ou sublinhado em todas as células escolhidas, ou desliga
    /// quando todas já o têm.
    pub(super) fn restyle(&mut self, style: usize) {
        self.leave(false);
        self.keep();
        let (rows, columns) = self.area();
        let mut cells: Vec<&mut Cell> = self.cells[rows]
            .iter_mut()
            .flat_map(|row| &mut row[columns.clone()])
            .collect();
        let all_on = cells.iter().all(|cell| cell.styles[style]);
        for cell in &mut cells {
            cell.styles[style] = !all_on;
        }
    }

    /// Se esta tecla fecha a célula aberta.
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

    /// Põe texto na célula aberta quando o campo dela não pode: teclas que chegam
    /// juntas, como uma letra e Tab, são tratadas na ordem.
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

    /// Trata um evento. Falso o deixa para os outros.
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
            // O Tab e as setas continuam como sem um campo.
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
                Key::B if self.mode == Mode::Table => self.restyle(0),
                Key::I if self.mode == Mode::Table => self.restyle(1),
                Key::U if self.mode == Mode::Table => self.restyle(2),
                Key::L | Key::E | Key::R if self.mode == Mode::Table => {
                    self.keep();
                    let columns = self.area().1;
                    self.columns[columns].fill(match key {
                        Key::L => 'l',
                        Key::R => 'r',
                        _ => 'c',
                    });
                }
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
        let text = ui.text_style_height(&egui::TextStyle::Body);
        let is_matrix = self.mode != Mode::Table;
        // Uma fórmula precisa de mais espaço que uma palavra.
        let row = if is_matrix { text * 1.6 } else { text } + 10.;
        let head = vec2(34., ((text + 10.) * 0.85).round());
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
        // Uma tabela pequena usa a janela inteira.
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
            // O que chegou durante o quadro vai depois do que não foi usado.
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
            // `places` não tem espaço para a linha ou coluna nova: mede de novo.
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

    /// Segue o ponteiro: seleciona, abre uma célula, acrescenta linhas e colunas.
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
                let mut fill = if is_header { p.surface } else { p.bg };
                if let Some(color) = cell.fill.filter(|_| is_table) {
                    let [r, g, b] = COLORS[color].2;
                    let color = egui::Color32::from_rgb(r, g, b);
                    fill = fill.to_opaque().lerp_to_gamma(color, 0.3);
                }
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
                Lines::Rows => {
                    for &y in &places.y {
                        line(y, 1.);
                    }
                }
                Lines::None => {}
            }
        }
        let chosen = self.outline(places);
        cells.rect_stroke(chosen, 1., (2., p.accent), egui::StrokeKind::Middle);

        // O `+` depois da última coluna e da última linha.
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

        // Os cabeçalhos, sobre o que rolou embaixo deles.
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
        let formula = match (self.mode, self.format) {
            (Mode::Matrix(_), _) => Some(text),
            // Só fórmulas de LaTeX podem ser desenhadas aqui.
            (_, crate::format::Format::Typst) => None,
            _ => {
                let inside = text.strip_prefix('$').and_then(|t| t.strip_suffix('$'));
                inside.filter(|inside| !inside.contains('$'))
            }
        };
        let area = rect.shrink2(vec2(6., 3.));
        if let Some(formula) = formula {
            let inside = ui.clip_rect().intersect(cells.clip_rect());
            let is_matrix = self.mode != Mode::Table;
            let size = font.size * if is_matrix { 1.7 } else { 1.2 };
            if inside.contains_rect(area) && paint_formula(ui, math, area, formula, size, false) {
                return;
            }
        }
        let is_header = self.mode == Mode::Table && self.has_header && r == 0;
        let is_bold = is_header || cell.styles[0];
        let format = egui::TextFormat {
            font_id: font.clone(),
            color,
            italics: cell.styles[1],
            underline: Stroke::new(if cell.styles[2] { 1. } else { 0. }, color),
            ..Default::default()
        };
        let mut job = egui::text::LayoutJob::default();
        job.append(&plain(self.format, text), 0., format);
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

    /// O campo de texto sobre a célula aberta.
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
        // Um texto longo ganha espaço para ser lido.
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

    pub(super) fn menu(&mut self, ui: &mut Ui) {
        use widgets::{divider, row};
        /// O que uma entrada faz às linhas (`true`) ou às colunas.
        enum Act {
            Insert(bool, bool),
            Duplicate(bool),
            Shift(bool, bool),
            Remove(bool),
            Sort(bool),
            Transpose,
            None,
        }
        use Act::*;
        let entries = [
            ("Insert row above", Insert(true, false)),
            ("Insert row below", Insert(true, true)),
            ("Duplicate the selected rows", Duplicate(true)),
            ("Move the rows up", Shift(true, false)),
            ("Move the rows down", Shift(true, true)),
            ("Delete the selected rows", Remove(true)),
            ("", None),
            ("Insert column to the left", Insert(false, false)),
            ("Insert column to the right", Insert(false, true)),
            ("Duplicate the selected columns", Duplicate(false)),
            ("Move the columns to the left", Shift(false, false)),
            ("Move the columns to the right", Shift(false, true)),
            ("Delete the selected columns", Remove(false)),
            ("", None),
            ("Sort by this column, A to Z", Sort(false)),
            ("Sort by this column, Z to A", Sort(true)),
            ("Swap rows and columns", Transpose),
        ];
        widgets::popup_width(ui, &entries.each_ref().map(|(name, _)| *name));
        ui.set_min_width(widgets::row_width(ui, tr("Copy"), "Ctrl+C").max(ui.min_size().x));
        let (rows, columns) = self.area();
        let mut done = false;
        for (name, keys) in [("Cut", "Ctrl+X"), ("Copy", "Ctrl+C")] {
            if row(ui, name, keys, Option::None).clicked() {
                ui.ctx().copy_text(self.copy());
                if name == "Cut" {
                    self.clear();
                }
                done = true;
            }
        }
        if row(ui, "Paste", "Ctrl+V", Option::None).clicked() {
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::RequestPaste);
            done = true;
        }
        if row(ui, "Clear", "Del", Option::None).clicked() {
            self.clear();
            done = true;
        }
        divider(ui);
        let (first, last) = ((0, 0), (self.cells.len(), self.columns.len()));
        for (name, act) in entries {
            let is_possible = match act {
                None => {
                    divider(ui);
                    continue;
                }
                Insert(true, _) | Duplicate(true) => last.0 < LIMIT,
                Insert(false, _) | Duplicate(false) => last.1 < LIMIT,
                Shift(true, is_down) => {
                    if is_down {
                        rows.end() + 1 < last.0
                    } else {
                        *rows.start() > first.0
                    }
                }
                Shift(false, is_right) => {
                    if is_right {
                        columns.end() + 1 < last.1
                    } else {
                        *columns.start() > first.1
                    }
                }
                Remove(true) => rows.clone().count() < last.0,
                Remove(false) => columns.clone().count() < last.1,
                Sort(_) | Transpose => true,
            };
            let entry =
                ui.add_enabled_ui(is_possible, |ui| row(ui, name, "", Option::None).clicked());
            if !entry.inner {
                continue;
            }
            self.leave(false);
            self.keep();
            match act {
                Insert(true, is_after) => {
                    self.insert_row(if is_after {
                        rows.end() + 1
                    } else {
                        *rows.start()
                    });
                }
                Insert(false, is_after) => {
                    self.insert_column(if is_after {
                        columns.end() + 1
                    } else {
                        *columns.start()
                    });
                }
                Duplicate(is_row) => self.duplicate(is_row),
                Shift(is_row, is_forward) => self.shift(is_row, is_forward),
                Remove(is_row) => self.remove(is_row),
                Sort(is_reversed) => self.sort(is_reversed),
                Transpose => self.transpose(),
                None => {}
            }
            done = true;
        }
        if done {
            self.wants_focus = true;
            ui.close();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::format::Format;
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
        let mut table = Table::open("", Format::Latex);
        let ctx = egui::Context::default();
        table.press(&Event::Text("ç".into()), &ctx);
        table.press(&Event::Text("ã 🙂".into()), &ctx);
        assert!(table.typing.is_some());
        // O Tab fecha a célula e continua, também no mesmo quadro.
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
        // O Enter volta para onde os Tabs começaram.
        table.selected = [(0, 1); 2];
        press(&mut table, Key::Tab, Modifiers::NONE);
        press(&mut table, Key::F2, Modifiers::NONE);
        press(&mut table, Key::Enter, Modifiers::NONE);
        assert_eq!(table.selected[0], (1, 1));
        // Depois da última célula vem uma linha nova.
        table.selected = [(2, 2); 2];
        press(&mut table, Key::Tab, Modifiers::NONE);
        assert_eq!((table.cells.len(), table.selected[0]), (4, (3, 0)));
    }

    #[test]
    fn bold_goes_in_and_out_of_the_selection() {
        let mut table = Table::open("a\té\nb\t🙂", Format::Latex);
        table.selected = [(0, 0), (1, 1)];
        table.restyle(0);
        assert!(
            table
                .insertion()
                .text
                .contains("\\textbf{b} & \\textbf{🙂}")
        );
        table.restyle(1);
        assert!(table.insertion().text.contains("\\textbf{\\textit{b}}"));
        table.restyle(1);
        table.restyle(0);
        assert_eq!(table.copy(), "a\té\nb\t🙂");
        assert!(table.insertion().text.contains("  b & 🙂"));
    }

    #[test]
    fn the_plus_signs_and_the_menu_keep_the_grid_on_the_screen() {
        let mut table = Table::open("", Format::Latex);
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
