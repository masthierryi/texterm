//! The text inside the PDF: select, copy, follow links and find a word.
//!
//! A PDF has no words, it has letters in places. The idea: to join the letters by the
//! distance between them, in the order of the page, and from there take words and lines;
//! the rest (selection, jump, search) works on this list. In: the letters of a page. Out:
//! words with their area, and the selection.
use super::*;
use crate::compiler::alignment::PrintedWord;
use egui::{PointerButton, Pos2, Response, emath::RectTransform};

pub(super) type TextPoint = (usize, usize);
pub(super) struct Glyph {
    ch: char,
    bounds: Rect,
}

/// A link of `hyperref`: `\\ref`, `\\cite`, `\\url` or a line of the table of contents.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Link {
    pub bounds: Rect,
    pub target: LinkTarget,
}
#[derive(Clone, Debug, PartialEq)]
pub(super) enum LinkTarget {
    Web(String),
    Page(Destination),
}
impl LinkTarget {
    fn read(doc: &PdfDocument<'_>, link: &PdfLink<'_>) -> Option<Self> {
        let action = link.action();
        if let Some(uri) = action.as_ref().and_then(|a| a.as_uri_action()) {
            return uri.uri().ok().map(Self::Web);
        }
        let read = |destination: &PdfDestination<'_>| {
            use PdfDestinationViewSettings as View;
            let page = destination.page_index().ok()?;
            let height = doc.pages().get(page).ok()?.height().value;
            let (x, y) = match destination.view_settings().ok()? {
                View::SpecificCoordinatesAndZoom(x, y, _) => (x, y),
                View::FitPageHorizontallyToWindow(y) => (None, y),
                _ => (None, None),
            };
            let point = pos2(
                x.map_or(0., |x| x.value),
                y.map_or(0., |y| height - y.value),
            );
            Some(Self::Page(Destination {
                page: page as usize,
                point,
                bounds: None,
            }))
        };
        let local = action
            .as_ref()
            .and_then(|a| a.as_local_destination_action());
        match local.and_then(|a| a.destination().ok()) {
            Some(destination) => read(&destination),
            None => read(&link.destination()?),
        }
    }
}
/// The time left for the second click of a double one, which asks for the code.
const LINK_DELAY: f64 = 0.3;

pub(super) type PageText = (Vec<Glyph>, Vec<Link>);

pub(super) fn extract(doc: &PdfDocument<'_>, index: usize) -> Result<PageText, PdfiumError> {
    let page = doc.pages().get(index as PdfPageIndex)?;
    let text = page.text()?;
    // Samples the transform from the PDF to the screen once, with crop and rotation.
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
    let links = page.links();
    let links = links
        .iter()
        .filter_map(|link| {
            let r = link.rect().ok()?;
            let bounds = Rect::from_two_pos(
                normalized(r.left(), r.bottom()),
                normalized(r.right(), r.top()),
            );
            let target = LinkTarget::read(doc, &link)?;
            Some(Link { bounds, target })
        })
        .collect();
    let sheet = Rect::from_min_max(Pos2::ZERO, pos2(1., 1.));
    let glyphs = text
        .chars()
        .iter()
        .flat_map(|c| {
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
            // A slide hides what comes later by putting it off the paper.
            let is_hidden = bounds.is_positive() && !bounds.intersects(sheet);
            (!is_hidden).then(|| letters(ch, bounds))
        })
        .flatten()
        .collect();
    Ok((glyphs, links))
}

/// The letters of a printed sign. A font without a Unicode table, such as the ones pdfTeX
/// draws dot by dot, gives the code of TeX: `ffi` is 0x1e in T1 and 0x0e in OT1. Without
/// this, "coefficients" would be two words, and the jump would mark half.
fn letters(ch: char, bounds: Rect) -> Vec<Glyph> {
    let printed = match ch {
        '\u{b}' | '\u{1b}' | 'ﬀ' => "ff",
        '\u{c}' | '\u{1c}' | 'ﬁ' => "fi",
        '\u{d}' | '\u{1d}' | 'ﬂ' => "fl",
        '\u{e}' | '\u{1e}' | 'ﬃ' => "ffi",
        '\u{f}' | '\u{1f}' | 'ﬄ' => "ffl",
        _ => "",
    };
    // PDFium also uses `\r` and others to mark the end of a line, and those have no area.
    if printed.is_empty() || !bounds.is_positive() {
        return vec![Glyph { ch, bounds }];
    }
    let step = bounds.width() / printed.len() as f32;
    let part = |(i, ch)| {
        let left = bounds.left() + step * i as f32;
        let bounds = bounds.with_min_x(left).with_max_x(left + step);
        Glyph { ch, bounds }
    };
    printed.chars().enumerate().map(part).collect()
}

#[test]
fn a_ligature_is_the_letters_it_prints() {
    let area = |left: f32, width: f32| Rect::from_min_size(pos2(left, 0.), vec2(width, 0.1));
    let typed = [
        ('c', 0.1, 0.1),
        ('\u{1e}', 0.2, 0.3),
        ('é', 0.5, 0.1),
        ('\r', 0.6, 0.),
    ];
    let glyphs: Vec<_> = typed
        .iter()
        .flat_map(|&(ch, left, width)| letters(ch, area(left, width)))
        .collect();
    let text: String = glyphs.iter().map(|g| g.ch).collect();
    assert_eq!(text, "cffié\r");
    let words = printed_words(&glyphs, vec2(100., 100.));
    assert_eq!(words.len(), 1);
    assert_eq!(words[0].text, "cffié");
    assert!((words[0].bounds.width() - 50.).abs() < 0.01);
}

/// A PDF may come from anyone: `file:` and custom protocols stay closed.
fn is_safe_address(address: &str) -> bool {
    ["https://", "http://", "mailto:"].iter().any(|scheme| {
        address
            .get(..scheme.len())
            .is_some_and(|s| s.eq_ignore_ascii_case(scheme))
    })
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

/// The words of a page in points, cut as the ones of the code: superscripts apart,
/// accents written as separate marks joined, hyphens at the end of a line noted.
pub(super) fn printed_words(glyphs: &[Glyph], size: Vec2) -> Vec<PrintedWord> {
    use crate::compiler::alignment::{is_sign, is_word_letter};
    let to_points = |r: Rect| {
        Rect::from_min_max(
            (r.min.to_vec2() * size).to_pos2(),
            (r.max.to_vec2() * size).to_pos2(),
        )
    };
    let is_accent = |c: char| {
        matches!(
            c,
            '´' | '`' | 'ˆ' | '˜' | '¨' | '¸' | '˚' | 'ˇ' | '\u{300}'..='\u{36f}'
        )
    };
    let mut words: Vec<PrintedWord> = Vec::new();
    let mut open = false;
    let mut accented = false;
    for (i, glyph) in glyphs.iter().enumerate() {
        let (c, bounds) = (glyph.ch, to_points(glyph.bounds));
        if is_accent(c) {
            // Keeps the word open over the mark and the space PDFium may add.
            accented = true;
            if !open && glyphs.get(i + 1).is_some_and(|g| g.ch.is_alphabetic()) {
                words.push(PrintedWord {
                    text: String::new(),
                    bounds: Rect::NOTHING,
                    is_split: false,
                });
                open = true;
            }
            continue;
        }
        if accented && c == ' ' {
            continue;
        }
        if is_word_letter(c) && glyph.bounds.is_positive() {
            let fits = open
                && words.last().is_some_and(|w| {
                    let (a, b) = (w.bounds, bounds);
                    !a.is_positive()
                        || accented
                        || ((a.bottom() - b.bottom()).abs() < 0.15 * a.height()
                            && b.height() > 0.8 * a.height()
                            && b.height() < 1.25 * a.height())
                });
            if !fits {
                words.push(PrintedWord {
                    text: String::new(),
                    bounds: Rect::NOTHING,
                    is_split: false,
                });
            }
            let word = words.last_mut().unwrap();
            word.text.push(c);
            word.bounds |= bounds;
            open = true;
        } else {
            let is_hyphen = matches!(c, '-' | '\u{2}' | '\u{ad}' | '\u{2010}' | '\u{fffe}');
            if open && is_hyphen {
                let next = glyphs[i + 1..]
                    .iter()
                    .find(|g| is_word_letter(g.ch) && g.bounds.is_positive());
                let word = words.last_mut().unwrap();
                word.is_split =
                    next.is_some_and(|g| to_points(g.bounds).left() < word.bounds.left());
            }
            open = false;
            if is_sign(c) && glyph.bounds.is_positive() {
                words.push(PrintedWord {
                    text: c.into(),
                    bounds,
                    is_split: false,
                });
            }
        }
        accented = false;
    }
    words.retain(|w| !w.text.is_empty());
    words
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
    fn link_at(&self, pos: Pos2) -> Option<&Link> {
        let (rect, _, page) = self.displayed.iter().find(|(r, _, _)| r.contains(pos))?;
        let relative = ((pos - rect.min) / rect.size()).to_pos2();
        self.links
            .get(page)?
            .iter()
            .find(|link| link.bounds.contains(relative))
    }

    /// Shows where the link under the pointer leads and follows the one that was clicked.
    /// Alt+Left goes back to the page it came from.
    pub(super) fn links(&mut self, ui: &Ui, r: &Response) {
        if let Some(pos) = r.hover_pos()
            && self.press.is_none()
            && let Some(link) = self.link_at(pos)
        {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            if let LinkTarget::Web(address) = &link.target {
                r.clone().on_hover_text_at_pointer(address);
            }
        }
        let now = ui.input(|i| i.time);
        if let Some((_, due)) = &self.pressed_link
            && *due > now
        {
            let wait = std::time::Duration::from_secs_f64(due - now);
            ui.ctx().request_repaint_after(wait);
        } else {
            match self.pressed_link.take() {
                Some((LinkTarget::Page(target), _)) => {
                    self.left.push(self.position);
                    self.jump = Some(target);
                }
                Some((LinkTarget::Web(address), _)) if is_safe_address(&address) => {
                    ui.ctx().open_url(egui::OpenUrl::new_tab(address));
                }
                _ => {}
            }
        }
        let back = egui::KeyboardShortcut::new(egui::Modifiers::ALT, egui::Key::ArrowLeft);
        if r.has_focus()
            && ui.input_mut(|i| i.consume_shortcut(&back))
            && let Some(position) = self.left.pop()
        {
            self.jump = None;
            self.position = position;
            ui.ctx().request_repaint();
        }
    }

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
                                && !self.bar.is_some_and(|bar| bar.contains(pos))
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
                        self.pressed_link = self
                            .link_at(pos)
                            .map(|link| (link.target.clone(), input.time + LINK_DELAY));
                        if input.pointer.button_double_clicked(PointerButton::Primary)
                            && let Some((target, word)) = self.clicked_word(pos)
                        {
                            self.pressed_link = None;
                            self.selection = word.map(|(start, length)| {
                                ((target.page, start), (target.page, start + length - 1))
                            });
                            // The same glow of the text it leads to.
                            self.pulse = word.and_then(|(start, length)| {
                                let glyphs = self.text.get(&target.page)?;
                                let word = glyphs[start..start + length].iter();
                                let bounds = word.fold(Rect::NOTHING, |all, g| all.union(g.bounds));
                                Some((target.page, bounds, input.time))
                            });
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
                    .max(row_width(ui, tr("Shader"), tr("Aged paper")))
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
                let paper = if c.pdf_aged_paper {
                    tr("Aged paper")
                } else {
                    tr("Off")
                };
                if self.image.is_none() && row(ui, tr("Shader"), paper, None).clicked() {
                    action = Some(ViewerEvent::Action(PdfAction::Shader));
                }
                if let Some((a, b)) = self.selection
                    && row(ui, &s.pdf_copy, "", None).clicked()
                {
                    self.copy_selection(ui.ctx(), a, b);
                    ui.close();
                }
                if let Some((target, _)) = self.clicked_word(pos)
                    && row(ui, &s.source, "", None).clicked()
                {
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

    /// The point under the pointer and, when there is a word there, its characters.
    fn clicked_word(&self, pos: Pos2) -> Option<(Destination, Option<(usize, usize)>)> {
        let (rect, _, page) = self
            .displayed
            .iter()
            .find(|(rect, _, _)| rect.contains(pos))?;
        let size = *self.sizes.get(*page)?;
        let relative = ((pos - rect.min) / rect.size()).to_pos2();
        let word = self.text.get(page).and_then(|glyphs| {
            words(glyphs)
                .filter(|(bounds, _, _)| {
                    let reach = vec2(2. / size.x, 2. / size.y);
                    bounds.expand2(reach).contains(relative)
                })
                .min_by(|a, b| {
                    let distance = |r: Rect| r.distance_sq_to_pos(relative);
                    distance(a.0).total_cmp(&distance(b.0))
                })
        });
        Some((
            Destination {
                page: *page,
                point: (relative.to_vec2() * size).to_pos2(),
                bounds: None,
            },
            word.map(|(_, text, start)| (start, text.chars().count())),
        ))
    }
    pub fn navigate(&mut self, source: Option<PathBuf>, target: Destination) {
        self.set_source(source);
        self.changed = true;
        self.motion = 0.;
        self.menu = None;
        self.pulse = None;
        self.sync_message = None;
        self.jump = Some(target);
    }
    /// The step of this frame towards the place of a jump.
    pub(super) fn center_word(&mut self, ui: &Ui, area: Rect, continuous: bool) -> Vec2 {
        let Some(target) = &self.jump else {
            return Vec2::ZERO;
        };
        let Some(&size) = self.sizes.get(target.page) else {
            self.jump = None;
            return Vec2::ZERO;
        };
        let bounds = match target.bounds {
            Some(r) => Rect::from_min_max(
                (r.min.to_vec2() / size).to_pos2(),
                (r.max.to_vec2() / size).to_pos2(),
            ),
            None => {
                Rect::from_center_size((target.point.to_vec2() / size).to_pos2(), vec2(0.01, 0.015))
            }
        };
        ui.ctx().request_repaint();
        let zoom = self.position.zoom;
        if zoom <= 0. {
            // Not laid out yet.
            return Vec2::ZERO;
        }
        if !continuous && self.position.page != target.page {
            self.position.page = target.page;
            self.position.ratio = 0.;
        }
        let page = self.position.page;
        let width = if continuous {
            self.page_extent.x
        } else {
            size.x
        };
        let max_pan = ((width * zoom - area.width()) * 0.5).max(0.);
        let height = area.height();
        // The same limits of the layout: a place it never reaches would keep the page
        // moving.
        let (low, high) = self.scroll_range(page, zoom, height, continuous);
        let x = ((bounds.center().x - 0.5) * size.x * zoom).clamp(-max_pan, max_pan);
        let y = self.page_top(target.page, zoom, continuous) + bounds.center().y * size.y * zoom
            - height * 0.5;
        let now =
            self.page_top(page, zoom, continuous) + self.position.ratio * self.sizes[page].y * zoom;
        let delta = vec2(x - self.position.pan, y.clamp(low, high) - now);
        if delta.length() < 1. {
            self.pulse = Some((target.page, bounds, ui.input(|i| i.time)));
            self.jump = None;
            return delta;
        }
        let mut step = delta * (1. - (-19. * ui.input(|i| i.stable_dt)).exp());
        if delta.y.abs() > height {
            // A long way starts half a panel from the end.
            step.y = delta.y - height * 0.5 * delta.y.signum();
        }
        step
    }
    pub(super) fn paint_pulse(&mut self, ui: &Ui, painter: &egui::Painter, color: [u8; 4]) {
        let Some((page, bounds, time)) = self.pulse else {
            return;
        };
        let Some(glow) = crate::ui::widgets::jump_glow(ui.ctx(), ui.input(|i| i.time) - time)
        else {
            self.pulse = None;
            return;
        };
        if let Some((rect, _, _)) = self.displayed.iter().find(|(_, _, p)| *p == page) {
            let screen =
                RectTransform::from_to(Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)), *rect);
            let [r, g, b, a] = color;
            let color = Color32::from_rgba_unmultiplied(r, g, b, a).gamma_multiply(glow);
            let word = screen.transform_rect(bounds).expand(2.);
            painter.rect_filled(word, 3., color);
            let edge = Color32::from_rgb(r, g, b).gamma_multiply(glow);
            painter.rect_stroke(word, 3., (1.5, edge), egui::StrokeKind::Outside);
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
    let (target, word) = view.clicked_word(pos2(85., 76.)).unwrap();
    assert_eq!(word, Some((4, 3)));
    assert!((target.point - pos2(150., 112.)).length() < 0.01);
    let words = view.words_on(0).unwrap();
    let texts: Vec<_> = words.iter().map(|w| w.text.as_str()).collect();
    assert_eq!(texts, ["one", "two", "three"]);
    assert!(words[1].bounds.contains(target.point));
    // Outside any word, the point alone is still a target.
    assert_eq!(view.clicked_word(pos2(300., 400.)).unwrap().1, None);
}

#[test]
fn continuous_menu_value_has_a_separate_column() {
    for style in &crate::ui::styles::names() {
        let style = style.as_str();
        let ctx = Context::default();
        let c = Config {
            ui_style: style.into(),
            pdf_view_mode: "continuous".into(),
            ..Default::default()
        };
        crate::ui::styles::apply(&ctx, &c, egui::FontFamily::Monospace);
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
            assert!(view.inverse.take().is_some());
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

/// Reads the words of a page of a real document.
pub fn read_words(doc: &PdfDocument<'_>, page: usize) -> Arc<[PrintedWord]> {
    let size = doc.pages().get(page as PdfPageIndex).unwrap().page_size();
    let size = vec2(size.width().value, size.height().value);
    printed_words(&extract(doc, page).unwrap_or_default().0, size).into()
}

#[test]
fn a_link_waits_for_the_double_click_and_can_be_left() {
    let ctx = Context::default();
    let texture = ctx.load_texture(
        "page",
        egui::ColorImage::filled([2, 2], Color32::WHITE),
        Default::default(),
    );
    let area = Rect::from_min_size(Pos2::ZERO, vec2(100., 100.));
    let mut view = PdfView {
        displayed: vec![(area, texture, 0)],
        sizes: vec![vec2(100., 100.); 3],
        ..Default::default()
    };
    let target = Destination {
        page: 2,
        point: pos2(0., 50.),
        bounds: None,
    };
    let link = |target| Link {
        bounds: Rect::from_min_max(pos2(0.1, 0.1), pos2(0.3, 0.2)),
        target,
    };
    view.links
        .insert(0, vec![link(LinkTarget::Page(target.clone()))]);
    assert!(view.link_at(pos2(50., 50.)).is_none());
    let clicked = view.link_at(pos2(20., 15.)).unwrap().target.clone();
    view.pressed_link = Some((clicked, 0.3));
    let run = |view: &mut PdfView, time, events| {
        let input = egui::RawInput {
            screen_rect: Some(area),
            time: Some(time),
            events,
            ..Default::default()
        };
        ctx.run_ui(input, |ui| {
            let response = ui.interact(area, PdfView::id(), Sense::click_and_drag());
            response.request_focus();
            view.links(ui, &response);
        })
        .textures_delta
        .clear();
    };
    run(&mut view, 0.1, vec![]);
    assert!(view.jump.is_none());
    run(&mut view, 0.5, vec![]);
    assert_eq!(view.jump, Some(target));
    view.position.page = 2;
    let back = egui::Event::Key {
        key: egui::Key::ArrowLeft,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::ALT,
    };
    run(&mut view, 0.6, vec![back]);
    assert_eq!((view.position.page, view.jump.is_none()), (0, true));
    assert!(is_safe_address("HTTPS://example.org") && !is_safe_address("file:///etc/passwd"));
}

/// The window on top is painted first: a glow that asks for a frame after the other leaves
/// the window of the text without any, and the jump only appears there when it ends.
#[test]
fn the_glow_leaves_room_for_the_other_window() {
    let ctx = egui::Context::default();
    let mut view = PdfView::default();
    let mut wait = |time: f64| {
        view.pulse = Some((0, Rect::NOTHING, 0.));
        let input = egui::RawInput {
            time: Some(time),
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            view.paint_pulse(ui, &ui.painter().clone(), [255; 4]);
        });
        output.textures_delta.clear();
        output.viewport_output[&egui::ViewportId::ROOT].repaint_delay
    };
    // The first frames of a context are asked by egui itself.
    (0..3).for_each(|_| _ = wait(0.));
    assert!(wait(0.1) >= std::time::Duration::from_millis(500));
    let fading = wait(1.);
    assert!(fading >= std::time::Duration::from_millis(10), "{fading:?}");
    assert!(fading <= std::time::Duration::from_millis(40), "{fading:?}");
    assert!(wait(3.) > std::time::Duration::from_secs(1));
}
