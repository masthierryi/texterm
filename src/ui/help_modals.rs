use crate::i18n::Strings;
use egui::{Frame, RichText, Ui};
pub fn card(ui: &mut Ui, title: &str, body: impl FnOnce(&mut Ui)) {
    Frame::new()
        .fill(ui.visuals().faint_bg_color)
        .corner_radius(7)
        .inner_margin(10)
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.strong(title);
            ui.separator();
            body(ui);
        });
    ui.add_space(6.);
}
pub fn pill(ui: &mut Ui, text: &str) {
    Frame::new()
        .fill(ui.visuals().widgets.inactive.bg_fill)
        .stroke(ui.visuals().widgets.inactive.bg_stroke)
        .corner_radius(5)
        .inner_margin(egui::Margin::symmetric(6, 2))
        .show(ui, |ui| {
            ui.label(RichText::new(text).strong());
        });
}
pub fn guide(ui: &mut Ui, s: &Strings) {
    card(ui, &s.setup_dist, |ui| {
        ui.label(&s.dist_body);
    });
    card(ui, &s.setup_steps, |ui| {
        ui.label(&s.step_body);
        for cmd in [&s.cmd_lua, &s.cmd_biber, &s.cmd_tectonic] {
            ui.code(cmd);
        }
    });
    card(ui, &s.setup_pdf, |ui| {
        ui.label(&s.pdf_body);
    });
}
pub fn about(ui: &mut Ui, s: &Strings) {
    ui.vertical_centered(|ui| {
        ui.add_space(14.);
        ui.heading(format!(
            "{}  {}",
            env!("CARGO_PKG_NAME"),
            env!("CARGO_PKG_VERSION")
        ));
        ui.add_space(8.);
        pill(ui, &s.badges);
        ui.add_space(12.);
        ui.strong(&s.credit);
        ui.hyperlink(&s.repository);
        ui.add_space(16.);
    });
}
