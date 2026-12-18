use super::*;
use crate::compiler::synctex::{self, Destination};
use crate::sync::{
    Candidate, PrecisionLevel, SourceChar, SyncEngineMode, SyncIndex, SyncResult, aligner::Aligner,
    normalize_source_lf,
};

#[derive(Default)]
pub(super) struct Jumps {
    pub failed: Option<PathBuf>,
    review: Option<(PathBuf, ropey::Rope)>,
}

// Clean dev exact spans scored >= 0.717. A fuzzy anchor tops out at 0.70.
const HIGH_CONFIDENCE: f32 = 0.71;

fn exact(hit: &SyncResult) -> bool {
    hit.precision == PrecisionLevel::ExactSourceSpan
        && hit.confidence >= HIGH_CONFIDENCE
        && !hit.is_stale
        && !hit.has_errors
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
        if self.config.sync_engine == SyncEngineMode::Legacy {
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
            return;
        }
        let found = (|| {
            let b = self
                .buffers
                .iter()
                .find(|b| b.path.as_ref() == Some(&path))?;
            let pos = normalize_source_lf(&b.rope.to_string())
                .1
                .from_editor_char_offset(index)?;
            let engine = Aligner::load(&main, &self.buffers).ok()?;
            let hit = engine.forward(&path, SourceChar(pos))?;
            let page = engine.page(hit.page)?;
            let point = page.center(hit.quads.first()?);
            let quads = hit
                .quads
                .iter()
                .map(|q| page.normalized_rect(q))
                .collect::<Vec<_>>();
            Some((
                Destination {
                    page: hit.page,
                    point,
                    word: String::new(),
                    neighbors: Default::default(),
                },
                quads,
                hit,
            ))
        })();
        let Some((target, quads, hit)) = found else {
            self.sync_warning("No PDF match");
            return;
        };
        let pdf = self.pdf.as_mut().unwrap();
        pdf.navigate(Some(main), target);
        pdf.subtle = broken || hit.is_stale || hit.confidence < HIGH_CONFIDENCE;
        pdf.review =
            indicator(hit.is_stale, broken || hit.has_errors, false).map(|m| (m.into(), vec![]));
        pdf.quads = quads;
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
                self.apply_sync_span(span, true, ctx);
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
                let Ok(engine) = Aligner::load_page(&main, &self.buffers, target.page) else {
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
        self.follow_hit(main, hit, ctx);
    }

    fn follow_hit(&mut self, main: PathBuf, mut hit: SyncResult, ctx: &Context) {
        let select = exact(&hit);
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
        }
        self.jump_to(
            main.clone(),
            hit.file,
            hit.char_start..hit.char_end,
            select,
            ctx,
        );
        let alternatives = !hit.candidates.is_empty();
        self.jumps.review = alternatives.then(|| (main, self.buffers[0].rope.clone()));
        self.pdf.as_mut().unwrap().review = indicator(hit.is_stale, hit.has_errors, alternatives)
            .map(|message| (message.into(), hit.candidates));
    }

    pub(super) fn choose_jump(&mut self, c: Candidate, ctx: &Context) {
        if !self.sync_enabled() {
            return;
        }
        let Some((main, original)) = self.jumps.review.take() else {
            return;
        };
        let unchanged = self
            .buffers
            .iter()
            .find(|b| b.path.as_ref() == Some(&c.file))
            .map_or_else(
                || fs::read_to_string(&c.file).is_ok_and(|s| original == s),
                |b| original == b.rope,
            );
        if unchanged {
            self.jump_to(main, c.file, c.char_start..c.char_end, false, ctx);
        } else {
            self.sync_warning("Source changed · click again");
        }
    }

    fn jump_to(
        &mut self,
        main: PathBuf,
        file: PathBuf,
        range: std::ops::Range<usize>,
        exact: bool,
        ctx: &Context,
    ) {
        if !self.open_project_file(file) {
            return;
        }
        if main.is_file() {
            self.project.main_tex = Some(main);
            self.viewer.selected = None;
        }
        let map = normalize_source_lf(&self.buffers[0].rope.to_string()).1;
        if let (Some(a), Some(b)) = (
            map.to_editor_char_offset(range.start),
            map.to_editor_char_offset(range.end),
        ) {
            self.apply_sync_span(a..b, exact, ctx);
        }
    }

    fn apply_sync_span(&mut self, span: std::ops::Range<usize>, exact: bool, ctx: &Context) {
        self.focus_editor = self.config.synctex_focus_editor;
        synctex::apply_jump(
            &mut self.buffers[0],
            span.clone(),
            exact && self.focus_editor,
        );
        self.sync_highlight = Some((
            if exact { span } else { span.start..span.start },
            ctx.input(|i| i.time),
        ));
        if self.focus_editor {
            ctx.memory_mut(|m| m.request_focus(self.editor_id()));
        }
        self.reveal_cursor = true;
        ctx.request_repaint();
    }
}

#[test]
fn confidence_requires_clean_verified_span() {
    let mut hit = SyncResult {
        file: "main.tex".into(),
        line: 1,
        char_start: 8,
        char_end: 11,
        precision: PrecisionLevel::ExactSourceSpan,
        confidence: 0.8,
        layer: crate::sync::SyncLayer::ProjectedMatch,
        is_stale: false,
        has_errors: false,
        candidates: vec![],
    };
    assert!(exact(&hit));
    hit.has_errors = true;
    assert!(!exact(&hit));
    assert!(indicator(false, true, false).is_some());
    hit.has_errors = false;
    hit.is_stale = true;
    assert!(!exact(&hit));
    assert_eq!(indicator(true, false, false), Some("stale PDF"));
    hit.is_stale = false;
    hit.confidence = 0.65;
    assert!(!exact(&hit));
    hit.precision = PrecisionLevel::WordApprox;
    hit.confidence = 0.;
    assert!(!exact(&hit));
    assert_eq!(indicator(false, false, false), None);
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
    app.follow_hit(file.clone(), hit.clone(), &ctx);
    assert_eq!(app.sync_highlight.as_ref().unwrap().0, 9..9);
    let (message, choices) = app.pdf.as_ref().unwrap().review.as_ref().unwrap();
    assert_eq!(message, "stale PDF");
    assert_eq!(choices, &[candidate(11, 15)]);
    app.choose_jump(choices[0].clone(), &ctx);
    assert_eq!(app.sync_highlight.as_ref().unwrap().0, 12..12);
    hit.is_stale = false;
    hit.candidates.clear();
    app.follow_hit(file.clone(), hit.clone(), &ctx);
    assert_eq!(app.sync_highlight.as_ref().unwrap().0, 12..12);
    for precision in [PrecisionLevel::WordApprox, PrecisionLevel::Line] {
        hit.precision = precision;
        app.follow_hit(file.clone(), hit.clone(), &ctx);
        assert!(app.pdf.as_ref().unwrap().review.is_none());
    }
}
