//! Reads enough LaTeX to draw it.
//!
//! The idea: it is not TeX and does not try to be. The text is cut into blocks (section,
//! paragraph, formula, figure, table), and each block keeps the lines it came from. What
//! is not recognized appears as it was written, and never disappears. A block that did
//! not change is reused, so typing costs the block one types in.
//!
//! Equation numbers, citations and references come from a walk through the whole project.
//! In: the text. Out: blocks with their lines.
use crate::{format::Format, latex::display_math};
use ropey::Rope;
use std::path::{Path, PathBuf};
use std::{
    borrow::Cow,
    collections::{BTreeMap, HashMap},
    sync::Arc,
};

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
    pub equation_source: String,
    /// The number of the first equation inside this block, if there is one.
    pub first_equation: usize,
    pub first_note: usize,
    pub adjacent: bool,
    pub outline_files: Vec<Option<PathBuf>>,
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

/// What separates the text before from the text after.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cut {
    /// A line, without changing place.
    Rule,
    Column,
    Page,
}
impl Cut {
    /// The command alone on the line. In two columns, `\\newpage` only goes to the next
    /// column.
    pub(super) fn of(line: &str, two_columns: bool) -> Option<Self> {
        match line.trim() {
            r"\columnbreak" | r"\newpage" if two_columns => Some(Self::Column),
            r"\columnbreak" | r"\newpage" | r"\pagebreak" | r"\clearpage" | r"\cleardoublepage" => {
                Some(Self::Page)
            }
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
pub enum InlineSpan {
    Marker,
    Text(String),
    Styled(String, Vec<InlineSpan>),
    Math(String),
    /// A displayed formula in the middle of a theorem or of a list: the environment and
    /// the whole range.
    Display(String, String),
    RawMath(String),
    Pill {
        command: String,
        key: String,
    },
    /// The commands that are not drawn appear as in the common editor.
    Source(String),
    Link(String, String),
    Note {
        footnote: bool,
        body: String,
    },
    Comment(String),
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ColAlign {
    Left,
    Center,
    Right,
}
#[derive(Debug, Clone)]
pub struct ListItem {
    pub line: usize,
    pub last: usize,
    // The end of this item, with the lists inside. A continuation has no new mark.
    pub item_end: Option<usize>,
    pub depth: usize,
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
    Divider(Cut),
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
        caption: Option<String>,
    },
    Outline(Vec<(usize, u8, Vec<InlineSpan>)>),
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
/// The blocks already read, by their text.
type Kinds = HashMap<String, Arc<Kind>, foldhash::fast::RandomState>;

/// The block of this text. What did not change goes from the old cache to the new one
/// with its key, without being read or copied.
fn remembered(
    old: &mut Kinds,
    new: &mut Kinds,
    text: Cow<str>,
    read: impl FnOnce(&str) -> Option<Kind>,
) -> Option<Arc<Kind>> {
    if let Some(kind) = new.get(&*text) {
        return Some(kind.clone());
    }
    let (key, kind) = match old.remove_entry(&*text) {
        Some(known) => known,
        None => {
            let kind = Arc::new(read(&text)?);
            (text.into_owned(), kind)
        }
    };
    new.insert(key, kind.clone());
    Some(kind)
}

#[derive(Default)]
pub struct Parser {
    /// Only to read: the consecutive lines of a paragraph are one block, as in TeX.
    pub(super) is_reading: bool,
    format: Option<Format>,
    document: Option<PathBuf>,
    root: Option<PathBuf>,
    revision: u64,
    previous: Option<Rope>,
    blocks: Vec<Block>,
    cache: Kinds,
    /// The theorems declared when `cache` was filled.
    theorems: BTreeMap<String, String>,
    sources: SourceCache,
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
/// Where `mark` appears in a line. The search of the library prepares a table on each
/// call, which is worth it for a book; in a line, finding the first byte is enough. With
/// this and the cache without copies, one letter in 20 thousand lines went from 7.6 to
/// 4.4 ms.
fn places<'a>(s: &'a str, mark: &'a str) -> impl Iterator<Item = usize> + 'a {
    memchr::memchr_iter(mark.as_bytes()[0], s.as_bytes())
        .filter(move |&i| s.as_bytes()[i..].starts_with(mark.as_bytes()))
}
fn command(s: &str, name: &str) -> Option<String> {
    places(s, name).find_map(|i| {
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
    let i = places(s, delimiter).find(|&i| !escaped(s, i))?;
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

// Each drawn letter keeps its original range in characters. The byte boundaries come only
// from the UTF-8 iterator, never from a cursor of the measured text.
pub(super) fn projected_chars(
    s: &str,
) -> impl Iterator<Item = (char, std::ops::Range<usize>)> + '_ {
    let mut chars = s.chars();
    let mut index = 0;
    std::iter::from_fn(move || {
        let start = index;
        let special = crate::latex::accent(chars.clone()).or_else(|| ligature(chars.as_str()));
        let (glyph, count) = if let Some(special) = special {
            chars.nth(special.1 - 1);
            special
        } else {
            (chars.next()?, 1)
        };
        index += count;
        Some((glyph, start..index))
    })
}
/// What TeX prints of the first characters, and how many they are.
fn ligature(s: &str) -> Option<(char, usize)> {
    [
        ("---", '—'),
        ("--", '–'),
        ("``", '“'),
        ("''", '”'),
        ("~", '\u{a0}'),
    ]
    .into_iter()
    .find(|(typed, _)| s.starts_with(typed))
    .map(|(typed, printed)| (printed, typed.len()))
}
fn prose(mut s: &str) -> String {
    let mut text = String::with_capacity(s.len());
    while let Some(c) = s.chars().next() {
        let (glyph, count) = ligature(s).unwrap_or((if c == '\n' { ' ' } else { c }, 1));
        text.push(glyph);
        s = &s[if count == 1 { c.len_utf8() } else { count }..];
    }
    text
}
/// Space on the page and between pages.
fn is_spacing(command: &str) -> bool {
    matches!(
        command,
        "hspace"
            | "vspace"
            | "addvspace"
            | "enlargethispage"
            | "hfill"
            | "vfill"
            | "hrulefill"
            | "dotfill"
            | "quad"
            | "qquad"
            | "smallskip"
            | "medskip"
            | "bigskip"
            | "par"
            | "newline"
            | "linebreak"
            | "nolinebreak"
            | "newpage"
            | "clearpage"
            | "pagebreak"
            | "nopagebreak"
            | "cleardoublepage"
            | "columnbreak"
            | "twocolumn"
            | "onecolumn"
            | "singlespacing"
            | "onehalfspacing"
            | "doublespacing"
    )
}
/// Whole commands and characters that print something else.
fn symbol(command: &str) -> Option<&'static str> {
    Some(match command {
        "ldots" | "dots" | "textellipsis" => "…",
        "TeX" => "TeX",
        "LaTeX" => "LaTeX",
        "LaTeXe" => "LaTeX2ε",
        "BibTeX" => "BibTeX",
        "XeLaTeX" => "XeLaTeX",
        "LuaLaTeX" => "LuaLaTeX",
        "textbackslash" => "\\",
        "textasciitilde" => "~",
        "textasciicircum" => "^",
        "textbar" => "|",
        "textless" => "<",
        "textgreater" => ">",
        "textendash" => "–",
        "textemdash" => "—",
        "textbullet" => "•",
        "textdegree" => "°",
        "textordfeminine" => "ª",
        "textordmasculine" => "º",
        "copyright" | "textcopyright" => "©",
        "textregistered" => "®",
        "texttrademark" => "™",
        "euro" | "texteuro" => "€",
        "pounds" => "£",
        "S" => "§",
        "P" => "¶",
        _ => return None,
    })
}
/// Families of commands with a single drawing: `\textcite`, `\citeonline`...
pub(super) fn is_citation(command: &str) -> bool {
    let command = command.to_ascii_lowercase();
    !command.starts_with("no")
        && !command.ends_with("style")
        && !command.ends_with("text")
        && command.contains("cite")
}
/// `\command[options]{arguments}`: where it ends.
fn command_end(s: &str) -> usize {
    let name = s[1..].bytes().take_while(u8::is_ascii_alphabetic).count();
    let mut rest = &s[1 + name.max(1).min(s.len() - 1)..];
    rest = rest.strip_prefix('*').unwrap_or(rest);
    while let Some((_, tail)) = group(rest, '[', ']').or_else(|| arg(rest))
        && rest.starts_with(['[', '{'])
    {
        rest = tail;
    }
    s.len() - rest.len()
}
/// `{\bfseries text}`: the style of a group and what it has.
fn group_style(mut inside: &str) -> (Vec<&'static str>, &str) {
    let mut styles = vec![];
    while let Some(rest) = inside.trim_start().strip_prefix('\\') {
        let n = rest.bytes().take_while(u8::is_ascii_alphabetic).count();
        match &rest[..n] {
            "bf" | "bfseries" => styles.push("textbf"),
            "it" | "itshape" | "em" | "sl" | "slshape" => styles.push("textit"),
            "tt" | "ttfamily" => styles.push("texttt"),
            "tiny" | "scriptsize" | "footnotesize" | "small" | "normalsize" | "large" | "Large"
            | "LARGE" | "huge" | "Huge" | "rm" | "rmfamily" | "sf" | "sffamily" | "sc"
            | "scshape" | "normalfont" | "upshape" | "mdseries" | "selectfont" => {}
            _ => break,
        }
        inside = rest[n..].trim_start();
    }
    (styles, inside)
}
/// The environment and the size of the displayed formula that starts here.
fn display_at(s: &str) -> Option<(&str, usize)> {
    let (env, close, rest) = if let Some(rest) = s.strip_prefix("$$") {
        ("$$", "$$".to_owned(), rest)
    } else if let Some(rest) = s.strip_prefix(r"\[") {
        (r"\[", r"\]".to_owned(), rest)
    } else {
        let (name, rest) = s.strip_prefix(r"\begin").and_then(arg)?;
        if !display_math(name) {
            return None;
        }
        (name, format!(r"\end{{{name}}}"), rest)
    };
    let (_, after) = split_unescaped(rest, &close)?;
    Some((env, s.len() - after.len()))
}
/// Whether the line is text of a paragraph, and not a command that takes the line.
fn is_prose(line: &str) -> bool {
    if !line.starts_with(['\\', '$']) {
        return !line.is_empty();
    }
    let first = inline(line).into_iter().next();
    match first {
        None | Some(InlineSpan::Source(_) | InlineSpan::Display(..)) => false,
        Some(InlineSpan::Styled(style, _)) => style != "spacing",
        _ => true,
    }
}
pub(super) fn is_numbered(env: &str) -> bool {
    !env.ends_with('*')
        && !matches!(
            env,
            "displaymath" | "cases" | "dcases" | "rcases" | "$$" | r"\["
        )
}
fn parse_inline(mut s: &str, depth: u8) -> Vec<InlineSpan> {
    use InlineSpan::*;
    if depth > 24 {
        return vec![Text(s.into())];
    }
    let mut spans = vec![];
    while !s.is_empty() {
        if let Some((env, length)) = display_at(s) {
            // It has its own line: the space around it is not drawn.
            if let Some(Text(before)) = spans.last_mut() {
                before.truncate(before.trim_end().len());
                if before.is_empty() {
                    spans.pop();
                }
            }
            spans.push(Display(env.into(), s[..length].into()));
            s = s[length..].trim_start();
            continue;
        }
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
            if let Some((glyph, count)) = crate::latex::accent(s.chars()) {
                let mut chars = s.chars();
                chars.nth(count - 1);
                s = chars.as_str();
                let n = s.find(['$', '\\', '{', '}']).unwrap_or(s.len());
                let suffix = prose(&s[..n]);
                s = &s[n..];
                if let Some(Text(text)) = spans.last_mut() {
                    text.push(glyph);
                    text.push_str(&suffix);
                } else {
                    spans.push(Text(format!("{glyph}{suffix}")));
                }
                continue;
            }
            let n = rest.bytes().take_while(u8::is_ascii_alphabetic).count();
            let cmd = &rest[..n];
            let tail = &rest[n..];
            if cmd == "today" {
                spans.push(Text(crate::calendar::today()));
                s = tail;
                continue;
            }
            if is_spacing(cmd) {
                let end = command_end(s);
                spans.push(Styled("spacing".into(), vec![Text(s[..end].into())]));
                s = &s[end..];
                continue;
            }
            if let Some(printed) = symbol(cmd) {
                spans.push(Text(printed.into()));
                s = tail.strip_prefix("{}").unwrap_or_else(|| tail.trim_start());
                continue;
            }
            if matches!(cmd, "noindent" | "centering" | "raggedright") {
                s = tail.trim_start();
                continue;
            }
            if n != 0
                && let (first, rest) = options(tail.strip_prefix('*').unwrap_or(tail))
                && let (second, rest) = options(rest)
                && let Some((value, next)) = arg(rest)
            {
                let mut end = next;
                let span = match cmd {
                    "fbox" | "textbf" | "textit" | "emph" | "textsl" | "texttt" | "underline"
                    | "uline" | "sout" | "st" | "hl" | "textsuperscript" | "textsubscript"
                    | "textsc" | "textsf" | "textrm" | "textup" | "textmd" | "textnormal"
                    | "text" | "mbox" | "hbox" => {
                        Styled(cmd.into(), parse_inline(value, depth + 1))
                    }
                    "paragraph" | "subparagraph" => {
                        Styled("textbf".into(), parse_inline(value, depth + 1))
                    }
                    "enquote" => {
                        let mut inside = parse_inline(value, depth + 1);
                        inside.insert(0, Text("“".into()));
                        inside.push(Text("”".into()));
                        Styled("text".into(), inside)
                    }
                    "foreignlanguage" | "colorbox" | "hyperref"
                        if cmd == "hyperref" || arg(next).is_some() =>
                    {
                        let inside = if cmd == "hyperref" {
                            value
                        } else {
                            let (inside, last) = arg(next).unwrap_or_default();
                            end = last;
                            inside
                        };
                        let style = match cmd {
                            "foreignlanguage" => "text",
                            "colorbox" => "hl",
                            _ => "color:link",
                        };
                        Styled(style.into(), parse_inline(inside, depth + 1))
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
                    "cref" | "Cref" | "autoref" | "ref" | "eqref" | "pageref" | "nameref"
                    | "vref" | "Vref" | "labelcref" | "subref" => Pill {
                        command: cmd.into(),
                        key: value.trim().into(),
                    },
                    _ if is_citation(cmd) => {
                        // The last of the options is the page: `\cite[see][p. 3]{key}`.
                        let note = if second.is_empty() { first } else { second };
                        let mut key = value.trim().to_owned();
                        if !note.trim().is_empty() {
                            key.push_str(", ");
                            key.push_str(&prose(note.trim()));
                        }
                        Pill {
                            command: "cite".into(),
                            key,
                        }
                    }
                    "gls" | "Gls" | "glspl" | "Glspl" | "ac" | "acp" | "acs" | "acl" | "acf"
                    | "acrshort" | "acrlong" | "acrfull" => {
                        Styled("color:link".into(), vec![Text(value.into())])
                    }
                    "label" | "index" => {
                        s = if spans.is_empty() {
                            next.trim_start()
                        } else {
                            next
                        };
                        continue;
                    }
                    _ => {
                        let last = command_end(s);
                        end = &s[last..];
                        Source(s[..last].replace('\n', " "))
                    }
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
                if c == '\\' && s.starts_with('[') {
                    s = options(s).1;
                }
                continue;
            }
            if n == 0
                && let Some(c) = tail.chars().next()
                && " ,;:!-/@".contains(c)
            {
                if " ,;:".contains(c) {
                    spans.push(Text(" ".into()));
                }
                s = &tail[1..];
                continue;
            }
            if n != 0 {
                let end = command_end(s);
                spans.push(Source(s[..end].replace('\n', " ")));
                s = &s[end..];
                continue;
            }
        }
        if s.starts_with('{')
            && let Some((inside, tail)) = arg(s)
        {
            let (styles, inside) = group_style(inside);
            let inside = parse_inline(inside, depth + 1);
            let inside = styles
                .into_iter()
                .fold(inside, |inside, style| vec![Styled(style.into(), inside)]);
            for span in inside {
                match (spans.last_mut(), span) {
                    (Some(Text(before)), Text(text)) => before.push_str(&text),
                    (_, span) => spans.push(span),
                }
            }
            s = tail;
            continue;
        }
        let n = s
            .char_indices()
            .skip(1)
            .find(|(_, c)| matches!(c, '$' | '\\' | '{' | '}'))
            .map_or(s.len(), |(i, _)| i);
        if s.starts_with(['{', '}', '\\']) {
            spans.push(Source(s[..1].into()));
            s = &s[1..];
            continue;
        }
        let text = prose(&s[..n]);
        if let Some(Text(before)) = spans.last_mut() {
            before.push_str(&text);
        } else {
            spans.push(Text(text));
        }
        s = &s[n..];
    }
    spans
}
/// The columns of a table: `l|p{3cm}|*{2}{c}`.
fn columns(mut spec: &str) -> Vec<ColAlign> {
    let mut columns = vec![];
    while let Some(c) = spec.chars().next() {
        spec = &spec[c.len_utf8()..];
        let skip = |spec: &mut &str| {
            if let Some((_, rest)) = arg(spec) {
                *spec = rest;
            }
        };
        match c {
            'l' | 'X' | 'L' | 'J' => columns.push(ColAlign::Left),
            'r' | 'R' => columns.push(ColAlign::Right),
            'c' | 'C' => columns.push(ColAlign::Center),
            'p' | 'm' | 'b' => {
                skip(&mut spec);
                columns.push(ColAlign::Left);
            }
            'S' => {
                spec = options(spec).1;
                columns.push(ColAlign::Center);
            }
            '@' | '!' | '>' | '<' => skip(&mut spec),
            '*' => {
                let Some(((count, inside), rest)) = arg(spec).and_then(|(count, rest)| {
                    let (inside, rest) = arg(rest)?;
                    Some(((count, inside), rest))
                }) else {
                    break;
                };
                for _ in 0..count.trim().parse().unwrap_or(1).min(64) {
                    columns.extend(self::columns(inside));
                }
                spec = rest;
            }
            _ => {}
        }
    }
    columns
}
/// A cell that takes several columns leaves the others empty.
fn cells(source: &str) -> Vec<Vec<InlineSpan>> {
    let mut source = source.trim();
    while let Some(rest) = [
        r"\rowcolor",
        r"\cellcolor",
        r"\centering",
        r"\arraybackslash",
    ]
    .iter()
    .find_map(|command| source.strip_prefix(command))
    {
        source = arg(options(rest).1)
            .map_or(rest, |(_, rest)| rest)
            .trim_start();
    }
    let three = |rest| {
        let (first, rest) = arg(options(rest).1)?;
        let (_, rest) = arg(options(rest).1)?;
        Some((first, arg(options(rest).1)?.0))
    };
    if let Some((count, text)) = source.strip_prefix(r"\multicolumn").and_then(three) {
        let count = count.trim().parse().unwrap_or(1usize).clamp(1, 64);
        let mut wide = cells(text);
        wide.resize(count, vec![]);
        return wide;
    }
    if let Some((_, text)) = source.strip_prefix(r"\multirow").and_then(three) {
        source = text.trim();
    }
    vec![inline(source)]
}
fn table(s: &str) -> Option<Kind> {
    let (spec, body) = arg(options(s).1)?;
    let alignments = columns(spec);
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut cell = String::new();
    let mut rest = body;
    while !rest.is_empty() {
        if let Some(tail) = [r"\toprule", r"\midrule", r"\bottomrule", r"\hline"]
            .into_iter()
            .find_map(|rule| rest.strip_prefix(rule))
        {
            rows.push(TabularRow::Rule(None));
            rest = options(tail).1;
            continue;
        }
        if let Some(tail) = rest.strip_prefix(r"\addlinespace") {
            rest = options(tail).1;
            continue;
        }
        if let Some(tail) = [r"\cline", r"\cmidrule"]
            .into_iter()
            .find_map(|rule| rest.strip_prefix(rule))
        {
            let tail = options(tail).1;
            let tail = group(tail, '(', ')').map_or(tail, |(_, tail)| tail);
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
            cell.push_str(r"\&");
            rest = next;
            continue;
        }
        let is_end = rest.starts_with(r"\\") || rest.starts_with(r"\tabularnewline");
        if is_end || rest.starts_with('&') {
            row.extend(cells(&cell));
            cell.clear();
            if is_end {
                rows.push(TabularRow::Cells(std::mem::take(&mut row)));
                rest = &rest[if rest.starts_with(r"\\") { 2 } else { 15 }..];
                if rest.starts_with('[') {
                    rest = options(rest).1;
                }
            } else {
                rest = &rest[1..];
            }
            continue;
        }
        let ch = rest.chars().next()?;
        cell.push(ch);
        rest = &rest[ch.len_utf8()..];
    }
    if !row.is_empty() || !cell.trim().is_empty() {
        row.extend(cells(&cell));
        rows.push(TabularRow::Cells(row));
    }
    Some(Kind::TabularBlock { alignments, rows })
}
/// Each image of a figure, alone or in the parts the packages offer.
fn figure(mut s: &str) -> Kind {
    const PARTS: [&str; 5] = [
        r"\begin{subfigure}",
        r"\subfloat",
        r"\subcaptionbox",
        r"\subfigure",
        r"\includegraphics",
    ];
    let next = |s: &str| {
        PARTS
            .iter()
            .filter_map(|part| Some((s.find(part)?, *part)))
            .min_by_key(|(at, _)| *at)
    };
    let mut images = vec![];
    let mut outer = String::new();
    while let Some((at, part)) = next(s) {
        outer.push_str(&s[..at]);
        let rest = &s[at + part.len()..];
        let (body, caption, tail) = match part {
            r"\includegraphics" => {
                let (_, rest) = options(rest.trim_start_matches('*'));
                let (path, tail) = arg(rest).unwrap_or(("?", rest));
                images.push(Picture {
                    path: path.trim().into(),
                    caption: None,
                    sub: false,
                });
                s = tail;
                continue;
            }
            r"\begin{subfigure}" => {
                let Some((body, tail)) = rest.split_once(r"\end{subfigure}") else {
                    break;
                };
                (body, command(body, r"\caption"), tail)
            }
            r"\subcaptionbox" => {
                let (caption, rest) = arg(rest).unwrap_or(("", rest));
                let (body, tail) = arg(options(options(rest).1).1).unwrap_or(("", rest));
                (body, Some(strip_labels(caption)), tail)
            }
            _ => {
                let (caption, rest) = options(rest);
                let (last, rest) = options(rest);
                let caption = if last.is_empty() { caption } else { last };
                let (body, tail) = arg(rest).unwrap_or(("", rest));
                (body, Some(strip_labels(caption)), tail)
            }
        };
        let Kind::FigureBlock { images: found, .. } = figure(body) else {
            break;
        };
        // A letter and a caption for each part, even with several images.
        images.extend(found.into_iter().enumerate().map(|(i, image)| Picture {
            sub: i == 0,
            caption: if i == 0 { caption.clone() } else { None },
            ..image
        }));
        s = tail;
    }
    outer.push_str(s);
    Kind::FigureBlock {
        images,
        caption: command(&outer, r"\caption"),
    }
}
fn list_tokens(body: &str) -> impl Iterator<Item = (usize, &'static str)> + '_ {
    body.match_indices('\\').filter_map(|(offset, _)| {
        if escaped(body, offset) {
            return None;
        }
        let tail = &body[offset..];
        [
            r"\begin{itemize}",
            r"\begin{enumerate}",
            r"\end{itemize}",
            r"\end{enumerate}",
            r"\item",
        ]
        .into_iter()
        .find(|t| {
            tail.strip_prefix(t).is_some_and(|rest| {
                *t != r"\item" || !rest.starts_with(|c: char| c.is_ascii_alphabetic())
            })
        })
        .map(|token| (offset, token))
    })
}

// Several items may share a line. The hidden commands become padding of zero width, and
// the positions of the pointer and of the editing stay the same.
pub(super) fn shared_list_row(
    line: &str,
    column: usize,
    items: &[ListItem],
) -> Option<(usize, String)> {
    let tokens: Vec<_> = list_tokens(clean(line)).collect();
    let starts: Vec<_> = tokens
        .iter()
        .filter(|(_, token)| *token == r"\item")
        .map(|(at, _)| line[..*at].chars().count())
        .collect();
    if starts.len() < 2 || starts.len() != items.len() {
        return None;
    }
    let active = starts
        .partition_point(|&pos| pos <= column)
        .saturating_sub(1);
    let mut text: Vec<_> = line.chars().collect();
    let mut next = 0;
    for (at, token) in tokens {
        let mut label = "";
        if token == r"\item" {
            let index = next;
            next += 1;
            if index == active {
                continue;
            }
            label = match items[index].label.as_deref() {
                Some([InlineSpan::Text(mark)]) => mark,
                _ => "•",
            };
        }
        let start = line[..at].chars().count();
        let slots = &mut text[start..start + token.chars().count()];
        slots.fill('\u{200b}');
        for (slot, c) in slots.iter_mut().zip(label.chars()) {
            *slot = c;
        }
    }
    Some((active, text.into_iter().collect()))
}

fn list_items(body: &str, ordered: bool) -> Vec<ListItem> {
    let mut stack = vec![(ordered, 0usize, None::<usize>)];
    let mut items: Vec<ListItem> = vec![];
    let mut line = 0;
    let mut active = false;
    let mut start = 0;
    let segment =
        |items: &mut Vec<ListItem>, text: &str, line: usize, active: bool, owner: Option<usize>| {
            let last = line + text.trim_end().matches('\n').count();
            if active && let Some(item) = items.last_mut() {
                let (label, rest) = options(text.trim());
                if !label.is_empty() {
                    item.label = Some(inline(label));
                }
                item.body = inline(rest.trim());
                item.last = last;
            } else if let Some(owner) = owner
                && !text.trim().is_empty()
            {
                let depth = items[owner].depth;
                items.push(ListItem {
                    line: line
                        + text
                            .chars()
                            .take_while(|c| c.is_whitespace())
                            .filter(|&c| c == '\n')
                            .count(),
                    last,
                    item_end: None,
                    depth,
                    label: Some(vec![]),
                    body: inline(text.trim()),
                });
            }
        };
    for (offset, token) in list_tokens(body) {
        let text = &body[start..offset];
        let owner = stack.last().unwrap().2;
        segment(&mut items, text, line, active, owner);
        line += text.matches('\n').count();
        active = false;
        if !token.starts_with(r"\begin")
            && let Some(index) = owner
        {
            items[index].item_end = Some(line.saturating_sub(1).max(items[index].line));
        }
        start = offset + token.len();
        if token.starts_with(r"\begin") {
            stack.push((token.ends_with("{enumerate}"), 0, None));
        } else if token.starts_with(r"\end") {
            if stack.len() > 1 {
                stack.pop();
            }
        } else {
            active = true;
            let depth = (stack.len() - 1).min(3);
            let (numbered, n, owner) = stack.last_mut().unwrap();
            *owner = Some(items.len());
            *n += 1;
            let mark = if *numbered {
                match depth {
                    0 => format!("{n}."),
                    1 => format!("({})", (((*n - 1) % 26) as u8 + b'a') as char),
                    2 => format!(
                        "{}.",
                        ["i", "ii", "iii", "iv", "v", "vi", "vii", "viii", "ix", "x"]
                            .get(*n - 1)
                            .map_or_else(|| n.to_string(), |s| s.to_string())
                    ),
                    _ => format!("{}.", (((*n - 1) % 26) as u8 + b'A') as char),
                }
            } else {
                ["•", "–", "◦", "▪"][depth].to_owned()
            };
            items.push(ListItem {
                line,
                last: line,
                item_end: None,
                depth,
                label: Some(vec![InlineSpan::Text(mark)]),
                body: vec![],
            });
        }
    }
    let rest = &body[start..];
    let owner = stack.last().unwrap().2;
    segment(&mut items, rest, line, active, owner);
    let end = line + rest.trim_end().matches('\n').count();
    for (_, _, index) in stack {
        if let Some(index) = index {
            items[index].item_end = Some(end);
        }
    }
    items
}
fn environment(name: &str, body: &str) -> Option<Kind> {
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
        "figure"
            if body.contains(r"\begin{tikzpicture}")
                && body.contains(r"\end{tikzpicture}")
                && !body.contains(r"\includegraphics") =>
        {
            Kind::TikzPlaceholder {
                caption: command(body, r"\caption"),
            }
        }
        "figure" | "wrapfigure" | "SCfigure" | "sidewaysfigure" | "marginfigure" => figure(body),
        "lstlisting" | "verbatim" | "Verbatim" | "alltt" => Kind::ListingBlock {
            language: prop("language"),
            caption: prop("caption"),
            code: rest.trim_matches(['\n', '\r']).into(),
        },
        "minted" => {
            let (language, code) = arg(rest)?;
            Kind::ListingBlock {
                language: Some(language.into()),
                caption: None,
                code: code.trim_matches(['\n', '\r']).into(),
            }
        }
        "tikzpicture" => Kind::TikzPlaceholder {
            caption: command(body, r"\caption"),
        },
        "table" | "sidewaystable" | "wraptable" | "quadro" => {
            let (name, body_inner) = ["tabularx", "tabulary", "tabular*", "tabular", "longtable"]
                .into_iter()
                .find_map(|name| {
                    let (_, rest) = body.split_once(&format!(r"\begin{{{name}}}"))?;
                    Some((name, rest.split_once(&format!(r"\end{{{name}}}"))?.0))
                })?;
            Kind::TableBlock {
                grid: Box::new(environment(name, body_inner)?),
                caption: command(body, r"\caption"),
            }
        }
        "tabular" if !name.ends_with('*') => return table(body),
        "tabular" | "tabularx" | "tabulary" => return table(options(arg(body)?.1).1),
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
        "quote" | "quotation" | "citacao" | "tcolorbox" | "framed" | "mdframed" => Kind::Boxed {
            quote: matches!(name, "quote" | "quotation" | "citacao"),
            title: prop("title"),
            body: inline(rest.trim()),
        },
        "block" | "alertblock" | "exampleblock" => {
            let (title, body) = arg(rest)?;
            Kind::Boxed {
                quote: false,
                title: (!title.trim().is_empty()).then(|| title.trim().into()),
                body: inline(body.trim()),
            }
        }
        "resumo" => Kind::CalloutBlock {
            kind: "abstract".into(),
            title: None,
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
            numbered: is_numbered(name),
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
            items: list_items(body, name == "enumerate"),
        },
        _ => return None,
    })
}
/// The environments `environment` draws, besides the equations.
const BLOCKS: &[&str] = &[
    "figure",
    "wrapfigure",
    "SCfigure",
    "sidewaysfigure",
    "marginfigure",
    "tikzpicture",
    "lstlisting",
    "verbatim",
    "Verbatim",
    "alltt",
    "minted",
    "table",
    "sidewaystable",
    "wraptable",
    "quadro",
    "tabular",
    "tabularx",
    "tabulary",
    "longtable",
    "algorithm",
    "algorithmic",
    "algpseudocode",
    "quote",
    "quotation",
    "citacao",
    "framed",
    "mdframed",
    "tcolorbox",
    "block",
    "alertblock",
    "exampleblock",
    "minipage",
    "multicols",
    "abstract",
    "resumo",
    "theorem",
    "lemma",
    "definition",
    "proposition",
    "corollary",
    "remark",
    "proof",
    "assumption",
    "hypothesis",
    "notation",
    "example",
    "claim",
    "problem",
    "solution",
    "itemize",
    "enumerate",
    "description",
];
/// Their text is not LaTeX: a `%` there is not a comment.
const CODE: [&str; 5] = ["lstlisting", "verbatim", "Verbatim", "alltt", "minted"];

/// The name a document gives to an environment: `\newtheorem{thm}{Theorem}`.
fn theorem_names(lines: &[&str]) -> BTreeMap<String, String> {
    let mut names = BTreeMap::new();
    for line in lines {
        let line = line.trim_start();
        if let Some(rest) = line.strip_prefix(r"\newtheorem") {
            let unnumbered = rest.starts_with('*');
            if let Some((environment, rest)) = arg(rest.trim_start_matches('*'))
                && let Some((name, _)) = arg(options(rest).1)
            {
                let mark = if unnumbered { "*" } else { "" };
                names.insert(environment.trim().into(), format!("{}{mark}", name.trim()));
            }
        } else if let Some(rest) = line.strip_prefix(r"\declaretheorem") {
            let (settings, rest) = options(rest);
            if let Some((environment, _)) = arg(rest)
                && let Some(name) = settings.split(',').find_map(|setting| {
                    setting
                        .trim()
                        .strip_prefix("name")?
                        .trim()
                        .strip_prefix('=')
                })
            {
                let name = name.trim().trim_matches(['{', '}']);
                names.insert(environment.trim().into(), name.into());
            }
        }
    }
    names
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
    if !s.as_bytes().contains(&b'%') {
        return s;
    }
    let mut escaped = false;
    for (i, c) in s.char_indices() {
        if c == '%' && !escaped {
            return &s[..i];
        }
        escaped = c == '\\' && !escaped;
    }
    s
}
/// Where each line ends, in bytes, with the break. ropey also breaks lines at rare
/// characters, such as U+2028; without any of them, it is enough to look for `\n`.
fn line_ends(rope: &Rope, source: &str) -> Vec<usize> {
    let breaks = memchr::memchr_iter(b'\n', source.as_bytes());
    let mut ends: Vec<_> = breaks.map(|i| i + 1).collect();
    ends.push(source.len());
    if ends.len() != rope.len_lines() {
        ends = (1..=rope.len_lines())
            .map(|line| rope.line_to_byte(line))
            .collect();
    }
    ends
}
/// `section` of `\section{…}`, or nothing.
fn command_name(s: &str) -> &str {
    let name = s.strip_prefix('\\').unwrap_or_default();
    let end = name.find(|c: char| !c.is_ascii_alphabetic());
    &name[..end.unwrap_or(name.len())]
}
fn preamble_command(s: &str) -> bool {
    matches!(
        command_name(s),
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

/// How many lines, from the first of these, TeX reads and does not print: comments and
/// settings. The empty lines after them go along when there was one before.
fn unprinted(lines: &[&str], cleaned: &[&str], after_blank: bool) -> usize {
    let mut end = 0;
    while end < lines.len() {
        let line = cleaned[end].trim();
        end += if line.is_empty() && !lines[end].trim().is_empty() {
            1
        } else if line.starts_with(r"\begin{comment}") {
            let close = lines[end..]
                .iter()
                .position(|l| l.contains(r"\end{comment}"));
            let Some(close) = close else { break };
            close + 1
        } else if let Some(count) = setting(&cleaned[end..]) {
            count
        } else {
            break;
        };
    }
    if end > 0 && after_blank {
        end += lines[end..]
            .iter()
            .take_while(|line| line.trim().is_empty())
            .count();
    }
    end
}

/// How many lines a command that only sets something takes. Nothing when text comes after
/// it on the same line: that text is printed.
fn setting(lines: &[&str]) -> Option<usize> {
    let first = lines[0].trim();
    let name = command_name(first);
    let is_setting = preamble_command(first)
        || matches!(
            name,
            "setcounter"
                | "addtocounter"
                | "addtolength"
                | "thispagestyle"
                | "newenvironment"
                | "renewenvironment"
                | "captionsetup"
                | "lstset"
                | "tikzset"
                | "usetikzlibrary"
                | "makeatletter"
                | "makeatother"
        );
    if !is_setting {
        return None;
    }
    // A definition of many lines; what never closes stays as it is.
    (1..=lines.len().min(40)).find_map(|count| {
        let text = lines[..count].join("\n");
        let mut rest = text.trim()[1 + name.len()..].trim_start_matches('*').trim();
        // `\newcommand\x{…}`, without braces around the name.
        if !command_name(rest).is_empty() {
            rest = rest[1 + command_name(rest).len()..].trim_start();
        }
        while let Some((_, next)) = group(rest, '{', '}').or_else(|| group(rest, '[', ']')) {
            rest = next.trim_start();
        }
        rest.is_empty().then_some(count)
    })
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

/// A LaTeX block inside another format.
pub(super) fn latex_kind(text: &str, count: usize) -> Option<Kind> {
    parse_kind(text, count)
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
    if s.starts_with(r"\includegraphics") {
        return Some(figure(s));
    }
    if s.trim_end_matches('*') == r"\tableofcontents" {
        return Some(Kind::Outline(vec![]));
    }
    if matches!(s, r"\begin{document}" | r"\end{document}") {
        return Some(Kind::TextParagraph {
            spans: vec![InlineSpan::Marker],
        });
    }
    if matches!(
        s,
        r"\begin{center}"
            | r"\end{center}"
            | r"\begin{flushleft}"
            | r"\end{flushleft}"
            | r"\begin{flushright}"
            | r"\end{flushright}"
    ) {
        return Some(Kind::TextParagraph { spans: vec![] });
    }
    if let Some((level, tail)) = heading(s) {
        let (title, rest) = arg(options(tail).1)?;
        let mut title = inline(title);
        let rest = inline(rest.trim());
        if !rest.is_empty() {
            title.push(InlineSpan::Text(" ".into()));
            title.extend(rest);
        }
        return Some(Kind::Section {
            level,
            numbered: !s.starts_with(&format!("{}*", HEADINGS[level as usize])),
            title,
        });
    }
    if let Some((name, body)) = s.strip_prefix(r"\begin").and_then(arg) {
        let body = body.strip_suffix(&format!(r"\end{{{name}}}"))?;
        return environment(name, body);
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

// Ignores separators in nested environments, grouped text and commands with a backslash.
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
    places(text, r"\label").filter_map(|i| {
        (!escaped(text, i))
            .then(|| arg(&text[i + 6..]))
            .flatten()
            .map(|(s, _)| s.trim())
            .filter(|s| !s.is_empty())
    })
}

pub(super) fn equation_rows(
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
        // The equations inside count, and their label is not the one of the block.
        meta.first_equation = next_eq_num;
        let mut inside = HashMap::new();
        if matches!(
            &*block.kind,
            Kind::CalloutBlock { .. }
                | Kind::Boxed { .. }
                | Kind::ListBlock { .. }
                | Kind::Minipages(_)
                | Kind::Columns { .. }
        ) {
            let text = body.join("\n");
            let mut rest = text.as_str();
            while let Some(at) = rest.find(['$', '\\']) {
                rest = &rest[at..];
                let Some((env, length)) = display_at(rest) else {
                    rest = &rest[1 + usize::from(rest.starts_with(r"\\"))..];
                    continue;
                };
                let is_numbered = is_numbered(env);
                let next = &mut next_eq_num;
                equation_rows(&rest[..length], env, is_numbered, next, &mut inside);
                rest = &rest[length..];
            }
        }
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
                .map(|l| places(l, r"\footnote").count())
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
                meta.equation_source = raw[block.start_line..=block.end_line].join("\n");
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
                if let Some(first) = display.get_mut(..1) {
                    first.make_ascii_uppercase();
                }
                Some((kind.as_str(), LabelKind::Theorem(display)))
            }
            Kind::TextParagraph { .. } => None,
            _ => {
                current = None;
                labels.extend(inside);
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
                for key in label_keys(line).filter(|key| !inside.contains_key(*key)) {
                    labels.insert(key.into(), target.clone());
                }
            }
        }
        labels.extend(inside);
    }
    labels
}

/// The files of the project already read, so that typing never reads again one that did
/// not change.
#[derive(Default)]
struct SourceCache(HashMap<PathBuf, (std::time::SystemTime, u64, Arc<str>)>);

impl SourceCache {
    fn read(&mut self, path: &Path) -> Option<Arc<str>> {
        let file = path.metadata().ok().filter(std::fs::Metadata::is_file)?;
        let modified = file.modified().ok()?;
        if let Some((known, length, text)) = self.0.get(path)
            && (*known, *length) == (modified, file.len())
        {
            return Some(text.clone());
        }
        let text: Arc<str> = std::fs::read_to_string(path).ok()?.into();
        self.0
            .insert(path.to_owned(), (modified, file.len(), text.clone()));
        Some(text)
    }
}

/// The table of contents of the document and of the files it includes.
struct Outline<'a> {
    sources: &'a mut SourceCache,
    /// The files outside this folder are not read.
    root: &'a Path,
    /// The folder of the main document: LaTeX looks for files from there.
    base: &'a Path,
    entries: Vec<(usize, u8, Vec<InlineSpan>)>,
    files: Vec<Option<PathBuf>>,
    visited: std::collections::HashSet<PathBuf>,
    numbers: [usize; 5],
    is_appendix: bool,
}
impl Outline<'_> {
    /// `2.1  `, as the document is going to have it.
    fn number(&mut self, level: usize) -> String {
        self.numbers[level] += 1;
        self.numbers[level + 1..].fill(0);
        let first = level.min(1);
        let is_first = |i: usize| self.numbers[first..i].iter().all(|n| *n == 0);
        let parts = (first..=level).filter(|&i| self.numbers[i] > 0).map(|i| {
            let n = self.numbers[i];
            if self.is_appendix && is_first(i) && n <= 26 {
                char::from(b'A' + n as u8 - 1).to_string()
            } else {
                n.to_string()
            }
        });
        parts.collect::<Vec<_>>().join(".") + "  "
    }
    fn add(&mut self, line: usize, level: u8, title: &str, is_numbered: bool, file: Option<&Path>) {
        let mut title = inline(title);
        if is_numbered {
            title.insert(0, InlineSpan::Text(self.number(level.into())));
        }
        self.entries.push((line, level, title));
        self.files.push(file.map(Path::to_owned));
    }
    /// The file of an `\input`, `\include`, `\subfile` or `\import`.
    fn included(&self, command: &str, path: &Path) -> Option<PathBuf> {
        let name = command.bytes().take_while(u8::is_ascii_alphabetic).count();
        let (name, rest) = command.split_at(name);
        let file = match name {
            "input" | "include" | "subfile" | "subfileinclude" => match arg(rest) {
                Some((file, _)) => file.to_owned(),
                None if name == "input" => rest.split_whitespace().next()?.to_owned(),
                None => return None,
            },
            "import" | "subimport" | "includefrom" | "subincludefrom" | "inputfrom" => {
                let (folder, rest) = arg(rest.trim_start_matches('*'))?;
                format!(
                    "{}/{}",
                    folder.trim().trim_end_matches('/'),
                    arg(rest)?.0.trim()
                )
            }
            _ => return None,
        };
        let file = file.trim().trim_matches('"');
        // A document that was never saved has no folder.
        let is_saved = !self.base.as_os_str().is_empty();
        if !is_saved
            || file.is_empty()
            || file.contains([':', '\\', '#'])
            || Path::new(file).is_absolute()
        {
            return None;
        }
        let folder = path.parent().unwrap_or(self.base);
        // `chapter.1` is the file `chapter.1.tex`.
        [format!("{file}.tex"), file.to_owned()]
            .iter()
            .flat_map(|name| [folder.join(name), self.base.join(name)])
            .find_map(|file| file.canonicalize().ok().filter(|file| file.is_file()))
            .filter(|file| file.starts_with(self.root))
    }
    fn collect(&mut self, path: &Path, source: &str, depth: usize) {
        if depth > 48 || !self.visited.insert(path.to_owned()) {
            return;
        }
        let mut literal: Option<String> = None;
        let lines: Vec<&str> = source.lines().collect();
        for (line, raw) in lines.iter().enumerate() {
            if let Some(close) = &literal {
                if raw.contains(close) {
                    literal = None;
                }
                continue;
            }
            let text = clean(raw).trim();
            if let Some((name, rest)) = text.strip_prefix(r"\begin").and_then(arg)
                && crate::latex::LITERAL_ENVIRONMENTS.contains(&name)
            {
                let close = format!(r"\end{{{name}}}");
                if !rest.contains(&close) {
                    literal = Some(close);
                }
                continue;
            }
            let file = (depth > 0).then_some(path);
            for (offset, _) in text.match_indices('\\') {
                if escaped(text, offset) {
                    continue;
                }
                let command = &text[offset..];
                if let Some((level, tail)) = heading(command) {
                    // A long title goes on in the lines below.
                    let long: String;
                    let tail = if arg(options(tail).1).is_none() {
                        let next = lines[line + 1..].iter().take(4).map(|l| clean(l).trim());
                        long = std::iter::once(tail)
                            .chain(next)
                            .collect::<Vec<_>>()
                            .join(" ");
                        &long
                    } else {
                        tail
                    };
                    let (short, rest) = options(tail);
                    let is_starred = command[HEADINGS[level as usize].len()..].starts_with('*');
                    if let Some((title, _)) = arg(rest)
                        && !is_starred
                    {
                        let title = if short.is_empty() { title } else { short };
                        self.add(line, level, title, true, file);
                    }
                } else if let Some(rest) = command.strip_prefix(r"\addcontentsline")
                    && let Some(("toc", rest)) = arg(rest)
                    && let Some((name, rest)) = arg(rest)
                    && let Some(level) = HEADINGS.iter().position(|h| h[1..] == *name)
                    && let Some((title, _)) = arg(rest)
                {
                    self.add(line, level as u8, title, false, file);
                } else if command.starts_with(r"\appendix") {
                    self.is_appendix = true;
                    self.numbers = [0; 5];
                } else if let Some(child) = self.included(&command[1..], path)
                    && !self.visited.contains(&child)
                    && let Some(contents) = self.sources.read(&child)
                {
                    self.collect(&child, &contents, depth + 1);
                }
            }
        }
    }
}

impl Parser {
    pub(super) fn set_document(
        &mut self,
        path: Option<&Path>,
        root: Option<&Path>,
        revision: u64,
    ) -> bool {
        if self.document.as_deref() == path
            && self.root.as_deref() == root
            && self.revision == revision
        {
            return false;
        }
        self.document = path.map(Path::to_owned);
        self.root = root.map(Path::to_owned);
        self.revision = revision;
        self.previous = None;
        true
    }

    /// Gives back whether the blocks have to be read again.
    pub(super) fn set_format(&mut self, format: Format) -> bool {
        if self.format.replace(format).unwrap_or(Format::Latex) == format {
            return false;
        }
        self.previous = None;
        self.cache.clear();
        true
    }

    /// Markdown has the same blocks as LaTeX, with other marks.
    fn read_markdown(&mut self, lines: &[&str]) {
        use super::markdown;
        let notes = markdown::notes(lines);
        let mut cache = Kinds::default();
        for range in markdown::blocks(lines) {
            let mut key = lines[range.clone()].join("\n");
            if range.start == 0 {
                key.insert(0, '\u{feff}');
            }
            // The text of a note is drawn where it is called.
            for (name, body) in &notes {
                if key.contains(&format!("[^{name}]")) {
                    key.push_str(body);
                }
            }
            let is_note = self.is_reading
                && lines[range.start].trim_start().starts_with("<!--")
                && lines[range.end - 1].trim_end().ends_with("-->");
            let read = |_: &str| match is_note {
                true => Some(Kind::PreambleHidden {
                    line_count: range.len(),
                }),
                false => Some(markdown::kind(&lines[range.clone()], range.start, &notes)),
            };
            let Some(kind) = remembered(&mut self.cache, &mut cache, key.into(), read) else {
                continue;
            };
            self.blocks.push(Block {
                start_line: range.start,
                end_line: range.end - 1,
                kind,
                meta: Arc::default(),
            });
        }
        let labels = index_labels(&mut self.blocks, lines, lines);
        let mut note = 1;
        for block in &mut self.blocks {
            Arc::make_mut(&mut block.meta).first_note = note;
            let text = &lines[block.start_line..=block.end_line];
            note += text
                .iter()
                .filter(|line| !line.starts_with("[^"))
                .map(|line| line.matches("[^").count() + line.matches("^[").count())
                .sum::<usize>();
        }
        if labels != self.labels {
            self.labels = labels;
            self.label_revision += 1;
        }
        self.cache = cache;
    }

    // The copies of the rope keep the identity of the revision. Only the blocks that
    // changed need new ranges.
    pub fn parse(&mut self, rope: &Rope) -> &[Block] {
        if self
            .previous
            .as_ref()
            .is_some_and(|old| old.is_instance(rope))
        {
            return &self.blocks;
        }
        let mut cache = Kinds::default();
        self.blocks.clear();
        let source = rope.to_string();
        let mut offset = 0;
        let mut chars = 0;
        self.line_bounds.clear();
        let lines: Vec<_> = line_ends(rope, &source)
            .into_iter()
            .map(|end| {
                let text = &source[offset..end];
                offset = end;
                let ending = text.len() - text.trim_end_matches(['\r', '\n']).len();
                let length = text.chars().count();
                self.line_bounds.push((chars, chars + length - ending));
                chars += length;
                text.trim_end_matches([
                    '\r', '\n', '\u{b}', '\u{c}', '\u{85}', '\u{2028}', '\u{2029}',
                ])
            })
            .collect();
        if self.format == Some(Format::Markdown) {
            self.read_markdown(&lines);
            self.previous = Some(rope.clone());
            return &self.blocks;
        }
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
        let theorems = theorem_names(&cleaned);
        if self.theorems != theorems {
            self.theorems = theorems;
            self.cache.clear();
        }
        let theorems = &self.theorems;
        let doc = std::cell::OnceCell::new();
        let mut missing_closers = std::collections::HashSet::new();
        let mut i = 0;
        while i < lines.len() {
            let start = i;
            let s = cleaned[i].trim();
            i += 1;
            let is_note = self.is_reading && !lines[start].trim().is_empty();
            if s.is_empty() && !is_note {
                continue;
            }
            if s.starts_with(r"\twocolumn") {
                two = true;
            }
            if s == r"\onecolumn" {
                two = false;
            }
            // The settings before the document are a block of their own.
            let setup = hidden.map_or(0, |(first, _)| first);
            let limit = if start < setup { setup } else { lines.len() };
            let skipped = match self.is_reading && (hidden.is_none() || start != setup) {
                true => unprinted(
                    &lines[start..limit],
                    &cleaned[start..limit],
                    start == 0 || lines[start - 1].trim().is_empty(),
                ),
                false => 0,
            };
            let kind = if skipped > 0 {
                i = start + skipped;
                Arc::new(Kind::PreambleHidden {
                    line_count: skipped,
                })
            } else if let Some(cut) = Cut::of(s, two) {
                Arc::new(Kind::Divider(cut))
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
                let raw = if env.is_some_and(|(name, _)| CODE.contains(&name)) {
                    &lines
                } else {
                    &cleaned
                };
                let delimiter = if let Some((name, rest)) = env {
                    if display_math(name)
                        || BLOCKS.contains(&name.trim_end_matches('*'))
                        || theorems.contains_key(name)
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
                if let Some((name, _)) = env
                    && matches!(name, "itemize" | "enumerate")
                {
                    let open = format!(r"\begin{{{name}}}");
                    let close = format!(r"\end{{{name}}}");
                    let mut depth = 0isize;
                    let Some(last) = raw[start..].iter().position(|line| {
                        depth += places(line, &open).count() as isize
                            - places(line, &close).count() as isize;
                        depth <= 0
                    }) else {
                        continue;
                    };
                    i = start + last + 1;
                } else if let Some((first, close)) = delimiter
                    && split_unescaped(first, &close).is_none()
                {
                    if missing_closers.contains(&close) {
                        continue;
                    }
                    let opener = env.map_or_else(
                        || {
                            if s.starts_with("$$") {
                                "$$".to_owned()
                            } else {
                                r"\[".to_owned()
                            }
                        },
                        |(name, _)| format!(r"\begin{{{name}}}"),
                    );
                    let Some(end) = raw[i..].iter().position(|l| {
                        let next = l.trim_start();
                        split_unescaped(l, &close).is_some()
                            || (opener != "$$" && next.starts_with(&opener))
                            || (opener == "$$" && next.starts_with("$$") && next.len() > 2)
                    }) else {
                        missing_closers.insert(close);
                        continue;
                    };
                    let next = raw[i + end].trim_start();
                    if (opener != "$$" && next.starts_with(&opener))
                        || (opener == "$$" && next.starts_with("$$") && next.len() > 2)
                    {
                        continue;
                    }
                    i += end + 1;
                }
                // Running text stays line by line, and editing one never opens its
                // neighbors.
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
                let is_paragraph =
                    self.is_reading && env.is_none() && i == start + 1 && is_prose(s);
                if is_paragraph {
                    let goes_on = |&at: &usize| {
                        let line = cleaned[at].trim();
                        let is_title = [r"\paragraph", r"\subparagraph"];
                        // A comment in the middle does not end the paragraph.
                        line.is_empty() && !lines[at].trim().is_empty()
                            || is_prose(line)
                                && !is_title.iter().any(|title| line.starts_with(title))
                    };
                    i += (i..lines.len()).take_while(goes_on).count();
                }
                // Almost every block is a single line, and it is already done in `raw`.
                let mut key: Cow<str> = match &raw[start..i] {
                    [line] => (*line).into(),
                    several if is_paragraph => {
                        let printed = several.iter().filter(|line| !line.trim().is_empty());
                        printed.copied().collect::<Vec<_>>().join("\n").into()
                    }
                    several => several.join("\n").into(),
                };
                if matches!(env, Some(("minipage", _)))
                    && let Some((_, suffix)) = key.rsplit_once(r"\end{minipage}")
                    && spacing(suffix)
                {
                    let length = key.len() - suffix.len();
                    key.to_mut().truncate(length);
                }
                if env.is_none()
                    && !self.is_reading
                    && i == start + 1
                    && lines[start] != cleaned[start]
                    && !s.starts_with("$$")
                    && !s.starts_with(r"\[")
                {
                    key = lines[start].into();
                }
                let read = |key: &str| {
                    if is_paragraph {
                        let spans = inline(key);
                        return Some(Kind::TextParagraph { spans });
                    }
                    let mut kind = parse_kind(key, i - start);
                    // The name the document chose comes first.
                    if let Some((name, body)) = env
                        && let Some(printed) = theorems.get(name)
                    {
                        let (title, _) = options(body);
                        let body = key.trim_start();
                        let body = &body[body.find('}')? + 1..];
                        let (_, body) = options(body);
                        let end = format!(r"\end{{{name}}}");
                        kind = Some(Kind::CalloutBlock {
                            kind: printed.clone(),
                            title: (!title.is_empty()).then(|| inline(title)),
                            body: inline(body.trim().trim_end_matches(&end).trim()),
                        });
                    }
                    kind
                };
                let Some(kind) = remembered(&mut self.cache, &mut cache, key, read) else {
                    continue;
                };
                kind
            };
            self.blocks.push(Block {
                start_line: start,
                end_line: i - 1,
                kind,
                meta: Arc::default(),
            });
        }
        if self
            .blocks
            .iter()
            .any(|b| matches!(&*b.kind, Kind::Outline(_)))
        {
            let path = self.document.as_ref().and_then(|p| p.canonicalize().ok());
            let path = path.unwrap_or_default();
            let base = path.parent().unwrap_or(Path::new(""));
            let root = self.root.as_ref().and_then(|root| root.canonicalize().ok());
            let root = root.filter(|root| base.starts_with(root));
            let mut outline = Outline {
                sources: &mut self.sources,
                root: root.as_deref().unwrap_or(base),
                base,
                entries: vec![],
                files: vec![],
                visited: Default::default(),
                numbers: [0; 5],
                is_appendix: false,
            };
            outline.collect(&path, &source, 0);
            let entries = Arc::new(Kind::Outline(outline.entries));
            for b in &mut self.blocks {
                if matches!(&*b.kind, Kind::Outline(_)) {
                    b.kind = entries.clone();
                    Arc::make_mut(&mut b.meta)
                        .outline_files
                        .clone_from(&outline.files);
                }
            }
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
    fn thesis_blocks_have_disjoint_source_ranges() {
        let rope = Rope::from_str(include_str!(
            "../../../../examples/thesis_benchmark/main.tex"
        ));
        let mut parser = Parser::default();
        let blocks = parser.parse(&rope);
        assert!(!blocks.is_empty());
        assert!(
            blocks
                .windows(2)
                .all(|pair| pair[0].end_line < pair[1].start_line)
        );
        assert!(
            blocks
                .iter()
                .all(|b| b.start_line <= b.end_line && b.end_line < rope.len_lines())
        );
    }
    /// A displayed formula inside a theorem, a proof or a list is drawn, and the
    /// numbering of the ones outside stays right.
    #[test]
    fn equations_inside_a_theorem_are_drawn_and_counted() {
        let text = r"\begin{equation}\label{eq:a}
a
\end{equation}
\begin{theorem}\label{thm:é}
Se $x$ 🙂, vale \[
x = \sum_{n} b_n
\] e também
\begin{equation}\label{eq:b}
b
\end{equation}
\end{theorem}
\begin{enumerate}
\item Um $$c$$ dois
\begin{align}
d \label{eq:d} \\ e \label{eq:e}
\end{align}
\end{enumerate}
\begin{equation}\label{eq:f}
f
\end{equation}";
        let mut parser = Parser::default();
        parser.parse(&Rope::from_str(text));
        let blocks = &parser.blocks;
        let Kind::CalloutBlock { body, .. } = &*blocks[1].kind else {
            panic!()
        };
        let displays: Vec<_> = body
            .iter()
            .filter_map(|span| match span {
                InlineSpan::Display(env, _) => Some(env.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(displays, [r"\[", "equation"]);
        // The space around it does not open an empty line.
        assert!(
            body.iter()
                .any(|span| matches!(span, InlineSpan::Text(t) if t.starts_with("e também")))
        );
        let number = |key: &str| parser.labels[key].number.as_str();
        assert_eq!(
            ["eq:a", "eq:b", "eq:d", "eq:e", "eq:f"].map(number),
            ["1", "2", "3", "4", "5"]
        );
        assert_eq!(
            parser.labels["thm:é"].kind,
            LabelKind::Theorem("Theorem".into())
        );
        assert_eq!(
            blocks
                .iter()
                .map(|b| b.meta.first_equation)
                .collect::<Vec<_>>(),
            [1, 2, 3, 5]
        );
    }
    /// On the sheet, the lines of a paragraph are a single text; in the editor, each is
    /// its own.
    #[test]
    fn a_page_joins_the_lines_of_a_paragraph() {
        let text = "Uma linha 🙂\n\\textbf{com} ação % nota\ne o fim.\n\n\\section{É}\nOutro\n\\begin{equation}\nx\n\\end{equation}\ntexto\n\\paragraph{Novo} a\nb";
        let rope = Rope::from_str(text);
        let lines = |is_reading| {
            let mut parser = Parser {
                is_reading,
                ..Default::default()
            };
            let blocks = parser.parse(&rope).iter();
            blocks
                .map(|b| (b.start_line, b.end_line))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            lines(true),
            [(0, 2), (4, 4), (5, 5), (6, 8), (9, 9), (10, 11)]
        );
        assert_eq!(lines(false).len(), 9);
        let mut parser = Parser {
            is_reading: true,
            ..Default::default()
        };
        let Kind::TextParagraph { spans } = &*parser.parse(&rope)[0].kind else {
            panic!()
        };
        assert!(
            matches!(&spans[..], [InlineSpan::Text(a), InlineSpan::Styled(..), InlineSpan::Text(b)]
            if a == "Uma linha 🙂 " && b.contains("ação") && b.ends_with("e o fim."))
        );
    }
    /// The sheet shows what TeX prints: not the comments nor the settings.
    #[test]
    fn a_page_hides_what_tex_does_not_print() {
        let text = "% topo 🙂\n\\documentclass{article}\n\\title{É}\n\\begin{document}\nUma\n% nota\nlinha.\n\n% só ação\n%\n\nDuas \\% certas.\n\\newcommand{\\x}[1]{%\n  #1}\n\\setlength\\parindent{0pt}\n\\setcounter{page}{2} Texto\n\\begin{comment}\nnada\n\\end{comment}\n\\begin{verbatim}\n% fica\n\\end{verbatim}\n\\section{Fim} % nota";
        let rope = Rope::from_str(text);
        let mut parser = Parser {
            is_reading: true,
            ..Default::default()
        };
        let blocks = parser.parse(&rope);
        let hidden: Vec<_> = blocks
            .iter()
            .filter(|b| matches!(&*b.kind, Kind::PreambleHidden { .. }))
            .map(|b| (b.start_line, b.end_line))
            .collect();
        assert_eq!(hidden, [(0, 0), (1, 2), (8, 10), (12, 14), (16, 18)]);
        let printed = format!("{blocks:?}");
        for gone in ["nota", "só ação", "parindent", "nada", "topo"] {
            assert!(!printed.contains(gone), "{gone}: {printed}");
        }
        for kept in ["Uma linha.", "certas", "Texto", "% fica", "Fim"] {
            assert!(printed.contains(kept), "{kept}: {printed}");
        }
        // In the editor, each comment is still a line to change.
        let mut parser = Parser::default();
        assert!(format!("{:?}", parser.parse(&rope)).contains("Uma"));
        assert_eq!(
            unprinted(
                &["\\newcommand{\\x}{", "sem fim 🙂"],
                &["\\newcommand{\\x}{", "sem fim 🙂"],
                true
            ),
            0
        );
        let mut parser = Parser {
            is_reading: true,
            format: Some(Format::Markdown),
            ..Default::default()
        };
        let blocks = parser.parse(&Rope::from_str("# É\n\n<!-- nota\n🙂 -->\n\nTexto"));
        assert!(matches!(
            &*blocks[1].kind,
            Kind::PreambleHidden { line_count: 2 }
        ));
        assert_eq!(blocks.len(), 3);
    }
    #[test]
    fn a_figure_keeps_every_picture() {
        let Kind::FigureBlock { images, caption } = figure(
            r"\centering \includegraphics[width=.4\textwidth]{ç ã.png}\includegraphics{b}\caption{é 🙂}",
        ) else {
            panic!()
        };
        let paths: Vec<_> = images.iter().map(|i| (i.path.as_str(), i.sub)).collect();
        assert_eq!(paths, [("ç ã.png", false), ("b", false)]);
        assert_eq!(caption.as_deref(), Some("é 🙂"));
        let Kind::FigureBlock { images, .. } = figure(
            r"\subfloat[Um]{\includegraphics{a}}\subcaptionbox{Dois\label{x}}[3cm]{\includegraphics{b}}\begin{subfigure}{1cm}\includegraphics{c}\includegraphics{d}\caption{Três}\end{subfigure}",
        ) else {
            panic!()
        };
        let captions: Vec<_> = images
            .iter()
            .map(|i| (i.sub, i.caption.as_deref()))
            .collect();
        assert_eq!(
            captions,
            [
                (true, Some("Um")),
                (true, Some("Dois")),
                (true, Some("Três")),
                (false, None)
            ]
        );
    }
    #[test]
    fn what_is_not_drawn_stays_as_source() {
        for (text, expected) in [
            (
                r"\meu[a]{é}{🙂} fim",
                r#"[Source("\\meu[a]{é}{🙂}"), Text(" fim")]"#,
            ),
            (
                r"\setcounter{page}{3}",
                r#"[Source("\\setcounter{page}{3}")]"#,
            ),
            (
                r"\textcite[p.~3]{silva}",
                r#"[Pill { command: "cite", key: "silva, p.\u{a0}3" }]"#,
            ),
            (
                r"\vspace*{1cm}",
                r#"[Styled("spacing", [Text("\\vspace*{1cm}")])]"#,
            ),
            (r"\newpage", r#"[Styled("spacing", [Text("\\newpage")])]"#),
            (r"{\bfseries ação}", r#"[Styled("textbf", [Text("ação")])]"#),
            (
                r"``a'' -- b\ldots{} \& c",
                r##"[Text("“a” – b"), Text("… "), Text("& c")]"##,
            ),
        ] {
            assert_eq!(format!("{:?}", inline(text)), expected, "{text}");
        }
    }
    #[test]
    fn tables_read_repeated_columns_and_wide_cells() {
        let Some(Kind::TabularBlock { alignments, rows }) = table(
            r"{@{}l*{2}{c}>{\raggedright}p{3cm}@{}}\toprule[1pt] \multicolumn{2}{c}{ç ã} & \multirow{2}{*}{é} & 🙂 \\[2pt] \cmidrule(lr){1-2} a & b & c & d \\ \bottomrule}",
        ) else {
            panic!()
        };
        use ColAlign::*;
        assert_eq!(alignments, [Left, Center, Center, Left]);
        let cells: Vec<_> = rows
            .iter()
            .filter_map(|row| match row {
                TabularRow::Cells(cells) => Some(cells.len()),
                _ => None,
            })
            .collect();
        assert_eq!(cells[..2], [4, 4]);
    }
    #[test]
    fn the_document_names_its_theorems() {
        let text = "\\newtheorem{teo}{Teorema}\r\n\\begin{document}\r\n\\begin{teo}[É 🙂]\r\nç ã\r\n\\end{teo}\r\n\\end{document}";
        let mut parser = Parser::default();
        let block = &parser.parse(&Rope::from_str(text))[2];
        let Kind::CalloutBlock { kind, title, body } = &*block.kind else {
            panic!("{:?}", block.kind)
        };
        assert_eq!((kind.as_str(), block.meta.number), ("Teorema", Some(1)));
        assert_eq!(
            format!("{title:?}{body:?}"),
            r#"Some([Text("É 🙂")])[Text("ç ã")]"#
        );
        let text = text.replace("Teorema", "Axioma");
        let block = &parser.parse(&Rope::from_str(&text))[2];
        assert!(matches!(&*block.kind, Kind::CalloutBlock { kind, .. } if kind == "Axioma"));
    }
    #[test]
    fn contents_follow_every_kind_of_include() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("ç ã 🙂");
        std::fs::create_dir_all(root.join("tex")).unwrap();
        std::fs::create_dir_all(root.join("partes")).unwrap();
        for (name, text) in [
            ("partes/a.tex", "\\section{A}"),
            ("partes/b.1.tex", "\\section{B}\n\\subsection{É}"),
            (
                "partes/c.tex",
                "\\section*{Fora}\n\\addcontentsline{toc}{section}{C}",
            ),
            (
                "partes/d.tex",
                "\\appendix\\section[Curto]{Um título\n longo}",
            ),
        ] {
            std::fs::write(root.join(name), text).unwrap();
        }
        let main = root.join("tex/main.tex");
        let source = "\\tableofcontents*\n\\input ../partes/a \n\\subfile{../partes/b.1}\n\\import{../partes/}{c}\n\\include{\"../partes/d\"}";
        std::fs::write(&main, source).unwrap();
        let mut parser = Parser::default();
        parser.set_document(Some(&main), Some(&root), 1);
        let Kind::Outline(entries) = &*parser.parse(&Rope::from_str(source))[0].kind else {
            panic!()
        };
        let entries: Vec<_> = entries
            .iter()
            .map(|(_, _, title)| {
                let text = title.iter().map(|span| match span {
                    InlineSpan::Text(text) => text.as_str(),
                    _ => "?",
                });
                text.collect::<String>()
            })
            .collect();
        assert_eq!(entries, ["1  A", "2  B", "2.1  É", "C", "A  Curto"]);
    }
    #[test]
    fn recursive_outline_is_ordered_cycle_safe_and_confined() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("root");
        std::fs::create_dir_all(root.join("chapters")).unwrap();
        let main = root.join("main.tex");
        let source = "\\tableofcontents\r\n\\section{ç}\r\n\\input{chapters/a}\r\n\\section{End}";
        std::fs::write(&main, source).unwrap();
        std::fs::write(
            root.join("chapters/a.tex"),
            "% \\section{ignore}\r\n\\chapter{ã}\r\n\\include{b.tex}",
        )
        .unwrap();
        std::fs::write(
            root.join("chapters/b.tex"),
            "\\input{../main}\r\n\\input{../../escape}\r\n\\section{é 🙂}",
        )
        .unwrap();
        std::fs::write(dir.path().join("escape.tex"), r"\section{outside}").unwrap();
        let mut parser = Parser::default();
        parser.set_document(Some(&main), None, 1);
        let toc = &parser.parse(&Rope::from_str(source))[0];
        let Kind::Outline(entries) = &*toc.kind else {
            panic!()
        };
        assert_eq!(
            entries.iter().map(|e| e.0).collect::<Vec<_>>(),
            [1, 1, 2, 3]
        );
        assert!(
            toc.meta.outline_files[2]
                .as_ref()
                .unwrap()
                .ends_with("chapters/b.tex")
        );
        assert!(toc.meta.outline_files[3].is_none());
    }
    #[test]
    fn malformed_iteration_does_not_swallow_math_or_graphics() {
        let text = Rope::from_str(
            r"\foreach \k in {1,2} {
\[x_{
\[a+b\]
\includegraphics[width=.5\linewidth]{ç ã é 🙂.png}",
        );
        let mut parser = Parser::default();
        let blocks = parser.parse(&text);
        assert!(
            blocks
                .iter()
                .any(|b| b.start_line == 2 && matches!(&*b.kind, Kind::DisplayMath { .. }))
        );
        assert!(blocks.iter().any(|b| b.start_line == 3
            && matches!(&*b.kind,Kind::FigureBlock{images,..} if images.len()==1)));
    }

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
    fn loose_commands_preserve_source() {
        for command in [
            r"\vspace*{3em}",
            r"\hspace{1cm}",
            r"\vfill",
            r"\smallskip",
            r"\medskip",
            r"\bigskip",
        ] {
            assert!(
                matches!(parse_kind(command,1),Some(Kind::TextParagraph{spans}) if matches!(spans.as_slice(),[InlineSpan::Styled(name,children)] if name=="spacing" && matches!(children.as_slice(),[InlineSpan::Text(text)] if text==command))),
                "{command}"
            );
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
                if let Kind::Divider(cut) = &*b.kind {
                    Some(*cut)
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(dividers, [Cut::Column, Cut::Column, Cut::Page, Cut::Page]);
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
    fn four_list_levels_and_crlf_outline() {
        let source = include_str!("../../../../tests/fixtures/wave_b.tex")
            .lines()
            .collect::<Vec<_>>()
            .join("\r\n");
        let mut parser = Parser::default();
        let blocks = parser.parse(&Rope::from_str(&source));
        let Kind::Outline(entries) = &*blocks[0].kind else {
            panic!()
        };
        assert_eq!(entries.iter().map(|e| e.0).collect::<Vec<_>>(), [1, 2, 3]);
        let Kind::ListBlock { items, .. } = &*blocks[4].kind else {
            panic!()
        };
        assert_eq!(
            items.iter().map(|i| i.depth).collect::<Vec<_>>(),
            [0, 1, 2, 3, 0]
        );
        for (item, marker) in items.iter().zip(["•", "(a)", "◦", "A.", "•"]) {
            assert!(matches!(item.label.as_deref(), Some([InlineSpan::Text(t)]) if t == marker));
        }
        assert!(
            matches!(&inline(r"\today")[..], [InlineSpan::Text(t)] if t.len() == 10 && t.matches('-').count() == 2)
        );
        assert!(
            matches!(parse_kind(r"\vspace{1em}ç ã é 🙂", 1), Some(Kind::TextParagraph { spans }) if matches!(spans.last(), Some(InlineSpan::Text(t)) if t.contains('🙂')))
        );
    }

    #[test]
    fn prose_accents_preserve_char_and_utf8_boundaries() {
        let text =
            r#"🙂 ç ã é Implementa\c{c}\~ao quadril\'ateros Mec\^anica tr\^es \'{a} \c c \"u"#;
        let projected = "🙂 ç ã é Implementação quadriláteros Mecânica três á ç ü";
        assert!(matches!(inline(text).as_slice(), [InlineSpan::Text(s)] if s == projected));
        let rope = Rope::from_str(text);
        let glyphs: Vec<_> = projected_chars(text).collect();
        assert_eq!(glyphs.iter().map(|g| g.0).collect::<String>(), projected);
        for (glyph, span) in glyphs {
            let source = rope.slice(span.clone()).to_string();
            assert_eq!(
                source.len(),
                rope.char_to_byte(span.end) - rope.char_to_byte(span.start)
            );
            if span.len() > 1 {
                assert_eq!(
                    crate::latex::accent(source.chars()),
                    Some((glyph, span.len()))
                );
            }
        }
    }

    #[test]
    fn nested_styles_and_escaped_delimiters() {
        let spans = inline(
            r"\noindent\textbf{\textit{nested {words}}} \$5 $x^2$ \(a+b\)\smallskip\vspace{2em}",
        );
        assert!(
            matches!(&spans[0],InlineSpan::Styled(b,inner) if b=="textbf" &&
            matches!(&inner[..],[InlineSpan::Styled(i,t)] if i=="textit" &&
                matches!(&t[..],[InlineSpan::Text(text)] if text=="nested words")))
        );
        assert!(matches!(&spans[2], InlineSpan::Text(t) if t.starts_with("$")));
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
        assert!(
            matches!(spans.as_slice(), [.., InlineSpan::Math(_), InlineSpan::Styled(a, _), InlineSpan::Styled(b, _)] if a == "spacing" && b == "spacing")
        );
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

#[test]
fn unchanged_project_files_are_read_once() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("ação.tex");
    std::fs::write(&path, "um").unwrap();
    let mut sources = SourceCache::default();
    let first = sources.read(&path).unwrap();
    assert!(Arc::ptr_eq(&first, &sources.read(&path).unwrap()));
    std::fs::write(&path, "mais longo").unwrap();
    assert_eq!(&*sources.read(&path).unwrap(), "mais longo");
    assert!(sources.read(folder.path()).is_none());
}
