use super::*;
use crate::compiler::synctex::{self, Destination};
use crate::sync::{
    Candidate, PrecisionLevel, SourceChar, SyncEngineMode, SyncIndex, SyncResult,
    aligner::{Aligner, MIN_CONFIDENCE},
    normalize_source_lf, pdf_words,
    report::{Click, Fixture},
};

#[derive(Default)]
pub(super) struct Jumps {
    pub failed: Option<PathBuf>,
    last: Option<(PathBuf, Fixture)>,
    note: Option<String>,
    review: Option<(PathBuf, ropey::Rope)>,
}

// Clean dev exact spans scored >= 0.717. A fuzzy anchor tops out at 0.70.
const HIGH_CONFIDENCE: f32 = 0.71;

fn exact(hit: &SyncResult) -> bool {
    hit.precision == PrecisionLevel::ExactSourceSpan
        && hit.confidence >= HIGH_CONFIDENCE
        && review(hit).is_none()
}

fn review(hit: &SyncResult) -> Option<&'static str> {
    if hit.is_stale && hit.has_errors {
        Some("Stale PDF · build errors")
    } else if hit.is_stale {
        Some("Stale PDF")
    } else if hit.has_errors {
        Some("Build errors")
    } else if hit.precision == PrecisionLevel::Ambiguous {
        Some("Ambiguous match")
    } else if hit.confidence < MIN_CONFIDENCE {
        Some("Unverified match")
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
        self.jumps.last = None;
        let broken = self.jumps.failed.as_ref() == Some(&main);
        if self.config.sync_engine == SyncEngineMode::Legacy {
            self.sync_index(None);
            let Some((target, stale)) = self.sync_index.as_ref().and_then(|(root, map)| {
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
                    broken || map.has_errors || map.stale_for(&path) || b.dirty,
                ))
            }) else {
                self.sync_warning("No PDF match");
                return;
            };
            // Capture the nearest rendered Legacy word for a local forward report.
            let context = crate::pdf_viewer::load(&main.with_extension("pdf"))
                .ok()
                .and_then(|doc| pdf_words::extract_page(&doc, target.page).ok())
                .and_then(|page| {
                    let point = page
                        .words
                        .iter()
                        .filter(|w| w.raw.eq_ignore_ascii_case(&target.word))
                        .flat_map(|w| &w.quads)
                        .map(|q| page.center(q))
                        .min_by(|a, b| {
                            let distance = |p: Pos2| {
                                (p.x - target.point.x).abs() + 5. * (p.y - target.point.y).abs()
                            };
                            distance(*a).total_cmp(&distance(*b))
                        })?;
                    Some(Click::from(&page.at_point(point)?))
                });
            if let Some(click) = context
                && let Some((_, map)) = &self.sync_index
                && let Ok(Some(mut result)) = SyncEngineMode::Legacy.resolve(
                    Some(map),
                    &target,
                    &self.buffers,
                    Some(&main),
                    broken,
                )
            {
                result.is_stale |= stale;
                self.record_jump(&main, &result, Some(click));
                if stale && self.offer_choices(&main, &result) {
                    return;
                }
            }
            let pdf = self.pdf.as_mut().unwrap();
            pdf.navigate(Some(main), target);
            pdf.subtle = true;
            pdf.review = Some((
                if stale {
                    "Stale PDF · approximate location"
                } else {
                    "Approximate location"
                }
                .into(),
                vec![],
            ));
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
            let mut result = engine.inverse(hit.page, point, broken)?;
            if result.file != path || !(result.char_start..result.char_end).contains(&pos) {
                result.precision = PrecisionLevel::Ambiguous;
            }
            let click = Click::from(&page.at_point(point)?);
            Some((
                Destination {
                    page: hit.page,
                    point,
                    word: String::new(),
                    neighbors: Default::default(),
                },
                quads,
                result,
                click,
                hit,
            ))
        })();
        let Some((target, quads, mut result, click, hit)) = found else {
            self.sync_warning("No verified PDF match");
            return;
        };
        result.is_stale |= hit.is_stale;
        result.confidence = result.confidence.min(hit.confidence);
        self.record_jump(&main, &result, Some(click));
        if self.offer_choices(&main, &result) {
            return;
        }
        let pdf = self.pdf.as_mut().unwrap();
        pdf.navigate(Some(main), target);
        pdf.subtle = !exact(&result);
        pdf.quads = quads;
    }

    pub(super) fn sync_inverse(&mut self, mut target: Destination, ctx: &Context) {
        if !self.sync_enabled() {
            return;
        }
        self.jumps.last = None;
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
        let (hit, click) = match mode {
            SyncEngineMode::Legacy => {
                self.sync_index(selected.as_deref());
                let map = self
                    .sync_index
                    .as_ref()
                    .filter(|(p, _)| p == &main)
                    .map(|(_, i)| i);
                let result = mode.resolve(map, &target, &self.buffers, Some(&main), broken);
                let click = crate::pdf_viewer::load(&main.with_extension("pdf"))
                    .ok()
                    .and_then(|doc| pdf_words::extract_page(&doc, target.page).ok())
                    .and_then(|page| page.at_point(point).map(|c| Click::from(&c)));
                (result, click)
            }
            SyncEngineMode::V2 => {
                let Ok(engine) = Aligner::load_page(&main, &self.buffers, target.page) else {
                    self.sync_warning("PDF or source unavailable");
                    return;
                };
                target.point = point;
                let click = engine
                    .page(target.page)
                    .and_then(|p| p.at_point(point))
                    .map(|c| Click::from(&c));
                (
                    mode.resolve(
                        SyncIndex::V2(&engine),
                        &target,
                        &self.buffers,
                        Some(&main),
                        broken,
                    ),
                    click,
                )
            }
        };
        let Ok(Some(mut hit)) = hit else {
            self.sync_warning("No source match");
            return;
        };
        hit.is_stale |= broken;
        self.record_jump(&main, &hit, click);
        if self.offer_choices(&main, &hit) {
            return;
        }
        self.pdf.as_mut().unwrap().review = None;
        let select = exact(&hit);
        self.jump_to(main, hit.file, hit.char_start..hit.char_end, select, ctx);
    }

    fn record_jump(&mut self, main: &Path, hit: &SyncResult, click: Option<Click>) {
        self.jumps.review = None;
        let Some(raw) = self
            .buffers
            .iter()
            .find(|b| b.path.as_ref() == Some(&hit.file))
            .map(|b| b.rope.clone())
            .or_else(|| {
                fs::read_to_string(&hit.file)
                    .ok()
                    .map(|s| ropey::Rope::from_str(&s))
            })
        else {
            return;
        };
        if let Some(click) = click
            && let Some(root) = self
                .project
                .project_root
                .as_deref()
                .or_else(|| main.parent())
        {
            self.jumps.last = Some((
                root.into(),
                Fixture::capture(
                    root,
                    self.config.sync_engine,
                    click,
                    &raw.to_string(),
                    hit.clone(),
                ),
            ));
        }
        self.jumps.review = Some((main.into(), raw));
    }

    fn offer_choices(&mut self, main: &Path, hit: &SyncResult) -> bool {
        let Some(message) = review(hit) else {
            return false;
        };
        let mut choices = hit.candidates.clone();
        if choices.is_empty() {
            choices.push(Candidate {
                file: hit.file.clone(),
                line: hit.line,
                char_start: hit.char_start,
                char_end: hit.char_end,
                confidence: hit.confidence,
            });
        }
        let pdf = self.pdf.as_mut().unwrap();
        if self.viewer.selected.is_none() {
            pdf.set_source(Some(main.into()));
        }
        pdf.review = Some((message.into(), choices));
        true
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

    pub(super) fn report_jump(&mut self) {
        if !self.sync_enabled() {
            return;
        }
        if self.jumps.last.is_some() {
            self.jumps.note = Some(String::new());
        } else {
            self.notices = Some("No jump with PDF word context to report yet.".into());
        }
    }

    pub(super) fn jump_dialog(&mut self, ctx: &Context) {
        let Some(note) = &mut self.jumps.note else {
            return;
        };
        let mut open = true;
        let mut save = false;
        egui::Window::new("Report bad jump")
            .open(&mut open)
            .collapsible(false)
            .show(ctx, |ui| {
                ui.label("Includes nearby manuscript text. Saved locally only.");
                ui.add(egui::TextEdit::multiline(note).hint_text("Optional note"));
                save = ui.button("Save local JSON").clicked();
            });
        if save && let Some((root, report)) = &mut self.jumps.last {
            report.note = (!note.trim().is_empty()).then(|| note.clone());
            self.notices = Some(match report.save(root) {
                Ok(path) => format!(
                    "Saved {}\nInspect and redact private manuscript text before attaching this JSON to a public bug report.",
                    path.display()
                ),
                Err(e) => format!("Could not save jump report: {e}"),
            });
        }
        if save || !open {
            self.jumps.note = None;
        }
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
    assert!(review(&hit).is_some() && !exact(&hit));
    hit.has_errors = false;
    hit.is_stale = true;
    assert!(review(&hit).is_some() && !exact(&hit));
    hit.is_stale = false;
    hit.confidence = 0.65;
    assert!(review(&hit).is_none() && !exact(&hit));
    hit.precision = PrecisionLevel::Ambiguous;
    assert!(review(&hit).is_some());
    hit.precision = PrecisionLevel::WordApprox;
    hit.confidence = 0.;
    assert!(review(&hit).is_some());
}
