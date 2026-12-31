//! The session seen by the program: what changes when one hosts or joins.
//!
//! The idea: the documents are the same and only start to listen to the others; what is
//! different (who compiles, who saves, who may replace a file) is all here. In: the
//! events of the session. Out: documents and files up to date.
use super::*;

impl Texterm {
    pub(super) fn git_access(&self) -> crate::integrations::git::Access {
        crate::integrations::git::Access {
            guest: self.collaboration.guest(),
            hosting: self.collaboration.running() || self.collaboration.copy_busy(),
            dirty: self.buffers.iter().any(|b| b.dirty) || !self.saving.is_empty(),
            main: self.build_path(),
        }
    }

    pub(super) fn session_git_root(&self) -> Option<PathBuf> {
        if !self.config.git_sync_on_session_end || self.git.is_none() {
            return None;
        }
        let root = self.collaboration.host_root()?;
        crate::integrations::git::is_worktree(root, &self.strings).then(|| root.to_owned())
    }

    pub(super) fn review_session_sync(&mut self, root: &Path, ctx: &Context) {
        if self.project.project_root.as_deref() != Some(root)
            || self.collaboration.running()
            || self.collaboration.copy_busy()
        {
            self.cancel_sync_switch();
            self.notices = Some("Git Sync skipped. Reopen the original project first.".into());
            return;
        }
        if let Some(git) = &mut self.git {
            git.open_session_sync(root);
            self.deferred_saves = self
                .buffers
                .iter()
                .filter(|b| b.dirty)
                .map(|b| b.rope().clone())
                .collect();
            self.saving.retain(|job| {
                !self
                    .deferred_saves
                    .iter()
                    .any(|rope| rope.is_instance(&job.rope))
            });
            self.collaboration.dialog = None;
            ctx.request_repaint();
        }
    }

    pub(super) fn session_files(&self) -> Vec<String> {
        let root = self
            .git
            .as_ref()
            .and_then(|g| g.repo.as_ref())
            .and_then(|r| r.root.canonicalize().ok());
        self.buffers
            .iter()
            .filter(|b| b.dirty)
            .map(|b| {
                let Some(path) = &b.path else {
                    return self.strings.untitled.clone();
                };
                let path = path.canonicalize().unwrap_or_else(|_| path.clone());
                root.as_ref()
                    .and_then(|root| path.strip_prefix(root).ok())
                    .map_or_else(|| crate::privacy::shown(&path), crate::privacy::shown)
                    .replace('\\', "/")
            })
            .collect()
    }

    pub(super) fn poll_session_sync(&mut self) {
        if !self.git.as_ref().is_some_and(|g| g.session_ready()) {
            return;
        }
        let files = self.session_files();
        if self.git.as_mut().unwrap().show_session_review(files) {
            self.info = Some(Action::Git);
        } else if self.buffers.iter().any(|b| b.dirty) {
            self.cancel_sync_switch();
        }
    }

    pub(super) fn save_session_files(&mut self) -> io::Result<()> {
        use crate::files::{paths::confined_path, publish_checked, sha256_hex};
        let git = self.git.as_ref().ok_or(io::ErrorKind::NotConnected)?;
        let repo = git.repo.as_ref().ok_or(io::ErrorKind::NotConnected)?;
        if !self.saving.is_empty() || self.session_files() != git.session_files {
            return Err(io::Error::other(
                "Edited tabs changed. Review the files again.",
            ));
        }
        let root = self
            .project
            .project_root
            .as_deref()
            .ok_or(io::ErrorKind::NotFound)?;
        let _lease = self.git_access().lease(root).map_err(io::Error::other)?;
        let project = root.canonicalize()?;
        let mut staged = Vec::new();
        for ((i, b), name) in self
            .buffers
            .iter()
            .enumerate()
            .filter(|(_, b)| b.dirty)
            .zip(&git.session_files)
        {
            let path = confined_path(&repo.root, Path::new(name))?;
            if b.kind != BufferKind::Document
                || b.review_snapshot
                || !path.starts_with(&project)
                || b.path
                    .as_ref()
                    .is_none_or(|p| p.canonicalize().ok().as_ref() != Some(&path))
                || b.saved_text() != fs::read_to_string(&path)?.as_str()
            {
                return Err(io::Error::other(format!(
                    "Cannot safely save {name}. Review this tab before syncing."
                )));
            }
            let temp = crate::files::stage_file(&path, |f| b.rope().write_to(f))?;
            staged.push((
                i,
                path,
                temp,
                sha256_hex(b.saved_text().to_string().as_bytes()),
            ));
        }
        for (i, path, temp, expected) in staged {
            publish_checked(&path, Some(temp), Some(&expected))?;
            let original = self.buffers[i].path.clone().unwrap();
            self.buffers[i].finish_save(original)?;
        }
        if let Some(recovery) = &mut self.recovery {
            recovery.update(&self.buffers, true)?;
        }
        self.diffs.recheck();
        Ok(())
    }

    pub(super) fn cancel_sync_switch(&mut self) {
        if let Some(action) = self.after_sync.take() {
            if matches!(action, Pending::Join) {
                self.collaboration.cancel_join();
            }
            self.tools.new_project = None;
        }
    }

    pub(super) fn end_host(&mut self, sync: bool, ctx: &Context) {
        if self.collaboration.host_root().is_none() {
            return;
        }
        let root = if sync { self.session_git_root() } else { None };
        if self.collaboration.isolated() {
            self.sync_after_copy = root;
            self.collaboration.stop();
            return;
        }
        self.collaboration
            .sync_buffers(&mut self.buffers, self.active, &mut self.tabstops);
        if !std::mem::take(&mut self.discard_on_stop) {
            for i in 0..self.buffers.len() {
                if self.buffers[i].shared_id().is_some() && !self.write_buffer(i, false) {
                    self.cancel_sync_switch();
                    self.after_merge = None;
                    return;
                }
            }
        }
        if let Err(error) = self.collaboration.stop_host() {
            self.cancel_sync_switch();
            self.after_merge = None;
            self.notices = Some(format!("Server shutdown failed. Git Sync skipped. {error}"));
            return;
        }
        if let Some(root) = root {
            self.review_session_sync(&root, ctx);
        } else if let Some(action) = self.after_merge.take() {
            self.finish(action, ctx);
        } else {
            self.cancel_sync_switch();
        }
    }

    pub(super) fn poll_session_copy(&mut self, ctx: &Context) {
        if let Some(recovered) = self.collaboration.take_recovered() {
            self.recovered(recovered, ctx);
            return;
        }
        if let Some(original) = self.collaboration.take_reopen() {
            // Only the shared documents belong to the server. The other drafts go through
            // the change from the copy to the original without being written.
            let mut drafts = Vec::new();
            if self.sync_after_copy.is_some() {
                for b in &mut self.buffers {
                    if b.dirty {
                        let mut draft = std::mem::replace(
                            b,
                            DocumentBuffer::new(None, BufferKind::Document, ""),
                        );
                        if let Some(root) = &self.project.project_root
                            && let Some(relative) =
                                draft.path.as_ref().and_then(|p| p.strip_prefix(root).ok())
                        {
                            draft.path = Some(original.join(relative));
                        }
                        drafts.push(draft);
                    }
                }
            }
            self.open_folder(original, false);
            for draft in drafts {
                if let Some(b) = self
                    .buffers
                    .iter_mut()
                    .find(|b| b.path == draft.path && draft.path.is_some())
                {
                    *b = draft;
                } else {
                    self.buffers.push(draft);
                }
            }
            if let Some(root) = self.sync_after_copy.take() {
                if self.collaboration.clean_writeback() {
                    self.review_session_sync(&root, ctx);
                } else {
                    self.cancel_sync_switch();
                    self.build_status = Some(
                        "Git Sync skipped due to write-back conflicts or incomplete recovery."
                            .into(),
                    );
                }
            }
            if let Some(action) = self.after_merge.take() {
                self.finish(action, ctx);
            }
            return;
        }
        let root = self.project.project_root.as_deref();
        if self.collaboration.stop_requested {
            if let Some(build) = &self.build {
                build.control.cancel();
                return;
            }
            let entered = root.is_some_and(|p| self.collaboration.is_copy(p));
            if entered && !std::mem::take(&mut self.discard_on_stop) {
                // First drains what Yrs has in the queue. Waits for the confirmation of
                // SAVE of each open replica before closing its connection.
                self.collaboration
                    .sync_buffers(&mut self.buffers, self.active, &mut self.tabstops);
                for index in 0..self.buffers.len() {
                    let b = &self.buffers[index];
                    let shared = b.shared_id().is_some()
                        && b.path
                            .as_deref()
                            .is_some_and(|p| self.collaboration.owns(p));
                    if (shared || b.dirty && self.sync_after_copy.is_none())
                        && !self.write_buffer(index, false)
                    {
                        self.collaboration.stop_requested = false;
                        self.after_merge = None;
                        self.sync_after_copy = None;
                        self.cancel_sync_switch();
                        return;
                    }
                }
            }
            self.queued_compile = None;
            self.collaboration.finish_copy(entered);
            if !entered {
                self.sync_after_copy = None;
                self.cancel_sync_switch();
            }
            if !entered && let Some(action) = self.after_merge.take() {
                self.finish(action, ctx);
            }
        } else if let Some(copy) = self.collaboration.copy_to_open(root) {
            if self
                .buffers
                .iter()
                .any(|b| b.dirty || !b.session_created_images.is_empty())
            {
                self.collaboration.finish_copy(false);
                self.notices = Some("Save edits before switching to the session copy.".into());
            } else {
                self.collaboration.git_available = self
                    .collaboration
                    .host_root()
                    .is_some_and(|p| crate::integrations::git::is_worktree(p, &self.strings));
                self.open_folder(copy, false);
            }
        }
    }

    pub(super) fn open_recovered_sources(
        &mut self,
        recovered: crate::collab::isolation::Recovered,
    ) {
        let Some(root) = self
            .project
            .project_root
            .clone()
            .filter(|p| crate::files::paths::same_source(p, &recovered.root))
        else {
            return;
        };
        self.home = None;
        let count = recovered.written;
        let plural = if count == 1 { "" } else { "s" };
        self.build_status = Some(format!(
            "Recovered {count} file{plural} from the isolated session"
        ));
        for relative in recovered.sources {
            // Checks again after any question about unsaved text. Never follows a link
            // put in the place.
            if let Ok(path) = crate::files::paths::confined_path(&root, &relative)
                && path.is_file()
                && self.tex_buffer_index(&path).is_none()
            {
                self.open_project_file(root.join(relative));
                if !self.config.enable_editor_tabs {
                    break;
                }
            }
        }
        if let Some(git) = &mut self.git {
            git.refresh = true;
        }
    }

    pub(super) fn recovered(
        &mut self,
        recovered: crate::collab::isolation::Recovered,
        ctx: &Context,
    ) {
        if let Some(current) = self.project.project_root.as_ref()
            && crate::files::paths::same_source(current, &recovered.root)
        {
            let paths = self
                .buffers
                .iter()
                .filter_map(|b| b.path.clone())
                .filter(|p| p.starts_with(current))
                .collect();
            self.reload_sources(&paths);
            if let Err(e) = self.project.refresh() {
                self.notices = Some(e.to_string());
            }
            self.resolve_document();
            self.open_recovered_sources(recovered);
        } else {
            self.recovered_project = Some(recovered);
            self.request(Pending::Recovered, ctx);
        }
        ctx.request_repaint();
    }

    /// Receives what the session sent and tells who is not looking. The idea: it draws
    /// nothing, and so it also runs with the window minimized.
    pub(super) fn hear_session(&mut self, ctx: &Context) {
        let previous_error = self.collaboration.error;
        let lines = self.collaboration.unread();
        let comments = self.session_chat.unread_news;
        self.collaboration
            .poll(ctx, self.project.project_root.as_deref());
        if let Some(error) = self.collaboration.error
            && previous_error != Some(error)
        {
            self.notices = Some(error.to_owned());
        }
        let Some((presence, me)) = self.collaboration.conversation() else {
            return;
        };
        self.session_chat.watch(&self.buffers, &me);
        let lines = presence.unread.saturating_sub(lines);
        let comments = self.session_chat.unread_news.saturating_sub(comments);
        let is_focused = ctx.input(|i| i.raw.focused);
        if lines + comments == 0 || (is_focused && self.session_chat.open) {
            return;
        }
        let of_others = presence.chat.iter().rev().filter(|line| !line.is_mine);
        let texts = of_others.map(|line| &line.chat).take(lines);
        let news = self.session_chat.news.iter().rev();
        let mut texts = texts.chain(news.map(|(_, _, text)| text).take(comments));
        if !is_focused && texts.any(|text| crate::collab::awareness::mentions(text, &me)) {
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(
                egui::UserAttentionType::Informational,
            ));
        }
        self.sound(crate::sounds::Sound::News);
    }

    /// Applies what the session sent.
    pub(super) fn poll_session(&mut self, ctx: &Context) {
        if !self.config.has(Module::Collab) {
            self.collaboration.stop();
        }
        if std::mem::take(&mut self.collaboration.end_requested) {
            self.end_host(true, ctx);
        }
        self.hear_session(ctx);
        let file =
            self.session_chat
                .show(ctx, &self.config, &mut self.collaboration, &self.project);
        if let Some(path) = file {
            self.project_request(Request::Open(path));
        }
        // The server is up: the settings are done, and the conversation has the invite.
        self.server_starting &= self.collaboration.running();
        if self.server_starting && self.collaboration.invite().is_some() {
            self.server_starting = false;
            if let Some(draft) = self.settings.take() {
                self.persist(draft, ctx);
            }
            self.session_chat.open = true;
            self.session_chat.focus = true;
        }
        self.poll_session_copy(ctx);
        self.tree.collaboration(
            self.collaboration.running(),
            self.collaboration.tree_online(),
        );
        if let Some(changes) = self.collaboration.take_changes() {
            for change in changes {
                self.viewer.change(&change.old, change.new.as_deref());
                if self.project.manual_main_tex.as_ref() == Some(&change.old) {
                    self.project.manual_main_tex = change.new.clone();
                }
                for b in &mut self.buffers {
                    if b.path.as_ref() == Some(&change.old) {
                        b.path = change.new.clone();
                        if b.path.is_none() {
                            b.detach_shared_text();
                            b.dirty = true;
                        }
                    }
                }
            }
            if let Err(e) = self.project.refresh() {
                self.report(&self.strings.project_error.clone(), &e.to_string());
            }
            self.resolve_document();
        }
        if let Some(main) = self.collaboration.take_pdf() {
            if let Some(warning) = self.collaboration.sync_warning.take() {
                self.notices = Some(warning);
            }
            self.project.main_tex = Some(main.clone());
            self.revision = crate::compiler::build_state::Revision::open(&main);
            self.sync_index = None;
            self.viewer.selected = None;
            self.show_pdf = self.config.has(Module::Pdf);
            if let Some(pdf) = &mut self.pdf {
                pdf.reload();
            }
        }
        if std::mem::take(&mut self.collaboration.asset_reload)
            && let Some(pdf) = &mut self.pdf
        {
            pdf.reload();
        }
        if self.collaboration.join_ready(ctx) {
            self.request(Pending::Join, ctx);
        }
    }
}
