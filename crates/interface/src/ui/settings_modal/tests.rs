//! The settings window drawn without a screen, in both styles and in small windows:
//! nothing leaves the window, the search finds, and what sleeps disappears.
use super::*;
use crate::modules::Modules;

#[test]
fn port_accepts_only_nonzero_decimal_u16() {
    for port in [1, 8420, 65535] {
        assert_eq!(parse_port(&port.to_string()), Some(port));
    }
    for input in ["", "0", "65536", "-1", "+1", "12x", "ç ã é 😀"] {
        assert_eq!(parse_port(input), None);
    }
}

#[test]
fn tailscale_visibility_resets_on_settings_close() {
    let ip = "100.64.1.2".parse().unwrap();
    let ctx = Context::default();
    let id = Id::new(IP_VISIBLE);
    let label = || connected_label(ip, ctx.data(|d| d.get_temp::<bool>(id)).unwrap_or_default());
    let hidden = ("Connected (IP hidden)".to_owned(), "Show IP");
    assert_eq!(label(), hidden);
    for reveal in [true, false, true] {
        ctx.data_mut(|d| d.insert_temp(id, reveal));
        let (text, button) = label();
        assert_eq!(text.contains("100.64.1.2"), reveal);
        assert_eq!(button, if reveal { "Hide IP" } else { "Show IP" });
    }
    let mut config = Config::default();
    let mut input = egui::RawInput::default();
    input.events.push(egui::Event::Key {
        key: egui::Key::S,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::CTRL,
    });
    ctx.run_ui(input, |_| {
        show(
            &ctx,
            &mut config,
            &Strings::default(),
            &mut Tab::Pdf.clone(),
            &mut Default::default(),
            &mut Default::default(),
        );
    })
    .textures_delta
    .clear();
    assert_eq!(label(), hidden);
}

#[test]
fn collaboration_shares_settings_edges() {
    for style in &crate::ui::styles::names() {
        let style = style.as_str();
        for (w, h) in [(800., 600.), (1280., 720.)] {
            let ctx = Context::default();
            let mut config = Config {
                ui_style: style.into(),
                modules: Modules::ALL,
                collab_bind_mode: if w > 800. {
                    crate::config::CollabBindMode::Tailscale
                } else {
                    crate::config::CollabBindMode::Localhost
                },
                collab_data_dir: Some("ç ã é 😀".repeat(100).into()),
                advanced_tabs: vec![Tab::Collaboration.key()],
                ..Default::default()
            };
            let mut state = Collaboration::default();
            state.status = Some(crate::collab::tailscale::Status::NotInstalled);
            ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(w, h),
                    )),
                    ..Default::default()
                },
                |ui| {
                    let width = (w - 300.).min(560.);
                    let left = ui.cursor().left();
                    ui.set_width(width);
                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                    collaboration(ui, &mut config, &mut state, &mut None);
                    let rects = ui
                        .data(|d| d.get_temp::<Vec<egui::Rect>>("settings_controls".into()))
                        .unwrap();
                    assert!(rects.len() >= 3);
                    for r in &rects {
                        assert!(
                            (r.left() - rects[0].left()).abs() < 1.
                                && (r.right() - rects[0].right()).abs() < 1.
                                && r.right() <= left + width + 1.,
                            "{style} {rects:?}"
                        );
                    }
                    assert!(ui.min_rect().right() <= left + width + 1.);
                },
            )
            .textures_delta
            .clear();
        }
    }
}

#[test]
fn integrations_share_settings_edges() {
    for (w, h) in [(1280., 720.), (800., 600.)] {
        for style in &crate::ui::styles::names() {
            let style = style.as_str();
            let ctx = Context::default();
            let mut c = Config {
                ui_style: style.into(),
                modules: Modules::ALL,
                ai_model: "é🙂".repeat(100),
                ai_base_url: format!("https://localhost/{}", "a".repeat(256)),
                ..Default::default()
            };
            let width = (w - 300_f32).min(560.);
            ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(w, h),
                    )),
                    ..Default::default()
                },
                |ui| {
                    ui.set_width(width);
                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                    let left = ui.cursor().left();
                    integrations(ui, &mut c, &Strings::default(), &mut Default::default());
                    let rects = ui
                        .data(|d| d.get_temp::<Vec<egui::Rect>>("settings_controls".into()))
                        .unwrap();
                    assert!(rects.len() >= 3);
                    for r in &rects {
                        assert!(
                            (r.left() - rects[0].left()).abs() < 1.
                                && (r.right() - rects[0].right()).abs() < 1.
                                && r.right() <= left + width + 1.,
                            "{rects:?}"
                        );
                    }
                },
            )
            .textures_delta
            .clear();
        }
    }
}
#[test]
fn search_filters_rows_and_prints_section_headings_once() {
    let ctx = Context::default();
    let strings = Strings::default();
    let mut config = Config::default();
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        ui.set_width(480.);
        ui.data_mut(|d| d.insert_temp(Id::new(QUERY), "relative".to_owned()));
        editor(ui, &mut config, &strings, &mut None);
        ui.data_mut(|d| d.insert_temp(Id::new(QUERY), "zzz-none".to_owned()));
        let before = ui.min_rect().height();
        pdf(ui, &mut config, &strings);
        assert_eq!(ui.min_rect().height(), before);
    });
    let texts: Vec<String> = output
        .shapes
        .iter()
        .filter_map(|s| match &s.shape {
            egui::Shape::Text(t) => Some(t.galley.text().to_owned()),
            _ => None,
        })
        .collect();
    output.textures_delta.clear();
    assert!(texts.contains(&strings.relative), "{texts:?}");
    assert_eq!(texts.iter().filter(|t| **t == strings.behavior).count(), 1);
    assert!(!texts.contains(&strings.wrap));
    assert!(!texts.contains(&strings.folding_options));
}
#[test]
fn settings_controls_share_horizontal_edges() {
    let ctx = Context::default();
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        ui.set_width(480.);
        let mut text = String::new();
        let mut bounds = [egui::Rect::NOTHING; 3];
        row(ui, "Dropdown", |ui| {
            bounds[0] =
                crate::ui::widgets::dropdown_button(ui, "Option", ui.available_width()).rect;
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
fn interface_fits_constrained_width() {
    for style in &crate::ui::styles::names() {
        let style = style.as_str();
        let ctx = Context::default();
        let mut config = Config {
            ui_style: style.into(),
            interface_font: "Very long font ".repeat(30),
            ..Default::default()
        };
        for width in [800., 640.] {
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 600.));
            for _ in 0..3 {
                ctx.data_mut(|d| d.remove::<Vec<egui::Rect>>("settings_controls".into()));
                ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(screen),
                        ..Default::default()
                    },
                    |_| {
                        show(
                            &ctx,
                            &mut config,
                            &Strings::default(),
                            &mut Tab::Appearance.clone(),
                            &mut Default::default(),
                            &mut Default::default(),
                        );
                    },
                )
                .textures_delta
                .clear();
            }
            let modal = ctx.memory(|m| m.area_rect("settings")).unwrap();
            assert!(screen.contains_rect(modal), "{style} {modal:?}");
            let rects = ctx
                .data(|d| d.get_temp::<Vec<egui::Rect>>("settings_controls".into()))
                .unwrap();
            assert!(rects.len() > 3);
            for r in &rects {
                assert!(
                    (r.left() - rects[0].left()).abs() < 1.
                        && (r.right() - rects[0].right()).abs() < 1.
                        && r.right() <= modal.right(),
                    "{style} {rects:?}"
                );
            }
        }
    }
}
#[test]
fn settings_restores_scroll() {
    let ctx = Context::default();
    let mut tab = Tab::Appearance;
    let mut c = Config::default();
    let id = Id::new(("settings_offset", tab, false));
    let draw = |c: &mut Config, tab: &mut Tab| {
        ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(700., 400.),
                )),
                ..Default::default()
            },
            |_| {
                show(
                    &ctx,
                    c,
                    &Strings::default(),
                    tab,
                    &mut Default::default(),
                    &mut Default::default(),
                );
            },
        )
        .textures_delta
        .clear();
    };
    draw(&mut c, &mut tab);
    ctx.data_mut(|d| d.insert_temp(id, 72f32));
    draw(&mut c, &mut tab);
    ctx.run_ui(Default::default(), |_| {})
        .textures_delta
        .clear();
    draw(&mut c, &mut tab);
    assert_eq!(ctx.data(|d| d.get_temp::<f32>(id)), Some(72.));
}
#[test]
fn settings_tabs_fit_short_windows() {
    for style in &crate::ui::styles::names() {
        let style = style.as_str();
        let ctx = Context::default();
        let mut config = Config {
            ui_style: style.into(),
            modules: Modules::ALL,
            ..Default::default()
        };
        let mut state = Collaboration::default();
        state.status = Some(crate::collab::tailscale::Status::Stopped);
        let strings = Strings::default();
        for (mut tab, ..) in tabs(&config.clone(), &strings) {
            for (width, height) in [(800., 600.), (640., 640.), (640., 240.), (640., 240.)] {
                let input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(width, height),
                    )),
                    ..Default::default()
                };
                ctx.run_ui(input, |_| {
                    show(
                        &ctx,
                        &mut config,
                        &strings,
                        &mut tab,
                        &mut Default::default(),
                        &mut state,
                    );
                })
                .textures_delta
                .clear();
                let rect = ctx.memory(|m| m.area_rect("settings")).unwrap();
                assert!(rect.height() <= height - 31., "{tab:?}: {rect:?}");
                if tab == Tab::Collaboration {
                    assert!(rect.width() <= width - 31., "{style} {rect:?}");
                }
            }
        }
    }
}

/// The texts drawn with these options.
fn texts(config: &mut Config, tab: Tab) -> String {
    let ctx = Context::default();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800., 2400.));
    let mut found = String::new();
    // The window only knows its size in the second frame. In some styles it has a height of
    // its own, and the rest of the page is seen by scrolling.
    for offset in [0f32, 0., 0., 500., 1000.] {
        ctx.data_mut(|d| d.insert_temp(Id::new(("settings_offset", tab, false)), offset));
        let input = egui::RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |_| {
            let strings = Strings::default();
            let mut tab = tab;
            show(
                &ctx,
                config,
                &strings,
                &mut tab,
                &mut Default::default(),
                &mut Default::default(),
            );
        });
        output.textures_delta.clear();
        let shown = output.shapes.iter().filter_map(|s| match &s.shape {
            egui::Shape::Text(t) => Some(t.galley.text().to_owned() + "\n"),
            _ => None,
        });
        let shown: Vec<String> = shown.collect();
        if offset == 0. {
            found.clear();
            found.extend(shown);
        } else {
            let more: Vec<_> = shown.into_iter().filter(|t| !found.contains(t)).collect();
            found.extend(more);
        }
    }
    found
}

#[test]
fn a_sleeping_module_leaves_only_its_switch() {
    let mut config = Config {
        modules: Modules::ALL,
        ..Default::default()
    };
    let awake = texts(&mut config, Tab::Modules);
    for name in [
        "\nGit\n",
        "Collaboration",
        "AI assistant",
        "LaTeX",
        "Spell check",
    ] {
        assert!(awake.contains(name), "{name}: {awake}");
    }
    config.modules = Modules::NONE.with(Module::Typst, true);
    let strings = Strings::default();
    let left: Vec<Tab> = tabs(&config, &strings)
        .into_iter()
        .map(|(tab, ..)| tab)
        .collect();
    let always = [
        Tab::General,
        Tab::Modules,
        Tab::Editor,
        Tab::Appearance,
        Tab::Layout,
    ];
    assert_eq!(
        left,
        [&always[..], &[Tab::Compilation, Tab::Markup]].concat()
    );
    // The tab of the two formats has the name of what is awake.
    let name = |modules| {
        let config = Config {
            modules,
            ..Default::default()
        };
        let all = tabs(&config, &strings);
        all.iter().find(|tab| tab.0 == Tab::Markup).map(|tab| tab.2)
    };
    assert_eq!(name(Modules::ALL), Some("Typst and Markdown"));
    assert_eq!(
        name(Modules::ALL.with(Module::Markdown, false)),
        Some("Typst")
    );
    assert_eq!(
        name(Modules::ALL.with(Module::Typst, false)),
        Some("Markdown")
    );
    // The open tab fell asleep: the window shows where to wake it.
    let asleep = texts(&mut config, Tab::Collaboration);
    assert!(asleep.contains("Version history"), "{asleep}");
    let editor = texts(&mut config, Tab::Editor);
    assert!(!editor.contains("Spelling"), "{editor}");
}

#[test]
fn the_layout_page_lists_only_awake_panels() {
    let mut config = Config {
        advanced_tabs: vec![Tab::Layout.key()],
        ..Default::default()
    };
    let page = texts(&mut config, Tab::Layout);
    assert!(
        page.contains("PDF viewer") && !page.contains("AI chat"),
        "{page}"
    );
    assert!(page.contains("Left side"), "{page}");
    config.modules.set(Module::Ai, true);
    assert!(texts(&mut config, Tab::Layout).contains("AI chat"));
}

#[test]
fn the_tex_folder_is_the_one_with_an_engine() {
    let dir = tempfile::tempdir().unwrap();
    let mut c = Config {
        tex_distribution: "Custom".into(),
        tex_custom_bin_dir: dir.path().display().to_string(),
        ..Default::default()
    };
    assert_eq!(tex_folder(&c), None);
    let name = format!("lualatex{}", std::env::consts::EXE_SUFFIX);
    let program = dir.path().join(name);
    std::fs::write(&program, b"").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(tex_folder(&c), None);
        let mode = std::fs::Permissions::from_mode(0o755);
        std::fs::set_permissions(&program, mode).unwrap();
    }
    assert_eq!(tex_folder(&c), Some(dir.path().into()));
    c.tex_custom_bin_dir.clear();
    assert_eq!(tex_folder(&c), None);
}

#[test]
fn every_page_gives_its_settings_to_the_palette() {
    let c = Config::default();
    let names = labels(&c, &Strings::default());
    for name in ["Auto-Save", "Theme", "Font size", "PDF engine", "F1"] {
        assert!(names.iter().any(|n| n == name), "{name}: {names:?}");
    }
    assert!(names.len() > 60, "{}", names.len());
}

/// Each tab has its own switch: what is common stays, the rest comes with it, and the other
/// tabs do not change. The search finds everything anyway.
#[test]
fn each_tab_has_its_own_advanced_options() {
    let check = |style: String| {
        for (tab, common, rare) in [
            (Tab::General, "Auto-Save", "Idle delay"),
            (Tab::Editor, "Line numbers", "Undo grouping"),
            (Tab::Appearance, "Window Opacity", "PDF Transparency"),
            (Tab::Layout, "Project tree", "Function keys F1 to F4"),
            (Tab::Latex, "Distribution", "Drawing program"),
            (Tab::Markup, "PDF engine", "Custom appearance file"),
            (Tab::Pdf, "Shader", "PDF scrollbar"),
            (Tab::Ai, "Model", "Base URL"),
            (Tab::Collaboration, "Display name", "Port"),
        ] {
            let mut config = Config {
                ui_style: style.clone(),
                modules: Modules::ALL,
                ai_base_url: crate::integrations::ai::PROVIDERS[0].0.into(),
                ..Default::default()
            };
            let has = |page: &str, name: &str| page.to_lowercase().contains(&name.to_lowercase());
            let page = texts(&mut config, tab);
            assert!(has(&page, "Advanced options"), "{style} {tab:?}: {page}");
            assert!(
                has(&page, common) && !has(&page, rare),
                "{style} {tab:?}: {page}"
            );
            config.advanced_tabs = vec!["another".into(), tab.key()];
            let page = texts(&mut config, tab);
            assert!(
                has(&page, common) && has(&page, rare),
                "{style} {tab:?}: {page}"
            );
            assert_eq!(config.advanced_tabs, ["another".into(), tab.key()]);
        }
        let mut config = Config {
            ui_style: style.clone(),
            ..Default::default()
        };
        for tab in [Tab::Modules, Tab::Git] {
            assert!(
                !texts(&mut config, tab).contains("Advanced options"),
                "{style}"
            );
        }
    };
    // Each window loads the fonts again: the styles go side by side.
    std::thread::scope(|scope| {
        for style in crate::ui::styles::names() {
            scope.spawn(|| check(style));
        }
    });
}
