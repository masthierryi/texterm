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

/// The helper inserts the selected language and its dependency instructions.
#[test]
fn the_writing_helper_inserts_what_was_asked() {
    for (file, text, query, expected) in [
        (
            "a.tex",
            "\\documentclass{article}\r\n\\begin{document}\r\nAção 🙂\r\n\\end{document}\r\n",
            "uma equação em cima da outra",
            "\\begin{align}\r\n  a &= b + c \\\\\r\n    &= d\r\n\\end{align}\r\n\\end{document}",
        ),
        ("a.typ", "Ação 🙂 ", "fraction", "Ação 🙂 $frac(a, b)$"),
        ("a.md", "Ação 🙂", "footnote", "^[Note]"),
    ] {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(file);
        fs::write(&path, text).unwrap();
        let (ctx, mut app) = bare_app(Config::default());
        app.home = None;
        assert!(app.open_project_file(path));
        let at = text.chars().take_while(|c| *c != '🙂').count() + 1;
        app.buffers[0].move_to(if file == "a.typ" { at + 1 } else { at }, false);
        app.action(Action::WritingHelper, &ctx);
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

#[test]
fn helper_selects_with_the_arrow_keys() {
    let (ctx, mut app) = bare_app(Config::default());
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("a.tex");
    fs::write(
        &path,
        "\\documentclass{article}\n\\begin{document}\n\\end{document}\n",
    )
    .unwrap();
    assert!(app.open_project_file(path));
    app.action(Action::WritingHelper, &ctx);
    let size = vec2(1100., 760.);
    draw(&ctx, &mut app, size, vec![]);
    draw(
        &ctx,
        &mut app,
        size,
        vec![Event::Text("figure in code".into())],
    );
    let key = |key| Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    draw(&ctx, &mut app, size, vec![key(egui::Key::ArrowDown)]);
    draw(&ctx, &mut app, size, vec![key(egui::Key::Enter)]);
    let text = app.active().rope().to_string();
    assert!(text.contains("\\begin{tikzpicture}"), "{text}");
    assert!(
        text.contains("% \\usepackage{tikz} % add this to the preamble\n\\begin{tikzpicture}"),
        "{text}"
    );
}

#[test]
fn typst_dependencies_are_included_without_editing_existing_imports() {
    let (_, mut app) = bare_app(Config::default());
    let source = "#import \"@preview/cetz:0.3.0\" as drawing\nç ã é 🙂\n";
    app.buffers[0] = DocumentBuffer::new(Some("a.typ".into()), BufferKind::Document, source);
    app.buffers[0].move_to(source.chars().count(), false);
    app.insert(crate::ui::tools::Insertion {
        text: "#cetz.canvas({})".into(),
        imports: vec!["@preview/cetz:0.3.1"],
        format: Some(Format::Typst),
        ..Default::default()
    });
    let text = app.active().rope().to_string();
    assert!(text.starts_with(source), "{text}");
    assert!(
        text.contains(
            "// #import \"@preview/cetz:0.3.1\" // add this to the document preamble\n#cetz.canvas({})"
        ),
        "{text}"
    );
}

#[test]
fn helper_fields_follow_dependency_notes_and_mirror_edits() {
    let (_, mut app) = bare_app(Config::default());
    let source = "\\documentclass{article}\n\\begin{document}\nç ã é 🙂\n";
    app.buffers[0] = DocumentBuffer::new(Some("a.tex".into()), BufferKind::Document, source);
    app.buffers[0].move_to(source.chars().count(), false);
    app.insert(crate::ui::tools::Insertion {
        template: Some("${1:x} + ${2:y} = $1$0".into()),
        packages: vec!["amsmath"],
        format: Some(Format::Latex),
        ..Default::default()
    });
    let selected = app.active().selected();
    assert_eq!(app.active().rope().slice(selected.clone()).to_string(), "x");
    app.buffers[0].replace(selected, "ação🙂");
    assert!(app.snippet_tab());
    let selected = app.active().selected();
    assert_eq!(app.active().rope().slice(selected).to_string(), "y");
    let text = app.active().rope().to_string();
    assert!(text.starts_with(source), "{text}");
    assert!(text.contains("% \\usepackage{amsmath} % add this to the preamble\n"));
    assert_eq!(text.matches("ação🙂").count(), 2, "{text}");
}

#[test]
fn dependency_notes_do_not_require_a_document_preamble() {
    let (_, mut app) = bare_app(Config::default());
    app.buffers[0] = DocumentBuffer::new(Some("a.tex".into()), BufferKind::Document, "text\n");
    app.buffers[0].move_to(5, false);
    app.insert(crate::ui::tools::Insertion {
        text: "example".into(),
        packages: vec!["amsmath", "graphicx"],
        format: Some(Format::Latex),
        ..Default::default()
    });
    let text = app.active().rope().to_string();
    assert_eq!(
        text,
        "text\n% \\usepackage{amsmath} % add this to the preamble\n% \\usepackage{graphicx} % add this to the preamble\nexample"
    );
    assert!(app.notices.is_none());
}

#[test]
fn helper_keeps_a_markdown_formula_whole_and_closes_the_completion() {
    let (_, mut app) = bare_app(Config::default());
    let source = "é 🙂 $x + $";
    app.buffers[0] = DocumentBuffer::new(Some("a.md".into()), BufferKind::Document, source);
    app.buffers[0].move_to(source.chars().count() - 1, false);
    let mut typed = DocumentBuffer::new(None, BufferKind::Document, "\\begin{ali");
    typed.move_to(typed.len(), false);
    app.completion = crate::editor::autocomplete::Completion::environment(&typed);
    assert!(app.completion.is_some());
    app.insert(crate::ui::tools::Insertion {
        template: Some("\\frac{${1:a}}{${2:b}}$0".into()),
        format: Some(Format::Markdown),
        renderer: "math",
        is_math: true,
        ..Default::default()
    });
    assert_eq!(app.active().rope().to_string(), "é 🙂 $x + \\frac{a}{b}$");
    assert!(app.completion.is_none());
}

#[test]
fn explicit_package_action_still_preserves_grouped_packages() {
    let (_, mut app) = bare_app(Config::default());
    let source =
        "\\documentclass{article}\n\\usepackage[demo]{graphicx, booktabs}\n\\begin{document}\n";
    app.buffers[0] = DocumentBuffer::new(Some("a.tex".into()), BufferKind::Document, source);
    app.require_package("booktabs");
    assert_eq!(app.active().rope().to_string(), source);
}

#[test]
fn cheatsheets_keep_their_size_when_searching() {
    for size in [vec2(1100., 760.), vec2(700., 480.)] {
        let (ctx, mut app) = bare_app(Config::default());
        app.action(Action::WritingHelper, &ctx);
        for _ in 0..3 {
            draw(&ctx, &mut app, size, vec![]);
        }
        let rect = || ctx.memory(|m| m.area_rect(egui::Id::new("cheatsheets")).unwrap());
        let before = rect();
        let labels = draw(
            &ctx,
            &mut app,
            size,
            vec![Event::Text("no matching intent xyz".into())],
        );
        for label in [
            app.strings.snippets_tab.as_str(),
            app.strings.keybindings_tab.as_str(),
            app.strings.interface_pdf_tab.as_str(),
            crate::i18n::tr("Writing helper"),
        ] {
            assert!(labels.contains(label), "{label}: {labels}");
        }
        for _ in 0..3 {
            draw(&ctx, &mut app, size, vec![]);
        }
        let after = rect();
        assert!(
            (before.size() - after.size()).length() < 2.,
            "{before:?} {after:?}"
        );
        assert!((after.width() - after.height()).abs() < 30., "{after:?}");
        app.action(Action::KeyRef, &ctx);
        for _ in 0..3 {
            draw(&ctx, &mut app, size, vec![]);
        }
        let other = rect();
        assert!(
            (before.size() - other.size()).length() < 2.,
            "{before:?} {other:?}"
        );
    }
}

fn label_position(output: &egui::FullOutput, label: &str) -> Pos2 {
    fn positions(shape: &egui::Shape, label: &str, found: &mut Vec<Pos2>) {
        match shape {
            egui::Shape::Text(text) if text.galley.text() == label => {
                found.push(text.pos + text.galley.size() * 0.5);
            }
            egui::Shape::Vec(shapes) => {
                for shape in shapes {
                    positions(shape, label, found);
                }
            }
            _ => {}
        }
    }
    let mut found = Vec::new();
    for shape in &output.shapes {
        let mut points = Vec::new();
        positions(&shape.shape, label, &mut points);
        found.extend(
            points
                .into_iter()
                .filter(|point| shape.clip_rect.contains(*point)),
        );
    }
    found
        .into_iter()
        .min_by(|a, b| a.y.total_cmp(&b.y))
        .unwrap_or_else(|| panic!("Missing {label}"))
}

pub(super) fn click_label(
    ctx: &Context,
    app: &mut Texterm,
    size: egui::Vec2,
    label: &str,
) -> egui::FullOutput {
    let output = frame_output(ctx, app, size, vec![]);
    let pos = label_position(&output, label);
    let button = |pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    frame_output(ctx, app, size, vec![Event::PointerMoved(pos), button(true)]);
    frame_output(ctx, app, size, vec![button(false)])
}

#[test]
fn helper_copies_selected_format_and_opens_package_documentation() {
    let (ctx, mut app) = bare_app(Config::default());
    let size = vec2(1200., 900.);
    app.action(Action::WritingHelper, &ctx);
    for _ in 0..3 {
        frame_output(&ctx, &mut app, size, vec![]);
    }
    // Two packages open two pages with one button.
    let subfigure = Event::Text("subfigure".into());
    frame_output(&ctx, &mut app, size, vec![subfigure]);
    let output = click_label(&ctx, &mut app, size, "CTAN docs");
    let commands = output.platform_output.commands.iter();
    let opened: Vec<_> = commands
        .filter_map(|command| match command {
            egui::OutputCommand::OpenUrl(open) => Some(open.url.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(
        opened,
        [
            "https://ctan.org/pkg/graphicx",
            "https://ctan.org/pkg/subcaption"
        ]
    );
    click_label(&ctx, &mut app, size, "LaTeX");
    click_label(&ctx, &mut app, size, "Typst");
    let output = click_label(&ctx, &mut app, size, "Copy");
    assert!(output.platform_output.commands.iter().any(|command| matches!(
        command, egui::OutputCommand::CopyText(text) if text.contains("grid(") && !text.contains('□')
    )));
    assert_eq!(app.info, Some(Action::WritingHelper));
}

#[test]
fn helper_opens_typst_documentation() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("a.typ");
    fs::write(&path, "").unwrap();
    for (query, button, url) in [
        ("fraction", "Typst docs", "https://typst.app/docs/"),
        (
            "cetz",
            "Typst docs",
            "https://typst.app/universe/package/cetz/",
        ),
        (
            "fletcher",
            "Typst docs",
            "https://typst.app/universe/package/fletcher/",
        ),
    ] {
        let (ctx, mut app) = bare_app(Config::default());
        assert!(app.open_project_file(path.clone()));
        app.action(Action::WritingHelper, &ctx);
        let size = vec2(1200., 900.);
        for _ in 0..3 {
            frame_output(&ctx, &mut app, size, vec![]);
        }
        frame_output(&ctx, &mut app, size, vec![Event::Text(query.into())]);
        let output = click_label(&ctx, &mut app, size, button);
        assert!(
            output
                .platform_output
                .commands
                .iter()
                .any(|command| matches!(
                    command, egui::OutputCommand::OpenUrl(open) if open.url == url
                )),
            "{query}"
        );
    }
}

#[test]
fn helper_remembers_the_last_document_format_for_plain_files() {
    let (ctx, mut app) = bare_app(Config::default());
    let folder = tempfile::tempdir().unwrap();
    for (name, expected) in [
        ("a.typ", Format::Typst),
        ("notes.txt", Format::Typst),
        ("b.md", Format::Markdown),
        ("more.txt", Format::Markdown),
        ("c.tex", Format::Latex),
        ("last.txt", Format::Latex),
    ] {
        let path = folder.path().join(name);
        fs::write(&path, "").unwrap();
        assert!(app.open_project_file(path));
        assert_eq!(app.helper_format(), expected, "{name}");
        // The key and the menu open it there too, as the tab does.
        app.action(Action::WritingHelper, &ctx);
        assert_eq!(app.info.take(), Some(Action::WritingHelper), "{name}");
    }
}
