use super::{dialogs::tag, help_modals::key_chips, settings_modal, styles, widgets};
use crate::i18n::tr;
use crate::{config::Config, editor::keymap::Action::*, i18n::Strings, keybinds::Bindings, theme};
use egui::Ui;

fn toolchain(c: &Config) -> String {
    let custom = c.tex_distribution == "Custom";
    let paths = if custom {
        vec![std::path::PathBuf::from(c.tex_custom_bin_dir.trim())]
    } else {
        std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()).collect()
    };
    for dir in paths.into_iter().filter(|p| !p.as_os_str().is_empty()) {
        for name in ["lualatex", "pdflatex", "xelatex", "tectonic"] {
            let program = dir.join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
            if !program.is_file() {
                continue;
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                if !program
                    .metadata()
                    .is_ok_and(|m| m.permissions().mode() & 0o111 != 0)
                {
                    continue;
                }
            }
            return dir.display().to_string();
        }
    }
    if custom {
        "No TeX engine found in the custom directory."
    } else {
        "No TeX engine found on PATH."
    }
    .into()
}
// Transient presentation state only. The sole persisted preference is show_hints_on_startup.
pub fn set_compact(ctx: &egui::Context, compact: bool) {
    ctx.data_mut(|d| d.insert_temp("compact-welcome".into(), compact));
}
fn preference(ui: &mut Ui, c: &mut Config) -> egui::Response {
    ui.checkbox(
        &mut c.show_hints_on_startup,
        tr("Show compact welcome when no project is open"),
    )
}
fn setup(ui: &mut Ui, c: &mut Config, s: &Strings) {
    ui.colored_label(theme::palette(c).accent, tr("SETUP"));
    ui.strong(&s.ui_style);
    ui.horizontal_wrapped(|ui| {
        for (id, label) in [(styles::TUI, "TUI"), (styles::MODERN, "Modern GUI")] {
            if widgets::choice_button(ui, c, label, c.ui_style == id).clicked() && c.ui_style != id
            {
                let old = std::mem::replace(&mut c.ui_style, id.into());
                styles::switch(c, &old);
            }
        }
    });
    ui.weak(tr(
        "Neovim-inspired character-cell style or framed Modern GUI. Switch anytime in Settings.",
    ));
    ui.add_space(widgets::row_height(ui) * 0.4);
    ui.strong(tr("Editing mode"));
    ui.horizontal_wrapped(|ui| {
        for (id, label) in [("vim", "VIM"), ("standard", "STD")] {
            if widgets::choice_button(ui, c, label, c.editor_mode == id).clicked() {
                c.editor_mode = id.into();
            }
        }
    });
    widgets::divider(ui);
    ui.strong(&s.appearance);
    let mut transparent = c.needs_alpha();
    if ui.checkbox(&mut transparent, tr("Transparency")).changed() {
        styles::backdrop::set_transparency(c, transparent);
    }
    ui.checkbox(&mut c.pdf_recolor_enabled, tr("PDF recolor"));
    settings_modal::theme_picker(ui, c, s);
    ui.add_space(widgets::row_height(ui));
    ui.strong(tr("TeX toolchain"));
    let id = egui::Id::new(("tex_probe", &c.tex_distribution, &c.tex_custom_bin_dir));
    let now = ui.input(|i| i.time);
    let status = ui
        .data(|d| d.get_temp::<(f64, String)>(id))
        .filter(|(t, _)| now - *t < 10.)
        .unwrap_or_else(|| {
            let status = (now, toolchain(c));
            ui.data_mut(|d| d.insert_temp(id, status.clone()));
            status
        });
    ui.add(
        egui::Label::new(
            egui::RichText::new(status.1)
                .monospace()
                .color(theme::palette(c).accent),
        )
        .wrap()
        .selectable(true),
    );
    ui.add_space(widgets::row_height(ui));
    ui.strong(tr("Modules"));
    widgets::toggle(ui, "Fast Mode", &mut c.fast_mode_enabled);
    widgets::toggle(ui, "Built-in PDF viewer", &mut c.pdf_viewer_enabled);
    widgets::toggle(ui, "AI features: chat and completion", &mut c.ai_enabled);
    widgets::toggle(ui, "Collaboration", &mut c.collab_enabled);
    settings_modal::git_picker(ui, c);
}
fn guide(ui: &mut Ui, c: &Config, s: &Strings, keys: &Bindings) {
    let p = theme::palette(c);
    // These shortcuts describe the compile workflow even when Fast Mode is active.
    let chord = |a| keys.active_chord(a, false);
    let shortcut = |ui: &mut Ui, key: &str, label: &str| {
        key_chips(ui, s, key);
        ui.label(tr(label));
    };
    let row = |ui: &mut Ui, render: &mut dyn FnMut(&mut Ui)| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = ui.spacing().button_padding.x;
            render(ui);
        });
    };
    let section = |ui: &mut Ui, title: &str| {
        ui.horizontal(|ui| {
            let (mark, _) = ui.allocate_exact_size(
                egui::vec2(ui.spacing().button_padding.y.max(1.), c.ui_font_size),
                egui::Sense::hover(),
            );
            ui.painter()
                .rect_filled(mark, ui.visuals().widgets.inactive.corner_radius, p.accent);
            ui.strong(tr(title));
        });
    };
    ui.colored_label(p.accent, tr("HOW IT WORKS"));
    section(ui, "Fast Mode vs Compile");
    row(ui, &mut |ui| {
        tag(ui, c, tr("FAST"), p.accent, false);
        ui.label(tr(
            "Renders math, tables, figures and structure in place — no TeX.",
        ));
    });
    row(ui, &mut |ui| {
        tag(ui, c, tr("COMPILE"), p.accent, false);
        ui.label(tr("Standard LaTeX compilation"));
    });
    row(ui, &mut |ui| shortcut(ui, &chord(Compile), &s.compile));
    row(ui, &mut |ui| {
        shortcut(
            ui,
            &chord(DraftRun),
            tr("Draft Run (one pass, no images, TikZ, listings or references)."),
        )
    });
    widgets::divider(ui);
    section(ui, "SyncTeX");
    ui.label(tr(
        "Double-click jumps between source and PDF, word by word and across files.",
    ));
    widgets::divider(ui);
    section(ui, "Local version history");
    row(ui, &mut |ui| {
        shortcut(
            ui,
            &chord(SaveVersion),
            tr(
                "saves a version. Browse and restore in File → Version History. Git is a separate module.",
            ),
        );
        key_chips(ui, s, &chord(Git));
    });
    widgets::divider(ui);
    section(ui, "Out-of-source builds");
    ui.label(crate::i18n::tr_message(&format!("Aux files go to {}. Only the main PDF returns, keeping your folder clean for OneDrive, iCloud and Git.",crate::files::folders::cache_dir().join("build").join("<hash>").display())));
    widgets::divider(ui);
    section(ui, "Modular & hackable");
    ui.add(egui::Label::new(crate::i18n::tr_message(&format!("TUI and Modern GUI share the egui renderer. Themes, per-style TOML, keybindings, recipes and snippets live in {}.",crate::files::folders::config_dir().display()))).wrap().halign(egui::Align::Min));
    widgets::divider(ui);
    row(ui, &mut |ui| {
        ui.colored_label(p.accent, "ESSENTIAL SHORTCUTS");
        ui.weak(tr("all shortcuts →"));
        key_chips(ui, s, &chord(Cheatsheets));
    });
    ui.weak("WINDOW");
    row(ui, &mut |ui| {
        shortcut(ui, &s.window_move_keys, "move");
        shortcut(ui, &s.window_resize_keys, "resize");
        for (name, symbol, label) in [
            ("minimize", &s.min_symbol, "Minimize"),
            (
                "maximize",
                if c.window_controls_style == "mac" {
                    &s.plus_symbol
                } else {
                    &s.max_symbol
                },
                "Maximize",
            ),
            ("close", &s.close_symbol, "Close"),
            ("pin", &s.pin_symbol, s.always_on_top.as_str()),
        ] {
            let pin = name == "pin";
            if let Some(icon) = styles::icon(ui.ctx(), c, name, c.ui_font_size) {
                ui.image(&icon).on_hover_text(label);
            } else if styles::active(c).terminal_labels() {
                ui.monospace(styles::active(c).button_label(symbol));
            } else {
                ui.label(egui::RichText::new(symbol).color(if pin { p.accent } else { p.fg }))
                    .on_hover_text(label);
            }
            if pin {
                ui.colored_label(p.accent, label);
            }
        }
    });
    ui.weak("PANELS");
    row(ui, &mut |ui| {
        for (action, label) in [
            (Tree, "tree"),
            (ToggleMenu, "menu"),
            (Status(None), "status bar"),
            (Cheatsheets, "cheatsheets"),
        ] {
            shortcut(ui, &chord(action), label);
        }
    });
    ui.weak("BUILD & PDF");
    row(ui, &mut |ui| {
        shortcut(ui, &chord(Compile), "compile");
        shortcut(ui, &chord(DraftRun), "draft run");
        ui.label(tr("double-click → SyncTeX · right-drag → pan"));
    });
}
fn footer(ui: &mut Ui, c: &mut Config, s: &Strings, compact: bool) -> (bool, bool) {
    widgets::divider(ui);
    if !compact {
        ui.small(crate::i18n::tr_message(&format!(
            "Zero telemetry · AI off by default · local Ollama · no API key · Config in {}",
            crate::files::folders::config_dir().display()
        )));
    }
    let narrow = ui.available_width() < c.ui_font_size * 50.;
    if narrow {
        preference(ui, c);
    }
    ui.horizontal(|ui| {
        if !narrow {
            preference(ui, c);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            (
                widgets::primary(ui, c, "Start writing").clicked(),
                widgets::tool_text(ui, c, &s.open_settings).clicked(),
            )
        })
        .inner
    })
    .inner
}
pub fn show(
    ctx: &egui::Context,
    c: &mut Config,
    s: &Strings,
    keys: &Bindings,
    logo: &egui::TextureHandle,
) -> (bool, bool) {
    let compact = ctx
        .data(|d| d.get_temp::<bool>("compact-welcome".into()))
        .unwrap_or(false);
    let style = styles::active(c);
    let frame = style.modal_frame(&ctx.global_style(), theme::palette(c));
    let modal = super::help_modals::modal("hints".into())
        .frame(frame)
        .show(ctx, |ui| {
            let row = style.row_height(c);
            let p = theme::palette(c);
            let available =
                ctx.content_rect().size() - frame.total_margin().sum() - egui::Vec2::splat(row);
            ui.set_width(available.x.clamp(230., if compact { 480. } else { 920. }));
            let height = available.y.min(if compact { row * 14. } else { 840. });
            // Size the entire frame before allocating the header.
            if !compact {
                ui.set_height(height);
            }
            let top = ui.cursor().top();
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
            ui.horizontal(|ui| {
                ui.add(egui::Image::new(logo).fit_to_exact_size(egui::Vec2::splat(row)));
                ui.heading("texterm");
                tag(ui, c, &s.hints_title, p.fg, false);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        egui::RichText::new(concat!("v", env!("CARGO_PKG_VERSION")))
                            .small()
                            .monospace()
                            .color(p.warning),
                    );
                });
            });
            widgets::divider(ui);
            let reserve = row
                * if ui.available_width() < c.ui_font_size * 50. {
                    5.5
                } else {
                    4.5
                };
            let body = (height - (ui.cursor().top() - top) - reserve).max(row * 3.);
            egui::ScrollArea::vertical()
                .id_salt(("welcome_body", compact))
                .auto_shrink([false, compact])
                .max_height(body)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y =
                        row * if style.terminal_labels() { 0.22 } else { 0.32 };
                    if compact {
                        for a in [Open, Folder, Cheatsheets] {
                            super::help_modals::entry(
                                ui,
                                s,
                                &keys.active_chord(a, c.inline_preview),
                                a.label(s),
                            );
                        }
                        if widgets::tool_text(ui, c, "Show setup and guide").clicked() {
                            set_compact(ctx, false);
                        }
                    } else if ctx.content_rect().width() <= 800.
                        || ui.available_width() < c.ui_font_size * 54.
                    {
                        setup(ui, c, s);
                        widgets::divider(ui);
                        guide(ui, c, s, keys);
                    } else {
                        let gap = ui.spacing().item_spacing.x;
                        let left = (ui.available_width() - gap * 2.) * 0.43;
                        ui.horizontal_top(|ui| {
                            ui.allocate_ui_with_layout(
                                egui::vec2(left, 0.),
                                egui::Layout::top_down(egui::Align::Min),
                                |ui| {
                                    ui.set_width(left);
                                    setup(ui, c, s);
                                },
                            );
                            let x = ui.cursor().left();
                            ui.add_space(gap);
                            ui.vertical(|ui| {
                                ui.set_width(ui.available_width());
                                guide(ui, c, s, keys);
                            });
                            ui.painter()
                                .vline(x, ui.min_rect().y_range(), (1., p.border));
                        });
                    }
                });
            footer(ui, c, s, compact)
        });
    (modal.should_close() || modal.inner.0, modal.inner.1)
}

#[test]
fn detected_toolchain_is_directory_only() {
    let dir = tempfile::tempdir().unwrap();
    let program = dir
        .path()
        .join(format!("lualatex{}", std::env::consts::EXE_SUFFIX));
    std::fs::write(&program, b"").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let c = Config {
        tex_distribution: "Custom".into(),
        tex_custom_bin_dir: dir.path().display().to_string(),
        ..Default::default()
    };
    assert_eq!(toolchain(&c), c.tex_custom_bin_dir);
}
#[test]
fn compact_is_inverse_of_dont_show_again() {
    use egui::{Event, PointerButton};
    let ctx = egui::Context::default();
    let mut c = Config::default();
    let mut frame = |events| {
        let mut pos = egui::Pos2::ZERO;
        ctx.run_ui(
            egui::RawInput {
                events,
                ..Default::default()
            },
            |ui| {
                pos = preference(ui, &mut c).rect.center();
            },
        )
        .textures_delta
        .clear();
        (pos, !c.show_hints_on_startup)
    };
    let (pos, disabled) = frame(vec![]);
    assert!(!disabled);
    let button = |pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    for expected_disabled in [true, false] {
        assert_eq!(
            frame(vec![Event::PointerMoved(pos), button(true), button(false)]).1,
            expected_disabled
        );
    }
}
#[test]
fn welcome_fits_both_styles() {
    for id in [styles::TUI, styles::MODERN] {
        let ctx = egui::Context::default();
        let mut c = Config {
            ui_style: id.into(),
            ..Default::default()
        };
        crate::ui::styles::apply(&ctx, &c, crate::ui::fonts::load(&ctx, &c).1);
        let logo = super::help_modals::load_logo(&ctx);
        let keys = Bindings::parse(crate::keybinds::TEMPLATE).unwrap();
        for size in [egui::vec2(800., 600.), egui::vec2(1024., 768.)] {
            let mut pinned = None;
            for pass in 0..5 {
                let events = if pass == 3 {
                    vec![
                        egui::Event::PointerMoved(egui::pos2(400., 300.)),
                        egui::Event::MouseWheel {
                            phase: egui::TouchPhase::Move,
                            unit: egui::MouseWheelUnit::Point,
                            delta: egui::vec2(0., -300.),
                            modifiers: Default::default(),
                        },
                    ]
                } else {
                    vec![]
                };
                let mut out = ctx.run_ui(
                    egui::RawInput {
                        events,
                        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                        ..Default::default()
                    },
                    |ui| {
                        show(ui.ctx(), &mut c, &Strings::default(), &keys, &logo);
                    },
                );
                out.textures_delta.clear();
                if pass >= 2 {
                    let position = |label: &str| {
                        out.shapes
                            .iter()
                            .find_map(|shape| match &shape.shape {
                                egui::Shape::Text(t)
                                    if t.galley.text().trim_matches(['[', ']']) == label =>
                                {
                                    Some(t.pos.y)
                                }
                                _ => None,
                            })
                            .unwrap_or_else(|| panic!("{id} missing {label}"))
                    };
                    let bars = (position("texterm"), position("Start writing"));
                    assert!(
                        bars.0 >= 0. && bars.1 < size.y - c.ui_font_size,
                        "{id} {size:?} {bars:?}"
                    );
                    assert_eq!(
                        *pinned.get_or_insert(bars),
                        bars,
                        "{id} {size:?} pass {pass}"
                    );
                    assert!(out.shapes.iter().any(|shape|matches!(&shape.shape,egui::Shape::Text(t) if t.galley.text().contains(env!("CARGO_PKG_VERSION")))));
                    for shape in &out.shapes {
                        if let egui::Shape::Text(t) = &shape.shape {
                            // A right-aligned galley extends left from its origin.
                            let bounds = t.galley.rect.translate(t.pos.to_vec2());
                            assert!(
                                bounds.left() >= 0. && bounds.right() <= size.x,
                                "{id} {size:?} {bounds:?} {}",
                                t.galley.text()
                            );
                        }
                    }
                }
            }
        }
    }
}
