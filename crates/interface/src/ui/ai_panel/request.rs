//! The request in progress of a conversation.
//!
//! The idea: the text around the cursor is taken at the moment of sending and goes with
//! the name of the file and the lines, so that the answer can cite them. The answer
//! arrives in pieces through a channel; to stop is to drop the channel. In: the draft.
//! Out: the answer.
use super::*;
use crate::modules::Module;
use std::{
    ops::Range,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::Instant,
};

pub(super) fn context_span(b: &DocumentBuffer, include: bool) -> Option<Range<usize>> {
    if !include || b.kind != BufferKind::Document || b.len() == 0 {
        return None;
    }
    let selected = b.selected();
    if !selected.is_empty() {
        return Some(selected);
    }
    Some(ai::context_range(b.rope(), b.cursor))
}

pub(super) fn context_label(b: &DocumentBuffer, span: &Range<usize>) -> String {
    format!(
        "context L{}-L{}",
        b.rope().char_to_line(span.start) + 1,
        b.rope().char_to_line(span.end.saturating_sub(1)) + 1
    )
}

/// The files that went along, and the answer.
type Answer = Result<(Attached, String), String>;

struct Attached {
    files: Vec<String>,
    truncated: Vec<String>,
}

// A request owns its channels. Closing the tab, changing the project, clearing or
// stopping drops who receives, and not even a late answer enters.
pub(super) struct Pending {
    pub user: Message,
    pub partial: String,
    pub retry: Option<usize>,
    model: String,
    mode: &'static str,
    start: Instant,
    cancelled: Arc<AtomicBool>,
    deltas: Receiver<String>,
    answer: Receiver<Answer>,
}

impl Pending {
    pub fn metadata(&self) -> String {
        format!(
            "{} · {} · {:.1}s",
            self.model,
            self.mode,
            self.start.elapsed().as_secs_f32()
        )
    }
}

impl Drop for Pending {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Release);
    }
}

impl Tab {
    pub(super) fn include_context(&self, c: &Config) -> bool {
        self.draft
            .include_context
            .unwrap_or(c.ai_include_active_context)
    }

    pub(super) fn stop(&mut self) {
        if let Some(mut pending) = self.draft.pending.take()
            && pending.retry.is_none()
        {
            self.draft.prompt = std::mem::take(&mut pending.user.content);
        }
    }

    pub(super) fn send(
        &mut self,
        ctx: &egui::Context,
        c: &Config,
        s: &Strings,
        b: &DocumentBuffer,
        root: Option<PathBuf>,
        retry: Option<usize>,
    ) {
        if self.draft.pending.is_some() || !c.has(Module::Ai) {
            return;
        }
        let history = &self.history.messages;
        let (mut user, end, include) = match retry {
            Some(i) if i > 0 && i < history.len() && history[i - 1].role == "user" => {
                let m = &history[i - 1];
                (m.clone(), i - 1, m.context.is_some())
            }
            Some(_) => return,
            None if self.draft.prompt.trim().is_empty() => return,
            None => (
                Message::new("user", std::mem::take(&mut self.draft.prompt)),
                history.len(),
                self.include_context(c),
            ),
        };
        if retry.is_none() {
            user.files.clone_from(&self.draft.files);
            user.excerpt = self.draft.excerpt.take();
        }
        let span = context_span(b, include && user.excerpt.is_none());
        user.context = span.as_ref().map(|r| context_label(b, r));
        user.truncated.clear();
        let context = span.map(|r| (b.rope().clone(), r));
        let mut messages = history[end.saturating_sub(ai::MAX_HISTORY_TURNS - 1)..end].to_vec();
        messages.push(user.clone());
        let client = ai::Client::new(c, &self.history.model);
        let strings = s.clone();
        let format = b.format();
        let (tx, deltas) = mpsc::channel();
        let cancelled = Arc::new(AtomicBool::new(false));
        let stop = cancelled.clone();
        let repaint = ctx.clone();
        self.draft.error = None;
        let answer = background(ctx, move || {
            let last = messages.last_mut().unwrap();
            ai::attach(root.as_deref(), last, &strings, format)?;
            if let Some((rope, range)) = context {
                last.content
                    .push_str(&format!("\n\nOpen file, in {}:\n", format.name()));
                last.content.push_str(&rope.slice(range).to_string());
            }
            let attached = Attached {
                files: std::mem::take(&mut last.files),
                truncated: std::mem::take(&mut last.truncated),
            };
            if stop.load(Ordering::Acquire) {
                return Err(strings.ai_busy_error.clone());
            }
            client
                .stream(&strings, &messages, |delta| {
                    if stop.load(Ordering::Acquire) {
                        return false;
                    }
                    if !delta.is_empty() {
                        if tx.send(delta.to_owned()).is_err() {
                            return false;
                        }
                        repaint.request_repaint();
                    }
                    true
                })
                .map(|text| (attached, text))
        });
        self.draft.pending = Some(Pending {
            user,
            retry,
            partial: String::new(),
            model: self.history.model.clone(),
            mode: widgets::chat_mode(c),
            start: Instant::now(),
            cancelled,
            deltas,
            answer,
        });
    }

    pub(super) fn poll(&mut self, dir: Option<&Path>, s: &Strings) {
        let Some(pending) = self.draft.pending.as_mut() else {
            return;
        };
        for chunk in pending.deltas.try_iter() {
            pending.partial.push_str(&chunk);
        }
        let result = match pending.answer.try_recv() {
            Ok(result) => result,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(_) => Err(s.ai_busy_error.clone()),
        };
        match result {
            Ok((attached, text)) => {
                let mut assistant = Message::new("assistant", text);
                assistant.metadata = Some(pending.metadata());
                pending.user.files = attached.files;
                pending.user.truncated = attached.truncated;
                let pair = [pending.user.clone(), assistant];
                if let Some(i) = pending.retry {
                    self.history.messages.splice(i - 1..=i, pair);
                } else {
                    self.history.messages.extend(pair);
                    self.draft.include_context = None;
                    self.draft.files.clear();
                    self.draft.estimate = Default::default();
                }
                self.draft.pending = None;
                self.save(dir, s);
            }
            Err(error) => {
                self.stop();
                self.draft.error = Some(error);
            }
        }
    }
}
