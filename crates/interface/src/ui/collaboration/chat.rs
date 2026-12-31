//! The conversation of a session.
//!
//! The idea: it is the place where one gets to know things; the new comments of the
//! margin are also announced here, with a link to the line. In: messages. Out: the list
//! and how many were not read.
use super::Collaboration;
use crate::{
    collab::awareness::{CHAT_LENGTH, mentions},
    config::Config,
    editor::buffer::DocumentBuffer,
    i18n::tr,
    project::Project,
    theme,
    ui::{
        finder::{plain, score},
        shell, styles, widgets,
    },
};
use egui::{Color32, Id, Key, Modifiers, RichText, Ui, vec2};
use std::{collections::HashMap, path::PathBuf};

#[derive(Default)]
pub struct Chat {
    pub open: bool,
    /// Puts the keyboard in the field.
    pub focus: bool,
    draft: String,
    /// The chosen line in the list that `@` opens.
    choice: usize,
    /// When the notice of a new message disappears, who wrote it and the text.
    arrived: Option<(f64, String, String)>,
    announced: usize,
    /// The messages already seen in each conversation of a comment.
    seen: HashMap<String, usize>,
    revisions: HashMap<std::path::PathBuf, u64>,
    /// Who, in which file and the text of the comments that arrived during the session.
    pub news: Vec<(String, String, String)>,
    pub unread_news: usize,
}

impl Chat {
    /// Notices comments and replies written by the others.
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

    /// Draws the conversation, or a notice of what arrived with it closed. Gives back a
    /// file clicked in a message.
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        c: &Config,
        session: &mut Collaboration,
        project: &Project,
    ) -> Option<PathBuf> {
        let invite = session.invite().map(str::to_owned);
        let Some((presence, me)) = session.conversation() else {
            self.open = false;
            self.arrived = None;
            return None;
        };
        let now = ctx.input(|i| i.time);
        if self.open {
            presence.unread = 0;
            self.unread_news = 0;
            self.arrived = None;
        }
        let waiting = presence.unread + self.unread_news;
        if waiting > self.announced {
            let last = presence.chat.iter().rfind(|line| !line.is_mine);
            let note = match (last, self.news.last()) {
                (Some(line), _) if presence.unread > 0 => {
                    Some((line.display_name.clone(), line.chat.clone()))
                }
                (_, Some((author, file, text))) => {
                    Some((format!("{author} · {file}"), text.clone()))
                }
                _ => None,
            };
            self.arrived = note.map(|(author, text)| (now + NOTE_TIME, author, text));
        }
        self.announced = waiting;
        let mut places = Places::new(presence.names(), project);
        if !self.open {
            self.note(ctx, c, &me);
            return None;
        }
        let lines = presence.chat.clone();
        let look = theme::palette(c);
        let style = styles::active(c);
        let mut say = None;
        let screen = ctx.content_rect();
        let size = vec2(c.ui_font_size * 26., (screen.height() * 0.6).min(460.));
        egui::Window::new("session_chat")
            .id("session_chat".into())
            .title_bar(false)
            .frame(style.modal_frame(&ctx.global_style(), look))
            .default_size(size)
            .min_size([240., 200.])
            .default_pos(screen.right_bottom() - size - vec2(40., 70.))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.strong(tr("Session chat"));
                    let people = places.names.len() + 1;
                    ui.weak(tr("{} online").replace("{}", &people.to_string()));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if shell::head_button(ui, c, "close", "Close", false).clicked() {
                            self.open = false;
                        }
                    });
                });
                widgets::divider(ui);
                // The field and what goes with it, then the messages above.
                egui::Panel::bottom("chat_field")
                    .frame(egui::Frame::NONE)
                    .show_separator_line(false)
                    .resizable(false)
                    .show(ui, |ui| say = self.field(ui, c, &places));
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 5.;
                        if lines.is_empty() && self.news.is_empty() {
                            ui.weak(tr(
                                "Messages are not stored. Use @ to mention a participant or a file.",
                            ));
                            if let Some(invite) = &invite
                                && places.names.is_empty()
                            {
                                ui.add_space(6.);
                                ui.label(tr("No other participants."));
                                if widgets::primary(ui, c, "Copy Invite Link").clicked() {
                                    ui.ctx().copy_text(invite.clone());
                                }
                            }
                        }
                        for (author, file, text) in &self.news {
                            let is_call = mentions(text, &me);
                            let name = format!("{author} · {file}");
                            bubble(ui, c, &mut places, (&name, look.soft), text, false, is_call);
                        }
                        for line in &lines {
                            let [r, g, b] = line.accent;
                            let name = if line.is_mine { "" } else { &line.display_name };
                            let is_call = !line.is_mine && mentions(&line.chat, &me);
                            let author = (name, Color32::from_rgb(r, g, b));
                            bubble(
                                ui,
                                c,
                                &mut places,
                                author,
                                &line.chat,
                                line.is_mine,
                                is_call,
                            );
                        }
                    });
            });
        if let Some(text) = say {
            for part in parts(&text, CHAT_LENGTH) {
                session.say(&part);
            }
        }
        places.clicked
    }

    /// Where one writes. Gives back the text to send.
    fn field(&mut self, ui: &mut Ui, c: &Config, places: &Places) -> Option<String> {
        let id = Id::new("session_chat_field");
        let mut wants_focus = std::mem::take(&mut self.focus);
        let has_focus = ui.memory(|m| m.has_focus(id));
        wants_focus |= pick_call(ui, &mut self.draft, &mut self.choice, places, has_focus);
        let is_sent = has_focus
            && ui.input_mut(|i| !i.modifiers.shift && i.consume_key(Modifiers::NONE, Key::Enter));
        if has_focus && ui.input(|i| i.key_pressed(Key::Escape)) {
            self.open = false;
        }
        ui.add_space(4.);
        let mut clicked = false;
        ui.horizontal(|ui| {
            let send = c.ui_font_size * 2.6;
            let rows = self.draft.lines().count().clamp(1, 5);
            let field = egui::TextEdit::multiline(&mut self.draft)
                .id(id)
                .desired_rows(rows)
                .margin(vec2(8., 6.))
                .hint_text(tr("Message to all participants"))
                .desired_width(ui.available_width() - send - 8.);
            ui.add(field);
            let button = widgets::primary(ui, c, styles::active(c).symbol("↑", "^"));
            clicked = button
                .on_hover_text(tr("Send (Enter) · New line (Shift+Enter)"))
                .clicked();
        });
        if wants_focus || clicked {
            type_at_end(ui.ctx(), id, &self.draft);
        }
        let is_sent = (is_sent || clicked) && !self.draft.trim().is_empty();
        is_sent.then(|| std::mem::take(&mut self.draft))
    }

    /// What arrived, for some seconds, near the corner of the window.
    fn note(&mut self, ctx: &egui::Context, c: &Config, me: &str) {
        let Some((until, author, text)) = &mut self.arrived else {
            return;
        };
        let (now, is_focused) = ctx.input(|i| (i.time, i.focused));
        if !is_focused {
            // It waits for who is in another window.
            *until = now + NOTE_TIME;
        }
        let left = *until - now;
        if left <= 0. {
            self.arrived = None;
            return;
        }
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(left));
        let look = theme::palette(c);
        let is_call = mentions(text, me);
        let area = egui::Area::new("session_chat_note".into())
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::RIGHT_BOTTOM, vec2(-24., -44.))
            .show(ctx, |ui| {
                let color = if is_call { look.warning } else { look.accent };
                styles::active(c)
                    .modal_frame(ui.style(), look)
                    .stroke((1.5, color))
                    .show(ui, |ui| {
                        ui.set_max_width(c.ui_font_size * 22.);
                        ui.label(RichText::new(&*author).strong().color(color));
                        let short: String = text.chars().take(140).collect();
                        ui.add(egui::Label::new(short).wrap().selectable(false));
                    });
            });
        let response = area.response.interact(egui::Sense::click());
        if response
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
        {
            self.open = true;
            self.focus = true;
        }
    }
}

/// The name typed after an `@`, at the end of the text.
fn calling(draft: &str) -> Option<&str> {
    let (before, call) = draft.rsplit_once('@')?;
    let is_start = before.chars().last().is_none_or(char::is_whitespace);
    (is_start && !call.contains(char::is_whitespace)).then_some(call)
}

/// The list that an `@` at the end of `draft` opens, for the chat and the comments. Says
/// whether one was chosen; it comes before the field, which would take its keys.
pub(super) fn pick_call(
    ui: &mut Ui,
    draft: &mut String,
    choice: &mut usize,
    places: &Places,
    has_focus: bool,
) -> bool {
    let found = calling(draft).map(|call| places.find(call));
    let found = found.unwrap_or_default();
    if found.is_empty() {
        return false;
    }
    *choice = (*choice).min(found.len() - 1);
    let taken = |key| has_focus && ui.input_mut(|i| i.consume_key(Modifiers::NONE, key));
    if taken(Key::ArrowDown) {
        *choice = (*choice + 1) % found.len();
    }
    if taken(Key::ArrowUp) {
        *choice = (*choice + found.len() - 1) % found.len();
    }
    let mut picked = (taken(Key::Tab) || taken(Key::Enter)).then_some(*choice);
    ui.add_space(4.);
    for (row, text) in found.iter().enumerate() {
        let mark = Some(Some(row == *choice));
        if widgets::row(ui, text, "", mark).clicked() {
            picked = Some(row);
        }
    }
    let Some(row) = picked else { return false };
    // `@ma` becomes `@Maria `.
    draft.truncate(draft.rfind('@').unwrap_or(0));
    *draft += &format!("@{} ", found[row]);
    *choice = 0;
    true
}

/// One goes on typing at the end, whatever was clicked.
pub(super) fn type_at_end(ctx: &egui::Context, id: Id, draft: &str) {
    let mut state = egui::TextEdit::load_state(ctx, id).unwrap_or_default();
    let end = egui::text::CCursor::new(draft.chars().count());
    let end = egui::text::CCursorRange::one(end);
    state.cursor.set_char_range(Some(end));
    egui::TextEdit::store_state(ctx, id, state);
    ctx.memory_mut(|m| m.request_focus(id));
}

/// How long the notice of a new message stays, in seconds.
const NOTE_TIME: f64 = 7.;

/// Who and what a message may point to with `@`.
pub(super) struct Places {
    names: Vec<String>,
    files: Vec<(String, PathBuf)>,
    clicked: Option<PathBuf>,
}

impl Places {
    fn new(names: Vec<String>, project: &Project) -> Self {
        let root = project.project_root.as_deref();
        let short = |path: &PathBuf| {
            let name = path.strip_prefix(root?).ok()?.to_string_lossy();
            Some((name.replace('\\', "/").replace(' ', "%20"), path.clone()))
        };
        let is_shown = |path: &&PathBuf| {
            !project.dirs.contains(*path)
                && !crate::project::build_file(path)
                && !path
                    .file_name()
                    .is_some_and(|n| n.as_encoded_bytes().starts_with(b"."))
        };
        let files = project.entries.iter().filter(is_shown).filter_map(short);
        Self {
            files: files.collect(),
            ..Self::people(names)
        }
    }

    /// Only the people, for a comment.
    pub(super) fn people(names: Vec<String>) -> Self {
        let joined = |name: String| name.split_whitespace().collect::<Vec<_>>().join(".");
        Self {
            names: names.into_iter().map(joined).collect(),
            files: Vec::new(),
            clicked: None,
        }
    }

    fn find(&self, call: &str) -> Vec<String> {
        let call = plain(call);
        let names = self.names.iter();
        let texts = names.chain(self.files.iter().map(|(name, _)| name));
        let mut found: Vec<_> = texts
            .filter_map(|text| {
                let text_plain = plain(text);
                (text_plain != call).then_some(())?;
                if call.is_empty() {
                    return Some((0, text));
                }
                Some((score(&text_plain, &call)?, text))
            })
            .collect();
        found.sort_by_key(|(score, _)| -score);
        found
            .into_iter()
            .take(6)
            .map(|(_, text)| text.clone())
            .collect()
    }
}

/// A message: mine at the right, the ones of the others at the left with the name.
fn bubble(
    ui: &mut Ui,
    c: &Config,
    places: &mut Places,
    (author, color): (&str, Color32),
    text: &str,
    is_mine: bool,
    is_call: bool,
) {
    let look = theme::palette(c);
    let layout = if is_mine {
        egui::Layout::right_to_left(egui::Align::Min)
    } else {
        egui::Layout::left_to_right(egui::Align::Min)
    };
    // As wide as the longest line, up to almost the whole panel.
    let font = egui::TextStyle::Body.resolve(ui.style());
    let measure = |line: &str| {
        let text = line.replace("%20", " ");
        let text = ui.painter().layout_no_wrap(text, font.clone(), look.fg);
        text.size().x * 1.08 + 6.
    };
    let lines = text.lines().chain([author]).map(measure);
    let width = lines.fold(0., f32::max).min(ui.available_width() * 0.85);
    ui.with_layout(layout, |ui| {
        let fill = if is_mine {
            look.panel.lerp_to_gamma(look.accent, 0.25)
        } else {
            look.panel.lerp_to_gamma(look.fg, 0.07)
        };
        let border = if is_call {
            look.warning
        } else {
            Color32::TRANSPARENT
        };
        egui::Frame::new()
            .fill(fill)
            .stroke((1.5, border))
            .corner_radius(styles::active(c).button_radius(c))
            .inner_margin(egui::Margin::symmetric(9, 5))
            .show(ui, |ui| {
                ui.set_width(width);
                ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.y = 1.;
                    if !author.is_empty() {
                        ui.label(RichText::new(author).strong().color(color));
                    }
                    for line in text.lines() {
                        message(ui, places, line, look.accent);
                    }
                });
            });
    });
}

/// A line of a message, with the files and the people it points to in color.
pub(super) fn message(ui: &mut Ui, places: &mut Places, line: &str, accent: Color32) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 0.;
        let mut plain_text = String::new();
        for word in line.split_inclusive(' ') {
            let call = word.trim_end().strip_prefix('@');
            let call = call.map(|call| call.trim_end_matches([',', '.', ';', ':', '!', '?']));
            let file = call.and_then(|call| places.files.iter().find(|(name, _)| name == call));
            let is_name = call.is_some_and(|call| places.names.iter().any(|name| name == call));
            if file.is_none() && !is_name {
                plain_text.push_str(word);
                continue;
            }
            if !plain_text.is_empty() {
                ui.label(std::mem::take(&mut plain_text));
            }
            let text = RichText::new(word.replace("%20", " "))
                .color(accent)
                .strong();
            match file {
                Some((_, path)) => {
                    if ui.link(text).clicked() {
                        places.clicked = Some(path.clone());
                    }
                }
                None => {
                    ui.label(text);
                }
            }
        }
        if !plain_text.is_empty() {
            ui.label(plain_text);
        }
    });
}

/// A long text in messages of up to `limit` characters, cut between words.
fn parts(text: &str, limit: usize) -> Vec<String> {
    let mut parts = vec![String::new()];
    for word in text.trim().split_inclusive(char::is_whitespace) {
        let last = parts.last().unwrap().chars().count();
        if last > 0 && last + word.chars().count() > limit {
            parts.push(String::new());
        }
        parts.last_mut().unwrap().push_str(word);
    }
    parts
}

#[test]
fn names_and_files_are_called_and_long_texts_cut_between_words() {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path().canonicalize().unwrap();
    std::fs::create_dir(root.join("caps")).unwrap();
    std::fs::write(root.join("caps/introdução.tex"), "").unwrap();
    std::fs::write(root.join("main.aux"), "").unwrap();
    let project = Project::open(root.clone()).unwrap();
    let places = Places::new(vec!["Maria Conceição".into()], &project);
    assert_eq!(places.find("conc"), ["Maria.Conceição"]);
    assert_eq!(places.find("introducao"), ["caps/introdução.tex"]);
    assert!(mentions("oi @Maria.Conceição", "Maria Conceição"));
    assert_eq!(calling("veja @intro"), Some("intro"));
    assert_eq!(calling("ana@casa"), None);
    let text = "ação 🙂 ".repeat(50);
    let cut = parts(&text, 60);
    assert!(cut.len() > 5 && cut.iter().all(|part| part.chars().count() <= 60));
    assert_eq!(cut.concat(), text.trim());
}

#[test]
fn only_new_comments_of_other_people_are_news() {
    use crate::editor::buffer::BufferKind;
    let mut buffer = DocumentBuffer::new(
        Some("capítulo.tex".into()),
        BufferKind::Document,
        "uma frase",
    );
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
