//! Reads a Typst formula back as LaTeX, for the windows that draw it.
//!
//! The idea: the inverse of `from_latex`, with the same tables, and with the names people
//! write by hand. What has no safe counterpart gives `None`: a formula that would come back
//! different is not opened. In: what is between the `$`. Out: LaTeX, or nothing.
use super::{FUNCTIONS, NAMES, WRAPPERS};
use crate::symbols::SYMBOLS;

/// Names of Typst that `from_latex` never writes, because it writes the character.
const WRITTEN: &[(&str, &str)] = &[
    ("oo", "\\infty"),
    ("RR", "\\mathbb{R}"),
    ("NN", "\\mathbb{N}"),
    ("ZZ", "\\mathbb{Z}"),
    ("QQ", "\\mathbb{Q}"),
    ("CC", "\\mathbb{C}"),
    ("dif", "\\mathrm{d}"),
    ("dot.op", "\\cdot"),
    ("dot.c", "\\cdot"),
    ("times", "\\times"),
    ("div", "\\div"),
    ("plus.minus", "\\pm"),
    ("in", "\\in"),
    ("in.not", "\\notin"),
    ("subset", "\\subset"),
    ("subset.eq", "\\subseteq"),
    ("union", "\\cup"),
    ("sect", "\\cap"),
    ("inter", "\\cap"),
    ("emptyset", "\\emptyset"),
    ("forall", "\\forall"),
    ("exists", "\\exists"),
    ("partial", "\\partial"),
    ("diff", "\\partial"),
    ("nabla", "\\nabla"),
    ("approx", "\\approx"),
    ("equiv", "\\equiv"),
    ("prop", "\\propto"),
    ("arrow.r", "\\to"),
    ("arrow.l", "\\leftarrow"),
    ("dots", "\\ldots"),
    ("dots.h", "\\ldots"),
    ("dots.c", "\\cdots"),
    ("dots.h.c", "\\cdots"),
    ("dots.v", "\\vdots"),
    ("dots.down", "\\ddots"),
    ("paren.l", "("),
    ("paren.r", ")"),
    ("bracket.l", "["),
    ("bracket.r", "]"),
    ("brace.l", "\\{"),
    ("brace.r", "\\}"),
];

/// Signs of several characters, the longest first.
const SIGNS: &[(&str, &str)] = &[
    ("<=>", "\\Leftrightarrow"),
    ("<->", "\\leftrightarrow"),
    ("|->", "\\mapsto"),
    ("...", "\\ldots"),
    ("->", "\\to"),
    ("<-", "\\leftarrow"),
    ("=>", "\\Rightarrow"),
    ("<=", "\\le"),
    (">=", "\\ge"),
    ("!=", "\\ne"),
    ("<<", "\\ll"),
    (">>", "\\gg"),
    ("||", "\\|"),
];

/// What may stand at the edges of `lr(…)`.
const EDGES: &[&str] = &[
    "(", ")", "[", "]", "\\{", "\\}", "|", "\\|", "\\langle", "\\rangle", "\\lfloor", "\\rfloor",
    "\\lceil", "\\rceil",
];

/// The delimiter of `mat`, as it is written, and the environment.
const MATRICES: &[(&str, &str)] = &[
    ("\"(\"", "pmatrix"),
    ("\"[\"", "bmatrix"),
    ("\"{\"", "Bmatrix"),
    ("\"|\"", "vmatrix"),
    ("\"‖\"", "Vmatrix"),
    ("\"||\"", "Vmatrix"),
    ("#none", "matrix"),
];

/// Lines aligned by `&` come back inside `aligned`.
pub fn to_latex(typst: &str) -> Option<String> {
    let mut reader = Reader {
        rest: typst.trim(),
        inside: 0,
        is_aligned: false,
    };
    let text = reader.until(&[])?;
    Some(match reader.is_aligned {
        true => format!("\\begin{{aligned}}{text}\\end{{aligned}}"),
        false => text,
    })
}

struct Reader<'a> {
    rest: &'a str,
    /// The functions around this point.
    inside: usize,
    is_aligned: bool,
}

/// A piece, and what it has inside when it is only a pair of parentheses.
struct Term {
    text: String,
    inner: Option<String>,
}
impl Term {
    fn new(text: impl Into<String>) -> Self {
        let text = text.into();
        Self { text, inner: None }
    }
    /// Typst does not print the parentheses around a script or a part of a fraction.
    fn bare(self) -> String {
        self.inner.unwrap_or(self.text)
    }
}

/// Whether the group just opened closes. Looking first keeps the reading linear.
fn closes(text: &str, open: char, close: char) -> bool {
    let (mut depth, mut is_text, mut is_escaped) = (1, false, false);
    for c in text.chars() {
        match c {
            _ if is_escaped => is_escaped = false,
            '\\' => is_escaped = true,
            '"' => is_text = !is_text,
            _ if is_text => {}
            _ if c == open => depth += 1,
            _ if c == close => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            return true;
        }
    }
    false
}

impl<'a> Reader<'a> {
    fn until(&mut self, ends: &[char]) -> Option<String> {
        Some(self.terms(ends)?.join(" "))
    }

    /// Reads up to one of the marks, which stays.
    fn terms(&mut self, ends: &[char]) -> Option<Vec<String>> {
        let mut terms = Vec::new();
        loop {
            self.rest = self.rest.trim_start();
            if self.rest.is_empty() || self.rest.starts_with(ends) {
                return Some(terms);
            }
            if let Some(rest) = self.rest.strip_prefix('&') {
                self.rest = rest;
                self.is_aligned |= self.inside == 0;
                terms.push("&".into());
                continue;
            }
            let mut term = self.scripted()?;
            while let Some(rest) = self.rest.trim_start().strip_prefix('/') {
                self.rest = rest.trim_start();
                if self.rest.is_empty() || self.rest.starts_with(['/', '*']) {
                    return None;
                }
                let below = self.scripted()?.bare();
                term = Term::new(format!("\\frac{{{}}}{{{below}}}", term.bare()));
            }
            if !term.text.is_empty() {
                terms.push(term.text);
            }
        }
    }

    /// A piece with its scripts and primes.
    fn scripted(&mut self) -> Option<Term> {
        let mut term = match self.rest.starts_with(['_', '^']) {
            true => Term::new("{}"),
            false => self.base()?,
        };
        loop {
            let rest = self.rest.trim_start();
            if let Some(rest) = self.rest.strip_prefix('\'') {
                self.rest = rest;
                term = Term::new(term.text + "'");
            } else if let Some(mark) = rest.chars().next().filter(|c| matches!(c, '_' | '^')) {
                self.rest = rest[1..].trim_start();
                if self.rest.is_empty() {
                    return None;
                }
                let script = self.base()?.bare();
                let script = match script.chars().count() {
                    1 => script,
                    _ => format!("{{{script}}}"),
                };
                term = Term::new(format!("{}{mark}{script}", term.text));
            } else {
                return Some(term);
            }
        }
    }

    /// A name glued to parentheses, as in `f(x)`, is a single piece.
    fn base(&mut self) -> Option<Term> {
        let is_name = self.rest.starts_with(char::is_alphabetic);
        let mut term = self.atom()?;
        if is_name && self.rest.starts_with('(') {
            term = Term::new(term.text + &self.atom()?.text);
        }
        Some(term)
    }

    fn atom(&mut self) -> Option<Term> {
        let c = self.rest.chars().next()?;
        let after = &self.rest[c.len_utf8()..];
        if c.is_alphabetic() {
            return self.name();
        }
        if c.is_ascii_digit() {
            let is_part = |(i, c): (usize, char)| {
                let next = self.rest[i + c.len_utf8()..].chars().next();
                c.is_ascii_digit() || c == '.' && next.is_some_and(|c| c.is_ascii_digit())
            };
            let end = self.rest.char_indices().find(|at| !is_part(*at));
            let (number, rest) = self.rest.split_at(end.map_or(self.rest.len(), |at| at.0));
            self.rest = rest;
            return Some(Term::new(number));
        }
        if c == '"' {
            let text = self.string()?;
            return Some(Term::new(match text.is_empty() {
                true => text,
                false => format!("\\text{{{text}}}"),
            }));
        }
        if c == '\\' {
            return self.escaped();
        }
        if self.rest.starts_with("..") && !self.rest.starts_with("...") {
            return None;
        }
        if let Some((sign, latex)) = SIGNS.iter().find(|(sign, _)| self.rest.starts_with(sign)) {
            self.rest = &self.rest[sign.len()..];
            return Some(Term::new(*latex));
        }
        let close = match c {
            '(' => ')',
            '[' => ']',
            '{' => '}',
            _ => '\0',
        };
        self.rest = after;
        if close != '\0' && closes(after, c, close) {
            let inner = self.until(&[close])?;
            self.rest = self.rest.strip_prefix(close)?;
            return Some(match c {
                '{' => Term::new(format!("\\{{ {inner} \\}}")),
                '[' => Term::new(format!("[{inner}]")),
                _ => Term {
                    text: format!("({inner})"),
                    inner: Some(inner),
                },
            });
        }
        let latex = match c {
            '{' | '}' | '%' => format!("\\{c}"),
            '~' => "\\sim".into(),
            // Code, a label, raw text and the operator of the root.
            '#' | '$' | '@' | '`' | '√' | '/' => return None,
            _ if c.is_ascii() => c.to_string(),
            _ => sign(c),
        };
        Some(Term::new(latex))
    }

    /// `\,` is a comma, and `\` before a space ends the line.
    fn escaped(&mut self) -> Option<Term> {
        self.rest = &self.rest[1..];
        let c = self.rest.chars().next().unwrap_or(' ');
        if c.is_whitespace() {
            self.is_aligned |= self.inside == 0;
            return Some(Term::new("\\\\"));
        }
        self.rest = &self.rest[c.len_utf8()..];
        Some(Term::new(match c {
            ',' | ';' | ':' | '/' | '"' | '@' | '`' => c.to_string(),
            '#' | '$' | '_' | '&' | '%' | '{' | '}' => format!("\\{c}"),
            '√' => "\\surd".into(),
            _ => return None,
        }))
    }

    /// The text between quotes. LaTeX could not close a brace alone.
    fn string(&mut self) -> Option<String> {
        let mut text = String::new();
        let mut chars = self.rest.char_indices().skip(1);
        while let Some((at, c)) = chars.next() {
            match c {
                '"' => {
                    self.rest = &self.rest[at + 1..];
                    let count = |brace| text.matches(brace).count();
                    return (count('{') == count('}')).then_some(text);
                }
                '\\' => match chars.next()?.1 {
                    c @ ('"' | '\\') => text.push(c),
                    _ => return None,
                },
                _ => text.push(c),
            }
        }
        None
    }

    fn name(&mut self) -> Option<Term> {
        let size = |text: &str| {
            let end = text.find(|c: char| !c.is_alphanumeric());
            end.unwrap_or(text.len())
        };
        let mut end = size(self.rest);
        while let Some(rest) = self.rest[end..].strip_prefix('.')
            && end > 1
            && rest.starts_with(|c: char| c.is_ascii_alphabetic())
        {
            end += 1 + size(rest);
        }
        let (name, rest) = self.rest.split_at(end);
        self.rest = rest;
        if name.chars().count() == 1 {
            return Some(Term::new(sign(name.chars().next()?)));
        }
        if rest.starts_with('(')
            && let Some(latex) = self.function(name)
        {
            return latex.map(Term::new);
        }
        if FUNCTIONS.contains(&format!(" {name} ")) {
            return Some(Term::new(format!("\\{name}")));
        }
        if let Some((_, latex)) = WRITTEN.iter().find(|(typst, _)| *typst == name) {
            return Some(Term::new(*latex));
        }
        if let Some((latex, _)) = NAMES.iter().find(|(_, typst)| *typst == name) {
            return Some(Term::new(format!("\\{latex}")));
        }
        let mut greek = SYMBOLS.iter().filter(|s| s.group == "Greek");
        let found = greek.find(|s| s.command[1..] == *name)?;
        Some(Term::new(found.command))
    }

    /// A call. The outer `None` says that the name is not a function known here; the inner
    /// one, that it is, but with arguments that cannot be read.
    fn function(&mut self, name: &str) -> Option<Option<String>> {
        let wrapper = WRAPPERS.iter().find(|(_, typst)| *typst == name);
        let fences = match name {
            "abs" => Some(("|", "|")),
            "norm" => Some(("\\|", "\\|")),
            "floor" => Some(("\\lfloor", "\\rfloor")),
            "ceil" => Some(("\\lceil", "\\rceil")),
            _ => None,
        };
        let is_known = matches!(
            name,
            "frac"
                | "binom"
                | "root"
                | "underbrace"
                | "overbrace"
                | "upright"
                | "op"
                | "lr"
                | "mat"
                | "cases"
                | "vec"
        );
        if wrapper.is_none() && fences.is_none() && !is_known {
            return None;
        }
        self.rest = &self.rest[1..];
        self.inside += 1;
        let latex = match (wrapper, fences) {
            (Some((latex, _)), _) => self.wrapper(latex),
            (_, Some((open, close))) => self
                .one()
                .map(|text| format!("\\left{open} {text} \\right{close}")),
            _ => self.call(name),
        };
        self.inside -= 1;
        Some(latex)
    }

    fn wrapper(&mut self, latex: &str) -> Option<String> {
        let text = self.one()?;
        let words = text.strip_prefix("\\text{").filter(|rest| {
            // A single `\text`, and not the first of several.
            rest.strip_suffix('}')
                .is_some_and(|word| !word.contains(['{', '}']))
        });
        Some(match (latex, words) {
            ("boldsymbol", Some(word)) => format!("\\textbf{{{word}"),
            ("mathit", Some(word)) => format!("\\textit{{{word}"),
            _ => format!("\\{latex}{{{text}}}"),
        })
    }

    fn call(&mut self, name: &str) -> Option<String> {
        if name == "lr" {
            let mut terms = self.terms(&[')'])?;
            self.rest = self.rest.strip_prefix(')')?;
            let is_edge = |term: Option<&String>| term.is_some_and(|t| EDGES.contains(&&**t));
            let open = match is_edge(terms.first()) {
                true => terms.remove(0),
                false => ".".into(),
            };
            let close = match is_edge(terms.last()) {
                true => terms.pop()?,
                false => ".".into(),
            };
            let body = terms.join(" ");
            return Some(format!("\\left{open} {body} \\right{close}"));
        }
        if name == "mat" {
            let mut environment = "pmatrix";
            if let Some(rest) = self.rest.trim_start().strip_prefix("delim:") {
                let rest = rest.trim_start();
                let known = MATRICES.iter().find(|(mark, _)| rest.starts_with(mark))?;
                environment = known.1;
                self.rest = rest[known.0.len()..].trim_start().strip_prefix(',')?;
            }
            let rows = self.rows()?;
            let rows: Vec<_> = rows.iter().map(|row| row.join(" & ")).collect();
            return Some(in_environment(environment, &rows));
        }
        if name == "op"
            && let Some(rest) = self.rest.strip_prefix('"')
        {
            let (word, rest) = rest.split_once("\")")?;
            self.rest = rest;
            let is_word = word.chars().all(|c| c.is_alphanumeric() || c == ' ');
            return is_word.then(|| format!("\\operatorname{{{word}}}"));
        }
        let mut rows = self.rows()?;
        let arguments = rows.pop().filter(|_| rows.is_empty())?;
        Some(match (name, &arguments[..]) {
            ("cases", rows) => in_environment("cases", rows),
            ("vec", rows) => in_environment("pmatrix", rows),
            ("frac", [a, b]) => format!("\\frac{{{a}}}{{{b}}}"),
            ("binom", [a, b]) => format!("\\binom{{{a}}}{{{b}}}"),
            ("root", [degree, text]) => format!("\\sqrt[{degree}]{{{text}}}"),
            ("underbrace", [text]) => format!("\\underbrace{{{text}}}"),
            ("underbrace", [text, below]) => format!("\\underbrace{{{text}}}_{{{below}}}"),
            ("overbrace", [text]) => format!("\\overbrace{{{text}}}"),
            ("overbrace", [text, above]) => format!("\\overbrace{{{text}}}^{{{above}}}"),
            ("upright", [text]) => {
                if let Some(rest) = text.strip_prefix("\\boldsymbol{") {
                    format!("\\mathbf{{{rest}")
                } else if let Some(rest) = text.strip_prefix("\\text{") {
                    format!("\\mathrm{{{rest}")
                } else {
                    format!("\\mathrm{{{text}}}")
                }
            }
            _ => return None,
        })
    }

    /// The only argument of a function.
    fn one(&mut self) -> Option<String> {
        let mut rows = self.rows()?;
        let mut row = rows.pop().filter(|_| rows.is_empty())?;
        row.pop().filter(|_| row.is_empty())
    }

    /// The arguments up to the end of the call: `,` splits them, and `;` the rows.
    fn rows(&mut self) -> Option<Vec<Vec<String>>> {
        let mut rows = vec![vec![]];
        loop {
            // `gap: 1em` changes the drawing in a way LaTeX does not have.
            let word = self.rest.trim_start();
            let end = word.find(|c: char| !c.is_alphanumeric() && c != '-');
            if end.is_some_and(|end| end > 0 && word[end..].starts_with(':')) {
                return None;
            }
            let text = self.until(&[',', ';', ')'])?;
            let mark = self.rest.chars().next()?;
            self.rest = &self.rest[1..];
            let is_last = mark == ')';
            // A comma or a semicolon at the end opens nothing.
            let is_extra = is_last && text.is_empty();
            let row = rows.last_mut()?;
            if !is_extra || row.is_empty() && rows.len() == 1 {
                rows.last_mut()?.push(text);
            }
            match mark {
                ';' => rows.push(vec![]),
                ')' => {
                    rows.retain(|row| !row.is_empty());
                    return Some(rows);
                }
                _ => {}
            }
        }
    }
}

fn in_environment(name: &str, rows: &[String]) -> String {
    format!("\\begin{{{name}}} {} \\end{{{name}}}", rows.join(" \\\\ "))
}

/// A character, by its command when it has one.
fn sign(c: char) -> String {
    let text = c.to_string();
    if c.is_ascii() {
        return text;
    }
    if let Some((latex, _)) = NAMES.iter().find(|(_, typst)| *typst == text) {
        return format!("\\{latex}");
    }
    let known = SYMBOLS.iter().find(|s| s.character == c);
    known.map_or(text, |s| s.command.to_owned())
}

#[cfg(test)]
mod tests {
    use super::super::from_latex;
    use super::*;

    #[test]
    fn what_was_written_reads_back_the_same() {
        let mut formulas: Vec<String> =
            SYMBOLS.iter().map(|s| format!("{} x", s.command)).collect();
        formulas.extend(
            [
                r"\frac{a}{b_{ij}} + \sqrt[3]{x^2+1}",
                r"\sum_{i=0}^{n} a_i x^{i}",
                r"\left( \frac{1}{2} \right) \left[0, 1\right) \left| x \right| \left\lVert v \right\rVert",
                r"\left. x \right|_0",
                r"\begin{pmatrix} 1 & 2 \\ 3 & 4 \end{pmatrix}",
                r"\begin{bmatrix} f(x, y) & {} \\ {} & \frac{1}{2} \end{bmatrix}",
                r"A = \begin{matrix} 1 \\ 2 \end{matrix}",
                r"\begin{cases} 1 & x > 0 \\ f(x, y) & y \end{cases}",
                r"\begin{aligned} a &= b \\ c &= d \end{aligned}",
                r"\text{se ação 🙂 50\%} \mathbf{v} \to \infty",
                r"\int_0^1 f(x) \, dx \quad 3.14 \%",
                r"\underbrace{a+b}_{c} \overbrace{x} \mathrm{ab} \mathrm{x_1}",
                r"\textbf{a} \textit{b} \mathit{c} \boldsymbol{d} \operatorname{sen} x",
                r"x' + \{ a \} + [0, 1) + \$ \# \_ \&",
                r"\mathbb{R} \mathcal{L} \ddot{x} \vec{v} \binom{n}{k}",
            ]
            .map(str::to_owned),
        );
        for latex in formulas {
            let typst = from_latex(&latex);
            let read = to_latex(&typst).unwrap_or_else(|| panic!("{latex}: {typst}"));
            assert_eq!(from_latex(&read), typst, "{latex} became {read}");
        }
    }

    #[test]
    fn formulas_written_by_hand_are_read() {
        for (typst, latex) in [
            ("a/b", r"\frac{a}{b}"),
            ("(a + 1)/b^2", r"\frac{a + 1}{b^2}"),
            ("f(x)/2", r"\frac{f(x)}{2}"),
            ("x_(i j)^2", "x_{i j}^2"),
            ("epsilon.alt in RR", r"\epsilon \in \mathbb{R}"),
            ("abs(x) <= oo", r"\left| x \right| \le \infty"),
            (
                "mat(1, 2; 3, 4;)",
                r"\begin{pmatrix} 1 & 2 \\ 3 & 4 \end{pmatrix}",
            ),
            ("vec(a, b)", r"\begin{pmatrix} a \\ b \end{pmatrix}"),
            ("sin(x) α", r"\sin(x) \alpha"),
            ("(((", "( ( ("),
            ("", ""),
        ] {
            assert_eq!(to_latex(typst).as_deref(), Some(latex), "{typst}");
        }
    }

    #[test]
    fn what_would_be_lost_is_not_read() {
        for typst in [
            "#x + 1",
            "ação(x)",
            "mat(gap: #1em, 1, 2)",
            "mat(..#rows)",
            "x // nota",
            "frac(a, b, c)",
            "frac(a",
            "\"aberto",
            "\"{\"",
            "x_",
            "a/",
            "√x",
        ] {
            assert_eq!(to_latex(typst), None, "{typst}");
        }
        assert!(to_latex(&"(".repeat(20_000)).is_some());
    }
}
