use super::{
    ai::{self, Client, Message},
    background,
};
use crate::{config::Config, editor::buffer::DocumentBuffer, i18n::Strings, theme::Palette};
use ropey::Rope;
use std::{
    sync::mpsc::{Receiver, TryRecvError},
    time::{Duration, Instant},
};

const SYSTEM: &str = "Continue the LaTeX document at <CURSOR>, in its language and style. Finish what is being written: the sentence, the paragraph, the list, the equation or the environment, up to 12 lines. Do not repeat what is around the cursor. Output ONLY the raw text to insert, with no markdown fences and no commentary.";
/// Lines of a suggestion.
const LINES: usize = 12;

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
    /// The last trouble told, not to repeat it at every pause.
    told: Option<String>,
}
/// Why there is no suggestion. One that was asked for deserves a window.
pub struct Trouble {
    pub text: String,
    pub is_asked: bool,
}
impl Copilot {
    pub fn is_showing(&self, b: &DocumentBuffer) -> bool {
        self.suggestion.is_some() && self.target.as_ref().is_some_and(|t| t.matches(b))
    }
    /// Whether this is what the suggestion has next.
    pub fn expects(&self, text: &str) -> bool {
        self.suggestion
            .as_ref()
            .is_some_and(|s| s.len() > text.len() && s.starts_with(text))
    }
    /// After typing what it suggested, the rest of the suggestion stays.
    pub fn follow(&mut self, b: &DocumentBuffer, text: &str) -> bool {
        let count = text.chars().count();
        let (Some(target), Some(suggestion)) = (&mut self.target, &mut self.suggestion) else {
            return false;
        };
        let is_next = b.cursor == target.cursor + count
            && b.len() == target.source.len_chars() + count
            && suggestion.starts_with(text);
        if is_next {
            suggestion.drain(..text.len());
            target.source = b.rope().clone();
            target.cursor = b.cursor;
        }
        is_next
    }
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
    ) -> Option<Trouble> {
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
                    Ok(body) => {
                        self.suggestion = continuation(&body);
                        self.told = None;
                    }
                    Err(text) => {
                        let is_asked = target.manual;
                        if is_asked || self.told.as_ref() != Some(&text) {
                            self.told = Some(text.clone());
                            return Some(Trouble { text, is_asked });
                        }
                    }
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
    /// Takes only the next word.
    pub fn accept_word(&mut self, b: &mut DocumentBuffer) -> bool {
        if !self.is_showing(b) {
            return false;
        }
        let Some(suggestion) = &self.suggestion else {
            return false;
        };
        let letters = suggestion.trim_start();
        let start = suggestion.len() - letters.len();
        let end = letters.find(char::is_whitespace).unwrap_or(letters.len());
        let word = suggestion[..start + end].to_owned();
        b.replace(b.cursor..b.cursor, &word);
        if !self.follow(b, &word) || self.suggestion.as_deref() == Some("") {
            self.dismiss();
        }
        true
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
        left: f32,
        font: &egui::FontId,
        p: Palette,
    ) {
        let Some(text) = self.suggestion.as_ref().filter(|_| self.is_showing(b)) else {
            return;
        };
        let color = p.fg.lerp_to_gamma(p.bg, 0.5);
        let layout = |text: &str| {
            let mut job = egui::text::LayoutJob::default();
            let format = egui::TextFormat {
                font_id: font.clone(),
                italics: true,
                color,
                ..Default::default()
            };
            job.append(text, 0., format);
            ui.painter().layout_job(job)
        };
        let (first, rest) = text.split_once('\n').unwrap_or((text, ""));
        let first = layout(first);
        let mut end = egui::Rect::from_min_size(caret.left_top(), first.size());
        ui.painter().rect_filled(end, 0., p.bg);
        ui.painter().galley(end.min, first, color);
        if !rest.is_empty() {
            // The other lines cover what is below, from the margin of the text.
            let rest = layout(rest);
            let place = egui::Rect::from_min_size(
                egui::pos2(left, caret.bottom()),
                rest.size() + egui::vec2(12., 4.),
            );
            ui.painter().rect(
                place,
                4.,
                p.bg.lerp_to_gamma(p.panel, 0.6),
                (1., p.border),
                egui::StrokeKind::Outside,
            );
            ui.painter()
                .galley(place.min + egui::vec2(0., 2.), rest, color);
            end = place;
        }
        let key = egui::FontId::new(font.size * 0.78, font.family.clone());
        let key = ui.painter().layout_no_wrap("Tab".into(), key, p.soft);
        let place = end.right_bottom() + egui::vec2(8., -key.size().y - 2.);
        let around = egui::Rect::from_min_size(place, key.size()).expand2(egui::vec2(4., 1.));
        ui.painter().rect(
            around,
            3.,
            p.panel,
            (1., p.border),
            egui::StrokeKind::Outside,
        );
        ui.painter().galley(place, key, p.soft);
    }
}

fn continuation(body: &str) -> Option<String> {
    let text = body
        .lines()
        .filter(|line| !line.trim_start().starts_with("```"))
        .take(LINES)
        .collect::<Vec<_>>()
        .join("\n");
    let text = text.trim_end().to_owned();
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
        let mut b = DocumentBuffer::new(None, BufferKind::Document, &text);
        b.cursor = b.rope().line_to_char(62);
        let mut cp = Copilot::default();
        cp.schedule(&b, false);
        let context = cp.target.as_ref().unwrap().context();
        assert!(context.starts_with("\\usepackage{x}\nl20\n"));
        assert!(context.ends_with("l80\n"));
        assert!(context.contains("<CURSOR>l60"));
        cp.suggestion = continuation("```latex\n first\nsecond\n```\n");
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

    #[test]
    fn typing_or_taking_a_word_keeps_the_rest() {
        let mut b = DocumentBuffer::new(None, BufferKind::Document, "A ");
        b.cursor = 2;
        let mut cp = Copilot::default();
        cp.schedule(&b, false);
        cp.suggestion = Some("ação 🙂 continua".into());
        assert!(cp.expects("a") && !cp.expects("x"));
        b.insert("a", 0);
        assert!(cp.follow(&b, "a") && cp.is_showing(&b));
        assert!(cp.accept_word(&mut b));
        assert_eq!(b.rope().to_string(), "A ação");
        assert!(cp.accept_word(&mut b));
        assert_eq!(b.rope().to_string(), "A ação 🙂");
        assert!(cp.accept(&mut b));
        assert_eq!(b.rope().to_string(), "A ação 🙂 continua");
        assert!(!cp.is_showing(&b));
    }
}
