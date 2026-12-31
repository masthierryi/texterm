//! Searching and replacing with the patterns of Vim: `/`, `?`, `*`, `#` and `:s`.
//!
//! The idea: a pattern of Vim becomes one of the `regex` crate, which reads the text. What
//! finds nothing as a pattern is looked for as it was typed, and so `/\section` finds the
//! command, although `\s` is a blank. In: what was typed. Out: a position, or the edits.
use super::{DocumentBuffer, Outcome, Range, VimKeyHandler, first_text, motion::last, word_class};
use crate::editor::keymap::adjacent;
use regex::{Captures, Regex, RegexBuilder};

#[derive(Default)]
struct Pattern {
    regex: String,
    /// `\c` ignores the case and `\C` does not.
    case: Option<bool>,
    has_upper: bool,
}

/// `\(a\|b\)\+` becomes `(a|b)+`. After `\v` the same signs count without the backslash.
fn translate(typed: &str) -> Pattern {
    let mut found = Pattern::default();
    let out = &mut found.regex;
    let mut is_very = false;
    // Where `^` is the start of the line, and `*` only a character.
    let mut starts = true;
    let mut rest = typed.chars();
    while let Some(first) = rest.next() {
        let is_escaped = first == '\\';
        let c = match is_escaped {
            true => rest.next().unwrap_or('\\'),
            false => first,
        };
        let is_start = std::mem::replace(&mut starts, false);
        let acts = is_escaped != is_very;
        found.has_upper |= !is_escaped && c.is_uppercase();
        match c {
            'c' | 'C' if is_escaped => (found.case, starts) = (Some(c == 'c'), is_start),
            'v' | 'm' if is_escaped => (is_very, starts) = (c == 'v', is_start),
            '(' | '|' if acts => {
                out.push(c);
                starts = true;
            }
            ')' | '+' if acts => out.push(c),
            '?' | '=' if acts => out.push('?'),
            '<' if acts => out.push_str(r"\b{start}"),
            '>' if acts => out.push_str(r"\b{end}"),
            '{' if acts && let Some((count, after)) = rest.as_str().split_once('}') => {
                let count = count.trim_end_matches('\\');
                let least = count.strip_prefix('-');
                match least.unwrap_or(count) {
                    "" => out.push('*'),
                    count if count.starts_with(',') => *out += &format!("{{0{count}}}"),
                    count => *out += &format!("{{{count}}}"),
                }
                out.push_str(least.map_or("", |_| "?"));
                rest = after.chars();
            }
            '^' if !is_escaped && (is_start || is_very) => {
                out.push('^');
                starts = true;
            }
            '$' if !is_escaped && (is_very || ends_branch(rest.as_str())) => out.push('$'),
            '.' if !is_escaped => out.push('.'),
            '*' if !is_escaped && !is_start => out.push('*'),
            '[' if !is_escaped && let Some((class, after)) = class(rest.as_str()) => {
                *out += &class;
                rest = after.chars();
            }
            'd' | 'D' | 'w' | 'W' | 's' | 'S' | 'n' | 't' | 'r' if is_escaped => {
                out.extend(['\\', c]);
            }
            'a' if is_escaped => out.push_str(r"\p{Alphabetic}"),
            'l' if is_escaped => out.push_str(r"\p{Lowercase}"),
            'u' if is_escaped => out.push_str(r"\p{Uppercase}"),
            'x' if is_escaped => out.push_str("[0-9A-Fa-f]"),
            // The other letters mean nothing here, and `\begin` is the text `\begin`.
            _ if is_escaped && c.is_alphanumeric() => out.extend(['\\', '\\', c]),
            _ => *out += &regex::escape(c.encode_utf8(&mut [0; 4])),
        }
    }
    found
}

fn ends_branch(rest: &str) -> bool {
    rest.is_empty() || rest.starts_with(r"\)") || rest.starts_with(r"\|")
}

/// `a-z]…`, after the `[`: the class for `regex` and what comes after it. `None` without
/// a `]`, when the bracket is only a character.
fn class(rest: &str) -> Option<(String, &str)> {
    let mut class = String::from("[");
    let mut chars = rest.char_indices().peekable();
    if chars.next_if(|(_, c)| *c == '^').is_some() {
        class.push('^');
    }
    let first = chars.peek()?.0;
    while let Some((at, c)) = chars.next() {
        match c {
            ']' if at > first => return Some((class + "]", &rest[at + 1..])),
            '\\' => {
                let next = chars.next_if(|(_, c)| r"]\^-nrt".contains(*c));
                class.extend(['\\', next.map_or('\\', |(_, c)| c)]);
            }
            '[' | ']' | '&' | '~' => class.extend(['\\', c]),
            c => class.push(c),
        }
    }
    None
}

/// What one match becomes: `&` is all of it and `\1` its first group.
fn replacement(typed: &str, found: &Captures<'_>, newline: &str) -> String {
    let group = |n: usize| found.get(n).map_or("", |group| group.as_str());
    let mut out = String::new();
    let mut rest = typed.chars();
    while let Some(c) = rest.next() {
        match c {
            '&' => out += group(0),
            '\\' => match rest.next() {
                Some('r' | 'n') => out += newline,
                Some('t') => out.push('\t'),
                Some(c) if c.is_ascii_digit() => out += group(c as usize - '0' as usize),
                Some(c) if c.is_alphabetic() => out.extend(['\\', c]),
                c => out.push(c.unwrap_or('\\')),
            },
            c => out.push(c),
        }
    }
    out
}

/// The last line with text: what ends in a line break has none after it.
pub(super) fn last_line(b: &DocumentBuffer) -> usize {
    let last = b.rope().len_lines() - 1;
    last - usize::from(last > 0 && b.rope().line(last).len_chars() == 0)
}

/// The line that `42`, `.` or `$` names.
pub(super) fn address(b: &DocumentBuffer, text: &str) -> Option<usize> {
    match text.trim() {
        "." => Some(b.line()),
        "$" => Some(last_line(b)),
        number => {
            Some(number.parse::<usize>().ok()?.saturating_sub(1)).map(|n| n.min(last_line(b)))
        }
    }
}

/// The lines before the `s`: `%`, `2,5`, `.,$`, or the selected ones when nothing is said.
fn lines(b: &DocumentBuffer, range: &str) -> Option<(usize, usize)> {
    let (first, last) = match range.trim() {
        "" => {
            let chosen = b.selected();
            let line = |at| b.rope().char_to_line(at);
            (line(chosen.start), line(chosen.end))
        }
        "%" => (0, last_line(b)),
        range => {
            let (first, last) = range.split_once(',').unwrap_or((range, range));
            (address(b, first)?, address(b, last)?)
        }
    };
    Some((first.min(last), first.max(last)))
}

impl VimKeyHandler {
    /// What finds `typed` in this text, if anything does.
    fn finder(&self, typed: &str, text: &str) -> Option<Regex> {
        let pattern = translate(typed);
        if pattern.regex.is_empty() {
            return None;
        }
        let ignores = self.ignorecase && !(self.smartcase && pattern.has_upper);
        let build = |regex: &str| {
            RegexBuilder::new(regex)
                .case_insensitive(pattern.case.unwrap_or(ignores))
                .multi_line(true)
                .crlf(true)
                .build()
                .ok()
                .filter(|regex| regex.is_match(text))
        };
        let literal = typed.replace(r"\c", "").replace(r"\C", "");
        build(&pattern.regex).or_else(|| build(&regex::escape(&literal)))
    }

    /// The next occurrence from the cursor on, going around the document.
    pub(super) fn search(&self, b: &DocumentBuffer, typed: &str, forward: bool) -> Option<usize> {
        let rope = b.rope();
        let text = rope.to_string();
        let finder = self.finder(typed, &text)?;
        let found = if forward {
            let next = rope.char_to_byte(adjacent(b, b.cursor, true));
            finder.find_at(&text, next).or_else(|| finder.find(&text))
        } else {
            let at = rope.char_to_byte(b.cursor);
            let before = finder.find_iter(&text).take_while(|m| m.start() < at);
            before.last().or_else(|| finder.find_iter(&text).last())
        }?;
        Some(rope.byte_to_char(found.start()))
    }

    /// `*` and `#`: takes the word under the cursor, or the next of the line, as the search.
    pub(super) fn take_word(&mut self, b: &mut DocumentBuffer, extend: bool) -> bool {
        let line = b.rope().line_to_char(b.line())..b.line_end(b.line());
        let is_word = |at: &usize| word_class(b.rope().char(*at)) == 1;
        // `$` leaves the cursor after the last character.
        let from = b.cursor.min(last(b));
        let Some(inside) = (from..line.end).find(is_word) else {
            return false;
        };
        let before = (line.start..inside).rev().take_while(is_word).count();
        let after = (inside..line.end).take_while(is_word).count();
        let word = b.rope().slice(inside - before..inside + after);
        self.last_search = format!(r"\<{word}\>");
        b.move_to(inside - before, extend);
        true
    }

    /// `:s/a/b/`, with its lines and flags. `None` when it is another command.
    pub(super) fn substitute(&mut self, b: &mut DocumentBuffer, command: &str) -> Option<Outcome> {
        let at = command.find(|c: char| c.is_ascii_alphabetic())?;
        let (range, rest) = command.split_at(at);
        let rest = rest.strip_prefix("substitute").or(rest.strip_prefix('s'))?;
        let is_mark = |c: &char| c.is_ascii_punctuation() && !r#""|\"#.contains(*c);
        let mark = rest.chars().next().filter(is_mark)?;
        let mut fields = vec![String::new()];
        let mut chars = rest[1..].chars();
        while let Some(c) = chars.next() {
            if c == mark && fields.len() < 3 {
                fields.push(String::new());
                continue;
            }
            let field = fields.last_mut().unwrap();
            match c {
                '\\' => match chars.next() {
                    Some(c) if c == mark => field.push(c),
                    c => field.extend(std::iter::once('\\').chain(c)),
                },
                c => field.push(c),
            }
        }
        fields.resize(3, String::new());
        let (mut is_whole, mut case) = (false, "");
        for flag in fields[2].trim().chars() {
            match flag {
                'g' => is_whole = true,
                'i' => case = r"\c",
                'I' => case = r"\C",
                _ => return None,
            }
        }
        let (first, last) = lines(b, range)?;
        if !fields[0].is_empty() {
            self.last_search = std::mem::take(&mut fields[0]);
        }
        Some(self.replace_lines(b, first..last, &fields[1], is_whole, case))
    }

    /// Changes the first match of each line, or all of them. `lines` includes its end.
    fn replace_lines(
        &self,
        b: &mut DocumentBuffer,
        lines: Range<usize>,
        by: &str,
        is_whole: bool,
        case: &str,
    ) -> Outcome {
        let start = b.rope().line_to_char(lines.start);
        let part = b.rope().slice(start..b.line_end(lines.end));
        let text = part.to_string();
        let Some(finder) = self.finder(&format!("{}{case}", self.last_search), &text) else {
            return Outcome::SearchMiss(self.last_search.clone());
        };
        let mut done = None;
        let mut edits = vec![];
        for found in finder.captures_iter(&text) {
            let place = found.get(0).unwrap().range();
            let line = part.byte_to_line(place.start);
            if is_whole || done != Some(line) {
                let place =
                    start + part.byte_to_char(place.start)..start + part.byte_to_char(place.end);
                edits.push((place, replacement(by, &found, b.newline())));
            }
            done = Some(line);
        }
        let last = lines.start + done.unwrap_or(0);
        edits.retain(|(place, text)| !place.is_empty() || !text.is_empty());
        let after = b.rope().len_lines() - last;
        // From the end, so that the places stay right, and with one step to undo.
        for (i, (place, text)) in edits.into_iter().rev().enumerate() {
            match i {
                0 => b.replace(place, &text),
                _ => b.edit(place, &text),
            }
        }
        // The lines after the last match are the same, however many were made before.
        let line = b.rope().len_lines().saturating_sub(after);
        b.move_to(first_text(b, line), false);
        Outcome::Handled
    }
}

#[test]
fn patterns_of_vim_and_their_literal_text() {
    let vim = VimKeyHandler::default();
    for (typed, text, expected) in [
        (r"a\+", "b caat", Some("aa")),
        ("a+", "aa a+", Some("a+")),
        (r"\(um\|dois\)$", "um dois\r\ntrês", Some("dois")),
        (r"\v(um|dois)s?>", "umx ums", Some("ums")),
        (r"\<ção\>", "ação ção", Some("ção")),
        (r"^\s*\\item", "a\n  \\item", Some("  \\item")),
        (r"[^a-c ]\{2}", "abc xyz", Some("xy")),
        (r"x.\{-}y", "xaayby", Some("xaay")),
        (r"*a", "b*a", Some("*a")),
        // As it was typed, when it finds nothing as a pattern.
        (r"\section", r"\section{ação}", Some(r"\section")),
        (r"\begin{a}", r"\begin{a}", Some(r"\begin{a}")),
        ("$x$", "a $x$ b", Some("$x$")),
        ("[a", "x[a", Some("[a")),
        (r"\(", r"f\(x\)", Some(r"\(")),
        (r"É\c", "é", Some("é")),
        ("É", "é", None),
        (r"\c", "a", None),
        ("", "a", None),
        ("\\", "a\\b", Some("\\")),
    ] {
        let finder = vim.finder(typed, text);
        let found = finder.as_ref().and_then(|finder| finder.find(text));
        assert_eq!(found.map(|found| found.as_str()), expected, "{typed}");
    }
}
