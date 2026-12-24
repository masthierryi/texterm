use super::{
    dialogs::{badge, modal_callout},
    help_modals, widgets,
};
use crate::i18n::{tr, tr_message};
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

fn changes(
    ui: &mut Ui,
    git: &mut Git,
    c: &Config,
    s: &Strings,
    access: &Access,
    job: &mut Option<Job>,
) {
    let Some(repo) = &git.repo else { return };
    let p = theme::palette(c);
    for (staged, title, files, all) in [
        (true, &s.git_staged, &repo.staged, &s.git_unstage),
        (false, &s.git_changes, &repo.changes, &s.git_stage),
    ] {
        modal_callout(ui, c, false, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(p.accent, RichText::new(title).strong());
                badge(ui, c, &files.len().to_string());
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
                    if super::dialogs::tag(ui, c, &file.code.to_string(), p.accent, true)
                        .on_hover_text(tr("Preview diff below"))
                        .clicked()
                    {
                        *job = Some(Job::Diff(file.clone(), staged));
                    }
                    if widgets::file_row(
                        ui,
                        c,
                        &file.path,
                        repo.row_stats(&file.path, staged),
                        "Check diff",
                    ) {
                        *job = Some(Job::CheckDiff(file.clone(), staged));
                    }
                });
            }
        });
    }
    let mut commit_clicked = false;
    ui.horizontal_wrapped(|ui| {
        let commit = message(&s.git_commit, "n", &repo.staged.len().to_string());
        if ui
            .add_enabled_ui(
                !repo.staged.is_empty() && git.blocked(access).is_none(),
                |ui| widgets::tool_text(ui, c, &commit).clicked(),
            )
            .inner
        {
            commit_clicked = true;
        }
        if widgets::tool_text(ui, c, &message(&s.git_push, "n", &repo.ahead.to_string())).clicked()
        {
            *job = Some(Job::Push);
        }
        if widgets::tool_text(ui, c, &s.git_pull).clicked() {
            *job = Some(Job::Pull);
        }
    });
    if commit_clicked {
        git.request_commit(access);
    }
}

fn ref_badge(ui: &mut Ui, c: &Config, text: &str) {
    let limit = (ui.max_rect().width() / c.ui_font_size).clamp(12., 36.) as usize;
    if text.chars().count() > limit {
        let short: String = text.chars().take(limit - 1).collect();
        ui.scope(|ui| badge(ui, c, &format!("{short}…")))
            .response
            .on_hover_text(text);
    } else {
        badge(ui, c, text);
    }
}

fn history(ui: &mut Ui, git: &Git, c: &Config, s: &Strings, job: &mut Option<Job>) {
    let Some(repo) = &git.repo else { return };
    let style = super::styles::active(c);
    let p = theme::palette(c);
    modal_callout(ui, c, false, |ui| {
        ui.horizontal(|ui| {
            ui.colored_label(p.accent, RichText::new(tr("Commit History")).strong());
            badge(ui, c, &repo.history.len().to_string());
        });
        if repo.history.is_empty() {
            ui.weak(&s.git_no_history);
        }
        let mut previous = None;
        for (i, commit) in repo.history.iter().enumerate() {
            ui.horizontal_top(|ui| {
                let size = ui.text_style_height(&egui::TextStyle::Body);
                if style.terminal_labels() {
                    ui.monospace(if i == 0 {
                        "o─\n│"
                    } else if i + 1 == repo.history.len() {
                        "└─"
                    } else {
                        "├─\n│"
                    });
                } else {
                    let (rect, _) =
                        ui.allocate_exact_size(egui::Vec2::splat(size), egui::Sense::hover());
                    let center = rect.center();
                    if let Some(start) = previous {
                        ui.painter().line_segment([start, center], (1., p.border));
                    }
                    ui.painter().circle(
                        center,
                        size * 0.22,
                        if i == 0 { p.accent } else { p.bg },
                        (1., p.accent),
                    );
                    previous = Some(center + egui::vec2(0., size * 0.22));
                }
                ui.vertical(|ui| {
                    ui.horizontal_wrapped(|ui| {
                        if link(ui, &commit.hash) {
                            *job = Some(Job::History(commit.hash.clone(), None));
                        }
                        if i == 0 && repo.branch != s.git_detached {
                            ref_badge(ui, c, &format!("HEAD -> {}", repo.branch));
                        }
                        ui.weak(&commit.age);
                    });
                    if link(ui, &commit.subject) {
                        *job = Some(Job::History(commit.hash.clone(), None));
                    }
                });
            });
        }
    });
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
        ui.weak(tr("Select a status badge to preview its diff here."));
        return;
    }
    ui.horizontal_wrapped(|ui| {
        ui.add(Label::new(RichText::new(&view.path).strong()).truncate());
        if view.hash.is_none()
            && let Some(stats) = git.repo.as_ref().and_then(|r| match view.staged {
                Some(staged) => Some(r.row_stats(&view.path, staged)),
                None => r.stats.get(&view.path).map(String::as_str),
            })
        {
            badge(ui, c, stats);
        }
    });
    widgets::divider(ui);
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
        ui.weak(tr_message(msg));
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
        let mut rich = RichText::new(line).monospace().color(color);
        if color != p.fg {
            rich = rich.background_color(p.bg.lerp_to_gamma(color, 0.12));
        }
        ui.add(Label::new(rich).wrap().selectable(true));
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
        ui.label(tr(
            "Finish or abort the current Git operation outside texterm.",
        ));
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
    use super::dialogs::*;
    let clean = review.paths.is_empty();
    let mut enter = false;
    modal_callout(ui, c, !review.warnings.is_empty(), |ui| {
        if git.confirmation_after_session {
            ui.label(tr("Collaboration session ended — sync changes with Git?"));
        }

        if review.commit_only {
            ui.label(tr_message(&format!(
                "Commit {} staged files locally?",
                review.paths.len()
            )));
        } else if clean {
            ui.label(tr_message(&format!(
                "Sync with upstream and push outgoing commits ({} ahead)?",
                git.repo.as_ref().map_or(0, |repo| repo.ahead)
            )));
        } else {
            ui.label(tr_message(&format!(
                "Commit {} paths, then sync with the upstream branch?",
                review.paths.len()
            )));
        }
    });
    if !clean {
        ui.label(tr("Commit message"));
        let edit = ui.add(
            egui::TextEdit::singleline(&mut git.sync_message)
                .id_salt("sync_message")
                .desired_width(ui.available_width())
                .hint_text(review.summary()),
        );
        enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if git.sync_message.trim().is_empty() {
            ui.weak(tr("Blank messages use the automatic summary."));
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
        ui.weak(tr_message(reason));
    }
    let enabled = reason.is_none() && (review.warnings.is_empty() || git.approved);
    let decision = Footer {
        cancel: "Cancel",
        primary: if review.commit_only { "Commit" } else { "Sync" },
        blocked: !enabled,
        enter: !clean,
        ..Default::default()
    }
    .modal_footer(ui, c)
    .map(|a| a == Choice::Primary)
    .or((enabled && enter).then_some(true));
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
                        "Add project rules"
                    } else {
                        "Add .gitignore / .gitattributes"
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
pub fn sync_button(ui: &mut Ui, c: &Config, git: &Git, access: &Access) -> egui::Response {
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
    if c.git_mode == GitMode::Simple {
        ui.weak(tr("Sync checkpoints the project, commits reviewed files, fetches upstream changes and pushes outgoing commits."));
    }
}

fn changed_files(ui: &mut Ui, git: &Git, c: &Config, job: &mut Option<Job>) {
    let Some(repo) = &git.repo else { return };
    if !repo.stats.is_empty() {
        egui::CollapsingHeader::new(format!("Changed files ({})", repo.stats.len()))
            .default_open(true)
            .show(ui, |ui| {
                modal_callout(ui, c, false, |ui| {
                    for (path, stats) in &repo.stats {
                        if widgets::file_row(
                            ui,
                            c,
                            path,
                            &stats.replace(" / -", " -"),
                            "Check diff",
                        ) && let Some(file) = repo
                            .staged
                            .iter()
                            .chain(&repo.changes)
                            .find(|f| &f.path == path)
                        {
                            *job = Some(Job::WorkingDiff(file.clone()));
                        }
                        if git.view.hash.is_none() && git.view.path == *path {
                            ui.add(Label::new(RichText::new(&git.view.diff).monospace()).wrap());
                        }
                    }
                });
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
            let width = if c.git_mode == GitMode::Simple {
                680.
            } else {
                1080.
            };
            ui.set_width((ctx.content_rect().width() - 70.).clamp(270., width));
            let mut close = false;
            // A modal remembers its previous size. Recompute the viewport on resize
            // so the scroll area cannot inherit the old, smaller available height.
            ui.set_height((ctx.content_rect().height() - 70.).clamp(140., 760.));
            ui.horizontal(|ui| {
                ui.heading(tr("Git Panel"));
                if ui.max_rect().width() > 350. {
                    badge(
                        ui,
                        c,
                        if c.git_mode == GitMode::Simple {
                            "Simple"
                        } else {
                            "Advanced"
                        },
                    );
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    close = widgets::tool_text(
                        ui,
                        c,
                        if style.terminal_labels() {
                            "x"
                        } else {
                            &s.git_close
                        },
                    )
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
                    c.git_mode == GitMode::Simple,
                ))
                .auto_shrink([false, false])
                .max_height((ctx.content_rect().height() - 110.).clamp(100., 720.))
                .show(ui, |ui| {
                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                    if !git.session_files.is_empty() {
                        ui.label(tr_message(&format!(
                            "Will save before committing: {}",
                            git.session_files.join(", ")
                        )));
                    }
                    if busy {
                        ui.weak(&s.git_busy);
                    }
                    if git.confirmation.is_some() {
                        style.section(
                            ui,
                            c,
                            if git.commit_only() {
                                "Confirm commit"
                            } else {
                                "Confirm Git Sync"
                            },
                            &mut |ui| {
                                job = ui
                                    .add_enabled_ui(!busy, |ui| confirm(ui, git, c, &access))
                                    .inner;
                            },
                        );
                        return;
                    }
                    let simple = c.git_mode == GitMode::Simple;
                    let merging = git
                        .repo
                        .as_ref()
                        .is_some_and(|r| r.merging || r.conflicts().next().is_some());
                    if simple && git.repo.is_some() && !merging {
                        style.section(ui, c, "SYNCHRONIZATION", &mut |ui| {
                            ui.add_enabled_ui(!busy, |ui| controls(ui, git, c, &access, &mut job));
                        });
                    }
                    style.section(ui, c, "CURRENT STATE", &mut |ui| {
                        if let Some(repo) = &git.repo {
                            let upstream = if repo.remote.is_empty() {
                                "none"
                            } else {
                                &repo.remote
                            };
                            ui.horizontal_wrapped(|ui| {
                                ui.weak(tr("Branch"));
                                ref_badge(ui, c, &repo.branch);
                                ui.weak(tr("Upstream"));
                                ref_badge(ui, c, upstream);
                                super::dialogs::colored_badge(
                                    ui,
                                    c,
                                    &format!("{} pending files", repo.count),
                                    if repo.count > 0 { p.warning } else { p.accent },
                                );
                                badge(ui, c, &format!("{} ahead", repo.ahead));
                                badge(ui, c, &format!("{} behind", repo.behind));
                            });
                            if repo.no_remote {
                                let enabled = !busy && git.blocked(&access).is_none();
                                ui.add_enabled_ui(enabled, |ui| {
                                    ui.horizontal_wrapped(|ui| {
                                        ui.add(
                                            egui::TextEdit::singleline(&mut git.remote_url)
                                                .id_salt("remote_url")
                                                .desired_width(245.)
                                                .hint_text(tr("Add remote URL (origin)")),
                                        );
                                        if widgets::tool_text(ui, c, "Add origin").clicked() {
                                            job = Some(Job::AddRemote(git.remote_url.clone()));
                                        }
                                    });
                                });
                            }
                            if simple && !merging {
                                ui.add_enabled_ui(!busy, |ui| changed_files(ui, git, c, &mut job));
                            }
                            if let Some(error) = &repo.preflight {
                                ui.colored_label(p.error, tr_message(error));
                            }
                        } else if let Some(error) = &git.error {
                            ui.colored_label(p.error, tr_message(error));
                        } else if git.uninitialized {
                            ui.label(tr("This project has no Git repository."));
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
                            ui.colored_label(p.error, tr_message(reason));
                        } else if access.dirty {
                            ui.weak(tr(
                                "Save edited buffers before syncing or resolving a merge.",
                            ));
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
                                        ui.colored_label(p.error, tr_message(error));
                                    }
                                    None => (),
                                }
                            });
                        });
                    }
                    if git.repo.is_some() {
                        ui.add_enabled_ui(!busy && !git.refresh, |ui| {
                            if merging {
                                let dirty = access.dirty || git.blocked(&access).is_some();
                                style.section(ui, c, "Merge conflicts", &mut |ui| {
                                    conflicts(ui, git, c, &mut job, dirty, tabs)
                                });
                                return;
                            }
                            if c.git_mode == GitMode::Advanced {
                                controls(ui, git, c, &access, &mut job);
                                let mut worktree =
                                    |ui: &mut Ui, git: &mut Git, job: &mut Option<Job>| {
                                        changes(ui, git, c, s, &access, job);
                                        modal_callout(ui, c, false, |ui| {
                                            inspector(ui, git, c, s, job, &mut restore)
                                        });
                                    };
                                if ctx.content_rect().width() < 900. {
                                    worktree(ui, git, &mut job);
                                    history(ui, git, c, s, &mut job);
                                } else {
                                    ui.columns(2, |cols| {
                                        history(&mut cols[0], git, c, s, &mut job);
                                        worktree(&mut cols[1], git, &mut job);
                                    });
                                }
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
    for style in &crate::ui::styles::names() {
        let style = style.as_str();
        for mode in [GitMode::Simple, GitMode::Advanced] {
            let ctx = Context::default();
            let c = Config {
                ui_style: style.into(),
                git_mode: mode,
                ..Default::default()
            };
            let s = Strings::default();
            crate::ui::styles::apply(&ctx, &c, super::styles::active(&c).default_ui_font().1);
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
                            has("SYNCHRONIZATION"),
                            mode == GitMode::Simple,
                            "{style} {mode:?}"
                        );
                        assert!(has("Git Sync") || has("[Git Sync]"), "{style} {mode:?}");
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

#[test]
fn sync_button_gates_preserve_last_action() {
    let ctx = egui::Context::default();
    let mut git = Git::default();
    git.repo = Some(crate::integrations::git::Repository::default());
    git.last = Some(Ok("Already up to date."));
    ctx.run_ui(Default::default(), |ui| {
        for case in ["host", "guest", "session", "preflight", "ready"] {
            let access = Access {
                hosting: case == "host",
                guest: case == "guest",
                ..Default::default()
            };
            git.blocked = (case == "session").then(|| "Recover the isolated session.".into());
            git.repo.as_mut().unwrap().preflight =
                (case == "preflight").then(|| "Missing upstream.".into());
            for git_mode in [
                crate::config::GitMode::Simple,
                crate::config::GitMode::Advanced,
            ] {
                let config = crate::config::Config {
                    git_mode,
                    ..Default::default()
                };
                let button = sync_button(ui, &config, &git, &access);
                assert_eq!(button.enabled(), case == "ready", "{case} {git_mode:?}");
            }
            if case != "ready" {
                assert!(git.request_sync(&access).is_none());
                assert_eq!(
                    git.visible_result(&access),
                    Some(&Ok("Already up to date."))
                );
            }
        }
    })
    .textures_delta
    .clear();
}
