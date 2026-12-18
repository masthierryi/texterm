//! Test-only access to the binary's private PDF word picker and resolver.
#[path = "corpus.rs"]
mod corpus;

use super::*;
use crate::{
    compiler::synctex::Index,
    editor::buffer::{BufferKind, DocumentBuffer},
    sync::{PrecisionLevel, SyncEngineMode, SyncIndex, aligner::Aligner},
};
use corpus::*;
use std::{fs, process::Command, time::Instant};
use unicode_normalization::UnicodeNormalization;

struct Build {
    dir: tempfile::TempDir,
    main: PathBuf,
    index: Index,
    aligner: Aligner,
    edited: bool,
    view: PdfView,
    texture: egui::TextureHandle,
    errors: bool,
}

impl Build {
    fn compile(split: &str, fixture: &Fixture, engine: &str) -> Result<Self, String> {
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        let main = dir.path().join(&fixture.main);
        for name in fixture.inputs() {
            let dest = dir.path().join(name);
            fs::create_dir_all(dest.parent().unwrap()).map_err(|e| e.to_string())?;
            fs::copy(root(split).join(name), dest).map_err(|e| e.to_string())?;
        }
        let out = Command::new(engine)
            .args(["-no-shell-escape", "-interaction=nonstopmode", "-synctex=1"])
            .arg(main.file_name().unwrap())
            .current_dir(main.parent().unwrap())
            .output()
            .map_err(|e| e.to_string())?;
        let errors = !out.status.success();
        let log = String::from_utf8_lossy(&out.stdout);
        if errors != fixture.errors
            || (errors && !log.contains("Undefined control sequence"))
            || !main.with_extension("pdf").is_file()
            || !main.with_extension("synctex.gz").is_file()
        {
            return Err(format!(
                "{engine} {}: {} {}",
                out.status,
                log.lines()
                    .filter(|l| l.starts_with('!'))
                    .take(3)
                    .collect::<Vec<_>>()
                    .join(" "),
                String::from_utf8_lossy(&out.stderr)
            ));
        }
        let index = Index::load(&main, None, None).map_err(|e| e.to_string())?;
        let aligner = Aligner::load(&main, &[]).map_err(|e| e.to_string())?;
        let doc = load(&main.with_extension("pdf"))?;
        let mut view = PdfView::default();
        let mut top = 0.;
        for (i, page) in doc
            .pages()
            .page_sizes()
            .map_err(|e| e.to_string())?
            .iter()
            .enumerate()
        {
            let size = vec2(page.width().value, page.height().value);
            view.sizes.push(size);
            view.offsets.push(top);
            view.page_extent = view.page_extent.max(size);
            top += size.y;
            view.text
                .insert(i, extract(&doc, i).map_err(|e| e.to_string())?);
        }
        // Only the page rectangle is needed for hit testing, not a full raster.
        let texture = Context::default().load_texture(
            "bench",
            egui::ColorImage::filled([1, 1], Color32::WHITE),
            Default::default(),
        );
        Ok(Self {
            dir,
            main,
            index,
            aligner,
            edited: false,
            view,
            texture,
            errors,
        })
    }

    fn click(&mut self, probe: &Probe) -> Result<(Destination, Pos2), String> {
        let view = &mut self.view;
        let label = probe.click.as_ref().unwrap_or(&probe.source);
        // Expand ligatures only for finding the click. Pass the original viewer
        // word, neighbors and page coordinates to the engine unchanged.
        let (page, bounds) = (0..view.sizes.len())
            .flat_map(|i| words(&view.text[&i]).map(move |(rect, word, _)| (i, rect, word)))
            .filter(|(_, _, word)| word.nfkc().eq(label.nfkc()))
            .nth(probe.nth.unwrap_or(1) - 1)
            .map(|(page, rect, _)| (page, rect))
            .ok_or_else(|| {
                let sample: Vec<_> = (0..view.sizes.len())
                    .flat_map(|i| words(&view.text[&i]).map(|w| w.1))
                    .take(55)
                    .collect();
                format!("PDF label {label:?} missing: {sample:?}")
            })?;
        view.position = Position {
            page,
            ..Default::default()
        };
        let area = Rect::from_min_size(Pos2::ZERO, vec2(900., 1000.));
        view.displayed = view
            .layout(area, probe.continuous, Vec2::ZERO, 0., area.center())
            .into_iter()
            .map(|(i, r)| (r, self.texture.clone(), i))
            .collect();
        let rect = view
            .displayed
            .iter()
            .find(|(_, _, i)| *i == page)
            .ok_or("page outside viewport")?
            .0;
        let pos = rect.min + bounds.center().to_vec2() * rect.size();
        let (target, _, _) = view.clicked_word(pos).ok_or("viewer missed click")?;
        Ok((
            target,
            (bounds.center().to_vec2() * view.sizes[page]).to_pos2(),
        ))
    }

    fn run(&mut self, mode: SyncEngineMode, probe: &Probe) -> Result<Run, String> {
        let (mut target, click) = self.click(probe)?;
        let raw = fs::read_to_string(&self.main).map_err(|e| e.to_string())?;
        let mut buffer = DocumentBuffer::new(Some(self.main.clone()), BufferKind::Tex, &raw);
        if probe.category == "stale_remapped" {
            buffer.replace(0..buffer.len(), &probe.edited(&raw));
        }
        let start = Instant::now();
        let index = match mode {
            SyncEngineMode::Legacy => SyncIndex::Legacy(Some(&self.index)),
            SyncEngineMode::V2 => {
                // Legacy's Destination stores the word's bottom edge. V2 hit
                // tests the actual pointer, including either half of a wrap.
                target.point = click;
                if buffer.dirty || self.edited {
                    self.aligner.update(&buffer);
                }
                self.edited = buffer.dirty;
                SyncIndex::V2(&self.aligner)
            }
        };
        let result = mode.resolve(
            index,
            &target,
            std::slice::from_ref(&buffer),
            Some(&self.main),
            self.errors,
        );
        let ms = start.elapsed().as_secs_f64() * 1000.;
        let hit = self.hit(result.map_err(|e| e.to_string())?);
        Ok(Run::Resolved { ms, hit })
    }

    fn hit(&self, result: Option<crate::sync::SyncResult>) -> Option<Hit> {
        result
            .filter(|r| {
                !matches!(
                    r.precision,
                    PrecisionLevel::Ambiguous | PrecisionLevel::Region
                )
            })
            .map(|r| Hit {
                file: r
                    .file
                    .strip_prefix(self.dir.path())
                    .unwrap_or(&r.file)
                    .to_owned(),
                line: r.line,
                start: r.char_start,
                end: r.char_end,
                word: matches!(
                    r.precision,
                    PrecisionLevel::ExactSourceSpan | PrecisionLevel::WordApprox
                ),
                stale: r.is_stale,
                errors: r.has_errors,
            })
    }
}

#[test]
#[ignore = "Requires pdflatex and PDFium. Run via --test sync_bench -- --ignored --nocapture"]
fn compare() {
    let tools = Command::new("pdflatex")
        .arg("--version")
        .output()
        .map_err(|e| format!("pdflatex: {e}"))
        .and_then(|o| {
            o.status
                .success()
                .then_some(())
                .ok_or_else(|| format!("pdflatex: {}", o.status))
        })
        .and_then(|_| pdfium().map(|_| ()));
    for split in SPLITS {
        if split != "dev" && std::env::var_os("TEXTERM_SYNC_DEV_ONLY").is_some() {
            continue;
        }
        for fixture in fixtures(split) {
            let mut build = tools
                .as_ref()
                .ok()
                .map(|_| Build::compile(split, &fixture, "pdflatex"));
            for probe in &fixture.probes {
                for mode in [SyncEngineMode::Legacy, SyncEngineMode::V2] {
                    let run = match &mut build {
                        None => Run::Skipped(tools.as_ref().unwrap_err().clone()),
                        Some(Err(e)) => Run::Failed(format!("{}: {e}", fixture.main)),
                        Some(Ok(b)) => b.run(mode, probe).unwrap_or_else(Run::Failed),
                    };
                    println!(
                        "SYNC_RESULT {}",
                        serde_json::to_string(&(split, &probe.id, format!("{mode:?}"), run))
                            .unwrap()
                    );
                }
            }
        }
    }
    if std::env::var_os("TEXTERM_SYNC_DEV_ONLY").is_none()
        && let Some(path) = std::env::var_os("TEXTERM_SYNC_LABELS")
    {
        score_labels(&fs::read_to_string(path).unwrap());
    }
}

// Use the original PDF box centres. Never choose the engine command or
// fixture path from an external labels file.
fn score_labels(json: &str) {
    #[derive(serde::Deserialize)]
    struct Label {
        split: String,
        engine: String,
        main: String,
        page: usize,
        box_pt: [f32; 4],
        orig_file: String,
        orig_char_start: usize,
        orig_char_end: usize,
    }
    let labels: Vec<Label> = json
        .lines()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect();
    for engine in ["pdflatex", "xelatex", "lualatex"] {
        for main in ["real/cariopt_poster.tex", "real/many.tex"] {
            let mut subset = labels
                .iter()
                .filter(|l| l.split == "held_out" && l.engine == engine && l.main == main)
                .peekable();
            if subset.peek().is_none() {
                continue;
            }
            let fixture = Fixture {
                main: main.into(),
                errors: false,
                probes: vec![],
            };
            let build = Build::compile("held_out", &fixture, engine).unwrap();
            let source =
                crate::sync::normalize_source_lf(&fs::read_to_string(&build.main).unwrap()).0;
            let rope = ropey::Rope::from_str(&source);
            for label in subset {
                assert_eq!(label.orig_file.replace('\\', "/"), main);
                let [x, y, right, bottom] = label.box_pt;
                let point = pos2((x + right) * 0.5, (y + bottom) * 0.5);
                let hit = build.hit(build.aligner.inverse(label.page - 1, point, false));
                let start = label.orig_char_start;
                let end = label.orig_char_end;
                assert!(start < end && end <= rope.len_chars());
                let row = (engine, main, rope.char_to_line(start), start, end, hit);
                println!("SYNC_ORACLE {}", serde_json::to_string(&row).unwrap());
            }
        }
    }
}
