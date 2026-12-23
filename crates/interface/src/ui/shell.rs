//! What is around the panes in the graphical style: the parts of the main
//! toolbar, of the bars of tool window buttons and of the status bar.
use super::{fonts, icons, styles::modern_gui::hover_fill, widgets};
use crate::{config::Config, editor::keymap::Action, theme};
use egui::{Align, Color32, FontId, Layout, Rect, Response, Sense, Ui, pos2, vec2};

const ICON: f32 = 16.;

pub fn toolbar_height(c: &Config) -> f32 {
    (c.ui_font_size * 3.).round().max(36.)
}

/// Width of the bars at the sides.
pub fn side_width(c: &Config) -> f32 {
    toolbar_height(c)
}

fn button_size(c: &Config) -> f32 {
    (toolbar_height(c) * 0.75).round()
}

/// A square button with an icon. `lit` says that what it opens is open.
pub fn icon_button(ui: &mut Ui, c: &Config, icon: &str, tip: &str, lit: bool) -> Response {
    let size = button_size(c).min(ui.available_height().max(22.));
    tinted_button(ui, c, icon, tip, lit, size, None)
}

fn tinted_button(
    ui: &mut Ui,
    c: &Config,
    icon: &str,
    tip: &str,
    lit: bool,
    size: f32,
    tint: Option<Color32>,
) -> Response {
    let p = theme::palette(c);
    let (rect, response) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    let is_hot = response.hovered() || response.has_focus();
    if lit || is_hot {
        let fill = if lit {
            p.accent.gamma_multiply(0.24)
        } else {
            hover_fill(p)
        };
        ui.painter().rect_filled(rect, 7., fill);
    }
    let color = tint.unwrap_or(if lit || is_hot { p.fg } else { p.soft });
    let color = if ui.is_enabled() {
        color
    } else {
        color.gamma_multiply(0.4)
    };
    icons::paint(ui.painter(), rect, icon, ICON, color);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, tip));
    response.on_hover_text(tip)
}

/// The button that runs or stops the compiler.
pub fn run_button(ui: &mut Ui, c: &Config, tip: &str, is_running: bool) -> Response {
    let p = theme::palette(c);
    let (icon, color) = if is_running {
        ("stop", p.error)
    } else {
        ("play", p.success)
    };
    let button = tinted_button(ui, c, icon, tip, false, button_size(c), Some(color));
    if is_running {
        let spinner = Rect::from_center_size(button.rect.center(), vec2(24., 24.));
        egui::Spinner::new()
            .size(24.)
            .color(color.gamma_multiply(0.7))
            .paint_at(ui, spinner);
    }
    button
}

/// A name in the toolbar that opens a menu: project, branch, recipe.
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
        egui::TextStyle::Button.resolve(ui.style())
    };
    let before = if icon.is_some() { 28. } else { 8. };
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, p.fg);
    let room = max_width.min(ui.available_width()) - before - 22.;
    job.wrap = egui::text::TextWrapping::truncate_at_width(room.max(0.));
    let galley = ui.painter().layout_job(job);
    let size = vec2(before + galley.size().x + 22., button_size(c));
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    if response.hovered() || egui::Popup::is_id_open(ui.ctx(), response.id.with("popup")) {
        ui.painter().rect_filled(rect, 7., hover_fill(p));
    }
    if let Some(icon) = icon {
        let place = Rect::from_center_size(rect.left_center() + vec2(16., 0.), vec2(16., 16.));
        if icon == "project" {
            project_badge(ui, place.expand(1.), text, p);
        } else {
            icons::paint(ui.painter(), place, icon, ICON, p.soft);
        }
    }
    let at = rect.left_center() + vec2(before, -galley.size().y / 2.);
    ui.painter().galley(at, galley, p.fg);
    let arrow = Rect::from_center_size(rect.right_center() - vec2(12., 0.), vec2(12., 12.));
    icons::paint(ui.painter(), arrow, "chevron", 12., p.soft);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, text));
    response
}

/// A small square with the initial of the project, in a color of its own.
fn project_badge(ui: &Ui, rect: Rect, name: &str, p: theme::Palette) {
    let colors = [
        p.accent,
        p.keyword,
        p.environment,
        p.number,
        p.string,
        p.error,
    ];
    let sum = name
        .chars()
        .fold(7usize, |sum, c| sum * 31 % 9973 + c as usize);
    let color = colors[sum % colors.len()].lerp_to_gamma(Color32::BLACK, 0.12);
    ui.painter().rect_filled(rect, 5., color);
    let initial = name.chars().find(|c| c.is_alphanumeric()).unwrap_or('T');
    let ink = if color.intensity() > 0.6 {
        Color32::from_gray(20)
    } else {
        Color32::WHITE
    };
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        initial.to_uppercase(),
        fonts::strong(ui.ctx(), 11.),
        ink,
    );
}

/// One button of a side bar.
pub struct Tool<'a> {
    pub icon: &'static str,
    pub label: &'a str,
    pub action: Action,
    pub is_open: bool,
    /// Something to look at there, such as an error.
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

/// Buttons down a side of the window: `top` ones, a gap, and `bottom` ones.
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
        ui.add_space(4.);
        for tool in tools {
            // Short windows show what fits.
            if ui.available_height() < button_size(c) {
                break;
            }
            let Some(tool) = tool else {
                let (line, _) = ui.allocate_exact_size(vec2(18., 5.), Sense::hover());
                ui.painter()
                    .hline(line.x_range(), line.center().y, (1., p.border));
                continue;
            };
            let tip = tip(tool.action, tool.label);
            let is_enabled = tool.misfit.is_none();
            let button = ui
                .add_enabled_ui(is_enabled, |ui| {
                    icon_button(ui, c, tool.icon, &tip, tool.is_open)
                })
                .inner;
            if let Some(why) = &tool.misfit {
                button.on_disabled_hover_text(why);
                continue;
            }
            if let Some(color) = tool.alert {
                let at = button.rect.right_top() + vec2(-7., 7.);
                ui.painter().circle_filled(at, 4.5, p.frame);
                ui.painter().circle_filled(at, 3., color);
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

/// The first row of a tool window: its title and buttons at the right.
pub fn pane_title<R>(
    ui: &mut Ui,
    c: &Config,
    title: &str,
    buttons: impl FnOnce(&mut Ui) -> R,
) -> (Response, R) {
    let height = super::styles::active(c).tab_height(c);
    let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    let mut inside = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(row.shrink2(vec2(8., 0.)))
            .layout(Layout::right_to_left(Align::Center)),
    );
    inside.spacing_mut().item_spacing.x = 1.;
    let result = buttons(&mut inside);
    let font = fonts::strong(ui.ctx(), c.ui_font_size);
    let title = inside
        .with_layout(Layout::left_to_right(Align::Center), |ui| {
            ui.add_space(6.);
            ui.add(
                egui::Label::new(egui::RichText::new(title).font(font))
                    .truncate()
                    .selectable(false)
                    .sense(Sense::click()),
            )
        })
        .inner;
    (title, result)
}

/// A small icon button in the title of a tool window.
pub fn title_button(ui: &mut Ui, c: &Config, icon: &str, tip: &str) -> Response {
    tinted_button(ui, c, icon, tip, false, 24., None)
}

/// `project > chapters > intro.tex`, where the last part is the one open.
pub fn breadcrumbs(ui: &mut Ui, c: &Config, parts: &[String]) {
    let p = theme::palette(c);
    let font = FontId::new(
        c.ui_font_size * 0.92,
        egui::TextStyle::Body.resolve(ui.style()).family,
    );
    ui.spacing_mut().item_spacing.x = 1.;
    for (i, part) in parts.iter().enumerate() {
        if i > 0 {
            let (arrow, _) = ui.allocate_exact_size(vec2(12., 12.), Sense::hover());
            icons::paint(ui.painter(), arrow, "crumb", 12., p.soft);
        }
        let color = if i + 1 == parts.len() { p.fg } else { p.soft };
        let text = egui::RichText::new(part).font(font.clone()).color(color);
        ui.add(egui::Label::new(text).truncate().selectable(false));
    }
}

/// Errors and warnings, or a check when there are none.
pub fn problem_counts(ui: &mut Ui, c: &Config, errors: usize, warnings: usize) -> Response {
    let p = theme::palette(c);
    let font = FontId::new(
        c.ui_font_size * 0.92,
        egui::TextStyle::Body.resolve(ui.style()).family,
    );
    let mut parts = vec![];
    if errors > 0 {
        parts.push(("problems", p.error, errors.to_string()));
    }
    if warnings > 0 {
        parts.push(("problems", p.warning, warnings.to_string()));
    }
    if parts.is_empty() {
        parts.push(("check", p.success, String::new()));
    }
    let parts: Vec<_> = parts
        .into_iter()
        .map(|(icon, color, n)| {
            (
                icon,
                color,
                ui.painter().layout_no_wrap(n, font.clone(), p.fg),
            )
        })
        .collect();
    let width: f32 = parts.iter().map(|(_, _, n)| n.size().x + 21.).sum();
    let height = widgets::row_height(ui) - 2.;
    let (rect, response) = ui.allocate_exact_size(vec2(width + 8., height), Sense::click());
    if response.hovered() {
        ui.painter().rect_filled(rect, 5., hover_fill(p));
    }
    let mut x = rect.left() + 6.;
    for (icon, color, number) in parts {
        let place = Rect::from_center_size(pos2(x + 7., rect.center().y), vec2(14., 14.));
        icons::paint(ui.painter(), place, icon, 14., color);
        let width = number.size().x;
        let at = pos2(x + 17., rect.center().y - number.size().y / 2.);
        ui.painter().galley(at, number, p.fg);
        x += width + 21.;
    }
    response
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
            title_button(ui, &c, "hide", "Hide");
            title_button(ui, &c, "filter", "Filter");
        });
        assert!(title.rect.right() <= 230. - 50., "{:?}", title.rect);

        let name = name_button(ui, &c, Some("project"), long, true, 120.);
        assert!(name.rect.width() <= 121., "{:?}", name.rect);
    });
    out.textures_delta.clear();
}
