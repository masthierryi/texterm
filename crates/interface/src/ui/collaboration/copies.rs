//! The screens of the working copy of a session: check before, join after.
//!
//! The idea: everything that reads the disk runs off the screen, because a project may
//! have thousands of files; the screen only shows the report and asks what is in doubt.
//! In: the project. Out: the copy ready or the choices of the merge.
use super::*;
use crate::collab::isolation::{self, Conflict, Decisions, MergeReport, Preflight};
use crate::diff::{DiffDocument, Resolution};
use crate::i18n::tr;

#[derive(Default)]
pub(super) struct Copies {
    pub preflight: Option<(Preflight, tokio::sync::oneshot::Sender<bool>)>,
    pending: Vec<PathBuf>,
    review: Option<Review>,
    recovered: Option<isolation::Recovered>,
    reopen: Option<PathBuf>,
    clean_writeback: bool,
    applied: Option<(String, bool)>,
}

struct Review {
    dir: PathBuf,
    original: Option<PathBuf>,
    worker: Option<mpsc::Receiver<io::Result<MergeReport>>>,
    conflicts: Vec<Conflict>,
    choices: Decisions,
    open: Option<String>,
    chooser: bool,
    recovered: Option<isolation::Recovered>,
    written: usize,
    sources: Vec<PathBuf>,
    recovering: bool,
    error: Option<String>,
    discard: bool,
    initial_writeback: bool,
    applied: Option<(String, bool)>,
}

impl Review {
    fn new(dir: PathBuf) -> Self {
        Self {
            original: isolation::original(&dir).ok(),
            dir,
            worker: None,
            conflicts: vec![],
            choices: vec![],
            open: None,
            chooser: false,
            recovered: None,
            written: 0,
            sources: vec![],
            recovering: false,
            error: None,
            initial_writeback: false,
            applied: None,
            discard: false,
        }
    }
    fn run(&mut self, discard: bool) {
        self.initial_writeback = false;
        self.after_shutdown(discard, || Ok(()));
    }
    fn after_shutdown(
        &mut self,
        discard: bool,
        wait: impl FnOnce() -> io::Result<()> + Send + 'static,
    ) {
        let (tx, rx) = mpsc::channel();
        let dir = self.dir.clone();
        let choices = self.choices.clone();
        self.worker = Some(rx);
        self.error = None;
        self.open = None;
        self.chooser = false;
        self.conflicts.clear();
        thread::spawn(move || {
            let result = wait().and_then(|()| {
                if discard {
                    isolation::discard(&dir).map(|_| MergeReport::default())
                } else {
                    isolation::merge_report(&dir, &choices)
                }
            });
            let _ = tx.send(result);
        });
    }

    fn apply_report(&mut self, mut report: MergeReport) -> bool {
        let previous = self.choices.first().map(|(item, _)| item.name.clone());
        if let Some(name) = &previous
            && !report.conflicts.iter().any(|item| &item.name == name)
        {
            self.applied = Some((name.clone(), report.conflicts.is_empty()));
        }
        self.choices.clear();
        self.written += report.written;
        self.sources.append(&mut report.sources);
        if report.conflicts.is_empty() {
            if self.recovering
                && let Some(root) = self.original.clone()
            {
                self.recovered = Some(isolation::Recovered {
                    root,
                    written: self.written,
                    sources: std::mem::take(&mut self.sources),
                });
            }
            return true;
        }
        self.initial_writeback = false;
        report.conflicts.reverse();
        self.conflicts = report.conflicts;
        self.open = self
            .conflicts
            .iter()
            .rev()
            .find(|item| previous.as_ref().is_none_or(|name| &item.name > name))
            .or_else(|| self.conflicts.last())
            .map(|item| item.name.clone());
        false
    }

    fn show(&mut self, ui: &mut egui::Ui, c: &Config) -> bool {
        use crate::ui::dialogs::*;
        if let Some(path) = &self.original {
            ui.label(path.display().to_string());
        }
        if let Some(rx) = &self.worker {
            ui.label(tr("Finishing session…"));
            ui.ctx().request_repaint_after(Duration::from_millis(50));
            let result = match rx.try_recv() {
                Ok(result) => result,
                Err(mpsc::TryRecvError::Empty) => return false,
                Err(_) => Err(io::Error::other("Write-back interrupted")),
            };
            self.worker = None;
            match result {
                Ok(report) => return self.apply_report(report),
                Err(e) => self.error = Some(redact(&e.to_string())),
            }
        }
        if !self.conflicts.is_empty() {
            for item in &self.conflicts {
                ui.label(format!("{} · {}", item.name, item.reason));
                if crate::ui::widgets::tool_text(ui, c, "Open comparison").clicked() {
                    self.open = Some(item.name.clone());
                    self.chooser = false;
                }
            }
            return Footer {
                cancel: "Resolve later",
                ..Default::default()
            }
            .modal_footer(ui, c)
            .is_some();
        }
        if self.discard {
            modal_callout(ui, c, true, |ui| {
                ui.label(tr("Permanently discard all remaining session edits?"));
                ui.label(self.dir.display().to_string());
            });
            let choice = Footer {
                danger: "Discard session copy",
                cancel: "Cancel",
                ..Default::default()
            }
            .modal_footer(ui, c);
            if choice == Some(Choice::Danger) {
                self.discard = false;
                self.recovering = false;
                self.run(true);
            }
            if choice == Some(Choice::Cancel) {
                self.discard = false;
            }
        } else {
            modal_callout(ui, c, true, |ui| {
                ui.label(tr("Unmerged session found"));
                ui.label(self.dir.display().to_string());
                if let Some(error) = &self.error {
                    ui.colored_label(ui.visuals().warn_fg_color, error);
                }
            });
            let choice = Footer {
                danger: "Discard",
                cancel: "Later",
                primary: "Recover",
                blocked: self.original.is_none(),
                ..Default::default()
            }
            .modal_footer(ui, c);
            if choice == Some(Choice::Primary) {
                self.recovering = true;
                self.run(false);
            }
            if choice == Some(Choice::Danger) {
                self.discard = true;
            }
            return choice == Some(Choice::Cancel);
        }
        false
    }
}

impl Copies {
    pub fn discover(&mut self) {
        if let Ok(dirs) = isolation::pending() {
            self.pending = dirs;
        }
    }
}

impl Collaboration {
    #[cfg(any(test, feature = "testing"))]
    pub fn confirm_test_copy(&mut self) {
        if let Some((report, tx)) = self.copies.preflight.take() {
            assert!(report.external.is_empty(), "{report:?}");
            tx.send(true).unwrap();
        }
    }
    #[cfg(any(test, feature = "testing"))]
    pub fn test_view(&mut self) -> io::Result<(String, String)> {
        let review = self.copies.review.as_mut().unwrap();
        let report = review
            .worker
            .take()
            .unwrap()
            .recv_timeout(Duration::from_secs(10))
            .unwrap()?;
        assert!(!review.apply_report(report));
        assert_eq!(review.conflicts.last().unwrap().name, "main.tex");
        Ok(review.conflicts.last().unwrap().versions())
    }

    pub fn take_recovered(&mut self) -> Option<isolation::Recovered> {
        self.copies.recovered.take()
    }

    pub fn merging(&self) -> bool {
        self.copies
            .review
            .as_ref()
            .is_some_and(|r| !r.conflicts.is_empty())
    }
    pub fn session_conflict(&self, path: &Path) -> Option<String> {
        let review = self.copies.review.as_ref()?;
        review
            .conflicts
            .iter()
            .find(|item| {
                let relative = Path::new(&item.name).components().collect::<PathBuf>();
                review.dir.join(&relative) == path
                    || review
                        .original
                        .as_ref()
                        .is_some_and(|root| root.join(relative) == path)
            })
            .map(|item| item.name.clone())
    }
    pub fn open_session_diff(&mut self, name: String) {
        if let Some(review) = &mut self.copies.review {
            review.open = Some(name);
            review.chooser = false;
        }
    }
    pub fn session_conflicts(&self) -> Vec<String> {
        self.copies
            .review
            .iter()
            .flat_map(|r| r.conflicts.iter().rev().map(|item| item.name.clone()))
            .collect()
    }
    pub fn take_applied(&mut self) -> Option<(String, bool)> {
        // The Git panel starts again when going back from the copy to the original. The
        // final result is handed to the panel of the original project.
        if self.copies.review.is_none() && self.copies.reopen.is_some() {
            return None;
        }
        self.copies.applied.take()
    }
    pub fn take_session_diff(&mut self) -> Option<(DiffDocument, Vec<crate::files::DiskRevision>)> {
        let review = self.copies.review.as_mut()?;
        let name = review.open.take()?;
        let item = review.conflicts.iter().find(|item| item.name == name)?;
        Some((
            item.document(&review.dir),
            item.revisions(review.original.as_deref()?, &review.dir),
        ))
    }
    pub fn reload_session_diff(&mut self, name: &str) -> io::Result<()> {
        let review = self.copies.review.as_mut().ok_or(io::ErrorKind::NotFound)?;
        let item = review
            .conflicts
            .iter_mut()
            .find(|item| item.name == name)
            .ok_or(io::ErrorKind::NotFound)?;
        item.reload(&review.dir)?;
        review.open = Some(name.into());
        Ok(())
    }
    pub fn session_chooser(&mut self) {
        if let Some(review) = &mut self.copies.review {
            review.chooser = true;
        }
    }
    pub fn apply_session_diff(&mut self, doc: &DiffDocument) -> Result<(), String> {
        let review = self.copies.review.as_mut().ok_or("Session closed.")?;
        let item = review
            .conflicts
            .iter()
            .find(|c| c.name == doc.relative_path)
            .ok_or("Conflict changed. Reopen the comparison.")?;
        let mut expected = doc.clone();
        expected.select_all(Resolution::Pending);
        if expected != item.document(&review.dir) {
            return Err("The session changed. Reopen the comparison.".into());
        }
        let result = if doc.non_textual_reason.is_some() {
            match doc.whole {
                Resolution::KeepLocal => isolation::Resolution::Original,
                Resolution::UseRemote => isolation::Resolution::Session,
                _ => return Err("Choose a file resolution first.".into()),
            }
        } else {
            isolation::Resolution::Edited(doc.resolve()?)
        };
        review.choices = vec![(item.clone(), result)];
        review.run(false);
        Ok(())
    }
    pub fn startup() -> Self {
        let mut state = Self::default();
        if !cfg!(any(test, feature = "testing")) {
            state.copies.discover();
        }
        state
    }
    pub fn isolated(&self) -> bool {
        self.server.as_ref().is_some_and(|s| s.original.is_some())
    }
    pub fn is_copy(&self, root: &Path) -> bool {
        self.isolated() && self.server.as_ref().is_some_and(|s| s.root == root)
    }
    pub fn copy_busy(&self) -> bool {
        self.copies.review.is_some()
            || self.copies.reopen.is_some()
            || self.isolated() && self.invite().is_none()
    }
    pub fn copy_setup(&self, ui: &mut egui::Ui, c: &mut Config) {
        let mut active = self.isolated();
        let help = r"Work in %LOCALAPPDATA%\texterm\sessions\<hash>\ (local app data on other platforms) to avoid OneDrive, Dropbox, Google Drive or iCloud sync conflicts. External ../ paths may break. Stopping checks for changes before writing back.";
        let expanded = ui
            .horizontal_wrapped(|ui| {
                ui.add_enabled_ui(!self.running(), |ui| {
                    let selected = if self.running() {
                        &mut active
                    } else {
                        &mut c.collab_isolated_copy
                    };
                    crate::ui::widgets::toggle(ui, "Use isolated copy", selected);
                });
                crate::ui::widgets::info_badge(ui, c, "?", help)
            })
            .inner;
        if expanded {
            ui.add(egui::Label::new(egui::RichText::new(help).weak()).wrap());
        }
        let selected = if self.running() {
            &active
        } else {
            &c.collab_isolated_copy
        };
        if *selected {
            let target = self
                .setup_root
                .as_deref()
                .and_then(|r| isolation::workspace(r).ok());
            let path = target
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| "local app data/texterm/sessions/<project_hash>".into());
            ui.label(tr("Target: isolated copy"));
            crate::ui::dialogs::modal_callout(ui, c, false, |ui| {
                let response = ui
                    .add(
                        egui::Label::new(egui::RichText::new(&path).monospace())
                            .wrap()
                            .selectable(true)
                            .sense(egui::Sense::click_and_drag()),
                    )
                    .on_hover_text(&path);
                let now = ui.input(|i| i.time);
                if response.clicked() {
                    ui.ctx().copy_text(path);
                    ui.data_mut(|d| d.insert_temp(response.id, now + 1.5));
                }
                if ui
                    .data(|d| d.get_temp::<f64>(response.id))
                    .is_some_and(|until| until > now)
                {
                    ui.small(tr("Copied"));
                    ui.ctx().request_repaint_after(Duration::from_millis(100));
                } else {
                    ui.small(tr("Click to copy · Drag to select"));
                }
            });
        } else {
            ui.label(tr("Target: original folder"));
            if self
                .setup_root
                .as_deref()
                .is_some_and(|r| isolation::cloud_hint(r, *selected))
            {
                ui.colored_label(
                    ui.visuals().warn_fg_color,
                    "Cloud sync may change files during hosting.",
                );
            }
        }
    }

    pub fn copy_to_open(&self, current: Option<&Path>) -> Option<PathBuf> {
        let server = self.server.as_ref()?;
        (server.original.is_some()
            && server.original.as_deref() == current
            && server.link.is_some())
        .then(|| server.root.clone())
    }
    pub fn take_reopen(&mut self) -> Option<PathBuf> {
        if self.copies.review.is_none() {
            self.copies.reopen.take()
        } else {
            None
        }
    }
    pub fn clean_writeback(&self) -> bool {
        self.copies.clean_writeback
    }
    pub fn finish_copy(&mut self, entered: bool) {
        self.stop_requested = false;
        self.copies.preflight = None;
        let Some(mut server) = self.server.take() else {
            return;
        };
        let root = server.root.clone();
        let original = server.original.clone();
        self.review = None;
        self.error = None;
        if entered {
            self.copies.clean_writeback = false;
            self.copies.reopen = original;
            let mut review = Review::new(root);
            review.initial_writeback = true;
            review.after_shutdown(false, server.shutdown());
            self.copies.review = Some(review);
        } else {
            drop(server);
            self.copies.discover();
        }
    }

    pub fn copy_dialog(&mut self, ctx: &egui::Context, c: &Config) -> bool {
        use crate::ui::dialogs::*;
        if let Some((report, _)) = &self.copies.preflight {
            let modal = modal_shell(
                ctx,
                c,
                "confirm-session-copy",
                "Isolated session copy",
                |ui| {
                    modal_callout(ui, c, true, |ui| {
                        if let Some(root) = &self.setup_root {
                            ui.add(egui::Label::new(root.display().to_string()).wrap());
                        }
                        egui::ScrollArea::vertical()
                            .max_height(225.)
                            .show(ui, |ui| {
                                for line in report.summary().lines() {
                                    let line = crate::i18n::tr_message(line);
                                    ui.add(egui::Label::new(line).wrap());
                                }
                            });
                        if !report.blocked {
                            ui.label(tr("Copy to local app data? Stopping checks for conflicts before writing back."));
                        }
                    });
                    Footer {
                        cancel: "Cancel",
                        esc: true,
                        primary: "Copy and host",
                        blocked: report.blocked,
                        ..Default::default()
                    }
                    .modal_footer(ui, c)
                    .map(|v| v == Choice::Primary)
                },
            );
            if let Some(allow) = modal
                .inner
                .or_else(|| modal.should_close().then_some(false))
            {
                let (_, tx) = self.copies.preflight.take().unwrap();
                let _ = tx.send(allow);
                if !allow {
                    self.server = None;
                }
            }
            return true;
        }
        if self.isolated() && self.invite().is_none() {
            must_answer(
                ctx,
                c,
                "session-copy-progress",
                "Isolated session copy",
                |ui| {
                    modal_callout(ui, c, false, |ui| {
                        ui.label(tr("Preparing isolated session…"));
                    });
                    if (Footer {
                        cancel: "Cancel",
                        ..Default::default()
                    })
                    .modal_footer(ui, c)
                    .is_some()
                    {
                        self.stop();
                    }
                },
            );
            return true;
        }
        if self.copies.review.is_none()
            && let Some(dir) = self.copies.pending.pop()
        {
            self.copies.review = Some(Review::new(dir));
        }
        if let Some(review) = &mut self.copies.review {
            if !review.conflicts.is_empty() && !review.chooser {
                return false;
            }
            let modal = must_answer(ctx, c, "recover-session", "Isolated session copy", |ui| {
                review.show(ui, c)
            });
            if let Some(applied) = review.applied.take() {
                self.copies.applied = Some(applied);
                ctx.request_repaint();
            }
            if modal.inner {
                self.copies.clean_writeback = review.initial_writeback && review.error.is_none();
                self.copies.recovered = review.recovered.take();
                self.copies.review = None;
                ctx.request_repaint();
            }
            return true;
        }
        false
    }
}
