use crate::{config::TabSizing, i18n::Strings};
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
    sizing: TabSizing,
    s: &Strings,
) -> Option<Action> {
    let mut action = None;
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
    let width = (ui.available_width() / tabs.len().max(1) as f32 - 12.).clamp(105., 180.);
    egui::ScrollArea::horizontal().id_salt(id).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.;
            for tab in tabs {
                let mut name = tab
                    .path
                    .and_then(Path::file_name)
                    .map_or_else(|| s.untitled.clone(), |n| n.to_string_lossy().into_owned());
                if tab.dirty {
                    name.push(' ');
                    name.push_str(&s.dirty_marker);
                }
                let response = match sizing {
                    TabSizing::FitText => ui.selectable_label(active == tab.index, name),
                    TabSizing::EqualWidth => {
                        let w = if tab.closable { width - 24. } else { width };
                        ui.add_sized(
                            [w, ui.spacing().interact_size.y],
                            egui::Button::selectable(active == tab.index, name).truncate(),
                        )
                    }
                };
                if active == tab.index && reveal {
                    response.scroll_to_me(None);
                }
                if response.clicked() {
                    action = Some(Action::Select(tab.index));
                }
                let middle = id != "viewer_tabs" && response.middle_clicked();
                if let Some(path) = tab.path {
                    response.on_hover_text(path.display().to_string());
                }
                if tab.closable
                    && (ui
                        .add_sized(
                            [21., ui.spacing().interact_size.y],
                            egui::Button::new(&s.close_symbol).small(),
                        )
                        .on_hover_text(&s.close)
                        .clicked()
                        || middle)
                {
                    action = Some(Action::Close(tab.index));
                }
                ui.separator();
            }
        });
    });
    ui.spacing_mut().scroll = previous_scroll;
    action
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
        sizing: TabSizing,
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
            match strip(ui, "viewer_tabs", &tabs, active, sizing, s) {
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
