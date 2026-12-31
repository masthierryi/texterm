//! Exercise Vim from editor events through the status bar and platform clipboard.
use super::*;

#[test]
fn vim_frames_across_styles() {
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
            word_wrap: true,
            editor_mode: "vim".into(),
            ..plain()
        });
        app.home = None;
        let line = "ç ã é 🙂 abc ".repeat(40);
        app.buffers[0] = DocumentBuffer::new(
            None,
            BufferKind::Document,
            &format!("{line}\n{}", "next\n".repeat(100)),
        );
        app.focus_editor = true;
        let size = vec2(1200., 760.);
        for _ in 0..3 {
            frame_output(&ctx, &mut app, size, vec![]);
        }
        let normal = app.mode_name();
        for (ch, mode) in [
            ("i", VimMode::Insert),
            ("v", VimMode::Visual),
            (":", VimMode::Command),
        ] {
            frame_output(&ctx, &mut app, size, vec![Event::Text(ch.into())]);
            assert_eq!(app.vim.mode, mode, "{style}");
            assert_ne!(app.mode_name(), normal);
            frame_output(&ctx, &mut app, size, tapped(&[Key::Escape]));
            assert_eq!(app.mode_name(), normal);
        }
        let out = frame_output(&ctx, &mut app, size, vec![Event::Text("yy".into())]);
        assert!(
            out.platform_output.commands.iter().any(
                |c| matches!(c,egui::OutputCommand::CopyText(t) if t.trim_end()==line.trim_end())
            ),
            "{style}"
        );
        frame_output(&ctx, &mut app, size, vec![Event::Text("dd".into())]);
        assert_eq!(app.active().rope().line(0), "next\n");
        frame_output(
            &ctx,
            &mut app,
            size,
            vec![pressed(Key::V, Modifiers::CTRL), Event::Text("jl".into())],
        );
        assert_eq!(app.vim.mode, VimMode::Visual);
        frame_output(&ctx, &mut app, size, vec![pressed(Key::F, Modifiers::CTRL)]);
        assert!(app.find.is_none() && app.active().line() > 1);
        frame_output(&ctx, &mut app, size, tapped(&[Key::Escape]));
        frame_output(
            &ctx,
            &mut app,
            size,
            vec![
                Event::Text(":q".into()),
                pressed(Key::Enter, Modifiers::NONE),
            ],
        );
        assert!(matches!(app.pending, Some(Pending::CloseBuffer)));
    }
}

/// `:wq` writes the file and leaves it; without a place to save, the text stays.
#[test]
fn save_and_close() {
    let folder = tempfile::tempdir().unwrap();
    let main = folder.path().join("main.tex");
    fs::write(&main, "ação\n").unwrap();
    let (ctx, mut app) = bare_app(Config {
        editor_mode: "vim".into(),
        ..Config::default()
    });
    app.home = None;
    assert!(app.open_project_file(main.clone()));
    app.buffers[0].replace(0..0, "🙂 ");
    app.action(Action::SaveAndClose, &ctx);
    assert_eq!(fs::read_to_string(&main).unwrap(), "🙂 ação\n");
    assert!(app.active().path.is_none() && app.pending.is_none());

    app.buffers[0].replace(0..0, "é");
    app.action(Action::SaveAndClose, &ctx);
    assert_eq!(app.active().rope().to_string(), "é");
}
