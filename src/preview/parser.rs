use crate::snippets::context::display_math;
use ropey::Rope;
use std::{collections::HashMap, sync::Arc};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LabelKind {
    Equation,
    Section,
    Table,
    Figure,
    Algorithm,
    Theorem(String),
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LabelTarget {
    pub kind: LabelKind,
    pub number: String,
}
#[derive(Debug, Default, Clone, PartialEq)]
pub struct EquationRow {
    pub latex: String,
    pub number: Option<usize>,
    pub right_number: Option<usize>,
}
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Metadata {
    pub alignment: Option<bool>,
    pub number: Option<usize>,
    pub rows: Vec<EquationRow>,
    pub first_note: usize,
    pub adjacent: bool,
}
#[derive(Debug)]
pub struct Statement {
    pub command: String,
    pub indent: usize,
    pub body: Vec<InlineSpan>,
}
#[derive(Debug)]
pub enum ColumnPart {
    Line(Vec<InlineSpan>),
    Break(usize),
}
#[derive(Debug)]
pub struct Mini {
    pub width: String,
    pub content: Vec<ColumnPart>,
}

#[derive(Debug, Clone)]
pub enum InlineSpan {
    Marker,
    Text(String),
    Styled(String, Vec<InlineSpan>),
    Math(String),
    RawMath(String),
    Pill { command: String, key: String },
    Link(String, String),
    Note { footnote: bool, body: String },
    Comment(String),
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ColAlign {
    Left,
    Center,
    Right,
}
#[derive(Debug)]
pub struct ListItem {
    pub label: Option<Vec<InlineSpan>>,
    pub body: Vec<InlineSpan>,
}
#[derive(Debug)]
pub enum TabularRow {
    Rule(Option<(usize, usize)>),
    Cells(Vec<Vec<InlineSpan>>),
}
#[derive(Debug)]
pub struct Picture {
    pub path: String,
    pub caption: Option<String>,
    pub sub: bool,
}
#[derive(Debug)]
pub enum Kind {
    Divider {
        column: bool,
    },
    Minipages(Vec<Mini>),
    Columns {
        count: usize,
        content: Vec<ColumnPart>,
    },
    TableBlock {
        grid: Box<Kind>,
        caption: Option<String>,
    },
    Algorithm {
        caption: Option<String>,
        statements: Vec<Statement>,
        wrapper: bool,
    },
    BibliographyBlock {
        title: Option<String>,
        files: Vec<String>,
    },
    Boxed {
        quote: bool,
        title: Option<String>,
        body: Vec<InlineSpan>,
    },
    PreambleHidden {
        line_count: usize,
    },
    TitleBlock {
        title: Option<String>,
        author: Option<String>,
        date: Option<String>,
    },
    Section {
        level: u8,
        numbered: bool,
        title: Vec<InlineSpan>,
    },
    DisplayMath {
        latex: String,
        numbered: bool,
        env_name: String,
    },
    FigureBlock {
        images: Vec<Picture>,
        caption: Option<String>,
    },
    ListingBlock {
        language: Option<String>,
        caption: Option<String>,
        code: String,
    },
    TabularBlock {
        alignments: Vec<ColAlign>,
        rows: Vec<TabularRow>,
    },
    CalloutBlock {
        kind: String,
        title: Option<Vec<InlineSpan>>,
        body: Vec<InlineSpan>,
    },
    TikzPlaceholder {
        line_count: usize,
    },
    ListBlock {
        ordered: bool,
        items: Vec<ListItem>,
    },
    TextParagraph {
        spans: Vec<InlineSpan>,
    },
}
#[derive(Debug)]
pub struct Block {
    pub start_line: usize,
    pub end_line: usize,
    pub kind: Arc<Kind>,
    pub meta: Arc<Metadata>,
}
#[derive(Default)]
pub struct Parser {
    previous: Option<Rope>,
    blocks: Vec<Block>,
    cache: HashMap<String, Arc<Kind>>,
    pub labels: HashMap<String, LabelTarget>,
    pub label_revision: u64,
    pub line_bounds: Vec<(usize, usize)>,
}

fn group(s: &str, open: char, close: char) -> Option<(&str, &str)> {
    let s = s.trim_start().strip_prefix(open)?;
    let mut depth = 1usize;
    let mut braces = 0usize;
    let mut escaped = false;
    for (i, ch) in s.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if ch == '\\' {
            escaped = true;
            continue;
        }
        if open == '[' {
            match ch {
                '{' => braces += 1,
                '}' => braces = braces.saturating_sub(1),
                _ => {}
            }
            if braces > 0 {
                continue;
            }
        }
        if ch == open {
            depth += 1
        }
        if ch == close {
            depth -= 1;
            if depth == 0 {
                return Some((&s[..i], &s[i + ch.len_utf8()..]));
            }
        }
    }
    None
}
pub(super) fn arg(s: &str) -> Option<(&str, &str)> {
    group(s, '{', '}')
}
fn options(s: &str) -> (&str, &str) {
    group(s, '[', ']').unwrap_or(("", s))
}
fn command(s: &str, name: &str) -> Option<String> {
    s.match_indices(name).find_map(|(i, _)| {
        if escaped(s, i) {
            return None;
        }
        Some(arg(options(&s[i + name.len()..]).1)?.0.trim().into())
    })
}
fn escaped(s: &str, i: usize) -> bool {
    s.as_bytes()[..i]
        .iter()
        .rev()
        .take_while(|&&b| b == b'\\')
        .count()
        % 2
        == 1
}
fn split_unescaped<'a>(s: &'a str, delimiter: &str) -> Option<(&'a str, &'a str)> {
    let (i, _) = s.match_indices(delimiter).find(|&(i, _)| !escaped(s, i))?;
    Some((&s[..i], &s[i + delimiter.len()..]))
}
fn strip_labels(mut s: &str) -> String {
    let mut latex = String::new();
    while let Some((before, rest)) = split_unescaped(s, r"\label") {
        latex.push_str(before);
        if let Some((_, tail)) = arg(rest) {
            s = tail;
        } else {
            latex.push_str(r"\label");
            s = rest;
        }
    }
    latex.push_str(s);
    latex.trim().into()
}
pub fn inline(s: &str) -> Vec<InlineSpan> {
    parse_inline(s, 0)
}
fn parse_inline(mut s: &str, depth: u8) -> Vec<InlineSpan> {
    use InlineSpan::*;
    if depth > 24 {
        return vec![Text(s.into())];
    }
    let mut spans = vec![];
    while !s.is_empty() {
        if let Some((_, tail)) = s
            .strip_prefix('$')
            .and_then(|v| split_unescaped(v, "$"))
            .or_else(|| split_unescaped(s.strip_prefix(r"\(")?, r"\)"))
        {
            spans.push(Math(s[..s.len() - tail.len()].into()));
            s = tail;
            continue;
        }
        if s.starts_with('$') || s.starts_with(r"\(") {
            spans.push(RawMath(s.into()));
            break;
        }
        if let Some(rest) = s.strip_prefix('\\') {
            let n = rest.bytes().take_while(u8::is_ascii_alphabetic).count();
            let cmd = &rest[..n];
            let tail = &rest[n..];
            if matches!(
                cmd,
                "noindent"
                    | "clearpage"
                    | "newpage"
                    | "centering"
                    | "raggedright"
                    | "smallskip"
                    | "medskip"
                    | "bigskip"
            ) {
                s = tail.trim_start();
                continue;
            }
            if matches!(cmd, "hspace" | "vspace")
                && let Some((_, rest)) = arg(tail.trim_start_matches('*'))
            {
                s = rest;
                continue;
            }
            if n != 0
                && let Some((value, next)) = arg(options(options(tail).1).1)
            {
                let mut end = next;
                let span = match cmd {
                    "textbf" | "textit" | "emph" | "texttt" | "underline" => {
                        Styled(cmd.into(), parse_inline(value, depth + 1))
                    }
                    "textcolor" | "href" => {
                        if let Some((label, last)) = arg(next) {
                            end = last;
                            if cmd == "href" {
                                Link(value.into(), label.into())
                            } else {
                                Styled(format!("color:{value}"), parse_inline(label, depth + 1))
                            }
                        } else {
                            Text(format!("\\{cmd}{{{value}}}"))
                        }
                    }
                    "url" => Link(value.into(), value.into()),
                    "footnote" | "todo" | "marginpar" => Note {
                        footnote: cmd == "footnote",
                        body: value.into(),
                    },
                    "SI" | "qty" if let Some((unit, last)) = arg(next) => {
                        end = last;
                        Text(format!("{} {}", value.trim(), units(unit)))
                    }
                    "num" => Text(value.trim().into()),
                    "ang" => Text(format!("{}°", value.trim())),
                    "cref" | "Cref" | "autoref" | "cite" | "citep" | "citet" | "ref" | "eqref" => {
                        Pill {
                            command: cmd.into(),
                            key: value.trim().into(),
                        }
                    }
                    "label" => {
                        s = next;
                        continue;
                    }
                    _ => Text(s[..s.len() - next.len()].into()),
                };
                spans.push(span);
                s = end;
                continue;
            }
            if n == 0
                && let Some(c) = tail.chars().next()
                && "%$&_#{}\\".contains(c)
            {
                spans.push(Text(if c == '\\' { " ".into() } else { c.to_string() }));
                s = &tail[1..];
                continue;
            }
        }
        let n = s
            .char_indices()
            .skip(1)
            .find(|(_, c)| matches!(c, '$' | '\\'))
            .map_or(s.len(), |(i, _)| i);
        spans.push(Text(s[..n].replace('\n', " ")));
        s = &s[n..];
    }
    spans
}
fn table(s: &str) -> Option<Kind> {
    let (cols, body) = arg(options(s).1)?;
    let mut alignments = Vec::new();
    let mut spec = cols;
    while let Some(c) = spec.chars().next() {
        spec = &spec[c.len_utf8()..];
        alignments.push(match c {
            'l' | 'X' => ColAlign::Left,
            'p' => {
                spec = arg(spec)?.1;
                ColAlign::Left
            }
            'r' => ColAlign::Right,
            'c' => ColAlign::Center,
            _ => continue,
        });
    }
    let mut rows = Vec::new();
    let mut cells = Vec::new();
    let mut cell = String::new();
    let mut rest = body;
    while !rest.is_empty() {
        if let Some(rule) = [r"\toprule", r"\midrule", r"\bottomrule", r"\hline"]
            .into_iter()
            .find(|r| rest.starts_with(r))
        {
            rows.push(TabularRow::Rule(None));
            rest = &rest[rule.len()..];
            continue;
        }
        if let Some(tail) = rest.strip_prefix(r"\cline") {
            let (range, tail) = arg(tail)?;
            let (a, b) = range.split_once('-')?;
            rows.push(TabularRow::Rule(Some((
                a.trim().parse().ok()?,
                b.trim().parse().ok()?,
            ))));
            rest = tail;
            continue;
        }
        if let Some(next) = rest.strip_prefix(r"\&") {
            cell.push('&');
            rest = next;
            continue;
        }
        let row = rest.starts_with(r"\\");
        if row || rest.starts_with('&') {
            cells.push(inline(cell.trim()));
            cell.clear();
            if row {
                rows.push(TabularRow::Cells(std::mem::take(&mut cells)));
            }
            rest = &rest[if row { 2 } else { 1 }..];
            continue;
        }
        let ch = rest.chars().next()?;
        cell.push(ch);
        rest = &rest[ch.len_utf8()..];
    }
    if !cells.is_empty() || !cell.trim().is_empty() {
        cells.push(inline(cell.trim()));
        rows.push(TabularRow::Cells(cells));
    }
    Some(Kind::TabularBlock { alignments, rows })
}
fn figure(mut s: &str) -> Kind {
    let mut images = vec![];
    let mut outer = String::new();
    while let Some((before, after)) = s.split_once(r"\begin{subfigure}") {
        outer.push_str(before);
        let Some((body, next)) = after.split_once(r"\end{subfigure}") else {
            break;
        };
        if let Some(path) = command(body, r"\includegraphics") {
            images.push(Picture {
                path,
                caption: command(body, r"\caption"),
                sub: true,
            });
        }
        s = next;
    }
    outer.push_str(s);
    if images.is_empty()
        && let Some(path) = command(&outer, r"\includegraphics")
    {
        images.push(Picture {
            path,
            caption: None,
            sub: false,
        });
    }
    Kind::FigureBlock {
        images,
        caption: command(&outer, r"\caption"),
    }
}
fn environment(name: &str, body: &str, count: usize) -> Option<Kind> {
    let (opts, rest) = options(body);
    let prop = |key: &str| -> Option<String> {
        let value = opts
            .split_once(key)?
            .1
            .trim_start()
            .strip_prefix('=')?
            .trim_start();
        Some(
            arg(value)
                .map_or_else(|| value.split(',').next().unwrap_or("").trim(), |v| v.0)
                .into(),
        )
    };
    Some(match name.trim_end_matches('*') {
        "figure" => figure(body),
        "lstlisting" => Kind::ListingBlock {
            language: prop("language"),
            caption: prop("caption"),
            code: rest.trim_matches(['\n', '\r']).into(),
        },
        "tikzpicture" => Kind::TikzPlaceholder { line_count: count },
        "table" => {
            let (name, body_inner) =
                ["tabularx", "tabular", "longtable"]
                    .into_iter()
                    .find_map(|name| {
                        let (_, rest) = body.split_once(&format!(r"\begin{{{name}}}"))?;
                        Some((name, rest.split_once(&format!(r"\end{{{name}}}"))?.0))
                    })?;
            Kind::TableBlock {
                grid: Box::new(environment(name, body_inner, count)?),
                caption: command(body, r"\caption"),
            }
        }
        "tabular" => return table(body),
        "tabularx" => return table(options(arg(body)?.1).1),
        "longtable" => {
            return table(
                &[r"\endfirsthead", r"\endhead", r"\endfoot", r"\endlastfoot"]
                    .iter()
                    .fold(body.to_owned(), |text, cmd| text.replace(cmd, "")),
            );
        }
        "algorithm" | "algorithmic" | "algpseudocode" => Kind::Algorithm {
            caption: command(body, r"\caption"),
            statements: algorithm(rest),
            wrapper: name == "algorithm",
        },
        "quote" | "quotation" | "tcolorbox" | "framed" | "mdframed" => Kind::Boxed {
            quote: matches!(name, "quote" | "quotation"),
            title: prop("title"),
            body: inline(rest.trim()),
        },
        "multicols" => {
            let (n, text) = arg(rest)?;
            Kind::Columns {
                count: n.trim().parse::<usize>().ok()?.max(1),
                content: column_parts(text),
            }
        }
        "minipage" => return minipages(body),
        _ if display_math(name) => Kind::DisplayMath {
            latex: clean_equation(body),
            numbered: !name.ends_with('*')
                && !matches!(name, "displaymath" | "cases" | "dcases" | "rcases"),
            env_name: name.into(),
        },
        "abstract" | "theorem" | "lemma" | "definition" | "proposition" | "corollary"
        | "remark" | "proof" | "assumption" | "hypothesis" | "notation" | "example" | "claim"
        | "problem" | "solution" => Kind::CalloutBlock {
            kind: name.into(),
            title: (!opts.is_empty()).then(|| inline(opts)),
            body: inline(rest.trim()),
        },
        "enumerate" | "itemize" | "description" => Kind::ListBlock {
            ordered: name == "enumerate",
            items: body
                .split(r"\item")
                .skip(1)
                .map(|item| {
                    let (label, text) = options(item);
                    ListItem {
                        label: (!label.is_empty()).then(|| inline(label)),
                        body: inline(text.trim()),
                    }
                })
                .collect(),
        },
        _ => return None,
    })
}
const HEADINGS: [&str; 5] = [
    r"\part",
    r"\chapter",
    r"\section",
    r"\subsection",
    r"\subsubsection",
];
fn heading(s: &str) -> Option<(u8, &str)> {
    HEADINGS.iter().enumerate().find_map(|(i, h)| {
        let tail = s.strip_prefix(h)?.trim_start_matches('*');
        (!tail.starts_with(|c: char| c.is_ascii_alphabetic())).then_some((i as u8, tail))
    })
}
fn clean(s: &str) -> &str {
    let mut escaped = false;
    for (i, c) in s.char_indices() {
        if c == '%' && !escaped {
            return &s[..i];
        }
        escaped = c == '\\' && !escaped;
    }
    s
}
fn preamble_command(s: &str) -> bool {
    let name = s
        .strip_prefix('\\')
        .unwrap_or_default()
        .split(|c: char| !c.is_ascii_alphabetic())
        .next()
        .unwrap_or_default();
    matches!(
        name,
        "documentclass"
            | "usepackage"
            | "newcommand"
            | "renewcommand"
            | "providecommand"
            | "DeclareMathOperator"
            | "geometry"
            | "setlength"
            | "newtheorem"
            | "hypersetup"
            | "graphicspath"
            | "definecolor"
            | "pagestyle"
    )
}

fn preamble(lines: &[&str]) -> Option<(usize, usize)> {
    let start = lines.iter().position(|s| !s.trim().is_empty())?;
    if let Some(end) = lines
        .iter()
        .position(|s| s.trim_start().starts_with(r"\begin{document}"))
    {
        return (end > start).then_some((start, end));
    }
    if !preamble_command(lines[start].trim()) {
        return None;
    }
    let mut end = start;
    for (i, line) in lines.iter().enumerate().skip(start) {
        let t = line.trim();
        if t.is_empty() {
            continue;
        }
        if !preamble_command(t)
            && ![r"\title{", r"\date{", r"\author{"]
                .iter()
                .any(|s| t.starts_with(s))
        {
            break;
        }
        end = i + 1;
    }
    Some((start, end))
}

fn parse_kind(key: &str, count: usize) -> Option<Kind> {
    let s = key.trim();
    if count == 1 && !s.starts_with(r"\begin") && clean(key) != key {
        let code = clean(key);
        let mut kind = parse_kind(code, count)?;
        if let Kind::Section { title: spans, .. } | Kind::TextParagraph { spans } = &mut kind {
            spans.push(InlineSpan::Comment(key[code.len()..].into()));
        }
        return Some(kind);
    }
    if spacing(s) || matches!(s, r"\twocolumn" | r"\onecolumn") {
        return Some(Kind::TextParagraph { spans: vec![] });
    }
    if matches!(s, r"\begin{document}" | r"\end{document}") {
        return Some(Kind::TextParagraph {
            spans: vec![InlineSpan::Marker],
        });
    }
    if matches!(
        s,
        r"\begin{center}" | r"\end{center}" | r"\begin{flushleft}" | r"\end{flushleft}"
    ) {
        return Some(Kind::TextParagraph { spans: vec![] });
    }
    if let Some((level, tail)) = heading(s) {
        let (title, _) = arg(options(tail).1)?;
        return Some(Kind::Section {
            level,
            numbered: !s.starts_with(&format!("{}*", HEADINGS[level as usize])),
            title: inline(title),
        });
    }
    if let Some((name, body)) = s.strip_prefix(r"\begin").and_then(arg) {
        let body = body.strip_suffix(&format!(r"\end{{{name}}}"))?;
        return environment(name, body, count);
    }
    for (open, close) in [("$$", "$$"), (r"\[", r"\]")] {
        if let Some(body) = s.strip_prefix(open) {
            return Some(Kind::DisplayMath {
                latex: strip_labels(body.strip_suffix(close)?),
                numbered: false,
                env_name: open.into(),
            });
        }
    }
    if s.starts_with(r"\end{") {
        return None;
    }
    if [r"\title{", r"\author{", r"\date{"]
        .iter()
        .any(|v| s.starts_with(v))
    {
        return None;
    }
    Some(Kind::TextParagraph { spans: inline(key) })
}

fn units(input: &str) -> String {
    let mut text = String::new();
    let mut rest = input;
    while let Some((before, after)) = rest.split_once('\\') {
        text.push_str(before.trim());
        let n = after.bytes().take_while(u8::is_ascii_alphabetic).count();
        let token = &after[..n];
        text.push_str(match token {
            "meter" | "metre" => "m",
            "second" => "s",
            "kilogram" => "kg",
            "gram" => "g",
            "newton" => "N",
            "pascal" => "Pa",
            "hertz" => "Hz",
            "degree" => "°",
            "celsius" | "degreeCelsius" => "°C",
            "percent" => "%",
            "micro" => "µ",
            "milli" => "m",
            "kilo" => "k",
            "mega" => "M",
            "giga" => "G",
            "per" => "/",
            "squared" => "²",
            "cubed" => "³",
            "ampere" => "A",
            "volt" => "V",
            "watt" => "W",
            "ohm" => "Ω",
            "kelvin" => "K",
            "joule" => "J",
            "nano" => "n",
            "centi" => "c",
            _ => token,
        });
        rest = &after[n..];
    }
    text.push_str(rest.trim());
    text
}

fn algorithm(body: &str) -> Vec<Statement> {
    static COMMAND: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"(?i)\\(State|Return|Require|Ensure|Function|EndFunction|If|ElsIf|Else|EndIf|For|EndFor|While|EndWhile|Repeat|Until|Procedure|EndProcedure|ForAll)\b").unwrap()
    });
    let mut source = body.to_string();
    for env in ["algorithmic", "algpseudocode"] {
        source = source.replace(&format!(r"\end{{{env}}}"), "");
        if let Some((_, s)) = source.split_once(&format!(r"\begin{{{env}}}")) {
            source = options(s).1.into();
        }
    }
    let matches: Vec<_> = COMMAND.find_iter(&source).collect();
    let mut depth = 0usize;
    let mut statements = vec![];
    for (i, m) in matches.iter().enumerate() {
        let cmd = m.as_str()[1..].to_ascii_lowercase();
        let raw = source[m.end()..matches.get(i + 1).map_or(source.len(), |m| m.start())].trim();
        let body = strip_labels(raw);
        if cmd == "state" && body.is_empty() {
            continue;
        }
        let mut content = body.as_str();
        let mut function = String::new();
        if let Some((first, tail)) = arg(content) {
            if let Some((params, _)) = arg(tail)
                && matches!(cmd.as_str(), "function" | "procedure")
            {
                function.push_str(&format!("{first}({params})"));
                content = &function;
            } else if tail.trim().is_empty() {
                content = first;
            }
        }
        if cmd.starts_with("end") || matches!(cmd.as_str(), "else" | "elsif" | "until") {
            depth = depth.saturating_sub(1);
        }
        let opens = matches!(
            cmd.as_str(),
            "if" | "else"
                | "elsif"
                | "while"
                | "for"
                | "forall"
                | "function"
                | "procedure"
                | "repeat"
        );
        statements.push(Statement {
            command: cmd,
            indent: depth,
            body: inline(content),
        });
        if opens {
            depth += 1;
        }
    }
    statements
}

fn column_parts(body: &str) -> Vec<ColumnPart> {
    let mut parts = vec![];
    for (i, chunk) in body.split(r"\columnbreak").enumerate() {
        if i != 0 {
            parts.push(ColumnPart::Break(i));
        }
        for line in chunk.trim().lines() {
            parts.push(ColumnPart::Line(inline(line.trim())));
        }
    }
    parts
}
fn spacing(mut s: &str) -> bool {
    while !s.trim_start().is_empty() {
        s = s.trim_start();
        if let Some(next) = [r"\hfill", r"\quad", r"\qquad"]
            .iter()
            .find_map(|v| s.strip_prefix(v))
        {
            s = next;
        } else if let Some((_, next)) = s
            .strip_prefix(r"\hspace")
            .and_then(|v| arg(v.trim_start_matches('*')))
        {
            s = next;
        } else {
            return false;
        }
    }
    true
}
fn minipages(mut body: &str) -> Option<Kind> {
    let mut pages = vec![];
    loop {
        let (width, rest) = arg(options(body).1)?;
        let (text, tail) = rest.split_once(r"\end{minipage}").unwrap_or((rest, ""));
        pages.push(Mini {
            width: width.into(),
            content: column_parts(text),
        });
        if tail.is_empty() {
            break;
        }
        let (space, next) = tail.split_once(r"\begin{minipage}")?;
        if !spacing(space) {
            return None;
        }
        body = next;
    }
    Some(Kind::Minipages(pages))
}

fn clean_equation(row: &str) -> String {
    strip_labels(row)
        .replace(r"\nonumber", "")
        .replace(r"\notag", "")
        .trim()
        .into()
}

// Ignore separators in nested environments, grouped text and escaped commands.
pub(super) fn split_math(source: &str, alignment: bool) -> Vec<&str> {
    let mut parts = vec![];
    let (mut start, mut i, mut depth, mut braces) = (0, 0, 0usize, 0usize);
    while i < source.len() {
        let tail = &source[i..];
        if tail.starts_with(r"\begin{") {
            depth += 1;
        }
        if tail.starts_with(r"\end{") {
            depth = depth.saturating_sub(1);
        }
        let sep = if alignment { "&" } else { r"\\" };
        if depth == 0 && braces == 0 && tail.starts_with(sep) {
            parts.push(&source[start..i]);
            i += sep.len();
            if !alignment {
                let rest = options(source[i..].trim_start_matches('*')).1;
                i = source.len() - rest.len();
            }
            start = i;
            continue;
        }
        let ch = tail.chars().next().unwrap();
        i += ch.len_utf8();
        match ch {
            '\\' => i += source[i..].chars().next().map_or(0, char::len_utf8),
            '{' => braces += 1,
            '}' => braces = braces.saturating_sub(1),
            _ => {}
        }
    }
    parts.push(&source[start..]);
    parts
}

fn label_keys(text: &str) -> impl Iterator<Item = &str> {
    text.match_indices(r"\label").filter_map(|(i, _)| {
        (!escaped(text, i))
            .then(|| arg(&text[i + 6..]))
            .flatten()
            .map(|(s, _)| s.trim())
            .filter(|s| !s.is_empty())
    })
}

fn equation_rows(
    source: &str,
    env: &str,
    numbered: bool,
    next_eq_num: &mut usize,
    labels: &mut HashMap<String, LabelTarget>,
) -> Vec<EquationRow> {
    let base = env.trim_end_matches('*');
    let mut body = source.trim();
    if let Some((_, rest)) = body.strip_prefix(r"\begin").and_then(arg) {
        body = rest
            .strip_suffix(&format!(r"\end{{{env}}}"))
            .unwrap_or(rest);
    } else {
        body = body
            .strip_prefix(env)
            .and_then(|s| s.strip_suffix(if env == "$$" { "$$" } else { r"\]" }))
            .unwrap_or(body);
    }
    if base == "alignat"
        && let Some((_, rest)) = arg(body)
    {
        body = rest;
    }
    let rows = if matches!(base, "multline" | "cases" | "dcases" | "rcases") {
        vec![body]
    } else {
        split_math(body, false)
    };
    let mut result = vec![];
    for row in rows {
        let mut latex = clean_equation(row);
        if latex.is_empty() {
            continue;
        }
        if base == "eqnarray" {
            latex = split_math(&latex, true).iter().map(|s| s.trim()).collect();
        }
        let mut item = EquationRow {
            latex,
            ..Default::default()
        };
        if numbered && !row.contains(r"\notag") && !row.contains(r"\nonumber") {
            let num = *next_eq_num;
            *next_eq_num += 1;
            item.number = Some(num);
            for key in label_keys(row) {
                item.right_number = Some(num);
                labels.insert(
                    key.into(),
                    LabelTarget {
                        kind: LabelKind::Equation,
                        number: num.to_string(),
                    },
                );
            }
        }
        result.push(item);
    }
    result
}

fn index_labels(
    blocks: &mut [Block],
    lines: &[&str],
    raw: &[&str],
) -> HashMap<String, LabelTarget> {
    let mut labels = HashMap::new();
    let mut sections = [0usize; 5];
    let mut next_eq_num: usize = 1;
    let mut counters = HashMap::<String, usize>::new();
    let mut current = None;
    let mut previous_mini = None;
    let mut note = 1;
    let fleqn = lines
        .iter()
        .any(|l| l.trim_start().starts_with(r"\documentclass") && l.contains("fleqn"));
    let mut alignment = None;
    let mut stack = Vec::new();
    for block in blocks {
        let meta = Arc::make_mut(&mut block.meta);
        let body = &lines[block.start_line..=block.end_line];
        meta.first_note = note;
        match body[0].trim() {
            r"\begin{center}" | r"\begin{flushleft}" => {
                stack.push(alignment);
                alignment = Some(body[0].contains("flushleft"));
            }
            r"\end{center}" | r"\end{flushleft}" => alignment = stack.pop().flatten(),
            r"\centering" => alignment = Some(false),
            r"\raggedright" => alignment = Some(true),
            _ => {}
        }
        meta.alignment = body
            .iter()
            .find_map(|l| {
                let line = l.trim_start();
                if line.starts_with(r"\centering") {
                    Some(false)
                } else if line.starts_with(r"\raggedright") {
                    Some(true)
                } else {
                    None
                }
            })
            .or(alignment)
            .or_else(|| {
                (fleqn && matches!(&*block.kind, Kind::DisplayMath { .. })).then_some(true)
            });
        if !matches!(
            &*block.kind,
            Kind::ListingBlock { .. } | Kind::PreambleHidden { .. } | Kind::TikzPlaceholder { .. }
        ) {
            note += body
                .iter()
                .map(|l| l.matches(r"\footnote").count())
                .sum::<usize>();
        }
        if matches!(&*block.kind, Kind::Minipages(_)) {
            meta.adjacent = previous_mini.is_some_and(|end: usize| {
                raw[end..block.start_line]
                    .iter()
                    .all(|line| !line.trim().is_empty() && spacing(clean(line)))
            });
            previous_mini = Some(block.end_line + 1);
        }
        let numbered = match &*block.kind {
            Kind::Section {
                level, numbered, ..
            } => {
                let level = *level as usize;
                current = numbered.then(|| {
                    sections[level] += 1;
                    sections[level + 1..].fill(0);
                    LabelTarget {
                        kind: LabelKind::Section,
                        number: sections[level.min(1)..=level]
                            .iter()
                            .filter(|&&v| v > 0)
                            .map(usize::to_string)
                            .collect::<Vec<_>>()
                            .join("."),
                    }
                });
                None
            }
            Kind::DisplayMath {
                env_name, numbered, ..
            } => {
                meta.rows = equation_rows(
                    &body.join("\n"),
                    env_name,
                    *numbered,
                    &mut next_eq_num,
                    &mut labels,
                );
                current = meta
                    .rows
                    .last()
                    .and_then(|r| r.number)
                    .map(|n| LabelTarget {
                        kind: LabelKind::Equation,
                        number: n.to_string(),
                    });
                continue;
            }
            Kind::TableBlock { .. } => Some(("table", LabelKind::Table)),
            Kind::FigureBlock { .. } => Some(("figure", LabelKind::Figure)),
            Kind::Algorithm { wrapper: true, .. } => Some(("algorithm", LabelKind::Algorithm)),
            Kind::CalloutBlock { kind, .. }
                if !kind.ends_with('*') && !matches!(kind.as_str(), "proof" | "abstract") =>
            {
                let mut display = kind.clone();
                display[..1].make_ascii_uppercase();
                Some((kind.as_str(), LabelKind::Theorem(display)))
            }
            Kind::TextParagraph { .. } => None,
            _ => {
                current = None;
                continue;
            }
        };
        if let Some((name, kind)) = numbered {
            let n = counters.entry(name.into()).or_default();
            *n += 1;
            meta.number = Some(*n);
            current = Some(LabelTarget {
                kind,
                number: n.to_string(),
            });
        }
        if let Some(target) = &current {
            for &line in body {
                for key in label_keys(line) {
                    labels.insert(key.into(), target.clone());
                }
            }
        }
    }
    labels
}

impl Parser {
    // Rope clones retain the revision identity. Only changed block bodies need new spans.
    pub fn parse(&mut self, rope: &Rope) -> &[Block] {
        if self
            .previous
            .as_ref()
            .is_some_and(|old| old.is_instance(rope))
        {
            return &self.blocks;
        }
        let mut cache = HashMap::new();
        self.blocks.clear();
        let source = rope.to_string();
        let mut offset = 0;
        let mut chars = 0;
        self.line_bounds.clear();
        let lines: Vec<_> = rope
            .lines()
            .map(|line| {
                let start = offset;
                offset += line.len_bytes();
                let text = &source[start..offset];
                let ending = text.len() - text.trim_end_matches(['\r', '\n']).len();
                self.line_bounds
                    .push((chars, chars + line.len_chars() - ending));
                chars += line.len_chars();
                source[start..offset].trim_end_matches([
                    '\r', '\n', '\u{b}', '\u{c}', '\u{85}', '\u{2028}', '\u{2029}',
                ])
            })
            .collect();
        let cleaned: Vec<_> = lines.iter().map(|s| clean(s)).collect();
        let hidden = preamble(&cleaned);
        let mut two = false;
        let mut resources = Vec::new();
        for (index, line) in cleaned.iter().enumerate() {
            if let Some((opts, _)) = line.trim().strip_prefix(r"\documentclass").map(options) {
                two = opts.split(',').any(|o| o.trim() == "twocolumn");
            }
            if let Some(file) = command(line, r"\addbibresource") {
                resources.push(file);
            }
            if hidden.is_some_and(|(_, end)| index < end) {
                if line.trim() == r"\twocolumn" {
                    two = true;
                }
                if line.trim() == r"\onecolumn" {
                    two = false;
                }
            }
        }
        let doc = std::cell::OnceCell::new();
        let mut missing_closers = std::collections::HashSet::new();
        let mut i = 0;
        while i < lines.len() {
            let start = i;
            let s = cleaned[i].trim();
            i += 1;
            if s.is_empty() {
                continue;
            }
            if s.starts_with(r"\twocolumn") {
                two = true;
            }
            if s == r"\onecolumn" {
                two = false;
            }
            let kind = if matches!(
                s,
                r"\columnbreak" | r"\newpage" | r"\clearpage" | r"\cleardoublepage"
            ) {
                Arc::new(Kind::Divider {
                    column: two && matches!(s, r"\columnbreak" | r"\newpage"),
                })
            } else if let Some(tail) = s.strip_prefix(r"\printbibliography") {
                let (opts, _) = options(tail);
                let title = opts
                    .split_once("title")
                    .and_then(|(_, s)| s.trim_start().strip_prefix('='))
                    .map(|v| {
                        arg(v)
                            .map_or_else(|| v.split(',').next().unwrap_or("").trim(), |g| g.0)
                            .to_owned()
                    });
                Arc::new(Kind::BibliographyBlock {
                    title,
                    files: resources.clone(),
                })
            } else if let Some((files, _)) = s.strip_prefix(r"\bibliography").and_then(arg) {
                Arc::new(Kind::BibliographyBlock {
                    title: None,
                    files: files.split(',').map(|v| v.trim().into()).collect(),
                })
            } else if let Some((_, end)) = hidden.filter(|&(a, _)| a == start) {
                i = end;
                Arc::new(Kind::PreambleHidden {
                    line_count: end - start,
                })
            } else if s == r"\maketitle" {
                let doc = doc.get_or_init(|| cleaned.join("\n"));
                Arc::new(Kind::TitleBlock {
                    title: command(doc, r"\title"),
                    author: command(doc, r"\author"),
                    date: command(doc, r"\date"),
                })
            } else {
                let env = s.strip_prefix(r"\begin").and_then(arg);
                let raw = if matches!(env, Some(("lstlisting", _))) {
                    &lines
                } else {
                    &cleaned
                };
                let delimiter = if let Some((name, rest)) = env {
                    if display_math(name)
                        || matches!(
                            name.trim_end_matches('*'),
                            "figure"
                                | "lstlisting"
                                | "tikzpicture"
                                | "table"
                                | "tabular"
                                | "tabularx"
                                | "longtable"
                                | "algorithm"
                                | "algorithmic"
                                | "algpseudocode"
                                | "quote"
                                | "quotation"
                                | "framed"
                                | "mdframed"
                                | "tcolorbox"
                                | "minipage"
                                | "multicols"
                                | "abstract"
                                | "theorem"
                                | "lemma"
                                | "definition"
                                | "proposition"
                                | "corollary"
                                | "remark"
                                | "proof"
                                | "assumption"
                                | "hypothesis"
                                | "notation"
                                | "example"
                                | "claim"
                                | "problem"
                                | "solution"
                                | "itemize"
                                | "enumerate"
                                | "description"
                        )
                    {
                        Some((rest, format!(r"\end{{{name}}}")))
                    } else {
                        None
                    }
                } else {
                    s.strip_prefix("$$")
                        .map(|r| (r, "$$".into()))
                        .or_else(|| s.strip_prefix(r"\[").map(|r| (r, r"\]".into())))
                };
                if let Some((first, close)) = delimiter
                    && split_unescaped(first, &close).is_none()
                {
                    if missing_closers.contains(&close) {
                        continue;
                    }
                    let Some(end) = raw[i..]
                        .iter()
                        .position(|l| split_unescaped(l, &close).is_some())
                    else {
                        missing_closers.insert(close);
                        continue;
                    };
                    i += end + 1;
                }
                // Prose stays line-local so editing one line never exposes its neighbors.
                if matches!(env, Some(("minipage", _))) {
                    while let Some((_, after)) = cleaned[i - 1].rsplit_once(r"\begin{minipage}")
                        && !after.contains(r"\end{minipage}")
                    {
                        let Some(end) = cleaned[i..]
                            .iter()
                            .position(|l| l.contains(r"\end{minipage}"))
                        else {
                            break;
                        };
                        i += end + 1;
                    }
                }
                let mut key = raw[start..i].join("\n");
                if matches!(env, Some(("minipage", _)))
                    && let Some((_, suffix)) = key.rsplit_once(r"\end{minipage}")
                    && spacing(suffix)
                {
                    key.truncate(key.len() - suffix.len());
                }
                if env.is_none()
                    && i == start + 1
                    && lines[start] != cleaned[start]
                    && !s.starts_with("$$")
                    && !s.starts_with(r"\[")
                {
                    key = lines[start].into();
                }
                let parsed = self
                    .cache
                    .get(&key)
                    .or_else(|| cache.get(&key))
                    .cloned()
                    .or_else(|| parse_kind(&key, i - start).map(Arc::new));
                let Some(value) = parsed else {
                    continue;
                };
                cache.insert(key, value.clone());
                value
            };
            self.blocks.push(Block {
                start_line: start,
                end_line: i - 1,
                kind,
                meta: Arc::default(),
            });
        }
        let labels = index_labels(&mut self.blocks, &cleaned, &lines);
        if labels != self.labels {
            self.labels = labels;
            self.label_revision += 1;
        }
        self.cache = cache;
        self.previous = Some(rope.clone());
        &self.blocks
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::Strings;
    use crate::preview::renderer::rich::reference;
    #[test]
    fn document_marker_and_scoped_alignment_survive_projection() {
        let mut parser = Parser::default();
        let doc = Rope::from_str(
            r"\documentclass[fleqn]{article}
\begin{document}
$$a$$
\begin{center}
$$b$$
\end{center}
$$c$$
\end{document}",
        );
        let blocks = parser.parse(&doc);
        assert!(
            matches!(&*blocks[1].kind,Kind::TextParagraph{spans} if matches!(&spans[..],[InlineSpan::Marker]))
        );
        let alignments: Vec<_> = blocks
            .iter()
            .filter(|b| matches!(&*b.kind, Kind::DisplayMath { .. }))
            .map(|b| b.meta.alignment)
            .collect();
        assert_eq!(alignments, [Some(true), Some(false), Some(true)]);
    }
    #[test]
    fn sequential_numbers_ignore_suppressed_starred_and_empty_rows() {
        let mut parser = Parser::default();
        let doc = Rope::from_str(
            r"\begin{equation}a+b\end{equation}
\begin{align}
a &= 1 \\
b &= 2 \nonumber \\
c &= 3 \label{eq:third}\\
\end{align}
\begin{align*}d &= 4 \label{ignored}\end{align*}
\begin{eqnarray} e & = & 5 \label{eq:fourth}\end{eqnarray}
\eqref{eq:third} \ref{eq:fourth}",
        );
        let blocks = parser.parse(&doc);
        let rows: Vec<_> = blocks.iter().flat_map(|b| b.meta.rows.iter()).collect();
        assert_eq!(
            rows.iter()
                .map(|r| (r.number, r.right_number))
                .collect::<Vec<_>>(),
            [
                (Some(1), None),
                (Some(2), None),
                (None, None),
                (Some(3), Some(3)),
                (None, None),
                (Some(4), Some(4))
            ]
        );
        assert_eq!(rows[5].latex, "e=5");
        assert!(!rows[2].latex.contains(r"\nonumber"));
        let s = Strings::default();
        assert_eq!(reference("eqref", "eq:third", &parser.labels, &s), "(3)");
        assert_eq!(reference("ref", "eq:fourth", &parser.labels, &s), "4");
        assert_eq!(
            reference("cref", "eq:third, eq:fourth", &parser.labels, &s),
            "eq. (3), eq. (4)"
        );
        assert!(!parser.labels.contains_key("ignored"));
    }
    #[test]
    fn nested_math_rows_and_multline_have_one_owner() {
        let mut parser = Parser::default();
        let doc = Rope::from_str(
            r"\begin{alignat}{2}
a &=\begin{cases}a&b\\c&d\end{cases}\label{case}\\
b &=\begin{bmatrix}a\\b\end{bmatrix}\notag\\
c &=\begin{split}a\\b\end{split}\label{split}
\end{alignat}
\begin{multline}a\\b\label{multi}\end{multline}
\begin{multline}a\\b\notag\end{multline}
\begin{displaymath}z\end{displaymath}
\begin{flalign}z\label{last}\end{flalign}",
        );
        let blocks = parser.parse(&doc);
        assert_eq!(blocks[0].meta.rows.len(), 3);
        assert!(!blocks[0].meta.rows[0].latex.contains("{2}"));
        for (key, n) in [("case", "1"), ("split", "2"), ("multi", "3"), ("last", "4")] {
            assert_eq!(parser.labels[key].number, n);
        }
    }
    #[test]
    fn column_transitions_respect_paragraphs_and_local_column_counts() {
        let mut parser = Parser::default();
        let doc = Rope::from_str(
            r"\documentclass[11pt,twocolumn]{article}
\begin{document}
\columnbreak
\newpage
\clearpage
\begin{minipage}[t]{.4\linewidth}A\end{minipage}\hfill%
\begin{minipage}{.4\linewidth}B\end{minipage}

\begin{minipage}{.4\linewidth}C\end{minipage}
\begin{multicols}{3}
A\columnbreak B\columnbreak C
\end{multicols}
\onecolumn
\newpage",
        );
        let b = parser.parse(&doc);
        let dividers: Vec<_> = b
            .iter()
            .filter_map(|b| {
                if let Kind::Divider { column } = &*b.kind {
                    Some(*column)
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(dividers, [true, true, false, false]);
        let mini: Vec<_> = b
            .iter()
            .filter(|b| matches!(&*b.kind, Kind::Minipages(_)))
            .map(|b| b.meta.adjacent)
            .collect();
        assert_eq!(mini, [false, true, false]);
        let Kind::Columns { count, content } = &*b.iter().find(|b| b.start_line == 9).unwrap().kind
        else {
            panic!("Expected columns")
        };
        assert_eq!(*count, 3);
        assert!(matches!(content[1], ColumnPart::Break(1)));
        assert!(matches!(content[3], ColumnPart::Break(2)));
        let s = Strings::default();
        assert_eq!(s.next_column, "─── next column ───");
        assert_eq!(s.page_break, "─── page break ───");
    }
    #[test]
    fn typed_references_and_independent_counters() {
        let doc = Rope::from_str(
            r"\begin{table*}\caption{Test}\label{tab}\begin{tabularx}{\linewidth}{lX}a&b\\\end{tabularx}\end{table*}
\begin{figure*}\caption{Example}\label{fig}\end{figure*}
\begin{theorem}[Claim]\label{thm}A\end{theorem}
\begin{assumption}B\label{assume}\end{assumption}
\begin{theorem}C\label{second}\end{theorem}
\begin{proof}D\end{proof}
\begin{algorithm}\caption{Foo}\label{alg}\begin{algorithmic}\If{$x$}\Return $y$\EndIf\end{algorithmic}\end{algorithm}
\begin{longtable}{lr}A&B\\\endfirsthead C&D\\\endlastfoot\end{longtable}",
        );
        let mut parser = Parser::default();
        let b = parser.parse(&doc);
        assert!(
            matches!(&*b[6].kind,Kind::Algorithm{statements,..} if statements[1].indent==1 && statements[2].indent==0)
        );
        assert!(matches!(&*b[7].kind,Kind::TabularBlock{rows,..} if rows.len()==2));
        let s = Strings::default();
        let keys = "tab,fig,thm,assume,second,alg";
        assert_eq!(
            reference("cref", keys, &parser.labels, &s),
            "table 1, fig. 1, theorem 1, assumption 1, theorem 2, alg. 1"
        );
        assert_eq!(
            reference("Cref", keys, &parser.labels, &s),
            "Table 1, Fig. 1, Theorem 1, Assumption 1, Theorem 2, Algorithm 1"
        );
        assert_eq!(units(r"\kilo\meter\per\second\squared"), "km/s²");
        assert!(
            matches!(&inline(r"\qty{3.4}{\micro\second}")[0],InlineSpan::Text(v) if v=="3.4 µs")
        );
    }
    #[test]
    fn nested_styles_and_escaped_delimiters() {
        let spans = inline(
            r"\noindent\textbf{\textit{nested {words}}} \$5 $x^2$ \(a+b\)\smallskip\vspace{2em}",
        );
        assert!(
            matches!(&spans[0],InlineSpan::Styled(b,inner) if b=="textbf" &&
            matches!(&inner[..],[InlineSpan::Styled(i,t)] if i=="textit" &&
                matches!(&t[..],[InlineSpan::Text(text)] if text=="nested {words}")))
        );
        assert!(matches!(&spans[2],InlineSpan::Text(t) if t=="$"));
        let math: Vec<_> = spans
            .iter()
            .filter_map(|s| {
                if let InlineSpan::Math(m) = s {
                    Some(m.as_str())
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(math, [r"$x^2$", r"\(a+b\)"]);
        assert!(matches!(spans.last(), Some(InlineSpan::Math(_))));
    }
    #[test]
    fn preamble_and_numbered_references_follow_revisions() {
        let doc = Rope::from_str(
            r"\documentclass{article}
\usepackage{amsmath}
\title{Vector $x$}
\begin{document}
\maketitle
\section{A \emph{title}}\label{sec:a}
\subsection{Nested}\label{sec:b}
\begin{align}
 x &= 1 \label{eq:x}\\
 y &= 2 \label{eq:y}
\end{align}
\begin{equation*}a\label{ignored}\end{equation*}
\ref{sec:a} and \eqref{eq:y}",
        );
        let mut parser = Parser::default();
        let blocks = parser.parse(&doc);
        assert!(matches!(
            &*blocks[0].kind,
            Kind::PreambleHidden { line_count: 3 }
        ));
        assert!(matches!(&*blocks[2].kind,Kind::TitleBlock{title:Some(v),..} if v=="Vector $x$"));
        let align = &blocks[5];
        assert_eq!((align.start_line, align.end_line), (7, 10));
        assert!(
            matches!(&*align.kind,Kind::DisplayMath{env_name,latex,numbered:true}
            if env_name=="align" && !latex.contains(r"\label") && latex.contains(r"\\"))
        );
        let first = blocks[0].kind.clone();
        assert!(Arc::ptr_eq(&first, &parser.parse(&doc.clone())[0].kind));
        for (label, n) in [
            ("sec:a", "1"),
            ("sec:b", "1.1"),
            ("eq:x", "1"),
            ("eq:y", "2"),
        ] {
            assert_eq!(parser.labels[label].number, n);
        }
        assert!(!parser.labels.contains_key("ignored"));
        parser.parse(&Rope::from_str("no labels"));
        assert!(parser.labels.is_empty());
    }
    #[test]
    fn five_subfigures_keep_the_outer_caption() {
        let mut source = String::from("\\begin{figure}\n");
        for i in 0..5 {
            source.push_str(&format!(r"\begin{{subfigure}}[b]{{.3\linewidth}}\includegraphics[width=\linewidth]{{{i}.png}}\caption{{Cell {i}}}\end{{subfigure}}"));
            source.push('\n');
        }
        source.push_str(r"\caption{All five}\end{figure}");
        let mut parser = Parser::default();
        let blocks = parser.parse(&Rope::from_str(&source));
        let Kind::FigureBlock { images, caption } = &*blocks[0].kind else {
            panic!("Expected a figure")
        };
        assert_eq!(
            images.chunks(3).map(|c| c.len()).collect::<Vec<_>>(),
            [3, 2]
        );
        assert_eq!(images[4].caption.as_deref(), Some("Cell 4"));
        assert_eq!(caption.as_deref(), Some("All five"));
    }
    #[test]
    fn column_specs_and_escaped_ampersands() {
        let Kind::TabularBlock { alignments, rows } =
            table(r"{|p{2cm}|cr|}\toprule A \& B & $x$ & C \\\cline{2-3}\bottomrule").unwrap()
        else {
            panic!("Expected a table")
        };
        assert_eq!(
            alignments,
            [ColAlign::Left, ColAlign::Center, ColAlign::Right]
        );
        assert!(
            matches!(&rows[1],TabularRow::Cells(c) if c.len()==3 && matches!(&c[1][0],InlineSpan::Math(_)))
        );
        assert!(matches!(rows[2], TabularRow::Rule(Some((2, 3)))));
    }
    #[test]
    fn malformed_unicode_and_incomplete_groups_are_safe() {
        let mut parser = Parser::default();
        for s in [
            r"\begin{tabular}{p{2cm}\cline{0-999999999999999999999999}\end{tabular}",
            r"\textcolor{blüe}{\textbf{π}\$ \(",
            r"\begin{align}α &= \frac{",
            r"\begin{figure}\begin{subfigure}☀\end{figure}",
            r"\section*[short]{unclosed",
            r"\begin{lstlisting}[language={Rust}\end{lstlisting}",
            r"\🌟$\label{a",
        ] {
            for (i, _) in s.char_indices().chain([(s.len(), ' ')]) {
                parser.parse(&Rope::from_str(&s[..i]));
            }
        }
        inline(&format!("{}x{}", r"\textbf{".repeat(512), "}".repeat(512)));
    }
    #[test]
    fn partial_input_and_incremental_ranges() {
        let mut parser = Parser::default();
        let text = "\\title{A {nested} title}\r\n\\author{Ada}\r\n\\date{Now}\r\n\\maketitle\r\n\\section*{First}\r\nHello \\textbf{world} $x$.\r\n\\begin{align*}\r\nx&=1\r\n\\end{align*}";
        for (i, _) in text.char_indices() {
            parser.parse(&Rope::from_str(&text[..i]));
        }
        let blocks = parser.parse(&Rope::from_str(text));
        assert!(
            matches!(&*blocks[0].kind,Kind::TitleBlock{title:Some(title),author:Some(_),date:Some(_)} if title=="A {nested} title")
        );
        assert_eq!((blocks[3].start_line, blocks[3].end_line), (6, 8));
        let old = blocks[2].kind.clone();
        let updated = parser.parse(&Rope::from_str(&format!("\n{text}")));
        assert_eq!(updated[2].start_line, 6);
        assert!(Arc::ptr_eq(&old, &updated[2].kind));
    }
    #[test]
    fn figure_table_and_listing() {
        let mut parser = Parser::default();
        let doc = Rope::from_str(
            r"\begin{figure}
\begin{subfigure}[b]{.5\linewidth}\includegraphics[width=\linewidth]{foo.png}\caption{Left}\end{subfigure}
\begin{subfigure}{.5\linewidth}\includegraphics{bar.png}\caption{Right}\end{subfigure}
\caption{Both}
\end{figure}
\begin{tabular}{lr}
\toprule A & $x$ \\
\midrule B & C \\
\bottomrule
\end{tabular}
\begin{lstlisting}[language=Rust,caption={Code, sample}]
let x = 10 % 3;
\end{lstlisting}",
        );
        let blocks = parser.parse(&doc);
        assert!(
            matches!(&*blocks[0].kind,Kind::FigureBlock{images,caption:Some(c)} if images.len()==2&&images[0].path=="foo.png"&&c=="Both")
        );
        assert!(matches!(&*blocks[1].kind,Kind::TabularBlock{rows,..} if rows.len()==5));
        assert!(
            matches!(&*blocks[2].kind,Kind::ListingBlock{caption:Some(c),code,language:Some(l)} if l=="Rust" && c=="Code, sample"&&code.contains('%'))
        );
    }
}
