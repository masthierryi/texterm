//! The sheet of snippets.
//!
//! The idea: the ones valid for the format of the open document, read from the file of
//! the person, with what each writes. In: the store of snippets. Out: the page.
use super::help_modals::{columns, is_wanted, query, render_cheatsheet_card, render_key_pill};
use crate::{
    format::Format,
    i18n::{Strings, tr},
    snippets::store::{Reference, SnippetStore},
};
use egui::Ui;
use std::borrow::Cow;

fn context_label<'a>(s: &'a Strings, context: &'a str) -> Cow<'a, str> {
    let expression = context
        .strip_suffix(" and not comment()")
        .unwrap_or(context);
    let label = match expression {
        "" => &s.snippet_any,
        "math()" => &s.snippet_math,
        "!math()" | "not math()" => &s.snippet_text,
        "comment()" => &s.snippet_context_comment,
        "not comment()" | "!comment()" => &s.snippet_both,
        _ => {
            if let Some(name) = expression
                .strip_prefix("env(")
                .and_then(|expr| expr.strip_suffix(')'))
            {
                let name = name.trim();
                for quote in ['"', '\''] {
                    if let Some(name) = name
                        .strip_prefix(quote)
                        .and_then(|name| name.strip_suffix(quote))
                        && !name.contains(quote)
                    {
                        return s.snippet_context_env.replace("{environment}", name).into();
                    }
                }
            }
            return context.into();
        }
    };
    label.as_str().into()
}

pub fn show(ui: &mut Ui, s: &Strings, store: &SnippetStore, format: Format) {
    let query = query(ui);
    if query.is_empty() {
        ui.weak(tr(
            "Type what is on the left and it becomes what is on the right. The ones with Tab wait for that key; the others change by themselves.",
        ));
        ui.add_space(6.);
    }
    let mut groups = std::collections::BTreeMap::new();
    for entry in store.reference_for(format) {
        let category = if entry.category.is_empty() {
            &s.snippet_uncategorized
        } else {
            tr(entry.category)
        };
        let texts = [
            &entry.typed,
            tr(entry.description),
            entry.description,
            category,
            &entry.result,
        ];
        if is_wanted(&query, &texts) {
            groups.entry(category).or_insert_with(Vec::new).push(entry);
        }
    }
    columns(ui, |cols| {
        for (category, entries) in groups {
            for chunk in entries.chunks(14) {
                let shortest = (0..cols.len())
                    .min_by(|&a, &b| cols[a].cursor().top().total_cmp(&cols[b].cursor().top()))
                    .unwrap();
                render_cheatsheet_card(&mut cols[shortest], category, |ui| {
                    for entry in chunk {
                        row(ui, s, entry);
                    }
                });
            }
        }
    });
}

/// `[x2] → x_2`, and what it is.
fn row(ui: &mut Ui, s: &Strings, entry: &Reference<'_>) {
    let line = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.;
        render_key_pill(ui, &entry.typed);
        if !entry.is_automatic {
            render_key_pill(ui, &s.tab_key);
        }
        ui.weak("→");
        let result = entry
            .result
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        ui.add(egui::Label::new(egui::RichText::new(result).monospace()).truncate());
    });
    let place = context_label(s, entry.context);
    line.response.on_hover_ui(|ui| {
        ui.code(&entry.result);
    });
    ui.horizontal(|ui| {
        ui.add_space(6.);
        ui.label(tr(entry.description));
        ui.weak(format!("· {place}"));
    });
    ui.add_space(3.);
}
