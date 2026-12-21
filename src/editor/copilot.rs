use super::buffer::DocumentBuffer;
use crate::{
    config::Config,
    i18n::Strings,
    integrations::{
        ai::{self, Client, Message},
        background,
    },
    theme::Palette,
};
use ropey::Rope;
use std::{
    sync::mpsc::{Receiver, TryRecvError},
    time::{Duration, Instant},
};

const SYSTEM: &str = "Complete the LaTeX at <CURSOR>. Output ONLY raw LaTeX continuation (max 2 lines, no markdown fences, no commentary).";

struct Target {
    source: Rope,
    cursor: usize,
    manual: bool,
}
impl Target {
    fn matches(&self, b: &DocumentBuffer) -> bool {
        b.same_revision(&self.source) && self.cursor == b.cursor && b.selected().is_empty()
    }
    fn context(&self) -> String {
        let mut text = String::new();
        let start = self
            .source
            .char_to_line(ai::context_range(&self.source, self.cursor).start);
        for line in self.source.lines().take(start) {
            let line = line.to_string();
            let trimmed = line.trim_start();
            if trimmed.starts_with("\\begin{document}") {
                break;
            }
            if trimmed.starts_with("\\usepackage") {
                text.push_str(trimmed.trim_end());
                text.push('\n');
            }
        }
        text.push_str(&ai::window(&self.source, self.cursor));
        text
    }
}

#[derive(Default)]
pub struct Copilot {
    target: Option<Target>,
    due: Option<Instant>,
    pending: Option<Receiver<Result<String, String>>>,
    suggestion: Option<String>,
}
impl Copilot {
    pub fn dismiss(&mut self) {
        self.target = None;
        self.due = None;
        self.suggestion = None;
        // Drain outstanding requests before starting another automatic completion.
    }
    pub fn schedule(&mut self, b: &DocumentBuffer, manual: bool) {
        self.dismiss();
        if manual {
            self.pending = None;
        }
        self.target = Some(Target {
            source: b.rope().clone(),
            cursor: b.cursor,
            manual,
        });
        self.due = Some(
            Instant::now()
                + if manual {
                    Duration::ZERO
                } else {
                    Duration::from_millis(900)
                },
        );
    }
    pub fn update(
        &mut self,
        ctx: &egui::Context,
        c: &Config,
        s: &Strings,
        b: &DocumentBuffer,
    ) -> Option<String> {
        if self
            .target
            .as_ref()
            .is_some_and(|t| !t.matches(b) || !t.manual && !c.ai_include_active_context)
        {
            self.dismiss();
        }
        if let Some(rx) = &self.pending {
            let result = match rx.try_recv() {
                Ok(result) => result,
                Err(TryRecvError::Empty) => return None,
                Err(_) => Err(s.ai_busy_error.clone()),
            };
            self.pending = None;
            if self.due.is_none()
                && let Some(target) = &self.target
            {
                match result {
                    Ok(body) => self.suggestion = continuation(&body),
                    Err(error) if target.manual => return Some(error),
                    Err(_) => {}
                }
            }
        }
        if let Some(due) = self.due
            && let Some(target) = &self.target
        {
            if let Some(wait) = due.checked_duration_since(Instant::now()) {
                ctx.request_repaint_after(wait);
            } else {
                self.due = None;
                let client = Client::new(c, &c.ai_model);
                let strings = s.clone();
                let request = Target {
                    source: target.source.clone(),
                    ..*target
                };
                self.pending = Some(background(ctx, move || {
                    let messages = [
                        Message::new("system", SYSTEM.into()),
                        Message::new("user", request.context()),
                    ];
                    client.complete(&strings, &messages, true)
                }));
            }
        }
        None
    }
    pub fn accept(&mut self, b: &mut DocumentBuffer) -> bool {
        let suggestion = self
            .suggestion
            .take()
            .filter(|_| self.target.as_ref().is_some_and(|t| t.matches(b)));
        self.dismiss();
        if let Some(text) = suggestion {
            b.replace(b.cursor..b.cursor, &text);
            true
        } else {
            false
        }
    }
    pub fn paint(
        &self,
        ui: &egui::Ui,
        b: &DocumentBuffer,
        caret: egui::Rect,
        font: &egui::FontId,
        p: Palette,
    ) {
        if let Some(text) = &self.suggestion
            && self.target.as_ref().is_some_and(|t| t.matches(b))
        {
            let color = p.fg.lerp_to_gamma(p.bg, 0.55);
            let mut job = egui::text::LayoutJob::default();
            job.append(
                text,
                0.,
                egui::TextFormat {
                    font_id: font.clone(),
                    italics: true,
                    color,
                    ..Default::default()
                },
            );
            let galley = ui.painter().layout_job(job);
            let pos = caret.left_top() + egui::vec2(2., 0.);
            ui.painter()
                .rect_filled(egui::Rect::from_min_size(pos, galley.size()), 0., p.bg);
            ui.painter().galley(pos, galley, color);
        }
    }
}

fn continuation(body: &str) -> Option<String> {
    let text = body
        .lines()
        .filter(|line| !line.trim_start().starts_with("```"))
        .take(2)
        .collect::<Vec<_>>()
        .join("\n");
    (!text.trim().is_empty()).then_some(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::buffer::BufferKind;

    #[test]
    fn caps_context_and_rejects_stale_suggestions() {
        let text = format!(
            "\\usepackage{{x}}\n\\begin{{document}}\n{}",
            (0..100).map(|n| format!("l{n}\n")).collect::<String>()
        );
        let mut b = DocumentBuffer::new(None, BufferKind::Tex, &text);
        b.cursor = b.rope().line_to_char(62);
        let mut cp = Copilot::default();
        cp.schedule(&b, false);
        let context = cp.target.as_ref().unwrap().context();
        assert!(context.starts_with("\\usepackage{x}\nl20\n"));
        assert!(context.ends_with("l80\n"));
        assert!(context.contains("<CURSOR>l60"));
        cp.suggestion = continuation(" first\nsecond\nthird");
        assert_eq!(cp.suggestion.as_deref(), Some(" first\nsecond"));
        b.cursor += 1;
        assert!(!cp.accept(&mut b));
        cp.schedule(&b, true);
        cp.suggestion = Some("ç ã é 🙂".into());
        let changes = b.trace_mutations();
        let at = b.cursor;
        assert!(cp.accept(&mut b));
        assert_eq!(
            changes.try_recv().unwrap(),
            (
                crate::editor::buffer::MutationOrigin::LocalUser,
                1,
                at..at,
                "ç ã é 🙂".into()
            )
        );
        b.undo();
        assert_eq!(*b.rope(), text);
    }
}
