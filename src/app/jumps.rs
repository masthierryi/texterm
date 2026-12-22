use super::*;
use crate::compiler::synctex::{self, Destination};
use crate::sync::{
    Candidate, PrecisionLevel, SyncEngineMode, SyncIndex, SyncResult, aligner::Aligner,
    normalize_source_lf, paths, pdf_words::folded_key, projector,
};
use std::ops::Range;

#[derive(Default)]
pub(super) struct Jumps {
    pub failed: Option<PathBuf>,
    pub(super) focus: Option<Id>,
    review: Option<Review>,
}

struct Review {
    main: PathBuf,
    clicked: String,
    sources: std::collections::BTreeMap<PathBuf, ropey::Rope>,
}

#[test]
fn sync_routes_use_legacy_forward_and_selected_inverse() -> io::Result<()> {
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
    for mode in [SyncEngineMode::Legacy, SyncEngineMode::V2] {
        let mut app = Texterm::new(
            &eframe::CreationContext::_new_kittest(ctx.clone()),
            Config {
                sync_engine: mode,
                pdf_viewer_enabled: true,
                ..Default::default()
            },
            Strings::default(),
            None,
            false,
        );
        app.buffers[0] = DocumentBuffer::open(main.clone(), BufferKind::Tex)?;
        // Only the legacy map exists. A V2 lookup needs the absent PDF.
        app.sync_forward(main.clone(), 9);
        assert!(app.pdf.as_ref().unwrap().review.is_none());
        let target = app
            .sync_index(None)
            .unwrap()
            .forward(&main, 1, 0, 10, "alpha".into())
            .unwrap();
        app.sync_inverse(target, &ctx);
        assert_eq!(
            app.pdf.as_ref().unwrap().review.is_some(),
            mode == SyncEngineMode::V2
        );
    }
    Ok(())
}

fn source_span(source: &str, range: Range<usize>, clicked: &str) -> Range<usize> {
    if !range.is_empty() {
        return range;
    }
    let key = folded_key(clicked);
    if key.is_empty() {
        return range;
    }
    // Only step over indentation. Never skip TeX syntax or punctuation
    // to find a later occurrence, even when the word would match.
    let pos = range.start
        + source
            .chars()
            .skip(range.start)
            .take_while(|c| matches!(c, ' ' | '\t'))
            .count();
    projector::token_at(source, pos)
        .filter(|t| t.folded_key == key)
        .map_or(range, |t| t.raw_char_start..t.raw_char_end)
}

fn indicator(stale: bool, errors: bool, alternatives: bool) -> Option<&'static str> {
    if errors {
        Some("PDF · build errors")
    } else if stale {
        Some("stale PDF")
    } else if alternatives {
        Some("Other matches")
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
            pdf.review = Some((message.into(), vec![]));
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
        self.jumps.review = None;
        let broken = self.jumps.failed.as_ref() == Some(&main);
        // Both modes use SyncTeX source coordinates for forward search.
        self.sync_index(None);
        let Some((target, stale, errors)) = self.sync_index.as_ref().and_then(|(root, map)| {
            if root != &main {
                return None;
            }
            let b = self
                .buffers
                .iter()
                .find(|b| b.path.as_ref() == Some(&path))?;
            let dest = crate::sync::legacy_forward(map, b, synctex::word_at(b, index)?)?;
            Some((
                dest,
                map.stale_for(&path) || b.dirty,
                broken || map.has_errors,
            ))
        }) else {
            self.sync_warning("No PDF match");
            return;
        };
        let pdf = self.pdf.as_mut().unwrap();
        pdf.navigate(Some(main), target);
        pdf.subtle = true;
        pdf.review = indicator(stale, errors, false).map(|m| (m.into(), vec![]));
    }

    pub(super) fn sync_inverse(&mut self, mut target: Destination, ctx: &Context) {
        if !self.sync_enabled() {
            return;
        }
        self.jumps.review = None;
        let selected = self.viewer.selected.clone();
        let Some(main) = selected
            .as_ref()
            .map(|p| p.with_extension("tex"))
            .or_else(|| self.build_path())
        else {
            // A scratch buffer has no project path. Only accept a unique local context.
            let b = &self.buffers[0];
            if !b.dirty
                && let Some(span) = synctex::context_span(b, None, &target.word, &target.neighbors)
            {
                self.apply_sync_span(span, ctx);
            }
            return;
        };
        let mode = self.config.sync_engine;
        let broken = self.jumps.failed.as_ref() == Some(&main);
        let point = self
            .pdf
            .as_mut()
            .unwrap()
            .click_point
            .take()
            .unwrap_or(target.point);
        let hit = match mode {
            SyncEngineMode::Legacy => {
                self.sync_index(selected.as_deref());
                let map = self
                    .sync_index
                    .as_ref()
                    .filter(|(p, _)| p == &main)
                    .map(|(_, i)| i);
                mode.resolve(map, &target, &self.buffers, Some(&main), broken)
            }
            SyncEngineMode::V2 => {
                let Ok(engine) = Aligner::load_viewed(
                    &main,
                    &self.buffers,
                    Some(target.page),
                    self.project.project_root.as_deref(),
                    self.viewed_revision(&main),
                ) else {
                    self.sync_warning("PDF or source unavailable");
                    return;
                };
                target.point = point;
                mode.resolve(
                    SyncIndex::V2(&engine),
                    &target,
                    &self.buffers,
                    Some(&main),
                    broken,
                )
            }
        };
        let Ok(Some(mut hit)) = hit else {
            self.sync_warning("No source match");
            return;
        };
        hit.is_stale |= broken;
        self.follow_hit(main, hit, &target.word, ctx);
    }

    fn follow_hit(&mut self, main: PathBuf, mut hit: SyncResult, clicked: &str, ctx: &Context) {
        if hit.precision == PrecisionLevel::Ambiguous {
            if hit.candidates.is_empty() {
                self.sync_warning("No source match");
                return;
            }
            let best = hit.candidates.remove(0);
            hit.file = best.file;
            hit.char_start = best.char_start;
            hit.char_end = best.char_end;
        } else {
            hit.candidates.clear();
            if matches!(hit.precision, PrecisionLevel::Line | PrecisionLevel::Region) {
                hit.char_end = hit.char_start;
            }
        }
        if !self.jump_to(&main, &hit.file, hit.char_start..hit.char_end, clicked, ctx) {
            return;
        }
        let alternatives = !hit.candidates.is_empty();
        // Each alternative must be checked against its own revision, even
        // if it points to another file or the user changes tabs first.
        self.jumps.review = alternatives.then(|| {
            let mut sources = std::collections::BTreeMap::new();
            for c in &hit.candidates {
                if !sources.contains_key(&c.file)
                    && let Some(rope) = self.jump_snapshot(&main, &c.file)
                {
                    sources.insert(c.file.clone(), rope);
                }
            }
            Review {
                main,
                clicked: clicked.into(),
                sources,
            }
        });
        self.pdf.as_mut().unwrap().review = indicator(hit.is_stale, hit.has_errors, alternatives)
            .map(|message| (message.into(), hit.candidates));
    }

    pub(super) fn choose_jump(&mut self, c: Candidate, ctx: &Context) {
        if !self.sync_enabled() {
            return;
        }
        let Some(review) = self.jumps.review.take() else {
            return;
        };
        if !review.sources.get(&c.file).is_some_and(|original| {
            self.jump_snapshot(&review.main, &c.file).as_ref() == Some(original)
        }) {
            self.sync_warning("Source changed · click again");
            return;
        }
        self.jump_to(
            &review.main,
            &c.file,
            c.char_start..c.char_end,
            &review.clicked,
            ctx,
        );
    }

    fn jump_path(&self, main: &Path, file: &Path) -> io::Result<PathBuf> {
        let dir = main
            .parent()
            .filter(|d| !d.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let root = self.project.project_root.as_deref().unwrap_or(dir);
        let path = paths::input_path(dir, file)?;
        paths::canonical_source(root, &path)?;
        Ok(path)
    }

    fn jump_snapshot(&self, main: &Path, file: &Path) -> Option<ropey::Rope> {
        let path = self.jump_path(main, file).ok()?;
        if let Some(index) = self.tex_buffer_index(&path) {
            return Some(self.buffers[index].rope().clone());
        }
        Some(ropey::Rope::from_str(&fs::read_to_string(path).ok()?))
    }

    fn jump_to(
        &mut self,
        main: &Path,
        file: &Path,
        range: Range<usize>,
        clicked: &str,
        ctx: &Context,
    ) -> bool {
        let Ok(file) = self.jump_path(main, file) else {
            self.sync_warning("Source outside project or unavailable");
            return false;
        };
        if !self.open_project_file(file) {
            return false;
        }
        if main.is_file() {
            self.project.main_tex = Some(main.to_owned());
            self.viewer.selected = None;
        }
        let (source, map) = normalize_source_lf(&self.buffers[0].rope().to_string());
        let range = if self.config.sync_engine == SyncEngineMode::V2 {
            source_span(&source, range, clicked)
        } else {
            range
        };
        if let (Some(a), Some(b)) = (
            map.to_editor_char_offset(range.start),
            map.to_editor_char_offset(range.end),
        ) {
            self.apply_sync_span(a..b, ctx);
            true
        } else {
            self.sync_warning("Source changed · click again");
            false
        }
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
fn caret_expands_only_at_matching_projected_word() {
    let prefix = "ç ã é 🙂\n";
    let start = prefix.chars().count();
    let word = r"discretiza\c{c}\~ao";
    let text = format!("{prefix}  {word},");
    for pos in [start, start + 2, start + 7, start + 12] {
        assert_eq!(
            source_span(&text, pos..pos, "discretização"),
            start + 2..start + 2 + word.chars().count()
        );
    }
    for suffix in [
        r"\section{eco}",
        r"\clearpage eco",
        "{eco}",
        "}, eco",
        ",eco",
        "outro eco",
        "% eco",
        "$eco$",
    ] {
        assert_eq!(
            source_span(&format!("{prefix}{suffix}"), start..start, "eco"),
            start..start,
            "{suffix}"
        );
    }
    assert_eq!(source_span(r"\section{eco}", 1..1, "section"), 1..1);
    assert_eq!(source_span("eco", 0..0, ""), 0..0);
    assert_eq!(source_span("eco", 1..1, "outro"), 1..1);
}

#[test]
fn ambiguous_stale_click_jumps_first_and_keeps_only_alternatives() {
    let ctx = Context::default();
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("main.tex");
    fs::write(&file, "ç ã é 🙂\r\num dois").unwrap();
    let mut app = Texterm::new(
        &eframe::CreationContext::_new_kittest(ctx.clone()),
        Config {
            pdf_viewer_enabled: true,
            git_enabled: false,
            ai_enabled: false,
            ..Default::default()
        },
        Strings::default(),
        None,
        false,
    );
    let candidate = |start, end| Candidate {
        file: file.clone(),
        line: 1,
        char_start: start,
        char_end: end,
        confidence: 0.6,
    };
    let mut hit = SyncResult {
        file: file.clone(),
        line: 0,
        char_start: 0,
        char_end: 0,
        precision: PrecisionLevel::Ambiguous,
        confidence: 0.,
        layer: crate::sync::SyncLayer::DiffRemapped,
        is_stale: true,
        has_errors: false,
        candidates: vec![candidate(8, 10), candidate(11, 15)],
    };
    app.follow_hit(file.clone(), hit.clone(), "um", &ctx);
    assert_eq!(app.sync_highlight.as_ref().unwrap().0, 9..11);
    assert_eq!(app.active().selected(), 9..11);
    let (message, choices) = app.pdf.as_ref().unwrap().review.as_ref().unwrap();
    assert_eq!(message, "stale PDF");
    assert_eq!(choices, &[candidate(11, 15)]);
    app.choose_jump(choices[0].clone(), &ctx);
    assert_eq!(app.active().selected(), 12..16);
    let child = dir.path().join("child.tex");
    fs::write(&child, "ç ã é 🙂\r\ntrês").unwrap();
    let other = Candidate {
        file: child.clone(),
        ..candidate(8, 12)
    };
    hit.candidates[1] = other.clone();
    app.follow_hit(file.clone(), hit.clone(), "um", &ctx);
    app.choose_jump(other.clone(), &ctx);
    assert_eq!(app.active().rope().slice(app.active().selected()), "três");
    app.follow_hit(file.clone(), hit.clone(), "um", &ctx);
    fs::write(&child, "changed").unwrap();
    app.choose_jump(other, &ctx);
    assert_eq!(app.active().selected(), 9..11);
    hit.is_stale = false;
    hit.candidates.clear();
    app.follow_hit(file.clone(), hit.clone(), "um", &ctx);
    assert_eq!(app.active().selected(), 9..11);
    hit.char_start = 8;
    hit.char_end = 10;
    for precision in [PrecisionLevel::WordApprox, PrecisionLevel::ExactSourceSpan] {
        hit.precision = precision;
        for stale in [false, true] {
            hit.is_stale = stale;
            app.follow_hit(file.clone(), hit.clone(), "different", &ctx);
            assert_eq!(app.active().selected(), 9..11);
        }
    }
    for precision in [PrecisionLevel::Line, PrecisionLevel::Region] {
        hit.precision = precision;
        app.follow_hit(file.clone(), hit.clone(), "different", &ctx);
        assert_eq!(app.active().selected(), 9..9);
        hit.char_end = hit.char_start;
        app.config.sync_engine = SyncEngineMode::Legacy;
        app.follow_hit(file.clone(), hit.clone(), "um", &ctx);
        assert_eq!(app.active().selected(), 9..9);
        app.config.sync_engine = SyncEngineMode::V2;
        app.follow_hit(file.clone(), hit.clone(), "um", &ctx);
        assert_eq!(app.active().selected(), 9..11);
    }
}

#[test]
fn closed_child_and_review_click_keep_selection_focus_and_undo() {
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
    let start = normalize_source_lf(prefix).0.chars().count();
    let alias = child.canonicalize().unwrap();
    #[cfg(windows)]
    let alias = PathBuf::from(alias.to_str().unwrap().to_lowercase().replace('\\', "/"));
    let candidate = |file, at| Candidate {
        file,
        line: 2,
        char_start: at,
        char_end: at + 3,
        confidence: 0.5,
    };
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
                git_enabled: false,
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
        let _ = run(&mut app, vec![]);
        ctx.memory_mut(|m| m.request_focus(PdfView::id()));
        let hit = SyncResult {
            file: main.clone(),
            line: 0,
            char_start: 0,
            char_end: 0,
            precision: PrecisionLevel::Ambiguous,
            confidence: 0.,
            layer: crate::sync::SyncLayer::DiffRemapped,
            is_stale: true,
            has_errors: false,
            candidates: vec![
                candidate("../ç ã é 🙂.tex".into(), start),
                candidate(alias.clone(), start + 4),
            ],
        };
        app.follow_hit(main.clone(), hit, "eco", &ctx);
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
        let first = prefix.chars().count();
        check(&app, first);
        let _ = run(&mut app, vec![]);
        check(&app, first);

        // Return to the parent, then use the status strip button to switch
        // back to the existing folded child on a PDF click frame.
        app.buffers[0].collapsed.insert(1);
        assert!(app.open_project_file(main.clone()));
        assert!(app.active().selected().is_empty());
        let out = run(&mut app, vec![]);
        let canvas = ctx.read_response(PdfView::id()).unwrap().rect;
        let labels: Vec<_> = out
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Text(t)
                    if t.pos.y >= canvas.bottom() - 1. && t.pos.x >= canvas.left() =>
                {
                    Some((t.pos.x, t.galley.text()))
                }
                _ => None,
            })
            .collect();
        assert!(!labels.iter().any(|(_, text)| text.contains("main.pdf")));
        assert!(
            labels
                .iter()
                .any(|(x, text)| text.ends_with('%') && labels.iter().any(|(other, _)| other > x)),
            "{labels:?}"
        );
        let pos = out
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t)
                    if t.galley.text() == "2" && t.pos.y >= canvas.bottom() - 1. =>
                {
                    Some(t.pos + t.galley.size() * 0.5)
                }
                _ => None,
            })
            .expect("second match button");
        let button = |pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        let _ = run(&mut app, vec![Event::PointerMoved(pos)]);
        let _ = run(&mut app, vec![button(true)]);
        let _ = run(&mut app, vec![button(false)]);
        assert!(app.pdf.as_ref().unwrap().review.is_none());
        check(&app, first + 4);
        assert!(app.active().collapsed.is_empty());
        for _ in 0..2 {
            let _ = run(&mut app, vec![]);
            check(&app, first + 4);
        }
        let _ = run(&mut app, vec![Event::Text("ação".into())]);
        if focus {
            assert_eq!(
                app.active().rope().to_string(),
                format!("{prefix}eco ação,\r\n")
            );
            let _ = run(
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
