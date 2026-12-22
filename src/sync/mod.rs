//! Double-click jumps between the source and the PDF, on top of SyncTeX.
pub(crate) mod build_state;
pub mod remap;

use crate::{
    compiler::synctex::{self, Destination, Index},
    editor::buffer::{BufferKind, DocumentBuffer},
    files::paths::same_source,
    line_endings::normalize_source_lf,
};
use std::{
    io,
    ops::Range,
    path::{Path, PathBuf},
};

/// Where a PDF word lives in the source. `chars` indexes the editor rope.
#[derive(Debug, Clone, PartialEq)]
pub struct SourceHit {
    pub file: PathBuf,
    pub chars: Range<usize>,
    /// The source changed after the PDF was built.
    pub is_stale: bool,
    pub has_errors: bool,
}

/// PDF to source. The first buffer is the document on screen.
pub fn find_source(
    index: Option<&Index>,
    target: &Destination,
    buffers: &[DocumentBuffer],
    main: Option<&Path>,
) -> io::Result<Option<SourceHit>> {
    let open_buffer = |path: &Path| {
        buffers.iter().find(|buffer| {
            buffer.kind == BufferKind::Tex
                && buffer
                    .path
                    .as_deref()
                    .is_some_and(|open| same_source(open, path))
        })
    };
    if let Some(index) = index
        && let Some((path, line, column)) = index.inverse(target)
        && path.is_file()
    {
        let from_disk;
        let buffer = match open_buffer(&path) {
            Some(buffer) => buffer,
            None => {
                from_disk = DocumentBuffer::open(path, BufferKind::Tex)?;
                &from_disk
            }
        };
        let (chars, is_stale) = locate_word(index, buffer, target, line, column);
        return Ok(buffer.path.clone().map(|file| SourceHit {
            file,
            chars,
            is_stale,
            has_errors: index.has_errors,
        }));
    }
    // No usable map: accept the word only where its neighbors match too.
    let search = |buffer: &DocumentBuffer| {
        let chars = synctex::context_span(buffer, None, &target.word, &target.neighbors)?;
        Some(SourceHit {
            file: buffer.path.clone()?,
            chars,
            is_stale: buffer.dirty,
            has_errors: false,
        })
    };
    let current = buffers.first();
    if let Some(hit) = current.and_then(search) {
        return Ok(Some(hit));
    }
    let Some(path) = main.filter(|main| Some(*main) != current.and_then(|b| b.path.as_deref()))
    else {
        return Ok(None);
    };
    Ok(match open_buffer(path) {
        Some(buffer) => search(buffer),
        None => DocumentBuffer::open(path.to_owned(), BufferKind::Tex)
            .ok()
            .as_ref()
            .and_then(search),
    })
}

/// The word near `line`, plus whether the buffer moved on since the build.
fn locate_word(
    index: &Index,
    buffer: &DocumentBuffer,
    target: &Destination,
    line: usize,
    column: Option<usize>,
) -> (Range<usize>, bool) {
    let path = buffer.path.as_deref().unwrap_or(Path::new(""));
    let refine = |buffer: &DocumentBuffer| {
        let column = column.or_else(|| {
            let line_length = buffer.rope().get_line(line)?.len_chars();
            index.estimated_column(target, path, line, line_length)
        });
        synctex::refine(buffer, line, column, &target.word, &target.neighbors)
    };
    let Some(snapshot) = index.sources.get(path) else {
        return (refine(buffer), index.stale_for(path) || buffer.dirty);
    };
    let changes = snapshot.compare(buffer.rope());
    if !changes.is_stale {
        return (refine(buffer), false);
    }
    // Find the word in the text that was compiled, then follow the edits.
    let compiled = DocumentBuffer::new(None, BufferKind::Tex, &snapshot.text);
    let moved = changes.to_live(refine(&compiled));
    let offsets = normalize_source_lf(&buffer.rope().to_string()).1;
    let to_editor = |lf| offsets.to_editor_char_offset(lf).unwrap_or(buffer.len());
    let start = to_editor(moved.chars.start);
    let end = if moved.confidence == 0. {
        start
    } else {
        to_editor(moved.chars.end)
    };
    (start..end, true)
}

/// Source to PDF.
pub(crate) fn find_in_pdf(
    index: &Index,
    buffer: &DocumentBuffer,
    (line, column, line_length, word): (usize, usize, usize, String),
) -> Option<Destination> {
    let path = buffer.path.as_deref()?;
    let Some(snapshot) = index.sources.get(path) else {
        return index.forward(path, line, column, line_length, word);
    };
    let changes = snapshot.compare(buffer.rope());
    if !changes.is_stale {
        return index.forward(path, line, column, line_length, word);
    }
    let offsets = normalize_source_lf(&buffer.rope().to_string()).1;
    let start = offsets.from_editor_char_offset(buffer.rope().line_to_char(line) + column)?;
    let moved = changes.to_snapshot(start..start + word.chars().count());
    if moved.confidence == 0. {
        return None;
    }
    let compiled = ropey::Rope::from_str(&snapshot.text);
    index.forward(
        path,
        moved.line,
        moved.chars.start - compiled.line_to_char(moved.line),
        compiled.line(moved.line).len_chars(),
        compiled.slice(moved.chars).to_string(),
    )
}

#[test]
fn jumps_follow_edits_made_after_the_build() {
    use std::io::Write;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("main.tex");
    let first_line = "\u{feff}ç ã é 😀\r\n";
    std::fs::write(&path, format!("{first_line}alpha beta")).unwrap();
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
    let hit = find_source(Some(&index), &target, &[], None)
        .unwrap()
        .unwrap();
    let start = first_line.chars().count();
    assert_eq!(hit.file, path);
    assert_eq!(hit.chars, start..start + 5);
    let mut buffer = DocumentBuffer::open(path.clone(), BufferKind::Tex).unwrap();
    buffer.replace(1..1, &"alpha beta\r\n".repeat(8));
    let moved = find_source(Some(&index), &target, std::slice::from_ref(&buffer), None)
        .unwrap()
        .unwrap();
    assert_eq!(buffer.rope().char_to_line(moved.chars.start), 9);
    assert!(moved.is_stale);
    let word = synctex::word_at(&buffer, buffer.rope().line_to_char(9)).unwrap();
    assert_eq!(
        find_in_pdf(&index, &buffer, word).unwrap().point,
        target.point
    );
    let inserted = synctex::word_at(&buffer, buffer.rope().line_to_char(3)).unwrap();
    assert!(find_in_pdf(&index, &buffer, inserted).is_none());
}
