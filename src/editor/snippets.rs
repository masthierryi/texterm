use regex::Regex;
use std::{collections::BTreeMap, ops::Range, sync::LazyLock};

use super::buffer::{BufferKind, DocumentBuffer};

static HEADER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"^snippet\s+(?:"([^"]+)"|(\S+))\s+"(?:\\.|[^"\\])*"(?:\s+(\S+))?\s*$"#)
        .expect("Valid snippet header pattern")
});
static PLACEHOLDER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\$(?:(\d+)|\{(\d+)(?::([^}]*))?\}|\{(VISUAL)\})").expect("Valid tabstop pattern")
});
static CONTEXT_TOKEN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\\(begin|end)\s*\{([^{}]+)\}|\\([()\[\]])|\\[^\r\n]|(\$\$|\$)|(%[^\r\n]*)")
        .expect("Valid snippet context token pattern")
});

#[derive(Default)]
pub struct Snippets {
    definitions: Vec<Snippet>,
}

struct Snippet {
    name: String,
    description: String,
    trigger: Regex,
    flags: String,
    context: String,
    body: String,
}

pub struct Tabstops {
    previous: Vec<Range<usize>>,
    remaining: std::collections::VecDeque<Range<usize>>,
    active: Range<usize>,
    length: usize,
}

impl Snippets {
    pub fn reference(&self) -> impl Iterator<Item = (&str, &str, &str, bool)> {
        self.definitions.iter().map(|d| {
            (
                d.name.as_str(),
                d.description.as_str(),
                d.body.as_str(),
                d.flags.contains('A'),
            )
        })
    }
    pub fn parse(source: &str) -> Self {
        let mut definitions = Vec::new();
        let mut context = String::new();
        let mut lines = source.lines();
        while let Some(line) = lines.next() {
            if let Some(expression) = line.trim().strip_prefix("context ") {
                context = expression.trim_matches([' ', '"']).into();
                continue;
            }
            let Some(header) = HEADER.captures(line.trim()) else {
                continue;
            };
            let expression = std::mem::take(&mut context);
            let trigger = header
                .get(1)
                .or_else(|| header.get(2))
                .expect("The trigger is present")
                .as_str();
            let flags = header.get(3).map_or("", |flags| flags.as_str());
            let mut body = Vec::new();
            let mut ended = false;
            for line in lines.by_ref() {
                if line.trim() == "endsnippet" {
                    ended = true;
                    break;
                }
                body.push(line);
            }
            let trigger = if flags.contains('r') {
                trigger.to_owned()
            } else {
                regex::escape(trigger)
            };
            if ended && let Ok(trigger) = Regex::new(&format!(r"(?:{trigger})\z")) {
                definitions.push(Snippet {
                    name: header
                        .get(1)
                        .or_else(|| header.get(2))
                        .unwrap()
                        .as_str()
                        .into(),
                    description: line.trim()
                        [header.get(1).or_else(|| header.get(2)).unwrap().end()..]
                        .trim_start_matches('"')
                        .trim_start()
                        .trim_start_matches('"')
                        .split('"')
                        .next()
                        .unwrap_or_default()
                        .into(),
                    trigger,
                    flags: flags.into(),
                    context: expression,
                    body: body.join("\n"),
                });
            }
        }
        Self { definitions }
    }

    pub fn expand(&self, buffer: &mut DocumentBuffer, automatic: bool) -> Option<Tabstops> {
        if buffer.kind != BufferKind::Tex {
            return None;
        }
        let selection = buffer.selected();
        let line = buffer.rope.char_to_line(selection.start);
        let start = buffer.rope.line_to_char(line);
        let prefix = buffer.rope.slice(start..selection.start).to_string();
        let (snippet, matched) = self.definitions.iter().rev().find_map(|snippet| {
            if automatic && !snippet.flags.contains('A') {
                return None;
            }
            let matched = snippet
                .trigger
                .find(&prefix)
                .filter(|matched| !matched.is_empty())?;
            if !snippet.matches_context(
                buffer,
                start + prefix[..matched.start()].chars().count(),
                &prefix[..matched.start()],
            ) {
                return None;
            }
            Some((snippet, matched))
        })?;
        let start = start + prefix[..matched.start()].chars().count();
        let indent = &prefix[..prefix.len() - prefix.trim_start_matches([' ', '\t']).len()];
        let join = format!("{}{indent}", buffer.newline());
        let body = snippet.body.replace('\n', &join);
        let visual = buffer.rope.slice(selection.clone()).to_string();
        let mut text = String::new();
        let mut stops = BTreeMap::new();
        let mut tail = 0;
        for captures in PLACEHOLDER.captures_iter(&body) {
            let token = captures.get(0).expect("The placeholder is present");
            text.push_str(&body[tail..token.start()]);
            tail = token.end();
            if captures.get(4).is_some() {
                text.push_str(&visual);
            } else {
                let number = captures
                    .get(1)
                    .or_else(|| captures.get(2))
                    .and_then(|number| number.as_str().parse::<u32>().ok());
                let from = start + text.chars().count();
                text.push_str(captures.get(3).map_or("", |value| value.as_str()));
                if let Some(number) = number {
                    stops
                        .entry(if number == 0 { u32::MAX } else { number })
                        .or_insert(from..start + text.chars().count());
                }
            }
        }
        text.push_str(&body[tail..]);
        let end = start + text.chars().count();
        stops.entry(u32::MAX).or_insert(end..end);
        buffer.replace(start..selection.end, &text);
        let mut remaining: std::collections::VecDeque<_> = stops.into_values().collect();
        let active = remaining.pop_front().expect("The final tabstop is present");
        select(buffer, &active);
        Some(Tabstops {
            previous: Vec::new(),
            remaining,
            active,
            length: buffer.len(),
        })
    }
}

impl Snippet {
    fn matches_context(&self, buffer: &DocumentBuffer, position: usize, preceding: &str) -> bool {
        if self.flags.contains('b') && !preceding.trim().is_empty() {
            return false;
        }
        if (self.flags.contains('w') || !self.flags.contains('i') && !self.flags.contains('r'))
            && preceding
                .chars()
                .next_back()
                .is_some_and(|character| character.is_alphanumeric() || character == '_')
        {
            return false;
        }
        if self.context.is_empty() {
            return true;
        }
        let text = buffer.rope.slice(..position).to_string();
        let mut environment = Vec::new();
        let mut math = None;
        for token in CONTEXT_TOKEN.captures_iter(&text) {
            if let Some(command) = token.get(1) {
                if command.as_str() == "begin" {
                    environment.push(token.get(2).expect("The environment is present").as_str());
                } else if let Some(index) = environment.iter().rposition(|&name| name == &token[2])
                {
                    environment.truncate(index);
                }
            } else if let Some(delimiter) = token.get(3).or_else(|| token.get(4)) {
                match delimiter.as_str() {
                    "(" => math = Some(")"),
                    "[" => math = Some("]"),
                    close if math == Some(close) => math = None,
                    open @ ("$" | "$$") if math.is_none() => math = Some(open),
                    _ => {}
                }
            }
        }
        if self.context == "math()" {
            math.is_some()
                || environment.iter().any(|name| {
                    matches!(
                        *name,
                        "math" | "displaymath" | "equation" | "equation*" | "align" | "align*"
                    )
                })
        } else if let Some(name) = self
            .context
            .strip_prefix("env(")
            .and_then(|expression| expression.strip_suffix(')'))
        {
            environment.contains(&name.trim().trim_matches(['\'', '"']))
        } else {
            false
        }
    }
}

impl Tabstops {
    pub fn start(
        buffer: &mut DocumentBuffer,
        active: Range<usize>,
        remaining: Vec<Range<usize>>,
    ) -> Self {
        select(buffer, &active);
        Self {
            active,
            previous: Vec::new(),
            remaining: remaining.into(),
            length: buffer.len(),
        }
    }

    pub fn advance(&mut self, buffer: &mut DocumentBuffer) -> bool {
        self.navigate(buffer, false)
    }
    pub fn navigate(&mut self, buffer: &mut DocumentBuffer, back: bool) -> bool {
        let offset = buffer.len() as isize - self.length as isize;
        let end = self.active.end.saturating_add_signed(offset);
        let selection = buffer.selected();
        if selection.start < self.active.start || selection.end > end {
            return false;
        }
        if back && self.previous.is_empty() {
            select(buffer, &(self.active.start..end));
            return true;
        }
        let Some(mut next) = (if back {
            self.previous.pop()
        } else {
            self.remaining.pop_front()
        }) else {
            return false;
        };
        for stop in std::iter::once(&mut next)
            .chain(&mut self.remaining)
            .chain(&mut self.previous)
        {
            if stop.start >= self.active.end {
                stop.start = stop.start.saturating_add_signed(offset);
                stop.end = stop.end.saturating_add_signed(offset);
            }
        }
        let old = self.active.start..end;
        if back {
            self.remaining.push_front(old)
        } else {
            self.previous.push(old)
        }
        select(buffer, &next);
        self.active = next;
        self.length = buffer.len();
        true
    }

    pub fn finished(&self) -> bool {
        self.remaining.is_empty()
    }
}

fn select(buffer: &mut DocumentBuffer, range: &Range<usize>) {
    buffer.move_to(range.start, false);
    buffer.move_to(range.end, !range.is_empty());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::Strings;

    #[test]
    fn expanded_tabstops_follow_edits_in_crlf_documents() {
        let snippets = Snippets::parse(&Strings::default().snippet_template);
        let mut buffer = DocumentBuffer::new(None, BufferKind::Tex, "Text\r\n  sec");
        buffer.move_to(buffer.len(), false);
        let mut stops = snippets.expand(&mut buffer, false).unwrap();
        assert_eq!(buffer.rope.slice(buffer.selected()).to_string(), "Title");
        buffer.insert("Longer title", 4);
        assert!(stops.advance(&mut buffer));
        assert!(stops.finished());
        assert!(stops.navigate(&mut buffer, true));
        assert_eq!(
            buffer.rope.slice(buffer.selected()).to_string(),
            "Longer title"
        );
        assert!(stops.advance(&mut buffer));
        assert_eq!(buffer.cursor, buffer.len());
        assert_eq!(
            buffer.rope.to_string(),
            "Text\r\n  \\section{Longer title}\r\n  "
        );
    }
}
