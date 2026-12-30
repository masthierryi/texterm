//! Send multi-cursor shortcuts to each style and verify the shared edit and undo.
use super::*;

#[test]
fn multiple_carets_in_all_styles() {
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
            editor_mode: "standard".into(),
            ..plain()
        });
        app.home = None;
        app.buffers[0] = DocumentBuffer::new(None, BufferKind::Document, "ç ã\r\né 🙂");
        app.focus_editor = true;
        let size = vec2(1200., 760.);
        for _ in 0..3 {
            frame_output(&ctx, &mut app, size, vec![]);
        }
        frame_output(
            &ctx,
            &mut app,
            size,
            vec![pressed(Key::ArrowDown, Modifiers::CTRL | Modifiers::ALT)],
        );
        frame_output(&ctx, &mut app, size, vec![Event::Text("🙂".into())]);
        assert_eq!(
            app.active().rope().to_string(),
            "🙂ç ã\r\n🙂é 🙂",
            "{style}"
        );
        app.buffers[0].undo();
        let out = frame_output(&ctx, &mut app, size, vec![]);
        let source = out
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text().contains("ç ã") => Some(t),
                _ => None,
            })
            .unwrap();
        let point = |at| {
            source.pos
                + source
                    .galley
                    .pos_from_cursor(egui::text::CCursor::new(at))
                    .left_center()
                    .to_vec2()
        };
        let gesture = |app: &mut Texterm, shift: bool, a, z| {
            let modifiers = Modifiers {
                alt: true,
                shift,
                ..Default::default()
            };
            for (at, action) in [(a, Some(true)), (z, None), (z, Some(false))] {
                let pos = point(at);
                let mut events = vec![Event::ModifiersChanged(modifiers), Event::PointerMoved(pos)];
                if let Some(pressed) = action {
                    events.push(Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers,
                    });
                }
                frame_output(&ctx, app, size, events);
            }
        };
        gesture(&mut app, false, 2, 2);
        assert_eq!(app.active().secondary, vec![2..2], "{style}");
        assert_eq!(app.active().cursor, 0);
        gesture(&mut app, true, 1, 7);
        assert_eq!(app.active().secondary, vec![1..2], "{style}");
        assert_eq!(app.active().selected(), 6..7);

        assert_eq!(app.active().rope().to_string(), "ç ã\r\né 🙂");
    }
}
