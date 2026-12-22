//! The few LaTeX rules that several modules need to agree on.
use regex::Regex;
use std::sync::LazyLock;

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
