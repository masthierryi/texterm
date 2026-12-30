//! Says whether the cursor is in a formula, in an environment or in a comment.
//!
//! It is what makes `ff` become `\frac` in a formula and stay `ff` in a text. The idea:
//! to read from the beginning of the document to the cursor with a stack of environments,
//! one line at a time and without copying the text. In: the text and the cursor. Out: the
//! context.
use crate::latex::display_math;
use regex::Regex;
use ropey::Rope;
use std::sync::LazyLock;

fn matrix(name: &str) -> bool {
    matches!(
        name,
        "matrix" | "pmatrix" | "bmatrix" | "vmatrix" | "Bmatrix" | "Vmatrix" | "array"
    )
}

#[derive(Default)]
struct Context {
    environments: Vec<String>,
    math: bool,
    comment: bool,
}
impl Context {
    fn at(rope: &Rope, cursor: usize) -> Self {
        static TOKENS: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(
            r"\\(begin|end)\s*\{([^{}%\r\n]+)\}|\\(?:text|mbox)\s*\{|\\[()\[\]]|\\[^\r\n]|\$\$?|[%][^\r\n]*|[{}]").unwrap()
        });
        let mut state = Self::default();
        let mut groups = Vec::new();
        let mut delimiters = Vec::new();
        let mut env_modes = Vec::new();
        // Reads line by line, without copying the whole beginning of the document.
        for line in rope.slice(..cursor.min(rope.len_chars())).lines() {
            state.comment = false;
            let text = std::borrow::Cow::from(line);
            let mut at = 0;
            while let Some(token) = TOKENS.captures_at(&text, at) {
                let m = token.get(0).unwrap();
                if let Some(n) = crate::latex::url_length(&text[m.start()..]) {
                    at = m.start() + n;
                    continue;
                }
                at = m.end();
                let raw = m.as_str();
                if let Some(name) = token.get(2) {
                    let name = name.as_str().trim();
                    if &token[1] == "begin" {
                        state.environments.push(name.into());
                        env_modes.push(state.math);
                        state.math |=
                            matrix(name) || display_math(name) || matches!(name, "math" | "split");
                    } else if let Some(i) = state.environments.iter().rposition(|n| n == name) {
                        state.math = env_modes[i];
                        env_modes.truncate(i);
                        state.environments.truncate(i);
                    }
                } else if raw.starts_with('%') {
                    state.comment = !text.ends_with(['\n', '\r']);
                    break;
                } else if raw == "{" || (raw.len() > 2 && raw.ends_with('{')) {
                    groups.push(state.math);
                    if raw != "{" {
                        state.math = false;
                    }
                } else if raw == "}" {
                    if let Some(previous) = groups.pop() {
                        state.math = previous;
                    }
                } else if matches!(raw, "$" | "$$" | r"\(" | r"\[" | r"\)" | r"\]") {
                    if state.math && delimiters.last().is_some_and(|(end, _)| *end == raw) {
                        state.math = delimiters.pop().unwrap().1;
                    } else if !matches!(raw, r"\)" | r"\]") {
                        let close = match raw {
                            r"\(" => r"\)",
                            r"\[" => r"\]",
                            "$$" => "$$",
                            _ => "$",
                        };
                        delimiters.push((close, state.math));
                        state.math = true;
                    }
                }
            }
        }
        state
    }
}
struct Expression<'a> {
    rest: &'a str,
    state: &'a Context,
}
impl Expression<'_> {
    fn take(&mut self, token: &str) -> bool {
        if let Some(tail) = self.rest.trim_start().strip_prefix(token) {
            if token.starts_with(char::is_alphabetic)
                && tail.starts_with(|c: char| c.is_alphanumeric() || c == '_')
            {
                return false;
            }
            self.rest = tail;
            true
        } else {
            false
        }
    }
    fn or(&mut self, depth: usize) -> Option<bool> {
        let mut result = self.and(depth)?;
        while self.take("||") || self.take("or") {
            result |= self.and(depth)?;
        }
        Some(result)
    }
    fn and(&mut self, depth: usize) -> Option<bool> {
        let mut result = self.unary(depth)?;
        while self.take("&&") || self.take("and") {
            result &= self.unary(depth)?;
        }
        Some(result)
    }
    fn unary(&mut self, depth: usize) -> Option<bool> {
        if depth > 64 {
            return None;
        }
        if self.take("!") || self.take("not") {
            return Some(!self.unary(depth + 1)?);
        }
        if self.take("(") {
            let result = self.or(depth + 1)?;
            return self.take(")").then_some(result);
        }
        let (name, tail) = self.rest.trim_start().split_once('(')?;
        self.rest = tail.trim_start();
        let result = match name.trim_end() {
            "text" => !self.state.math && !self.state.comment,
            "math" => self.state.math,
            "comment" => self.state.comment,
            "tabular" => self.state.environments.iter().any(|s| {
                matrix(s)
                    || matches!(
                        s.as_str(),
                        "tabular" | "tabular*" | "tabularx" | "longtable"
                    )
            }),
            "env" => {
                let quote = self
                    .rest
                    .chars()
                    .next()
                    .filter(|c| matches!(c, '\'' | '"'))?;
                let (name, tail) = self.rest[1..].split_once(quote)?;
                self.rest = tail;
                self.state.environments.last().is_some_and(|n| n == name)
            }
            _ => return None,
        };
        self.take(")").then_some(result)
    }
}

pub fn eval_context(expr: &str, rope: &Rope, cursor_char_idx: usize) -> bool {
    if expr.trim().is_empty() {
        return true;
    }
    let state = Context::at(rope, cursor_char_idx);
    let mut parser = Expression {
        rest: expr,
        state: &state,
    };
    parser.or(0) == Some(true) && parser.rest.trim().is_empty()
}

#[test]
fn context_precedence_comments_and_nested_modes() {
    let check = |s: &str, e: &str| eval_context(e, &Rope::from_str(s), s.chars().count());
    assert!(check(r"λ \$ \%", "!math() and not comment()"));
    assert!(check(r"λ \$ \%", "text()") && !check("$", "text()") && !check("%", "text()"));
    assert!(check(r"λ % $", "comment() && !math()"));
    assert!(check(r"\url{a%20é} $x", "math() && !comment()"));
    assert!(check(r"\href{a%20é}{x% more", "comment()"));
    assert!(check("% $ \nabc", "not comment()"));
    assert!(check(
        r"\begin{align*}\begin{cases}",
        "math() && (env('cases') || tabular()) && !env('align*')"
    ));
    assert!(check(
        r"\begin{align*}\begin{cases}\end{cases}",
        r#"math() and not env("cases")"#
    ));
    assert!(check(
        r"\begin{tabularx}",
        "tabular() or math() and comment()"
    ));
    for s in [
        r"$x",
        r"$$x",
        r"\[x",
        r"\(x",
        r"\begin{split}",
        r"$\text{a {b}} x",
        r"$\text{a $x",
    ] {
        assert!(check(s, "math()"), "{s}");
    }
    for s in [r"$\text{a {b}", r"\(\mbox{", r"$$x$$", r"\[x\]"] {
        assert!(!check(s, "math()"), "{s}");
    }
    for e in [
        "!unknown()",
        "(math()",
        "math() ||",
        "env('bad)",
        "math() garbage",
    ] {
        assert!(!check("$", e));
    }
}
