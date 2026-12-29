//! The double-click jumps between the code and the PDF.
//!
//! `compiler::alignment` matches the words of the compiled text with the printed ones;
//! this file follows the edits made after that compilation.
use crate::{
    compiler::{
        alignment::PrintedWord,
        synctex::{self, Destination, Index},
    },
    editor::buffer::{BufferKind, DocumentBuffer},
    files::paths::same_source,
    line_endings::normalize_source_lf,
};
use std::{
    io,
    ops::Range,
    path::{Path, PathBuf},
    sync::Arc,
};

/// Where a word of the PDF is in the code. `chars` are positions in the rope of the
/// editor.
#[derive(Debug, Clone, PartialEq)]
pub struct SourceHit {
    pub file: PathBuf,
    pub chars: Range<usize>,
    /// The code changed after the PDF was made.
    pub is_stale: bool,
    pub has_errors: bool,
}

fn open_buffer<'a>(buffers: &'a [DocumentBuffer], path: &Path) -> Option<&'a DocumentBuffer> {
    buffers.iter().find(|buffer| {
        // A document never saved is known by an empty path.
        let open = buffer.path.as_deref().unwrap_or(Path::new(""));
        buffer.kind == BufferKind::Document && same_source(open, path)
    })
}

/// From the PDF to the code. Without a map, looks in `buffers[0]` and in `main`.
pub fn find_source(
    index: Option<&Index>,
    target: &Destination,
    printed: &Arc<[PrintedWord]>,
    buffers: &[DocumentBuffer],
    main: Option<&Path>,
) -> io::Result<Option<SourceHit>> {
    let from_text;
    let index = match index {
        Some(index) => index,
        None => {
            let current = buffers.first();
            let mut paths: Vec<PathBuf> = current
                .map(|b| b.path.clone().unwrap_or_default())
                .into_iter()
                .collect();
            paths.extend(main.map(Path::to_owned));
            paths.dedup();
            from_text = Index::without_map(paths.into_iter().filter_map(|path| {
                let text = match open_buffer(buffers, &path) {
                    Some(buffer) => buffer.rope().to_string(),
                    None => std::fs::read_to_string(&path).ok()?,
                };
                Some((path, text))
            }));
            &from_text
        }
    };
    let Some((document, chars)) = index.source_at(target.page, target.point, printed) else {
        return Ok(None);
    };
    let from_disk;
    let buffer = match open_buffer(buffers, &document.path) {
        Some(buffer) => buffer,
        None => {
            from_disk = DocumentBuffer::open(document.path.clone(), BufferKind::Document)?;
            &from_disk
        }
    };
    let changes = document.snapshot.compare(buffer.rope());
    let moved = changes.to_live(chars.clone());
    let offsets = normalize_source_lf(&buffer.rope().to_string()).1;
    let to_editor = |lf| offsets.to_editor_char_offset(lf).unwrap_or(buffer.len());
    let start = to_editor(moved.chars.start);
    let is_lost = changes.is_stale && moved.confidence == 0.;
    let end = if is_lost {
        start
    } else {
        to_editor(moved.chars.end)
    };
    Ok(Some(SourceHit {
        file: document.path.clone(),
        chars: start..end,
        is_stale: changes.is_stale || !document.is_pinned && index.stale_for(&document.path),
        has_errors: index.has_errors,
    }))
}

/// The compiled position of the word under the cursor, and the pages to read before
/// asking for its place in the PDF.
pub fn prepare_print(
    index: &Index,
    buffer: &DocumentBuffer,
    cursor: usize,
) -> Option<(usize, Vec<usize>)> {
    let path = buffer.path.as_deref()?;
    let document = index.document(path)?;
    let (start, length) = match synctex::word_at(buffer, cursor) {
        Some((line, column, _, word)) => (
            buffer.rope().line_to_char(line) + column,
            word.chars().count(),
        ),
        None => (cursor, 0),
    };
    let offsets = normalize_source_lf(&buffer.rope().to_string()).1;
    let start = offsets.from_editor_char_offset(start)?;
    let changes = document.snapshot.compare(buffer.rope());
    let compiled = changes.to_snapshot(start..start + length);
    if changes.is_stale && compiled.confidence == 0. {
        return None;
    }
    // The middle of the word: hyphens may break it into several printed ones.
    let position = compiled.chars.start + usize::from(!compiled.chars.is_empty());
    Some((position, index.pages_for(path, compiled.line)))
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
    let bounds = |x| egui::Rect::from_min_size(egui::pos2(x, 125.), egui::vec2(30., 10.));
    let printed: Arc<[PrintedWord]> = [("alpha", 170.), ("beta", 205.)]
        .map(|(text, x)| PrintedWord {
            text: text.into(),
            bounds: bounds(x),
            is_split: false,
        })
        .into();
    let target = Destination {
        page: 1,
        point: bounds(170.).center(),
        bounds: None,
    };
    let hit = find_source(Some(&index), &target, &printed, &[], None)
        .unwrap()
        .unwrap();
    let start = first_line.chars().count();
    assert_eq!(hit.file, path);
    assert_eq!(hit.chars, start..start + 5);
    let mut buffer = DocumentBuffer::open(path.clone(), BufferKind::Document).unwrap();
    buffer.replace(1..1, &"alpha beta\r\n".repeat(8));
    let open = std::slice::from_ref(&buffer);
    let moved = find_source(Some(&index), &target, &printed, open, None)
        .unwrap()
        .unwrap();
    assert_eq!(buffer.rope().char_to_line(moved.chars.start), 9);
    assert!(moved.is_stale);
    let cursor = buffer.rope().line_to_char(9) + 7;
    let (position, pages) = prepare_print(&index, &buffer, cursor).unwrap();
    assert_eq!(pages, [1]);
    let found = index.print_of(&path, position, &[(1, printed)]).unwrap();
    assert_eq!(found.bounds, Some(bounds(205.)));
    assert!(prepare_print(&index, &buffer, buffer.rope().line_to_char(3)).is_none());
}
