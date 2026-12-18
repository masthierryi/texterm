pub mod contract;
pub mod paths;

use crate::{
    compiler::synctex::{self, Destination, Index},
    editor::buffer::{BufferKind, DocumentBuffer},
};
pub use contract::*;
use std::{io, ops::Range, path::Path};

pub(crate) fn legacy_span(
    buffer: &DocumentBuffer,
    target: &Destination,
    line: usize,
    column: Option<usize>,
    stale: bool,
) -> Range<usize> {
    if (stale || buffer.dirty) && target.neighbors.iter().any(|word| !word.is_empty()) {
        synctex::context_span(buffer, Some(line), &target.word, &target.neighbors)
            .unwrap_or_else(|| synctex::approximate(buffer, line, column))
    } else {
        synctex::refine(buffer, line, column, &target.word, &target.neighbors)
    }
}

impl SyncEngineMode {
    /// Headless inverse search. The first buffer is the current TeX source.
    /// Supply the same index and main path as the viewer, including cached builds.
    pub fn resolve(
        self,
        index: Option<&Index>,
        target: &Destination,
        buffers: &[DocumentBuffer],
        main: Option<&Path>,
        has_errors: bool,
    ) -> io::Result<Option<SyncResult>> {
        match self {
            Self::V2 => return Err(io::ErrorKind::Unsupported.into()),
            Self::Legacy => {}
        }
        let open = |path: &Path| {
            buffers
                .iter()
                .find(|b| b.kind == BufferKind::Tex && b.path.as_deref() == Some(path))
        };
        let result = |buffer: &DocumentBuffer, span: Range<usize>, stale: bool, layer| {
            let (source, map) = normalize_source_lf(&buffer.rope.to_string());
            let char_start = map.from_editor_char_offset(span.start)?;
            let char_end = map.from_editor_char_offset(span.end)?;
            Some(SyncResult {
                file: buffer.path.clone()?,
                line: source
                    .chars()
                    .take(char_start)
                    .filter(|&c| c == '\n')
                    .count(),
                char_start,
                char_end,
                precision: if span.is_empty() {
                    PrecisionLevel::Line
                } else {
                    PrecisionLevel::WordApprox
                },
                // Legacy provides no calibrated score.
                confidence: 0.0,
                layer,
                is_stale: stale || buffer.dirty,
                has_errors,
                candidates: Vec::new(),
            })
        };
        if let Some(index) = index
            && let Some((path, line, column)) = index.inverse(target)
            && path.is_file()
        {
            let stale = index.stale_for(&path);
            let disk;
            let buffer = match open(&path) {
                Some(b) => b,
                None => {
                    disk = DocumentBuffer::open(path.clone(), BufferKind::Tex)?;
                    &disk
                }
            };
            let column = column.or_else(|| {
                let len = buffer.rope.get_line(line)?.len_chars();
                index.estimated_column(target, &path, line, len)
            });
            let span = legacy_span(buffer, target, line, column, stale);
            return Ok(result(buffer, span, stale, SyncLayer::SyncTexBox));
        }
        let search = |b: &DocumentBuffer| {
            let span = synctex::context_span(b, None, &target.word, &target.neighbors)?;
            result(b, span, false, SyncLayer::Fallback)
        };
        let current = buffers.first();
        if let Some(hit) = current.and_then(search) {
            return Ok(Some(hit));
        }
        let Some(path) = main.filter(|p| Some(*p) != current.and_then(|b| b.path.as_deref()))
        else {
            return Ok(None);
        };
        Ok(match open(path) {
            Some(b) => search(b),
            None => DocumentBuffer::open(path.to_owned(), BufferKind::Tex)
                .ok()
                .as_ref()
                .and_then(search),
        })
    }
}

#[test]
fn legacy_inverse_uses_index_and_returns_lf_chars() {
    use std::io::Write;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("main.tex");
    std::fs::write(&path, "\u{feff}ç ã é 😀\r\nalpha beta").unwrap();
    let file = std::fs::File::create(path.with_extension("synctex.gz")).unwrap();
    let mut writer = flate2::write::GzEncoder::new(file, flate2::Compression::fast());
    writeln!(
        writer,
        "Input:1:./main.tex\nUnit:1\nMagnification:1000\n{{2\nx1,2,1:11162458,8865054\n}}2"
    )
    .unwrap();
    writer.finish().unwrap();
    let index = Index::load(&path, None, None).unwrap();
    let target = index.forward(&path, 1, 0, 10, "alpha".into()).unwrap();
    let hit = SyncEngineMode::default()
        .resolve(Some(&index), &target, &[], None, true)
        .unwrap()
        .unwrap();
    assert_eq!(hit.file, path);
    assert_eq!((hit.line, hit.char_start, hit.char_end), (1, 8, 13));
    assert_eq!(hit.layer, SyncLayer::SyncTexBox);
    assert!(hit.has_errors);
}
