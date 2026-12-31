//! Search, the windows that reopen a piece and the suggestion of the AI, on the screen.
use super::*;
use crate::editor::keymap::Tool;

const STYLES: [&str; 7] = [
    "modern_gui",
    "tui",
    "blocks",
    "code",
    "orchard",
    "studio",
    "doll",
];

/// A word that does not fit beside the cursor goes to the next row, and never over the
/// line that is being written.
#[test]
fn a_wrapped_suggestion_never_covers_the_line() {
    let size = vec2(1000., 700.);
    for style in STYLES {
        let (ctx, mut app) = bare_app(Config {
            ui_style: style.into(),
            word_wrap: true,
            modules: Modules::ALL,
            ghost_text_enabled: true,
            show_project_tree: false,
            ..plain()
        });
        app.home = None;
        app.focus_editor = true;
        // At some of these lengths the first word does not fit.
        for count in 0..60 {
            let line = format!("ção {}", "a".repeat(20 + count * 2));
            app.buffers[0] = DocumentBuffer::new(None, BufferKind::Document, &line);
            app.buffers[0].move_to(line.chars().count(), false);
            for _ in 0..2 {
                draw(&ctx, &mut app, size, vec![]);
            }
            let ghost = "extraordinariamente longa 🙂 e outra";
            let copilot = app.copilot.as_mut().unwrap();
            copilot.suggest(&app.buffers[0], ghost);
            let out = frame_output(&ctx, &mut app, size, vec![]);
            let text = |wanted: &str| {
                out.shapes.iter().find_map(|s| match &s.shape {
                    egui::Shape::Text(t) if t.galley.text() == wanted => Some(t.clone()),
                    _ => None,
                })
            };
            let ghost = text(ghost).unwrap_or_else(|| panic!("{style}: no suggestion"));
            let line = text(&line).unwrap();
            let row = line.galley.rows.last().unwrap().rect();
            let row = row.translate(line.pos.to_vec2());
            for part in &ghost.galley.rows {
                let part = part.rect().translate(ghost.pos.to_vec2());
                let is_over = part.width() > 0.
                    && part.top() < row.bottom() - 1.
                    && part.left() < row.right() - 1.;
                // The first row starts beside the cursor, after its own margin.
                let is_beside = part.right() > row.right();
                assert!(!is_over || is_beside, "{style} {count}: {part:?} {row:?}");
            }
        }
    }
}

#[test]
fn both_searches_have_the_two_buttons_in_every_style() {
    let size = vec2(1000., 700.);
    for style in STYLES {
        let (ctx, mut app) = bare_app(Config {
            ui_style: style.into(),
            ..plain()
        });
        app.home = None;
        app.buffers[0] = DocumentBuffer::new(None, BufferKind::Document, "diário");
        for action in [Action::Find, Action::Quick] {
            app.find = None;
            app.action(action, &ctx);
            draw(&ctx, &mut app, size, vec![]);
            let out = frame_output(&ctx, &mut app, size, vec![]);
            for label in ["Aa", "Áá"] {
                let is_shown = out.shapes.iter().any(|s| match &s.shape {
                    egui::Shape::Text(t) => {
                        t.galley.text().contains(label)
                            && s.clip_rect.contains(t.pos + t.galley.size() * 0.5)
                    }
                    _ => false,
                });
                assert!(is_shown, "{style} {action:?} {label}");
            }
        }
    }
}

/// The cursor is enough: the piece opens, and what comes back takes its place.
#[test]
fn a_formula_and_a_matrix_open_again_in_every_format() {
    for (name, text, word, tool, selected) in [
        (
            "a.typ",
            "Ação 🙂 $ x/2 $ <eq:a> fim",
            "/2",
            Tool::Equation,
            "$ x/2 $ <eq:a>",
        ),
        ("a.md", "Ação 🙂 $x^2$ fim", "^2", Tool::Equation, "$x^2$"),
        (
            "a.typ",
            "é $ mat(1, 2; 3, 4) $",
            ", 2",
            Tool::Equation,
            "mat(1, 2; 3, 4)",
        ),
        (
            "a.md",
            "é $\\begin{pmatrix} 1 & 2 \\end{pmatrix}$ fim",
            "1 &",
            Tool::Equation,
            "\\begin{pmatrix} 1 & 2 \\end{pmatrix}",
        ),
    ] {
        let (ctx, mut app) = bare_app(Config {
            modules: Modules::ALL,
            ..plain()
        });
        let mut buffer = DocumentBuffer::new(Some(name.into()), BufferKind::Document, text);
        buffer.move_to(text[..text.find(word).unwrap()].chars().count(), false);
        app.buffers[0] = buffer;
        app.open_tool(tool, &ctx);
        assert!(app.tools.panel.is_some(), "{text}");
        let active = app.active();
        assert_eq!(active.rope().slice(active.selected()).to_string(), selected);
    }
    // A matrix stays in the same line, inside the marks of its formula.
    let (_, mut app) = bare_app(plain());
    let text = "é $\\begin{pmatrix} 1 \\end{pmatrix}$ fim";
    app.buffers[0] = DocumentBuffer::new(Some("a.md".into()), BufferKind::Document, text);
    app.buffers[0].move_to(3, false);
    app.buffers[0].move_to(text.chars().count() - 5, true);
    app.insert(crate::ui::tools::Insertion {
        text: "\\begin{pmatrix}\n  2\n\\end{pmatrix}".into(),
        is_math: true,
        ..Default::default()
    });
    let written = app.active().rope().to_string();
    assert_eq!(written, "é $\\begin{pmatrix}\n  2\n\\end{pmatrix}$ fim");
    // What the window would lose stays as it is, with the reason.
    let (ctx, mut app) = bare_app(plain());
    app.buffers[0] = DocumentBuffer::new(Some("a.typ".into()), BufferKind::Document, "$ #x + 1 $");
    app.buffers[0].move_to(4, false);
    app.open_tool(Tool::Equation, &ctx);
    assert!(app.tools.panel.is_none() && app.notices.is_some());
}

/// Only who lets the text around the cursor go also sends what the document is about.
#[test]
fn the_document_is_told_to_the_ai_only_when_allowed() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("a.md");
    let text = "# Maré\n\nUm texto.\n";
    std::fs::write(&path, text).unwrap();
    for is_allowed in [true, false] {
        let (ctx, mut app) = bare_app(Config {
            modules: Modules::default().with(Module::Ai, true),
            ghost_text_enabled: true,
            ai_include_active_context: is_allowed,
            ..plain()
        });
        app.buffers[0] = DocumentBuffer::new(Some(path.clone()), BufferKind::Document, text);
        app.read_project(&ctx);
        let start = std::time::Instant::now();
        while app.tools.is_reading() && start.elapsed().as_secs() < 20 {
            app.poll_names();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(!app.tools.is_reading());
        let expected = if is_allowed { "Titles:\n- Maré" } else { "" };
        assert_eq!(app.tools.brief.about(Some(&path)), expected);
    }
}

/// What one wants to write goes to the document in its own language, with its package.
#[test]
fn the_writing_helper_inserts_what_was_asked() {
    for (file, text, query, expected) in [
        (
            "a.tex",
            "\\documentclass{article}\r\n\\begin{document}\r\nAção 🙂\r\n\\end{document}\r\n",
            "uma equação em cima da outra",
            "Ação 🙂\r\n\\begin{align}\r\n  a &= b + c \\\\\r\n    &= d\r\n\\end{align}\r\n\\end{document}",
        ),
        ("a.typ", "Ação 🙂 ", "fraction", "Ação 🙂 $frac(a, b)$"),
        ("a.md", "Ação 🙂", "footnote", "Ação 🙂^[Note]"),
    ] {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(file);
        fs::write(&path, text).unwrap();
        let (ctx, mut app) = bare_app(Config::default());
        app.home = None;
        assert!(app.open_project_file(path));
        let at = text.chars().take_while(|c| *c != '🙂').count() + 1;
        app.buffers[0].move_to(if file == "a.typ" { at + 1 } else { at }, false);
        app.action(Action::Tool(Tool::Helper), &ctx);
        let size = vec2(1100., 760.);
        draw(&ctx, &mut app, size, vec![]);
        draw(&ctx, &mut app, size, vec![Event::Text(query.into())]);
        let enter = Event::Key {
            key: egui::Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        draw(&ctx, &mut app, size, vec![enter]);
        let now = app.active().rope().to_string();
        assert!(now.contains(expected), "{now}");
        assert_eq!(now.contains("\\usepackage{amsmath}"), file == "a.tex");
        assert!(app.tools.panel.is_none());
    }
}
