//! Choosing a color theme: a list that shows each one on the whole window as
//! the selection moves, and the gallery in Settings.
use super::{
    finder::{plain, score},
    styles, widgets,
};
use crate::{
    config::Config,
    i18n::tr,
    theme::{self, Palette},
};
use egui::{Align2, Color32, Key, Modifiers, Rect, Sense, Ui, pos2, vec2};

type Choice = (String, String, String, String);

fn choice(c: &Config) -> Choice {
    let c = c.clone();
    (c.theme, c.theme_mode, c.theme_light, c.theme_dark)
}

fn restore(c: &mut Config, (theme, mode, light, dark): Choice) {
    c.theme = theme;
    c.theme_mode = mode;
    c.theme_light = light;
    c.theme_dark = dark;
}

pub struct Selector {
    query: String,
    before: Choice,
    themes: Vec<(String, Palette)>,
    selected: usize,
    /// Brings the selected row into view.
    reveal: bool,
}

impl Selector {
    pub fn open(c: &Config) -> Self {
        let themes = theme::all();
        let selected = themes
            .iter()
            .position(|(name, _)| name == theme::current(c));
        Self {
            query: String::new(),
            before: choice(c),
            themes,
            selected: selected.unwrap_or(0),
            reveal: true,
        }
    }

    fn matches(&self) -> Vec<usize> {
        let words = plain(&self.query);
        let mut found: Vec<_> = (0..self.themes.len())
            .filter_map(|index| {
                let name = plain(&self.themes[index].0);
                let scores = words.split_whitespace().map(|word| score(&name, word));
                Some((scores.sum::<Option<i32>>()?, index))
            })
            .collect();
        found.sort_by_key(|&(score, index)| (-score, index));
        found.into_iter().map(|(_, index)| index).collect()
    }

    /// Changes `c` while the selection moves. `Some(true)` keeps the theme;
    /// `Some(false)` put back the one from before.
    pub fn show(&mut self, ctx: &egui::Context, c: &mut Config) -> Option<bool> {
        let (up, down, enter) = ctx.input_mut(|i| {
            (
                i.consume_key(Modifiers::NONE, Key::ArrowUp),
                i.consume_key(Modifiers::NONE, Key::ArrowDown),
                i.consume_key(Modifiers::NONE, Key::Enter),
            )
        });
        let matches = self.matches();
        let mut selected = self.selected;
        if (up || down) && !matches.is_empty() {
            let row = matches.iter().position(|&i| i == selected).unwrap_or(0);
            let row = row + matches.len() + usize::from(down) - usize::from(up);
            selected = matches[row % matches.len()];
            self.reveal = true;
        }
        let mut done = enter.then_some(true);
        // Nothing darkens the window: the point is to see it.
        let modal = egui::Modal::new("theme_selector".into())
            .area(
                egui::Modal::default_area("theme_selector".into())
                    .anchor(Align2::CENTER_TOP, vec2(0., 56.)),
            )
            .backdrop_color(Color32::TRANSPARENT)
            .frame(styles::active(c).modal_frame(&ctx.global_style(), theme::palette(c)))
            .show(ctx, |ui| {
                ui.set_width((c.ui_font_size * 32.).min(ctx.content_rect().width() - 40.));
                let field = ui.add(
                    egui::TextEdit::singleline(&mut self.query)
                        .id("theme_query".into())
                        .hint_text(tr("Search themes"))
                        .desired_width(f32::INFINITY),
                );
                field.request_focus();
                if field.changed()
                    && let Some(&first) = self.matches().first()
                {
                    selected = first;
                    self.reveal = true;
                }
                ui.add_space(4.);
                let height = (ctx.content_rect().height() * 0.5).clamp(120., 420.);
                egui::ScrollArea::vertical()
                    .max_height(height)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 1.;
                        let mut group = None;
                        for &index in &matches {
                            let (name, palette) = &self.themes[index];
                            if self.query.is_empty() && group != Some(palette.is_dark()) {
                                group = Some(palette.is_dark());
                                let title = if palette.is_dark() { "Dark" } else { "Light" };
                                ui.add_space(4.);
                                let title =
                                    egui::RichText::new(tr(title)).color(theme::palette(c).soft);
                                ui.label(title);
                            }
                            let row = theme_row(ui, name, palette, index == selected);
                            if index == selected && self.reveal {
                                row.scroll_to_me(None);
                            }
                            if row.clicked() {
                                selected = index;
                                done = Some(true);
                            }
                        }
                        if matches.is_empty() {
                            ui.weak(tr("No theme has this name"));
                        }
                    });
                ui.add_space(4.);
                widgets::divider(ui);
                let help = tr("↑ ↓ show a theme · Enter keeps it · Esc goes back");
                ui.label(egui::RichText::new(help).color(theme::palette(c).soft));
            });
        if std::mem::replace(&mut self.selected, selected) != selected {
            theme::choose(c, &self.themes[selected].0);
        } else {
            self.reveal = false;
        }
        if modal.should_close() && done.is_none() {
            restore(c, self.before.clone());
            done = Some(false);
        }
        if done == Some(true) {
            theme::choose(c, &self.themes[selected].0);
        }
        done
    }
}

fn theme_row(ui: &mut Ui, name: &str, p: &Palette, is_selected: bool) -> egui::Response {
    let size = vec2(ui.available_width(), widgets::row_height(ui) + 4.);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let (style, active) = widgets::active_style(ui);
    let is_lit = is_selected || response.hovered();
    if is_lit {
        let fill = if is_selected {
            active.selection
        } else {
            active.fg.gamma_multiply(0.07)
        };
        ui.painter()
            .rect_filled(rect, if style.terminal_labels() { 0 } else { 5 }, fill);
    }
    ui.painter().text(
        rect.left_center() + vec2(8., 0.),
        Align2::LEFT_CENTER,
        name,
        egui::TextStyle::Button.resolve(ui.style()),
        active.fg,
    );
    // A strip in the colors of the theme.
    let strip = Rect::from_center_size(rect.right_center() - vec2(58., 0.), vec2(100., 16.));
    ui.painter().rect_filled(strip, 5., p.bg);
    ui.painter()
        .rect_stroke(strip, 5., (1., p.border), egui::StrokeKind::Inside);
    let colors = [p.fg, p.accent, p.keyword, p.string, p.number, p.error];
    for (i, color) in colors.into_iter().enumerate() {
        let at = strip.left_center() + vec2(13. + 15. * i as f32, 0.);
        ui.painter().circle_filled(at, 4., color);
    }
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Button, true, is_selected, name)
    });
    response
}

/// A small picture of the program with the colors of a theme.
fn thumbnail(ui: &Ui, rect: Rect, p: &Palette) {
    let paint = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    paint.rect_filled(rect, 7., p.frame);
    let inner = rect.shrink(5.);
    let split = inner.left() + inner.width() * 0.3;
    let tree = Rect::from_min_max(inner.min, pos2(split - 2., inner.bottom()));
    let editor = Rect::from_min_max(pos2(split + 2., inner.top()), inner.max);
    paint.rect_filled(tree, 4., p.panel);
    paint.rect_filled(editor, 4., p.bg);
    let line = |x: f32, y: f32, width: f32, color: Color32| {
        let bar = Rect::from_min_size(pos2(x, y), vec2(width, 2.5));
        paint.rect_filled(bar, 1., color);
    };
    let step = (editor.height() - 8.) / 5.;
    for row in 0..4 {
        let y = tree.top() + 6. + step * row as f32;
        let color = if row == 1 { p.accent } else { p.soft };
        line(
            tree.left() + 5.,
            y,
            tree.width() * [0.5, 0.65, 0.4, 0.55][row],
            color,
        );
    }
    let rows: [&[(f32, Color32)]; 5] = [
        &[(0.24, p.command), (0.3, p.brace)],
        &[(0.2, p.keyword), (0.36, p.fg)],
        &[(0.5, p.fg), (0.2, p.number)],
        &[(0.3, p.string), (0.3, p.fg)],
        &[(0.55, p.comment)],
    ];
    for (row, words) in rows.into_iter().enumerate() {
        let mut x = editor.left() + 6.;
        for &(part, color) in words {
            let width = (editor.width() - 14.) * part;
            line(x, editor.top() + 6. + step * row as f32, width, color);
            x += width + 3.;
        }
    }
}

/// Every theme as a picture. Click to use.
pub fn gallery(ui: &mut Ui, c: &mut Config) {
    let mut follows = c.theme_mode == "system";
    widgets::toggle(
        ui,
        "Follow the light and dark modes of the system",
        &mut follows,
    );
    c.theme_mode = if follows { "system" } else { "single" }.into();
    if follows {
        ui.weak(tr(
            "A light and a dark theme are kept; the system chooses which one shows.",
        ));
    }
    let themes = theme::all();
    let current = theme::current(c).to_owned();
    let active = theme::palette(c);
    let gap = 12.;
    let columns = ((ui.available_width() + gap) / 172.).floor().max(1.);
    let width = (ui.available_width() + gap) / columns - gap;
    let caption = c.ui_font_size * 1.8;
    let mut chosen = None;
    for is_dark in [true, false] {
        ui.add_space(4.);
        let title = tr(if is_dark { "Dark" } else { "Light" });
        ui.label(egui::RichText::new(title).color(active.soft));
        let group: Vec<_> = themes
            .iter()
            .filter(|(_, p)| p.is_dark() == is_dark)
            .collect();
        for row in group.chunks(columns as usize) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for (name, p) in row {
                    let size = vec2(width, width * 0.5 + caption);
                    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
                    let mut picture = rect;
                    picture.max.y -= caption;
                    if ui.is_rect_visible(rect) {
                        thumbnail(ui, picture, p);
                    }
                    let kept = [&c.theme_light, &c.theme_dark].contains(&name);
                    let ring = if *name == current {
                        (2., active.accent)
                    } else if follows && kept || response.hovered() {
                        (1.5, active.soft)
                    } else {
                        (1., active.border)
                    };
                    ui.painter()
                        .rect_stroke(picture, 7., ring, egui::StrokeKind::Outside);
                    let mut job = egui::text::LayoutJob::simple_singleline(
                        name.clone(),
                        egui::TextStyle::Button.resolve(ui.style()),
                        active.fg,
                    );
                    job.wrap = egui::text::TextWrapping::truncate_at_width(width);
                    let text = ui.painter().layout_job(job);
                    let at = pos2(
                        rect.center().x - text.size().x / 2.,
                        rect.bottom() - caption + 5.,
                    );
                    ui.painter().galley(at, text, active.fg);
                    response.widget_info(|| {
                        let is_current = *name == current;
                        egui::WidgetInfo::selected(egui::WidgetType::Button, true, is_current, name)
                    });
                    if response.clicked() {
                        chosen = Some(name.clone());
                    }
                }
            });
        }
    }
    if let Some(name) = chosen {
        theme::choose(c, &name);
    }
    ui.weak(crate::i18n::tr_message(&format!(
        "Zed themes work here: put their .json files in {}.",
        theme::folder().display()
    )));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(key: Key) -> Vec<egui::Event> {
        vec![egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }]
    }

    #[test]
    fn arrows_preview_enter_keeps_and_escape_restores() {
        for style in ["tui", "modern_gui"] {
            let ctx = egui::Context::default();
            let mut c = Config {
                ui_style: style.into(),
                theme: "Ayu Dark".into(),
                ..Default::default()
            };
            let start = c.clone();
            let mut selector = Selector::open(&c);
            let frame = |selector: &mut Selector, c: &mut Config, events| {
                let mut result = None;
                let input = egui::RawInput {
                    events,
                    ..Default::default()
                };
                let mut out = ctx.run_ui(input, |ui| {
                    widgets::sync_style(ui.ctx(), c);
                    result = result.or(selector.show(ui.ctx(), c));
                });
                out.textures_delta.clear();
                result
            };
            assert_eq!(frame(&mut selector, &mut c, vec![]), None);
            assert_eq!(c, start);
            frame(&mut selector, &mut c, press(Key::ArrowDown));
            assert_eq!(c.theme, "Ayu Mirage");
            assert_eq!(
                frame(&mut selector, &mut c, press(Key::Escape)),
                Some(false)
            );
            assert_eq!(c, start);

            let mut selector = Selector::open(&c);
            frame(&mut selector, &mut c, vec![]);
            let typed = vec![egui::Event::Text("one lig".into())];
            frame(&mut selector, &mut c, typed);
            assert_eq!(c.theme, "One Light");
            assert_eq!(frame(&mut selector, &mut c, press(Key::Enter)), Some(true));
            assert_eq!(
                (c.theme.as_str(), c.theme_light.as_str()),
                ("One Light", "One Light")
            );
        }
    }

    #[test]
    fn the_gallery_shows_every_theme() {
        let ctx = egui::Context::default();
        let mut c = Config::default();
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| gallery(ui, &mut c));
        out.textures_delta.clear();
        let names: Vec<_> = out
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::Shape::Text(t) => Some(t.galley.text().to_owned()),
                _ => None,
            })
            .collect();
        for (name, _) in theme::all() {
            assert!(names.contains(&name), "{name}");
        }
    }
}
