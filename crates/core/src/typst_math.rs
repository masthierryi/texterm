//! Writes a LaTeX formula in Typst.
//!
//! The windows of formula, matrix and symbol draw LaTeX, and with this they also serve a
//! `.typ`. The idea: a recursive reader of groups and commands, with a table for the
//! names that change; an unknown command goes between quotes, in sight, instead of
//! disappearing. In: the formula. Out: the same, in Typst. `read.rs` does the way back.
mod read;

pub use read::to_latex;

use crate::symbols::SYMBOLS;

pub fn from_latex(latex: &str) -> String {
    let mut reader = Reader {
        rest: latex.trim(),
        inside: 0,
    };
    reader.all().trim().to_owned()
}

/// Words that Typst writes upright, with the same name as in LaTeX.
const FUNCTIONS: &str = " arccos arcsin arctan arg cos cosh cot coth csc deg det dim exp gcd hom inf ker lg lim liminf limsup ln log max min sec sin sinh sup tan tanh Pr ";

/// Commands of a single argument, and the function of Typst around it.
const WRAPPERS: &[(&str, &str)] = &[
    ("sqrt", "sqrt"),
    ("hat", "hat"),
    ("widehat", "hat"),
    ("bar", "macron"),
    ("vec", "arrow"),
    ("overrightarrow", "arrow"),
    ("dot", "dot"),
    ("ddot", "dot.double"),
    ("tilde", "tilde"),
    ("widetilde", "tilde"),
    ("overline", "overline"),
    ("underline", "underline"),
    ("mathbb", "bb"),
    ("mathcal", "cal"),
    ("mathfrak", "frak"),
    ("mathsf", "sans"),
    ("mathtt", "mono"),
    ("mathit", "italic"),
    ("boldsymbol", "bold"),
    ("bm", "bold"),
    ("cancel", "cancel"),
];

/// Commands with a name of their own in Typst. The others that have a character are
/// written with it.
const NAMES: &[(&str, &str)] = &[
    ("varepsilon", "epsilon"),
    ("epsilon", "epsilon.alt"),
    ("varphi", "phi"),
    ("phi", "phi.alt"),
    ("sum", "sum"),
    ("prod", "product"),
    ("int", "integral"),
    ("iint", "integral.double"),
    ("iiint", "integral.triple"),
    ("oint", "integral.cont"),
    ("infty", "infinity"),
    ("to", "->"),
    ("le", "<="),
    ("leq", "<="),
    ("ge", ">="),
    ("geq", ">="),
    ("ne", "!="),
    ("neq", "!="),
    ("quad", "quad"),
    ("qquad", "wide"),
    (",", "thin"),
    (":", "med"),
    (";", "thick"),
    (" ", "space"),
    ("{", "{"),
    ("}", "}"),
    ("|", "‖"),
    ("lVert", "‖"),
    ("rVert", "‖"),
    // Alone it is an operator that waits for what goes under it.
    ("surd", "\\√"),
    ("lvert", "|"),
    ("rvert", "|"),
    ("%", "%"),
    ("&", "amp"),
    ("_", "\\_"),
    ("$", "\\$"),
    ("#", "\\#"),
    // They only change how LaTeX draws the rest.
    ("!", ""),
    ("limits", ""),
    ("nolimits", ""),
    ("displaystyle", ""),
    ("textstyle", ""),
    ("nonumber", ""),
    ("notag", ""),
    ("big", ""),
    ("Big", ""),
    ("bigl", ""),
    ("bigr", ""),
    ("middle", ""),
];

struct Reader<'a> {
    rest: &'a str,
    /// The functions around this point: inside them a comma would end an argument.
    inside: usize,
}

/// Puts a piece after the others, with a space where Typst needs one.
fn join(text: &mut String, piece: &str) {
    if piece.is_empty() {
        return;
    }
    let is_tight = text.is_empty()
        || text.ends_with(['(', '[', '\n'])
        || piece.starts_with([')', ']', ',', '_', '^', '\''])
        || piece == "\\,"
        || piece == "(" && text.ends_with(char::is_alphanumeric);
    if !is_tight {
        text.push(' ');
    }
    text.push_str(piece);
}

/// The text between quotes.
fn quoted(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

impl<'a> Reader<'a> {
    fn all(&mut self) -> String {
        let mut text = String::new();
        while !self.rest.is_empty() {
            join(&mut text, &self.until(&["}", "\\right"]));
            // An end without a beginning: leaves it out and goes on.
            let mark = if self.rest.starts_with('}') { 1 } else { 6 };
            self.rest = self.rest.get(mark..).unwrap_or_default();
        }
        text
    }

    /// Reads up to one of the marks, which stays.
    fn until(&mut self, ends: &[&str]) -> String {
        let mut text = String::new();
        loop {
            self.rest = self.rest.trim_start();
            let is_end = |end: &&str| {
                // `\right` is not the beginning of `\rightarrow`.
                let is_word = end.ends_with(|c: char| c.is_ascii_alphabetic());
                let rest = self.rest.strip_prefix(*end);
                rest.is_some_and(|rest| {
                    !is_word || !rest.starts_with(|c: char| c.is_ascii_alphabetic())
                })
            };
            if self.rest.is_empty() || ends.iter().any(is_end) {
                return text;
            }
            let piece = self.piece();
            join(&mut text, &piece);
        }
    }

    /// The `[…]`, if it is there.
    fn option(&mut self) -> Option<String> {
        self.rest = self.rest.trim_start();
        self.rest = self.rest.strip_prefix('[')?;
        self.inside += 1;
        let text = self.until(&["]"]);
        self.inside -= 1;
        self.rest = self.rest.strip_prefix(']').unwrap_or_default();
        Some(text)
    }

    /// What is between braces, as it is.
    fn raw(&mut self) -> &'a str {
        let text = self.rest.trim_start();
        let Some(inside) = text.strip_prefix('{') else {
            let end = text.chars().next().map_or(0, char::len_utf8);
            self.rest = &text[end..];
            return &text[..end];
        };
        let mut depth = 1;
        let mut end = inside.len();
        for (at, c) in inside.char_indices() {
            depth += i32::from(c == '{') - i32::from(c == '}');
            if depth == 0 {
                end = at;
                break;
            }
        }
        self.rest = inside.get(end + 1..).unwrap_or_default();
        &inside[..end]
    }

    /// The next argument, inside a function of Typst.
    fn argument(&mut self) -> String {
        self.rest = self.rest.trim_start();
        self.inside += 1;
        let text = if self.rest.starts_with('{') {
            let mut inner = Reader {
                rest: self.raw(),
                inside: self.inside,
            };
            inner.all()
        } else if self.rest.is_empty() {
            String::new()
        } else {
            self.piece()
        };
        self.inside -= 1;
        if text.is_empty() { "\"\"".into() } else { text }
    }

    /// The rows of an environment, each with its cells.
    fn rows(&mut self, name: &str) -> Vec<Vec<String>> {
        let end = format!("\\end{{{name}}}");
        let mut rows = vec![vec![]];
        loop {
            let cell = self.until(&["&", "\\\\", "\\end"]);
            rows.last_mut().unwrap().push(cell);
            if let Some(rest) = self.rest.strip_prefix('&') {
                self.rest = rest;
            } else if let Some(rest) = self.rest.strip_prefix("\\\\") {
                self.rest = rest;
                if self.rest.starts_with('[') {
                    self.option();
                }
                rows.push(vec![]);
            } else {
                self.rest = self.rest.strip_prefix(&*end).unwrap_or_default();
                break;
            }
        }
        rows.retain(|row| row.iter().any(|cell| !cell.is_empty()));
        rows
    }

    fn environment(&mut self) -> String {
        let name = self.raw();
        let delimiter = match name.trim_end_matches('*') {
            "pmatrix" => "\"(\"",
            "bmatrix" => "\"[\"",
            "Bmatrix" => "\"{\"",
            "vmatrix" => "\"|\"",
            "Vmatrix" => "\"‖\"",
            "matrix" | "smallmatrix" | "array" => "#none",
            "cases" => {
                self.inside += 1;
                let rows = self.rows(name);
                self.inside -= 1;
                let rows: Vec<_> = rows.iter().map(|row| row.join(" & ")).collect();
                return format!("cases({})", rows.join(", "));
            }
            _ => {
                let rows = self.rows(name);
                let rows: Vec<_> = rows.iter().map(|row| row.join(" & ")).collect();
                return rows.join(" \\\n");
            }
        };
        if name == "array" {
            self.raw();
        }
        self.inside += 1;
        let rows = self.rows(name);
        self.inside -= 1;
        let rows: Vec<_> = rows.iter().map(|row| row.join(", ")).collect();
        format!("mat(delim: {delimiter}, {})", rows.join("; "))
    }

    /// `\left( … \right)`. Typst makes a common pair grow by itself.
    fn pair(&mut self) -> String {
        let open = self.delimiter();
        let is_common = matches!(&*open, "(" | "[" | "{");
        self.inside += usize::from(!is_common);
        let body = self.until(&["\\right"]);
        self.inside -= usize::from(!is_common);
        self.rest = self.rest.strip_prefix("\\right").unwrap_or_default();
        let close = self.delimiter();
        match (&*open, &*close) {
            ("(", ")") | ("[", "]") => format!("{open}{body}{close}"),
            ("{", "}") => format!("{{ {body} }}"),
            _ => {
                // A pair of two kinds would confuse the parentheses of `lr`.
                let name = |mark: &str| match mark {
                    "(" => "paren.l".to_owned(),
                    ")" => "paren.r".to_owned(),
                    "[" => "bracket.l".to_owned(),
                    "]" => "bracket.r".to_owned(),
                    "{" => "brace.l".to_owned(),
                    "}" => "brace.r".to_owned(),
                    mark => mark.to_owned(),
                };
                let text = format!("{} {body} {}", name(&open), name(&close));
                format!("lr({})", text.trim())
            }
        }
    }

    fn delimiter(&mut self) -> String {
        self.rest = self.rest.trim_start();
        let mark = if self.rest.starts_with('\\') {
            self.command()
        } else {
            self.raw().to_owned()
        };
        if mark == "." { String::new() } else { mark }
    }

    fn piece(&mut self) -> String {
        let c = self.rest.chars().next().unwrap();
        if c == '\\' {
            return self.command();
        }
        if c.is_ascii_digit() {
            let is_part = |(i, c): (usize, char)| {
                let next = self.rest[i + c.len_utf8()..].chars().next();
                c.is_ascii_digit() || c == '.' && next.is_some_and(|c| c.is_ascii_digit())
            };
            let end = self.rest.char_indices().position(|at| !is_part(at));
            let (number, rest) = self.rest.split_at(end.unwrap_or(self.rest.len()));
            self.rest = rest;
            return number.to_owned();
        }
        if c == '{' {
            let inner = Reader {
                rest: self.raw(),
                inside: self.inside,
            }
            .all();
            return inner;
        }
        self.rest = &self.rest[c.len_utf8()..];
        match c {
            '_' | '^' => {
                let text = self.argument();
                let is_atom = text.chars().count() == 1
                    || text.chars().all(char::is_alphanumeric) && !text.is_empty();
                if is_atom {
                    format!("{c}{text}")
                } else {
                    format!("{c}({text})")
                }
            }
            ',' | ';' if self.inside > 0 => format!("\\{c}"),
            '/' | '"' | '#' | '$' | '@' | '`' => format!("\\{c}"),
            '~' => "space".into(),
            _ => c.to_string(),
        }
    }

    fn command(&mut self) -> String {
        let text = &self.rest[1..];
        let letters = text.find(|c: char| !c.is_ascii_alphabetic());
        let end = match letters.unwrap_or(text.len()) {
            0 => text.chars().next().map_or(0, char::len_utf8),
            end => end,
        };
        let (name, rest) = text.split_at(end);
        self.rest = rest.strip_prefix('*').filter(|_| end > 1).unwrap_or(rest);
        if FUNCTIONS.contains(&format!(" {name} ")) {
            return name.to_owned();
        }
        if let Some((_, word)) = NAMES.iter().find(|(latex, _)| *latex == name) {
            return (*word).to_owned();
        }
        if name == "sqrt"
            && let Some(degree) = self.option()
        {
            return format!("root({degree}, {})", self.argument());
        }
        if let Some((_, function)) = WRAPPERS.iter().find(|(latex, _)| *latex == name) {
            return format!("{function}({})", self.argument());
        }
        match name {
            "" => String::new(),
            "\\" => {
                if self.rest.starts_with('[') {
                    self.option();
                }
                "\\\n".into()
            }
            "frac" | "dfrac" | "tfrac" | "cfrac" => {
                format!("frac({}, {})", self.argument(), self.argument())
            }
            "binom" | "dbinom" | "tbinom" => {
                format!("binom({}, {})", self.argument(), self.argument())
            }
            "underbrace" | "overbrace" => {
                let body = self.argument();
                let mark = if name == "underbrace" { '_' } else { '^' };
                match self.rest.trim_start().strip_prefix(mark) {
                    Some(rest) => {
                        self.rest = rest;
                        format!("{name}({body}, {})", self.argument())
                    }
                    None => format!("{name}({body})"),
                }
            }
            "mathbf" => format!("upright(bold({}))", self.argument()),
            "mathrm" => match self.raw() {
                word if word.chars().all(|c| c.is_alphabetic() || c == ' ') => {
                    format!("upright({})", quoted(word))
                }
                word => format!("upright({})", from_latex(word)),
            },
            "text" | "textrm" | "textnormal" | "mbox" => quoted(self.raw()),
            "textbf" => format!("bold({})", quoted(self.raw())),
            "textit" => format!("italic({})", quoted(self.raw())),
            "operatorname" => format!("op({})", quoted(self.raw())),
            "left" => self.pair(),
            "begin" => self.environment(),
            "label" | "color" | "tag" | "phantom" => {
                self.raw();
                String::new()
            }
            _ => {
                let symbol = SYMBOLS.iter().find(|s| &s.command[1..] == name);
                match symbol {
                    Some(s) if s.group == "Greek" && !name.starts_with("var") => name.to_owned(),
                    Some(s) => s.character.to_string(),
                    None => format!("op({})", quoted(name)),
                }
            }
        }
    }
}

#[test]
fn formulas_become_typst() {
    for (latex, typst) in [
        (r"\frac{a}{b_{ij}}", "frac(a, b_(i j))"),
        (r"\sqrt[3]{x^2+1}", "root(3, x^2 + 1)"),
        (r"\sum_{i=0}^{n} a_i x^{i}", "sum_(i = 0)^n a_i x^i"),
        (r"\left( \frac{1}{2} \right)", "(frac(1, 2))"),
        (r"\left[0, 1\right)", r"lr(bracket.l 0, 1 paren.r)"),
        (r"\left| x \right|", "lr(| x |)"),
        (
            r"\begin{pmatrix} 1 & 2 \\ 3 & 4 \end{pmatrix}",
            "mat(delim: \"(\", 1, 2; 3, 4)",
        ),
        (
            r"\begin{cases} 1 & x > 0 \\ f(x, y) & y \end{cases}",
            r"cases(1 & x > 0, f(x\, y) & y)",
        ),
        (
            r"\begin{aligned} a &= b \\ c &= d \end{aligned}",
            "a & = b \\\nc & = d",
        ),
        (
            r"\text{se ação} \mathbf{v} \to \infty",
            "\"se ação\" upright(bold(v)) -> infinity",
        ),
        (r"\int_0^1 f(x) \, dx", "integral_0^1 f(x) thin d x"),
        (r"\alpha \leq 3.14 \varphi \cup B", "alpha <= 3.14 phi ∪ B"),
        (r"\underbrace{a+b}_{c}", "underbrace(a + b, c)"),
        (r"a \rightarrow \leftarrow b", "a → ← b"),
        ("x' } y {", "x' y"),
        ("", ""),
        ("\\", ""),
    ] {
        assert_eq!(from_latex(latex), typst, "{latex}");
    }
}
