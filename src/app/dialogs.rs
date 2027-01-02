//! The questions that stop what was going to be done.
//!
//! The idea: closing, opening or changing with something unsaved becomes a pending
//! action; the question appears, and only the answer fulfills it. One at a time, in the
//! order of who may lose something. In: the pending action. Out: it is fulfilled or
//! forgotten.
use super::*;
use crate::i18n::tr;

/// The field where one types in a tab of the cheatsheets.
pub(super) fn focus_cheatsheet(tab: Action, ctx: &Context) {
    if tab == Action::WritingHelper {
        ui::tools::helper::focus(ctx);
    } else {
        ui::help_modals::focus_search(ctx);
    }
}

impl Texterm {
    pub(super) fn dirty_for(&self, pending: Pending) -> Option<usize> {
        match pending {
            Pending::CloseBuffer => self.active().dirty.then_some(self.active),
            Pending::CloseTab(i) => self.buffers.get(i).filter(|b| b.dirty).map(|_| i),
            Pending::Folder
            | Pending::Recovered
            | Pending::Join
            | Pending::ExitSession
            | Pending::Blank
            | Pending::Quit => self.buffers.iter().position(|buffer| buffer.dirty),
        }
    }

    /// Whether the pending action would lose the document.
    fn concerns(&self, pending: Pending, index: usize) -> bool {
        match pending {
            Pending::CloseBuffer => index == self.active,
            Pending::CloseTab(i) => index == i,
            _ => true,
        }
    }

    /// No folder, no PDF and, if nothing is left open, an empty document.
    fn leave_project(&mut self) {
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
        self.switch(0);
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
            Pending::Folder | Pending::Join | Pending::Recovered | Pending::Blank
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
        if self.collaboration.isolated()
            && !matches!(pending, Pending::CloseBuffer | Pending::CloseTab(_))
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
                self.collaboration.exit_guest();
                self.leave_project();
            }
            Pending::Blank => {
                for index in 0..self.buffers.len() {
                    if !self.discard_images(index) {
                        return;
                    }
                }
                self.remember_view();
                self.buffers.clear();
                self.collaboration.stop();
                self.leave_project();
                self.home = None;
                self.focus_editor = true;
            }
            Pending::Join => {
                if let Some(root) = self.collaboration.prepared_root() {
                    self.open_folder(root, true);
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
            Pending::CloseTab(index) => {
                if index == self.active {
                    self.finish(Pending::CloseBuffer, ctx);
                } else {
                    self.close_inactive_tab(index);
                }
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
        if self.naming.is_some() && self.pending.is_none() && self.notices.is_none() {
            self.naming_dialog(ctx);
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
        if self.notices.is_none() && self.pending.is_none() && self.missing_packages.is_some() {
            self.packages_dialog(ctx);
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
            if self.desktop.temporary.is_some() {
                self.temp_dialog(ctx);
                return;
            }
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
                let mut config = self.config.clone();
                let goal = finder.show(ctx, &mut config, &self.strings, has_folder);
                if config != self.config {
                    self.persist(config, ctx);
                }
                if let Some(goal) = goal {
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
        } else if self.suggesting.is_some() {
            self.suggest_dialog(ctx);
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
                self.tools.new_project = None;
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
                });
                Footer {
                    cancel: "Deny",
                    primary: "Allow",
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
                let mut enter = false;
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
                    ui.weak(tr("Paste the invite you received. The files come to a temporary folder, apart from your own projects."));
                    let [field, _] = ui::dialogs::invite_field(
                        ui,
                        &self.config,
                        &mut c.invite_input,
                        &mut self.invite_visible,
                    );
                    enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if !enter && ui.memory(|m| m.focused().is_none()) {
                        field.request_focus();
                    }
                }
                let choice = Footer {
                    cancel: "Close",
                    primary: if c.joining() { "" } else { "Join" },
                    ..Default::default()
                }
                .modal_footer(ui, &self.config);
                if (enter || choice == Some(Choice::Primary)) && c.begin_join().is_err() {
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
            // Resolves in a copy, and a recovery read halfway does not replace the
            // current editor if it fails.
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

    /// Opens this project to others, with the settings on the screen.
    pub(super) fn start_session(&mut self, ctx: &Context) {
        if self.asks_name(naming::After::Host) {
            return;
        }
        let draft = self.settings.as_ref().unwrap_or(&self.config).clone();
        if draft.display_name != self.config.display_name {
            let mut config = self.config.clone();
            config.display_name.clone_from(&draft.display_name);
            self.persist(config, ctx);
            if self.notices.is_some() {
                return;
            }
        }
        let is_clean = |b: &DocumentBuffer| !b.dirty && b.session_created_images.is_empty();
        let clean =
            self.build.is_none() && self.saving.is_empty() && self.buffers.iter().all(is_clean);
        self.collaboration
            .start(self.project.project_root.as_deref(), &draft, clean);
        if self.collaboration.running() {
            self.config.modules.set(Module::Collab, true);
            self.server_starting = true;
        }
    }

    fn settings_dialog(&mut self, ctx: &Context) {
        use ui::dialogs::HOST_WARNING;
        let Some(draft) = &mut self.settings else {
            return;
        };

        use crate::ui::settings_modal::{self, SettingsAction};
        let previous = (draft.window_backdrop, draft.transparent_surface());
        settings_modal::set_has_project(ctx, self.project.project_root.is_some());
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
        if previous != (draft.window_backdrop, draft.transparent_surface()) {
            ui::styles::backdrop::apply(draft);
        }
        if let Some(action) = action {
            match action {
                SettingsAction::StartServer => {
                    self.start_session(ctx);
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
                SettingsAction::StylesChanged => {
                    ui::styles::load(&mut self.config, true);
                    self.next_fonts = Some(crate::ui::fonts::load(ctx, &self.config));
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
        let mut switch = None;
        let mut insertion = None;
        let format = self.active().format();
        let helper_format = self.helper_format();
        let side = (ctx.viewport_rect().width() - 70.)
            .clamp(230., 760.)
            .min((ctx.viewport_rect().height() - 70.).max(230.));
        let modal = ui::help_modals::modal(Id::new("cheatsheets"))
            .frame(
                ui::styles::active(&self.config)
                    .modal_frame(&ctx.global_style(), crate::theme::palette(&self.config)),
            )
            .show(ctx, |ui| {
                ui.set_width(side);
                ui.set_height(side);
                let top = ui.cursor().top();
                let palette = crate::theme::palette(&self.config);
                ui::dialogs::modal_head(ui, &self.config, &self.strings.cheatsheets, |_| ());
                ui::widgets::tab_bar(ui, palette, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        for (tab, label) in [
                            (Action::SnippetRef, self.strings.snippets_tab.as_str()),
                            (Action::KeyRef, self.strings.keybindings_tab.as_str()),
                            (Action::PdfRef, self.strings.interface_pdf_tab.as_str()),
                            (Action::WritingHelper, crate::i18n::tr("Writing helper")),
                        ] {
                            if ui::widgets::tab(ui, palette, label, action == tab).clicked() {
                                switch = Some(tab);
                            }
                        }
                    });
                });
                ui.add_space(4.);
                if action == Action::WritingHelper {
                    let height = (side - (ui.cursor().top() - top)).max(0.);
                    insertion = self.tools.helper.contents(
                        ui,
                        &self.config,
                        &self.strings,
                        helper_format,
                        height,
                    );
                    return;
                }
                ui::help_modals::search(ui);
                ui.add_space(4.);
                let height = (side - (ui.cursor().top() - top)).max(0.);
                egui::ScrollArea::vertical()
                    .max_height(height)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        // A search looks at all the sheets, whichever is open.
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
                            ui::pdf_cheatsheet_modal::show(
                                ui,
                                &self.strings,
                                &self.bindings,
                                false,
                            );
                        }
                        if is_shown(Action::SnippetRef) {
                            ui::snippets_modal::show(ui, &self.strings, &self.snippets, format);
                        }
                        if is_search && ui.cursor().top() - top < self.config.ui_font_size * 2. {
                            ui.weak(crate::i18n::tr("Nothing found"));
                        }
                    });
            });
        if let Some(insertion) = insertion {
            self.info = None;
            self.focus_editor = true;
            ui::help_modals::forget_search(ctx);
            self.insert(insertion);
        } else if let Some(tab) = switch {
            self.info = Some(tab);
            self.cheatsheet = tab;
            focus_cheatsheet(tab, ctx);
            ctx.request_repaint();
        } else if modal.should_close() {
            self.info = None;
            ui::help_modals::forget_search(ctx);
            self.focus_editor = !self.restore_pdf_focus;
            ctx.request_repaint();
        }
    }

    /// Nothing is downloaded before this answer, unless the person chose so for good.
    fn packages_dialog(&mut self, ctx: &Context) {
        use ui::dialogs::*;
        let Some(missing) = &mut self.missing_packages else {
            return;
        };
        let title = "Download LaTeX packages?";
        let modal = modal_shell(ctx, &self.config, "latex-packages", title, |ui| {
            ui.label(tr(
                "The document uses packages that are not on this computer:",
            ));
            dot_list(ui, missing.names.iter().cloned());
            let text = match missing.size {
                Some(bytes) => message(
                    tr("They take {size}, plus what they need in turn."),
                    "size",
                    &super::build::weight(bytes),
                ),
                None => tr("The size of each one appears during the download. The first download also brings the list of packages of TeX Live, with about 2 MB.").to_owned(),
            };
            ui.add(egui::Label::new(RichText::new(text).weak()).wrap());
            ui::widgets::toggle(ui, "Always download without asking", &mut missing.is_always);
            Footer {
                cancel: "Not now",
                primary: "Download and compile",
                ..Default::default()
            }
            .modal_footer(ui, &self.config)
            .map(|choice| choice == Choice::Primary)
        });
        let answer = modal.inner.or(modal.should_close().then_some(false));
        if let Some(is_accepted) = answer
            && let Some(missing) = self.missing_packages.take()
        {
            self.focus_editor = true;
            if !is_accepted {
                return;
            }
            if missing.is_always {
                let mut config = self.config.clone();
                config.latex_downloads = "always".into();
                self.persist(config, ctx);
            }
            self.may_download = true;
            self.run_recipe(ctx, missing.path, missing.mode, None, false);
            self.may_download = false;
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
        match modal.inner.or_else(|| modal.should_close().then_some(2)) {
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
                self.discard_on_stop = self.collaboration.running()
                    && !matches!(pending, Pending::CloseBuffer | Pending::CloseTab(_));
                self.finish(pending, ctx);
            }
            Some(2) => {
                if matches!(pending, Pending::Join) {
                    self.collaboration.cancel_join();
                }
                self.tools.new_project = None;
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

    /// The first screen, over the document, and what was asked in it.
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
            Go::Blank => self.request(Pending::Blank, ctx),
            Go::TempFile => self.action(Action::TempFile, ctx),
            Go::File(path) => {
                self.open_project_file(path);
            }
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

    /// Opens a folder as the menu does, after asking about the unsaved text.
    pub(super) fn open_project(&mut self, folder: PathBuf, ctx: &Context) {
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

    /// A window that needs to keep the keyboard and the scrolling away from the editor.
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
            || self.naming.is_some()
            || self.suggesting.is_some()
            || self.collaboration.dialog.is_some()
            || self.finder.is_some()
            || self.themes.is_some()
            || self.desktop.temporary.is_some()
            || self.tools.panel.is_some()
            || self.tree.edit.is_some()
            || self.tree.overwrite.is_some()
    }
}
