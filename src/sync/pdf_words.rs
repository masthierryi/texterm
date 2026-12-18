//! Page-local PDF word extraction. No PDFium handles survive extraction.
use egui::{Pos2, Rect, Vec2, pos2, vec2};
use pdfium_render::prelude::*;
use regex::Regex;
use std::sync::LazyLock;
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

#[derive(Debug, Clone, PartialEq)]
pub struct WordBox {
    /// Original spelling, excluding discretionary breaks and synthetic glyphs.
    pub raw: String,
    pub folded_key: String,
    pub exact_key: String,
    /// Native PDF points, one rectangle per occupied line, in reading order.
    pub quads: Vec<PdfRect>,
    pub line_indices: Vec<usize>,
    /// A stitched word has both an outgoing and an incoming continuation.
    pub continues_on_next_line: bool,
    pub continued_from_prev_line: bool,
}

#[derive(Debug, PartialEq)]
pub struct ClickedPdfContext<'a> {
    pub page: usize,
    /// Viewer page points from the top left, independent of scroll and zoom.
    pub click_xy: Pos2,
    /// Index within target_line_words. The same word can occur on adjacent lines.
    pub clicked_word_idx: usize,
    pub prev_line_words: Vec<&'a WordBox>,
    pub target_line_words: Vec<&'a WordBox>,
    pub next_line_words: Vec<&'a WordBox>,
}

pub struct PageWords {
    pub words: Vec<WordBox>,
    page: usize,
    size: Vec2,
    origin: Pos2,
    across: Vec2,
    down: Vec2,
}

impl PageWords {
    pub(crate) fn at_point(&self, point: Pos2) -> Option<ClickedPdfContext<'_>> {
        self.clicked_context(Rect::from_min_size(Pos2::ZERO, self.size), point)
    }

    /// Invert the same crop/rotation transform used for hit testing.
    pub(crate) fn center(&self, quad: &PdfRect) -> Pos2 {
        (self.normalized_rect(quad).center().to_vec2() * self.size).to_pos2()
    }
    pub(crate) fn normalized_rect(&self, quad: &PdfRect) -> Rect {
        let uv = |x, y| {
            let d = pos2(x, y) - self.origin;
            let cross = |a: Vec2, b: Vec2| a.x * b.y - a.y * b.x;
            (vec2(cross(d, self.down), cross(self.across, d)) / cross(self.across, self.down))
                .to_pos2()
        };
        Rect::from_two_pos(
            uv(quad.left().value, quad.bottom().value),
            uv(quad.right().value, quad.top().value),
        )
    }

    /// Pass the displayed rectangle for this page in either viewer layout.
    pub fn clicked_context(&self, displayed: Rect, click: Pos2) -> Option<ClickedPdfContext<'_>> {
        if !displayed.is_positive() || !displayed.contains(click) {
            return None;
        }
        let uv = (click - displayed.min) / displayed.size();
        let pdf = self.origin + self.across * uv.x + self.down * uv.y;
        let (word, line) = self.words.iter().find_map(|word| {
            let i = word
                .quads
                .iter()
                .position(|r| r.contains(PdfPoints::new(pdf.x), PdfPoints::new(pdf.y)))?;
            Some((word, word.line_indices[i]))
        })?;
        let on_line = |i| {
            self.words
                .iter()
                .filter(|w| w.line_indices.contains(&i))
                .collect::<Vec<_>>()
        };
        let target_line_words = on_line(line);
        Some(ClickedPdfContext {
            page: self.page,
            click_xy: (uv * self.size).to_pos2(),
            clicked_word_idx: target_line_words
                .iter()
                .position(|w| std::ptr::eq(*w, word))?,
            prev_line_words: line.checked_sub(1).map(on_line).unwrap_or_default(),
            target_line_words,
            next_line_words: on_line(line + 1),
        })
    }
}

/// Extract a zero-based viewer page. Sample the inverse device transform once
/// to account for crop and rotation without rounding individual click positions.
pub fn extract_page(doc: &PdfDocument<'_>, index: usize) -> Result<PageWords, PdfiumError> {
    let page = doc.pages().get(
        index
            .try_into()
            .map_err(|_| PdfiumError::PageIndexOutOfBounds)?,
    )?;
    let config = PdfRenderConfig::new().set_fixed_size(4096, 4096);
    let point = |x, y| -> Result<_, PdfiumError> {
        let (x, y) = page.pixels_to_points(x, y, &config)?;
        Ok(pos2(x.value, y.value))
    };
    let origin = point(0, 0)?;
    let text = page.text()?;
    let chars = text.chars();
    let glyphs = chars.iter().map(|c| Glyph {
        ch: c.unicode_char().unwrap_or_default(),
        generated: c.is_generated().unwrap_or(false),
        hyphen: c.is_hyphen().unwrap_or(false),
        loose: c.loose_bounds().ok(),
        tight: c.tight_bounds().ok(),
    });
    Ok(PageWords {
        words: group(glyphs),
        page: index,
        size: vec2(page.width().value, page.height().value),
        origin,
        across: point(4096, 0)? - origin,
        down: point(0, 4096)? - origin,
    })
}

fn expand(raw: &str) -> String {
    let mut text = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            'ﬁ' => text.push_str("fi"),
            'ﬂ' => text.push_str("fl"),
            'ﬀ' => text.push_str("ff"),
            'ﬃ' => text.push_str("ffi"),
            'ﬄ' => text.push_str("ffl"),
            _ => text.push(ch),
        }
    }
    text
}

fn spacing_accent(ch: char) -> bool {
    matches!(ch, '´' | '¸' | '¨' | '~')
}

pub fn folded_key(raw: &str) -> String {
    // Mn specifically, leaving spacing combining marks (Mc) intact.
    static MN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\p{Mn}").unwrap());
    // OT1 prints an acute followed by a dotless i in e.g. "ofício".
    let text: String = expand(raw)
        .replace("´ı", "i")
        .nfd()
        .filter(|&c| !spacing_accent(c))
        .collect();
    MN.replace_all(&text, "").to_lowercase()
}

/// Accent-preserving tie-breaker for words with the same folded key.
pub fn exact_key(raw: &str) -> String {
    expand(raw).nfc().collect::<String>().to_lowercase()
}

struct Glyph {
    ch: char,
    generated: bool,
    hyphen: bool,
    loose: Option<PdfRect>,
    tight: Option<PdfRect>,
}

enum Token {
    Letter(char, Option<PdfRect>),
    Boundary,
    Newline,
    Discretionary,
}

fn union(a: PdfRect, b: PdfRect) -> PdfRect {
    PdfRect::new_from_values(
        a.bottom().value.min(b.bottom().value),
        a.left().value.min(b.left().value),
        a.top().value.max(b.top().value),
        a.right().value.max(b.right().value),
    )
}

impl Glyph {
    fn token(self) -> Option<Token> {
        // PDFium generates most spaces and CRLFs. Keep only their boundary
        // semantics. A flagged U+0002 can replace both the dash and the CRLF.
        let ch = self.ch;
        if self.hyphen || ch == '\u{ad}' {
            return Some(Token::Discretionary);
        }
        if matches!(ch, '\r' | '\n') {
            return Some(Token::Newline);
        }
        if ch.is_whitespace() {
            return Some(Token::Boundary);
        }
        if self.generated || matches!(ch, '\u{200b}' | '\0') {
            return None;
        }
        if !(crate::compiler::synctex::word_char(ch)
            || ch == '‐'
            || spacing_accent(ch)
            || is_combining_mark(ch))
        {
            return Some(Token::Boundary);
        }
        let bounds = [self.loose, self.tight]
            .into_iter()
            .flatten()
            .filter(|r| r.width().value > 0. && r.height().value > 0.)
            .reduce(union);
        Some(Token::Letter(ch, bounds))
    }
}

#[derive(Default)]
struct Fragment {
    raw: String,
    bounds: Option<PdfRect>,
    line: usize,
    discretionary: bool,
}

fn different_line(a: PdfRect, b: PdfRect) -> bool {
    // Allow ascenders, subscripts and accents on the same baseline.
    let overlap = a.top().value.min(b.top().value) - a.bottom().value.max(b.bottom().value);
    overlap < 0.25 * a.height().value.min(b.height().value)
}

fn fragments(glyphs: impl IntoIterator<Item = Glyph>) -> Vec<Fragment> {
    let mut fragments = Vec::<Fragment>::new();
    let mut line = 0;
    let mut newline = false;
    let mut boundary = true;
    let mut previous = None;
    for token in glyphs.into_iter().filter_map(Glyph::token) {
        match token {
            Token::Newline => newline = true,
            Token::Boundary => boundary = true,
            Token::Discretionary => {
                if !boundary && let Some(last) = fragments.last_mut() {
                    last.discretionary = true;
                }
            }
            Token::Letter(ch, bounds) => {
                let accent = spacing_accent(ch) || is_combining_mark(ch);
                if (newline && !fragments.is_empty())
                    || (!accent
                        && previous
                            .zip(bounds)
                            .is_some_and(|(a, b)| different_line(a, b)))
                {
                    line += 1;
                    boundary = true;
                    previous = None;
                }
                newline = false;
                if boundary {
                    fragments.push(Fragment {
                        line,
                        ..Default::default()
                    });
                    boundary = false;
                }
                let part = fragments.last_mut().unwrap();
                part.raw.push(ch);
                part.discretionary = false;
                if let Some(rect) = bounds {
                    part.bounds = Some(part.bounds.map_or(rect, |old| union(old, rect)));
                    if !accent {
                        previous = Some(rect);
                    }
                }
            }
        }
    }

    fragments
}

fn group(glyphs: impl IntoIterator<Item = Glyph>) -> Vec<WordBox> {
    let mut words = Vec::new();
    let mut parts = fragments(glyphs).into_iter().peekable();
    while let Some(mut part) = parts.next() {
        let mut raw = String::new();
        let mut quads = Vec::new();
        let mut line_indices = Vec::new();
        loop {
            if let Some(rect) = part.bounds {
                quads.push(rect);
                line_indices.push(part.line);
            }
            let dash = part.raw.ends_with(['-', '‐']);
            let join = (part.discretionary || dash)
                && part.raw.chars().any(char::is_alphanumeric)
                && parts.peek().is_some_and(|next| next.line == part.line + 1);
            if join && dash {
                part.raw.pop();
            }
            raw.push_str(&part.raw);
            if !join {
                break;
            }
            part = parts.next().unwrap();
        }
        if !quads.is_empty() {
            words.push(WordBox {
                folded_key: folded_key(&raw),
                exact_key: exact_key(&raw),
                raw,
                continues_on_next_line: quads.len() > 1,
                continued_from_prev_line: quads.len() > 1,
                quads,
                line_indices,
            });
        }
    }
    words
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    fn stream(s: &str) -> Vec<Glyph> {
        let (mut x, mut y) = (0., 90.);
        s.chars()
            .map(|ch| {
                let glyph = Glyph {
                    ch,
                    generated: ch.is_whitespace(),
                    hyphen: ch == '\u{2}',
                    loose: Some(PdfRect::new_from_values(y, x, y + 8., x + 5.)),
                    tight: Some(PdfRect::new_from_values(y + 1., x + 1., y + 7., x + 4.)),
                };
                x += 5.;
                if ch == '\n' {
                    x = 0.;
                    y -= 12.;
                }
                glyph
            })
            .collect()
    }

    pub(in crate::sync) fn page(s: &str) -> PageWords {
        PageWords {
            page: 2,
            words: group(stream(s)),
            size: vec2(200., 100.),
            origin: pos2(0., 100.),
            across: vec2(200., 0.),
            down: vec2(0., -100.),
        }
    }

    #[test]
    fn ligatures_preserve_raw_and_accents_break_ties() {
        let words = group(stream("perﬁl superﬁ\u{301}cie ﬂuxo eﬁciência ﬀ ﬃ ﬄ"));
        assert_eq!(words[0].raw, "perﬁl");
        assert_eq!(words[2].raw, "ﬂuxo");
        assert_eq!(
            words
                .iter()
                .map(|w| w.exact_key.as_str())
                .collect::<Vec<_>>(),
            [
                "perfil",
                "superfície",
                "fluxo",
                "eficiência",
                "ff",
                "ffi",
                "ffl"
            ]
        );
        assert_eq!(words[1].folded_key, "superficie");
        assert_eq!(words[3].folded_key, "eficiencia");
        assert_eq!(exact_key("EﬁCIE\u{302}NCIA"), words[3].exact_key);
        assert_eq!(folded_key("ç ã é 🙂"), "c a e 🙂");
        assert_eq!(exact_key("C\u{327} A\u{303} E\u{301} 🙂"), "ç ã é 🙂");
        assert_eq!(folded_key("का"), "का"); // Mc
    }

    #[test]
    fn ot1_spacing_accents_stay_in_the_word() {
        let words = group(stream("ac¸a~o e´ u¨ of´ıcio"));
        assert_eq!(
            words
                .iter()
                .map(|w| w.folded_key.as_str())
                .collect::<Vec<_>>(),
            ["acao", "e", "u", "oficio"]
        );
        assert_eq!(words[0].exact_key, "ac¸a~o");
        assert_ne!(words[0].exact_key, exact_key("ação"));
    }

    #[test]
    fn synthetic_characters_never_enter_text_or_bounds() {
        let mut glyphs = stream("coXor\u{200b}de\u{ad}na\u{2}da u00AD");
        glyphs[2].generated = true;
        for g in &mut glyphs {
            if g.generated || g.hyphen || matches!(g.ch, '\u{200b}' | '\u{ad}') {
                g.loose = Some(PdfRect::new_from_values(0., 0., 500., 500.));
            }
        }
        let words = group(glyphs);
        assert_eq!(words.len(), 2);
        assert_eq!(words[0].raw, "coordenada");
        assert_eq!(
            words[0].quads,
            [PdfRect::new_from_values(90., 0., 98., 70.)]
        );
        assert_eq!(words[1].raw, "u00AD");
        assert!(!words[0].continues_on_next_line);
    }

    #[test]
    fn loose_and_tight_extents_and_fallback() {
        let mut glyphs = stream("çãé");
        glyphs[0].tight = Some(PdfRect::new_from_values(88., -1., 99., 4.));
        glyphs[1].tight = None;
        glyphs[2].loose = Some(PdfRect::zero());
        let words = group(glyphs);
        assert_eq!(
            words[0].quads,
            [PdfRect::new_from_values(88., -1., 99., 14.)]
        );
    }

    #[test]
    fn both_halves_hit_one_word_without_filling_the_gap() {
        let page = page("uma descaracteriza-\r\nção aqui");
        let word = &page.words[1];
        assert_eq!(word.raw, "descaracterização");
        assert_eq!(word.folded_key, "descaracterizacao");
        assert_eq!(word.line_indices, [0, 1]);
        assert!(word.continues_on_next_line && word.continued_from_prev_line);
        assert_eq!(
            word.quads,
            [
                PdfRect::new_from_values(90., 20., 98., 95.),
                PdfRect::new_from_values(78., 0., 86., 15.),
            ]
        );
        let rect = Rect::from_min_size(Pos2::ZERO, page.size);
        let first = page.clicked_context(rect, pos2(30., 5.)).unwrap();
        let second = page.clicked_context(rect, pos2(5., 17.)).unwrap();
        assert_eq!((first.clicked_word_idx, second.clicked_word_idx), (1, 0));
        for ctx in [first, second] {
            assert!(std::ptr::eq(
                ctx.target_line_words[ctx.clicked_word_idx],
                word
            ));
        }
        assert!(page.clicked_context(rect, pos2(60., 17.)).is_none());
        let neighbor = page.clicked_context(rect, pos2(30., 17.)).unwrap();
        assert_eq!(
            neighbor.target_line_words[neighbor.clicked_word_idx].raw,
            "aqui"
        );
    }

    #[test]
    fn flagged_wrap_without_newline_and_literal_hyphen() {
        let words = group(
            stream("bem-estar incompreen\u{2}\nsibilidade\nfim")
                .into_iter()
                .filter(|g| g.ch != '\n'),
        );
        assert_eq!(words.len(), 3);
        assert_eq!(words[0].raw, "bem-estar");
        assert_eq!(words[1].raw, "incompreensibilidade");
        assert_eq!(words[1].line_indices, [0, 1]);
        assert_eq!(words[2].line_indices, [2]);
    }

    #[test]
    fn single_and_continuous_have_identical_page_context() {
        let page = page("antes\nno alvo\ndepois");
        let single = Rect::from_min_size(pos2(30., 50.), page.size * 2.);
        let continuous = Rect::from_min_size(pos2(70., -10.), page.size * 3.);
        let ctx = page.clicked_context(single, pos2(80., 86.)).unwrap();
        assert_eq!(
            ctx,
            page.clicked_context(continuous, pos2(145., 44.)).unwrap()
        );
        assert_eq!(ctx.page, 2);
        assert_eq!(ctx.click_xy, pos2(25., 18.));
        assert_eq!(ctx.prev_line_words[0].raw, "antes");
        assert_eq!(ctx.target_line_words[ctx.clicked_word_idx].raw, "alvo");
        assert_eq!(ctx.next_line_words[0].raw, "depois");
        assert!(page.clicked_context(single, pos2(10., 86.)).is_none());
    }

    #[test]
    #[ignore = "Requires pdflatex and PDFium. Run with --ignored --nocapture"]
    fn dev_hard_probes() {
        use std::{fs, path::Path, process::Command};

        #[derive(serde::Deserialize)]
        struct Fixture {
            main: String,
            #[serde(default)]
            errors: bool,
            probes: Vec<Probe>,
        }

        #[derive(serde::Deserialize)]
        struct Probe {
            id: String,
            category: String,
            source: String,
            click: Option<String>,
            nth: Option<usize>,
        }

        let dev = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/synctex_v2/dev");
        let fixtures: Vec<Fixture> =
            serde_json::from_slice(&fs::read(dev.join("gold.json")).unwrap()).unwrap();
        let mut checked = 0;
        for fixture in fixtures {
            let hard: Vec<_> = fixture
                .probes
                .iter()
                .filter(|p| p.category.starts_with("hard_"))
                .collect();
            if hard.is_empty() {
                continue;
            }
            let dir = tempfile::tempdir().unwrap();
            let output = Command::new("pdflatex")
                .args([
                    "-no-shell-escape",
                    "-interaction=nonstopmode",
                    "-output-directory",
                ])
                .arg(dir.path())
                .arg(&fixture.main)
                .current_dir(&dev)
                .output()
                .unwrap();
            assert_eq!(
                !output.status.success(),
                fixture.errors,
                "{}",
                String::from_utf8_lossy(&output.stdout)
            );
            let pdf = dir.path().join(&fixture.main).with_extension("pdf");
            let doc = crate::pdf_viewer::load(&pdf).unwrap();
            let pages: Vec<_> = (0..doc.pages().len() as usize)
                .map(|i| extract_page(&doc, i).unwrap())
                .collect();
            for probe in hard {
                // A wrap probe's click label names only half of the logical word.
                let wrap = matches!(probe.id.as_str(), "wrap-start" | "wrap-end");
                let label = if wrap {
                    &probe.source
                } else {
                    probe.click.as_ref().unwrap_or(&probe.source)
                };
                let key = folded_key(label);
                let (page, word) = pages
                    .iter()
                    .flat_map(|page| page.words.iter().map(move |word| (page, word)))
                    .filter(|(_, w)| w.folded_key == key)
                    .nth(probe.nth.unwrap_or(1) - 1)
                    .unwrap_or_else(|| panic!("{}: {label:?} missing", fixture.main));
                println!(
                    "{} {}: {} {:?}",
                    fixture.main, probe.id, word.raw, word.quads
                );
                if wrap {
                    assert_eq!(word.quads.len(), 2);
                }
                // These fixtures have unrotated pages and a zero crop origin.
                let displayed = Rect::from_min_size(Pos2::ZERO, page.size);
                for quad in &word.quads {
                    let center = pos2(
                        (quad.left().value + quad.right().value) / 2.,
                        page.size.y - (quad.bottom().value + quad.top().value) / 2.,
                    );
                    let ctx = page.clicked_context(displayed, center).unwrap();
                    assert!(std::ptr::eq(
                        ctx.target_line_words[ctx.clicked_word_idx],
                        word
                    ));
                }
                checked += 1;
            }
        }
        assert!(checked > 0);
        println!("Checked {checked} dev hard probes");
    }
}
