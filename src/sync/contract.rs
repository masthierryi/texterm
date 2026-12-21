use std::{ops::Range, path::PathBuf};

#[derive(serde::Serialize, serde::Deserialize, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum SyncEngineMode {
    #[default]
    Legacy,
    V2,
}

#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrecisionLevel {
    ExactSourceSpan,
    WordApprox,
    Line,
    Region,
    Ambiguous,
}

#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncLayer {
    PdfWord,
    SyncTexBox,
    ProjectedMatch,
    DiffRemapped,
    Fallback,
}

/// Like SyncResult, uses zero-based lines and half-open, document-wide
/// Unicode scalar offsets after stripping the initial BOM and normalizing LF.
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, PartialEq)]
pub struct Candidate {
    pub file: PathBuf,
    pub line: usize,
    pub char_start: usize,
    pub char_end: usize,
    pub confidence: f32,
}

/// Source coordinates only. Fast Mode projects to visual offsets at display time.
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, PartialEq)]
pub struct SyncResult {
    pub file: PathBuf,
    pub line: usize,
    pub char_start: usize,
    pub char_end: usize,
    pub precision: PrecisionLevel,
    pub confidence: f32,
    pub layer: SyncLayer,
    pub is_stale: bool,
    pub has_errors: bool,
    pub candidates: Vec<Candidate>,
}

/// A display adapter receives this LF source offset before Fast Mode projection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SourceChar(pub usize);

/// Each normalized boundary corresponds to an original scalar and byte boundary.
#[derive(Debug)]
pub struct OffsetMap {
    boundaries: Vec<(usize, usize)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum LineEnding {
    Lf,
    Crlf,
}

impl LineEnding {
    pub(crate) fn detect(text: &str) -> Option<Self> {
        text.split_once('\n').map(|(first, _)| {
            if first.ends_with('\r') {
                Self::Crlf
            } else {
                Self::Lf
            }
        })
    }

    pub(crate) fn render(self, text: &str) -> std::borrow::Cow<'_, str> {
        let lf = fragment_lf(text);
        if self == Self::Crlf && lf.contains('\n') {
            lf.replace('\n', "\r\n").into()
        } else {
            lf
        }
    }
}

/// Convert a fragment without treating an embedded U+FEFF as a file signature.
pub(crate) fn fragment_lf(text: &str) -> std::borrow::Cow<'_, str> {
    if text.contains('\r') {
        text.replace("\r\n", "\n").replace('\r', "\n").into()
    } else {
        text.into()
    }
}

pub fn normalize_source_lf(raw: &str) -> (String, OffsetMap) {
    let mut text = String::with_capacity(raw.len());
    let mut chars = raw.char_indices().peekable();
    let mut offset = usize::from(chars.next_if(|&(_, c)| c == '\u{feff}').is_some());
    let mut boundaries = Vec::new();
    while let Some((byte, c)) = chars.next() {
        boundaries.push((offset, byte));
        offset += 1;
        if c == '\r' {
            offset += usize::from(chars.next_if(|&(_, c)| c == '\n').is_some());
            text.push('\n');
        } else {
            text.push(c);
        }
    }
    boundaries.push((offset, raw.len()));
    (text, OffsetMap { boundaries })
}

impl OffsetMap {
    /// The editor rope can retain the on-disk BOM and CRLF.
    pub fn to_editor_char_offset(&self, source: usize) -> Option<usize> {
        self.boundaries.get(source).map(|b| b.0)
    }

    /// Snap the interior of CRLF to the preceding boundary, and the BOM to zero.
    pub fn from_editor_char_offset(&self, editor: usize) -> Option<usize> {
        if editor > self.boundaries.last()?.0 {
            return None;
        }
        Some(
            self.boundaries
                .partition_point(|b| b.0 <= editor)
                .saturating_sub(1),
        )
    }

    pub fn char_span_to_io_bytes(&self, span: Range<usize>) -> Option<Range<usize>> {
        if span.start > span.end {
            return None;
        }
        Some(self.boundaries.get(span.start)?.1..self.boundaries.get(span.end)?.1)
    }
}

#[test]
fn round_trip_every_boundary() {
    let lf = "ç ã é 😀\n".repeat(512);
    for raw in [lf.clone(), format!("\u{feff}{}", lf.replace('\n', "\r\n"))] {
        let (text, map) = normalize_source_lf(&raw);
        assert_eq!(text, lf);
        let mut editor = usize::from(raw.starts_with('\u{feff}'));
        for (i, c) in text.chars().enumerate() {
            assert_eq!(map.to_editor_char_offset(i), Some(editor));
            assert_eq!(map.from_editor_char_offset(editor), Some(i));
            let bytes = map.char_span_to_io_bytes(i..i + 1).unwrap();
            let original = raw.get(bytes).unwrap();
            assert_eq!(original.replace("\r\n", "\n"), c.to_string());
            editor += original.chars().count();
        }
        let end = text.chars().count();
        assert_eq!(map.to_editor_char_offset(end), Some(raw.chars().count()));
        assert_eq!(map.from_editor_char_offset(editor), Some(end));
        assert_eq!(
            map.char_span_to_io_bytes(end..end),
            Some(raw.len()..raw.len())
        );
        assert_eq!(map.from_editor_char_offset(editor + 1), None);
    }
}

#[test]
fn collapsed_boundaries() {
    let (text, map) = normalize_source_lf("\u{feff}\r\n\r😀");
    assert_eq!(text, "\n\n😀");
    assert_eq!(map.from_editor_char_offset(0), Some(0));
    assert_eq!(map.from_editor_char_offset(2), Some(0));
    assert_eq!(map.to_editor_char_offset(1), Some(3));
    assert_eq!(map.char_span_to_io_bytes(0..1), Some(3..5));
}
