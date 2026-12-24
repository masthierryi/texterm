//! O texto como página: ao lado do código, ou no lugar dele.
//!
//! Ideia central: as duas formas usam o que já desenha o modo Fast. No lugar do
//! código, o editor continua sendo o editor, estreito e sobre a folha. Ao lado,
//! esta é uma segunda vista do mesmo documento, só de leitura: não há cópia do
//! texto nem compilação, e o que se digita aparece no quadro seguinte.
//!
//! Entra: o documento ativo e a linha no alto do editor. Sai: a folha, na mesma
//! altura. Um clique nela leva o cursor à linha.
use super::*;
use crate::{
    config::PageView,
    editor::{folding::Projection, highlight::Viewport},
    preview::{
        renderer::{Card, Preview},
        sheet,
    },
};
use egui::{Rangef, UiBuilder};

/// Cada lado precisa ao menos disto para se ler.
const NARROW: f32 = 300.;

#[derive(Default)]
pub(super) struct Page {
    preview: Preview,
    layout: Viewport,
    /// A linha no alto do editor na última vez em que a folha a seguiu.
    followed: f32,
}

impl Texterm {
    /// Como a página aparece neste documento agora.
    pub(super) fn page_view(&self) -> PageView {
        let is_drawn = self.is_fast() && self.config.fast_render_enabled;
        match is_drawn && self.active().kind == BufferKind::Document {
            true => self.config.page_view,
            false => PageView::Off,
        }
    }

    /// O editor e, se pedida e se couber, a página ao lado.
    pub(super) fn editor_and_page(&mut self, ui: &mut Ui) {
        let area = ui.available_rect_before_wrap();
        if self.page_view() != PageView::Beside || area.width() < 2. * NARROW {
            return self.editor(ui);
        }
        let id = ui.id().with("page_edge");
        let share = self.config.page_share;
        let x = area.left() + (area.width() * share).clamp(NARROW, area.width() - NARROW);
        let (left, right) = area.split_left_right_at_x(x);
        self.editor(&mut ui.new_child(UiBuilder::new().max_rect(left.with_max_x(x - 4.))));
        self.page(&mut ui.new_child(UiBuilder::new().max_rect(right.with_min_x(x + 4.))));
        let edge = Rect::from_center_size(area.center(), vec2(8., area.height()));
        let edge = edge.translate(vec2(x - area.center().x, 0.));
        let handle = ui.interact(edge, id, egui::Sense::drag());
        let handle = handle.on_hover_cursor(CursorIcon::ResizeHorizontal);
        if let Some(pointer) = handle.interact_pointer_pos().filter(|_| handle.dragged()) {
            self.config.page_share = ((pointer.x - area.left()) / area.width()).clamp(0.2, 0.8);
        }
        if handle.drag_stopped() {
            self.persist(self.config.clone(), ui.ctx());
        }
        let palette = crate::theme::palette(&self.config);
        let is_held = handle.hovered() || handle.dragged();
        let color = if is_held {
            palette.accent
        } else {
            palette.border
        };
        ui.painter().vline(x, area.y_range(), (1., color));
        ui.advance_cursor_after_rect(area);
    }

    fn page(&mut self, ui: &mut Ui) {
        let palette = crate::theme::palette(&self.config);
        // Quem lê uma folha não precisa de colunas: o texto usa a letra da interface, e só
        // o código fica com a do editor.
        let font = FontId::new(self.config.editor_font_size + 1., self.ui_font.clone());
        let mono = FontId::new(self.config.editor_font_size, self.font.clone());
        let buffer = &mut self.buffers[self.active];
        let mut view = Projection::new(buffer);
        let mut style = editor_view::preview_style(
            &self.config,
            &self.project,
            &self.strings,
            buffer.path.as_deref(),
            &font,
        );
        style.mono = mono;
        let Page {
            preview,
            layout,
            followed,
        } = &mut self.page;
        let root = self.project.project_root.as_deref();
        preview.only_read();
        let cards = preview.project_cards(buffer, &mut view, root, self.project.revision);
        let area = ui.available_rect_before_wrap();
        let width = column(ui, &self.config, &font, area.width() - 16.);
        layout.comment_opacity = Some(self.config.fast_comment_opacity);
        layout.is_tight = true;
        layout.prepare(ui, buffer, &view, width, &font, palette);
        // A folha anda com o editor, e fica onde a pessoa a deixou enquanto ele
        // não anda.
        let code = &self.layout_cache;
        let mut scroll = egui::ScrollArea::vertical()
            .id_salt("page")
            .auto_shrink(false);
        if (code.scroll - *followed).abs() > 0.5 {
            *followed = code.scroll;
            let row = code.at(code.scroll);
            let part = (code.scroll - code.top(row)) / (code.top(row + 1) - code.top(row)).max(1.);
            let line = view.display_line(Projection::new(buffer).source_line(row));
            let height = layout.top(line + 1) - layout.top(line);
            scroll = scroll.vertical_scroll_offset(layout.top(line) + part * height);
        }
        let mut clicked = None;
        scroll.show_viewport(ui, |ui, viewport| {
            let origin = ui.max_rect().min + vec2(0., sheet::MARGIN);
            let left = ((area.width() - width) * 0.5).max(sheet::MARGIN * 0.5);
            let range = layout.range(viewport);
            let (first, end) = (view.source_line(range.start), view.source_line(range.end));
            let from = cards.partition_point(|c| c.end < first);
            let to = cards.partition_point(|c| c.start < end);
            let mut cards = cards[from..to].to_vec();
            preview.measure(ui, &mut cards, &style, width, layout.base_height());
            let covered: Vec<_> = cards.iter().map(Card::covered_lines).collect();
            let galley = layout.layout(ui, buffer, &view, range.clone(), &font, &covered);
            ui.set_height(layout.height() + 2. * sheet::MARGIN);
            let origin = pos2(area.left() + left, origin.y);
            let text = Rect::from_min_size(origin, vec2(width, layout.height()));
            let breaks = breaks(&cards, &view, layout, origin.y);
            let clip = ui.clip_rect();
            ui.painter()
                .add(sheet::shapes(text, &breaks, clip, &self.config));
            let start = pos2(origin.x, origin.y + layout.top(range.start));
            ui.painter().galley(start, galley, palette.fg);
            for card in &cards {
                let top = origin.y + layout.top(view.display_line(card.start));
                let bottom = origin.y + layout.top(view.display_line(card.end) + 1);
                let size = vec2(width.max(card.width()), bottom - top);
                card.paint(
                    ui,
                    Rect::from_min_size(pos2(origin.x, top), size),
                    &self.config,
                );
            }
            let answer = ui.interact(clip, ui.id().with("lines"), egui::Sense::click());
            clicked = answer
                .interact_pointer_pos()
                .filter(|_| answer.clicked())
                .map(|pointer| view.source_line(layout.at(pointer.y - origin.y)));
        });
        if let Some(line) = clicked {
            let line = line.min(buffer.rope().len_lines() - 1);
            buffer.move_to(buffer.rope().line_to_char(line), false);
            self.focus_editor = true;
            self.reveal_cursor = true;
        }
    }
}

/// A largura do texto na folha: a escolhida, se couber.
pub(super) fn column(ui: &Ui, c: &Config, font: &FontId, available: f32) -> f32 {
    let cell = ui.fonts_mut(|fonts| fonts.glyph_width(font, '0'));
    (c.page_columns as f32 * cell)
        .min(available - 2. * sheet::MARGIN)
        .max(1.)
        .floor()
}

/// Onde as linhas de quebra visíveis ficaram depois de medidas.
pub(super) fn breaks(
    cards: &[Card],
    view: &Projection,
    layout: &Viewport,
    top: f32,
) -> Vec<Rangef> {
    let ends = cards.iter().filter(|card| card.ends_page());
    ends.map(|card| {
        let line = view.display_line(card.start);
        Rangef::new(top + layout.top(line), top + layout.top(line + 1))
    })
    .collect()
}
