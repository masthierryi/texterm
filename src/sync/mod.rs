pub mod aligner;
pub use aligner::fallback;
pub(crate) mod build_state;
pub mod contract;
pub mod paths;
pub mod pdf_words;
pub mod projector;
pub mod remap;
pub mod synctex_parser;

use crate::{
    compiler::synctex::{self, Destination, Index},
    editor::buffer::{BufferKind, DocumentBuffer},
};
use aligner::Aligner;
pub use contract::*;
use std::{io, ops::Range, path::Path};

pub(crate) fn legacy_span(
    index: &Index,
    buffer: &DocumentBuffer,
    target: &Destination,
    line: usize,
    column: Option<usize>,
) -> (Range<usize>, bool, SyncLayer) {
    let path = buffer.path.as_deref().unwrap_or(Path::new(""));
    let refine = |b: &DocumentBuffer| {
        let col = column.or_else(|| {
            index.estimated_column(target, path, line, b.rope().get_line(line)?.len_chars())
        });
        synctex::refine(b, line, col, &target.word, &target.neighbors)
    };
    if let Some(snapshot) = index.sources.get(path) {
        let map = snapshot.compare(buffer.rope());
        if map.is_stale {
            let old = DocumentBuffer::new(None, BufferKind::Tex, &snapshot.text);
            let hit = map.to_live(refine(&old));
            let offsets = normalize_source_lf(&buffer.rope().to_string()).1;
            let pos = |i| offsets.to_editor_char_offset(i).unwrap_or(buffer.len());
            let start = pos(hit.chars.start);
            let end = if hit.confidence == 0. {
                start
            } else {
                pos(hit.chars.end)
            };
            return (start..end, true, SyncLayer::DiffRemapped);
        }
        return (refine(buffer), false, SyncLayer::SyncTexBox);
    }
    (
        refine(buffer),
        index.stale_for(path) || buffer.dirty,
        SyncLayer::SyncTexBox,
    )
}

pub(crate) fn legacy_forward(
    index: &Index,
    buffer: &DocumentBuffer,
    (line, column, len, word): (usize, usize, usize, String),
) -> Option<Destination> {
    let path = buffer.path.as_deref()?;
    if let Some(snapshot) = index.sources.get(path) {
        let map = snapshot.compare(buffer.rope());
        if map.is_stale {
            let offsets = normalize_source_lf(&buffer.rope().to_string()).1;
            let start =
                offsets.from_editor_char_offset(buffer.rope().line_to_char(line) + column)?;
            let hit = map.to_snapshot(start..start + word.chars().count());
            if hit.confidence == 0. {
                return None;
            }
            let old = ropey::Rope::from_str(&snapshot.text);
            let col = hit.chars.start - old.line_to_char(hit.line);
            return index.forward(
                path,
                hit.line,
                col,
                old.line(hit.line).len_chars(),
                old.slice(hit.chars).to_string(),
            );
        }
    }
    index.forward(path, line, column, len, word)
}

pub enum SyncIndex<'a> {
    Legacy(Option<&'a Index>),
    V2(&'a Aligner),
}

impl<'a> From<Option<&'a Index>> for SyncIndex<'a> {
    fn from(index: Option<&'a Index>) -> Self {
        Self::Legacy(index)
    }
}

impl SyncEngineMode {
    /// Headless inverse search. The first buffer is the current TeX source.
    /// Supply the same index and main path as the viewer, including cached builds.
    /// Pass a prepared V2 index for repeated queries. Its source revisions
    /// must match the editor buffers. Preparation includes PDF extraction.
    pub fn resolve<'a>(
        self,
        index: impl Into<SyncIndex<'a>>,
        target: &Destination,
        buffers: &[DocumentBuffer],
        main: Option<&Path>,
        has_errors: bool,
    ) -> io::Result<Option<SyncResult>> {
        let index = match (self, index.into()) {
            (Self::Legacy, SyncIndex::Legacy(index)) => index,
            (Self::V2, SyncIndex::V2(prepared)) => {
                return Ok(prepared.inverse(target.page, target.point, has_errors));
            }
            (Self::V2, SyncIndex::Legacy(_)) => {
                let Some(main) = main else { return Ok(None) };
                return Ok(Aligner::load(main, buffers)?.inverse(
                    target.page,
                    target.point,
                    has_errors,
                ));
            }
            (Self::Legacy, SyncIndex::V2(_)) => return Err(io::ErrorKind::InvalidInput.into()),
        };
        let open = |path: &Path| {
            buffers.iter().find(|b| {
                b.kind == BufferKind::Tex
                    && b.path
                        .as_deref()
                        .is_some_and(|p| paths::same_source(p, path))
            })
        };
        let result = |buffer: &DocumentBuffer, span: Range<usize>, stale: bool, layer| {
            let (source, map) = normalize_source_lf(&buffer.rope().to_string());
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
                is_stale: stale,

                has_errors,
                candidates: Vec::new(),
            })
        };
        if let Some(index) = index
            && let Some((path, line, column)) = index.inverse(target)
            && path.is_file()
        {
            let disk;
            let buffer = match open(&path) {
                Some(b) => b,
                None => {
                    disk = DocumentBuffer::open(path.clone(), BufferKind::Tex)?;
                    &disk
                }
            };
            let (span, stale, layer) = legacy_span(index, buffer, target, line, column);
            let mut hit = result(buffer, span, stale, layer);
            if let Some(hit) = &mut hit {
                hit.has_errors |= index.has_errors;
            }
            return Ok(hit);
        }
        let search = |b: &DocumentBuffer| {
            let span = synctex::context_span(b, None, &target.word, &target.neighbors)?;
            result(b, span, b.dirty, SyncLayer::Fallback)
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
    let mut buffer = DocumentBuffer::open(path.clone(), BufferKind::Tex).unwrap();
    buffer.replace(1..1, &"alpha beta\r\n".repeat(8));
    let moved = SyncEngineMode::Legacy
        .resolve(
            Some(&index),
            &target,
            std::slice::from_ref(&buffer),
            None,
            false,
        )
        .unwrap()
        .unwrap();
    assert_eq!(moved.line, 9);
    assert_eq!(moved.layer, SyncLayer::DiffRemapped);
    assert!(moved.is_stale);
    let word = synctex::word_at(&buffer, buffer.rope().line_to_char(9)).unwrap();
    assert_eq!(
        legacy_forward(&index, &buffer, word).unwrap().point,
        target.point
    );
    let inserted = synctex::word_at(&buffer, buffer.rope().line_to_char(3)).unwrap();
    assert!(legacy_forward(&index, &buffer, inserted).is_none());
}
