use super::context::eval_context;
use crate::format::Format;
use regex::{Captures, Regex};
use ropey::Rope;
use std::{collections::HashMap, ops::Range, sync::LazyLock};

pub(super) struct Definition {
    pub format: Format,
    pub trigger: String,
    pub description: String,
    pub category: String,
    pub body: String,
    pub automatic: bool,
    pub context: String,
    pattern: Option<Regex>,
    line_start: bool,
    boundary: bool,
    parts: Vec<Part>,
}
enum Part {
    Literal(String),
    Visual,
    Capture(usize),
    Field(u32, String),
}

pub(super) struct Expansion {
    pub text: String,
    pub fields: Vec<(u32, Range<usize>)>,
}

// Defaults often contain grouped LaTeX commands. Escaped braces are literal.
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

// Capture values are inserted as literal text. No snippet code is executed.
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

pub(super) fn parse(source: &str) -> Vec<Definition> {
    static HEADER: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r#"^snippet\s+(?:"((?:\\.|[^"\\])+)"|'((?:\\.|[^'\\])+)'|(\S+))\s+"((?:\\.|[^"\\])*)"(?:\s+["']?([A-Za-z!]*)["']?)?\s*$"#
    ).unwrap()
    });
    let mut definitions = Vec::new();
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
        let trigger = (1..=3)
            .find_map(|i| header.get(i))
            .unwrap()
            .as_str()
            .replace("\\\"", "\"");
        let flags = header.get(5).map_or("", |m| m.as_str());
        let pattern = if flags.contains('r') {
            let Ok(regex) = Regex::new(&format!(r"(?:{trigger})\z")) else {
                continue;
            };
            Some(regex)
        } else {
            None
        };
        let body = body.join("\n");
        definitions.push(Definition {
            format: Format::Latex,
            trigger,
            category: category.clone(),
            description: header[4].replace("\\\"", "\""),
            automatic: flags.contains('A'),
            line_start: flags.contains('b'),
            boundary: flags.contains('w') || (!flags.contains('i') && pattern.is_none()),
            pattern,
            context: expression,
            parts: template(&body),
            body,
        });
    }
    definitions
}

impl Definition {
    /// What someone types and what comes out, for the cheatsheet. Patterns
    /// are shown as something they match: `x2` instead of `([A-Za-z])(\\d)`.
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
        // A mark where one goes on typing.
        let mut chars: Vec<char> = result.text.chars().collect();
        for (number, place) in result.fields.iter().rev() {
            if *number > 0 && place.is_empty() {
                chars.insert(place.start, '…');
            }
        }
        let text: String = chars.into_iter().collect();
        (typed.clone(), text)
    }
    pub fn use_body(&mut self, body: &str) {
        self.body = body.to_owned();
        self.parts = template(body);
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
        // Nested matches may only consume the active field. Their boundary
        // conditions still refer to the actual text before that field.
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
        let mut text = String::new();
        let mut fields = vec![];
        let mut pos = start;
        for part in &self.parts {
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
                Part::Field(_, s) => {
                    text.push_str(&s.replace('\n', join).replace("${VISUAL}", visual))
                }
            }
            pos += text[old..].chars().count();
            if let Part::Field(n, _) = part {
                fields.push((*n, from..pos));
            }
        }
        Expansion { text, fields }
    }
}

#[test]
fn samples_show_what_to_type() {
    let all = parse(super::store::DEFAULT);
    let sample = |description: &str| {
        let found = all.iter().find(|d| d.description == description);
        found.unwrap().sample()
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
    assert!(all.iter().all(|d| !d.sample().0.contains("\\d")));
}

#[test]
fn categories_apply_to_following_definitions_but_ignore_body_comments() {
    let snippets = parse(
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
    assert_eq!(snippets[0].category, "");
    assert_eq!(snippets[1].category, "Operators");
    assert_eq!(snippets[1].context, "math()");
    assert_eq!(snippets[1].trigger, "==");
    assert_eq!(snippets[2].category, "Text Formatting");
}

#[test]
fn regex_captures_remain_literal_and_latex_defaults_are_balanced() {
    let definitions = parse(
        r#"context "env(\"align\") && math()"
# Header comments do not clear the context.
snippet "(.*)go" "Insert a captured value" rA
`!p snip.rv = match.group(1)` ^{2} ${1:\mathbf{A}}/$1
endsnippet
snippet "(" "Invalid expression" rA
bad
endsnippet"#,
    );
    assert_eq!(definitions.len(), 1);
    let d = &definitions[0];
    let rope = Rope::from_str("\\begin{align}\n$2go");
    let (start, captures) = d
        .matches("$2go", &rope, rope.line_to_char(1), None)
        .unwrap();
    let expanded = d.render(captures.as_ref(), "", "\n", start);
    assert_eq!(expanded.text, r"$2 ^{2} \mathbf{A}/\mathbf{A}");
    assert_eq!(expanded.fields.len(), 2);
    assert_eq!(expanded.fields[0].1.len(), 10);
}
