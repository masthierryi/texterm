//! Searches references, saves one in the project's `.bib` and cites it.
use super::{Answer, Desk, Panel};
use crate::{
    bibtex::Entry,
    config::Config,
    i18n::{tr, tr_message},
    integrations::{
        background,
        references::{Library, search},
    },
    symbols::fold,
    ui::{dialogs::*, shell, widgets},
};
use std::sync::mpsc::Receiver;

type Found = Result<Vec<Entry>, String>;

pub struct References {
    library: Library,
    query: String,
    /// What `found` answers.
    asked: String,
    found: Found,
    waiting: Option<Receiver<Found>>,
    selected: Option<usize>,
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

impl Panel for References {
    fn show(&mut self, ctx: &egui::Context, desk: &mut Desk<'_>) -> Option<Answer> {
        if let Some(found) = self.waiting.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.waiting = None;
            self.found = found;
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
