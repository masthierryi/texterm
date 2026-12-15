use crate::{
    i18n::Strings,
    project::{Operation, Project},
};
use egui::Ui;
use std::path::{Path, PathBuf};
pub enum Request {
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
    expanded: std::collections::HashSet<PathBuf>,
    selected: Option<PathBuf>,
    focus: bool,
    clipboard: Option<PathBuf>,
    pub overwrite: Option<(Operation, PathBuf, crate::editor::clipboard_image::Conflict)>,
    pub query: Option<String>,
    pub edit: Option<(Operation, PathBuf, String)>,
}
impl Tree {
    pub fn focus_id() -> egui::Id {
        egui::Id::new("project_tree_focus")
    }

    fn transfer(&mut self, key: egui::Key, path: &Path, dir: bool, root: bool) -> Option<Request> {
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
            if super::widgets::item(ui, label).clicked() {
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
            ui.add_enabled_ui(key != egui::Key::V || self.clipboard.is_some(), |ui| {
                if super::widgets::item(ui, label).clicked() {
                    *request = self.transfer(key, path, dir, root);
                    ui.memory_mut(|m| m.request_focus(Self::focus_id()));
                    ui.close();
                }
            });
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
        if matches!(op, Operation::File | Operation::Folder) {
            self.expanded.insert(path.to_owned());
        }
        self.edit = Some((op, path.into(), name));
        self.focus = true;
    }
    fn input(&mut self, ui: &mut Ui, s: &Strings, path: &Path, req: &mut Option<Request>) {
        let Some((op, base, name)) = &mut self.edit else {
            return;
        };
        if base != path || *op == Operation::Delete {
            return;
        }
        let (escape, enter) = ui.input(|i| {
            (
                i.key_pressed(egui::Key::Escape),
                i.key_pressed(egui::Key::Enter),
            )
        });
        let field = ui.add(
            egui::TextEdit::singleline(name)
                .hint_text(if *op == Operation::Folder {
                    &s.new_folder
                } else {
                    &s.new_file
                })
                .desired_width(ui.available_width()),
        );
        if self.focus {
            field.request_focus();
            field.scroll_to_me(None);
            self.focus = false;
            return;
        }
        if (field.has_focus() || field.lost_focus()) && escape {
            self.edit = None;
        } else if (field.has_focus() || field.lost_focus()) && enter && !name.trim().is_empty() {
            *req = Some(Request::Edit(*op, base.clone(), name.clone(), None));
            self.edit = None;
        } else if field.clicked_elsewhere() {
            self.edit = None;
        }
    }
    fn drop_on(&mut self, r: &egui::Response, dir: &Path, req: &mut Option<Request>) {
        if let Some(src) = r.dnd_release_payload::<PathBuf>()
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
    pub fn show(
        &mut self,
        ui: &mut Ui,
        s: &Strings,
        p: &Project,
        c: &mut crate::config::Config,
    ) -> Option<Request> {
        let mut request = None;
        let Some(root) = &p.project_root else {
            return super::widgets::tool_text(ui, c, &s.folder)
                .clicked()
                .then_some(Request::Folder);
        };
        if self.edit.as_ref().is_some_and(|(_, path, _)| {
            path != root
                && (!p.entries.contains(path)
                    || c.hide_build_files
                        && !p.dirs.contains(path)
                        && crate::project::build_file(path))
        }) {
            self.edit = None;
        }
        let colors = crate::theme::palette(c);
        let header = ui.add_sized(
            [ui.available_width(), 22.],
            egui::Button::new(
                root.file_name()
                    .unwrap_or(root.as_os_str())
                    .to_string_lossy(),
            )
            .frame(false),
        );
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
        header.context_menu(|ui| self.actions(ui, s, root, true, true, false, &mut request));
        egui::Panel::bottom("tree_tools")
            .exact_size(
                ui.spacing()
                    .interact_size
                    .y
                    .max(c.ui_font_size + 6.)
                    .max(c.ui_font_size * 1.4 + 2.),
            )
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
                                rect.center() + egui::vec2(x - 12., y - 12.) * (rect.height() / 26.)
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
                        request = Some(Request::Reveal(
                            self.selected
                                .as_ref()
                                .filter(|f| p.entries.contains(f))
                                .unwrap_or(root)
                                .clone(),
                        ));
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add_space(10.);
                        let (rect, r) = super::widgets::tool(ui, c, button_width);
                        super::widgets::paint(
                            ui,
                            rect.left_center() + egui::vec2(8., 0.),
                            Some(c.hide_build_files),
                        );
                        ui.painter().text(
                            rect.center() + egui::vec2(6., 0.),
                            egui::Align2::CENTER_CENTER,
                            &s.build_symbol,
                            egui::FontId::monospace(c.ui_font_size),
                            colors.accent,
                        );
                        if r.on_hover_text(&s.hide_build_files).clicked() {
                            c.hide_build_files = !c.hide_build_files;
                        }
                    });
                });
            });
        egui::ScrollArea::both().show(ui, |ui| {
            self.input(ui, s, root, &mut request);
            let mut hidden: Option<&Path> = None;
            for path in &p.entries {
                if hidden.is_some_and(|d| path.starts_with(d)) {
                    continue;
                }
                hidden = None;
                let dir = p.dirs.contains(path);
                let row_height = ui.text_style_height(&egui::TextStyle::Body).max(22.);
                let visible = ui.is_rect_visible(egui::Rect::from_min_size(
                    ui.cursor().min,
                    egui::vec2(ui.available_width(), row_height),
                ));
                let build =
                    !dir && (visible || c.hide_build_files) && crate::project::build_file(path);
                if build && c.hide_build_files {
                    continue;
                }
                let expanded = self.expanded.contains(path);
                if dir && !expanded {
                    hidden = Some(path);
                }
                if !visible && self.edit.as_ref().is_none_or(|(_, p, _)| p != path) {
                    ui.allocate_space(egui::vec2(1., row_height));
                    continue;
                }
                let depth = path.strip_prefix(root).unwrap().components().count() - 1;
                let name = path.file_name().unwrap().to_string_lossy();
                let ext = path
                    .extension()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_ascii_lowercase();
                let (icon, tint) = if dir {
                    (
                        if expanded {
                            &s.folder_open
                        } else {
                            &s.folder_closed
                        },
                        colors.warning,
                    )
                } else if build {
                    (&s.icon_build, colors.comment)
                } else {
                    match ext.as_str() {
                        "tex" => (&s.icon_tex, colors.command),
                        "bib" => (&s.icon_bib, colors.environment),
                        "jpg" | "jpeg" | "png" | "webp" | "svg" => (&s.icon_image, colors.string),
                        "pdf" => (&s.icon_pdf, colors.error),
                        "sty" | "cls" => (&s.icon_style, colors.keyword),
                        _ => (&s.icon_other, colors.muted),
                    }
                };
                let indent = depth as f32 * 13.;
                let font = egui::TextStyle::Body.resolve(ui.style());
                let text = ui
                    .painter()
                    .layout_no_wrap(name.into_owned(), font.clone(), colors.fg);
                let (rect, r) = ui.allocate_exact_size(
                    egui::vec2(
                        ui.available_width().max(indent + 48. + text.size().x),
                        22f32.max(text.size().y),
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
                if !dir {
                    ui.painter().rect_stroke(
                        egui::Rect::from_center_size(pos, egui::vec2(16., 18.)),
                        2.,
                        egui::Stroke::new(1., tint.gamma_multiply(0.55)),
                        egui::StrokeKind::Inside,
                    );
                }
                let mut glyph_font = font;
                if !dir {
                    glyph_font.size = 11.;
                }
                ui.painter().text(
                    pos,
                    egui::Align2::CENTER_CENTER,
                    icon,
                    glyph_font,
                    tint.gamma_multiply(0.83),
                );
                if p.manual_main_tex.as_ref() == Some(path) {
                    let pin = pos + egui::vec2(6., -6.);
                    ui.painter().circle_filled(pin, 3., colors.accent);
                    ui.painter()
                        .line_segment([pin, pin + egui::vec2(0., 7.)], (1.5, colors.accent));
                } else if p.main_tex.as_ref() == Some(path) {
                    let badge = pos + egui::vec2(6., -6.);
                    ui.painter().circle_filled(badge, 4.5, colors.bg);
                    ui.painter().text(
                        badge,
                        egui::Align2::CENTER_CENTER,
                        &s.main_badge,
                        egui::FontId::proportional(10.),
                        colors.warning,
                    );
                }
                ui.painter()
                    .galley(pos + egui::vec2(14., -text.size().y / 2.), text, colors.fg);
                r.dnd_set_drag_payload(path.clone());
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
                self.input(ui, s, path, &mut request);
            }
        });
        request
    }
    pub fn modal(
        &mut self,
        ctx: &egui::Context,
        s: &Strings,
        p: &Project,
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
        if let Some(query) = &mut self.query {
            let modal = egui::Modal::new("quick".into()).show(ctx, |ui| {
                ui.heading(&s.quick);
                let field = ui.text_edit_singleline(query);
                field.request_focus();
                if p.project_root.is_none() {
                    ui.label(&s.no_folder);
                    if super::widgets::tool_text(ui, c, &s.folder).clicked() {
                        request = Some(Request::Folder)
                    }
                }
                egui::ScrollArea::vertical()
                    .max_height(310.)
                    .show(ui, |ui| {
                        for path in p.entries.iter().filter(|file| !p.dirs.contains(*file)) {
                            let label = path
                                .strip_prefix(p.project_root.as_ref().unwrap())
                                .unwrap()
                                .to_string_lossy();
                            if label.to_lowercase().contains(&query.to_lowercase())
                                && (super::widgets::item(ui, &label).clicked()
                                    || ui.input(|i| i.key_pressed(egui::Key::Enter)))
                            {
                                request = Some(Request::Open(path.clone()));
                                break;
                            }
                        }
                    });
            });
            if request.is_some() || modal.should_close() {
                self.query = None;
            }
        }
        if let Some((Operation::Delete, path, _)) = &self.edit {
            let modal = egui::Modal::new("delete".into()).show(ctx, |ui| {
                ui.label(
                    s.delete_confirm
                        .replace("{path}", &path.display().to_string()),
                );
                if super::widgets::tool_text(ui, c, &s.delete).clicked() {
                    request = Some(Request::Edit(
                        Operation::Delete,
                        path.clone(),
                        String::new(),
                        None,
                    ));
                }
                super::widgets::tool_text(ui, c, &s.cancel).clicked()
            });
            if modal.inner || modal.should_close() || request.is_some() {
                self.edit = None;
            }
        }
        request
    }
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
fn inline_creation_and_rename_keyboard() {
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
                request = tree.show(ui, &strings, &p, &mut config);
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
