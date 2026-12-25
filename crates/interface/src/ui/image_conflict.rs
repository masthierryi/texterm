//! The question for when there is already an image with the same name.
//!
//! The idea: to show both, the one that is there and the one that arrives, with the size
//! of each, instead of only the name. In: `Conflict`. Out: replace, keep with another
//! name or give up.
use crate::i18n::tr;
use crate::{
    editor::clipboard_image::{Conflict, Decision},
    i18n::Strings,
};
use egui::{
    Context, Key,
    text::{CCursor, CCursorRange},
};
pub fn show(
    ctx: &Context,
    c: &mut Conflict,
    s: &Strings,
    heading: &str,
    config: &crate::config::Config,
) -> Option<Decision> {
    use super::dialogs::*;
    let modal = modal_shell(ctx, config, "image_conflict", heading, |ui| {
        modal_callout(ui, config, true, |ui| {
            ui.label(tr("Existing item"));
            ui.monospace(&c.relative);
        });
        ui.label(s.rename_image.trim_end_matches(" (Enter)"));
        let mut field = super::widgets::field(ui, &mut c.filename)
            .id_salt("conflict_filename")
            .desired_width(ui.available_width())
            .show(ui);
        let enter =
            !c.focus && field.response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        if std::mem::take(&mut c.focus) {
            field.response.request_focus();
            let end = std::path::Path::new(&c.filename)
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .chars()
                .count();
            field
                .state
                .cursor
                .set_char_range(Some(CCursorRange::two(CCursor::new(0), CCursor::new(end))));
            field.state.store(ctx, field.response.id);
        }
        let action = Footer {
            danger: &s.overwrite,
            cancel: &s.cancel_image,
            primary: &s.new_image_name,
            enter: true,
            esc: true,
            ..Default::default()
        }
        .modal_footer(ui, config);
        if enter || action == Some(Choice::Primary) {
            Some(Decision::Rename(c.filename.clone()))
        } else {
            action.map(|a| {
                if a == Choice::Danger {
                    Decision::Overwrite
                } else {
                    Decision::Cancel
                }
            })
        }
    });
    if modal.should_close() || ctx.input(|i| i.key_pressed(Key::Escape)) {
        Some(Decision::Cancel)
    } else {
        modal.inner
    }
}
