//! To suggest a change without making it, and to look at the ones others suggested.
//!
//! The idea: one window to suggest, with two destinations. In a session the suggestion is a
//! thread of the margin, which everyone sees at once; out of it, a file of the project
//! (`core::suggestions`), which travels by Git. The document is the same in both: only who
//! accepts changes it, after seeing the comparison. What others suggested is told once, and
//! is reviewed one after the other in the comparison itself. In: the selection. Out: a
//! suggestion, or the edit it asked for.
use super::*;
use crate::{
    files::paths::{confined_path, relative_to},
    i18n::tr,
    suggestions::{self, Suggestion},
};
use std::time::{Duration, Instant};
use ui::diff_view::{About, Source};

/// A suggestion being written.
pub(super) struct Writing {
    /// In characters.
    range: std::ops::Range<usize>,
    before: String,
    after: String,
    reason: String,
}

#[cfg(test)]
impl Writing {
    pub(super) fn write(&mut self, after: &str, reason: &str) {
        (self.after, self.reason) = (after.into(), reason.into());
    }
}

/// A suggestion to answer. In a session it is a thread of the margin, and has its name.
#[derive(Clone)]
pub(super) struct Waiting {
    one: Suggestion,
    thread: Option<String>,
}

impl Waiting {
    /// The words of a thread change with the document; its name does not.
    fn is(&self, other: &Self) -> bool {
        match &self.thread {
            Some(_) => self.thread == other.thread,
            None => other.thread.is_none() && self.one == other.one,
        }
    }
}

/// The list on the screen.
pub(super) struct Listing {
    pub(super) all: Vec<Waiting>,
    broken: Vec<String>,
}

/// What was already told about the suggestions of others.
#[derive(Default)]
pub(super) struct Told {
    known: Vec<Waiting>,
    /// The state of the folder that was read, and when to look at the session again.
    revision: Option<u64>,
    due: Option<Instant>,
    /// The names in the notice on the screen, and how many suggestions wait.
    pub(super) notice: Option<(Vec<String>, usize)>,
}

/// `Ana, Bia and Zé`.
fn in_words(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [first @ .., last] => format!("{} {} {last}", first.join(", "), tr("and")),
    }
}

impl Texterm {
    pub(super) fn suggest(&mut self) {
        let buffer = self.active();
        let range = match buffer.selected() {
            range if range.is_empty() => {
                let line = buffer.line();
                buffer.rope().line_to_char(line)..buffer.line_end(line)
            }
            range => range,
        };
        let is_ready = buffer.shared_id().is_some()
            || buffer.path.is_some() && self.project.project_root.is_some();
        if !is_ready {
            self.notices =
                Some(tr("Open a project folder to suggest changes to its files.").into());
            return;
        }
        if self.asks_name(naming::After::Suggest) {
            return;
        }
        let buffer = self.active();
        let before = buffer.rope().slice(range.clone()).to_string();
        self.suggesting = Some(Writing {
            range,
            after: before.clone(),
            before,
            reason: String::new(),
        });
    }

    pub(super) fn suggest_dialog(&mut self, ctx: &Context) {
        use ui::dialogs::*;
        let Some(writing) = &mut self.suggesting else {
            return;
        };
        let modal = modal_shell(ctx, &self.config, "suggest", "Suggest a change", |ui| {
            let text = "The document stays as it is. Your suggestion appears beside it, for someone to accept or refuse.";
            ui.add(egui::Label::new(egui::RichText::new(tr(text)).weak()).wrap());
            ui.add_space(4.);
            let field = egui::TextEdit::multiline(&mut writing.after)
                .font(egui::TextStyle::Monospace)
                .desired_width(f32::INFINITY)
                .desired_rows(4);
            let field = egui::ScrollArea::vertical()
                .max_height(260.)
                .show(ui, |ui| ui.add(field));
            if ctx.memory(|memory| memory.focused().is_none()) {
                field.inner.request_focus();
            }
            ui.label(tr("Reason (optional)"));
            let reason = ui::widgets::field(ui, &mut writing.reason);
            ui.add(reason.desired_width(f32::INFINITY));
            Footer {
                cancel: &self.strings.cancel,
                primary: "Suggest",
                blocked: writing.after == writing.before,
                ..Default::default()
            }
            .modal_footer(ui, &self.config)
            .map(|choice| choice == Choice::Primary)
        });
        match modal
            .inner
            .or_else(|| modal.should_close().then_some(false))
        {
            Some(true) => {
                let writing = self.suggesting.take().unwrap();
                if let Err(error) = self.send_suggestion(writing) {
                    self.notices = Some(error.to_string());
                }
            }
            Some(false) => self.suggesting = None,
            None => return,
        }
        self.focus_editor = true;
    }

    pub(super) fn send_suggestion(&mut self, writing: Writing) -> io::Result<()> {
        let author = self.config.display_name.trim().to_owned();
        let buffer = &mut self.buffers[self.active];
        if buffer.shared_id().is_some() {
            let reason = match writing.reason.trim() {
                "" => tr("Suggested change"),
                reason => reason,
            };
            let sent = buffer.create_review_as(writing.range, reason, &author);
            let sent = sent.and_then(|id| buffer.suggest_review(&id, &writing.after, &author));
            return sent.ok_or_else(|| io::Error::other(tr("Select a text to suggest a change.")));
        }
        let (Some(root), Some(path)) = (&self.project.project_root, &buffer.path) else {
            return Err(io::ErrorKind::NotFound.into());
        };
        let rope = buffer.rope();
        let range = rope.char_to_byte(writing.range.start)..rope.char_to_byte(writing.range.end);
        let file = relative_to(path, root).to_string_lossy().replace('\\', "/");
        let mut made = Suggestion::new(file, &author, &rope.to_string(), range, writing.after);
        made.reason = writing.reason.trim().into();
        suggestions::add(root, made)?;
        let text = "Suggestion saved in the folder \"suggestions\". Send it with the project, by Git or as you prefer.";
        self.notices = Some(tr(text).into());
        Ok(())
    }

    /// The ones in the files of the project and in the open documents of a session.
    pub(super) fn waiting(&self) -> Listing {
        let root = self.project.project_root.as_deref();
        let (all, broken) = root.map(suggestions::all).unwrap_or_default();
        let alone = |one| Waiting { one, thread: None };
        let mut all: Vec<_> = all.into_iter().map(alone).collect();
        for buffer in self.buffers.iter().filter(|b| b.shared_id().is_some()) {
            let (Some(root), Some(path)) = (root, &buffer.path) else {
                continue;
            };
            let file = relative_to(path, root).to_string_lossy().replace('\\', "/");
            let rope = buffer.rope();
            for thread in buffer.reviews().into_iter().filter(|t| !t.resolved) {
                let (Some(span), Some(after)) = (thread.span, thread.suggestion) else {
                    continue;
                };
                let (author, reason) = &thread.messages[0];
                let range = rope.char_to_byte(span.start)..rope.char_to_byte(span.end);
                let mut one =
                    Suggestion::new(file.clone(), author, &rope.to_string(), range, after);
                one.reason.clone_from(reason);
                // The conversation does not say when it began.
                one.date.clear();
                let thread = Some(thread.id);
                all.push(Waiting { one, thread });
            }
        }
        Listing { all, broken }
    }

    pub(super) fn open_suggestions(&mut self) {
        self.suggestions = Some(self.waiting());
    }

    /// Looks for suggestions of others that were not told yet: when the files of the project
    /// change and, in a session, each second.
    pub(super) fn watch_suggestions(&mut self, ctx: &Context) {
        let told = &mut self.told;
        let is_shared = self.collaboration.running();
        let is_due = is_shared && told.due.is_none_or(|due| Instant::now() >= due);
        if told.revision == Some(self.project.revision) && !is_due {
            return;
        }
        told.revision = Some(self.project.revision);
        if is_shared {
            told.due = Some(Instant::now() + Duration::from_secs(1));
            ctx.request_repaint_after(Duration::from_secs(1));
        }
        let me = crate::editor::buffer::replica::author_name(&self.config.display_name);
        let is_mine =
            |one: &Suggestion| one.author == self.config.display_name.trim() || one.author == me;
        let mut others = self.waiting().all;
        others.retain(|own| !is_mine(&own.one));
        let is_known = |own: &Waiting| self.told.known.iter().any(|old| old.is(own));
        let has_news = others.iter().any(|own| !is_known(own));
        let mut names: Vec<_> = others.iter().map(|own| own.one.author.clone()).collect();
        names.sort();
        names.dedup();
        if has_news {
            self.told.notice = Some((names, others.len()));
        } else if self.told.notice.is_some() {
            // What was answered meanwhile leaves the notice.
            self.told.notice = (!others.is_empty()).then_some((names, others.len()));
        }
        self.told.known = others;
    }

    /// The notice in the corner, until it is answered.
    pub(super) fn suggestion_notice(&mut self, ctx: &Context) {
        if self.modal_open() || self.reviewing.is_some() {
            return;
        }
        let Some((names, count)) = &self.told.notice else {
            return;
        };
        let c = &self.config;
        let text = match count {
            1 => message(
                tr("1 suggestion waits, from {names}."),
                "names",
                &in_words(names),
            ),
            _ => {
                let text = tr("{count} suggestions wait, from {names}.");
                let text = message(text, "count", &count.to_string());
                message(&text, "names", &in_words(names))
            }
        };
        let (mut review, mut later) = (false, false);
        let above = -ui::styles::active(c).row_height(c) - 20.;
        egui::Area::new(Id::new("suggestions-notice"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::RIGHT_BOTTOM, vec2(-16., above))
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_max_width(320.);
                    ui.add(egui::Label::new(text).wrap());
                    ui.horizontal(|ui| {
                        review = ui::widgets::primary(ui, c, "Review suggestions").clicked();
                        later = ui::widgets::tool_text(ui, c, "Later").clicked();
                    });
                });
            });
        if review || later {
            self.told.notice = None;
        }
        if review && let Some(first) = self.told.known.first().cloned() {
            self.review(first);
        }
    }

    pub(super) fn suggestions_dialog(&mut self, ctx: &Context) {
        use ui::dialogs::*;
        let Some(listing) = &self.suggestions else {
            return;
        };
        let (mut compare, mut refuse) = (None, None);
        let c = &self.config;
        let modal = modal_shell(ctx, c, "suggestions", "Suggestions", |ui| {
            if listing.all.is_empty() {
                ui.weak(tr("No suggestion waits in this project."));
            }
            for name in &listing.broken {
                let text = message(tr("{file} could not be read."), "file", name);
                ui.colored_label(crate::theme::palette(c).warning, text);
            }
            egui::ScrollArea::vertical()
                .max_height(380.)
                .show(ui, |ui| {
                    for (i, Waiting { one, .. }) in listing.all.iter().enumerate() {
                        card(ui, c).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal_wrapped(|ui| {
                                ui.strong(&one.author);
                                let when = [one.file.as_str(), &one.date];
                                let when = when.into_iter().filter(|text| !text.is_empty());
                                ui.weak(when.collect::<Vec<_>>().join(" · "));
                            });
                            if !one.reason.is_empty() {
                                ui.add(egui::Label::new(&one.reason).wrap());
                            }
                            ui.horizontal(|ui| {
                                if ui::widgets::tool_text(ui, c, "Compare").clicked() {
                                    compare = Some(i);
                                }
                                if ui::widgets::tool_text(ui, c, "Refuse").clicked() {
                                    refuse = Some(i);
                                }
                            });
                        });
                    }
                });
            Footer {
                cancel: "Close",
                ..Default::default()
            }
            .modal_footer(ui, c)
        });
        let is_closed = modal.inner.is_some() || modal.should_close();
        if let Some(i) = compare {
            let own = self.suggestions.take().unwrap().all.remove(i);
            self.review(own);
        } else if let Some(i) = refuse {
            let own = self.suggestions.take().unwrap().all.remove(i);
            self.settle(&own);
            self.open_suggestions();
        } else if is_closed {
            self.suggestions = None;
            self.focus_editor = true;
        }
    }

    /// Accepted or refused: it leaves its file, or its thread closes.
    fn settle(&mut self, own: &Waiting) {
        if let Some(thread) = &own.thread {
            for buffer in &mut self.buffers {
                buffer.resolve_review(thread, true);
            }
            return;
        }
        let root = self.project.project_root.clone().unwrap_or_default();
        if let Err(error) = suggestions::remove(&root, &own.one) {
            self.notices = Some(error.to_string());
        }
    }

    /// Settles the one on the screen and goes on to the one that takes its place.
    pub(super) fn finish_suggestion(&mut self) {
        let Some(done) = self.reviewing.take() else {
            return;
        };
        let place = self.waiting().all.iter().position(|own| own.is(&done));
        self.settle(&done);
        let mut left = self.waiting().all;
        if !left.is_empty() && self.notices.is_none() {
            let next = place.unwrap_or(0).min(left.len() - 1);
            self.review(left.remove(next));
        }
    }

    pub(super) fn refuse_suggestion(&mut self) {
        self.diffs
            .remove(|view| matches!(view.source, Source::Proposal(_)));
        self.focus_editor = true;
        self.finish_suggestion();
    }

    pub(super) fn another_suggestion(&mut self, forward: bool) {
        let mut all = self.waiting().all;
        if all.is_empty() {
            return;
        }
        let Some(now) = &self.reviewing else {
            return;
        };
        let now = all.iter().position(|own| own.is(now)).unwrap_or(0);
        let step = if forward { 1 } else { all.len() - 1 };
        self.review(all.remove((now + step) % all.len()));
    }

    /// Compares again when the text changed under the suggestion on the screen. Whether it
    /// did, and the view is another one.
    pub(super) fn follow_suggestion(&mut self, view: usize) -> bool {
        let Source::Proposal(base) = &self.diffs.views[view].source else {
            return false;
        };
        if self.reviewing.is_none() || self.is_current(base) {
            return false;
        }
        let own = self.reviewing.take().unwrap();
        self.diffs.close(view);
        self.review(own);
        true
    }

    /// Whether the suggestion on the screen is of a session where this person only reads.
    pub(super) fn is_locked_thread(&self) -> bool {
        let own = self.reviewing.as_ref();
        own.is_some_and(|own| own.thread.is_some())
            && !self.collaboration.review_writable(self.active())
    }

    /// Opens its document and shows it beside the text; accepting takes it out of the file.
    #[cfg(test)]
    pub(super) fn compare_suggestion(&mut self, one: Suggestion) {
        self.review(Waiting { one, thread: None });
    }

    pub(super) fn review(&mut self, own: Waiting) {
        let Waiting { one, thread } = &own;
        // The file came from someone else: it may only name a document of this project.
        let root = self.project.project_root.clone().unwrap_or_default();
        let path = confined_path(&root, Path::new(&one.file)).ok();
        let path = path.filter(|path| path.is_file() && crate::project::compiles(path));
        let is_open = path.is_some_and(|path| {
            self.active().path.as_ref() == Some(&path) || self.open_project_file(path)
        });
        if !is_open {
            let text = message(
                tr("{file} is not a document of this project."),
                "file",
                &one.file,
            );
            self.notices = Some(text);
            return;
        }
        let rope = self.active().rope().clone();
        let span = thread.as_ref().and_then(|thread| {
            let mut threads = self.active().reviews().into_iter();
            threads.find(|own| own.id == *thread)?.span
        });
        let span = span.map(|span| rope.char_to_byte(span.start)..rope.char_to_byte(span.end));
        let Some(place) = span.or_else(|| one.place(&rope.to_string())) else {
            let text = "The words this suggestion replaces are no longer in the document.";
            self.notices = Some(tr(text).into());
            return;
        };
        let range = rope.byte_to_char(place.start)..rope.byte_to_char(place.end);
        if self.show_proposal(range, &one.after) {
            let all = self.waiting().all;
            let at = all.iter().position(|other| other.is(&own)).unwrap_or(0);
            let about = About {
                author: one.author.clone(),
                date: one.date.clone(),
                reason: one.reason.clone(),
                place: (at + 1, all.len()),
            };
            self.reviewing = Some(own);
            if let Some(view) = self.diffs.views.last_mut() {
                view.about = Some(about);
            }
        }
    }
}
