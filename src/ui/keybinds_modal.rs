use super::help_modals::{card, pill};
use crate::{editor::keymap::Action::*, i18n::Strings, keybinds::Bindings};
use egui::Ui;
pub(super) fn entry(ui: &mut Ui, s: &Strings, keys: &str, label: &str) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 4.;
        for (i, key) in keys.split('+').enumerate() {
            if i != 0 {
                ui.weak(&s.key_plus);
            }
            pill(ui, key);
        }
        ui.label(label);
    });
}
pub fn show(ui: &mut Ui, s: &Strings, keys: &Bindings, fast: bool) {
    let groups: [(&str, &[_]); 4] = [
        (
            &s.edit_group,
            &[
                Bold,
                Italic,
                TextColor,
                Comment,
                SmartIndent,
                PasteImage,
                Undo,
                Redo,
                MoveUp,
                MoveDown,
            ],
        ),
        (&s.vim_group, &[ToggleFold, FoldAll, UnfoldAll]),
        (
            &s.nav_group,
            &[
                Open,
                Folder,
                Save,
                SaveAs,
                CloseBuffer,
                Quick,
                Find,
                Tree,
                Problems,
                ToggleMenu,
                Settings,
                SnippetRef,
                KeyRef,
                PdfRef,
            ],
        ),
        (
            &s.build_group,
            &[Compile, DraftRun, TogglePdf, TogglePreview, ToggleRender],
        ),
    ];
    let n = if ui.available_width() > 610. { 2 } else { 1 };
    ui.columns(n, |cols| {
        for (i, (title, actions)) in groups.iter().enumerate() {
            card(&mut cols[i % n], title, |ui| {
                if i == 1 {
                    entry(ui, s, &s.move_keys, &s.motion_label);
                    entry(ui, s, &s.fold_keys, &s.fold_label);
                }
                for &a in *actions {
                    let chord = keys.active_chord(a, fast);
                    for chord in chord.split('|').map(str::trim).filter(|c| !c.is_empty()) {
                        entry(ui, s, chord, a.label(s));
                    }
                }
            });
        }
    });
}
