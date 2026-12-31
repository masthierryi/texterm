//! What is around the panels in the graphical interface: the pieces of the bar on top, of
//! the icon bars at the sides and of the status line.
//!
//! They are functions that receive a `Ui` and draw a piece with the measures of the
//! active style (`Look`: in Modern, bar 52, button 32, icon 18). None keeps state: who
//! calls says what is on and receives the `Response` or the choice.
use super::{
    fonts,
    icons::{self, SIZE},
    styles::{
        ButtonKind,
        graphic::{Brush, Look, Touch, unit},
        package::Package,
    },
    widgets,
};
use crate::{config::Config, editor::keymap::Action, i18n::tr, theme};
use egui::{Align, Color32, FontId, Layout, Rect, Response, Sense, Ui, pos2, vec2};

fn look(c: &Config) -> &'static Look {
    super::styles::active(c).skin().look()
}

pub fn toolbar_height(c: &Config) -> f32 {
    unit(c, look(c).bar)
}

/// The width of the side bars.
pub fn side_width(c: &Config) -> f32 {
    unit(c, look(c).side)
}

/// What the style paints a piece with.
fn brush<'a>(ui: &'a Ui, c: &Config) -> (&'static Package, Brush<'a>) {
    let brush = Brush {
        painter: ui.painter(),
        p: theme::palette(c),
    };
    (super::styles::active(c).skin(), brush)
}

/// The side of an icon button and the height of what stays in the bar on top.
fn button_size(c: &Config) -> f32 {
    unit(c, look(c).button)
}

/// A square button with an icon. `lit` says that what it opens is open.
pub fn icon_button(ui: &mut Ui, c: &Config, icon: &str, tip: &str, lit: bool) -> Response {
    let size = button_size(c).min(ui.available_height().max(22.));
    square_button(ui, c, icon, tip, lit, size, false)
}

/// `is_side` says that it is in a side bar, where a style may paint it in full.
fn square_button(
    ui: &mut Ui,
    c: &Config,
    icon: &str,
    tip: &str,
    lit: bool,
    size: f32,
    is_side: bool,
) -> Response {
    let p = theme::palette(c);
    let (rect, response) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    let is_hot = response.hovered() || response.has_focus();
    let touch = Touch::of(lit, is_hot);
    let (skin, b) = brush(ui, c);
    if is_side {
        skin.side_tool(b, rect, touch);
    } else {
        skin.tool(b, rect, touch);
    }
    let color = skin.tool_ink(p, icon, touch);
    let color = if ui.is_enabled() {
        color
    } else {
        color.gamma_multiply(0.4)
    };
    let inside = skin.tool_icon(size);
    if is_side {
        icons::paint(ui.painter(), rect, icon, inside, color);
    } else {
        icons::paint_plain(ui.painter(), rect, icon, inside, color);
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, tip));
    response.on_hover_text(tip)
}

#[test]
fn layout_regression_build_width() {
    for id in ["orchard", "studio", "blocks", "doll"] {
        let c = Config {
            ui_style: id.into(),
            ..Default::default()
        };
        let ctx = egui::Context::default();
        ctx.run_ui(Default::default(), |ui| {
            let run = run_button(ui, &c, "Compile", "", false, false).rect.width();
            let arrow = icon_button(ui, &c, "down", "", false).rect.width();
            let stop = run_button(ui, &c, "Stop", "", true, true).rect.width();
            assert_eq!(run + ui.spacing().item_spacing.x + arrow, stop, "{id}");
        })
        .textures_delta
        .clear();
    }
}

/// Stop takes the recipe arrow's place when the two buttons merge.
pub fn run_button(
    ui: &mut Ui,
    c: &Config,
    label: &str,
    tip: &str,
    is_running: bool,
    merge: bool,
) -> Response {
    let p = theme::palette(c);
    let style = super::styles::active(c);
    let font = egui::TextStyle::Button.resolve(ui.style());
    use ButtonKind::{Primary, Secondary};
    let kind = if is_running { Secondary } else { Primary };
    let mut ink = style.button_text(p, kind);
    if !ui.is_enabled() {
        ink = ink.gamma_multiply(0.45);
    }
    let painter = ui.painter();
    let measure = |name: &str| painter.layout_no_wrap(name.into(), font.clone(), ink);
    let text = measure(label);
    let inside = SIZE + 6. + text.size().x;
    let other = measure(tr(if is_running { "Compile" } else { "Stop" }));
    let mut width = SIZE + 36. + text.size().x.max(other.size().x);
    if merge {
        width += button_size(c) + ui.spacing().item_spacing.x;
    }
    let size = vec2(width, button_size(c));
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let painter = ui.painter();
    if ui.is_enabled() || is_running {
        style.paint_button(painter, rect, p, c, kind, response.hovered(), false);
    } else {
        let faded = p.accent.gamma_multiply(0.45);
        painter.rect_filled(rect, rect.height() / 2., faded);
    }
    let left = rect.center().x - inside / 2.;
    let mark = Rect::from_center_size(pos2(left + SIZE / 2., rect.center().y), vec2(SIZE, SIZE));
    if is_running {
        egui::Spinner::new()
            .size(15.)
            .color(p.soft)
            .paint_at(ui, mark.shrink(1.5));
    } else {
        icons::paint_line(painter, mark, "play", 15., ink);
    }
    let at = pos2(mark.right() + 6., rect.center().y - text.size().y / 2.);
    ui.painter().galley(at, text, ink);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, tip));
    response.on_hover_text(tip)
}

/// A name in the bar that opens a menu: project, branch, recipe.
pub fn name_button(
    ui: &mut Ui,
    c: &Config,
    icon: Option<&str>,
    text: &str,
    is_title: bool,
    max_width: f32,
) -> Response {
    let p = theme::palette(c);
    let font = if is_title {
        fonts::strong(ui.ctx(), c.ui_font_size)
    } else {
        egui::TextStyle::Body.resolve(ui.style())
    };
    let ink = if is_title { p.fg } else { p.soft };
    let before = if icon.is_some() { 32. } else { 10. };
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, ink);
    let room = max_width.min(ui.available_width()) - before - 24.;
    job.wrap = egui::text::TextWrapping::truncate_at_width(room.max(0.));
    let galley = ui.painter().layout_job(job);
    let size = vec2(before + galley.size().x + 24., button_size(c));
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let is_open = egui::Popup::is_id_open(ui.ctx(), response.id.with("popup"));
    let (skin, b) = brush(ui, c);
    skin.name(b, rect, Touch::of(false, response.hovered() || is_open));
    if let Some(icon) = icon {
        let place = Rect::from_center_size(rect.left_center() + vec2(18., 0.), vec2(SIZE, SIZE));
        icons::paint_plain(ui.painter(), place, icon, SIZE, p.soft);
    }
    let at = rect.left_center() + vec2(before, -galley.size().y / 2.);
    ui.painter().galley(at, galley, ink);
    let arrow = Rect::from_center_size(rect.right_center() - vec2(13., 0.), vec2(14., 14.));
    icons::paint(ui.painter(), arrow, "down", 14., p.muted);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, text));
    response
}

/// The sign of an icon in the terminal, inside brackets.
fn ascii(icon: &str) -> char {
    match icon {
        "book" => '?',
        "folder" => '/',
        "pages" => '=',
        "plus" => '+',
        "settings" => '*',
        "sliders" => '~',
        "modules" => '#',
        "code" => '>',
        "palette" => '%',
        "panel_left" => '|',
        "play" => '!',
        "tex" => '\\',
        "typst" => 't',
        "markdown" => 'm',
        "pdf" => 'p',
        "branch" => 'Y',
        "ai" => '&',
        "people" => '@',
        _ => '-',
    }
}

/// A page of a navigation column: icon and name.
pub fn nav_row(ui: &mut Ui, c: &Config, icon: &str, label: &str, is_on: bool) -> Response {
    let p = theme::palette(c);
    if super::styles::active(c).is_terminal() {
        let row = widgets::row(ui, &format!("[{}] {}", ascii(icon), tr(label)), "", None);
        if is_on {
            let fill = p.accent.gamma_multiply(0.14);
            ui.painter().rect_filled(row.rect, 0., fill);
            ui.painter()
                .vline(row.rect.left() + 1., row.rect.y_range(), (2., p.accent));
        }
        return row;
    }
    let size = vec2(ui.available_width(), unit(c, look(c).nav));
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let (skin, b) = brush(ui, c);
    let is_hot = response.hovered() || response.has_focus();
    skin.nav(b, rect, Touch::of(is_on, is_hot));
    let color = skin.nav_ink(p, is_on);
    let place = Rect::from_center_size(rect.left_center() + vec2(20., 0.), vec2(SIZE, SIZE));
    let ink = if color == p.fg && !is_on {
        p.soft
    } else {
        color
    };
    icons::paint(ui.painter(), place, icon, SIZE, ink);
    let text = if is_on {
        egui::TextStyle::Button
    } else {
        egui::TextStyle::Body
    };
    let font = text.resolve(ui.style());
    let mut job = egui::text::LayoutJob::simple_singleline(tr(label).into(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(rect.width() - 46.);
    let galley = ui.painter().layout_job(job);
    let at = rect.left_center() + vec2(38., -galley.size().y / 2.);
    ui.painter().galley(at, galley, color);
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, is_on, tr(label))
    });
    response
}

/// The main action of a page, with the width of the column.
pub fn wide_button(ui: &mut Ui, c: &Config, label: &str) -> Response {
    let p = theme::palette(c);
    let style = super::styles::active(c);
    let size = vec2(ui.available_width(), unit(c, 32.));
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let kind = ButtonKind::Primary;
    style.paint_button(ui.painter(), rect, p, c, kind, response.hovered(), false);
    let font = egui::TextStyle::Button.resolve(ui.style());
    let text = style.button_label(tr(label));
    let middle = egui::Align2::CENTER_CENTER;
    ui.painter().text(
        rect.center(),
        middle,
        text,
        font,
        style.button_text(p, kind),
    );
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, tr(label)));
    response
}

/// The symbol of the program, which opens the menu.
pub fn logo_button(ui: &mut Ui, c: &Config, tip: &str, lit: bool) -> Response {
    let p = theme::palette(c);
    let height = button_size(c);
    // In a low bar there is only the symbol, in the accent colour.
    let is_small = height < unit(c, 32.);
    let width = if is_small { height } else { height + 20. };
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    let (skin, b) = brush(ui, c);
    skin.name(b, rect, Touch::of(lit, response.hovered()));
    if is_small {
        let blue = theme::Palette { fg: p.hot, ..p };
        symbol(ui.painter(), rect.center(), 18., blue);
    } else {
        symbol(ui.painter(), rect.left_center() + vec2(18., 0.), 22., p);
        let arrow = Rect::from_center_size(rect.right_center() - vec2(11., 0.), vec2(14., 14.));
        icons::paint(ui.painter(), arrow, "down", 14., p.soft);
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, tip));
    response.on_hover_text(tip)
}

/// The symbol of the program around `center`, the same as in `assets/logo`: an integral
/// inside a square and, after it, the cursor of a terminal.
pub fn symbol(painter: &egui::Painter, center: egui::Pos2, size: f32, p: theme::Palette) {
    let at = |x: f32, y: f32| center + vec2(x - 0.5, y - 0.5) * size;
    let line = |width: f32| egui::Stroke::new(size * width, p.fg);
    let frame = Rect::from_min_max(at(0.04, 0.04), at(0.96, 0.96));
    let radius = size * 0.2;
    painter.rect_stroke(frame, radius, line(0.075), egui::StrokeKind::Inside);
    let curves = [
        [at(0.24, 0.66), at(0.27, 0.84), at(0.38, 0.8), at(0.43, 0.5)],
        [at(0.43, 0.5), at(0.48, 0.2), at(0.59, 0.16), at(0.62, 0.34)],
    ];
    for points in curves {
        let clear = egui::Color32::TRANSPARENT;
        let curve =
            egui::epaint::CubicBezierShape::from_points_stroke(points, false, clear, line(0.09));
        painter.add(curve);
    }
    let cursor = Rect::from_min_max(at(0.56, 0.7), at(0.8, 0.79));
    painter.rect_filled(cursor, 0., p.accent);
}

/// Options side by side of which one counts: the track is a field and the chosen one a
/// light piece that slides. In the terminal, they are buttons. Gives back the new one, if
/// it changed.
pub fn segmented(
    ui: &mut Ui,
    c: &Config,
    id: &str,
    options: &[(&str, &str)],
    current: usize,
    height: f32,
) -> Option<usize> {
    if super::styles::active(c).is_terminal() {
        if !ui.layout().is_horizontal() {
            // One after the other in a line, whatever the page does.
            let line = |ui: &mut Ui| segmented(ui, c, id, options, current, height);
            return ui.horizontal_wrapped(line).inner;
        }
        let mut chosen = None;
        for (i, (text, tip)) in options.iter().enumerate() {
            let mut button = super::widgets::choice_button(ui, c, text, i == current);
            if !tip.is_empty() {
                button = button.on_hover_text(tr(tip));
            }
            if button.clicked() && i != current {
                chosen = Some(i);
            }
        }
        return chosen;
    }
    let p = theme::palette(c);
    let [body, strong] = [egui::TextStyle::Body, egui::TextStyle::Button];
    let measure = |text: &str| {
        let font = strong.resolve(ui.style());
        let galley = ui.painter().layout_no_wrap(tr(text).into(), font, p.fg);
        galley.size().x + 32.
    };
    let widths: Vec<f32> = options.iter().map(|(text, _)| measure(text)).collect();
    let total = widths.iter().sum::<f32>();
    // In a narrow panel the options share what there is.
    let shrink = (ui.available_width() / total).min(1.);
    let (rect, _) = ui.allocate_exact_size(vec2(total * shrink, height), Sense::hover());
    let (skin, b) = brush(ui, c);
    skin.track(b, rect);
    let key = ui.id().with(id);
    let start: f32 = widths[..current].iter().sum::<f32>() * shrink;
    let ctx = ui.ctx();
    let left = ctx.animate_value_with_time(key.with("x"), start, 0.12);
    let wide = ctx.animate_value_with_time(key.with("w"), widths[current] * shrink, 0.12);
    let place = Rect::from_min_size(rect.min + vec2(left, 0.), vec2(wide, height));
    let (_, b) = brush(ui, c);
    skin.knob(b, place);
    let mut chosen = None;
    let mut x = rect.left();
    for (i, (text, tip)) in options.iter().enumerate() {
        let width = widths[i] * shrink;
        let cell = Rect::from_min_size(pos2(x, rect.top()), vec2(width, height));
        x += width;
        let response = ui.interact(cell, key.with(i), Sense::click());
        let is_on = i == current;
        let ink = skin.track_ink(p, is_on, response.hovered());
        let font = if is_on { &strong } else { &body }.resolve(ui.style());
        let mut job = egui::text::LayoutJob::simple_singleline(tr(text).into(), font, ink);
        job.wrap = egui::text::TextWrapping::truncate_at_width(width - 8.);
        let galley = ui.painter().layout_job(job);
        ui.painter()
            .galley(cell.center() - galley.size() / 2., galley, ink);
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, is_on, tr(text))
        });
        if response.clicked() && !is_on {
            chosen = Some(i);
        }
        if !tip.is_empty() {
            response.on_hover_text(tr(tip));
        }
    }
    chosen
}

/// What looks like a search field and opens the command palette.
pub fn search_box(ui: &mut Ui, c: &Config, width: f32, chord: &str, tip: &str) -> Response {
    let p = theme::palette(c);
    let (rect, response) = ui.allocate_exact_size(vec2(width, button_size(c)), Sense::click());
    let painter = ui.painter();
    let (skin, b) = brush(ui, c);
    skin.field(b, rect, response.hovered());
    let place = Rect::from_center_size(rect.left_center() + vec2(18., 0.), vec2(SIZE, SIZE));
    icons::paint_plain(painter, place, "search", SIZE, p.soft);
    let ink = skin.field_ink(p);
    let small = egui::TextStyle::Small.resolve(ui.style());
    let keys = painter.layout_no_wrap(chord.to_owned(), small, ink);
    let body = egui::TextStyle::Body.resolve(ui.style());
    let text = painter.layout_no_wrap(tr("Search").into(), body, ink);
    let free = rect.width() - 34. - text.size().x - 12.;
    let at = pos2(rect.left() + 34., rect.center().y - text.size().y / 2.);
    painter.galley(at, text, ink);
    if keys.size().x < free {
        let at = rect.right_center() - vec2(12. + keys.size().x, keys.size().y / 2.);
        painter.galley(at, keys, ink);
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, tip));
    response.on_hover_text(tip)
}

/// A dot in the corner of a button: there is something to see there.
pub fn alert_dot(ui: &Ui, button: &Response, color: Color32, c: &Config) {
    let at = button.rect.right_top() + vec2(-7., 7.);
    ui.painter().circle_filled(at, 4.5, theme::palette(c).frame);
    ui.painter().circle_filled(at, 3., color);
}

/// A button of a side bar.
pub struct Tool<'a> {
    pub icon: &'static str,
    pub label: &'a str,
    pub action: Action,
    pub is_open: bool,
    /// Something to see there, such as an error.
    pub alert: Option<Color32>,
    /// Why it does nothing here.
    pub misfit: Option<String>,
}

impl<'a> Tool<'a> {
    pub fn new(icon: &'static str, label: &'a str, action: Action, is_open: bool) -> Self {
        Self {
            icon,
            label,
            action,
            is_open,
            alert: None,
            misfit: None,
        }
    }

    pub fn disabled(mut self, why: Option<String>) -> Self {
        self.misfit = why;
        self
    }
}

/// The tools of Blocks: a row of squares over the floor, in the middle of the window.
pub fn inventory(
    ui: &mut Ui,
    c: &Config,
    tools: &[Option<Tool>],
    tip: impl Fn(Action, &str) -> String,
) -> Option<Action> {
    let mut chosen = None;
    let tools: Vec<&Tool> = tools.iter().flatten().collect();
    let count = tools.len().max(1) as f32;
    let side = (ui.available_width() / count)
        .min(ui.available_height())
        .min(40.);
    let place = Rect::from_center_size(ui.max_rect().center(), vec2(side * count, side));
    let line = egui::UiBuilder::new()
        .max_rect(place)
        .layout(Layout::left_to_right(Align::Center));
    ui.scope_builder(line, |ui| {
        ui.spacing_mut().item_spacing.x = 0.;
        for tool in tools {
            let hint = tip(tool.action, tool.label);
            let button = ui
                .add_enabled_ui(tool.misfit.is_none(), |ui| {
                    let (slot, button) = ui.allocate_exact_size(vec2(side, side), Sense::click());
                    let is_lit = button.hovered() || button.has_focus() || tool.is_open;
                    let painter = ui.painter();
                    let glass = Color32::from_black_alpha(if is_lit { 85 } else { 148 });
                    painter.rect_filled(slot, 0., glass);
                    let edge = |rect: Rect, wide: f32, color: Color32| {
                        painter.rect_stroke(rect, 0., (wide, color), egui::StrokeKind::Inside);
                    };
                    edge(slot, 2., Color32::from_gray(30));
                    edge(slot.shrink(2.), 2., Color32::from_gray(145));
                    if is_lit {
                        edge(slot.expand(1.), 3., Color32::from_rgb(223, 251, 208));
                    }
                    icons::paint(painter, slot, tool.icon, side * 0.63, Color32::WHITE);
                    let is_enabled = ui.is_enabled();
                    button.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::WidgetType::Button, is_enabled, &hint)
                    });
                    button.on_hover_text(hint)
                })
                .inner;
            if let Some(why) = &tool.misfit {
                button.on_disabled_hover_text(why);
                continue;
            }
            if let Some(color) = tool.alert {
                alert_dot(ui, &button, color, c);
            }
            if button.clicked() {
                chosen = Some(tool.action);
            }
        }
    });
    chosen
}

/// Buttons along a side of the window: the ones of `top`, a gap and the ones of `bottom`.
/// `None` is a line between two groups.
pub fn side_bar(
    ui: &mut Ui,
    c: &Config,
    top: &[Option<Tool>],
    bottom: &[Option<Tool>],
    tip: impl Fn(Action, &str) -> String,
) -> Option<Action> {
    let p = theme::palette(c);
    let mut chosen = None;
    let mut show = |ui: &mut Ui, tools: &mut dyn Iterator<Item = &Option<Tool>>| {
        ui.spacing_mut().item_spacing.y = 4.;
        ui.add_space(8.);
        for tool in tools {
            // A short window shows what fits.
            let size = unit(c, look(c).tool);
            if ui.available_height() < size {
                break;
            }
            let Some(tool) = tool else {
                let (line, _) = ui.allocate_exact_size(vec2(18., 9.), Sense::hover());
                ui.painter()
                    .hline(line.x_range(), line.center().y, (1., p.strong));
                continue;
            };
            let tip = tip(tool.action, tool.label);
            let is_enabled = tool.misfit.is_none();
            let button = ui
                .add_enabled_ui(is_enabled, |ui| {
                    square_button(ui, c, tool.icon, &tip, tool.is_open, size, true)
                })
                .inner;
            if let Some(why) = &tool.misfit {
                button.on_disabled_hover_text(why);
                continue;
            }
            if let Some(color) = tool.alert {
                alert_dot(ui, &button, color, c);
            }
            if button.clicked() {
                chosen = Some(tool.action);
            }
        }
    };
    ui.with_layout(Layout::bottom_up(Align::Center), |ui| {
        show(ui, &mut bottom.iter().rev());
        ui.with_layout(Layout::top_down(Align::Center), |ui| {
            show(ui, &mut top.iter())
        });
    });
    chosen
}

/// The first line of a tool window: the title and the buttons at the right.
pub fn pane_title<R>(
    ui: &mut Ui,
    c: &Config,
    title: &str,
    buttons: impl FnOnce(&mut Ui) -> R,
) -> (Response, R) {
    let height = super::styles::active(c).tab_height(c);
    let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    let taken = super::window_controls::overlap(ui.ctx(), row, c);
    let mut inside = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(row.with_max_x(row.right() - taken).shrink2(vec2(8., 0.)))
            .layout(Layout::right_to_left(Align::Center)),
    );
    inside.spacing_mut().item_spacing.x = 1.;
    // At the same height as the tabs of the editor.
    if !super::styles::active(c).is_terminal() {
        let (skin, b) = brush(ui, c);
        skin.head(b, row);
    }
    let result = buttons(&mut inside);
    let font = fonts::medium(ui.ctx(), c.ui_font_size);
    let skin = super::styles::active(c).skin();
    let title = inside
        .with_layout(Layout::left_to_right(Align::Center), |ui| {
            ui.add_space(6.);
            ui.add(
                egui::Label::new(egui::RichText::new(skin.title(title)).font(font))
                    .truncate()
                    .selectable(false)
                    .sense(Sense::click()),
            )
        })
        .inner;
    (title, result)
}

/// A small icon button in the title of a tool window.
pub fn title_button(ui: &mut Ui, c: &Config, icon: &str, tip: &str, lit: bool) -> Response {
    square_button(ui, c, icon, tip, lit, unit(c, look(c).title), false)
}

/// A button of the head of a panel or of a window: an icon with a hint or, in the
/// terminal, the word.
pub fn head_button(ui: &mut Ui, c: &Config, icon: &str, name: &str, lit: bool) -> Response {
    if !super::styles::active(c).is_terminal() {
        return title_button(ui, c, icon, tr(name), lit);
    }
    let word = match icon {
        "close" => "x",
        "plus" => "+",
        "minus" => "-",
        "more" => "...",
        "file" => "@",
        "quote" => ">",
        _ => name,
    };
    let p = theme::palette(c);
    let color = if lit { p.accent } else { p.soft };
    widgets::word(ui, c, tr(word), color).on_hover_text(tr(name))
}

/// `project > chapters > intro.tex`, in which the last part is the open one.
pub fn breadcrumbs(ui: &mut Ui, c: &Config, parts: &[String], ink: Color32) {
    let font: FontId = egui::TextStyle::Small.resolve(ui.style());
    let p = theme::palette(c);
    let last = if ink == p.soft { p.fg } else { ink };
    ui.spacing_mut().item_spacing.x = 1.;
    for (i, part) in parts.iter().enumerate() {
        if i > 0 {
            let (arrow, _) = ui.allocate_exact_size(vec2(12., 12.), Sense::hover());
            icons::paint(ui.painter(), arrow, "right", 12., ink);
        }
        let color = if i + 1 == parts.len() { last } else { ink };
        let text = egui::RichText::new(part).font(font.clone()).color(color);
        ui.add(egui::Label::new(text).truncate().selectable(false));
    }
}

/// How many errors and warnings there are, each after its sign, in the color of its kind.
pub fn issue_counts(ui: &mut Ui, c: &Config, errors: usize, warnings: usize) -> Response {
    let line = super::styles::status_palette(c);
    let ink = super::styles::active(c).skin().status_ink(line);
    let is_plain = ink == line.soft;
    let height = ui.available_height();
    let font = egui::TextStyle::Small.resolve(ui.style());
    let side = font.size * 1.15;
    let counts = [
        ("error", errors, line.error),
        ("problems", warnings, line.warning),
    ]
    .map(|(icon, count, color)| {
        // Over a bar with a color of its own, the ink of the bar is the one that is read.
        let color = if is_plain && count > 0 { color } else { ink };
        let text = ui
            .painter()
            .layout_no_wrap(count.to_string(), font.clone(), ink);
        (icon, text, color)
    });
    let width = counts.iter().map(|(_, text, _)| side + text.size().x + 10.);
    let size = vec2(width.sum::<f32>() + 6., height);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    if response.hovered() {
        let radius = f32::from(super::styles::active(c).button_radius(c));
        let place = rect.shrink2(vec2(0., 3.));
        ui.painter()
            .rect_filled(place, radius, ink.gamma_multiply(0.12));
    }
    let mut at = rect.left_center() + vec2(6., 0.);
    for (icon, text, color) in counts {
        let place = Rect::from_center_size(at + vec2(side / 2., 0.), vec2(side, side));
        icons::paint(ui.painter(), place, icon, side, color);
        at.x += side + 3.;
        let (wide, tall) = (text.size().x, text.size().y);
        ui.painter().galley(at - vec2(0., tall / 2.), text, ink);
        at.x += wide + 7.;
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// The state of the document: a dot in the color of what there is and the text.
pub fn state_label(ui: &mut Ui, c: &Config, color: Color32, text: &str, tip: &str) -> Response {
    let p = theme::palette(c);
    let line = super::styles::status_palette(c);
    let ink = super::styles::active(c).skin().status_ink(line);
    let font = egui::TextStyle::Small.resolve(ui.style());
    let mut job = egui::text::LayoutJob::simple_singleline(text.into(), font, ink);
    let room = (ui.available_width() - 30.).max(20.);
    job.wrap = egui::text::TextWrapping::truncate_at_width(room);
    let galley = ui.painter().layout_job(job);
    let size = vec2(galley.size().x + 24., ui.available_height());
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    if response.hovered() {
        let place = rect.shrink2(vec2(0., 3.));
        let radius = f32::from(super::styles::active(c).button_radius(c));
        ui.painter()
            .rect_filled(place, radius, ink.gamma_multiply(0.12));
    }
    let dot = rect.left_center() + vec2(9.5, 0.);
    if ink != p.soft {
        // Over a bar with a colour of its own, the dot needs an edge.
        ui.painter().circle_filled(dot, 5., p.bg);
    }
    ui.painter().circle_filled(dot, 3.5, color);
    let at = rect.left_center() + vec2(18., -galley.size().y / 2.);
    ui.painter().galley(at, galley, ink);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, text));
    response.on_hover_text(tip)
}

#[test]
fn side_bars_and_titles_fit_short_and_narrow_windows() {
    let c = Config {
        ui_style: super::styles::MODERN.into(),
        ..Default::default()
    };
    let tools = || -> Vec<_> {
        (0..12)
            .map(|_| Some(Tool::new("folder", "Ação 🎨", Action::Tree, false)))
            .collect()
    };
    let ctx = egui::Context::default();
    let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
        let room = Rect::from_min_size(pos2(0., 0.), vec2(side_width(&c), 200.));
        let mut bar = ui.new_child(egui::UiBuilder::new().max_rect(room));
        side_bar(&mut bar, &c, &tools(), &tools()[..2], |_, label| {
            label.into()
        });
        assert!(bar.min_rect().bottom() <= 200.5, "{:?}", bar.min_rect());

        let room = Rect::from_min_size(pos2(100., 0.), vec2(130., 40.));
        let mut row = ui.new_child(egui::UiBuilder::new().max_rect(room));
        let long = "Um título de painel muito comprido 🎨";
        let (title, _) = pane_title(&mut row, &c, long, |ui| {
            title_button(ui, &c, "hide", "Hide", false);
            title_button(ui, &c, "filter", "Filter", false);
        });
        assert!(title.rect.right() <= 230. - 50., "{:?}", title.rect);

        let name = name_button(ui, &c, Some("folder"), long, true, 120.);
        assert!(name.rect.width() <= 121., "{:?}", name.rect);
    });
    out.textures_delta.clear();
}
