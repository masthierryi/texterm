use super::*;
use crate::ui::settings_modal::Tab;
use crate::{
    modules::Modules,
    panels::{Panel, Places, Side},
};
use eframe::App;
use egui::Modifiers;

#[test]
fn collaboration_host_child() -> io::Result<()> {
    ui::collaboration::test_host_child()
}

mod bars;
mod failures;
mod monkey;
mod multiple;
mod overlays;
#[cfg(windows)]
mod pictures;
mod proposals;
mod speed;
mod vim;
mod workspace;
mod wrap;
mod writing;

/// Runs a test in a process of its own, for what touches things of the whole program and
/// would disturb the tests running beside it.
fn apart(test: &str) {
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", test, "--ignored"])
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&output.stdout) + String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success() && said.contains("1 passed"),
        "{said}"
    );
}

/// A simple screen to measure: the TUI style, without tabs, tree or menu.
fn plain() -> Config {
    Config {
        ui_style: "tui".into(),
        tui_menu_bar_mode: "hover".into(),
        scrollbar_mode: "hidden".into(),
        padding: 10.,
        corner_radius: 4,
        pin_window_controls: false,
        show_project_tree: false,
        enable_editor_tabs: false,
        ..Default::default()
    }
}

/// The tree and the PDF on these sides, and the rest where it is born.
fn sides(tree: Side, pdf: Side) -> Places {
    let mut places = Places::default();
    for (panel, side) in &mut places.0 {
        match panel {
            Panel::Tree => *side = Some(tree),
            Panel::Pdf => *side = Some(pdf),
            _ => {}
        }
    }
    places
}

/// Keys pressed and released: without the release, egui counts the next as repeated.
fn tapped(keys: &[Key]) -> Vec<Event> {
    let one = |key: &Key| {
        let down = pressed(*key, Modifiers::NONE);
        let mut up = down.clone();
        if let Event::Key { pressed, .. } = &mut up {
            *pressed = false;
        }
        [down, up]
    };
    keys.iter().flat_map(one).collect()
}

fn pressed(key: Key, modifiers: Modifiers) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

#[test]
fn ctrl_arrows_scroll_real_viewport_until_cursor_moves() {
    for fast in [false, true] {
        let ctx = Context::default();
        let mut app = Texterm::new(
            &eframe::CreationContext::_new_kittest(ctx.clone()),
            Config {
                show_hints_on_startup: false,
                inline_preview: fast,
                fast_render_enabled: true,
                ..Default::default()
            },
            Strings::default(),
            None,
            false,
        );
        app.notices = None;
        app.buffers[0] =
            DocumentBuffer::new(None, BufferKind::Document, &"ç ã é 🙂\r\n".repeat(200));
        app.buffers[0].move_to(1, false);
        app.buffers[0].move_to(4, true);
        let mut frame = eframe::Frame::_new_kittest();
        let mut run = |app: &mut Texterm, events| {
            ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800., 600.))),
                    events,
                    ..Default::default()
                },
                |ui| app.ui(ui, &mut frame),
            )
            .textures_delta
            .clear();
            app.layout_cache.scroll
        };
        run(&mut app, vec![]);
        run(&mut app, vec![]);
        let ctrl = Modifiers::CTRL | Modifiers::COMMAND;
        let down = run(&mut app, vec![pressed(Key::ArrowDown, ctrl); 40]);
        assert!(down > app.editor_rect.height());
        assert_eq!(run(&mut app, vec![]), down);
        let up = run(&mut app, vec![pressed(Key::ArrowUp, ctrl)]);
        assert!(up > 0. && up < down);
        assert_eq!(run(&mut app, vec![]), up);
        assert_eq!((app.active().cursor, app.active().selection), (4, Some(1)));
        run(&mut app, vec![pressed(Key::ArrowLeft, Modifiers::NONE)]);
        assert_eq!(run(&mut app, vec![]), 0.);
    }
}

fn text_edit_command(os: egui::os::OperatingSystem) -> Modifiers {
    // On macOS, Ctrl belongs to the Emacs-like cursor movements.
    let mac = os == egui::os::OperatingSystem::Mac;
    Modifiers {
        command: true,
        mac_cmd: mac,
        ctrl: !mac,
        ..Modifiers::NONE
    }
}

#[test]
fn settings_search_paints_caret_and_owns_editing_in_vim() {
    use egui::os::OperatingSystem;
    for (style, os) in ["tui", "modern_gui", "code", "blocks"]
        .into_iter()
        .flat_map(|style| [OperatingSystem::Mac, OperatingSystem::Windows].map(|os| (style, os)))
    {
        let ctx = Context::default();
        ctx.set_os(os);
        let mut app = Texterm::new(
            &eframe::CreationContext::_new_kittest(ctx.clone()),
            Config {
                ui_style: style.into(),
                editor_mode: "vim".into(),
                show_hints_on_startup: false,
                ..Default::default()
            },
            Strings::default(),
            None,
            false,
        );
        app.notices = None;
        app.action(Action::Settings, &ctx);
        let mut frame = eframe::Frame::_new_kittest();
        let mut run = |events| {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800., 600.))),
                    events,
                    ..Default::default()
                },
                |ui| app.ui(ui, &mut frame),
            );
            out.textures_delta.clear();
            out
        };
        // The window is measured in one frame and centered in the next.
        for _ in 0..3 {
            run(vec![]);
        }
        let search = ctx.read_response("settings_search".into()).unwrap();
        let pos = search.rect.center();
        let click = |pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        run(vec![Event::PointerMoved(pos), click(true)]);
        run(vec![click(false)]);
        let id = ctx.memory(|m| m.focused()).unwrap();
        let text = "ç ã é 🙂";
        let out = run(vec![Event::Paste(text.into())]);
        let mut v = ctx.global_style().visuals.clone();
        ui::styles::named(style)
            .skin()
            .menu_visuals(&mut v, crate::theme::palette(&Config::default()));
        let stroke = v.text_cursor.stroke;
        assert!(stroke.width >= 1. && stroke.color.a() == 255);
        let light = |c: egui::Color32| {
            let rgb = egui::Rgba::from(c.to_opaque());
            0.2126 * rgb.r() + 0.7152 * rgb.g() + 0.0722 * rgb.b() + 0.05
        };
        let (a, b) = (light(stroke.color), light(v.extreme_bg_color));
        assert!(a.max(b) / a.min(b) >= 3.);
        let field = ctx.read_response(id).unwrap().rect;
        assert!(out.shapes.iter().any(|s| {
            let egui::Shape::LineSegment {
                points,
                stroke: line,
            } = &s.shape
            else {
                return false;
            };
            let visible = field
                .intersect(s.clip_rect)
                .intersect(Rect::from_two_pos(points[0], points[1]).expand(1.));
            *line == stroke
                && points[0].x == points[1].x
                && visible.width() >= 1.
                && visible.height() >= field.height() * 0.5
        }));
        let command = text_edit_command(os);
        let word = if os == OperatingSystem::Mac {
            Modifiers::ALT
        } else {
            command
        };
        let range = || {
            assert_eq!(ctx.memory(|m| m.focused()), Some(id));
            egui::TextEdit::load_state(&ctx, id)
                .unwrap()
                .cursor
                .char_range()
                .unwrap()
        };
        let value = || {
            ctx.data(|d| d.get_temp::<String>(Id::new("settings_search_text")))
                .unwrap()
        };
        assert_eq!(value(), text);
        for (key, index) in [
            (Key::Home, 0),
            (Key::ArrowRight, 1),
            (Key::End, 7),
            (Key::ArrowLeft, 6),
        ] {
            run(vec![pressed(key, Modifiers::NONE)]);
            assert_eq!(usize::from(range().primary.index), index);
        }
        run(vec![pressed(Key::ArrowLeft, word)]);
        let left = usize::from(range().primary.index);
        assert!(left < 6);
        run(vec![pressed(Key::ArrowRight, word)]);
        assert!(usize::from(range().primary.index) > left);
        run(vec![pressed(Key::A, command)]);
        let selected = range().as_sorted_char_range();
        assert_eq!(usize::from(selected.start)..usize::from(selected.end), 0..7);
        let copy = run(vec![Event::Copy]);
        assert!(
            copy.platform_output
                .commands
                .iter()
                .any(|c| matches!(c, egui::OutputCommand::CopyText(s) if s == text))
        );
        run(vec![Event::Cut]);
        assert_eq!(value(), "");
        run(vec![Event::Paste(text.into())]);
        assert_eq!(value(), text);
        assert_eq!(usize::from(range().primary.index), 7);
    }
}

#[test]
fn narrow_tui_status_keeps_workflow_clear_of_position() {
    for size in [vec2(800., 600.), vec2(1280., 720.)] {
        let ctx = Context::default();
        let mut app = Texterm::new(
            &eframe::CreationContext::_new_kittest(ctx.clone()),
            Config {
                ui_style: "tui".into(),
                show_hints_on_startup: false,
                show_status_bar: true,
                enable_viewer_tabs: false,
                ..plain()
            },
            Strings::default(),
            None,
            false,
        );
        app.notices = None;
        app.show_pdf = true;
        app.buffers[0] = DocumentBuffer::new(
            None,
            BufferKind::Document,
            &format!("{}{}", "\r\n".repeat(84), "é".repeat(307)),
        );
        let end = app.active().len();
        app.buffers[0].move_to(end, false);
        app.reveal_cursor = true;
        app.config.cursor_blink = false;
        let mut frame = eframe::Frame::_new_kittest();
        let input = || egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
            ..Default::default()
        };
        ctx.run_ui(input(), |ui| app.ui(ui, &mut frame))
            .textures_delta
            .clear();
        let mut out = ctx.run_ui(input(), |ui| app.ui(ui, &mut frame));
        out.textures_delta.clear();
        let label = |name: &str| {
            out.shapes
                .iter()
                .find_map(|s| match &s.shape {
                    egui::Shape::Text(t) if t.galley.text() == name => {
                        let rect = Rect::from_min_size(t.pos, t.galley.size());
                        assert!(
                            s.clip_rect.expand(1.).contains_rect(rect),
                            "{name} {rect:?} {:?}",
                            s.clip_rect
                        );
                        Some(rect)
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("missing {name}"))
        };
        assert!(label("STD").right() < label("85:308").left());
        assert!(
            out.shapes
                .iter()
                .any(|s| matches!(&s.shape, egui::Shape::Rect(r)
                if r.fill.a()>0 && r.rect.width() == app.config.cursor_width
                && r.rect.height() >= app.layout_cache.base_height()-1.
                && r.rect.intersect(s.clip_rect).intersect(app.editor_rect).width()>=1.
                && app.editor_rect.contains(r.rect.center()))),
            "caret missing at 85:308"
        );
    }
}

#[test]
fn the_status_line_says_the_mode_and_the_file() {
    let ctx = Context::default();
    let creation = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut app = Texterm::new(
        &creation,
        Config {
            ui_style: "tui".into(),
            ..Default::default()
        },
        Strings::default(),
        None,
        false,
    );
    app.buffers[0] = DocumentBuffer::new(
        Some(PathBuf::from("status.tex")),
        BufferKind::Document,
        "ç ã é 🙂",
    );
    app.config.modules.set(Module::History, true);
    app.project.project_root = Some(PathBuf::from("."));
    assert!(app.can_save_version());
    for fast in [false, true] {
        app.config.inline_preview = fast;
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1400., 40.))),
                ..Default::default()
            },
            |ui| {
                app.statusline(ui);
            },
        );
        output.textures_delta.clear();
        let labels: Vec<_> = output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Text(text) => Some(text.galley.text().to_owned()),
                _ => None,
            })
            .collect();
        for expected in ["SOURCE", "FAST", "STD", "status.tex", "1:1"] {
            assert!(
                labels.iter().any(|l| l == expected),
                "{expected}: {labels:?}"
            );
        }
        assert!(
            !labels.iter().any(|label| label == "Top"
                || label.contains('%')
                || label.contains("History")
                || label.contains("Save Version")),
            "{labels:?}"
        );
    }
}

#[test]
fn notify_reload_only_updates_clean_changed_sources() {
    let ctx = Context::default();
    let creation = eframe::CreationContext::_new_kittest(ctx);
    let mut app = Texterm::new(
        &creation,
        Config::default(),
        Strings::default(),
        None,
        false,
    );
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("ação.tex");
    fs::write(&path, "original").unwrap();
    app.buffers[0] = DocumentBuffer::open(path.clone(), BufferKind::Document).unwrap();
    app.buffers[0].move_to(8, false);
    let changes = app.buffers[0].trace_mutations();
    fs::write(&path, "ç ã é 🙂\r\nfim").unwrap();
    let paths = std::collections::HashSet::from([path.clone()]);
    app.reload_sources(&paths);
    assert_eq!(
        changes.try_recv().unwrap(),
        (
            crate::editor::buffer::MutationOrigin::ExternalReload,
            1,
            0..8,
            "ç ã é 🙂\nfim".into()
        )
    );
    assert!(!app.active().dirty);
    assert_eq!(app.active().newline(), "\r\n");
    app.reload_sources(&paths);
    assert!(changes.try_recv().is_err());
    // What was here an instant ago is one undo away.
    app.buffers[0].undo();
    assert_eq!(app.active().rope().to_string(), "original");
    assert!(app.active().dirty);
    app.buffers[0].redo();
    assert!(!app.active().dirty);
    app.buffers[0].move_to(0, false);
    app.buffers[0].insert("🙂\n", 2);
    fs::write(&path, "external").unwrap();
    app.reload_sources(&paths);
    assert_eq!(app.active().rope().to_string(), "🙂\r\nç ã é 🙂\r\nfim");
    assert!(app.active().dirty);
    // Unsaved text on one side, a new file on the other: it asks.
    assert!(app.disk_conflict.take().is_some_and(|c| !c.overwrite));
    app.buffers[0].undo();
    assert!(!app.active().dirty);
}

#[test]
fn save_never_overwrites_an_external_change_silently() {
    let ctx = Context::default();
    let mut app = Texterm::new(
        &eframe::CreationContext::_new_kittest(ctx),
        Config::default(),
        Strings::default(),
        None,
        false,
    );
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("ação.tex");
    fs::write(&path, "original").unwrap();
    app.buffers[0] = DocumentBuffer::open(path.clone(), BufferKind::Document).unwrap();
    app.buffers[0].insert("meu ", 4);
    fs::write(&path, "de outro programa").unwrap();
    assert!(!app.save(0));
    assert!(app.modal_open() && app.active().dirty);
    assert_eq!(fs::read_to_string(&path).unwrap(), "de outro programa");
    app.buffers[0].use_disk_version().unwrap();
    assert_eq!(app.active().rope().to_string(), "de outro programa");
    app.buffers[0].undo();
    assert_eq!(app.active().rope().to_string(), "meu original");
    app.disk_conflict = Some(DiskConflict {
        path: path.clone(),
        overwrite: true,
    });
    assert!(app.save(0));
    assert_eq!(fs::read_to_string(&path).unwrap(), "meu original");
}

#[test]
fn comparing_with_the_disk_joins_both_sides_and_saves() {
    let ctx = Context::default();
    let mut app = Texterm::new(
        &eframe::CreationContext::_new_kittest(ctx),
        Config::default(),
        Strings::default(),
        None,
        false,
    );
    app.notices = None;
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("ação.tex");
    fs::write(&path, "um\ndois\ntrês\nquatro\n").unwrap();
    app.buffers[0] = DocumentBuffer::open(path.clone(), BufferKind::Document).unwrap();
    let end = app.active().len();
    app.buffers[0].move_to(end, false);
    app.buffers[0].insert("meu ç ã é 🙂\n", 11);
    fs::write(&path, "UM 🎨\ndois\ntrês\nquatro\n").unwrap();
    app.compare_with_disk(0);
    let view = app.diffs.active.unwrap();
    assert_eq!(app.diffs.views[view].document.pending(), 0);
    app.join_with_disk(view);
    let joined = "UM 🎨\ndois\ntrês\nquatro\nmeu ç ã é 🙂\n";
    assert_eq!(fs::read_to_string(&path).unwrap(), joined);
    assert_eq!(app.notices, None);
    assert!(app.diffs.views.is_empty() && !app.active().dirty);
    app.buffers[0].undo();
    assert!(app.active().rope().to_string().starts_with("um\n"));
}

#[test]
fn a_file_that_cannot_be_saved_does_not_ask_forever() {
    let ctx = Context::default();
    let mut app = Texterm::new(
        &eframe::CreationContext::_new_kittest(ctx.clone()),
        Config {
            auto_save: true,
            auto_save_delay_ms: 1,
            ..Default::default()
        },
        Strings::default(),
        None,
        false,
    );
    app.notices = None;
    let root = tempfile::tempdir().unwrap();
    // The folder is gone, and every save fails, for any user.
    let path = root.path().join("sumiu").join("ç ã é 🙂.tex");
    app.buffers[0] = DocumentBuffer::new(Some(path), BufferKind::Document, "");
    app.buffers[0].insert("texto ç", 7);
    let wait = |app: &mut Texterm| {
        for _ in 0..40 {
            std::thread::sleep(std::time::Duration::from_millis(5));
            app.poll_saves(&ctx);
            app.autosave(&ctx);
        }
    };
    wait(&mut app);
    assert!(app.notices.take().is_some() && app.saving.is_empty());
    wait(&mut app);
    assert_eq!(app.notices, None, "the same text was tried again");
    app.buffers[0].insert("🙂", 1);
    wait(&mut app);
    assert!(app.notices.is_none() && app.build_status.is_some());
    assert!(app.active().dirty);
}

#[test]
fn saved_builds_coalesce_wait_for_stop_and_block_guests() {
    let ctx = Context::default();
    let dir = tempfile::tempdir().unwrap();
    let main = dir.path().join("ç ã é 🙂.tex");
    let mut app = Texterm::new(
        &eframe::CreationContext::_new_kittest(ctx.clone()),
        Config {
            auto_compile_on_save: true,
            auto_save: false,
            ..Default::default()
        },
        Strings::default(),
        None,
        false,
    );
    app.buffers[0] = DocumentBuffer::new(Some(main.clone()), BufferKind::Document, "ç ã é 🙂");
    app.buffers[0].dirty = true;
    app.poll_compile(&ctx, std::time::Instant::now());
    assert!(app.queued_compile.is_none() && app.build.is_none() && !main.exists());
    for _ in 0..5 {
        assert!(app.save(0));
    }
    let deadline = app.queued_compile.as_ref().unwrap().1;
    app.poll_compile(&ctx, deadline - std::time::Duration::from_millis(1));
    assert!(app.build.is_none());
    let (tx, result) = std::sync::mpsc::channel();
    let control = runner::Control::default();
    app.build = Some(Build {
        mode: runner::BuildMode::Full,
        automatic: true,
        started: std::time::Instant::now(),
        steps: Default::default(),
        path: main.clone(),
        result,
        control: control.clone(),
    });
    app.queued_compile = None;
    for _ in 0..5 {
        assert!(app.save(0));
    }
    assert!(control.cancelled());
    let due = app.queued_compile.as_ref().unwrap().1;
    app.poll_compile(&ctx, due);
    assert!(app.build.is_some() && app.queued_compile.is_some());
    tx.send(runner::Progress::Done(Ok(false))).unwrap();
    app.check_build(&ctx);
    assert!(app.build.is_none());
    app.config.recipes[0].steps[0].program = "texterm-missing-test-program".into();
    app.config.active_recipe = app.config.recipes[0].name.clone();
    app.buffers[0].insert("unsaved", 4);
    app.poll_compile(&ctx, due);
    assert!(app.queued_compile.is_none() && app.build.as_ref().unwrap().automatic);
    let started = std::time::Instant::now();
    while app.build.is_some() {
        app.check_build(&ctx);
        assert!(started.elapsed().as_secs() < 10);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert_eq!(fs::read_to_string(&main).unwrap(), "ç ã é 🙂");
    assert!(app.buffers[0].dirty);
    assert!(app.build_log.contains("trigger=auto outcome=failed"));
    assert_eq!(app.build_log.matches("trigger=auto").count(), 1);
    assert!(app.build_log.contains("texterm-missing-test-program"));
    let (_tx, result) = std::sync::mpsc::channel();
    app.build = Some(Build {
        mode: runner::BuildMode::Full,
        automatic: true,
        started: std::time::Instant::now(),
        steps: Default::default(),
        path: main.clone(),
        result,
        control: Default::default(),
    });
    app.toolbar_action(Action::Compile, &ctx);
    assert!(app.config.auto_compile_on_save && app.build.as_ref().unwrap().control.cancelled());
    app.build = None;
    assert!(app.save(0));
    assert!(app.queued_compile.is_some());
    app.collaboration.test_guest(dir.path());
    app.poll_compile(&ctx, due);
    app.after_save(0, std::time::Instant::now());
    assert!(app.queued_compile.is_none() && app.build.is_none());
    runner::clean_build(&main, None).unwrap();
}

#[test]
fn auto_build_failure_leaves_focus_and_dialogs_alone() {
    let ctx = Context::default();
    let mut app = Texterm::new(
        &eframe::CreationContext::_new_kittest(ctx.clone()),
        Config::default(),
        Strings::default(),
        None,
        false,
    );
    use crate::compiler::build_state::{self, Publication, Revision, Sources};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("main.tex");
    fs::write(&path, "saved").unwrap();
    let root = runner::build_directory(&path).unwrap();
    fs::create_dir_all(&root).unwrap();
    let output = root.join("main.tex");
    build_state::write_test_pair(&output, "saved").unwrap();
    Publication::prepare(&output, &path, &Sources::default(), false, false)
        .unwrap()
        .unwrap()
        .commit()
        .unwrap();
    app.revision = Revision::open(&path);
    let good = app.revision.as_ref().unwrap().pdf();
    app.buffers[0].path = Some(path.clone());
    app.project.main_tex = Some(path.clone());
    app.config.show_problems_panel = false;
    app.compiler_tab = false;
    app.notices = None;
    app.focus_editor = false;
    ctx.memory_mut(|m| m.request_focus(app.editor_id()));
    for automatic in [true, false] {
        app.build_error(path.clone(), "blocked".into(), automatic);
        assert_eq!(app.notices.is_some(), !automatic);
        app.notices = None;
        app.compiler_issues.clear();
        let (tx, result) = std::sync::mpsc::channel();
        app.build = Some(Build {
            mode: runner::BuildMode::Full,
            automatic,
            started: std::time::Instant::now(),
            steps: Default::default(),
            path: path.clone(),
            result,
            control: Default::default(),
        });
        tx.send(runner::Progress::Done(Err(io::Error::other(
            "missing engine",
        ))))
        .unwrap();
        app.check_build(&ctx);
        assert!(app.build_status.is_some() && !app.compiler_issues.is_empty());
        assert_eq!(app.config.show_problems_panel, !automatic);
        assert_eq!(app.compiler_tab, !automatic);
        assert!(app.notices.is_none() && !app.focus_editor);
        assert!(ctx.memory(|m| m.has_focus(app.editor_id())));
        assert_eq!(app.revision.as_ref().unwrap().pdf(), good);
    }
    app.revision = None;
    runner::clean_build(&path, None).unwrap();
}

#[test]
fn host_autosave_survives_guest_round_trip() -> io::Result<()> {
    use crate::ui::collaboration::Collaboration;
    use std::time::{Duration, Instant};
    let ctx = Context::default();
    let root = tempfile::tempdir()?;
    let root_path = root.path().canonicalize()?;
    let path = root_path.join("main.tex");
    fs::write(&path, "ç ã é 🙂")?;
    let mut app = Texterm::new(
        &eframe::CreationContext::_new_kittest(ctx.clone()),
        Config {
            auto_save: true,
            auto_save_on_pause: true,
            auto_save_on_focus_lost: false,
            auto_compile_on_save: true,
            auto_save_delay_ms: 100,
            ..Default::default()
        },
        Strings::default(),
        None,
        false,
    );
    app.buffers[0] = DocumentBuffer::open(path.clone(), BufferKind::Document)?;
    app.collaboration = Collaboration::test_host(&root_path)?;
    let mut guest = Collaboration::default();
    let mirror = tempfile::tempdir()?;
    let mirror_root = mirror.path().canonicalize()?;
    let mut remote = vec![DocumentBuffer::new(None, BufferKind::Document, "")];
    for (phase, count) in [1, 2, 1].into_iter().enumerate() {
        let until = Instant::now() + Duration::from_secs(12);
        loop {
            app.collaboration.poll(&ctx, Some(&root_path));
            app.collaboration
                .sync_buffers(&mut app.buffers, 0, &mut None);
            if guest.running() {
                guest.poll(&ctx, Some(&mirror_root));
                if remote[0].path.is_none() && guest.tree_online() {
                    remote[0] =
                        DocumentBuffer::open(mirror_root.join("main.tex"), BufferKind::Document)?;
                }
                guest.sync_buffers(&mut remote, 0, &mut None);
            }
            if app.collaboration.count() == Some(count) && app.buffers[0].shared_id().is_some() {
                break;
            }
            assert!(Instant::now() < until, "waiting for {count} peers");
            std::thread::sleep(Duration::from_millis(10));
        }
        if count == 2 {
            assert!(
                guest
                    .save_buffer(&mirror_root.join("main.tex"), &remote[0])
                    .is_err()
            );
            // A message shows a notice while the conversation is closed.
            guest.say("veja a ação\nsegunda linha 🙂");
            let until = Instant::now() + Duration::from_secs(12);
            let mut texts = String::new();
            while !texts.contains("segunda linha 🙂") {
                assert!(Instant::now() < until, "{texts}");
                guest.poll(&ctx, Some(&mirror_root));
                app.collaboration.poll(&ctx, Some(&root_path));
                let mut out = ctx.run_ui(Default::default(), |ui| {
                    let (session, project) = (&mut app.collaboration, &app.project);
                    app.session_chat
                        .show(ui.ctx(), &app.config, session, project);
                });
                out.textures_delta.clear();
                let shown = out.shapes.iter().filter_map(|s| match &s.shape {
                    egui::Shape::Text(t) => Some(t.galley.text().to_owned()),
                    _ => None,
                });
                texts = shown.collect::<Vec<_>>().join("\n");
                std::thread::sleep(Duration::from_millis(10));
            }
            assert!(!app.session_chat.open && texts.contains("veja a ação"));
            assert_eq!(app.collaboration.unread(), 1);
            // Minimized, only the logic runs: a call still arrives, and the taskbar tells.
            app.project = crate::project::Project::open(root_path.clone())?;
            guest.say("@all, veja a ação");
            let window = egui::ViewportInfo {
                minimized: Some(true),
                ..Default::default()
            };
            let hidden = egui::RawInput {
                viewports: [(egui::ViewportId::ROOT, window)].into_iter().collect(),
                focused: false,
                ..Default::default()
            };
            let mut is_called = false;
            let until = Instant::now() + Duration::from_secs(5);
            while !is_called {
                assert!(
                    Instant::now() < until,
                    "unread {}",
                    app.collaboration.unread()
                );
                guest.poll(&ctx, Some(&mirror_root));
                let out = ctx.run_logic(&hidden, |ctx| {
                    eframe::App::logic(&mut app, ctx, &mut eframe::Frame::_new_kittest());
                });
                is_called = out.viewport_commands.values().flatten().any(|command| {
                    matches!(command, egui::ViewportCommand::RequestUserAttention(_))
                });
                std::thread::sleep(Duration::from_millis(10));
            }
            assert_eq!(app.collaboration.unread(), 2);
            guest.stop();
            continue;
        }
        app.notices = None;
        app.buffers[0].insert("é", 0);
        app.autosave = Some((
            app.buffers[0].rope().clone(),
            Instant::now() - Duration::from_secs(1),
        ));
        app.autosave(&ctx);
        assert!(!app.buffers[0].dirty, "{:?}", app.notices);
        assert_eq!(
            fs::read_to_string(&path)?,
            app.buffers[0].rope().to_string()
        );
        let (main, due) = app.queued_compile.take().unwrap();
        assert_eq!(main, path);
        assert!(due > Instant::now() && app.build.is_none());
        if phase == 0 {
            guest.connect_guest(mirror.path(), app.collaboration.invite().unwrap())?;
        }
    }
    app.collaboration.stop();
    Ok(())
}

#[test]
fn autosave_only_commits_current_named_revision() {
    let ctx = Context::default();
    let creation = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut app = Texterm::new(
        &creation,
        Config {
            auto_save: true,
            auto_compile_on_save: true,
            ..Default::default()
        },
        Strings::default(),
        None,
        false,
    );
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("test.tex");
    let poll = |app: &mut Texterm| {
        let start = std::time::Instant::now();
        while !app.saving.is_empty() {
            assert!(start.elapsed().as_secs() < 5);
            app.poll_saves(&ctx);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    };
    app.buffers[0] = DocumentBuffer::new(None, BufferKind::Document, "ç ã é 🦀\r\n");
    app.buffers[0].dirty = true;
    app.queue_autosave();
    assert!(app.saving.is_empty());
    app.buffers[0].path = Some(path.clone());
    app.save_before_switch();
    app.buffers[0].insert("new", 4);
    poll(&mut app);
    assert!(app.buffers[0].dirty && !path.exists() && app.queued_compile.is_none());
    app.save_before_switch();
    poll(&mut app);
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        app.buffers[0].rope().to_string()
    );
    assert!(!app.buffers[0].dirty);
    assert_eq!(app.queued_compile.take().unwrap().0, path);
    app.buffers[0].path = Some(root.path().join("missing/test.tex"));
    app.buffers[0].dirty = true;
    app.queue_autosave();
    poll(&mut app);
    assert!(app.buffers[0].dirty);
}
/// An application without a window, with these options, and who draws its frames.
fn bare_app(config: Config) -> (Context, Texterm) {
    let ctx = Context::default();
    let creation = eframe::CreationContext::_new_kittest(ctx.clone());
    let config = Config {
        show_hints_on_startup: false,
        ..config
    };
    let mut app = Texterm::new(&creation, config, Strings::default(), None, false);
    app.notices = None;
    app.watch = None;
    (ctx, app)
}

fn frame_output(
    ctx: &Context,
    app: &mut Texterm,
    size: egui::Vec2,
    events: Vec<Event>,
) -> egui::FullOutput {
    let mut input = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
        events,
        ..Default::default()
    };
    app.raw_input_hook(ctx, &mut input);
    let mut frame = eframe::Frame::_new_kittest();
    let mut output = ctx.run_ui(input, |ui| app.ui(ui, &mut frame));
    output.textures_delta.clear();
    output
}

fn draw(ctx: &Context, app: &mut Texterm, size: egui::Vec2, events: Vec<Event>) -> String {
    let output = frame_output(ctx, app, size, events);
    fn read(shape: &egui::Shape, texts: &mut String) {
        match shape {
            egui::Shape::Text(text) => *texts += &format!("{}\n", text.galley.text()),
            egui::Shape::Vec(shapes) => shapes.iter().for_each(|shape| read(shape, texts)),
            _ => {}
        }
    }
    let mut texts = String::new();
    output
        .shapes
        .iter()
        .for_each(|shape| read(&shape.shape, &mut texts));
    texts
}

/// The name of who uses the computer, a key and an address appear nowhere: neither in the
/// settings, nor in the tree, the tabs, the status and the notices. The switch shows the name.
#[test]
fn the_screen_hides_the_name_of_the_person() {
    let home = std::env::home_dir().unwrap();
    let name = home.file_name().unwrap().to_string_lossy().into_owned();
    let file = home.join("tese ção 🌊").join("main.tex");
    for style in crate::ui::styles::names() {
        let (ctx, mut app) = bare_app(Config {
            ui_style: style.clone(),
            typst_program: file.display().to_string(),
            drawing_program: file.display().to_string(),
            show_status_bar: true,
            ..Default::default()
        });
        app.home = None;
        app.project.project_root = Some(home.join("another"));
        app.buffers[0].path = Some(file.clone());
        let trouble = format!("Refused by {}: token=abc 100.64.0.2:8420", file.display());
        let mut screen = |is_hidden: bool| {
            app.config.hide_user = is_hidden;
            let mut texts = String::new();
            app.build_status = Some(trouble.clone());
            app.notices = Some(trouble.clone());
            for tab in [
                None,
                Some(Tab::Markup),
                Some(Tab::Latex),
                Some(Tab::General),
            ] {
                if let Some(tab) = tab {
                    app.notices = None;
                    app.settings_tab = tab;
                    app.settings = Some(app.config.clone());
                }
                for _ in 0..3 {
                    texts += &draw(&ctx, &mut app, vec2(1200., 800.), vec![]);
                }
            }
            app.settings = None;
            texts
        };
        let hidden = screen(true);
        for secret in [name.as_str(), "abc", "100.64.0.2"] {
            let line = hidden.lines().find(|line| line.contains(secret));
            assert_eq!(line, None, "{style}");
        }
        assert!(
            hidden.contains('~') && hidden.contains("Hide my user name"),
            "{style}"
        );
        assert!(screen(false).contains(&name), "{style}");
    }
}

#[test]
fn modules_wake_and_sleep_without_a_restart() {
    let size = vec2(1000., 700.);
    let (ctx, mut app) = bare_app(Config {
        modules: Modules::NONE.with_a_format(),
        ..Default::default()
    });
    let asleep = |app: &Texterm| {
        app.git.is_none()
            && app.chat.is_none()
            && app.copilot.is_none()
            && app.pdf.is_none()
            && app.fast_preview.is_none()
            && !app.show_pdf
    };
    assert!(asleep(&app));
    draw(&ctx, &mut app, size, vec![]);
    // A command of a sleeping module only gives a notice.
    for action in [
        Action::Git,
        Action::Ai,
        Action::TogglePdf,
        Action::TogglePreview,
    ] {
        app.notices = None;
        app.action(action, &ctx);
        assert!(app.notices.is_some() && app.info.is_none(), "{action:?}");
    }
    app.sync_forward("main.tex".into(), 0);
    assert!(asleep(&app));
    app.set_config(
        Config {
            modules: Modules::ALL,
            ..app.config.clone()
        },
        &ctx,
    );
    assert!(app.git.is_some() && app.chat.is_some() && app.copilot.is_some() && app.pdf.is_some());
    app.notices = None;
    app.action(Action::Ai, &ctx);
    app.action(Action::TogglePdf, &ctx);
    app.config.inline_preview = true;
    draw(&ctx, &mut app, size, vec![]);
    assert!(app.show_pdf && app.chat.as_ref().unwrap().open);
    // Falling asleep in the middle of use closes what was open.
    app.set_config(
        Config {
            modules: Modules::NONE.with_a_format(),
            ..app.config.clone()
        },
        &ctx,
    );
    assert!(asleep(&app) && !app.config.inline_preview);
    draw(&ctx, &mut app, size, vec![]);
}

#[test]
fn a_document_changes_language_with_the_modules() {
    let (ctx, mut app) = bare_app(Config::default());
    assert_eq!(app.format(), Format::Latex);
    let without_latex = app.config.modules.with(Module::Latex, false);
    app.set_config(
        Config {
            modules: without_latex,
            ..app.config.clone()
        },
        &ctx,
    );
    assert_eq!(app.format(), Format::Typst);
    assert_eq!(Format::of(Path::new("ação.tex")), Format::Plain);
    app.set_config(
        Config {
            modules: without_latex.with(Module::Typst, false),
            ..app.config.clone()
        },
        &ctx,
    );
    assert_eq!(app.format(), Format::Markdown);
}

/// F1 to F4 hide one side at a time, until the editor and the PDF are left; again,
/// everything comes back.
#[test]
fn function_keys_hide_each_side_until_the_editor_and_the_pdf_are_left() {
    for style in ["tui", "modern_gui", "code"] {
        for size in [vec2(1280., 800.), vec2(800., 600.)] {
            let (ctx, mut app) = bare_app(Config {
                ui_style: style.into(),
                show_project_tree: true,
                show_problems_panel: true,
                enable_editor_tabs: true,
                show_status_bar: true,
                menu_bar_mode: "always".into(),
                modules: Modules::ALL,
                ..Default::default()
            });
            app.show_pdf = true;
            app.chat.as_mut().unwrap().open = true;
            let press = |app: &mut Texterm, keys: &[Key]| {
                draw(&ctx, app, size, tapped(keys));
                draw(&ctx, app, size, vec![]);
                app.editor_rect
            };
            let all = press(&mut app, &[]);
            let without_left = press(&mut app, &[Key::F1]);
            assert!(
                without_left.left() < all.left() - 100.,
                "{style} {all:?} {without_left:?}"
            );
            let without_bottom = press(&mut app, &[Key::F2]);
            assert!(without_bottom.bottom() > all.bottom() + 60., "{style}");
            let without_top = press(&mut app, &[Key::F3]);
            assert!(without_top.top() < all.top() - 10., "{style}");
            let alone = press(&mut app, &[Key::F4]);
            assert!(alone.width() > without_left.width() + 50., "{style}");
            // The PDF goes on: only F8 closes it.
            let pdf = ctx.read_response(PdfView::id()).unwrap().rect;
            assert!(
                app.show_pdf && pdf.width() > 100. && pdf.right() > size.x - 30.,
                "{style}"
            );
            assert_eq!(
                app.docks(),
                [(Panel::Pdf, Side::Right), (Panel::Strip, Side::Bottom)]
            );
            assert_eq!(
                press(&mut app, &[Key::F4, Key::F3, Key::F2, Key::F1]),
                all,
                "{style}"
            );
            // Asking for a hidden panel shows the panel, instead of closing it.
            press(&mut app, &[Key::F1]);
            app.action(Action::Tree, &ctx);
            assert!(app.config.show_project_tree && app.sees(Panel::Tree));
            assert!(app.hidden.is_empty());
        }
    }
}

#[test]
fn a_function_key_can_hide_one_panel_and_works_inside_fields() {
    let (ctx, mut app) = bare_app(Config::default());
    app.config.hide_keys[1] = crate::panels::Hide::Panel(Panel::Tree);
    let size = vec2(1000., 700.);
    let key = |key| tapped(&[key]);
    draw(&ctx, &mut app, size, vec![]);
    let was_open = app.config.show_project_tree;
    draw(&ctx, &mut app, size, key(Key::F2));
    assert_eq!(app.config.show_project_tree, !was_open);
    app.action(Action::Find, &ctx);
    for _ in 0..3 {
        draw(&ctx, &mut app, size, vec![]);
    }
    assert!(ui::Find::had_focus(&ctx));
    draw(&ctx, &mut app, size, key(Key::F3));
    assert_eq!(app.hidden, [crate::panels::Hide::Side(Side::Top)]);
    // With the settings open the key waits.
    app.settings = Some(app.config.clone());
    draw(&ctx, &mut app, size, key(Key::F3));
    assert_eq!(app.hidden.len(), 1);
}

/// Each movable panel on each side, in both styles, in the smallest useful window: nobody
/// leaves the window nor covers the editor.
#[test]
fn every_panel_fits_on_every_side() {
    let size = vec2(800., 600.);
    for style in ["tui", "modern_gui"] {
        for (turn, all) in [Side::Left, Side::Right, Side::Top, Side::Bottom]
            .into_iter()
            .enumerate()
        {
            let (ctx, mut app) = bare_app(Config {
                ui_style: style.into(),
                show_project_tree: true,
                show_problems_panel: true,
                modules: Modules::ALL,
                ..Default::default()
            });
            let sides = [Side::Left, Side::Right, Side::Top, Side::Bottom];
            for (i, (panel, side)) in app.config.panels.0.iter_mut().enumerate() {
                // The PDF and the chat on this side, the others spread.
                let is_big = matches!(panel, Panel::Pdf | Panel::Chat);
                *side = Some(if is_big { all } else { sides[(i + turn) % 4] });
            }
            app.show_pdf = true;
            app.chat.as_mut().unwrap().open = true;
            app.buffers[0] = DocumentBuffer::new(None, BufferKind::Document, "ação $x^2$ 🙂");
            app.buffers[0].move_to(7, false);
            for _ in 0..4 {
                draw(&ctx, &mut app, size, vec![]);
            }
            let pdf = ctx.read_response(PdfView::id()).unwrap().rect;
            let window = Rect::from_min_size(Pos2::ZERO, size).expand(1.);
            assert!(window.contains_rect(pdf) && window.contains_rect(app.editor_rect));
            assert!(
                !pdf.shrink(2.).intersects(app.editor_rect.shrink(2.)),
                "{style} {all:?}"
            );
            assert!(
                app.editor_rect.width() > 60. && app.editor_rect.height() > 30.,
                "{style} {all:?} {:?}",
                app.editor_rect
            );
        }
    }
}

#[test]
fn recovered_source_starts_without_preview() {
    let ctx = Context::default();
    let mut app = Texterm::new(
        &eframe::CreationContext::_new_kittest(ctx),
        Config::default(),
        Strings::default(),
        None,
        false,
    );
    app.config.inline_preview = true;
    app.config.live_preview_strip = true;
    let source = "\\begin{itemize}\r\n\\item ç ã é 🙂\r\ntext \\item x\r\n\\end{itemize}";
    app.restore_buffers(vec![DocumentBuffer::new(
        None,
        BufferKind::Document,
        source,
    )]);
    assert_eq!(*app.active().rope(), source);
    assert!(
        !app.config.inline_preview && !app.config.live_preview_strip && app.fast_preview.is_none()
    );
}

#[test]
fn headless_save_as_cancels_without_losing_edits() {
    let (_, mut app) = bare_app(Config::default());
    assert!(crate::desktop::file_dialog().is_none());
    app.buffers[0].insert("ç ã é 😀", 4);
    assert!(!app.save_as(0, true));
    let buffer = &app.buffers[0];
    assert!(buffer.dirty && buffer.path.is_none());
    assert_eq!(buffer.rope().to_string(), "ç ã é 😀");
}

#[test]
fn blocks_chat_filters_diagnostics_and_returns_to_the_log() {
    let (ctx, mut app) = bare_app(Config {
        ui_style: "blocks".into(),
        show_project_tree: false,
        show_status_bar: true,
        ..Default::default()
    });
    app.build_log = "building model".into();
    for warning in [true, false] {
        app.compiler_issues.push(Diagnostic {
            path: None,
            line: 1,
            column: 1,
            warning,
            message: if warning {
                "warning ç ã é 😀"
            } else {
                "broken input"
            }
            .into(),
            compiler: true,
            length: 1,
            package: None,
        });
    }
    let size = vec2(1422., 704.);
    draw(&ctx, &mut app, size, vec![]);
    // The floating area measures its content in the first frame.
    draw(&ctx, &mut app, size, vec![]);
    let mut click = |x: f32, y: f32| {
        let pos = pos2(x, y);
        let button = |pressed| Event::PointerButton {
            pos,
            pressed,
            button: PointerButton::Primary,
            modifiers: Modifiers::NONE,
        };
        draw(
            &ctx,
            &mut app,
            size,
            vec![Event::PointerMoved(pos), button(true)],
        );
        let output = frame_output(&ctx, &mut app, size, vec![button(false)]);
        let copied = output.platform_output.commands.into_iter().find_map(|c| {
            if let egui::OutputCommand::CopyText(t) = c {
                Some(t)
            } else {
                None
            }
        });
        (draw(&ctx, &mut app, size, vec![]), copied)
    };
    assert_eq!(click(354., 616.).1.as_deref(), Some("building model"));
    let warning = click(168., 616.).0;
    assert!(
        warning.contains("warning ç ã é 😀") && !warning.contains("broken input"),
        "{warning}"
    );
    assert!(click(376., 630.).1.unwrap().contains("warning ç ã é 😀"));
    let error = click(274., 616.).0;
    assert!(
        error.contains("broken input") && !error.contains("warning ç ã é 😀"),
        "{error}"
    );
    assert!(click(376., 630.).1.unwrap().contains("broken input"));
    assert!(click(37., 616.).0.contains("building model"));
    let small = vec2(760., 480.);
    draw(&ctx, &mut app, small, vec![]);
    // Ends the 90 ms in which the frozen picture is stretched during a resize.
    app.resize_until = None;
    let compact = draw(&ctx, &mut app, small, vec![]);
    assert!(
        compact.contains("W 1") && compact.contains("E 1") && !compact.contains("building model"),
        "{compact}"
    );
    app.config.show_problems_panel = true;
    app.compiler_tab = true;
    draw(&ctx, &mut app, small, vec![]);
    assert!(draw(&ctx, &mut app, small, vec![]).contains("building model"));
}

#[test]
fn blocks_keeps_the_menu_modes_and_the_workspace_separate() {
    let (ctx, mut app) = bare_app(Config {
        ui_style: "blocks".into(),
        menu_bar_mode: "hidden".into(),
        show_project_tree: false,
        ..Default::default()
    });
    app.buffers[0] = DocumentBuffer::new(
        Some(PathBuf::from("modelo ç ã é 😀.tex")),
        BufferKind::Document,
        "abc",
    );
    assert!(app.menu_visible(&ctx));
    for size in [vec2(1420., 800.), vec2(900., 620.), vec2(480., 360.)] {
        draw(&ctx, &mut app, size, vec![]);
        let text = draw(&ctx, &mut app, size, vec![]);
        assert!(app.editor_rect.is_positive());
        if size.x > 1000. {
            assert!(
                text.contains(tr("Compile")) && text.contains(tr("Fast")),
                "{text}"
            );
            assert!(text.contains("modelo ç ã é 😀"), "{text}");
        }
    }
    ui::styles::set_menu_mode(&mut app.config, "hover");
    assert_eq!(app.config.menu_bar_mode, "hidden");
    assert_eq!(ui::styles::menu_mode(&app.config), "hover");
}

#[test]
fn code_keeps_project_search_alongside_the_menu_and_the_file_below_it() {
    let (ctx, mut app) = bare_app(Config {
        ui_style: "code".into(),
        menu_bar_mode: "always".into(),
        show_project_tree: false,
        ..Default::default()
    });
    let root = PathBuf::from("Projeto ç ã é 😀");
    app.buffers[0] = DocumentBuffer::new(
        Some(root.join("chapters").join("intro.tex")),
        BufferKind::Document,
        "abc",
    );
    app.project.project_root = Some(root);
    let size = vec2(1420., 800.);
    draw(&ctx, &mut app, size, vec![]);
    let text = draw(&ctx, &mut app, size, vec![]);
    assert!(text.contains("Projeto ç ã é 😀"), "{text}");
    assert!(text.contains("chapters\nintro.tex"), "{text}");
}

#[test]
fn toolbars_and_diff_panels_across_styles() {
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
            modules: Modules::ALL,
            pdf_window: false,
            ..Default::default()
        });
        app.buffers[0] =
            DocumentBuffer::new(Some("paper.tex".into()), BufferKind::Document, "text");
        app.show_pdf = true;
        for size in [vec2(680., 540.), vec2(1920., 1080.)] {
            assert!(!draw(&ctx, &mut app, size, vec![]).is_empty(), "{style}");
        }
        assert!(
            app.docks().iter().any(|(panel, _)| *panel == Panel::Pdf),
            "{style}"
        );
        app.diffs.active = Some(0);
        assert!(
            !app.docks().iter().any(|(panel, _)| *panel == Panel::Pdf),
            "{style}"
        );
        app.diffs.active = None;
        assert!(app.show_pdf && app.docks().iter().any(|(panel, _)| *panel == Panel::Pdf));
    }
}

#[test]
fn compact_document_toolbar_keeps_modes_and_build() {
    for id in ["orchard", "studio", "doll"] {
        let (ctx, mut app) = bare_app(Config {
            ui_style: id.into(),
            ..Default::default()
        });
        app.buffers[0] =
            DocumentBuffer::new(Some("paper.tex".into()), BufferKind::Document, "text");
        let text = draw(&ctx, &mut app, vec2(680., 540.), vec![]);
        assert!(
            text.contains("Source") && text.contains("Fast") && text.contains("Compile"),
            "{id} {text}"
        );
    }
}

#[test]
fn live_style_switch_preserves_visible_text() {
    let ctx = Context::default();
    let config = Config {
        ui_style: "modern_gui".into(),
        show_hints_on_startup: false,
        inline_preview: false,
        word_wrap: false,
        ..Default::default()
    };
    let mut app = Texterm::new(
        &eframe::CreationContext::_new_kittest(ctx.clone()),
        config,
        Strings::default(),
        None,
        false,
    );
    app.notices = None;
    let source = "anchor ç ã é 😀";
    app.buffers[0] = DocumentBuffer::new(None, BufferKind::Document, source);
    let mut frame = eframe::Frame::_new_kittest();
    let mut prior = None;
    for style in [
        "modern_gui",
        "tui",
        "code",
        "orchard",
        "studio",
        "blocks",
        "doll",
        "modern_gui",
        "tui",
        "modern_gui",
    ] {
        if style != app.config.ui_style {
            let mut draft = app.config.clone();
            draft.ui_style = style.into();
            ui::styles::switch(&mut draft, &app.config.ui_style);
            app.set_config(draft, &ctx);
        }
        let input = || egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(900., 600.))),
            ..Default::default()
        };
        ctx.run_ui(input(), |ui| app.ui(ui, &mut frame))
            .textures_delta
            .clear();
        let mut out = ctx.run_ui(input(), |ui| app.ui(ui, &mut frame));
        out.textures_delta.clear();
        assert_eq!(app.buffers[0].rope().to_string(), source);
        let p = crate::theme::palette(&app.config);
        let v = &ctx.global_style().visuals;
        for (fg, bg) in [(p.fg, p.bg), (v.text_color(), v.window_fill)] {
            assert!(fg.a() > 0 && fg != bg);
        }
        let cache = &app.layout_cache;
        assert!(cache.base_height() > 0. && cache.height().is_finite());
        assert!((0.0..=cache.height()).contains(&cache.scroll));
        let text = out
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text().contains(source) => {
                    let rect = Rect::from_min_size(t.pos, t.galley.size());
                    assert!(
                        rect.intersect(s.clip_rect)
                            .intersect(app.editor_rect)
                            .is_positive()
                    );
                    Some(t.galley.clone())
                }
                _ => None,
            })
            .expect("editor text");
        if let Some(old) = prior {
            assert!(!std::sync::Arc::ptr_eq(&old, &text));
        }
        prior = Some(text);
    }
}

#[test]
fn list_edits_keep_scroll_origin_and_paint_the_caret_in_full_frames() {
    for style in ["tui", "modern_gui"] {
        for fast in [false, true] {
            let ctx = Context::default();
            let config = Config {
                ui_style: style.into(),
                show_hints_on_startup: false,
                inline_preview: fast,
                fast_render_enabled: true,
                word_wrap: true,
                relative_line_numbers: false,
                line_numbers: true,
                cursor_color: Some([17, 231, 129, 255]),
                cursor_width: 2.,
                ..Default::default()
            };
            let mut app = Texterm::new(
                &eframe::CreationContext::_new_kittest(ctx.clone()),
                config,
                Strings::default(),
                None,
                false,
            );
            app.notices = None;
            app.bindings = Bindings::parse(keybinds::template()).unwrap();
            let env = if fast { "enumerate" } else { "itemize" };
            let prefix = format!(
                "{}\r\n{}\\begin{{{env}}}\r\n  \\item ç ã é 🙂",
                "wrap ".repeat(120),
                "anchor\r\n".repeat(60)
            );
            let source = format!("{prefix}\r\n\\end{{{env}}}\r\n{}", "tail\r\n".repeat(50));
            app.buffers[0] = DocumentBuffer::new(None, BufferKind::Document, &source);
            let mut frame = eframe::Frame::_new_kittest();
            let mut run = |app: &mut Texterm, events, focused| {
                ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800., 600.))),
                        time: Some(2.0),
                        focused,
                        events,
                        ..Default::default()
                    },
                    |ui| app.ui(ui, &mut frame),
                )
            };
            run(&mut app, vec![], true).textures_delta.clear();
            app.buffers[0].move_to(prefix.chars().count(), false);
            app.reveal_cursor = true;
            run(&mut app, vec![], true).textures_delta.clear();
            let mut baseline = None;
            for (step, input) in [
                (0, None),
                (1, Some((Key::Enter, Modifiers::NONE))),
                (2, Some((Key::Enter, Modifiers::SHIFT))),
                (3, Some((Key::Enter, Modifiers::NONE))),
                (4, Some((Key::Enter, Modifiers::SHIFT))),
                (3, Some((Key::Z, Modifiers::CTRL))),
                (2, Some((Key::Z, Modifiers::CTRL))),
                (1, Some((Key::Z, Modifiers::CTRL))),
                (0, Some((Key::Z, Modifiers::CTRL))),
                (1, Some((Key::Y, Modifiers::CTRL))),
                (0, Some((Key::Z, Modifiers::CTRL))),
            ] {
                for pass in 0..3 {
                    let events = input
                        .filter(|_| pass == 0)
                        .map(|(key, modifiers)| Event::Key {
                            key,
                            physical_key: None,
                            pressed: true,
                            repeat: false,
                            modifiers,
                        })
                        .into_iter()
                        .collect();
                    let mut full_output = run(&mut app, events, step != 4 || pass != 2);
                    full_output.textures_delta.clear();
                    if step == 4 && pass == 2 {
                        assert!(ctx.memory(|m| m.has_focus(app.editor_id())));
                        assert!(!ctx.read_response(app.editor_id()).unwrap().has_focus());
                    }
                    assert_eq!(app.active().line(), 62 + step);
                    if step == 0 {
                        assert_eq!(*app.active().rope(), source.as_str());
                    }
                    let mut origin = None;
                    let mut cursor = None;
                    for clipped in &full_output.shapes {
                        match &clipped.shape {
                            egui::Shape::Text(t) if t.galley.text() == "61" => origin = Some(t.pos),
                            egui::Shape::Rect(r)
                                if r.fill == egui::Color32::from_rgb(17, 231, 129) =>
                            {
                                let visible = r
                                    .rect
                                    .intersect(clipped.clip_rect)
                                    .intersect(app.editor_rect);
                                assert!(
                                    visible.width() * ctx.pixels_per_point() >= 1.
                                        && visible.height() >= 2.
                                        && r.fill.a() > 0
                                );
                                cursor = Some(visible.center());
                            }
                            egui::Shape::Rect(r) if r.fill.a() == 255 => {
                                assert!(!cursor.is_some_and(|p| {
                                    r.rect.intersect(clipped.clip_rect).contains(p)
                                }));
                            }
                            _ => {}
                        }
                    }
                    assert!(
                        cursor.is_some(),
                        "{style} fast={fast} step={step} pass={pass} focus={:?}",
                        ctx.memory(|m| m.focused())
                    );
                    let measured = (
                        app.layout_cache.scroll,
                        origin.expect("visible gutter anchor"),
                    );
                    assert!(measured.0 > 0.);
                    assert_eq!(
                        *baseline.get_or_insert(measured),
                        measured,
                        "{style} fast={fast} step={step} pass={pass}"
                    );
                }
            }
        }
    }
}

#[test]
fn preview_frames_fit_docked_editor_and_preserve_accent_clicks() {
    for style in ["tui", "modern_gui"] {
        for size in [vec2(800., 600.), vec2(1280., 720.)] {
            let ctx = Context::default();
            let config = Config {
                ui_style: style.into(),
                show_hints_on_startup: false,
                inline_preview: true,
                fast_render_enabled: true,
                enable_viewer_tabs: false,
                scrollbar_mode: "always".into(),
                ..Default::default()
            };
            let mut app = Texterm::new(
                &eframe::CreationContext::_new_kittest(ctx.clone()),
                config,
                Strings::default(),
                None,
                false,
            );
            app.notices = None;
            app.show_pdf = true;
            let source = r"edit
\begin{lstlisting}[language=Rust]
let x = 1;
\end{lstlisting}
\begin{tikzpicture}
a
b
c
d
e
f
g
\caption{Mec\^anica}
\end{tikzpicture}
\section{Implementa\c{c}\~ao}
\begin{itemize}
\item quadril\'ateros
\end{itemize}
tr\^es"
                .replace('\n', "\r\n");
            app.buffers[0] = DocumentBuffer::new(None, BufferKind::Document, &source);
            let mut frame = eframe::Frame::_new_kittest();
            let mut run = |app: &mut Texterm, events| {
                ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                        events,
                        ..Default::default()
                    },
                    |ui| app.ui(ui, &mut frame),
                )
            };
            run(&mut app, vec![]).textures_delta.clear();
            let mut out = run(&mut app, vec![]);
            out.textures_delta.clear();
            let label = |name: &str| {
                out.shapes
                    .iter()
                    .find_map(|s| match &s.shape {
                        egui::Shape::Text(t) if t.galley.text() == name => {
                            let r = Rect::from_min_size(t.pos, t.galley.size());
                            assert!(
                                s.clip_rect.expand(0.5).contains_rect(r),
                                "{name} {r:?} {:?}",
                                s.clip_rect
                            );
                            Some(r)
                        }
                        _ => None,
                    })
                    .unwrap_or_else(|| panic!("missing {name} {style} {size:?}"))
            };
            let text_column = ctx.read_response(app.editor_id()).unwrap().rect;
            let mut content_rect = app.editor_rect;
            content_rect.min.x = text_column.left();
            content_rect.max.x -= app.config.scrollbar_width + 4.;
            let caption = label("Mecânica");
            for name in ["Rust", "TikZ"] {
                let badge = label(name);
                let border = out
                    .shapes
                    .iter()
                    .find_map(|s| match &s.shape {
                        egui::Shape::Rect(r)
                            if r.stroke.width > 0.
                                && r.rect.width() > 100.
                                && r.rect.contains_rect(badge)
                                && r.rect.left() >= text_column.left() - 1. =>
                        {
                            assert!(s.clip_rect.expand(0.5).contains_rect(r.rect));
                            Some(r.rect)
                        }
                        _ => None,
                    })
                    .expect("card border");
                assert!(
                    border.right() <= content_rect.right(),
                    "{border:?} {content_rect:?}"
                );
                assert!(badge.center().x > border.center().x);
                if name == "TikZ" {
                    assert!((border.height() - 10. * app.layout_cache.base_height()).abs() <= 1.);
                    assert!(border.center().distance(caption.center()) <= 1.);
                }
            }
            for name in ["Implementação", "quadriláteros", "três"] {
                label(name);
            }
            let pos = caption.right_center() - vec2(1., 0.);
            run(
                &mut app,
                vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed: true,
                        modifiers: Modifiers::NONE,
                    },
                ],
            )
            .textures_delta
            .clear();
            let expected = source.split_once("nica}").unwrap().0.chars().count() + 4;
            assert_eq!(app.active().cursor, expected);
            run(&mut app, vec![]).textures_delta.clear();
            assert_eq!(*app.active().rope(), source.as_str());
            assert_eq!(app.active().line(), 12);
        }
    }
}

#[test]
fn sync_highlight_paints_only_selected_glyphs_across_wraps() {
    let source = "ç ã é 🙂\r\nantes descaracterização incompreensibilidade fim";
    for style in ["tui", "modern_gui"] {
        let ctx = Context::default();
        let mut app = Texterm::new(
            &eframe::CreationContext::_new_kittest(ctx.clone()),
            Config {
                ui_style: style.into(),
                show_hints_on_startup: false,
                word_wrap: true,
                inline_preview: false,
                ..plain()
            },
            Strings::default(),
            None,
            false,
        );
        app.notices = None;
        app.buffers[0] = DocumentBuffer::new(None, BufferKind::Document, source);
        let [r, g, b, a] = app.config.synctex_color;
        let fill = egui::Color32::from_rgba_unmultiplied(r, g, b, a);
        for (prefix, word, width) in [
            ("antes descaracterização ", "incompreensibilidade", 300.),
            ("antes ", "descaracterização", 300.),
            ("antes descaracterização ", "incompreensibilidade", 170.),
        ] {
            let start = app.buffers[0].rope().line_to_char(1) + prefix.chars().count();
            let span = start..start + word.chars().count();
            crate::compiler::synctex::apply_jump(&mut app.buffers[0], span.clone(), true);
            let mut full_output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 480.))),
                    focused: true,
                    ..Default::default()
                },
                |ui| {
                    app.sync_highlight = Some((span.clone(), ui.input(|i| i.time)));
                    ui.memory_mut(|m| m.request_focus(app.editor_id()));
                    app.editor(ui);
                },
            );
            full_output.textures_delta.clear();
            let selected = app.buffers[0].selected();
            assert_eq!(app.buffers[0].rope().slice(selected.clone()), word);
            let mut painted = Vec::new();
            let mut expected = Vec::new();
            for shape in &full_output.shapes {
                match &shape.shape {
                    egui::Shape::Rect(r) if r.fill == fill => {
                        painted.push(r.rect.intersect(shape.clip_rect));
                    }
                    egui::Shape::Text(t) if t.galley.text() == source => {
                        // Does an independent calculation from the drawn letters.
                        let mut index = 0;
                        for row in &t.galley.rows {
                            let mut cells = Rect::NOTHING;
                            for glyph in &row.glyphs {
                                if selected.contains(&index) {
                                    cells = cells.union(glyph.logical_rect());
                                }
                                index += 1;
                            }
                            index += usize::from(row.ends_with_newline);
                            if cells.is_positive() {
                                let mut rect = row.rect().translate(t.pos.to_vec2());
                                rect.min.x += cells.left();
                                rect.max.x = t.pos.x + row.pos.x + cells.right();
                                expected.push(rect);
                            }
                        }
                    }
                    _ => {}
                }
            }
            assert!(!expected.is_empty());
            if width == 170. {
                assert!(expected.len() > 1);
            }
            assert_eq!(
                painted.len(),
                expected.len(),
                "{style} {word} width={width}"
            );
            for (actual, target) in painted.iter().zip(&expected) {
                for (a, b) in [
                    (actual.left(), target.left()),
                    (actual.right(), target.right()),
                    (actual.top(), target.top()),
                    (actual.bottom(), target.bottom()),
                ] {
                    assert!(
                        (a - b).abs() <= 0.75,
                        "{style} {word} width={width}: {actual:?} != {target:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn focused_editor_paints_visible_caret_after_selection() {
    for style in ["tui", "modern_gui"] {
        let ctx = Context::default();
        let config = Config {
            ui_style: style.into(),
            show_hints_on_startup: false,
            cursor_blink: true,
            cursor_color: Some([17, 231, 129, 255]),
            ..Default::default()
        };
        let mut app = Texterm::new(
            &eframe::CreationContext::_new_kittest(ctx.clone()),
            config,
            Strings::default(),
            None,
            false,
        );
        app.notices = None;
        for fast in [false, true] {
            app.config.inline_preview = fast;
            app.buffers[0] = DocumentBuffer::new(None, BufferKind::Document, "ç ã é 🙂\r\nnext");
            for span in [0..0, 2..5] {
                crate::compiler::synctex::apply_jump(&mut app.buffers[0], span, true);
                app.reveal_cursor = true;
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(640., 480.))),
                        focused: true,
                        ..Default::default()
                    },
                    |ui| {
                        ui.memory_mut(|m| m.request_focus(app.editor_id()));
                        app.editor(ui);
                    },
                );
                output.textures_delta.clear();
                assert!(
                    output
                        .shapes
                        .iter()
                        .any(|s| matches!(&s.shape, egui::Shape::Rect(r)
                        if r.fill == egui::Color32::from_rgb(17, 231, 129) && r.fill.a() > 0
                        && r.rect.intersect(s.clip_rect).is_positive())),
                    "{style} fast={fast}"
                );
            }
        }
    }
}

#[test]
fn fast_preview_needs_both_flags_and_clicking_a_tall_block_reveals_source() {
    let ctx = Context::default();
    let creation = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut app = Texterm::new(
        &creation,
        Config {
            show_hints_on_startup: false,
            ..Default::default()
        },
        Strings::default(),
        None,
        false,
    );
    app.notices = None;
    let source = "edit\n\\begin{figure}\n\\includegraphics{missing.png}\n\\caption{Example}\n\\end{figure}\nnext";
    app.buffers[0] = DocumentBuffer::new(None, BufferKind::Document, source);
    let run = |app: &mut Texterm, events| {
        ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(640., 480.))),
                events,
                ..Default::default()
            },
            |ui| app.editor(ui),
        )
        .textures_delta
        .clear();
    };
    for (preview, render) in [
        (false, true),
        (true, true),
        (true, false),
        (false, false),
        (true, true),
    ] {
        app.config.inline_preview = preview;
        app.config.fast_render_enabled = render;
        run(&mut app, vec![]);
        let base = app.layout_cache.base_height();
        assert_eq!(app.layout_cache.top(4), 4. * base);
        assert_eq!(app.layout_cache.top(5) > 5. * base, preview && render);
    }
    let rect = ctx.read_response(app.editor_id()).unwrap().rect;
    let pos = rect.min + vec2(34., app.layout_cache.top(5) - 4.);
    let button = |pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    run(&mut app, vec![Event::PointerMoved(pos), button(true)]);
    assert_eq!(app.active().line(), 1);
    assert!(app.active().column() > 0);
    run(&mut app, vec![button(false)]);
    assert_eq!(app.active().line(), 1);
    assert_eq!(app.layout_cache.top(5), 5. * app.layout_cache.base_height());
    assert_eq!(*app.active().rope(), source);

    let source = format!(
        "first\n\\begin{{lstlisting}}\n{}\\end{{lstlisting}}\nlast",
        "let n = 0;\n".repeat(120)
    );
    app.buffers[0] = DocumentBuffer::new(None, BufferKind::Document, &source);
    app.buffers[0].move_to(source.len(), false);
    app.reveal_cursor = true;
    run(&mut app, vec![]);
    run(&mut app, vec![]);
    assert!(app.layout_cache.scroll > app.layout_cache.top(50));
    let pos = app.editor_rect.center();
    run(
        &mut app,
        vec![
            Event::PointerMoved(pos),
            Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            },
        ],
    );
    assert_eq!(app.active().line(), 1);
    run(
        &mut app,
        vec![Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        }],
    );
    assert_eq!(app.active().line(), 1);
    assert!(app.layout_cache.scroll < app.layout_cache.top(2));
}

#[test]
fn separator_and_blank_line_keep_distinct_fold_controls() {
    let ctx = Context::default();
    let creation = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut app = Texterm::new(
        &creation,
        Config {
            show_hints_on_startup: false,
            ..Default::default()
        },
        Strings::default(),
        None,
        false,
    );
    app.notices = None;
    let mut frame = eframe::Frame::_new_kittest();
    for nl in ["\n", "\r\n"] {
        for preview in [false, true] {
            app.config.inline_preview = preview;
            app.config.word_wrap = true;
            let text = [r"\section{A}", "body", "%=====", "", r"\section{B}", "next"].join(nl);
            app.buffers[0] = DocumentBuffer::new(None, BufferKind::Document, &text);
            app.buffers[0].fold_all();
            let mut run = |app: &mut Texterm, events| {
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(640., 480.))),
                        events,
                        ..Default::default()
                    },
                    |ui| app.ui(ui, &mut frame),
                );
                output.textures_delta.clear();
                for shape in output.shapes {
                    if let egui::Shape::Text(text) = shape.shape {
                        assert!(
                            !text.galley.text().contains("use of widget"),
                            "{}",
                            text.galley.text()
                        );
                    }
                }
            };
            run(&mut app, vec![]);
            let fold = |line: usize| {
                ctx.read_response(app.editor_id().with(("fold", line)))
                    .unwrap()
                    .rect
            };
            let first = fold(0);
            let second = fold(4);
            assert!(second.top() > first.bottom() + first.height());
            let pos = second.center();
            let button = |pressed| Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            };
            run(&mut app, vec![Event::PointerMoved(pos), button(true)]);
            run(&mut app, vec![button(false)]);
            assert_eq!(
                app.active().collapsed.iter().copied().collect::<Vec<_>>(),
                [0]
            );
            run(&mut app, vec![]);
        }
    }
}

#[test]
fn resize_coalesces_moves_and_commits_the_release_position() {
    let ctx = Context::default();
    let rect = Rect::from_min_size(Pos2::ZERO, vec2(900., 600.));
    let mut drag = ResizeDrag {
        geometry: WindowResize {
            viewport: egui::ViewportId::ROOT,
            outer: rect,
            inner_size: rect.size(),
            pointer: Pos2::ZERO,
            direction: ResizeDirection::SouthEast,
        },
        pending: None,
        last_sent: None,
        captured: true,
    };
    let start = std::time::Instant::now();
    for (ms, expected) in [(0, true), (8, false), (15, false), (16, true), (17, false)] {
        let pos = pos2(ms as f32, ms as f32);
        drag.pending = Some(pos);
        drag.flush(&ctx, start + std::time::Duration::from_millis(ms));
        let mut output = ctx.run_ui(Default::default(), |_| {});
        let commands = &output.viewport_output[&egui::ViewportId::ROOT].commands;
        assert_eq!(
            commands.contains(&ViewportCommand::InnerSize(rect.size() + pos.to_vec2())),
            expected
        );
        assert!(!commands.contains(&ViewportCommand::OuterPosition(Pos2::ZERO)));
        output.textures_delta.clear();
    }
    let target = drag.geometry.update(&ctx, pos2(19., 19.));
    assert_eq!(target.size(), vec2(919., 619.));
}

#[test]
fn alt_resize_keeps_editor_frozen_until_final_size_arrives() {
    let ctx = Context::default();
    let creation = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut app = Texterm::new(
        &creation,
        Config {
            word_wrap: true,
            show_hints_on_startup: false,
            ..Default::default()
        },
        Strings::default(),
        None,
        false,
    );
    app.notices = None;
    app.buffers[0] = DocumentBuffer::new(None, BufferKind::Document, &"word ".repeat(120));
    let mut frame = eframe::Frame::_new_kittest();
    let mut draw = |app: &mut Texterm, width, events| {
        let rect = Rect::from_min_size(Pos2::ZERO, vec2(width, 600.));
        let mut input = egui::RawInput {
            screen_rect: Some(rect),
            events,
            ..Default::default()
        };
        app.raw_input_hook(&ctx, &mut input);
        ctx.run_ui(input, |ui| app.ui(ui, &mut frame))
            .textures_delta
            .clear();
    };
    let button = |x, pressed| Event::PointerButton {
        pos: pos2(x, 300.),
        button: PointerButton::Secondary,
        pressed,
        modifiers: Modifiers::ALT,
    };
    draw(&mut app, 900., vec![]);
    let before = app.editor_rect;
    draw(&mut app, 900., vec![button(800., true)]);
    draw(&mut app, 900., vec![Event::PointerMoved(pos2(720., 300.))]);
    draw(&mut app, 820., vec![Event::PointerMoved(pos2(700., 300.))]);
    assert_eq!(app.editor_rect, before);
    draw(&mut app, 820., vec![button(680., false)]);
    assert_eq!(app.editor_rect, before);
    draw(&mut app, 780., vec![]);
    assert!((app.editor_rect.width() - (before.width() - 120.)).abs() < 1.);
    assert!(
        app.secondary_resize.is_none() && app.resize_commit.is_none() && app.resize_until.is_none()
    );
}

#[test]
fn problems_splitter_stays_above_live_strip_and_status() {
    for style in ["tui", "modern_gui"] {
        let ctx = Context::default();
        let creation = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = Texterm::new(
            &creation,
            Config {
                ui_style: style.into(),
                show_hints_on_startup: false,
                show_problems_panel: true,
                show_status_bar: true,
                ..plain()
            },
            Strings::default(),
            None,
            false,
        );
        app.notices = None;
        app.buffers[0] = DocumentBuffer::new(None, BufferKind::Document, "$x$");
        app.buffers[0].move_to(2, false);
        let mut frame = eframe::Frame::_new_kittest();
        let mut run = |app: &mut Texterm| {
            ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(960., 640.))),
                    ..Default::default()
                },
                |ui| app.ui(ui, &mut frame),
            )
            .textures_delta
            .clear();
        };
        let dock = |panel: Panel| Id::new(("dock", panel));
        let panel = |id: Id| {
            egui::containers::PanelState::load(&ctx, id)
                .unwrap()
                .outer_rect
        };
        run(&mut app);
        std::thread::sleep(std::time::Duration::from_millis(110));
        run(&mut app);
        let strip = panel(dock(Panel::Strip));
        let problems = panel(dock(Panel::Problems));
        assert!(strip.height() > 20.);
        assert!(app.editor_rect.bottom() <= problems.top() + 1.);
        assert!(problems.bottom() <= strip.top() + 1.);
        let status = if style == "tui" {
            "statusline"
        } else {
            "status_bar"
        };
        assert!(strip.bottom() <= panel(Id::new(status)).top() + 1.);
        app.buffers[0].move_to(3, false);
        run(&mut app);
        assert!(panel(dock(Panel::Problems)).bottom() > strip.top() + 10.);
    }
}

#[test]
fn warning_click_opens_nested_source_and_focuses_editor() {
    let dir = tempfile::tempdir().unwrap();
    let main = dir.path().join("main.tex");
    let child = dir.path().join("chapters/one.tex");
    std::fs::create_dir(child.parent().unwrap()).unwrap();
    std::fs::write(&main, r"\documentclass{article}\input{chapters/one}").unwrap();
    std::fs::write(&child, format!("{}ç ã é 🙂", "line\r\n".repeat(120))).unwrap();
    let ctx = Context::default();
    let creation = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut app = Texterm::new(
        &creation,
        Config {
            show_hints_on_startup: false,
            show_project_tree: false,
            show_problems_panel: true,
            remember_project_state: false,
            ..Default::default()
        },
        Strings::default(),
        None,
        false,
    );
    app.notices = None;
    app.show_pdf = false;
    app.buffers[0] = DocumentBuffer::open(main.clone(), BufferKind::Document).unwrap();
    app.project.main_tex = Some(main.clone());
    app.compiler_tab = false;
    app.compiler_issues.push(Diagnostic {
        path: Some("chapters/one.tex".into()),
        line: 121,
        column: 7,
        length: 1,
        package: None,
        warning: true,
        compiler: true,
        message: "nested warning".into(),
    });
    let mut frame = eframe::Frame::_new_kittest();
    let mut run = |app: &mut Texterm, events| {
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(960., 640.))),
                events,
                ..Default::default()
            },
            |ui| app.ui(ui, &mut frame),
        );
        out.textures_delta.clear();
        out.shapes.iter().find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text() == "nested warning" => {
                Some(t.pos + t.galley.size() * 0.5)
            }
            _ => None,
        })
    };
    run(&mut app, vec![]);
    let pos = run(&mut app, vec![]).unwrap();
    let button = |pressed| Event::PointerButton {
        pos,
        pressed,
        button: PointerButton::Primary,
        modifiers: Modifiers::NONE,
    };
    run(&mut app, vec![Event::PointerMoved(pos), button(true)]);
    run(&mut app, vec![button(false)]);
    run(&mut app, vec![]);
    assert_eq!(app.active().path.as_ref(), Some(&child));
    assert_eq!(app.project.main_tex, Some(main));
    assert_eq!(app.active().rope().char(app.active().cursor), '🙂');
    assert!(app.layout_cache.scroll > 0.);
    assert!(ctx.memory(|m| m.has_focus(app.editor_id())));
}
/// What any text editor does with the mouse and the page keys.
#[test]
fn mouse_and_page_keys_do_what_every_editor_does() {
    for style in ["tui", "modern_gui"] {
        let ctx = Context::default();
        let mut app = Texterm::new(
            &eframe::CreationContext::_new_kittest(ctx.clone()),
            Config {
                ui_style: style.into(),
                show_hints_on_startup: false,
                show_project_tree: false,
                modules: Modules::default().with(Module::Pdf, false),
                line_numbers: true,
                ..Default::default()
            },
            Strings::default(),
            None,
            false,
        );
        app.notices = None;
        app.watch = None;
        let text = "um dois três 🙂 fim\nação aqui\núltima linha";
        app.buffers[0] = DocumentBuffer::new(None, BufferKind::Document, text);
        let mut frame = eframe::Frame::_new_kittest();
        let mut time = 1.;
        let mut run = |app: &mut Texterm, events| {
            time += 0.05;
            ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(900., 640.))),
                    time: Some(time),
                    events,
                    ..Default::default()
                },
                |ui| app.ui(ui, &mut frame),
            )
            .textures_delta
            .clear();
        };
        let press = |pos, button, pressed| Event::PointerButton {
            pos,
            pressed,
            button,
            modifiers: Modifiers::NONE,
        };
        let primary = PointerButton::Primary;
        run(&mut app, vec![]);
        run(&mut app, vec![]);
        let area = ctx.read_response(app.editor_id()).unwrap().rect;
        let row = area.height() / 3.;
        let cell = ctx.fonts_mut(|f| {
            f.glyph_width(
                &FontId::new(app.config.editor_font_size, app.font.clone()),
                '0',
            )
        });
        let place = |line: f32, column: f32| area.min + vec2(column * cell, (line + 0.5) * row);

        // Below the text, dragging up: from the end of the text.
        let (below, first) = (place(9., 2.), place(0., 3.));
        run(
            &mut app,
            vec![Event::PointerMoved(below), press(below, primary, true)],
        );
        run(&mut app, vec![Event::PointerMoved(first)]);
        run(
            &mut app,
            vec![Event::PointerMoved(first), press(first, primary, false)],
        );
        assert_eq!(app.active().selected(), 3..text.chars().count(), "{style}");

        // The right button keeps what is selected under it.
        let inside = place(1., 2.);
        let secondary = PointerButton::Secondary;
        run(
            &mut app,
            vec![Event::PointerMoved(inside), press(inside, secondary, true)],
        );
        run(&mut app, vec![press(inside, secondary, false)]);
        assert_eq!(app.active().selected(), 3..text.chars().count(), "{style}");
        egui::Popup::close_all(&ctx);
        run(&mut app, vec![]);

        // Two clicks take a word, and dragging from there takes more words.
        for _ in 0..12 {
            run(&mut app, vec![]);
        }
        let word = place(1., 1.5);
        run(
            &mut app,
            vec![Event::PointerMoved(word), press(word, primary, true)],
        );
        run(&mut app, vec![press(word, primary, false)]);
        run(&mut app, vec![press(word, primary, true)]);
        let selected = |app: &Texterm| {
            let buffer = app.active();
            buffer.rope().slice(buffer.selected()).to_string()
        };
        assert_eq!(selected(&app), "ação", "{style}");
        let next = place(1., 7.);
        run(&mut app, vec![Event::PointerMoved(next)]);
        run(
            &mut app,
            vec![Event::PointerMoved(next), press(next, primary, false)],
        );
        assert_eq!(selected(&app), "ação aqui", "{style}");

        // A line number takes its line.
        for _ in 0..12 {
            run(&mut app, vec![]);
        }
        let number = pos2(app.editor_rect.left() + 6., word.y);
        run(
            &mut app,
            vec![Event::PointerMoved(number), press(number, primary, true)],
        );
        run(&mut app, vec![press(number, primary, false)]);
        assert_eq!(selected(&app), "ação aqui\n", "{style}");

        app.buffers[0] =
            DocumentBuffer::new(None, BufferKind::Document, &"ç linha 🙂\n".repeat(300));
        ctx.memory_mut(|m| m.request_focus(app.editor_id()));
        run(&mut app, vec![]);
        let key = |key| Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        run(&mut app, vec![key(Key::PageDown)]);
        run(&mut app, vec![]);
        let page = app.active().line();
        assert!(page > 10, "{style} {page}");
        assert!(app.layout_cache.scroll > 0., "{style}");
        run(&mut app, vec![key(Key::PageDown)]);
        assert_eq!(app.active().line(), page * 2);
        run(&mut app, vec![key(Key::PageUp)]);
        assert_eq!(app.active().line(), page);
    }
}

#[test]
fn all_dividers_commit_on_release_at_800x600() {
    for style in ["tui", "modern_gui"] {
        let root = tempfile::tempdir().unwrap();
        let ctx = Context::default();
        let creation = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = Texterm::new(
            &creation,
            Config {
                ui_style: style.into(),
                show_hints_on_startup: false,
                show_project_tree: true,
                show_problems_panel: true,
                modules: Modules::default().with(Module::Ai, true),
                ai_include_active_context: false,
                ..plain()
            },
            Strings::default(),
            None,
            false,
        );
        // Another test may save its own settings meanwhile.
        app.watch = None;
        app.notices = None;
        app.project = Project::open(root.path().to_owned()).unwrap();
        app.project.restore(&mut app.config).unwrap();
        app.show_pdf = true;
        app.chat.as_mut().unwrap().open = true;
        // The side bars of the graphical style take their own space.
        let bars = if style == "tui" { 0. } else { 100. };
        let size = vec2(800. + bars, 600.);
        let mut frame = eframe::Frame::_new_kittest();
        let mut run = |app: &mut Texterm, events| {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                    events,
                    ..Default::default()
                },
                |ui| app.ui(ui, &mut frame),
            );
            out.textures_delta.clear();
            let guide = app.split_drag.map(|_| {
                let accent = crate::theme::palette(&app.config).hot;
                out.shapes
                    .iter()
                    .rev()
                    .find_map(|s| match &s.shape {
                        egui::Shape::LineSegment { points, stroke } if stroke.color == accent => {
                            Some(Rect::from_two_pos(points[0], points[1]).center())
                        }
                        _ => None,
                    })
                    .expect("drag guide")
            });
            (out.platform_output.cursor_icon, guide)
        };
        let button = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        run(&mut app, vec![]);
        run(&mut app, vec![]);
        for (pane, delta) in [
            (Panel::Tree, vec2(-100., 0.)),
            (Panel::Chat, vec2(100., 0.)),
            (Panel::Pdf, vec2(60., 0.)),
            (Panel::Problems, vec2(0., -400.)),
        ] {
            let grip = ctx.read_response(Id::new(("divider", pane))).unwrap().rect;
            let vertical = pane == Panel::Problems;
            assert_eq!(
                if vertical {
                    grip.height()
                } else {
                    grip.width()
                },
                8.
            );
            let start = grip.center();
            let end = start + delta;
            let before = app.project.splits;
            let cursor = run(&mut app, vec![Event::PointerMoved(start)]).0;
            assert_eq!(
                cursor,
                if vertical {
                    CursorIcon::ResizeVertical
                } else {
                    CursorIcon::ResizeHorizontal
                }
            );
            run(&mut app, vec![button(start, true)]);
            assert_eq!(app.split_drag.unwrap().initial.pane, pane);
            let layout = (app.editor_rect, app.pdf_bounds);
            let mut guide = |pos| {
                let line = run(&mut app, vec![Event::PointerMoved(pos)]).1.unwrap();
                assert_eq!((app.editor_rect, app.pdf_bounds), layout);
                assert_eq!(app.project.splits, before);
                line
            };
            let moved = guide(end);
            assert!((moved - start).dot(delta) > 0., "{style} {pane:?}");
            assert_eq!(guide(start), start);
            assert_eq!(guide(end), moved);
            assert_eq!(config::SplitSizes::load(root.path()).unwrap(), before);
            run(&mut app, vec![button(end, false)]);
            run(&mut app, vec![]);
            let committed = ctx.read_response(Id::new(("divider", pane))).unwrap().rect;
            assert!((committed.center() - moved).length() < 1.);
            assert_ne!(app.project.splits, before, "{style} {pane:?}");
            assert_eq!(
                config::SplitSizes::load(root.path()).unwrap(),
                app.project.splits
            );
            assert!(
                app.editor_rect.width() >= 150. && app.editor_rect.height() >= 130.,
                "{style} {pane:?} {:?}",
                app.editor_rect
            );
            assert!(ctx.read_response(PdfView::id()).unwrap().rect.width() > 100.);
        }
        let mut reopened = Project::open(root.path().to_owned()).unwrap();
        reopened.restore(&mut Config::default()).unwrap();
        assert_eq!(reopened.splits, app.project.splits);
    }
}

#[test]
fn problems_splitter_stays_inside_the_editor_column() {
    let ctx = Context::default();
    let creation = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut app = Texterm::new(
        &creation,
        Config {
            show_hints_on_startup: false,
            show_project_tree: false,
            show_problems_panel: true,
            show_status_bar: false,
            problems_panel_height: 150.,
            ..plain()
        },
        Strings::default(),
        None,
        false,
    );
    app.notices = None;
    app.show_pdf = true;
    let mut frame = eframe::Frame::_new_kittest();
    let mut run = |app: &mut Texterm, events| {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(960., 640.))),
                events,
                ..Default::default()
            },
            |ui| app.ui(ui, &mut frame),
        );
        let palette = crate::theme::palette(&app.config);
        let highlighted = app.split_drag.is_some()
            || output.platform_output.cursor_icon == CursorIcon::ResizeVertical;
        let border = if highlighted {
            egui::Stroke::new(2., palette.hot)
        } else {
            egui::Stroke::new(1., palette.border)
        };
        let separators = output.shapes.iter().filter(|item| {
            matches!(&item.shape, egui::Shape::LineSegment { points, stroke }
                    if *stroke == border && points[0].y == points[1].y
                    && (points[0].y - app.editor_rect.bottom()).abs() < 1.
                    && points[0].x <= app.editor_rect.left()
                    && points[1].x >= app.editor_rect.right()
                    && points[1].x <= app.pdf_bounds.center().x + 1.)
        });
        assert_eq!(separators.count(), 1);
        output.textures_delta.clear();
        output.platform_output.cursor_icon
    };
    run(&mut app, vec![]);
    run(&mut app, vec![]);
    let pdf = ctx.read_response(PdfView::id()).unwrap().rect;
    let top = app.editor_rect.bottom();
    let grip = pos2(app.editor_rect.center().x, top);
    let outside = pos2(pdf.center().x, top);
    assert_ne!(
        run(&mut app, vec![Event::PointerMoved(outside)]),
        CursorIcon::ResizeVertical
    );
    assert_eq!(
        run(&mut app, vec![Event::PointerMoved(grip)]),
        CursorIcon::ResizeVertical
    );
    run(
        &mut app,
        vec![Event::PointerButton {
            pos: grip,
            button: PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        }],
    );
    let divider = app.split_drag.unwrap().initial;
    assert_eq!(divider.pane, Panel::Problems);
    assert!(divider.bounds.right() <= pdf.left());
    assert_eq!(
        run(&mut app, vec![Event::PointerMoved(outside)]),
        CursorIcon::ResizeVertical
    );
}

#[test]
fn resize_directions_and_pdf_splitter_follow_pointer() {
    use ResizeDirection::*;
    let rect = Rect::from_min_size(Pos2::ZERO, vec2(960., 640.));
    let drag = WindowResize {
        viewport: egui::ViewportId::ROOT,
        outer: rect,
        inner_size: rect.size(),
        pointer: Pos2::ZERO,
        direction: NorthWest,
    };
    let target = drag.target(pos2(850., 530.));
    assert_eq!(target.right_bottom(), rect.right_bottom());
    assert_eq!(target.size(), vec2(360., 240.));
    for (row, directions) in [
        [NorthWest, North, NorthEast],
        [West, South, East],
        [SouthWest, South, SouthEast],
    ]
    .into_iter()
    .enumerate()
    {
        for (col, dir) in directions.into_iter().enumerate() {
            let pos = pos2([80., 480., 880.][col], [60., 320., 580.][row]);
            assert_eq!(resize_direction(rect, pos), dir);
        }
    }
    let ctx = Context::default();
    let creation = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut app = Texterm::new(
        &creation,
        Config {
            show_hints_on_startup: false,
            show_project_tree: false,
            ..plain()
        },
        Strings::default(),
        None,
        false,
    );
    app.notices = None;
    app.show_pdf = true;
    let mut frame = eframe::Frame::_new_kittest();
    let mut run = |app: &mut Texterm, events| {
        ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(rect),
                events,
                ..Default::default()
            },
            |ui| app.ui(ui, &mut frame),
        )
        .textures_delta
        .clear();
    };
    run(&mut app, vec![]);
    let bounds = app.pdf_bounds;
    let start = bounds.center();
    let end = pos2(bounds.left() + bounds.width() * 0.7, start.y);
    let button = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    run(
        &mut app,
        vec![
            Event::PointerMoved(start),
            button(start, true),
            Event::PointerMoved(start + vec2(16., 0.)),
        ],
    );
    assert_eq!(app.split_drag.unwrap().initial.pane, Panel::Pdf);
    let original_editor = app.editor_rect;
    run(&mut app, vec![Event::PointerMoved(end)]);
    assert_eq!(app.editor_rect, original_editor);
    assert_eq!(app.project.splits.columns[Panel::Pdf as usize], 0.);
    run(&mut app, vec![button(end, false)]);
    assert!((app.project.splits.columns[Panel::Pdf as usize] - 0.3).abs() < 0.001);
    assert!(app.split_drag.is_none());
    assert!((ctx.read_response(PdfView::id()).unwrap().rect.left() - end.x).abs() < 2.);
    let mut input = egui::RawInput {
        screen_rect: Some(rect),
        events: [true, false]
            .map(|pressed| Event::PointerButton {
                pos: if pressed { end } else { end + vec2(50., 0.) },
                button: PointerButton::Secondary,
                pressed,
                modifiers: Modifiers::ALT,
            })
            .into(),
        ..Default::default()
    };
    app.raw_input_hook(&ctx, &mut input);
    assert!(input.events.is_empty());
    let mut out = ctx.run_ui(input, |ui| app.ui(ui, &mut frame));
    let commands = &out.viewport_output[&egui::ViewportId::ROOT].commands;
    assert!(app.secondary_resize.is_none());
    assert!(
        !commands
            .iter()
            .any(|cmd| matches!(cmd, ViewportCommand::BeginResize(_)))
    );
    assert!(commands.contains(&ViewportCommand::InnerSize(vec2(1010., 640.))));
    out.textures_delta.clear();
}

#[test]
fn pdf_dock_reserves_editor_space_and_recovers_when_closed() {
    let ctx = Context::default();
    let creation = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut app = Texterm::new(
        &creation,
        Config {
            show_hints_on_startup: false,
            show_project_tree: false,
            ..Default::default()
        },
        Strings::default(),
        None,
        false,
    );
    app.notices = None;
    let mut frame = eframe::Frame::_new_kittest();
    let mut render = |app: &mut Texterm| {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(960., 640.))),
            ..Default::default()
        };
        ctx.run_ui(input, |ui| app.ui(ui, &mut frame))
            .textures_delta
            .clear();
        app.editor_rect.width()
    };
    let full = render(&mut app);
    app.action(Action::TogglePdf, &ctx);
    let split = render(&mut app);
    assert!(
        split > full * 0.35 && split < full * 0.65,
        "{split} of {full}"
    );
    app.action(Action::TogglePdf, &ctx);
    assert_eq!(render(&mut app), full);
}

#[test]
#[ignore = "Requires LuaLaTeX, graphicx and Pdfium"]
fn local_tex_and_pdfium_integration() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("example doc.tex");
    let source = r"\documentclass{article}
\usepackage{graphicx}
\begin{document}
\input{sections/child}
\includegraphics[width=2cm]{sample.png}
\newpage
Second page.
\end{document}";
    fs::write(&path, source).unwrap();
    fs::create_dir(root.path().join("sections")).unwrap();
    let child = root.path().join("sections/child.tex");
    fs::write(&child, "First page.").unwrap();
    image::RgbImage::from_pixel(16, 16, image::Rgb([255, 0, 0]))
        .save(root.path().join("sample.png"))
        .unwrap();
    let mut c = Config::default();
    c.install_recipes(
        crate::recipes::parse_recipes(&crate::recipes::recipe_template(&c.recipes)).unwrap(),
    );
    c.active_recipe = c.recipes[1].name.clone();
    for mode in [runner::BuildMode::Draft, runner::BuildMode::Full] {
        let cache = runner::Cache::new(path.clone(), mode).unwrap();
        let rx = runner::run(&Context::default(), &c, cache.clone());
        let mut log = String::new();
        let mut steps = 0;
        loop {
            match rx.recv_timeout(std::time::Duration::from_secs(60)).unwrap() {
                runner::Progress::Step(..) => steps += 1,
                runner::Progress::Diagnostics(_)
                | runner::Progress::Skipped(..)
                | runner::Progress::Download(..)
                | runner::Progress::Missing(_) => {}
                runner::Progress::Line(line) => {
                    log.push_str(&line);
                    log.push('\n');
                }
                runner::Progress::Done(result) => {
                    assert!(result.unwrap(), "{log}");
                    break;
                }
            }
        }
        assert_eq!(steps, 1, "{log}");
        assert_eq!(fs::read_to_string(&path).unwrap(), source);
        assert!(path.with_extension("pdf").exists());
        let pdf = path.with_extension("pdf");
        let sync =
            crate::compiler::synctex::Index::load(&path, Some(&cache), Some(root.path())).unwrap();
        assert_eq!(sync.pages_for(&child, 0), [0]);
        assert!(sync.pages_for(&path, 6).contains(&1));
        for (index, recolor) in [(0, false), (1, true), (0, false)] {
            let document = crate::pdf_viewer::load(&pdf).unwrap();
            for (file, text, page) in [(&path, source, 1), (&child, "First page.", 0)] {
                let word = if page == 1 { "Second" } else { "First" };
                let start = text.find(word).unwrap();
                let words = crate::pdf_viewer::read_words(&document, page);
                let print = sync.print_of(file, start + 1, &[(page, words.clone())]);
                let print = print.unwrap();
                let (found, chars) = sync.source_at(page, print.point, &words).unwrap();
                assert_eq!((&found.path, chars), (file, start..start + word.len()));
            }
            let count = document.pages().len();
            let image = crate::pdf_viewer::render(
                &document,
                index,
                if recolor { 8000 } else { 1000 },
                recolor.then_some(([255; 4], [0, 0, 0, 255])),
            )
            .unwrap();
            assert_eq!(count, 2);
            assert!(image.size.iter().all(|&edge| edge <= 8192));
            if index == 0 {
                assert_eq!(
                    image
                        .pixels
                        .iter()
                        .any(|pixel| pixel.r() > 200 && pixel.g() < 50),
                    mode == runner::BuildMode::Full
                );
            }
            assert_eq!(image.pixels[0], egui::Color32::TRANSPARENT);
            assert!(image.pixels.iter().any(|pixel| pixel.a() == 255));
        }
    }
    runner::clean_build(&path, None).unwrap();
}

#[test]
#[ignore = "Requires LuaLaTeX, biblatex and Biber"]
fn references_recipe_resolves_local_bibliography_in_isolated_build() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("main.tex");
    fs::write(
        &path,
        r"\documentclass{article}
\usepackage[backend=biber]{biblatex}
\addbibresource{refs.bib}
\begin{document}
\cite{test}
\printbibliography
\end{document}",
    )
    .unwrap();
    fs::write(
        root.path().join("refs.bib"),
        "@book{test,title={Test},author={Author, A},year={2025}}",
    )
    .unwrap();
    let mut c = Config::default();
    c.install_recipes(
        crate::recipes::parse_recipes(&crate::recipes::recipe_template(&c.recipes)).unwrap(),
    );
    c.active_recipe = c.recipes[1].name.clone();
    let cache = runner::Cache::new(path.clone(), runner::BuildMode::Full).unwrap();
    let rx = runner::run(&Context::default(), &c, cache);
    let mut log = String::new();
    let mut steps = Vec::new();
    loop {
        match rx.recv_timeout(std::time::Duration::from_secs(90)).unwrap() {
            runner::Progress::Step(n, ..) => steps.push(n),
            runner::Progress::Diagnostics(_)
            | runner::Progress::Skipped(..)
            | runner::Progress::Download(..)
            | runner::Progress::Missing(_) => {}
            runner::Progress::Line(line) => {
                log.push_str(&line);
                log.push('\n');
            }
            runner::Progress::Done(result) => {
                assert!(result.unwrap(), "{log}");
                break;
            }
        }
    }
    assert!(steps.starts_with(&[1, 2, 3]), "{log}");
    assert!(path.with_extension("pdf").exists());
    assert!(!path.with_extension("bcf").exists());
    assert!(log.contains("Writing") && log.contains("main.bbl"), "{log}");
    c.recipes[1].steps.truncate(3);
    let cache = runner::Cache::new(path.clone(), runner::BuildMode::Full).unwrap();
    let rx = runner::run(&Context::default(), &c, cache);
    let mut skipped = Vec::new();
    loop {
        match rx.recv_timeout(std::time::Duration::from_secs(90)).unwrap() {
            runner::Progress::Skipped(i, n, _) => skipped.push((i, n)),
            runner::Progress::Done(result) => {
                assert!(result.unwrap());
                assert_eq!(skipped, [(2, 3), (3, 3)]);
                break;
            }
            _ => {}
        }
    }
    let cache = runner::Cache::new(path.clone(), runner::BuildMode::Draft).unwrap();
    let rx = runner::run(&Context::default(), &c, cache);
    let mut passes = vec![];
    loop {
        match rx.recv_timeout(std::time::Duration::from_secs(90)).unwrap() {
            runner::Progress::Step(2, ..) => panic!("Unchanged bibliography was rebuilt"),
            runner::Progress::Step(i, n, _) => passes.push((i, n)),
            runner::Progress::Done(result) => {
                assert!(result.unwrap());
                assert_eq!(passes, [(1, 1)]);
                break;
            }
            _ => {}
        }
    }
    runner::clean_build(&path, None).unwrap();
}

#[test]
fn cheatsheets_toggle_and_restore_pdf_focus() {
    let ctx = Context::default();
    let creation = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut app = Texterm::new(
        &creation,
        Config {
            show_hints_on_startup: false,
            show_project_tree: false,
            ..plain()
        },
        Strings::default(),
        None,
        false,
    );
    app.notices = None;
    app.bindings = Bindings::parse("[pdf_viewer]\ncheatsheet = '?'").unwrap();
    app.show_pdf = true;
    let mut frame = eframe::Frame::_new_kittest();
    let mut run = |app: &mut Texterm, events| {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(960., 640.))),
            events,
            ..Default::default()
        };
        ctx.run_ui(input, |ui| app.ui(ui, &mut frame))
            .textures_delta
            .clear();
    };
    let key = |key| Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    run(&mut app, vec![]);
    let pos = pos2(740., 300.);
    let button = |pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    run(
        &mut app,
        vec![Event::PointerMoved(pos), button(true), button(false)],
    );
    assert!(PdfView::focused(&ctx));
    for (k, expected) in [
        (Key::F11, Some(Action::KeyRef)),
        (Key::Questionmark, Some(Action::PdfRef)),
        (Key::F11, None),
        (Key::F11, Some(Action::PdfRef)),
        (Key::F11, None),
    ] {
        let mut release = key(k);
        if let Event::Key { pressed, .. } = &mut release {
            *pressed = false;
        }
        run(&mut app, vec![key(k), release]);
        assert_eq!(app.info, expected);
    }
    run(&mut app, vec![]);
    assert!(PdfView::focused(&ctx));
    for (k, action) in [
        (Key::F11, Action::PdfRef),
        (Key::Questionmark, Action::PdfRef),
    ] {
        let mut release = key(k);
        if let Event::Key { pressed, .. } = &mut release {
            *pressed = false;
        }
        run(&mut app, vec![key(k), release.clone()]);
        assert_eq!(app.info, Some(action));
        run(&mut app, vec![key(k), release]);
        assert_eq!(app.info, None);
        run(&mut app, vec![]);
        assert!(PdfView::focused(&ctx), "{k:?}");
    }
    run(
        &mut app,
        vec![key(Key::ArrowLeft), key(Key::J), Event::Text("j".into())],
    );
    assert!(PdfView::focused(&ctx));
    assert_eq!(app.active().len(), 0);
    let mut c = app.config.clone();
    c.inline_preview = true;
    app.set_config(c, &ctx);
    assert!(!app.show_pdf);
}

#[test]
fn alt_z_consumes_matching_text_without_inserting() {
    let ctx = Context::default();
    let creation = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut app = Texterm::new(
        &creation,
        Config {
            show_hints_on_startup: false,
            ..Default::default()
        },
        Strings::default(),
        None,
        false,
    );
    app.notices = None;
    app.buffers[0] = DocumentBuffer::new(None, BufferKind::Document, "ç ã é 🙂");
    let before = app.active().rope().to_string();
    let key = Event::Key {
        key: Key::Z,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::ALT,
    };
    let press = |app: &mut Texterm, events| {
        let mut input = egui::RawInput {
            events,
            ..Default::default()
        };
        eframe::App::raw_input_hook(app, &ctx, &mut input);
        ctx.run_ui(input, |ui| {
            ui.memory_mut(|m| m.request_focus(app.editor_id()));
            app.handle_input(ui.ctx());
        })
        .textures_delta
        .clear();
    };
    press(&mut app, vec![key, Event::Text("z".into())]);
    assert!(app.config.word_wrap);
    assert_eq!(app.active().rope().to_string(), before);
    // A letter that comes alone, or with another key, is still text.
    let common = Event::Key {
        key: Key::Z,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    press(&mut app, vec![common, Event::Text("z".into())]);
    press(&mut app, vec![Event::Text("ã".into())]);
    assert!(app.active().rope().to_string().starts_with("zã"));
}

#[test]
fn clearing_pin_restores_the_active_document_and_nearest_main() {
    let root = tempfile::tempdir().unwrap();
    let a = root.path().join("main.tex");
    let b = root.path().join("main2.tex");
    let child = root.path().join("folder/any.tex");
    std::fs::create_dir(child.parent().unwrap()).unwrap();
    for path in [&a, &b] {
        std::fs::write(path, r"\documentclass{article}").unwrap();
    }
    std::fs::write(&child, "body").unwrap();
    let creation = eframe::CreationContext::_new_kittest(Context::default());
    let mut app = Texterm::new(
        &creation,
        Config {
            remember_project_state: false,
            ..Default::default()
        },
        Strings::default(),
        None,
        false,
    );
    app.project = Project::open(root.path().to_owned()).unwrap();
    for pinned in [false, true, false] {
        app.project_request(Request::Main(pinned.then(|| b.clone())));
        for (file, automatic) in [(&a, &a), (&b, &b), (&child, &a), (&b, &b)] {
            assert!(app.open_project_file(file.clone()));
            assert_eq!(
                app.project.main_tex.as_ref(),
                Some(if pinned { &b } else { automatic })
            );
        }
    }
}
#[test]
fn project_file_routes_and_overwrite_confirmation() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("book");
    fs::create_dir_all(dir.join("chapters")).unwrap();
    let main = dir.join("main.tex");
    let child = dir.join("chapters/start.tex");
    fs::write(&main, r"\documentclass{article}\input{chapters/start}").unwrap();
    fs::write(&child, "% !TeX root = ../main.tex\nfirst").unwrap();
    let ctx = Context::default();
    let creation = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut app = Texterm::new(
        &creation,
        Config {
            enable_editor_tabs: false,
            enable_viewer_tabs: false,
            show_hints_on_startup: false,
            ..Default::default()
        },
        Strings::default(),
        None,
        false,
    );
    app.notices = None;
    app.project = Project::open(root.path().to_owned()).unwrap();
    app.project_request(Request::Open(main.clone()));
    app.project_request(Request::Open(child.clone()));
    assert_eq!(app.buffers.len(), 1);
    assert_eq!(
        crate::editor::clipboard_image::image_root(app.active(), &app.project),
        Some(dir.clone())
    );
    for name in [
        "notes.pdf",
        "photo.JPG",
        "test.webp",
        "photo.jpeg",
        "photo.png",
    ] {
        app.project_request(Request::Open(dir.join(name)));
        assert_eq!(app.active().path.as_ref(), Some(&child));
        assert_eq!(app.viewer.selected, Some(dir.join(name)));
        assert!(app.show_pdf);
    }
    app.action(Action::TogglePdf, &ctx);
    assert!(app.viewer.selected.is_none() && app.show_pdf);
    app.project_request(Request::Open(dir.join("photo.png")));
    app.project_request(Request::Open(dir.join("main.pdf")));
    assert!(app.viewer.selected.is_none());
    app.config.enable_editor_tabs = true;
    app.project_request(Request::Open(main.clone()));
    assert_eq!(app.buffers.len(), 2);
    for (op, name) in [
        (Operation::File, "main.tex"),
        (Operation::Folder, "chapters"),
    ] {
        app.project_request(Request::Edit(op, dir.clone(), name.into(), None));
        let (operation, base, conflict) = app.tree.overwrite.take().unwrap();
        assert_eq!(
            conflict.filename,
            if op == Operation::File {
                "main_1.tex"
            } else {
                "chapters_1"
            }
        );
        let filename = conflict.relative;
        assert!(dir.join(name).exists());
        assert!(fs::metadata(&child).unwrap().len() > 0);
        app.project_request(Request::Overwrite(operation, base, filename));
        assert!(app.notices.is_none(), "{:?}", app.notices);
        if op == Operation::File {
            assert_eq!(fs::read_to_string(&main).unwrap(), "");
        } else {
            assert!(dir.join(name).is_dir() && !child.exists());
        }
    }
}
#[test]
fn join_waits_for_all_unsaved_buffers() {
    let ctx = Context::default();
    let mut app = Texterm::new(
        &eframe::CreationContext::_new_kittest(ctx.clone()),
        Config::default(),
        Strings::default(),
        None,
        false,
    );
    let mut second = DocumentBuffer::new(None, BufferKind::Document, "");
    second.insert("ç ã é 🙂", 4);
    app.buffers.push(second);
    app.request(Pending::Join, &ctx);
    assert!(matches!(app.pending, Some(Pending::Join)));
    assert_eq!(app.buffers[1].rope().to_string(), "ç ã é 🙂");
}
#[test]
fn folder_change_waits_for_unsaved_buffers() {
    let creation = eframe::CreationContext::_new_kittest(Context::default());
    let mut app = Texterm::new(
        &creation,
        Config {
            show_hints_on_startup: false,
            ..Default::default()
        },
        Strings::default(),
        None,
        false,
    );
    app.buffers[0].insert("unsaved", 4);
    app.project_request(Request::Folder);
    assert!(matches!(app.pending, Some(Pending::Folder)));
    assert_eq!(app.buffers[0].rope().to_string(), "unsaved");
}
fn init_session_git(root: &Path) {
    assert!(
        std::process::Command::new("git")
            .args(["init", "-q", "-b", "main"])
            .env("GIT_TERMINAL_PROMPT", "0")
            .current_dir(root)
            .status()
            .unwrap()
            .success()
    );
}
#[test]
fn session_sync_requires_host_and_released_writer() -> io::Result<()> {
    use crate::{files::writer_lock::ProjectWriter, ui::collaboration::Collaboration};
    let ctx = Context::default();
    let creation = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut app = Texterm::new(
        &creation,
        Config {
            modules: Modules::default().with(Module::Collab, true),
            ..Default::default()
        },
        Strings::default(),
        None,
        false,
    );
    let dir = tempfile::tempdir()?;
    let root = dir.path().canonicalize()?;
    let file = root.join("main.tex");
    fs::write(
        &file,
        "ç ã é 😀
",
    )?;
    app.open_folder(root.clone(), false);
    app.collaboration = Collaboration::test_host(&root)?;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
    while !app.collaboration.tree_online() {
        app.collaboration.poll(&ctx, Some(&root));
        assert!(std::time::Instant::now() < deadline && app.collaboration.running());
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(app.session_git_root().is_none());
    init_session_git(&root);
    app.config.git_sync_on_session_end = false;
    assert!(app.session_git_root().is_none());
    app.config.git_sync_on_session_end = true;
    let git = app.git.take();
    assert!(app.session_git_root().is_none());
    app.git = git;
    app.config.git_mode = config::GitMode::Simple;
    assert_eq!(app.session_git_root(), Some(root.clone()));
    app.collaboration.rotate();
    assert!(!app.collaboration.end_requested);
    assert!(!app.git.as_ref().unwrap().sync_requested);
    assert!(ProjectWriter::local(&file).is_err());
    app.finish(Pending::Folder, &ctx);
    assert!(matches!(app.switch_prompt.take(), Some(Pending::Folder)));
    let extra = root.join("ç ã é 🦀.bib");
    fs::write(&extra, "before\r\n")?;
    let mut draft = DocumentBuffer::open(extra.clone(), BufferKind::Document)?;
    draft.edit(0..0, "draft\n");
    app.buffers.push(draft);
    app.end_host(true, &ctx);
    assert!(!app.collaboration.running(), "{:?}", app.notices);
    drop(ProjectWriter::local(&file)?);
    assert!(app.info != Some(Action::Git));
    let git = app.git.as_mut().unwrap();
    assert!(git.sync_requested);
    git.refresh = false;
    git.repo = Some(crate::integrations::git::Repository {
        root: root.clone(),
        count: 1,
        ..Default::default()
    });
    app.poll_session_sync();
    assert!(app.info == Some(Action::Git));
    let access = app.git_access();
    assert!(access.dirty);
    let git = app.git.as_mut().unwrap();
    assert_eq!(git.session_files, ["ç ã é 🦀.bib"]);
    assert!(git.request_sync(&access).is_none() && git.confirmation.is_some());
    assert!(git.confirmation_after_session);
    let mut listed = false;
    for _ in 0..3 {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800., 600.))),
                ..Default::default()
            },
            |_| {
                let access = crate::integrations::git::Access {
                    dirty: true,
                    ..Default::default()
                };
                ui::git_modal::show(&ctx, git, &app.config, &app.strings, access, &app.diffs);
            },
        );
        output.textures_delta.clear();
        listed |= output.shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.text().contains("Will save before committing: ç ã é 🦀.bib")));
    }
    assert!(listed);
    assert!(git.confirm_sync(&access, false).is_none());
    assert!(app.buffers.last().unwrap().dirty);
    assert_eq!(fs::read_to_string(&extra)?, "before\r\n");
    assert!(!app.collaboration.running());
    git.repo.as_mut().unwrap().preflight = Some("Missing upstream".into());
    assert!(
        git.request_sync(&access).is_none()
            && matches!(git.last, Some(Ok("Sync cancelled (changes not committed)")))
    );
    assert!(!app.collaboration.running());
    app.info = None;
    app.review_session_sync(&root, &ctx);
    let git = app.git.as_mut().unwrap();
    git.refresh = false;
    git.repo = Some(crate::integrations::git::Repository {
        root: root.clone(),
        ..Default::default()
    });
    app.poll_session_sync();
    assert!(app.info.is_none());
    assert!(matches!(
        app.git.as_ref().unwrap().last,
        Some(Ok("Up to date"))
    ));
    assert!(app.buffers.last().unwrap().dirty);
    app.review_session_sync(&root, &ctx);
    let git = app.git.as_mut().unwrap();
    git.refresh = false;
    git.repo.as_mut().unwrap().ahead = 1;
    app.poll_session_sync();
    let git = app.git.as_mut().unwrap();
    assert!(git.request_sync(&access).is_none());
    assert!(git.confirm_sync(&access, true).is_some());
    fs::write(&extra, "external\r\n")?;
    assert!(app.save_session_files().is_err());
    assert_eq!(fs::read_to_string(&extra)?, "external\r\n");
    fs::write(&extra, "before\r\n")?;
    app.save_session_files()?;
    assert_eq!(fs::read_to_string(&extra)?, "draft\r\nbefore\r\n");
    assert!(!app.buffers.last().unwrap().dirty);
    Ok(())
}

#[test]
fn git_diff_steps_preserve_drafts_and_apply_advances_to_last_conflict() -> io::Result<()> {
    use crate::diff::Resolution;
    use crate::integrations::git::{Comparison, Job, Visit};
    let dir = tempfile::tempdir()?;
    let root = dir.path().canonicalize()?;
    init_session_git(&root);
    let run = |args: &[&str]| {
        std::process::Command::new("git")
            .args([
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.org",
                "-c",
                "commit.gpgsign=false",
                "-c",
                "core.autocrlf=false",
            ])
            .args(args)
            .current_dir(&root)
            .output()
            .unwrap()
            .status
            .success()
    };
    let paths = ["a.tex", "ç ã é 🦀.tex"];
    let commit = |text: &str| -> io::Result<()> {
        for name in paths {
            fs::write(root.join(name), text)?;
        }
        assert!(run(&["add", "."]) && run(&["commit", "-m", "file"]));
        Ok(())
    };
    commit("ancestor\n")?;
    assert!(run(&["checkout", "-b", "incoming"]));
    commit("remote\n")?;
    assert!(run(&["checkout", "main"]));
    commit("local\n")?;
    assert!(!run(&[
        "-c",
        "merge.conflictStyle=diff3",
        "merge",
        "incoming"
    ]));
    let ctx = Context::default();
    let creation = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut app = Texterm::new(
        &creation,
        Config::default(),
        Strings::default(),
        None,
        false,
    );
    app.open_folder(root.clone(), false);
    let wait = |app: &mut Texterm| {
        let start = std::time::Instant::now();
        loop {
            app.git
                .as_mut()
                .unwrap()
                .poll(&ctx, &app.strings, Some(&root), None, false);
            app.poll_diffs(&ctx);
            let git = app.git.as_ref().unwrap();
            if !git.busy() && app.diffs.queued.is_none() {
                assert!(
                    git.error.is_none() && !matches!(git.last, Some(Err(_))),
                    "{:?} {:?}",
                    git.error,
                    git.last
                );
                break;
            }
            assert!(start.elapsed().as_secs() < 30);
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    };
    wait(&mut app);
    app.git.as_mut().unwrap().start(
        &ctx,
        &app.strings,
        Job::Compare(paths[0].into(), Visit::Focus),
        Default::default(),
    );
    wait(&mut app);
    let file = root.join(paths[0]);
    let external = fs::read_to_string(&file)?.replace("ancestor\n", "changed base\n");
    fs::write(&file, &external)?;
    app.git.as_mut().unwrap().refresh = true;
    wait(&mut app);
    assert!(app.diffs.views[0].stale);
    app.diffs.queued = Some((paths[0].into(), Visit::Reload));
    wait(&mut app);
    assert!(!app.diffs.views[0].stale);
    assert_eq!(
        app.diffs.views[0].document.hunks[0].base.as_deref(),
        Some("changed base\n")
    );
    app.diffs.views[0]
        .document
        .select_all(Resolution::KeepLocal);
    app.step_diff(0, true);
    wait(&mut app);
    assert_eq!(app.diffs.active, Some(1));
    app.diffs.views[1]
        .document
        .select_all(Resolution::Custom("ç ã é 🦀\n".into()));
    app.step_diff(1, false);
    assert_eq!(app.diffs.active, Some(0));
    for (name, expected) in paths.into_iter().zip(["local\n", "ç ã é 🦀\n"]) {
        let view = &app.diffs.views[app.diffs.active.unwrap()];
        assert_eq!(view.document.relative_path, name);
        assert_eq!(view.document.resolve().unwrap(), expected);
        let ui::diff_view::Source::Git(rev) = &view.source else {
            panic!()
        };
        let job = Job::Resolve(Box::new(Comparison {
            document: view.document.clone(),
            revision: *rev.clone(),
        }));
        app.git
            .as_mut()
            .unwrap()
            .start(&ctx, &app.strings, job, Default::default());
        wait(&mut app);
        assert_eq!(fs::read_to_string(root.join(name))?, expected);
    }
    assert!(app.diffs.views.is_empty() && app.diffs.active.is_none());
    assert!(matches!(
        app.git.as_ref().unwrap().last,
        Some(Ok("All conflicts resolved"))
    ));
    Ok(())
}

#[test]
fn isolated_main_conflict_preserves_both_revisions() -> io::Result<()> {
    use std::time::{Duration, Instant};
    for (save, large, transition) in [
        (true, true, true),
        (true, false, false),
        (false, false, false),
        (true, true, false),
        (false, false, true),
    ] {
        let dir = tempfile::tempdir()?;
        let root = dir.path().canonicalize()?;
        let main = root.join("main.tex");
        let seed = format!(
            "\\documentclass{{article}}\n\\input{{sec_crlf}}\n{}\\end{{document}}\n",
            if large {
                "% long line\n".repeat(1500)
            } else {
                String::new()
            }
        );
        fs::write(&main, &seed)?;
        fs::write(root.join("sec_crlf.tex"), "section\r\n")?;
        let ctx = Context::default();
        let creation = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = Texterm::new(
            &creation,
            Config {
                modules: Modules::default().with(Module::Collab, true),
                ui_style: if save { "tui" } else { "modern_gui" }.into(),
                enable_editor_tabs: true,
                show_hints_on_startup: false,
                ..Default::default()
            },
            Strings::default(),
            None,
            false,
        );
        let clean = large && transition;
        if !transition || clean {
            init_session_git(&root);
        }
        app.open_folder(root.clone(), false);
        app.collaboration =
            crate::ui::collaboration::Collaboration::test_host_mode(&root, "isolated")?;
        let deadline = Instant::now() + Duration::from_secs(15);
        while app.buffers.len() != 2 || app.buffers.iter().any(|b| b.shared_id().is_none()) {
            app.collaboration
                .poll(&ctx, app.project.project_root.as_deref());
            app.collaboration.confirm_test_copy();
            app.poll_session_copy(&ctx);
            if app.collaboration.tree_online() && app.buffers.len() == 1 {
                let copy = app.project.project_root.clone().unwrap();
                assert!(app.open_project_file(copy.join("sec_crlf.tex")));
                assert!(app.open_project_file(copy.join("main.tex")));
            }
            app.collaboration
                .sync_buffers(&mut app.buffers, 0, &mut app.tabstops);
            assert!(
                Instant::now() < deadline && app.collaboration.running(),
                "{:?}",
                app.collaboration.error
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        app.buffers[1].edit(0..0, "secondary edit\n");
        assert!(app.save(1));
        let end = app.buffers[0].len();
        app.buffers[0].edit(end..end, "SESSION ç ã é 😀\n");
        if save {
            assert!(app.save(0));
        }
        if !clean {
            fs::write(&main, format!("EXTERNAL ç ã é 😀\n{seed}"))?;
        }
        if transition && !clean {
            app.finish(Pending::Folder, &ctx);
        } else {
            app.end_host(true, &ctx);
        }
        app.poll_session_copy(&ctx);
        assert!(!app.git.as_ref().unwrap().sync_requested);
        if clean {
            let until = Instant::now() + Duration::from_secs(15);
            while app.collaboration.copy_busy() {
                ctx.run_ui(Default::default(), |_| {
                    app.collaboration.copy_dialog(&ctx, &app.config);
                })
                .textures_delta
                .clear();
                app.poll_session_copy(&ctx);
                assert!(Instant::now() < until);
                std::thread::sleep(Duration::from_millis(5));
            }
            assert!(app.git.as_ref().unwrap().sync_requested);
            assert_eq!(app.project.project_root.as_ref(), Some(&root));
            assert_eq!(
                fs::read_to_string(&main)?,
                format!("{seed}SESSION ç ã é 😀\n")
            );
            drop(crate::files::writer_lock::ProjectWriter::local(&main)?);
            continue;
        }
        let (session, external) = app.collaboration.test_view()?;
        assert_eq!(session, format!("{seed}SESSION ç ã é 😀\n"));
        assert_eq!(external, format!("EXTERNAL ç ã é 😀\n{seed}"));
        assert_eq!(fs::read_to_string(&main)?, external);
        assert_eq!(
            fs::read_to_string(root.join("sec_crlf.tex"))?,
            "secondary edit\r\nsection\r\n"
        );
        app.poll_diffs(&ctx);
        assert!(app.diffs.active.is_some());
        // Uses the real editor panel in the smallest window size.
        let mut render = |events| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    events,
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(800., 600.),
                    )),
                    ..Default::default()
                },
                |ui| {
                    ui::widgets::sync_style(ui.ctx(), &app.config);
                    app.diff_pane(ui);
                },
            );
            output.textures_delta.clear();
            output
                .shapes
                .iter()
                .filter_map(|item| match &item.shape {
                    egui::Shape::Text(t) if item.clip_rect.contains(t.pos + egui::vec2(4., 4.)) => {
                        Some((t.galley.text().to_owned(), t.pos + egui::vec2(4., 4.)))
                    }
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        let click = |pos| {
            let button = |pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            vec![egui::Event::PointerMoved(pos), button(true), button(false)]
        };
        let visible = render(vec![]);
        for expected in [
            "Session Conflict",
            "Original",
            "Session",
            "EXTERNAL ç ã é 😀",
        ] {
            assert!(
                visible.iter().any(|(text, _)| text.contains(expected)),
                "{expected} missing from {visible:?}"
            );
        }
        let remote = visible
            .iter()
            .find(|(text, _)| text.contains("Accept All Remote"))
            .unwrap()
            .1;
        render(click(remote));
        let ready = render(vec![]);
        let finalize = ready
            .iter()
            .find(|(text, _)| text.contains("Apply & Mark Resolved"))
            .unwrap()
            .1;
        assert_eq!(fs::read_to_string(&main)?, external);
        render(click(finalize));
        assert!(!app.collaboration.merging());
        let deadline = Instant::now() + Duration::from_secs(10);
        while app.collaboration.copy_busy() {
            ctx.run_ui(Default::default(), |_| {
                app.collaboration.copy_dialog(&ctx, &app.config);
            })
            .textures_delta
            .clear();
            if !transition {
                app.poll_session_copy(&ctx);
            } else {
                app.collaboration.take_reopen();
            }
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(!app.git.as_ref().unwrap().sync_requested);
        assert_eq!(
            fs::read_to_string(&main)?,
            format!("{external}SESSION ç ã é 😀\n")
        );
    }
    Ok(())
}
#[test]
fn recovered_session_opens_refreshes_and_guards_unsaved_tabs() -> io::Result<()> {
    let ctx = Context::default();
    let creation = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut app = Texterm::new(
        &creation,
        Config::default(),
        Strings::default(),
        None,
        false,
    );
    let dir = tempfile::tempdir()?;
    let root = dir.path().canonicalize()?;
    let main = root.join("main.tex");
    fs::write(&main, "original")?;
    use crate::collab::isolation::Recovered;
    app.config.enable_editor_tabs = true;
    fs::create_dir(root.join(".git"))?;
    let section = root.join("ç ã é 😀.tex");
    fs::write(&section, "recovered\r\n")?;
    app.recovered(
        Recovered {
            root: root.clone(),
            written: 1,
            sources: vec!["ç ã é 😀.tex".into()],
        },
        &ctx,
    );
    assert!(app.project.entries.contains(&main));
    assert_eq!(app.buffers[0].path.as_ref(), Some(&section));
    assert_eq!(app.buffers[0].rope().to_string(), "recovered\r\n");
    app.open_project_file(main.clone());
    assert_eq!(app.project.project_root.as_ref(), Some(&root));
    assert!(
        app.build_status
            .as_deref()
            .unwrap()
            .starts_with("Recovered 1 file ")
    );
    fs::write(&main, "ç ã é 😀\r\n")?;
    app.recovered(
        Recovered {
            root,
            written: 2,
            ..Default::default()
        },
        &ctx,
    );
    assert_eq!(app.buffers[0].rope().to_string(), "ç ã é 😀\r\n");
    app.buffers[0].edit(0..0, "unsaved");
    let another = tempfile::tempdir()?;
    app.recovered(
        Recovered {
            root: another.path().to_owned(),
            written: 1,
            ..Default::default()
        },
        &ctx,
    );
    assert!(matches!(app.pending, Some(Pending::Recovered)));
    assert!(app.buffers[0].rope().to_string().starts_with("unsaved"));
    Ok(())
}
#[test]
fn typed_completions_in_local_and_hosted_files() -> std::io::Result<()> {
    use std::time::{Duration, Instant};
    const SOURCE: &str = "ç ã é 😀\r\n";
    for (shared, style) in [(false, "tui"), (true, "modern_gui")] {
        let dir = tempfile::tempdir()?;
        let root = dir.path().canonicalize()?;
        let path = root.join("main.tex");
        fs::write(&path, SOURCE)?;
        let ctx = Context::default();
        let config = Config {
            show_hints_on_startup: false,
            ui_style: style.into(),
            modules: Modules::default().with(Module::Collab, shared),
            ..Default::default()
        };
        let creation = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = Texterm::new(&creation, config, Strings::default(), None, false);
        app.notices = None;
        app.bindings = Bindings::parse(keybinds::template()).unwrap();
        app.project = Project::open(root.clone())?;
        assert!(app.open_project_file(path));
        let mut frame = eframe::Frame::_new_kittest();
        let mut run = |app: &mut Texterm, events| {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800., 600.))),
                events,
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| app.ui(ui, &mut frame));
            output.textures_delta.clear();
            output.shapes
        };
        if shared {
            app.collaboration = crate::ui::collaboration::Collaboration::test_host(&root)?;
            let deadline = Instant::now() + Duration::from_secs(10);
            while app.active().shared_id().is_none() {
                run(&mut app, vec![]);
                assert!(
                    Instant::now() < deadline,
                    "host did not bind: {:?}",
                    app.collaboration.error
                );
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        let key = |key| Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        let typing = |text: &str| {
            text.chars()
                .map(|ch| Event::Text(ch.to_string()))
                .collect::<Vec<_>>()
        };
        for mode in ["standard", "vim"] {
            let mut config = app.config.clone();
            config.editor_mode = mode.into();
            config.modules = Modules::ALL;
            app.set_config(config, &ctx);
            if mode == "vim" {
                run(&mut app, vec![Event::Text("i".into())]);
                assert_eq!(app.vim.mode, VimMode::Insert);
            }
            for (input, label) in [
                (r"\begin{doc}", "document"),
                (r"\begin{ali", "align"),
                ("begdoc", "document"),
                (r"\sec", r"\section{}"),
            ] {
                let b = &mut app.buffers[0];
                b.replace(SOURCE.chars().count()..b.len(), "");
                b.move_to(b.len(), false);
                // Uses the brace that closes itself between frames. The other keys go
                // together, to fit the message limit of who hosts.
                if input == r"\begin{doc}" {
                    for event in typing(input) {
                        run(&mut app, vec![event]);
                    }
                } else {
                    run(&mut app, typing(input));
                }
                let shapes = run(&mut app, vec![]);
                assert_eq!(app.active().shared_id().is_some(), shared);
                assert!(app.notices.is_none(), "{:?}", app.notices);
                assert!(
                    app.completion.is_some(),
                    "{style} {mode} {input}: {}",
                    app.active().rope()
                );
                let visible = shapes.iter().any(|s| {
                        matches!(&s.shape, egui::Shape::Text(t)
                            if t.galley.text() == label && s.clip_rect.intersects(Rect::from_min_size(t.pos, t.galley.size())))
                    });
                assert!(visible, "{style} {mode} {input}: missing visible {label}");
                if input == r"\sec" {
                    continue;
                }
                run(
                    &mut app,
                    vec![key(if input == "begdoc" {
                        Key::Enter
                    } else {
                        Key::Tab
                    })],
                );
                let text = app.active().rope().to_string();
                assert!(
                    text.starts_with(&format!("{SOURCE}\\begin{{{label}}}\r\n")),
                    "{text}"
                );
                assert!(text.ends_with(&format!("\r\n\\end{{{label}}}")), "{text}");
                assert_eq!(text.matches(r"\end{").count(), 1);
                assert!(app.completion.is_none());
                if input == "begdoc" {
                    run(&mut app, vec![key(Key::Tab)]);
                    assert!(app.tabstops.is_none());
                }
            }
            // A completion that falls asleep closes the list that was on the screen.
            let mut config = app.config.clone();
            config.modules.set(Module::Snippets, false);
            config.modules.set(Module::Autocomplete, false);
            app.set_config(config, &ctx);
            assert!(app.completion.is_none());
            for part in [r"\beg", "in{", "doc", "}"] {
                run(&mut app, typing(part));
                assert!(app.completion.is_none());
            }
            assert!(app.active().rope().to_string().ends_with(r"\begin{doc}"));
            assert_eq!(app.collaboration.tree_online(), shared);
        }
        app.collaboration.stop();
    }
    Ok(())
}

#[test]
fn snippet_keys_share_editor_focus_and_terminate_at_zero() {
    let ctx = Context::default();
    let creation = eframe::CreationContext::_new_kittest(ctx.clone());
    let config = Config {
        show_hints_on_startup: false,
        ..Default::default()
    };
    let mut app = Texterm::new(&creation, config, Strings::default(), None, false);
    app.notices = None;
    app.bindings = Bindings::parse(keybinds::template()).unwrap();
    let mut frame = eframe::Frame::_new_kittest();
    let mut run = |app: &mut Texterm, events| {
        ctx.run_ui(
            egui::RawInput {
                events,
                ..Default::default()
            },
            |ui| app.ui(ui, &mut frame),
        )
        .textures_delta
        .clear();
    };
    let key = |key, modifiers| Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    };
    let tab = || key(Key::Tab, Modifiers::NONE);
    run(
        &mut app,
        vec![key(Key::C, Modifiers::CTRL | Modifiers::SHIFT)],
    );
    assert_eq!(app.active().rope().slice(app.active().selected()), "red");
    run(
        &mut app,
        vec![
            Event::Text("blue".into()),
            tab(),
            Event::Text("XYZ".into()),
            tab(),
        ],
    );
    assert_eq!(app.active().rope().to_string(), r"\textcolor{blue}{XYZ}");
    assert_eq!(app.active().cursor, app.active().len());
    assert!(app.tabstops.is_none());
    app.buffers[0] = DocumentBuffer::new(None, BufferKind::Document, "$");
    app.buffers[0].move_to(1, false);
    run(&mut app, vec![Event::Text("a_".into()), tab()]);
    assert_eq!(app.active().rope().to_string(), "$a_{}");
    assert_eq!(app.active().cursor, 5);
    app.buffers[0] = DocumentBuffer::new(None, BufferKind::Document, "");
    run(
        &mut app,
        vec![
            Event::Text("mk//xsr".into()),
            tab(),
            Event::Text("y".into()),
        ],
    );
    assert_eq!(app.active().rope().to_string(), r"$\frac{x^2}{y}$");
    run(&mut app, vec![key(Key::Tab, Modifiers::SHIFT)]);
    assert_eq!(app.active().rope().slice(app.active().selected()), "x^2");
    run(&mut app, vec![tab(), tab(), tab()]);
    assert!(app.tabstops.is_none());
    assert_eq!(app.active().cursor, app.active().len());
    run(&mut app, vec![Event::Text(" mk".into())]);
    assert_eq!(app.active().rope().to_string(), r"$\frac{x^2}{y}$ $$");
    run(&mut app, vec![key(Key::Z, Modifiers::CTRL)]);
    assert_eq!(app.active().rope().to_string(), r"$\frac{x^2}{y}$ mk");
    assert!(app.tabstops.is_none());
    app.config.editor_mode = "vim".into();
    app.buffers[0] = DocumentBuffer::new(None, BufferKind::Document, "$words$");
    app.buffers[0].move_to(1, false);
    app.buffers[0].move_to(6, true);
    app.vim.mode = VimMode::Visual;
    run(&mut app, vec![tab()]);
    assert_eq!(app.active().rope().to_string(), "$$");
    run(&mut app, vec![Event::Text("sq".into()), tab()]);
    assert_eq!(app.active().rope().to_string(), r"$\sqrt{words}$");
    assert_eq!(app.active().rope().slice(app.active().selected()), "words");
    assert_eq!(app.vim.mode, VimMode::Insert);
    run(&mut app, vec![key(Key::Escape, Modifiers::NONE)]);
    assert_eq!(app.vim.mode, VimMode::Normal);
    assert!(app.tabstops.is_none());
    for mode in [VimMode::Normal, VimMode::Insert] {
        app.buffers[0] = DocumentBuffer::new(None, BufferKind::Document, "words");
        app.vim.mode = mode;
        // It is not the second click of the previous turn.
        app.clicks = (f64::NEG_INFINITY, Pos2::ZERO, 0);
        run(&mut app, vec![]);
        let start = ctx.read_response(app.editor_id()).unwrap().rect.min + vec2(1., 6.);
        let end = start + vec2(64., 0.);
        let pointer = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        run(
            &mut app,
            vec![Event::PointerMoved(start), pointer(start, true)],
        );
        assert_eq!(app.vim.mode, mode);
        run(&mut app, vec![Event::PointerMoved(end)]);
        run(&mut app, vec![pointer(end, false)]);
        assert_eq!(app.vim.mode, VimMode::Visual);
        assert_eq!(app.active().rope().slice(app.active().selected()), "words");
        run(&mut app, vec![tab(), Event::Text("s".into())]);
        assert_eq!(
            app.active().snippet_session.stashed_visual.as_deref(),
            Some("words")
        );
        run(&mut app, vec![Event::Text("q".into()), tab()]);
        assert_eq!(app.active().rope().to_string(), r"\sqrt{words}");
        assert_eq!(app.active().rope().slice(app.active().selected()), "words");
        run(&mut app, vec![key(Key::Escape, Modifiers::NONE)]);
    }
}
#[test]
fn text_fields_own_navigation_clipboard_and_submit_even_with_vim() {
    use egui::os::OperatingSystem;
    for (multiline, os) in [false, true]
        .into_iter()
        .flat_map(|multi| [OperatingSystem::Mac, OperatingSystem::Windows].map(|os| (multi, os)))
    {
        let ctx = Context::default();
        ctx.set_os(os);
        let creation = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = Texterm::new(
            &creation,
            Config {
                editor_mode: "vim".into(),
                show_hints_on_startup: false,
                ..Default::default()
            },
            Strings::default(),
            None,
            false,
        );
        app.notices = None;
        app.bindings = Bindings::parse(
            &keybinds::template()
                .replace("toggle_tabs = \"F4\"", "toggle_tabs = \"Left\"")
                .replace("toggle_pdf = \"F8\"", "toggle_pdf = \"Home\""),
        )
        .unwrap();
        let tabs = app.config.enable_editor_tabs;
        let pdf = app.show_pdf;
        let id = Id::new("test_field");
        let mut value = "ç ã é 🙂".to_owned();
        let mut frame = |app: &mut Texterm, focus, events| {
            let mut submitted = false;
            ctx.run_ui(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ui| {
                    if focus {
                        ui.memory_mut(|m| m.request_focus(id));
                    } else {
                        assert!(app.field_focused(&ctx));
                        app.handle_input(&ctx);
                    }
                    let edit = if multiline {
                        egui::TextEdit::multiline(&mut value)
                    } else {
                        egui::TextEdit::singleline(&mut value)
                    };
                    let response = ui.add(edit.id(id));
                    submitted = response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                },
            )
            .textures_delta
            .clear();
            (value.clone(), submitted)
        };
        let key = |key, modifiers| Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        };
        let command = text_edit_command(os);
        frame(&mut app, true, vec![]);
        app.focus_editor = true;
        let (text, _) = frame(
            &mut app,
            false,
            vec![
                key(Key::Home, Modifiers::NONE),
                key(Key::ArrowRight, command),
                key(Key::End, command),
                key(Key::ArrowLeft, Modifiers::SHIFT),
                Event::Copy,
                Event::Cut,
                Event::Paste("🌍".into()),
            ],
        );
        assert_eq!(text, "ç ã é 🌍");
        let (text, _) = frame(
            &mut app,
            false,
            vec![
                key(Key::Home, command),
                key(Key::A, command),
                Event::Text("iç ã é 🙂".into()),
            ],
        );
        assert_eq!(text, "iç ã é 🙂");
        let (text, submit) = frame(&mut app, false, vec![key(Key::Enter, Modifiers::NONE)]);
        assert_eq!(submit, !multiline);
        assert_eq!(text.ends_with('\n'), multiline);
        assert_eq!(app.config.enable_editor_tabs, tabs);
        assert_eq!(app.show_pdf, pdf);
        assert_eq!(app.active().len(), 0);
        assert_eq!(app.vim.mode, VimMode::Normal);
    }
}

#[test]
fn find_escape_closes_only_the_field_then_global_keys_resume() {
    let ctx = Context::default();
    let creation = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut app = Texterm::new(
        &creation,
        Config {
            show_hints_on_startup: false,
            ..Default::default()
        },
        Strings::default(),
        None,
        false,
    );
    app.notices = None;
    app.bindings = Bindings::parse(keybinds::template()).unwrap();
    let mut frame = eframe::Frame::_new_kittest();
    let mut run = |app: &mut Texterm, events| {
        ctx.run_ui(
            egui::RawInput {
                events,
                ..Default::default()
            },
            |ui| app.ui(ui, &mut frame),
        )
        .textures_delta
        .clear();
    };
    let key = |key| Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    run(&mut app, vec![]);
    app.action(Action::Find, &ctx);
    run(&mut app, vec![]);
    assert!(app.field_focused(&ctx));
    let pdf = app.show_pdf;
    run(&mut app, vec![key(Key::F8), Event::Text("ç ã é 🙂".into())]);
    assert_eq!(app.show_pdf, pdf);
    run(&mut app, vec![key(Key::Escape)]);
    assert!(app.find.is_none());
    let mut release = key(Key::F8);
    if let Event::Key { pressed, .. } = &mut release {
        *pressed = false;
    }
    run(&mut app, vec![release, key(Key::F8)]);
    assert_ne!(app.show_pdf, pdf);
}

#[test]
fn chat_dock_focus_and_git_modal_lifecycle() {
    let ctx = Context::default();
    let creation = eframe::CreationContext::_new_kittest(ctx.clone());
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let config = Config {
        show_hints_on_startup: false,
        show_project_tree: true,
        modules: Modules::default().with(Module::Ai, true),
        ai_base_url: format!("http://{}/v1", listener.local_addr().unwrap()),
        ai_include_active_context: false,
        ..Config::default()
    };
    let mut app = Texterm::new(&creation, config, Strings::default(), None, false);
    app.notices = None;
    app.show_pdf = true;
    app.bindings = Bindings::parse(keybinds::template()).unwrap();
    let mut frame = eframe::Frame::_new_kittest();
    let mut render = |app: &mut Texterm, events| {
        ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1360., 780.))),
                events,
                ..Default::default()
            },
            |ui| app.ui(ui, &mut frame),
        )
        .textures_delta
        .clear();
    };
    let key = |key, modifiers| Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    };
    render(&mut app, vec![]);
    let root = tempfile::tempdir().unwrap();
    let main = root.path().join("main.tex");
    fs::write(&main, "").unwrap();
    app.project = Project::open(root.path().to_owned()).unwrap();
    app.project.restore(&mut app.config).unwrap();
    assert!(app.open_project_file(main));
    render(&mut app, vec![]);
    render(&mut app, vec![key(Key::F9, Modifiers::NONE)]);
    render(
        &mut app,
        vec![
            Event::Text("draft".into()),
            key(Key::Enter, Modifiers::SHIFT),
            Event::Text("two".into()),
        ],
    );
    assert!(app.chat.as_ref().unwrap().open);
    assert_eq!(app.chat.as_ref().unwrap().draft(), "draft\ntwo");
    assert_eq!(app.active().len(), 0);
    assert!(app.pdf_bounds.right() <= 1360. - 300.);
    assert!(app.editor_rect.width() > 260.);
    render(
        &mut app,
        vec![key(Key::A, Modifiers::CTRL | Modifiers::SHIFT)],
    );
    assert!(!app.chat.as_ref().unwrap().open);
    render(
        &mut app,
        vec![key(Key::G, Modifiers::CTRL | Modifiers::SHIFT)],
    );
    assert_eq!(
        listener.accept().unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
    assert_eq!(app.info, Some(Action::Git));
    app.git.as_mut().unwrap().repo = Some(Default::default());
    render(&mut app, vec![]);
    render(&mut app, vec![key(Key::Escape, Modifiers::NONE)]);
    assert!(app.info.is_none());
    // Pressing F10 or F9 again closes what the first time opened, even with the window or
    // the conversation owning the keyboard.
    let tap = |k| {
        let mut release = key(k, Modifiers::NONE);
        if let Event::Key { pressed, .. } = &mut release {
            *pressed = false;
        }
        // Releases first: the keys from before were never released.
        vec![release.clone(), key(k, Modifiers::NONE), release]
    };
    render(&mut app, tap(Key::F10));
    assert_eq!(app.info, Some(Action::Git));
    render(&mut app, vec![]);
    render(&mut app, tap(Key::F10));
    assert!(app.info.is_none());
    render(&mut app, tap(Key::F9));
    render(&mut app, vec![]);
    assert!(app.chat.as_ref().unwrap().open);
    render(&mut app, tap(Key::F9));
    assert!(!app.chat.as_ref().unwrap().open);
    render(&mut app, vec![Event::Text("editor".into())]);
    assert_eq!(*app.active().rope(), "editor");
}

#[test]
fn keyboard_and_pointer_edit_the_same_document() {
    let ctx = Context::default();
    let creation = eframe::CreationContext::_new_kittest(ctx.clone());
    let config = Config {
        show_hints_on_startup: false,
        ..plain()
    };
    let mut app = Texterm::new(&creation, config, Strings::default(), None, false);
    app.notices = None;
    app.bindings = Bindings::parse(keybinds::template()).unwrap();
    let mut frame = eframe::Frame::_new_kittest();
    let mut run = |app: &mut Texterm, events| {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(640.0, 480.0))),
            events,
            ..Default::default()
        };
        ctx.run_ui(input, |ui| app.ui(ui, &mut frame))
            .textures_delta
            .clear();
    };
    let key = |key, modifiers| Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    };
    run(&mut app, vec![Event::Text("alpha beta".into())]);
    run(&mut app, vec![Event::Text("🙂".into())]);
    for (k, steps) in [(Key::Z, [10, 6, 5, 0]), (Key::Y, [5, 6, 10, 11])] {
        for (index, len) in steps.into_iter().enumerate() {
            let repeat = index > 0;
            run(
                &mut app,
                vec![Event::Key {
                    key: k,
                    physical_key: None,
                    pressed: true,
                    repeat,
                    modifiers: Modifiers::CTRL,
                }],
            );
            assert_eq!((app.active().len(), app.active().cursor), (len, len));
        }
    }
    run(&mut app, vec![key(Key::Z, Modifiers::CTRL)]);
    run(
        &mut app,
        vec![
            key(Key::ArrowLeft, Modifiers::SHIFT),
            key(Key::ArrowLeft, Modifiers::SHIFT),
        ],
    );
    assert_eq!(app.active().selected(), 8..10);
    run(&mut app, vec![key(Key::B, Modifiers::CTRL)]);
    assert_eq!(app.active().rope().to_string(), "alpha be\\textbf{ta}");

    let rect = ctx.read_response(app.editor_id()).unwrap().rect;
    let pos = rect.min + vec2(1.0, 6.0);
    let pointer = |pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    run(&mut app, vec![Event::PointerMoved(pos), pointer(true)]);
    run(&mut app, vec![pointer(false)]);
    run(&mut app, vec![Event::Text("X".into())]);
    assert_eq!(app.active().rope().to_string(), "Xalpha be\\textbf{ta}");
    app.buffers[0] = DocumentBuffer::new(None, BufferKind::Document, "a\r\nβcd");
    app.buffers[0].move_to(5, false);
    run(&mut app, vec![Event::Text("X".into())]);
    assert_eq!(app.active().rope().to_string(), "a\r\nβcXd");
    run(&mut app, vec![key(Key::Backspace, Modifiers::NONE)]);
    assert_eq!(app.active().rope().to_string(), "a\r\nβcd");
    assert_eq!(app.active().cursor, 5);
    let rect = ctx.read_response(app.editor_id()).unwrap().rect;
    let font = FontId::new(app.config.editor_font_size, app.font.clone());
    let size = ctx.fonts_mut(|fonts| {
        fonts
            .layout_no_wrap("βc".into(), font, egui::Color32::WHITE)
            .size()
    });
    let middle = rect.min + vec2(size.x, size.y * 1.5);
    let press = |pressed| Event::PointerButton {
        pos: middle,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    app.buffers[0].move_to(3, false);
    run(&mut app, vec![Event::PointerMoved(middle), press(true)]);
    run(&mut app, vec![press(false)]);
    assert_eq!(app.active().cursor, 5);
    run(&mut app, vec![key(Key::Backspace, Modifiers::NONE)]);
    assert_eq!(app.active().rope().to_string(), "a\r\nβd");
    app.buffers[0] = DocumentBuffer::new(
        None,
        BufferKind::Document,
        &format!("çãé🙂\r\n\r\n{}", "word ".repeat(55)),
    );
    run(&mut app, vec![]);
    let start = ctx.read_response(app.editor_id()).unwrap().rect.min + vec2(1., 5.);
    let end = app.editor_rect.max + vec2(15., 15.);
    let button = |pos, pressed| Event::PointerButton {
        pos,
        pressed,
        button: PointerButton::Primary,
        modifiers: Modifiers::NONE,
    };
    run(
        &mut app,
        vec![Event::PointerMoved(start), button(start, true)],
    );
    run(&mut app, vec![Event::PointerMoved(end)]);
    let anchor = app.active().selection.unwrap();
    assert!(app.active().cursor >= 8);
    run(
        &mut app,
        vec![Event::PointerMoved(start + vec2(0., size.y))],
    );
    assert_eq!(app.active().selection, Some(anchor));
    run(&mut app, vec![Event::PointerMoved(end), button(end, false)]);
    assert!(app.selection_drag.is_none());
    app.buffers[0] = DocumentBuffer::new(None, BufferKind::Document, "");
    run(
        &mut app,
        vec![
            Event::Text(r"\begin".into()),
            Event::Text("{".into()),
            Event::Text("al".into()),
        ],
    );
    assert!(app.completion.is_some());
    run(
        &mut app,
        vec![key(Key::N, Modifiers::CTRL), key(Key::Tab, Modifiers::NONE)],
    );
    assert_eq!(
        app.active().rope().to_string(),
        "\\begin{align*}\n    \n\\end{align*}"
    );
    run(&mut app, vec![key(Key::Tab, Modifiers::SHIFT)]);
    assert_eq!(
        app.active().rope().to_string(),
        "\\begin{align*}\n\n\\end{align*}"
    );
    run(&mut app, vec![key(Key::Comma, Modifiers::CTRL)]);
    assert!(app.settings.is_some());
    assert_eq!(app.buffers.len(), 1);

    app.settings = None;
    app.focus_editor = true;
    app.config.word_wrap = true;
    app.config.show_problems_panel = true;
    app.buffers[0] = DocumentBuffer::new(
        None,
        BufferKind::Document,
        &format!(
            "\\section{{Title}}\n{}\n\\section{{Next}}\nbody",
            "word ".repeat(80)
        ),
    );
    run(
        &mut app,
        vec![key(Key::OpenBracket, Modifiers::CTRL | Modifiers::ALT)],
    );
    assert_eq!(app.active().collapsed.len(), 2);
    run(
        &mut app,
        vec![key(Key::CloseBracket, Modifiers::CTRL | Modifiers::ALT)],
    );
    assert!(app.active().collapsed.is_empty());
    app.config.editor_mode = "vim".into();
    run(&mut app, vec![Event::Text("za".into())]);
    assert!(app.active().collapsed.contains(&0));
    run(&mut app, vec![Event::Text("j".into())]);
    assert_eq!(app.active().line(), 2);
    {
        let (code, action) = (Key::F11, Action::KeyRef);
        run(&mut app, vec![key(code, Modifiers::NONE)]);
        assert_eq!(app.info, Some(action));
        run(&mut app, vec![key(Key::Escape, Modifiers::NONE)]);
        assert!(app.info.is_none());
    }

    let root = tempfile::tempdir().unwrap();
    app.config.editor_mode = "standard".into();
    app.config.modules.set(Module::Snippets, false);
    app.config.image_include_caption = false;
    app.config.image_include_label = false;
    app.buffers[0] = DocumentBuffer::new(None, BufferKind::Document, "");
    app.figure = Some(crate::snippets::engine::Figure::insert(
        &mut app.buffers[0],
        root.path(),
        &app.config,
        &app.strings,
        arboard::ImageData {
            width: 1,
            height: 1,
            bytes: vec![12, 20, 30, 255].into(),
        },
    ));
    run(&mut app, vec![Event::Text("figure".into())]);
    let path = root.path().join("images/figure.png");
    assert!(!path.exists());
    run(&mut app, vec![key(Key::Tab, Modifiers::NONE)]);
    assert!(path.exists());
    assert_eq!(app.active().rope().slice(app.active().selected()), "0.5");
    run(&mut app, vec![key(Key::Tab, Modifiers::NONE)]);
    assert_eq!(app.active().cursor, app.active().len());
    app.config.inline_preview = true;
    app.config.show_problems_panel = false;
    let doc = "edit\n\n\\section*{Preview}\n\\begin{theorem}[Title]\nBody \\cite{x}.\n\\end{theorem}\n\\begin{tabular}{lc}\nA & B \\\\\n\\end{tabular}\n\\begin{lstlisting}[language=Rust]\nlet x = 1;\n\\end{lstlisting}\n\\begin{tikzpicture}\n\\end{tikzpicture}\n";
    app.buffers[0] = DocumentBuffer::new(None, BufferKind::Document, doc);
    app.focus_editor = true;
    run(&mut app, vec![]);
    assert_eq!(*app.active().rope(), doc);
    let rect = ctx.read_response(app.editor_id()).unwrap().rect;
    let target = rect.min
        + vec2(
            110.,
            app.layout_cache.top(2) + app.layout_cache.base_height() * 0.5,
        );
    let press = |pressed| Event::PointerButton {
        pos: target,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    run(&mut app, vec![Event::PointerMoved(target), press(true)]);
    run(&mut app, vec![press(false)]);
    assert_eq!(app.active().line(), 2);
    app.buffers[0].move_to(12, false);
    run(&mut app, vec![]);
    assert_eq!(app.active().cursor, 12);
    assert_eq!(*app.active().rope(), doc);
    let main = root.path().join("main.tex");
    let chapter = root.path().join("chapter.tex");
    fs::write(&main, r"\documentclass{book}\input{chapter}").unwrap();
    app.buffers[0] = DocumentBuffer::new(Some(chapter), BufferKind::Document, "content");
    assert!(app.save(0));
    assert!(app.queued_compile.is_none());
    app.config.auto_compile_on_save = true;
    assert!(app.save(0));
    let (queued, due) = app.queued_compile.take().unwrap();
    assert_eq!(queued, main);
    assert!(due > std::time::Instant::now());
    assert!(app.write_buffer(0, false));
    assert!(app.queued_compile.is_none());
    let bib = root.path().join("refs.bib");
    app.buffers.push(DocumentBuffer::new(
        Some(bib),
        BufferKind::Document,
        "@book{example}",
    ));
    assert!(app.save(app.buffers.len() - 1));
    assert_eq!(app.queued_compile.take().unwrap().0, main);
    app.buffers.pop();
    app.config.auto_compile_on_save = false;
    app.config.inline_preview = false;
    app.config.image_include_label = true;
    app.focus_editor = true;
    app.figure = Some(crate::snippets::engine::Figure::insert(
        &mut app.buffers[0],
        root.path(),
        &app.config,
        &app.strings,
        arboard::ImageData {
            width: 1,
            height: 1,
            bytes: vec![0, 1, 2, 255].into(),
        },
    ));
    run(&mut app, vec![Event::Text("figure".into())]);
    run(&mut app, vec![key(Key::Tab, Modifiers::NONE)]);
    assert_eq!(
        app.image_conflict.as_ref().unwrap().filename,
        "figure_1.png"
    );
    run(&mut app, vec![key(Key::Escape, Modifiers::NONE)]);
    assert!(app.image_conflict.is_none());
    assert_eq!(
        app.active().rope().slice(app.active().selected()),
        "images/figure.png"
    );
    run(&mut app, vec![key(Key::Tab, Modifiers::NONE)]);
    run(&mut app, vec![]);
    run(&mut app, vec![Event::Text("revised".into())]);
    run(&mut app, vec![key(Key::Enter, Modifiers::NONE)]);
    assert!(app.image_conflict.is_none());
    assert_eq!(app.active().rope().slice(app.active().selected()), "0.5");
    let renamed = root.path().join("images/revised.png");
    assert!(renamed.exists());
    app.finish(Pending::CloseBuffer, &ctx);
    assert!(!renamed.exists());
    assert!(path.exists());
}

#[test]
fn missing_index_finds_macro_argument_and_selects_it() {
    let ctx = Context::default();
    let creation = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut app = Texterm::new(
        &creation,
        Config::default(),
        Strings::default(),
        None,
        false,
    );
    app.buffers[0] = DocumentBuffer::new(
        None,
        BufferKind::Document,
        "ç 🙂\r\nantes~\\emph{ação} depois",
    );
    let bounds = |i: usize| Rect::from_min_size(pos2(i as f32 * 40., 0.), vec2(35., 10.));
    let words = ["antes", "ação", "depois"].into_iter().enumerate();
    let words = words.map(|(i, text)| crate::compiler::alignment::PrintedWord {
        text: text.into(),
        bounds: bounds(i),
        is_split: false,
    });
    let mut pdf = PdfView::default();
    pdf.set_words(0, words.collect());
    app.pdf = Some(pdf);
    app.config.modules.set(Module::Pdf, true);
    app.config.modules.set(Module::Pdf, true);
    app.sync_inverse(
        crate::compiler::synctex::Destination {
            page: 0,
            point: bounds(1).center(),
            bounds: None,
        },
        &ctx,
    );
    assert_eq!(app.active().rope().slice(app.active().selected()), "ação");
    assert!(ctx.memory(|m| m.has_focus(app.editor_id())));
}

#[test]
fn plain_alpha_editor_has_no_opaque_backing_panel() {
    fn check(shape: &egui::Shape, point: Pos2, fills: &mut Vec<u8>) {
        match shape {
            egui::Shape::Vec(items) => {
                for item in items {
                    check(item, point, fills);
                }
            }
            egui::Shape::Rect(r) if r.rect.contains(point) => fills.push(r.fill.a()),
            _ => {}
        }
    }
    for style in ["tui", "modern_gui"] {
        let ctx = Context::default();
        let config = Config {
            ui_style: style.into(),
            show_hints_on_startup: false,
            window_backdrop: config::WindowBackdrop::PlainAlpha,
            window_opacity: 0.35,
            show_status_bar: true,
            enable_viewer_tabs: true,
            pdf_match_interface_opacity: true,
            pdf_canvas_match_theme: true,
            ..Default::default()
        };
        let mut app = Texterm::new(
            &eframe::CreationContext::_new_kittest(ctx.clone()),
            config,
            Strings::default(),
            None,
            false,
        );
        app.notices = None;
        let mut frame = eframe::Frame::_new_kittest();
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000., 700.))),
                ..Default::default()
            },
            |ui| app.ui(ui, &mut frame),
        );
        output.textures_delta.clear();
        let sample = |output: &egui::FullOutput, point: Pos2| {
            let mut fills = vec![];
            for shape in &output.shapes {
                if shape.clip_rect.contains(point) {
                    check(&shape.shape, point, &mut fills);
                }
            }
            fills.retain(|&a| a > 0);
            fills
        };
        let fills = sample(&output, app.editor_rect.center());
        assert!(
            fills.contains(&89) && !fills.contains(&255),
            "{style}: {fills:?}"
        );
        app.show_pdf = true;
        app.viewer.open(PathBuf::from("main.pdf"), true, None);
        app.config.window_backdrop = config::WindowBackdrop::Acrylic;
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000., 700.))),
                ..Default::default()
            },
            |ui| app.ui(ui, &mut frame),
        );
        output.textures_delta.clear();
        let canvas = ctx.read_response(PdfView::id()).unwrap().rect;
        assert!(
            output
                .shapes
                .iter()
                .any(|s| matches!(&s.shape, egui::Shape::Text(t)
                if t.galley.text() == "main.pdf" && t.pos.y < canvas.top()))
        );
        // Each panel is one translucent layer: the desk, the status line and the editor
        // let the same light through.
        let mut heights = vec![canvas.top() + 10., canvas.center().y];
        if style == "tui" {
            heights.push(canvas.bottom() + 8.);
        }
        for y in heights {
            let left = sample(&output, pos2(canvas.left() + 12., y));
            let right = sample(&output, pos2(canvas.right() - 12., y));
            assert_eq!(left, right, "{style} at y={y}");
        }
        assert_eq!(
            sample(&output, canvas.center()),
            sample(&output, app.editor_rect.center())
        );
        // The status line of the PDF in the terminal, and the controls on top in the
        // rest.
        let row = if style == "tui" {
            canvas.center_bottom() + vec2(0., 8.)
        } else {
            canvas.center_top() - vec2(0., 8.)
        };
        assert_eq!(sample(&output, row), vec![89], "{style} PDF controls");
        let status = pos2(app.editor_rect.center().x, canvas.bottom() + 8.);
        assert_eq!(
            sample(&output, status),
            vec![89],
            "{style} editor status strip"
        );
    }
}

/// What covers `point`, as the alpha of each layer.
fn layers_at(shape: &egui::Shape, point: Pos2, is_mesh: bool, found: &mut Vec<u8>) {
    match shape {
        egui::Shape::Vec(items) => {
            for item in items {
                layers_at(item, point, is_mesh, found);
            }
        }
        egui::Shape::Rect(r) if !is_mesh && r.rect.contains(point) => found.push(r.fill.a()),
        egui::Shape::Mesh(m) if m.calc_bounds().contains(point) => {
            found.extend(m.vertices.iter().map(|v| v.color.a()).max());
        }
        _ => {}
    }
}

#[test]
fn rendering_translucent_styles_keep_their_decoration_and_no_opaque_layer() {
    let run = |style: &str, opacity: f32, decorations: bool| {
        let ctx = Context::default();
        let config = Config {
            ui_style: style.into(),
            style_decorations: decorations,
            show_hints_on_startup: false,
            window_backdrop: config::WindowBackdrop::PlainAlpha,
            window_opacity: opacity,
            ..Default::default()
        };
        let creation = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = Texterm::new(&creation, config, Strings::default(), None, false);
        app.notices = None;
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1400., 900.))),
            ..Default::default()
        };
        let mut frame = eframe::Frame::_new_kittest();
        let mut output = ctx.run_ui(input, |ui| app.ui(ui, &mut frame));
        output.textures_delta.clear();
        (output, app.editor_rect)
    };
    let at = |output: &egui::FullOutput, point: Pos2, is_mesh: bool| {
        let mut found = vec![];
        for item in &output.shapes {
            if item.clip_rect.contains(point) {
                layers_at(&item.shape, point, is_mesh, &mut found);
            }
        }
        found
    };
    for style in [
        "tui",
        "modern_gui",
        "blocks",
        "code",
        "orchard",
        "studio",
        "doll",
    ] {
        let (output, editor) = run(style, 0.5, true);
        for point in [editor.center(), pos2(editor.left() - 90., 640.)] {
            let layers = at(&output, point, false);
            assert!(!layers.contains(&255), "{style} {point:?}: {layers:?}");
        }
    }
    // Between the edge and the panes, and over the floor beside the inventory.
    let (side, floor) = (pos2(30., 400.), pos2(330., 880.));
    let (solid, _) = run("blocks", 1., true);
    assert!(at(&solid, side, true).contains(&255) && at(&solid, floor, true).contains(&255));
    let (clear, _) = run("blocks", 0.5, true);
    for point in [side, floor] {
        let layers = at(&clear, point, true);
        assert!(
            !layers.is_empty() && !layers.contains(&255),
            "{point:?}: {layers:?}"
        );
    }
    for opacity in [1., 0.5] {
        let (plain, _) = run("blocks", opacity, false);
        for point in [side, floor] {
            assert_eq!(at(&plain, point, true), [0; 0], "{opacity} {point:?}");
        }
    }
}

#[test]
fn rendering_formula_and_symbol_meshes_have_multisampling() {
    let mut cache = crate::preview::math::MathCache::default();
    for (src, display) in [(r"\frac{a}{b}", false), ("∑", true)] {
        let formula = cache
            .get(src, display, 18., egui::Color32::WHITE, 1.)
            .unwrap();
        assert!(
            formula
                .shapes
                .iter()
                .any(|s| matches!(s, egui::Shape::Mesh(_)))
        );
    }
    assert_eq!(crate::window_options().multisampling, 4);
}

#[test]
fn rendering_alt_bindings_can_be_disabled() {
    let ctx = Context::default();
    let config = Config::parse("alt_mouse_window = false").unwrap();
    let mut app = Texterm::new(
        &eframe::CreationContext::_new_kittest(ctx.clone()),
        config,
        Strings::default(),
        None,
        false,
    );
    let mut input = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(900., 600.))),
        events: [PointerButton::Primary, PointerButton::Secondary]
            .map(|button| Event::PointerButton {
                pos: pos2(400., 300.),
                button,
                pressed: true,
                modifiers: Modifiers::ALT,
            })
            .into(),
        ..Default::default()
    };
    app.raw_input_hook(&ctx, &mut input);
    assert_eq!(input.events.len(), 2);
    assert!(app.native_gesture.is_none() && app.secondary_resize.is_none());
}

#[test]
fn native_viewport_uses_default_transparent_window_setup() {
    let options = crate::window_options();
    assert_eq!(options.viewport.transparent, Some(true));
    assert_eq!(options.viewport.decorations, Some(false));
    let eframe::egui_wgpu::WgpuSetup::CreateNew(setup) = options.wgpu_options.wgpu_setup else {
        panic!("expected default eframe device creation");
    };
    assert!(setup.native_adapter_selector.is_none());
}

#[test]
fn clear_color_is_transparent_when_translucent_or_backdrop_active() {
    let ctx = Context::default();
    let creation = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut app = Texterm::new(
        &creation,
        Config::default(),
        Strings::default(),
        None,
        false,
    );
    let visuals = egui::Visuals::dark();

    app.config.window_backdrop = config::WindowBackdrop::Solid;
    app.config.window_opacity = 1.0;
    for (backdrop, opacity, alpha) in [
        (config::WindowBackdrop::Solid, 0.6, 0.),
        (config::WindowBackdrop::PlainAlpha, 0.35, 0.),
        (config::WindowBackdrop::PlainAlpha, 0., 0.),
        (config::WindowBackdrop::Mica, 1., 0.),
        (config::WindowBackdrop::Acrylic, 1., 0.),
        (config::WindowBackdrop::Solid, 1., 1.),
    ] {
        app.config.window_backdrop = backdrop;
        app.config.window_opacity = opacity;
        assert_eq!(app.clear_color(&visuals)[3], alpha);
        assert_eq!(
            ui::styles::backdrop::pane_base(&app.config).a(),
            (opacity * 255.).round() as u8
        );
    }
    assert_eq!(app.clear_color(&visuals)[3], 1.0);

    app.config.pdf_window = true;
    app.config.pdf_match_interface_opacity = false;
    app.config.pdf_opacity = 0.5;
    assert_eq!(app.clear_color(&visuals)[3], 0.);
    app.config.pdf_opacity = 1.;
    app.config.window_opacity = 0.7;
    assert_eq!(app.clear_color(&visuals), [0.0, 0.0, 0.0, 0.0]);

    app.config.window_backdrop = config::WindowBackdrop::Acrylic;
    app.config.window_opacity = 1.0;
    assert_eq!(app.clear_color(&visuals), [0.0, 0.0, 0.0, 0.0]);

    app.config.window_opacity = 0.7;
    assert_eq!(app.clear_color(&visuals), [0.0, 0.0, 0.0, 0.0]);

    app.config.window_backdrop = config::WindowBackdrop::Mica;
    assert_eq!(app.clear_color(&visuals), [0.0, 0.0, 0.0, 0.0]);
}

#[test]
fn swapped_tree_and_pdf_same_side_keep_editor_at_narrow_width() {
    for style in ["tui", "modern_gui"] {
        for side in [Side::Left, Side::Right] {
            let ctx = Context::default();
            let creation = eframe::CreationContext::_new_kittest(ctx.clone());
            let mut app = Texterm::new(
                &creation,
                Config {
                    ui_style: style.into(),
                    show_hints_on_startup: false,
                    show_project_tree: true,
                    panels: sides(side, side),
                    project_tree_width: 560.,
                    ..Default::default()
                },
                Strings::default(),
                None,
                false,
            );
            app.notices = None;
            app.show_pdf = true;
            let mut frame = eframe::Frame::_new_kittest();
            ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(640., 480.))),
                    ..Default::default()
                },
                |ui| app.ui(ui, &mut frame),
            )
            .textures_delta
            .clear();
            let pdf = ctx.read_response(PdfView::id()).unwrap().rect;
            assert!(app.editor_rect.width() > 100. && pdf.width() > 100.);
            match side {
                Side::Left => assert!(
                    app.pdf_bounds.left() > 240.
                        && pdf.left() >= app.pdf_bounds.left() - 1.
                        && pdf.right() <= app.editor_rect.left() + 1.,
                    "{style} {pdf:?} {:?} {:?}",
                    app.editor_rect,
                    app.pdf_bounds
                ),
                _ => assert!(
                    app.pdf_bounds.right() < 400.
                        && pdf.right() <= app.pdf_bounds.right() + 1.
                        && pdf.left() >= app.editor_rect.right() - 1.,
                    "{style} {pdf:?} {:?} {:?}",
                    app.editor_rect,
                    app.pdf_bounds
                ),
            }
            assert_eq!(app.config.project_tree_width, 560.);
        }
    }
}

#[test]
fn swapped_tree_and_pdf_sides_invert_splitters_and_keep_problems_in_editor_column() {
    let ctx = Context::default();
    let creation = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut app = Texterm::new(
        &creation,
        Config {
            show_hints_on_startup: false,
            show_project_tree: true,
            show_problems_panel: true,
            show_status_bar: false,
            panels: sides(Side::Right, Side::Left),
            project_tree_width: 200.,
            ..Default::default()
        },
        Strings::default(),
        None,
        false,
    );
    app.notices = None;
    app.show_pdf = true;
    let rect = Rect::from_min_size(Pos2::ZERO, vec2(1000., 640.));
    let mut frame = eframe::Frame::_new_kittest();
    let mut run = |app: &mut Texterm, events| {
        ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(rect),
                events,
                ..Default::default()
            },
            |ui| app.ui(ui, &mut frame),
        )
        .textures_delta
        .clear();
    };
    run(&mut app, vec![]);
    let pdf = ctx.read_response(PdfView::id()).unwrap().rect;
    // The PDF at the left, the editor in the middle and the tree at the right.
    assert!(pdf.right() <= app.editor_rect.left() + 1.0);
    assert!(app.editor_rect.right() < rect.right() - 180.0);

    let start = pos2(pdf.right(), app.pdf_bounds.center().y);
    let end = pos2(
        app.pdf_bounds.left() + app.pdf_bounds.width() * 0.3,
        start.y,
    );
    let button = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    run(
        &mut app,
        vec![Event::PointerMoved(start), button(start, true)],
    );
    assert_eq!(app.split_drag.unwrap().initial.pane, Panel::Pdf);
    run(&mut app, vec![Event::PointerMoved(end)]);
    assert_eq!(app.project.splits.columns[Panel::Pdf as usize], 0.);
    run(&mut app, vec![button(end, false)]);
    assert!((app.project.splits.columns[Panel::Pdf as usize] - 0.3).abs() < 0.01);
    assert!(app.split_drag.is_none());
}

#[test]
fn tools_insert_with_packages_and_cite_in_the_project() {
    let folder = tempfile::tempdir().unwrap();
    let main = folder.path().join("main.tex");
    let text = "\\documentclass{article}\r\n\\begin{document}\r\nAção \r\n\\begin{tabular}{l}\r\na\\\\\r\n\\end{tabular}\r\n\\end{document}";
    fs::write(&main, text).unwrap();
    let ctx = Context::default();
    let creation = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut app = Texterm::new(
        &creation,
        Config::default(),
        Strings::default(),
        None,
        false,
    );
    app.open_folder(folder.path().to_owned(), false);
    let cursor = text
        .replace("\r\n", "\n")
        .find("\n\\begin{tabular}")
        .unwrap();
    let place = |app: &Texterm, piece: &str| {
        let text = app.active().rope().to_string();
        text[..text.find(piece).unwrap() + piece.len()]
            .chars()
            .count()
    };
    assert!(cursor > 0);
    let at = place(&app, "Ação ");
    app.buffers[0].move_to(at, false);
    let symbol = |text: &str, package| crate::ui::tools::Insertion {
        text: text.into(),
        packages: vec![package],
        is_math: true,
        ..Default::default()
    };
    app.insert(symbol("\\leqslant ", "amssymb"));
    let written = app.active().rope().to_string();
    assert!(written.starts_with("\\documentclass{article}\r\n\\usepackage{amssymb}\r\n"));
    assert!(written.contains("Ação $\\leqslant$\r\n"));
    assert_eq!(app.active().cursor, place(&app, "$\\leqslant$"));
    let end = place(&app, "\\end{tabular}\r\n");
    app.buffers[0].move_to(end, false);
    app.insert(crate::ui::tools::Insertion {
        text: "\\begin{table}\n\\end{table}".into(),
        ..Default::default()
    });
    let written = app.active().rope().to_string();
    assert!(written.ends_with("\\end{table}\r\n\\end{document}"));
    app.buffers[0].undo();
    let at = place(&app, "$\\leqslant$");
    app.buffers[0].move_to(at, false);
    app.insert(symbol("\\geqslant ", "amssymb"));
    assert_eq!(
        app.active()
            .rope()
            .to_string()
            .matches("usepackage")
            .count(),
        1
    );
    let entry = || bibtex_entry("souza2024", "10.1/a");
    app.cite(entry());
    let at = place(&app, "\\cite{souza2024");
    app.buffers[0].move_to(at, false);
    app.cite(bibtex_entry("costa2023", "10.1/b"));
    app.cite(entry());
    let written = app.active().rope().to_string();
    assert!(
        written.contains("\\cite{souza2024, costa2023, souza2024}"),
        "{written}"
    );
    let saved = fs::read_to_string(folder.path().join("references.bib")).unwrap();
    assert_eq!(crate::bibtex::parse(&saved).len(), 2);
    // The table around the cursor opens in the window.
    let at = place(&app, "{l}\r\n");
    app.buffers[0].move_to(at, false);
    app.open_tool(crate::editor::keymap::Tool::Table, &ctx);
    assert!(app.tools.panel.is_some());
    let selected = app
        .active()
        .rope()
        .slice(app.active().selected())
        .to_string();
    assert!(selected.starts_with("\\begin{tabular}") && selected.ends_with("\\end{tabular}"));
}

/// The page appears in the place of the code or beside it, follows what is typed and
/// gives the click back to the right line.
#[test]
fn the_page_follows_the_code_and_a_click_on_it_moves_the_cursor() {
    use crate::config::PageView;
    let size = vec2(1200., 700.);
    let text = "\\section{Maré}\n\nAção 🌊 no \\textbf{mar}.\n\n\\newpage\n\n\\section{Fim}\n";
    for style in ["modern", "tui"] {
        let (ctx, mut app) = bare_app(Config {
            ui_style: style.into(),
            ..Default::default()
        });
        app.home = None;
        app.buffers[0].replace(0..0, text);
        app.buffers[0].move_to(0, false);
        app.action(Action::Sheet(PageView::Beside), &ctx);
        assert_eq!(app.page_view(), PageView::Beside);
        for _ in 0..3 {
            draw(&ctx, &mut app, size, vec![]);
        }
        let shown = draw(&ctx, &mut app, size, vec![]);
        // The code at the left is still code; the sheet, at the right, is not.
        assert!(shown.contains("\\section{Maré}"), "{style}: {shown}");
        assert!(shown.lines().any(|line| line == "Maré"), "{style}: {shown}");
        let area = app.editor_rect;
        assert!(area.width() < 620., "{style}: {area:?}");
        app.buffers[0].replace(0..0, "% nova\n\\section{Antes}\n");
        draw(&ctx, &mut app, size, vec![]);
        assert!(
            draw(&ctx, &mut app, size, vec![])
                .lines()
                .any(|line| line == "Antes")
        );
        let at = pos2(area.right() + 120., area.bottom() - 12.);
        for pressed in [true, false] {
            let button = Event::PointerButton {
                pos: at,
                button: PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            };
            draw(&ctx, &mut app, size, vec![Event::PointerMoved(at), button]);
        }
        assert!(app.active().line() > 6, "{style}: {}", app.active().line());
        app.action(Action::Sheet(PageView::Single), &ctx);
        draw(&ctx, &mut app, size, vec![]);
        assert!(!draw(&ctx, &mut app, size, vec![]).contains("\\section{Maré}"));
        app.action(Action::Sheet(PageView::Single), &ctx);
        assert_eq!(app.page_view(), PageView::Off);
    }
}

/// The sheet beside the code shows neither comments nor settings, and a block folded in the
/// code is whole on it, drawn as code and not as text.
#[test]
fn the_page_beside_shows_only_what_goes_to_the_paper() {
    use crate::config::PageView;
    let text = "\\documentclass{article}\n\\usepackage{a}\n\\begin{document}\n% segredo 🌊\nAção.\n\n\\begin{lstlisting}\nx = 1\n\\end{lstlisting}\n\nFim é aqui.\n\\end{document}\n";
    for style in crate::ui::styles::names() {
        let (ctx, mut app) = bare_app(Config {
            ui_style: style.clone(),
            ..Default::default()
        });
        app.home = None;
        app.buffers[0].replace(0..0, text);
        app.buffers[0].move_to(0, false);
        app.action(Action::Sheet(PageView::Beside), &ctx);
        app.buffers[0].collapsed.insert(6);
        for _ in 0..4 {
            draw(&ctx, &mut app, vec2(1200., 700.), vec![]);
        }
        assert!(app.active().collapsed.contains(&6), "{style}");
        let edge = app.editor_rect.right();
        let output = frame_output(&ctx, &mut app, vec2(1200., 700.), vec![]);
        let mut page = String::new();
        for shape in &output.shapes {
            if let egui::Shape::Text(text) = &shape.shape
                && text.pos.x > edge
                && shape.clip_rect.left() >= edge
            {
                page += &format!("{}\n", text.galley.text());
            }
        }
        // Each word is a drawing of its own.
        let page = page.split_whitespace().collect::<Vec<_>>().join(" ");
        for shown in ["Ação.", "x = 1", "Fim é aqui."] {
            assert!(page.contains(shown), "{style} {shown}: {page}");
        }
        for hidden in ["segredo", "usepackage", "lstlisting"] {
            assert!(!page.contains(hidden), "{style} {hidden}: {page}");
        }
    }
}

/// Another style brings other letters: the ones of the drawings kept from before are not
/// where they were, and the strip showed any others.
#[test]
fn no_drawing_keeps_the_letters_of_another_style() {
    use crate::config::PageView;
    let text = "\\begin{tabular}{cc}\nAção & mar \\\\\nlua & sol\n\\end{tabular}\n\nFim é \\textbf{aqui}.\n";
    for (is_fast, page_view) in [(false, PageView::Off), (true, PageView::Beside)] {
        let (ctx, mut app) = bare_app(Config {
            inline_preview: is_fast,
            page_view,
            live_preview_strip: true,
            ..Default::default()
        });
        app.home = None;
        app.buffers[0].replace(0..0, text);
        app.buffers[0].move_to(25, false);
        let size = vec2(1300., 800.);
        for style in ["blocks", "doll", "tui", "modern_gui"] {
            for _ in 0..3 {
                draw(&ctx, &mut app, size, vec![]);
            }
            let config = Config {
                ui_style: style.into(),
                ..app.config.clone()
            };
            app.set_config(config, &ctx);
            draw(&ctx, &mut app, size, vec![]);
            // The same when the image gets full, here with letters of every size.
            let many: String = ('a'..='z').chain('A'..='Z').chain('À'..='ÿ').collect();
            let filled = window::letters_filled;
            for points in (20..).take_while(|_| filled(&ctx) <= 0.8) {
                let font = FontId::proportional(points as f32);
                ctx.fonts_mut(|f| f.layout_no_wrap(many.clone(), font, egui::Color32::WHITE));
            }
            app.letters_filled = filled(&ctx);
            for _ in 0..2 {
                draw(&ctx, &mut app, size, vec![]);
                // The strip waits this long after the text changes.
                std::thread::sleep(std::time::Duration::from_millis(110));
            }
            assert!(filled(&ctx) < 0.8);
            let output = frame_output(&ctx, &mut app, size, vec![]);
            let mut letters = 0;
            for shape in &output.shapes {
                let egui::Shape::Text(text) = &shape.shape else {
                    continue;
                };
                let fresh = ctx.fonts_mut(|f| f.layout_job((*text.galley.job).clone()));
                for (row, new) in text.galley.rows.iter().zip(&fresh.rows) {
                    for (glyph, new) in row.glyphs.iter().zip(&new.glyphs) {
                        assert_eq!(
                            glyph.uv_rect,
                            new.uv_rect,
                            "{style}: {}",
                            text.galley.text()
                        );
                        letters += 1;
                    }
                }
            }
            assert!(letters > 100, "{style}: {letters}");
            // In the text, and in the strip or on the page.
            let has_moon = |shape: &&egui::epaint::ClippedShape| match &shape.shape {
                egui::Shape::Text(text) => text.galley.text().contains("lua"),
                _ => false,
            };
            assert!(output.shapes.iter().filter(has_moon).count() > 1, "{style}");
        }
    }
}

/// Where two halves do not fit, the text itself is drawn: it was left as code.
#[test]
fn a_narrow_window_draws_the_page_in_the_text() {
    use crate::config::PageView;
    let text = "Ação 🌊\n\n\\section{Maré}\n\nO \\textbf{mar}.\n";
    for (width, page) in [(700., PageView::Off), (1200., PageView::Beside)] {
        let (ctx, mut app) = bare_app(Config::default());
        app.home = None;
        app.buffers[0].replace(0..0, text);
        app.buffers[0].move_to(0, false);
        app.action(Action::Sheet(PageView::Beside), &ctx);
        let mut shown = String::new();
        for _ in 0..4 {
            shown = draw(&ctx, &mut app, vec2(width, 700.), vec![]);
        }
        assert_eq!(app.page_view(), page, "{width}");
        let has_code = shown.contains("\\section{Maré}");
        assert_eq!(has_code, page == PageView::Beside, "{width}: {shown}");
    }
}

/// The mirror of Zotero is made again whole: nothing new is written to it, but what it
/// has is cited by the key it gave.
#[test]
fn a_new_reference_never_goes_into_the_zotero_mirror() {
    let folder = tempfile::tempdir().unwrap();
    let main = folder.path().join("main.tex");
    fs::write(
        &main,
        "\\documentclass{article}\n\\begin{document}\nAção 🌊\n\\end{document}\n",
    )
    .unwrap();
    let mirror = folder.path().join("zotero.bib");
    let text = "% zotero version 3\n\n@misc{knuth_texbook,\n  doi = {10.1/a}\n}\n";
    fs::write(&mirror, text).unwrap();
    let ctx = Context::default();
    let creation = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut app = Texterm::new(&creation, plain(), Strings::default(), None, false);
    app.open_folder(folder.path().to_owned(), false);
    app.tools.references = crate::bibtex::parse(text);
    let at = app
        .active()
        .rope()
        .to_string()
        .chars()
        .position(|c| c == '🌊')
        .unwrap()
        + 1;
    app.buffers[app.active].move_to(at, false);
    app.cite(bibtex_entry("other", "10.1/a"));
    assert!(
        app.active()
            .rope()
            .to_string()
            .contains("\\cite{knuth_texbook}")
    );
    app.cite(bibtex_entry("costa2023", "10.1/b"));
    assert_eq!(fs::read_to_string(&mirror).unwrap(), text);
    let own = fs::read_to_string(folder.path().join("references.bib")).unwrap();
    assert_eq!(crate::bibtex::parse(&own)[0].key, "costa2023");
}

fn bibtex_entry(key: &str, doi: &str) -> crate::bibtex::Entry {
    crate::bibtex::Entry::new(
        "misc",
        key.into(),
        vec![("title", key.into()), ("doi", doi.into())],
    )
}

/// Opens a project, waits for the background reading, and gives the application back.
fn with_project(files: &[(&str, &str)]) -> (tempfile::TempDir, Context, Texterm) {
    let folder = tempfile::tempdir().unwrap();
    for (name, text) in files {
        fs::write(folder.path().join(name), text).unwrap();
    }
    let ctx = Context::default();
    let creation = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut app = Texterm::new(&creation, plain(), Strings::default(), None, false);
    app.open_folder(folder.path().to_owned(), false);
    settle(&ctx, &mut app);
    (folder, ctx, app)
}

/// Frames until the project was read for the text on the screen.
fn settle(ctx: &Context, app: &mut Texterm) {
    let mut frame = eframe::Frame::_new_kittest();
    let until = std::time::Instant::now() + std::time::Duration::from_secs(20);
    loop {
        ctx.run_ui(egui::RawInput::default(), |ui| app.ui(ui, &mut frame))
            .textures_delta
            .clear();
        let now = app.active().rope();
        let read = app.tools.read_of.as_ref();
        if read.is_some_and(|(rope, _)| rope.is_instance(now)) && !app.tools.is_reading() {
            break;
        }
        assert!(
            std::time::Instant::now() < until,
            "the project was not read"
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    ctx.run_ui(egui::RawInput::default(), |ui| app.ui(ui, &mut frame))
        .textures_delta
        .clear();
}

#[test]
fn problems_between_files_follow_the_text_and_a_package_is_one_click() {
    let (_folder, ctx, mut app) = with_project(&[
        (
            "main.tex",
            "\\documentclass{article}\n\\begin{document}\nção \\ref{não}\n\\toprule\n\\end{document}\n",
        ),
        ("refs.bib", ""),
    ]);
    let list = |app: &Texterm| -> Vec<_> {
        let issues = app.issues.iter();
        issues
            .map(|d| (d.line, d.column, d.message.clone()))
            .collect()
    };
    let undefined = "Undefined reference: não".to_owned();
    let missing = "\\toprule requires the package booktabs".to_owned();
    assert_eq!(
        list(&app),
        [(3, 10, undefined.clone()), (4, 1, missing.clone())]
    );
    // A new line above moves them at once, before the project is read again.
    app.buffers[0].replace(0..0, "% 🙂\n");
    app.issues_revision = Default::default();
    app.collect_issues();
    assert_eq!(list(&app), [(4, 10, undefined.clone()), (5, 1, missing)]);
    app.require_package("booktabs");
    settle(&ctx, &mut app);
    assert_eq!(list(&app), [(5, 10, undefined)]);
    assert!(
        app.active()
            .rope()
            .to_string()
            .contains("\\usepackage{booktabs}\n")
    );
}

#[test]
fn a_selection_becomes_a_file_and_the_outline_follows_it() {
    let text = "\\documentclass{article}\n\\begin{document}\n\\section{A}\n\\section{Ação e \\emph{reação} 🙂}\nç ã\n\\end{document}\n";
    let (folder, ctx, mut app) = with_project(&[("main.tex", text)]);
    let titles = |app: &Texterm| -> Vec<_> {
        let outline = app.tools.survey.outline.iter();
        outline
            .map(|h| {
                (
                    h.path.file_name().unwrap().to_owned(),
                    h.line,
                    h.title.clone(),
                )
            })
            .collect()
    };
    assert_eq!(
        titles(&app)[1],
        ("main.tex".into(), 3, "Ação e reação 🙂".into())
    );
    let start = app.active().rope().line_to_char(3);
    let end = app.active().rope().line_to_char(5);
    app.buffers[0].move_to(start, false);
    app.buffers[0].move_to(end, true);
    app.action(Action::Extract, &ctx);
    assert_eq!(app.extraction.as_ref().unwrap().name, "acao-e-reacao.tex");
    app.extraction.as_mut().unwrap().name = "../fora".into();
    assert!(app.extract().is_err(), "outside of the project");
    app.extraction.as_mut().unwrap().name = "partes/ação".into();
    app.extract().unwrap();
    let made = fs::read_to_string(folder.path().join("partes/ação.tex")).unwrap();
    assert_eq!(made, "\\section{Ação e \\emph{reação} 🙂}\nç ã\n");
    let main = app.active().rope().to_string();
    assert!(
        main.contains("\\section{A}\n\\input{partes/ação}\n\\end{document}"),
        "{main}"
    );
    app.extraction = None;
    settle(&ctx, &mut app);
    assert_eq!(
        titles(&app)[1],
        ("ação.tex".into(), 0, "Ação e reação 🙂".into())
    );
    app.buffers[0].undo();
    assert_eq!(app.active().rope().to_string(), text);
}

/// What an import brings is opened, and the report says what did not cross.
#[test]
fn an_import_ends_with_a_report() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("ação.tex");
    fs::write(&file, "Olá 🙂").unwrap();
    let (ctx, mut app) = bare_app(Config::default());
    let (path, lost) = (file.clone(), r"Not converted: \foo (×2)".to_owned());
    app.convert(&ctx, true, move || Ok((path, vec![lost])));
    for _ in 0..200 {
        draw(&ctx, &mut app, vec2(900., 600.), vec![]);
        if app.notices.is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let report = app.notices.take().unwrap();
    assert!(report.contains("ação.tex is ready") && report.contains(r"\foo (×2)"));
    assert_eq!(app.active().path.as_ref(), Some(&file));
    app.convert(&ctx, true, || {
        Err("texterm does not know this format.".into())
    });
    while app.conversion.is_some() {
        draw(&ctx, &mut app, vec2(900., 600.), vec![]);
    }
    assert!(app.notices.unwrap().contains("does not know"));
}

/// A drawing goes to a file, the other program saves it, and the document follows.
#[test]
fn a_drawing_comes_back_from_another_program() {
    let folder = tempfile::tempdir().unwrap();
    let main = folder.path().join("main.tex");
    let text = "Ação 🙂\r\n\\begin{tikzpicture}\r\n\\draw (0,0);\r\n\\end{tikzpicture}\r\nfim\r\n";
    fs::write(&main, text).unwrap();
    let program = folder.path().join("ação.exe");
    let (ctx, mut app) = bare_app(Config {
        drawing_program: format!("\"{}\"", program.display()),
        ..Config::default()
    });
    assert!(app.open_project_file(main));
    app.draw_outside(&ctx);
    assert!(app.notices.take().unwrap().contains("Place the cursor"));
    app.buffers[0].move_to(40, false);
    app.draw_outside(&ctx);
    assert!(app.notices.take().unwrap().contains("Install TikZiT"));
    fs::write(&program, "").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
    }
    app.draw_outside(&ctx);
    let file = app.drawing.as_ref().unwrap().file();
    let sent = fs::read_to_string(&file).unwrap();
    assert!(sent.starts_with("\\begin{tikzpicture}"));
    let follow = |app: &mut Texterm, text: &str| {
        fs::write(&file, text).unwrap();
        for _ in 0..100 {
            app.follow_drawing();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        app.active().rope().to_string()
    };
    let saved = "\\begin{tikzpicture}\n\\draw (1,1);\n\\end{tikzpicture}\n\n";
    let expected = text.replace("(0,0)", "(1,1)");
    assert_eq!(follow(&mut app, saved), expected);
    assert_eq!(
        follow(&mut app, ""),
        expected,
        "an empty file is not a drawing"
    );
    // The document changes too: it wins, and the person is told.
    app.buffers[0].replace(40..41, "X");
    let mine = app.active().rope().to_string();
    assert_eq!(follow(&mut app, &saved.replace("(1,1)", "(2,2)")), mine);
    assert!(app.notices.unwrap().contains("did not enter") && app.drawing.is_none());
}

#[test]
fn syntax_and_indent_in_every_style() {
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
            inline_preview: false,
            ..plain()
        });
        app.buffers[0] = DocumentBuffer::new(
            Some("test.tex".into()),
            BufferKind::Document,
            r"\url{a%20b} \textbf{ok}",
        );
        let size = vec2(1920., 1080.);
        let shown = draw(&ctx, &mut app, size, vec![]);
        assert!(shown.contains("textbf"), "{style}");
        assert!(Action::SmartIndent.fits(app.format()));
        app.buffers[0] =
            DocumentBuffer::new(Some("test.typ".into()), BufferKind::Document, "$dxd$");
        app.buffers[0].cursor = 3;
        app.buffers[0].selection = Some(2);
        app.action(Action::Bold, &ctx);
        let shown = draw(&ctx, &mut app, size, vec![]);
        assert!(shown.contains("d bold(x)d"), "{style}");
        assert!(!Action::SmartIndent.fits(app.format()));
        assert!(Action::SmartIndent.misfit(app.format()).contains(".bib"));
    }
}

#[test]
fn closing_an_inactive_tab_preserves_the_active_document() {
    let (ctx, mut app) = bare_app(Config::default());
    app.buffers[0].path = Some(PathBuf::from("first.tex"));
    app.buffers.push(DocumentBuffer::new(
        Some(PathBuf::from("second.tex")),
        BufferKind::Document,
        "",
    ));
    app.buffers.push(DocumentBuffer::new(
        Some(PathBuf::from("third.tex")),
        BufferKind::Document,
        "",
    ));
    app.switch(2);
    app.request(Pending::CloseTab(0), &ctx);
    assert_eq!(app.active().path.as_deref(), Some(Path::new("third.tex")));
    assert_eq!(app.buffers.len(), 2);
}

/// A document that lacks packages asks, and only the answer lets the network in. What
/// compiles by itself while one writes never asks.
#[test]
fn missing_packages_are_downloaded_only_after_a_yes() {
    let ctx = Context::default();
    let size = vec2(1200., 800.);
    let mut app = Texterm::new(
        &eframe::CreationContext::_new_kittest(ctx.clone()),
        Config::default(),
        Strings::default(),
        None,
        false,
    );
    (app.notices, app.home) = (None, None);
    let dir = tempfile::tempdir().unwrap();
    let main = dir.path().join("ação.tex");
    fs::write(&main, "\\documentclass{article}").unwrap();
    app.buffers[0].path = Some(main.clone());
    app.project.main_tex = Some(main.clone());
    let lack = |app: &mut Texterm, automatic: bool| {
        let (tx, result) = std::sync::mpsc::channel();
        app.build = Some(Build {
            mode: runner::BuildMode::Full,
            automatic,
            started: std::time::Instant::now(),
            steps: Default::default(),
            path: main.clone(),
            result,
            control: Default::default(),
        });
        for event in [
            runner::Progress::Download("siunitx".into(), 71_204),
            runner::Progress::Missing(vec!["pgfplots".into()]),
            runner::Progress::Done(Ok(false)),
        ] {
            tx.send(event).unwrap();
        }
        app.check_build(&ctx);
    };
    lack(&mut app, true);
    assert!(app.missing_packages.is_none());
    let said = |d: &Diagnostic| d.warning && d.message.contains("pgfplots");
    assert!(app.compiler_issues.iter().any(said));
    lack(&mut app, false);
    assert!(app.build_log.contains("Downloading siunitx (72 KB)"));
    for (button, starts) in [("Not now", false), ("Download and compile", true)] {
        lack(&mut app, false);
        // The window takes its size in the first frames.
        for _ in 0..3 {
            frame_output(&ctx, &mut app, size, vec![]);
        }
        writing::click_label(&ctx, &mut app, size, button);
        assert!(app.missing_packages.is_none(), "{button}");
        assert_eq!(app.build.is_some(), starts, "{button}");
        assert!(!app.may_download);
    }
    assert_eq!(app.config.latex_downloads, "ask");
}
