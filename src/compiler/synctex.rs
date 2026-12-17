use crate::editor::buffer::DocumentBuffer;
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
    pub fn load(
        main: &Path,
        cache: Option<&super::runner::Cache>,
        root: Option<&Path>,
    ) -> io::Result<Self> {
        let file = cache
            .and_then(|c| c.synctex(main))
            .filter(|p| p.is_file())
            .unwrap_or_else(|| main.with_extension("synctex.gz"));
        if !file.is_file() {
            return Err(io::ErrorKind::NotFound.into());
        }
        let stream = BufReader::new(GzDecoder::new(std::fs::File::open(&file)?));
        Self::parse(stream, main, &file, root)
    }
    fn parse(
        reader: impl BufRead,
        main: &Path,
        file: &Path,
        root: Option<&Path>,
    ) -> io::Result<Self> {
        let mut index = Self::default();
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
                    let input = crate::project::normalize(Path::new(&input));
                    for base in std::iter::once(parent).chain(root) {
                        let candidate = crate::project::normalize(&base.join(&input));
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
    let line = buffer.rope.char_to_line(position.min(buffer.len()));
    let start = buffer.rope.line_to_char(line);
    let text = buffer.rope.slice(start..buffer.line_end(line));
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
pub fn refine(
    buffer: &DocumentBuffer,
    line: usize,
    col: Option<usize>,
    word: &str,
    neighbors: &[String; 2],
) -> std::ops::Range<usize> {
    let line = line.min(buffer.rope.len_lines() - 1);
    let mut choices = vec![];
    for i in line.saturating_sub(2)..=(line + 2).min(buffer.rope.len_lines() - 1) {
        let start = buffer.rope.line_to_char(i);
        let text = buffer.rope.slice(start..buffer.line_end(i)).to_string();
        if word.is_empty() {
            break;
        }
        for (offset, _) in text.match_indices(word) {
            if text[..offset].chars().next_back().is_some_and(word_char)
                || text[offset + word.len()..]
                    .chars()
                    .next()
                    .is_some_and(word_char)
            {
                continue;
            }
            let x = text[..offset].chars().count();
            let left = text[..offset]
                .rsplit(|c| !word_char(c))
                .find(|s| !s.is_empty());
            let right = text[offset + word.len()..]
                .split(|c| !word_char(c))
                .find(|s| !s.is_empty());
            let misses = [left, right]
                .into_iter()
                .zip(neighbors)
                .filter(|(a, b)| !b.is_empty() && *a != Some(b.as_str()))
                .count();
            choices.push((
                line.abs_diff(i) + misses * 3,
                x.abs_diff(col.unwrap_or(0)),
                start + x,
            ));
        }
    }
    if let Some((_, _, pos)) = choices.into_iter().min() {
        return pos..pos + word.chars().count();
    }
    let pos = buffer
        .rope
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
    let target = index.forward(&path, 2, 4, 20, "alpha".into()).unwrap();
    assert_eq!(target.page, 1);
    assert!((target.point - egui::pos2(169.69, 134.76)).length() < 0.1);
    assert_eq!(index.inverse(&target), Some((path, 2, Some(4))));
    let b = DocumentBuffer::new(
        None,
        crate::editor::buffer::BufferKind::Tex,
        "α beta\nalpha alphabet\n\n",
    );
    let range = refine(&b, 2, None, "alpha", &Default::default());
    assert_eq!(range, 7..12);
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
