use super::{Result, word_char};
use egui::{Rect, pos2};
use pdfium_render::prelude::*;
use std::path::{Path, PathBuf};
use unicode_normalization::UnicodeNormalization;

pub(super) fn bind() -> Result<Pdfium> {
    let name = Pdfium::pdfium_platform_library_name();
    let exe = std::env::current_exe()?;
    for path in [
        std::env::var_os("TEXTERM_PDFIUM_PATH").map(PathBuf::from),
        Some(exe.with_file_name(&name)),
        Some(Path::new(env!("CARGO_MANIFEST_DIR")).join(&name)),
    ]
    .into_iter()
    .flatten()
    {
        let file = if path.is_dir() {
            path.join(&name)
        } else {
            path
        };
        if let Ok(bindings) = Pdfium::bind_to_library(file) {
            return Ok(Pdfium::new(bindings));
        }
    }
    Ok(Pdfium::new(Pdfium::bind_to_system_library()?))
}

pub(super) struct Page {
    text: String,
    pub words: Vec<(String, Rect)>,
}

// Native PDF points with top-left origin. Segment before NFKC, as in the
// hand-click adapter, so expanding a ligature never changes word geometry.
pub(super) fn read(pdfium: &Pdfium, file: &Path) -> Result<Vec<Page>> {
    let doc = pdfium.load_pdf_from_file(file, None)?;
    let mut pages = vec![];
    for index in 0..doc.pages().len() {
        let page = doc.pages().get(index)?;
        let text = page.text()?;
        let mut raw = String::new();
        let mut words = vec![];
        let mut word = String::new();
        let mut bounds = Rect::NOTHING;
        for glyph in text.chars().iter() {
            let ch = glyph.unicode_char().ok_or("undecodable PDF character")?;
            raw.push(ch);
            if word_char(ch) {
                let r = glyph.loose_bounds().or_else(|_| glyph.tight_bounds())?;
                let height = page.height().value;
                bounds |= Rect::from_two_pos(
                    pos2(r.left().value, height - r.top().value),
                    pos2(r.right().value, height - r.bottom().value),
                );
                word.push(ch);
            } else if !word.is_empty() {
                words.push((word.nfkc().collect(), bounds));
                word.clear();
                bounds = Rect::NOTHING;
            }
        }
        if !word.is_empty() {
            words.push((word.nfkc().collect(), bounds));
        }
        if words
            .iter()
            .any(|(_, r)| !r.is_finite() || !r.is_positive())
        {
            return Err(format!("invalid word geometry on page {}", index + 1).into());
        }
        pages.push(Page {
            text: raw
                .nfkc()
                .collect::<String>()
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" "),
            words,
        });
    }
    Ok(pages)
}

pub(super) fn equivalent(original: &[Page], shadow: &[Page]) -> Result<()> {
    if original.len() != shadow.len() || original.is_empty() {
        return Err(format!("page count {} vs {}", original.len(), shadow.len()).into());
    }
    for (p, (a, b)) in original.iter().zip(shadow).enumerate() {
        let page = p + 1;
        if a.text != b.text {
            let at = a
                .text
                .chars()
                .zip(b.text.chars())
                .take_while(|(x, y)| x == y)
                .count();
            let sample = |s: &str| s.chars().skip(at).take(30).collect::<String>();
            return Err(format!(
                "page {page} normalized text at char {at}: {:?} vs {:?}",
                sample(&a.text),
                sample(&b.text)
            )
            .into());
        }
        if a.words.len() != b.words.len() {
            return Err(format!(
                "page {page} word count {} vs {}",
                a.words.len(),
                b.words.len()
            )
            .into());
        }
        for (i, ((s, r), (t, q))) in a.words.iter().zip(&b.words).enumerate() {
            if s != t {
                return Err(format!("page {page} word {}: {s:?} vs {t:?}", i + 1).into());
            }
            for (edge, x, y) in [
                ("left", r.left(), q.left()),
                ("right", r.right(), q.right()),
                ("top", r.top(), q.top()),
                ("bottom", r.bottom(), q.bottom()),
            ] {
                if (x - y).abs() > 0.5 {
                    return Err(format!(
                        "page {page} word {} {s:?} {edge}: {x} vs {y} (delta {} pt > 0.5 pt)",
                        i + 1,
                        (x - y).abs()
                    )
                    .into());
                }
            }
        }
    }
    Ok(())
}

#[test]
fn require_unique_overlap_before_considering_spelling() {
    let rect = Rect::from_min_max(pos2(10., 10.), pos2(20., 20.));
    let mut page = Page {
        text: "one two".into(),
        words: vec![("one".into(), rect)],
    };
    assert_eq!(super::view::project(&page, rect), Some(0));
    page.words
        .push(("two".into(), rect.translate(egui::vec2(1., 0.))));
    assert_eq!(super::view::project(&page, rect), None);
}

#[test]
fn gate_checks_every_page_and_edge() {
    let make = |x| Page {
        text: "é!".into(),
        words: vec![("é".into(), Rect::from_min_max(pos2(1., 2.), pos2(3., x)))],
    };
    assert!(equivalent(&[make(4.)], &[make(4.5)]).is_ok());
    assert!(equivalent(&[make(4.)], &[make(4.501)]).is_err());
    assert!(equivalent(&[make(4.)], &[]).is_err());
    let mut changed = make(4.);
    changed.text.pop();
    assert!(equivalent(&[make(4.), make(4.)], &[make(4.), changed]).is_err());
}
