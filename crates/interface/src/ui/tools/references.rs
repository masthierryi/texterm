//! The references window: searches, writes in the `.bib` of the project and cites.
//!
//! The idea: a single list, and what changes is where it comes from: the project,
//! Crossref, arXiv, Zotero or Mendeley. Requests run off the screen and the answer
//! arrives through a channel. In: `Desk`. Out: `Answer::Cite`.
use super::{Answer, Desk, Panel};
use crate::{
    bibtex::Entry,
    config::Config,
    i18n::{message, tr},
    integrations::{
        background, mendeley,
        references::{Library, search},
        zotero,
    },
    symbols::fold,
    ui::{dialogs::*, key_field, shell, widgets},
    vault::{self, State},
};
use std::{path::Path, sync::mpsc::Receiver};

type Found = Result<Vec<Entry>, String>;
/// How many items the library brought; `None` if nothing changed.
type Synced = Result<Option<usize>, String>;

pub struct References {
    library: Library,
    query: String,
    /// What `found` answers.
    asked: String,
    found: Found,
    waiting: Option<Receiver<Found>>,
    selected: Option<usize>,
    syncing: Option<Receiver<Synced>>,
    synced: Option<Synced>,
    /// The browser is asking the person.
    connecting: Option<Receiver<Result<(), String>>>,
}

impl Default for References {
    fn default() -> Self {
        Self {
            library: Library::Project,
            query: String::new(),
            asked: String::new(),
            found: Ok(Vec::new()),
            waiting: None,
            selected: None,
            syncing: None,
            synced: None,
            connecting: None,
        }
    }
}

impl References {
    fn ask(&mut self, ctx: &egui::Context, config: &Config) {
        let (library, query, config) = (self.library, self.query.clone(), config.clone());
        self.asked = self.query.clone();
        self.selected = None;
        self.waiting = Some(background(ctx, move || search(library, &query, &config)));
    }
}

impl References {
    /// The button that copies the library, and what happened with the last copy.
    fn sync_row(&mut self, ui: &mut egui::Ui, config: &Config, root: Option<&Path>) {
        ui.horizontal(|ui| {
            let is_ready = root.is_some() && self.syncing.is_none();
            let button = |ui: &mut egui::Ui| widgets::tool_text(ui, config, tr("Sync library"));
            let is_asked = ui.add_enabled_ui(is_ready, button).inner.clicked();
            if let (true, Some(root)) = (is_asked, root) {
                let (root, config) = (root.to_owned(), config.clone());
                let is_mendeley = self.library == Library::Mendeley;
                let work = move || match is_mendeley {
                    true => mendeley::sync(&root, &config.mendeley_app),
                    false => zotero::sync(&root, &config),
                };
                self.syncing = Some(background(ui.ctx(), work));
            }
            let file = match self.library {
                Library::Mendeley => mendeley::MIRROR,
                _ => zotero::MIRROR,
            };
            let about = |text: &str| message(text, "file", file);
            let status = match &self.synced {
                _ if self.syncing.is_some() => {
                    ui.spinner();
                    tr("Copying the library…").into()
                }
                None if root.is_none() => tr("Open a project folder first.").into(),
                None => about(tr("Copies the whole library to {file}, in the project.")),
                Some(Ok(None)) => about(tr("{file} is up to date.")),
                Some(Ok(Some(count))) => {
                    let text = about(tr("{file} has the {count} items of the library."));
                    message(&text, "count", &count.to_string())
                }
                Some(Err(reason)) => {
                    let color = ui.visuals().error_fg_color;
                    ui.colored_label(color, crate::privacy::message(reason));
                    return;
                }
            };
            ui.add(egui::Label::new(egui::RichText::new(status).weak()).wrap());
        });
    }
}

impl References {
    /// The application of the person, its secret, and the button that asks for permission.
    /// Whether there is an account.
    fn mendeley_account(&mut self, ui: &mut egui::Ui, config: &mut Config) -> bool {
        let is_connected = match vault::state(mendeley::PERMISSION) {
            State::Unknown => {
                vault::later(ui.ctx(), mendeley::PERMISSION, None);
                false
            }
            state => matches!(state, State::InVault | State::InMemory),
        };
        if is_connected {
            ui.horizontal(|ui| {
                ui.weak(tr("Mendeley account connected."));
                if widgets::tool_text(ui, config, "Disconnect").clicked() {
                    vault::later(ui.ctx(), mendeley::PERMISSION, Some(String::new()));
                    mendeley::forget();
                }
            });
            return true;
        }
        let text = tr(
            "Mendeley only answers registered applications. Register one, free, with this redirect URL, and enter its ID and secret:",
        );
        ui.add(egui::Label::new(egui::RichText::new(text).weak()).wrap());
        ui.horizontal_wrapped(|ui| {
            ui.monospace(mendeley::RETURN);
            if widgets::tool_text(ui, config, "Copy").clicked() {
                ui.ctx().copy_text(mendeley::RETURN.into());
            }
            if widgets::tool_text(ui, config, "Register an application").clicked() {
                let page = "https://dev.mendeley.com/myapps.html";
                ui.ctx().open_url(egui::OpenUrl::new_tab(page));
            }
        });
        let app = widgets::field(ui, &mut config.mendeley_app);
        let app = app.hint_text(tr("Application ID"));
        ui.add(app.desired_width(f32::INFINITY));
        ui.label(tr("Secret"));
        key_field::show(ui, config, mendeley::APP_SECRET);
        ui.horizontal(|ui| {
            let has_secret = matches!(
                vault::state(mendeley::APP_SECRET),
                State::InVault | State::InMemory
            );
            let is_ready =
                has_secret && !config.mendeley_app.trim().is_empty() && self.connecting.is_none();
            let button = |ui: &mut egui::Ui| widgets::primary(ui, config, "Connect");
            if ui.add_enabled_ui(is_ready, button).inner.clicked() {
                let (app, ctx) = (config.mendeley_app.clone(), ui.ctx().clone());
                self.connecting = Some(background(ui.ctx(), move || {
                    let open = |page| ctx.open_url(egui::OpenUrl::new_tab(page));
                    mendeley::connect(&app, open)
                }));
            }
            if self.connecting.is_some() {
                ui.spinner();
                ui.weak(tr("Waiting for the browser"));
            }
        });
        false
    }
}

/// An entry in the list, with the title in italics. The pointer only changes the
/// background, and nothing moves; every other row (`is_even`) is a little brighter.
fn entry_row(ui: &mut egui::Ui, entry: &Entry, is_even: bool, is_selected: bool) -> egui::Response {
    const AIR: egui::Vec2 = egui::vec2(6., 4.);
    let [who, title] = entry.who_and_title();
    let color = match is_selected {
        true => ui.visuals().selection.stroke.color,
        false => ui.visuals().text_color(),
    };
    let plain = egui::TextFormat::simple(egui::TextStyle::Body.resolve(ui.style()), color);
    let italics = egui::TextFormat {
        italics: true,
        ..plain.clone()
    };
    let mut job = egui::text::LayoutJob::default();
    job.wrap.max_width = ui.available_width() - 2. * AIR.x;
    let space = if who.is_empty() || title.is_empty() {
        0.
    } else {
        6.
    };
    job.append(&who, 0., plain);
    job.append(&title, space, italics);
    let text = ui.painter().layout_job(job);
    let size = egui::vec2(ui.available_width(), text.size().y + 2. * AIR.y);
    let (rect, row) = ui.allocate_exact_size(size, egui::Sense::click());
    let visuals = ui.visuals();
    let fill = if is_selected {
        visuals.selection.bg_fill
    } else if row.hovered() || row.has_focus() {
        visuals.widgets.hovered.weak_bg_fill
    } else if is_even {
        visuals.text_color().gamma_multiply(0.05)
    } else {
        egui::Color32::TRANSPARENT
    };
    ui.painter().rect_filled(rect, 0., fill);
    ui.painter().galley(rect.min + AIR, text, color);
    let name = entry.summary();
    let kind = egui::WidgetType::SelectableLabel;
    row.widget_info(|| egui::WidgetInfo::selected(kind, true, is_selected, &name));
    row
}

impl Panel for References {
    fn show(&mut self, ctx: &egui::Context, desk: &mut Desk<'_>) -> Option<Answer> {
        if let Some(found) = self.waiting.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.waiting = None;
            self.found = found;
        }
        if let Some(synced) = self.syncing.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.syncing = None;
            let has_changed = matches!(synced, Ok(Some(_)));
            self.synced = Some(synced);
            if has_changed {
                return Some(Answer::Reread);
            }
        }
        if let Some(answer) = self.connecting.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.connecting = None;
            self.found = answer.map(|()| Vec::new());
        }
        if self.library == Library::Project {
            let words = fold(&self.query);
            let is_match = |entry: &&Entry| {
                let text = fold(&format!("{} {}", entry.key, entry.summary()));
                words.split_whitespace().all(|word| text.contains(word))
            };
            self.found = Ok(desk.references.iter().filter(is_match).cloned().collect());
        }
        let enter = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
        let mut cite = None;
        let mut ask = false;

        let config = desk.config.clone();
        let modal = modal_shell(ctx, &config, "references", tr("References"), |ui| {
            const LIBRARIES: [(Library, &str); 5] = [
                (Library::Project, "Project"),
                (Library::Crossref, "Crossref"),
                (Library::Arxiv, "arXiv"),
                (Library::Zotero, "Zotero"),
                (Library::Mendeley, "Mendeley"),
            ];
            let names = LIBRARIES.map(|(_, name)| (name, ""));
            let now = LIBRARIES.iter().position(|(l, _)| *l == self.library);
            let height = widgets::row_height(ui);
            let picked = ui
                .horizontal_wrapped(|ui| {
                    shell::segmented(ui, &config, "library", &names, now.unwrap_or(0), height)
                })
                .inner;
            if let Some(i) = picked {
                self.library = LIBRARIES[i].0;
                self.found = Ok(Vec::new());
                self.selected = None;
                self.synced = None;
                ask = i > 0 && !self.query.trim().is_empty();
            }
            let is_online = self.library != Library::Project;
            let hint = if is_online {
                "Title, author, DOI or arXiv number, then Enter"
            } else {
                "Filter by author, year or title"
            };
            let field = widgets::field(ui, &mut self.query)
                .hint_text(tr(hint))
                .desired_width(f32::INFINITY);
            let field = ui.add(field);
            // The fields of an account below may have it.
            if ui.memory(|memory| memory.focused().is_none()) {
                field.request_focus();
            }
            if self.library == Library::Zotero {
                ui.collapsing(tr("zotero.org account"), |ui| {
                    ui.weak(tr("Leave empty to use the Zotero open on this computer."));
                    let user = widgets::field(ui, &mut desk.config.zotero_user);
                    ui.add(user.hint_text(tr("User number")));
                    ui.label(&desk.strings.ai_api_key);
                    key_field::show(ui, desk.config, vault::ZOTERO);
                });
                self.sync_row(ui, desk.config, desk.root);
            }
            if self.library == Library::Mendeley && self.mendeley_account(ui, desk.config) {
                self.sync_row(ui, desk.config, desk.root);
            }
            egui::ScrollArea::vertical()
                .max_height(300.)
                .auto_shrink([false, true])
                .show(ui, |ui| match &self.found {
                    _ if self.waiting.is_some() => {
                        ui.spinner();
                    }
                    Err(reason) => {
                        ui.colored_label(
                            ui.visuals().error_fg_color,
                            crate::privacy::message(reason),
                        );
                    }
                    Ok(entries) => {
                        ui.spacing_mut().item_spacing.y = 0.;
                        for (i, entry) in entries.iter().enumerate() {
                            let is_selected = self.selected == Some(i);
                            let row = entry_row(ui, entry, i % 2 == 1, is_selected);
                            if row.clicked() {
                                self.selected = Some(i);
                            }
                            if row.double_clicked() {
                                cite = Some(entry.clone());
                            }
                            if is_selected {
                                ui.monospace(entry.format());
                            }
                        }
                        if entries.is_empty() && (!is_online || !self.asked.is_empty()) {
                            ui.weak(&desk.strings.finder_empty);
                        }
                    }
                });
            Footer {
                primary: "Cite",
                cancel: &desk.strings.cancel,
                blocked: self.selected.is_none(),
                ..Default::default()
            }
            .modal_footer(ui, &config)
        });
        let entries = self.found.as_deref().unwrap_or_default();
        let selected = self.selected.and_then(|i| entries.get(i)).cloned();
        if enter && self.library != Library::Project && self.query != self.asked {
            ask = true;
        } else if enter || modal.inner == Some(Choice::Primary) {
            cite = cite
                .or(selected)
                .or_else(|| (entries.len() == 1).then(|| entries[0].clone()));
        }
        if ask {
            self.ask(ctx, desk.config);
        }
        match cite {
            Some(entry) => Some(Answer::Cite(entry)),
            None if modal.inner == Some(Choice::Cancel) => Some(Answer::Close),
            None => modal.should_close().then_some(Answer::Close),
        }
    }
}
