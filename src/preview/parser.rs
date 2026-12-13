use ropey::Rope;
use std::{collections::HashMap, sync::Arc};

#[derive(Debug, Clone)]
pub enum InlineSpan {
    Text(String),
    Styled(String, Vec<InlineSpan>),
    Math(String),
    Pill(String),
    Link(String, String),
}
#[derive(Debug)]
pub enum TabularRow {
    Rule(String),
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
    TitleBlock {
        title: Option<String>,
        author: Option<String>,
        date: Option<String>,
    },
    Section {
        level: u8,
        title: String,
    },
    DisplayMath {
        latex: String,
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
        alignments: Vec<char>,
        rows: Vec<TabularRow>,
    },
    CalloutBlock {
        kind: String,
        title: Option<String>,
        body: Vec<InlineSpan>,
    },
    TikzPlaceholder {
        line_count: usize,
    },
    ListBlock {
        ordered: bool,
        items: Vec<Vec<InlineSpan>>,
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
}
#[derive(Default)]
pub struct Parser {
    previous: Option<Rope>,
    blocks: Vec<Block>,
    cache: HashMap<String, Arc<Kind>>,
}

fn group(s: &str, open: char, close: char) -> Option<(&str, &str)> {
    let s = s.trim_start().strip_prefix(open)?;
    let mut depth = 1usize;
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
fn arg(s: &str) -> Option<(&str, &str)> {
    group(s, '{', '}')
}
fn options(s: &str) -> (&str, &str) {
    group(s, '[', ']').unwrap_or(("", s))
}
fn command(s: &str, name: &str) -> Option<String> {
    let (_, after) = s.split_once(name)?;
    Some(arg(options(after).1)?.0.trim().into())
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
            .and_then(|v| v.split_once('$'))
            .or_else(|| s.strip_prefix(r"\(")?.split_once(r"\)"))
        {
            spans.push(Math(s[..s.len() - tail.len()].into()));
            s = tail;
            continue;
        }
        if let Some(rest) = s.strip_prefix('\\') {
            let n = rest.bytes().take_while(u8::is_ascii_alphabetic).count();
            let cmd = &rest[..n];
            let tail = &rest[n..];
            if matches!(cmd, "noindent" | "clearpage" | "newpage" | "centering") {
                s = tail.trim_start();
                continue;
            }
            if let Some((value, next)) = arg(options(tail).1) {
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
                    "cite" => Pill(format!("[{value}]")),
                    "ref" => Pill(value.into()),
                    "eqref" => Pill(format!("({value})")),
                    "label" => {
                        s = next;
                        continue;
                    }
                    _ => Text(format!("\\{cmd}{{{value}}}")),
                };
                spans.push(span);
                s = end;
                continue;
            }
            if n == 0
                && let Some(c) = tail.chars().next()
                && "%$&_#{}".contains(c)
            {
                spans.push(Text(c.to_string()));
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
    let alignments = cols.chars().filter(|c| "lcr".contains(*c)).collect();
    let mut rows = Vec::new();
    let mut cells = Vec::new();
    let mut cell = String::new();
    let mut rest = body;
    while !rest.is_empty() {
        if let Some(rule) = [r"\toprule", r"\midrule", r"\bottomrule", r"\hline"]
            .into_iter()
            .find(|r| rest.starts_with(r))
        {
            rows.push(TabularRow::Rule(rule.into()));
            rest = &rest[rule.len()..];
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
        "tabular" => return table(body),
        "equation" | "align" | "gather" | "multline" => Kind::DisplayMath {
            latex: body.trim().into(),
        },
        "abstract" | "theorem" | "lemma" | "definition" | "corollary" | "remark" | "proof" => {
            Kind::CalloutBlock {
                kind: name.into(),
                title: (!opts.is_empty()).then(|| opts.into()),
                body: inline(rest.trim()),
            }
        }
        "enumerate" | "itemize" | "description" => Kind::ListBlock {
            ordered: name == "enumerate",
            items: body
                .split(r"\item")
                .skip(1)
                .map(|item| inline(item.trim()))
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
fn boundary(s: &str) -> bool {
    s.is_empty()
        || heading(s).is_some()
        || s.starts_with(r"\begin{")
        || [
            r"\end{",
            r"\maketitle",
            r"\[",
            "$$",
            r"\title{",
            r"\author{",
            r"\date{",
            r"\documentclass",
            r"\usepackage",
            r"\newcommand",
            r"\label{",
        ]
        .iter()
        .any(|x| s.starts_with(x))
}
impl Parser {
    // Reuse parsed blocks by content so insertions above a block only move its range.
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
        let lines: Vec<_> = (0..rope.len_lines())
            .map(|i| {
                let from = rope.line_to_byte(i);
                let to = rope.line_to_byte(i + 1);
                source[from..to].trim_end_matches([
                    '\r', '\n', '\u{b}', '\u{c}', '\u{85}', '\u{2028}', '\u{2029}',
                ])
            })
            .collect();
        let cleaned: Vec<_> = lines.iter().map(|l| clean(l)).collect();
        let doc = std::cell::OnceCell::new();
        let mut i = 0;
        while i < lines.len() {
            let start = i;
            let s = cleaned[i].trim();
            i += 1;
            if s.is_empty() {
                continue;
            }
            let kind = if s.starts_with(r"\maketitle") {
                let doc = doc.get_or_init(|| cleaned.join("\n"));
                Kind::TitleBlock {
                    title: command(doc, r"\title"),
                    author: command(doc, r"\author"),
                    date: command(doc, r"\date"),
                }
            } else if let Some((level, tail)) = heading(s) {
                let Some((title, _)) = arg(options(tail).1) else {
                    continue;
                };
                Kind::Section {
                    level,
                    title: title.into(),
                }
            } else {
                let env = s.strip_prefix(r"\begin").and_then(arg).map(|v| v.0);
                let delimiters = if let Some(name) = env {
                    if matches!(name, "document" | "table" | "center" | "minipage") {
                        continue;
                    }
                    Some((format!(r"\begin{{{name}}}"), format!(r"\end{{{name}}}")))
                } else if s.starts_with("$$") {
                    Some(("$$".into(), "$$".into()))
                } else if s.starts_with(r"\[") {
                    Some((r"\[".into(), r"\]".into()))
                } else {
                    None
                };
                let raw = if env == Some("lstlisting") {
                    &lines
                } else {
                    &cleaned
                };
                if let Some((open, close)) = &delimiters {
                    let Some(first) = s.strip_prefix(open) else {
                        continue;
                    };
                    if !first.contains(close) {
                        let Some(end) = raw[i..].iter().position(|line| line.contains(close))
                        else {
                            continue;
                        };
                        i += end + 1;
                    }
                } else {
                    if boundary(s) {
                        continue;
                    }
                    while i < lines.len() && !boundary(cleaned[i].trim()) {
                        i += 1;
                    }
                }
                let key = raw[start..i].join("\n");
                let cached = self
                    .cache
                    .get(&key)
                    .cloned()
                    .or_else(|| cache.get(&key).cloned());
                let parsed = if let Some(value) = cached {
                    value
                } else {
                    let value = if let Some((open, close)) = delimiters {
                        let Some((body, after)) = key
                            .trim()
                            .strip_prefix(&open)
                            .and_then(|v| v.split_once(&close))
                        else {
                            continue;
                        };
                        if !after.trim().is_empty() {
                            continue;
                        }
                        if let Some(name) = env {
                            let Some(kind) = environment(name, body, i - start) else {
                                continue;
                            };
                            kind
                        } else {
                            Kind::DisplayMath {
                                latex: body.trim().into(),
                            }
                        }
                    } else {
                        Kind::TextParagraph {
                            spans: inline(key.trim()),
                        }
                    };
                    Arc::new(value)
                };
                cache.insert(key, parsed.clone());
                self.blocks.push(Block {
                    start_line: start,
                    end_line: i - 1,
                    kind: parsed,
                });
                continue;
            };
            self.blocks.push(Block {
                start_line: start,
                end_line: i - 1,
                kind: Arc::new(kind),
            });
        }
        self.cache = cache;
        self.previous = Some(rope.clone());
        &self.blocks
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
            matches!(&*blocks[2].kind,Kind::ListingBlock{caption:Some(c),code,..} if c=="Code, sample"&&code.contains('%'))
        );
    }
}
