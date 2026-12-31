//! The tabs, of the editor and of the reader.
//!
//! The idea: a single strip for both, with the shortest name that still tells the open
//! files apart. The reader also opens images and texts of the project here. In: the list
//! and the open one. Out: choosing or closing one.
use super::widgets;
use crate::{
    config::{Config, TabSizing},
    i18n::Strings,
};
use egui::Ui;
use std::path::{Path, PathBuf};

pub struct Tab<'a> {
    pub index: usize,
    pub path: Option<&'a Path>,
    pub dirty: bool,
    pub closable: bool,
    pub caption: Option<String>,
}

/// The space of the icon of the file.
const ICON_ROOM: egui::Vec2 = egui::vec2(16., 16.);

pub enum Action {
    Select(usize),
    Close(usize),
}

fn display_path(path: &Path) -> String {
    let path = path.to_string_lossy().replace('\\', "/");
    if let Some(unc) = path.strip_prefix("//?/UNC/") {
        return format!("//{unc}");
    }
    path.strip_prefix("//?/").unwrap_or(&path).to_owned()
}

fn middle_title(text: &str, limit: usize) -> String {
    let chars: Vec<_> = text.chars().collect();
    if chars.len() <= limit {
        return text.to_owned();
    }
    if limit == 0 {
        return String::new();
    }
    let start = limit / 2;
    let end = (limit - 1) / 2;
    format!(
        "{}…{}",
        chars[..start].iter().collect::<String>(),
        chars[chars.len() - end..].iter().collect::<String>()
    )
}

fn tab_labels(tabs: &[Tab], root: Option<&Path>, untitled: &str) -> Vec<(String, String)> {
    let root = root.map(display_path);
    let paths: Vec<_> = tabs
        .iter()
        .map(|tab| {
            let Some(path) = tab.path else {
                return tab.caption.clone().unwrap_or_else(|| untitled.to_owned());
            };
            let full = display_path(path);
            if let Some(root) = &root {
                let mut segments = full.split('/');
                let windows = cfg!(windows) || root.as_bytes().get(1) == Some(&b':');
                if root.trim_end_matches('/').split('/').all(|part| {
                    segments
                        .next()
                        .is_some_and(|s| s == part || windows && s.eq_ignore_ascii_case(part))
                }) {
                    return segments.collect::<Vec<_>>().join("/");
                }
            }
            crate::privacy::shown(full)
        })
        .collect();
    let mut counts = std::collections::HashMap::new();
    for path in &paths {
        for suffix in std::iter::successors(Some(path.as_str()), |s| {
            s.split_once('/').map(|(_, rest)| rest)
        }) {
            *counts.entry(suffix).or_insert(0usize) += 1;
        }
    }
    paths
        .iter()
        .map(|path| {
            let mut label = path.as_str();
            while let Some((_, shorter)) = label.split_once('/') {
                if counts[shorter] > 1 {
                    break;
                }
                label = shorter;
            }
            (label.to_owned(), path.clone())
        })
        .collect()
}

pub fn strip(
    ui: &mut Ui,
    id: &'static str,
    tabs: &[Tab],
    root: Option<&Path>,
    active: usize,
    config: &Config,
    s: &Strings,
) -> Option<Action> {
    let mut action = None;
    let palette = crate::theme::palette(config);
    let selected_id = ui.id().with((id, "selected"));
    let selected = tabs.iter().find(|t| t.index == active).and_then(|t| t.path);
    let current = egui::Id::new((selected, active));
    let reveal = ui.data_mut(|data| {
        let changed = data.get_temp::<egui::Id>(selected_id) != Some(current);
        if changed {
            data.insert_temp(selected_id, current);
        }
        changed
    });
    let previous_scroll = ui.spacing().scroll;
    super::widgets::hover_scrollbar(ui, 3.);
    let font = egui::TextStyle::Button.resolve(ui.style());
    let ch = ui.fonts_mut(|f| f.glyph_width(&font, '0')).max(1.);
    let width = (ch * f32::from(config.tab_width_ch) + 2. * ui.spacing().button_padding.x).ceil();
    let line = ui.max_rect().x_range();
    let track = ui.painter().add(egui::Shape::Noop);
    widgets::take_active_tab(ui.ctx());
    let style = super::styles::active(config);
    let height = style.tab_height(config);
    let free = ui.available_rect_before_wrap();
    let row = free.with_max_y(free.top() + height);
    let width_left = free.width() - super::window_controls::overlap(ui.ctx(), row, config);
    let area = egui::ScrollArea::horizontal().id_salt(id);
    let scroll = area.max_width(width_left).show(ui, |ui| {
        if ui.rect_contains_pointer(row.with_max_x(row.left() + width_left)) {
            let delta = ui.input_mut(|i| {
                let delta = i.smooth_scroll_delta.y;
                i.smooth_scroll_delta.y = 0.;
                delta
            });
            ui.scroll_with_delta(egui::vec2(delta, 0.));
        }
        let row = egui::vec2(ui.available_width(), height);
        let layout = egui::Layout::left_to_right(egui::Align::Center);
        ui.allocate_ui_with_layout(row, layout, |ui| {
            ui.spacing_mut().item_spacing.x = if style.code() { 0. } else { 3. };
            for (tab, (mut name, tooltip)) in tabs.iter().zip(tab_labels(tabs, root, &s.untitled)) {
                let file = tab.path.is_some() || tab.caption.is_none();
                if file && let Some(caption) = &tab.caption {
                    name = format!("{caption} · {name}");
                }
                let tab_width = match config.tab_sizing {
                    TabSizing::FitText => width_left,
                    TabSizing::EqualWidth => width,
                };
                let room = tab_width
                    - 2. * ui.spacing().button_padding.x
                    - if file && style.has_shell() {
                        ICON_ROOM.x + 4.
                    } else {
                        0.
                    }
                    - if tab.closable { 19. } else { 0. };
                let mut limit = name.chars().count();
                while limit > 1
                    && ui
                        .painter()
                        .layout_no_wrap(middle_title(&name, limit), font.clone(), palette.fg)
                        .size()
                        .x
                        > room
                {
                    limit -= 1;
                }
                name = middle_title(&name, limit);
                // In Code a tab with changes has a dot where the close button is.
                if tab.dirty && !(style.code() && tab.closable) {
                    name.push(' ');
                    name.push_str(&s.dirty_marker);
                }
                let close_id = ui.id().with((id, tab.index, "close"));
                let icon_id = ui.id().with((id, tab.index, "icon"));
                let response = widgets::tab_with_layout(
                    ui,
                    palette,
                    &name,
                    active == tab.index,
                    |ui, button| {
                        let mut button = button.min_size(egui::vec2(0., height));
                        if file && style.has_shell() {
                            button = button.left_text(egui::Atom::custom(icon_id, ICON_ROOM));
                        }
                        if tab.closable {
                            button = button
                                .right_text(egui::Atom::custom(close_id, egui::vec2(15., 15.)));
                        }
                        match config.tab_sizing {
                            TabSizing::FitText => ui.add(button),
                            TabSizing::EqualWidth => {
                                ui.add_sized([width, height], button.truncate())
                            }
                        }
                    },
                );
                if file && style.has_shell() {
                    let path = tab.path.unwrap_or(Path::new("untitled.tex"));
                    let kind = super::file_icons::kind(path, false, false, false);
                    let left = response.rect.left() + ui.spacing().button_padding.x;
                    super::file_icons::paint(
                        ui.painter(),
                        egui::pos2(left, response.rect.center().y),
                        super::file_icons::resolve(config),
                        kind,
                        palette,
                        s,
                        &font,
                    );
                }
                if active == tab.index && reveal {
                    response.scroll_to_me(None);
                }
                if response.clicked() {
                    action = Some(Action::Select(tab.index));
                }
                let middle = id != "viewer_tabs" && response.middle_clicked();
                let close = tab.closable && {
                    let center = response.rect.right_center()
                        - egui::vec2(ui.spacing().button_padding.x + 7.5, 0.);
                    let hit = egui::Rect::from_center_size(center, egui::vec2(17., 17.));
                    let control = ui
                        .interact(hit, close_id, egui::Sense::click())
                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                    let is_hot = control.hovered();
                    let is_seen = active == tab.index || response.contains_pointer() || is_hot;
                    if style.code() && tab.dirty && !is_hot {
                        ui.painter().circle_filled(center, 4., palette.fg);
                    } else if !style.code() || is_seen {
                        let mark = widgets::Marker::Close;
                        style.paint_marker(ui.painter(), control.rect, palette, mark, is_hot);
                    }
                    control.on_hover_text(&s.close).clicked()
                };
                response.on_hover_text(tooltip);
                if close || (tab.closable && middle) {
                    action = Some(Action::Close(tab.index));
                }
            }
        })
        .response
        .rect
    });
    // The inner rectangle of a horizontal scroll may include the whole PDF panel. Only
    // the actual line belongs to the strip and its divider.
    let bar = egui::Rect::from_x_y_ranges(line, scroll.inner.y_range());
    let open = widgets::take_active_tab(ui.ctx());
    super::styles::active(config).paint_tab_track(
        ui.painter(),
        track,
        bar,
        palette,
        open,
        config.corner_radius.min(12),
    );
    ui.spacing_mut().scroll = previous_scroll;
    action
}

#[test]
fn shortest_unique_suffixes_and_project_tooltips() {
    let paths = [
        r"C:\paper\intro\common\main.tex",
        "C:/paper/appendix/common/main.tex",
        "C:/paper/ç ã é 😀.tex",
        "C:/paper/main.tex",
        "C:/paper-other/sub/notes.tex",
        "C:/paper/external/main.tex",
    ];
    let tabs = paths
        .iter()
        .enumerate()
        .map(|(index, p)| Tab {
            index,
            path: Some(Path::new(p)),
            dirty: false,
            caption: None,
            closable: true,
        })
        .collect::<Vec<_>>();
    let root = Some(Path::new("c:/paper"));
    let labels = tab_labels(&tabs, root, "untitled");
    assert_eq!(labels[0].0, "intro/common/main.tex");
    assert_eq!(labels[1].0, "appendix/common/main.tex");
    assert_eq!(labels[2].0, "ç ã é 😀.tex");
    assert_eq!(labels[3].0, "main.tex");
    assert_eq!(labels[4].1, "C:/paper-other/sub/notes.tex");
    assert_eq!(labels[5].0, "external/main.tex");
    assert_eq!(
        tab_labels(&tabs[..1], root, "untitled")[0],
        ("main.tex".into(), "intro/common/main.tex".into())
    );
}

#[test]
fn hover_preserves_tab_rects() {
    for name in ["tui", "modern_gui", "code"] {
        let ctx = egui::Context::default();
        let c = Config {
            ui_style: name.into(),
            ..Default::default()
        };
        crate::ui::styles::apply(&ctx, &c, egui::FontFamily::Proportional);
        let draw = |events| {
            let mut rects = Vec::new();
            ctx.run_ui(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ui| {
                    widgets::sync_style(&ctx, &c);
                    ui.horizontal(|ui| {
                        rects.clear();
                        for label in ["ç ã é 🦀 •", "two.tex"] {
                            rects.push(
                                widgets::tab_with_layout(
                                    ui,
                                    crate::theme::palette(&c),
                                    label,
                                    false,
                                    |ui, b| {
                                        ui.add(b.right_text(egui::Atom::custom(
                                            ui.id().with(label),
                                            egui::vec2(15., 15.),
                                        )))
                                    },
                                )
                                .rect,
                            );
                        }
                    });
                },
            )
            .textures_delta
            .clear();
            rects
        };
        let before = draw(vec![]);
        assert_eq!(
            before,
            draw(vec![egui::Event::PointerMoved(before[0].center())])
        );
    }
}
#[test]
fn tabs_share_one_row_with_and_without_close_buttons() {
    for tab_sizing in [TabSizing::FitText, TabSizing::EqualWidth] {
        let config = Config {
            ui_style: "tui".into(),
            tab_sizing,
            ..Default::default()
        };
        let palette = crate::theme::palette(&config);
        let tabs = [0, 1, 2].map(|index| Tab {
            index,
            path: Some(Path::new("chapter.tex")),
            dirty: false,
            caption: None,
            closable: index != 0,
        });
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            widgets::sync_style(ui.ctx(), &config);
            strip(
                ui,
                "viewer_tabs",
                &tabs,
                None,
                0,
                &config,
                &Strings::default(),
            );
        });
        output.textures_delta.clear();
        let rows: Vec<_> = output
            .shapes
            .iter()
            .filter_map(|item| match &item.shape {
                egui::Shape::LineSegment { points, stroke }
                    if stroke.color == palette.border && points[0].x == points[1].x =>
                {
                    Some((points[0].y, points[1].y))
                }
                _ => None,
            })
            .collect();
        // The tabs of the TUI: one `│` separator for each tab, all on the same line.
        assert_eq!(rows.len(), 3, "{rows:?}");
        assert!(rows.iter().all(|row| *row == rows[0]), "{rows:?}");
        let accents: Vec<_> = output
            .shapes
            .iter()
            .filter_map(|item| match &item.shape {
                egui::Shape::LineSegment { points, stroke }
                    if stroke.color == palette.accent && points[0].y == points[1].y =>
                {
                    Some(points[0].y)
                }
                _ => None,
            })
            .collect();
        // Only the active tab has the indicator: a stroke on top.
        assert_eq!(accents.len(), 1, "{accents:?}");
        assert!(accents[0] <= rows[0].0 + 2., "{accents:?} {rows:?}");
        // The inactive tabs are transparent, without a background.
        assert!(!output.shapes.iter().any(|item| matches!(&item.shape,
            egui::Shape::Rect(r) if r.fill != egui::Color32::TRANSPARENT
                && (r.fill == palette.selection || r.fill == palette.accent))));
        let lines: Vec<_> = output
            .shapes
            .iter()
            .filter_map(|item| match &item.shape {
                egui::Shape::LineSegment { points, stroke }
                    if points[0].y == points[1].y && stroke.color == palette.border =>
                {
                    Some((points[0].y, points[1].x - points[0].x))
                }
                _ => None,
            })
            .collect();
        // A continuous line crosses the whole bar below the tabs.
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(
            lines[0].0 >= rows[0].1 - 1. && lines[0].1 >= 600.,
            "{lines:?}"
        );
    }
}

#[test]
fn embedded_close_button_closes_without_selecting() {
    use egui::{Event, PointerButton, RawInput};
    for tab_sizing in [TabSizing::FitText, TabSizing::EqualWidth] {
        let ctx = egui::Context::default();
        let config = Config {
            ui_style: "tui".into(),
            tab_sizing,
            ..Default::default()
        };
        let tabs = [Tab {
            index: 1,
            path: Some(Path::new("chapter.tex")),
            dirty: true,
            caption: None,
            closable: true,
        }];
        let run = |events| {
            let mut action = None;
            let mut output = ctx.run_ui(
                RawInput {
                    events,
                    ..Default::default()
                },
                |ui| {
                    action = strip(
                        ui,
                        "viewer_tabs",
                        &tabs,
                        None,
                        0,
                        &config,
                        &Strings::default(),
                    );
                },
            );
            let marker = output.shapes.iter().find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.text() == "x" => {
                    Some(shape.shape.visual_bounding_rect().center())
                }
                _ => None,
            });
            output.textures_delta.clear();
            (marker, action)
        };
        run(vec![]);
        let pos = run(vec![]).0.unwrap();
        let click = |pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        run(vec![Event::PointerMoved(pos), click(true)]);
        assert!(matches!(run(vec![click(false)]).1, Some(Action::Close(1))));
    }
}

pub fn supported(path: &Path) -> bool {
    path.extension()
        .and_then(|v| v.to_str())
        .is_some_and(|ext| {
            ["pdf", "png", "jpg", "jpeg", "webp"]
                .iter()
                .any(|v| ext.eq_ignore_ascii_case(v))
        })
}

#[derive(Default)]
pub struct Viewer {
    pub paths: Vec<PathBuf>,
    pub selected: Option<PathBuf>,
    pub compiled_closed: bool,
}

impl Viewer {
    pub fn open(&mut self, path: PathBuf, tabs: bool, compiled: Option<&Path>) {
        if !tabs {
            self.paths.clear();
        }
        if compiled == Some(&path) {
            self.compiled_closed = false;
            self.selected = None;
            return;
        }
        if tabs && !self.paths.contains(&path) {
            self.paths.push(path.clone());
        }
        self.selected = Some(path);
    }
    pub fn change(&mut self, from: &Path, to: Option<&Path>) {
        let update = |path: &PathBuf| {
            if let Ok(relative) = path.strip_prefix(from) {
                to.map(|base| {
                    if relative.as_os_str().is_empty() {
                        base.to_owned()
                    } else {
                        base.join(relative)
                    }
                })
                .filter(|p| supported(p))
            } else {
                Some(path.clone())
            }
        };
        self.selected = self.selected.as_ref().and_then(update);
        self.paths = self.paths.iter().filter_map(update).collect();
    }
    pub fn tabs(
        &mut self,
        ui: &mut Ui,
        compiled: Option<&Path>,
        config: &Config,
        s: &Strings,
    ) -> bool {
        if let Some(compiled) = compiled {
            self.paths.retain(|path| path != compiled);
            if self.selected.as_deref() == Some(compiled) {
                self.selected = None;
            }
        }
        if let Some(path) = &self.selected
            && !self.paths.contains(path)
        {
            self.paths.push(path.clone());
        }
        let mut tabs = Vec::new();
        if let Some(path) = compiled.filter(|_| !self.compiled_closed) {
            tabs.push(Tab {
                index: 0,
                path: Some(path),
                dirty: false,
                caption: None,
                closable: true,
            });
        }
        let mut active = 0;
        for (index, path) in self.paths.iter().enumerate() {
            if self.selected.as_ref() == Some(path) {
                active = index + 1;
            }
            tabs.push(Tab {
                index: index + 1,
                path: Some(path),
                dirty: false,
                caption: None,
                closable: true,
            });
        }
        if !tabs.is_empty() {
            match strip(ui, "viewer_tabs", &tabs, None, active, config, s) {
                Some(Action::Select(0)) => self.selected = None,
                Some(Action::Select(i)) => self.selected = Some(self.paths[i - 1].clone()),
                Some(Action::Close(i)) => {
                    if i == 0 {
                        self.compiled_closed = true;
                        self.selected = self.paths.last().cloned();
                        return self.selected.is_some();
                    }
                    self.paths.remove(i - 1);
                    if i == active {
                        self.selected = self.paths.last().cloned();
                        if self.selected.is_none() && compiled.is_none() {
                            return false;
                        }
                    }
                }
                None => {}
            }
        }
        true
    }
}

#[test]
fn long_titles_keep_both_ends() {
    assert_eq!(middle_title("çãé🦀abcdefgh", 7), "çãé…fgh");
    assert_eq!(middle_title("short", 7), "short");
}
