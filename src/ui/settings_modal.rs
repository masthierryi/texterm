use super::widgets::toggle;
use crate::{config::Config, i18n::Strings, theme};
use egui::{Context, Ui};
fn row(ui: &mut Ui, label: &str, control: impl FnOnce(&mut Ui)) {
    let control_w = (ui.available_width() * 0.48).min(260.);
    let label_w = ui.available_width() - control_w - ui.spacing().item_spacing.x;
    ui.horizontal_top(|ui| {
        ui.allocate_ui_with_layout(
            egui::vec2(label_w, ui.spacing().interact_size.y),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.set_width(label_w);
                ui.add(egui::Label::new(label).wrap());
            },
        );
        ui.allocate_ui_with_layout(
            egui::vec2(control_w, ui.spacing().interact_size.y),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.set_width(control_w);
                ui.spacing_mut().text_edit_width = control_w;
                control(ui);
            },
        );
    });
}

fn slider<T: egui::emath::Numeric>(
    ui: &mut Ui,
    value: &mut T,
    range: std::ops::RangeInclusive<T>,
) -> egui::Rect {
    let control_w = ui.available_width();
    let numeric_w = (ui.text_style_height(&egui::TextStyle::Button) * 3.).min(control_w * 0.55);
    let height = ui.spacing().interact_size.y;
    ui.horizontal(|ui| {
        ui.spacing_mut().slider_width = control_w - numeric_w - ui.spacing().item_spacing.x;
        let track = ui.add(egui::Slider::new(value, range.clone()).show_value(false));
        let number = ui.add_sized(
            [numeric_w, height],
            egui::DragValue::new(value).range(range).max_decimals(2),
        );
        track.rect.union(number.rect)
    })
    .inner
}

fn choice(ui: &mut Ui, label: &str, value: &mut String, items: &[(&str, &str)]) {
    row(ui, label, |ui| {
        let text = items
            .iter()
            .find(|(id, _)| *id == value)
            .map_or(value.as_str(), |x| x.1);
        let width = ui.available_width();
        let button = super::widgets::dropdown_button(ui, text, width);
        let width = width.max(super::widgets::label_width(
            ui,
            items.iter().map(|(_, name)| *name),
            56.,
        ));
        egui::Popup::menu(&button).width(width).show(|ui| {
            let inner = (width - ui.spacing().menu_margin.sum().x - 2.).max(40.);
            ui.set_width(inner);
            egui::ScrollArea::vertical()
                .max_height(240.)
                .show(ui, |ui| {
                    ui.set_width((inner - 12.).max(32.));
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
fn theme_color(
    ui: &mut Ui,
    s: &Strings,
    label: &str,
    value: &mut Option<[u8; 4]>,
    base: egui::Color32,
) {
    row(ui, label, |ui| {
        ui.horizontal(|ui| {
            let mut follow = value.is_none();
            let mut rgba = value.unwrap_or_else(|| base.to_srgba_unmultiplied());
            if ui.color_edit_button_srgba_unmultiplied(&mut rgba).changed() {
                *value = Some(rgba);
                follow = false;
            }
            if ui.checkbox(&mut follow, &s.follow_theme).changed() {
                *value = (!follow).then_some(rgba);
            }
        });
    });
}
fn subsection(ui: &mut Ui, title: &str) {
    ui.add_space(12.);
    let accent = ui.visuals().selection.stroke.color;
    let width = ui.available_width();
    let response = egui::Frame::new()
        .fill(accent.gamma_multiply(0.09))
        .inner_margin(egui::Margin::symmetric(10, 5))
        .show(ui, |ui| {
            ui.set_width(width - 20.);
            ui.label(egui::RichText::new(title).strong().color(accent));
        })
        .response;
    let rect = response.rect;
    ui.painter()
        .line_segment([rect.left_top(), rect.left_bottom()], (3., accent));
    ui.add_space(5.);
}

fn category(ui: &mut Ui, title: &str) {
    ui.add_space(9.);
    let color = ui.visuals().selection.stroke.color;
    ui.label(egui::RichText::new(title).strong().size(16.).color(color));
    ui.separator();
    ui.add_space(3.);
}
fn integrations(
    ui: &mut Ui,
    c: &mut Config,
    s: &Strings,
    models: &mut super::widgets::Models,
    loaded: bool,
) {
    use super::widgets;
    use crate::integrations::ai::PROVIDERS;
    toggle(ui, &s.git_enabled, &mut c.git_enabled);
    category(ui, &s.ai_assistant);
    toggle(ui, &s.ai_enabled, &mut c.ai_enabled);
    if !c.ai_enabled {
        return;
    }
    toggle(ui, &s.ai_inline, &mut c.ai_inline_copilot);
    toggle(ui, &s.ai_context, &mut c.ai_include_active_context);
    if !c.ai_include_active_context && c.ai_inline_copilot {
        ui.weak(&s.ai_privacy);
    }
    ui.add_space(8.);
    ui.horizontal_wrapped(|ui| {
        for (label, (url, model, _)) in [&s.ai_openai, &s.ai_gemini, &s.ai_router, &s.ai_local]
            .into_iter()
            .zip(PROVIDERS)
        {
            if widgets::tool_text(ui, c, label).clicked() {
                if c.ai_base_url.trim_end_matches('/') != url {
                    c.ai_api_key.clear();
                }
                c.ai_base_url = url.into();
                c.ai_model = model.into();
                if loaded {
                    models.refresh(ui.ctx(), c);
                }
            }
        }
    });
    row(ui, &s.ai_url, |ui| {
        ui.text_edit_singleline(&mut c.ai_base_url);
    });
    ui.label(&s.ai_model);
    if !loaded {
        ui.text_edit_singleline(&mut c.ai_model);
    } else {
        ui.horizontal(|ui| {
            let dashboard = PROVIDERS
                .iter()
                .position(|p| p.0 == c.ai_base_url.trim().trim_end_matches('/'))
                .and_then(|i| {
                    [
                        "https://platform.openai.com/usage",
                        "https://aistudio.google.com/rate-limit",
                        "https://openrouter.ai/activity",
                    ]
                    .get(i)
                    .copied()
                });
            let reserve = if dashboard.is_some() {
                widgets::label_width(ui, [s.ai_quota.as_str()].into_iter(), 16.)
                    + ui.spacing().item_spacing.x
            } else {
                0.
            };
            let mut model = std::mem::take(&mut c.ai_model);
            models.selector(ui, c, s, &mut model, ui.available_width() - reserve);
            c.ai_model = model;
            if let Some(url) = dashboard
                && widgets::tool_text(ui, c, &s.ai_quota).clicked()
            {
                ui.ctx().open_url(egui::OpenUrl::new_tab(url));
            }
        });
    }
    row(ui, &s.ai_api_key, |ui| {
        ui.horizontal(|ui| {
            let id = "show_api_key".into();
            let visible = ui.data(|d| d.get_temp::<bool>(id).unwrap_or(false));
            ui.add(
                egui::TextEdit::singleline(&mut c.ai_api_key)
                    .password(!visible)
                    .desired_width((ui.available_width() - 36.).max(40.)),
            );
            let (rect, button) = widgets::tool(ui, c, 25.);
            let stroke = (1., theme::palette(c).accent);
            let center = rect.center();
            ui.painter().add(egui::epaint::EllipseShape::stroke(
                center,
                egui::vec2(7., 4.),
                stroke,
            ));
            ui.painter().circle_filled(center, 2., stroke.1);
            if visible {
                let delta = egui::vec2(7., -6.);
                ui.painter()
                    .line_segment([center - delta, center + delta], stroke);
            }
            if button
                .on_hover_text(if visible { &s.ai_mask } else { &s.ai_reveal })
                .clicked()
            {
                ui.data_mut(|d| d.insert_temp(id, !visible));
            }
        });
    });
    ui.weak(&s.ai_env);
}

pub enum SettingsAction {
    Save,
    Restart,
    Cancel,
    ClearProject,
}

pub fn show(
    ctx: &Context,
    c: &mut Config,
    s: &Strings,
    tab: &mut usize,
    loaded: crate::config::Modules,
    models: &mut super::widgets::Models,
) -> Option<SettingsAction> {
    let shortcut = ctx.input_mut(|input| input.consume_key(egui::Modifiers::CTRL, egui::Key::S));
    let mut result = None;
    let available_rect = ctx.content_rect();
    let frame = egui::Frame::popup(&ctx.global_style());
    let height = (available_rect.height() - 32. - frame.total_margin().sum().y).max(0.);
    let modal = egui::Modal::new("settings".into()).show(ctx, |ui| {
        ui.set_max_height(height);
        ui.set_width((ctx.viewport_rect().width() - 2. * c.padding - 50.).clamp(230., 560.));
        ui.add_space(4.);
        egui::ScrollArea::horizontal()
            .id_salt("settings_tabs")
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let palette = theme::palette(c);
                    for (index, label) in [
                        &s.general,
                        &s.editor_tab,
                        &s.interface,
                        &s.latex_menu,
                        &s.pdf_viewer_tab,
                        &s.integrations,
                    ]
                    .iter()
                    .enumerate()
                    {
                        if super::widgets::tab(ui, palette, label, *tab == index).clicked() {
                            *tab = index;
                        }
                    }
                });
            });
        ui.separator();
        if c.modules() != loaded {
            let p = theme::palette(c);
            egui::Frame::new()
                .fill(p.bg)
                .stroke((1., p.border))
                .inner_margin(5.)
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(&s.restart_required);
                        ui.add_enabled_ui(c.valid_width(), |ui| {
                            if super::widgets::tool_text(ui, c, &s.restart_now).clicked() {
                                result = Some(SettingsAction::Restart);
                            }
                            if super::widgets::tool_text(ui, c, &s.later).clicked() {
                                result = Some(SettingsAction::Save);
                            }
                        });
                    });
                });
        }
        let footer = ui
            .spacing()
            .interact_size
            .y
            .max(c.ui_font_size * 1.4)
            .ceil()
            + ui.spacing().item_spacing.y;
        super::widgets::hover_scrollbar(ui, c.scrollbar_width);
        egui::ScrollArea::vertical()
            .id_salt(("settings_body", *tab))
            .min_scrolled_height(0.)
            .max_height((ui.available_height() - footer).max(0.))
            .auto_shrink([false, false])
            .show(ui, |ui| match *tab {
                0 => {
                    category(ui, &s.file_menu);
                    toggle(ui, &s.auto_save, &mut c.auto_save);
                    toggle(ui, &s.compile_on_save, &mut c.compile_on_save);
                    toggle(ui, &s.remember, &mut c.remember_project_state);
                    category(ui, &s.discovery);
                    toggle(ui, &s.hints, &mut c.show_hints_on_startup);
                    row(ui, &s.language, |ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut c.language)
                                .desired_width(ui.available_width()),
                        );
                    });
                }
                1 => {
                    category(ui, &s.behavior);
                    choice(
                        ui,
                        &s.mode,
                        &mut c.editor_mode,
                        &[("standard", &s.standard_editor), ("vim", &s.vim_editor)],
                    );
                    row(ui, &s.indent, |ui| {
                        slider(ui, &mut c.indent_width, 1..=32);
                    });
                    for (label, value) in [
                        (&s.wrap, &mut c.word_wrap),
                        (&s.line_numbers, &mut c.line_numbers),
                        (&s.relative, &mut c.relative_line_numbers),
                        (&s.enable_snippets, &mut c.snippets_enabled),
                    ] {
                        toggle(ui, label, value);
                    }
                    toggle(ui, &s.show_column_guide, &mut c.show_column_guide);
                    row(ui, &s.column_guide_position, |ui| {
                        slider(ui, &mut c.column_guide_position, 1..=1000);
                    });
                    row(ui, &s.column_guide_width, |ui| {
                        slider(ui, &mut c.column_guide_width, 0.5..=8.0);
                    });
                    category(ui, &s.caret_settings);
                    toggle(ui, &s.cursor_blink, &mut c.cursor_blink);
                    let cursor = theme::palette(c).cursor;
                    theme_color(ui, s, &s.cursor_color, &mut c.cursor_color, cursor);
                    category(ui, &s.folding_options);
                    for (label, value) in [
                        (&s.fold_part, &mut c.fold_part),
                        (&s.fold_chapter, &mut c.fold_chapter),
                        (&s.fold_section, &mut c.fold_section),
                        (&s.fold_subsection, &mut c.fold_subsection),
                        (&s.fold_subsubsection, &mut c.fold_subsubsection),
                        (&s.fold_subsubsubsection, &mut c.fold_subsubsubsection),
                        (&s.fold_subsubsubsubsection, &mut c.fold_subsubsubsubsection),
                        (&s.fold_comments, &mut c.fold_comments),
                        (&s.fold_listings, &mut c.fold_listings),
                        (&s.fold_tikz, &mut c.fold_tikz),
                        (&s.fold_math, &mut c.fold_math),
                        (&s.fold_figures, &mut c.fold_figures),
                    ] {
                        toggle(ui, label, value);
                    }

                    category(ui, &s.typography);

                    row(ui, &s.gutter_width, |ui| {
                        slider(ui, &mut c.line_number_min_width, 0.0..=160.0);
                    });

                    row(ui, &s.editor_font, |ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut c.editor_font_family)
                                .desired_width(ui.available_width()),
                        );
                        slider(ui, &mut c.editor_font_size, 8.0..=36.0);
                    });
                }
                2 => {
                    category(ui, &s.appearance);
                    toggle(ui, &s.editor_tabs, &mut c.enable_editor_tabs);
                    toggle(ui, &s.viewer_tabs, &mut c.enable_viewer_tabs);
                    row(ui, &s.tab_sizing, |ui| {
                        use crate::config::TabSizing;
                        ui.horizontal_wrapped(|ui| {
                            for (mode, label) in [
                                (TabSizing::FitText, &s.fit_text),
                                (TabSizing::EqualWidth, &s.equal_width),
                            ] {
                                if super::widgets::choice_button(ui, c, label, c.tab_sizing == mode)
                                    .clicked()
                                {
                                    c.tab_sizing = mode;
                                }
                            }
                        });
                    });
                    choice(
                        ui,
                        &s.tool_style,
                        &mut c.toolbar_style,
                        &[
                            ("filled", &s.tool_filled),
                            ("contour", &s.tool_contour),
                            ("ascii", &s.tool_ascii),
                        ],
                    );
                    row(ui, &s.rounding, |ui| {
                        slider(ui, &mut c.corner_radius, 0..=12);
                    });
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
                        slider(ui, &mut c.scrollbar_width, 2.0..=24.0);
                    });
                    row(ui, &s.opacity, |ui| {
                        slider(ui, &mut c.window_opacity, 0.35..=1.0);
                    });
                    let p = theme::palette(c);
                    for (label, value, base) in [
                        (&s.background, &mut c.bg_color, p.bg),
                        (&s.foreground, &mut c.fg_color, p.fg),
                        (&s.accent, &mut c.accent_color, p.accent),
                        (
                            &s.vim_showcmd,
                            &mut c.vim_showcmd_color,
                            p.fg.gamma_multiply(0.55),
                        ),
                    ] {
                        theme_color(ui, s, label, value, base);
                    }
                    for (label, value, max) in [
                        (&s.padding, &mut c.padding, 48.),
                        (&s.border, &mut c.border_width, 8.),
                    ] {
                        row(ui, label, |ui| {
                            slider(ui, value, 0.0..=max);
                        });
                    }

                    category(ui, &s.typography);
                    row(ui, &s.gui_font, |ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut c.ui_font_family)
                                .desired_width(ui.available_width()),
                        );
                        slider(ui, &mut c.ui_font_size, 8.0..=96.0);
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
                    toggle(ui, &s.fast_mode_enabled, &mut c.fast_mode_enabled);
                    category(ui, &s.latex_mode);
                    ui.horizontal(|ui| {
                        for (mode, label) in [(false, &s.compiler_mode), (true, &s.toggle_preview)]
                        {
                            if super::widgets::choice_button(ui, c, label, c.inline_preview == mode)
                                .clicked()
                            {
                                c.inline_preview = mode;
                            }
                        }
                    });
                    category(ui, &s.compiler_mode);
                    choice(
                        ui,
                        &s.tex_distribution,
                        &mut c.tex_distribution,
                        &[
                            ("Auto", &s.tex_auto),
                            ("MiKTeX", &s.tex_miktex),
                            ("TeX Live", &s.tex_live),
                            ("Custom", &s.tex_custom),
                        ],
                    );
                    if c.tex_distribution == "Custom" {
                        row(ui, &s.tex_bin, |ui| {
                            ui.text_edit_singleline(&mut c.tex_custom_bin_dir);
                        });
                    }
                    let mut items = vec![("last_used", s.last_used.as_str())];
                    items.extend(c.recipes.iter().map(|r| (r.name.as_str(), r.name.as_str())));
                    choice(ui, &s.default_recipe, &mut c.active_recipe, &items);
                    toggle(ui, &s.compile_on_save, &mut c.compile_on_save);
                    category(ui, &s.draft_options);
                    toggle(ui, &s.draft_show_images, &mut c.draft_show_images);
                    toggle(ui, &s.draft_show_tikz, &mut c.draft_show_tikz);
                    toggle(ui, &s.draft_show_tables, &mut c.draft_show_tables);
                    toggle(ui, &s.draft_show_listings, &mut c.draft_show_listings);
                    toggle(
                        ui,
                        &s.draft_resolve_references,
                        &mut c.draft_resolve_references,
                    );
                    ui.add_space(9.);
                    let expanded = ui
                        .horizontal_wrapped(|ui| {
                            let color = ui.visuals().selection.stroke.color;
                            ui.label(
                                egui::RichText::new(&s.cache_options)
                                    .strong()
                                    .size(16.)
                                    .color(color),
                            );
                            super::widgets::info_badge(ui, c, &s.cache_badge, &s.cache_info)
                        })
                        .inner;
                    if expanded {
                        ui.add(egui::Label::new(&s.cache_info).wrap());
                    }
                    ui.separator();
                    toggle(ui, &s.auto_prune_build_cache, &mut c.auto_prune_build_cache);
                    ui.horizontal_wrapped(|ui| {
                        use crate::compiler::runner;
                        if super::widgets::tool_text(ui, c, &s.clean_build).clicked() {
                            result = Some(SettingsAction::ClearProject);
                        }
                        let clear = super::widgets::tool_text(ui, c, &s.clear_caches).clicked();
                        let id = egui::Id::new("settings_cache_usage");
                        let cached = ctx.data(|data| data.get_temp::<String>(id));
                        let label = if !clear && let Some(label) = cached {
                            label
                        } else {
                            let result = if clear {
                                runner::clear_build_caches().and_then(|_| runner::cache_usage())
                            } else {
                                runner::cache_usage()
                            };
                            let label = match result {
                                Ok(bytes) => format!(
                                    "{}: {:.1} {}",
                                    s.cache_usage,
                                    bytes as f64 / 1048576.,
                                    s.cache_unit
                                ),
                                Err(error) => format!("{}: {}", s.cache_error, error),
                            };
                            ctx.data_mut(|data| data.insert_temp(id, label.clone()));
                            label
                        };
                        ui.label(label);
                    });
                    toggle(ui, &s.precompile_preamble, &mut c.precompile_preamble);
                    toggle(ui, &s.tikz_externalize, &mut c.tikz_externalize);
                    subsection(ui, &s.images);
                    row(ui, &s.image_default_dir, |ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut c.image_default_dir)
                                .desired_width(ui.available_width()),
                        );
                    });
                    choice(
                        ui,
                        &s.image_placement,
                        &mut c.image_placement,
                        &["htbp", "H", "ht", "hb", "h!", "tbp", "p"].map(|v| (v, v)),
                    );
                    row(ui, &s.image_default_width, |ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut c.image_default_width)
                                .desired_width(ui.available_width()),
                        );
                    });
                    toggle(ui, &s.image_include_caption, &mut c.image_include_caption);
                    toggle(ui, &s.image_include_label, &mut c.image_include_label);
                    category(ui, &s.toggle_preview);
                    toggle(ui, &s.render, &mut c.fast_render_enabled);
                    subsection(ui, &s.alignment_settings);
                    for (label, value) in [
                        (&s.equation_alignment, &mut c.equation_alignment),
                        (&s.title_alignment, &mut c.title_alignment),
                        (&s.author_alignment, &mut c.author_alignment),
                        (&s.date_alignment, &mut c.date_alignment),
                        (&s.caption_alignment, &mut c.caption_alignment),
                    ] {
                        choice(
                            ui,
                            label,
                            value,
                            &[("left", &s.alignment_left), ("center", &s.alignment_center)],
                        );
                    }
                    row(ui, &s.fast_comment_opacity, |ui| {
                        slider(ui, &mut c.fast_comment_opacity, 0.15..=1.0);
                    });
                }
                5 => integrations(ui, c, s, models, loaded.ai),
                _ => {
                    toggle(ui, &s.pdf_viewer_enabled, &mut c.pdf_viewer_enabled);
                    category(ui, &s.pdf_display);
                    choice(
                        ui,
                        &s.pdf_layout,
                        &mut c.pdf_view_mode,
                        &[("single", &s.pdf_single), ("continuous", &s.pdf_continuous)],
                    );
                    toggle(ui, &s.pdf_border, &mut c.pdf_show_border);
                    toggle(ui, &s.match_opacity, &mut c.pdf_match_interface_opacity);
                    if !c.pdf_match_interface_opacity {
                        row(ui, &s.pdf_opacity, |ui| {
                            slider(ui, &mut c.pdf_opacity, 0.0..=1.);
                        });
                    }
                    choice(
                        ui,
                        &s.pdf_strip,
                        &mut c.pdf_status_mode,
                        &[
                            ("theme", &s.match_theme),
                            ("canvas", &s.match_canvas),
                            ("page", &s.pdf_match),
                        ],
                    );
                    category(ui, &s.pdf_colors);
                    toggle(ui, &s.recolor, &mut c.pdf_recolor_enabled);
                    toggle(ui, &s.invert_colors, &mut c.pdf_invert_colors);
                    for (label, color, follow) in [
                        (
                            &s.foreground,
                            &mut c.pdf_fg_color,
                            &mut c.pdf_fg_match_theme,
                        ),
                        (
                            &s.background,
                            &mut c.pdf_bg_color,
                            &mut c.pdf_bg_match_theme,
                        ),
                    ] {
                        row(ui, label, |ui| {
                            ui.horizontal(|ui| {
                                ui.add_enabled_ui(!*follow, |ui| {
                                    ui.color_edit_button_srgba_unmultiplied(color);
                                });
                                ui.checkbox(follow, &s.match_theme);
                            });
                        });
                    }
                    row(ui, &s.pdf_selection_color, |ui| {
                        ui.color_edit_button_srgba_unmultiplied(&mut c.pdf_selection_color);
                    });
                    category(ui, &s.canvas);
                    toggle(ui, &s.match_theme, &mut c.pdf_canvas_match_theme);
                    if !c.pdf_canvas_match_theme {
                        toggle(ui, &s.pdf_match, &mut c.pdf_canvas_match_bg);
                    }
                    if !c.pdf_canvas_match_theme && !c.pdf_canvas_match_bg {
                        row(ui, &s.background, |ui| {
                            ui.color_edit_button_srgba_unmultiplied(&mut c.pdf_canvas_color);
                        });
                    }
                }
            });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if !c.valid_width() {
                ui.label(&s.width_error);
            }
            if ui
                .add_enabled_ui(c.valid_width(), |ui| {
                    super::widgets::tool_text(ui, c, &s.save)
                })
                .inner
                .clicked()
                || (shortcut && c.valid_width())
            {
                result = Some(SettingsAction::Save)
            }
            if super::widgets::tool_text(ui, c, &s.cancel).clicked() {
                result = Some(SettingsAction::Cancel)
            }
        });
    });
    let result = result.or_else(|| modal.should_close().then_some(SettingsAction::Cancel));
    if result.is_some() || *tab != 5 {
        *models = Default::default();
        ctx.data_mut(|d| d.remove::<bool>("show_api_key".into()));
    }
    if result.is_some() || *tab != 3 {
        ctx.data_mut(|data| data.remove::<String>(egui::Id::new("settings_cache_usage")));
    }
    result
}

#[test]
fn settings_controls_share_horizontal_edges() {
    let ctx = Context::default();
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        ui.set_width(480.);
        let mut text = String::new();
        let mut bounds = [egui::Rect::NOTHING; 3];
        row(ui, "Dropdown", |ui| {
            bounds[0] = super::widgets::dropdown_button(ui, "Option", ui.available_width()).rect;
        });
        row(ui, "Name", |ui| {
            bounds[1] = ui
                .add(egui::TextEdit::singleline(&mut text).desired_width(ui.available_width()))
                .rect;
        });
        row(ui, "Numeric control", |ui| {
            bounds[2] = slider(ui, &mut 96., 8.0..=96.0);
        });
        for rect in &bounds[1..] {
            assert!((rect.left() - bounds[0].left()).abs() < 0.75, "{bounds:?}");
            assert!(
                (rect.right() - bounds[0].right()).abs() < 0.75,
                "{bounds:?}"
            );
        }
    });
    output.textures_delta.clear();
}

#[test]
fn settings_tabs_fit_short_windows() {
    let ctx = Context::default();
    let mut config = Config::default();
    let strings = Strings::default();
    for mut tab in 0..6 {
        for height in [640., 240., 240.] {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(640., height),
                )),
                ..Default::default()
            };
            ctx.run_ui(input, |_| {
                show(
                    &ctx,
                    &mut config,
                    &strings,
                    &mut tab,
                    Config::default().modules(),
                    &mut Default::default(),
                );
            })
            .textures_delta
            .clear();
            let rect = ctx.memory(|m| m.area_rect("settings")).unwrap();
            assert!(rect.height() <= height - 31., "{tab}: {rect:?}");
        }
    }
}
