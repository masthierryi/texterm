use super::help_modals::{columns, render_cheatsheet_card, render_key_pill};
use crate::{i18n::Strings, snippets::store::SnippetStore};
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

pub fn show(ui: &mut Ui, s: &Strings, store: &SnippetStore) {
    let mut groups = std::collections::BTreeMap::new();
    for entry in store.reference() {
        let category = if entry.5.is_empty() {
            &s.snippet_uncategorized
        } else {
            entry.5
        };
        groups.entry(category).or_insert_with(Vec::new).push(entry);
    }
    columns(ui, |cols| {
        for (category, entries) in groups {
            for chunk in entries.chunks(14) {
                let shortest = (0..cols.len())
                    .min_by(|&a, &b| cols[a].cursor().top().total_cmp(&cols[b].cursor().top()))
                    .unwrap();
                render_cheatsheet_card(&mut cols[shortest], category, |ui| {
                    for &(trigger, description, body, auto, context, _) in chunk {
                        ui.horizontal_wrapped(|ui| {
                            render_key_pill(ui, trigger);
                            ui.weak(context_label(s, context).as_ref());
                            ui.weak(if auto { &s.automatic } else { &s.tab_key });
                            ui.label(description);
                        })
                        .response
                        .on_hover_ui(|ui| {
                            ui.code(body);
                        });
                    }
                });
            }
        }
    });
}
