//! The symbol palette.
//!
//! The idea: one searches by the name or by the meaning ("not equal", "sum") in the same
//! table completion uses, and each symbol appears drawn. In: the search. Out: the command
//! and the package it needs.
use super::{Answer, Desk, Insertion, Panel, formula_button, paint_formula};
use crate::{
    format::Format,
    i18n::tr,
    symbols::{SYMBOLS, Symbol, search},
    ui::dialogs::modal_shell,
};

pub struct Symbols {
    query: String,
    format: Format,
}

impl Symbols {
    pub fn new(format: Format) -> Self {
        let query = String::new();
        Self { query, format }
    }
}

pub fn insertion(symbol: &Symbol, format: Format) -> Insertion {
    // Typst reads the character itself, in the text and in mathematics.
    if matches!(format, Format::Typst | Format::Plain) {
        return Insertion {
            text: symbol.character.to_string(),
            ..Default::default()
        };
    }
    let is_text = symbol.group == "Text";
    Insertion {
        // A space separates `\alpha` from the next letter.
        text: format!("{} ", symbol.command),
        packages: symbol
            .package
            .into_iter()
            .filter(|_| format == Format::Latex)
            .collect(),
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
            let field = crate::ui::widgets::field(ui, &mut self.query)
                .hint_text(tr("Search by name or meaning: sum, integral, not equal"))
                .desired_width(f32::INFINITY);
            ui.add(field).request_focus();
            let found = search(&self.query);
            if enter && !self.query.trim().is_empty() {
                chosen = found.first().copied();
            }
            let side = config.ui_font_size * 3.4;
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
                    let size = egui::Vec2::splat(config.ui_font_size * 4.6);
                    let (area, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                    let shown = symbol.character.to_string();
                    let font = config.ui_font_size * 3.4;
                    paint_formula(ui, desk.math, area, &shown, font, true);
                    ui.monospace(symbol.command);
                    let package = symbol.package.filter(|_| self.format == Format::Latex);
                    if let Some(package) = package {
                        ui.weak(format!("\\usepackage{{{package}}}"));
                    }
                    ui.weak(tr("Shift+click inserts without closing the window"));
                }
                None => {
                    ui.weak(&desk.strings.finder_empty);
                }
            });
        });
        match chosen {
            Some(symbol) if keep_open => {
                Some(Answer::InsertAnother(insertion(symbol, self.format)))
            }
            Some(symbol) => Some(Answer::Insert(insertion(symbol, self.format))),
            None => modal.should_close().then_some(Answer::Close),
        }
    }
}
#[test]
fn typst_integral_inserts_the_unicode_character() {
    let symbol = SYMBOLS.iter().find(|s| s.command == r"\int").unwrap();
    assert_eq!(insertion(symbol, Format::Typst).text, "∫");
    assert_eq!(insertion(symbol, Format::Latex).text, r"\int ");
}
