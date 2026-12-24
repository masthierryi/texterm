//! A janela de referências: procura, grava no `.bib` do projeto e cita.
//!
//! Ideia central: uma lista só, e o que muda é de onde ela vem: o projeto, o
//! Crossref, o arXiv ou o Zotero. Pedidos correm fora da tela e a resposta
//! chega por um canal. Entra: `Desk`. Sai: `Answer::Cite`.
use super::{Answer, Desk, Panel};
use crate::{
    bibtex::Entry,
    config::Config,
    i18n::{message, tr, tr_message},
    integrations::{
        background,
        references::{Library, search},
        zotero,
    },
    symbols::fold,
    ui::{dialogs::*, shell, widgets},
};
use std::{path::Path, sync::mpsc::Receiver};

type Found = Result<Vec<Entry>, String>;
/// Quantos itens a biblioteca trouxe; `None` se nada mudou.
type Synced = Result<Option<usize>, String>;

pub struct References {
    library: Library,
    query: String,
    /// O que `found` responde.
    asked: String,
    found: Found,
    waiting: Option<Receiver<Found>>,
    selected: Option<usize>,
    syncing: Option<Receiver<Synced>>,
    synced: Option<Synced>,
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
    /// O botão que copia a biblioteca, e o que aconteceu com a última cópia.
    fn sync_row(&mut self, ui: &mut egui::Ui, config: &Config, root: Option<&Path>) {
        ui.horizontal(|ui| {
            let is_ready = root.is_some() && self.syncing.is_none();
            let button = |ui: &mut egui::Ui| widgets::tool_text(ui, config, tr("Sync library"));
            let is_asked = ui.add_enabled_ui(is_ready, button).inner.clicked();
            if let (true, Some(root)) = (is_asked, root) {
                let (root, config) = (root.to_owned(), config.clone());
                let work = move || zotero::sync(&root, &config);
                self.syncing = Some(background(ui.ctx(), work));
            }
            let status = match &self.synced {
                _ if self.syncing.is_some() => {
                    ui.spinner();
                    tr("Copying the library…").into()
                }
                None if root.is_none() => tr("Open a project folder first.").into(),
                None => tr("Copies the whole library to zotero.bib, in the project.").into(),
                Some(Ok(None)) => tr("zotero.bib is up to date.").into(),
                Some(Ok(Some(count))) => {
                    let text = tr("zotero.bib has the {count} items of the library.");
                    message(text, "count", &count.to_string())
                }
                Some(Err(reason)) => {
                    let color = ui.visuals().error_fg_color;
                    ui.colored_label(color, tr_message(reason));
                    return;
                }
            };
            ui.add(egui::Label::new(egui::RichText::new(status).weak()).wrap());
        });
    }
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
            const LIBRARIES: [(Library, &str); 4] = [
                (Library::Project, "Project"),
                (Library::Crossref, "Crossref"),
                (Library::Arxiv, "arXiv"),
                (Library::Zotero, "Zotero"),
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
            ui.add(field).request_focus();
            if self.library == Library::Zotero {
                ui.collapsing(tr("zotero.org account"), |ui| {
                    ui.weak(tr("Leave empty to use the Zotero open on this computer."));
                    let user = widgets::field(ui, &mut desk.config.zotero_user);
                    ui.add(user.hint_text(tr("User number")));
                    let key = widgets::field(ui, &mut desk.config.zotero_key);
                    ui.add(key.password(true).hint_text(&desk.strings.ai_api_key));
                });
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
                        ui.colored_label(ui.visuals().error_fg_color, tr_message(reason));
                    }
                    Ok(entries) => {
                        for (i, entry) in entries.iter().enumerate() {
                            let is_selected = self.selected == Some(i);
                            let row = ui.selectable_label(is_selected, entry.summary());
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
