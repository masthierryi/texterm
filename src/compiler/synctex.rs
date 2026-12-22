use crate::editor::buffer::DocumentBuffer;
use crate::sync::build_state;
use egui::Pos2;
use flate2::read::GzDecoder;
use std::{
    collections::HashMap,
    io::{self, BufRead, BufReader},
    path::{Path, PathBuf},
};

#[derive(Clone, Debug)]
pub struct Destination {
    pub page: usize,
    pub point: Pos2,
    pub word: String,
    pub neighbors: [String; 2],
}

#[derive(Debug)]
struct Node {
    tag: usize,
    line: usize,
    column: Option<usize>,
    page: usize,
    point: Pos2,
    container: bool,
}
#[derive(Default)]
pub struct Index {
    pub(crate) sources: build_state::Sources,
    pub(crate) has_errors: bool,
    map: PathBuf,
    modified: Option<std::time::SystemTime>,
    files: HashMap<usize, PathBuf>,
    nodes: Vec<Node>,
}
fn same(a: &Path, b: &Path) -> bool {
    a == b
        || cfg!(windows)
            && a.to_string_lossy()
                .eq_ignore_ascii_case(&b.to_string_lossy())
}

// Build a fallback list only once, and only for stale or relocated input paths.
pub(super) fn tex_files(parent: &Path, root: Option<&Path>) -> Vec<PathBuf> {
    let mut dirs = vec![parent.to_owned()];
    if let Some(root) = root {
        if parent.starts_with(root) {
            dirs.clear();
        }
        if !root.starts_with(parent) || dirs.is_empty() {
            dirs.push(root.to_owned());
        }
    }
    let mut files = Vec::new();
    while let Some(dir) = dirs.pop() {
        let Ok(entries) = std::fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir()
                && entry.file_name() != ".git"
                && entry.file_name() != ".texterm-trash"
                && entry.file_name() != ".texterm-trash"
            {
                dirs.push(entry.path());
            } else if kind.is_file() && crate::project::tex(&entry.path()) {
                files.push(entry.path());
            }
        }
    }
    files
}

fn suffix_match(input: &Path, parent: &Path, files: &[PathBuf]) -> Option<PathBuf> {
    let mut best = None;
    let mut score = (0, false);
    for file in files {
        let count = file
            .iter()
            .rev()
            .zip(input.iter().rev())
            .take_while(|(a, b)| same(Path::new(a), Path::new(b)))
            .count();
        if count == 0 {
            continue;
        }
        let rank = (count, file.starts_with(parent));
        if rank > score {
            score = rank;
            best = Some(file.clone());
        } else if rank == score {
            // An ambiguous basename alone cannot identify a source buffer.
            best = None;
        }
    }
    best
}

impl Index {
    pub fn stale_for(&self, path: &Path) -> bool {
        let modified = |p: &Path| p.metadata().and_then(|m| m.modified()).ok();
        modified(&self.map) != self.modified || modified(path) > self.modified
    }

    pub(crate) fn load_revision(
        revision: &build_state::Revision,
        root: Option<&Path>,
    ) -> io::Result<Self> {
        let file = revision.dir.join("synctex.gz");
        let stream = BufReader::new(GzDecoder::new(std::fs::File::open(&file)?));
        // Inputs name the compiler's working directory, not the immutable pair.
        let alias = revision
            .root()
            .join(revision.main.file_name().unwrap())
            .with_extension("viewer.synctex.gz");
        let mut index = Self::parse(stream, &revision.main, &alias, root)?;
        index.modified = file.metadata()?.modified().ok();
        index.map = file;
        index.sources = revision.sources()?;
        Ok(index)
    }

    pub fn load(
        main: &Path,
        cache: Option<&super::runner::Cache>,
        root: Option<&Path>,
    ) -> io::Result<Self> {
        let cached = cache
            .and_then(|c| c.synctex(main))
            .or_else(|| build_state::viewer(main));
        let file = cached
            .clone()
            .unwrap_or_else(|| main.with_extension("synctex.gz"));
        if !file.is_file() {
            return Err(io::ErrorKind::NotFound.into());
        }
        let stream = BufReader::new(GzDecoder::new(std::fs::File::open(&file)?));
        let mut index = Self::parse(stream, main, &file, root)?;
        if let Some(file) = cached {
            if let Some(pair) = file.parent().and_then(build_state::active) {
                (index.sources, index.has_errors) = pair;
            }
        } else {
            // Standalone SyncTeX has no managed snapshot. Pin only inputs
            // which still match the map when the index is opened.
            for path in index.files.values() {
                if !index.stale_for(path)
                    && let Ok(text) = std::fs::read_to_string(path)
                {
                    index.sources.capture(path, &text);
                }
            }
        }
        Ok(index)
    }
    fn parse(
        reader: impl BufRead,
        main: &Path,
        file: &Path,
        root: Option<&Path>,
    ) -> io::Result<Self> {
        let mut index = Self {
            map: file.to_owned(),
            modified: file.metadata().and_then(|m| m.modified()).ok(),
            ..Default::default()
        };
        let mut page = None;
        let mut last_y = None;
        let mut unit = 1f32;
        let mut mag = 1000f32;
        let mut offset = egui::Vec2::ZERO;
        let parent = main
            .parent()
            .filter(|dir| !dir.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let draft = file.with_extension("").with_extension("tex");
        let body = file.with_file_name("texterm-body.tex");
        let mut fallback = None;
        for line in reader.lines() {
            let line = line?;
            if let Some(input) = line.strip_prefix("Input:") {
                if let Some((tag, path)) = input.split_once(':')
                    && let Ok(tag) = tag.parse::<usize>()
                {
                    let input = path.trim().trim_matches('"').replace('\\', "/");
                    if !crate::project::tex(Path::new(&input)) {
                        continue;
                    }
                    let input = crate::files::paths::normalize(Path::new(&input));
                    for base in std::iter::once(parent).chain(root) {
                        let candidate = crate::files::paths::normalize(&base.join(&input));
                        let path = if same(&candidate, &draft)
                            || same(&candidate, main)
                            || (file.parent() != main.parent() && same(&candidate, &body))
                        {
                            main.to_owned()
                        } else {
                            candidate
                        };
                        if path.is_file() {
                            index.files.insert(tag, path);
                            break;
                        }
                    }
                    if let std::collections::hash_map::Entry::Vacant(slot) = index.files.entry(tag)
                    {
                        let files = fallback.get_or_insert_with(|| tex_files(parent, root));
                        if let Some(path) = suffix_match(&input, parent, files) {
                            slot.insert(path);
                        }
                    }
                }
                continue;
            }
            if let Some(n) = line.strip_prefix('{') {
                page = n
                    .trim()
                    .parse::<usize>()
                    .ok()
                    .and_then(|n| n.checked_sub(1));
                last_y = None;
                continue;
            }
            if line.starts_with('}') {
                page = None;
                continue;
            }
            let Some(page) = page else {
                if let Some((name, value)) = line.split_once(':')
                    && let Ok(v) = value.trim().parse::<f32>()
                    && v.is_finite()
                {
                    match name {
                        "Unit" if v > 0. => unit = v,
                        "Magnification" if v > 0. => mag = v,
                        "X Offset" => offset.x = v,
                        "Y Offset" => offset.y = v,
                        _ => {}
                    }
                }
                continue;
            };
            let Some(kind) = line.chars().next() else {
                continue;
            };
            if !"xgkhvr$([:".contains(kind) {
                continue;
            }
            let mut fields = line[1..].split(':');
            let Some(link) = fields.next() else { continue };
            let mut link = link.split(',');
            let (Some(tag), Some(number)) = (
                link.next().and_then(|s| s.parse::<usize>().ok()),
                link.next().and_then(|s| s.parse::<usize>().ok()),
            ) else {
                continue;
            };
            let column = link
                .next()
                .and_then(|s| s.parse::<usize>().ok())
                .and_then(|c| c.checked_sub(1));
            let Some((x, y)) = fields.next().and_then(|f| f.split_once(',')) else {
                continue;
            };
            let (Ok(x), Some(y)) = (
                x.parse::<f32>(),
                if y == "=" {
                    last_y
                } else {
                    y.parse::<f32>().ok()
                },
            ) else {
                continue;
            };
            last_y = Some(y);
            // SyncTeX coordinates are TeX scaled points from the top left.
            let point = ((egui::vec2(x, y) * unit + offset) * (mag / 1000. * 72. / 72.27 / 65536.))
                .to_pos2();
            if number > 0 && point.is_finite() {
                index.nodes.push(Node {
                    tag,
                    line: number - 1,
                    column,
                    page,
                    point,
                    container: matches!(kind, '(' | '[' | 'v' | 'h'),
                });
            }
        }
        index.nodes.retain(|n| index.files.contains_key(&n.tag));
        Ok(index)
    }

    pub fn inverse(&self, target: &Destination) -> Option<(PathBuf, usize, Option<usize>)> {
        let distance = |n: &Node| {
            let delta = n.point - target.point;
            delta.x.abs() + 4. * delta.y.abs() + if n.container { 24. } else { 0. }
        };
        let n = self
            .nodes
            .iter()
            .filter(|n| n.page == target.page && self.files.contains_key(&n.tag))
            .min_by(|a, b| distance(a).total_cmp(&distance(b)))?;
        Some((self.files.get(&n.tag)?.clone(), n.line, n.column))
    }
    // SyncTeX often omits columns. Use the nearest node's position in
    // source order to disambiguate repeated words on a long source line.
    pub fn estimated_column(
        &self,
        target: &Destination,
        path: &Path,
        line: usize,
        len: usize,
    ) -> Option<usize> {
        let mut count = 0usize;
        let mut closest = None;
        let mut distance = f32::INFINITY;
        for node in self.nodes.iter().filter(|n| {
            n.line == line
                && !n.container
                && self.files.get(&n.tag).is_some_and(|file| same(file, path))
        }) {
            let delta = node.point - target.point;
            let score = delta.x.abs() + 4. * delta.y.abs();
            if node.page == target.page && score < distance {
                distance = score;
                closest = Some(count);
            }
            count += 1;
        }
        if count < 2 {
            return None;
        }
        Some(closest?.saturating_mul(len) / (count - 1))
    }
    pub fn forward(
        &self,
        path: &Path,
        line: usize,
        column: usize,
        len: usize,
        word: String,
    ) -> Option<Destination> {
        let tags: Vec<_> = self
            .files
            .iter()
            .filter_map(|(tag, p)| same(p, path).then_some(*tag))
            .collect();
        let candidates = || self.nodes.iter().filter(|n| tags.contains(&n.tag));
        let best = candidates().min_by_key(|n| {
            (
                n.line.abs_diff(line),
                n.container,
                n.column.map_or(usize::MAX, |c| c.abs_diff(column)),
            )
        })?;
        let mut node = best;
        if best.column.is_none() {
            let rows: Vec<_> = candidates()
                .filter(|n| n.line == best.line && n.container == best.container)
                .collect();
            let i = column.saturating_mul(rows.len()) / len.max(1);
            node = rows[i.min(rows.len() - 1)];
        }
        Some(Destination {
            page: node.page,
            point: node.point,
            word,
            neighbors: Default::default(),
        })
    }
}
pub fn word_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '\'' | '’' | '-')
}
pub fn word_at(buffer: &DocumentBuffer, position: usize) -> Option<(usize, usize, usize, String)> {
    let line = buffer.rope().char_to_line(position.min(buffer.len()));
    let start = buffer.rope().line_to_char(line);
    let text = buffer.rope().slice(start..buffer.line_end(line));
    let n = text.len_chars();
    let mut i = position.saturating_sub(start).min(n);
    if !text.get_char(i).is_some_and(word_char) {
        i = i.checked_sub(1)?;
    }
    if !text.get_char(i).is_some_and(word_char) {
        return None;
    }
    let mut end = i + 1;
    while i > 0 && word_char(text.char(i - 1)) {
        i -= 1;
    }
    while end < n && word_char(text.char(end)) {
        end += 1;
    }
    Some((line, i, n, text.slice(i..end).to_string()))
}
pub fn apply_jump(buffer: &mut DocumentBuffer, span: std::ops::Range<usize>, select: bool) {
    buffer.reveal_position(span.start);
    if select && !span.is_empty() {
        buffer.move_to(span.end, true);
    }
}
#[test]
fn focus_selects_unicode_word() {
    let mut b = DocumentBuffer::new(None, crate::editor::buffer::BufferKind::Tex, "🙂\r\nçãé");
    let span = refine(&b, 1, None, "çãé", &Default::default());
    apply_jump(&mut b, span.clone(), false);
    assert!(b.selected().is_empty());
    apply_jump(&mut b, span, true);
    assert_eq!(b.rope().slice(b.selected()).to_string(), "çãé");
}
// Decode one TeX accent, retaining the number of source characters it occupied.
pub(crate) fn accent(mut chars: impl Iterator<Item = char>) -> Option<(char, usize)> {
    if chars.next()? != '\\' {
        return None;
    }
    let command = chars.next()?;
    let (letters, accented) = match command {
        '\'' => ("aeiouyAEIOUY", "áéíóúýÁÉÍÓÚÝ"),
        '\x60' => ("aeiouAEIOU", "àèìòùÀÈÌÒÙ"),
        '^' => ("aeiouAEIOU", "âêîôûÂÊÎÔÛ"),
        '~' => ("anoANO", "ãñõÃÑÕ"),
        '"' => ("aeiouyAEIOUY", "äëïöüÿÄËÏÖÜŸ"),
        'c' => ("csCS", "çşÇŞ"),
        'r' => ("aA", "åÅ"),
        'v' => ("cszCSZ", "čšžČŠŽ"),
        _ => return None,
    };
    let mut i = 2;
    let mut base = chars.next()?;
    if command.is_ascii_alphabetic() && base.is_ascii_alphabetic() {
        return None; // e.g. \chapter
    }
    while matches!(base, ' ' | '\t') {
        i += 1;
        base = chars.next()?;
    }
    if base == '{' {
        base = chars.next()?;
        if chars.next()? != '}' {
            return None;
        }
        i += 2;
    }
    let value = letters
        .chars()
        .zip(accented.chars())
        .find(|&(c, _)| c == base)?
        .1;
    Some((value, i + 1))
}

// Both sides use the same tokenizer. Ranges always refer to the original Rope.
fn tokens(chars: &[char], origin: usize) -> Vec<(std::ops::Range<usize>, String)> {
    let mut result = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let start = i;
        let mut text = String::new();
        while let Some(&c) = chars.get(i) {
            if word_char(c) {
                text.push(c);
                i += 1;
            } else if c == '\\'
                && let Some((letter, count)) = accent(chars[i..].iter().copied())
            {
                text.push(letter);
                i += count;
            } else {
                break;
            }
        }
        if i != start {
            result.push((origin + start..origin + i, text.to_lowercase()));
            continue;
        }
        match chars[i] {
            '%' => {
                while i < chars.len() && !matches!(chars[i], '\r' | '\n') {
                    i += 1;
                }
            }
            '\\' => {
                i += 1;
                if chars.get(i).is_some_and(char::is_ascii_alphabetic) {
                    while chars.get(i).is_some_and(char::is_ascii_alphabetic) {
                        i += 1;
                    }
                } else {
                    i += 1;
                }
            }
            _ => i += 1,
        }
    }
    result
}

fn normalized(word: &str) -> String {
    tokens(&word.chars().collect::<Vec<_>>(), 0)
        .into_iter()
        .map(|(_, text)| text)
        .collect()
}

// The PDF's next token may be a generated number or body text, while the
// source has a label. Relax that neighbor only at the end of a heading.
fn heading_end(chars: &[char], span: std::ops::Range<usize>, single_word: bool) -> bool {
    let start = chars[..span.start]
        .iter()
        .rposition(|c| matches!(c, '\n' | '\r'))
        .map_or(0, |i| i + 1);
    let prefix: String = chars[start..span.start].iter().collect();
    let Some(tail) = [
        "\\section",
        "\\subsection",
        "\\subsubsection",
        "\\chapter",
        "\\paragraph",
    ]
    .iter()
    .find_map(|cmd| prefix.trim_start().strip_prefix(cmd)) else {
        return false;
    };
    let tail = tail.trim_start_matches('*').trim_start();
    let tail = if tail.starts_with('[') {
        tail.split_once(']')
            .map_or(tail, |(_, rest)| rest.trim_start())
    } else {
        tail
    };
    if !tail.starts_with('{') || single_word && tail.trim_end() != "{" {
        return false;
    }
    let mut depth = 0;
    for c in tail.chars() {
        if c == '{' {
            depth += 1;
        }
        if c == '}' {
            depth -= 1;
            if depth == 0 {
                return false;
            }
        }
    }
    for &c in &chars[span.end..] {
        if c == '}' {
            depth -= 1;
            if depth == 0 {
                return true;
            }
        } else if !c.is_whitespace()
            && !matches!(c, '.' | ',' | '!' | '?' | ':' | ';' | '…' | ')' | '”')
        {
            break;
        }
    }
    false
}

pub fn context_span(
    buffer: &DocumentBuffer,
    line: Option<usize>,
    word: &str,
    neighbors: &[String; 2],
) -> Option<std::ops::Range<usize>> {
    if word.is_empty() || neighbors.iter().all(String::is_empty) {
        return None;
    }
    let n = buffer.rope().len_lines();
    let (first, end) = match line.filter(|&l| l < n) {
        Some(l) => (l.saturating_sub(4), (l + 5).min(n)),
        None => (0, n),
    };
    let start = buffer.rope().line_to_char(first);
    let chars: Vec<_> = buffer
        .rope()
        .slice(start..buffer.rope().line_to_char(end))
        .chars()
        .collect();
    let tokens = tokens(&chars, start);
    let word = normalized(word);
    let [before, after] = neighbors.each_ref().map(|s| normalized(s));
    if before.is_empty() && after.is_empty() {
        return None;
    }
    let mut hits = tokens
        .iter()
        .enumerate()
        .filter(|(i, (range, text))| {
            if *text != word {
                return false;
            }
            let left = *i > 0 && tokens[i - 1].1 == before;
            let right = tokens.get(i + 1).is_some_and(|t| t.1 == after);
            if (left || before.is_empty()) && (right || after.is_empty()) {
                return true;
            }
            // A one-word title may only have a generated section number
            // before it. Never use this weaker match outside a local index.
            let numbered =
                line.is_some_and(|l| l < n) && before.chars().all(|c| c.is_ascii_digit());
            (left || numbered) && heading_end(&chars, range.start - start..range.end - start, !left)
        })
        .map(|(_, (range, _))| range.clone());
    let hit = hits.next()?;
    hits.next().is_none().then_some(hit)
}

#[test]
fn context_is_unique_local_macro_and_unicode_safe() {
    let paragraph = "🙂 ç~\\textbf{ãé}\r\n\\emph{depois} % ç ãé depois\r\n";
    let text = format!("{paragraph}{}{paragraph}", "\r\n".repeat(50));
    let b = DocumentBuffer::new(None, crate::editor::buffer::BufferKind::Tex, &text);
    let around = ["ç".into(), "depois".into()];
    assert!(context_span(&b, None, "ãé", &around).is_none());
    assert!(context_span(&b, Some(6), "ãé", &around).is_none());
    let hit = context_span(&b, Some(4), "ãé", &around).unwrap();
    assert_eq!(b.rope().slice(hit.clone()), "ãé");
    assert_eq!(b.rope().char_to_line(hit.start), 0);
    let near = DocumentBuffer::new(
        None,
        crate::editor::buffer::BufferKind::Tex,
        &paragraph.repeat(2),
    );
    assert!(context_span(&near, Some(0), "ãé", &around).is_none());
}

#[test]
fn final_heading_word_ignores_label_but_stays_local() {
    for (command, source, clicked) in [
        ("section", "Estudo", "Estudo}"),
        ("subsection", r"Compila\c{c}\~ao", "Compilação."),
        ("subsubsection", r"Refer\^encia", "Referência"),
    ] {
        let text = format!(
            "🙂 ç ã é\r\n\\{command}*{{Sobre {source}!}}\\label{{sec:key}}\r\nTexto{}",
            "\r\n".repeat(6)
        );
        let b = DocumentBuffer::new(None, crate::editor::buffer::BufferKind::Tex, &text);
        let nearby = ["Sobre".into(), "Texto".into()];
        let span = refine(&b, 5, None, clicked, &nearby);
        assert_eq!(b.rope().slice(span), source);
        assert!(context_span(&b, Some(6), clicked, &nearby).is_none());
        let text = format!("🙂\r\n\\{command}{{{source}}}\\label{{sec:key}}\r\nTexto");
        let b = DocumentBuffer::new(None, crate::editor::buffer::BufferKind::Tex, &text);
        let span = refine(&b, 1, None, clicked, &["2".into(), "Texto".into()]);
        assert_eq!(b.rope().slice(span), source);
    }
}

#[test]
fn accents_preserve_original_spans_and_local_context() {
    let tex = r"a\c{c}\~ao";
    for (source, target) in [
        (tex, "ação"),
        ("ação", tex),
        (r"\c c", "ç"),
        (r"\'a", "á"),
        ("á", r"\'{a}"),
    ] {
        let text = format!("🙂 ç ã é\r\nantes {source} depois\r\n");
        let b = DocumentBuffer::new(None, crate::editor::buffer::BufferKind::Tex, &text);
        let hit = context_span(&b, Some(0), target, &["antes".into(), "depois".into()]).unwrap();
        assert_eq!(b.rope().slice(hit), source);
    }
    assert_eq!(normalized(r#"\^e\`a\"u"#), "êàü");
    let text = format!(
        "aqui\r\nantes ação errado{}antes ação depois",
        "\r\n".repeat(40)
    );
    let b = DocumentBuffer::new(None, crate::editor::buffer::BufferKind::Tex, &text);
    assert_eq!(
        refine(&b, 0, Some(2), "ação", &["antes".into(), "depois".into()]),
        2..2
    );
}

pub fn refine(
    buffer: &DocumentBuffer,
    line: usize,
    col: Option<usize>,
    word: &str,
    neighbors: &[String; 2],
) -> std::ops::Range<usize> {
    let valid = line < buffer.rope().len_lines();
    if neighbors.iter().any(|s| !s.is_empty()) {
        if let Some(hit) = context_span(buffer, valid.then_some(line), word, neighbors) {
            return hit;
        }
    } else if valid && !word.is_empty() {
        // With no PDF context only refine an exact, unique word on the indexed line.
        let start = buffer.rope().line_to_char(line);
        let chars: Vec<_> = buffer
            .rope()
            .slice(start..buffer.line_end(line))
            .chars()
            .collect();
        let word = normalized(word);
        let mut hits = tokens(&chars, start)
            .into_iter()
            .filter(|(_, s)| *s == word);
        if let Some((range, _)) = hits.next()
            && hits.next().is_none()
        {
            return range;
        }
    }
    approximate(buffer, line, col)
}

pub fn approximate(
    buffer: &DocumentBuffer,
    line: usize,
    col: Option<usize>,
) -> std::ops::Range<usize> {
    let line = line.min(buffer.rope().len_lines() - 1);
    let pos = buffer
        .rope()
        .line_to_char(line)
        .saturating_add(col.unwrap_or(0))
        .min(buffer.line_end(line));
    pos..pos
}

#[test]
fn repeated_words_use_pdf_neighbors() {
    let buffer = DocumentBuffer::new(
        None,
        crate::editor::buffer::BufferKind::Tex,
        "first target here and other target there",
    );
    let span = refine(
        &buffer,
        0,
        Some(0),
        "target",
        &["other".into(), "there".into()],
    );
    assert_eq!(span, 28..34);
}
#[test]
fn compressed_records_and_unicode_refinement() {
    use std::io::Write;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("main.tex");
    std::fs::write(&path, "alpha").unwrap();
    let gzip = std::fs::File::create(path.with_extension("synctex.gz")).unwrap();
    let mut writer = flate2::write::GzEncoder::new(gzip, flate2::Compression::fast());
    writeln!(writer,"Input:1:./main.tex\nUnit:1\nMagnification:1000\n{{2\nx1,3,5:11162458,8865054\ng1,4:21582701,=\n}}2").unwrap();
    writer.finish().unwrap();
    let index = Index::load(&path, None, None).unwrap();
    assert!(!index.stale_for(&path));
    std::fs::remove_file(path.with_extension("synctex.gz")).unwrap();
    assert!(index.stale_for(&path));
    let target = index.forward(&path, 2, 4, 20, "alpha".into()).unwrap();
    assert_eq!(target.page, 1);
    assert!((target.point - egui::pos2(169.69, 134.76)).length() < 0.1);
    assert_eq!(index.inverse(&target), Some((path, 2, Some(4))));
    let b = DocumentBuffer::new(
        None,
        crate::editor::buffer::BufferKind::Tex,
        "α beta\nalpha alphabet\n\n",
    );
    let range = refine(&b, 1, None, "alpha", &Default::default());
    assert_eq!(range, 7..12);
    assert_eq!(
        refine(&b, 2, None, "alpha", &Default::default()),
        approximate(&b, 2, None)
    );
    assert_eq!(word_at(&b, 9).unwrap().3, "alpha");
}

#[test]
fn inputs_prefer_main_directory_then_project_root_and_skip_missing_files() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let sub = root.join("book");
    std::fs::create_dir(&sub).unwrap();
    let main = sub.join("main.tex");
    for path in [
        &main,
        &sub.join("local.tex"),
        &root.join("local.tex"),
        &root.join("other.tex"),
    ] {
        std::fs::write(path, "text").unwrap();
    }
    let records = b"Input:1:.\\local.tex\nInput:2:./other.tex\nInput:3:missing/sub.tex\n";
    let index = Index::parse(
        &records[..],
        &main,
        &main.with_extension("synctex.gz"),
        Some(root),
    )
    .unwrap();
    assert_eq!(index.files[&1], sub.join("local.tex"));
    assert_eq!(index.files[&2], root.join("other.tex"));
    assert!(!index.files.contains_key(&3));
}

#[test]
fn relocated_inputs_use_the_longest_unambiguous_suffix() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let main = root.join("book/main.tex");
    let intro = root.join("book/sections/intro.tex");
    let other = root.join("book/appendix/intro.tex");
    let chapter = root.join("extras/cap2.tex");
    for path in [&main, &intro, &other, &chapter] {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "text").unwrap();
    }
    let records = b"Input:1:old\\book\\sections\\intro.tex\nInput:2:./missing/../cap2.tex\nInput:3:intro.tex\nInput:4:../extras/cap2.tex\n{1\nx1,2:0,0\nx2,3:0,5000000\n}1\n";
    let index = Index::parse(
        &records[..],
        &main,
        &main.with_extension("synctex.gz"),
        Some(root),
    )
    .unwrap();
    assert!(!index.files.contains_key(&3));
    assert_eq!(index.files[&4], chapter);
    for (path, line) in [(intro, 1), (chapter, 2)] {
        let target = index.forward(&path, line, 0, 4, "text".into()).unwrap();
        assert_eq!(index.inverse(&target), Some((path, line, None)));
    }
}
