use super::{help_modals, widgets};
use crate::{
    config::{Config, GitMode},
    i18n::{Strings, message},
    integrations::git::{Access, File, Git, Job},
    theme,
};
use egui::{Context, Label, RichText, ScrollArea, Ui};

fn file_label(s: &Strings, file: &File) -> String {
    message(&s.git_file, "code", &file.code.to_string()).replace("{path}", &file.path)
}
fn link(ui: &mut Ui, text: &str) -> bool {
    ui.add(
        Label::new(RichText::new(text).monospace())
            .truncate()
            .selectable(false)
            .sense(egui::Sense::click()),
    )
    .on_hover_cursor(egui::CursorIcon::PointingHand)
    .on_hover_text(text)
    .clicked()
}

fn changes(ui: &mut Ui, git: &mut Git, c: &Config, s: &Strings, job: &mut Option<Job>) {
    let Some(repo) = &git.repo else { return };
    let p = theme::palette(c);
    for (staged, title, files, all) in [
        (true, &s.git_staged, &repo.staged, &s.git_unstage),
        (false, &s.git_changes, &repo.changes, &s.git_stage),
    ] {
        ui.horizontal_wrapped(|ui| {
            ui.colored_label(p.accent, RichText::new(title).strong());
            if ui
                .add_enabled_ui(!files.is_empty(), |ui| {
                    widgets::tool_text(ui, c, all).clicked()
                })
                .inner
            {
                *job = Some(if staged {
                    Job::Unstage(None)
                } else {
                    Job::Stage(None)
                });
            }
        });
        if files.is_empty() {
            ui.weak(&s.git_clean);
        }
        for file in files {
            ui.horizontal(|ui| {
                let button =
                    widgets::tool_text(ui, c, if staged { &s.git_minus } else { &s.key_plus });
                if button
                    .on_hover_text(if staged {
                        &s.git_unstage_file
                    } else {
                        &s.git_stage_file
                    })
                    .clicked()
                {
                    *job = Some(if staged {
                        Job::Unstage(Some(file.clone()))
                    } else {
                        Job::Stage(Some(file.clone()))
                    });
                }
                if link(ui, &file_label(s, file)) {
                    *job = Some(Job::Diff(file.clone(), staged));
                }
            });
        }
    }
    ui.separator();
    ui.add(
        egui::TextEdit::singleline(&mut git.message)
            .hint_text(&s.git_message)
            .desired_width(f32::INFINITY),
    );
    ui.horizontal_wrapped(|ui| {
        let commit = message(&s.git_commit, "n", &repo.staged.len().to_string());
        if ui
            .add_enabled_ui(
                !repo.staged.is_empty() && !git.message.trim().is_empty(),
                |ui| widgets::tool_text(ui, c, &commit).clicked(),
            )
            .inner
        {
            *job = Some(Job::Commit(git.message.trim().into()));
        }
        if widgets::tool_text(ui, c, &message(&s.git_push, "n", &repo.ahead.to_string())).clicked()
        {
            *job = Some(Job::Push);
        }
        if widgets::tool_text(ui, c, &s.git_pull).clicked() {
            *job = Some(Job::Pull);
        }
    });
    ui.separator();
    ui.colored_label(p.accent, RichText::new(&s.git_history).strong());
    if repo.history.is_empty() {
        ui.weak(&s.git_no_history);
    }
    for commit in &repo.history {
        let label = format!("{}  {}  {}", commit.hash, commit.age, commit.subject);
        if link(ui, &label) {
            *job = Some(Job::History(commit.hash.clone(), None));
        }
    }
}

fn inspector(
    ui: &mut Ui,
    git: &mut Git,
    c: &Config,
    s: &Strings,
    job: &mut Option<Job>,
    restore: &mut Option<String>,
) {
    let view = &git.view;
    let p = theme::palette(c);
    if let Some(hash) = &view.hash {
        ui.colored_label(p.accent, hash);
        for file in &view.files {
            if link(ui, &file_label(s, file)) {
                *job = Some(Job::History(hash.clone(), Some(file.clone())));
            }
        }
        ui.separator();
    }
    if view.path.is_empty() {
        ui.weak(&s.git_select);
        return;
    }
    ui.add(Label::new(RichText::new(&view.path).strong()).truncate());
    if let Some(text) = &view.snapshot {
        widgets::tab_bar(ui, p, |ui| {
            if widgets::tab(ui, p, &s.git_diff, !git.snapshot).clicked() {
                git.snapshot = false;
            }
            if widgets::tab(ui, p, &s.git_snapshot, git.snapshot).clicked() {
                git.snapshot = true;
            }
            if widgets::tool_text(ui, c, &s.git_restore).clicked() {
                *restore = Some(text.clone());
            }
        });
    }
    if let Some(msg) = &view.notice {
        ui.weak(msg);
    }
    let snapshot = git.snapshot && view.snapshot.is_some();
    let content = if snapshot {
        view.snapshot.as_deref().unwrap_or_default()
    } else {
        &view.diff
    };
    ui.spacing_mut().item_spacing.y = 0.;
    for line in content.lines() {
        let color = if snapshot {
            p.fg
        } else if line.starts_with('+') {
            p.environment
        } else if line.starts_with('-') {
            p.error
        } else if line.starts_with("@@") {
            p.accent
        } else {
            p.fg
        };
        ui.add(
            Label::new(RichText::new(line).monospace().color(color))
                .wrap()
                .selectable(true),
        );
    }
}

fn conflicts(
    ui: &mut Ui,
    git: &Git,
    c: &Config,
    job: &mut Option<Job>,
    dirty: bool,
    tabs: &super::diff_view::Tabs,
) {
    let Some(repo) = &git.repo else { return };
    let p = theme::palette(c);
    let count = repo.conflicts().count();
    if count > 0 {
        ui.colored_label(p.error, format!("{count} unresolved Git conflicts. Files may contain conflict markers. Resolve them before compiling."));
    }
    if !repo.merging {
        ui.label("Finish or abort the current Git operation outside texterm.");
    }
    for file in repo.conflicts() {
        let live = tabs
            .views
            .iter()
            .find(|v| {
                matches!(v.source, super::diff_view::Source::Git(_))
                    && v.document.relative_path == file.path
            })
            .map(|v| v.document.conflict_stats());
        let stats = live
            .as_ref()
            .or_else(|| repo.stats.get(&file.path))
            .map_or("Conflict", String::as_str);
        if widgets::file_row(ui, c, &file.path, stats, "Open comparison") {
            *job = Some(Job::Compare(
                file.path.clone(),
                crate::integrations::git::Visit::Focus,
            ));
        }
    }
    if repo.merging && !dirty {
        ui.add_space(6.);
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            if count == 0 && widgets::tool_text(ui, c, "Finish merge").clicked() {
                *job = Some(Job::Finish);
            }
            if widgets::tool_text(ui, c, "Abort merge").clicked() {
                *job = Some(Job::Abort);
            }
        });
    }
}

fn confirm(ui: &mut Ui, git: &mut Git, c: &Config, access: &Access) -> Option<Job> {
    let review = git.confirmation.as_ref()?;
    if git.confirmation_after_session {
        ui.label("Collaboration session ended — sync changes with Git?");
    }
    let clean = review.paths.is_empty();
    let mut enter = false;
    if clean {
        ui.label(format!(
            "Sync with upstream and push outgoing commits ({} ahead)?",
            git.repo.as_ref().map_or(0, |repo| repo.ahead)
        ));
    } else {
        ui.label(format!(
            "Commit {} paths, then sync with the upstream branch?",
            review.paths.len()
        ));
        ui.label("Commit message");
        let edit = ui.add(
            egui::TextEdit::singleline(&mut git.sync_message)
                .desired_width(ui.available_width())
                .hint_text(review.summary()),
        );
        enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if git.sync_message.trim().is_empty() {
            ui.weak("Blank messages use the automatic summary.");
        }
    }
    for path in &review.paths {
        if review.warnings.contains(path) {
            ui.colored_label(
                theme::palette(c).error,
                format!("{path} · generated or large file"),
            );
        } else {
            ui.monospace(path);
        }
    }
    if !review.warnings.is_empty() {
        ui.checkbox(
            &mut git.approved,
            "Include generated or large files (10 MiB or more)",
        );
    }
    let reason = git.review_reason(access);
    if let Some(reason) = reason {
        ui.weak(reason);
    }
    let enabled = reason.is_none() && (review.warnings.is_empty() || git.approved);
    let mut decision = (enabled && enter).then_some(true);
    ui.horizontal_wrapped(|ui| {
        if ui
            .add_enabled_ui(enabled, |ui| widgets::primary(ui, c, "Sync"))
            .inner
            .clicked()
        {
            decision = Some(true);
        }
        if widgets::tool_text(ui, c, "Cancel").clicked() {
            decision = Some(false);
        }
    });
    git.confirm_sync(access, decision?)
}

fn setup_rules(ui: &mut Ui, git: &Git, c: &Config, access: &Access, job: &mut Option<Job>) {
    let narrow = ui.available_width() < 500.;
    if let Some(plan) = &git.rules {
        let enabled = !access.dirty && git.blocked(access).is_none() && plan.is_ok();
        let preview = match plan {
            Ok(text) | Err(text) => text,
        };
        if ui
            .add_enabled_ui(enabled, |ui| {
                widgets::tool_text(
                    ui,
                    c,
                    if narrow {
                        "Add LaTeX rules"
                    } else {
                        "Add LaTeX .gitignore / .gitattributes"
                    },
                )
            })
            .inner
            .on_hover_text(preview)
            .on_disabled_hover_text(preview)
            .clicked()
        {
            *job = Some(Job::Setup(preview.clone()));
        }
    }
}
pub(crate) fn sync_button(ui: &mut Ui, c: &Config, git: &Git, access: &Access) -> egui::Response {
    let reason = git.sync_reason(access);
    ui.add_enabled(reason.is_none(), |ui: &mut Ui| {
        widgets::primary(ui, c, "Git Sync")
    })
    .on_disabled_hover_text(reason.unwrap_or_default())
}

fn controls(ui: &mut Ui, git: &mut Git, c: &Config, access: &Access, job: &mut Option<Job>) {
    ui.horizontal_wrapped(|ui| {
        if sync_button(ui, c, git, access).clicked() {
            *job = git.request_sync(access);
        }
        setup_rules(ui, git, c, access, job);
    });
    ui.weak("Sync checkpoints the project, commits reviewed files, fetches upstream changes and pushes outgoing commits.");
    let Some(repo) = &git.repo else { return };
    if !repo.stats.is_empty() {
        egui::CollapsingHeader::new(format!("Changed files ({})", repo.stats.len()))
            .default_open(true)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 3.;
                for (path, stats) in &repo.stats {
                    if widgets::file_row(ui, c, path, stats, "Check diff")
                        && let Some(file) = repo
                            .staged
                            .iter()
                            .chain(&repo.changes)
                            .find(|f| &f.path == path)
                    {
                        *job = Some(Job::WorkingDiff(file.clone()));
                    }
                    if git.view.hash.is_none() && git.view.path == *path {
                        egui::ScrollArea::vertical()
                            .id_salt(path)
                            .max_height(180.)
                            .show(ui, |ui| {
                                ui.add(
                                    Label::new(RichText::new(&git.view.diff).monospace()).wrap(),
                                );
                            });
                    }
                }
            });
    }
}

pub fn show(
    ctx: &Context,
    git: &mut Git,
    c: &Config,
    s: &Strings,
    access: Access,
    tabs: &super::diff_view::Tabs,
) -> (bool, Option<String>, Option<Job>) {
    let p = theme::palette(c);
    let mut job = None;
    let mut restore = None;
    if !git.busy() && !git.refresh && git.sync_requested {
        job = git.request_sync(&access);
    }
    let busy = git.busy() || git.refresh || job.is_some();
    let style = super::styles::active(c);
    let escape = ctx.input(|i| i.key_pressed(egui::Key::Escape));
    let modal = help_modals::modal("source_control".into())
        .frame(super::styles::active(c).modal_frame(&ctx.global_style(), p))
        .show(ctx, |ui| {
            let width = if c.git_mode() == GitMode::Simple {
                580.
            } else {
                780.
            };
            ui.set_width((ctx.content_rect().width() - 70.).clamp(270., width));
            let mut close = false;
            // A modal remembers its previous size. Recompute the viewport on resize
            // so the scroll area cannot inherit the old, smaller available height.
            ui.set_height((ctx.content_rect().height() - 70.).clamp(140., 760.));
            ui.horizontal(|ui| {
                ui.heading("Git Panel");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    close = widgets::tool_text(ui, c, &s.git_close)
                        .on_hover_text(&s.close)
                        .clicked();
                    if ui
                        .add_enabled_ui(!busy, |ui| widgets::tool_text(ui, c, "Refresh"))
                        .inner
                        .clicked()
                    {
                        git.refresh = true;
                        ctx.request_repaint();
                    }
                });
            });
            ui.separator();
            ScrollArea::vertical()
                .id_salt((
                    "git_body",
                    git.confirmation.is_some(),
                    c.git_mode() == GitMode::Simple,
                ))
                .auto_shrink([false, false])
                .max_height((ctx.content_rect().height() - 110.).clamp(100., 720.))
                .show(ui, |ui| {
                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                    if !git.session_files.is_empty() {
                        ui.label(format!(
                            "Will save before committing: {}",
                            git.session_files.join(", ")
                        ));
                    }
                    if busy {
                        ui.weak(&s.git_busy);
                    }
                    if git.confirmation.is_some() {
                        style.section(ui, c, "Confirm Git Sync", &mut |ui| {
                            job = ui
                                .add_enabled_ui(!busy, |ui| confirm(ui, git, c, &access))
                                .inner;
                        });
                        return;
                    }
                    style.section(ui, c, "Current state", &mut |ui| {
                        ui.spacing_mut().item_spacing.y = 4.;
                        if let Some(repo) = &git.repo {
                            let upstream = if repo.remote.is_empty() {
                                "none"
                            } else {
                                &repo.remote
                            };
                            let refs =
                                format!("Branch  {}   ·   Upstream  {upstream}", repo.branch);
                            ui.add(Label::new(RichText::new(&refs).monospace()).truncate())
                                .on_hover_text(refs);
                            ui.label(format!(
                                "{} pending files   ·   {} ahead   ·   {} behind",
                                repo.count, repo.ahead, repo.behind
                            ));
                            if repo.no_remote {
                                let enabled = !busy && git.blocked(&access).is_none();
                                ui.add_enabled_ui(enabled, |ui| {
                                    ui.horizontal_wrapped(|ui| {
                                        ui.add(
                                            egui::TextEdit::singleline(&mut git.remote_url)
                                                .desired_width(245.)
                                                .hint_text("Add remote URL (origin)"),
                                        );
                                        if widgets::tool_text(ui, c, "Add origin").clicked() {
                                            job = Some(Job::AddRemote(git.remote_url.clone()));
                                        }
                                    });
                                });
                            }
                            if let Some(error) = &repo.preflight {
                                ui.colored_label(p.error, error);
                            }
                        } else if let Some(error) = &git.error {
                            ui.colored_label(p.error, error);
                        } else if git.uninitialized {
                            ui.label("This project has no Git repository.");
                            if !busy
                                && git.blocked(&access).is_none()
                                && widgets::tool_text(ui, c, "Initialize Git repository").clicked()
                            {
                                job = Some(Job::Init);
                            }
                        } else if !busy {
                            ui.weak(&s.git_none);
                        }
                        if let Some(reason) = git.blocked(&access) {
                            ui.colored_label(p.error, reason);
                        } else if access.dirty {
                            ui.weak("Save edited buffers before syncing or resolving a merge.");
                        }
                    });
                    if git.visible_result(&access).is_some() {
                        style.section(ui, c, "Last result", &mut |ui| {
                            ui.horizontal_wrapped(|ui| {
                                if widgets::tool_text(ui, c, "Dismiss").clicked() {
                                    git.last = None;
                                }
                                match &git.last {
                                    Some(Ok(label)) => {
                                        ui.label(*label);
                                    }
                                    Some(Err(error)) => {
                                        ui.colored_label(p.error, error);
                                    }
                                    None => (),
                                }
                            });
                        });
                    }
                    if let Some(repo) = &git.repo {
                        let merging = repo.merging || repo.conflicts().next().is_some();
                        ui.add_enabled_ui(!busy && !git.refresh, |ui| {
                            if merging {
                                let dirty = access.dirty || git.blocked(&access).is_some();
                                style.section(ui, c, "Merge conflicts", &mut |ui| {
                                    conflicts(ui, git, c, &mut job, dirty, tabs)
                                });
                                return;
                            }
                            match c.git_mode() {
                                GitMode::Simple => {
                                    style.section(ui, c, "Synchronization", &mut |ui| {
                                        controls(ui, git, c, &access, &mut job)
                                    })
                                }
                                GitMode::Advanced => {
                                    setup_rules(ui, git, c, &access, &mut job);
                                    ui.separator();
                                    if ui.available_width() < 600. {
                                        changes(ui, git, c, s, &mut job);
                                        ui.separator();
                                        inspector(ui, git, c, s, &mut job, &mut restore);
                                    } else {
                                        ui.columns(2, |cols| {
                                            changes(&mut cols[0], git, c, s, &mut job);
                                            inspector(
                                                &mut cols[1],
                                                git,
                                                c,
                                                s,
                                                &mut job,
                                                &mut restore,
                                            );
                                        });
                                    }
                                }
                                GitMode::Disabled => {}
                            }
                        });
                    }
                });
            close
        });
    let mut confirmed = None;
    if git.confirmation_after_session && matches!(job, Some(Job::Sync(_))) {
        confirmed = job;
    } else if let Some(job) = job {
        git.start(ctx, s, job, access);
    } else if restore.is_some()
        && let Err(error) = git.check_restore(&access)
    {
        restore = None;
        git.last = Some(Err(error));
    }
    let closing =
        !git.writing && (escape || modal.inner || modal.should_close() || restore.is_some());
    if closing {
        git.close_panel();
    }
    (closing, restore, if closing { None } else { confirmed })
}

#[test]
fn git_modes_fit_minimum_window() {
    for style in [super::styles::TUI, super::styles::MODERN] {
        for mode in [GitMode::Simple, GitMode::Advanced] {
            let ctx = Context::default();
            let c = Config {
                ui_style: style.into(),
                git_mode: mode,
                ..Default::default()
            };
            let s = Strings::default();
            theme::style(&ctx, &c, super::styles::active(&c).default_ui_font().1);
            ctx.global_style_mut(|style| style.animation_time = 0.);
            let mut git = Git::default();
            git.repo = Some(crate::integrations::git::Repository {
                branch: "writing".repeat(15),
                warnings: vec!["ç ã é 😀.pdf".into()],
                ..Default::default()
            });
            git.rules = Some(Ok("main.pdf".into()));
            git.last = Some(Ok("Already up to date."));
            for size in [egui::vec2(360., 240.), egui::vec2(800., 600.)] {
                let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
                for frame in 0..3 {
                    let mut output = ctx.run_ui(
                        egui::RawInput {
                            screen_rect: Some(screen),
                            ..Default::default()
                        },
                        |_| {
                            show(
                                &ctx,
                                &mut git,
                                &c,
                                &s,
                                Access::default(),
                                &Default::default(),
                            );
                        },
                    );
                    output.textures_delta.clear();
                    if frame == 2 && size.x == 800. {
                        let has = |label: &str| {
                            output.shapes.iter().any(|shape| matches!(&shape.shape,egui::Shape::Text(t) if t.galley.text().trim()==label))
                        };
                        assert_eq!(
                            has("Synchronization"),
                            mode == GitMode::Simple,
                            "{style} {mode:?}"
                        );
                        assert_eq!(
                            has(&s.git_staged),
                            mode == GitMode::Advanced,
                            "{style} {mode:?}"
                        );
                        assert_eq!(
                            has(&s.git_changes),
                            mode == GitMode::Advanced,
                            "{style} {mode:?}"
                        );
                    }
                }
                let rect = ctx.memory(|m| m.area_rect("source_control")).unwrap();
                assert!(screen.contains_rect(rect), "{style} {mode:?} {rect:?}");
            }
        }
    }
}
