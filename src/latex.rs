//! The few LaTeX rules that several modules need to agree on.
use regex::Regex;
use std::sync::LazyLock;

/// Environments whose body is text, not LaTeX.
pub(crate) const LITERAL_ENVIRONMENTS: [&str; 7] = [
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
pub(crate) fn url_length(text: &str) -> Option<usize> {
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
pub(crate) fn strip_comments(text: &str) -> String {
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
pub(crate) fn standalone(text: &str) -> bool {
    static CLASS: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\\documentclass\s*(?:\[[^\]]*\]\s*)?\{([^}]+)\}").unwrap());
    CLASS
        .captures(text)
        .is_some_and(|c| c[1].trim() != "subfiles")
}

/// File names given to `\input` and `\include`, in order. Expects code without comments.
pub(crate) fn included_files(code: &str) -> impl Iterator<Item = &str> {
    static INCLUDE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"\\(?:input|include)\b\s*(?:\{([^}]+)\}|([^\s{}]+))").unwrap()
    });
    INCLUDE.captures_iter(code).map(|found| {
        let name = found.get(1).or_else(|| found.get(2)).unwrap().as_str();
        name.trim().trim_matches(['"', '\''])
    })
}

/// Main file named by a `% !TeX root = main.tex` or `%%% TeX-master: "main"` comment.
pub(crate) fn root_directive(text: &str) -> Option<&str> {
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
