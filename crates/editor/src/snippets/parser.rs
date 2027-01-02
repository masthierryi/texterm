//! A snippet: what is typed, where it is valid and what appears. Here it is read, from
//! TOML or from a file of UltiSnips, and compared with what is before the cursor. No
//! snippet code is executed: what a regular expression captures enters as text.
use super::context::eval_context;
use crate::format::Format;
use regex::{Captures, Regex};
use ropey::Rope;
use std::{collections::HashMap, ops::Range, sync::LazyLock};

/// A line of the TOML.
#[derive(Default)]
pub(super) struct Entry {
    pub on: String,
    pub to: String,
    pub about: String,
    pub options: String,
    pub when: String,
}
impl Entry {
    /// Nothing when `on` or `to` is missing, or when there is an unknown name.
    pub fn read(table: &toml_edit::InlineTable) -> Option<Self> {
        let mut entry = Self::default();
        for (key, value) in table {
            let field = match key {
                "on" => &mut entry.on,
                "to" => &mut entry.to,
                "about" => &mut entry.about,
                "options" => &mut entry.options,
                "when" => &mut entry.when,
                _ => return None,
            };
            value.as_str()?.clone_into(field);
        }
        (!entry.on.is_empty() && table.contains_key("to")).then_some(entry)
    }
}

pub(super) struct Definition {
    pub format: Format,
    pub trigger: String,
    pub description: String,
    pub category: String,
    pub body: String,
    pub automatic: bool,
    pub context: String,
    pattern: Option<Regex>,
    pub line_start: bool,
    pub boundary: bool,
    parts: Vec<Part>,
}
enum Part {
    Literal(String),
    Visual,
    Capture(usize),
    Field(u32, String),
}

pub struct Expansion {
    pub text: String,
    pub fields: Vec<(u32, Range<usize>)>,
}

/// Expands a template using the same fields and mirrors as typed snippets.
pub fn render_template(body: &str, start: usize) -> Expansion {
    render_parts(&template(body), None, "", "\n", start)
}

// The factory values usually have commands with groups. A brace with a backslash is a
// letter.
fn default_value(source: &str) -> Option<&str> {
    let mut depth = 0;
    let mut escaped = false;
    for (i, c) in source.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match c {
            '\\' => escaped = true,
            '{' => depth += 1,
            '}' if depth == 0 => return Some(&source[..i]),
            '}' => depth -= 1,
            _ => {}
        }
    }
    None
}

// What was captured enters as literal text. No snippet code is executed.
fn template(body: &str) -> Vec<Part> {
    static TOKEN: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r"\$(?:(\d+)|\{(\d+)(?::([^}]*))?\}|\{(VISUAL)\})|`!p\s+snip\.rv\s*=\s*match\.group\((\d+)\)\s*`"
    ).unwrap()
    });
    let mut parts = Vec::new();
    let mut defaults = HashMap::new();
    let mut end = 0;
    for cap in TOKEN.captures_iter(body) {
        let token = cap.get(0).unwrap();
        if token.start() < end {
            continue;
        }
        if token.start() > end {
            parts.push(Part::Literal(body[end..token.start()].into()));
        }
        end = token.end();
        if cap.get(4).is_some() {
            parts.push(Part::Visual);
        } else if let Some(group) = cap.get(5).and_then(|m| m.as_str().parse().ok()) {
            parts.push(Part::Capture(group));
        } else if let Some(n) = cap
            .get(1)
            .or_else(|| cap.get(2))
            .and_then(|m| m.as_str().parse().ok())
        {
            if let Some(value) = cap.get(3) {
                let Some(default) = default_value(&body[value.start()..]) else {
                    parts.push(Part::Literal(token.as_str().into()));
                    continue;
                };
                end = value.start() + default.len() + 1;
                defaults.entry(n).or_insert(default);
            }
            parts.push(Part::Field(n, String::new()));
        } else {
            parts.push(Part::Literal(token.as_str().into()));
        }
    }
    if end < body.len() {
        parts.push(Part::Literal(body[end..].into()));
    }
    for part in &mut parts {
        if let Part::Field(n, value) = part
            && let Some(default) = defaults.get(n)
        {
            *value = default.to_string();
        }
    }
    parts
}

/// The snippets of a file of UltiSnips, with the category of each.
pub(super) fn ultisnips(source: &str) -> Vec<(String, Entry)> {
    static HEADER: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r#"^snippet\s+(?:"((?:\\.|[^"\\])+)"|'((?:\\.|[^'\\])+)'|(\S+))\s+"((?:\\.|[^"\\])*)"(?:\s+["']?([A-Za-z!]*)["']?)?\s*$"#
    ).unwrap()
    });
    let mut entries = Vec::new();
    let mut context = String::new();
    let mut category = String::new();
    let mut lines = source.trim_start_matches('\u{feff}').lines();
    while let Some(line) = lines.next() {
        let line = line.trim();
        if let Some(comment) = line.strip_prefix('#') {
            let header = comment.trim_start();
            if let Some(name) = header
                .strip_prefix("Category:")
                .or_else(|| {
                    comment
                        .strip_prefix('#')
                        .map(|heading| heading.trim_start_matches('#'))
                })
                .or_else(|| {
                    header
                        .strip_prefix("---")
                        .and_then(|heading| heading.strip_suffix("---"))
                })
            {
                category = name.trim().into();
            }
            continue;
        }
        if line.is_empty() {
            continue;
        }
        if let Some(expr) = line
            .strip_prefix("context")
            .filter(|s| s.starts_with(char::is_whitespace))
        {
            let expr = expr.trim();
            context = expr
                .strip_prefix('"')
                .and_then(|s| s.strip_suffix('"'))
                .unwrap_or(expr)
                .replace("\\\"", "\"");
            continue;
        }
        let expression = std::mem::take(&mut context);
        let Some(header) = HEADER.captures(line) else {
            continue;
        };
        let mut body = Vec::new();
        let mut ended = false;
        for line in lines.by_ref() {
            if line.trim() == "endsnippet" {
                ended = true;
                break;
            }
            body.push(line);
        }
        if !ended {
            break;
        }
        let on = (1..=3).find_map(|i| header.get(i)).unwrap().as_str();
        let entry = Entry {
            on: on.replace("\\\"", "\""),
            to: body.join("\n"),
            about: header[4].replace("\\\"", "\""),
            options: header.get(5).map_or("", |m| m.as_str()).to_owned(),
            when: expression,
        };
        entries.push((category.clone(), entry));
    }
    entries
}

impl Definition {
    pub fn new(format: Format, category: &str, entry: Entry) -> Result<Self, String> {
        let has = |option: char| entry.options.contains(option);
        let pattern = has('r')
            .then(|| Regex::new(&format!(r"(?:{})\z", entry.on)))
            .transpose()
            .map_err(|error| error.to_string())?;
        Ok(Self {
            format,
            category: category.to_owned(),
            automatic: has('A'),
            line_start: has('b'),
            boundary: has('w') || !has('i') && pattern.is_none(),
            pattern,
            parts: template(&entry.to),
            trigger: entry.on,
            description: entry.about,
            context: entry.when,
            body: entry.to,
        })
    }

    /// What is typed and what comes out, for the sheet. A pattern is shown as something
    /// that matches it: `x2` instead of `([A-Za-z])(\\d)`.
    pub fn sample(&self) -> (String, String) {
        let mut typed = self.trigger.clone();
        let mut groups = None;
        if let Some(pattern) = &self.pattern {
            for (piece, sample) in [
                ("([A-Za-z])", "x"),
                ("([a-zA-Z])", "x"),
                ("(\\d\\d)", "12"),
                ("(\\d)", "2"),
            ] {
                typed = typed.replace(piece, sample);
            }
            let is_whole = |text: &&str| pattern.find(text).is_some_and(|m| m.start() == 0);
            let known = [typed.as_str(), "x^2/", "x2", "x"];
            let Some(found) = known.into_iter().find(is_whole).map(str::to_owned) else {
                return (typed, self.body.clone());
            };
            typed = found;
            groups = pattern.captures(&typed);
        }
        let result = self.render(groups.as_ref(), "", "\n", 0);
        // A mark of where to go on typing.
        let mut chars: Vec<char> = result.text.chars().collect();
        for (number, place) in result.fields.iter().rev() {
            if *number > 0 && place.is_empty() {
                chars.insert(place.start, '…');
            }
        }
        let text: String = chars.into_iter().collect();
        (typed.clone(), text)
    }
    pub fn matches<'a>(
        &self,
        prefix: &'a str,
        rope: &Rope,
        line_start: usize,
        // What the context reads when the document is not LaTeX.
        other: Option<&Rope>,
    ) -> Option<(usize, Option<Captures<'a>>)> {
        let (before, groups) = if let Some(pattern) = &self.pattern {
            let c = pattern.captures(prefix)?;
            (&prefix[..c.get(0)?.start()], Some(c))
        } else {
            (prefix.strip_suffix(&self.trigger)?, None)
        };
        if before.len() == prefix.len() {
            return None;
        }
        // A nested trigger may only use the active field. The border conditions still
        // look at the text before it.
        let start = line_start + before.chars().count();
        if self.boundary
            && start > 0
            && matches!(rope.char(start-1),c if c.is_alphanumeric()||c=='_')
        {
            return None;
        }
        if self.line_start {
            let line = rope.line_to_char(rope.char_to_line(start));
            if rope.slice(line..start).chars().any(|c| !c.is_whitespace()) {
                return None;
            }
        }
        let (rope, place) = other.map_or((rope, start), |other| (other, other.len_chars()));
        eval_context(&self.context, rope, place).then_some((start, groups))
    }
    pub fn render(
        &self,
        groups: Option<&Captures<'_>>,
        visual: &str,
        join: &str,
        start: usize,
    ) -> Expansion {
        render_parts(&self.parts, groups, visual, join, start)
    }
}

fn render_parts(
    parts: &[Part],
    groups: Option<&Captures<'_>>,
    visual: &str,
    join: &str,
    start: usize,
) -> Expansion {
    let mut text = String::new();
    let mut fields = vec![];
    let mut pos = start;
    for part in parts {
        let from = pos;
        let old = text.len();
        match part {
            Part::Literal(s) => text.push_str(&s.replace('\n', join)),
            Part::Visual => text.push_str(visual),
            Part::Capture(n) => {
                if let Some(m) = groups.and_then(|c| c.get(*n)) {
                    text.push_str(m.as_str());
                }
            }
            Part::Field(_, s) => text.push_str(&s.replace('\n', join).replace("${VISUAL}", visual)),
        }
        pos += text[old..].chars().count();
        if let Part::Field(n, _) = part {
            fields.push((*n, from..pos));
        }
    }
    Expansion { text, fields }
}

#[test]
fn samples_show_what_to_type() {
    let all = super::store::SnippetStore::shipped();
    let sample = |description: &str| {
        let found = all.reference().find(|d| d.description == description);
        let found = found.unwrap();
        (found.typed, found.result)
    };
    let pair = |a: &str, b: &str| (a.to_owned(), b.to_owned());
    assert_eq!(sample("Single digit subscript"), pair("x2", "x_2"));
    assert_eq!(
        sample("Hat over preceding letter"),
        pair("xhat", "\\hat{x}")
    );
    assert_eq!(sample("Fraction"), pair("//", "\\frac{…}{…}"));
    assert_eq!(sample("Fraction with preceding numerator").0, "x^2/");
    // No pattern is left for the reader to decipher.
    assert!(all.reference().all(|d| !d.typed.contains("\\d")));
}

#[test]
fn categories_apply_to_following_definitions_but_ignore_body_comments() {
    let snippets = ultisnips(
        r#"
# Introductory prose
snippet a "First"
# Category: Inside a body
endsnippet
# Category: Operators
context "math()"
snippet == "Equality" iA
=
endsnippet
## Text Formatting
snippet bf "Bold"
\textbf{$1}
endsnippet
"#,
    );
    assert_eq!(snippets[0].0, "");
    assert_eq!(snippets[1].0, "Operators");
    assert_eq!(snippets[1].1.when, "math()");
    assert_eq!(snippets[1].1.on, "==");
    assert_eq!(snippets[2].0, "Text Formatting");
}

#[test]
fn regex_captures_remain_literal_and_latex_defaults_are_balanced() {
    let mut entries = ultisnips(
        r#"context "env(\"align\") && math()"
# Header comments do not clear the context.
snippet "(.*)go" "Insert a captured value" rA
`!p snip.rv = match.group(1)` ^{2} ${1:\mathbf{A}}/$1
endsnippet"#,
    );
    let d = Definition::new(Format::Latex, "", entries.remove(0).1).unwrap();
    let rope = Rope::from_str("\\begin{align}\n$2go");
    let (start, captures) = d
        .matches("$2go", &rope, rope.line_to_char(1), None)
        .unwrap();
    let expanded = d.render(captures.as_ref(), "", "\n", start);
    assert_eq!(expanded.text, r"$2 ^{2} \mathbf{A}/\mathbf{A}");
    assert_eq!(expanded.fields.len(), 2);
    assert_eq!(expanded.fields[0].1.len(), 10);
}
