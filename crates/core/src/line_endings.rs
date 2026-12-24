//! Trabalha com um só fim de linha e devolve as posições no texto original.
//!
//! Ideia central: quem compara ou sincroniza texto quer `\n`; o arquivo pode ter
//! `\r\n`, e misturados. Troca-se na entrada e guarda-se onde cada `\r` estava,
//! em vez de ensinar dois fins de linha a cada módulo. Entra: o texto do arquivo.
//! Sai: o texto com `\n` e um `OffsetMap` entre os dois.

/// Editor char offset of each boundary in the normalized text.
#[derive(Debug)]
pub struct OffsetMap {
    boundaries: Vec<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum LineEnding {
    Lf,
    Crlf,
}

impl LineEnding {
    pub fn detect(text: &str) -> Option<Self> {
        text.split_once('\n').map(|(first, _)| {
            if first.ends_with('\r') {
                Self::Crlf
            } else {
                Self::Lf
            }
        })
    }

    pub fn render(self, text: &str) -> std::borrow::Cow<'_, str> {
        let lf = fragment_lf(text);
        if self == Self::Crlf && lf.contains('\n') {
            lf.replace('\n', "\r\n").into()
        } else {
            lf
        }
    }
}

/// Convert a fragment without treating an embedded U+FEFF as a file signature.
pub fn fragment_lf(text: &str) -> std::borrow::Cow<'_, str> {
    if text.contains('\r') {
        text.replace("\r\n", "\n").replace('\r', "\n").into()
    } else {
        text.into()
    }
}

pub fn normalize_source_lf(raw: &str) -> (String, OffsetMap) {
    let mut text = String::with_capacity(raw.len());
    let mut chars = raw.chars().peekable();
    let mut offset = usize::from(chars.next_if_eq(&'\u{feff}').is_some());
    let mut boundaries = Vec::new();
    while let Some(c) = chars.next() {
        boundaries.push(offset);
        offset += 1;
        if c == '\r' {
            offset += usize::from(chars.next_if_eq(&'\n').is_some());
            text.push('\n');
        } else {
            text.push(c);
        }
    }
    boundaries.push(offset);
    (text, OffsetMap { boundaries })
}

impl OffsetMap {
    /// The editor rope can retain the on-disk BOM and CRLF.
    pub fn to_editor_char_offset(&self, source: usize) -> Option<usize> {
        self.boundaries.get(source).copied()
    }

    /// Snap the interior of CRLF to the preceding boundary, and the BOM to zero.
    pub fn from_editor_char_offset(&self, editor: usize) -> Option<usize> {
        if editor > *self.boundaries.last()? {
            return None;
        }
        Some(
            self.boundaries
                .partition_point(|&boundary| boundary <= editor)
                .saturating_sub(1),
        )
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
            editor += if c == '\n' && raw.contains('\r') {
                2
            } else {
                1
            };
        }
        let end = text.chars().count();
        assert_eq!(map.to_editor_char_offset(end), Some(raw.chars().count()));
        assert_eq!(map.from_editor_char_offset(editor), Some(end));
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
}
