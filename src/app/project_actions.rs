//! Opening a folder and changing its files.
//!
//! The idea: the tree asks and here it is fulfilled, taking care of what is open:
//! renaming a file takes its tab along, and deleting asks about what was not saved. In a
//! session, the same request goes to who hosts. In: a `Request`. Out: the folder changed.
use super::*;

impl Texterm {
    /// Goes where the search pointed.
    pub(super) fn go_to(&mut self, goal: ui::finder::Goal, ctx: &Context) {
        use ui::finder::Goal;
        match goal {
            Goal::File(path) => self.project_request(Request::Open(path)),
            Goal::Command(action) => self.action(action, ctx),
            Goal::Recipe(name) => self.build_as(ctx, ui::status_bar::Way::Recipe(name)),
            Goal::ChooseFolder => self.choose_folder(),
            Goal::Setting(name) => {
                self.action(Action::Settings, ctx);
                ui::settings_modal::look_for(ctx, &name);
            }
            Goal::Line(path, line) => {
                if path.is_none_or(|path| self.open_project_file(path)) {
                    let rope = self.active().rope();
                    let position = rope.line_to_char(line.min(rope.len_lines() - 1));
                    self.jump_to(position, ctx);
                }
            }
        }
    }

    /// Shows a position of the current document and gives it the keyboard.
    pub(super) fn jump_to(&mut self, position: usize, ctx: &Context) {
        self.buffers[self.active].reveal_position(position);
        self.reveal_cursor = true;
        self.focus_editor = true;
        self.selection_drag = None;
        ctx.memory_mut(|m| m.request_focus(self.editor_id()));
        ctx.request_repaint();
    }

    pub(super) fn choose_folder(&mut self) {
        let root = self.tools.new_project.take().or_else(|| {
            crate::desktop::file_dialog()?
                .set_title(&self.strings.folder)
                .pick_folder()
        });
        if let Some(root) = root {
            self.open_folder(root, false);
        }
    }

    pub(super) fn open_folder(&mut self, root: PathBuf, guest: bool) {
        self.load_folder(root, guest, false);
    }

    pub(super) fn root_locked(&self) -> bool {
        self.collaboration.running()
            || self.collaboration.copy_busy()
            || self.collaboration.merging()
            || self.server_starting
            || self.build.is_some()
            || !self.saving.is_empty()
            || self.figure.is_some()
            || self.pending.is_some()
            || self.switch_prompt.is_some()
            || self.after_merge.is_some()
            || self.after_sync.is_some()
    }

    fn use_root(&mut self, path: PathBuf) {
        let Some(root) = self.project.project_root.as_deref() else {
            return;
        };
        if self.root_locked()
            || !self.project.dirs.contains(&path)
            || path == root
            || !path.is_dir()
            || !path
                .strip_prefix(root)
                .is_ok_and(|relative| crate::files::paths::confined_path(root, relative).is_ok())
            || crate::files::writer_lock::ProjectWriter::server_active(&path).unwrap_or(true)
        {
            return;
        }
        self.load_folder(path, false, true);
    }

    fn load_folder(&mut self, root: PathBuf, guest: bool, keep_tabs: bool) {
        let isolated = self.collaboration.is_copy(&root);
        match Project::open(root) {
            Ok(project) => {
                self.remember_view();
                if !keep_tabs {
                    for i in 0..self.buffers.len() {
                        if !self.discard_images(i) {
                            return;
                        }
                    }
                    self.buffers = vec![DocumentBuffer::new(None, BufferKind::Document, "")];
                }
                self.queued_compile = None;
                self.revision = None;
                self.sync_index = None;
                if guest {
                    self.collaboration.activate_guest();
                } else if !isolated {
                    self.collaboration.stop();
                }
                self.tree = Default::default();
                self.viewer = Default::default();
                self.project.global(&mut self.config);
                self.project = project;
                if guest || isolated {
                    self.config.modules.set(Module::Collab, true);
                }
                self.history.reset_project();
                self.version_label = None;
                self.versions = None;
                self.diffs = Default::default();
                if let Some(root) = &self.project.project_root
                    && !guest
                    && !isolated
                    && self.config.remember_project_state
                    && let Err(error) = crate::recent::add(root)
                {
                    self.build_status = Some(error.to_string());
                }
                if let Err(e) = self.project.restore(&mut self.config) {
                    self.notices = Some(message(
                        &self.strings.project_error,
                        "error",
                        &e.to_string(),
                    ));
                }
                if self.config.inline_preview {
                    self.show_pdf = false;
                }
                self.pdf = self.config.has(Module::Pdf).then(PdfView::default);
                self.compiler_issues.clear();
                let restored = !guest && !isolated && self.restore_view(keep_tabs);
                if restored || keep_tabs {
                    self.switch(if keep_tabs { self.active } else { 0 });
                    self.reveal_cursor = false;
                } else if let Some(main) = self.project.main_tex.clone().or_else(|| {
                    self.project
                        .entries
                        .iter()
                        .find(|p| crate::project::compiles(p))
                        .cloned()
                }) {
                    self.open_project_file(main);
                } else {
                    self.switch(0);
                }
            }
            Err(e) => {
                self.notices = Some(message(
                    &self.strings.project_error,
                    "error",
                    &e.to_string(),
                ))
            }
        }
    }

    pub(super) fn project_request(&mut self, request: Request) {
        if let Request::Root(path) = request {
            self.use_root(path);
            return;
        }
        if let Request::Many(requests) = request {
            for request in requests {
                self.project_request(request);
            }
            return;
        }
        if !matches!(
            request,
            Request::Reveal(_) | Request::Main(_) | Request::CopyInto(..)
        ) {
            self.cancel_figure();
        }
        if self.collaboration.running() {
            match &request {
                Request::CopyInto(..) => return,
                Request::Edit(op, path, name, dest) => {
                    if *op == Operation::Delete && self.unsaved_under(path) {
                        self.notices = Some(self.strings.unsaved.clone());
                        return;
                    }
                    if let Err(e) =
                        self.collaboration
                            .edit_tree(*op, path, name, dest.as_deref(), false)
                    {
                        if e.kind() == io::ErrorKind::AlreadyExists
                            && *op == Operation::File
                            && let Ok(conflict) = crate::editor::clipboard_image::Conflict::suggest(
                                path,
                                name.clone(),
                                false,
                            )
                        {
                            self.tree.overwrite = Some((*op, path.clone(), conflict));
                        } else {
                            self.report(&self.strings.project_error.clone(), &e.to_string());
                        }
                    }
                    return;
                }
                Request::Overwrite(op, base, name) => {
                    if self.unsaved_under(&base.join(name)) {
                        self.notices = Some(self.strings.unsaved.clone());
                    } else if let Err(e) = self.collaboration.edit_tree(*op, base, name, None, true)
                    {
                        self.report(&self.strings.project_error.clone(), &e.to_string());
                    }
                    return;
                }
                _ => {}
            }
        }
        match request {
            Request::Many(_) | Request::Root(_) => {}
            Request::Initialize => {
                self.collaboration_settings();
            }
            Request::Main(path) => {
                self.project.manual_main_tex = path;
                self.resolve_document();
                if let Err(e) = self.project.remember(&self.config) {
                    self.notices = Some(message(
                        &self.strings.project_error,
                        "error",
                        &e.to_string(),
                    ));
                }
            }
            Request::Folder => {
                if self.dirty_for(Pending::Folder).is_some() {
                    self.pending = Some(Pending::Folder);
                } else if self.session_git_root().is_some() {
                    self.switch_prompt = Some(Pending::Folder);
                } else if self.collaboration.isolated() {
                    self.after_merge = Some(Pending::Folder);
                    self.collaboration.stop();
                } else {
                    self.choose_folder();
                }
            }
            Request::Open(path) => {
                self.collaboration.request_asset(&path);
                if ui::tabs::supported(&path) && !self.config.has(Module::Pdf) {
                    self.notices = Some(self.strings.module_disabled.clone());
                } else if ui::tabs::supported(&path) {
                    let compiled = self.compiled_tab();
                    self.viewer
                        .open(path, self.config.enable_viewer_tabs, compiled.as_deref());
                    self.show_pdf = true;
                    if let Some(pdf) = &mut self.pdf {
                        pdf.reload();
                    }
                } else {
                    self.open_project_file(path);
                }
            }
            Request::CopyInto(source, directory) => {
                if let Err(error) = self
                    .project
                    .copy_into(&source, &directory)
                    .and_then(|_| self.project.refresh())
                {
                    self.report(&self.strings.project_error.clone(), &error.to_string());
                }
            }
            Request::Overwrite(op, base, name) => {
                let path = base.join(&name);
                if self.unsaved_under(&path) {
                    self.notices = Some(self.strings.unsaved.clone());
                    return;
                }
                if !self.project.entries.contains(&path)
                    && let Err(error) = self.project.refresh()
                {
                    self.report(&self.strings.project_error.clone(), &error.to_string());
                    return;
                }
                if let Err(error) = self.project.overwrite(op, &base, &name) {
                    self.report(&self.strings.project_error.clone(), &error.to_string());
                    return;
                }
                self.viewer.change(&path, None);
                self.close_buffers_under(&path);
                self.switch(0);
                if let Err(error) = self.project.refresh() {
                    self.report(&self.strings.project_error.clone(), &error.to_string());
                }
                if op == Operation::File && !ui::tabs::supported(&path) {
                    self.open_project_file(path);
                }
            }
            Request::Reveal(path) => {
                if let Err(error) = crate::desktop::reveal(&path) {
                    self.report(&self.strings.project_error.clone(), &error.to_string());
                }
            }
            Request::Edit(op, path, name, dest) => {
                if op == Operation::Delete && self.unsaved_under(&path) {
                    self.notices = Some(self.strings.unsaved.clone());
                    return;
                }
                match self.project.change_into(op, &path, &name, dest.as_deref()) {
                    Ok(target) => {
                        if matches!(op, Operation::Rename | Operation::Delete) {
                            self.viewer.change(
                                &path,
                                (op == Operation::Rename).then_some(target.as_path()),
                            );
                            if op == Operation::Delete {
                                self.close_buffers_under(&path);
                            }
                            for b in &mut self.buffers {
                                if let Some(relative) =
                                    b.path.as_ref().and_then(|p| p.strip_prefix(&path).ok())
                                {
                                    b.path = Some(if relative.as_os_str().is_empty() {
                                        target.clone()
                                    } else {
                                        target.join(relative)
                                    });
                                }
                            }
                            self.compiler_issues.clear();
                            self.pdf = self.config.has(Module::Pdf).then(PdfView::default);
                            self.switch(0);
                        }
                        if let Err(e) = self.project.refresh() {
                            self.notices = Some(message(
                                &self.strings.project_error,
                                "error",
                                &e.to_string(),
                            ))
                        }
                        if op == Operation::File {
                            self.open_project_file(target);
                        }
                    }
                    Err(e)
                        if matches!(op, Operation::File | Operation::Folder)
                            && e.kind() == io::ErrorKind::AlreadyExists =>
                    {
                        match crate::editor::clipboard_image::Conflict::suggest(
                            &path,
                            name,
                            op == Operation::Folder,
                        ) {
                            Ok(conflict) => self.tree.overwrite = Some((op, path, conflict)),
                            Err(error) => {
                                self.report(&self.strings.project_error.clone(), &error.to_string())
                            }
                        }
                    }
                    Err(e) => {
                        self.notices = Some(message(
                            &self.strings.project_error,
                            "error",
                            &e.to_string(),
                        ))
                    }
                }
            }
        }
    }

    pub(super) fn can_save_version(&self) -> bool {
        self.config.has(Module::History)
            && self.project.project_root.is_some()
            && !self.collaboration.running()
    }

    pub(super) fn sync_history(&mut self, ctx: &Context) {
        if self.collaboration.running() {
            self.history.reset_project();
            return;
        }
        self.history
            .poll(ctx, self.project.project_root.as_deref(), &self.config);
        if self.notices.is_none() {
            self.notices = self.history.take_error();
        }
    }
}

pub(super) fn bibliography(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("bib"))
}
