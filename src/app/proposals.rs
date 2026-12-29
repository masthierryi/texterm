//! What the AI or another person wrote, beside the text, until someone accepts it.
//!
//! The idea: no answer touches a document. The code of an answer, and the lines it says
//! it corrected, become a comparison like any other (`diff_view`), and only "Accept" writes
//! it, as one edit that can be undone. A comparison is of the text it was opened with: once
//! that changes it can no longer be accepted, and the button in the conversation makes
//! another. In: an `ai_panel::Edit`, or a problem to ask about. Out: an edit.
use super::*;
use crate::{diff::DiffDocument, i18n::tr, integrations::ai::Excerpt};
use ui::{ai_panel::Edit, diff_view::Source};

impl Texterm {
    /// Asks the AI why there is a problem, with the lines around it.
    pub(super) fn explain_problem(&mut self, problem: &Diagnostic, ctx: &Context) {
        self.go_to_problem(problem, ctx);
        let Some(chat) = &mut self.chat else { return };
        let buffer = &self.buffers[self.active];
        let path = buffer.path.clone().unwrap_or_default();
        let excerpt = Excerpt::around(path, buffer.rope(), problem.line);
        let question = message(
            tr("Explain this problem: {text}"),
            "text",
            &crate::i18n::tr_message(&problem.message),
        );
        chat.ask(
            ctx,
            &self.config,
            &self.strings,
            &self.project,
            buffer,
            (question, excerpt),
        );
        self.reveal(crate::panels::Panel::Chat);
    }

    /// Opens the comparison of an answer with the text.
    pub(super) fn propose(&mut self, edit: Edit) {
        let (range, text) = match edit {
            Edit::Insert(text) => {
                let cursor = self.active().cursor;
                (cursor..cursor, text)
            }
            Edit::Replace(text) => (self.active().selected(), text),
            Edit::Correct(excerpt, text) => {
                let is_here = self.active().path.as_ref() == Some(&excerpt.path);
                if !is_here && !self.open_project_file(excerpt.path.clone()) {
                    return;
                }
                let Some(range) = excerpt.find(self.active().rope()) else {
                    let text = "These lines changed after the question. Ask again to receive a correction for the current text.";
                    self.notices = Some(tr(text).into());
                    return;
                };
                (range, excerpt.corrected(&text))
            }
        };
        self.show_proposal(range, &text);
    }

    /// The comparison of the open document with this text in place of the range.
    pub(super) fn show_proposal(&mut self, range: std::ops::Range<usize>, text: &str) -> bool {
        if self.active().kind != BufferKind::Document {
            return false;
        }
        self.reviewing = None;
        let old = self.active().rope().clone();
        let mut new = old.clone();
        new.remove(range.clone());
        new.insert(range.start, text);
        let path = self.active().path.as_deref();
        let name = path
            .and_then(Path::file_name)
            .unwrap_or_default()
            .to_string_lossy();
        let old_text = old.to_string();
        let new_text = new.to_string();
        let source = format!("proposal {}", crate::files::sha256_hex(new_text.as_bytes()));
        let document = DiffDocument::proposal(&name, source, &old_text, &new_text);
        if document.hunks.is_empty() && document.non_textual_reason.is_none() {
            self.notices = Some(tr("The suggestion is equal to the current text.").into());
            return false;
        }
        self.diffs
            .remove(|view| matches!(view.source, Source::Proposal(_)));
        self.diffs.open(document, Source::Proposal(old));
        true
    }

    /// Whether the text a proposal was made for is still the one of the open document.
    pub(super) fn is_current(&self, base: &ropey::Rope) -> bool {
        self.active().rope() == base
    }

    /// Writes only what changed, so that the cursor of the others and the folds stay.
    pub(super) fn accept_proposal(&mut self, view: usize) {
        let document = &self.diffs.views[view].document;
        let new = match document.resolve() {
            Ok(new) => new,
            Err(reason) => return self.notices = Some(tr(reason).into()),
        };
        self.diffs.close(view);
        let old: Vec<char> = self.active().rope().chars().collect();
        let new: Vec<char> = new.chars().collect();
        let same = |(a, b): &(&char, &char)| a == b;
        let start = old.iter().zip(&new).take_while(same).count();
        let tail = old[start..].iter().rev().zip(new[start..].iter().rev());
        let end = tail.take_while(same).count();
        let text: String = new[start..new.len() - end].iter().collect();
        self.cancel_figure();
        self.completion = None;
        self.tabstops = None;
        self.buffers[self.active].replace(start..old.len() - end, &text);
        if let (Some(done), Some(root)) = (self.reviewing.take(), &self.project.project_root)
            && let Err(error) = crate::suggestions::remove(root, &done)
        {
            self.notices = Some(error.to_string());
        }
        self.focus_editor = true;
        self.reveal_cursor = true;
    }
}
