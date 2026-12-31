//! The dialog of a new temporary document.
//!
//! The idea: it asks for a name and a format, and then the document is like any local tab.
use super::*;
use crate::ui::dialogs::{Choice, Footer, modal_shell};

#[derive(Default)]
pub(super) struct Dialog {
    name: String,
    focused: bool,
    kind: usize,
    error: String,
}

impl Texterm {
    pub(super) fn temp_dialog(&mut self, ctx: &Context) {
        let Some(form) = &mut self.desktop.temporary else {
            return;
        };
        let c = &self.config;
        let formats = [
            Format::Latex,
            Format::Typst,
            Format::Markdown,
            Format::Plain,
        ];
        let modal = modal_shell(ctx, c, "temp_file", "Create temp file", |ui| {
            ui.label(tr("Temporary files are deleted 3 days after the last edit. Open files are kept until closed."));
            ui.label(tr("Name"));
            let id = Id::new("temp_name");
            let enter = ui::dialogs::submit_enter(ui, id);
            let input = ui.add(ui::widgets::field(ui, &mut form.name).id(id));
            if !form.focused && !ui.is_sizing_pass() {
                input.request_focus();
                form.focused = true;
            }
            ui.horizontal_wrapped(|ui| {
                for (i, label) in ["tex", "typ", "md", "Other"].into_iter().enumerate() {
                    if ui::widgets::choice_button(ui, c, label, form.kind == i).clicked() {
                        form.kind = i;
                    }
                }
            });
            if ui::widgets::tool_text(ui, c, "Open temp folder").clicked()
                && let Err(e) = crate::temporary::folder().and_then(|p| crate::desktop::open(&p))
            {
                form.error = e.to_string();
            }
            if !form.error.is_empty() {
                let color = crate::theme::palette(c).error;
                ui.colored_label(color, crate::privacy::message(&form.error));
            }
            let blocked = form.name.trim().is_empty();
            Footer {
                primary: tr("Create file"),
                cancel: &self.strings.cancel,
                blocked,
                ..Default::default()
            }
            .modal_footer(ui, c)
            .or((enter && !blocked).then_some(Choice::Primary))
        });
        if modal.inner == Some(Choice::Primary) {
            match crate::temporary::create(&form.name, formats[form.kind]) {
                Ok(path) => {
                    self.desktop.temporary = None;
                    self.open_project_file(path);
                }
                Err(e) => form.error = e.to_string(),
            }
        } else if modal.should_close() || modal.inner == Some(Choice::Cancel) {
            self.desktop.temporary = None;
            self.focus_editor = true;
        }
    }
}
