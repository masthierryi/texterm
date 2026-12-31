//! The text editor: lines, cursor, selection, folds and the cards of Fast Mode.
//!
//! The idea: only the visible lines become a drawing. `Viewport` keeps the height of all
//! and measures the ones that appear; the cards of Fast Mode take the lines of the
//! stretch they draw. In: the active document and the pointer. Out: the drawing, and the
//! changes of cursor and text made in it.
use super::*;
use crate::i18n::tr;
use crate::{
    config::PageView,
    editor::folding::Projection,
    preview::{renderer::Style, sheet},
    theme::Palette,
};

/// For how long the cursor blinks after the last key, as in GTK.
const BLINK_SECONDS: f64 = 10.;

struct Caret {
    rect: Rect,
    color: egui::Color32,
    /// A block hides the letter under it, which has to be drawn again.
    covers_glyph: bool,
}

impl Texterm {
    pub(super) fn editor(&mut self, ui: &mut Ui) {
        let interactive = !self.collaboration.merging() && !self.modal_open();
        let fast = self.is_fast();
        let page_view = self.page_view();
        let is_page = page_view == PageView::Single;
        let id = self.editor_id();
        let mut sync_click = None;
        let mut menu_action = None;
        let mut drop = None;
        let mut config = self.find.as_ref().map(|_| self.config.clone());
        let is_closed = self
            .find
            .as_mut()
            .zip(config.as_mut())
            .is_some_and(|(find, config)| {
                let buffer = &mut self.buffers[self.active];
                find.show(ui, buffer, &self.strings, &mut self.reveal_cursor, config)
            });
        if let Some(config) = config.filter(|config| *config != self.config) {
            self.persist(config, ui.ctx());
        }
        if is_closed {
            self.close_find();
            self.focus_editor = true;
        }
        let buffer = &mut self.buffers[self.active];
        let kind = buffer.kind;
        if kind != BufferKind::Document {
            let help = match kind {
                BufferKind::Recipes => &self.strings.recipes_help,
                BufferKind::Themes => &self.strings.themes_help,
                BufferKind::Keybinds => &self.strings.keys_help,
                BufferKind::Dictionary => {
                    tr("One line for each language. Every word is accepted in all of them.")
                }
                _ => self.strings.snippets_help.as_str(),
            };
            self.help_banner_expanded =
                ui::widgets::info_badge(ui, &self.config, &self.strings.help_button, help);
            if self.help_banner_expanded {
                ui.label(RichText::new(help).small());
            }
        }
        self.editor_rect = ui.available_rect_before_wrap();
        let palette = crate::theme::palette(&self.config);
        let foreground = crate::theme::palette(&self.config).fg;
        let font = FontId::new(self.config.editor_font_size, self.font.clone());
        let mut view = Projection::new(buffer);
        let show_numbers = self.config.line_numbers && !is_page;
        let gutter = if show_numbers {
            ui.painter()
                .layout_no_wrap(
                    "0".repeat(buffer.rope().len_lines().to_string().len().max(3)),
                    font.clone(),
                    foreground,
                )
                .size()
                .x
                .max(self.config.line_number_min_width)
        } else {
            0.
        };
        let number_width = if show_numbers { gutter + 6. } else { 0. };
        // Keeps the column of the text in place when the first fold appears.
        let review_width = if buffer.shared_id().is_some() {
            17.
        } else {
            0.
        };
        let gutter = number_width
            + review_width
            + if kind == BufferKind::Document {
                13.
            } else {
                0.
            };
        // The scroll bars that appear with the pointer cover the content. Reserves their
        // whole width and a space for the stroke at the right.
        let bar = if matches!(self.config.scrollbar_mode.as_str(), "always" | "hover") {
            self.config.scrollbar_width + 8.
        } else {
            0.
        };
        let pixel = 1. / ui.ctx().pixels_per_point();
        let content = self.editor_rect.intersect(ui.clip_rect());
        let width = ((content.width() - gutter - bar - 10. - pixel) / pixel)
            .floor()
            .max(1.)
            * pixel;
        // On the page the text stays in the middle, with the chosen measure. The controls
        // of the margin go with it.
        let (number_width, gutter, width) = if is_page {
            let whole = content.width() - bar;
            let width = page_view::column(ui, &self.config, &font, whole);
            let start = gutter.max(((whole - width) * 0.5).floor());
            (start - gutter - 3., start, width)
        } else {
            (number_width, gutter, width)
        };
        let style = preview_style(
            &self.config,
            &self.project,
            &self.strings,
            buffer.path.as_deref(),
            &font,
            page_view,
        );
        let cards = if self.config.has(Module::Fast)
            && self.config.inline_preview
            && self.config.fast_render_enabled
            && page_view != PageView::Beside
        {
            self.fast_preview.get_or_insert_default().project_cards(
                buffer,
                &mut view,
                self.project.project_root.as_deref(),
                self.project.revision,
            )
        } else {
            Default::default()
        };
        let wrap = self.config.word_wrap || is_page;
        let cache = &mut self.layout_cache;
        cache.comment_opacity = Some(self.config.fast_comment_opacity);
        cache.is_tight = is_page;
        let mut offset = cache.prepare(
            ui,
            buffer,
            &view,
            if wrap { width } else { f32::INFINITY },
            &font,
            palette,
        );
        let restore = std::mem::take(&mut buffer.restore_scroll);
        let reveal_cursor = std::mem::take(&mut self.reveal_cursor);
        if restore {
            cache.scroll = buffer.scroll[1];
            offset = Some(cache.scroll);
        }
        // The scrolling belongs to ScrollArea. The repeated keys are applied once, after
        // prepare gives back the anchor of the height map and before the visible lines
        // are chosen.
        let rows = std::mem::take(&mut self.scroll_rows);
        if rows != 0 {
            let scrolled = scroll_editor_viewport(
                offset.unwrap_or(cache.scroll),
                rows as f32 * cache.base_height(),
                cache.height(),
                content.height(),
            );
            offset = Some(scrolled);
            // One page down moves the text and the cursor by the same amount.
            cache.scroll = scrolled;
        }
        let now = ui.input(|i| i.time);
        if reveal_cursor {
            self.caret_steady_until = now + 0.55;
        }
        let hover_scroll = self.config.scrollbar_mode == "hover";
        if hover_scroll {
            ui::widgets::hover_scrollbar(ui, self.config.scrollbar_width);
        } else {
            ui.spacing_mut().scroll.floating = false;
            ui.spacing_mut().scroll.bar_width = self.config.scrollbar_width;
        }
        if reveal_cursor {
            let line = view.display_line(buffer.line());
            offset = offset_to_reveal(cache, line, content.height(), pixel).or(offset);
        }
        let mut scroll_area = egui::ScrollArea::new([!wrap, true])
            .id_salt(id)
            .animated(false)
            .wheel_scroll_multiplier(vec2(1., 1.75))
            .scroll_bar_visibility(if self.config.scrollbar_mode == "always" {
                egui::scroll_area::ScrollBarVisibility::AlwaysVisible
            } else if hover_scroll {
                egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded
            } else {
                egui::scroll_area::ScrollBarVisibility::AlwaysHidden
            })
            .auto_shrink([false, false]);
        if reveal_cursor && self.sync_highlight.is_some() {
            let line = view.display_line(buffer.line());
            offset = Some(
                ((cache.top(line) + cache.top(line + 1) - self.editor_rect.height()) * 0.5).max(0.),
            );
        }
        if restore {
            scroll_area = scroll_area.horizontal_scroll_offset(buffer.scroll[0]);
        }
        if let Some(y) = offset {
            scroll_area = scroll_area.vertical_scroll_offset(
                y.min((cache.height() - self.editor_rect.height()).max(0.)),
            );
        }
        let scroll_result = scroll_area.show_viewport(ui, |ui, viewport| {
            let origin = ui.max_rect().min;
            let layer = ui.layer_id();
            let first_shape = ui.ctx().graphics_mut(|g| g.entry(layer).next_idx());
            let mut ghost = None;
            let clip = ui
                .clip_rect()
                .intersect(viewport.translate(origin.to_vec2()))
                .intersect(content);
            // The content may be wider than the panel. The blocks with a limit are
            // measured by the visible column, even without line wrapping.
            let width = width.min(
                ((clip.right() - origin.x - gutter - 10. - pixel) / pixel)
                    .floor()
                    .max(1.)
                    * pixel,
            );
            let range = cache.range(viewport);
            let first = view.source_line(range.start);
            let end = view.source_line(range.end);
            let from = cards.partition_point(|c| c.end < first);
            let to = cards.partition_point(|c| c.start < end);
            let mut visible_cards = cards[from..to].to_vec();
            if !visible_cards.is_empty()
                && let Some(preview) = &mut self.fast_preview
            {
                preview.measure(ui, &mut visible_cards, &style, width, cache.base_height());
            }
            let anchor = cache.at(viewport.top());
            let anchor_top = cache.top(anchor);
            let covered: Vec<_> = visible_cards
                .iter()
                .map(crate::preview::renderer::Card::covered_lines)
                .collect();
            let galley = cache.layout(ui, buffer, &view, range.clone(), &font, &covered);
            // Corrects the lines just measured above the window without moving the
            // visible anchor.
            let correction = cache.top(anchor) - anchor_top;
            if correction.abs() > 0.01 {
                ui.scroll_with_delta_animation(
                    vec2(0., -correction),
                    egui::style::ScrollAnimation::none(),
                );
            }
            let mut text = std::borrow::Cow::Borrowed(galley.text());
            view.window(buffer.rope().line_to_char(first), text.chars().count());
            let mut row_cursor = self
                .rows
                .as_ref()
                .map(|r| r.cursor_for(buffer))
                .unwrap_or_default();
            let primary = row_cursor.visible(&view, buffer.cursor);
            let visual = self.config.editor_mode == "vim" && self.vim.mode == VimMode::Visual;
            let selection = CCursorRange {
                primary,
                secondary: buffer
                    .selection
                    .filter(|_| !visual)
                    .map_or(primary, |at| CCursor::new(view.visible(at))),
                h_pos: None,
            };
            let mut state = egui::TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
            state.cursor.set_char_range(Some(selection));
            egui::TextEdit::store_state(ui.ctx(), id, state);
            let mut layouter = |_: &Ui, _: &dyn egui::TextBuffer, _: f32| galley.clone();
            ui.set_height(cache.height());
            if !wrap {
                ui.set_min_width(gutter + cache.extent + self.config.cursor_width.max(pixel) + 4.);
            }
            let mut rect = ui.max_rect();
            rect.min.y = origin.y + cache.top(range.start) - correction;
            rect.max.y = rect.min.y + galley.size().y;
            ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
                ui.set_clip_rect(clip);
                let left = ui.cursor().left();
                if is_page {
                    let top = origin.y - correction;
                    let at = pos2(left + gutter, top);
                    let text = Rect::from_min_size(at, vec2(width, cache.height()));
                    let breaks = page_view::breaks(&visible_cards, &view, cache, top);
                    ui.painter()
                        .add(sheet::shapes(text, &breaks, clip, &self.config));
                }
                let line_shape = ui.painter().add(egui::Shape::Noop);
                let guide = self
                    .config
                    .show_column_guide
                    .then(|| ui.painter().add(egui::Shape::Noop));
                let output = ui
                    .horizontal_top(|ui| {
                        ui.visuals_mut().text_cursor.stroke = egui::Stroke::NONE;
                        ui.visuals_mut().text_cursor.blink = false;
                        ui.add_space(gutter);
                        let width = ui.available_width();
                        egui::TextEdit::multiline(&mut text)
                            .id(id)
                            .font(font.clone())
                            .frame(UiFrame::new())
                            .interactive(interactive)
                            .event_filter(egui::EventFilter {
                                tab: true,
                                horizontal_arrows: true,
                                vertical_arrows: true,
                                escape: true,
                            })
                            .margin(Margin::ZERO)
                            .desired_width(width)
                            .desired_rows(1)
                            .layouter(&mut layouter)
                            .show(ui)
                    })
                    .inner;
                if let Some(guide) = guide {
                    let cell = ui.fonts_mut(|fonts| fonts.glyph_width(&font, '0'));
                    let x = output.galley_pos.x + self.config.column_guide_position as f32 * cell;
                    ui.painter().set(
                        guide,
                        egui::Shape::line_segment(
                            [pos2(x, clip.top()), pos2(x, clip.bottom())],
                            (self.config.column_guide_width, palette.border),
                        ),
                    );
                }
                let mut blank = clip;
                blank.min.y = blank
                    .top()
                    .max(output.galley_pos.y + output.galley.size().y);
                let (pressed, down, released, pointer, moving) = ui.input(|i| {
                    (
                        i.pointer.primary_pressed(),
                        i.pointer.primary_down(),
                        i.pointer.primary_released(),
                        i.pointer.interact_pos(),
                        i.pointer.is_decidedly_dragging(),
                    )
                });
                if pressed || !interactive || !(down || released) {
                    self.selection_drag = None;
                    self.drag_unit = None;
                }
                let index_at = |pos: Pos2, buffer: &DocumentBuffer| {
                    let cursor = output.galley.cursor_from_pos(pos - output.galley_pos);
                    (
                        view.source(usize::from(cursor.index)).min(buffer.len()),
                        cursor,
                    )
                };
                let unit_at = |buffer: &DocumentBuffer, at: usize, is_line: bool| {
                    if is_line {
                        buffer.line_range(buffer.rope().char_to_line(at))
                    } else {
                        keymap::word_around(buffer, at)
                    }
                };
                if pressed && let Some(pos) = pointer {
                    let (time, place, count) = self.clicks;
                    let is_again = now - time < 0.4 && place.distance(pos) < 6.;
                    self.clicks = (now, pos, if is_again { count % 3 + 1 } else { 1 });
                }
                let canvas_top = output.galley_pos.y - cache.top(range.start);
                let card_at = |point: Pos2| {
                    let line = view.source_line(cache.at(point.y - canvas_top));
                    let card = visible_cards
                        .get(visible_cards.partition_point(|c| c.end < line))
                        .filter(|c| c.start <= line)?;
                    let top = cache.top(view.display_line(card.start));
                    let height = cache.top(view.display_line(card.end) + 1) - top;
                    Some((
                        card,
                        point - pos2(output.galley_pos.x, canvas_top + top),
                        height,
                    ))
                };
                let origin = ui.input(|i| i.pointer.press_origin());
                let multi = interactive
                    && self.config.editor_mode != "vim"
                    && ui.input(|i| i.modifiers.alt)
                    && origin
                        .or(pointer)
                        .is_some_and(|p| clip.contains(p) && p.x >= output.galley_pos.x);
                if pressed && interactive && !multi && output.response.is_pointer_button_down_on() {
                    buffer.secondary.clear();
                }
                if multi
                    && (down || released)
                    && let Some(pos) = pointer
                {
                    let at = index_at(pos, buffer).0;
                    if ui.input(|i| i.modifiers.shift)
                        && let Some(origin) = origin
                    {
                        buffer.select_columns(index_at(origin, buffer).0, at);
                    } else if pressed {
                        buffer.toggle_caret(at);
                    }
                    output.response.request_focus();
                    self.selection_drag = None;
                    ui.ctx().request_repaint();
                }
                if let Some((owner, anchor, captured)) = self.selection_drag
                    && owner == id
                    && (captured || moving)
                    && let Some(pos) = pointer
                    && clip.is_positive()
                {
                    self.selection_drag = Some((id, anchor, true));
                    let (point, speed) = crate::editor::buffer::drag_target(clip, pos);
                    let cursor = output.galley.cursor_from_pos(point - output.galley_pos);
                    let position = card_at(point)
                        .and_then(|(card, local, height)| card.accent_target(buffer, local, height))
                        .unwrap_or_else(|| view.source(usize::from(cursor.index)));
                    if let Some((unit, is_line)) = &self.drag_unit {
                        // After a double or triple click, by whole words or lines.
                        let other = unit_at(buffer, position, *is_line);
                        if position < unit.start {
                            buffer.move_to(unit.end, false);
                            buffer.move_to(other.start, true);
                        } else {
                            buffer.move_to(unit.start, false);
                            buffer.move_to(other.end.max(unit.end), true);
                        }
                    } else {
                        buffer.drag_to(anchor, position);
                        row_cursor = rows::Cursor::hit(buffer.cursor, cursor);
                    }
                    if speed != 0. && down {
                        ui.scroll_with_delta_animation(
                            vec2(
                                0.,
                                speed * ui.input(|i| (i.stable_dt * 60.).clamp(0.25, 2.)),
                            ),
                            egui::style::ScrollAnimation::none(),
                        );
                        ui.ctx().request_repaint();
                    }
                } else if interactive
                    && end == buffer.rope().len_lines()
                    && blank.is_positive()
                    && ui
                        .interact(blank, id.with("after_text"), egui::Sense::click_and_drag())
                        .is_pointer_button_down_on()
                    && pressed
                {
                    // Below the text counts as its end, also to select from there.
                    buffer.move_to(buffer.len(), ui.input(|i| i.modifiers.shift));
                    let anchor = buffer.selection.unwrap_or(buffer.cursor);
                    self.selection_drag = Some((id, anchor, false));
                    output.response.request_focus();
                    self.reveal_cursor = true;
                    ui.ctx().request_repaint();
                } else if !multi
                    && (output.response.dragged()
                        || output.response.is_pointer_button_down_on()
                        || (output.response.clicked()
                            && (!view.preview || ui.input(|i| i.pointer.primary_pressed()))))
                    && (down || released)
                    && self.drag_unit.is_none()
                    && let Some(range) = output.state.cursor.char_range()
                {
                    buffer.cursor = view
                        .source(usize::from(range.primary.index))
                        .min(buffer.len());
                    buffer.cursor = buffer.cursor.min(buffer.line_end(buffer.line()));
                    row_cursor = rows::Cursor::hit(buffer.cursor, range.primary);
                    buffer.selection = (!range.is_empty()).then_some(
                        buffer
                            .selection
                            .filter(|i| !view.contains(*i) && output.response.dragged())
                            .unwrap_or_else(|| {
                                view.source(usize::from(range.secondary.index))
                                    .min(buffer.len())
                            }),
                    );
                }
                if !multi && pressed && interactive && output.response.is_pointer_button_down_on() {
                    self.selection_drag =
                        Some((id, buffer.selection.unwrap_or(buffer.cursor), false));
                    output.response.request_focus();
                    if self.clicks.2 > 1
                        && let Some(pos) = pointer.filter(|pos| card_at(*pos).is_none())
                    {
                        let is_line = self.clicks.2 == 3;
                        let (at, _) = index_at(pos, buffer);
                        let unit = unit_at(buffer, at, is_line);
                        buffer.move_to(unit.start, false);
                        buffer.move_to(unit.end, true);
                        self.drag_unit = Some((unit, is_line));
                    }
                }
                if interactive
                    && ui.input(|i| i.pointer.button_pressed(PointerButton::Secondary))
                    && let Some(pos) = pointer
                    && output.response.contains_pointer()
                {
                    // The menu is about the selection when opened over it.
                    let (at, cursor) = index_at(pos, buffer);
                    let chosen = buffer.selected();
                    if chosen.is_empty() || !(chosen.start..=chosen.end).contains(&at) {
                        buffer.move_to(at, false);
                        row_cursor = rows::Cursor::hit(buffer.cursor, cursor);
                    }
                    output.response.request_focus();
                }
                if show_numbers && interactive {
                    // A line number takes its line, and dragging takes more.
                    let edge = pos2(left + number_width, clip.bottom());
                    let strip = Rect::from_min_max(pos2(left, clip.top()), edge);
                    let numbers =
                        ui.interact(strip, id.with("numbers"), egui::Sense::click_and_drag());
                    if pressed
                        && numbers.is_pointer_button_down_on()
                        && let Some(pos) = pointer
                    {
                        let (at, _) = index_at(pos2(output.galley_pos.x, pos.y), buffer);
                        let line = unit_at(buffer, at, true);
                        if !ui.input(|i| i.modifiers.shift) {
                            buffer.move_to(line.start, false);
                        }
                        buffer.move_to(line.end, true);
                        let anchor = buffer.selection.unwrap_or(line.start);
                        self.selection_drag = Some((id, anchor, false));
                        self.drag_unit = Some((line, true));
                        output.response.request_focus();
                    }
                }
                if released {
                    self.selection_drag = None;
                }
                if interactive
                    && kind == BufferKind::Document
                    && !fast
                    && (output.response.double_clicked()
                        || output.response.clicked() && ui.input(|i| i.modifiers.ctrl))
                    && let Some(pos) = output.response.interact_pointer_pos()
                {
                    let cursor = output.galley.cursor_from_pos(pos - output.galley_pos);
                    let index = card_at(pos)
                        .and_then(|(card, local, height)| card.accent_target(buffer, local, height))
                        .unwrap_or_else(|| view.source(usize::from(cursor.index)))
                        .min(buffer.len());
                    if let Some(path) = buffer.path.clone() {
                        sync_click = Some((path, index));
                    }
                }
                if let Some((span, time)) = &self.sync_highlight {
                    let glow = ui::widgets::jump_glow(ui.ctx(), now - *time)
                        .filter(|_| span.end <= buffer.len());
                    if let Some(glow) = glow
                        && view.contains(span.start)
                    {
                        let [r, g, b, a] = self.config.synctex_color;
                        let fill =
                            egui::Color32::from_rgba_unmultiplied(r, g, b, a).gamma_multiply(glow);
                        let start = view.visible(span.start);
                        if span.is_empty() {
                            let caret = output.galley.pos_from_cursor(CCursor::new(start));
                            ui.painter().rect_filled(
                                caret.translate(output.galley_pos.to_vec2()).expand(1.),
                                2.,
                                fill,
                            );
                        } else {
                            paint_editor_span(
                                ui.painter(),
                                &output,
                                start..view.visible(span.end),
                                2,
                                fill,
                            );
                        }
                    }
                    if glow.is_none() {
                        self.sync_highlight = None;
                    }
                }
                for card in &visible_cards {
                    let top = canvas_top + cache.top(view.display_line(card.start));
                    let bottom = canvas_top + cache.top(view.display_line(card.end) + 1);
                    let rect = Rect::from_min_size(
                        pos2(output.galley_pos.x, top),
                        vec2(
                            if card.bounded() {
                                width
                            } else {
                                width.max(card.width())
                            },
                            bottom - top,
                        ),
                    );
                    card.paint(ui, rect, &self.config);
                }
                if interactive
                    && let Some(pointer) = ui.input(|i| i.pointer.interact_pos())
                    && ui.rect_contains_pointer(clip)
                    && pointer.x >= output.galley_pos.x
                    && pointer.y >= canvas_top
                    && pointer.y < canvas_top + cache.height()
                    && pressed
                    && let Some((card, local, height)) = card_at(pointer)
                {
                    let jump = card.source_target(local.y, height);
                    let target = jump.unwrap_or(card.start);
                    let cell = ui
                        .painter()
                        .layout_no_wrap("0".into(), font.clone(), palette.fg)
                        .size()
                        .x
                        .max(1.);
                    let column = ((pointer.x - output.galley_pos.x) / cell).floor() as usize;
                    let column = if jump.is_some() { 0 } else { column };
                    let target = target.min(buffer.rope().len_lines() - 1);
                    let position = card
                        .accent_target(buffer, local, height)
                        .unwrap_or_else(|| {
                            (buffer.rope().line_to_char(target) + column)
                                .min(buffer.line_end(target))
                        });
                    if !fast
                        && ui.input(|i| i.modifiers.ctrl)
                        && let Some(path) = buffer.path.clone()
                    {
                        sync_click = Some((path, position));
                    }
                    buffer.move_to(position, ui.input(|i| i.modifiers.shift));
                    self.selection_drag =
                        Some((id, buffer.selection.unwrap_or(buffer.cursor), false));
                    self.focus_editor = true;
                    self.reveal_cursor = true;
                    ui.ctx().request_repaint();
                }
                if interactive && self.config.editor_mode == "vim" {
                    let dragging = output.response.dragged_by(egui::PointerButton::Primary)
                        || output
                            .response
                            .drag_stopped_by(egui::PointerButton::Primary);
                    let click = ui.input(|i| {
                        i.pointer.primary_pressed()
                            && !i.modifiers.shift
                            && i.pointer
                                .interact_pos()
                                .is_some_and(|p| clip.contains(p) && p.x >= output.galley_pos.x)
                    }) && ui.rect_contains_pointer(clip);
                    if dragging || click {
                        let dragging = dragging || self.drag_unit.is_some();
                        self.vim.pointer_selection(buffer, dragging);
                        self.tabstops = None;
                    }
                }
                let cursor = row_cursor.visible(&view, buffer.cursor);
                let caret = output
                    .galley
                    .pos_from_cursor(cursor)
                    .translate(output.galley_pos.to_vec2());
                let mut row = ui.clip_rect();
                let mut caret_paint = None;
                row.min.y = caret.top();
                row.max.y = caret.bottom();
                if is_page {
                    let at = output.galley_pos.x;
                    row.min.x = row.min.x.max(at - sheet::MARGIN + 1.);
                    row.max.x = row.max.x.min(at + width + sheet::MARGIN - 1.);
                }
                if view.contains(buffer.cursor) {
                    ui.painter()
                        .set(line_shape, egui::Shape::rect_filled(row, 0., palette.line));
                    // Uses the same owner of the focus as handle_input.
                    // Response::has_focus also demands the active window, which may
                    // arrive after the focus of egui.
                    if interactive && ui.memory(|m| m.has_focus(id)) && !view.hidden(buffer.cursor)
                    {
                        if self.config.has(Module::Snippets)
                            && self.completion.is_none()
                            && self.snippets.tab_at(buffer)
                        {
                            super::snippet_hint::paint(ui, caret, palette, &self.strings.tab_key);
                        }
                        if output.response.gained_focus() || pressed || output.response.dragged() {
                            self.caret_steady_until = now + 0.55;
                        }
                        if buffer.selected().is_empty()
                            && let Some(copilot) = &self.copilot
                        {
                            ghost = copilot.ghost(buffer).map(|text| {
                                let end = view.visible(buffer.line_end(buffer.line()));
                                let end = output.galley.pos_from_cursor(CCursor::new(end));
                                let end = end.translate(output.galley_pos.to_vec2());
                                // A line that wraps stays under the cursor.
                                let is_same_row = (end.top() - caret.top()).abs() < 1.;
                                let page = ghost::Page {
                                    first: first_shape,
                                    clip,
                                    left: output.galley_pos.x,
                                    width: wrap.then_some(width),
                                    caret,
                                    row_end: if is_same_row {
                                        end.left()
                                    } else {
                                        f32::INFINITY
                                    },
                                    font: &font,
                                    palette,
                                };
                                (page, text.to_owned())
                            });
                        }
                        // Who stopped writing does not look for the cursor: after ten
                        // seconds it stays lit, and the idle program draws nothing.
                        let still = (now - self.caret_steady_until).max(0.);
                        let phase = still % 1.;
                        let blink = self.config.cursor_blink
                            && still < BLINK_SECONDS
                            && ui.input(|i| i.focused);
                        if blink {
                            let delay = (self.caret_steady_until - now).max(0.)
                                + if phase < 0.5 { 0.5 - phase } else { 1. - phase };
                            ui.ctx()
                                .request_repaint_after(std::time::Duration::from_secs_f64(delay));
                        }
                        if !blink || phase < 0.5 {
                            let mode = if self.config.editor_mode == "vim" {
                                self.vim.mode
                            } else if self.standard.overwrite {
                                VimMode::Replace
                            } else {
                                VimMode::Insert
                            };
                            caret_paint = Some(caret_shape(
                                ui,
                                &output,
                                cursor,
                                mode,
                                &font,
                                palette,
                                &self.config,
                            ));
                        }
                    }
                }
                self.rows = wrap.then(|| rows::Rows {
                    text: buffer.rope().clone(),
                    galley: output.galley.clone(),
                    view: view.clone(),
                    cursor: row_cursor,
                });
                let place = |at| (view.contains(at) && !view.hidden(at)).then(|| view.visible(at));
                let found = &self.spelling.found;
                let words = found.words.iter();
                spelling::paint_wrong(ui.painter(), &output, words, place, palette.error);
                let mistakes = found.mistakes.iter().map(|mistake| &mistake.chars);
                spelling::paint_wrong(ui.painter(), &output, mistakes, place, palette.hot);
                let has_pdf = self.config.has(Module::Pdf);
                let place = |pointer: Pos2| {
                    let local = pointer - output.galley_pos;
                    let cursor = output.galley.cursor_from_pos(local);
                    view.source(usize::from(cursor.index)).min(buffer.len())
                };
                let dropped = output.response.dnd_release_payload::<PathBuf>();
                let outside: Vec<PathBuf> = ui.input(|i| {
                    let files = i.raw.dropped_files.iter();
                    files.map(|file| file.path().to_owned()).collect()
                });
                let pointer = ui
                    .input(|i| i.pointer.latest_pos())
                    .filter(|p| clip.contains(*p));
                let files = dropped.map_or(outside, |path| self.tree.picked(&path));
                if interactive && !files.is_empty() {
                    drop = Some((files, pointer.map_or(buffer.cursor, place)));
                } else if output.response.dnd_hover_payload::<PathBuf>().is_some()
                    && let Some(pointer) = pointer
                {
                    let cursor = output.galley.cursor_from_pos(pointer - output.galley_pos);
                    let mark = output.galley.pos_from_cursor(cursor);
                    let mark = mark.translate(output.galley_pos.to_vec2());
                    ui.painter()
                        .vline(mark.left(), mark.y_range(), (2., palette.accent));
                }
                if interactive {
                    let chosen = spelling::editor_menu(
                        &output.response,
                        &mut self.spelling,
                        buffer,
                        &self.strings,
                        has_pdf,
                        place,
                    );
                    if chosen.is_some() {
                        menu_action = chosen;
                    }
                }
                self.analyzer
                    .paint(ui, &output, buffer.cursor, &view, palette);
                if ui::styles::active(&self.config)
                    .skin()
                    .look()
                    .place
                    .are_problems_underlined
                {
                    ui::problems_panel::paint(
                        ui,
                        &output,
                        &view,
                        buffer,
                        &self.issues,
                        &self.strings,
                        palette,
                    );
                }
                if let Some(menu) = &self.completion
                    && view.contains(buffer.cursor)
                    && interactive
                    && (ui.memory(|m| m.has_focus(id))
                        || ui.input(|i| i.pointer.latest_pos()).is_some_and(|pos| {
                            ui.ctx().layer_id_at(pos)
                                == Some(crate::editor::autocomplete::Completion::layer())
                        }))
                    && let Some(index) =
                        menu.show(ui.ctx(), caret.left_bottom(), palette, |ui, area, sign| {
                            Self::draw_sign(&mut self.tools.math, ui, area, sign)
                        })
                {
                    menu.accept(buffer, self.config.indent_width, index, &mut self.tabstops);
                    self.completion = crate::editor::autocomplete::Completion::environment(buffer);
                    self.focus_editor = true;
                    self.reveal_cursor = true;
                    ui.ctx().request_repaint();
                }
                if self.find.is_some()
                    && (view.contains(buffer.cursor)
                        || buffer.selection.is_some_and(|i| view.contains(i)))
                    && !output.response.has_focus()
                    && !buffer.selected().is_empty()
                {
                    let range = buffer.selected();
                    paint_editor_span(
                        ui.painter(),
                        &output,
                        view.visible(range.start)..view.visible(range.end),
                        1,
                        palette.accent.gamma_multiply(0.35),
                    );
                }
                if let Some(find) = &self.find {
                    let window = view.source_line(range.start)..end;
                    let window = buffer.rope().line_to_char(window.start)
                        ..buffer
                            .rope()
                            .line_to_char(window.end.min(buffer.rope().len_lines()));
                    for place in find.matches_in(window) {
                        if !view.hidden(place.start) && *place != buffer.selected() {
                            let shown = view.visible(place.start)..view.visible(place.end);
                            let fill = palette.warning.gamma_multiply(0.28);
                            paint_editor_span(ui.painter(), &output, shown, 1, fill);
                        }
                    }
                }
                let painter = ui.painter().with_clip_rect(clip);
                let fill = palette.accent.gamma_multiply(0.35);
                let paint_span = |span: std::ops::Range<usize>| {
                    let shown = view.visible(span.start)..view.visible(span.end);
                    if !shown.is_empty() {
                        paint_editor_span(&painter, &output, shown, 1, fill);
                    }
                };
                if self.config.editor_mode != "vim" {
                    for span in &buffer.secondary {
                        paint_span(span.clone());
                        if view.contains(span.end) && !view.hidden(span.end) {
                            let at = CCursor::new(view.visible(span.end));
                            let pos = output
                                .galley
                                .pos_from_cursor(at)
                                .translate(output.galley_pos.to_vec2());
                            painter.vline(
                                pos.left(),
                                pos.y_range(),
                                egui::Stroke::new(pixel, palette.cursor),
                            );
                        }
                    }
                } else if self.vim.mode == VimMode::Visual {
                    self.vim
                        .visual_ranges(buffer)
                        .into_iter()
                        .for_each(paint_span);
                }
                for peer in self.collaboration.cursors(buffer) {
                    paint_peer(&painter, &output, &view, buffer, peer);
                }
                if reveal_cursor
                    && view.contains(buffer.cursor)
                    && correction.abs() <= 0.01
                    && !clip.contains_rect(caret.expand2(vec2(pixel, 0.)))
                {
                    ui.scroll_to_rect_animation(
                        caret.expand(3.0),
                        None,
                        egui::style::ScrollAnimation::none(),
                    );
                }
                if reveal_cursor && correction.abs() > 0.01 {
                    self.reveal_cursor = true;
                    ui.ctx().request_repaint();
                }
                let mut toggle = None;
                let painter = ui.painter();
                let clip = painter.clip_rect();
                let cursor_line = buffer.line();
                let mut marks = std::collections::BTreeMap::new();
                let writable = self.collaboration.review_writable(buffer);
                for thread in buffer.reviews() {
                    let line = thread
                        .span
                        .as_ref()
                        .map_or(0, |span| buffer.rope().char_to_line(span.start));
                    let row = view.display_line(line);
                    let mark = marks.entry(row).or_insert(0_u8);
                    *mark = (*mark).max(if thread.span.is_none() {
                        3
                    } else if thread.resolved {
                        1
                    } else {
                        2
                    });
                    if let Some(span) = thread.span
                        && !thread.resolved
                        && !view.hidden(span.start)
                    {
                        paint_editor_span(
                            painter,
                            &output,
                            view.visible(span.start)..view.visible(span.end),
                            1,
                            palette.fg.gamma_multiply(0.13),
                        );
                    }
                }
                let mut preview_review = None;
                let review_style = ui::styles::active(&self.config);
                for displayed in range.clone() {
                    let index = view.source_line(displayed);
                    let y = canvas_top + cache.top(displayed);
                    if y > clip.bottom() {
                        break;
                    }
                    if y + cache.base_height() < clip.top() {
                        continue;
                    }
                    if show_numbers {
                        let number = if self.config.relative_line_numbers && index != cursor_line {
                            index.abs_diff(cursor_line)
                        } else {
                            index + 1
                        };
                        painter.text(
                            pos2(left + number_width - 6., y),
                            egui::Align2::RIGHT_TOP,
                            number.to_string(),
                            font.clone(),
                            if index == cursor_line {
                                palette.muted.lerp_to_gamma(palette.fg, 0.32)
                            } else {
                                palette.muted
                            },
                        );
                    }
                    if let Some(file) = buffer.shared_id()
                        && (writable || marks.contains_key(&displayed))
                    {
                        let hit = Rect::from_min_size(
                            pos2(left + number_width + 13., y),
                            vec2(review_width, cache.base_height()),
                        );
                        let response =
                            ui.interact(hit, id.with(("review", index)), egui::Sense::click());
                        let glyph = match marks.get(&displayed) {
                            Some(3) => "!",
                            Some(2) => review_style.symbol("●", "*"),
                            Some(1) => review_style.symbol("○", "o"),
                            _ if response.hovered() || index == cursor_line => "+",
                            _ => "",
                        };
                        painter.text(
                            hit.center(),
                            egui::Align2::CENTER_CENTER,
                            glyph,
                            font.clone(),
                            palette.fg,
                        );
                        if response.clicked() {
                            self.collaboration.open_review(file, index, hit.right_top());
                        } else if response.hovered() && marks.contains_key(&displayed) {
                            preview_review = Some((index, hit.right_top()));
                        } else if !marks.contains_key(&displayed) {
                            response.on_hover_text(tr("Review selection or line"));
                        }
                    }
                    if let Some(end) = view.folds.get(&index) {
                        let collapsed = buffer.collapsed.contains(&index);
                        let hit = Rect::from_min_size(
                            pos2(left + number_width, y),
                            vec2(13., cache.base_height()),
                        );
                        let control = ui
                            .interact(hit, id.with(("fold", index)), egui::Sense::click())
                            .on_hover_cursor(CursorIcon::PointingHand);
                        let marker = Rect::from_center_size(hit.center(), egui::Vec2::splat(11.));
                        if control.hovered() && !collapsed {
                            let bottom = canvas_top + cache.top(view.display_line(*end) + 1);
                            painter.vline(
                                marker.center().x,
                                marker.bottom()..=bottom.min(clip.bottom()),
                                (1., palette.accent.gamma_multiply(0.55)),
                            );
                        }
                        use ui::widgets::Marker;
                        ui::widgets::marker(
                            painter,
                            &control,
                            &self.config,
                            if collapsed {
                                Marker::Plus
                            } else {
                                Marker::Minus
                            },
                        );
                        if control.clicked() {
                            toggle = Some(index)
                        }
                        if collapsed {
                            let label = self
                                .strings
                                .folded
                                .replace("{count}", &(end - index).to_string());
                            let galley = painter.layout_no_wrap(
                                label,
                                FontId::proportional(
                                    self.config.ui_font_size.min(cache.base_height() * 0.8),
                                ),
                                palette.accent,
                            );
                            let anchor = output
                                .galley
                                .pos_from_cursor(CCursor::new(view.visible(buffer.line_end(index))))
                                .translate(output.galley_pos.to_vec2());
                            let pos = pos2(
                                (anchor.right() + 10.).min(clip.right() - galley.size().x - 5.),
                                anchor.top(),
                            );
                            let pill =
                                Rect::from_min_size(pos, galley.size()).expand2(vec2(4., 1.));
                            painter.rect_filled(pill, 4., palette.surface);
                            painter.galley(pos, galley, palette.accent);
                            if ui
                                .interact(pill, id.with(("pill", index)), egui::Sense::click())
                                .clicked()
                            {
                                toggle = Some(index)
                            }
                        }
                    }
                }
                self.collaboration.review_overlay(
                    ui.ctx(),
                    &self.config,
                    buffer,
                    preview_review,
                    |line| view.display_line(line),
                );
                // A fold label or an underline may cover the cursor. It stays last in the
                // layer of the editor.
                let up = ghost.map_or(0., |(page, text)| ghost::paint(ui, &page, &text));
                if let Some(caret) = caret_paint {
                    let list = |g: &mut egui::layers::GraphicLayers| g.entry(layer).next_idx();
                    let start = ui.ctx().graphics_mut(list);
                    paint_caret(painter, &output, &caret);
                    let up = egui::emath::TSTransform::from_translation(vec2(0., -up));
                    ui.ctx().graphics_mut(|g| {
                        let end = g.entry(layer).next_idx();
                        g.entry(layer).transform_range(start, end, up);
                    });
                }
                if let Some(line) = toggle {
                    buffer.move_to(buffer.line_end(line), false);
                    buffer.toggle_fold();
                    self.focus_editor = true;
                    ui.ctx().request_repaint();
                }
            });
        });
        cache.scroll = scroll_result.state.offset.y;
        self.buffers[self.active].scroll = scroll_result.state.offset.into();
        // The editor is drawn after the PDF. egui may release the focus during
        // TextEdit::show because the click was outside its rectangle.
        if let Some(target) = self.jumps.focus.take() {
            ui.memory_mut(|m| m.request_focus(target));
        }
        if let Some((files, position)) = drop {
            self.drop_files(&files, position, ui.ctx());
        }
        if let Some(action) = menu_action {
            self.editor_menu_action(action, ui.ctx());
        }
        if self.config.has(Module::Pdf)
            && let Some((path, index)) = sync_click
        {
            self.sync_forward(path, index);
            ui.ctx().request_repaint();
        }
    }

    pub(super) fn editor_tabs(&mut self, ui: &mut Ui) {
        use ui::tabs::{Action, Tab};
        let mut tabs: Vec<_> = self
            .buffers
            .iter()
            .enumerate()
            .map(|(index, b)| Tab {
                index,
                path: b.path.as_deref(),
                caption: None,
                dirty: b.dirty,
                closable: true,
            })
            .collect();
        tabs.sort_by_key(|tab| tab.path);
        let base = self.buffers.len();
        tabs.extend(self.diffs.views.iter().enumerate().map(|(i, v)| Tab {
            index: base + i,
            path: Some(Path::new(&v.document.relative_path)),
            caption: Some(v.caption()),
            dirty: false,
            closable: true,
        }));
        let Some(action) = ui::tabs::strip(
            ui,
            "editor_tabs",
            &tabs,
            self.project.project_root.as_deref(),
            self.diffs.active.map_or(self.active, |i| base + i),
            &self.config,
            &self.strings,
        ) else {
            return;
        };
        let (index, close) = match action {
            Action::Select(i) => (i, false),
            Action::Close(i) => (i, true),
        };
        if index >= base {
            if close {
                self.close_diff(index - base);
            } else {
                self.diffs.active = Some(index - base);
            }
            return;
        }
        if close {
            let pending = if index == self.active {
                Pending::CloseBuffer
            } else {
                Pending::CloseTab(index)
            };
            self.request(pending, ui.ctx());
            return;
        }
        self.diffs.active = None;
        self.focus_editor = true;
        if index != self.active {
            self.cancel_figure();
            if self.buffers[index].kind == BufferKind::Document {
                self.save_before_switch();
                self.buffers.swap(0, index);
                self.switch(0);
            } else {
                self.switch(index);
            }
        }
    }
}

// A wrap on the screen has two cursor places for the same position. The range is crossed
// with each line before it becomes points.
pub(super) fn paint_editor_span(
    painter: &egui::Painter,
    output: &egui::text_edit::TextEditOutput,
    span: std::ops::Range<usize>,
    radius: u8,
    fill: egui::Color32,
) {
    let mut base = 0;
    for row in &output.galley.rows {
        if base >= span.end {
            break;
        }
        let start = span.start.saturating_sub(base);
        let end = (span.end - base).min(row.glyphs.len());
        if start < end {
            let mut rect = row.rect().translate(output.galley_pos.to_vec2());
            rect.max.x = rect.min.x + row.x_offset(end.into());
            rect.min.x += row.x_offset(start.into());
            painter.rect_filled(rect, radius, fill);
        }
        base += usize::from(row.char_count_including_newline());
    }
}

pub(super) fn scroll_editor_viewport(scroll: f32, delta: f32, height: f32, viewport: f32) -> f32 {
    (scroll + delta).clamp(0., (height - viewport).max(0.))
}

#[test]
fn editor_scroll_clamps_without_cursor_input() {
    assert_eq!(scroll_editor_viewport(0., -20., 200., 100.), 0.);
    assert_eq!(scroll_editor_viewport(0., 20., 200., 100.), 20.);
    assert_eq!(scroll_editor_viewport(100., 20., 200., 100.), 100.);
}

/// The selection, the cursor and the name of another person in the document.
fn paint_peer(
    painter: &egui::Painter,
    output: &egui::text_edit::TextEditOutput,
    view: &Projection,
    buffer: &DocumentBuffer,
    peer: crate::collab::awareness::Cursor,
) {
    let clip = painter.clip_rect();
    let [r, g, b] = peer.accent;
    let color = egui::Color32::from_rgb(r, g, b);
    if let Some(anchor) = peer.selection {
        let range = view.visible(anchor.min(peer.cursor))..view.visible(anchor.max(peer.cursor));
        paint_editor_span(painter, output, range, 1, color.gamma_multiply(0.24));
    }
    if !view.contains(peer.cursor) || view.hidden(peer.cursor) {
        return;
    }
    let caret = output
        .galley
        .pos_from_cursor(CCursor::new(view.visible(peer.cursor)))
        .translate(output.galley_pos.to_vec2());
    if !clip.intersects(caret.expand(1.)) {
        return;
    }
    painter.line_segment([caret.left_top(), caret.left_bottom()], (2., color));
    let ink = if u32::from(r) * 3 + u32::from(g) * 6 + u32::from(b) > 1400 {
        egui::Color32::BLACK
    } else {
        egui::Color32::WHITE
    };
    let name = painter.layout_no_wrap(peer.display_name, FontId::proportional(10.), ink);
    let size = name.size() + vec2(6., 2.);
    if size.x > clip.width() || size.y > clip.height() {
        return;
    }
    let end = buffer.line_end(buffer.rope().char_to_line(peer.cursor));
    let line_end = output
        .galley
        .pos_from_cursor(CCursor::new(view.visible(end)))
        .translate(output.galley_pos.to_vec2());
    let after = line_end.right().max(caret.right()) + 6.;
    let pos = if after + size.x <= clip.right() && (line_end.top() - caret.top()).abs() < 1. {
        pos2(after, caret.center().y - size.y / 2.)
    } else {
        pos2(
            caret.left(),
            if caret.top() - size.y >= clip.top() {
                caret.top() - size.y
            } else {
                caret.bottom()
            },
        )
    };
    let pos = pos.clamp(clip.min, clip.max - size);
    painter.rect_filled(Rect::from_min_size(pos, size), 2., color);
    painter.galley(pos + vec2(3., 1.), name, ink);
}

/// A block, a stroke or an underline, according to the editing mode.
fn caret_shape(
    ui: &Ui,
    output: &egui::text_edit::TextEditOutput,
    cursor: CCursor,
    mode: VimMode,
    font: &FontId,
    palette: Palette,
    config: &Config,
) -> Caret {
    let clip = ui.clip_rect();
    let caret = output
        .galley
        .pos_from_cursor(cursor)
        .translate(output.galley_pos.to_vec2());
    let cell = ui.fonts_mut(|fonts| fonts.glyph_width(font, '0'));
    let pixel = 1. / ui.ctx().pixels_per_point();
    let block = matches!(mode, VimMode::Normal | VimMode::Visual);
    let underline = mode == VimMode::Replace;
    let next = output
        .galley
        .pos_from_cursor(CCursor::new(usize::from(cursor.index) + 1))
        .translate(output.galley_pos.to_vec2());
    let glyph_width = next.left() - caret.left();
    let cell = if next.top() == caret.top() && glyph_width > 0. {
        glyph_width
    } else {
        cell
    };
    let width = if block || underline {
        cell
    } else {
        (config.cursor_width / pixel).round().max(1.) * pixel
    };
    let color = caret_color(config, palette);
    let height = if underline {
        2. * pixel
    } else {
        caret.height().max(pixel)
    };
    let top = if underline {
        caret.bottom() - height
    } else {
        caret.top()
    };
    let rect = Rect::from_min_size(
        pos2(
            if caret.left() <= clip.right() {
                ((caret.left() / pixel).round() * pixel).min(clip.right() - width)
            } else {
                caret.left()
            },
            top,
        ),
        vec2(width, height),
    );
    Caret {
        rect,
        color,
        covers_glyph: block && glyph_width > 0. && next.top() == caret.top(),
    }
}

/// The color chosen for the cursor, unless it would disappear in the background.
fn caret_color(config: &Config, palette: Palette) -> egui::Color32 {
    let color = config
        .cursor_color
        .map(|[r, g, b, a]| egui::Color32::from_rgba_unmultiplied(r, g, b, a))
        .filter(|c| c.a() > 0)
        .unwrap_or(palette.cursor);
    if color.a() == 0
        || color.to_opaque() == palette.line.to_opaque()
        || color.to_opaque() == palette.bg.to_opaque()
    {
        palette.fg.to_opaque()
    } else {
        color.to_opaque()
    }
}

/// Draws the cursor and, again, the letter a block covers.
fn paint_caret(painter: &egui::Painter, output: &egui::text_edit::TextEditOutput, caret: &Caret) {
    painter.rect_filled(caret.rect, 0., caret.color);
    if caret.covers_glyph {
        let foreground = if egui::Rgba::from(caret.color).intensity() > 0.18 {
            egui::Color32::BLACK
        } else {
            egui::Color32::WHITE
        };
        painter
            .with_clip_rect(caret.rect)
            .galley_with_override_text_color(output.galley_pos, output.galley.clone(), foreground);
    }
}

/// Where to scroll until the line of the cursor appears, if it does not appear yet.
fn offset_to_reveal(
    cache: &highlight::Viewport,
    line: usize,
    height: f32,
    pixel: f32,
) -> Option<f32> {
    let top = cache.top(line);
    let bottom = cache.top(line + 1);
    let end = cache.scroll + height;
    let row = cache.base_height();
    if top >= end && top <= end + row {
        // The next line below: scrolls only enough.
        Some((bottom - height).max(0.))
    } else if bottom <= cache.scroll || top >= end {
        Some((top - height * 0.4).max(0.))
    } else if bottom - top <= row + pixel && bottom > end {
        Some((bottom - height).max(0.))
    } else {
        None
    }
}

/// How Fast Mode draws this document.
pub(super) fn preview_style<'a>(
    config: &'a Config,
    project: &'a Project,
    strings: &'a Strings,
    document: Option<&Path>,
    font: &FontId,
    view: PageView,
) -> Style<'a> {
    Style {
        left: [
            &config.equation_alignment,
            &config.title_alignment,
            &config.author_alignment,
            &config.date_alignment,
            &config.caption_alignment,
        ]
        .map(|a| a == "left"),
        comment_opacity: config.fast_comment_opacity,
        project_revision: project.revision,
        files: &project.entries,
        palette: crate::theme::palette(config),
        font: font.clone(),
        mono: font.clone(),
        wrap: config.word_wrap || view != PageView::Off,
        is_page: view != PageView::Off,
        strings,
        root: project
            .main_tex
            .as_deref()
            .and_then(Path::parent)
            .or(project.project_root.as_deref()),
        parent: document.and_then(Path::parent).map(Path::to_owned),
    }
}
