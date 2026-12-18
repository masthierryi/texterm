//! Project LF source into rendered words without losing source coordinates.
use super::pdf_words::{exact_key, folded_key};
use crate::compiler::synctex::{accent, word_char};
use std::ops::Range;
use unicode_normalization::char::is_combining_mark;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenKind {
    Word,
    Math,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectedToken {
    pub folded_key: String,
    pub exact_key: String,
    pub raw_char_start: usize,
    pub raw_char_end: usize,
    pub token_kind: TokenKind,
}

fn after_comment(s: &[char], i: usize) -> usize {
    (i..s.len()).find(|&j| s[j] == '\n').unwrap_or(s.len())
}

fn skip_space(s: &[char], mut i: usize) -> usize {
    while let Some(c) = s.get(i) {
        if *c == '%' {
            i = after_comment(s, i);
        } else if c.is_whitespace() {
            i += 1;
        } else {
            break;
        }
    }
    i
}

fn control_end(s: &[char], i: usize) -> usize {
    let mut j = i + 1;
    while s.get(j).is_some_and(char::is_ascii_alphabetic) {
        j += 1;
    }
    j.max(i + 2).min(s.len())
}

fn skip_group(s: &[char], from: usize) -> usize {
    let mut i = skip_space(s, from);
    if s.get(i) != Some(&'{') {
        return from;
    }
    let mut depth = 0;
    while i < s.len() {
        match s[i] {
            '%' => i = after_comment(s, i),
            '\\' => i = control_end(s, i),
            '{' => {
                depth += 1;
                i += 1;
            }
            '}' if depth == 1 => return i + 1,
            '}' => {
                depth -= 1;
                i += 1;
            }
            _ => i += 1,
        }
    }
    i
}

fn math_end(s: &[char], mut i: usize, close: &[char]) -> usize {
    while i < s.len() {
        if s[i..].starts_with(close) {
            return i + close.len();
        }
        i = match s[i] {
            '%' => after_comment(s, i),
            '\\' => control_end(s, i),
            _ => i + 1,
        };
    }
    i
}

// Advance past joins and internal punctuation speculatively. Only a rendered
// letter commits the span, so a trailing dash or quote stays outside it.
fn word(s: &[char], start: usize) -> (String, usize) {
    let mut text = String::new();
    let mut i = start;
    let mut end = start;
    let mut committed = 0;
    while let Some(&c) = s.get(i) {
        if c == '\\'
            && let Some((glyph, count)) = accent(s[i..].iter().copied())
        {
            text.push(glyph);
            i += count;
        } else if c.is_alphanumeric() || (i > start && is_combining_mark(c)) {
            text.push(c);
            i += 1;
        } else if i == start {
            break;
        } else {
            match c {
                '\\' if s.get(i + 1) == Some(&'-') => i += 2,
                '\u{ad}' => i += 1,
                '-' | '‐' if s.get(i + 1) == Some(&'\n') => {
                    i += 2;
                    while matches!(s.get(i), Some(' ' | '\t')) {
                        i += 1;
                    }
                }
                _ if word_char(c) || c == '‐' => {
                    text.push(c);
                    i += 1;
                }
                _ => break,
            }
            continue;
        }
        end = i;
        committed = text.len();
    }
    // Byte length recorded directly from this output string, never a source index.
    text.truncate(committed);
    (text, end)
}

/// Return complete tokens contained in a half-open LF char band. Scan from
/// the beginning for context when a band starts inside a comment, argument,
/// escape or formula. Math is an opaque barrier with empty comparison keys.
pub fn project_band(source_lf: &str, band: Range<usize>) -> Vec<ProjectedToken> {
    project(source_lf, band.end, |start, end| {
        start >= band.start && end <= band.end
    })
}

/// Parse with full TeX context, but only materialize the token at the caret.
pub(crate) fn token_at(source_lf: &str, pos: usize) -> Option<ProjectedToken> {
    project(source_lf, pos.saturating_add(1), |start, end| {
        start <= pos && pos < end
    })
    .pop()
}

fn project(
    source_lf: &str,
    limit: usize,
    include: impl Fn(usize, usize) -> bool,
) -> Vec<ProjectedToken> {
    let s: Vec<char> = source_lf.chars().collect();
    let mut tokens = Vec::new();
    let mut groups = Vec::new();
    let mut i = 0;
    while i < s.len().min(limit) {
        let start = i;
        let (text, end) = word(&s, i);
        let token_kind = if end > i {
            i = end;
            TokenKind::Word
        } else {
            match s[i] {
                '$' => {
                    let width = if s.get(i + 1) == Some(&'$') { 2 } else { 1 };
                    i = math_end(&s, i + width, &s[i..i + width]);
                }
                '\\' => {
                    i = control_end(&s, i);
                    let name: String = s[start + 1..i].iter().collect();
                    match name.as_str() {
                        "[" => i = math_end(&s, i, &['\\', ']']),
                        "(" => i = math_end(&s, i, &['\\', ')']),
                        "begin" => {
                            let open = skip_space(&s, i);
                            i = skip_group(&s, i);
                            if i <= open + 1 || s[i - 1] != '}' {
                                continue;
                            }
                            let env: String = s[open + 1..i - 1].iter().collect();
                            if !matches!(
                                env.as_str(),
                                "equation" | "equation*" | "align" | "align*"
                            ) {
                                continue;
                            }
                            let close: Vec<_> = format!(r"\end{{{env}}}").chars().collect();
                            i = math_end(&s, i, &close);
                        }
                        "label" | "ref" | "end" => {
                            i = skip_group(&s, i);
                            continue;
                        }
                        "texorpdfstring" => {
                            i = skip_space(&s, i);
                            if s.get(i) == Some(&'{') {
                                groups.push(true);
                                i += 1;
                            }
                            continue;
                        }
                        // A literal ASCII \u00AD is text, not a Unicode escape.
                        "u" if s[i..].starts_with(&['0', '0', 'A', 'D']) => {
                            i = start + 1;
                            continue;
                        }
                        _ => continue,
                    }
                }
                '%' => {
                    i = after_comment(&s, i);
                    continue;
                }
                _ => {
                    i += 1;
                    if s[start] == '{' {
                        groups.push(false);
                    } else if s[start] == '}' && groups.pop() == Some(true) {
                        // Closed the TeX argument. Suppress the PDF bookmark.
                        i = skip_group(&s, i);
                    }
                    continue;
                }
            }
            TokenKind::Math
        };
        if include(start, i) {
            tokens.push(ProjectedToken {
                folded_key: folded_key(&text),
                exact_key: exact_key(&text),
                raw_char_start: start,
                raw_char_end: i,
                token_kind,
            });
        }
    }
    tokens
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sync::normalize_source_lf;

    // Expected raw fragments are located in order, independently of the scanner.
    fn check(raw: &str, expected: &[(&str, &str)]) {
        let (lf, _) = normalize_source_lf(raw);
        let chars: Vec<_> = lf.chars().collect();
        let tokens = project_band(&lf, 0..chars.len());
        assert_eq!(tokens.len(), expected.len(), "{tokens:?}");
        let mut pos = 0;
        for (token, &(fragment, key)) in tokens.iter().zip(expected) {
            let width = fragment.chars().count();
            let start = pos
                + chars[pos..]
                    .windows(width)
                    .position(|w| w.iter().copied().eq(fragment.chars()))
                    .unwrap();
            pos = start + width;
            assert_eq!(token.raw_char_start..token.raw_char_end, start..pos);
            assert_eq!(
                chars[token.raw_char_start..token.raw_char_end]
                    .iter()
                    .collect::<String>(),
                fragment
            );
            assert_eq!(
                token.token_kind,
                if key.is_empty() {
                    TokenKind::Math
                } else {
                    TokenKind::Word
                }
            );
            assert_eq!(token.exact_key, key);
            assert_eq!(token.folded_key, folded_key(key));
        }
    }

    #[test]
    fn headings_and_accent_chains() {
        check(
            r"\section{Equa\c{c}\~oes de Refer\^encia}",
            &[
                (r"Equa\c{c}\~oes", "equações"),
                ("de", "de"),
                (r"Refer\^encia", "referência"),
            ],
        );
        check(
            r#"\subsubsection{\emph{\c C\~A\'E\"U} \textbf{\c c}}"#,
            &[(r#"\c C\~A\'E\"U"#, "çãéü"), (r"\c c", "ç")],
        );
    }

    #[test]
    fn body_only_with_opaque_inline_math() {
        check(
            r"\subsection{\texorpdfstring{An\'alise de $\bm{\sigma}_x$ e Compila\c{c}\~ao}{Análise de sigma_x e Compilação}}",
            &[
                (r"An\'alise", "análise"),
                ("de", "de"),
                (r"$\bm{\sigma}_x$", ""),
                ("e", "e"),
                (r"Compila\c{c}\~ao", "compilação"),
            ],
        );
        check(
            r"\texorpdfstring{\textbf{Um} dois}{skip {nested}} três",
            &[("Um", "um"), ("dois", "dois"), ("três", "três")],
        );
    }

    #[test]
    fn footnote_and_lf_offsets() {
        check(
            &format!(
                "🙂 ç ã é\r\n% hidden\r\n{}",
                r"\footnote{Texto isolado no rodap\'e com acentua\c{c}\~ao.}\label{fn:a}\ref{fn:a} fim!"
            ),
            &[
                ("ç", "ç"),
                ("ã", "ã"),
                ("é", "é"),
                ("Texto", "texto"),
                ("isolado", "isolado"),
                ("no", "no"),
                (r"rodap\'e", "rodapé"),
                ("com", "com"),
                (r"acentua\c{c}\~ao", "acentuação"),
                ("fim", "fim"),
            ],
        );
    }

    #[test]
    fn discretionary_joins_and_literal_ascii() {
        check(
            "com\\-por a\u{ad}ção ca-\r\n  sa pré\\u00ADfim 'pós' -fim-",
            &[
                (r"com\-por", "compor"),
                ("a\u{ad}ção", "ação"),
                ("ca-\n  sa", "casa"),
                ("pré", "pré"),
                ("u00ADfim", "u00adfim"),
                ("pós", "pós"),
                ("fim", "fim"),
            ],
        );
    }

    #[test]
    fn math_barriers() {
        for math in [
            r"$x\$y$",
            r"\[x+y\]",
            r"\begin{equation}x\label{eq:x}\end{equation}",
            r"\begin{align}a&=b\\c&=d\end{align}",
            r"\begin{align*}x\end{align*}",
        ] {
            check(&format!("á{math}z"), &[("á", "á"), (math, ""), ("z", "z")]);
        }
    }

    #[test]
    fn long_line_and_clipped_bands() {
        let prefix = "çãé🙂 ".repeat(700);
        let lf = format!(r"{prefix}\c{{c}} $x$ fim");
        let start = prefix.chars().count();
        let tokens = project_band(&lf, start..start + 5);
        assert_eq!(tokens.len(), 1);
        assert_eq!(
            tokens[0].raw_char_start..tokens[0].raw_char_end,
            start..start + 5
        );
        assert_eq!(tokens[0].exact_key, "ç");
        assert_eq!(tokens[0].folded_key, "c");
        assert!(project_band(&lf, start + 2..start + 8).is_empty());
        assert!(project_band(&lf, start..start + 4).is_empty());
    }
}
