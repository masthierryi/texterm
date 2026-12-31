//! What each bar shows, and what it leaves for another place.
use super::*;

const SIZE: egui::Vec2 = vec2(1280., 760.);

fn styled(style: &str) -> Config {
    let mut config = Config {
        ui_style: style.into(),
        ..Default::default()
    };
    ui::styles::switch(&mut config, "modern_gui");
    config
}

fn seen(config: Config, text: &str) -> String {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("main.tex"), text).unwrap();
    let (ctx, mut app) = bare_app(config);
    app.open_folder(dir.path().to_owned(), false);
    app.open_project_file(dir.path().join("main.tex"));
    draw(&ctx, &mut app, SIZE, vec![]);
    draw(&ctx, &mut app, SIZE, vec![])
}

#[test]
fn every_style_draws_an_editor_frame() {
    for style in ui::styles::names() {
        let (ctx, mut app) = bare_app(styled(&style));
        draw(&ctx, &mut app, SIZE, vec![]);
        let output = frame_output(&ctx, &mut app, SIZE, vec![]);
        assert!(!output.shapes.is_empty(), "{style}: no shapes");
        assert!(app.editor_rect.is_positive(), "{style}: no editor");
    }
}

#[test]
fn fast_mode_leaves_out_the_buttons_of_the_compilation() {
    for style in ["modern_gui", "blocks", "orchard", "studio", "doll"] {
        let shown = |inline_preview| {
            let config = Config {
                inline_preview,
                ..styled(style)
            };
            seen(config, "Ação 😀")
        };
        assert!(
            shown(false).lines().any(|line| line == "Compile"),
            "{style}"
        );
        assert!(
            !shown(true).lines().any(|line| line == "Compile"),
            "{style}"
        );
    }
}

#[test]
fn code_always_has_the_menu() {
    let config = Config {
        menu_bar_mode: "hidden".into(),
        ..styled("code")
    };
    let text = seen(config, "Ação 😀");
    assert!(text.contains("File") && text.contains("View"), "{text}");
}

#[test]
fn the_status_line_has_the_accent_only_in_the_themes_of_the_style() {
    for style in ["code", "studio", "doll"] {
        let mut config = styled(style);
        let own = crate::theme::palette(&config);
        assert_eq!(ui::styles::status_palette(&config).accent, own.accent);
        crate::theme::choose(&mut config, "Nord");
        let p = crate::theme::palette(&config);
        assert_ne!(p.accent, own.accent, "the theme exists");
        assert_eq!(ui::styles::status_palette(&config).accent, p.frame);
    }
}

#[test]
fn the_outline_opens_below_the_tree_and_can_go_elsewhere() {
    for style in ui::styles::names() {
        // The project remembers which panels were open.
        let dir = tempfile::tempdir().unwrap();
        let text = "\\documentclass{article}\n\\section{Ação 😀}\n";
        fs::write(dir.path().join("main.tex"), text).unwrap();
        let (ctx, mut app) = bare_app(Config {
            show_outline: true,
            ..styled(&style)
        });
        app.open_folder(dir.path().to_owned(), false);
        let editor = |app: &mut Texterm| {
            for _ in 0..3 {
                draw(&ctx, app, SIZE, vec![]);
            }
            app.editor_rect.left()
        };
        let shared = editor(&mut app);
        app.config.show_outline = false;
        assert_eq!(editor(&mut app), shared, "{style}: no column of its own");
        app.config.show_outline = true;
        let own = app.config.panels.0.iter_mut();
        own.for_each(|own| own.1 = own.1.or(Some(Side::Left)));
        assert!(editor(&mut app) > shared + 100., "{style}");
        // Without the tree, it keeps the place of the column.
        app.config.panels = Places::default();
        app.config.show_project_tree = false;
        let text = draw(&ctx, &mut app, SIZE, vec![]);
        assert!(text.to_lowercase().contains("outline"), "{style}: {text}");
    }
}

/// Run stays the longest, and the path leaves first.
#[test]
fn the_status_line_of_the_terminal_leaves_by_importance() {
    let (ctx, mut app) = bare_app(Config {
        editor_mode: "vim".into(),
        ..styled("tui")
    });
    app.home = None;
    app.buffers[0] = DocumentBuffer::new(
        Some(PathBuf::from("ação.tex")),
        BufferKind::Document,
        "\\begin{a}\n",
    );
    app.build_status = Some("✓ 2.4 s".into());
    let mut left = vec![];
    for width in (20..1200).rev().step_by(4) {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width as f32, 40.))),
                ..Default::default()
            },
            |ui| {
                app.issues = vec![app.issues.first().cloned().unwrap_or(Diagnostic {
                    path: None,
                    line: 1,
                    column: 1,
                    warning: true,
                    message: "x".into(),
                    compiler: true,
                    length: 1,
                    package: None,
                })];
                app.statusline(ui);
            },
        );
        output.textures_delta.clear();
        let has = |text: &str| {
            output.shapes.iter().any(
                |shape| matches!(&shape.shape, egui::Shape::Text(t) if t.galley.text() == text),
            )
        };
        for name in ["|>", "SOURCE", "NORMAL", ">>", "W1", "2.4 s", "ação.tex"] {
            if !has(name) && !left.contains(&name) {
                left.push(name);
            }
        }
    }
    let expected = ["ação.tex", "2.4 s", "W1", ">>", "NORMAL", "SOURCE", "|>"];
    assert_eq!(left, expected);
}

/// An open menu takes the place of the search only where there is no room for both.
#[test]
fn an_open_menu_keeps_the_search_while_it_fits() {
    for style in ["orchard", "studio", "doll", "modern_gui"] {
        let (ctx, mut app) = bare_app(Config {
            menu_bar_mode: "always".into(),
            show_project_tree: false,
            ..styled(style)
        });
        app.home = None;
        let mut has_box = |width: f32| {
            app.resize_until = None;
            draw(&ctx, &mut app, vec2(width, 760.), vec![]);
            app.resize_until = None;
            draw(&ctx, &mut app, vec2(width, 760.), vec![]).contains("Search")
        };
        assert!(has_box(1900.), "{style}");
        if style != "modern_gui" {
            assert!(!has_box(1200.), "{style}");
        }
    }
}

#[test]
fn the_tabs_of_code_have_the_two_modes_and_the_recipes() {
    let text = seen(styled("code"), "Ação 😀");
    assert!(text.contains("Source") && text.contains("Fast"), "{text}");
}

#[test]
fn the_terminal_has_its_symbol_and_the_tools_in_the_menu() {
    let config = Config {
        tui_menu_bar_mode: "always".into(),
        ..styled("tui")
    };
    let text = seen(config, "Ação 😀");
    for expected in [
        "[∫_]",
        "[/] search",
        "[=] equation",
        "[#] table",
        "[@] references",
    ] {
        assert!(text.contains(expected), "{expected}: {text}");
    }
}

/// Side by side, the bars below the tree, the text and the page are one line.
#[test]
fn the_bars_below_the_panels_have_the_same_height() {
    for ui_font_size in [11., 13., 14., 18.] {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("main.tex"), "Ação 😀").unwrap();
        let (ctx, mut app) = bare_app(Config {
            ui_font_size,
            ..styled("tui")
        });
        app.open_folder(dir.path().to_owned(), false);
        app.open_project_file(dir.path().join("main.tex"));
        app.show_pdf = true;
        frame_output(&ctx, &mut app, SIZE, vec![]);
        let output = frame_output(&ctx, &mut app, SIZE, vec![]);
        let lines = output.shapes.iter().filter_map(|shape| match shape.shape {
            egui::Shape::LineSegment { points: [a, b], .. }
                if a.y == b.y && a.y > SIZE.y - 60. && b.x - a.x > 100. =>
            {
                Some((a.y, a.x, b.x))
            }
            _ => None,
        });
        let lines: Vec<_> = lines.collect();
        assert_eq!(lines.len(), 3, "{ui_font_size}: {lines:?}");
        assert!(lines.iter().all(|line| line.0 == lines[0].0), "{lines:?}");
    }
}
