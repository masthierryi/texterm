use super::{help_modals, widgets};
use crate::{
    config::Config,
    i18n::{Strings, message},
    integrations::git::{File, Git, Job},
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
    let height = ui.available_height();
    ScrollArea::vertical()
        .id_salt("changes")
        .auto_shrink([false, false])
        .max_height(height * 0.43)
        .show(ui, |ui| {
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
                        let button = widgets::tool_text(
                            ui,
                            c,
                            if staged { &s.git_minus } else { &s.key_plus },
                        );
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
        });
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
    ScrollArea::vertical()
        .id_salt("history")
        .min_scrolled_height(0.)
        .show(ui, |ui| {
            if repo.history.is_empty() {
                ui.weak(&s.git_no_history);
            }
            for commit in &repo.history {
                let label = format!("{}  {}  {}", commit.hash, commit.age, commit.subject);
                if link(ui, &label) {
                    *job = Some(Job::History(commit.hash.clone(), None));
                }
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
        ScrollArea::vertical()
            .id_salt(("commit_files", hash))
            .max_height(ui.available_height() * 0.28)
            .show(ui, |ui| {
                for file in &view.files {
                    if link(ui, &file_label(s, file)) {
                        *job = Some(Job::History(hash.clone(), Some(file.clone())));
                    }
                }
            });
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
    let lines: Vec<_> = content.lines().collect();
    let height = ui.text_style_height(&egui::TextStyle::Monospace);
    ui.spacing_mut().item_spacing.y = 0.;
    ScrollArea::both()
        .id_salt((&view.hash, &view.path, snapshot))
        .auto_shrink([false, false])
        .show_rows(ui, height, lines.len(), |ui, range| {
            for line in &lines[range] {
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
                    Label::new(RichText::new(*line).monospace().color(color))
                        .extend()
                        .selectable(true),
                );
            }
        });
}

pub fn show(ctx: &Context, git: &mut Git, c: &Config, s: &Strings) -> (bool, Option<String>) {
    let p = theme::palette(c);
    let mut job = None;
    let mut restore = None;
    let busy = git.busy();
    let escape = ctx.input(|i| i.key_pressed(egui::Key::Escape));
    let modal = help_modals::modal("source_control".into())
        .frame(
            egui::Frame::popup(&ctx.global_style())
                .fill(p.bg)
                .stroke((1., p.border)),
        )
        .show(ctx, |ui| {
            ui.set_width((ctx.content_rect().width() - 70.).clamp(270., 1060.));
            let mut close = false;
            ui.horizontal(|ui| {
                ui.heading(&s.git_title);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    close = widgets::tool_text(ui, c, &s.git_close)
                        .on_hover_text(&s.close)
                        .clicked();
                    if let Some(repo) = &git.repo {
                        ui.add(
                            Label::new(
                                RichText::new(format!("{}  {}", repo.branch, repo.remote))
                                    .monospace(),
                            )
                            .truncate(),
                        );
                    }
                });
            });
            ui.separator();
            if busy {
                ui.weak(&s.git_busy);
            }
            if let Some(err) = &git.error {
                ui.colored_label(p.error, err);
            } else if !busy && git.repo.is_none() {
                ui.weak(&s.git_none);
            }
            if git.repo.is_some() {
                ui.add_enabled_ui(!busy, |ui| {
                    let height = (ctx.content_rect().height() - 155.).clamp(170., 660.);
                    ui.set_height(height);
                    let painter = ui.painter().clone();
                    ui.columns(2, |cols| {
                        let x = (cols[0].max_rect().right() + cols[1].max_rect().left()) / 2.;
                        let top = cols[0].max_rect().top();
                        painter.vline(x, top..=top + height, (1., p.border));
                        for col in cols.iter_mut() {
                            col.set_height(height);
                        }
                        changes(&mut cols[0], git, c, s, &mut job);
                        inspector(&mut cols[1], git, c, s, &mut job, &mut restore);
                    });
                });
            }
            close
        });
    if let Some(job) = job {
        git.start(ctx, s, job);
    }
    (
        escape || modal.inner || modal.should_close() || restore.is_some(),
        restore,
    )
}
