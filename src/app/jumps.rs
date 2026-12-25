//! Saltar do código para o PDF e do PDF para o código.
//!
//! Ideia central: o mapa pode estar sendo lido, o PDF pode ser de antes da última
//! edição e o alvo pode estar em outro arquivo; o salto guarda o que quer e se completa
//! quando as partes chegam, sem travar a tela. Entra: um lugar em um dos lados. Sai: o
//! lugar no outro, com um brilho em cima dele.
use super::*;
use crate::compiler::synctex::{self, Destination};
use crate::files::paths;
use crate::pdf_sync::{SourceHit, find_source, prepare_print};
use crate::tex_paths::input_path;
use std::ops::Range;

#[derive(Default)]
pub(super) struct Jumps {
    pub failed: Option<PathBuf>,
    pub(super) focus: Option<Id>,
    /// Um salto para o PDF à espera do texto das páginas em que pode cair.
    forward: Option<Forward>,
}
impl Jumps {
    pub(super) fn is_waiting(&self) -> bool {
        self.forward.is_some()
    }
}

struct Forward {
    main: PathBuf,
    path: PathBuf,
    position: usize,
    pages: Vec<usize>,
    asked: std::time::Instant,
}
/// Um PDF que demora mais para ler recebe a posição aproximada do SyncTeX.
const READING_LIMIT: std::time::Duration = std::time::Duration::from_secs(3);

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
        self.config.has(Module::Pdf) && self.pdf.is_some()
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
        self.sync_index(None);
        let place = self.sync_index.as_ref().and_then(|(root, map)| {
            let is_open = |b: &&DocumentBuffer| b.path.as_ref() == Some(&path);
            let buffer = self.buffers.iter().find(is_open)?;
            (root == &main).then(|| prepare_print(map, buffer, index))?
        });
        let Some((position, mut pages)) = place else {
            self.sync_warning("No match in the PDF");
            return;
        };
        if pages.is_empty() {
            // Sem mapa, como no Markdown e no Typst: as palavras de qualquer página
            // podem responder.
            pages = (0..self.pdf.as_ref().map_or(0, PdfView::page_count)).collect();
        }
        self.jumps.forward = Some(Forward {
            main,
            path,
            position,
            pages,
            asked: std::time::Instant::now(),
        });
        self.finish_forward();
    }

    /// Completa um salto para o PDF depois que as páginas foram lidas.
    pub(super) fn finish_forward(&mut self) {
        let (Some(jump), Some(pdf)) = (&self.jumps.forward, &mut self.pdf) else {
            return;
        };
        let words = jump.pages.iter();
        let words: Vec<_> = words
            .filter_map(|&page| Some((page, pdf.words_on(page)?)))
            .collect();
        if words.len() < jump.pages.len() && jump.asked.elapsed() < READING_LIMIT {
            return;
        }
        let jump = self.jumps.forward.take().unwrap();
        let broken = self.jumps.failed.as_ref() == Some(&jump.main);
        let found = self.sync_index.as_ref().and_then(|(root, map)| {
            let target =
                (root == &jump.main).then(|| map.print_of(&jump.path, jump.position, &words))??;
            let mut open = self.buffers.iter();
            let dirty = open.any(|b| b.path.as_ref() == Some(&jump.path) && b.dirty);
            let stale = map.stale_for(&jump.path) || dirty;
            Some((target, pdf_state(stale, broken || map.has_errors)))
        });
        match found {
            Some((target, state)) => {
                pdf.navigate(Some(jump.main), target);
                pdf.sync_message = state;
                if self.config.synctex_focus_pdf {
                    self.jumps.focus = Some(PdfView::id());
                }
            }
            None => self.sync_warning("No match in the PDF"),
        }
    }

    pub(super) fn sync_inverse(&mut self, target: Destination, ctx: &Context) {
        if !self.sync_enabled() {
            return;
        }
        let printed = self.pdf.as_mut().and_then(|pdf| pdf.words_on(target.page));
        let printed = printed.unwrap_or_else(|| Vec::new().into());
        let selected = self.viewer.selected.clone();
        let Some(main) = selected
            .as_ref()
            .map(|pdf| crate::project::source_of(pdf))
            .or_else(|| self.build_path())
        else {
            // Um rascunho não tem caminho no projeto. Só se aceita um contexto local
            // único.
            let buffer = &self.buffers[..1];
            if !buffer[0].dirty
                && let Ok(Some(hit)) = find_source(None, &target, &printed, buffer, None)
                && !hit.chars.is_empty()
            {
                self.apply_sync_span(hit.chars, ctx);
            }
            return;
        };
        self.sync_index(selected.as_deref());
        let map = self
            .sync_index
            .as_ref()
            .filter(|(root, _)| root == &main)
            .map(|(_, map)| map);
        let Ok(Some(mut hit)) = find_source(map, &target, &printed, &self.buffers, Some(&main))
        else {
            self.sync_warning("No match in the source");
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
        if self.config.pdf_window && self.config.synctex_focus_editor {
            ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, ViewportCommand::Focus);
        }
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
            modules: crate::modules::Modules::default().with(Module::Pdf, true),
            ..Default::default()
        },
        Strings::default(),
        None,
        false,
    );
    app.buffers[0] = DocumentBuffer::open(main.clone(), BufferKind::Document)?;
    app.sync_forward(main.clone(), 9);
    assert!(app.pdf.as_ref().unwrap().sync_message.is_none());
    let bounds = Rect::from_min_size(pos2(170., 125.), vec2(30., 10.));
    let word = crate::compiler::alignment::PrintedWord {
        text: "alpha".into(),
        bounds,
        is_split: false,
    };
    app.pdf.as_mut().unwrap().set_words(1, vec![word]);
    app.finish_forward();
    assert!(app.jumps.forward.is_none());
    let target = Destination {
        page: 1,
        point: bounds.center(),
        bounds: None,
    };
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
                modules: crate::modules::Modules::default()
                    .with(Module::Pdf, true)
                    .with(Module::Git, false)
                    .with(Module::Ai, false),
                auto_save_on_switch: false,
                ..Default::default()
            },
            Strings::default(),
            None,
            false,
        );
        // Uma configuração salva em outro teste não pode trocar as abas e o foco entre
        // o primeiro quadro e o clique.
        app.watch = None;
        app.notices = None;
        app.bindings = Bindings::parse(keybinds::template()).unwrap();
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

        // Salta de novo para o mesmo filho, agora aberto e dobrado.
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
