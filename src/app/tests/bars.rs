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
