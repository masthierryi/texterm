//! The tree of files of the project.
//!
//! The idea: it shows the list `Project` already has and keeps only what belongs to the
//! screen (what is open, chosen or being renamed). Every change becomes a `Request`,
//! which the program fulfills, in a common project or in a session. In: `Project`. Out:
//! requests.
use crate::i18n::tr;
use crate::modules::Module;
use crate::{
    i18n::Strings,
    project::{Operation, Project},
};
use egui::Ui;
use std::path::{Path, PathBuf};
mod sort;
use sort::{Order, Sort};
pub enum Request {
    Initialize,
    Main(Option<PathBuf>),
    Open(PathBuf),
    Root(PathBuf),
    CopyInto(PathBuf, PathBuf),
    Overwrite(Operation, PathBuf, String),
    Edit(Operation, PathBuf, String, Option<PathBuf>),
    Reveal(PathBuf),
    Folder,
    /// The same thing done to several files, in order.
    Many(Vec<Request>),
}
#[derive(Default)]
pub struct Tree {
    sort: Sort,
    focused: Option<PathBuf>,
    pub show_hidden: bool,
    pub root_locked: bool,
    hosting: bool,
    offline: bool,
    pub expanded: std::collections::HashSet<PathBuf>,
    /// The last clicked file, and all the ones chosen with Ctrl or Shift.
    selected: Option<PathBuf>,
    chosen: std::collections::BTreeSet<PathBuf>,
    focus: bool,
    clipboard: Vec<PathBuf>,
    tucked: Tucked,
    pub overwrite: Option<(Operation, PathBuf, crate::editor::clipboard_image::Conflict)>,
    pub edit: Option<(Operation, PathBuf, String)>,
}
/// The Git folder and the trash: never part of the project, but they appear with the
/// hidden files. Only what is open is read, because Git keeps thousands.
#[derive(Default)]
struct Tucked {
    entries: Vec<PathBuf>,
    dirs: std::collections::HashSet<PathBuf>,
    read: Option<(std::time::Instant, usize)>,
}
impl Tucked {
    fn update(&mut self, root: &Path, expanded: &std::collections::HashSet<PathBuf>) {
        let limit = std::time::Duration::from_secs(2);
        let is_new = |(at, open): (std::time::Instant, usize)| {
            at.elapsed() < limit && open == expanded.len()
        };
        if self.read.is_some_and(is_new) {
            return;
        }
        *self = Self {
            read: Some((std::time::Instant::now(), expanded.len())),
            ..Default::default()
        };
        let folders = crate::project::IGNORED_FOLDERS.map(|name| root.join(name));
        let mut waiting: Vec<PathBuf> = folders.into_iter().rev().filter(|p| p.is_dir()).collect();
        while let Some(path) = waiting.pop() {
            if path.is_dir() && !path.is_symlink() {
                if expanded.contains(&path)
                    && let Ok(inside) = std::fs::read_dir(&path)
                {
                    let mut inside: Vec<_> = inside.flatten().map(|file| file.path()).collect();
                    inside.sort_unstable_by(|a, b| b.cmp(a));
                    waiting.extend(inside);
                }
                self.dirs.insert(path.clone());
            }
            self.entries.push(path);
        }
    }
}

fn tree_visible(relative: &Path, dir: bool, show_hidden: bool, hide_build: bool) -> bool {
    !(hide_build && !dir && crate::project::build_file(relative))
        && relative.iter().all(|name| {
            name != ".git" && (show_hidden || !name.as_encoded_bytes().starts_with(b"."))
        })
}

// The entries of the project and the kept deletions are in the same order. A missing file
// is only shown, never a target of the editor nor of the disk.
fn tree_rows<'a>(
    entries: &'a [PathBuf],
    deleted: &'a [PathBuf],
) -> impl Iterator<Item = (&'a PathBuf, bool)> {
    let mut live = entries.iter().peekable();
    let mut gone = deleted.iter().peekable();
    std::iter::from_fn(move || {
        match (live.peek(), gone.peek()) {
            (Some(a), Some(b)) if a == b => {
                gone.next();
            }
            (a, Some(b)) if a.is_none_or(|a| a > b) => return gone.next().map(|p| (p, true)),
            _ => {}
        }
        live.next().map(|p| (p, false))
    })
}
impl Tree {
    pub fn collaboration(&mut self, hosting: bool, online: bool) {
        self.hosting = hosting;
        self.offline = hosting && !online;
        if self.offline {
            self.edit = None;
            self.overwrite = None;
        }
    }

    pub fn focus_id() -> egui::Id {
        egui::Id::new("project_tree_focus")
    }

    /// What an action on `path` applies to: all the chosen ones, if it is one of them. A
    /// folder already takes what is inside.
    pub fn picked(&self, path: &Path) -> Vec<PathBuf> {
        if !self.chosen.contains(path) {
            return vec![path.to_owned()];
        }
        let is_inside = |p: &Path| p.ancestors().skip(1).any(|dir| self.chosen.contains(dir));
        let chosen = self.chosen.iter();
        chosen.filter(|p| !is_inside(p)).cloned().collect()
    }

    /// Ctrl adds or removes a file; Shift takes all since the last click. `rows` are the
    /// files on the screen, from top to bottom.
    fn choose(&mut self, path: &Path, modifiers: egui::Modifiers, rows: &[&PathBuf]) {
        if modifiers.shift
            && let Some(from) = &self.selected
            && let Some(a) = rows.iter().position(|row| *row == from)
            && let Some(b) = rows.iter().position(|row| *row == path)
        {
            let range = &rows[a.min(b)..=a.max(b)];
            self.chosen = range.iter().map(|row| (*row).clone()).collect();
            return;
        }
        if !modifiers.command {
            self.chosen.clear();
        }
        if !self.chosen.remove(path) {
            self.chosen.insert(path.to_owned());
        }
        self.selected = Some(path.to_owned());
    }

    fn transfer(&mut self, key: egui::Key, path: &Path, dir: bool, root: bool) -> Option<Request> {
        if self.hosting {
            return None;
        }
        let copies: Vec<(PathBuf, PathBuf)> = match key {
            egui::Key::C if !root => {
                self.clipboard = self.picked(path);
                return None;
            }
            egui::Key::D if !root => {
                let beside = |p: PathBuf| Some((p.clone(), p.parent()?.to_owned()));
                self.picked(path).into_iter().filter_map(beside).collect()
            }
            egui::Key::V => {
                let destination = if dir { path } else { path.parent()? };
                let sources = self.clipboard.iter().cloned();
                sources.map(|p| (p, destination.to_owned())).collect()
            }
            _ => return None,
        };
        self.expanded
            .extend(copies.iter().map(|(_, to)| to.clone()));
        let copy = |(from, to)| Request::CopyInto(from, to);
        together(copies.into_iter().map(copy).collect())
    }

    pub fn shortcut(&mut self, ctx: &egui::Context, project: &Project) -> Option<Request> {
        use egui::{Event, Key};
        if !ctx.memory(|m| m.has_focus(Self::focus_id())) {
            return None;
        }
        let root = project.project_root.as_ref()?;
        let mut request = None;
        ctx.input_mut(|input| {
            input.events.retain(|event| {
                let key = match event {
                    Event::Copy => Key::C,
                    Event::Paste(_) => Key::V,
                    Event::Key {
                        key: Key::Delete,
                        pressed: true,
                        ..
                    } => Key::Delete,
                    Event::Key {
                        key: key @ (Key::C | Key::V | Key::D),
                        pressed: true,
                        modifiers,
                        ..
                    } if (modifiers.ctrl || modifiers.mac_cmd)
                        && !modifiers.shift
                        && !modifiers.alt =>
                    {
                        *key
                    }
                    _ => return true,
                };
                let path = self
                    .selected
                    .clone()
                    .filter(|p| project.entries.contains(p))
                    .unwrap_or_else(|| root.clone());
                if key == Key::Delete {
                    if &path != root {
                        self.begin(Operation::Delete, &path, String::new());
                    }
                    return false;
                }
                request = self.transfer(
                    key,
                    &path,
                    &path == root || project.dirs.contains(&path),
                    &path == root,
                );
                false
            });
        });
        request
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "Keep the existing tree menu interface"
    )]
    fn actions(
        &mut self,
        ui: &mut Ui,
        s: &Strings,
        path: &Path,
        root: bool,
        dir: bool,
        pinned: bool,
        request: &mut Option<Request>,
    ) {
        super::widgets::popup_width(
            ui,
            &[
                &s.new_file,
                &s.new_folder,
                &s.rename,
                &s.tree_copy,
                &s.tree_paste,
                &s.duplicate,
                &s.delete,
                &s.reveal_file,
                &s.set_main,
                &s.clear_main,
                tr("Use this folder as project root"),
            ],
        );
        let is_group = !root && self.picked(path).len() > 1;
        if is_group {
            let count = self.picked(path).len().to_string();
            ui.weak(tr("{} selected").replace("{}", &count));
        }
        for (op, label) in [
            (Operation::File, &s.new_file),
            (Operation::Folder, &s.new_folder),
            (Operation::Rename, &s.rename),
            (Operation::Delete, &s.delete),
        ] {
            let create = matches!(op, Operation::File | Operation::Folder);
            if !create && root || is_group && op != Operation::Delete {
                continue;
            }
            let enabled =
                !(self.offline || self.hosting && (op == Operation::Folder || dir && !create));
            if ui
                .add_enabled_ui(enabled, |ui| super::widgets::item(ui, label))
                .inner
                .clicked()
            {
                let base = if create && !dir {
                    path.parent().unwrap()
                } else {
                    path
                };
                let name = if op == Operation::Rename {
                    path.file_name().unwrap().to_string_lossy().into_owned()
                } else {
                    String::new()
                };
                self.begin(op, base, name);
                ui.close();
            }
        }
        for (key, label) in [
            (egui::Key::C, &s.tree_copy),
            (egui::Key::V, &s.tree_paste),
            (egui::Key::D, &s.duplicate),
        ] {
            if root && key != egui::Key::V || is_group && key == egui::Key::V {
                continue;
            }
            ui.add_enabled_ui(
                !self.hosting && (key != egui::Key::V || !self.clipboard.is_empty()),
                |ui| {
                    if super::widgets::item(ui, label).clicked() {
                        *request = self.transfer(key, path, dir, root);
                        ui.memory_mut(|m| m.request_focus(Self::focus_id()));
                        ui.close();
                    }
                },
            );
        }
        if dir && !root && !is_group {
            let enabled = !self.hosting
                && !self.root_locked
                && !crate::files::writer_lock::ProjectWriter::server_active(path).unwrap_or(true);
            if ui
                .add_enabled_ui(enabled, |ui| {
                    super::widgets::item(ui, tr("Use this folder as project root"))
                })
                .inner
                .clicked()
            {
                *request = Some(Request::Root(path.into()));
                ui.close();
            }
        }
        if !is_group && !dir && crate::project::compiles(path) {
            if super::widgets::item(ui, &s.set_main).clicked() {
                *request = Some(Request::Main(Some(path.to_owned())));
                ui.close();
            }
            if pinned && super::widgets::item(ui, &s.clear_main).clicked() {
                *request = Some(Request::Main(None));
                ui.close();
            }
        }
        if super::widgets::item(ui, &s.reveal_file).clicked() {
            *request = Some(Request::Reveal(path.to_owned()));
            ui.close();
        }
    }
    fn begin(&mut self, op: Operation, path: &Path, name: String) {
        if self.offline {
            return;
        }
        if matches!(op, Operation::File | Operation::Folder) {
            self.expanded.insert(path.to_owned());
        }
        self.edit = Some((op, path.into(), name));
        self.focus = true;
    }

    fn drop_on(&mut self, r: &egui::Response, dir: &Path, req: &mut Option<Request>) {
        if !self.offline
            && let Some(dragged) = r.dnd_release_payload::<PathBuf>()
        {
            let sources = self.picked(&dragged).into_iter();
            let sources = sources.filter(|p| p.parent() != Some(dir) && !dir.starts_with(p));
            let moves: Vec<_> = sources.map(|p| move_into(p, dir)).collect();
            if !moves.is_empty() {
                self.expanded.insert(dir.into());
                *req = together(moves);
            }
        }
    }
    fn filters(&mut self, button: &egui::Response, c: &mut crate::config::Config) {
        super::widgets::dropdown(button).show(|ui| {
            super::widgets::dropdown_spacing(ui);
            self.filter_rows(ui, c);
        });
    }

    fn filter_rows(&mut self, ui: &mut Ui, c: &mut crate::config::Config) {
        let labels = [
            "Show hidden files",
            "Hide temporary files",
            "Folders first",
            "Reverse",
        ];
        let switch = super::widgets::active_style(ui).0.skin().switch_size();
        ui.set_width(super::widgets::label_width(
            ui,
            labels.into_iter(),
            switch.x + 16.,
        ));
        super::widgets::toggle(ui, labels[0], &mut self.show_hidden);
        super::widgets::toggle(ui, labels[1], &mut c.hide_build_files);
        super::widgets::toggle(ui, tr(labels[2]), &mut self.sort.folders_first);
        super::widgets::toggle(ui, tr(labels[3]), &mut self.sort.reverse);
        egui::ComboBox::from_id_salt("tree_order")
            .selected_text(tr(if self.sort.order == Order::Modified {
                "Last modified"
            } else {
                "Alphabetical"
            }))
            .show_ui(ui, |ui| {
                ui.selectable_value(
                    &mut self.sort.order,
                    Order::Alphabetical,
                    tr("Alphabetical"),
                );
                ui.selectable_value(&mut self.sort.order, Order::Modified, tr("Last modified"));
            });
    }

    /// The menu of a file in the Git folder or in the trash.
    fn tucked_actions(
        &mut self,
        ui: &mut Ui,
        s: &Strings,
        root: &Path,
        path: &Path,
        request: &mut Option<Request>,
    ) {
        super::widgets::popup_width(ui, &[tr("Put back in the project"), &s.reveal_file]);
        // The trash has a folder for each deletion.
        let from = path.strip_prefix(root).unwrap_or(path).components();
        let is_deleted = from.count() > 2 && !path.starts_with(root.join(".git"));
        if is_deleted
            && !self.hosting
            && super::widgets::item(ui, tr("Put back in the project")).clicked()
        {
            *request = Some(move_into(path.to_owned(), root));
            ui.close();
        }
        if super::widgets::item(ui, &s.reveal_file).clicked() {
            *request = Some(Request::Reveal(path.to_owned()));
            ui.close();
        }
    }

    fn reveal_target(&self, p: &Project, root: &Path) -> PathBuf {
        let selected = self.selected.as_ref().filter(|f| p.entries.contains(f));
        selected.map_or(root, |path| path).to_owned()
    }

    /// The name of the project with the buttons beside.
    fn title(
        &mut self,
        ui: &mut Ui,
        s: &Strings,
        p: &Project,
        root: &Path,
        c: &mut crate::config::Config,
        request: &mut Option<Request>,
    ) -> egui::Response {
        use super::shell::{pane_title, title_button};
        let name = root.file_name().unwrap_or(root.as_os_str());
        let name = name.to_string_lossy().into_owned();
        let look = c.clone();
        let detail = super::styles::active(c).skin().look().detail;
        let mut tools = |ui: &mut Ui, c: &mut crate::config::Config| {
            let filter = title_button(ui, &look, "filter", tr("Project tree filters"), false);
            self.filters(&filter, c);
            if title_button(ui, &look, "reveal", &s.reveal_file, false).clicked() {
                *request = Some(Request::Reveal(self.reveal_target(p, root)));
            }
            for (op, icon, label) in [
                (Operation::Folder, "new_folder", &s.new_folder),
                (Operation::File, "new_file", &s.new_file),
            ] {
                let is_enabled = !(self.offline || self.hosting && op == Operation::Folder);
                let button =
                    ui.add_enabled_ui(is_enabled, |ui| title_button(ui, &look, icon, label, false));
                if button.inner.clicked() {
                    self.begin(op, root, String::new());
                }
            }
        };
        let (title, _) = pane_title(ui, &look, &name, |ui| {
            if title_button(ui, &look, "hide", &s.close, false).clicked() {
                c.show_project_tree = false;
            }
            if !detail.are_tree_tools_below {
                tools(ui, c);
            }
        });
        if detail.are_tree_tools_below {
            ui.horizontal(|ui| {
                ui.add_space(5.);
                ui.spacing_mut().item_spacing.x = 4.;
                tools(ui, c);
            });
            ui.add_space(4.);
        }
        title.on_hover_text(crate::privacy::shown(root))
    }

    fn tool_row(
        &mut self,
        ui: &mut Ui,
        s: &Strings,
        p: &Project,
        root: &Path,
        c: &mut crate::config::Config,
        request: &mut Option<Request>,
    ) {
        let colors = crate::theme::palette(c);
        egui::Panel::bottom("tree_tools")
            .exact_size(super::styles::active(c).row_height(c))
            .resizable(false)
            .frame(egui::Frame::NONE)
            .show(ui, |ui| {
                use super::status_bar::symbol;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.;
                    for (op, name, label) in [
                        (Operation::File, "[+]", &s.new_file),
                        (Operation::Folder, "[/]", &s.new_folder),
                    ] {
                        let enabled = !(self.offline || self.hosting && op == Operation::Folder);
                        let button = ui
                            .add_enabled_ui(enabled, |ui| symbol(ui, c, name, label, colors.soft))
                            .inner;
                        if button.on_hover_text(label).clicked() {
                            self.begin(op, root, String::new());
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let name = tr("Project tree filters");
                        let button = symbol(ui, c, "[~]", name, colors.soft).on_hover_text(name);
                        self.filters(&button, c);
                        let name = &s.reveal_file;
                        let reveal = symbol(ui, c, "[>]", name, colors.soft);
                        if reveal.on_hover_text(name).clicked() {
                            *request = Some(Request::Reveal(self.reveal_target(p, root)));
                        }
                    });
                });
            });
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        s: &Strings,
        p: &Project,
        c: &mut crate::config::Config,
        repo: Option<&crate::integrations::git::Repository>,
        focused: Option<&Path>,
    ) -> Option<Request> {
        let mut request = None;
        let Some(root) = &p.project_root else {
            if super::styles::active(c).is_terminal() {
                let button = super::widgets::tool_text(ui, c, &s.folder);
                return button.clicked().then_some(Request::Folder);
            }
            let look = c.clone();
            super::shell::pane_title(ui, &look, &s.tree, |ui| {
                if super::shell::title_button(ui, &look, "hide", &s.close, false).clicked() {
                    c.show_project_tree = false;
                }
            });
            ui.vertical_centered(|ui| {
                ui.add_space(ui.available_height() * 0.3);
                ui.weak(tr("No folder is open"));
                ui.add_space(6.);
                if super::widgets::tool_text(ui, &look, &s.folder).clicked() {
                    request = Some(Request::Folder);
                }
            });
            return request;
        };
        let reveal = self.focused.as_deref() != focused;
        if reveal {
            self.focused = focused.map(Path::to_owned);
            if let Some(path) = focused {
                for parent in path.ancestors().skip(1).take_while(|p| *p != root) {
                    if parent.starts_with(root) {
                        self.expanded.insert(parent.to_owned());
                    }
                }
            }
        }
        if self.edit.as_ref().is_some_and(|(_, path, _)| {
            path != root
                && (!p.entries.contains(path)
                    || !tree_visible(
                        path.strip_prefix(root).unwrap_or(path),
                        p.dirs.contains(path),
                        self.show_hidden,
                        c.hide_build_files,
                    ))
        }) {
            self.edit = None;
        }
        let colors = crate::theme::palette(c);
        let has_icons = !super::styles::active(c).is_terminal();
        let header = if has_icons {
            self.title(ui, s, p, root, c, &mut request)
        } else {
            let name = root.file_name().unwrap_or(root.as_os_str());
            let name = format!("{}/", name.to_string_lossy());
            super::widgets::word(ui, c, &name, colors.accent)
        };
        let focus = ui.interact(
            ui.max_rect(),
            Self::focus_id(),
            egui::Sense::focusable_noninteractive(),
        );
        if header.clicked() || header.secondary_clicked() {
            self.selected = Some(root.clone());
            focus.request_focus();
        }
        self.drop_on(&header, root, &mut request);
        header.context_menu(|ui| {
            if c.has(Module::Collab)
                && !self.hosting
                && ui.button(tr("Initialize collaborative session")).clicked()
            {
                request = Some(Request::Initialize);
                ui.close();
            }
            self.actions(ui, s, root, true, true, false, &mut request);
        });
        if !has_icons {
            self.tool_row(ui, s, p, root, c, &mut request);
        }
        let icons = super::file_icons::resolve(c);
        let style = super::styles::active(c);
        let detail = style.skin().look().detail;
        let tucked = if self.show_hidden {
            self.tucked.update(root, &self.expanded);
            std::mem::take(&mut self.tucked)
        } else {
            Tucked::default()
        };
        // The bars stay at the edges of the panel, and not below the last file.
        let scroll = egui::ScrollArea::both().auto_shrink(false);
        let view = ui.available_rect_before_wrap();
        if detail.tree_veil > 0. {
            // The names are read over the colour of the theme, not over a drawing.
            let glass = colors.bg.gamma_multiply(detail.tree_veil);
            ui.painter().rect_filled(view.shrink(3.), 0., glass);
        }
        scroll.show(ui, |ui| {
            if detail.is_tree_tight {
                ui.spacing_mut().item_spacing.y = 0.;
            }
            let mut hidden: Option<&Path> = None;
            let mut rows: Vec<&PathBuf> = Vec::new();
            let mut picked: Option<&Path> = None;
            let deleted = repo.map_or(&[][..], |r| r.deleted.as_slice());
            let first = tucked.entries.iter().map(|path| (path, false));
            let mut ordered: Vec<_> = tree_rows(&p.entries, deleted).collect();
            self.sort.order(&mut ordered, &p.dirs);
            for (path, missing) in first.chain(ordered) {
                let Ok(relative) = path.strip_prefix(root) else {
                    continue;
                };
                if relative.as_os_str().is_empty() {
                    continue;
                }
                if hidden.is_some_and(|d| path.starts_with(d)) {
                    continue;
                }
                hidden = None;
                let is_tucked = crate::project::IGNORED_FOLDERS
                    .iter()
                    .any(|name| relative.starts_with(name));
                let dir = p.dirs.contains(path) || tucked.dirs.contains(path);
                let row_height = super::widgets::row_height(ui);
                let visible = ui.is_rect_visible(egui::Rect::from_min_size(
                    ui.cursor().min,
                    egui::vec2(ui.available_width(), row_height),
                ));
                if !is_tucked && !tree_visible(relative, dir, self.show_hidden, c.hide_build_files)
                {
                    continue;
                }
                rows.push(path);
                let build = !dir && visible && crate::project::build_file(path);
                let expanded = self.expanded.contains(path);
                if dir && !expanded {
                    hidden = Some(path);
                }
                if !visible && self.edit.as_ref().is_none_or(|(_, p, _)| p != path) {
                    ui.allocate_space(egui::vec2(1., row_height));
                    continue;
                }
                let parent = if missing {
                    path.ancestors()
                        .skip(1)
                        .find(|d| *d == root || p.dirs.contains(*d))
                        .unwrap_or(root)
                } else {
                    path.parent().unwrap_or(root)
                };
                let depth = parent.strip_prefix(root).unwrap().components().count();
                let mut name = path.strip_prefix(parent).unwrap().to_string_lossy();
                // In the terminal the arrow and the slash already say that it is a folder, and
                // in some styles the arrow is enough.
                let is_word = matches!(icons, super::styles::IconStyle::Ascii);
                let is_bare = dir && (is_word || detail.are_folders_bare);
                if dir && is_word {
                    name += "/";
                }
                let status = repo.and_then(|r| r.badges.get(path)).copied();
                let extra = if status.is_some() {
                    c.ui_font_size * 3.
                } else {
                    0.
                };
                let kind = super::file_icons::kind(path, dir, expanded, build);
                let indent = depth as f32 * 13. + if has_icons { 6. } else { 0. };
                let font = egui::TextStyle::Body.resolve(ui.style());
                let text = ui
                    .painter()
                    .layout_no_wrap(name.into_owned(), font.clone(), colors.fg);
                let icon_width = if is_bare {
                    -6.
                } else {
                    super::file_icons::width(ui.painter(), icons, s, &font)
                };
                let (rect, r) = ui.allocate_exact_size(
                    egui::vec2(
                        ui.available_width()
                            .max(indent + 40. + icon_width + text.size().x + extra),
                        row_height.max(text.size().y),
                    ),
                    egui::Sense::click_and_drag(),
                );
                // The highlight, the indentation guides and the arrow of the folder
                // belong to the style.
                let icon_x = super::styles::active(c).paint_tree_row(
                    ui.painter(),
                    rect,
                    colors,
                    depth,
                    dir.then_some(expanded),
                    r.contains_pointer()
                        || focused == Some(path.as_path())
                        || self.chosen.len() > 1
                            && self.chosen.contains(path)
                            && ui.memory(|m| m.has_focus(Self::focus_id())),
                );
                if reveal && focused == Some(path.as_path()) {
                    r.scroll_to_me(None);
                }
                let pos = rect.left_center() + egui::vec2(icon_x, 0.);
                let left = pos - egui::vec2(8., 0.);
                if !is_bare {
                    super::file_icons::paint(ui.painter(), left, icons, kind, colors, s, &font);
                }
                // An image carries the mark in the corner; a word, before it.
                let corner = egui::vec2(if is_word { -14. } else { 6. }, -6.);
                if p.manual_main_tex.as_ref() == Some(path) {
                    let pin = pos + corner;
                    ui.painter().circle_filled(pin, 3., colors.accent);
                    ui.painter()
                        .line_segment([pin, pin + egui::vec2(0., 7.)], (1.5, colors.accent));
                } else if p.main_tex.as_ref() == Some(path) {
                    let badge = pos + corner;
                    let ground = if has_icons { colors.panel } else { colors.bg };
                    ui.painter().circle_filled(badge, 4.5, ground);
                    ui.painter().text(
                        badge,
                        egui::Align2::CENTER_CENTER,
                        &s.main_badge,
                        super::fonts::medium(ui.ctx(), 10.),
                        colors.warning,
                    );
                }
                ui.painter().galley(
                    left + egui::vec2(icon_width + 6., -text.size().y / 2.),
                    text,
                    if is_tucked { colors.soft } else { colors.fg },
                );
                if let Some(code) = status {
                    let color = match code {
                        'U' | 'D' => colors.error,
                        'M' => colors.warning,
                        'A' | '?' => colors.environment,
                        _ => colors.accent,
                    };
                    let tag = if super::styles::active(c).is_terminal() {
                        if code == '•' {
                            "[*]".into()
                        } else {
                            format!("[{code}]")
                        }
                    } else {
                        code.to_string()
                    };
                    // At the right edge of the panel, over the names that reach there.
                    let font = match detail.is_tree_mark_plain {
                        true => super::fonts::medium(ui.ctx(), c.ui_font_size),
                        false => egui::FontId::monospace(c.ui_font_size),
                    };
                    let tag = ui.painter().layout_no_wrap(tag, font, color);
                    let right = rect.right().min(view.right()) - 8.;
                    let corner = egui::pos2(right - tag.size().x, pos.y - tag.size().y / 2.);
                    let ground = if has_icons { colors.panel } else { colors.bg };
                    let place =
                        egui::Rect::from_min_size(corner, tag.size()).expand2([4., 0.].into());
                    ui.painter().rect_filled(place, 2., ground);
                    ui.painter().galley(corner, tag, color);
                }
                if missing {
                    continue;
                }
                if is_tucked {
                    if r.clicked() || r.secondary_clicked() {
                        focus.request_focus();
                        self.choose(path, Default::default(), &[]);
                    }
                    if r.clicked() && !dir {
                        request = Some(Request::Open(path.clone()));
                    } else if r.clicked() && !self.expanded.remove(path) {
                        self.expanded.insert(path.clone());
                    }
                    r.context_menu(|ui| self.tucked_actions(ui, s, root, path, &mut request));
                    continue;
                }
                if !(self.offline || self.hosting && dir) {
                    r.dnd_set_drag_payload(path.clone());
                }
                if dir {
                    self.drop_on(&r, path, &mut request);
                }
                if r.clicked() || r.secondary_clicked() {
                    if self
                        .edit
                        .as_ref()
                        .is_some_and(|(op, _, _)| *op != Operation::Delete)
                    {
                        self.edit = None;
                    }
                    focus.request_focus();
                    // The menu of one of the chosen files is about all of them.
                    if r.clicked() || !self.chosen.contains(path) {
                        picked = Some(path);
                    }
                }
                let modifiers = ui.input(|i| i.modifiers);
                if r.clicked() && !modifiers.shift && !modifiers.command {
                    if dir {
                        if !self.expanded.remove(path) {
                            self.expanded.insert(path.clone());
                        }
                    } else {
                        request = Some(Request::Open(path.clone()));
                    }
                }
                r.context_menu(|ui| {
                    self.actions(
                        ui,
                        s,
                        path,
                        false,
                        dir,
                        p.manual_main_tex.is_some(),
                        &mut request,
                    )
                });
            }
            if let Some(path) = picked {
                let is_menu = ui.input(|i| i.pointer.secondary_released());
                let modifiers = if is_menu {
                    Default::default()
                } else {
                    ui.input(|i| i.modifiers)
                };
                self.choose(path, modifiers, &rows);
            }
            // Below the last file: the project itself.
            let rest = ui.available_rect_before_wrap();
            if !rest.is_positive() {
                return;
            }
            let rest = ui.interact(rest, ui.id().with("rest"), egui::Sense::click());
            if rest.clicked() || rest.secondary_clicked() {
                self.chosen.clear();
                self.selected = Some(root.clone());
                focus.request_focus();
            }
            self.drop_on(&rest, root, &mut request);
            rest.context_menu(|ui| {
                self.actions(ui, s, root, true, true, false, &mut request);
                ui.separator();
                self.filter_rows(ui, c);
            });
        });
        self.tucked = tucked;
        request
    }
    pub fn modal(
        &mut self,
        ctx: &egui::Context,
        s: &Strings,
        c: &crate::config::Config,
    ) -> Option<Request> {
        let mut request = None;
        if let Some((_, _, conflict)) = &mut self.overwrite {
            use crate::editor::clipboard_image::Decision;
            let decision = super::image_conflict::show(ctx, conflict, s, &s.path_exists, c)?;
            let (op, base, conflict) = self.overwrite.take()?;
            return match decision {
                Decision::Overwrite => Some(Request::Overwrite(op, base, conflict.relative)),
                Decision::Rename(name) => Some(Request::Edit(op, base, name, None)),
                Decision::Cancel => None,
            };
        }
        if let Some((Operation::Delete, path, _)) = &self.edit {
            use super::dialogs::*;
            let picked = self.picked(path);
            let modal = modal_shell(ctx, c, "delete", &s.delete, |ui| {
                modal_callout(ui, c, true, |ui| {
                    if picked.len() == 1 {
                        let path = crate::privacy::shown(path);
                        ui.label(s.delete_confirm.replace("{path}", &path));
                    } else {
                        let count = tr("{} items").replace("{}", &picked.len().to_string());
                        ui.label(s.delete_confirm.replace("{path}", &count));
                        dot_list(ui, picked.iter().map(|p| file_name(p)));
                    }
                    let is_locked =
                        |p: &PathBuf| p.metadata().is_ok_and(|file| file.permissions().readonly());
                    if picked.iter().any(is_locked) {
                        ui.label(tr("Something here is marked read-only."));
                    }
                });
                let action = Footer {
                    danger: &s.delete,
                    cancel: &s.cancel,
                    ..Default::default()
                }
                .modal_footer(ui, c);
                if action == Some(Choice::Danger) {
                    let delete = |p: &PathBuf| {
                        Request::Edit(Operation::Delete, p.clone(), String::new(), None)
                    };
                    request = together(picked.iter().map(delete).collect());
                }
                action.is_some()
            });
            if modal.inner || modal.should_close() || request.is_some() {
                self.edit = None;
            }
        } else if let Some((op, base, name)) = &mut self.edit {
            use super::dialogs::*;
            let title = match op {
                Operation::Folder => &s.new_folder,
                Operation::Rename => &s.rename,
                _ => &s.new_file,
            };
            let modal = modal_shell(ctx, c, "tree-name", title, |ui| {
                modal_callout(ui, c, false, |ui| {
                    ui.monospace(crate::privacy::shown(&*base));
                });
                let field = ui.add(
                    super::widgets::field(ui, name)
                        .id_salt("tree_name")
                        .desired_width(f32::INFINITY),
                );
                let enter = !self.focus
                    && (field.has_focus() || field.lost_focus())
                    && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if std::mem::take(&mut self.focus) {
                    field.request_focus();
                }
                let action = Footer {
                    primary: title,
                    cancel: &s.cancel,
                    blocked: name.trim().is_empty(),
                    ..Default::default()
                }
                .modal_footer(ui, c);
                if (enter || action == Some(Choice::Primary)) && !name.trim().is_empty() {
                    request = Some(Request::Edit(*op, base.clone(), name.clone(), None));
                }
                action.is_some()
            });
            if modal.inner
                || modal.should_close()
                || request.is_some()
                || ctx.input(|i| i.key_pressed(egui::Key::Escape))
            {
                self.edit = None;
            }
        }
        request
    }
}

fn file_name(path: &Path) -> String {
    let name = path.file_name().unwrap_or(path.as_os_str());
    name.to_string_lossy().into_owned()
}

fn move_into(path: PathBuf, dir: &Path) -> Request {
    let name = file_name(&path);
    Request::Edit(Operation::Rename, path, name, Some(dir.to_owned()))
}

fn together(mut requests: Vec<Request>) -> Option<Request> {
    match requests.len() {
        0 | 1 => requests.pop(),
        _ => Some(Request::Many(requests)),
    }
}

#[test]
fn several_files_are_chosen_and_changed_together() {
    use egui::Modifiers;
    let root = tempfile::tempdir().unwrap();
    let paths = ["a", "a/ç ã é 🙂.tex", "b.tex", "c.tex", "d.tex"].map(|p| root.path().join(p));
    let rows: Vec<&PathBuf> = paths.iter().collect();
    let mut tree = Tree::default();
    tree.choose(&paths[2], Modifiers::NONE, &rows);
    tree.choose(&paths[4], Modifiers::COMMAND, &rows);
    assert_eq!(tree.picked(&paths[2]), [paths[2].clone(), paths[4].clone()]);
    // Outside the choice, only the file itself.
    assert_eq!(tree.picked(&paths[3]), [paths[3].clone()]);
    tree.choose(&paths[4], Modifiers::COMMAND, &rows);
    assert_eq!(tree.picked(&paths[2]), [paths[2].clone()]);
    tree.choose(&paths[2], Modifiers::NONE, &rows);
    tree.choose(&paths[0], Modifiers::SHIFT, &rows);
    // The folder takes its file along.
    assert_eq!(tree.picked(&paths[0]), [paths[0].clone(), paths[2].clone()]);
    tree.transfer(egui::Key::C, &paths[0], true, false);
    let Some(Request::Many(copies)) = tree.transfer(egui::Key::V, root.path(), true, true) else {
        panic!("two copies");
    };
    assert_eq!(copies.len(), 2);
}

#[test]
fn git_and_the_trash_are_read_only_when_open() {
    let root = tempfile::tempdir().unwrap();
    let trash = root.path().join(".texterm-trash");
    let deleted = trash.join("deleted-1");
    std::fs::create_dir_all(&deleted).unwrap();
    std::fs::create_dir(root.path().join(".git")).unwrap();
    std::fs::write(deleted.join("ç ã é 🙂.tex"), "x").unwrap();
    let mut tucked = Tucked::default();
    let mut expanded = std::collections::HashSet::new();
    tucked.update(root.path(), &expanded);
    assert_eq!(tucked.entries, [root.path().join(".git"), trash.clone()]);
    expanded.extend([trash, deleted.clone()]);
    tucked.update(root.path(), &expanded);
    assert_eq!(tucked.entries.last(), Some(&deleted.join("ç ã é 🙂.tex")));
    assert_eq!(tucked.dirs.len(), 3);
}

#[test]
fn layout_regression_filter_width() {
    let ctx = egui::Context::default();
    let mut c = crate::config::Config::default();
    super::styles::apply(&ctx, &c, egui::FontFamily::Proportional);
    ctx.run_ui(Default::default(), |ui| {
        ui.set_max_width(500.);
        Tree::default().filter_rows(ui, &mut c);
        assert!(ui.min_size().x < 260.);
    })
    .textures_delta
    .clear();
}

#[test]
fn independent_project_filters() {
    for hidden in [false, true] {
        for build in [false, true] {
            let visible = |path: &str| tree_visible(Path::new(path), false, hidden, build);
            assert_eq!(visible(".gitignore"), hidden);
            assert_eq!(visible(".private/ç ã é 😀.tex"), hidden);
            assert_eq!(visible("main.aux"), !build);
            assert_eq!(visible(".private/main.aux"), hidden && !build);
            assert!(!visible(".git/config"));
            assert!(visible("main.tex"));
        }
    }
    let live = ["b", "c"].map(PathBuf::from);
    let gone = ["a", "b", "d"].map(PathBuf::from);
    assert_eq!(
        tree_rows(&live, &gone).collect::<Vec<_>>(),
        [
            (&gone[0], true),
            (&live[0], false),
            (&live[1], false),
            (&gone[2], true)
        ]
    );
}
#[test]
fn tree_clipboard_requires_focus() {
    use egui::{Event, Key, Modifiers};
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("chapters");
    std::fs::create_dir(&dir).unwrap();
    let project = Project::open(root.path().into()).unwrap();
    let mut tree = Tree {
        selected: Some(dir.clone()),
        ..Default::default()
    };
    let ctx = egui::Context::default();
    let duplicate = Event::Key {
        key: Key::D,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::CTRL,
    };
    let mut frame = |focused, event| {
        let mut result = None;
        ctx.run_ui(
            egui::RawInput {
                events: vec![event],
                ..Default::default()
            },
            |ui| {
                if focused {
                    ui.memory_mut(|m| m.request_focus(Tree::focus_id()));
                }
                result = tree.shortcut(ui.ctx(), &project);
            },
        )
        .textures_delta
        .clear();
        result
    };
    assert!(frame(false, duplicate.clone()).is_none());
    assert!(frame(true, Event::Copy).is_none());
    for (event, target) in [
        (Event::Paste(String::new()), dir.as_path()),
        (duplicate, root.path()),
    ] {
        assert!(
            matches!(frame(true,event),Some(Request::CopyInto(source,dest)) if source == dir && dest == target)
        );
    }
}

#[test]
fn creation_and_rename_keyboard() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("old.tex");
    std::fs::write(&path, "").unwrap();
    let p = Project::open(root.path().into()).unwrap();
    let mut tree = Tree::default();
    let ctx = egui::Context::default();
    let mut config = crate::config::Config::default();
    let strings = Strings::default();
    let mut frame = |tree: &mut Tree, events| {
        let mut request = None;
        ctx.run_ui(
            egui::RawInput {
                events,
                ..Default::default()
            },
            |ui| {
                request = tree
                    .show(ui, &strings, &p, &mut config, None, None)
                    .or_else(|| tree.modal(ui.ctx(), &strings, &config));
            },
        )
        .textures_delta
        .clear();
        request
    };
    let key = |key| egui::Event::Key {
        key,
        pressed: true,
        physical_key: None,
        repeat: false,
        modifiers: Default::default(),
    };
    tree.begin(Operation::File, root.path(), String::new());
    frame(&mut tree, vec![]);
    frame(&mut tree, vec![egui::Event::Text("new.tex".into())]);
    assert!(
        matches!(frame(&mut tree,vec![key(egui::Key::Enter)]),Some(Request::Edit(Operation::File,_,name,None)) if name=="new.tex")
    );
    tree.selected = Some(path);
    tree.begin(
        Operation::Rename,
        tree.selected.clone().unwrap().as_path(),
        "old.tex".into(),
    );
    frame(&mut tree, vec![]);
    frame(&mut tree, vec![key(egui::Key::Escape)]);
    assert!(tree.edit.is_none());
}

#[test]
fn offline_tree_drops_pending_edits_and_disables_transfers() {
    let mut tree = Tree::default();
    let path = Path::new("ç ã é 😀.tex");
    tree.begin(Operation::Rename, path, "other.tex".into());
    tree.collaboration(true, false);
    assert!(tree.edit.is_none());
    for op in [
        Operation::File,
        Operation::Folder,
        Operation::Rename,
        Operation::Delete,
    ] {
        tree.begin(op, path, String::new());
        assert!(tree.edit.is_none());
    }
    assert!(tree.transfer(egui::Key::D, path, false, false).is_none());
    tree.collaboration(true, true);
    assert!(tree.edit.is_none());
    tree.begin(Operation::Rename, path, String::new());
    assert!(tree.edit.is_some());
}

#[test]
fn folder_menu_respects_project_protection_in_all_styles() {
    use egui::{Context, Event, PointerButton, RawInput, Shape};
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path();
    for style in [
        "modern_gui",
        "tui",
        "blocks",
        "code",
        "orchard",
        "studio",
        "doll",
    ] {
        let ctx = Context::default();
        let config = crate::config::Config {
            ui_style: style.into(),
            ..Default::default()
        };
        super::widgets::sync_style(&ctx, &config);
        let s = Strings::default();
        let mut tree = Tree::default();
        let mut run = |events, hosting, locked| {
            tree.collaboration(hosting, true);
            tree.root_locked = locked;
            let mut result = None;
            let mut out = ctx.run_ui(
                RawInput {
                    events,
                    ..Default::default()
                },
                |ui| {
                    tree.actions(ui, &s, path, false, true, false, &mut result);
                },
            );
            out.textures_delta.clear();
            let place = out.shapes.iter().find_map(|shape| match &shape.shape {
                Shape::Text(t) if t.galley.text().contains("Use this folder as project root") => {
                    Some(t.visual_bounding_rect().center())
                }
                _ => None,
            });
            (result, place)
        };
        let pos = run(vec![], false, false)
            .1
            .unwrap_or_else(|| panic!("{style}"));
        let button = |pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        for (hosting, locked) in [(true, false), (false, true), (false, false)] {
            run(vec![], hosting, locked);
            let event = run(
                vec![Event::PointerMoved(pos), button(true), button(false)],
                hosting,
                locked,
            )
            .0;
            assert_eq!(
                matches!(event,Some(Request::Root(p)) if p==path),
                !(hosting || locked),
                "{style}"
            );
        }
    }
}
