//! To suggest a change without making it, and to look at the ones others suggested.
//!
//! The idea: one window to suggest, with two destinations. In a session the suggestion is a
//! thread of the margin, which everyone sees at once; out of it, a file of the project
//! (`core::suggestions`), which travels by Git. The document is the same in both: only who
//! accepts changes it, after seeing the comparison. In: the selection. Out: a suggestion, or
//! the edit it asked for.
use super::*;
use crate::{
    files::paths::{confined_path, relative_to},
    i18n::tr,
    suggestions::{self, Suggestion},
};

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

/// The list on the screen.
pub(super) struct Listing {
    all: Vec<Suggestion>,
    broken: Vec<String>,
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
                esc: true,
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
        let author = match self.config.display_name.trim() {
            "" => whoami(),
            name => name.to_owned(),
        };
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

    pub(super) fn open_suggestions(&mut self) {
        let root = self.project.project_root.as_deref();
        let (all, broken) = root.map(suggestions::all).unwrap_or_default();
        self.suggestions = Some(Listing { all, broken });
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
                    for (i, one) in listing.all.iter().enumerate() {
                        card(ui, c).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal_wrapped(|ui| {
                                ui.strong(&one.author);
                                ui.weak(format!("{} · {}", one.file, one.date));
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
                esc: true,
                ..Default::default()
            }
            .modal_footer(ui, c)
        });
        let is_closed = modal.inner.is_some() || modal.should_close();
        if let Some(i) = compare {
            let one = self.suggestions.take().unwrap().all.remove(i);
            self.compare_suggestion(one);
        } else if let Some(i) = refuse {
            let one = &self.suggestions.as_ref().unwrap().all[i];
            let root = self.project.project_root.clone().unwrap_or_default();
            if let Err(error) = suggestions::remove(&root, one) {
                self.notices = Some(error.to_string());
            }
            self.open_suggestions();
        } else if is_closed {
            self.suggestions = None;
            self.focus_editor = true;
        }
    }

    /// Opens its document and shows it beside the text; accepting takes it out of the file.
    pub(super) fn compare_suggestion(&mut self, one: Suggestion) {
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
        let Some(place) = one.place(&rope.to_string()) else {
            let text = "The words this suggestion replaces are no longer in the document.";
            self.notices = Some(tr(text).into());
            return;
        };
        let range = rope.byte_to_char(place.start)..rope.byte_to_char(place.end);
        if self.show_proposal(range, &one.after) {
            self.reviewing = Some(one);
        }
    }
}

/// The name of who uses the computer, when the settings have none.
fn whoami() -> String {
    let name = std::env::var(if cfg!(windows) { "USERNAME" } else { "USER" });
    name.unwrap_or_else(|_| "someone".into())
}
