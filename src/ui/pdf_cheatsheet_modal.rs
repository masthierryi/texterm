use super::{help_modals::card, keybinds_modal::entry};
use crate::{
    i18n::Strings,
    keybinds::{Bindings, PdfAction::*},
};
use egui::Ui;
pub fn show(ui: &mut Ui, s: &Strings, keys: &Bindings) {
    let groups: [(&str, &[_]); 3] = [
        (
            &s.pdf_navigation,
            &[Previous, Next, ScrollUp, ScrollDown, First, Last],
        ),
        (&s.pdf_zoom, &[ZoomIn, ZoomOut, Width, Page, Reset, Wheel]),
        (&s.pdf_display, &[Mode, Recolor, Help]),
    ];
    let n = if ui.available_width() > 610. { 2 } else { 1 };
    ui.columns(n, |cols| {
        for (i, (title, actions)) in groups.iter().enumerate() {
            card(&mut cols[i % n], title, |ui| {
                for &action in *actions {
                    for chord in keys
                        .pdf_chords(action)
                        .split('|')
                        .map(str::trim)
                        .filter(|v| !v.is_empty())
                    {
                        entry(ui, s, chord, action.label(s));
                    }
                }
            });
        }
    });
}
