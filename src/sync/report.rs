//! A snapshot of the last inverse jump. No manuscript reads at export time.
use super::{
    SyncEngineMode, SyncResult, normalize_source_lf,
    pdf_words::{ClickedPdfContext, WordBox},
};
use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    path::{Path, PathBuf},
    time::SystemTime,
};

#[derive(Debug, Serialize, Deserialize, PartialEq)]
pub(crate) struct Click {
    page: usize,
    click_xy: [f32; 2],
    clicked_word_idx: usize,
    prev_line_words: Vec<String>,
    target_line_words: Vec<String>,
    next_line_words: Vec<String>,
}
impl From<&ClickedPdfContext<'_>> for Click {
    fn from(c: &ClickedPdfContext<'_>) -> Self {
        let words = |row: &[&WordBox]| row.iter().map(|w| w.raw.clone()).collect();
        Self {
            page: c.page,
            click_xy: [c.click_xy.x, c.click_xy.y],
            clicked_word_idx: c.clicked_word_idx,
            prev_line_words: words(&c.prev_line_words),
            target_line_words: words(&c.target_line_words),
            next_line_words: words(&c.next_line_words),
        }
    }
}

#[derive(Debug, Serialize, Deserialize, PartialEq)]
pub(crate) struct Fixture {
    engine: SyncEngineMode,
    file: PathBuf,
    clicked_pdf_context: Click,
    window_start_line: usize,
    window_start_char: usize,
    raw_source_window: String,
    crlf: bool,
    result: SyncResult,
    is_stale: bool,
    has_errors: bool,
    pub note: Option<String>,
}
impl Fixture {
    pub fn capture(
        root: &Path,
        engine: SyncEngineMode,
        click: Click,
        raw: &str,
        mut result: SyncResult,
    ) -> Self {
        let relative = |p: &Path| {
            p.strip_prefix(root)
                .unwrap_or_else(|_| Path::new(p.file_name().unwrap_or_default()))
                .to_owned()
        };
        result.file = relative(&result.file);
        for candidate in &mut result.candidates {
            candidate.file = relative(&candidate.file);
        }
        let lf = normalize_source_lf(raw).0;
        let start = result.line.saturating_sub(10);
        Self {
            engine,
            file: result.file.clone(),
            clicked_pdf_context: click,
            window_start_line: start,
            window_start_char: lf
                .split_inclusive('\n')
                .take(start)
                .map(|s| s.chars().count())
                .sum(),
            raw_source_window: lf
                .split('\n')
                .skip(start)
                .take(21)
                .collect::<Vec<_>>()
                .join("\n"),
            crlf: raw.contains("\r\n"),
            is_stale: result.is_stale,
            has_errors: result.has_errors,
            result,
            note: None,
        }
    }

    pub fn save(&self, root: &Path) -> io::Result<PathBuf> {
        let root = root.canonicalize()?;
        #[cfg(windows)]
        if matches!(root.components().next(),Some(std::path::Component::Prefix(p)) if matches!(p.kind(),std::path::Prefix::UNC(..)|std::path::Prefix::VerbatimUNC(..)))
        {
            return Err(io::Error::other("Choose a local project folder"));
        }
        let mut dir = root.clone();
        for part in [".texterm", "bad_jumps"] {
            dir.push(part);
            if let Err(e) = fs::create_dir(&dir)
                && e.kind() != io::ErrorKind::AlreadyExists
            {
                return Err(e);
            }
            if dir.canonicalize()? != dir {
                return Err(io::Error::other("Refusing redirected report directory"));
            }
        }
        let stamp = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map_err(io::Error::other)?
            .as_nanos();
        let path = dir.join(format!("{stamp}.json"));
        let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
        serde_json::to_writer_pretty(&mut tmp, self)?;
        tmp.persist_noclobber(&path).map_err(|e| e.error)?;
        Ok(path)
    }
}

#[test]
fn local_json_roundtrip() -> io::Result<()> {
    use super::*;
    let dir = tempfile::tempdir()?;
    let page = pdf_words::tests::page("before\nword\nafter");
    let click = page.at_point(egui::pos2(3., 18.)).unwrap();
    let file = dir.path().join("sub/main.tex");
    let hit = SyncResult {
        file: file.clone(),
        line: 11,
        char_start: 88,
        char_end: 89,
        confidence: 0.4,
        precision: PrecisionLevel::Ambiguous,
        layer: SyncLayer::Fallback,
        is_stale: true,
        has_errors: true,
        candidates: vec![Candidate {
            file,
            line: 11,
            char_start: 88,
            char_end: 89,
            confidence: 0.4,
        }],
    };
    let mut report = Fixture::capture(
        dir.path(),
        SyncEngineMode::V2,
        Click::from(&click),
        &"ç ã é 🙂\r\n".repeat(24),
        hit,
    );
    report.note = Some("check".into());
    let path = report.save(dir.path())?;
    let json = fs::read_to_string(path)?;
    assert_eq!(serde_json::from_str::<Fixture>(&json)?, report);
    assert_eq!(report.file, Path::new("sub/main.tex"));
    assert_eq!(report.raw_source_window.lines().count(), 21);
    assert!(report.crlf && !report.raw_source_window.contains('\r'));
    assert_eq!(report.clicked_pdf_context.prev_line_words, ["before"]);
    assert_eq!(report.clicked_pdf_context.next_line_words, ["after"]);
    Ok(())
}
