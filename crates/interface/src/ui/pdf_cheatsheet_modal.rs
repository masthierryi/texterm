//! The shortcut sheet of the PDF reader.
//!
//! The idea: the keys of the reader are only valid with it in focus, so they have a page
//! of their own, opened from inside it. In: the shortcuts in use. Out: the page.
use super::help_modals::{columns, entry, render_cheatsheet_card};
use crate::{
    editor::keymap::Action::*,
    i18n::Strings,
    keybinds::{Bindings, PdfAction::*},
};
use egui::Ui;

pub fn show(ui: &mut Ui, s: &Strings, keys: &Bindings, quick: bool) {
    let window = |ui: &mut Ui| {
        entry(ui, s, &s.window_move_keys, &s.window_move_action);
        entry(ui, s, &s.window_resize_keys, &s.window_resize_action);
        entry(ui, s, &s.hover_top, &s.show_top);
    };
    let modes = |ui: &mut Ui| {
        entry(
            ui,
            s,
            &format!("{}|{}", s.vim_badge, s.standard_mode),
            &s.edit_switch,
        );
        entry(
            ui,
            s,
            &format!("{}|{}", s.compile_mode, s.fast),
            &s.preview_switch,
        );
    };
    let gestures = |ui: &mut Ui| {
        entry(ui, s, &s.pan_drag, &s.pdf_pan);
        entry(ui, s, &s.click_right, &s.quick_actions);
    };
    let functions = |ui: &mut Ui| {
        for (a, label) in [
            (Tree, &s.tree),
            (ToggleMenu, &s.topbar_label),
            (Status(None), &s.status),
            (Ai, &s.ai_assistant),
            (Compile, &s.compile),
            (DraftRun, &s.draft_run),
            (Problems, &s.problems),
            (TogglePdf, &s.toggle_pdf),
            (SnippetRef, &s.short_snippets),
            (KeyRef, &s.short_keys),
            (PdfRef, &s.short_pdf),
        ] {
            if quick && a == Problems {
                continue;
            }
            let chord = keys.chord(a);
            let key = chord
                .split('|')
                .map(str::trim)
                .find(|key| {
                    key.strip_prefix('F')
                        .is_some_and(|n| n.parse::<u8>().is_ok())
                })
                .unwrap_or(chord);
            let shared =
                a == Compile && keys.chord(ToggleRender).split('|').any(|k| k.trim() == key);
            entry(
                ui,
                s,
                key,
                if shared && !quick {
                    &s.build_or_render
                } else {
                    label
                },
            );
            if !quick && a == Compile && !shared {
                entry(ui, s, keys.chord(ToggleRender), &s.toggle_render);
            }
        }
    };
    columns(ui, |cols| {
        let right = cols.len() - 1;
        if quick {
            render_cheatsheet_card(&mut cols[0], &s.borderless_card, window);
            render_cheatsheet_card(&mut cols[right], &s.panel_card, functions);
            render_cheatsheet_card(&mut cols[0], &s.mode_card, |ui| {
                modes(ui);
                entry(ui, s, &s.tab_key, &s.snippet_jump);
            });
            render_cheatsheet_card(&mut cols[right], &s.quick_card, |ui| {
                for a in [Open, Folder, Save] {
                    entry(ui, s, keys.chord(a), a.label(s));
                }
                gestures(ui);
                entry(ui, s, &s.double_click, &s.sync_word);
            });
        } else {
            render_cheatsheet_card(&mut cols[0], &s.window_card, |ui| {
                window(ui);
                modes(ui);
            });
            render_cheatsheet_card(&mut cols[right], &s.function_card, functions);
            render_cheatsheet_card(&mut cols[0], &s.zoom_card, |ui| {
                gestures(ui);
                entry(ui, s, &s.scroll_key, &s.scroll_pages);
                for a in [
                    Previous, Next, Width, Page, Reset, Recolor, Invert, Mode, ZoomIn, ZoomOut,
                    Wheel,
                ] {
                    entry(ui, s, keys.pdf_chords(a), a.label(s));
                }
            });
            render_cheatsheet_card(&mut cols[right], &s.sync_card, |ui| {
                entry(ui, s, &s.select_drag, &s.select_pdf);
                entry(ui, s, &s.copy_keys, &s.copy_pdf_text);
                entry(ui, s, &s.double_click, &s.sync_word);
            });
        }
    });
}
