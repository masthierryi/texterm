//! Exercise local project changes through the same actions and frames as the desktop.
use super::*;

#[test]
fn outside_drop_keeps_project_and_dirty_tab() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("book");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("main.tex"), "main").unwrap();
    let outside = dir.path().join("other.typ");
    fs::write(&outside, "external").unwrap();
    for tabs in [true, false] {
        let (ctx, mut app) = bare_app(Config {
            enable_editor_tabs: tabs,
            remember_project_state: false,
            ..plain()
        });
        app.open_folder(root.clone(), false);
        app.buffers[0].insert("ç ã é 🙂", 4);
        app.drop_files(std::slice::from_ref(&outside), 0, &ctx);
        assert_eq!(app.project.project_root.as_ref(), Some(&root));
        assert_eq!(app.active().path.as_ref(), Some(&outside));
        assert!(
            app.buffers
                .iter()
                .any(|b| b.dirty && b.rope().to_string().contains("ç ã é 🙂"))
        );
        assert!(app.pending.is_none());
    }
}

#[test]
fn project_reopens_document_tabs() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_owned();
    fs::write(root.join("main.tex"), "main").unwrap();
    let note = root.join("note.txt");
    fs::write(&note, "ç ã é 🙂").unwrap();
    let (ctx, mut app) = bare_app(Config {
        remember_project_state: true,
        enable_editor_tabs: true,
        ..plain()
    });
    app.open_folder(root.clone(), false);
    app.open_project_file(note.clone());
    draw(&ctx, &mut app, vec2(1200., 760.), vec![]);
    app.open_folder(root, false);
    assert_eq!(app.active().path.as_ref(), Some(&note));
    assert_eq!(app.buffers.len(), 2);
}

#[test]
fn welcome_offers_documents_and_recents_in_all_styles() {
    let dir = tempfile::tempdir().unwrap();
    crate::recent::add(dir.path()).unwrap();
    for style in [
        "modern_gui",
        "tui",
        "blocks",
        "code",
        "orchard",
        "studio",
        "doll",
    ] {
        let (ctx, mut app) = bare_app(Config {
            ui_style: style.into(),
            ..plain()
        });
        app.home = Some(ui::home::Home::new(ui::home::Page::Start));
        draw(&ctx, &mut app, vec2(1920., 1080.), vec![]);
        let text = draw(&ctx, &mut app, vec2(1920., 1080.), vec![]);
        assert!(text.contains("Recent projects"), "{style}");
        assert!(
            text.matches("Blank project").count() == 1 && !text.contains("New document"),
            "{style}"
        );
        assert!(
            text.contains("Show when no project is open")
                && text.contains("Always open the last project"),
            "{style}"
        );
        assert!(text.contains(dir.path().file_name().unwrap().to_str().unwrap()));
        app.action(Action::TempFile, &ctx);
        draw(&ctx, &mut app, vec2(1920., 1080.), vec![]);
        let popup = draw(&ctx, &mut app, vec2(1920., 1080.), vec![]);
        assert!(
            popup.contains("3 days")
                && popup.contains("Open temp folder")
                && popup.contains("Other"),
            "{style}: {popup}"
        );
    }
}

#[test]
fn a_blank_project_leaves_the_folder_and_asks_about_the_text() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.tex"), "ação 😀").unwrap();
    let (ctx, mut app) = bare_app(plain());
    app.open_folder(dir.path().to_owned(), false);
    app.home = Some(ui::home::Home::new(ui::home::Page::Start));
    app.buffers[0].insert("new", 4);
    app.request(Pending::Blank, &ctx);
    assert!(matches!(app.pending, Some(Pending::Blank)) && app.home.is_some());
    app.finish(Pending::Blank, &ctx);
    assert!(app.home.is_none() && app.project.project_root.is_none());
    assert!(app.buffers.len() == 1 && app.active().path.is_none() && app.active().len() == 0);
}

#[test]
fn new_document_has_no_path_and_keeps_the_previous_draft() {
    let (ctx, mut app) = bare_app(plain());
    app.buffers[0].insert("ç ã é 🙂", 4);
    app.home = Some(ui::home::Home::new(ui::home::Page::New));
    app.action(Action::New, &ctx);
    assert!(app.home.is_none() && app.project.project_root.is_none());
    assert!(app.active().path.is_none() && app.active().len() == 0);
    assert!(app.buffers[1].dirty);
    app.buffers[0].insert("new", 4);
    app.queue_autosave();
    assert!(app.saving.is_empty());
    app.request(Pending::Quit, &ctx);
    assert!(matches!(app.pending, Some(Pending::Quit)));
}

#[test]
fn narrowing_root_is_guarded_and_preserves_drafts() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("book");
    let chapter = root.join("chapter");
    fs::create_dir_all(&chapter).unwrap();
    fs::write(root.join("main.tex"), "main").unwrap();
    let (ctx, mut app) = bare_app(Config {
        remember_project_state: false,
        ..plain()
    });
    app.open_folder(root.clone(), false);
    app.buffers[0].insert("ç ã é 🙂", 4);
    app.action(Action::New, &ctx);
    app.buffers[0].insert("draft", 4);
    app.server_starting = true;
    app.project_request(Request::Root(chapter.clone()));
    assert_eq!(app.project.project_root.as_ref(), Some(&root));
    app.server_starting = false;
    app.project_request(Request::Root(chapter.clone()));
    app.project_request(Request::Root(root));
    app.project_request(Request::Root(dir.path().to_owned()));
    assert_eq!(app.project.project_root.as_ref(), Some(&chapter));
    assert!(app.project.entries.is_empty());
    assert_eq!(app.buffers.iter().filter(|b| b.dirty).count(), 2);
    assert_eq!(app.active().rope().to_string(), "draft");
}

#[test]
fn desktop_roundtrip_and_explicit_file_precedence() {
    use crate::workspace::Fit;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("book");
    let chapter = root.join("chapter");
    fs::create_dir_all(&chapter).unwrap();
    fs::write(root.join("main.tex"), "line\n".repeat(800)).unwrap();
    let external = dir.path().join("notes.txt");
    fs::write(&external, "ç ã é 🙂").unwrap();
    let asset = root.join("manual.pdf");
    fs::write(&asset, "").unwrap();
    let (_, mut app) = bare_app(Config::default());
    app.open_folder(root.clone(), false);
    app.buffers[0].scroll = [0., 540.];
    app.buffers[0].cursor = 200;
    app.tree.show_hidden = true;
    app.tree.expanded.insert(chapter.clone());
    app.config.hide_build_files = true;
    app.config.editor_font_size = 19.;
    app.viewer.open(asset.clone(), true, None);
    let pdf = app.pdf.as_mut().unwrap();
    pdf.position.fit = Fit::Manual;
    pdf.position.zoom = 1.75;
    pdf.position.page = 3;
    pdf.position.ratio = 0.35;
    pdf.position.free = true;
    let rect = Rect::from_min_size(pos2(44., 51.), vec2(1040., 700.));
    let mut viewport = egui::ViewportInfo {
        inner_rect: Some(rect),
        outer_rect: Some(rect),
        ..Default::default()
    };
    let mut window = crate::workspace::Window::default();
    window.update(&viewport);
    viewport.maximized = Some(true);
    viewport.inner_rect = Some(Rect::from_min_size(Pos2::ZERO, vec2(1920., 1080.)));
    window.update(&viewport);
    window.save().unwrap();
    let options = crate::window_options();
    assert_eq!(options.viewport.position, Some(rect.min));
    assert_eq!(options.viewport.inner_size, Some(rect.size()));
    assert_eq!(options.viewport.maximized, Some(true));
    app.save_desktop();
    let (ctx, mut next) = bare_app(Config::default());
    next.resume_desktop(None, false);
    assert_eq!(next.project.project_root, Some(root));
    assert!(
        next.tree.show_hidden
            && next.tree.expanded.contains(&chapter)
            && next.config.hide_build_files
    );
    assert_eq!(next.config.editor_font_size, 19.);
    assert_eq!(next.viewer.selected, Some(asset));
    let pdf = next.pdf.as_ref().unwrap();
    assert_eq!(
        (pdf.position.zoom, pdf.position.page, pdf.position.ratio),
        (1.75, 3, 0.35)
    );
    assert!(pdf.position.fit == Fit::Manual && pdf.position.free);
    draw(&ctx, &mut next, vec2(1040., 700.), vec![]);
    assert!((next.active().scroll[1] - 540.).abs() < 1.);
    assert_eq!(next.active().cursor, 200);
    let (_, mut explicit) = bare_app(Config::default());
    explicit.resume_desktop(Some(external.clone()), false);
    assert_eq!(explicit.active().path.as_ref(), Some(&external));
    assert!(explicit.project.project_root.is_none());
}

#[derive(Debug)]
struct Dropped(PathBuf);

impl egui::DroppedFile for Dropped {
    fn path(&self) -> &Path {
        &self.0
    }
    fn bytes(&self) -> Result<Vec<u8>, String> {
        fs::read(&self.0).map_err(|e| e.to_string())
    }
}

#[test]
fn native_drops_over_tree_and_editor_in_all_styles() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("book");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("main.tex"), "main").unwrap();
    for style in [
        "modern_gui",
        "tui",
        "blocks",
        "code",
        "orchard",
        "studio",
        "doll",
    ] {
        let (ctx, mut app) = bare_app(Config {
            ui_style: style.into(),
            show_project_tree: true,
            remember_project_state: false,
            enable_editor_tabs: true,
            ..plain()
        });
        app.open_folder(root.clone(), false);
        let size = vec2(1920., 1080.);
        draw(&ctx, &mut app, size, vec![]);
        app.buffers[0].insert("ç ã é 🙂", 4);
        for (x, name) in [(100., "outside.txt"), (850., "other.md")] {
            let path = dir.path().join(name);
            fs::write(&path, "external").unwrap();
            let mut input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                events: vec![Event::PointerMoved(pos2(x, 300.))],
                dropped_files: vec![std::sync::Arc::new(Dropped(path.clone()))],
                ..Default::default()
            };
            app.raw_input_hook(&ctx, &mut input);
            ctx.run_ui(input, |ui| app.ui(ui, &mut eframe::Frame::_new_kittest()))
                .textures_delta
                .clear();
            assert_eq!(app.active().path.as_ref(), Some(&path), "{style}");
            assert_eq!(app.project.project_root.as_ref(), Some(&root));
            assert!(
                app.buffers
                    .iter()
                    .any(|b| b.rope().to_string().contains("ç ã é 🙂"))
            );
        }
    }
}

#[test]
fn file_menu_offers_both_document_actions_in_all_styles() {
    for style in [
        "modern_gui",
        "tui",
        "blocks",
        "code",
        "orchard",
        "studio",
        "doll",
    ] {
        let (ctx, app) = bare_app(Config {
            ui_style: style.into(),
            ..plain()
        });
        ui::widgets::sync_style(&ctx, &app.config);
        ui::menu_bar::open_first(&ctx);
        let frame = || {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1920., 1080.))),
                    ..Default::default()
                },
                |ui| {
                    ui::menu_bar::show(
                        ui,
                        &app.strings,
                        &app.config,
                        &app.bindings,
                        None,
                        false,
                        false,
                        (false, false),
                        &app.collaboration,
                        Format::Plain,
                    );
                },
            );
            out.textures_delta.clear();
            out
        };
        frame();
        let output = frame();
        for label in ["New document", "Create temp file"] {
            assert!(
                output.shapes.iter().any(
                    |s| matches!(&s.shape,egui::Shape::Text(t) if t.galley.text().contains(label))
                ),
                "{style} {label}"
            );
        }
    }
}

#[test]
fn creating_a_temporary_document_preserves_a_dirty_project() {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("main.tex"), "main").unwrap();
    let (ctx, mut app) = bare_app(Config {
        remember_project_state: false,
        ..plain()
    });
    app.open_folder(root.path().into(), false);
    app.buffers[0].insert("draft", 4);
    app.action(Action::TempFile, &ctx);
    let size = vec2(900., 640.);
    for _ in 0..2 {
        draw(&ctx, &mut app, size, vec![]);
    }
    let name = format!(
        "ç ã é 🙂-{}",
        root.path().file_name().unwrap().to_string_lossy()
    );
    assert!(ctx.memory(|m| m.has_focus(Id::new("temp_name"))));
    draw(&ctx, &mut app, size, vec![Event::Text(name.clone())]);
    draw(
        &ctx,
        &mut app,
        size,
        vec![Event::Key {
            key: Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::default(),
        }],
    );
    let path = crate::temporary::folder()
        .unwrap()
        .join(format!("{name}.tex"));
    assert_eq!(app.active().path.as_ref(), Some(&path));
    assert!(
        app.buffers
            .iter()
            .any(|b| b.dirty && b.rope().to_string().contains("draft"))
    );
    assert!(crate::temporary::recent().contains(&path));
    assert_eq!(app.project.project_root.as_deref(), Some(root.path()));
}
