//! As poucas regras do LaTeX de que vários módulos precisam.
//!
//! Ideia central: ninguém aqui expande macros; são perguntas pequenas sobre o texto
//! (onde há comentário, título, arquivo incluído, preâmbulo) respondidas do mesmo
//! jeito para o editor, a árvore e o compilador. Entra: o texto. Sai: posições nele.
use regex::Regex;
use std::sync::LazyLock;

/// Environments whose body is text, not LaTeX.
pub const LITERAL_ENVIRONMENTS: [&str; 7] = [
    "lstlisting",
    "lstlisting*",
    "verbatim",
    "verbatim*",
    "Verbatim",
    "minted",
    "comment",
];

/// Commands whose argument may hold `%` as an ordinary character.
const URL_COMMANDS: [&str; 4] = ["url", "href", "path", "nolinkurl"];

/// Given text that starts at a backslash, the length of `\url{...}` and
/// friends up to the brace that closes the address.
pub fn url_length(text: &str) -> Option<usize> {
    let name = text.strip_prefix('\\')?;
    let name = &name[..name.find(|c: char| !c.is_ascii_alphabetic())?];
    if !URL_COMMANDS.contains(&name) {
        return None;
    }
    let mut open = text[1 + name.len()..].trim_start_matches([' ', '\t']);
    if open.starts_with('[') {
        open = open[open.find(']')? + 1..].trim_start_matches([' ', '\t']);
    }
    let start = text.len() - open.len();
    let mut depth = 0;
    for (offset, c) in open.char_indices() {
        match c {
            '{' => depth += 1,
            '}' => depth -= 1,
            '\n' => return None,
            _ => {}
        }
        if depth == 0 {
            return (c == '}').then_some(start + offset + 1);
        }
    }
    None
}

/// Keeps the line count, so line numbers still match the source.
pub fn strip_comments(text: &str) -> String {
    let mut code = String::new();
    for line in text.lines() {
        let mut escaped = false;
        for ch in line.chars() {
            if ch == '%' && !escaped {
                break;
            }
            escaped = ch == '\\' && !escaped;
            code.push(ch);
        }
        code.push('\n');
    }
    code
}

/// A complete document, rather than a file meant to be included.
pub fn standalone(text: &str) -> bool {
    static CLASS: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\\documentclass\s*(?:\[[^\]]*\]\s*)?\{([^}]+)\}").unwrap());
    CLASS
        .captures(text)
        .is_some_and(|c| c[1].trim() != "subfiles")
}

/// A place worth jumping to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Landmark {
    Section,
    Label,
}

/// Every section title and label, with its line. Comments do not count.
pub fn landmarks(text: &str) -> Vec<(usize, Landmark, String)> {
    static COMMAND: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"\\(?:(part|chapter|(?:sub){0,2}section|label)\*?)\s*(?:\[[^\]]*\])?\s*\{")
            .unwrap()
    });
    let mut found = Vec::new();
    for (line, code) in strip_comments(text).lines().enumerate() {
        for command in COMMAND.captures_iter(code) {
            let argument = &code[command.get(0).unwrap().end()..];
            let mut depth = 1;
            let end = argument.find(|c| {
                depth += i32::from(c == '{') - i32::from(c == '}');
                depth == 0
            });
            let argument = argument[..end.unwrap_or(argument.len())].trim();
            if !argument.is_empty() {
                let kind = if &command[1] == "label" {
                    Landmark::Label
                } else {
                    Landmark::Section
                };
                found.push((line, kind, argument.to_owned()));
            }
        }
    }
    found
}

/// File names given to `\input` and `\include`, in order. Expects code without comments.
pub fn included_files(code: &str) -> impl Iterator<Item = &str> {
    static INCLUDE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"\\(?:input|include)\b\s*(?:\{([^}]+)\}|([^\s{}]+))").unwrap()
    });
    INCLUDE.captures_iter(code).map(|found| {
        let name = found.get(1).or_else(|| found.get(2)).unwrap().as_str();
        name.trim().trim_matches(['"', '\''])
    })
}

/// Main file named by a `% !TeX root = main.tex` or `%%% TeX-master: "main"` comment.
pub fn root_directive(text: &str) -> Option<&str> {
    static ROOT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?im)^[ \t]*%+[ \t]*![ \t]*tex[ \t]+root[ \t]*=[ \t]*(.+?)[ \t]*\r?$").unwrap()
    });
    static MASTER: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?im)^[ \t]*%+[ \t]*TeX-master:[ \t]*("[^"\r\n]+"|[^\s]+)"#).unwrap()
    });
    let text = text.trim_start_matches('\u{feff}');
    ROOT.captures(text)
        .or_else(|| MASTER.captures(text))?
        .get(1)
        .map(|m| m.as_str().trim())
        .filter(|s| !matches!(*s, "t" | "nil"))
}

pub fn display_math(name: &str) -> bool {
    matches!(
        name.strip_suffix('*').unwrap_or(name),
        "equation"
            | "align"
            | "alignat"
            | "flalign"
            | "eqnarray"
            | "gather"
            | "multline"
            | "displaymath"
            | "subequations"
            | "cases"
            | "dcases"
            | "rcases"
    )
}

/// Decodes one TeX accent, retaining the number of source characters it occupied.
pub fn accent(mut chars: impl Iterator<Item = char>) -> Option<(char, usize)> {
    if chars.next()? != '\\' {
        return None;
    }
    let command = chars.next()?;
    let (letters, accented) = match command {
        '\'' => ("aeiouyAEIOUY", "áéíóúýÁÉÍÓÚÝ"),
        '\x60' => ("aeiouAEIOU", "àèìòùÀÈÌÒÙ"),
        '^' => ("aeiouAEIOU", "âêîôûÂÊÎÔÛ"),
        '~' => ("anoANO", "ãñõÃÑÕ"),
        '"' => ("aeiouyAEIOUY", "äëïöüÿÄËÏÖÜŸ"),
        'c' => ("csCS", "çşÇŞ"),
        'r' => ("aA", "åÅ"),
        'v' => ("cszCSZ", "čšžČŠŽ"),
        _ => return None,
    };
    let mut i = 2;
    let mut base = chars.next()?;
    if command.is_ascii_alphabetic() && base.is_ascii_alphabetic() {
        return None; // e.g. \chapter
    }
    while matches!(base, ' ' | '\t') {
        i += 1;
        base = chars.next()?;
    }
    if base == '{' {
        base = chars.next()?;
        if chars.next()? != '}' {
            return None;
        }
        i += 2;
    }
    let value = letters
        .chars()
        .zip(accented.chars())
        .find(|&(c, _)| c == base)?
        .1;
    Some((value, i + 1))
}

/// Whether the preamble loads a package, alone or in a list.
pub fn has_package(text: &str, name: &str) -> bool {
    static LOAD: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"\\(?:usepackage|RequirePackage)\s*(?:\[[^\]]*\])?\s*\{([^}]*)\}")
            .unwrap()
    });
    let code = strip_comments(text);
    LOAD.captures_iter(&code)
        .any(|found| found[1].split(',').any(|package| package.trim() == name))
}

/// The byte where a new `\\usepackage` line goes: after the last one, or after
/// the class. `None` when the text has no preamble.
pub fn package_position(text: &str) -> Option<usize> {
    let end = text.find("\\begin{document}").unwrap_or(text.len());
    let preamble = &text[..end];
    let after_line = |at: usize| text[at..].find('\n').map_or(text.len(), |n| at + n + 1);
    let class = preamble.find("\\documentclass")?;
    let last = preamble
        .match_indices("\\usepackage")
        .map(|(at, _)| at)
        .filter(|at| {
            let line = preamble[..*at].rfind('\n').map_or(0, |n| n + 1);
            !preamble[line..*at].contains('%')
        })
        .last();
    // Options may take several lines, up to the closing brace of the name.
    let start = last.unwrap_or(class);
    let close = text[start..].find('}').map_or(start, |n| start + n);
    Some(after_line(close))
}

/// The bytes of the innermost of these environments around a position.
pub fn enclosing(text: &str, at: usize, environments: &[&str]) -> Option<std::ops::Range<usize>> {
    let ranges = environments.iter().filter_map(|name| {
        let (open, close) = (format!("\\begin{{{name}}}"), format!("\\end{{{name}}}"));
        let start = text[..at]
            .rfind(&open)
            .or_else(|| text[at..].starts_with(&open).then_some(at))?;
        let end = start + text[start..].find(&close)? + close.len();
        (at <= end).then_some(start..end)
    });
    ranges.min_by_key(std::ops::Range::len)
}

#[test]
fn packages_are_added_after_the_last_one() {
    let text = "\\documentclass[a4paper]{article}\n\\usepackage[\n utf8]{inputenc}\n% \\usepackage{tikz}\n\\begin{document}ç\\end{document}";
    assert!(has_package(text, "inputenc") && !has_package(text, "tikz"));
    assert!(has_package("\\usepackage{a, booktabs}", "booktabs"));
    let at = package_position(text).unwrap();
    assert!(text[at..].starts_with("% \\usepackage{tikz}"));
    assert_eq!(package_position("texto"), None);
    let text = "é \\begin{table}\\begin{tabular}{l}a\\end{tabular}\\end{table} b";
    let inner = enclosing(text, text.find("}a").unwrap(), &["table", "tabular"]).unwrap();
    assert!(text[inner].starts_with("\\begin{tabular}"));
    assert_eq!(enclosing(text, text.len(), &["table"]), None);
}

#[test]
fn landmarks_skip_comments_and_keep_nested_braces() {
    let text = "% \\section{Não}\n\\section*[curto]{Introdução à \\emph{ação} 🙂}\\label{sec:ação}\nx \\subsection{B";
    assert_eq!(
        landmarks(text),
        [
            (1, Landmark::Section, r"Introdução à \emph{ação} 🙂".into()),
            (1, Landmark::Label, "sec:ação".into()),
            (2, Landmark::Section, "B".into()),
        ]
    );
}
