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
    let frame = egui::Frame::new()
        .fill(ctx.global_style().visuals.window_fill)
        .inner_margin(14)
        .corner_radius(6);
    let modal = egui::Modal::new("image_conflict".into())
        .frame(frame)
        .show(ctx, |ui| {
            ui.set_width((ctx.viewport_rect().width() - 50.).clamp(230., 405.));
            ui.heading(heading);
            ui.monospace(&c.relative);
            ui.add_space(4.);
            ui.label(&s.rename_image);
            let enter = !c.focus && ui.input(|i| i.key_pressed(Key::Enter));
            let mut field = egui::TextEdit::singleline(&mut c.filename)
                .desired_width(ui.available_width())
                .show(ui);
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
            ui.horizontal_wrapped(|ui| {
                if super::widgets::tool_text(ui, config, &s.new_image_name).clicked() || enter {
                    return Some(Decision::Rename(c.filename.clone()));
                }
                if super::widgets::tool_text(ui, config, &s.overwrite).clicked() {
                    return Some(Decision::Overwrite);
                }
                if super::widgets::tool_text(ui, config, &s.cancel_image).clicked() {
                    return Some(Decision::Cancel);
                }
                None
            })
            .inner
        });
    if modal.should_close() || ctx.input(|i| i.key_pressed(Key::Escape)) {
        Some(Decision::Cancel)
    } else {
        modal.inner
    }
}
