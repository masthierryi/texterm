//! As perguntas que param o que se ia fazer.
//!
//! Ideia central: fechar, abrir ou trocar com algo não salvo vira uma pendência; a
//! pergunta aparece, e só a resposta a cumpre. Uma por vez, na ordem de quem pode
//! perder algo. Entra: a pendência. Sai: ela cumprida ou esquecida.
use super::*;
use crate::i18n::tr;

impl Texterm {
    pub(super) fn dirty_for(&self, pending: Pending) -> Option<usize> {
        match pending {
            Pending::Open => {
                (!self.config.enable_editor_tabs && self.buffers[0].dirty).then_some(0)
            }
            Pending::CloseBuffer => self.active().dirty.then_some(self.active),
            Pending::Folder
            | Pending::Recovered
            | Pending::Join
            | Pending::ExitSession
            | Pending::Quit => self.buffers.iter().position(|buffer| buffer.dirty),
        }
    }

    /// Se a ação pendente faria perder o documento.
    fn concerns(&self, pending: Pending, index: usize) -> bool {
        match pending {
            Pending::Open => index == 0,
            Pending::CloseBuffer => index == self.active,
            _ => true,
        }
    }

    pub(super) fn request(&mut self, pending: Pending, ctx: &Context) {
        if self.dirty_for(pending).is_some() {
            self.pending = Some(pending);
        } else {
            self.finish(pending, ctx);
        }
    }

    pub(super) fn finish(&mut self, pending: Pending, ctx: &Context) {
        self.pending = None;
        if !self.collaboration.isolated() && self.collaboration.copy_busy() {
            return;
        }
        if matches!(
            pending,
            Pending::Folder | Pending::Join | Pending::Recovered
        ) && self.session_git_root().is_some()
        {
            self.switch_prompt = Some(pending);
            return;
        }
        if matches!(pending, Pending::Quit) && self.session_git_root().is_some() {
            self.quit_notice = Some(std::time::Instant::now());
            if !self.collaboration.isolated()
                && let Err(e) = self.collaboration.stop_host()
            {
                self.notices = Some(e.to_string());
                self.quit_notice = None;
                return;
            }
        }
        if self.collaboration.isolated() && !matches!(pending, Pending::CloseBuffer | Pending::Open)
        {
            self.after_merge = Some(pending);
            self.collaboration.stop();
            return;
        }
        match pending {
            Pending::Folder => self.choose_folder(),
            Pending::Recovered => {
                if let Some(recovered) = self.recovered_project.take() {
                    self.open_folder(recovered.root.clone(), false);
                    self.open_recovered_sources(recovered);
                }
            }
            Pending::ExitSession => {
                self.buffers.retain(|b| {
                    !b.path
                        .as_deref()
                        .is_some_and(|p| self.collaboration.owns(p))
                });
                if self.buffers.is_empty() {
                    self.buffers
                        .push(DocumentBuffer::new(None, BufferKind::Document, ""));
                }
                self.project.global(&mut self.config);
                self.project = Project::default();
                self.tree = Default::default();
                self.viewer = Default::default();
                self.pdf = self.config.has(Module::Pdf).then(PdfView::default);
                self.show_pdf = false;
                self.revision = None;
                self.sync_index = None;
                self.queued_compile = None;
                self.history.reset_project();
                self.collaboration.exit_guest();
                self.switch(0);
            }
            Pending::Join => {
                if let Some(root) = self.collaboration.prepared_root() {
                    self.open_folder(root, true);
                }
            }
            Pending::Open => {
                if let Some(path) = self.switch_file.take().or_else(|| {
                    crate::desktop::file_dialog()
                        .set_title(&self.strings.open)
                        .add_filter(
                            &self.strings.document_file_type,
                            &["tex", "typ", "md", "markdown", "bib", "sty", "cls"],
                        )
                        .add_filter(tr("All files"), &["*"])
                        .pick_file()
                }) {
                    let outside = self
                        .project
                        .project_root
                        .as_ref()
                        .is_none_or(|root| !path.starts_with(root));
                    if outside && self.session_git_root().is_some() {
                        self.switch_file = Some(path);
                        self.switch_prompt = Some(Pending::Open);
                        return;
                    }
                    if self.collaboration.isolated() && outside {
                        self.switch_file = Some(path);
                        self.after_merge = Some(Pending::Open);
                        self.collaboration.stop();
                        return;
                    }
                    if self.config.enable_editor_tabs {
                        if self.open_project_file(path)
                            && outside
                            && self.project.project_root.is_some()
                        {
                            self.project.global(&mut self.config);
                            self.project = Project::default();
                            self.tree = Tree::default();
                            self.viewer = Default::default();
                            self.compiler_issues.clear();
                            self.resolve_document();
                        }
                        return;
                    }
                    let result = if let Some(index) = self.buffers.iter().position(|b| {
                        b.kind == BufferKind::Document && b.path.as_ref() == Some(&path)
                    }) && index > 0
                    {
                        Ok(self.buffers.remove(index))
                    } else {
                        DocumentBuffer::open(path, BufferKind::Document)
                    };
                    match result {
                        Ok(buffer) => {
                            if !self.discard_images(0) {
                                self.buffers.push(buffer);
                                return;
                            }
                            if outside {
                                self.project.global(&mut self.config);
                                if self.config.inline_preview {
                                    self.show_pdf = false;
                                }
                                self.project = Project::default();
                                self.viewer = Default::default();
                                self.compiler_issues.clear();
                            }
                            self.buffers[0] = buffer;
                            self.pdf = self.config.has(Module::Pdf).then(PdfView::default);
                            self.switch(0);
                        }
                        Err(error) => {
                            self.report(&self.strings.open_error.clone(), &error.to_string())
                        }
                    }
                }
            }
            Pending::CloseBuffer => {
                if !self.discard_images(self.active) {
                    return;
                }
                self.closed.extend(self.active().path.clone());
                if self.active > 0 {
                    self.buffers.remove(self.active);
                } else if let Some(index) =
                    (1..self.buffers.len()).find(|&i| self.buffers[i].kind == BufferKind::Document)
                {
                    self.buffers.swap_remove(0);
                    if index < self.buffers.len() {
                        self.buffers.swap(0, index);
                    }
                } else {
                    self.buffers[0] = DocumentBuffer::new(None, BufferKind::Document, "");
                }
                self.switch(0);
            }
            Pending::Quit => {
                for index in 0..self.buffers.len() {
                    if !self.discard_images(index) {
                        return;
                    }
                }
                self.permit_close = true;
                if self.quit_notice.is_some() {
                    self.quit_notice =
                        Some(std::time::Instant::now() + std::time::Duration::from_millis(1400));
                    ctx.request_repaint();
                } else {
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
            }
        }
    }

    pub(super) fn dialogs(&mut self, ctx: &Context) {
        if self.diffs.discard.is_some() {
            self.confirm_discard(ctx);
            return;
        }
        if let Some(conflict) = &self.disk_conflict {
            let path = conflict.path.clone();
            self.disk_conflict_dialog(ctx, path);
            return;
        }
        if let Some(action) = self.switch_prompt {
            self.switch_project_dialog(action, ctx);
            return;
        }
        if self.pending.is_none() && self.collaboration.copy_dialog(ctx, &self.config) {
            return;
        }
        if self.collaboration.pending().is_some() {
            self.approve_compile_dialog(ctx);
            return;
        }
        if self.collaboration.at_the_door().is_some() {
            self.door_dialog(ctx);
            return;
        }
        if self.collaboration.dialog.is_some() && self.pending.is_none() && self.notices.is_none() {
            self.join_dialog(ctx);
            return;
        }
        if self.notices.is_none()
            && self.pending.is_none()
            && self
                .recovery
                .as_ref()
                .is_some_and(crate::recovery::Recovery::pending)
        {
            self.recovery_dialog(ctx);
            return;
        }
        if self.notices.is_none() && self.pending.is_none() && self.image_conflict.is_some() {
            self.image_conflict_dialog(ctx);
            return;
        }
        if !self.collaboration.isolated() {
            self.collaboration.git_available = self.git.as_ref().is_some_and(|g| g.repo.is_some());
        }
        if self.notices.is_none()
            && self.pending.is_none()
            && self.settings.is_some()
            && self.info != Some(Action::Git)
        {
            self.settings_dialog(ctx);
            return;
        }
        if self.notices.is_none() && self.pending.is_none() {
            if self.tools.panel.is_some() {
                self.tool_dialog(ctx);
                return;
            }
            if let Some(themes) = &mut self.themes {
                let done = themes.show(ctx, &mut self.config);
                if let Some(is_kept) = done {
                    self.themes = None;
                    self.focus_editor = true;
                    if is_kept {
                        self.persist(self.config.clone(), ctx);
                        ui::styles::backdrop::apply(&self.config);
                    }
                }
                return;
            }
            if let Some(finder) = &mut self.finder {
                let has_folder = self.project.project_root.is_some();
                if let Some(goal) = finder.show(ctx, &self.config, &self.strings, has_folder) {
                    self.finder = None;
                    self.focus_editor = true;
                    if let Some(goal) = goal {
                        self.go_to(goal, ctx);
                    }
                }
                return;
            }
            let tree_modal = self.tree.edit.is_some();
            if let Some(request) = self.tree.modal(ctx, &self.strings, &self.config) {
                self.project_request(request);
                self.focus_editor = true;
            }
            if tree_modal && self.tree.edit.is_none() {
                self.focus_editor = true;
            }
            if self.info == Some(Action::Git) {
                self.git_dialog(ctx);
                return;
            }
            if let Some(action) = self.info {
                if matches!(action, Action::About | Action::Guide) {
                    self.help_dialog(action, ctx);
                    return;
                }
                self.cheatsheet_dialog(action, ctx);
            }
        }
        if self.notices.is_some() {
            self.notice_dialog(ctx);
        } else if let Some(pending) = self.pending {
            self.unsaved_dialog(pending, ctx);
        } else if self.versions.is_some() {
            self.history_dialog(ctx);
        } else if self.version_label.is_some() {
            self.save_version_dialog(ctx);
        } else if self.extraction.is_some() {
            self.extraction_dialog(ctx);
        }
    }

    fn switch_project_dialog(&mut self, action: Pending, ctx: &Context) {
        use ui::dialogs::*;

        let modal = modal_shell(
            ctx,
            &self.config,
            "switch-host-project",
            "Stop hosting before switching projects?",
            |ui| {
                modal_callout(ui, &self.config, true, |ui| {
                    ui.label(tr("Stop & Switch keeps your edits saved locally on disk. It only skips the Git commit and push."));
                });
                Footer {
                    danger: "Stop & Switch",
                    cancel: "Cancel",
                    primary: "Stop, Sync & Switch",
                    esc: true,
                    ..Default::default()
                }
                .modal_footer(ui, &self.config)
                .map(|v| match v {
                    Choice::Danger => 1,
                    Choice::Primary => 0,
                    Choice::Cancel => 2,
                })
            },
        );
        if let Some(choice) = modal.inner.or_else(|| modal.should_close().then_some(2)) {
            self.switch_prompt = None;
            if choice == 2 {
                self.discard_on_stop = false;
                self.switch_file = None;
                if matches!(action, Pending::Join) {
                    self.collaboration.cancel_join();
                }
            } else {
                if choice == 0 {
                    if let Some(git) = &mut self.git {
                        git.synced = false;
                    }
                    self.after_sync = Some(action);
                } else {
                    self.after_merge = Some(action);
                }
                self.end_host(choice == 0, ctx);
            }
        }
    }

    fn approve_compile_dialog(&mut self, ctx: &Context) {
        use ui::dialogs::*;

        let modal = modal_shell(
            ctx,
            &self.config,
            "approve-compile",
            "Host compile approval",
            |ui| {
                modal_callout(ui, &self.config, true, |ui| {
                    ui.label(crate::i18n::tr(HOST_WARNING));
                    if self.collaboration.approving_rc() {
                        ui.colored_label(ui.visuals().warn_fg_color,"The project latexmkrc can execute arbitrary Perl on this computer. Approve these contents only if you trust them.");
                    }
                });
                Footer {
                    cancel: "Deny",
                    primary: "Allow",
                    esc: true,
                    ..Default::default()
                }
                .modal_footer(ui, &self.config)
                .map(|v| v == Choice::Primary)
            },
        );
        if let Some(allow) = modal.inner {
            self.collaboration.confirm(allow)
        } else if modal.should_close() {
            self.collaboration.confirm(false)
        }
    }

    /// Someone with the invite of a direct session waits for an answer.
    fn door_dialog(&mut self, ctx: &Context) {
        use ui::dialogs::*;
        let Some(who) = self.collaboration.at_the_door() else {
            return;
        };
        let title = "Someone wants to join";
        let modal = modal_shell(ctx, &self.config, "door", title, |ui| {
            ui.strong(&who.name);
            ui.label(message(tr("Code: {code}"), "code", &who.code));
            let text = "The other person sees the same code. Allow only if you sent the invite to this person.";
            ui.add(egui::Label::new(egui::RichText::new(tr(text)).weak()).wrap());
            Footer {
                cancel: "Refuse",
                primary: "Allow",
                ..Default::default()
            }
            .modal_footer(ui, &self.config)
            .map(|choice| choice == Choice::Primary)
        });
        if let Some(allow) = modal.inner {
            self.collaboration.admit(allow);
        }
    }

    fn join_dialog(&mut self, ctx: &Context) {
        use ui::dialogs::*;

        let c = &mut self.collaboration;
        let modal = modal_shell(
            ctx,
            &self.config,
            "session-dialog",
            "Join Hosted Project",
            |ui| {
                if let Some(error) = c.error {
                    ui.colored_label(ui.visuals().warn_fg_color, error);
                }
                if c.joining() {
                    ui.label(tr("Connecting and downloading project…"));
                    if let Some(code) = c.knocking_code() {
                        ui.label(tr("The host has to allow your entry, and sees this code:"));
                        ui.strong(code);
                    }
                } else {
                    ui.label(crate::i18n::tr_message(&format!(
                        "Display name · {}",
                        c.name
                    )));
                    modal_callout(ui, &self.config, true, |ui| {
                        ui.label(tr(
                            "Paste a private texterm:// invite. Use a trusted network.",
                        ));
                        ui.label(tr("Files download to a temporary folder on disk. Your project stays separate. Unsaved changes you discard won’t be merged."));
                    });
                    ui::dialogs::invite_field(
                        ui,
                        &self.config,
                        &mut c.invite_input,
                        &mut self.invite_visible,
                    );
                }
                let choice = Footer {
                    cancel: "Close",
                    esc: true,
                    primary: if c.joining() {
                        ""
                    } else {
                        "Join in temporary folder"
                    },
                    ..Default::default()
                }
                .modal_footer(ui, &self.config);
                if choice == Some(Choice::Primary) && c.begin_join().is_err() {
                    c.error = Some("Invalid collaboration invite.");
                }
                choice == Some(Choice::Cancel)
            },
        );
        if modal.inner || modal.should_close() {
            c.dialog = None;
            c.cancel_join();
        }
    }

    fn recovery_dialog(&mut self, ctx: &Context) {
        use ui::dialogs::*;
        let Some(recovery) = &mut self.recovery else {
            return;
        };

        let decision = must_answer(
            ctx,
            &self.config,
            "recovery",
            &self.strings.recovery_title,
            |ui| {
                Footer {
                    danger: &self.strings.discard_recovery,
                    primary: &self.strings.restore_unsaved,
                    ..Default::default()
                }
                .modal_footer(ui, &self.config)
                .map(|v| v == Choice::Primary)
            },
        )
        .inner;
        if let Some(restore) = decision {
            // Resolve em uma cópia, e uma recuperação lida pela metade não troca o
            // editor atual se falhar.
            let mut buffers = self.buffers.clone();
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                recovery.resolve(&mut buffers, restore)
            }))
            .unwrap_or_else(|_| Err(io::Error::other("Could not restore the crash buffer")));
            match result {
                Err(error) => self.recovery_error(error),
                Ok(_) if restore && !buffers.is_empty() => self.restore_buffers(buffers),
                Ok(_) => {}
            }
            ctx.request_repaint();
        }
    }

    fn image_conflict_dialog(&mut self, ctx: &Context) {
        let Some(conflict) = &mut self.image_conflict else {
            return;
        };

        use crate::editor::clipboard_image::Decision;
        match ui::image_conflict::show(
            ctx,
            conflict,
            &self.strings,
            &self.strings.image_exists,
            &self.config,
        ) {
            Some(Decision::Cancel) => {
                self.image_conflict = None;
                self.focus_editor = true;
                self.reveal_cursor = true;
                if let Some(f) = &self.figure {
                    f.select(&mut self.buffers[self.active]);
                }
            }
            Some(Decision::Rename(name)) => self.finish_image(Some(&name), false),
            Some(Decision::Overwrite) => self.finish_image(None, true),
            None => {}
        }
    }

    fn settings_dialog(&mut self, ctx: &Context) {
        use ui::dialogs::HOST_WARNING;
        let clean = self.build.is_none()
            && self.saving.is_empty()
            && self
                .buffers
                .iter()
                .all(|b| !b.dirty && b.session_created_images.is_empty());

        let Some(draft) = &mut self.settings else {
            return;
        };

        use crate::ui::settings_modal::{self, SettingsAction};
        let previous = (draft.window_backdrop, draft.needs_alpha());
        let action = settings_modal::show(
            ctx,
            draft,
            &self.strings,
            &mut self.settings_tab,
            &mut self.settings_models,
            &mut self.collaboration,
        );
        if draft.has(Module::Collab) && draft.collab_host_compile {
            egui::Area::new(Id::new("host-compile-warning"))
                .order(egui::Order::Foreground)
                .anchor(egui::Align2::CENTER_TOP, vec2(0., 6.))
                .show(ctx, |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                        ui.colored_label(ui.visuals().warn_fg_color, crate::i18n::tr(HOST_WARNING));
                    });
                });
        }
        if previous != (draft.window_backdrop, draft.needs_alpha()) {
            ui::styles::backdrop::apply(draft);
        }
        if let Some(action) = action {
            match action {
                SettingsAction::StartServer => {
                    let draft = draft.clone();
                    if draft.display_name != self.config.display_name {
                        let mut config = self.config.clone();
                        config.display_name.clone_from(&draft.display_name);
                        self.persist(config, ctx);
                        if self.notices.is_some() {
                            return;
                        }
                    }
                    self.collaboration
                        .start(self.project.project_root.as_deref(), &draft, clean);

                    if self.collaboration.running() {
                        self.config.modules.set(Module::Collab, true);
                        self.server_starting = true;
                    }
                    ctx.request_repaint();
                    return;
                }
                SettingsAction::ClearProject => {
                    self.action(Action::CleanBuild, ctx);
                    ctx.request_repaint();
                    return;
                }
                SettingsAction::ClearState(all) => {
                    if let Err(error) = self.project.clear_states(all, &self.config) {
                        self.notices = Some(message(
                            &self.strings.project_error,
                            "error",
                            &error.to_string(),
                        ));
                    } else {
                        self.build_status = Some(self.strings.state_cleared.clone());
                    }
                    ctx.request_repaint();
                    return;
                }
                SettingsAction::Notice(text) => {
                    self.notices = Some(text);
                    ctx.request_repaint();
                    return;
                }
                SettingsAction::Save => {
                    let draft = draft.clone();
                    self.persist(draft, ctx);
                }
                SettingsAction::Then(action) => {
                    let draft = draft.clone();
                    self.persist(draft, ctx);
                    self.settings = None;
                    self.action(action, ctx);
                }
                SettingsAction::Cancel => ui::styles::backdrop::apply(&self.config),
            }
            if self.notices.is_none() {
                self.settings = None;
                self.focus_editor = true;
            }
        }
    }

    fn git_dialog(&mut self, ctx: &Context) {
        let access = self.git_access();
        let Some(git) = self.git.as_mut() else { return };
        let (close, restore, confirmed) =
            ui::git_modal::show(ctx, git, &self.config, &self.strings, access, &self.diffs);
        if let Some(job) = confirmed {
            let saved = self.save_session_files();
            let access = self.git_access();
            let git = self.git.as_mut().unwrap();
            git.session_files.clear();
            git.confirmation_after_session = false;
            match saved {
                Ok(()) => git.start(ctx, &self.strings, job, access),
                Err(e) => git.last = Some(Err(e.to_string())),
            }
        }
        let git = self.git.as_ref().unwrap();
        if self.after_sync.is_some()
            && (close
                || (!git.sync_requested
                    && git.confirmation.is_none()
                    && !git.writing
                    && !git.synced))
        {
            self.cancel_sync_switch();
        }
        if let Some(text) = restore {
            self.cancel_figure();
            self.tabstops = None;
            self.completion = None;
            self.buffers[self.active].restore_snapshot(&text);
            self.reveal_cursor = true;
        }
        if close {
            self.info = None;
            self.focus_editor = true;
            ctx.request_repaint();
        }
    }

    fn help_dialog(&mut self, action: Action, ctx: &Context) {
        use ui::dialogs::*;

        let modal = modal_shell(
            ctx,
            &self.config,
            "help-guide",
            action.label(&self.strings),
            |ui| {
                egui::ScrollArea::vertical()
                    .max_height((ctx.content_rect().height() - 150.).max(100.))
                    .show(ui, |ui| {
                        if action == Action::About {
                            ui::help_modals::about(
                                ui,
                                &self.strings,
                                &self.about_logo,
                                &self.config,
                            );
                        } else {
                            ui::help_modals::guide(ui, &self.strings);
                        }
                    });
                Footer {
                    cancel: &self.strings.close,
                    esc: true,
                    ..Default::default()
                }
                .modal_footer(ui, &self.config)
                .is_some()
            },
        );
        if modal.inner || modal.should_close() {
            self.info = None;
            self.focus_editor = !self.restore_pdf_focus;
            ctx.request_repaint();
        }
    }

    fn cheatsheet_dialog(&mut self, action: Action, ctx: &Context) {
        let id = Id::new("cheatsheets");
        let mut switch = None;
        let modal = ui::help_modals::modal(id)
            .frame(
                ui::styles::active(&self.config)
                    .modal_frame(&ctx.global_style(), crate::theme::palette(&self.config)),
            )
            .show(ctx, |ui| {
                ui.set_width((ctx.viewport_rect().width() - 70.).clamp(230., 760.));
                {
                    let palette = crate::theme::palette(&self.config);
                    ui::dialogs::modal_head(ui, &self.config, &self.strings.cheatsheets, |_| ());
                    ui::widgets::tab_bar(ui, palette, |ui| {
                        for (tab, label) in [
                            (Action::SnippetRef, &self.strings.snippets_tab),
                            (Action::KeyRef, &self.strings.keybindings_tab),
                            (Action::PdfRef, &self.strings.interface_pdf_tab),
                        ] {
                            if ui::widgets::tab(ui, palette, label, action == tab).clicked() {
                                switch = Some(tab);
                            }
                        }
                    });
                    ui.add_space(4.);
                    ui::help_modals::search(ui);
                    ui.add_space(4.);
                }
                egui::ScrollArea::vertical()
                    .max_height((ctx.viewport_rect().height() - 180.).clamp(100., 620.))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        // Uma busca olha todas as folhas, seja qual for a aberta.
                        let is_search = !ui::help_modals::query(ui).is_empty();
                        let is_shown = |tab| is_search || action == tab;
                        let top = ui.cursor().top();
                        if is_shown(Action::KeyRef) {
                            ui::keybinds_modal::show(
                                ui,
                                &self.strings,
                                &self.bindings,
                                self.config.inline_preview,
                            );
                        }
                        if is_shown(Action::PdfRef) {
                            let (s, keys) = (&self.strings, &self.bindings);
                            ui::pdf_cheatsheet_modal::show(ui, s, keys, false);
                        }
                        if is_shown(Action::SnippetRef) {
                            ui::snippets_modal::show(ui, &self.strings, &self.snippets);
                        }
                        if is_search && ui.cursor().top() - top < self.config.ui_font_size * 2. {
                            ui.weak(crate::i18n::tr("Nothing found"));
                        }
                    });
            });
        if let Some(tab) = switch {
            self.info = Some(tab);
            self.cheatsheet = tab;
        } else if modal.should_close() {
            self.info = None;
            ui::help_modals::forget_search(ctx);
            self.focus_editor = !self.restore_pdf_focus;
            ctx.request_repaint();
        }
    }

    fn notice_dialog(&mut self, ctx: &Context) {
        use ui::dialogs::*;
        let Some(notice) = &self.notices else { return };

        let modal = modal_shell(
            ctx,
            &self.config,
            "notice",
            &self.strings.error_title,
            |ui| {
                modal_callout(ui, &self.config, true, |ui| {
                    egui::ScrollArea::vertical()
                        .max_height(240.0)
                        .show(ui, |ui| {
                            ui.label(crate::privacy::redact(&crate::i18n::tr_message(notice)));
                        });
                });
                Footer {
                    cancel: &self.strings.close,
                    esc: true,
                    ..Default::default()
                }
                .modal_footer(ui, &self.config)
                .is_some()
            },
        );
        if modal.inner || modal.should_close() {
            self.notices = None;
            self.focus_editor = true;
        }
    }

    fn unsaved_dialog(&mut self, pending: Pending, ctx: &Context) {
        use ui::dialogs::*;

        let modal = modal_shell(
            ctx,
            &self.config,
            "unsaved",
            &self.strings.unsaved_title,
            |ui| {
                modal_callout(ui, &self.config, true, |ui| {
                    ui.label(&self.strings.unsaved_body);
                });
                egui::ScrollArea::vertical()
                    .max_height(ctx.content_rect().height() * 0.4)
                    .show(ui, |ui| {
                        let mut images = 0;
                        for (_, b) in self
                            .buffers
                            .iter()
                            .enumerate()
                            .filter(|(i, _)| self.concerns(pending, *i))
                        {
                            images += b.session_created_images.len();
                            if b.dirty {
                                ui.monospace(
                                    b.path
                                        .as_ref()
                                        .and_then(|p| p.file_name())
                                        .and_then(|n| n.to_str())
                                        .unwrap_or(&self.strings.untitled),
                                );
                            }
                        }
                        if images > 0 {
                            ui.colored_label(
                                ui.visuals().warn_fg_color,
                                self.strings
                                    .delete_images
                                    .replace("{count}", &images.to_string()),
                            );
                        }
                    });
                Footer {
                    danger: &self.strings.discard,
                    cancel: &self.strings.cancel,
                    primary: &self.strings.save,
                    esc: true,
                    ..Default::default()
                }
                .modal_footer(ui, &self.config)
                .map(|v| match v {
                    Choice::Danger => 1,
                    Choice::Primary => 0,
                    Choice::Cancel => 2,
                })
            },
        );
        match modal.inner {
            Some(0) => {
                for index in 0..self.buffers.len() {
                    let should_save = self.buffers[index].dirty && self.concerns(pending, index);
                    if should_save && !self.save(index) {
                        return;
                    }
                }
                self.finish(pending, ctx);
            }
            Some(1) => {
                self.discard_on_stop =
                    self.collaboration.running() && !matches!(pending, Pending::CloseBuffer);
                self.finish(pending, ctx);
            }
            Some(2) => {
                if matches!(pending, Pending::Join) {
                    self.collaboration.cancel_join();
                }
                self.pending = None;
                self.focus_editor = true;
            }
            _ if modal.should_close() => {
                if matches!(pending, Pending::Join) {
                    self.collaboration.cancel_join();
                }
                self.pending = None;
                self.focus_editor = true;
            }
            _ => {}
        }
    }

    fn history_dialog(&mut self, ctx: &Context) {
        let Some(timeline) = &mut self.versions else {
            return;
        };

        let result = timeline.show(ctx, &self.config, &mut self.buffers);
        if timeline.changed {
            timeline.changed = false;
            let _ = self.project.refresh();
            self.tabstops = None;
            self.completion = None;
            self.reveal_cursor = true;
        }
        if let Some(outcome) = result {
            self.versions = None;
            self.focus_editor = true;
            match outcome {
                ui::history_modal::Outcome::Compare(plan) => {
                    let (doc, review) = *plan;
                    self.diffs
                        .open(doc, ui::diff_view::Source::History(Box::new(review)));
                }
                ui::history_modal::Outcome::Close => {}
            }
        }
    }

    fn save_version_dialog(&mut self, ctx: &Context) {
        use ui::dialogs::*;
        let Some(label) = &mut self.version_label else {
            return;
        };

        let modal = modal_shell(ctx, &self.config, "save_version", "Save Version", |ui| {
            modal_callout(ui, &self.config, false, |ui| {
                ui.label(tr("Pin a checkpoint of the project files saved on disk."));
            });
            let input = ui.add(
                ui::widgets::field(ui, label)
                    .id(Id::new("version_label"))
                    .hint_text(tr("Optional label")),
            );
            let enter = input.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            Footer {
                cancel: &self.strings.cancel,
                primary: &self.strings.save,
                enter: true,
                esc: true,
                ..Default::default()
            }
            .modal_footer(ui, &self.config)
            .map(|v| v == Choice::Primary)
            .or(enter.then_some(true))
        });
        if modal.inner.is_some() || modal.should_close() {
            if let Some(label) = self.version_label.take()
                && modal.inner == Some(true)
            {
                self.history
                    .checkpoint(label, self.config.history_max_unpinned);
            }
            self.focus_editor = true;
        }
    }

    /// A tela inicial, por cima do documento, e o que se pediu nela.
    pub(super) fn home_page(&mut self, ctx: &Context) {
        use ui::home::Go;
        let Some(mut home) = self.home.take() else {
            return;
        };
        let mut next = self.config.clone();
        let buffer = &self.buffers[0];
        let has_work = buffer.path.is_some() || buffer.len() > 0;
        let go = home.show(ctx, &mut next, &self.strings, &self.bindings, has_work);
        self.home = Some(home);
        if next != self.config {
            self.persist(next, ctx);
        }
        let Some(go) = go else { return };
        if std::mem::take(&mut self.first_launch) {
            self.menu_tip_until = Some(ctx.input(|i| i.time) + 6.);
        }
        match go {
            Go::Back => {
                self.home = None;
                self.focus_editor = true;
            }
            Go::Settings => self.action(Action::Settings, ctx),
            Go::OpenFile => self.action(Action::Open, ctx),
            Go::OpenFolder => self.action(Action::Folder, ctx),
            Go::Project(folder) => self.open_project(folder, ctx),
            Go::Create(template, folder) => match template.create(&folder) {
                Ok(_) => self.open_project(folder, ctx),
                Err(error) => {
                    if let Some(home) = &mut self.home {
                        home.fail(error.to_string());
                    }
                }
            },
        }
        ctx.request_repaint();
    }

    /// Abre uma pasta como o menu abre, depois de perguntar do texto não salvo.
    fn open_project(&mut self, folder: PathBuf, ctx: &Context) {
        self.tools.new_project = Some(folder);
        self.request(Pending::Folder, ctx);
    }

    pub(super) fn disk_conflict_dialog(&mut self, ctx: &Context, path: PathBuf) {
        use ui::dialogs::{Choice, Footer, explained_choice, modal_callout, modal_shell};
        #[derive(Clone, Copy)]
        enum Answer {
            Compare,
            Mine,
            Disk,
            Later,
        }
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let modal = modal_shell(
            ctx,
            &self.config,
            "disk-conflict",
            &self.strings.disk_conflict_title,
            |ui| {
                modal_callout(ui, &self.config, true, |ui| {
                    ui.label(message(&self.strings.disk_conflict_body, "file", &name));
                });
                let mut answer = None;
                for (value, title, detail) in [
                    (
                        Answer::Compare,
                        "Compare versions",
                        "Lists the differences of each version and allows them to be merged.",
                    ),
                    (
                        Answer::Mine,
                        "Keep the editor version",
                        "Saves the text open in texterm and replaces the external changes.",
                    ),
                    (
                        Answer::Disk,
                        "Use the disk version",
                        "Loads the external version. Undo restores the text of the editor.",
                    ),
                ] {
                    if explained_choice(ui, &self.config, title, detail) {
                        answer = Some(value);
                    }
                }
                let footer = Footer {
                    cancel: "Decide later",
                    esc: true,
                    ..Default::default()
                }
                .modal_footer(ui, &self.config);
                answer.or((footer == Some(Choice::Cancel)).then_some(Answer::Later))
            },
        );
        let dismissed = modal.should_close().then_some(Answer::Later);
        let Some(answer) = modal.inner.or(dismissed) else {
            return;
        };
        self.disk_conflict = None;
        self.focus_editor = true;
        ctx.request_repaint();
        let Some(index) = self
            .buffers
            .iter()
            .position(|b| b.path.as_ref() == Some(&path))
        else {
            return;
        };
        match answer {
            Answer::Later => self.build_status = Some(self.strings.disk_changed.clone()),
            Answer::Compare => self.compare_with_disk(index),
            Answer::Mine => {
                self.disk_conflict = Some(DiskConflict {
                    path,
                    overwrite: true,
                });
                self.save(index);
            }
            Answer::Disk => {
                if let Err(error) = self.buffers[index].use_disk_version() {
                    self.report(&self.strings.open_error.clone(), &error.to_string());
                }
                self.tabstops = None;
                self.completion = None;
                self.reveal_cursor = true;
            }
        }
    }

    /// Uma janela que precisa manter o teclado e a rolagem longe do editor.
    pub(super) fn modal_open(&self) -> bool {
        self.settings.is_some()
            || self.info.is_some()
            || self.pending.is_some()
            || self.notices.is_some()
            || self.home.is_some()
            || self.image_conflict.is_some()
            || self.disk_conflict.is_some()
            || self.switch_prompt.is_some()
            || self.version_label.is_some()
            || self.versions.is_some()
            || self.diffs.discard.is_some()
            || self.collaboration.dialog.is_some()
            || self.finder.is_some()
            || self.themes.is_some()
            || self.tools.panel.is_some()
            || self.tree.edit.is_some()
            || self.tree.overwrite.is_some()
    }
}
