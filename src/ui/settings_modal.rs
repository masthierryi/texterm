use super::widgets::toggle;
use crate::{config::Config, i18n::Strings, theme};
use egui::{Context, Ui};
fn row(ui: &mut Ui, label: &str, control: impl FnOnce(&mut Ui)) {
    ui.columns(2, |columns| {
        columns[0].label(label);
        let ui = &mut columns[1];
        ui.spacing_mut().slider_width = (ui.available_width() - 55.).max(40.);
        ui.spacing_mut().text_edit_width = ui.available_width();
        control(ui);
    });
}
fn choice(ui: &mut Ui, label: &str, value: &mut String, items: &[(&str, &str)]) {
    row(ui, label, |ui| {
        ui.horizontal(|ui| {
            let text = items
                .iter()
                .find(|(id, _)| *id == value)
                .map_or(value.as_str(), |x| x.1);
            let button_width = ui.available_width();
            let key = ui.make_persistent_id((
                "choice_width",
                label,
                items,
                egui::TextStyle::Button.resolve(ui.style()),
                ui.ctx().pixels_per_point().to_bits(),
            ));
            let label_width = ui
                .data(|data| data.get_temp::<f32>(key))
                .unwrap_or_else(|| {
                    let width =
                        super::widgets::label_width(ui, items.iter().map(|(_, name)| *name), 32.);
                    ui.data_mut(|data| data.insert_temp(key, width));
                    width
                });
            let popup_width = label_width.max(button_width);
            egui::ComboBox::from_id_salt(label)
                .width(button_width)
                .truncate()
                .selected_text(text)
                .show_ui(ui, |ui| {
                    ui.set_width(popup_width);
                    for &(id, name) in items {
                        if super::widgets::row(ui, name, "", Some(Some(value == id))).clicked() {
                            *value = id.into();
                            ui.close();
                        }
                    }
                });
        });
    });
}
fn category(ui: &mut Ui, title: &str) {
    ui.separator();
    ui.strong(title);
}
pub fn show(ctx: &Context, c: &mut Config, s: &Strings, tab: &mut usize) -> Option<bool> {
    let shortcut = ctx.input_mut(|input| input.consume_key(egui::Modifiers::CTRL, egui::Key::S));
    let mut result = None;
    let modal = egui::Modal::new("settings".into()).show(ctx, |ui| {
        ui.set_width((ctx.viewport_rect().width() - 2. * c.padding - 50.).clamp(230., 560.));
        ui.heading(&s.open_settings);
        egui::ScrollArea::horizontal()
            .id_salt("settings_tabs")
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    for (index, label) in [
                        &s.general,
                        &s.editor_tab,
                        &s.interface,
                        &s.latex_menu,
                        &s.toggle_pdf,
                    ]
                    .iter()
                    .enumerate()
                    {
                        ui.selectable_value(tab, index, *label);
                    }
                });
            });
        egui::ScrollArea::vertical()
            .id_salt(("settings_body", *tab))
            .max_height((ctx.viewport_rect().height() - 2. * c.padding - 160.).max(90.))
            .auto_shrink([false, false])
            .show(ui, |ui| match *tab {
                0 => {
                    category(ui, &s.file_menu);
                    toggle(ui, &s.auto_save, &mut c.auto_save);
                    toggle(ui, &s.compile_on_save, &mut c.compile_on_save);
                    toggle(ui, &s.remember, &mut c.remember_project_state);
                    category(ui, &s.discovery);
                    toggle(ui, &s.hints, &mut c.show_hint_popup);
                    row(ui, &s.language, |ui| {
                        ui.text_edit_singleline(&mut c.language);
                    });
                }
                1 => {
                    category(ui, &s.behavior);
                    choice(
                        ui,
                        &s.mode,
                        &mut c.editor_mode,
                        &[("normal", &s.normal_mode), ("vim", &s.vim_normal)],
                    );
                    row(ui, &s.indent, |ui| {
                        ui.add(egui::Slider::new(&mut c.indent_width, 1..=32));
                    });
                    for (label, value) in [
                        (&s.wrap, &mut c.word_wrap),
                        (&s.line_numbers, &mut c.line_numbers),
                        (&s.relative, &mut c.relative_line_numbers),
                        (&s.enable_snippets, &mut c.snippets_enabled),
                    ] {
                        toggle(ui, label, value);
                    }
                    category(ui, &s.typography);
                    row(ui, &s.gutter_width, |ui| {
                        ui.add(egui::Slider::new(&mut c.line_number_min_width, 0.0..=160.0));
                    });

                    row(ui, &s.editor_font, |ui| {
                        ui.text_edit_singleline(&mut c.editor_font_family);
                        ui.add(egui::Slider::new(&mut c.editor_font_size, 8.0..=36.0));
                    });
                }
                2 => {
                    category(ui, &s.appearance);
                    let names = theme::names();
                    choice(
                        ui,
                        &s.theme,
                        &mut c.theme,
                        &names
                            .iter()
                            .map(|v| (v.as_str(), v.as_str()))
                            .collect::<Vec<_>>(),
                    );
                    choice(
                        ui,
                        &s.scrollbar,
                        &mut c.scrollbar_mode,
                        &[
                            ("always", &s.always),
                            ("hover", &s.hover),
                            ("hidden", &s.hidden),
                        ],
                    );
                    row(ui, &s.scroll_width, |ui| {
                        ui.add(egui::Slider::new(&mut c.scrollbar_width, 2.0..=24.0));
                    });
                    row(ui, &s.opacity, |ui| {
                        ui.add(egui::Slider::new(&mut c.window_opacity, 0.35..=1.0));
                    });
                    let p = theme::palette(c);
                    for (label, value, base) in [
                        (&s.background, &mut c.bg_color, p.bg),
                        (&s.foreground, &mut c.fg_color, p.fg),
                        (&s.accent, &mut c.accent_color, p.accent),
                    ] {
                        row(ui, label, |ui| {
                            ui.horizontal(|ui| {
                                let mut rgba = base.to_srgba_unmultiplied();
                                if ui.color_edit_button_srgba_unmultiplied(&mut rgba).changed() {
                                    *value = Some(rgba)
                                }
                                if value.is_some() && ui.small_button(&s.reset).clicked() {
                                    *value = None;
                                }
                            });
                        });
                    }
                    for (label, value, max) in [
                        (&s.padding, &mut c.padding, 48.),
                        (&s.border, &mut c.border_width, 8.),
                    ] {
                        row(ui, label, |ui| {
                            ui.add(egui::Slider::new(value, 0.0..=max));
                        });
                    }

                    category(ui, &s.typography);
                    row(ui, &s.gui_font, |ui| {
                        ui.text_edit_singleline(&mut c.ui_font_family);
                        ui.add(egui::Slider::new(&mut c.ui_font_size, 8.0..=96.0));
                    });
                    category(ui, &s.discovery);
                    choice(
                        ui,
                        &s.controls,
                        &mut c.window_controls_style,
                        &[
                            ("dots_9x9", &s.dots),
                            ("mac", &s.mac),
                            ("symbols", &s.symbols),
                        ],
                    );
                    toggle(ui, &s.always_on_top, &mut c.always_on_top);
                }
                3 => {
                    category(ui, &s.compiler_category);
                    toggle(ui, &s.toggle_preview, &mut c.inline_preview);
                    toggle(ui, &s.render, &mut c.fast_render_enabled);
                    let mut items = vec![("last_used", s.last_used.as_str())];
                    items.extend(c.recipes.iter().map(|r| (r.name.as_str(), r.name.as_str())));
                    choice(ui, &s.default_recipe, &mut c.active_recipe, &items);
                    category(ui, &s.images);
                    row(ui, &s.image_default_dir, |ui| {
                        ui.text_edit_singleline(&mut c.image_default_dir);
                    });
                    choice(
                        ui,
                        &s.image_placement,
                        &mut c.image_placement,
                        &["htbp", "H", "ht", "hb", "h!", "tbp", "p"].map(|v| (v, v)),
                    );
                    row(ui, &s.image_default_width, |ui| {
                        ui.text_edit_singleline(&mut c.image_default_width);
                    });
                    toggle(ui, &s.image_include_caption, &mut c.image_include_caption);
                    toggle(ui, &s.image_include_label, &mut c.image_include_label);
                }
                _ => {
                    category(ui, &s.pdf_display);
                    choice(
                        ui,
                        &s.pdf_layout,
                        &mut c.pdf_view_mode,
                        &[("single", &s.pdf_single), ("continuous", &s.pdf_continuous)],
                    );
                    toggle(ui, &s.pdf_border, &mut c.pdf_show_border);
                    category(ui, &s.pdf_colors);
                    toggle(ui, &s.recolor, &mut c.pdf_recolor_enabled);
                    for (label, color) in [
                        (&s.foreground, &mut c.pdf_fg_color),
                        (&s.background, &mut c.pdf_bg_color),
                    ] {
                        row(ui, label, |ui| {
                            ui.color_edit_button_srgba_unmultiplied(color);
                        });
                    }
                    category(ui, &s.canvas);
                    toggle(ui, &s.pdf_match, &mut c.pdf_canvas_match_bg);
                    if !c.pdf_canvas_match_bg {
                        row(ui, &s.background, |ui| {
                            ui.color_edit_button_srgba_unmultiplied(&mut c.pdf_canvas_color);
                        });
                    }
                }
            });
        ui.horizontal(|ui| {
            if !c.valid_width() {
                ui.label(&s.width_error);
            }
            if ui
                .add_enabled(c.valid_width(), egui::Button::new(&s.save))
                .clicked()
                || (shortcut && c.valid_width())
            {
                result = Some(true)
            }
            if ui.button(&s.cancel).clicked() {
                result = Some(false)
            }
        });
    });
    result.or_else(|| modal.should_close().then_some(false))
}
