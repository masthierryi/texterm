//! The panel of the conversation with the AI.
//!
//! The idea: each tab is a conversation with its draft, and what is going to be sent
//! (attachments, stretch of the text, size) is in sight before sending. A suggestion of
//! code brings a button that compares it with the document. In: what is written. Out: the
//! answer and, if asked, an `Edit`.
use super::{dialogs, shell::head_button, styles, widgets};
use crate::i18n::{tr, tr_message};
use crate::modules::Module;
mod request;
#[cfg(test)]
mod tests;
use crate::{
    config::Config,
    editor::buffer::{BufferKind, DocumentBuffer},
    i18n::{Strings, message},
    integrations::{
        ai::{self, Excerpt, Message},
        background,
    },
    project::Project,
    theme,
};
use egui::{RichText, ScrollArea, TextEdit, Ui};
use request::{Pending, context_span};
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

#[derive(Default)]
struct AttachmentEstimate {
    names: Vec<String>,
    chars: usize,
    truncated: Vec<String>,
    /// The names that are files.
    found: Vec<String>,
    due: Option<std::time::Instant>,
    pending: Option<Receiver<Sizes>>,
}
/// The characters, the files that were cut and all the files.
type Sizes = (usize, Vec<String>, Vec<String>);
impl AttachmentEstimate {
    fn update(&mut self, ctx: &egui::Context, root: Option<&Path>, names: Vec<String>) {
        if self.names != names {
            *self = Self {
                names,
                found: std::mem::take(&mut self.found),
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
                    let mut found = Vec::new();
                    for name in names {
                        if let Some((body, cut)) = ai::attachment(&root, &name) {
                            chars += body.chars().count();
                            if cut {
                                truncated.push(name.clone());
                            }
                            found.push(name);
                        }
                    }
                    (chars, truncated, found)
                }));
            }
        }
        if let Some(rx) = &self.pending
            && let Ok((chars, truncated, found)) = rx.try_recv()
        {
            self.pending = None;
            self.chars = chars;
            self.truncated = truncated;
            self.found = found;
        }
    }
}

// Builds the canonical list of the project only when a mention opens or the index
// changes.
#[derive(Default)]
struct Candidates {
    revision: Option<u64>,
    paths: Vec<String>,
    loading: Option<Receiver<Vec<String>>>,
}

impl Candidates {
    fn attach(
        &mut self,
        ui: &mut Ui,
        c: &Config,
        p: &Project,
        draft: &mut Draft,
        focus: &mut bool,
    ) {
        let button = ui
            .add_enabled_ui(p.project_root.is_some(), |ui| {
                head_button(ui, c, "file", "Attach file", false)
            })
            .inner;
        if let Some(root) = &p.project_root {
            widgets::dropdown(&button)
                .align(egui::RectAlign::TOP_START)
                .width(
                    widgets::rows_width(
                        ui,
                        self.files(ui.ctx(), p, root).iter().map(String::as_str),
                    )
                    .max(120.)
                    .min(ui.ctx().content_rect().width() - 24.),
                )
                .show(|ui| {
                    widgets::dropdown_spacing(ui);
                    ScrollArea::vertical()
                        .max_height(ui.ctx().content_rect().height() * 0.35)
                        .show(ui, |ui| {
                            let files = self.files(ui.ctx(), p, root);
                            if files.is_empty() {
                                ui.weak(tr("No project files"));
                            }
                            for name in files {
                                if widgets::item(ui, name).clicked() {
                                    if !draft.files.contains(name) {
                                        draft.files.push(name.clone());
                                    }
                                    *focus = true;
                                    ui.close();
                                }
                            }
                        });
                });
        }
    }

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
                        if relative.components().any(|part| {
                            part.as_os_str() == ".git" || part.as_os_str() == ".texterm"
                        }) {
                            return None;
                        }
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
    files: Vec<String>,
    error: Option<String>,
    estimate: AttachmentEstimate,
    pending: Option<Pending>,
    include_context: Option<bool>,
    excerpt: Option<Excerpt>,
    confirm_clear: bool,
}
impl Draft {
    /// The files that will go along. A typed name that is not one stays as text.
    fn attached(&self) -> Vec<String> {
        let mut known = self.files.clone();
        let typed = ai::mentions(&self.prompt);
        let found = self.estimate.found.iter();
        known.extend(found.filter(|name| typed.contains(name)).cloned());
        ai::attachments(&self.prompt, &known)
    }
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
                crate::files::write_file(&file, |f| {
                    serde_json::to_writer_pretty(f, &self.history).map_err(std::io::Error::other)
                })
            })
            .is_err()
        {
            self.draft.error = Some(s.ai_storage_error.clone());
        }
    }
}

pub struct Panel {
    changed_model: Option<String>,
    toggle_inline: bool,
    pub models: widgets::Models,
    pub open: bool,
    pub focus: bool,
    prompt_id: Option<egui::Id>,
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
            changed_model: None,
            toggle_inline: false,
            models: Default::default(),
            open: false,
            focus: false,
            prompt_id: None,
            root: None,
            dir: None,
            candidates: Default::default(),
            tabs: vec![],
            active: 0,
            next: 1,
        }
    }
}

/// What an answer suggests. Nothing here writes: the program shows it beside the text.
#[derive(Debug, PartialEq)]
pub enum Edit {
    /// At the cursor.
    Insert(String),
    /// In place of the selection.
    Replace(String),
    /// In place of the lines the question was about.
    Correct(Excerpt, String),
}

impl Panel {
    pub fn draft(&self) -> &str {
        &self.tabs[self.active].draft.prompt
    }
    pub fn confirming_clear(&self) -> bool {
        self.open
            && self
                .tabs
                .get(self.active)
                .is_some_and(|t| t.draft.confirm_clear)
    }

    pub fn prompt_focused(&self, ctx: &egui::Context) -> bool {
        self.open
            && self
                .prompt_id
                .is_some_and(|id| ctx.memory(|m| m.has_focus(id)))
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
                crate::files::folders::local_dir()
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

    /// A question of its own, in a new conversation, about some lines of the document.
    pub fn ask(
        &mut self,
        ctx: &egui::Context,
        c: &Config,
        s: &Strings,
        p: &Project,
        b: &DocumentBuffer,
        (question, excerpt): (String, Excerpt),
    ) {
        if self.tabs.is_empty() || self.root != p.project_root {
            self.load(c, s, p.project_root.as_deref());
        }
        let is_used = |tab: &Tab| !tab.history.messages.is_empty() || tab.draft.pending.is_some();
        if is_used(&self.tabs[self.active]) || !self.draft().is_empty() {
            self.new_tab(c, s);
        }
        self.open = true;
        let tab = &mut self.tabs[self.active];
        tab.draft.prompt = question;
        tab.draft.excerpt = Some(excerpt);
        tab.send(ctx, c, s, b, p.project_root.clone(), None);
    }

    pub fn poll(&mut self, s: &Strings) {
        for tab in &mut self.tabs {
            tab.poll(self.dir.as_deref(), s);
        }
    }

    pub fn config_change(&mut self, c: &Config) -> Option<Config> {
        if !self.toggle_inline && self.changed_model.is_none() {
            return None;
        }
        let mut config = c.clone();
        if std::mem::take(&mut self.toggle_inline) {
            config.ghost_text_enabled = !config.ghost_text_enabled;
        }
        if let Some(model) = self.changed_model.take() {
            config.ai_model = model;
        }
        Some(config)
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
        let style = styles::active(c);
        ui.spacing_mut().item_spacing.x = style.status_gap();
        let height = style.tab_height(c);
        let mut clear = false;
        ui.horizontal(|ui| {
            let layout = egui::Layout::right_to_left(egui::Align::Center);
            let size = egui::vec2(ui.available_width(), height);
            ui.allocate_ui_with_layout(size, layout, |ui| {
                ui.spacing_mut().item_spacing.x = 1.;
                ui.add_space(8.);
                let more = head_button(ui, c, "more", "More", false);
                #[cfg(test)]
                ui.data_mut(|d| d.insert_temp("chat_more".into(), more.id));
                widgets::dropdown(&more)
                    .align(egui::RectAlign::BOTTOM_END)
                    .show(|ui| {
                        widgets::dropdown_spacing(ui);
                        let state = Some(Some(c.ghost_text_enabled));
                        let names = [tr("Inline completion"), &s.ai_refresh, &s.ai_clear];
                        ui.set_width(widgets::rows_width(ui, names));
                        if widgets::row(ui, names[0], "", state).clicked() {
                            self.toggle_inline = true;
                            ui.close();
                        }
                        if widgets::row(ui, names[1], "", None).clicked() {
                            self.models.refresh(ui.ctx(), c);
                            ui.close();
                        }
                        if widgets::row(ui, names[2], "", None).clicked() {
                            clear = true;
                            ui.close();
                        }
                    });
                create = head_button(ui, c, "plus", &s.ai_new, false).clicked();
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    use super::tabs::{self, Action};
                    let tabs: Vec<_> = self
                        .tabs
                        .iter()
                        .enumerate()
                        .map(|(index, tab)| tabs::Tab {
                            index,
                            path: None,
                            dirty: false,
                            closable: index == self.active,
                            caption: Some(message(&s.ai_chat, "id", &tab.id.to_string())),
                        })
                        .collect();
                    match tabs::strip(ui, "chat_tabs", &tabs, None, self.active, c, s) {
                        Some(Action::Select(i)) => {
                            self.active = i;
                            self.focus = true;
                        }
                        Some(Action::Close(i)) => close = Some(i),
                        None => {}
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
        let chat_id = (&self.root, tab.id);
        let render = |ui: &mut Ui| {
            tab.draft.confirm_clear |= clear;
            ui.add_space(6.);
            ui.horizontal(|ui| {
                let mode = widgets::chat_mode(c);
                let tint = if mode == "Local" {
                    palette.success
                } else {
                    palette.warning
                };
                dialogs::tag(ui, c, tr(mode), tint, false).on_hover_text(&c.ai_base_url);
                let width = ui.available_width();
                let model = &mut tab.history.model;
                if self.models.field(ui, c, s, model, width, false) {
                    self.changed_model = Some(model.clone());
                    tab.save(dir, s);
                }
            });
            let busy = tab.draft.pending.is_some();
            let enabled = c.has(Module::Ai) && !busy && !tab.draft.confirm_clear;
            if enabled {
                tab.draft.estimate.update(
                    ui.ctx(),
                    self.root.as_deref(),
                    ai::candidates(&tab.draft.prompt, &tab.draft.files),
                );
            }
            let mut composer = Composer {
                candidates: &mut self.candidates,
                focus: &mut self.focus,
                prompt_id: &mut self.prompt_id,
            };
            let mut retry = None;
            let (send, stop) = ui
                .with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                    let action = composer.show(ui, c, s, p, b, tab);
                    widgets::divider(ui);
                    ui.vertical(|ui| {
                        (edit, retry) = conversation(ui, c, s, tab, b, dir);
                    });
                    action
                })
                .inner;
            if stop {
                tab.stop();
                self.focus = true;
            } else if enabled && (send || retry.is_some()) {
                tab.send(ui.ctx(), c, s, b, self.root.clone(), retry);
            }
            if tab.draft.confirm_clear
                && let Some(clear) = dialogs::confirm_discard(
                    ui.ctx(),
                    c,
                    "clear-ai-history",
                    &s.ai_clear,
                    "Remove this tab’s messages and stop any active response?",
                    &s.ai_clear,
                    &s.cancel,
                )
            {
                tab.draft.confirm_clear = false;
                if clear {
                    tab.stop();
                    tab.history.messages.clear();
                    tab.draft.error = None;
                    tab.save(dir, s);
                }
                self.focus = true;
            }
        };
        let margin = egui::Margin {
            left: 8,
            right: 8,
            top: 0,
            bottom: 8,
        };
        ui.push_id(chat_id, |ui| {
            egui::Frame::new().inner_margin(margin).show(ui, render)
        });
        edit
    }
}

struct Composer<'a> {
    candidates: &'a mut Candidates,
    focus: &'a mut bool,
    prompt_id: &'a mut Option<egui::Id>,
}
impl Composer<'_> {
    fn show(
        &mut self,
        ui: &mut Ui,
        c: &Config,
        s: &Strings,
        p: &Project,
        b: &DocumentBuffer,
        tab: &mut Tab,
    ) -> (bool, bool) {
        let candidates = &mut *self.candidates;
        let focus = &mut *self.focus;
        let prompt_id = &mut *self.prompt_id;
        let palette = theme::palette(c);
        let busy = tab.draft.pending.is_some();
        let enabled = c.has(Module::Ai) && !busy && !tab.draft.confirm_clear;
        let mut send = false;
        let mut stop = false;
        dialogs::card(ui, c)
            .fill(ui.visuals().extreme_bg_color)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let span = context_span(b, tab.include_context(c));
                let tokens = message(&s.ai_tokens, "n", &estimate(tab, c, b).to_string());
                let can_send = enabled && !tab.draft.prompt.trim().is_empty();
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.;
                    ui.add_enabled_ui(enabled, |ui| {
                        candidates.attach(ui, c, p, &mut tab.draft, focus);
                        let is_possible = b.kind == BufferKind::Document && b.len() > 0;
                        ui.add_enabled_ui(is_possible, |ui| {
                            let button = head_button(ui, c, "code", "Context", span.is_some());
                            let tip = "Include the selection or the lines around the cursor";
                            if button.on_hover_text(tr(tip)).clicked() {
                                tab.draft.include_context = Some(span.is_none());
                            }
                        });
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if busy {
                            let tint = Some(palette.error);
                            stop =
                                widgets::tinted_choice_button(ui, c, "Stop", false, tint).clicked();
                        } else {
                            let tip = tr("Enter sends · Shift+Enter starts a new line");
                            send = ui
                                .add_enabled_ui(can_send, |ui| widgets::primary(ui, c, &s.ai_send))
                                .inner
                                .on_hover_text(tip)
                                .clicked();
                        }
                        ui.add_space(6.);
                        ui.add(egui::Label::new(RichText::new(tokens).small().weak()).truncate());
                    });
                });
                let height = (ui.text_style_height(&egui::TextStyle::Body) * 3.5)
                    .min(ui.available_height() * 0.5);
                ui.allocate_ui_with_layout(
                    egui::vec2(ui.available_width(), height),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.add_enabled_ui(enabled, |ui| {
                            *prompt_id = Some(ui.make_persistent_id("prompt"));
                            send |= prompt(
                                ui,
                                &mut tab.draft.prompt,
                                candidates,
                                s,
                                p,
                                std::mem::take(focus),
                            );
                        });
                    },
                );
            });
        if !busy {
            let context =
                context_span(b, tab.include_context(c)).map(|r| request::context_label(b, &r));
            if let Some(remove) = chips(ui, c, tab.draft.attached(), context.as_deref(), true) {
                match remove {
                    Chip::File(name) => {
                        tab.draft.files.retain(|f| f != &name);
                        ai::detach(&mut tab.draft.prompt, &name);
                    }
                    Chip::Context => tab.draft.include_context = Some(false),
                }
            }
        }

        (send, stop)
    }
}

// Only plain text: the answer of the model cannot ask for images from the network nor
// open links. The code blocks keep the original text.
#[derive(Debug, PartialEq)]
enum Markdown<'a> {
    Line(&'a str),
    Code(&'a str, &'a str),
}

fn markdown(mut rest: &str) -> impl Iterator<Item = Markdown<'_>> {
    std::iter::from_fn(move || {
        let line = rest.split_inclusive('\n').next()?;
        rest = rest.strip_prefix(line)?;
        let line = line.trim_end_matches(['\r', '\n']);
        let trimmed = line.trim_start();
        let marker = match trimmed.chars().next() {
            Some(c @ ('`' | '~')) if trimmed.chars().take_while(|&v| v == c).count() >= 3 => c,
            _ => return Some(Markdown::Line(line)),
        };
        let width = trimmed.chars().take_while(|&v| v == marker).count();
        let lang = trimmed
            .trim_start_matches(marker)
            .split_whitespace()
            .next()
            .unwrap_or("code");
        let body = rest;
        for next in body.split_inclusive('\n') {
            let remaining = rest;
            rest = rest.strip_prefix(next)?;
            let close = next.trim();
            if close.len() >= width && close.chars().all(|c| c == marker) {
                return Some(Markdown::Code(lang, body.strip_suffix(remaining)?));
            }
        }
        Some(Markdown::Code(lang, body))
    })
}

fn markdown_line(line: &str, font: egui::FontId, p: theme::Palette) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    let hashes = line.chars().take_while(|&ch| ch == '#').count();
    let heading = (1..=6).contains(&hashes) && line.trim_start_matches('#').starts_with(' ');
    let mut text = line;
    let mut normal = egui::TextFormat::simple(font.clone(), p.fg);
    if heading {
        normal.font_id.size *= if hashes == 1 { 1.45 } else { 1.2 };
        normal.color = p.accent;
        text = line.trim_start_matches('#').trim_start();
    } else if let Some(rest) = ["- ", "* ", "+ "]
        .iter()
        .find_map(|prefix| line.trim_start().strip_prefix(prefix))
    {
        job.append("  • ", 0., normal.clone());
        text = rest;
    } else if let Some((number, rest)) = line.trim_start().split_once(['.', ')'])
        && (1..=9).contains(&number.len())
        && number.chars().all(|c| c.is_ascii_digit())
        && rest.starts_with(char::is_whitespace)
    {
        job.append(&format!("  {number}. "), 0., normal.clone());
        text = rest.trim_start();
    }
    while let Some((before, tail)) = text.split_once('`')
        && let Some((code, after)) = tail.split_once('`')
    {
        job.append(before, 0., normal.clone());
        let mut fmt = normal.clone();
        fmt.font_id = egui::FontId::monospace(font.size);
        fmt.background = p.surface;
        fmt.color = p.accent;
        job.append(code, 0., fmt);
        text = after;
    }
    job.append(text, 0., normal);
    job
}
#[test]
fn markdown_headings_lists_and_code() {
    let font = || egui::FontId::proportional(14.);
    let p = theme::palette(&Config::default());
    assert_eq!(markdown_line("## Ação", font(), p).text, "Ação");
    assert_eq!(markdown_line("12) ação", font(), p).text, "  12. ação");
    assert_eq!(
        markdown_line("1.23 `literal", font(), p).text,
        "1.23 `literal"
    );
    let job = markdown_line("- `ç ã é🙂`", font(), p);
    assert_eq!(job.text, "  • ç ã é🙂");
    assert!(
        job.sections
            .iter()
            .any(|s| s.format.background == p.surface)
    );
}
enum Chip {
    File(String),
    Context,
}

fn chips(
    ui: &mut Ui,
    c: &Config,
    names: Vec<String>,
    context: Option<&str>,
    scroll: bool,
) -> Option<Chip> {
    if names.is_empty() && context.is_none() {
        return None;
    }
    let p = theme::palette(c);
    let close = styles::active(c).symbol("×", "x");
    let mut remove = None;
    let row = |ui: &mut Ui| {
        for name in names {
            if dialogs::tag(ui, c, &format!("{name} {close}"), p.fg, true)
                .on_hover_text(&name)
                .clicked()
            {
                remove = Some(Chip::File(name));
            }
        }
        if let Some(label) = context
            && dialogs::tag(ui, c, &format!("{} {close}", tr_message(label)), p.fg, true).clicked()
        {
            remove = Some(Chip::Context);
        }
    };
    if scroll {
        ui.horizontal(|ui| ScrollArea::horizontal().id_salt("draft-tags").show(ui, row));
    } else {
        ui.horizontal_wrapped(row);
    }
    remove
}

fn user_card(ui: &mut Ui, c: &Config, s: &Strings, m: &Message) -> Option<Chip> {
    let palette = theme::palette(c);
    let mut remove = None;
    ui.horizontal_top(|ui| {
        ui.add_space(ui.available_width() * 0.1);
        dialogs::card(ui, c).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.vertical(|ui| {
                if let Some(excerpt) = &m.excerpt {
                    let name = excerpt
                        .path
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy();
                    let lines = format!("{name} · {}–{}", excerpt.line, excerpt.last_line());
                    ui.weak(lines).on_hover_text(&excerpt.text);
                }
                remove = chips(
                    ui,
                    c,
                    match m.excerpt {
                        None => ai::attachments(&m.content, &m.files),
                        Some(_) => vec![],
                    },
                    m.context.as_deref(),
                    false,
                );
                ui.add(egui::Label::new(&m.content).wrap());
                for name in &m.truncated {
                    ui.colored_label(palette.warning, message(&s.ai_truncated, "file", name));
                }
            });
        });
    });
    remove
}

/// Where the code of an answer may go.
#[derive(Clone, Copy)]
enum Target<'a> {
    /// The answer did not end: its code may be cut in the middle.
    Nowhere,
    Cursor,
    Lines(&'a Excerpt),
}

fn answer_body(
    ui: &mut Ui,
    c: &Config,
    s: &Strings,
    b: &DocumentBuffer,
    target: Target,
    text: &str,
) -> Option<Edit> {
    let palette = theme::palette(c);
    let mut edit = None;
    for part in markdown(text) {
        match part {
            Markdown::Line("") => ui.add_space(ui.spacing().item_spacing.y),
            Markdown::Line(line) => {
                let font = egui::TextStyle::Body.resolve(ui.style());
                let job = markdown_line(line, font, palette);
                ui.add(egui::Label::new(job).wrap());
            }
            Markdown::Code(lang, code) => {
                dialogs::card(ui, c).fill(palette.bg).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.;
                        ui.weak(lang);
                        let action = |ui: &mut Ui, label: &str| {
                            let accent = Some(palette.accent);
                            let button = widgets::tinted_choice_button(ui, c, label, false, accent);
                            let tip =
                                tr("Opens a comparison. Nothing changes until you accept it.");
                            button.on_hover_text(tip).clicked()
                        };
                        let is_document = b.kind == BufferKind::Document && !code.is_empty();
                        match target {
                            Target::Lines(excerpt) => {
                                if action(ui, tr("Review correction")) {
                                    edit = Some(Edit::Correct(excerpt.clone(), code.into()));
                                }
                            }
                            Target::Cursor if is_document => {
                                if action(ui, &s.ai_insert) {
                                    edit = Some(Edit::Insert(code.into()));
                                }
                                if !b.selected().is_empty() && action(ui, &s.replace) {
                                    edit = Some(Edit::Replace(code.into()));
                                }
                            }
                            Target::Cursor | Target::Nowhere => {}
                        }
                        if widgets::tool_text(ui, c, &s.tree_copy).clicked() {
                            ui.ctx().copy_text(code.into());
                        }
                    });
                    widgets::divider(ui);
                    ui.add(
                        egui::Label::new(
                            RichText::new(code.trim_end_matches(['\r', '\n']))
                                .monospace()
                                .color(palette.fg),
                        )
                        .wrap(),
                    );
                });
            }
        }
    }
    edit
}

fn conversation(
    ui: &mut Ui,
    c: &Config,
    s: &Strings,
    tab: &mut Tab,
    b: &DocumentBuffer,
    dir: Option<&Path>,
) -> (Option<Edit>, Option<usize>) {
    let empty =
        tab.history.messages.is_empty() && tab.draft.pending.is_none() && tab.draft.error.is_none();
    if empty && c.has(Module::Ai) {
        let height = styles::active(c).row_height(c);
        ui.add_space(((ui.available_height() - height * 4.) * 0.5).max(0.));
        ui.vertical_centered(|ui| {
            ui.strong(tr("Questions about the project"));
            ui.weak(tr("Chat runs against your configured server. Attach files with @ or reference a selection."));
        });
        return (None, None);
    }
    ScrollArea::vertical()
        .id_salt("transcript")
        .min_scrolled_height(0.)
        .stick_to_bottom(true)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let action = transcript(ui, c, s, tab, b, dir);
            if !c.has(Module::Ai) {
                ui.weak(&s.ai_disabled);
            }
            if let Some(err) = &tab.draft.error {
                dialogs::modal_callout(ui, c, true, |ui| {
                    ui.colored_label(theme::palette(c).error, crate::privacy::message(err));
                });
            }
            action
        })
        .inner
}

fn transcript(
    ui: &mut Ui,
    c: &Config,
    s: &Strings,
    tab: &mut Tab,
    b: &DocumentBuffer,
    dir: Option<&Path>,
) -> (Option<Edit>, Option<usize>) {
    let mut edit = None;
    let mut retry = None;
    let mut detach = None;
    let busy = tab.draft.pending.is_some();
    for (i, m) in tab.history.messages.iter().enumerate() {
        if m.role == "user" {
            if let Some(chip) = ui.add_enabled_ui(!busy, |ui| user_card(ui, c, s, m)).inner {
                detach = Some((i, chip));
            }
        } else {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 8.;
                ui.add(
                    egui::Label::new(
                        RichText::new(m.metadata.as_deref().unwrap_or(&tab.history.model))
                            .monospace()
                            .small()
                            .weak(),
                    )
                    .wrap(),
                );
                if widgets::tool_text(ui, c, &s.tree_copy).clicked() {
                    ui.ctx().copy_text(m.content.clone());
                }
                if ui
                    .add_enabled_ui(!busy && c.has(Module::Ai) && i > 0, |ui| {
                        widgets::tool_text(ui, c, styles::active(c).symbol("↻", "R"))
                    })
                    .inner
                    .on_hover_text(tr("Regenerate with current files and editor context"))
                    .clicked()
                {
                    retry = Some(i);
                }
            });
            let asked = i.checked_sub(1).map(|i| &tab.history.messages[i]);
            let excerpt = asked.and_then(|asked| asked.excerpt.as_ref());
            let target = excerpt.map_or(Target::Cursor, Target::Lines);
            edit = answer_body(ui, c, s, b, target, &m.content).or(edit);
        }
        ui.add_space(ui.spacing().item_spacing.y);
    }
    if let Some((i, chip)) = detach {
        let m = &mut tab.history.messages[i];
        match chip {
            Chip::File(name) => {
                ai::detach(&mut m.content, &name);
                m.files.retain(|v| v != &name);
                m.truncated.retain(|v| v != &name);
            }
            Chip::Context => m.context = None,
        }
        tab.save(dir, s);
    }
    if let Some(pending) = &tab.draft.pending {
        ui.add_enabled_ui(false, |ui| user_card(ui, c, s, &pending.user));
        ui.weak(pending.metadata());
        if pending.partial.is_empty() {
            ui.weak(&s.ai_pending);
        } else {
            answer_body(ui, c, s, b, Target::Nowhere, &pending.partial);
        }
    }
    for name in &tab.draft.estimate.truncated {
        ui.colored_label(
            theme::palette(c).warning,
            message(&s.ai_truncated, "file", name),
        );
    }
    (edit, retry)
}

#[test]
fn load_saved_tabs_without_drafts() {
    let folder = tempfile::tempdir().unwrap();
    let c = Config::default();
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
    assert!(!saved.contains("unsent"));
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

#[test]
fn fences_preserve_unicode_crlf_and_unclosed_bodies() {
    use Markdown::{Code, Line};
    let input = "Ação ``` inline\r\n````tex\r\nç ã é 🙂\r\n```\r\n````\r\nfim\n~~~\nsem fim🙂";
    assert_eq!(
        markdown(input).collect::<Vec<_>>(),
        [
            Line("Ação ``` inline"),
            Code("tex", "ç ã é 🙂\r\n```\r\n"),
            Line("fim"),
            Code("code", "sem fim🙂")
        ]
    );
    assert_eq!(markdown("```tex\nç 🙂").next(), Some(Code("tex", "ç 🙂")));
    assert_eq!(markdown("```tex").next(), Some(Code("tex", "")));
}

#[test]
fn insert_button_applies_fenced_code_at_unicode_cursor() {
    for style in &crate::ui::styles::names() {
        let style = style.as_str();
        let ctx = egui::Context::default();
        let c = Config {
            ui_style: style.into(),
            ..Default::default()
        };
        let s = Strings::default();
        let messages = [Message::new("assistant", "```tex\nç ã é 🙂\n```".into())];
        let frame = |events| {
            let mut edit = None;
            let mut out = ctx.run_ui(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ui| {
                    edit = answer_body(
                        ui,
                        &c,
                        &s,
                        &DocumentBuffer::new(None, BufferKind::Document, ""),
                        Target::Cursor,
                        &messages[0].content,
                    );
                },
            );
            out.textures_delta.clear();
            (edit, out.shapes)
        };
        let pos = frame(vec![])
            .1
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(t) if t.galley.text().contains(&s.ai_insert) => {
                    Some(t.pos + t.galley.size() * 0.5)
                }
                _ => None,
            })
            .unwrap();
        let click = |pressed| egui::Event::PointerButton {
            pos,
            pressed,
            button: egui::PointerButton::Primary,
            modifiers: Default::default(),
        };
        let edit = frame(vec![
            egui::Event::PointerMoved(pos),
            click(true),
            click(false),
        ])
        .0;
        assert_eq!(edit, Some(Edit::Insert("ç ã é 🙂\n".into())));
    }
}

#[test]
fn multiline_prompt_sends_only_on_plain_enter() {
    let ctx = egui::Context::default();
    let mut text = String::new();
    let mut candidates = Candidates::default();
    let mut frame = |events, focus| {
        let mut send = false;
        ctx.run_ui(
            egui::RawInput {
                events,
                ..Default::default()
            },
            |ui| {
                send = prompt(
                    ui,
                    &mut text,
                    &mut candidates,
                    &Strings::default(),
                    &Project::default(),
                    focus,
                );
            },
        )
        .textures_delta
        .clear();
        send
    };
    let enter = |modifiers| egui::Event::Key {
        key: egui::Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    };
    assert!(!frame(vec![], true));
    assert!(!frame(
        vec![
            egui::Event::Text("ç ã é 🙂".into()),
            enter(egui::Modifiers::SHIFT),
            egui::Event::Text("2\n3\n4\n5\n6".into())
        ],
        false
    ));
    assert!(frame(vec![enter(egui::Modifiers::NONE)], false));
    assert_eq!(text, "ç ã é 🙂\n2\n3\n4\n5\n6");
}

fn estimate(tab: &Tab, c: &Config, b: &DocumentBuffer) -> usize {
    let context = context_span(b, tab.include_context(c)).map_or(0, |r| r.len());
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
    let send = dialogs::submit_enter(ui, id);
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
                .frame(egui::Frame::NONE)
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
        use egui::TextBuffer;
        let end = cursor.primary.index;
        let prefix = text.char_range(egui::text::CharIndex(0)..end);
        if let Some((before, query)) = prefix.rsplit_once('@')
            && (before.is_empty() || before.ends_with(char::is_whitespace))
            && !query.contains(char::is_whitespace)
            && (output.response.has_focus()
                || ui.input(|i| i.pointer.any_down() || i.pointer.any_released()))
        {
            let start = before.chars().count();
            let query = query.to_lowercase();
            egui::Popup::from_response(&output.response)
                .open(true)
                .align(egui::RectAlign::TOP_START)
                .width(output.response.rect.width())
                // The frame of the menu of the style, as in all the others.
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
                                text.delete_char_range(egui::text::CharIndex(start)..end);
                                let pos =
                                    start + text.insert_text(&insert, egui::text::CharIndex(start));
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
