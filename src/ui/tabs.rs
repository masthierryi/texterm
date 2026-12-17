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
}

pub enum Action {
    Select(usize),
    Close(usize),
}

pub fn strip(
    ui: &mut Ui,
    id: &'static str,
    tabs: &[Tab],
    active: usize,
    config: &Config,
    s: &Strings,
) -> Option<Action> {
    let mut action = None;
    let palette = crate::theme::palette(config);
    let selected_id = ui.id().with((id, "selected"));
    let selected = tabs.iter().find(|t| t.index == active).and_then(|t| t.path);
    let current = egui::Id::new(selected);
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
    let scroll = egui::ScrollArea::horizontal().id_salt(id).show(ui, |ui| {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 3.;
            // The same row height as the rest of the interface.
            let height = widgets::row_height(ui);
            for tab in tabs {
                let mut name = tab
                    .path
                    .and_then(Path::file_name)
                    .map_or_else(|| s.untitled.clone(), |n| n.to_string_lossy().into_owned());
                if tab.dirty {
                    name.push(' ');
                    name.push_str(&s.dirty_marker);
                }
                let close_id = ui.id().with((id, tab.index, "close"));
                let response = widgets::tab_with_layout(
                    ui,
                    palette,
                    &name,
                    active == tab.index,
                    |ui, button| {
                        let mut button = button.min_size(egui::vec2(0., height));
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
                    super::styles::active(config).paint_marker(
                        ui.painter(),
                        control.rect,
                        palette,
                        widgets::Marker::Close,
                        false,
                    );
                    control.on_hover_text(&s.close).clicked()
                };
                if let Some(path) = tab.path {
                    response.on_hover_text(path.display().to_string());
                }
                if close || (tab.closable && middle) {
                    action = Some(Action::Close(tab.index));
                }
            }
        })
        .response
        .rect
    });
    // A horizontal ScrollArea's inner rect may include the entire PDF pane.
    // Only the actual row belongs to the recessed track and its divider.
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
fn hover_preserves_tab_rects() {
    for name in ["tui", "modern_gui"] {
        let ctx = egui::Context::default();
        let c = Config {
            ui_style: name.into(),
            ..Default::default()
        };
        crate::theme::style(&ctx, &c, egui::FontFamily::Proportional);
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
            tab_sizing,
            ..Default::default()
        };
        let palette = crate::theme::palette(&config);
        let tabs = [0, 1, 2].map(|index| Tab {
            index,
            path: Some(Path::new("chapter.tex")),
            dirty: false,
            closable: index != 0,
        });
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            strip(ui, "viewer_tabs", &tabs, 0, &config, &Strings::default());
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
        // TUI bufferline: one `│` separator per tab, all on the same row.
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
        // Only the active buffer has the indicator: a top line.
        assert_eq!(accents.len(), 1, "{accents:?}");
        assert!(accents[0] <= rows[0].0 + 2., "{accents:?} {rows:?}");
        // Inactive tabs are transparent: no filled tab backgrounds.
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
        // One continuous rule spans the whole bar under the tabs.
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
            tab_sizing,
            ..Default::default()
        };
        let tabs = [Tab {
            index: 1,
            path: Some(Path::new("chapter.tex")),
            dirty: true,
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
                    action = strip(ui, "viewer_tabs", &tabs, 0, &config, &Strings::default());
                },
            );
            let marker = output.shapes.iter().find_map(|shape| match &shape.shape {
                egui::Shape::Rect(rect) if rect.rect.size() == egui::vec2(11., 11.) => {
                    Some(rect.rect.center())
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
    paths: Vec<PathBuf>,
    pub selected: Option<PathBuf>,
}

impl Viewer {
    pub fn open(&mut self, path: PathBuf, tabs: bool, compiled: Option<&Path>) {
        if !tabs {
            self.paths.clear();
        }
        if compiled == Some(&path) {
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
        if let Some(path) = compiled {
            tabs.push(Tab {
                index: 0,
                path: Some(path),
                dirty: false,
                closable: false,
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
                closable: true,
            });
        }
        if !tabs.is_empty() {
            match strip(ui, "viewer_tabs", &tabs, active, config, s) {
                Some(Action::Select(0)) => self.selected = None,
                Some(Action::Select(i)) => self.selected = Some(self.paths[i - 1].clone()),
                Some(Action::Close(i)) => {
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
