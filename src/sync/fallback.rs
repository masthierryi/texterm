//! Recovery stays inside a single PDF generation. Only the unmanaged path
//! accepts a partial stream. The strict parser still checks publication input.
use super::*;
use flate2::read::GzDecoder;
use std::{fs::File, io::Read};

fn unmanaged(path: &Path) -> io::Result<Index> {
    let strict = Index::read(path);
    if strict.as_ref().is_ok_and(|i| i.complete) {
        return strict;
    }
    const LIMIT: u64 = 8 * 1024 * 1024;
    let file = File::open(path)?.take(LIMIT);
    let reader: Box<dyn Read> = if path.extension().is_some_and(|e| e == "gz") {
        Box::new(GzDecoder::new(file))
    } else {
        Box::new(file)
    };
    let mut bytes = Vec::new();
    // read_to_end preserves the decoded prefix on a missing gzip trailer.
    if let Err(e) = reader.take(LIMIT).read_to_end(&mut bytes)
        && e.kind() != io::ErrorKind::UnexpectedEof
    {
        return Err(e);
    }
    let end = bytes.iter().rposition(|&b| b == b'\n').map_or(0, |n| n + 1);
    let mut index = Index::parse(&bytes[..end])?;
    index.complete = false;
    Ok(index)
}

pub(super) fn load(
    main: &Path,
    buffers: &[DocumentBuffer],
    only_page: Option<usize>,
    project_root: Option<&Path>,
    revision: Option<&build_state::Revision>,
) -> io::Result<Aligner> {
    let base = main.parent().unwrap_or(Path::new("."));
    let root = project_root.unwrap_or(base);
    let mut pdf = main.with_extension("pdf");
    let pinned = if let Some(revision) = revision {
        Some((revision.dir.clone(), revision.sources()?, false))
    } else {
        build_state::viewer(main)
            .as_deref()
            .and_then(Path::parent)
            .and_then(build_state::committed)
    };
    let mut stamp = None;
    let (index, captured) = if let Some((dir, sources, errors)) = pinned {
        pdf = dir.join("document.pdf");
        let mut index = Index::read(&dir.join("synctex.gz"))?;
        let body = dir
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .join("texterm-body.tex");
        for path in index.inputs.values_mut() {
            if *path == body {
                *path = main.to_owned();
            }
        }
        (index, Some((sources, errors)))
    } else {
        let index = match Pair::locate(&pdf, None) {
            Ok(pair) => {
                stamp = Some(pair.synctex.metadata()?.modified()?);
                unmanaged(&pair.synctex)?
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => Index::default(),
            Err(e) => return Err(e),
        };
        (index, None)
    };
    let doc = crate::pdf_viewer::load(&pdf).map_err(io::Error::other)?;
    let pages = (0..doc.pages().len() as usize)
        .map(|i| {
            if only_page.is_some_and(|p| p != i) {
                return Ok(None);
            }
            pdf_words::extract_page(&doc, i)
                .map(Some)
                .map_err(|e| io::Error::other(e.to_string()))
        })
        .collect::<io::Result<Vec<_>>>()?;
    if index.pages.is_empty() {
        // No closed sheet. Discard every tag and snapshot from this stream.
        let mut sources = BTreeMap::new();
        let live = buffers.iter().find(|b| b.path.as_deref() == Some(main));
        let raw = match live {
            Some(b) => b.rope().to_string(),
            None => std::fs::read_to_string(main)?,
        };
        sources.insert(
            0,
            Source::new(
                main.into(),
                &raw,
                live.is_some_and(|b| b.dirty)
                    || main.metadata()?.modified()? > pdf.metadata()?.modified()?,
            ),
        );
        return Ok(Aligner {
            sources,
            pages,
            index: Index::default(),
            has_errors: captured.is_some_and(|(_, e)| e),
        });
    }
    let mut engine = Aligner::prepare(index, pages, root, base, buffers, captured)?;
    if let Some(built) = stamp {
        for source in engine.sources.values_mut() {
            source.stale |= source.path.metadata()?.modified()? > built;
        }
    }
    Ok(engine)
}

pub(super) fn degrade(hit: &mut SyncResult, broken: bool, partial: bool) {
    hit.is_stale |= broken;
    if partial {
        hit.layer = SyncLayer::Fallback;
        hit.confidence *= 0.5;
        for c in &mut hit.candidates {
            c.confidence *= 0.5;
        }
        hit.precision = PrecisionLevel::Ambiguous;
    }
}

pub(super) fn projected<'a>(
    sources: impl Iterator<Item = &'a Source>,
    ctx: &ClickedPdfContext<'_>,
    pages: usize,
    errors: bool,
    deadline: Instant,
) -> Option<SyncResult> {
    let slice = Slice::new(ctx);
    let mut candidates = Vec::new();
    let mut stale = errors;
    for src in sources.take(8) {
        let lines = src.starts.len() - 1;
        let page = ctx.page.min(pages.saturating_sub(1));
        let center = (page * 2 + 1) * lines / (2 * pages.max(1));
        let radius = (lines / pages.max(1)).clamp(64, 512);
        let mut range = src.band(center.saturating_sub(radius)..lines.min(center + radius + 1));
        if range.len() > 4096 {
            let mid = range.start + range.len() / 2;
            range = mid - 2048..mid + 2048;
        }
        stale |= src.stale;
        for r in rank(&slice, src, range, 0.5, deadline)? {
            let t = &src.tokens[r.token];
            candidates.push(Candidate {
                file: src.path.clone(),
                line: src.line(t.raw_char_start),
                char_start: t.raw_char_start,
                char_end: t.raw_char_end,
                confidence: r.confidence * 0.7,
            });
        }
    }
    candidates.sort_by(|a, b| b.confidence.total_cmp(&a.confidence));
    candidates.truncate(3);
    let best = candidates.first()?;
    let ambiguous = best.confidence < MIN_CONFIDENCE
        || candidates
            .get(1)
            .is_some_and(|b| best.confidence - b.confidence < 0.05);
    Some(SyncResult {
        file: best.file.clone(),
        line: best.line,
        char_start: best.char_start,
        char_end: best.char_end,
        precision: if ambiguous {
            PrecisionLevel::Ambiguous
        } else {
            PrecisionLevel::WordApprox
        },
        confidence: best.confidence,
        layer: SyncLayer::Fallback,
        is_stale: stale,
        has_errors: errors,
        candidates,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    #[test]
    fn truncated_streams_keep_only_closed_sheets() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let raw = b"SyncTeX Version:1\nInput:1:main.tex\nContent:\n{1\n}1\n{2\nx1,2:1,";
        let path = dir.path().join("main.synctex");
        std::fs::write(&path, raw)?;
        let mut out = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        out.write_all(raw)?;
        let mut bytes = out.finish()?;
        bytes.truncate(bytes.len() - 5);
        let gz = path.with_extension("synctex.gz");
        std::fs::write(&gz, bytes)?;
        for p in [path, gz] {
            let i = unmanaged(&p)?;
            assert!(!i.complete);
            assert_eq!(i.pages.keys().copied().collect::<Vec<_>>(), [1]);
        }
        Ok(())
    }
    #[test]
    fn missing_map_projects_context_and_degrades_partial() {
        let page = pdf_words::tests::page("antes\nção\ndepois");
        let ctx = page.at_point(egui::pos2(3., 18.)).unwrap();
        let source = Source::new(
            "main.tex".into(),
            "ç ã é 🙂\nantes\n\\c{c}\\~ao\ndepois",
            false,
        );
        let mut hit = projected(
            [&source].into_iter(),
            &ctx,
            3,
            false,
            Instant::now() + BUDGET,
        )
        .unwrap();
        assert_eq!(hit.line, 2);
        assert_eq!(hit.char_start, 14);
        degrade(&mut hit, false, true);
        assert!(hit.confidence < MIN_CONFIDENCE && hit.precision == PrecisionLevel::Ambiguous);
    }
}
