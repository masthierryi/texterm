//! Draws the Tab hint beside an available snippet.
//!
//! The small outlined label stays above the caret, away from completion lists
//! and spelling underlines. In: the caret and palette. Out: a painted hint.
use crate::theme::Palette;

pub(super) fn paint(ui: &egui::Ui, caret: egui::Rect, palette: Palette, tab: &str) {
    let font = egui::FontId::monospace(11.);
    let galley = ui
        .painter()
        .layout_no_wrap(tab.to_owned(), font, palette.accent);
    let size = galley.size() + egui::vec2(8., 4.);
    let clip = ui.clip_rect();
    let x = (caret.right() + 4.).clamp(clip.left(), (clip.right() - size.x).max(clip.left()));
    let above = caret.top() - size.y - 2.;
    let y = if above >= clip.top() {
        above
    } else {
        caret.bottom() + 2.
    };
    let rect = egui::Rect::from_min_size(egui::pos2(x, y), size);
    ui.painter().rect(
        rect,
        3.,
        palette.surface,
        (1., palette.accent),
        egui::StrokeKind::Inside,
    );
    ui.painter()
        .galley(rect.min + egui::vec2(4., 2.), galley, palette.accent);
}

#[test]
fn hint_draws_in_every_style() {
    for style in [
        "modern_gui",
        "tui",
        "blocks",
        "code",
        "orchard",
        "studio",
        "doll",
    ] {
        let config = crate::config::Config {
            ui_style: style.into(),
            ..Default::default()
        };
        let ctx = egui::Context::default();
        crate::ui::styles::apply(&ctx, &config, egui::FontFamily::Monospace);
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            paint(
                ui,
                egui::Rect::from_min_size(egui::pos2(50., 50.), egui::vec2(1., 16.)),
                crate::theme::palette(&config),
                "Tab",
            );
        });
        output.textures_delta.clear();
        assert!(!output.shapes.is_empty(), "{style}");
    }
}
