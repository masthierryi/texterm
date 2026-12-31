//! Choosing a color theme.
//!
//! The idea: the theme is seen on the whole window while the selection walks through the
//! list, and Esc gives back the one from before. In: the themes there are. Out: the
//! chosen one.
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
    /// Brings the chosen line into sight.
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

    /// Changes `c` while the selection walks. `Some(true)` keeps the theme; `Some(false)`
    /// gave back the one from before.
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
        // Nothing darkens the window: the goal is to see it.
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
                    widgets::field(ui, &mut self.query)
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
                            ui.weak(tr("No matching theme"));
                        }
                    });
                ui.add_space(4.);
                widgets::divider(ui);
                let help = tr("↑ ↓ preview · Enter apply · Esc cancel");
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
    let radius = ui.visuals().widgets.inactive.corner_radius;
    let is_lit = is_selected || response.hovered();
    if is_lit {
        let fill = if is_selected {
            active.selection
        } else {
            active.fg.gamma_multiply(0.07)
        };
        ui.painter().rect_filled(rect, radius, fill);
    }
    ui.painter().text(
        rect.left_center() + vec2(8., 0.),
        Align2::LEFT_CENTER,
        name,
        egui::TextStyle::Button.resolve(ui.style()),
        if style.blocks() && !is_selected {
            ui.visuals().text_color()
        } else {
            active.fg
        },
    );
    // A strip with the colors of the theme.
    let strip = Rect::from_center_size(rect.right_center() - vec2(58., 0.), vec2(100., 16.));
    ui.painter().rect_filled(strip, radius, p.bg);
    ui.painter()
        .rect_stroke(strip, radius, (1., p.border), egui::StrokeKind::Inside);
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
fn thumbnail(ui: &Ui, rect: Rect, p: &Palette, radius: u8) {
    let paint = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    paint.rect_filled(rect, radius, p.frame);
    let inner = rect.shrink(5.);
    let split = inner.left() + inner.width() * 0.3;
    let tree = Rect::from_min_max(inner.min, pos2(split - 2., inner.bottom()));
    let editor = Rect::from_min_max(pos2(split + 2., inner.top()), inner.max);
    paint.rect_filled(tree, radius.min(4), p.panel);
    paint.rect_filled(editor, radius.min(4), p.bg);
    let line = |x: f32, y: f32, width: f32, color: Color32| {
        let bar = Rect::from_min_size(pos2(x, y), vec2(width, 2.5));
        paint.rect_filled(bar, radius.min(1), color);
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

/// Light, dark or as the system says; then the theme in use, which opens the pictures of
/// the others of the same kind.
pub fn gallery(ui: &mut Ui, c: &mut Config) {
    let is_system = c.theme_mode == "system";
    let is_dark = theme::palette(c).is_dark();
    let mode = match (is_system, is_dark) {
        (true, _) => 2,
        (_, true) => 1,
        _ => 0,
    };
    let look = c.clone();
    let names = [("Light", ""), ("Dark", ""), ("As the system", "")];
    let height = widgets::row_height(ui);
    if let Some(index) = super::shell::segmented(ui, &look, "theme_mode", &names, mode, height) {
        if index == 2 {
            c.theme_mode = "system".into();
        } else {
            let theme = if index == 1 {
                &c.theme_dark
            } else {
                &c.theme_light
            };
            theme::choose(c, &theme.clone());
            c.theme_mode = "single".into();
        }
    }
    let themes = theme::all();
    let kinds = if is_system {
        &[false, true][..]
    } else if is_dark {
        &[true][..]
    } else {
        &[false][..]
    };
    let mut chosen = None;
    for &is_dark in kinds {
        let current = match (is_system, is_dark) {
            (false, _) => theme::current(c),
            (_, true) => &c.theme_dark,
            _ => &c.theme_light,
        };
        let group: Vec<_> = themes
            .iter()
            .filter(|(_, p)| p.is_dark() == is_dark)
            .collect();
        let Some((name, palette)) = group.iter().find(|(name, _)| name == current) else {
            continue;
        };
        ui.add_space(4.);
        let id = ui.id().with(("themes", is_dark));
        let is_open = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
        let row = theme_row(ui, name, palette, false);
        // The strip of colors leaves this corner free.
        let arrow = row.rect.right_center() - vec2(122., 0.);
        let place = Rect::from_center_size(arrow, vec2(16., 16.));
        let icon = if is_open { "up" } else { "down" };
        let color = theme::palette(c).soft;
        super::icons::paint(ui.painter(), place, icon, 16., color);
        let row = row.on_hover_text(tr("Show other themes"));
        if row.clicked() {
            ui.data_mut(|d| d.insert_temp(id, !is_open));
        }
        if is_open {
            chosen = chosen.or(pictures(ui, c, &group, current));
        }
    }
    if let Some(name) = chosen {
        theme::choose(c, &name);
    }
    ui.weak(crate::i18n::tr_message(&format!(
        "Zed themes are supported: place the .json files in {}.",
        crate::privacy::shown(theme::folder())
    )));
}

/// The themes in pictures. Gives back the clicked one.
fn pictures(
    ui: &mut Ui,
    c: &Config,
    group: &[&(String, Palette)],
    current: &str,
) -> Option<String> {
    let radius = super::styles::active(c).button_radius(c);
    let active = theme::palette(c);
    let gap = 12.;
    let columns = ((ui.available_width() + gap) / 172.).floor().max(1.);
    let width = (ui.available_width() + gap) / columns - gap;
    let caption = c.ui_font_size * 1.8;
    let mut chosen = None;
    ui.add_space(6.);
    for row in group.chunks(columns as usize) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for (name, p) in row {
                let size = vec2(width, width * 0.5 + caption);
                let (rect, response) = ui.allocate_exact_size(size, Sense::click());
                let mut picture = rect;
                picture.max.y -= caption;
                if ui.is_rect_visible(rect) {
                    thumbnail(ui, picture, p, radius);
                }
                let ring = if name == current {
                    (2., active.accent)
                } else if response.hovered() {
                    (1.5, active.soft)
                } else {
                    (1., active.border)
                };
                ui.painter()
                    .rect_stroke(picture, radius, ring, egui::StrokeKind::Outside);
                let mut job = egui::text::LayoutJob::simple_singleline(
                    name.clone(),
                    egui::TextStyle::Button.resolve(ui.style()),
                    ui.visuals().text_color(),
                );
                job.wrap = egui::text::TextWrapping::truncate_at_width(width);
                let text = ui.painter().layout_job(job);
                let at = pos2(
                    rect.center().x - text.size().x / 2.,
                    rect.bottom() - caption + 5.,
                );
                ui.painter().galley(at, text, ui.visuals().text_color());
                response.widget_info(|| {
                    egui::WidgetInfo::selected(
                        egui::WidgetType::Button,
                        true,
                        name == current,
                        name,
                    )
                });
                if response.clicked() {
                    chosen = Some(name.clone());
                }
            }
        });
    }
    chosen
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
    fn layout_regression_terminal_thumbnail() {
        let c = Config {
            ui_style: "tui".into(),
            ..Default::default()
        };
        let ctx = egui::Context::default();
        crate::ui::styles::apply(&ctx, &c, egui::FontFamily::Monospace);
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(480., 320.))),
                ..Default::default()
            },
            |ui| {
                pictures(ui, &c, &[&("Sample".into(), theme::palette(&c))], "Sample");
            },
        );
        out.textures_delta.clear();
        for item in out.shapes {
            if let egui::Shape::Rect(r) = item.shape {
                assert_eq!(r.corner_radius, egui::CornerRadius::ZERO);
            }
        }
    }

    #[test]
    fn arrows_preview_enter_keeps_and_escape_restores() {
        for style in &crate::ui::styles::names() {
            let style = style.as_str();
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
    fn the_gallery_opens_to_the_themes_of_one_kind() {
        let ctx = egui::Context::default();
        let mut c = Config::default();
        let mut time = 0.;
        let mut frame = |c: &mut Config, events| {
            time += 0.1;
            let input = egui::RawInput {
                time: Some(time),
                events,
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(700., 3000.))),
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| gallery(ui, c));
            out.textures_delta.clear();
            let texts = out.shapes.iter().filter_map(|s| match &s.shape {
                egui::Shape::Text(t) => Some((t.galley.text().to_owned(), t.pos)),
                _ => None,
            });
            texts.collect::<Vec<_>>()
        };
        frame(&mut c, vec![]);
        let shown = frame(&mut c, vec![]);
        let count = |shown: &[(String, egui::Pos2)]| {
            let all = theme::all();
            let named = shown
                .iter()
                .filter(|(t, _)| all.iter().any(|(n, _)| n == t));
            named.count()
        };
        // Closed: only the theme in use.
        assert_eq!(count(&shown), 1);
        let press = |label: &str, shown: &[(String, egui::Pos2)]| {
            let pos = shown.iter().find(|(t, _)| t.contains(label)).unwrap().1 + vec2(3., 3.);
            let button = |pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            };
            [
                vec![egui::Event::PointerMoved(pos), button(true)],
                vec![button(false)],
            ]
        };
        for events in press(theme::current(&c).to_owned().as_str(), &shown) {
            frame(&mut c, events);
        }
        let shown = frame(&mut c, vec![]);
        let dark = theme::all().iter().filter(|(_, p)| p.is_dark()).count();
        assert_eq!(count(&shown), dark + 1);
        for events in press(tr("Light"), &shown) {
            frame(&mut c, events);
        }
        frame(&mut c, vec![]);
        assert!(!theme::palette(&c).is_dark() && c.theme_mode == "single");
        assert_eq!(count(&frame(&mut c, vec![])), 1);
    }
}
