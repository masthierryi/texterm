//! Comparing with the disk or with Git, and taking the result to the document.
//!
//! The idea: another program changed the file and there is unsaved text; instead of
//! asking which of the two to lose, both are shown and merged. In: a document in
//! conflict. Out: the merged text, as an edit that can be undone.
use super::*;
use crate::integrations::git::{Comparison, Job, Visit};
use ui::diff_view::{Action as DiffAction, Source};

impl Texterm {
    /// Opens the unsaved text of a document against its file.
    pub(super) fn compare_with_disk(&mut self, index: usize) {
        let buffer = &self.buffers[index];
        let Some(path) = buffer.path.clone() else {
            return;
        };
        let disk = match fs::read(&path) {
            Ok(disk) => disk,
            Err(e) => return self.report(&self.strings.open_error.clone(), &e.to_string()),
        };
        let name = path.to_string_lossy();
        // The origin tells one state of the file from another.
        let source = format!("disk {}", crate::files::sha256_hex(&disk));
        let document = crate::diff::DiffDocument::disk(
            &name,
            source,
            &buffer.saved_text().to_string(),
            &disk,
            &buffer.rope().to_string(),
        );
        self.diffs
            .remove(|v| matches!(v.source, Source::Disk) && v.document.relative_path == name);
        self.diffs.open(document, Source::Disk);
    }

    /// Writes what was combined in a comparison with the disk.
    pub(super) fn join_with_disk(&mut self, view: usize) {
        let document = &self.diffs.views[view].document;
        let path = PathBuf::from(&document.relative_path);
        let index = self
            .buffers
            .iter()
            .position(|b| b.path.as_ref() == Some(&path));
        let (Some(index), Ok(merged)) = (index, document.resolve()) else {
            return;
        };
        let disk = match fs::read_to_string(&path) {
            Ok(disk) => disk,
            Err(e) => return self.report(&self.strings.open_error.clone(), &e.to_string()),
        };
        let source = format!("disk {}", crate::files::sha256_hex(disk.as_bytes()));
        if source != document.source_ref {
            // It changed once more while the comparison was open.
            self.compare_with_disk(index);
            self.notices = Some("The file changed again. Here is the new comparison.".into());
            return;
        }
        self.diffs.close(view);
        self.buffers[index].merge_disk(&disk, &merged);
        self.tabstops = None;
        self.completion = None;
        self.switch(index);
        self.save(index);
    }

    pub(super) fn close_diff(&mut self, index: usize) {
        if self.diffs.request_close(index) {
            self.discard_diff(index);
        }
    }

    pub(super) fn confirm_discard(&mut self, ctx: &Context) {
        let Some(i) = self.diffs.discard else { return };
        use crate::ui::dialogs::*;
        let modal = modal_shell(
            ctx,
            &self.config,
            "discard_diff",
            "Discard unapplied resolutions?",
            |ui| {
                modal_callout(ui, &self.config, true, |ui| {
                    ui.add(
                        egui::Label::new(crate::privacy::shown(
                            &self.diffs.views[i].document.relative_path,
                        ))
                        .wrap(),
                    );
                });
                Footer {
                    danger: "Discard",
                    cancel: "Keep editing",
                    ..Default::default()
                }
                .modal_footer(ui, &self.config)
                .map(|a| a == Choice::Danger)
            },
        );
        if let Some(discard) = modal
            .inner
            .or_else(|| modal.should_close().then_some(false))
        {
            self.diffs.discard = None;
            if discard {
                self.discard_diff(i);
            }
        }
    }

    fn discard_diff(&mut self, index: usize) {
        let session = matches!(self.diffs.views[index].source, Source::Session);
        self.diffs.close(index);
        if session
            && !self
                .diffs
                .views
                .iter()
                .any(|v| matches!(v.source, Source::Session))
        {
            self.collaboration.session_chooser();
        }
        self.focus_editor = self.diffs.active.is_none();
    }

    fn visit_git(&mut self, path: String, visit: Visit) {
        if let Visit::Edge(forward) = visit
            && let Some(i) = self.diffs.views.iter().position(|v| {
                matches!(v.source, Source::Git(_)) && v.document.relative_path == path
            })
        {
            self.diffs.active = Some(i);
            self.diffs.views[i].edge(forward);
            return;
        }
        self.diffs.queued = Some((path, visit));
    }

    pub(super) fn step_diff(&mut self, i: usize, forward: bool) {
        let view = &mut self.diffs.views[i];
        if view.step(forward) {
            return;
        }
        let paths: Vec<_> = match view.source {
            Source::GitSnapshot(_) | Source::History(_) | Source::Disk | Source::Proposal(_) => {
                vec![]
            }
            Source::Git(_) => self
                .git
                .as_ref()
                .and_then(|g| g.repo.as_ref())
                .into_iter()
                .flat_map(|repo| repo.conflicts().map(|f| f.path.clone()))
                .collect(),
            Source::Session => self.collaboration.session_conflicts(),
        };
        let Some(n) = paths
            .iter()
            .position(|p| p == &view.document.relative_path)
            .filter(|_| paths.len() > 1)
        else {
            view.edge(forward);
            return;
        };
        let next = if forward { n + 1 } else { n + paths.len() - 1 } % paths.len();
        let path = paths[next].clone();
        if matches!(view.source, Source::Git(_)) {
            self.visit_git(path, Visit::Edge(forward));
        } else {
            self.collaboration.open_session_diff(path);
            self.open_session_view(Some(forward));
        }
    }

    fn open_session_view(&mut self, edge: Option<bool>) {
        if let Some((doc, disk)) = self.collaboration.take_session_diff() {
            self.diffs.open(doc, Source::Session);
            let view = &mut self.diffs.views[self.diffs.active.unwrap()];
            if view.disk.is_empty() {
                view.disk = disk;
            } else if view.disk != disk {
                view.stale = true;
            }
            if let Some(forward) = edge {
                view.edge(forward);
            }
        }
    }

    pub(super) fn poll_diffs(&mut self, ctx: &Context) {
        let focused = ctx.input(|input| input.focused);
        let mut recheck = focused && !self.diffs.focused;
        self.diffs.focused = focused;
        let mut advance = None;
        if let Some(git) = &mut self.git {
            recheck |= std::mem::take(&mut git.status_updated);
            if let Some((doc, staged)) = git.checked.take() {
                self.diffs.open(*doc, Source::GitSnapshot(staged));
                if self.info == Some(Action::Git) {
                    self.info = None;
                    git.close_panel();
                }
            }
            if let Some((mut plan, visit)) = git.comparison.take() {
                if let Some(repo) = &git.repo
                    && !repo.remote.is_empty()
                {
                    plan.document.right_label = format!("Remote ({})", repo.remote);
                }
                if visit == Visit::Reload {
                    if let Some(view) = self.diffs.views.iter_mut().find(|v| {
                        v.document.source_ref == plan.document.source_ref
                            && v.document.relative_path == plan.document.relative_path
                    }) {
                        view.replace(plan.document, vec![plan.revision.disk()]);
                        view.source = Source::Git(Box::new(plan.revision));
                    }
                } else {
                    self.diffs
                        .open(plan.document, Source::Git(Box::new(plan.revision)));
                    if let Visit::Edge(forward) = visit {
                        self.diffs.views[self.diffs.active.unwrap()].edge(forward);
                    }
                }
                if self.info == Some(Action::Git) {
                    self.info = None;
                    git.close_panel();
                }
            }
            if let Some(resolved) = git.resolved.take() {
                self.diffs.remove(|view| {
                    matches!(view.source, Source::Git(_))
                        && resolved
                            .as_ref()
                            .is_none_or(|p| p == &view.document.relative_path)
                });
                if let Some(path) = resolved
                    && let Some(repo) = &git.repo
                {
                    advance = repo
                        .conflicts()
                        .find(|f| f.path > path)
                        .or_else(|| repo.conflicts().next())
                        .map(|f| f.path.clone());
                    if advance.is_none() {
                        git.last = Some(Ok("All conflicts resolved"));
                    }
                }
            }
        }
        if let Some(path) = advance {
            self.visit_git(path, Visit::Edge(true));
        }
        if let Some(git) = self.git.as_mut().filter(|g| !g.busy())
            && let Some((path, visit)) = self.diffs.queued.take()
        {
            git.start(
                ctx,
                &self.strings,
                Job::Compare(path, visit),
                Default::default(),
            );
        }
        let applied = self.collaboration.take_applied();
        if let Some((path, last)) = &applied {
            self.diffs.remove(|v| {
                matches!(v.source, Source::Session) && v.document.relative_path == *path
            });
            if *last && let Some(git) = &mut self.git {
                git.last = Some(Ok("All conflicts resolved"));
            }
        }
        self.open_session_view(applied.map(|_| true));
        if !self.collaboration.copy_busy() {
            self.diffs.remove(|v| matches!(v.source, Source::Session));
        }
        if recheck {
            self.diffs.recheck();
        }
    }

    pub(super) fn conflict_banner(&mut self, ui: &mut Ui) {
        let Some(path) = self
            .active()
            .path
            .as_deref()
            .filter(|p| crate::project::compiles(p))
        else {
            return;
        };
        let session = self.collaboration.session_conflict(path);
        let git_path = self
            .git
            .as_ref()
            .and_then(|g| g.repo.as_ref())
            .and_then(|repo| {
                let normalized = |p: &Path| {
                    p.to_string_lossy()
                        .replace('\\', "/")
                        .trim_start_matches("//?/")
                        .to_owned()
                };
                let active = normalized(path);
                repo.conflicts()
                    .find(|f| {
                        let target = normalized(&repo.root.join(&f.path));
                        active == target || cfg!(windows) && active.eq_ignore_ascii_case(&target)
                    })
                    .map(|f| f.path.clone())
            });
        if session.is_none() && git_path.is_none() {
            return;
        }
        ui.horizontal_wrapped(|ui| {
            ui.colored_label(
                crate::theme::palette(&self.config).warning,
                "Unresolved conflict ·",
            );
            if ui
                .add_enabled_ui(
                    session.is_some() || self.git.as_ref().is_some_and(|g| !g.busy()),
                    |ui| ui::widgets::tool_text(ui, &self.config, "Open Diff"),
                )
                .inner
                .clicked()
            {
                if let Some(name) = session {
                    self.collaboration.open_session_diff(name);
                } else if let Some(path) = git_path {
                    let access = self.git_access();
                    if let Some(git) = &mut self.git {
                        git.start(
                            ui.ctx(),
                            &self.strings,
                            Job::Compare(path, Visit::Focus),
                            access,
                        );
                    }
                }
                ui.ctx().request_repaint();
            }
        });
    }

    pub(super) fn diff_pane(&mut self, ui: &mut Ui) {
        let Some(i) = self.diffs.active else {
            return;
        };
        if self.follow_suggestion(i) {
            ui.ctx().request_repaint();
            return;
        }
        let access = self.git_access();
        let is_locked = self.is_locked_thread();
        let is_current = match &self.diffs.views[i].source {
            Source::Proposal(base) => self.is_current(base),
            _ => true,
        };
        let view = &mut self.diffs.views[i];
        let blocked = match &view.source {
            Source::Git(_) => match &self.git {
                Some(g) if self.config.has(Module::Git) => {
                    if let Some(Err(error)) = &g.last {
                        let color = crate::theme::palette(&self.config).error;
                        ui.colored_label(color, crate::privacy::message(error));
                    }
                    g.blocked(&access).or_else(|| {
                        if g.busy() {
                            Some("Waiting for Git…")
                        } else if access.dirty {
                            Some("Save edited buffers before resolving.")
                        } else if !g.repo.as_ref().is_some_and(|r| r.merging) {
                            Some("There is no merge in progress.")
                        } else {
                            None
                        }
                    })
                }
                _ => Some("Enable Git before resolving."),
            },
            Source::History(r) => {
                if self.project.project_root.as_ref() != Some(&r.root)
                    || access.guest
                    || access.hosting
                    || !self.saving.is_empty()
                {
                    Some(
                        "Restore requires this project to be open locally with no saves in progress.",
                    )
                } else {
                    None
                }
            }
            Source::Proposal(_) if is_locked => {
                Some("Only who can write in this file answers its suggestions.")
            }
            Source::Proposal(_) if !is_current => {
                Some("The text changed. Open the suggestion again from the conversation.")
            }
            Source::GitSnapshot(_) | Source::Session | Source::Disk | Source::Proposal(_) => None,
        };
        let Some(action) = view.show(ui, &self.config, blocked) else {
            return;
        };
        ui.ctx().request_repaint();
        if let DiffAction::Step(forward) = action {
            self.step_diff(i, forward);
            return;
        }
        if matches!(action, DiffAction::Reload) {
            let name = view.document.relative_path.clone();
            match &mut view.source {
                Source::GitSnapshot(_) | Source::Disk | Source::Proposal(_) => {}
                Source::Git(_) => self.visit_git(name, Visit::Reload),
                Source::History(review) => match review.reload(&name, &self.buffers) {
                    Ok(doc) => {
                        let disk = review.disk_revision();
                        view.replace(doc, vec![disk]);
                    }
                    Err(e) => self.notices = Some(e.to_string()),
                },
                Source::Session => match self.collaboration.reload_session_diff(&name) {
                    Ok(()) => {
                        if let Some((doc, disk)) = self.collaboration.take_session_diff() {
                            view.replace(doc, disk);
                        }
                    }
                    Err(e) => self.notices = Some(e.to_string()),
                },
            }
            return;
        }
        view.recheck();
        if view.stale {
            return;
        }
        let doc = &view.document;
        match (&view.source, action) {
            (Source::Git(revision), action @ (DiffAction::Apply | DiffAction::Abort)) => {
                let job = if matches!(action, DiffAction::Abort) {
                    Job::Abort
                } else {
                    Job::Resolve(Box::new(Comparison {
                        document: doc.clone(),
                        revision: *revision.clone(),
                    }))
                };
                if let Some(git) = &mut self.git {
                    git.start(ui.ctx(), &self.strings, job, access);
                }
            }
            (Source::History(review), DiffAction::Restore(hunk)) => {
                match review.restore(doc, hunk, &mut self.buffers) {
                    Ok(()) => {
                        self.diffs.close(i);
                        let _ = self.project.refresh();
                        self.tabstops = None;
                        self.completion = None;
                        self.reveal_cursor = true;
                        self.focus_editor = true;
                        if let Some(g) = &mut self.git {
                            g.refresh = true;
                        }
                    }
                    Err(e) => self.notices = Some(e.to_string()),
                }
            }
            (Source::Disk, DiffAction::Apply) => self.join_with_disk(i),
            (Source::Proposal(_), DiffAction::Apply) => self.accept_proposal(i),
            (Source::Proposal(_), DiffAction::Abort) => self.close_diff(i),
            (Source::Proposal(_), DiffAction::Refuse) => self.refuse_suggestion(),
            (Source::Proposal(_), DiffAction::Another(forward)) => {
                self.another_suggestion(forward);
            }
            (Source::Session, DiffAction::Apply) => {
                match self.collaboration.apply_session_diff(doc) {
                    Ok(()) => (),
                    Err(e) => self.notices = Some(e),
                }
            }
            _ => {}
        }
    }
}
