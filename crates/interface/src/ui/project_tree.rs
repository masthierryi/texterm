use crate::i18n::tr;
use crate::{
    i18n::Strings,
    project::{Operation, Project},
};
use egui::Ui;
use std::path::{Path, PathBuf};
pub enum Request {
    Initialize,
    Main(Option<PathBuf>),
    Open(PathBuf),
    CopyInto(PathBuf, PathBuf),
    Overwrite(Operation, PathBuf, String),
    Edit(Operation, PathBuf, String, Option<PathBuf>),
    Reveal(PathBuf),
    Folder,
}
#[derive(Default)]
pub struct Tree {
    show_hidden: bool,
    hosting: bool,
    offline: bool,
    expanded: std::collections::HashSet<PathBuf>,
    selected: Option<PathBuf>,
    focus: bool,
    clipboard: Option<PathBuf>,
    pub overwrite: Option<(Operation, PathBuf, crate::editor::clipboard_image::Conflict)>,
    pub edit: Option<(Operation, PathBuf, String)>,
}
fn tree_visible(relative: &Path, dir: bool, show_hidden: bool, hide_build: bool) -> bool {
    !(hide_build && !dir && crate::project::build_file(relative))
        && relative.iter().all(|name| {
            name != ".git" && (show_hidden || !name.as_encoded_bytes().starts_with(b"."))
        })
}

// Project entries and cached deletions are both in component order. Missing
// files are display-only, never targets for editor or filesystem actions.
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

    fn transfer(&mut self, key: egui::Key, path: &Path, dir: bool, root: bool) -> Option<Request> {
        if self.hosting {
            return None;
        }
        let (source, destination) = match key {
            egui::Key::C if !root => {
                self.clipboard = Some(path.to_owned());
                return None;
            }
            egui::Key::D if !root => (path.to_owned(), path.parent()?),
            egui::Key::V => {
                let source = self.clipboard.clone()?;
                let destination = if dir && source != path {
                    path
                } else {
                    path.parent()?
                };
                (source, destination)
            }
            _ => return None,
        };
        self.expanded.insert(destination.to_owned());
        Some(Request::CopyInto(source, destination.to_owned()))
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
            ],
        );
        for (op, label) in [
            (Operation::File, &s.new_file),
            (Operation::Folder, &s.new_folder),
            (Operation::Rename, &s.rename),
            (Operation::Delete, &s.delete),
        ] {
            let create = matches!(op, Operation::File | Operation::Folder);
            if !create && root {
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
            if root && key != egui::Key::V {
                continue;
            }
            ui.add_enabled_ui(
                !self.hosting && (key != egui::Key::V || self.clipboard.is_some()),
                |ui| {
                    if super::widgets::item(ui, label).clicked() {
                        *request = self.transfer(key, path, dir, root);
                        ui.memory_mut(|m| m.request_focus(Self::focus_id()));
                        ui.close();
                    }
                },
            );
        }
        if !dir && crate::project::tex(path) {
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
            && let Some(src) = r.dnd_release_payload::<PathBuf>()
            && src.parent() != Some(dir)
            && !dir.starts_with(src.as_path())
        {
            self.expanded.insert(dir.into());
            *req = Some(Request::Edit(
                Operation::Rename,
                (*src).clone(),
                src.file_name().unwrap().to_string_lossy().into_owned(),
                Some(dir.into()),
            ));
        }
    }
    fn filters(&mut self, button: &egui::Response, c: &mut crate::config::Config) {
        super::widgets::dropdown(button).show(|ui| {
            super::widgets::dropdown_spacing(ui);
            super::widgets::toggle(ui, "Show hidden files", &mut self.show_hidden);
            super::widgets::toggle(ui, "Hide build/temp", &mut c.hide_build_files);
        });
    }

    fn reveal_target(&self, p: &Project, root: &Path) -> PathBuf {
        let selected = self.selected.as_ref().filter(|f| p.entries.contains(f));
        selected.map_or(root, |path| path).to_owned()
    }

    /// The name of the project with the buttons beside it.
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
        let (title, _) = pane_title(ui, &look, &name, |ui| {
            if title_button(ui, &look, "hide", &s.close).clicked() {
                c.show_project_tree = false;
            }
            let filter = title_button(ui, &look, "filter", tr("Project tree filters"));
            self.filters(&filter, c);
            if title_button(ui, &look, "reveal", &s.reveal_file).clicked() {
                *request = Some(Request::Reveal(self.reveal_target(p, root)));
            }
            for (op, icon, label) in [
                (Operation::Folder, "new_folder", &s.new_folder),
                (Operation::File, "new_file", &s.new_file),
            ] {
                let is_enabled = !(self.offline || self.hosting && op == Operation::Folder);
                let button =
                    ui.add_enabled_ui(is_enabled, |ui| title_button(ui, &look, icon, label));
                if button.inner.clicked() {
                    self.begin(op, root, String::new());
                }
            }
        });
        title.on_hover_text(root.display().to_string())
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
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 3.;
                    let button_width = c.ui_font_size * 2.9;
                    for (op, label) in [
                        (Operation::File, &s.new_file),
                        (Operation::Folder, &s.new_folder),
                    ] {
                        let enabled = !(self.offline || self.hosting && op == Operation::Folder);
                        ui.add_enabled_ui(enabled, |ui| {
                            let (rect, r) = super::widgets::tool(ui, c, button_width);
                            if c.toolbar_style == "ascii" {
                                ui.painter().text(
                                    rect.center(),
                                    egui::Align2::CENTER_CENTER,
                                    if op == Operation::File {
                                        &s.file_symbol
                                    } else {
                                        &s.folder_symbol
                                    },
                                    egui::FontId::monospace(c.ui_font_size),
                                    colors.accent,
                                );
                            } else {
                                let pos = |x: f32, y: f32| {
                                    rect.center()
                                        + egui::vec2(x - 12., y - 12.) * (rect.height() / 26.)
                                };
                                let color = colors.accent;
                                let stroke = egui::Stroke::new(1.3, color);
                                let filled = c.toolbar_style == "filled";
                                let outline = if op == Operation::File {
                                    vec![
                                        pos(4., 20.),
                                        pos(4., 3.),
                                        pos(12., 3.),
                                        pos(17., 8.),
                                        pos(17., 20.),
                                    ]
                                } else {
                                    vec![
                                        pos(2., 19.),
                                        pos(2., 5.),
                                        pos(9., 5.),
                                        pos(11., 8.),
                                        pos(21., 8.),
                                        pos(21., 19.),
                                    ]
                                };
                                super::widgets::glyph(ui, outline, color, filled);
                                if filled {
                                    ui.painter().circle_filled(
                                        pos(17., 17.),
                                        rect.height() / 4.,
                                        colors.bg,
                                    );
                                }
                                ui.painter()
                                    .line_segment([pos(13., 17.), pos(21., 17.)], stroke);
                                ui.painter()
                                    .line_segment([pos(17., 13.), pos(17., 21.)], stroke);
                            }
                            if r.on_hover_text(label).clicked() {
                                self.begin(op, root, String::new());
                            }
                        });
                    }
                    let (icon, reveal) = super::widgets::tool(ui, c, button_width);
                    if c.toolbar_style == "ascii" {
                        ui.painter().text(
                            icon.center(),
                            egui::Align2::CENTER_CENTER,
                            &s.reveal_symbol,
                            egui::FontId::monospace(c.ui_font_size),
                            colors.accent,
                        );
                    } else {
                        let p = |x, y| icon.center() + egui::vec2(x, y) * (icon.height() / 24.);
                        let stroke = egui::Stroke::new(1.3, colors.accent);
                        // Leave the upper right corner open for the outgoing arrow.
                        let frame =
                            vec![p(-1., -6.), p(-7., -6.), p(-7., 7.), p(6., 7.), p(6., 1.)];
                        if c.toolbar_style == "filled" {
                            ui.painter().add(egui::Shape::convex_polygon(
                                frame,
                                colors.accent,
                                egui::Stroke::NONE,
                            ));
                            ui.painter()
                                .line_segment([p(-2., 2.), p(4., -4.)], (3.6, colors.bg));
                        } else {
                            ui.painter().add(egui::Shape::line(frame, stroke));
                        }
                        ui.painter().line_segment([p(-2., 2.), p(7., -7.)], stroke);
                        ui.painter().add(egui::Shape::line(
                            vec![p(1., -7.), p(7., -7.), p(7., -1.)],
                            stroke,
                        ));
                    }
                    if reveal.on_hover_text(&s.reveal_file).clicked() {
                        *request = Some(Request::Reveal(self.reveal_target(p, root)));
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let button = super::widgets::tool_text(ui, c, "Filter")
                            .on_hover_text(tr("Project tree filters"));
                        self.filters(&button, c);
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
    ) -> Option<Request> {
        let mut request = None;
        let Some(root) = &p.project_root else {
            if !super::styles::active(c).has_shell() {
                let button = super::widgets::tool_text(ui, c, &s.folder);
                return button.clicked().then_some(Request::Folder);
            }
            let look = c.clone();
            super::shell::pane_title(ui, &look, &s.tree, |ui| {
                if super::shell::title_button(ui, &look, "hide", &s.close).clicked() {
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
        let has_shell = super::styles::active(c).has_shell();
        let header = if has_shell {
            self.title(ui, s, p, root, c, &mut request)
        } else {
            ui.add_sized(
                [ui.available_width(), 22.],
                egui::Button::new(
                    root.file_name()
                        .unwrap_or(root.as_os_str())
                        .to_string_lossy(),
                )
                .frame(false),
            )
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
            if c.collab_enabled
                && !self.hosting
                && ui.button(tr("Initialize collaborative session")).clicked()
            {
                request = Some(Request::Initialize);
                ui.close();
            }
            self.actions(ui, s, root, true, true, false, &mut request);
        });
        if !has_shell {
            self.tool_row(ui, s, p, root, c, &mut request);
        }
        let icons = super::file_icons::resolve(c);
        egui::ScrollArea::both().show(ui, |ui| {
            let mut hidden: Option<&Path> = None;
            let deleted = repo.map_or(&[][..], |r| r.deleted.as_slice());
            for (path, missing) in tree_rows(&p.entries, deleted) {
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
                let dir = p.dirs.contains(path);
                let row_height = super::widgets::row_height(ui);
                let visible = ui.is_rect_visible(egui::Rect::from_min_size(
                    ui.cursor().min,
                    egui::vec2(ui.available_width(), row_height),
                ));
                if !tree_visible(relative, dir, self.show_hidden, c.hide_build_files) {
                    continue;
                }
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
                let name = path.strip_prefix(parent).unwrap().to_string_lossy();
                let status = repo.and_then(|r| r.badges.get(path)).copied();
                let extra = if status.is_some() {
                    c.ui_font_size * 3.
                } else {
                    0.
                };
                let kind = super::file_icons::kind(path, dir, expanded, build);
                let indent = depth as f32 * 13. + if has_shell { 6. } else { 0. };
                let font = egui::TextStyle::Body.resolve(ui.style());
                let text = ui
                    .painter()
                    .layout_no_wrap(name.into_owned(), font.clone(), colors.fg);
                let icon_width = super::file_icons::width(ui.painter(), icons, s, &font);
                let (rect, r) = ui.allocate_exact_size(
                    egui::vec2(
                        ui.available_width()
                            .max(indent + 40. + icon_width + text.size().x + extra),
                        row_height.max(text.size().y),
                    ),
                    egui::Sense::click_and_drag(),
                );
                // Highlight, indent guides and folder chevron belong to the style.
                let icon_x = super::styles::active(c).paint_tree_row(
                    ui.painter(),
                    rect,
                    colors,
                    depth,
                    dir.then_some(expanded),
                    r.contains_pointer() || self.selected.as_ref() == Some(path),
                );
                let pos = rect.left_center() + egui::vec2(icon_x, 0.);
                let left = pos - egui::vec2(8., 0.);
                super::file_icons::paint(ui.painter(), left, icons, kind, colors, s, &font);
                if p.manual_main_tex.as_ref() == Some(path) {
                    let pin = pos + egui::vec2(6., -6.);
                    ui.painter().circle_filled(pin, 3., colors.accent);
                    ui.painter()
                        .line_segment([pin, pin + egui::vec2(0., 7.)], (1.5, colors.accent));
                } else if p.main_tex.as_ref() == Some(path) {
                    let badge = pos + egui::vec2(6., -6.);
                    let ground = if has_shell { colors.panel } else { colors.bg };
                    ui.painter().circle_filled(badge, 4.5, ground);
                    ui.painter().text(
                        badge,
                        egui::Align2::CENTER_CENTER,
                        &s.main_badge,
                        egui::FontId::proportional(10.),
                        colors.warning,
                    );
                }
                if let Some(code) = status {
                    let color = match code {
                        'U' | 'D' => colors.error,
                        'M' => colors.warning,
                        'A' | '?' => colors.environment,
                        _ => colors.accent,
                    };
                    let tag = if super::styles::active(c).terminal_labels() {
                        if code == '•' {
                            "[*]".into()
                        } else {
                            format!("[{code}]")
                        }
                    } else {
                        code.to_string()
                    };
                    ui.painter().text(
                        left + egui::vec2(
                            icon_width + text.size().x + ui.spacing().item_spacing.x + 6.,
                            0.,
                        ),
                        egui::Align2::LEFT_CENTER,
                        tag,
                        egui::FontId::monospace(c.ui_font_size),
                        color,
                    );
                }
                ui.painter().galley(
                    left + egui::vec2(icon_width + 6., -text.size().y / 2.),
                    text,
                    colors.fg,
                );
                if missing {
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
                    self.selected = Some(path.clone());
                }
                if r.clicked() {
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
        });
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
            let modal = modal_shell(ctx, c, "delete", &s.delete, |ui| {
                modal_callout(ui, c, true, |ui| {
                    ui.label(
                        s.delete_confirm
                            .replace("{path}", &path.display().to_string()),
                    );
                });
                let action = Footer {
                    danger: &s.delete,
                    cancel: &s.cancel,
                    esc: true,
                    ..Default::default()
                }
                .modal_footer(ui, c);
                if action == Some(Choice::Danger) {
                    request = Some(Request::Edit(
                        Operation::Delete,
                        path.clone(),
                        String::new(),
                        None,
                    ));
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
                    ui.monospace(base.display().to_string());
                });
                let field = ui.add(
                    egui::TextEdit::singleline(name)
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
                    enter: true,
                    esc: true,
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
    for event in [Event::Paste(String::new()), duplicate] {
        assert!(
            matches!(frame(true,event),Some(Request::CopyInto(source,dest)) if source == dir && dest == root.path())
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
                    .show(ui, &strings, &p, &mut config, None)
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
