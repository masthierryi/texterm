//! Compare the editor's caret and source offsets with the rows actually painted by egui.
//! Feed keys and clicks through whole frames, including the two sides of a soft break.
use super::*;
use crate::config::PageView;

const STYLES: [&str; 7] = [
    "modern_gui",
    "tui",
    "blocks",
    "code",
    "orchard",
    "studio",
    "doll",
];
const SIZE: egui::Vec2 = vec2(1200., 760.);
const INK: [u8; 4] = [17, 231, 129, 255];

fn editor(style: &str, page: PageView, vim: bool, text: &str) -> (Context, Texterm) {
    let (ctx, mut app) = bare_app(Config {
        ui_style: style.into(),
        word_wrap: page != PageView::Single,
        page_view: page,
        inline_preview: page != PageView::Off,
        fast_render_enabled: true,
        editor_mode: if vim { "vim" } else { "standard" }.into(),
        cursor_color: Some(INK),
        cursor_blink: false,
        ..plain()
    });
    app.home = None;
    app.buffers[0] = DocumentBuffer::new(None, BufferKind::Document, text);
    app.focus_editor = true;
    for _ in 0..3 {
        frame_output(&ctx, &mut app, SIZE, vec![]);
    }
    assert_eq!(app.page_view(), page);
    (ctx, app)
}

fn source(out: &egui::FullOutput) -> &egui::epaint::TextShape {
    out.shapes
        .iter()
        .find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text().contains("ç ã é 🙂") => Some(t),
            _ => None,
        })
        .unwrap()
}

fn caret(out: &egui::FullOutput) -> Pos2 {
    out.shapes
        .iter()
        .find_map(|s| match &s.shape {
            egui::Shape::Rect(r) if r.fill.to_array() == INK => Some(r.rect.left_center()),
            _ => None,
        })
        .expect("painted caret")
}

fn start(g: &egui::Galley, row: usize) -> usize {
    g.rows[..row]
        .iter()
        .map(|r| usize::from(r.char_count_including_newline()))
        .sum()
}

#[test]
fn home_end_select_the_whole_visual_row() {
    for style in STYLES {
        let text = "  ç ã é 🙂 palavra ".repeat(35);
        let (ctx, mut app) = editor(style, PageView::Off, false, &text);
        let out = frame_output(&ctx, &mut app, SIZE, vec![]);
        let t = source(&out);
        let (first, end) = (start(&t.galley, 1), start(&t.galley, 2));
        app.buffers[0].move_to(first + 3, false);
        for (key, shift, at) in [
            (Key::End, false, end),
            (Key::End, false, end),
            (Key::Home, true, first),
            (Key::Home, false, first),
            (Key::End, true, end),
        ] {
            let event = pressed(
                key,
                Modifiers {
                    shift,
                    ..Default::default()
                },
            );
            let out = frame_output(&ctx, &mut app, SIZE, vec![event]);
            assert_eq!(app.active().cursor, at, "{style} {key:?}");
            assert_eq!(
                app.active().selected(),
                if shift { first..end } else { at..at }
            );
            let row = t.galley.rows[1].rect().translate(t.pos.to_vec2());
            assert_eq!(caret(&out).y, row.center().y);
        }
    }
}

#[test]
fn arrows_cross_every_row_between_empty_lines() {
    for style in STYLES {
        let text = format!("\n{}\n", "ç ã é 🙂 palavra ".repeat(31));
        let (ctx, mut app) = editor(style, PageView::Off, false, &text);
        let out = frame_output(&ctx, &mut app, SIZE, vec![]);
        let t = source(&out);
        let last = t.galley.rows.len() - 1;
        assert!(last >= 5);
        let down = (1..=last).map(|i| (i, Key::ArrowDown));
        let up = (0..last).rev().map(|i| (i, Key::ArrowUp));
        for (i, key) in down.chain(up) {
            let out = frame_output(&ctx, &mut app, SIZE, tapped(&[key]));
            assert_eq!(
                app.active().cursor,
                start(&t.galley, i),
                "{style} {key:?} row {i}"
            );
            assert_eq!(caret(&out).y, t.pos.y + t.galley.rows[i].rect().center().y);
        }
        let end = start(&t.galley, last - 1);
        app.buffers[0].move_to(end + 2, false);
        let keys = tapped(&[Key::ArrowDown, Key::Home, Key::ArrowUp]);
        frame_output(&ctx, &mut app, SIZE, keys);
        assert_eq!(app.active().cursor, end, "{style} Home on an empty line");
    }
}

#[test]
fn visual_motion_properties_over_widths_and_line_endings() {
    for newline in ["\n", "\r\n"] {
        for (width, word) in [
            (470., "ç ã é 🙂 "),
            (611., "abc🙂éçã"),
            (934., "é x palavra ç 🙂 ã "),
        ] {
            let paragraph = word.repeat(29);
            let text = [paragraph.as_str(), "", "é", "", &paragraph, ""].join(newline);
            let (ctx, mut app) = bare_app(Config {
                word_wrap: true,
                inline_preview: false,
                ..plain()
            });
            app.buffers[0] = DocumentBuffer::new(None, BufferKind::Document, &text);
            let size = vec2(width, 760.);
            for _ in 0..2 {
                frame_output(&ctx, &mut app, size, vec![]);
            }
            let g = app.rows.as_ref().unwrap().galley.clone();
            let middle = g.rows.iter().position(|r| r.ends_with_newline).unwrap() + 1;
            assert!(middle > 1);
            let step = |app: &mut Texterm, key| {
                assert!(
                    app.move_on_screen(&pressed(key, Modifiers::NONE)),
                    "{key:?} at {} ({width}, {newline:?})",
                    app.active().cursor
                );
            };
            // Every column must survive the trip through a short row and two empty rows.
            for column in 0..usize::from(g.rows[0].char_count_excluding_newline()) {
                app.buffers[0].move_to(0, false);
                step(&mut app, Key::Home);
                app.buffers[0].move_to(column, false);
                for _ in 0..middle + 3 {
                    step(&mut app, Key::ArrowDown);
                }
                assert_eq!(app.active().cursor, start(&g, middle + 3) + column);
                for _ in 0..middle + 3 {
                    step(&mut app, Key::ArrowUp);
                }
                assert_eq!(app.active().cursor, column);
            }
            // The two sides of each break have one offset but different Home and End.
            for i in 0..middle - 1 {
                app.buffers[0].move_to(start(&g, i) + 1, false);
                step(&mut app, Key::End);
                assert_eq!(app.active().cursor, start(&g, i + 1));
                step(&mut app, Key::Home);
                assert_eq!(app.active().cursor, start(&g, i));
                step(&mut app, Key::ArrowDown);
                step(&mut app, Key::Home);
                assert_eq!(app.active().cursor, start(&g, i + 1));
            }
        }
    }
}

#[test]
fn fast_source_clicks_follow_the_painted_row() {
    for style in STYLES {
        for page in [PageView::Beside, PageView::Single] {
            let text = "ç ã é 🙂 palavra ".repeat(32);
            let (ctx, mut app) = editor(style, page, false, &text);
            let out = frame_output(&ctx, &mut app, SIZE, vec![]);
            let t = source(&out);
            let end = usize::from(t.galley.rows[1].char_count_excluding_newline());
            for (i, col) in [(2, 7), (1, 0), (1, end), (2, 0), (3, 3)] {
                let row = &t.galley.rows[i];
                let at = t.pos + vec2(row.pos.x + row.x_offset(col.into()), row.rect().center().y);
                assert!(app.editor_rect.contains(at));
                for pressed in [true, false] {
                    let button = Event::PointerButton {
                        pos: at,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    };
                    frame_output(&ctx, &mut app, SIZE, vec![Event::PointerMoved(at), button]);
                }
                let out = frame_output(&ctx, &mut app, SIZE, vec![]);
                assert_eq!(
                    app.active().cursor,
                    start(&t.galley, i) + col,
                    "{style} {page:?} {at:?}"
                );
                assert!(
                    caret(&out).distance(at) < 1.1,
                    "{style} {page:?} {at:?} {:?}",
                    caret(&out)
                );
            }
            frame_output(&ctx, &mut app, SIZE, tapped(&[Key::Home, Key::ArrowUp]));
            assert_eq!(app.active().cursor, start(&t.galley, 2), "{style} {page:?}");
        }
    }
}

#[test]
fn vim_opens_above_and_below_the_whole_wrapped_line() {
    for style in STYLES {
        for command in ["o", "O"] {
            let line = format!("  {}", "ç ã é 🙂 palavra ".repeat(31));
            let text = format!("before\r\n{line}\r\nafter");
            let (ctx, mut app) = editor(style, PageView::Off, true, &text);
            let out = frame_output(&ctx, &mut app, SIZE, vec![]);
            let g = &source(&out).galley;
            app.buffers[0].move_to(start(g, 1) + 2, false);
            frame_output(&ctx, &mut app, SIZE, vec![Event::Text("2gj".into())]);
            assert_eq!(app.active().cursor, start(g, 3) + 2);
            let shift = if command == "O" {
                Modifiers::SHIFT
            } else {
                Modifiers::NONE
            };
            let input = vec![pressed(Key::O, shift), Event::Text(command.into())];
            let out = frame_output(&ctx, &mut app, SIZE, input);
            let b = app.active();
            assert_eq!(app.vim.mode, VimMode::Insert);
            assert_eq!(
                (b.line(), b.column()),
                (if command == "o" { 2 } else { 1 }, 2)
            );
            let t = source(&out);
            let row = if command == "o" {
                t.galley.rows.len() - 2
            } else {
                1
            };
            assert_eq!(
                caret(&out).y,
                t.pos.y + t.galley.rows[row].rect().center().y
            );
            frame_output(&ctx, &mut app, SIZE, vec![Event::Text("x".into())]);
            let middle = if command == "o" {
                format!("{line}\r\n  x")
            } else {
                format!("  x\r\n{line}")
            };
            assert_eq!(*app.active().rope(), format!("before\r\n{middle}\r\nafter"));
        }
    }
}

#[test]
fn vim_reveals_both_open_lines_when_the_paragraph_is_taller_than_the_editor() {
    let line = "ç ã é 🙂 palavra ".repeat(510);
    for command in ["o", "O"] {
        let (ctx, mut app) = editor("tui", PageView::Off, true, &line);
        app.buffers[0].move_to(line.chars().count() / 2, false);
        app.reveal_cursor = true;
        for _ in 0..3 {
            frame_output(&ctx, &mut app, SIZE, vec![]);
        }
        frame_output(&ctx, &mut app, SIZE, vec![Event::Text(command.into())]);
        frame_output(&ctx, &mut app, SIZE, vec![]);
        let out = frame_output(&ctx, &mut app, SIZE, vec![]);
        assert!(
            app.editor_rect.contains(caret(&out)),
            "{command} {:?} {:?}",
            app.editor_rect,
            caret(&out)
        );
        assert_eq!(app.active().line(), usize::from(command == "o"));
    }
}

#[test]
fn vim_distinguishes_logical_and_visual_motion() {
    for style in STYLES {
        let text = format!("{}\nnext", "ç ã é 🙂 palavra ".repeat(31));
        let (ctx, mut app) = editor(style, PageView::Off, true, &text);
        let out = frame_output(&ctx, &mut app, SIZE, vec![]);
        let g = &source(&out).galley;
        let next = start(g, g.rows.len() - 1);
        for (motion, target) in [
            ("j", next),
            ("k", 0),
            ("gj", start(g, 1)),
            ("2gj", start(g, 3)),
            ("gk", start(g, 2)),
        ] {
            for ch in motion.chars() {
                frame_output(&ctx, &mut app, SIZE, vec![Event::Text(ch.to_string())]);
            }
            assert_eq!(app.active().cursor, target, "{style} {motion}");
        }
        frame_output(&ctx, &mut app, SIZE, vec![Event::Text("vgk".into())]);
        assert_eq!(app.active().selected(), start(g, 1)..start(g, 2));
        frame_output(&ctx, &mut app, SIZE, tapped(&[Key::Escape, Key::ArrowDown]));
        assert_eq!(app.active().cursor, start(g, 2));
        assert!(app.active().selected().is_empty());
    }
}
