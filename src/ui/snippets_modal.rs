use super::help_modals::{card, pill};
use crate::{i18n::Strings, snippets::store::SnippetStore};
use egui::Ui;
pub fn show(ui: &mut Ui, s: &Strings, store: &SnippetStore) {
    let groups = [
        (&s.math_group, &s.math_symbol),
        (&s.structure_group, &s.text_symbol),
        (&s.env_group, &s.env_symbol),
        (&s.operators_group, &s.op_symbol),
    ];
    static EXAMPLES: std::sync::LazyLock<SnippetStore> =
        std::sync::LazyLock::new(|| SnippetStore::parse(&Strings::default().snippet_template));
    let examples = &*EXAMPLES;
    let category = |body: &str| {
        if body.contains(r"\begin") {
            2
        } else if body.contains('$') && body.contains("$$")
            || body.contains(r"\(")
            || body.contains(r"\[")
        {
            0
        } else if [
            r"\frac", r"\sum", r"\hat", r"\int", r"\bar", r"\sqrt", r"\vec", r"\dot", r"\lim",
        ]
        .iter()
        .any(|a| body.contains(a))
        {
            3
        } else {
            1
        }
    };
    let n = if ui.available_width() > 550. { 2 } else { 1 };
    ui.columns(n, |cols| {
        for (i, (title, symbol)) in groups.iter().enumerate() {
            card(&mut cols[i % n], title, |ui| {
                let mut entries: Vec<_> = store
                    .reference()
                    .filter(|item| category(item.2) == i)
                    .collect();
                if entries.is_empty() {
                    ui.weak(&s.example);
                    entries.extend(examples.reference().filter(|item| category(item.2) == i));
                }
                for (trigger, description, body, auto) in entries {
                    ui.horizontal_wrapped(|ui| {
                        ui.strong(symbol.as_str());
                        pill(ui, trigger);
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
    });
}
