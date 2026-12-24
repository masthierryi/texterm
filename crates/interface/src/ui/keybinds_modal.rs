//! A folha de atalhos: um cartão por categoria do `keybinds.toml`, só com os
//! comandos que têm tecla e cujo módulo está acordado.
use super::help_modals::{columns, entry, render_cheatsheet_card};
use crate::{
    i18n::{Strings, tr},
    keybinds::Bindings,
    modules,
};
use egui::Ui;

fn title(group: &str) -> &'static str {
    match group {
        "file" => "Files and tabs",
        "build" => "Compiling and the PDF",
        "view" => "Panels and bars",
        "editor" => "Text",
        "format" => "Formatting and inserting",
        _ => "Windows and tools",
    }
}

pub fn show(ui: &mut Ui, s: &Strings, keys: &Bindings, fast: bool) {
    columns(ui, |cols| {
        let n = cols.len();
        for (i, (group, actions)) in keys.groups(fast).iter().enumerate() {
            render_cheatsheet_card(&mut cols[i % n], tr(title(group)), |ui| {
                if *group == "editor" {
                    entry(ui, s, &s.move_keys, &s.motion_label);
                    entry(ui, s, &s.fold_keys, &s.fold_label);
                }
                for (action, chord) in actions {
                    if action.is_awake(modules::awake()) {
                        entry(ui, s, chord, tr(action.label(s)));
                    }
                }
            });
        }
    });
}
