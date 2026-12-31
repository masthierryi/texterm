//! What is over the panels, and the edge of the panels themselves.
//!
//! While the window changes size the panels are a kept picture; the rest is not in it. The
//! space outside a round corner has the color of the window, in every style.
use super::*;

const STYLES: [&str; 7] = [
    "modern_gui",
    "tui",
    "blocks",
    "code",
    "orchard",
    "studio",
    "doll",
];

#[test]
fn what_is_over_the_panels_stays_while_the_window_changes_size() {
    for style in STYLES {
        for (scene, label) in [
            ("settings", "Advanced options"),
            ("home", "Create temp file"),
            ("temporary", "Create file"),
        ] {
            let (ctx, mut app) = bare_app(Config {
                ui_style: style.into(),
                ..Default::default()
            });
            match scene {
                "settings" => app.settings = Some(app.config.clone()),
                "home" => app.home = Some(ui::home::Home::new(ui::home::Page::Start)),
                _ => app.action(Action::TempFile, &ctx),
            }
            for _ in 0..3 {
                draw(&ctx, &mut app, vec2(1100., 700.), vec![]);
            }
            let mut kept = 0;
            for step in 0..6 {
                let size = vec2(1100. + step as f32 * 7., 700.);
                let text = draw(&ctx, &mut app, size, vec![]);
                kept += usize::from(app.resize_until.is_some());
                assert!(text.contains(label), "{style} {scene} {step}: {text}");
            }
            assert!(kept > 0, "{style}: the kept picture was not used");
        }
    }
}

/// The panels follow each size as what is over them does; the kept drawing is for when the
/// layout is slow.
#[test]
fn the_panels_follow_the_window_while_it_changes_size() {
    for style in STYLES {
        for (cost, follows) in [(0, true), (1000, false)] {
            let config = Config {
                ui_style: style.into(),
                ..Default::default()
            };
            let (ctx, mut app) = bare_app(config.clone());
            let (calm_ctx, mut calm) = bare_app(config);
            for app in [&mut app, &mut calm] {
                app.home = None;
                app.show_pdf = false;
            }
            // The first new size is always laid out.
            for width in [1100., 1100., 1100., 1107.] {
                draw(&ctx, &mut app, vec2(width, 700.), vec![]);
                draw(&calm_ctx, &mut calm, vec2(width, 700.), vec![]);
            }
            let first = app.editor_rect;
            for step in 2..6 {
                app.layout_time = std::time::Duration::from_millis(cost);
                app.resize_until =
                    Some(std::time::Instant::now() + std::time::Duration::from_secs(9));
                calm.resize_until = None;
                let size = vec2(1100. + step as f32 * 7., 700.);
                draw(&ctx, &mut app, size, vec![]);
                draw(&calm_ctx, &mut calm, size, vec![]);
                assert_ne!(calm.editor_rect, first, "{style} {step}");
                let expected = if follows { calm.editor_rect } else { first };
                assert_eq!(app.editor_rect, expected, "{style} {step}");
            }
        }
    }
}

#[test]
fn the_kept_picture_has_what_floats_over_the_panels() {
    let ctx = Context::default();
    let mut cache = ui::problems_panel::PaneCache::default();
    // An area only measures itself in its first frame.
    for (frame, is_kept) in [false, false, true].into_iter().enumerate() {
        let mut out = ctx.run_ui(Default::default(), |ui| {
            if is_kept {
                cache.paint(ui, ui.max_rect());
                return;
            }
            egui::Area::new("note".into()).show(ui.ctx(), |ui| ui.label("floating"));
            cache.capture(ui);
        });
        out.textures_delta.clear();
        let has_note = out
            .shapes
            .iter()
            .any(|s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.text() == "floating"));
        assert!(has_note || frame == 0, "{frame}");
    }
}

#[test]
fn the_file_menu_opens_a_recent_project() {
    fn find(shape: &egui::Shape, name: &str) -> Option<Pos2> {
        match shape {
            egui::Shape::Vec(all) => all.iter().find_map(|shape| find(shape, name)),
            egui::Shape::Text(text) if text.galley.text() == name => {
                Some(text.visual_bounding_rect().center())
            }
            _ => None,
        }
    }
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path().join("tese ção 🌊");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("main.tex"), "main").unwrap();
    crate::recent::add(&root).unwrap();
    for style in STYLES {
        let (ctx, mut app) = bare_app(Config {
            ui_style: style.into(),
            menu_bar_mode: "always".into(),
            tui_menu_bar_mode: "always".into(),
            ..Default::default()
        });
        let mut events = vec![];
        let mut clicked = false;
        for step in 0..12 {
            if step == 2 {
                app.menu_expanded = true;
                ui::menu_bar::open_first(&ctx);
            }
            let output = frame_output(&ctx, &mut app, vec2(1100., 900.), events);
            let place = |name| output.shapes.iter().find_map(|s| find(&s.shape, name));
            events = match (place("tese ção 🌊"), place("Recent projects")) {
                (Some(pos), _) if !clicked => {
                    clicked = true;
                    let button = |pressed| Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    };
                    vec![Event::PointerMoved(pos), button(true), button(false)]
                }
                (None, Some(pos)) => vec![Event::PointerMoved(pos)],
                _ => vec![],
            };
        }
        assert!(clicked, "{style}");
        let opened = app.project.project_root.as_deref();
        assert_eq!(opened, Some(root.as_path()), "{style}");
    }
}

/// Half of a Full HD screen has space for the menu beside the logo; a phone does not.
#[test]
fn the_menu_is_beside_the_logo_while_it_fits() {
    fn find(shape: &egui::Shape, name: &str) -> Option<Rect> {
        match shape {
            egui::Shape::Vec(all) => all.iter().find_map(|shape| find(shape, name)),
            egui::Shape::Text(text) if text.galley.text() == name => {
                Some(text.visual_bounding_rect())
            }
            _ => None,
        }
    }
    for style in ["blocks", "orchard", "studio", "doll"] {
        let (ctx, mut app) = bare_app(Config {
            ui_style: style.into(),
            window_controls_side: if style == "orchard" { "left" } else { "right" }.into(),
            ..Default::default()
        });
        app.menu_expanded = true;
        for (width, is_below) in [(960., false), (480., true), (960., false)] {
            app.resize_until = None;
            for _ in 0..3 {
                frame_output(&ctx, &mut app, vec2(width, 1040.), vec![]);
                app.resize_until = None;
            }
            let output = frame_output(&ctx, &mut app, vec2(width, 1040.), vec![]);
            assert_eq!(app.menu_below, is_below, "{style} {width}");
            let place = |name| output.shapes.iter().find_map(|s| find(&s.shape, name));
            let help = place("Help").unwrap();
            assert!(help.right() < width, "{style} {width}: {help:?}");
            if !is_below {
                let compile = place("Compile").unwrap();
                assert!(
                    help.right() < compile.left(),
                    "{style}: {help:?} {compile:?}"
                );
                assert!((help.center().y - compile.center().y).abs() < 6., "{style}");
            }
        }
    }
}
