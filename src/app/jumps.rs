use super::*;
use crate::compiler::synctex::{self, Destination};
use crate::files::paths;
use crate::pdf_sync::{SourceHit, find_in_pdf, find_source};
use crate::tex_paths::input_path;
use std::ops::Range;

#[derive(Default)]
pub(super) struct Jumps {
    pub failed: Option<PathBuf>,
    pub(super) focus: Option<Id>,
}

fn pdf_state(stale: bool, errors: bool) -> Option<String> {
    if errors {
        Some("PDF · build errors".into())
    } else if stale {
        Some("stale PDF".into())
    } else {
        None
    }
}

impl Texterm {
    fn sync_enabled(&self) -> bool {
        self.loaded.pdf && self.config.pdf_viewer_enabled && self.pdf.is_some()
    }

    fn sync_warning(&mut self, message: &str) {
        if let Some(pdf) = &mut self.pdf {
            pdf.sync_message = Some(message.into());
        }
    }

    pub(super) fn sync_forward(&mut self, path: PathBuf, index: usize) {
        if !self.sync_enabled() {
            return;
        }
        let Some(main) = self.build_path() else {
            return;
        };
        self.show_pdf = true;
        self.viewer.selected = None;
        self.pdf.as_mut().unwrap().set_source(Some(main.clone()));
        let broken = self.jumps.failed.as_ref() == Some(&main);
        self.sync_index(None);
        let Some((target, stale, errors)) = self.sync_index.as_ref().and_then(|(root, map)| {
            if root != &main {
                return None;
            }
            let buffer = self
                .buffers
                .iter()
                .find(|b| b.path.as_ref() == Some(&path))?;
            let target = find_in_pdf(map, buffer, synctex::word_at(buffer, index)?)?;
            Some((
                target,
                map.stale_for(&path) || buffer.dirty,
                broken || map.has_errors,
            ))
        }) else {
            self.sync_warning("No PDF match");
            return;
        };
        let pdf = self.pdf.as_mut().unwrap();
        pdf.navigate(Some(main), target);
        pdf.subtle = true;
        pdf.sync_message = pdf_state(stale, errors);
    }

    pub(super) fn sync_inverse(&mut self, target: Destination, ctx: &Context) {
        if !self.sync_enabled() {
            return;
        }
        let selected = self.viewer.selected.clone();
        let Some(main) = selected
            .as_ref()
            .map(|pdf| pdf.with_extension("tex"))
            .or_else(|| self.build_path())
        else {
            // A scratch buffer has no project path. Only accept a unique local context.
            let buffer = &self.buffers[0];
            if !buffer.dirty
                && let Some(span) =
                    synctex::context_span(buffer, None, &target.word, &target.neighbors)
            {
                self.apply_sync_span(span, ctx);
            }
            return;
        };
        self.sync_index(selected.as_deref());
        let map = self
            .sync_index
            .as_ref()
            .filter(|(root, _)| root == &main)
            .map(|(_, map)| map);
        let Ok(Some(mut hit)) = find_source(map, &target, &self.buffers, Some(&main)) else {
            self.sync_warning("No source match");
            return;
        };
        let broken = self.jumps.failed.as_ref() == Some(&main);
        hit.is_stale |= broken;
        hit.has_errors |= broken;
        self.follow_hit(main, hit, ctx);
    }

    fn follow_hit(&mut self, main: PathBuf, hit: SourceHit, ctx: &Context) {
        let Ok(file) = self.jump_path(&main, &hit.file) else {
            self.sync_warning("Source outside project or unavailable");
            return;
        };
        if !self.open_project_file(file) {
            return;
        }
        if main.is_file() {
            self.project.main_tex = Some(main);
            self.viewer.selected = None;
        }
        if hit.chars.end > self.buffers[0].len() {
            self.sync_warning("Source changed · click again");
            return;
        }
        self.apply_sync_span(hit.chars, ctx);
        self.pdf.as_mut().unwrap().sync_message = pdf_state(hit.is_stale, hit.has_errors);
    }

    fn jump_path(&self, main: &Path, file: &Path) -> io::Result<PathBuf> {
        let dir = main
            .parent()
            .filter(|d| !d.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let root = self.project.project_root.as_deref().unwrap_or(dir);
        let path = input_path(dir, file)?;
        paths::canonical_source(root, &path)?;
        Ok(path)
    }

    fn apply_sync_span(&mut self, span: Range<usize>, ctx: &Context) {
        self.selection_drag = None;
        self.buffers[0].configure_folds(&self.config);
        synctex::apply_jump(&mut self.buffers[0], span.clone(), true);
        self.sync_highlight = Some((span, ctx.input(|i| i.time)));
        self.focus_editor = false;
        self.restore_pdf_focus = false;
        let target = if self.config.synctex_focus_editor {
            if self.config.editor_mode == "vim" {
                self.vim.reset();
                self.vim.mode = VimMode::Insert;
            }
            self.editor_id()
        } else {
            PdfView::id()
        };
        ctx.memory_mut(|m| m.request_focus(target));
        self.jumps.focus = Some(target);
        self.reveal_cursor = true;
        ctx.request_repaint();
    }
}

#[test]
fn word_jumps_both_ways_through_the_compiled_map() -> io::Result<()> {
    use std::io::Write;
    let dir = tempfile::tempdir()?;
    let main = dir.path().join("main.tex");
    fs::write(&main, "ç ã é 🙂\nalpha beta")?;
    let mut map = flate2::write::GzEncoder::new(
        fs::File::create(main.with_extension("synctex.gz"))?,
        flate2::Compression::fast(),
    );
    writeln!(
        map,
        "Input:1:./main.tex\nUnit:1\nMagnification:1000\n{{2\nx1,2,1:11162458,8865054\n}}2"
    )?;
    map.finish()?;
    let ctx = Context::default();
    let mut app = Texterm::new(
        &eframe::CreationContext::_new_kittest(ctx.clone()),
        Config {
            pdf_viewer_enabled: true,
            ..Default::default()
        },
        Strings::default(),
        None,
        false,
    );
    app.buffers[0] = DocumentBuffer::open(main.clone(), BufferKind::Tex)?;
    app.sync_forward(main.clone(), 9);
    assert!(app.pdf.as_ref().unwrap().sync_message.is_none());
    let target = app
        .sync_index(None)
        .unwrap()
        .forward(&main, 1, 0, 10, "alpha".into())
        .unwrap();
    app.sync_inverse(target, &ctx);
    assert!(app.pdf.as_ref().unwrap().sync_message.is_none());
    assert_eq!(app.active().rope().slice(app.active().selected()), "alpha");
    Ok(())
}

#[test]
fn jump_to_closed_child_keeps_selection_focus_and_undo() {
    use eframe::App;
    use egui::Modifiers;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("book")).unwrap();
    let main = root.join("book/main.tex");
    let child = root.join("ç ã é 🙂.tex");
    fs::write(&main, "\\input{../ç ã é 🙂}\r\n").unwrap();
    let prefix = "ç ã é 🙂\r\n\\section{Título}\r\n";
    let raw = format!("{prefix}eco eco,\r\n");
    fs::write(&child, &raw).unwrap();
    for (style, mode, fast, focus) in [
        ("tui", "standard", false, true),
        ("modern_gui", "vim", true, true),
        ("tui", "standard", true, false),
        ("modern_gui", "vim", false, false),
    ] {
        let ctx = Context::default();
        let mut app = Texterm::new(
            &eframe::CreationContext::_new_kittest(ctx.clone()),
            Config {
                ui_style: style.into(),
                editor_mode: mode.into(),
                inline_preview: fast,
                synctex_focus_editor: focus,
                enable_editor_tabs: true,
                show_hints_on_startup: false,
                show_menu_hint: false,
                show_project_tree: false,
                pdf_viewer_enabled: true,
                git_mode: config::GitMode::Disabled,
                ai_enabled: false,
                auto_save_on_switch: false,
                ..Default::default()
            },
            Strings::default(),
            None,
            false,
        );
        // A config save in another test must not replace the tab and focus
        // settings between the initial frame and the review click.
        app.watch = None;
        app.notices = None;
        app.bindings = Bindings::parse(keybinds::TEMPLATE).unwrap();
        app.project.project_root = Some(root.to_owned());
        assert!(app.open_project_file(main.clone()));
        app.show_pdf = true;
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
        };
        run(&mut app, vec![]);
        ctx.memory_mut(|m| m.request_focus(PdfView::id()));
        let first = prefix.chars().count();
        let hit = |file: &str, start| SourceHit {
            file: file.into(),
            chars: start..start + 3,
            is_stale: true,
            has_errors: false,
        };
        app.follow_hit(main.clone(), hit("../ç ã é 🙂.tex", first), &ctx);
        assert_eq!(
            app.pdf.as_ref().unwrap().sync_message.as_deref(),
            Some("stale PDF")
        );
        let check = |app: &Texterm, offset| {
            assert_eq!(app.buffers.len(), 2, "{style} {mode} {:?}", app.notices);
            assert!(paths::same_source(
                app.active().path.as_deref().unwrap(),
                &child
            ));
            assert_eq!(app.active().selected(), offset..offset + 3);
            assert_eq!(app.active().rope().slice(app.active().selected()), "eco");
            assert_eq!(ctx.memory(|m| m.has_focus(app.editor_id())), focus);
            assert_eq!(PdfView::focused(&ctx), !focus);
        };
        check(&app, first);
        run(&mut app, vec![]);
        check(&app, first);

        // Jump again into the same child, now open and folded.
        app.buffers[0].collapsed.insert(1);
        assert!(app.open_project_file(main.clone()));
        assert!(app.active().selected().is_empty());
        run(&mut app, vec![]);
        app.follow_hit(main.clone(), hit("../ç ã é 🙂.tex", first + 4), &ctx);
        check(&app, first + 4);
        assert!(app.active().collapsed.is_empty());
        for _ in 0..2 {
            run(&mut app, vec![]);
            check(&app, first + 4);
        }
        run(&mut app, vec![Event::Text("ação".into())]);
        if focus {
            assert_eq!(
                app.active().rope().to_string(),
                format!("{prefix}eco ação,\r\n")
            );
            run(
                &mut app,
                vec![Event::Key {
                    key: Key::Z,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Modifiers::CTRL | Modifiers::COMMAND,
                }],
            );
        }
        assert_eq!(app.active().rope().to_string(), raw);
    }
}
