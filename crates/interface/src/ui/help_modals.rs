use crate::i18n::{Strings, tr};
use egui::{Frame, RichText, Ui};
const QUERY: &str = "cheatsheet_query";

/// The field that filters every sheet.
pub fn search(ui: &mut Ui) {
    let mut query = ui
        .data(|d| d.get_temp::<String>(QUERY.into()))
        .unwrap_or_default();
    let field = egui::TextEdit::singleline(&mut query)
        .id("cheatsheet_field".into())
        .hint_text(tr("Search shortcuts and snippets"))
        .desired_width(f32::INFINITY);
    let field = ui.add(field);
    if ui.memory(|m| m.focused().is_none()) {
        field.request_focus();
    }
    ui.data_mut(|d| d.insert_temp(QUERY.into(), query));
}

/// What is being searched, without accents and capitals.
pub fn query(ui: &Ui) -> String {
    let query = ui.data(|d| d.get_temp::<String>(QUERY.into()));
    super::finder::plain(query.unwrap_or_default().trim())
}

/// For when the sheets close.
pub fn forget_search(ctx: &egui::Context) {
    ctx.memory_mut(|m| m.surrender_focus("cheatsheet_field".into()));
    ctx.data_mut(|d| d.remove::<String>(QUERY.into()));
}

/// Whether a line of a sheet has every word of the search.
pub fn is_wanted(query: &str, texts: &[&str]) -> bool {
    let line = super::finder::plain(&texts.join(" "));
    query.split_whitespace().all(|word| line.contains(word))
}

pub fn render_cheatsheet_card(ui: &mut Ui, title: &str, body: impl FnOnce(&mut Ui)) {
    if !query(ui).is_empty() {
        // Only the lines found, one after the other.
        return body(ui);
    }
    let accent = ui.visuals().selection.stroke.color;
    Frame::new()
        .fill(ui.visuals().panel_fill)
        .stroke((1., ui.visuals().window_stroke.color))
        .corner_radius(6)
        .inner_margin(12)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(title).strong().color(accent));
            ui.separator();
            body(ui);
        });
    ui.add_space(6.);
}

pub fn key_font(size: f32) -> egui::FontId {
    egui::FontId::new(size, crate::ui::fonts::cheatsheet_family())
}

pub fn render_key_pill(ui: &mut Ui, text: &str) {
    let font = key_font(egui::TextStyle::Monospace.resolve(ui.style()).size);
    let cell = ui.fonts_mut(|fonts| fonts.glyph_width(&font, '0')).max(1.);
    let height = ui.fonts_mut(|fonts| fonts.row_height(&font));
    let count = text.chars().count();
    let columns = (((ui.max_rect().width() - 14.) / cell).floor() as usize).max(1);
    let size = egui::vec2(
        cell * count.min(columns) as f32 + 14.,
        height * count.div_ceil(columns) as f32 + 6.,
    );
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    ui.painter().rect(
        rect,
        ui.visuals().widgets.inactive.corner_radius,
        ui.visuals().window_fill,
        (1., ui.visuals().window_stroke.color),
        egui::StrokeKind::Inside,
    );
    // Separate shaping runs keep literal operators intact in every font.
    for (i, ch) in text.chars().enumerate() {
        let offset = egui::vec2(
            cell * (i % columns) as f32 + 7.,
            height * (i / columns) as f32 + 3.,
        );
        ui.painter().text(
            rect.min + offset,
            egui::Align2::LEFT_TOP,
            ch,
            font.clone(),
            ui.visuals().selection.stroke.color,
        );
    }
}

pub fn entry(ui: &mut Ui, s: &Strings, keys: &str, label: &str) {
    let label = tr(label);
    if keys.trim().is_empty() || !is_wanted(&query(ui), &[keys, label]) {
        return;
    }
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 4.;
        key_chips(ui, s, keys);
        ui.label(label);
    });
}

pub fn key_chips(ui: &mut Ui, s: &Strings, keys: &str) {
    for (i, chord) in keys
        .split('|')
        .map(str::trim)
        .filter(|k| !k.is_empty())
        .enumerate()
    {
        if i > 0 {
            ui.weak(&s.key_alternative);
        }
        for (j, key) in chord.split('+').enumerate() {
            if j > 0 {
                ui.weak(&s.key_plus);
            }
            render_key_pill(ui, key.trim());
        }
    }
}

pub fn columns(ui: &mut Ui, body: impl FnOnce(&mut [Ui])) {
    ui.columns(if ui.available_width() >= 610. { 2 } else { 1 }, body);
}

pub fn guide(ui: &mut Ui, s: &Strings) {
    render_cheatsheet_card(ui, &s.setup_dist, |ui| {
        ui.label(&s.dist_body);
    });
    render_cheatsheet_card(ui, &s.setup_steps, |ui| {
        ui.label(&s.step_body);
        for cmd in [&s.cmd_lua, &s.cmd_biber, &s.cmd_tectonic] {
            ui.code(cmd);
        }
    });
    render_cheatsheet_card(ui, &s.setup_pdf, |ui| {
        ui.label(&s.pdf_body);
    });
}
pub fn modal(id: egui::Id) -> egui::Modal {
    egui::Modal::new(id).area(egui::Modal::default_area(id).fade_in(false))
}

pub fn load_logo(ctx: &egui::Context) -> egui::TextureHandle {
    let image = image::load_from_memory(include_bytes!("../../../../assets/logo/logo-small.jpeg"))
        .expect("Invalid embedded logo")
        .into_rgba8();
    let size = [image.width() as usize, image.height() as usize];
    ctx.load_texture(
        "about_logo",
        egui::ColorImage::from_rgba_unmultiplied(size, &image),
        egui::TextureOptions::LINEAR,
    )
}

pub fn about(ui: &mut Ui, s: &Strings, logo: &egui::TextureHandle, c: &crate::config::Config) {
    ui.vertical_centered(|ui| {
        ui.add(
            egui::Image::new(logo)
                .max_size(egui::vec2(128., 128.))
                .corner_radius(super::styles::active(c).button_radius(c)),
        );
        ui.heading(format!("{} {}", s.app_title, env!("CARGO_PKG_VERSION")));
        ui.add_space(8.);
        ui.label(&s.about_body);
        ui.add_space(8.);
        ui.hyperlink_to(s.source_code.replace("{url}", &s.repository), &s.repository);
    });
}
