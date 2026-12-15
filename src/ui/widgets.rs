pub use super::styles::Marker;
use super::styles::ButtonKind;
use egui::{Response, Shape, Stroke, Ui, vec2};

pub fn tab(ui: &mut Ui, palette: crate::theme::Palette, label: &str, active: bool) -> Response {
    tab_with_layout(ui, palette, label, active, |ui, button| ui.add(button))
}

/// A row of tabs on a track drawn by the active style.
pub fn tab_bar<R>(
    ui: &mut Ui,
    palette: crate::theme::Palette,
    body: impl FnOnce(&mut Ui) -> R,
) -> R {
    let behind = ui.painter().add(Shape::Noop);
    let inner = ui.horizontal(body);
    let rect = egui::Rect::from_x_y_ranges(
        ui.max_rect()
            .x_range()
            .intersection(ui.clip_rect().x_range()),
        inner.response.rect.y_range(),
    );
    let (style, _) = active_style(ui);
    style.paint_tab_track(ui.painter(), behind, rect, palette);
    inner.inner
}

pub fn tab_with_layout(
    ui: &mut Ui,
    palette: crate::theme::Palette,
    label: &str,
    active: bool,
    layout: impl FnOnce(&mut Ui, egui::Button<'static>) -> Response,
) -> Response {
    let (style, _) = active_style(ui);
    let text = style.tab_text(palette, active);
    let button = egui::Button::new(egui::RichText::new(label).strong().color(text))
        .selected(active)
        .fill(egui::Color32::TRANSPARENT)
        .stroke(Stroke::NONE)
        .corner_radius(0)
        .min_size(vec2(0., 21.));
    // The style paints the tab surface; the button only lays out its label.
    let behind = ui.painter().add(Shape::Noop);
    let saved = ui.visuals().selection.bg_fill;
    let hovered = ui.visuals().widgets.hovered.weak_bg_fill;
    let stroke = ui.visuals().widgets.hovered.bg_stroke;
    ui.visuals_mut().selection.bg_fill = egui::Color32::TRANSPARENT;
    ui.visuals_mut().widgets.hovered.weak_bg_fill = egui::Color32::TRANSPARENT;
    ui.visuals_mut().widgets.hovered.bg_stroke = Stroke::NONE;
    let response = layout(ui, button);
    ui.visuals_mut().selection.bg_fill = saved;
    ui.visuals_mut().widgets.hovered.weak_bg_fill = hovered;
    ui.visuals_mut().widgets.hovered.bg_stroke = stroke;
    style.paint_tab(
        ui.painter(),
        behind,
        response.rect,
        palette,
        active,
        response.hovered(),
    );
    response
}

/// Whether the active style hides tab close buttons until hover.
pub fn close_on_hover(ui: &Ui) -> bool {
    active_style(ui).0.close_on_hover()
}

const ACTIVE_STYLE: &str = "active_ui_style";

type ActiveStyle = (std::sync::Arc<dyn super::styles::UiStyle>, crate::theme::Palette);

/// Publishes the active style once per frame for widgets that get no `Config`.
pub fn sync_style(ctx: &egui::Context, c: &crate::config::Config) {
    let active: ActiveStyle = (super::styles::active(c), crate::theme::palette(c));
    ctx.data_mut(|d| d.insert_temp(egui::Id::new(ACTIVE_STYLE), active));
}

fn active_style(ui: &Ui) -> ActiveStyle {
    active_style_in(ui.ctx())
}

fn active_style_in(ctx: &egui::Context) -> ActiveStyle {
    ctx.data(|d| d.get_temp::<ActiveStyle>(egui::Id::new(ACTIVE_STYLE)))
        .unwrap_or_else(|| {
            let c = crate::config::Config::default();
            (super::styles::active(&c), crate::theme::palette(&c))
        })
}

pub fn pane_separator(ui: &Ui, edge: [egui::Pos2; 2], palette: crate::theme::Palette, width: f32) {
    ui.painter()
        .line_segment(edge, Stroke::new(width, palette.border));
}

pub fn splitter(ui: &Ui, id: egui::Id, grip: egui::Rect, cursor: egui::CursorIcon) {
    let response = ui.interact(grip, id, egui::Sense::drag());
    if response.hovered() || response.is_pointer_button_down_on() || ui.rect_contains_pointer(grip)
    {
        ui.ctx().set_cursor_icon(cursor);
    }
}

pub fn paint(ui: &Ui, center: egui::Pos2, state: Option<bool>) {
    let color = ui.visuals().selection.stroke.color;
    if active_style(ui).0.terminal_labels() {
        // A terminal has no circles: a cell-sized box, filled when on.
        let cell = egui::Rect::from_center_size(center, vec2(9., 9.));
        ui.painter()
            .rect_stroke(cell, 0., Stroke::new(1.2, color), egui::StrokeKind::Inside);
        match state {
            Some(true) => {
                ui.painter().rect_filled(cell.shrink(2.), 0., color);
            }
            None => {
                ui.painter().rect_filled(
                egui::Rect::from_min_max(cell.min + vec2(2., 2.), egui::pos2(center.x, cell.max.y - 2.)),
                    0.,
                    color,
                );
            }
            Some(false) => {}
        }
        return;
    }
    ui.painter()
        .circle_stroke(center, 4.5, Stroke::new(1.3, color));
    if state == Some(true) {
        ui.painter().circle_filled(center, 4.5, color);
    }
    if state.is_none() {
        let points = (0..=16)
            .map(|i| {
                center + egui::Vec2::angled(std::f32::consts::PI * (0.5 + i as f32 / 16.)) * 4.5
            })
            .collect();
        ui.painter()
            .add(Shape::convex_polygon(points, color, Stroke::NONE));
    }
}
/// A labelled boolean drawn by the active style (`[x]` or a sliding switch).
pub fn toggle(ui: &mut Ui, label: &str, value: &mut bool) {
    let (style, palette) = active_style(ui);
    if style.toggle(ui, palette, label, *value) {
        *value = !*value;
    }
}
pub fn tool(
    ui: &mut egui::Ui,
    c: &crate::config::Config,
    width: f32,
) -> (egui::Rect, egui::Response) {
    button_shape(ui, c, width, ButtonKind::Icon, false)
}
fn button_shape(
    ui: &mut egui::Ui,
    c: &crate::config::Config,
    width: f32,
    kind: ButtonKind,
    selected: bool,
) -> (egui::Rect, egui::Response) {
    let p = crate::theme::palette(c);
    let (rect, r) = ui.allocate_exact_size(
        egui::vec2(width, c.ui_font_size * 1.4),
        egui::Sense::click(),
    );
    super::styles::active(c).paint_button(ui.painter(), rect, p, c, kind, r.hovered(), selected);
    (rect, r)
}
pub fn dropdown_button(ui: &mut Ui, text: &str, width: f32) -> Response {
    let button = ui.add_sized([width, ui.spacing().interact_size.y], egui::Button::new(""));
    button
        .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), text));
    let color = ui.style().interact(&button).text_color();
    let mut text_rect = button.rect.shrink2(vec2(8., 0.));
    text_rect.max.x -= 14.;
    let mut job = egui::text::LayoutJob::simple(
        text.into(),
        egui::TextStyle::Button.resolve(ui.style()),
        color,
        text_rect.width().max(0.),
    );
    job.wrap.max_rows = 1;
    let galley = ui.painter().layout_job(job);
    let height = galley.size().y;
    ui.painter().with_clip_rect(text_rect).galley(
        text_rect.left_center() - vec2(0., height * 0.5),
        galley,
        color,
    );
    let tip = button.rect.right_center() - vec2(10., -2.);
    ui.painter().add(Shape::line(
        vec![tip + vec2(-4., -4.), tip, tip + vec2(4., -4.)],
        Stroke::new(1.3, color),
    ));
    button
}

pub fn glyph(ui: &Ui, points: Vec<egui::Pos2>, color: egui::Color32, filled: bool) {
    ui.painter().add(if filled {
        Shape::convex_polygon(points, color, Stroke::NONE)
    } else {
        Shape::closed_line(points, Stroke::new(1.3, color))
    });
}

pub fn info_badge(ui: &mut Ui, c: &crate::config::Config, label: &str, help: &str) -> bool {
    let palette = crate::theme::palette(c);
    let width = ui
        .painter()
        .layout_no_wrap(
            label.into(),
            egui::TextStyle::Small.resolve(ui.style()),
            palette.muted,
        )
        .size()
        .x
        .max(14.);
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(width + 10., c.ui_font_size * 1.4),
        egui::Sense::click(),
    );
    super::styles::active(c).paint_info(ui.painter(), rect, palette, response.hovered());
    let id = response.id.with("expanded");
    let mut expanded = ui.data(|data| data.get_temp::<bool>(id).unwrap_or(false));
    if response.clicked() {
        expanded = !expanded;
        ui.data_mut(|data| data.insert_temp(id, expanded));
    }
    if !expanded {
        response.on_hover_text(help);
    }
    expanded
}

pub fn tool_text(ui: &mut Ui, c: &crate::config::Config, label: &str) -> Response {
    choice_button(ui, c, label, false)
}

/// The main action of a dialog (`Save`, `Send`, `Confirm`).
pub fn primary(ui: &mut Ui, c: &crate::config::Config, label: &str) -> Response {
    text_button(ui, c, label, ButtonKind::Primary, false)
}

pub fn choice_button(
    ui: &mut Ui,
    c: &crate::config::Config,
    label: &str,
    selected: bool,
) -> Response {
    text_button(ui, c, label, ButtonKind::Secondary, selected)
}

fn text_button(
    ui: &mut Ui,
    c: &crate::config::Config,
    label: &str,
    kind: ButtonKind,
    selected: bool,
) -> Response {
    let style = super::styles::active(c);
    let color = style.button_text(crate::theme::palette(c), kind);
    let text = ui.painter().layout_no_wrap(
        style.button_label(label),
        egui::TextStyle::Button.resolve(ui.style()),
        color,
    );
    let (rect, response) = button_shape(ui, c, text.size().x + 14., kind, selected);
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), label)
    });
    ui.painter()
        .galley(rect.center() - text.size() * 0.5, text, color);
    response
}

pub fn marker(
    painter: &egui::Painter,
    control: &Response,
    config: &crate::config::Config,
    kind: Marker,
) {
    let p = crate::theme::palette(config);
    super::styles::active(config).paint_marker(painter, control.rect, p, kind, control.hovered());
}
pub fn diagnostics(
    ui: &mut Ui,
    c: &crate::config::Config,
    s: &crate::i18n::Strings,
    errors: usize,
    warnings: usize,
) -> Response {
    if c.toolbar_style == "ascii" {
        return tool_text(
            ui,
            c,
            &s.ascii_counts
                .replace("{errors}", &errors.to_string())
                .replace("{warnings}", &warnings.to_string()),
        );
    }
    let accent = crate::theme::palette(c).accent;
    let size = c.ui_font_size;
    let labels = [errors, warnings].map(|n| {
        ui.painter()
            .layout_no_wrap(n.to_string(), egui::FontId::monospace(size), accent)
    });
    let (rect, response) = tool(ui, c, labels[0].size().x + labels[1].size().x + size * 3.8);
    let mut center = rect.left_center() + vec2(size, 0.);
    let filled = c.toolbar_style == "filled";
    let mark = if filled {
        crate::theme::palette(c).bg
    } else {
        accent
    };
    let stroke = Stroke::new(1.3, mark);
    for (i, label) in labels.into_iter().enumerate() {
        let p = |x, y| center + vec2(x, y) * size;
        if i == 0 {
            if filled {
                ui.painter().circle_filled(center, size * 0.46, accent);
            } else {
                ui.painter().circle_stroke(center, size * 0.46, stroke);
            }
            for sign in [-1., 1.] {
                ui.painter()
                    .line_segment([p(-0.19, -0.19 * sign), p(0.19, 0.19 * sign)], stroke);
            }
        } else {
            glyph(
                ui,
                vec![p(0., -0.51), p(-0.52, 0.42), p(0.52, 0.42)],
                accent,
                filled,
            );
            ui.painter()
                .line_segment([p(0., -0.16), p(0., 0.1)], stroke);
            ui.painter().circle_filled(p(0., 0.26), 0.8, mark);
        }
        let width = label.size().x;
        ui.painter()
            .galley(p(0.78, 0.) - vec2(0., label.size().y * 0.5), label, accent);
        center.x += width + size * 1.9;
    }
    response
}
pub fn row(ui: &mut Ui, label: &str, chord: &str, state: Option<Option<bool>>) -> egui::Response {
    let font = egui::TextStyle::Button.resolve(ui.style());
    let (rect, r) = row_rect(ui, &font);
    let highlighted = r.hovered() || r.has_focus();
    let (style, palette) = active_style(ui);
    let look = style.paint_row(ui.painter(), rect, palette, highlighted, false, state);
    ui.painter().text(
        rect.left_center() + egui::vec2(look.inset, 0.),
        egui::Align2::LEFT_CENTER,
        label,
        font.clone(),
        look.text,
    );
    if !chord.is_empty() {
        let color = if highlighted && look.text != palette.fg {
            look.text
        } else {
            ui.visuals().weak_text_color()
        };
        ui.painter().text(
            rect.right_center() - egui::vec2(7., 0.),
            egui::Align2::RIGHT_CENTER,
            chord,
            font,
            color,
        );
    }
    r
}

fn row_rect(ui: &mut Ui, font: &egui::FontId) -> (egui::Rect, Response) {
    let size = ui.available_width();
    ui.allocate_exact_size(
        egui::vec2(size, font.size.max(16.) + 8.),
        egui::Sense::click(),
    )
}

/// One dropdown option; `selected` marks the current value.
pub fn option_row(ui: &mut Ui, label: &str, selected: bool, highlighted: bool) -> Response {
    let font = egui::TextStyle::Button.resolve(ui.style());
    let (rect, r) = row_rect(ui, &font);
    let (style, palette) = active_style(ui);
    let look = style.paint_row(ui.painter(), rect, palette, highlighted, selected, None);
    ui.painter().text(
        rect.left_center() + egui::vec2(look.inset, 0.),
        egui::Align2::LEFT_CENTER,
        label,
        font,
        look.text,
    );
    r.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, selected, label));
    r
}

/// A dropdown list drawn by the active style for `button`, navigable with the
/// mouse and with Up/Down/Enter. Returns the chosen index.
pub fn options_popup(
    button: &Response,
    title: &str,
    labels: &[&str],
    selected: Option<usize>,
    width: f32,
) -> Option<usize> {
    let ctx = button.ctx.clone();
    let (style, palette) = active_style_in(&ctx);
    let cursor_id = button.id.with("options_cursor");
    let last = labels.len().saturating_sub(1);
    let mut chosen = None;
    let popup = egui::Popup::menu(button)
        .width(width)
        .frame(style.popup_frame(&ctx.global_style(), palette))
        .show(|ui| {
            let mut cursor = ui
                .data(|d| d.get_temp::<usize>(cursor_id))
                .unwrap_or(selected.unwrap_or(0))
                .min(last);
            let (up, down, enter) = ui.input_mut(|i| {
                (
                    i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp),
                    i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown),
                    i.consume_key(egui::Modifiers::NONE, egui::Key::Enter),
                )
            });
            if up {
                cursor = cursor.saturating_sub(1);
            }
            if down {
                cursor = (cursor + 1).min(last);
            }
            let moved = ui.input(|i| i.pointer.delta() != egui::Vec2::ZERO);
            let inner = (width - ui.spacing().menu_margin.sum().x - 2.).max(40.);
            ui.set_width(inner);
            egui::ScrollArea::vertical().max_height(240.).show(ui, |ui| {
                ui.set_width((inner - 12.).max(32.));
                for (index, label) in labels.iter().enumerate() {
                    let row = option_row(ui, label, selected == Some(index), index == cursor);
                    if row.hovered() && moved {
                        cursor = index;
                    }
                    if (up || down) && index == cursor {
                        row.scroll_to_me(None);
                    }
                    if row.clicked() || enter && index == cursor {
                        chosen = Some(index);
                        ui.close();
                    }
                }
            });
            ui.data_mut(|d| d.insert_temp(cursor_id, cursor));
        });
    match popup {
        Some(open) => {
            // Keys belong to the list while it is open, not to the button.
            ctx.memory_mut(|m| m.surrender_focus(button.id));
            let painter = ctx.layer_painter(open.response.layer_id);
            style.popup_title(&painter, open.response.rect, palette, title);
        }
        None => ctx.data_mut(|d| d.remove::<usize>(cursor_id)),
    }
    chosen
}

pub fn label_width<'a>(ui: &Ui, labels: impl Iterator<Item = &'a str>, padding: f32) -> f32 {
    let font = egui::TextStyle::Button.resolve(ui.style());
    labels
        .map(|name| {
            ui.painter()
                .layout_no_wrap(name.into(), font.clone(), ui.visuals().text_color())
                .size()
                .x
                + padding
        })
        .fold(0., f32::max)
        .ceil()
}
pub fn popup_width(ui: &mut Ui, labels: &[&str]) {
    ui.set_width(label_width(ui, labels.iter().copied(), 22.));
}
pub fn item(ui: &mut Ui, label: &str) -> Response {
    row(ui, label, "", None)
}

#[test]
fn popup_row_accepts_clicks_at_the_far_edge() {
    use egui::{Context, Event, PointerButton, RawInput};
    let ctx = Context::default();
    let mut rect = egui::Rect::NOTHING;
    let mut clicked = false;
    let mut run = |events| {
        ctx.run_ui(
            RawInput {
                events,
                ..Default::default()
            },
            |ui| {
                ui.set_width(340.);
                let response = item(ui, &crate::i18n::Strings::default().save);
                rect = response.rect;
                clicked = response.clicked();
            },
        )
        .textures_delta
        .clear();
        (rect, clicked)
    };
    let (bounds, _) = run(vec![]);
    assert_eq!(bounds.width(), 340.);
    let pos = bounds.right_center() - vec2(2., 0.);
    let button = |pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    assert!(run(vec![Event::PointerMoved(pos), button(true), button(false)]).1);
}

#[derive(Default)]
pub struct Models {
    models: std::collections::BTreeMap<String, bool>,
    pending: Option<std::sync::mpsc::Receiver<Option<std::collections::BTreeMap<String, bool>>>>,
    source: String,
    enabled: bool,
}
impl Models {
    pub fn refresh(&mut self, ctx: &egui::Context, c: &crate::config::Config) {
        self.source = c.ai_base_url.clone();
        self.enabled = c.ai_enabled;
        self.models.clear();
        self.pending = None;
        if self.source.trim().is_empty() {
            return;
        }
        let url = self.source.clone();
        let key = c.ai_api_key.clone();
        self.pending = Some(crate::integrations::background(ctx, move || {
            crate::integrations::ai::fetch_available_models(&url, &key)
        }));
    }
    pub fn selector(
        &mut self,
        ui: &mut Ui,
        c: &crate::config::Config,
        s: &crate::i18n::Strings,
        model: &mut String,
        width: f32,
    ) -> bool {
        if self.source != c.ai_base_url {
            self.models.clear();
            self.pending = None;
            self.source = c.ai_base_url.clone();
        }
        if c.ai_enabled && !self.enabled {
            self.refresh(ui.ctx(), c);
        }
        self.enabled = c.ai_enabled;
        if let Some(rx) = &self.pending
            && let Ok(models) = rx.try_recv()
        {
            self.models = models.unwrap_or_default();
            self.pending = None;
        }
        let refresh_width = label_width(ui, [s.ai_refresh.as_str()].into_iter(), 16.);
        let width = (width - refresh_width - ui.spacing().item_spacing.x).max(24.);
        let badge = |id: &str, free: Option<bool>| {
            let stats = crate::integrations::ai::usage(id);
            let n = stats.prompt_tokens + stats.completion_tokens;
            let tokens = if n >= 1000 {
                format!("{:.1}k", n as f64 / 1000.)
            } else {
                n.to_string()
            };
            let detail = if free.unwrap_or(stats.is_free) {
                s.ai_free.clone()
            } else if let (Some(left), Some(limit)) =
                (stats.rate_limit_remaining, stats.rate_limit_limit)
            {
                s.ai_left
                    .replace("{remaining}", &left.to_string())
                    .replace("{limit}", &limit.to_string())
            } else {
                s.ai_daily.clone()
            };
            format!(
                "{}  {}",
                id,
                detail
                    .replace("{tokens}", &tokens)
                    .replace("{n}", &stats.requests.to_string())
            )
        };
        let label = badge(model, self.models.get(model).copied());
        let button = dropdown_button(ui, &label, width).on_hover_text(&label);
        let mut changed = false;
        egui::Popup::menu(&button)
            .width(420_f32.min(ui.ctx().content_rect().width() - 24.))
            .show(|ui| {
                if self.pending.is_some() {
                    ui.weak(&s.ai_loading);
                } else if self.models.is_empty() {
                    ui.weak(&s.ai_offline);
                }
                ui.label(&s.ai_custom);
                changed |= ui
                    .add(egui::TextEdit::singleline(model).desired_width(f32::INFINITY))
                    .changed();
                let height = ui.text_style_height(&egui::TextStyle::Button).max(16.) + 8.;
                egui::ScrollArea::vertical().max_height(220.).show_rows(
                    ui,
                    height,
                    self.models.len(),
                    |ui, range| {
                        for (id, free) in self.models.iter().skip(range.start).take(range.len()) {
                            let name = badge(id, Some(*free));
                            if ui
                                .add_sized(
                                    [ui.available_width(), height],
                                    egui::Label::new(&name)
                                        .truncate()
                                        .sense(egui::Sense::click())
                                        .selectable(false),
                                )
                                .on_hover_text(&name)
                                .clicked()
                            {
                                *model = id.clone();
                                changed = true;
                                ui.close();
                            }
                        }
                    },
                );
            });
        if tool_text(ui, c, &s.ai_refresh).clicked() {
            self.refresh(ui.ctx(), c);
        }
        changed
    }
}

pub fn hover_scrollbar(ui: &mut Ui, width: f32) {
    let scroll = &mut ui.spacing_mut().scroll;
    scroll.floating = true;
    scroll.floating_allocated_width = 0.;
    scroll.bar_width = width;
    scroll.floating_width = width;
    scroll.dormant_background_opacity = 0.;
    scroll.dormant_handle_opacity = 0.;
    scroll.active_handle_opacity = 0.;
    scroll.active_background_opacity = 0.;
    scroll.interact_handle_opacity = 1.;
}

// Paint each background pixel once, leaving the vertically ordered cutouts transparent.
pub fn background_around(
    mut area: egui::Rect,
    holes: impl IntoIterator<Item = egui::Rect>,
    color: egui::Color32,
) -> Shape {
    let mut shapes = Vec::new();
    let mut fill = |rect: egui::Rect| {
        if rect.is_positive() {
            shapes.push(Shape::rect_filled(rect, 0., color));
        }
    };
    for hole in holes {
        let hole = area.intersect(hole);
        if !hole.is_positive() {
            continue;
        }
        let (top, rest) = area.split_top_bottom_at_y(hole.top());
        let (row, bottom) = rest.split_top_bottom_at_y(hole.bottom());
        fill(top);
        fill(row.split_left_right_at_x(hole.left()).0);
        fill(row.split_left_right_at_x(hole.right()).1);
        area = bottom;
    }
    fill(area);
    Shape::Vec(shapes)
}
