use super::*;
use egui::{PointerButton, Pos2, Response, emath::RectTransform};

pub(super) type TextPoint = (usize, usize);
pub(super) struct Glyph {
    ch: char,
    bounds: Rect,
}

pub(super) fn extract(doc: &PdfDocument<'_>, index: usize) -> Result<Vec<Glyph>, PdfiumError> {
    let page = doc.pages().get(index as PdfPageIndex)?;
    let text = page.text()?;
    // Sample the PDF-to-device transform once, including crop and rotation.
    let config = PdfRenderConfig::new().set_target_width(4096);
    let device = |x, y| -> Result<Vec2, PdfiumError> {
        let (x, y) = page.points_to_pixels(PdfPoints::new(x), PdfPoints::new(y), &config)?;
        Ok(vec2(x as f32, y as f32))
    };
    let origin = device(0., 0.)?;
    let dx = (device(4096., 0.)? - origin) / 4096.;
    let dy = (device(0., 4096.)? - origin) / 4096.;
    let size = vec2(
        4096.,
        (4096. * page.height().value / page.width().value)
            .round()
            .max(1.),
    );
    let normalized =
        |x: PdfPoints, y: PdfPoints| ((origin + dx * x.value + dy * y.value) / size).to_pos2();
    Ok(text
        .chars()
        .iter()
        .filter_map(|c| {
            let ch = c.unicode_char()?;
            let bounds =
                c.loose_bounds()
                    .or_else(|_| c.tight_bounds())
                    .map_or(Rect::NOTHING, |r| {
                        Rect::from_two_pos(
                            normalized(r.left(), r.bottom()),
                            normalized(r.right(), r.top()),
                        )
                    });
            Some(Glyph { ch, bounds })
        })
        .collect())
}

pub(super) struct Press {
    button: PointerButton,
    start: Pos2,
    last: Pos2,
    moved: bool,
}
fn bands(glyphs: &[Glyph], page: usize, start: TextPoint, end: TextPoint) -> Vec<Rect> {
    let mut lines = vec![];
    let mut line = Rect::NOTHING;
    for (i, g) in glyphs.iter().enumerate() {
        if !(start..=end).contains(&(page, i)) {
            continue;
        }
        let b = g.bounds;
        if line.is_positive()
            && (matches!(g.ch, '\r' | '\n')
                || b.is_positive()
                    && (b.center().y - line.center().y).abs()
                        > 0.55 * line.height().max(b.height()))
        {
            lines.push(line);
            line = Rect::NOTHING;
        }
        if !g.ch.is_control() && b.is_positive() {
            line |= b;
        }
    }
    if line.is_positive() {
        lines.push(line);
    }
    lines
}
fn words(glyphs: &[Glyph]) -> impl Iterator<Item = (Rect, String, usize)> + '_ {
    use crate::compiler::synctex::word_char;
    let mut remaining = glyphs;
    std::iter::from_fn(move || {
        loop {
            let index = remaining.iter().position(|g| word_char(g.ch))?;
            remaining = &remaining[index..];
            let end = remaining.iter().take_while(|g| word_char(g.ch)).count();
            let start = glyphs.len() - remaining.len();
            let word = &remaining[..end];
            remaining = &remaining[end..];
            let bounds = word.iter().fold(Rect::NOTHING, |r, g| r.union(g.bounds));
            if bounds.is_positive() {
                return Some((bounds, word.iter().map(|g| g.ch).collect(), start));
            }
        }
    })
}
fn copy_requested(
    events: &[egui::Event],
    focused: bool,
    selection: Option<(TextPoint, TextPoint)>,
    editing: bool,
) -> bool {
    focused
        && selection.is_some()
        && !editing
        && events.iter().any(|event| match event {
            egui::Event::Copy => true,
            egui::Event::Key {
                key: egui::Key::C,
                pressed: true,
                modifiers,
                ..
            } => (modifiers.command || modifiers.ctrl) && !modifiers.alt && !modifiers.shift,
            _ => false,
        })
}

#[test]
fn pdf_copy_requires_focus_selection_and_no_text_edit() {
    let selection = Some(((0, 1), (0, 1)));
    let key = |modifiers| egui::Event::Key {
        key: egui::Key::C,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    };
    for event in [
        egui::Event::Copy,
        key(egui::Modifiers::COMMAND),
        key(egui::Modifiers::CTRL),
    ] {
        let events = &[event];
        assert!(copy_requested(events, true, selection, false));
        assert!(!copy_requested(events, false, selection, false));
        assert!(!copy_requested(events, true, None, false));
        assert!(!copy_requested(events, true, selection, true));
    }
    assert!(!copy_requested(
        &[key(egui::Modifiers::NONE)],
        true,
        selection,
        false
    ));
}

impl PdfView {
    fn copy_selection(&self, ctx: &egui::Context, a: TextPoint, b: TextPoint) {
        ctx.copy_text(self.selected_text(a.min(b), a.max(b)));
    }

    fn text_point(&self, pos: Pos2) -> Option<TextPoint> {
        let (rect, _, page) = self.displayed.iter().min_by(|a, b| {
            a.0.distance_sq_to_pos(pos)
                .total_cmp(&b.0.distance_sq_to_pos(pos))
        })?;
        let screen = RectTransform::from_to(Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)), *rect);
        self.text
            .get(page)?
            .iter()
            .enumerate()
            .filter(|(_, g)| g.bounds.is_positive() && !g.ch.is_control())
            .map(|(i, g)| (i, screen.transform_rect(g.bounds).distance_sq_to_pos(pos)))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| (*page, i))
    }

    pub(super) fn gesture(&mut self, ui: &Ui, r: &Response) -> (Vec2, bool) {
        let mut scroll = Vec2::ZERO;
        let mut pan = false;
        let scale = ui.ctx().pixels_per_point();
        let inside = r.contains_pointer();
        ui.input(|input| {
            for event in &input.events {
                let (pos, released) = match *event {
                    egui::Event::PointerButton {
                        pos,
                        button,
                        pressed,
                        modifiers,
                    } if matches!(button, PointerButton::Primary | PointerButton::Secondary) => {
                        if pressed {
                            if self.press.is_none()
                                && inside
                                && r.rect.contains(pos)
                                && (button == PointerButton::Primary || !modifiers.alt)
                            {
                                self.press = Some(Press {
                                    button,
                                    start: pos,
                                    last: pos,
                                    moved: false,
                                });
                            }
                            continue;
                        }
                        if self.press.as_ref().is_none_or(|p| p.button != button) {
                            continue;
                        }
                        (pos, true)
                    }
                    egui::Event::PointerMoved(pos) => (pos, false),
                    egui::Event::PointerGone => {
                        self.press = None;
                        continue;
                    }
                    _ => continue,
                };
                let Some(mut press) = self.press.take() else {
                    continue;
                };
                if press.button == PointerButton::Secondary && input.modifiers.alt {
                    continue;
                }
                press.moved |= pos.distance(press.start) * scale >= 4.;
                if press.moved {
                    self.motion = 0.;
                    self.jump = None;
                    if press.button == PointerButton::Primary {
                        self.selection = self.text_point(press.start).zip(self.text_point(pos));
                    } else {
                        scroll += press.last - pos;
                        press.last = pos;
                        pan = true;
                    }
                } else if released {
                    if press.button == PointerButton::Secondary {
                        self.menu = Some(pos);
                    } else {
                        self.selection = None;
                        if input.pointer.button_double_clicked(PointerButton::Primary)
                            && let Some((target, start, click)) = self.clicked_word(pos)
                        {
                            self.selection = Some((
                                (target.page, start),
                                (target.page, start + target.word.chars().count() - 1),
                            ));
                            self.click_point = Some(click);
                            self.inverse = Some(target);
                        }
                    }
                }
                if !released {
                    self.press = Some(press);
                }
            }
        });
        if self.inverse.is_none()
            && (self.press.is_some() || pan || self.menu.is_some() || r.clicked())
        {
            r.request_focus();
        }
        if r.hovered() || pan {
            ui.ctx().set_cursor_icon(if pan {
                egui::CursorIcon::Grabbing
            } else if self.image.is_some() {
                egui::CursorIcon::Default
            } else {
                egui::CursorIcon::Text
            });
        }
        (scroll, pan)
    }
    pub(super) fn popup(&mut self, r: &Response, s: &Strings, c: &Config) -> Option<ViewerEvent> {
        use crate::ui::widgets::{row, row_width, rows_width};
        if let Some(target) = self.inverse.take() {
            return Some(ViewerEvent::Inverse(target));
        }
        let pos = self.menu?;
        let mut open = true;
        let mut action = None;
        egui::Popup::from_response(r)
            .id(PdfView::id().with("viewer_menu"))
            .at_position(pos)
            .open_bool(&mut open)
            .show(|ui| {
                let items = [
                    &s.pdf_fit_width,
                    &s.pdf_fit_page,
                    &s.pdf_reset_zoom,
                    &s.pdf_mode_menu,
                    &s.pdf_match_menu,
                    &s.invert_colors,
                    &s.pdf_copy,
                    &s.reload_viewer,
                    &s.pdf_external,
                    &s.source,
                ];
                let width = rows_width(ui, items.iter().map(|s| s.as_str()))
                    .max(row_width(ui, &s.pdf_mode_menu, &s.pdf_single))
                    .max(row_width(ui, &s.pdf_mode_menu, &s.pdf_continuous));
                ui.set_width(width);
                for (label, key) in [
                    (&s.pdf_fit_width, PdfAction::Width),
                    (&s.pdf_fit_page, PdfAction::Page),
                    (&s.pdf_reset_zoom, PdfAction::Reset),
                ] {
                    if row(ui, label, "", None).clicked() {
                        action = Some(ViewerEvent::Action(key));
                    }
                }
                ui.separator();
                let mode = if c.pdf_view_mode == "continuous" {
                    &s.pdf_continuous
                } else {
                    &s.pdf_single
                };
                if row(ui, &s.pdf_mode_menu, mode, None).clicked() {
                    action = Some(ViewerEvent::Action(PdfAction::Mode));
                }
                if row(ui, &s.pdf_match_menu, "", Some(Some(c.pdf_recolor_enabled))).clicked() {
                    action = Some(ViewerEvent::Action(PdfAction::Recolor));
                }
                if row(ui, &s.invert_colors, "", Some(Some(c.pdf_invert_colors))).clicked() {
                    action = Some(ViewerEvent::Action(PdfAction::Invert));
                }
                if let Some((a, b)) = self.selection
                    && row(ui, &s.pdf_copy, "", None).clicked()
                {
                    self.copy_selection(ui.ctx(), a, b);
                    ui.close();
                }
                if let Some((target, _, click)) = self.clicked_word(pos)
                    && row(ui, &s.source, "", None).clicked()
                {
                    self.click_point = Some(click);
                    action = Some(ViewerEvent::Inverse(target));
                }
                ui.separator();
                if row(ui, &s.reload_viewer, "", None).clicked() {
                    action = Some(ViewerEvent::Reload);
                }
                if self.document.is_some() && row(ui, &s.pdf_external, "", None).clicked() {
                    action = Some(ViewerEvent::External);
                }
            });
        if !open || action.is_some() {
            self.menu = None;
            if !matches!(action, Some(ViewerEvent::Inverse(_))) {
                r.request_focus();
            }
        }
        action
    }
    pub(super) fn select_text(
        &mut self,
        ui: &Ui,
        response: &Response,
        painter: &egui::Painter,
        c: &Config,
    ) {
        if response.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.selection = None;
        }
        let Some((a, b)) = self.selection else {
            return;
        };
        let (start, end) = (a.min(b), a.max(b));
        let [r, g, b, a] = c.pdf_selection_color;
        for (rect, _, page) in &self.displayed {
            let Some(glyphs) = self.text.get(page) else {
                continue;
            };
            let screen =
                RectTransform::from_to(Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)), *rect);
            for band in bands(glyphs, *page, start, end) {
                painter.rect_filled(
                    screen.transform_rect(band),
                    0.,
                    Color32::from_rgba_unmultiplied(r, g, b, a),
                );
                painter.rect_stroke(
                    screen.transform_rect(band),
                    0.,
                    (
                        0.7 / ui.ctx().pixels_per_point(),
                        Color32::from_rgba_unmultiplied(
                            r - r / 4,
                            g - g / 4,
                            b - b / 4,
                            a.saturating_add(25),
                        ),
                    ),
                    egui::StrokeKind::Inside,
                );
            }
        }
        let focused = response.has_focus();
        let editing = ui.ctx().text_edit_focused();
        if ui.input(|i| copy_requested(&i.events, focused, self.selection, editing)) {
            self.copy_selection(ui.ctx(), start, end);
        }
    }

    fn clicked_word(&self, pos: Pos2) -> Option<(Destination, usize, Pos2)> {
        let (rect, _, page) = self
            .displayed
            .iter()
            .find(|(rect, _, _)| rect.contains(pos))?;
        let size = *self.sizes.get(*page)?;
        let relative = (pos - rect.min) / rect.size();

        let (bounds, word, start) = words(self.text.get(page)?)
            .filter(|(bounds, _, _)| {
                bounds
                    .expand2(vec2(2. / size.x, 2. / size.y))
                    .contains(relative.to_pos2())
            })
            .min_by(|a, b| {
                a.0.distance_sq_to_pos(relative.to_pos2())
                    .total_cmp(&b.0.distance_sq_to_pos(relative.to_pos2()))
            })?;
        // The picker accepts a two-point margin, but V2 requires an actual
        // glyph hit. Keep interior clicks (including wrapped halves) intact.
        let click = if bounds.contains(relative.to_pos2()) {
            relative
        } else {
            bounds.center().to_vec2()
        };
        let point = pos2(bounds.center().x * size.x, bounds.bottom() * size.y);
        let glyphs = self.text.get(page)?;
        let before = words(&glyphs[..start])
            .last()
            .map(|w| w.1)
            .unwrap_or_default();
        let after = words(&glyphs[start + word.chars().count()..])
            .next()
            .map(|w| w.1)
            .unwrap_or_default();
        Some((
            Destination {
                page: *page,
                point,
                word,
                neighbors: [before, after],
            },
            start,
            (click * size).to_pos2(),
        ))
    }
    pub fn navigate(&mut self, source: Option<PathBuf>, target: Destination) {
        self.set_source(source);
        self.motion = 0.;
        self.menu = None;
        self.pulse = None;
        self.quads.clear();
        self.review = None;
        self.subtle = false;
        self.jump = Some(target);
    }
    pub(super) fn center_word(&mut self, ui: &Ui, area: Rect, continuous: bool) -> Vec2 {
        let Some(target) = &self.jump else {
            return Vec2::ZERO;
        };
        let Some(&size) = self.sizes.get(target.page) else {
            self.jump = None;
            return Vec2::ZERO;
        };
        let zoom = self.position.zoom.max(0.001);
        if self.position.page != target.page
            && (!continuous || !self.text.contains_key(&target.page))
        {
            self.position.page = target.page;
            self.position.ratio = ((target.point.y - area.height() * 0.5 / zoom) / size.y).max(0.);
            ui.ctx().request_repaint();
            return Vec2::ZERO;
        }
        let Some(glyphs) = self.text.get(&target.page) else {
            return Vec2::ZERO;
        };
        let bounds = self.quads.first().copied().unwrap_or_else(|| {
            words(glyphs)
                .filter(|(_, word, _)| word.eq_ignore_ascii_case(&target.word))
                .min_by(|(a, _, _), (b, _, _)| {
                    let score = |r: Rect| {
                        let delta = r.center().to_vec2() * size - target.point.to_vec2();
                        delta.x.abs() + delta.y.abs() * 5.
                    };
                    score(*a).total_cmp(&score(*b))
                })
                .map_or_else(
                    || {
                        Rect::from_center_size(
                            (target.point.to_vec2() / size).to_pos2(),
                            vec2(0.01, 0.015),
                        )
                    },
                    |p| p.0,
                )
        });
        let offset = |i: usize| {
            if continuous {
                self.offsets[i] * zoom + i as f32 * GAP
            } else {
                0.
            }
        };
        let page = self.position.page;
        let max_pan = (((if continuous {
            self.page_extent.x
        } else {
            size.x
        }) * zoom
            - area.width())
            * 0.5)
            .max(0.);
        let last = if continuous {
            self.sizes.len() - 1
        } else {
            page
        };
        let max_y = offset(last) + (self.sizes[last].y * zoom - area.height()).max(0.);
        let x = ((bounds.center().x - 0.5) * size.x * zoom).clamp(-max_pan, max_pan);
        let y = (offset(target.page) + bounds.center().y * size.y * zoom - area.height() * 0.5)
            .clamp(0., max_y);
        let delta = vec2(
            x - self.position.pan,
            y - offset(page) - self.position.ratio * self.sizes[page].y * zoom,
        );
        ui.ctx().request_repaint();
        if delta.length() < 1. {
            self.pulse = Some((target.page, bounds, ui.input(|i| i.time)));
            self.jump = None;
            delta
        } else {
            delta * (1. - (-19. * ui.input(|i| i.stable_dt)).exp())
        }
    }
    pub(super) fn paint_pulse(&mut self, ui: &Ui, painter: &egui::Painter) {
        if let Some((page, bounds, time)) = self.pulse {
            let remaining = (1. - (ui.input(|i| i.time) - time) / 1.4) as f32;
            if remaining <= 0. {
                self.pulse = None;
                return;
            }
            if let Some((rect, _, _)) = self.displayed.iter().find(|(_, _, p)| *p == page) {
                let screen =
                    RectTransform::from_to(Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)), *rect);
                let rects = if self.quads.is_empty() {
                    std::slice::from_ref(&bounds)
                } else {
                    &self.quads
                };
                let alpha = if self.subtle { 70. } else { 155. };
                for &r in rects {
                    painter.rect_filled(
                        screen.transform_rect(r),
                        2.,
                        Color32::from_rgba_unmultiplied(255, 187, 38, (alpha * remaining) as u8),
                    );
                }
            }
            ui.ctx().request_repaint();
        }
    }
    fn selected_text(&self, start: TextPoint, end: TextPoint) -> String {
        let mut text = String::new();
        for page in start.0..=end.0 {
            if let Some(glyphs) = self.text.get(&page) {
                if !text.is_empty() && !text.ends_with('\n') {
                    text.push('\n');
                }
                for (i, g) in glyphs.iter().enumerate() {
                    if (start..=end).contains(&(page, i)) {
                        text.push(g.ch);
                    }
                }
            }
        }
        text.replace("\r\n", "\n")
    }
}

#[test]
fn bands_fill_gaps_and_words_use_page_coordinates() {
    let mut view = PdfView::default();
    let mut glyphs = vec![];
    for (line, text) in ["one two", "three"].into_iter().enumerate() {
        for (i, ch) in text.chars().enumerate() {
            glyphs.push(Glyph {
                ch,
                bounds: Rect::from_min_size(
                    pos2(i as f32 * 0.06, 0.1 + line as f32 * 0.13),
                    vec2(0.04, 0.08),
                ),
            });
        }
        glyphs.push(Glyph {
            ch: '\n',
            bounds: Rect::NOTHING,
        });
    }
    let lines = bands(&glyphs, 0, (0, 0), (0, 12));
    assert_eq!(lines.len(), 2);
    assert!((lines[0].width() - 0.4).abs() < 0.001);
    let ctx = Context::default();
    let handle = ctx.load_texture(
        "page",
        egui::ColorImage::filled([2, 2], Color32::WHITE),
        Default::default(),
    );
    view.sizes.push(vec2(600., 800.));
    view.displayed.push((
        Rect::from_min_size(pos2(10., 20.), vec2(300., 400.)),
        handle,
        0,
    ));
    view.text.insert(0, glyphs);
    let (target, start, _) = view.clicked_word(pos2(85., 76.)).unwrap();
    assert_eq!(target.word, "two");
    assert!((target.point.x - 192.).abs() < 0.01);
    assert!(start > 0);
}

#[test]
fn primeiro_wrapped_item() {
    let engine = crate::sync::aligner::tests::fixture(
        "• Primeiro item com hifenização automática em uma palavra longa como incompreensibili-\ndade e descaracterização para forçar quebra de linha.",
        "(2,3:10,10:450,8,0\n(2,2:10,10:0,4,0\nx2,2:10,10\n)\nx2,2:50,10\ng2,2:55,10\nx2,2:75,10\n)\n",
        concat!(
            "\\begin{itemize}\r\n",
            r"  \item Primeiro item com hifeniza\c{c}\~ao autom\'atica em uma palavra longa como incompreensibilidade e descaracteriza\c{c}\~ao para for\c{c}ar quebra de linha.",
            "\r\n\\end{itemize}"
        ),
    );
    let mut view = PdfView::default();
    let size = vec2(200., 100.);
    view.sizes.push(size);
    view.displayed.push((
        Rect::from_min_size(Pos2::ZERO, size),
        Context::default().load_texture(
            "page",
            egui::ColorImage::filled([1, 1], Color32::WHITE),
            Default::default(),
        ),
        0,
    ));
    view.text.insert(
        0,
        "• Primeiro"
            .chars()
            .enumerate()
            .map(|(i, ch)| Glyph {
                ch,
                bounds: Rect::from_min_size(pos2(i as f32 * 0.025, 0.02), vec2(0.025, 0.08)),
            })
            .collect(),
    );
    // A double-click just inside the viewer's two-point picking margin.
    let pos = pos2(9., 6.);
    let (target, _, click) = view.clicked_word(pos).unwrap();
    assert_eq!(target.word, "Primeiro");
    let hit = engine.inverse(0, click, false).unwrap();
    assert_eq!(hit.precision, crate::sync::PrecisionLevel::ExactSourceSpan);
    assert_eq!((hit.line, hit.char_start, hit.char_end), (1, 24, 32));
}

#[test]
fn continuous_menu_value_has_a_separate_column() {
    for style in ["tui", "modern_gui"] {
        let ctx = Context::default();
        let c = Config {
            ui_style: style.into(),
            pdf_view_mode: "continuous".into(),
            ..Default::default()
        };
        crate::theme::style(&ctx, &c, egui::FontFamily::Monospace);
        let strings = Strings::default();
        let mut view = PdfView::default();
        let mut draw = || {
            ctx.run_ui(Default::default(), |ui| {
                let r = ui.interact(ui.max_rect(), PdfView::id(), Sense::click());
                view.menu = Some(pos2(10., 10.));
                view.popup(&r, &strings, &c);
            })
        };
        draw().textures_delta.clear();
        let mut out = draw();
        out.textures_delta.clear();
        let label = |name: &str| {
            out.shapes
                .iter()
                .find_map(|s| match &s.shape {
                    egui::Shape::Text(t) if t.galley.text() == name => {
                        Some(Rect::from_min_size(t.pos, t.galley.size()))
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("missing {name}"))
        };
        assert!(
            label(&strings.pdf_mode_menu).right() + 20. <= label(&strings.pdf_continuous).left()
        );
    }
}

#[test]
fn click_menu_double_click_sync_pan_and_selection() {
    let ctx = Context::default();
    let mut view = PdfView::default();
    let texture = ctx.load_texture(
        "test",
        egui::ColorImage::filled([1, 1], Color32::WHITE),
        Default::default(),
    );
    let rect = Rect::from_min_size(Pos2::ZERO, vec2(200., 200.));
    view.displayed.push((rect, texture, 0));
    view.text.insert(
        0,
        (0..5)
            .map(|i| Glyph {
                ch: 'a',
                bounds: Rect::from_min_size(pos2(0.1 + i as f32 * 0.1, 0.1), vec2(0.09, 0.1)),
            })
            .collect(),
    );
    for button in [
        PointerButton::Primary,
        PointerButton::Secondary,
        PointerButton::Middle,
    ] {
        let run = |view: &mut PdfView, x: f32, press: Option<bool>, shift: bool| {
            let alt = shift && button == PointerButton::Secondary;
            let shift = shift && button == PointerButton::Primary;
            let pos = pos2(x, 30.);
            let modifiers = egui::Modifiers {
                shift,
                alt,
                ..Default::default()
            };
            let mut events = vec![
                egui::Event::ModifiersChanged(modifiers),
                egui::Event::PointerMoved(pos),
            ];
            if let Some(pressed) = press {
                events.push(egui::Event::PointerButton {
                    pos,
                    button,
                    pressed,
                    modifiers,
                });
            }
            let mut scroll = Vec2::ZERO;
            ctx.run_ui(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ui| {
                    let response = ui.interact(rect, PdfView::id(), Sense::click_and_drag());
                    scroll = view.gesture(ui, &response).0;
                },
            )
            .textures_delta
            .clear();
            scroll
        };
        view.selection = None;
        view.sizes = vec![vec2(200., 200.)];
        if button == PointerButton::Primary {
            view.selection = Some(((0, 0), (0, 2)));
        }
        run(&mut view, 30., None, false);
        run(&mut view, 30., Some(true), false);
        assert!(view.menu.is_none());
        run(&mut view, 30., Some(false), false);
        assert_eq!(view.menu.is_some(), button == PointerButton::Secondary);
        if button == PointerButton::Primary {
            assert!(view.selection.is_none());
            run(&mut view, 30., Some(true), false);
            run(&mut view, 30., Some(false), false);
            assert_eq!(view.selection, Some(((0, 0), (0, 4))));
            assert_eq!(view.inverse.take().unwrap().word, "aaaaa");
        }
        view.menu = None;
        view.selection = None;
        if button == PointerButton::Primary {
            run(&mut view, 30., Some(true), true);
            run(&mut view, 110., None, true);
            run(&mut view, 110., Some(false), true);
            assert_eq!(view.selection, Some(((0, 0), (0, 4))));
            view.selection = None;
        }
        run(&mut view, 30., Some(true), false);
        assert_eq!(run(&mut view, 33., None, false), Vec2::ZERO);
        let threshold = run(&mut view, 34., None, false);
        assert_eq!(
            threshold,
            if button == PointerButton::Secondary {
                vec2(-4., 0.)
            } else {
                Vec2::ZERO
            }
        );
        let delta = run(&mut view, 110., None, false);
        run(&mut view, 110., Some(false), false);
        assert_eq!(
            delta,
            if button == PointerButton::Secondary {
                vec2(-76., 0.)
            } else {
                Vec2::ZERO
            }
        );
        assert_eq!(view.selection.is_some(), button == PointerButton::Primary);
        if button == PointerButton::Secondary {
            run(&mut view, 30., Some(true), true);
            run(&mut view, 30., Some(false), true);
            assert!(view.menu.is_none());
            run(&mut view, 30., Some(true), true);
            assert_eq!(run(&mut view, 100., None, true), Vec2::ZERO);
            run(&mut view, 100., Some(false), true);
        }
        assert!(view.menu.is_none());
    }
}

#[test]
fn copy_spans_pages_and_keeps_unicode() {
    let mut view = PdfView::default();
    for (page, line) in ["abc\r\nα", "βcd"].into_iter().enumerate() {
        view.text.insert(
            page,
            line.chars()
                .map(|ch| Glyph {
                    ch,
                    bounds: Rect::NOTHING,
                })
                .collect(),
        );
    }
    assert_eq!(view.selected_text((0, 1), (1, 1)), "bc\nα\nβc");
}

#[cfg(test)]
#[path = "../../tests/sync_bench/host.rs"]
mod sync_bench;

#[cfg(test)]
pub(crate) fn verify_text(
    doc: &PdfDocument<'_>,
    target: &Destination,
    index: &crate::compiler::synctex::Index,
    path: &Path,
) {
    let glyphs = extract(doc, target.page).unwrap();
    let text: String = glyphs.iter().map(|g| g.ch).collect();
    assert!(text.contains(&target.word), "{text}");
    let bounds = words(&glyphs)
        .find(|(_, word, _)| word == &target.word)
        .unwrap()
        .0;
    let page = doc.pages().get(target.page as PdfPageIndex).unwrap();
    let size = vec2(page.width().value, page.height().value);
    let ctx = Context::default();
    let texture = ctx.load_texture(
        "test",
        egui::ColorImage::filled([1, 1], Color32::WHITE),
        Default::default(),
    );
    let area = Rect::from_min_size(Pos2::ZERO, size);
    let mut view = PdfView {
        displayed: vec![(area, texture, target.page)],
        sizes: vec![size; 2],
        position: Position {
            page: target.page,
            zoom: 1.,
            ..Default::default()
        },
        ..Default::default()
    };
    view.text.insert(target.page, glyphs);
    view.navigate(None, target.clone());
    ctx.run_ui(Default::default(), |ui| {
        view.center_word(ui, area, false);
    })
    .textures_delta
    .clear();
    assert_eq!(view.pulse.unwrap().1, bounds);
    let clicked = view
        .clicked_word((bounds.center().to_vec2() * size).to_pos2())
        .unwrap()
        .0;
    assert_eq!(clicked.word, target.word);
    let (source, line, column) = index.inverse(&clicked).unwrap();
    assert_eq!(source, path);
    let buffer =
        crate::editor::buffer::DocumentBuffer::open(source, crate::editor::buffer::BufferKind::Tex)
            .unwrap();
    let span =
        crate::compiler::synctex::refine(&buffer, line, column, &clicked.word, &clicked.neighbors);
    assert_eq!(buffer.rope().slice(span), target.word.as_str());
    let first = view.text[&target.page]
        .iter()
        .find(|g| target.word.starts_with(g.ch))
        .unwrap();
    assert!(
        first.bounds.is_positive()
            && Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)).contains(first.bounds.center())
    );
}
