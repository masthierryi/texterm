use super::widgets;
use crate::{
    config::{Config, write_file},
    editor::buffer::{BufferKind, DocumentBuffer},
    i18n::{Strings, message},
    integrations::{
        ai::{self, Message},
        background,
    },
    project::Project,
    theme,
};
use egui::{RichText, ScrollArea, TextEdit, Ui};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::mpsc::Receiver,
};

#[derive(Serialize, Deserialize)]
struct History {
    model: String,
    messages: Vec<Message>,
}

type Answer = Result<(Vec<String>, String), String>;

#[derive(Default)]
struct AttachmentEstimate {
    names: Vec<String>,
    chars: usize,
    truncated: Vec<String>,
    due: Option<std::time::Instant>,
    pending: Option<Receiver<(usize, Vec<String>)>>,
}
impl AttachmentEstimate {
    fn update(&mut self, ctx: &egui::Context, root: Option<&Path>, prompt: &str) {
        let names = ai::mentions(prompt);
        if self.names != names {
            *self = Self {
                names,
                ..Self::default()
            };
            if !self.names.is_empty() {
                self.due = Some(std::time::Instant::now() + std::time::Duration::from_millis(250));
            }
        }
        if let Some(due) = self.due
            && let Some(root) = root
        {
            if let Some(wait) = due.checked_duration_since(std::time::Instant::now()) {
                ctx.request_repaint_after(wait);
            } else {
                self.due = None;
                let names = self.names.clone();
                let root = root.to_owned();
                self.pending = Some(background(ctx, move || {
                    let mut chars = 0;
                    let mut truncated = Vec::new();
                    for name in names {
                        if let Some((body, cut)) = ai::attachment(&root, &name) {
                            chars += body.chars().count();
                            if cut {
                                truncated.push(name);
                            }
                        }
                    }
                    (chars, truncated)
                }));
            }
        }
        if let Some(rx) = &self.pending
            && let Ok((chars, truncated)) = rx.try_recv()
        {
            self.pending = None;
            self.chars = chars;
            self.truncated = truncated;
        }
    }
}

// Build a canonical, project-scoped list only when a mention opens or the index changes.
#[derive(Default)]
struct Candidates {
    revision: Option<u64>,
    paths: Vec<String>,
    loading: Option<Receiver<Vec<String>>>,
}

impl Candidates {
    fn files(&mut self, ctx: &egui::Context, p: &Project, root: &Path) -> &[String] {
        if self.revision != Some(p.revision) {
            self.revision = Some(p.revision);
            self.paths.clear();
            let entries: Vec<_> = p
                .entries
                .iter()
                .filter(|path| !p.dirs.contains(*path))
                .cloned()
                .collect();
            let root = root.to_owned();
            self.loading = Some(background(ctx, move || {
                let Ok(canonical) = root.canonicalize() else {
                    return vec![];
                };
                entries
                    .into_iter()
                    .filter_map(|path| {
                        let relative = path.strip_prefix(&root).ok()?;
                        let target = path.canonicalize().ok()?;
                        if !target.starts_with(&canonical) || !target.is_file() {
                            return None;
                        }
                        Some(relative.to_str()?.replace('\\', "/"))
                    })
                    .collect()
            }));
        }
        if let Some(rx) = &self.loading
            && let Ok(paths) = rx.try_recv()
        {
            self.paths = paths;
            self.loading = None;
        }
        &self.paths
    }
}

#[derive(Default)]
struct Draft {
    prompt: String,
    error: Option<String>,
    estimate: AttachmentEstimate,
    pending: Option<Receiver<Answer>>,
}
struct Tab {
    id: u64,
    history: History,
    draft: Draft,
}
impl Tab {
    fn save(&mut self, dir: Option<&Path>, s: &Strings) {
        let Some(dir) = dir else { return };
        let file = dir.join(format!("chat_{}.json", self.id));
        if fs::create_dir_all(dir)
            .and_then(|_| {
                write_file(&file, |f| {
                    serde_json::to_writer_pretty(f, &self.history).map_err(std::io::Error::other)
                })
            })
            .is_err()
        {
            self.draft.error = Some(s.ai_storage_error.clone());
        }
    }
    fn send(
        &mut self,
        ctx: &egui::Context,
        c: &Config,
        s: &Strings,
        b: &DocumentBuffer,
        root: Option<PathBuf>,
    ) {
        let prompt = std::mem::take(&mut self.draft.prompt);
        let history = &mut self.history.messages;
        history.push(Message::new("user", prompt));
        let mut messages = history[history.len().saturating_sub(ai::MAX_HISTORY_TURNS)..].to_vec();
        let client = ai::Client::new(c, &self.history.model);
        let context = (c.ai_include_active_context && b.kind == BufferKind::Tex && b.len() > 0)
            .then(|| (b.rope.clone(), b.cursor));
        let strings = s.clone();
        self.draft.error = None;
        self.draft.pending = Some(background(ctx, move || {
            let last = messages.last_mut().unwrap();
            ai::attach(root.as_deref(), last, &strings)?;
            if let Some((rope, cursor)) = context {
                last.content.push_str("\n\nActive LaTeX file:\n");
                last.content.push_str(&ai::window(&rope, cursor, 60, 60));
            }
            let truncated = std::mem::take(&mut last.truncated);
            client
                .complete(&strings, &messages, false)
                .map(|text| (truncated, text))
        }));
    }
}

pub struct Panel {
    pub models: widgets::Models,
    pub open: bool,
    pub width: f32,
    pub dragging: bool,
    pub bounds: egui::Rect,
    pub focus: bool,
    root: Option<PathBuf>,
    dir: Option<PathBuf>,
    candidates: Candidates,
    tabs: Vec<Tab>,
    active: usize,
    next: u64,
}
impl Default for Panel {
    fn default() -> Self {
        Self {
            models: Default::default(),
            open: false,
            width: 340.,
            dragging: false,
            bounds: egui::Rect::NOTHING,
            focus: false,
            root: None,
            dir: None,
            candidates: Default::default(),
            tabs: vec![],
            active: 0,
            next: 1,
        }
    }
}

pub enum Edit {
    Insert(String),
    Replace(String),
}

impl Panel {
    #[cfg(test)]
    pub fn draft(&self) -> &str {
        &self.tabs[self.active].draft.prompt
    }
    pub fn limit(&self, width: f32, pdf: bool) -> f32 {
        let space = self.bounds.width();
        let reserve = if pdf { 480. } else { 300. };
        let max = (space - reserve).max(space * 0.25).max(0.);
        width.clamp(230_f32.min(max), max)
    }

    fn new_tab(&mut self, c: &Config, s: &Strings) {
        self.active = self.tabs.len();
        let mut tab = Tab {
            id: self.next,
            history: History {
                model: c.ai_model.clone(),
                messages: vec![],
            },
            draft: Draft::default(),
        };
        self.next += 1;
        tab.save(self.dir.as_deref(), s);
        self.tabs.push(tab);
        self.focus = true;
    }

    fn load(&mut self, c: &Config, s: &Strings, root: Option<&Path>) {
        self.candidates = Default::default();
        self.tabs.clear();
        self.active = 0;
        self.next = 1;
        self.root = root.map(Path::to_owned);
        self.dir = root.and_then(|root| {
            let key = root.canonicalize().ok()?;
            let hash = Sha256::digest(key.as_os_str().as_encoded_bytes());
            Some(
                crate::config::local_dir()
                    .join("chats")
                    .join(format!("{hash:x}")),
            )
        });
        self.read_tabs(c, s);
    }

    fn read_tabs(&mut self, c: &Config, s: &Strings) {
        let mut error = self.root.is_some() && self.dir.is_none();
        if let Some(dir) = &self.dir
            && let Ok(files) = fs::read_dir(dir)
        {
            for file in files.flatten() {
                let name = file.file_name();
                let Some(id) = name
                    .to_str()
                    .and_then(|v| v.strip_prefix("chat_"))
                    .and_then(|v| v.strip_suffix(".json"))
                    .and_then(|v| v.parse::<u64>().ok())
                    .filter(|id| *id < u64::MAX)
                else {
                    continue;
                };
                self.next = self.next.max(id + 1);
                if let Some(mut history) = fs::read(file.path())
                    .ok()
                    .and_then(|data| serde_json::from_slice::<History>(&data).ok())
                {
                    if history.model == "gemini" {
                        history.model = "gemini-2.5-flash".into();
                    }
                    self.tabs.push(Tab {
                        id,
                        history,
                        draft: Draft::default(),
                    });
                } else {
                    error = true;
                }
            }
        }
        self.tabs.sort_by_key(|t| t.id);
        if self.tabs.is_empty() {
            self.new_tab(c, s);
        }
        if error {
            self.tabs[0].draft.error = Some(s.ai_storage_error.clone());
        }
    }

    pub fn set_model(&mut self, model: &str, s: &Strings) {
        if let Some(tab) = self.tabs.get_mut(self.active) {
            tab.history.model = model.into();
            tab.save(self.dir.as_deref(), s);
        }
    }

    pub fn poll(&mut self, s: &Strings) {
        for tab in &mut self.tabs {
            let Some(rx) = &tab.draft.pending else {
                continue;
            };
            let result = match rx.try_recv() {
                Ok(result) => result,
                Err(std::sync::mpsc::TryRecvError::Empty) => continue,
                Err(_) => Err(s.ai_busy_error.clone()),
            };
            tab.draft.pending = None;
            let messages = &mut tab.history.messages;
            match result {
                Ok((truncated, text)) => {
                    if let Some(last) = messages.last_mut() {
                        last.truncated = truncated;
                    }
                    messages.push(Message::new("assistant", text));
                }
                Err(error) => {
                    tab.draft.error = Some(error);
                    if let Some(last) = messages.pop() {
                        tab.draft.prompt = last.content;
                    }
                }
            }
            tab.save(self.dir.as_deref(), s);
        }
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        c: &Config,
        s: &Strings,
        p: &Project,
        b: &DocumentBuffer,
    ) -> Option<Edit> {
        if self.tabs.is_empty() || self.root != p.project_root {
            self.load(c, s, p.project_root.as_deref());
        }
        let palette = theme::palette(c);
        let mut close = None;
        let mut create = false;
        ui.spacing_mut().item_spacing.x = 4.;
        ui.horizontal(|ui| {
            create = widgets::tool_text(ui, c, &s.key_plus)
                .on_hover_text(&s.ai_new)
                .clicked();
            ScrollArea::horizontal()
                .id_salt("chat_tabs")
                .show(ui, |ui| {
                    widgets::tab_bar(ui, palette, |ui| {
                        for (i, tab) in self.tabs.iter().enumerate() {
                            let title = message(&s.ai_chat, "id", &tab.id.to_string());
                            let response = widgets::tab(ui, palette, &title, i == self.active);
                            if response.clicked() {
                                self.active = i;
                                self.focus = true;
                            }
                            if i == self.active && self.focus {
                                response.scroll_to_me(None);
                            }
                            let (_, button) =
                                ui.allocate_exact_size(egui::vec2(15., 21.), egui::Sense::click());
                            widgets::marker(ui.painter(), &button, c, widgets::Marker::Close);
                            if button.on_hover_text(&s.close).clicked() {
                                close = Some(i);
                            }
                        }
                    });
                });
        });
        if let Some(i) = close {
            let tab = self.tabs.remove(i);
            if let Some(dir) = &self.dir {
                let path = dir.join(format!("chat_{}.json", tab.id));
                if let Err(err) = fs::remove_file(path)
                    && err.kind() != std::io::ErrorKind::NotFound
                {
                    self.tabs.insert(i, tab);
                    self.tabs[i].draft.error = Some(s.ai_storage_error.clone());
                }
            }
            self.active = self
                .active
                .saturating_sub(usize::from(i < self.active))
                .min(self.tabs.len().saturating_sub(1));
            self.focus = true;
        }
        if self.tabs.is_empty() {
            self.open = false;
            self.next = 1;
            return None;
        }
        if create {
            self.new_tab(c, s);
        }
        let tab = &mut self.tabs[self.active];
        let dir = self.dir.as_deref();
        let mut edit = None;
        widgets::endpoint_badge(ui, c);
        ui.push_id((&self.root, tab.id), |ui| {
            let rule = |ui: &mut Ui| {
                let (r, _) = ui.allocate_exact_size(
                    egui::vec2(ui.available_width(), 1.),
                    egui::Sense::hover(),
                );
                widgets::pane_separator(ui, [r.left_center(), r.right_center()], palette, 1.);
            };
            rule(ui);
            ui.horizontal(|ui| {
                let reserve = widgets::label_width(ui, [s.ai_clear.as_str()].into_iter(), 16.)
                    + ui.spacing().item_spacing.x;
                if self.models.selector(
                    ui,
                    c,
                    s,
                    &mut tab.history.model,
                    ui.available_width() - reserve,
                ) {
                    tab.save(dir, s);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if widgets::tool_text(ui, c, &s.ai_clear).clicked() {
                        tab.history.messages.clear();
                        tab.draft = Draft::default();
                        tab.save(dir, s);
                    }
                });
            });
            rule(ui);
            let bounds = ui.available_rect_before_wrap();
            let gap = ui.spacing().item_spacing.y;
            let actions =
                widgets::row_height(ui).max(ui.text_style_height(&egui::TextStyle::Body)) + 2.;
            let prompt_height = (ui.text_style_height(&egui::TextStyle::Body) * 3. + 12.)
                .min((bounds.height() - actions - 2. * gap).max(0.));
            let footer = bounds.bottom() - actions;
            let top = footer - gap - prompt_height;
            let region = |ui: &mut Ui, y: f32, bottom: f32, body: &mut dyn FnMut(&mut Ui)| {
                let rect = egui::Rect::from_min_max(
                    egui::pos2(bounds.left(), y),
                    egui::pos2(bounds.right(), bottom.max(y)),
                );
                ui.scope_builder(
                    egui::UiBuilder::new()
                        .max_rect(rect)
                        .layout(egui::Layout::top_down(egui::Align::Min)),
                    |ui| {
                        ui.set_clip_rect(ui.clip_rect().intersect(rect));
                        body(ui);
                    },
                );
            };
            let enabled = c.ai_enabled && tab.draft.pending.is_none();
            if enabled {
                tab.draft
                    .estimate
                    .update(ui.ctx(), self.root.as_deref(), &tab.draft.prompt);
            }
            region(ui, bounds.top(), top - gap, &mut |ui| {
                ScrollArea::vertical()
                    .id_salt("transcript")
                    .min_scrolled_height(0.)
                    .stick_to_bottom(true)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        edit =
                            transcript(ui, c, s, &tab.history.messages, !b.selected().is_empty());
                        for name in &tab.draft.estimate.truncated {
                            ui.colored_label(
                                palette.warning,
                                message(&s.ai_truncated, "file", name),
                            );
                        }
                        if !c.ai_enabled {
                            ui.weak(&s.ai_disabled);
                        }
                        if tab.draft.pending.is_some() {
                            ui.weak(&s.ai_pending);
                        }
                        if let Some(err) = &tab.draft.error {
                            ui.colored_label(palette.error, err);
                        }
                    });
            });
            let mut send = false;
            region(ui, top, footer - gap, &mut |ui| {
                ui.add_enabled_ui(enabled, |ui| {
                    send = prompt(
                        ui,
                        &mut tab.draft.prompt,
                        &mut self.candidates,
                        s,
                        p,
                        std::mem::take(&mut self.focus),
                    );
                });
            });
            region(ui, footer, bounds.bottom(), &mut |ui| {
                ui.horizontal(|ui| {
                    ui.weak(message(&s.ai_tokens, "n", &estimate(tab, c, b).to_string()));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        send |= ui
                            .add_enabled_ui(enabled && !tab.draft.prompt.trim().is_empty(), |ui| {
                                widgets::primary(ui, c, &s.ai_send).clicked()
                            })
                            .inner;
                    });
                });
            });
            if enabled && send && !tab.draft.prompt.trim().is_empty() {
                tab.send(ui.ctx(), c, s, b, self.root.clone());
                tab.save(dir, s);
                ui.ctx().request_repaint();
            }
        });
        edit
    }
}

fn transcript(
    ui: &mut Ui,
    c: &Config,
    s: &Strings,
    messages: &[Message],
    selection: bool,
) -> Option<Edit> {
    let palette = theme::palette(c);
    let mut edit = None;
    for m in messages {
        if m.role == "user" {
            ui.label(
                RichText::new(message(&s.ai_user, "prompt", &m.content))
                    .monospace()
                    .color(palette.accent),
            );
            let names = ai::mentions(&m.content);
            if !names.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    for name in names {
                        let title = message(&s.ai_pill, "file", &name);
                        egui::Frame::new()
                            .stroke((1., palette.border))
                            .inner_margin(2)
                            .show(ui, |ui| {
                                ui.label(RichText::new(title).monospace().color(palette.accent));
                            });
                    }
                });
            }
            for name in &m.truncated {
                ui.colored_label(palette.warning, message(&s.ai_truncated, "file", name));
            }
        } else {
            for (i, part) in m.content.split(FENCE).enumerate() {
                if i % 2 == 0 {
                    if !part.is_empty() {
                        ui.label(RichText::new(part).monospace().color(palette.fg));
                    }
                    continue;
                }
                let code = part.split_once('\n').map_or(part, |(_, body)| body);
                egui::Frame::new()
                    .stroke((1., palette.border))
                    .inner_margin(6)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_wrapped(|ui| {
                            if widgets::tool_text(ui, c, &s.ai_insert).clicked() {
                                edit = Some(Edit::Insert(code.into()));
                            }
                            if ui
                                .add_enabled_ui(selection, |ui| {
                                    widgets::tool_text(ui, c, &s.replace).clicked()
                                })
                                .inner
                            {
                                edit = Some(Edit::Replace(code.into()));
                            }
                        });
                        ui.label(RichText::new(code).monospace().color(palette.fg));
                    });
            }
        }
        ui.add_space(6.);
    }
    edit
}

#[test]
fn load_saved_tabs_without_keys_or_drafts() {
    let folder = tempfile::tempdir().unwrap();
    let c = Config {
        ai_api_key: "fake-secret".into(),
        ..Config::default()
    };
    let s = Strings::default();
    let mut panel = Panel {
        dir: Some(folder.path().into()),
        ..Panel::default()
    };
    panel.new_tab(&c, &s);
    panel.tabs[0]
        .history
        .messages
        .push(Message::new("assistant", "first".into()));
    panel.tabs[0].draft.prompt = "unsent".into();
    panel.set_model("test-model", &s);
    panel.new_tab(&c, &s);
    let saved = fs::read_to_string(folder.path().join("chat_1.json")).unwrap();
    assert!(!saved.contains("fake-secret") && !saved.contains("unsent"));
    let mut restored = Panel {
        dir: panel.dir,
        ..Default::default()
    };
    restored.read_tabs(&c, &s);
    assert_eq!(restored.tabs.len(), 2);
    assert_eq!(restored.tabs[0].history.model, "test-model");
    assert_eq!(restored.tabs[0].history.messages[0].content, "first");
    assert_eq!(restored.tabs[1].history.model, c.ai_model);
}

const FENCE: &str = "```";

fn estimate(tab: &Tab, c: &Config, b: &DocumentBuffer) -> usize {
    let context = if c.ai_include_active_context && b.kind == BufferKind::Tex {
        b.rope.line_to_char((b.line() + 61).min(b.rope.len_lines()))
            - b.rope.line_to_char(b.line().saturating_sub(60))
    } else {
        0
    };
    let prior: usize = tab
        .history
        .messages
        .iter()
        .rev()
        .take(ai::MAX_HISTORY_TURNS - 1)
        .map(|m| m.content.chars().count())
        .sum();
    (context + prior + tab.draft.estimate.chars + tab.draft.prompt.chars().count()).div_ceil(4)
}

fn prompt(
    ui: &mut Ui,
    text: &mut String,
    candidates: &mut Candidates,
    s: &Strings,
    p: &Project,
    focus: bool,
) -> bool {
    let id = ui.make_persistent_id("prompt");
    let send = ui.is_enabled()
        && ui.memory(|m| m.has_focus(id))
        && ui.input_mut(|input| {
            let before = input.events.len();
            input.events.retain(|event| {
                !matches!(
                    event, egui::Event::Key { key:egui::Key::Enter,pressed:true,modifiers,.. }
                    if modifiers.is_none()
                )
            });
            input.events.len() != before
        });
    let mut output = ScrollArea::vertical()
        .id_salt("prompt_scroll")
        .min_scrolled_height(0.)
        .max_height(ui.available_height())
        .auto_shrink([false, false])
        .show(ui, |ui| {
            TextEdit::multiline(text)
                .id(id)
                .hint_text(&s.ai_prompt)
                .desired_rows(3)
                .desired_width(f32::INFINITY)
                .show(ui)
        })
        .inner;
    if focus && ui.is_enabled() {
        output.response.request_focus();
    }
    if !send
        && let Some(root) = &p.project_root
        && let Some(cursor) = output.cursor_range
    {
        let end = text
            .char_indices()
            .nth(cursor.primary.index.into())
            .map_or(text.len(), |(i, _)| i);
        let prefix = &text[..end];
        if let Some(start) = prefix.rfind('@')
            && (start == 0 || prefix[..start].ends_with(char::is_whitespace))
            && !prefix[start..].contains(char::is_whitespace)
            && (output.response.has_focus()
                || ui.input(|i| i.pointer.any_down() || i.pointer.any_released()))
        {
            let query = prefix[start + 1..].to_lowercase();
            egui::Popup::from_response(&output.response)
                .open(true)
                .align(egui::RectAlign::TOP_START)
                .width(output.response.rect.width())
                // The style's popup frame, as in every other dropdown.
                .frame(egui::Frame::menu(&ui.ctx().global_style()))
                .show(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.;
                    ScrollArea::vertical().max_height(160.).show(ui, |ui| {
                        for name in candidates.files(ui.ctx(), p, root) {
                            if !name.to_lowercase().contains(&query) {
                                continue;
                            }
                            if widgets::item(ui, name).clicked() {
                                let insert = if name.contains([' ', ',', ';']) {
                                    format!("@\"{name}\" ")
                                } else {
                                    format!("@{name} ")
                                };
                                let pos = text[..start].chars().count() + insert.chars().count();
                                text.replace_range(start..end, &insert);
                                output.state.cursor.set_char_range(Some(
                                    egui::text::CCursorRange::one(egui::text::CCursor::new(pos)),
                                ));
                                output.state.clone().store(ui.ctx(), id);
                                output.response.request_focus();
                                ui.close();
                                break;
                            }
                        }
                    });
                });
        }
    }
    send
}
