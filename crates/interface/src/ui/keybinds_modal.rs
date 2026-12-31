//! The shortcut sheet.
//!
//! The idea: a card for each category of `keybinds.toml`, only with the commands that
//! have a key and whose module is awake. In: the shortcuts in use. Out: the page.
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
        "build" => "Compilation and PDF",
        "view" => "Panels and bars",
        "editor" => "Text",
        "format" => "Formatting and insertion",
        _ => "Tools and windows",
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
