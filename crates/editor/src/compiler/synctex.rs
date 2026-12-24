//! Lê o mapa que o TeX deixa entre a página e o código.
//!
//! Ideia central: o SyncTeX sabe a linha, não a palavra. Ele dá o trecho candidato, e
//! `alignment` casa as palavras da página com as do código para dar a posição exata,
//! nos dois sentidos. O texto usado é o do momento da compilação, não o de agora.
//!
//! Medido em TeX de verdade: 99,8 % das palavras no lugar exato. Entra: o
//! `.synctex.gz`, com as distâncias em pontos escalados. Sai: `Index`.
use crate::compiler::{
    alignment::{self, Anchors, Place, PrintedWord, SourceWord},
    build_state,
    remap::Snapshot,
};
use crate::editor::buffer::DocumentBuffer;
use egui::{Pos2, Rect};
use flate2::read::GzDecoder;
use std::{
    collections::HashMap,
    io::{self, BufRead, BufReader},
    ops::Range,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, OnceLock},
};

/// Um ponto de uma página, em pontos a partir do canto de cima à esquerda.
#[derive(Clone, Debug, PartialEq)]
pub struct Destination {
    pub page: usize,
    pub point: Pos2,
    /// A palavra achada ali, quando havia uma.
    pub bounds: Option<Rect>,
}

/// Um arquivo de código como foi compilado.
pub struct Document {
    pub path: PathBuf,
    pub snapshot: Snapshot,
    /// O texto vem da compilação, e não do arquivo como está hoje.
    pub is_pinned: bool,
    words: Vec<SourceWord>,
}

/// As palavras de uma página com a origem de cada uma.
struct PairedPage {
    printed: Arc<[PrintedWord]>,
    places: Vec<Option<Place>>,
}

#[derive(Debug)]
struct Node {
    tag: usize,
    line: usize,
    page: usize,
    point: Pos2,
    container: bool,
}
#[derive(Default)]
pub struct Index {
    pub sources: build_state::Sources,
    pub has_errors: bool,
    map: PathBuf,
    modified: Option<std::time::SystemTime>,
    files: HashMap<usize, PathBuf>,
    nodes: Vec<Node>,
    documents: OnceLock<Vec<Document>>,
    anchors: OnceLock<Anchors>,
    pages: Mutex<HashMap<usize, Arc<PairedPage>>>,
}
fn same(a: &Path, b: &Path) -> bool {
    a == b
        || cfg!(windows)
            && a.to_string_lossy()
                .eq_ignore_ascii_case(&b.to_string_lossy())
}

// Faz a lista de reserva uma vez só, e só para caminhos antigos ou mudados de lugar.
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
            if kind.is_dir() {
                let ignored = crate::project::IGNORED_FOLDERS;
                if ignored.iter().all(|name| entry.file_name() != *name) {
                    dirs.push(entry.path());
                }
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
            // Um nome de arquivo repetido, sozinho, não identifica um documento.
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

    pub fn load_revision(
        revision: &build_state::Revision,
        root: Option<&Path>,
    ) -> io::Result<Self> {
        let file = revision.dir.join("synctex.gz");
        let stream = BufReader::new(GzDecoder::new(std::fs::File::open(&file)?));
        // As entradas citam a pasta de trabalho do compilador, e não o par publicado.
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
        if let Some(pair) = cached
            .as_deref()
            .and_then(Path::parent)
            .and_then(build_state::active)
        {
            (index.sources, index.has_errors) = pair;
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
            // As coordenadas do SyncTeX são pontos escalados do TeX, a partir do canto
            // de cima à esquerda.
            let point = ((egui::vec2(x, y) * unit + offset) * (mag / 1000. * 72. / 72.27 / 65536.))
                .to_pos2();
            if number > 0 && point.is_finite() {
                index.nodes.push(Node {
                    tag,
                    line: number - 1,
                    page,
                    point,
                    container: matches!(kind, '(' | '[' | 'v' | 'h'),
                });
            }
        }
        if index.files.is_empty() {
            // Um mapa vazio: só o texto do documento acha as palavras.
            index.files.insert(1, main.to_owned());
        }
        index.nodes.retain(|n| index.files.contains_key(&n.tag));
        Ok(index)
    }

    /// Casa palavras com fontes que não têm mapa do SyncTeX.
    pub fn without_map(files: impl IntoIterator<Item = (PathBuf, String)>) -> Self {
        let documents = files
            .into_iter()
            .map(|(path, text)| Document::new(path, &text, true));
        Self {
            documents: documents.collect::<Vec<_>>().into(),
            ..Default::default()
        }
    }

    pub fn documents(&self) -> &[Document] {
        self.documents.get_or_init(|| {
            let mut paths: Vec<&PathBuf> = Vec::new();
            for path in self.files.values() {
                if !paths.iter().any(|known| same(known, path)) {
                    paths.push(path);
                }
            }
            paths.sort();
            paths
                .into_iter()
                .filter_map(|path| match self.sources.get(path) {
                    Some(snapshot) => Some(Document::new(path.clone(), &snapshot.text, true)),
                    None => {
                        let text = std::fs::read(path).ok()?;
                        let text = String::from_utf8_lossy(&text);
                        Some(Document::new(path.clone(), &text, false))
                    }
                })
                .collect()
        })
    }

    pub fn document(&self, path: &Path) -> Option<&Document> {
        self.documents()
            .iter()
            .find(|d| crate::files::paths::same_source(&d.path, path))
    }

    fn words(&self) -> Vec<&[SourceWord]> {
        self.documents().iter().map(|d| &d.words[..]).collect()
    }

    fn anchors(&self) -> &Anchors {
        self.anchors.get_or_init(|| Anchors::new(&self.words()))
    }

    /// Sem mapa: das páginas dadas, as que imprimem uma palavra da fonte, ou
    /// as mais próximas dela.
    fn pages_with(
        &self,
        document: usize,
        word: usize,
        pages: &[(usize, Arc<[PrintedWord]>)],
    ) -> Vec<usize> {
        let away = |printed: &[PrintedWord]| match self.anchors().window(printed) {
            Some((own, range)) if own == document => {
                range.start.saturating_sub(word) + word.saturating_sub(range.end)
            }
            _ => usize::MAX,
        };
        let mut found: Vec<_> = pages
            .iter()
            .map(|(page, words)| (away(words), *page))
            .collect();
        found.sort_unstable();
        let closest = found.first().map_or(0, |found| found.0);
        found.retain(|(away, _)| *away == closest);
        // Sem nenhuma certeza, só procurando em todas.
        found.into_iter().map(|(_, page)| page).collect()
    }

    fn pair(&self, page: usize, printed: &Arc<[PrintedWord]>) -> Arc<PairedPage> {
        let mut pages = self.pages.lock().unwrap();
        if let Some(paired) = pages.get(&page)
            && paired.printed == *printed
        {
            return paired.clone();
        }
        let documents = self.documents();
        let number: HashMap<usize, usize> = self
            .files
            .iter()
            .filter_map(|(tag, path)| {
                let document = documents.iter().position(|d| same(&d.path, path))?;
                Some((*tag, document))
            })
            .collect();
        let mut boxes: HashMap<(usize, usize), Vec<(Pos2, bool)>> = HashMap::new();
        for node in self.nodes.iter().filter(|n| n.page == page) {
            if let Some(&document) = number.get(&node.tag) {
                let line = boxes.entry((document, node.line)).or_default();
                line.push((node.point, node.container));
            }
        }
        let words = self.words();
        let window = self
            .nodes
            .is_empty()
            .then(|| self.anchors().window(printed));
        let window = window.flatten();
        let places = alignment::align(
            printed,
            &words,
            |document, line, bounds| {
                if self.nodes.is_empty() {
                    return Some(0.);
                }
                boxes
                    .get(&(document, line))?
                    .iter()
                    .map(|(point, container)| {
                        let dx = (bounds.left() - point.x)
                            .max(point.x - bounds.right())
                            .max(0.);
                        let dy = (bounds.top() - point.y)
                            .max(point.y - bounds.bottom())
                            .max(0.);
                        dx * 0.5 + 4. * dy + if *container { 24. } else { 0. }
                    })
                    .min_by(f32::total_cmp)
            },
            |document, word| {
                if self.nodes.is_empty() {
                    return window
                        .as_ref()
                        .is_none_or(|(own, range)| *own == document && range.contains(&word));
                }
                let line = words[document][word].boxes_at;
                (line.saturating_sub(2)..=line + 2)
                    .any(|near| boxes.contains_key(&(document, near)))
            },
        );
        let paired = Arc::new(PairedPage {
            printed: printed.clone(),
            places,
        });
        pages.insert(page, paired.clone());
        paired
    }

    /// Do PDF ao código: os caracteres por trás de um ponto da página. Um trecho vazio
    /// quer dizer "por aqui": nada foi impresso ali, ou foi uma macro que o fez.
    pub fn source_at(
        &self,
        page: usize,
        point: Pos2,
        printed: &Arc<[PrintedWord]>,
    ) -> Option<(&Document, Range<usize>)> {
        let paired = self.pair(page, printed);
        let documents = self.documents();
        let distance = |bounds: Rect| {
            let delta = point - bounds.clamp(point);
            delta.x.abs() + 4. * delta.y.abs()
        };
        let clicked = printed
            .iter()
            .enumerate()
            .filter(|(_, word)| word.bounds.expand(2.).contains(point))
            .min_by(|a, b| distance(a.1.bounds).total_cmp(&distance(b.1.bounds)))
            .map(|(i, _)| i);
        if let Some(place) = clicked.and_then(|i| paired.places[i].as_ref()) {
            return Some((&documents[place.document], place.chars.clone()));
        }
        // A palavra casada mais próxima na mesma linha impressa vale mais que o
        // SyncTeX, que só conhece linhas inteiras.
        let beside = printed
            .iter()
            .zip(&paired.places)
            .filter(|(word, _)| (word.bounds.top()..=word.bounds.bottom()).contains(&point.y))
            .filter_map(|(word, place)| Some((word.bounds, place.as_ref()?)))
            .min_by(|a, b| distance(a.0).total_cmp(&distance(b.0)))
            .filter(|(bounds, _)| distance(*bounds) < 60.);
        if let Some((bounds, place)) = beside {
            let position = if bounds.center().x < point.x {
                place.chars.end
            } else {
                place.chars.start
            };
            return Some((&documents[place.document], position..position));
        }
        let node = self
            .nodes
            .iter()
            .filter(|n| n.page == page)
            .min_by(|a, b| {
                let distance = |n: &Node| {
                    let delta = n.point - point;
                    delta.x.abs() + 4. * delta.y.abs() + if n.container { 24. } else { 0. }
                };
                distance(a).total_cmp(&distance(b))
            })?;
        let document = documents
            .iter()
            .find(|d| Some(&d.path) == self.files.get(&node.tag))?;
        let position = document.first_word(node.line);
        Some((document, position..position))
    }

    fn tags_of(&self, path: &Path) -> Vec<usize> {
        let is_same = |file: &Path| crate::files::paths::same_source(file, path);
        let files = self.files.iter();
        files
            .filter(|(_, file)| is_same(file))
            .map(|(tag, _)| *tag)
            .collect()
    }

    /// As páginas em que uma linha do código, ou a mais próxima que imprimiu algo, pode
    /// estar.
    pub fn pages_for(&self, path: &Path, line: usize) -> Vec<usize> {
        let tags = self.tags_of(path);
        let line = self
            .document(path)
            .map_or(line, |document| document.boxes_at(line));
        let nodes = || self.nodes.iter().filter(|n| tags.contains(&n.tag));
        let Some(closest) = nodes().map(|n| n.line.abs_diff(line)).min() else {
            return Vec::new();
        };
        let mut pages: Vec<usize> = nodes()
            .filter(|n| n.line.abs_diff(line) <= closest.max(1))
            .map(|n| n.page)
            .collect();
        pages.sort_unstable();
        pages.dedup();
        pages
    }

    /// Do código ao PDF: onde um caractere de um arquivo compilado foi impresso.
    pub fn print_of(
        &self,
        path: &Path,
        position: usize,
        pages: &[(usize, Arc<[PrintedWord]>)],
    ) -> Option<Destination> {
        let documents = self.documents();
        let document = documents
            .iter()
            .position(|d| crate::files::paths::same_source(&d.path, path))?;
        let tags = self.tags_of(path);
        let words = &documents[document].words;
        let index = words
            .partition_point(|w| w.chars.end < position)
            .min(words.len().checked_sub(1)?);
        let line = words[index].boxes_at;
        let is_slide = line != words[index].line;
        let likely = self
            .nodes
            .is_empty()
            .then(|| self.pages_with(document, index, pages));
        let is_likely = |page: usize| likely.as_ref().is_none_or(|pages| pages.contains(&page));
        let pages = pages.iter().filter(|(page, _)| is_likely(*page));
        let mut best: Option<((bool, usize, f32), Destination)> = None;
        for (page, printed) in pages {
            let paired = self.pair(*page, printed);
            for (i, (word, place)) in printed.iter().zip(&paired.places).enumerate() {
                let Some(place) = place.as_ref().filter(|p| p.document == document) else {
                    continue;
                };
                let is_hit = place.chars.start <= position && position <= place.chars.end;
                let away = place.chars.start.abs_diff(position);
                let boxes = self
                    .nodes
                    .iter()
                    .filter(|n| n.page == *page && n.line == line);
                // Em um slide mostrado em etapas, a primeira que tem a palavra.
                let distance = if is_hit && self.nodes.is_empty() {
                    // Sem mapa, a cópia que está entre as palavras em volta.
                    let around = i.saturating_sub(4)..(i + 5).min(printed.len());
                    let around = paired.places[around].iter().flatten();
                    let is_near = |p: &&alignment::Place| {
                        p.document == document && p.chars.start.abs_diff(position) < 100
                    };
                    -(around.filter(is_near).count() as f32)
                } else if is_hit && !is_slide {
                    boxes
                        .map(|n| (n.point - word.bounds.left_bottom()).length())
                        .fold(f32::MAX, f32::min)
                } else {
                    0.
                };
                let rank = (!is_hit, if is_hit { 0 } else { away }, distance);
                if best
                    .as_ref()
                    .is_none_or(|(old, _)| rank.partial_cmp(old).is_some_and(|o| o.is_lt()))
                {
                    let destination = Destination {
                        page: *page,
                        point: word.bounds.center(),
                        bounds: Some(word.bounds),
                    };
                    best = Some((rank, destination));
                }
            }
        }
        // Nada foi casado por perto: uma figura, ou uma página sem texto.
        if best
            .as_ref()
            .is_none_or(|((missed, away, _), _)| *missed && *away > 400)
        {
            let node = self
                .nodes
                .iter()
                .filter(|n| tags.contains(&n.tag))
                .min_by_key(|n| (n.line.abs_diff(line), n.container));
            if let Some(node) = node {
                return Some(Destination {
                    page: node.page,
                    point: node.point,
                    bounds: None,
                });
            }
        }
        best.map(|(_, destination)| destination)
    }
}

impl Document {
    fn new(path: PathBuf, text: &str, is_pinned: bool) -> Self {
        let snapshot = Snapshot::new(text);
        Self {
            words: alignment::words_of(&snapshot.text, crate::format::Format::of(&path)),
            path,
            snapshot,
            is_pinned,
        }
    }

    /// A linha cujas caixas têm o que está escrito em `line`.
    fn boxes_at(&self, line: usize) -> usize {
        let word = self.words.partition_point(|w| w.line < line);
        let word = self.words.get(word).filter(|w| w.boxes_at > w.line);
        word.map_or(line, |w| w.boxes_at)
    }

    /// O primeiro caractere impresso de uma linha, ou o começo dela.
    fn first_word(&self, line: usize) -> usize {
        let word = self.words.partition_point(|w| w.line < line);
        match self.words.get(word) {
            Some(word) if word.line == line => word.chars.start,
            _ => ropey::Rope::from_str(&self.snapshot.text)
                .try_line_to_char(line)
                .unwrap_or_default(),
        }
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
fn compressed_records_work_without_page_text() {
    use std::io::Write;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("main.tex");
    std::fs::write(&path, "ç ã\n😀 é\n\talpha beta").unwrap();
    let gzip = std::fs::File::create(path.with_extension("synctex.gz")).unwrap();
    let mut writer = flate2::write::GzEncoder::new(gzip, flate2::Compression::fast());
    writeln!(writer,"Input:1:./main.tex\nUnit:1\nMagnification:1000\n{{2\nx1,3,5:11162458,8865054\ng1,4:21582701,=\n}}2").unwrap();
    writer.finish().unwrap();
    let index = Index::load(&path, None, None).unwrap();
    assert!(!index.stale_for(&path));
    std::fs::remove_file(path.with_extension("synctex.gz")).unwrap();
    assert!(index.stale_for(&path));
    assert_eq!(index.pages_for(&path, 2), [1]);
    assert_eq!(index.pages_for(&path, 9), [1]);
    let point = index.nodes[0].point;
    assert!((point - egui::pos2(169.69, 134.76)).length() < 0.1);
    // Nada está impresso neste ponto, e só o mapa responde.
    let (document, chars) = index.source_at(1, point, &Vec::new().into()).unwrap();
    assert_eq!((&document.path, chars), (&path, 9..9));
    let target = index.print_of(&path, 9, &[]).unwrap();
    assert_eq!((target.page, target.point), (1, point));
    let b = DocumentBuffer::new(
        None,
        crate::editor::buffer::BufferKind::Document,
        "α beta\nalpha alphabet\n\n",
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
        let page = index.pages_for(&path, line)[0];
        let node = index.nodes.iter().find(|n| n.line == line).unwrap();
        let hit = index.source_at(page, node.point, &Vec::new().into());
        assert_eq!(hit.unwrap().0.path, path);
    }
}
