use super::help_modals::{columns, entry, render_cheatsheet_card};
use crate::{editor::keymap::Action::*, i18n::Strings, keybinds::Bindings};
use egui::Ui;
pub fn show(ui: &mut Ui, s: &Strings, keys: &Bindings, fast: bool, git_enabled: bool) {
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
                DuplicateLine,
                DeleteLine,
                GoToLine,
                InlineTrigger,
                InlineAccept,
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
                CycleBuffer(false),
                CycleBuffer(true),
                Quit,
                Find,
                Tree,
                Problems,
                Ai,
                Git,
                ToggleMenu,
                Status(None),
                Wrap,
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
    columns(ui, |cols| {
        let n = cols.len();
        for (i, (title, actions)) in groups.iter().enumerate() {
            render_cheatsheet_card(&mut cols[i % n], title, |ui| {
                if i == 1 {
                    entry(ui, s, &s.move_keys, &s.motion_label);
                    entry(ui, s, &s.fold_keys, &s.fold_label);
                }
                for &a in *actions {
                    if a == Git && !git_enabled {
                        continue;
                    }
                    let chord = keys.active_chord(a, fast);
                    entry(ui, s, &chord, a.label(s));
                }
            });
        }
    });
}
