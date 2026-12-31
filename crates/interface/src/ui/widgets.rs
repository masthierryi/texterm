//! The small pieces of the interface: lines, switches, fields, tabs, menus.
//!
//! The idea: each piece exists once, with its measure coming from the font of the
//! interface and its drawing from the style in use; two screens with the same piece are
//! equal without agreeing. In: the text and the state. Out: the response of egui.
use super::styles::ButtonKind;
pub use super::styles::Marker;
use crate::i18n::tr;
use crate::modules::Module;
use egui::{Response, Shape, Stroke, Ui, vec2};

pub fn tab(ui: &mut Ui, palette: crate::theme::Palette, label: &str, active: bool) -> Response {
    tab_with_layout(ui, palette, label, active, |ui, button| ui.add(button))
}

/// A line of tabs over the strip the active style draws.
pub fn tab_bar<R>(
    ui: &mut Ui,
    palette: crate::theme::Palette,
    body: impl FnOnce(&mut Ui) -> R,
) -> R {
    let behind = ui.painter().add(Shape::Noop);
    take_active_tab(ui.ctx());
    let inner = ui.horizontal(body);
    let rect = egui::Rect::from_x_y_ranges(
        ui.max_rect()
            .x_range()
            .intersection(ui.clip_rect().x_range()),
        inner.response.rect.y_range(),
    );
    let (style, _) = active_style(ui);
    let active = take_active_tab(ui.ctx());
    style.paint_tab_track(ui.painter(), behind, rect, palette, active, 0);
    inner.inner
}

const ACTIVE_TAB: &str = "active_tab_rect";

/// The rectangle of the open tab laid out since the last call, if there was one.
pub fn take_active_tab(ctx: &egui::Context) -> Option<egui::Rect> {
    let id = egui::Id::new(ACTIVE_TAB);
    ctx.data_mut(|d| {
        let rect = d.get_temp::<egui::Rect>(id);
        d.remove::<egui::Rect>(id);
        rect
    })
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
    let label = egui::RichText::new(label).color(text);
    let label = if style.skin().look().detail.are_tabs_small {
        label.small()
    } else {
        label.strong()
    };
    let button = egui::Button::new(label)
        .selected(active)
        .fill(egui::Color32::TRANSPARENT)
        .stroke(Stroke::NONE)
        .corner_radius(0)
        .min_size(vec2(0., row_height(ui)));
    // The style paints the tab; the button only lays out the name.
    let behind = ui.painter().add(Shape::Noop);
    let saved_widgets = ui.visuals().widgets.clone();
    let mut resting = saved_widgets.inactive;
    resting.expansion = 0.;
    resting.bg_stroke = Stroke::NONE;
    resting.weak_bg_fill = egui::Color32::TRANSPARENT;
    let w = &mut ui.visuals_mut().widgets;
    w.inactive = resting;
    w.hovered = resting;
    w.active = resting;
    w.open = resting;
    let saved = ui.visuals().selection.bg_fill;
    ui.visuals_mut().selection.bg_fill = egui::Color32::TRANSPARENT;
    let response = layout(ui, button);
    ui.visuals_mut().selection.bg_fill = saved;
    ui.visuals_mut().widgets = saved_widgets;
    style.paint_tab(
        ui.painter(),
        behind,
        response.rect,
        palette,
        active,
        response.hovered(),
    );
    if active {
        let visible = response.rect.intersect(ui.clip_rect());
        ui.data_mut(|d| d.insert_temp(egui::Id::new(ACTIVE_TAB), visible));
    }
    response
}

const ACTIVE_STYLE: &str = "active_ui_style";
const ROW_HEIGHT: &str = "active_row_height";

type ActiveStyle = (std::sync::Arc<super::styles::Style>, crate::theme::Palette);

/// Publishes the active style once for each frame, for the pieces that do not receive
/// `Config`.
pub fn sync_style(ctx: &egui::Context, c: &crate::config::Config) {
    let style = super::styles::active(c);
    let row = style.row_height(c);
    let active: ActiveStyle = (style, crate::theme::palette(c));
    ctx.data_mut(|d| {
        d.insert_temp(egui::Id::new(ACTIVE_STYLE), active);
        d.insert_temp(egui::Id::new(ROW_HEIGHT), row);
    });
}

/// The single line height of the active style: menu, tabs, tree, status line, buttons,
/// lists and settings.
pub fn row_height(ui: &Ui) -> f32 {
    row_height_in(ui.ctx())
}

pub fn row_height_in(ctx: &egui::Context) -> f32 {
    ctx.data(|d| d.get_temp::<f32>(egui::Id::new(ROW_HEIGHT)))
        .unwrap_or_else(|| {
            let c = crate::config::Config::default();
            super::styles::active(&c).row_height(&c)
        })
}

pub fn active_style(ui: &Ui) -> ActiveStyle {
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

/// A small indicator of on inside a button, with the left edge near `center`; gives back
/// where it ends.
pub fn paint(ui: &Ui, center: egui::Pos2, state: Option<bool>) -> f32 {
    let color = ui.visuals().selection.stroke.color;
    let (style, palette) = active_style(ui);
    if style.is_terminal() {
        // The same `[x]` / `[ ]` of the settings and of the menus.
        let look = style.row_look(palette, false, false, Some(state));
        let rect = ui.painter().text(
            center - vec2(4., 0.),
            egui::Align2::LEFT_CENTER,
            look.mark,
            egui::TextStyle::Button.resolve(ui.style()),
            look.mark_color,
        );
        return rect.right();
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
    center.x + 4.5
}
/// A yes or no with a name, drawn by the active style (`[x]` or a switch).
pub fn toggle(ui: &mut Ui, label: &str, value: &mut bool) {
    let (style, palette) = active_style(ui);
    // In a window with an ink of its own, the name uses it.
    let palette = crate::theme::Palette {
        fg: ui.visuals().text_color(),
        ..palette
    };
    if style.toggle(ui, palette, tr(label), *value) {
        *value = !*value;
    }
}
pub fn auto_compile(ui: &mut Ui, s: &crate::i18n::Strings, armed: &mut bool, auto_save: bool) {
    toggle(ui, &s.compile_on_save, armed);
    if *armed && !auto_save {
        ui.label(
            egui::RichText::new(tr("Auto-Save is off — runs on manual save (Ctrl+S)."))
                .small()
                .weak(),
        );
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
    let style = super::styles::active(c);
    let padding = if kind == ButtonKind::Icon {
        style.icon_padding()
    } else {
        0.
    };
    let (rect, r) = ui.allocate_exact_size(
        egui::vec2(width + padding, style.row_height(c)),
        egui::Sense::click(),
    );
    style.paint_button(ui.painter(), rect, p, c, kind, r.hovered(), selected);
    (rect, r)
}
/// The button of a list: filled, without an outline, with the arrow at the right.
pub fn dropdown_button(ui: &mut Ui, text: &str, width: f32) -> Response {
    let text = tr(text);
    let (style, p) = active_style(ui);
    let mut button = egui::Button::new("").fill(ui.visuals().extreme_bg_color.to_opaque());
    if !style.is_terminal() {
        button = button.fill(p.raised).stroke(Stroke::NONE);
    }
    let button = ui.add_sized([width, ui.spacing().interact_size.y], button);
    button
        .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), text));
    let is_lit = button.has_focus() || button.hovered();
    if !style.is_terminal() {
        let is_light = ui.visuals().text_color() != p.fg || !p.is_dark();
        let is_down = button.is_pointer_button_down_on();
        let brush = super::styles::graphic::Brush {
            painter: ui.painter(),
            p,
        };
        let skin = style.skin();
        skin.dropdown(brush, button.rect, is_light, is_down, is_lit);
    }
    let color = ui.style().interact(&button).text_color();
    let mut text_rect = button.rect.shrink2(vec2(10., 0.));
    text_rect.max.x -= 16.;
    let mut job = egui::text::LayoutJob::simple(
        text.into(),
        egui::TextStyle::Body.resolve(ui.style()),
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
    let arrow = button.rect.right_center() - vec2(14., 0.);
    let arrow = egui::Rect::from_center_size(arrow, vec2(16., 16.));
    let ink = match style.skin().look().detail.has_own_ink {
        true => color,
        false => p.soft,
    };
    super::icons::paint(ui.painter(), arrow, "down", 16., ink);
    button
}

/// A value between two limits: the track stops around the handle, which is hollow. The
/// arrows of the keyboard move a hundredth of the range, or one unit.
pub fn slider<T: egui::emath::Numeric>(
    ui: &mut Ui,
    value: &mut T,
    range: std::ops::RangeInclusive<T>,
    width: f32,
) -> Response {
    let (style, p) = active_style(ui);
    let size = vec2(width, ui.spacing().interact_size.y);
    let (rect, mut response) = ui.allocate_exact_size(size, egui::Sense::click_and_drag());
    let (low, high) = (range.start().to_f64(), range.end().to_f64());
    let track = rect.shrink2(vec2(7., 0.)).x_range();
    let old = value.to_f64();
    let mut new = old;
    if let Some(pointer) = response.interact_pointer_pos() {
        let share = f64::from((pointer.x - track.min) / track.span());
        new = low + share.clamp(0., 1.) * (high - low);
    }
    if response.has_focus() {
        let step = if T::INTEGRAL { 1. } else { (high - low) / 100. };
        let keys = |key| ui.input(|i| i.num_presses(key)) as f64;
        new += step * (keys(egui::Key::ArrowRight) - keys(egui::Key::ArrowLeft));
    }
    if T::INTEGRAL {
        new = new.round();
    }
    new = new.clamp(low, high);
    if new != old {
        *value = T::from_f64(new);
        response.mark_changed();
    }
    let share = ((new - low) / (high - low)).clamp(0., 1.) as f32;
    let x = track.min + track.span() * share;
    let is_lit = response.hovered() || response.dragged() || response.has_focus();
    let brush = super::styles::graphic::Brush {
        painter: ui.painter(),
        p,
    };
    let place = egui::Rect::from_x_y_ranges(track, rect.y_range());
    if style.is_terminal() {
        super::styles::graphic::plain_slider(brush, place, x, is_lit, 0.);
    } else {
        style.skin().slider(brush, place, x, is_lit);
    }
    response.widget_info(|| egui::WidgetInfo::slider(ui.is_enabled(), new, ""));
    response
}

/// How much `word` takes in a line.
pub fn word_width(ui: &Ui, c: &crate::config::Config, text: &str) -> f32 {
    let font = egui::FontId::monospace(c.ui_font_size);
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font, egui::Color32::WHITE);
    galley.size().x + c.ui_font_size * 0.8
}

/// A word that can be clicked, which is how the terminal writes a button in a line.
pub fn word(ui: &mut Ui, c: &crate::config::Config, text: &str, color: egui::Color32) -> Response {
    let font = egui::FontId::monospace(c.ui_font_size);
    let color = if ui.is_enabled() {
        color
    } else {
        color.gamma_multiply(0.4)
    };
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font, color);
    let height = super::styles::active(c).row_height(c);
    let size = vec2(galley.size().x + c.ui_font_size * 0.8, height);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    if response.hovered() {
        let fill = crate::theme::palette(c).fg.gamma_multiply(0.1);
        ui.painter().rect_filled(rect, 0., fill);
    }
    let at = rect.center() - galley.size() * 0.5;
    ui.painter().galley(at, galley, color);
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), text.trim())
    });
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn info_badge(ui: &mut Ui, c: &crate::config::Config, label: &str, help: &str) -> bool {
    let (label, help) = (tr(label), tr(help));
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
        egui::vec2(width + 10., super::styles::active(c).row_height(c)),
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
        response.on_hover_text(egui::RichText::new(help).color(palette.muted));
    }
    expanded
}

/// A file and what changed in it. The whole line is the button; `action` says, in the
/// hint, what the click does.
pub fn file_row(
    ui: &mut Ui,
    c: &crate::config::Config,
    path: &str,
    metadata: &str,
    action: &str,
) -> bool {
    let p = crate::theme::palette(c);
    let size = egui::vec2(ui.available_width(), row_height(ui));
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    if response.hovered() || response.has_focus() {
        let fill = p.bg.lerp_to_gamma(p.fg, 0.08);
        let radius = super::styles::active(c).button_radius(c).min(6);
        ui.painter().rect_filled(rect, radius, fill);
    }
    let font = egui::TextStyle::Small.resolve(ui.style());
    let mut job = egui::text::LayoutJob::default();
    for (i, word) in tr(metadata).split(' ').enumerate() {
        let color = match word.chars().next() {
            Some('+') => p.success,
            Some('-') => p.error,
            _ => p.muted,
        };
        let format = egui::TextFormat::simple(font.clone(), color);
        job.append(word, if i == 0 { 0. } else { 4. }, format);
    }
    job.wrap = egui::text::TextWrapping::truncate_at_width(size.x * 0.6);
    let facts = ui.painter().layout_job(job);
    let left = rect.left() + 8.;
    let right = rect.right() - 8. - facts.size().x;
    let middle = |height: f32| rect.center().y - height / 2.;
    let mut name = egui::text::LayoutJob::simple_singleline(
        path.replace(['\r', '\n'], " "),
        egui::TextStyle::Body.resolve(ui.style()),
        p.fg,
    );
    name.wrap = egui::text::TextWrapping::truncate_at_width((right - left - 12.).max(0.));
    let name = ui.painter().layout_job(name);
    let place = egui::pos2(left, middle(name.size().y));
    ui.painter().galley(place, name, p.fg);
    let place = egui::pos2(right, middle(facts.size().y));
    ui.painter().galley(place, facts, p.muted);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, tr(action)));
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(format!("{path}\n{}", tr(action)))
        .clicked()
}

/// A field of one line, as tall as a line of the style: the same in every window.
pub fn field<'t>(ui: &Ui, text: &'t mut dyn egui::TextBuffer) -> egui::TextEdit<'t> {
    let spare = row_height(ui) - ui.text_style_height(&egui::TextStyle::Body);
    let side = if active_style(ui).0.is_terminal() {
        4.
    } else {
        8.
    };
    egui::TextEdit::singleline(text).margin(egui::vec2(side, (spare / 2.).max(2.)))
}

/// A field with a path. The name of the person in it appears only while it is edited.
pub fn path_field(
    ui: &mut Ui,
    name: &str,
    path: &mut String,
    look: impl for<'t> FnOnce(egui::TextEdit<'t>) -> egui::TextEdit<'t>,
) -> Response {
    let is_edited = ui.memory(|m| m.has_focus(ui.make_persistent_id(name)));
    let shown = crate::privacy::shown(&*path);
    let mut read_only = shown.as_str();
    let text: &mut dyn egui::TextBuffer = match is_edited {
        true => path,
        false => &mut read_only,
    };
    let edit = look(field(ui, text)).id_salt(name);
    ui.add(edit)
}

fn visibility_label(visible: bool) -> &'static str {
    if visible { "Hide" } else { "Show" }
}

pub fn visibility_width(ui: &Ui, c: &crate::config::Config, visible: bool) -> f32 {
    let style = super::styles::active(c);
    if style.is_terminal() {
        tool_width(ui, c, visibility_label(visible))
    } else {
        25. + style.icon_padding()
    }
}

pub fn visibility_button(ui: &mut Ui, c: &crate::config::Config, visible: bool) -> Response {
    let label = visibility_label(visible);
    if super::styles::active(c).is_terminal() {
        return tool_text(ui, c, label);
    }
    let (rect, button) = tool(ui, c, 25.);
    let stroke = (1., crate::theme::palette(c).accent);
    let center = rect.center();
    ui.painter().add(egui::epaint::EllipseShape::stroke(
        center,
        egui::vec2(7., 4.),
        stroke,
    ));
    ui.painter().circle_filled(center, 2., stroke.1);
    if visible {
        let delta = egui::vec2(7., -6.);
        ui.painter()
            .line_segment([center - delta, center + delta], stroke);
    }
    button.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), label)
    });
    button
}

pub fn tool_width(ui: &Ui, c: &crate::config::Config, label: &str) -> f32 {
    let style = super::styles::active(c);
    let text = style.button_label(tr(label));
    label_width(ui, [text.as_str()].into_iter(), style.button_margin())
}
pub fn tool_text(ui: &mut Ui, c: &crate::config::Config, label: &str) -> Response {
    choice_button(ui, c, label, false)
}

/// The main action of a window (`Save`, `Send`, `Confirm`).
pub fn primary(ui: &mut Ui, c: &crate::config::Config, label: &str) -> Response {
    text_button(ui, c, label, ButtonKind::Primary, false, None)
}

pub fn choice_button(
    ui: &mut Ui,
    c: &crate::config::Config,
    label: &str,
    selected: bool,
) -> Response {
    tinted_choice_button(ui, c, label, selected, None)
}

pub fn tinted_choice_button(
    ui: &mut Ui,
    c: &crate::config::Config,
    label: &str,
    selected: bool,
    tint: Option<egui::Color32>,
) -> Response {
    text_button(ui, c, label, ButtonKind::Secondary, selected, tint)
}

fn text_button(
    ui: &mut Ui,
    c: &crate::config::Config,
    label: &str,
    kind: ButtonKind,
    selected: bool,
    tint: Option<egui::Color32>,
) -> Response {
    let label = tr(label);
    let style = super::styles::active(c);
    let color = style.button_text(crate::theme::palette(c), kind);
    let text = ui.painter().layout_no_wrap(
        style.button_label(label),
        egui::TextStyle::Button.resolve(ui.style()),
        color,
    );
    let (rect, response) =
        button_shape(ui, c, text.size().x + style.button_margin(), kind, selected);
    if let Some(color) = tint {
        ui.painter().rect_stroke(
            rect,
            style.button_radius(c),
            (1., color),
            egui::StrokeKind::Inside,
        );
    }
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), label)
    });
    ui.painter().galley(
        rect.center() - text.size() * 0.5,
        text,
        tint.unwrap_or(color),
    );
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
pub fn row(ui: &mut Ui, label: &str, chord: &str, state: Option<Option<bool>>) -> egui::Response {
    icon_row(ui, None, label, chord, state)
}

/// A menu line. The icon takes the column of the mark, and the mark has preference; the
/// terminal only shows the mark.
pub fn icon_row(
    ui: &mut Ui,
    icon: Option<&str>,
    label: &str,
    chord: &str,
    state: Option<Option<bool>>,
) -> egui::Response {
    let label = tr(label);
    let (rect, r) = row_rect(ui);
    let highlighted = r.hovered() || r.has_focus();
    let (style, palette) = active_style(ui);
    let look = style.row_look(palette, highlighted, false, state);
    let is_full = style.skin().look().detail.are_rows_full;
    style.paint_row(ui.painter(), rect, palette, highlighted, false, state);
    if let Some(icon) =
        icon.filter(|_| !style.is_terminal() && !matches!(state, Some(Some(true) | None)))
    {
        let center = rect.left_center() + vec2(16., 0.);
        let place = egui::Rect::from_center_size(center, egui::Vec2::splat(16.));
        let color = match ui.is_enabled() {
            _ if is_full => look.text,
            true => palette.soft,
            false => palette.muted,
        };
        super::icons::paint(ui.painter(), place, icon, 16., color);
    }
    let font = row_font(ui);
    let mut label_rect = rect;
    if !chord.is_empty() {
        let color = if is_full {
            look.text.gamma_multiply(0.85)
        } else if highlighted && look.text != palette.fg {
            look.text
        } else {
            ui.visuals().weak_text_color()
        };
        let value = ui.painter().text(
            rect.right_center() - egui::vec2(ROW_RIGHT, 0.),
            egui::Align2::RIGHT_CENTER,
            chord,
            egui::TextStyle::Small.resolve(ui.style()),
            color,
        );
        label_rect.max.x = value.left() - CHORD_GAP + ROW_RIGHT;
    }
    paint_row_text(ui, label_rect, &look, egui::WidgetText::from(label), &font);
    r
}

/// The letter of the lines of a list.
fn row_font(ui: &Ui) -> egui::FontId {
    egui::TextStyle::Body.resolve(ui.style())
}

/// The slack at the right of the list lines, after the column of the shortcut.
const ROW_RIGHT: f32 = 8.;
/// The smallest space between the name of a line and its shortcut.
const CHORD_GAP: f32 = 24.;

/// Draws the indicator and the name of a line; gives back where the name starts.
fn paint_row_text(
    ui: &Ui,
    rect: egui::Rect,
    look: &super::styles::RowLook,
    label: egui::WidgetText,
    font: &egui::FontId,
) {
    let measure = |text: &str| {
        ui.painter()
            .layout_no_wrap(text.to_owned(), font.clone(), look.text)
            .size()
            .x
    };
    let left = rect.left() + look.inset;
    if !look.mark.is_empty() {
        ui.painter().text(
            egui::pos2(left, rect.center().y),
            egui::Align2::LEFT_CENTER,
            look.mark,
            font.clone(),
            look.mark_color,
        );
    }
    let x = left + measure(look.column);
    // The theme forces a text color, which would disappear on a highlighted line.
    let label = match label {
        egui::WidgetText::Text(text) => egui::RichText::new(text).color(look.text).into(),
        colored => colored,
    };
    let galley = label.into_galley(
        ui,
        Some(egui::TextWrapMode::Truncate),
        (rect.right() - x - ROW_RIGHT).max(0.),
        egui::FontSelection::FontId(font.clone()),
    );
    ui.painter().galley(
        egui::pos2(x, rect.center().y - galley.size().y * 0.5),
        galley,
        look.text,
    );
}

/// The width a line needs to show `label` and `chord` without them touching: indicator,
/// name, space, shortcut and slack.
pub fn row_width(ui: &Ui, label: &str, chord: &str) -> f32 {
    let label = tr(label);
    let (style, palette) = active_style(ui);
    let look = style.row_look(palette, false, false, None);
    let font = row_font(ui);
    let measure = |text: &str| {
        ui.painter()
            .layout_no_wrap(text.to_owned(), font.clone(), palette.fg)
            .size()
            .x
    };
    let chord = if chord.is_empty() {
        0.
    } else {
        CHORD_GAP + measure(chord)
    };
    (look.inset + measure(look.column) + measure(label) + chord + ROW_RIGHT + 6.).ceil()
}

/// The largest of `labels` as list lines (see `row_width`).
pub fn rows_width<'a>(ui: &Ui, labels: impl IntoIterator<Item = &'a str>) -> f32 {
    labels
        .into_iter()
        .map(|label| row_width(ui, label, ""))
        .fold(0., f32::max)
}

fn row_rect(ui: &mut Ui) -> (egui::Rect, Response) {
    let size = egui::vec2(ui.available_width(), row_height(ui));
    ui.allocate_exact_size(size, egui::Sense::click())
}

/// A menu option; `selected` marks the current value. `highlighted` is the cursor of the
/// keyboard (`None`: follows the mouse). `family` writes the name in another font, to
/// choose fonts.
pub fn option_row(
    ui: &mut Ui,
    label: &str,
    selected: bool,
    highlighted: Option<bool>,
    family: Option<egui::FontFamily>,
) -> Response {
    described_row(ui, label, false, selected, highlighted, family)
}
pub fn described_row(
    ui: &mut Ui,
    label: &str,
    default: bool,
    selected: bool,
    highlighted: Option<bool>,
    family: Option<egui::FontFamily>,
) -> Response {
    let label = tr(label);
    let (rect, r) = row_rect(ui);
    let highlighted = highlighted.unwrap_or_else(|| r.hovered());
    let (style, palette) = active_style(ui);
    let look = style.row_look(palette, highlighted, selected, None);
    style.paint_row(ui.painter(), rect, palette, highlighted, selected, None);
    let mut font = row_font(ui);
    let mut text = egui::RichText::new(label).color(look.text);
    if let Some(family) = family {
        font.family = family.clone();
        text = text.family(family);
    }
    let mut text_rect = rect;
    if default {
        let tag = if style.is_terminal() {
            "[default]"
        } else {
            "default"
        };
        let tag_rect = ui.painter().text(
            rect.right_center() - egui::vec2(ui.spacing().button_padding.x, 0.),
            egui::Align2::RIGHT_CENTER,
            tag,
            egui::TextStyle::Small.resolve(ui.style()),
            look.text,
        );
        text_rect.max.x = tag_rect.left() - ui.spacing().button_padding.x;
    }
    paint_row_text(ui, text_rect, &look, text.into(), &font);
    r.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, selected, label)
    });
    r.on_hover_text(label)
}

/// Allow for the scrollbar and leave room for the popup frame.
pub fn list_width(ui: &Ui, width: f32) -> f32 {
    let room = ui.ctx().content_rect().width() - 32.;
    (width + 12.).min(room).max(40.)
}

/// How tall the list of an open dropdown can be: all the space on the larger side of the
/// button, less what the popup shows around the list, in rows.
pub fn list_height(ui: &mut Ui, button: &Response, around: f32) -> f32 {
    let screen = ui.ctx().content_rect();
    let below = screen.bottom() - button.rect.bottom();
    let above = button.rect.top() - screen.top();
    let room = below.max(above) - 28.;
    // egui gives 400 points to a popup that does not ask for more.
    ui.set_max_height(room);
    (room - around * row_height(ui)).max(64.)
}

/// Choose a row with the mouse or with the arrows and Enter.
pub fn options_popup(
    button: &Response,
    labels: &[&str],
    selected: Option<usize>,
    default: Option<usize>,
    describe: impl Fn(usize) -> String,
) -> Option<usize> {
    let ctx = button.ctx.clone();

    let cursor_id = button.id.with("options_cursor");
    let last = labels.len().saturating_sub(1);
    let mut chosen = None;
    let popup = dropdown(button).show(|ui| {
        dropdown_spacing(ui);
        let default_width = default.and_then(|i| labels.get(i)).map_or(0., |label| {
            rows_width(ui, [*label]) + label_width(ui, ["[default]"].into_iter(), 12.)
        });
        let longest = rows_width(ui, labels.iter().copied());
        let inner = list_width(ui, longest.max(default_width));
        let mut cursor = ui
            .data(|d| d.get_temp::<usize>(cursor_id))
            .unwrap_or(selected.unwrap_or(0))
            .min(last);
        use egui::Key::{ArrowDown, ArrowUp, Enter};
        let focused = ctx.text_edit_focused();
        let [up, down, enter] = ui.input_mut(|i| {
            [ArrowUp, ArrowDown, Enter]
                .map(|key| !focused && i.consume_key(egui::Modifiers::NONE, key))
        });
        if up {
            cursor = cursor.saturating_sub(1);
        }
        if down {
            cursor = (cursor + 1).min(last);
        }
        let moved =
            ui.input(|i| i.pointer.delta() != egui::Vec2::ZERO || i.smooth_scroll_delta.y != 0.);
        let keyboard =
            up || down || (!moved && ui.data(|d| d.get_temp::<bool>(cursor_id)).unwrap_or(false));
        ui.data_mut(|d| d.insert_temp(cursor_id, keyboard));
        ui.set_width(inner);
        egui::ScrollArea::vertical()
            .max_height(list_height(ui, button, 3.))
            .show(ui, |ui| {
                ui.set_width((inner - 12.).max(32.));
                for (index, label) in labels.iter().enumerate() {
                    let row = described_row(
                        ui,
                        label,
                        default == Some(index),
                        selected == Some(index),
                        Some(index == cursor),
                        None,
                    );
                    if row.hovered() && !keyboard {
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
        if !labels.is_empty() {
            description(ui, describe(cursor));
        }
        ui.data_mut(|d| d.insert_temp(cursor_id, cursor));
    });
    match popup {
        // The keys belong to the list while it is open, and not to the button.
        Some(_) => ctx.memory_mut(|m| m.surrender_focus(button.id)),
        None => ctx.data_mut(|d| {
            d.remove::<usize>(cursor_id);
            d.remove::<bool>(cursor_id);
        }),
    }
    chosen
}

pub fn label_width<'a>(ui: &Ui, labels: impl Iterator<Item = &'a str>, padding: f32) -> f32 {
    let font = egui::TextStyle::Button.resolve(ui.style());
    labels
        .map(|name| {
            ui.painter()
                .layout_no_wrap(tr(name).into(), font.clone(), ui.visuals().text_color())
                .size()
                .x
                + padding
        })
        .fold(0., f32::max)
        .ceil()
}
/// Gives a menu the width of its longest line; the lines touch each other.
pub fn popup_width(ui: &mut Ui, labels: &[&str]) {
    ui.spacing_mut().item_spacing.y = 0.;
    ui.set_width(rows_width(ui, labels.iter().copied()));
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

fn endpoint_label(url: &str) -> &'static str {
    let local = url.trim().split_once("://").is_some_and(|(scheme, rest)| {
        let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
        let host = authority
            .rsplit('@')
            .next()
            .unwrap_or_default()
            .split(':')
            .next()
            .unwrap_or_default();
        (scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https"))
            && (host.eq_ignore_ascii_case("localhost") || host == "127.0.0.1")
    });
    if local {
        "Local / Offline"
    } else {
        "Remote API"
    }
}

pub fn chat_mode(c: &crate::config::Config) -> &'static str {
    if endpoint_label(&c.ai_base_url) == "Remote API" {
        "Remote API"
    } else {
        "Local"
    }
}

pub fn endpoint_badge(ui: &mut Ui, c: &crate::config::Config) {
    ui.label(
        egui::RichText::new(endpoint_label(&c.ai_base_url))
            .small()
            .strong()
            .background_color(ui.visuals().faint_bg_color),
    )
    .on_hover_text(&c.ai_base_url);
}

#[test]
fn endpoint_badge_checks_the_host() {
    for url in ["http://LOCALHOST:11434/v1", "https://127.0.0.1/"] {
        assert_eq!(endpoint_label(url), "Local / Offline");
    }
    for url in [
        "https://localhost.example",
        "http://localhost@remote",
        "https://remote/localhost",
    ] {
        assert_eq!(endpoint_label(url), "Remote API");
    }
}

#[derive(Default)]
pub struct Models {
    models: std::collections::BTreeMap<String, bool>,
    pending: Option<std::sync::mpsc::Receiver<Option<std::collections::BTreeMap<String, bool>>>>,
    source: String,
}
impl Models {
    pub fn refresh(&mut self, ctx: &egui::Context, c: &crate::config::Config) {
        self.source = c.ai_base_url.clone();
        self.models.clear();
        self.pending = None;
        if !c.has(Module::Ai) || self.source.trim().is_empty() {
            return;
        }
        let url = self.source.clone();
        self.pending = Some(crate::integrations::background(ctx, move || {
            crate::integrations::ai::fetch_available_models(&url)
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
        let width = width - tool_width(ui, c, tr("Refresh")) - ui.spacing().item_spacing.x;
        let changed = self.field(ui, c, s, model, width, true);
        let refresh = tool_text(ui, c, tr("Refresh"));
        if refresh.on_hover_text(&s.ai_refresh).clicked() {
            self.refresh(ui.ctx(), c);
        }
        changed
    }
    pub fn field(
        &mut self,
        ui: &mut Ui,
        c: &crate::config::Config,
        s: &crate::i18n::Strings,
        model: &mut String,
        width: f32,
        show_usage: bool,
    ) -> bool {
        if self.source != c.ai_base_url {
            self.models.clear();
            self.pending = None;
            self.source = c.ai_base_url.clone();
        }
        if let Some(rx) = &self.pending
            && let Ok(models) = rx.try_recv()
        {
            self.models = models.unwrap_or_default();
            self.pending = None;
        }
        let width = width.max(24.);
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
        let button = dropdown_button(ui, if show_usage { &label } else { model }, width)
            .on_hover_text(&label);
        let mut changed = false;
        dropdown(&button).show(|ui| {
            dropdown_spacing(ui);
            let width = self
                .models
                .iter()
                .map(|(id, free)| row_width(ui, &badge(id, Some(*free)), ""))
                .fold(row_width(ui, &s.ai_custom, ""), f32::max);
            ui.set_width(list_width(ui, width.max(168.)));
            if self.pending.is_some() {
                ui.weak(&s.ai_loading);
            } else if self.models.is_empty() {
                ui.weak(&s.ai_offline);
            }
            ui.label(&s.ai_custom);
            let custom = ui.add(
                field(ui, model)
                    .id_salt("custom_model")
                    .desired_width(f32::INFINITY),
            );
            changed |= custom.changed();
            if custom.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                ui.close();
            }
            let mut preview = model.clone();
            let default = crate::config::Config::default().ai_model;
            egui::ScrollArea::vertical()
                .max_height(list_height(ui, &button, 6.))
                .show_rows(ui, row_height(ui), self.models.len(), |ui, range| {
                    for (id, free) in self.models.iter().skip(range.start).take(range.len()) {
                        let name = badge(id, Some(*free));
                        let row = described_row(ui, &name, *id == default, id == model, None, None);
                        if row.hovered() {
                            preview.clone_from(id);
                        }
                        if row.clicked() {
                            *model = id.clone();
                            changed = true;
                            ui.close();
                        }
                    }
                });
            description(
                ui,
                format!("Send AI requests to the configured provider using {preview}."),
            );
        });
        changed
    }
}

/// The strength of the mark of a jump, some seconds after it: whole for an instant, for
/// the eye to find it, and then fading. Asks for the next frame only when something
/// changes: Windows paints the window on top first, and one that never rests leaves the
/// other without a frame.
pub fn jump_glow(ctx: &egui::Context, seconds: f64) -> Option<f32> {
    let glow = 1. - ((seconds - 0.7) / 1.5).max(0.) as f32;
    if glow <= 0. {
        return None;
    }
    let wait = (0.7 - seconds).max(0.033);
    ctx.request_repaint_after(std::time::Duration::from_secs_f64(wait));
    Some(glow)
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

// Paints each pixel of the background once and leaves the cut-outs transparent, in order.
/// Fills the space between each chosen corner of `rect` (`[nw, ne, se, sw]`) and its arc
/// of radius `radius`, so that square content gets round corners.
pub fn corner_masks(
    rect: egui::Rect,
    radius: f32,
    color: impl Fn(egui::Pos2) -> egui::Color32,
    corners: [bool; 4],
) -> Shape {
    use std::f32::consts::{FRAC_PI_2, PI};
    let r = radius.min(rect.width() * 0.5).min(rect.height() * 0.5);
    if r < 0.5 {
        return Shape::Noop;
    }
    let specs = [
        (rect.left_top(), egui::vec2(r, r), PI),
        (rect.right_top(), egui::vec2(-r, r), PI + FRAC_PI_2),
        (rect.right_bottom(), egui::vec2(-r, -r), 0.),
        (rect.left_bottom(), egui::vec2(r, -r), FRAC_PI_2),
    ];
    let mut mesh = egui::Mesh::default();
    let steps = 8;
    for ((corner, offset, start), on) in specs.into_iter().zip(corners) {
        if !on {
            continue;
        }
        let center = corner + offset;
        let base = mesh.vertices.len() as u32;
        mesh.colored_vertex(corner, color(corner));
        for i in 0..=steps {
            let a = start + FRAC_PI_2 * i as f32 / steps as f32;
            let at = center + r * egui::vec2(a.cos(), a.sin());
            mesh.colored_vertex(at, color(at));
        }
        for i in 1..=steps {
            mesh.add_triangle(base, base + i, base + i + 1);
        }
    }
    Shape::mesh(mesh)
}

/// Paints `area` in rectangles that leave the holes out.
pub fn background_regions(
    area: egui::Rect,
    holes: impl IntoIterator<Item = egui::Rect>,
    paint: impl FnMut(egui::Rect),
) {
    let mut parts = vec![area];
    for hole in holes {
        parts = parts
            .into_iter()
            .flat_map(|part| {
                let cut = part.intersect(hole);
                if !cut.is_positive() {
                    return [Some(part), None, None, None];
                }
                let (top, rest) = part.split_top_bottom_at_y(cut.top());
                let (row, bottom) = rest.split_top_bottom_at_y(cut.bottom());
                let left = row.split_left_right_at_x(cut.left()).0;
                let right = row.split_left_right_at_x(cut.right()).1;
                [top, left, right, bottom].map(|r| r.is_positive().then_some(r))
            })
            .flatten()
            .collect();
    }
    parts
        .into_iter()
        .filter(|r| r.is_positive())
        .for_each(paint);
}

#[test]
fn backgrounds_leave_out_holes_in_any_order() {
    let rect =
        |x: f32, y: f32, w: f32, h: f32| egui::Rect::from_min_size(egui::pos2(x, y), vec2(w, h));
    let holes = [
        rect(60., 10., 30., 80.),
        rect(10., 20., 40., 30.),
        rect(10., 55., 40., 60.),
    ];
    let mut painted = 0.;
    background_regions(rect(0., 0., 100., 100.), holes, |part| {
        assert!(
            holes
                .iter()
                .all(|hole| !part.intersect(*hole).is_positive())
        );
        painted += part.area();
    });
    assert_eq!(painted, 10000. - 2400. - 1200. - 1800.);
}

pub fn background_around(
    area: egui::Rect,
    panes: &[egui::Rect],
    radius: f32,
    canvas: egui::Rect,
    ctx: &egui::Context,
    c: &crate::config::Config,
) -> Shape {
    let style = super::styles::active(c);
    let p = crate::theme::palette(c);
    let fill = super::styles::backdrop::pane_base(c);
    let is_drawn = c.style_decorations && !style.is_terminal();
    let window = |rect| match is_drawn {
        true => style.skin().window(ctx, p, area, rect, fill),
        false => Shape::rect_filled(rect, 0., fill),
    };
    if fill.a() == 255 {
        // Under opaque panes nothing adds up, and the smooth edge of a corner needs it.
        return window(area);
    }
    let mut shapes = Vec::new();
    let holes = panes.iter().copied().chain([canvas]);
    background_regions(area, holes, |rect| shapes.push(window(rect)));
    let color = |at| match is_drawn {
        true => style.skin().window_at(p, area, at, fill),
        false => fill,
    };
    let corners = panes.iter().filter(|pane| pane.is_positive());
    shapes.extend(corners.map(|pane| corner_masks(*pane, radius, color, [true; 4])));
    Shape::Vec(shapes)
}

#[test]
fn outside_a_round_corner_is_the_window() {
    let area = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800., 600.));
    let pane = egui::Rect::from_min_max(egui::pos2(100., 90.), egui::pos2(700., 500.));
    let ctx = egui::Context::default();
    let none = egui::Rect::NOTHING;
    for opacity in [1., 0.5] {
        let c = crate::config::Config {
            ui_style: "orchard".into(),
            window_opacity: opacity,
            ..Default::default()
        };
        let shape = background_around(area, &[pane], 14., none, &ctx, &c);
        if opacity == 1. {
            // An opaque window is whole: it goes under the panes too.
            assert_eq!(super::styles::backdrop::pane_base(&c).a(), 255);
            assert!(shape.visual_bounding_rect().contains_rect(area));
            continue;
        }
        let Shape::Vec(shapes) = shape else { panic!() };
        let Some(Shape::Mesh(corners)) = shapes.last() else {
            panic!()
        };
        let color = |at: egui::Pos2| {
            let found = corners.vertices.iter().find(|v| v.pos == at);
            found.unwrap().color
        };
        // Each corner has the light of its own place, as strong as the window.
        assert_ne!(color(pane.left_top()), color(pane.right_bottom()));
        let p = crate::theme::palette(&c);
        let fill = super::styles::backdrop::pane_base(&c);
        let skin = super::styles::active(&c).skin();
        for at in [pane.left_top(), pane.right_top(), pane.left_bottom()] {
            assert_eq!(color(at), skin.window_at(p, area, at, fill));
            assert_eq!(color(at).a(), fill.a());
        }
    }
}

#[test]
fn a_long_list_uses_the_free_height_of_the_window() {
    let ctx = egui::Context::default();
    let names: Vec<_> = (0..60).map(|i| format!("Option {i}")).collect();
    let names: Vec<_> = names.iter().map(String::as_str).collect();
    let tall = |height: f32, space: f32| {
        let mut popup = egui::Rect::NOTHING;
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(600., height));
        for _ in 0..4 {
            ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ui| {
                    ui.add_space(space);
                    let button = dropdown_button(ui, "Select", 240.);
                    egui::Popup::open_id(ui.ctx(), dropdown(&button).get_id());
                    options_popup(&button, &names, Some(0), None, |_| "About".into());
                    popup = dropdown(&button).get_popup_rect().unwrap_or(popup);
                },
            )
            .textures_delta
            .clear();
        }
        assert!(screen.contains_rect(popup), "{popup:?}");
        popup.height()
    };
    assert!(tall(900., 20.) > 700.);
    // Below there is no space: the list goes above the button.
    assert!(tall(900., 800.) > 600.);
    assert!(tall(300., 20.) < 280.);
}

#[test]
fn every_row_family_shares_the_style_row_height() {
    for style in &crate::ui::styles::names() {
        let style = style.as_str();
        let c = crate::config::Config {
            ui_style: style.into(),
            editor_font_size: 30.,
            ..Default::default()
        };
        let ctx = egui::Context::default();
        crate::ui::styles::apply(&ctx, &c, egui::FontFamily::Proportional);
        let expected = super::styles::active(&c).row_height(&c);
        let p = crate::theme::palette(&c);
        let mut heights = Vec::new();
        let mut widths = (0., 0.);
        ctx.run_ui(egui::RawInput::default(), |ui| {
            sync_style(ui.ctx(), &c);
            heights.push(row(ui, "Git", "F10", Some(Some(true))).rect.height());
            heights.push(option_row(ui, "Option", true, None, None).rect.height());
            heights.push(tab(ui, p, "main.tex", true).rect.height());
            heights.push(tool(ui, &c, 20.).0.height());
            heights.push(dropdown_button(ui, "Value", 120.).rect.height());
            widths = (row_width(ui, "Git", "F10"), row_width(ui, "Git", ""));
        })
        .textures_delta
        .clear();
        // Does not depend on the size of the editor font; one line of the grid
        // everywhere.
        assert!(
            heights.iter().all(|h| (h - expected).abs() < 0.5),
            "{style}: {heights:?} vs {expected}"
        );
        // The column of the shortcut adds space instead of covering the name.
        assert!(widths.0 > widths.1 + 24., "{widths:?}");
    }
}

pub fn dropdown(button: &Response) -> egui::Popup<'_> {
    let (style, p) = active_style_in(&button.ctx);
    let mut frame = style.popup_frame(&button.ctx.global_style(), p);
    if !style.skin().look().detail.are_frames_whole {
        let line = if style.is_terminal() {
            p.border
        } else {
            p.strong
        };
        frame = frame.stroke((1., line));
    }
    egui::Popup::menu(button)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .frame(frame)
        .style(move |own: &mut egui::Style| {
            egui::containers::menu::menu_style(own);
            style.skin().menu_visuals(&mut own.visuals, p);
        })
}
pub fn dropdown_spacing(ui: &mut Ui) {
    let (style, _) = active_style(ui);
    ui.spacing_mut().item_spacing.y = match style.skin().look().detail.menu_gap {
        _ if style.is_terminal() => 1.,
        0. => row_height(ui) * 0.12,
        chosen => chosen,
    };
}
pub fn divider(ui: &mut Ui) {
    let (style, p) = active_style(ui);
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), row_height(ui) * 0.35),
        egui::Sense::hover(),
    );
    let brush = super::styles::graphic::Brush {
        painter: ui.painter(),
        p,
    };
    style.skin().divider(brush, rect);
}
/// The name of a group of lines, small and faded.
pub fn group_name(ui: &mut Ui, name: &str) {
    let (style, p) = active_style(ui);
    let ink = match style.skin().look().detail.has_own_ink {
        true => ui.visuals().text_color(),
        false => p.muted,
    };
    ui.horizontal(|ui| {
        ui.add_space(8.);
        ui.label(egui::RichText::new(tr(name)).small().color(ink));
    });
}
pub fn description(ui: &mut Ui, text: String) {
    divider(ui);
    ui.add(egui::Label::new(egui::RichText::new(crate::i18n::tr_message(&text)).weak()).wrap());
}

#[test]
fn dropdown_hover_description_and_selection() {
    use egui::{Event, PointerButton, Pos2};
    let ctx = egui::Context::default();
    let frame = |events| {
        let mut chosen = None;
        let mut out = ctx.run_ui(
            egui::RawInput {
                events,
                ..Default::default()
            },
            |ui| {
                let button = dropdown_button(ui, "Select", 240.);
                if let Some(rect) = dropdown(&button).get_popup_rect() {
                    assert!(rect.width() < 230., "{rect:?}");
                }
                if let Some(i) = options_popup(
                    &button,
                    &["Alpha", "ç ã é 😀"],
                    Some(0),
                    Some(0),
                    |i| format!("Description {i}"),
                ) {
                    chosen = Some(i);
                }
            },
        );
        out.textures_delta.clear();
        let labels = out
            .shapes
            .iter()
            .filter_map(|s| {
                if let egui::Shape::Text(t) = &s.shape {
                    Some((t.galley.text().to_owned(), t.pos + egui::vec2(3., 4.)))
                } else {
                    None
                }
            })
            .collect::<Vec<_>>();
        (chosen, labels)
    };
    let click = |pos: Pos2| {
        let button = |pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        frame(vec![Event::PointerMoved(pos), button(true), button(false)])
    };
    let locate = |label: &str| {
        frame(vec![])
            .1
            .into_iter()
            .find(|(s, _)| s == label)
            .unwrap()
            .1
    };
    frame(vec![]);
    click(locate("Select"));
    frame(vec![]);
    let pos = locate("ç ã é 😀");
    let (_, labels) = frame(vec![Event::PointerMoved(pos)]);
    assert!(
        labels.iter().any(|(s, _)| s == "Description 1"),
        "{labels:?}"
    );
    assert_eq!(click(pos).0, Some(1));
    assert!(!frame(vec![]).1.iter().any(|(s, _)| s == "Alpha"));
}
