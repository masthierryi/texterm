//! Lê Markdown para o modo Fast. A sintaxe é a do Pandoc, que grava o PDF.
//!
//! Como no LaTeX, cada linha de um parágrafo continua sendo uma linha, e editar uma
//! nunca abre as vizinhas.
use super::parser::{ColAlign, Cut, InlineSpan, Kind, ListItem, Picture, TabularRow};
use regex::Regex;
use std::{collections::HashMap, ops::Range, sync::LazyLock};

/// O texto de cada nota de rodapé, pelo nome.
pub(super) type Notes = HashMap<String, String>;

macro_rules! regex {
    ($pattern:expr) => {{
        static REGEX: LazyLock<Regex> = LazyLock::new(|| Regex::new($pattern).unwrap());
        &*REGEX
    }};
}

fn item_mark(line: &str) -> Option<regex::Captures<'_>> {
    regex!(r"^([ \t]*)([-*+]|\d{1,9}[.)])(?:[ \t]+|$)(\[[ xX]\][ \t]+)?(.*)$").captures(line)
}
fn is_rule(line: &str) -> bool {
    let mark = line.trim_start().chars().next().unwrap_or(' ');
    "-*_".contains(mark)
        && line.chars().all(|c| c == mark || c.is_whitespace())
        && line.matches(mark).count() >= 3
}
/// ` ``` ` ou `~~~`, e o que vem depois.
fn fence(line: &str) -> Option<(&str, &str)> {
    let line = line.trim_start();
    let mark = line.chars().next().filter(|c| "`~".contains(*c))?;
    let count = line.chars().take_while(|c| *c == mark).count();
    let (marks, name) = line.split_at(count);
    (count >= 3 && !name.contains('`')).then_some((marks, name.trim()))
}
/// `|---|:-:|` embaixo dos nomes das colunas.
fn alignments(line: &str) -> Option<Vec<ColAlign>> {
    if !line.contains('-') || !line.contains('|') {
        return None;
    }
    let cells = cells(line);
    let align = |cell: &String| {
        let marks = cell.trim_start_matches(':').trim_end_matches(':');
        let is_mark = !marks.is_empty() && marks.chars().all(|c| c == '-');
        is_mark.then(|| match (cell.starts_with(':'), cell.ends_with(':')) {
            (true, true) => ColAlign::Center,
            (false, true) => ColAlign::Right,
            _ => ColAlign::Left,
        })
    };
    cells.iter().map(align).collect()
}
fn cells(line: &str) -> Vec<String> {
    let line = line.trim();
    let line = line.strip_prefix('|').unwrap_or(line);
    let mut cells = vec![String::new()];
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next() {
                Some('|') => cells.last_mut().unwrap().push('|'),
                next => {
                    cells.last_mut().unwrap().push('\\');
                    cells.last_mut().unwrap().extend(next);
                }
            },
            '|' => cells.push(String::new()),
            c => cells.last_mut().unwrap().push(c),
        }
    }
    if cells.len() > 1 && cells.last().is_some_and(|cell| cell.trim().is_empty()) {
        cells.pop();
    }
    cells.iter().map(|cell| cell.trim().to_owned()).collect()
}
fn table_caption(line: &str) -> Option<&str> {
    line.strip_prefix("Table:").or(line.strip_prefix(": "))
}
/// O valor de um atributo de uma tag de HTML.
fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let at = tag.find(&format!(" {name}="))? + name.len() + 2;
    let quote = tag[at..].chars().next().filter(|c| matches!(c, '"' | '\''));
    match quote {
        Some(quote) => tag[at + 1..].split(quote).next(),
        None => tag[at..].split([' ', '>']).next(),
    }
}
/// `![legenda](caminho){width=50%}` ou `<img src="caminho" alt="legenda">` sozinho na
/// linha, também dentro de `<p align="center">`.
fn picture(line: &str) -> Option<(String, String)> {
    if let Some(tag) =
        regex!(r"^(?:<p[^>]*>)?\s*(<img\s[^<>]*>)\s*(?:</p>)?$").captures(line.trim())
    {
        let path = attribute(&tag[1], "src")?;
        return Some((String::new(), path.to_owned()));
    }
    let found =
        regex!(r"^!\[(.*)\]\((?:<([^>]*)>|([^)\x22]*?))(?:\s+\x22[^\x22]*\x22)?\)(?:\{[^}]*\})?$");
    let found = found.captures(line.trim())?;
    let path = found.get(2).or(found.get(3))?.as_str();
    Some((found[1].to_owned(), path.to_owned()))
}

/// As linhas de cada bloco. O que ainda está aberto, como uma cerca sem o fim, por
/// enquanto é uma linha comum.
pub(super) fn blocks(lines: &[&str]) -> Vec<Range<usize>> {
    let mut blocks: Vec<Range<usize>> = Vec::new();
    let mut i = 0;
    let end_of = |from: usize, is_end: &dyn Fn(&str) -> bool| {
        let rest = lines.get(from..)?;
        Some(from + rest.iter().position(|line| is_end(line))? + 1)
    };
    while i < lines.len() {
        let line = lines[i].trim_end();
        let text = line.trim_start();
        if text.is_empty() {
            i += 1;
            continue;
        }
        let next = lines.get(i + 1).map_or("", |line| line.trim());
        let end = if i == 0 && line == "---" {
            end_of(1, &|line| matches!(line.trim_end(), "---" | "..."))
        } else if let Some((marks, _)) = fence(line) {
            end_of(i + 1, &|line| {
                fence(line).is_some_and(|(end, name)| name.is_empty() && end.starts_with(marks))
            })
        } else if let Some(rest) = text.strip_prefix("$$") {
            match rest.contains("$$") {
                true => Some(i + 1),
                false => end_of(i + 1, &|line| line.contains("$$")),
            }
        } else if let Some(rest) = text.strip_prefix("\\begin{") {
            let name = rest.split('}').next().unwrap_or_default();
            let close = format!("\\end{{{name}}}");
            end_of(i, &|line| line.contains(&close))
        } else if text.starts_with("<!--") {
            end_of(i, &|line| line.contains("-->"))
        } else if text.contains('|') && alignments(next).is_some() {
            let rows = lines[i + 2..].iter();
            let mut end = i + 2 + rows.take_while(|line| line.contains('|')).count();
            let blank = lines[end..].iter().take_while(|l| l.trim().is_empty());
            let after = end + blank.count();
            if lines.get(after).is_some_and(|l| table_caption(l).is_some()) {
                end = after + 1;
            }
            Some(end)
        } else if text.starts_with('>') {
            let is_alert = text.contains("[!");
            let mut end = i + 1;
            while let Some(line) = lines.get(end).map(|line| line.trim_start())
                && line.starts_with('>')
            {
                end += 1;
                // Uma linha vazia começa outro parágrafo.
                if !is_alert && line[1..].trim().is_empty() {
                    break;
                }
            }
            Some(end)
        } else if item_mark(line).is_some() && !is_rule(line) {
            let mut end = i + 1;
            let mut at = i + 1;
            while let Some(line) = lines.get(at) {
                let is_blank = line.trim().is_empty();
                let goes_on = item_mark(line).is_some() && !is_rule(line)
                    || line.starts_with("  ")
                    || line.starts_with('\t')
                    || !is_blank && at == end && !starts_block(line);
                if !is_blank && (!goes_on || fence(line).is_some()) {
                    break;
                }
                at += 1;
                if !is_blank {
                    end = at;
                }
            }
            Some(end)
        } else if !next.is_empty()
            && !starts_block(line)
            && (next.chars().all(|c| c == '=') || next.chars().all(|c| c == '-') && next.len() > 1)
        {
            Some(i + 2)
        } else {
            None
        };
        let end = end.unwrap_or(i + 1);
        blocks.push(i..end);
        i = end;
    }
    blocks
}
fn starts_block(line: &str) -> bool {
    let text = line.trim_start();
    text.starts_with(['#', '>', '|'])
        || text.starts_with("$$")
        || text.starts_with("\\begin{")
        || fence(text).is_some()
        || item_mark(line).is_some()
        || is_rule(line)
}

/// `[^nome]: texto` em qualquer lugar do documento.
pub(super) fn notes(lines: &[&str]) -> Notes {
    let definition = regex!(r"^\[\^([^\]]+)\]:[ \t]*(.*)$");
    let found = lines.iter().filter_map(|line| definition.captures(line));
    found
        .map(|found| (found[1].to_owned(), found[2].to_owned()))
        .collect()
}

/// O valor de `name:` no cabeçalho, também uma lista.
fn header(lines: &[&str], name: &str) -> Option<String> {
    let clean = |text: &str| text.trim().trim_matches(['"', '\'']).to_owned();
    let at = lines.iter().position(|line| {
        line.strip_prefix(name)
            .is_some_and(|rest| rest.starts_with(':'))
    })?;
    let value = lines[at][name.len() + 1..].trim();
    let value = if let Some(list) = value.strip_prefix('[').and_then(|v| v.strip_suffix(']')) {
        list.split(',').map(clean).collect::<Vec<_>>().join(", ")
    } else if matches!(value, "" | "|" | ">") {
        let inside = lines[at + 1..]
            .iter()
            .take_while(|line| line.starts_with([' ', '-']) && **line != "---");
        let inside = inside.map(|line| clean(line.trim_start_matches([' ', '-'])));
        let separator = if value.is_empty() { ", " } else { " " };
        inside.collect::<Vec<_>>().join(separator)
    } else {
        clean(value)
    };
    (!value.is_empty()).then_some(value)
}

pub(super) fn kind(lines: &[&str], start: usize, notes: &Notes) -> Kind {
    let first = lines[0].trim_end();
    let text = first.trim_start();
    if start == 0 && first == "---" && lines.len() > 1 {
        let value = |name| header(lines, name).map(|value| printed(&value, notes));
        let title = value("title");
        return match title {
            Some(_) => Kind::TitleBlock {
                title,
                author: value("author"),
                date: value("date"),
            },
            None => Kind::PreambleHidden {
                line_count: lines.len(),
            },
        };
    }
    if let Some((_, name)) = fence(first).filter(|_| lines.len() > 1) {
        // `{.python caption="…"}` é como o Pandoc escreve atributos.
        let name = name.trim_matches(['{', '}']);
        let name = name.split_whitespace().next().unwrap_or_default();
        let name = name.trim_start_matches('.');
        return Kind::ListingBlock {
            language: (!name.is_empty()).then(|| name.to_owned()),
            caption: None,
            code: lines[1..lines.len() - 1].join("\n"),
        };
    }
    if let Some(rest) = text.strip_prefix("$$")
        && (lines.len() > 1 || rest.contains("$$"))
    {
        let body = lines.join("\n");
        let body = body.trim().trim_start_matches("$$");
        let body = body.rsplit_once("$$").map_or(body, |(body, _)| body);
        return Kind::DisplayMath {
            latex: body.trim().to_owned(),
            numbered: false,
            env_name: "$$".into(),
        };
    }
    if text.starts_with("\\begin{")
        && lines.len() > 1
        && let Some(kind) = super::parser::latex_kind(&lines.join("\n"), lines.len())
    {
        return kind;
    }
    if text.starts_with("<!--") {
        let spans = vec![InlineSpan::Comment(lines.join(" "))];
        return Kind::TextParagraph { spans };
    }
    if let Some(alignments) = lines.get(1).and_then(|line| alignments(line))
        && text.contains('|')
    {
        return table(lines, alignments, notes);
    }
    if text.starts_with('>') {
        return quote(lines, notes);
    }
    let level = text.chars().take_while(|c| *c == '#').count();
    let title = |text: &str, level: usize| Kind::Section {
        level: (level + 1).min(4) as u8,
        numbered: false,
        title: spans(text, notes),
    };
    if (1..=6).contains(&level)
        && let Some(rest) = text
            .get(level..)
            .filter(|rest| rest.starts_with([' ', '\t']))
    {
        let rest = regex!(r"[ \t]*(?:#+)?[ \t]*(?:\{[^}]*\})?[ \t]*$").replace(rest, "");
        return title(rest.trim(), level);
    }
    if let [name, under] = lines
        && !starts_block(name)
    {
        return title(name.trim(), if under.starts_with('=') { 1 } else { 2 });
    }
    if is_rule(first) {
        return Kind::Divider(Cut::Rule);
    }
    if let Some(cut) = Cut::of(first, false) {
        return Kind::Divider(cut);
    }
    if item_mark(first).is_some() {
        return list(lines, notes);
    }
    if let Some((caption, path)) = picture(first) {
        let image = Picture {
            path,
            caption: None,
            sub: false,
        };
        let caption = (!caption.is_empty()).then(|| printed(&caption, notes));
        return Kind::FigureBlock {
            images: vec![image],
            caption,
        };
    }
    let mut spans = spans(first, notes);
    if spans.is_empty() {
        spans.push(InlineSpan::Text(" ".into()));
    }
    Kind::TextParagraph { spans }
}

fn table(lines: &[&str], alignments: Vec<ColAlign>, notes: &Notes) -> Kind {
    let row = |line: &str, is_head: bool| {
        let cells = cells(line).into_iter().map(|cell| {
            let inside = spans(&cell, notes);
            match is_head && !inside.is_empty() {
                true => vec![InlineSpan::Styled("textbf".into(), inside)],
                false => inside,
            }
        });
        TabularRow::Cells(cells.take(alignments.len()).collect())
    };
    let mut rows = vec![TabularRow::Rule(None)];
    // Uma tabela sem cabeçalho tem nomes vazios.
    if cells(lines[0]).iter().any(|cell| !cell.is_empty()) {
        rows.push(row(lines[0], true));
        rows.push(TabularRow::Rule(None));
    }
    let mut caption = None;
    for line in lines[2..].iter().filter(|line| !line.trim().is_empty()) {
        match table_caption(line) {
            Some(text) => caption = Some(printed(text.trim(), notes)),
            None => rows.push(row(line, false)),
        }
    }
    rows.push(TabularRow::Rule(None));
    let grid = Kind::TabularBlock { alignments, rows };
    match caption {
        None => grid,
        caption => Kind::TableBlock {
            grid: Box::new(grid),
            caption,
        },
    }
}

fn quote(lines: &[&str], notes: &Notes) -> Kind {
    let inside = lines.iter().map(|line| {
        let line = line.trim_start();
        line.strip_prefix('>').unwrap_or(line).trim()
    });
    let text = inside.collect::<Vec<_>>().join(" ");
    let text = text.trim();
    // O `> [!NOTE]` do GitHub.
    let alert = text
        .strip_prefix("[!")
        .and_then(|rest| rest.split_once(']'));
    let (title, text) = match alert {
        Some((name, rest)) => {
            use crate::i18n::tr;
            let title = match name.to_lowercase().as_str() {
                "note" => tr("Note"),
                "tip" => tr("Tip"),
                "important" => tr("Important"),
                "warning" => tr("Warning"),
                "caution" => tr("Caution"),
                _ => name,
            };
            (Some(title.to_owned()), rest.trim())
        }
        None => (None, text),
    };
    Kind::Boxed {
        quote: title.is_none(),
        title,
        body: spans(text, notes),
    }
}

fn list(lines: &[&str], notes: &Notes) -> Kind {
    let width = |space: &str| -> usize {
        let size = |c| if c == '\t' { 4 } else { 1 };
        space.chars().map(size).sum()
    };
    // O recuo de cada nível aberto, e o próximo número dele.
    let mut levels: Vec<(usize, Option<usize>)> = Vec::new();
    let mut items: Vec<ListItem> = Vec::new();
    let mut texts: Vec<String> = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        let Some(found) = item_mark(line).filter(|_| !is_rule(line)) else {
            if let (Some(item), Some(text)) = (items.last_mut(), texts.last_mut())
                && !line.trim().is_empty()
            {
                item.last = i;
                text.push(' ');
                text.push_str(line.trim());
            }
            continue;
        };
        let indent = width(&found[1]);
        while levels.len() > 1 && levels.last().is_some_and(|(at, _)| indent < *at) {
            levels.pop();
        }
        if levels.last().is_none_or(|(at, _)| indent > *at + 1) {
            levels.push((indent, None));
        }
        let depth = levels.len() - 1;
        let written = found[2].trim_end_matches(['.', ')']).parse::<usize>().ok();
        let mark = match (written, found.get(3)) {
            (_, Some(task)) if task.as_str().starts_with("[ ]") => "☐".to_owned(),
            (_, Some(_)) => "☑".to_owned(),
            // O primeiro número conta; o Pandoc continua a partir dele.
            (Some(written), _) => {
                let next = &mut levels[depth].1;
                let number = next.map_or(written, |last| last + 1);
                *next = Some(number);
                format!("{number}.")
            }
            _ => ["•", "–", "◦", "▪"][depth.min(3)].to_owned(),
        };
        items.push(ListItem {
            line: i,
            last: i,
            item_end: None,
            depth,
            label: Some(vec![InlineSpan::Text(mark)]),
            body: vec![],
        });
        texts.push(found[4].to_owned());
    }
    for i in 0..items.len() {
        let inside = items[i + 1..]
            .iter()
            .take_while(|item| item.depth > items[i].depth);
        let end = inside.map(|item| item.last).last().unwrap_or(items[i].last);
        items[i].item_end = Some(end);
        items[i].body = spans(&texts[i], notes);
    }
    Kind::ListBlock {
        // Cada item leva a própria marca.
        ordered: false,
        items,
    }
}

/// O texto sem marcas, para os lugares que leem LaTeX: legendas e títulos.
fn printed(text: &str, notes: &Notes) -> String {
    fn write(spans: &[InlineSpan], text: &mut String) {
        for span in spans {
            match span {
                InlineSpan::Text(part) | InlineSpan::Link(_, part) => {
                    for c in part.chars() {
                        if "%$&_#{}".contains(c) {
                            text.push('\\');
                        }
                        text.push(if c == '\\' { '∖' } else { c });
                    }
                }
                InlineSpan::Styled(style, inside) => {
                    text.push_str(&format!("\\{style}{{"));
                    write(inside, text);
                    text.push('}');
                }
                InlineSpan::Math(math) => text.push_str(math),
                InlineSpan::Pill { key, .. } => text.push_str(&format!("[{key}]")),
                _ => {}
            }
        }
    }
    let mut printed = String::new();
    write(&spans(text, notes), &mut printed);
    printed
}

/// O fim de uma parte que se abriu com `mark`: onde o texto para e onde a próxima
/// começa.
fn close(text: &str, mark: &str) -> Option<usize> {
    let mut before = ' ';
    let mut i = 0;
    while let Some(c) = text[i..].chars().next() {
        let rest = &text[i..];
        if c == '\\' {
            i += 1 + rest[1..].chars().next().map_or(0, char::len_utf8);
            before = 'x';
            continue;
        }
        if c == '`'
            && let Some(end) = rest[1..].find('`')
        {
            i += end + 2;
            before = '`';
            continue;
        }
        if rest.starts_with(mark) && !before.is_whitespace() {
            let run = rest.chars().take_while(|next| *next == c).count();
            let after = rest[mark.len()..].chars().next();
            let is_inside_word = mark == "_" && after.is_some_and(char::is_alphanumeric);
            // Um `**` dentro de `*…*` é de outra parte.
            let is_other = mark.len() == 1 && run == 2 && "*_~".contains(c);
            if !is_inside_word && !is_other {
                // `***` fecha primeiro a parte de dentro.
                let extra = run.saturating_sub(mark.len());
                return Some(
                    i + if mark.len() == 2 && run == 3 {
                        extra
                    } else {
                        0
                    },
                );
            }
            i += run;
            before = c;
            continue;
        }
        // Depois de um espaço ele abre outra parte, com todas as marcas juntas.
        let is_mark = mark.starts_with(c) && c.is_ascii();
        let run = rest
            .chars()
            .take_while(|next| is_mark && *next == c)
            .count();
        before = c;
        i += run.max(c.len_utf8());
    }
    None
}

pub(super) fn spans(text: &str, notes: &Notes) -> Vec<InlineSpan> {
    parts(text, notes, 0)
}

fn parts(text: &str, notes: &Notes, depth: u8) -> Vec<InlineSpan> {
    let mut spans: Vec<InlineSpan> = Vec::new();
    let mut plain = String::new();
    let mut rest = text;
    let mut before = ' ';
    while let Some(c) = rest.chars().next() {
        let Some((span, length)) = part(rest, before, notes, depth) else {
            plain.push(c);
            before = c;
            rest = &rest[c.len_utf8()..];
            continue;
        };
        if let InlineSpan::Text(text) = span {
            plain.push_str(&text);
        } else {
            if !plain.is_empty() {
                spans.push(InlineSpan::Text(std::mem::take(&mut plain)));
            }
            spans.push(span);
        }
        before = rest[..length].chars().next_back().unwrap_or(' ');
        rest = &rest[length..];
    }
    if !plain.is_empty() {
        spans.push(InlineSpan::Text(plain));
    }
    spans
}

/// A parte que começa aqui e o tamanho dela, ou `None` para uma letra comum.
fn part(rest: &str, before: char, notes: &Notes, depth: u8) -> Option<(InlineSpan, usize)> {
    use InlineSpan::*;
    let c = rest.chars().next()?;
    let inner = |text: &str| match depth {
        0..12 => parts(text, notes, depth + 1),
        _ => vec![Text(text.to_owned())],
    };
    let styled = |name: &str, text: &str| Styled(name.into(), inner(text));
    let is_word = before.is_alphanumeric();
    match c {
        '\\' => {
            let next = rest[1..].chars().next()?;
            if next.is_ascii_punctuation() {
                return Some((Text(next.to_string()), 1 + next.len_utf8()));
            }
            // O Pandoc passa os comandos do LaTeX para o PDF.
            let end = regex!(r"^\\[A-Za-z]+\*?(?:\[[^\]]*\]|\{[^{}]*\})*")
                .find(rest)?
                .end();
            Some((Source(rest[..end].to_owned()), end))
        }
        '`' => {
            let size = rest.chars().take_while(|c| *c == '`').count();
            let marks = &rest[..size];
            let code = rest[size..].find(marks)?;
            let code = &rest[size..size + code];
            let mut end = 2 * size + code.len();
            // `x`{.python} tem atributos.
            if let Some(attributes) = regex!(r"^\{[^}]*\}").find(&rest[end..]) {
                end += attributes.end();
            }
            Some((
                Styled("texttt".into(), vec![Text(code.trim().to_owned())]),
                end,
            ))
        }
        '$' => {
            let mark = if rest.starts_with("$$") { "$$" } else { "$" };
            let body = &rest[mark.len()..];
            if body.starts_with(char::is_whitespace) && mark == "$" {
                return None;
            }
            let end = close(body, mark)?;
            let after = body[end + mark.len()..].chars().next();
            if mark == "$" && after.is_some_and(|c| c.is_ascii_digit()) {
                return None;
            }
            Some((Math(format!("${}$", &body[..end])), end + 2 * mark.len()))
        }
        '!' if rest.starts_with("![") => {
            let link = regex!(
                r"^!\[([^\]]*)\]\((?:<([^>]*)>|([^)\x22]*?))(?:\s+\x22[^\x22]*\x22)?\)(?:\{[^}]*\})?"
            );
            let found = link.captures(rest)?;
            let path = found.get(2).or(found.get(3))?.as_str();
            let name = if found[1].is_empty() { path } else { &found[1] };
            Some((Link(path.into(), format!("▣ {name}")), found[0].len()))
        }
        '^' if rest.starts_with("^[") => {
            let end = rest.find(']')?;
            let body = rest[2..end].to_owned();
            Some((
                Note {
                    footnote: true,
                    body,
                },
                end + 1,
            ))
        }
        '[' => bracket(rest, notes, &inner),
        '@' if !is_word => {
            let key = regex!(r"^@([\w][\w:.#$%&+?<>~/-]*\w|\w)").captures(rest)?;
            let command = "cite".to_owned();
            Some((
                Pill {
                    command,
                    key: key[1].to_owned(),
                },
                key[0].len(),
            ))
        }
        '<' => {
            if rest.starts_with("<!--") {
                let end = rest.find("-->")? + 3;
                return Some((Comment(rest[..end].to_owned()), end));
            }
            if let Some(url) = regex!(r"^<((?:https?://|mailto:)[^>\s]+)>").captures(rest) {
                return Some((Link(url[1].to_owned(), url[1].to_owned()), url[0].len()));
            }
            let tag = regex!(r"^</?([A-Za-z][A-Za-z0-9]*)[^<>]*>").captures(rest)?;
            let name = tag[1].to_lowercase();
            let tag = tag.get(0)?;
            let style = match name.as_str() {
                "b" | "strong" | "summary" => "textbf",
                "i" | "em" => "textit",
                "u" | "ins" => "underline",
                "s" | "del" => "sout",
                "sub" => "textsubscript",
                "sup" => "textsuperscript",
                "kbd" | "code" | "samp" | "mark" => "texttt",
                _ => "",
            };
            let body = &rest[tag.end()..];
            if !rest.starts_with("</")
                && (!style.is_empty() || name == "a")
                && let Some(end) = body.to_ascii_lowercase().find(&format!("</{name}>"))
            {
                let length = tag.end() + end + name.len() + 3;
                let span = match attribute(tag.as_str(), "href") {
                    Some(url) if name == "a" => Link(url.to_owned(), printed(&body[..end], notes)),
                    _ if name == "a" => Text(body[..end].to_owned()),
                    _ => styled(style, &body[..end]),
                };
                return Some((span, length));
            }
            if name == "img" {
                let path = attribute(tag.as_str(), "src")?;
                let text = attribute(tag.as_str(), "alt").filter(|alt| !alt.is_empty());
                let text = format!("▣ {}", text.unwrap_or(path));
                return Some((Link(path.to_owned(), text), tag.end()));
            }
            let is_break = tag.as_str().starts_with("<br");
            let text = if is_break { " " } else { "" };
            Some((Text(text.into()), tag.end()))
        }
        'h' if !is_word => {
            let url = regex!(r"^https?://[^\s<>|]*[^\s<>|.,;:!?)\]'\x22*_]").find(rest)?;
            Some((Link(url.as_str().into(), url.as_str().into()), url.end()))
        }
        '&' => {
            let (name, _) = rest[1..].split_once(';')?;
            let text = match name {
                "nbsp" => "\u{a0}",
                "amp" => "&",
                "lt" => "<",
                "gt" => ">",
                "quot" => "\"",
                "mdash" => "—",
                "ndash" => "–",
                "copy" => "©",
                _ => return None,
            };
            Some((Text(text.into()), name.len() + 2))
        }
        '*' | '_' | '~' | '^' => {
            let run = rest.chars().take_while(|next| *next == c).count();
            if c == '_' && is_word {
                return None;
            }
            let (mark, style) = match (c, run) {
                ('~', 2) => ("~~", "sout"),
                ('~', 1) => ("~", "textsubscript"),
                ('^', 1) => ("^", "textsuperscript"),
                ('*', 2 | 3) => ("**", "textbf"),
                ('_', 2 | 3) => ("__", "textbf"),
                ('*', 1) => ("*", "textit"),
                ('_', 1) => ("_", "textit"),
                _ => return None,
            };
            let body = &rest[mark.len()..];
            if body.starts_with(char::is_whitespace) {
                return None;
            }
            let end = close(body, mark)?;
            // `a^2 b^` e `~10 ~20` não são marcas de uma palavra.
            if end == 0 || "~^".contains(mark) && body[..end].contains(char::is_whitespace) {
                return None;
            }
            Some((styled(style, &body[..end]), end + 2 * mark.len()))
        }
        _ => None,
    }
}

/// `[texto](endereço)`, `[@chave; @outra]`, `[^nota]` e `[texto]{.underline}`.
fn bracket(
    rest: &str,
    notes: &Notes,
    inner: &dyn Fn(&str) -> Vec<InlineSpan>,
) -> Option<(InlineSpan, usize)> {
    let mut depth = 0;
    let end = rest.char_indices().find_map(|(i, c)| {
        depth += i32::from(c == '[') - i32::from(c == ']');
        (depth == 0).then_some(i)
    })?;
    let (inside, after) = (&rest[1..end], &rest[end + 1..]);
    if let Some(name) = inside.strip_prefix('^') {
        let body = notes.get(name).cloned().unwrap_or_default();
        // A própria definição: `[^nome]: texto`.
        if after.starts_with(':') {
            return None;
        }
        return Some((
            InlineSpan::Note {
                footnote: true,
                body,
            },
            end + 1,
        ));
    }
    if inside.contains('@') && !after.starts_with('(') {
        let keys = regex!(r"@([\w][\w:.#$%&+?<>~/-]*)").captures_iter(inside);
        let keys: Vec<_> = keys.map(|key| key[1].to_owned()).collect();
        let command = "cite".to_owned();
        let key = keys.join(",");
        return (!keys.is_empty()).then_some((InlineSpan::Pill { command, key }, end + 1));
    }
    if let Some(found) =
        regex!(r"^\((?:<([^>]*)>|([^)\x22]*?))(?:\s+\x22[^\x22]*\x22)?\)(?:\{[^}]*\})?")
            .captures(after)
    {
        let url = found.get(1).or(found.get(2))?.as_str().to_owned();
        let mut label = String::new();
        for span in inner(inside) {
            match span {
                InlineSpan::Text(text) => label += &text,
                InlineSpan::Styled(_, inside) => {
                    label.extend(inside.into_iter().filter_map(|span| match span {
                        InlineSpan::Text(text) => Some(text),
                        _ => None,
                    }));
                }
                _ => {}
            }
        }
        return Some((InlineSpan::Link(url, label), end + 1 + found[0].len()));
    }
    let attributes = regex!(r"^\{([^}]*)\}").captures(after)?;
    let style = match &attributes[1] {
        name if name.contains("underline") || name.contains(".ul") => "underline",
        name if name.contains("mark") => "hl",
        name if name.contains("smallcaps") => "textsc",
        _ => "text",
    };
    let span = InlineSpan::Styled(style.into(), inner(inside));
    Some((span, end + 1 + attributes[0].len()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Um nome curto para cada bloco, com as linhas dele.
    fn outline(text: &str) -> Vec<String> {
        let lines: Vec<&str> = text.lines().collect();
        let notes = notes(&lines);
        let name = |range: Range<usize>| {
            let kind = format!("{:?}", kind(&lines[range.clone()], range.start, &notes));
            let name = kind.split([' ', '(']).next().unwrap().to_owned();
            format!("{name} {}-{}", range.start, range.end - 1)
        };
        blocks(&lines).into_iter().map(name).collect()
    }

    #[test]
    fn every_block_is_told_apart() {
        let text = "---\ntitle: Olá\n---\n# Ação 🙂\ntexto\n\n- um\n  - dois\n\n- três\nfim\n\n```rust\nfn a() {}\n```\n$$\nx\n$$\n| a | b |\n|---|--:|\n| 1 | 2 |\n\n: Legenda\n> citação\n> segue\n>\n> outra\n***\nTítulo\n===\n![cap](a b.png)\n![cap](<a b.png>)\n<!-- nota\nfim -->\n\\begin{align}\na\n\\end{align}\n$$ y $$";
        assert_eq!(
            outline(text),
            [
                "TitleBlock 0-2",
                "Section 3-3",
                "TextParagraph 4-4",
                "ListBlock 6-10",
                "ListingBlock 12-14",
                "DisplayMath 15-17",
                "TableBlock 18-22",
                "Boxed 23-25",
                "Boxed 26-26",
                "Divider 27-27",
                "Section 28-29",
                "FigureBlock 30-30",
                "FigureBlock 31-31",
                "TextParagraph 32-33",
                "DisplayMath 34-36",
                "DisplayMath 37-37",
            ]
        );
        // O que ainda se está digitando ocupa só a própria linha.
        for open in [
            "```rust",
            "$$",
            "\\begin{align}",
            "<!-- a",
            "---",
            "|",
            "- ",
            ">",
            "#",
            "![",
        ] {
            let text = format!("{open}\n\nresto\n");
            assert_eq!(outline(&text).len(), 2, "{open}: {:?}", outline(&text));
        }
    }

    #[test]
    fn lists_know_their_depth_numbers_and_ends() {
        let lines = [
            "3. um",
            "   segue",
            "   - [x] feito",
            "   - [ ] por fazer",
            "",
            "9. dois 🙂",
            "10. três",
        ];
        let Kind::ListBlock { items, .. } = kind(&lines, 5, &Notes::new()) else {
            panic!();
        };
        let shown: Vec<_> = items
            .iter()
            .map(|item| {
                let Some([InlineSpan::Text(mark)]) = item.label.as_deref() else {
                    panic!()
                };
                (
                    mark.as_str(),
                    item.depth,
                    item.line,
                    item.last,
                    item.item_end.unwrap(),
                )
            })
            .collect();
        assert_eq!(
            shown,
            [
                ("3.", 0, 0, 1, 3),
                ("☑", 1, 2, 2, 2),
                ("☐", 1, 3, 3, 3),
                ("4.", 0, 5, 5, 5),
                ("5.", 0, 6, 6, 6)
            ]
        );
        assert_eq!(format!("{:?}", items[0].body), "[Text(\"um segue\")]");
    }

    #[test]
    fn marks_inside_a_line() {
        let notes = Notes::from([("1".to_owned(), "a nota".to_owned())]);
        let show = |text: &str| format!("{:?}", spans(text, &notes));
        for (text, expected) in [
            (
                "a **b** c",
                r#"[Text("a "), Styled("textbf", [Text("b")]), Text(" c")]"#,
            ),
            (
                "_é_ a_b_c",
                r#"[Styled("textit", [Text("é")]), Text(" a_b_c")]"#,
            ),
            (
                "***x***",
                r#"[Styled("textbf", [Styled("textit", [Text("x")])])]"#,
            ),
            (
                "**a *b* c**",
                r#"[Styled("textbf", [Text("a "), Styled("textit", [Text("b")]), Text(" c")])]"#,
            ),
            (
                "*a **b** c*",
                r#"[Styled("textit", [Text("a "), Styled("textbf", [Text("b")]), Text(" c")])]"#,
            ),
            ("2 * 3 * 4", r#"[Text("2 * 3 * 4")]"#),
            (
                "`a*b*` 100%",
                r#"[Styled("texttt", [Text("a*b*")]), Text(" 100%")]"#,
            ),
            ("custa $5 e $6", r#"[Text("custa $5 e $6")]"#),
            (r"$x_1$ \*não\*", r#"[Math("$x_1$"), Text(" *não*")]"#),
            ("[a **b**](c.md)", r#"[Link("c.md", "a b")]"#),
            (
                "veja [@um; @dois, p. 3].",
                r#"[Text("veja "), Pill { command: "cite", key: "um,dois" }, Text(".")]"#,
            ),
            (
                "a@b.com @silva.",
                r#"[Text("a@b.com "), Pill { command: "cite", key: "silva" }, Text(".")]"#,
            ),
            (
                "x[^1]",
                r#"[Text("x"), Note { footnote: true, body: "a nota" }]"#,
            ),
            (
                "https://a.br/x, ok",
                r#"[Link("https://a.br/x", "https://a.br/x"), Text(", ok")]"#,
            ),
            (
                "H~2~O ~~não~~",
                r#"[Text("H"), Styled("textsubscript", [Text("2")]), Text("O "), Styled("sout", [Text("não")])]"#,
            ),
            (
                "[a]{.underline} [x] <b>c</b>",
                r#"[Styled("underline", [Text("a")]), Text(" [x] "), Styled("textbf", [Text("c")])]"#,
            ),
            (r"\textbf{a} b", r#"[Source("\\textbf{a}"), Text(" b")]"#),
        ] {
            assert_eq!(show(text), expected, "{text}");
        }
        for open in [
            "**a", "`", "$", "[", "[a](", "<", "\\", "@", "^", "~", "![", "&", "***", "_ç",
        ] {
            assert!(!show(open).is_empty());
        }
    }

    #[test]
    fn html_of_a_readme_is_drawn() {
        let notes = Notes::default();
        let shown = |text: &str| format!("{:?}", spans(text, &notes));
        assert_eq!(
            shown("a <b>ção <i>é</i></b><br>🙂 <kbd>Ctrl</kbd> H<sub>2</sub>O"),
            shown("a **ção _é_** 🙂 `Ctrl` H~2~O"),
        );
        assert_eq!(
            shown("<A href='https://x.org'>aqui</A> <span style='x'>é</span>"),
            shown("[aqui](https://x.org) é")
        );
        assert_eq!(shown("a < b e <b>aberto"), "[Text(\"a < b e aberto\")]");
        let figure = kind(
            &["<p align=\"center\"><img src=\"ação 🙂.png\" width=60></p>"],
            1,
            &notes,
        );
        assert!(
            matches!(figure, Kind::FigureBlock { images, .. } if images[0].path == "ação 🙂.png")
        );
    }

    #[test]
    fn tables_and_alerts() {
        let lines = [
            "| A | B |",
            "|:-:|---|",
            "| 1 \\| 2 | `c` |",
            "",
            ": 100% de $x$",
        ];
        let Kind::TableBlock { grid, caption } = kind(&lines, 0, &Notes::new()) else {
            panic!();
        };
        assert_eq!(caption.as_deref(), Some("100\\% de $x$"));
        let Kind::TabularBlock { alignments, rows } = *grid else {
            panic!();
        };
        assert_eq!(alignments, [ColAlign::Center, ColAlign::Left]);
        assert_eq!(rows.len(), 5);
        let lines = ["> [!WARNING]", "> Cuidado", ">", "> com isto"];
        assert_eq!(blocks(&lines), vec![0..4; 1]);
        let Kind::Boxed { quote, title, body } = kind(&lines, 0, &Notes::new()) else {
            panic!();
        };
        assert_eq!((quote, title.as_deref()), (false, Some("Warning")));
        assert_eq!(format!("{body:?}"), "[Text(\"Cuidado  com isto\")]");
    }
}
