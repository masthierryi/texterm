//! Every symbol of `core/data/symbols.txt`, searched by name or by meaning.
use super::{Answer, Desk, Insertion, Panel, formula_button};
use crate::{
    i18n::tr,
    symbols::{SYMBOLS, Symbol, search},
    ui::dialogs::modal_shell,
};

#[derive(Default)]
pub struct Symbols {
    query: String,
}

pub fn insertion(symbol: &Symbol) -> Insertion {
    let is_text = symbol.group == "Text";
    Insertion {
        // A space keeps `\alpha` apart from the next letter.
        text: format!("{} ", symbol.command),
        packages: symbol.package.into_iter().collect(),
        is_math: !is_text,
        ..Default::default()
    }
}

impl Panel for Symbols {
    fn show(&mut self, ctx: &egui::Context, desk: &mut Desk<'_>) -> Option<Answer> {
        let enter = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
        let keep_open = ctx.input(|i| i.modifiers.shift);
        let mut chosen: Option<&Symbol> = None;
        let config = desk.config.clone();
        let modal = modal_shell(ctx, &config, "symbols", tr("Symbols"), |ui| {
            let field = egui::TextEdit::singleline(&mut self.query)
                .hint_text(tr("Search by name or meaning: sum, integral, not equal"))
                .desired_width(f32::INFINITY);
            ui.add(field).request_focus();
            let found = search(&self.query);
            if enter && !self.query.trim().is_empty() {
                chosen = found.first().copied();
            }
            let side = config.ui_font_size * 2.6;
            let mut hovered: Option<&Symbol> = None;
            egui::ScrollArea::vertical()
                .max_height(360.)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let groups: Vec<(&str, Vec<&Symbol>)> = if self.query.trim().is_empty() {
                        let groups = SYMBOLS.chunk_by(|a, b| a.group == b.group);
                        groups.map(|g| (g[0].group, g.iter().collect())).collect()
                    } else {
                        vec![("", found.clone())]
                    };
                    for (group, symbols) in groups {
                        if !group.is_empty() {
                            ui.strong(tr(group));
                        }
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = egui::vec2(2., 2.);
                            for symbol in symbols {
                                let character = symbol.character.to_string();
                                let button = formula_button(ui, desk.math, &character, side);
                                if button.hovered() {
                                    hovered = Some(symbol);
                                }
                                if button.clicked() {
                                    chosen = Some(symbol);
                                }
                            }
                        });
                    }
                });
            crate::ui::widgets::divider(ui);
            ui.horizontal(|ui| match hovered.or(found.first().copied()) {
                Some(symbol) => {
                    ui.monospace(symbol.command);
                    if let Some(package) = symbol.package {
                        ui.weak(format!("\\usepackage{{{package}}}"));
                    }
                    ui.weak(tr("Shift+click keeps this window open"));
                }
                None => {
                    ui.weak(&desk.strings.finder_empty);
                }
            });
        });
        match chosen {
            Some(symbol) if keep_open => Some(Answer::InsertAnother(insertion(symbol))),
            Some(symbol) => Some(Answer::Insert(insertion(symbol))),
            None => modal.should_close().then_some(Answer::Close),
        }
    }
}
