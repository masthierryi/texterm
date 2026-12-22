//! A small window to talk during a session. New comments are announced here.
use super::Collaboration;
use crate::{
    collab::awareness::{CHAT_LENGTH, mentions},
    config::Config,
    editor::buffer::DocumentBuffer,
    i18n::tr,
    theme,
};
use egui::RichText;
use std::collections::HashMap;

#[derive(Default)]
pub struct Chat {
    pub open: bool,
    draft: String,
    /// Messages already seen in each comment thread.
    seen: HashMap<String, usize>,
    revisions: HashMap<std::path::PathBuf, u64>,
    /// Author, file and text of comments that arrived during the session.
    pub news: Vec<(String, String, String)>,
    pub unread_news: usize,
}

impl Chat {
    /// Notices comments and replies written by other people.
    pub fn watch(&mut self, buffers: &[DocumentBuffer], me: &str) {
        let mut found = Vec::new();
        for buffer in buffers.iter().filter(|b| b.shared_id().is_some()) {
            let Some(path) = &buffer.path else { continue };
            let revision = buffer.review_revision();
            let is_new_file = !self.revisions.contains_key(path);
            if self.revisions.insert(path.clone(), revision) == Some(revision) {
                continue;
            }
            for thread in buffer.reviews() {
                let seen = self.seen.insert(thread.id.clone(), thread.messages.len());
                // What a file already had when it was opened is not news.
                if is_new_file {
                    continue;
                }
                let file = path.file_name().unwrap_or_default().to_string_lossy();
                for (author, text) in thread.messages.iter().skip(seen.unwrap_or(0)) {
                    if author != me {
                        found.push((author.clone(), file.to_string(), text.clone()));
                    }
                }
            }
        }
        self.unread_news += found.len();
        self.news.extend(found);
        let extra = self.news.len().saturating_sub(100);
        self.news.drain(..extra);
    }

    pub fn show(&mut self, ctx: &egui::Context, c: &Config, session: &mut Collaboration) {
        let Some((presence, me)) = session.conversation() else {
            self.open = false;
            return;
        };
        if !self.open {
            return;
        }
        presence.unread = 0;
        self.unread_news = 0;
        let (lines, names) = (presence.chat.clone(), presence.names());
        let palette = theme::palette(c);
        let mut open = true;
        let mut say = None;
        egui::Window::new(tr("Session chat"))
            .id("session_chat".into())
            .open(&mut open)
            .default_size([320., 300.])
            .default_pos(ctx.content_rect().right_bottom() - egui::vec2(350., 380.))
            .show(ctx, |ui| {
                let height = (ui.available_height() - 60.).max(80.);
                egui::ScrollArea::vertical()
                    .max_height(height)
                    .auto_shrink([false, false])
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        for (author, file, text) in &self.news {
                            let calls_me = mentions(text, &me);
                            let color = if calls_me {
                                palette.accent
                            } else {
                                palette.muted
                            };
                            ui.label(
                                RichText::new(format!("{author} · {file}: {text}"))
                                    .color(color)
                                    .italics(),
                            );
                        }
                        for line in &lines {
                            let [r, g, b] = line.accent;
                            ui.horizontal_wrapped(|ui| {
                                let name = RichText::new(&line.display_name).strong();
                                ui.label(name.color(egui::Color32::from_rgb(r, g, b)));
                                let mut text = RichText::new(&line.chat);
                                if !line.is_mine && mentions(&line.chat, &me) {
                                    text = text.color(palette.accent).strong();
                                }
                                ui.label(text);
                            });
                        }
                        if lines.is_empty() && self.news.is_empty() {
                            ui.weak(tr("Nothing here is saved. @name calls someone."));
                        }
                    });
                if !names.is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        for name in &names {
                            let call = format!(
                                "@{}",
                                name.split_whitespace().collect::<Vec<_>>().join(".")
                            );
                            if ui.small_button(&call).clicked() {
                                self.draft += &format!("{call} ");
                            }
                        }
                    });
                }
                let field = egui::TextEdit::singleline(&mut self.draft)
                    .char_limit(CHAT_LENGTH)
                    .hint_text(tr("Write to everyone and press Enter"))
                    .desired_width(f32::INFINITY);
                let field = ui.add(field);
                if field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    say = Some(std::mem::take(&mut self.draft));
                    field.request_focus();
                }
            });
        self.open = open;
        if let Some(text) = say {
            session.say(&text);
        }
    }
}

#[test]
fn only_new_comments_of_other_people_are_news() {
    use crate::editor::buffer::BufferKind;
    let mut buffer = DocumentBuffer::new(Some("capítulo.tex".into()), BufferKind::Tex, "uma frase");
    buffer.seed_shared_text("main").unwrap();
    let id = buffer.create_review_as(0..3, "antigo", "José").unwrap();
    let mut chat = Chat::default();
    chat.watch(std::slice::from_ref(&buffer), "Ana");
    assert!(chat.news.is_empty());
    buffer.reply_review(&id, "veja, @Ana", "José");
    buffer.reply_review(&id, "vi", "Ana");
    chat.watch(std::slice::from_ref(&buffer), "Ana");
    chat.watch(std::slice::from_ref(&buffer), "Ana");
    let news = (
        "José".to_owned(),
        "capítulo.tex".to_owned(),
        "veja, @Ana".to_owned(),
    );
    assert_eq!((chat.news.as_slice(), chat.unread_news), (&[news][..], 1));
}
