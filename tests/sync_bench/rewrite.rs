//! The map is keyed by input path and one-based shadow line. All ranges are
//! half-open scalar offsets in the same BOM-free, LF text as the hand labels.
use serde::Serialize;
use std::ops::Range;

#[derive(Serialize)]
pub(super) struct Shadow {
    #[serde(skip)]
    pub text: String,
    pub lines: Vec<Range<usize>>,
    #[serde(skip)]
    pub candidates: Vec<Option<(Range<usize>, String)>>,
}

fn after(chars: &[char], from: usize, marker: &str) -> usize {
    let needle: Vec<_> = marker.chars().collect();
    chars[from..]
        .windows(needle.len())
        .position(|w| w == needle)
        .map_or(chars.len(), |n| from + n + needle.len())
}

// A commented-out terminator inside a sensitive environment has no effect.
fn through_command(chars: &[char], mut i: usize, marker: &str) -> usize {
    let needle: Vec<_> = marker.chars().collect();
    while i < chars.len() {
        match chars[i] {
            '%' => i = after(chars, i, "\n"),
            '\\' if chars[i..].starts_with(&needle) => return i + needle.len(),
            '\\' => i += 2,
            _ => i += 1,
        }
    }
    chars.len()
}

fn group(chars: &[char], start: usize) -> usize {
    let mut depth = 0;
    let mut i = start;
    while i < chars.len() {
        match chars[i] {
            '\\' => i += 1,
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return i + 1;
                }
            }
            _ => {}
        }
        i += 1;
    }
    chars.len()
}

// Lex control sequences so escaped percent signs, \\verb and commands in
// comments cannot start a protected region. Fail closed on unterminated input.
fn protected(chars: &[char]) -> Vec<bool> {
    let mut mask = vec![false; chars.len()];
    let mut i = 0;
    while i < chars.len() {
        let start = i;
        match chars[i] {
            '%' => i = after(chars, i, "\n"),
            '\\' => {
                i += 1;
                let name = i;
                while chars.get(i).is_some_and(char::is_ascii_alphabetic) {
                    i += 1;
                }
                if name == i {
                    i = (i + 1).min(chars.len());
                    if chars.get(name) != Some(&' ') {
                        continue;
                    }
                } else {
                    let cmd: String = chars[name..i].iter().collect();
                    let mut arg = i;
                    while matches!(chars.get(arg), Some(' ' | '\t' | '\n')) {
                        arg += 1;
                    }
                    match cmd.as_str() {
                        "verb" => {
                            i += usize::from(chars.get(i) == Some(&'*'));
                            if let Some(&delim) = chars.get(i) {
                                i = after(chars, i + 1, &delim.to_string());
                            }
                        }
                        "url" | "path" | "nolinkurl" => {
                            i = match chars.get(arg) {
                                Some('{') => group(chars, arg),
                                Some(c) => after(chars, arg + 1, &c.to_string()),
                                None => chars.len(),
                            };
                        }
                        "begin" if chars.get(arg) == Some(&'{') => {
                            let end = group(chars, arg);
                            let env: String = chars[arg + 1..end]
                                .iter()
                                .take_while(|&&c| c != '}')
                                .collect();
                            if !matches!(
                                env.as_str(),
                                "verbatim"
                                    | "verbatim*"
                                    | "Verbatim"
                                    | "expl3"
                                    | "tikzpicture"
                                    | "scope"
                                    | "axis"
                                    | "groupplot"
                                    | "semilogxaxis"
                                    | "semilogyaxis"
                                    | "loglogaxis"
                                    | "polaraxis"
                                    | "pgfplots"
                                    | "pgfpicture"
                            ) {
                                continue;
                            }
                            let marker = format!(r"\end{{{env}}}");
                            i = if matches!(env.as_str(), "verbatim" | "verbatim*" | "Verbatim") {
                                after(chars, end, &marker)
                            } else {
                                through_command(chars, end, &marker)
                            };
                        }
                        "ExplSyntaxOn"
                        | "ProvidesExplPackage"
                        | "ProvidesExplClass"
                        | "ProvidesExplFile" => i = through_command(chars, i, r"\ExplSyntaxOff"),
                        "obeylines" | "obeyspaces" => {
                            // Rest of the current group, or the file at top level.
                            let mut depth = 0;
                            while i < chars.len() {
                                match chars[i] {
                                    '%' => {
                                        i = after(chars, i, "\n");
                                        continue;
                                    }
                                    '\\' if chars[i..]
                                        .iter()
                                        .copied()
                                        .take(9)
                                        .eq(r"\endgroup".chars()) =>
                                    {
                                        i += 9;
                                        break;
                                    }
                                    '\\' => i += 1,
                                    '{' => depth += 1,
                                    '}' if depth == 0 => {
                                        i += 1;
                                        break;
                                    }
                                    '}' => depth -= 1,
                                    _ => {}
                                }
                                i += 1;
                            }
                            i = i.min(chars.len());
                        }
                        "tikz" | "tikzset" | "pgfplotsset" | "addplot" => {
                            if cmd == "tikz" && chars.get(arg) == Some(&'[') {
                                arg = after(chars, arg, "]");
                                while chars.get(arg).is_some_and(|c| c.is_whitespace()) {
                                    arg += 1;
                                }
                            }
                            i = if chars.get(arg) == Some(&'{') {
                                group(chars, arg)
                            } else {
                                after(chars, arg, ";")
                            };
                        }
                        _ => continue,
                    }
                }
            }
            _ => {
                i += 1;
                continue;
            }
        }
        mask[start..i].fill(true);
    }
    mask
}

fn candidate(chars: &[char], range: Range<usize>) -> Option<(Range<usize>, String)> {
    let part = &chars[range.clone()];
    let start = range.start + part.iter().position(|c| c.is_alphanumeric())?;
    let end = range.start + part.iter().rposition(|c| c.is_alphanumeric())? + 1;
    if chars[range.start..start].contains(&'\\') {
        return None;
    }
    let spelling: String = chars[start..end].iter().collect();
    let plain = spelling.replace(r"\-", "").replace('\u{ad}', "");
    plain
        .chars()
        .all(super::word_char)
        .then_some((start..end, plain))
}

pub(super) fn rewrite(raw: &str) -> Shadow {
    let lf = raw
        .trim_start_matches('\u{feff}')
        .replace("\r\n", "\n")
        .replace('\r', "\n");
    let chars: Vec<_> = lf.chars().collect();
    let mask = protected(&chars);
    let mut shadow = Shadow {
        text: String::new(),
        lines: vec![],
        candidates: vec![],
    };
    let mut start = 0;
    let mut i = 0;
    let mut content = false;
    while i < chars.len() {
        let mut next = i + 1;
        if matches!(chars[i], ' ' | '\t') && !mask[i] {
            while matches!(chars.get(next), Some(' ' | '\t')) && !mask[next] {
                next += 1;
            }
            if !content || matches!(chars.get(next), None | Some('\n')) {
                i = next;
                continue;
            }
        } else if chars[i] != '\n' {
            content |= !chars[i].is_whitespace();
            i = next;
            continue;
        }
        shadow.lines.push(start..i);
        shadow.text.extend(&chars[start..i]);
        shadow.text.push('\n');
        content = false;
        i = next;
        start = i;
    }
    if start < chars.len() {
        shadow.lines.push(start..chars.len());
        shadow.text.extend(&chars[start..]);
    }
    shadow.candidates = shadow
        .lines
        .iter()
        .map(|r| {
            if mask[r.clone()].contains(&true) {
                None
            } else {
                candidate(&chars, r.clone())
            }
        })
        .collect();
    shadow
}

#[test]
fn scalar_map_preserves_paragraphs_and_never_injects_blank_lines() {
    let shadow = rewrite("\u{feff}  ç   ã\té 😀  \r\n\r\n one   two \rthree");
    assert_eq!(shadow.text, "  ç\nã\né\n😀  \n\n one\ntwo \nthree");
    assert_eq!(
        shadow.lines,
        [0..3, 6..7, 8..9, 10..13, 14..14, 15..19, 22..26, 27..32]
    );
    assert_eq!(shadow.candidates[0], Some((2..3, "ç".into())));
    assert_eq!(shadow.candidates[7], Some((27..32, "three".into())));
    for s in ["", "  ", " \n   \n", "a   b   \n  c   d\n", "😀 ç  ã é"] {
        assert_eq!(
            rewrite(s)
                .text
                .lines()
                .filter(|l| l.trim().is_empty())
                .count(),
            s.lines().filter(|l| l.trim().is_empty()).count()
        );
    }
}

#[test]
fn sensitive_regions_are_opaque_and_rewriting_resumes() {
    for block in [
        r"\verb|a % b|",
        r"\verb*+a b+",
        r"\url{a {b c} d}",
        r"\url!a b!",
        "\\begin{verbatim}\na  b\n\\end{verbatim}",
        "\\ExplSyntaxOn\na b\n\\ExplSyntaxOff",
        "\\ExplSyntaxOn % \\ExplSyntaxOff\na b\n\\ExplSyntaxOff",
        "\\url\n{one two}",
        r"\tikz[scale = 2]{a b; c d;}",
        r"\begin{expl3}a b\end{expl3}",
        r"{\obeylines a {b c} d}",
        r"\begingroup\obeyspaces a b\endgroup",
        "\\begin{tikzpicture}\n\\draw (0, 0) -- (1, 1);\n\\end{tikzpicture}",
        r"\begin{axis}\addplot coordinates {(1, 2)};\end{axis}",
        r"\tikz{a b}",
        r"\pgfplotsset{a b}",
    ] {
        assert_eq!(
            rewrite(&format!("left {block} right now")).text,
            format!("left\n{block}\nright\nnow")
        );
    }
    assert_eq!(
        rewrite("a \\% b % \\ExplSyntaxOn x y\nc d").text,
        "a\n\\%\nb\n% \\ExplSyntaxOn x y\nc\nd"
    );
    assert_eq!(rewrite("\\obeylines a b\nc d").text, "\\obeylines a b\nc d");
}
