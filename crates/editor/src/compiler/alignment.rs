//! Casa cada palavra impressa de uma página com a palavra da fonte.
//!
//! O jeito simples compara cada cópia de uma palavra com todas as leituras
//! abertas: em 129 páginas sem mapa, um salto levava 331 s. Duas ideias:
//! as leituras ficam em ordem, então a busca pela melhor para na primeira que
//! já não alcança a achada; e sem mapa, `Anchors` diz antes que trecho da
//! fonte cada página imprime, e só a página procurada é casada. O mesmo salto
//! passou a 55 ms, e o de um documento com mapa, de 558 a 74 ms.
//!
//! SyncTeX says roughly where every source line landed. The words say the rest:
//! a page is read in order and each word votes for its copies in the source,
//! paying for distance to the SyncTeX boxes and for leaving the reading order.
//! The cheapest whole reading wins, so the tenth "palavra" of a page finds the
//! tenth one in the source. Jumps in both directions read the same table.
use crate::{format::Format, latex::accent, symbols};
use egui::Rect;
use std::{collections::HashMap, ops::Range};

/// Uma palavra de uma página, em pontos a partir do canto de cima à esquerda.
#[derive(Clone, Debug, PartialEq)]
pub struct PrintedWord {
    pub text: String,
    pub bounds: Rect,
    /// Partida no fim de uma linha: a palavra seguinte a completa.
    pub is_split: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SourceWord {
    pub line: usize,
    /// A linha que o TeX registra para ela: o fim do slide em que está, porque um slide
    /// é lido inteiro antes de ser composto.
    pub boxes_at: usize,
    pub chars: Range<usize>,
    pub text: String,
    /// Os títulos são impressos de novo no sumário e no alto das páginas.
    is_title: bool,
    /// Notas e flutuantes são lidos à parte do texto em volta.
    stream: usize,
    /// A posição entre as palavras da mesma corrente.
    order: usize,
}

/// De onde veio uma palavra impressa: um documento e um trecho dos caracteres dele.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub document: usize,
    pub chars: Range<usize>,
}

/// Letras e algarismos, ou um sinal de matemática.
pub fn is_word_letter(c: char) -> bool {
    c.is_alphanumeric()
}
pub fn is_sign(c: char) -> bool {
    !c.is_ascii() && !c.is_alphanumeric() && matches!(c, '\u{2190}'..='\u{2bff}' | '′')
}

const HIDDEN_ARGUMENTS: &[&str] = &[
    "begin",
    "end",
    "label",
    "ref",
    "eqref",
    "pageref",
    "autoref",
    "cref",
    "Cref",
    "cite",
    "citep",
    "citet",
    "citeonline",
    "textcite",
    "parencite",
    "nocite",
    "bibliography",
    "bibliographystyle",
    "addbibresource",
    "input",
    "include",
    "includeonly",
    "includegraphics",
    "graphicspath",
    "documentclass",
    "usepackage",
    "RequirePackage",
    "vspace",
    "hspace",
    "setlength",
    "addtolength",
    "setcounter",
    "addtocounter",
    "pagestyle",
    "thispagestyle",
    "hypersetup",
    "definecolor",
    "color",
    "textcolor",
    "pagenumbering",
    "selectlanguage",
    "tikzset",
    "lstset",
    "geometry",
    "newtheorem",
    "fontsize",
    "rule",
    "phantom",
];
const TITLES: &[&str] = &[
    "part",
    "chapter",
    "section",
    "subsection",
    "subsubsection",
    "paragraph",
    "title",
    "author",
    "date",
    "caption",
    "subtitle",
    "institute",
    "titulo",
    "autor",
    "orientador",
    "instituicao",
    "local",
    "data",
    "preambulo",
    "tipotrabalho",
];
/// Posta em outra parte da página que o texto em volta.
const ASIDES: &[&str] = &["footnote", "marginpar", "thanks", "footnotetext"];
const FLOATS: &[&str] = &["figure", "table", "figure*", "table*", "wrapfigure"];
const VERBATIM: &[&str] = &["verbatim", "lstlisting", "minted", "Verbatim", "alltt"];

/// As palavras de um documento que podem ir para o papel, em ordem.
pub fn words_of(text: &str, format: Format) -> Vec<SourceWord> {
    if !matches!(format, Format::Typst | Format::Markdown) {
        return source_words(text);
    }
    let chars: Vec<char> = text.chars().collect();
    let mut is_hidden = vec![false; chars.len()];
    for range in crate::editor::syntax::not_prose(&chars, format) {
        // O código citado e as fórmulas vão para o papel, e também o que está no
        // cabeçalho do Markdown e entre as aspas do Typst: o título.
        let is_header = range.start == 0 && chars[0] == '-';
        if !matches!(chars[range.start], '`' | '~' | '$') && !is_header {
            is_hidden[range.clone()].fill(true);
        }
        let mut quotes = range.filter(|i| chars[*i] == '"' && format == Format::Typst);
        while let (Some(open), Some(close)) = (quotes.next(), quotes.next()) {
            is_hidden[open..close].fill(false);
        }
    }
    let mut words = Vec::new();
    let (mut i, mut line, mut is_title) = (0, 0, false);
    let mut line_start = true;
    while i < chars.len() {
        let start = i;
        while i < chars.len() && is_word_letter(chars[i]) && !is_hidden[i] {
            i += 1;
        }
        if i > start {
            let word: String = chars[start..i].iter().collect();
            words.push(SourceWord {
                line,
                boxes_at: line,
                chars: start..i,
                text: symbols::fold(&word),
                is_title,
                stream: 0,
                order: words.len(),
            });
            line_start = false;
            continue;
        }
        match chars[i] {
            '\n' => {
                line += 1;
                (line_start, is_title) = (true, false);
            }
            '=' if format == Format::Typst && line_start => is_title = true,
            '#' if format == Format::Markdown && line_start => is_title = true,
            c => line_start &= c.is_whitespace(),
        }
        i += 1;
    }
    words
}

/// As palavras de um arquivo LaTeX que podem ir para o papel, em ordem.
pub fn source_words(text: &str) -> Vec<SourceWord> {
    let chars: Vec<char> = text.chars().collect();
    let mut words = Vec::new();
    let (mut i, mut line) = (0, 0);
    let mut depth = 0usize;
    let mut title_depth: Option<usize> = None;
    let mut verbatim = false;
    // A primeira palavra do slide aberto.
    let mut slide: Option<usize> = None;
    // O texto, e depois cada nota ou flutuante: onde se abriu e o seu número.
    let mut streams: Vec<(usize, usize)> = vec![(usize::MAX, 0)];
    let mut stream_count = 1;
    let group = |mut i: usize, open: char, close: char| -> usize {
        let mut depth = 0;
        while let Some(&c) = chars.get(i) {
            i += 1;
            if c == '\\' {
                i += 1;
            } else if c == open {
                depth += 1;
            } else if c == close {
                depth -= 1;
                if depth == 0 {
                    return i;
                }
            }
        }
        chars.len()
    };
    let mut unprinted: Vec<Range<usize>> = Vec::new();
    while i < chars.len() {
        if let Some(skip) = unprinted.pop_if(|skip| skip.start == i) {
            line += chars[skip.clone()].iter().filter(|c| **c == '\n').count();
            i = skip.end;
            continue;
        }
        let stream = streams.last().unwrap().1;
        let start = i;
        let mut word = String::new();
        while let Some(&c) = chars.get(i) {
            if is_word_letter(c) {
                word.push(c);
                i += 1;
            } else if verbatim {
                break;
            } else if c == '\\'
                && let Some((letter, count)) = accent(chars[i..].iter().copied())
            {
                word.push(letter);
                i += count;
            } else if c == '\\' && chars.get(i + 1) == Some(&'-') && !word.is_empty() {
                i += 2;
            } else if c == '{'
                && let Some((letter, count)) = accent(chars[i + 1..].iter().copied())
                && chars.get(i + 1 + count) == Some(&'}')
            {
                word.push(letter);
                i += count + 2;
            } else {
                break;
            }
        }
        if i > start {
            words.push(SourceWord {
                line,
                boxes_at: line,
                chars: start..i,
                text: symbols::fold(&word),
                is_title: title_depth.is_some(),
                stream,
                order: 0,
            });
            continue;
        }
        let c = chars[i];
        i += 1;
        match c {
            '\n' => line += 1,
            '%' if !verbatim => {
                while chars.get(i).is_some_and(|c| *c != '\n') {
                    i += 1;
                }
            }
            '{' => depth += 1,
            '}' => {
                depth = depth.saturating_sub(1);
                if title_depth.is_some_and(|d| depth <= d) {
                    title_depth = None;
                }
                if streams.last().is_some_and(|(opened, _)| *opened == depth) {
                    streams.pop();
                }
            }
            '\\' => {
                let name_start = i;
                while chars.get(i).is_some_and(char::is_ascii_alphabetic) {
                    i += 1;
                }
                let name: String = chars[name_start..i].iter().collect();
                if name.is_empty() {
                    i += usize::from(chars.get(i).is_some_and(|c| *c != '\n'));
                    continue;
                }
                let starts_with = |i: usize, text: &str| {
                    text.chars()
                        .enumerate()
                        .all(|(n, c)| chars.get(i + n) == Some(&c))
                };
                if verbatim {
                    verbatim = name != "end"
                        || !VERBATIM.iter().any(|v| starts_with(i, &format!("{{{v}}}")));
                    if !verbatim {
                        i = group(i, '{', '}');
                    }
                    continue;
                }
                if matches!(name.as_str(), "begin" | "end")
                    && FLOATS.iter().any(|f| starts_with(i, &format!("{{{f}}}")))
                {
                    if name == "begin" {
                        // Fechado por `\end`, nunca por uma chave.
                        streams.push((usize::MAX, stream_count));
                        stream_count += 1;
                    } else if streams.len() > 1 {
                        streams.pop();
                    }
                }
                if starts_with(i, "{frame}") {
                    if name == "begin" {
                        slide = Some(words.len());
                    } else if let Some(first) = slide.take().filter(|_| name == "end") {
                        for word in &mut words[first..] {
                            word.boxes_at = line;
                        }
                    }
                }
                if name == "begin" {
                    verbatim = VERBATIM.iter().any(|v| starts_with(i, &format!("{{{v}}}")));
                }
                if let Some(sign) = symbols::character(&format!("\\{name}")) {
                    words.push(SourceWord {
                        line,
                        boxes_at: line,
                        chars: start..i,
                        text: symbols::fold(&sign.to_string()),
                        is_title: false,
                        stream,
                        order: 0,
                    });
                } else if name == "texorpdfstring" && chars.get(i) == Some(&'{') {
                    // Só o primeiro argumento é composto.
                    let end = group(i, '{', '}');
                    if chars.get(end) == Some(&'{') {
                        unprinted.push(end..group(end, '{', '}'));
                    }
                } else if ASIDES.contains(&name.as_str()) {
                    streams.push((depth, stream_count));
                    stream_count += 1;
                } else if TITLES.contains(&name.as_str()) {
                    title_depth.get_or_insert(depth);
                } else if HIDDEN_ARGUMENTS.contains(&name.as_str()) {
                    if chars.get(i) == Some(&'*') {
                        i += 1;
                    }
                    let from = i;
                    if chars.get(i) == Some(&'[') {
                        i = group(i, '[', ']');
                    }
                    let name_start = i + 1;
                    if chars.get(i) == Some(&'{') {
                        i = group(i, '{', '}');
                    }
                    // As colunas de `\begin{tabular}{lrr}` não são palavras.
                    let environment: String = chars[name_start.min(i)..i].iter().collect();
                    let takes_more = [
                        "tabular",
                        "array",
                        "longtable",
                        "minipage",
                        "column",
                        "multicols",
                        "wrapfigure",
                    ];
                    if name == "begin" && takes_more.iter().any(|t| environment.starts_with(t)) {
                        while let Some((open, close)) = match chars.get(i) {
                            Some('[') => Some(('[', ']')),
                            Some('{') => Some(('{', '}')),
                            _ => None,
                        } {
                            i = group(i, open, close);
                        }
                    }
                    line += chars[from..i].iter().filter(|c| **c == '\n').count();
                }
            }
            c if is_sign(c) => words.push(SourceWord {
                line,
                boxes_at: line,
                chars: start..i,
                text: symbols::fold(&c.to_string()),
                is_title: false,
                stream,
                order: 0,
            }),
            _ => {}
        }
    }
    let mut counts = vec![0; stream_count];
    for word in &mut words {
        word.order = counts[word.stream];
        counts[word.stream] += 1;
    }
    words
}

/// A maior distância, em pontos, que ainda diz algo sobre a linha do código.
const FAR: f32 = 100.;
/// As alternativas mantidas abertas ao ler uma página.
const BEAM: usize = 256;

#[derive(Clone, Copy)]
struct Reading {
    word: Option<(usize, usize)>,
    score: f32,
    /// O índice do passo anterior na história.
    step: usize,
}

/// `distance(document, line, bounds)` é a distância da palavra até as caixas que o
/// SyncTeX registrou para uma linha do código, ou `None` quando não há nenhuma nesta
/// página.
pub fn align(
    printed: &[PrintedWord],
    documents: &[&[SourceWord]],
    distance: impl Fn(usize, usize, Rect) -> Option<f32>,
    is_on_page: impl Fn(usize, usize) -> bool,
) -> Vec<Option<Place>> {
    let costs = OrderCosts::default();
    let mut nearby: HashMap<&str, Vec<(usize, usize)>> = HashMap::new();
    let mut titles: HashMap<&str, Vec<(usize, usize)>> = HashMap::new();
    for (d, words) in documents.iter().enumerate() {
        for (w, word) in words.iter().enumerate() {
            if is_on_page(d, w) {
                nearby.entry(&word.text).or_default().push((d, w));
            }
            if word.is_title {
                titles.entry(&word.text).or_default().push((d, w));
            }
        }
    }
    let folded: Vec<String> = printed.iter().map(|p| symbols::fold(&p.text)).collect();
    // As metades de uma palavra partida são lidas como a palavra que formam.
    let mut reading_order: Vec<(Range<usize>, String)> = Vec::new();
    let mut i = 0;
    while i < printed.len() {
        let joined = printed[i]
            .is_split
            .then(|| folded.get(i + 1).map(|next| format!("{}{next}", folded[i])))
            .flatten()
            .filter(|text| nearby.contains_key(text.as_str()));
        let count = 1 + usize::from(joined.is_some());
        reading_order.push((i..i + count, joined.unwrap_or_else(|| folded[i].clone())));
        i += count;
    }

    type Step = (usize, Option<(usize, (usize, usize))>);
    let mut history: Vec<Step> = vec![(0, None)];
    let mut beam = vec![Reading {
        word: None,
        score: 0.,
        step: 0,
    }];
    for (position, (pieces, text)) in reading_order.iter().enumerate() {
        let bounds = printed[pieces.start].bounds;
        let weight = 1.5 + 0.5 * text.chars().count().min(8) as f32;
        let copies = nearby.get(text.as_str()).into_iter().flatten();
        // De uma palavra com centenas de cópias, só as que continuam uma leitura.
        let is_open = beam.iter().any(|r| r.word.is_some());
        let is_common = is_open && nearby.get(text.as_str()).is_some_and(|c| c.len() > BEAM);
        let continues = |id: &&(usize, usize)| {
            !is_common
                || beam
                    .iter()
                    .filter_map(|r| r.word)
                    .any(|from| from.0 == id.0 && (from.1..from.1 + 40).contains(&id.1))
        };
        // As cópias de uma mesma linha, que vêm juntas, têm as mesmas caixas.
        let mut last = ((usize::MAX, 0), FAR);
        let options = copies.filter(continues).map(|&id| {
            let line = documents[id.0][id.1].boxes_at;
            if last.0 != (id.0, line) {
                // A última palavra de uma linha pode ter sido registrada na de baixo ou na de
                // cima.
                let above = line.checked_sub(1).and_then(|l| distance(id.0, l, bounds));
                let beside = [distance(id.0, line + 1, bounds), above];
                let beside = beside.into_iter().flatten().map(|d| d + 8.);
                let own = distance(id.0, line, bounds).into_iter();
                last = ((id.0, line), own.chain(beside).fold(FAR, f32::min));
            }
            (id, weight - last.1 / 20.)
        });
        let copies = titles.get(text.as_str()).into_iter().flatten();
        // O sumário e o alto das páginas repetem um título longe das caixas dele.
        let options = options.chain(copies.map(|&id| (id, weight - 1.5)));
        let mut next: Vec<Reading> = Vec::new();
        for (id, gain) in options {
            // Nenhum passo soma pontos, e as leituras vão da melhor à pior: a
            // partir de uma que já começa abaixo da achada, nenhuma serve.
            let (mut score, mut step) = (f32::MIN, 0);
            for r in &beam {
                if r.score < score {
                    break;
                }
                let cost = r.word.map_or(0., |from| costs.step(documents, from, id));
                if r.score + cost >= score {
                    (score, step) = (r.score + cost, r.step);
                }
            }
            history.push((step, Some((position, id))));
            next.push(Reading {
                word: Some(id),
                score: score + gain,
                step: history.len() - 1,
            });
        }
        next.extend(beam.iter().copied());
        next.sort_by(|a, b| b.score.total_cmp(&a.score));
        next.truncate(BEAM);
        // Nenhuma palavra adiante compensa estar tão atrás.
        let worst = next[0].score - 12.;
        next.truncate(next.partition_point(|r| r.score >= worst));
        beam = next;
    }

    let mut chosen: Vec<Option<(usize, usize)>> = vec![None; printed.len()];
    let mut step = beam[0].step;
    while let (previous, Some((position, id))) = history[step] {
        for piece in reading_order[position].0.clone() {
            chosen[piece] = Some(id);
        }
        step = previous;
    }
    let mut places: Vec<Option<Place>> = chosen
        .iter()
        .map(|id| {
            id.map(|(document, w)| Place {
                document,
                chars: documents[document][w].chars.clone(),
            })
        })
        .collect();
    fill_gaps(&folded, documents, &chosen, &mut places);
    // Os nomes das seções no alto de um slide, longe do texto: deixar a leitura por uma
    // palavra nunca vale a pena.
    for i in 0..printed.len() {
        let Some(&[(document, w)]) = titles.get(folded[i].as_str()).map(Vec::as_slice) else {
            continue;
        };
        let middle = printed[i].bounds.center().y;
        let is_apart = printed
            .iter()
            .zip(&places)
            .all(|(other, place)| place.is_none() || !other.bounds.y_range().contains(middle));
        if places[i].is_none() && is_apart {
            let chars = documents[document][w].chars.clone();
            places[i] = Some(Place { document, chars });
        }
    }
    places
}

/// O preço de ler uma palavra da fonte logo depois de outra. Os logaritmos se
/// repetem milhões de vezes por página: ficam em duas tabelas curtas, porque
/// depois de certa distância o preço para de subir.
struct OrderCosts {
    ahead: Vec<f32>,
    back: Vec<f32>,
}
impl Default for OrderCosts {
    fn default() -> Self {
        let ahead = |n: usize| -(0.4 * (n.max(1) as f32).log2()).min(5.);
        let back = |n: usize| -(4. + 0.3 * (1. + n as f32).log2()).min(7.);
        Self {
            ahead: (0..6000).map(ahead).collect(),
            back: (0..1100).map(back).collect(),
        }
    }
}
impl OrderCosts {
    fn step(&self, documents: &[&[SourceWord]], from: (usize, usize), to: (usize, usize)) -> f32 {
        if from.0 != to.0 {
            return -6.;
        }
        let [a, b] = [&documents[from.0][from.1], &documents[to.0][to.1]];
        if a.stream != b.stream {
            return -4.;
        }
        let (table, distance) = if b.order > a.order {
            (&self.ahead, b.order - a.order)
        } else {
            (&self.back, a.order - b.order)
        };
        table[distance.min(table.len() - 1)]
    }
}

/// Onde cada sequência de três palavras aparece na fonte, quando é uma só vez.
/// Numa página, essas são certezas, e o que está entre duas delas também.
pub struct Anchors {
    /// O hash da sequência; documento e palavra, ou nada se há duas.
    places: HashMap<u64, Option<(usize, usize)>>,
}

const RUN: usize = 3;

fn run_hashes<'a>(words: impl Iterator<Item = &'a str>) -> Vec<u64> {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let each = words.map(|word| {
        let mut hasher = DefaultHasher::new();
        word.hash(&mut hasher);
        hasher.finish()
    });
    let each: Vec<u64> = each.collect();
    let join = |run: &[u64]| {
        let mix =
            |sum: u64, one: &u64| sum.rotate_left(21).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ one;
        run.iter().fold(0, mix)
    };
    each.windows(RUN).map(join).collect()
}

impl Anchors {
    pub fn new(documents: &[&[SourceWord]]) -> Self {
        let mut places = HashMap::new();
        for (d, words) in documents.iter().enumerate() {
            let hashes = run_hashes(words.iter().map(|w| w.text.as_str()));
            for (w, hash) in hashes.into_iter().enumerate() {
                let place = places.entry(hash).or_insert(Some((d, w)));
                if *place != Some((d, w)) {
                    *place = None;
                }
            }
        }
        Self { places }
    }

    /// O trecho de cada documento que a página imprime. Nada quando nenhuma
    /// sequência dela é única: o resumo, uma tabela, só fórmulas.
    pub fn window(&self, printed: &[PrintedWord]) -> Option<(usize, Range<usize>)> {
        let folded: Vec<String> = printed.iter().map(|p| symbols::fold(&p.text)).collect();
        let hashes = run_hashes(folded.iter().map(String::as_str));
        let known = hashes.iter().enumerate().filter_map(|(at, hash)| {
            let (document, word) = (*self.places.get(hash)?)?;
            Some((document, word, at))
        });
        let known: Vec<_> = known.collect();
        // Um título no cabeçalho ou no sumário está longe das outras: vale o
        // meio, e o que não cabe em uma página em torno dele sai.
        let mut middle: Vec<_> = known.iter().map(|k| (k.0, k.1)).collect();
        middle.sort_unstable();
        let (document, center) = *middle.get(middle.len() / 2)?;
        let reach = printed.len() + 200;
        let near = known
            .iter()
            .filter(|k| k.0 == document && k.1.abs_diff(center) <= reach);
        let mut window = center..center;
        for (_, word, at) in near {
            // O que há na página antes e depois desta palavra.
            window.start = window.start.min(word.saturating_sub(at + 60));
            window.end = window.end.max(word + (printed.len() - at) + 60);
        }
        Some((document, window))
    }
}

/// Fórmulas e palavras partidas raramente casam inteiras. Entre duas palavras casadas,
/// compara-se o que sobrou letra a letra.
fn fill_gaps(
    folded: &[String],
    documents: &[&[SourceWord]],
    chosen: &[Option<(usize, usize)>],
    places: &mut [Option<Place>],
) {
    let mut i = 0;
    while i < folded.len() {
        if chosen[i].is_some() {
            i += 1;
            continue;
        }
        let end = (i..folded.len())
            .find(|&n| chosen[n].is_some())
            .unwrap_or(folded.len());
        let before = i.checked_sub(1).and_then(|n| chosen[n]);
        let after = chosen.get(end).copied().flatten();
        let run = i..end;
        i = end;
        let (document, words) = match (before, after) {
            (Some(a), Some(b)) if a.0 == b.0 && a.1 < b.1 => (a.0, a.1 + 1..b.1),
            (Some(a), None) => (a.0, a.1 + 1..(a.1 + 40).min(documents[a.0].len())),
            (None, Some(b)) => (b.0, b.1.saturating_sub(40)..b.1),
            _ => continue,
        };
        let mut source: Vec<(char, &SourceWord)> = documents[document][words]
            .iter()
            .flat_map(|w| w.text.chars().map(move |c| (c, w)))
            .collect();
        let mut print: Vec<(char, usize)> = run
            .flat_map(|n| folded[n].chars().map(move |c| (c, n)))
            .collect();
        // Com uma âncora só, as letras são casadas a partir dela para fora.
        if before.is_none() {
            source.reverse();
            print.reverse();
        }
        if source.is_empty() || source.len() * print.len() > 400_000 {
            continue;
        }
        let width = source.len() + 1;
        let mut length = vec![0u16; (print.len() + 1) * width];
        for (a, p) in print.iter().enumerate().rev() {
            for (b, s) in source.iter().enumerate().rev() {
                length[a * width + b] = if p.0 == s.0 {
                    length[(a + 1) * width + b + 1] + 1
                } else {
                    length[(a + 1) * width + b].max(length[a * width + b + 1])
                };
            }
        }
        let (mut a, mut b) = (0, 0);
        let mut hits: HashMap<usize, (usize, Range<usize>)> = HashMap::new();
        while a < print.len() && b < source.len() {
            if print[a].0 == source[b].0 {
                let span = &source[b].1.chars;
                let hit = hits.entry(print[a].1).or_insert((0, span.clone()));
                hit.0 += 1;
                hit.1 = hit.1.start.min(span.start)..hit.1.end.max(span.end);
                a += 1;
                b += 1;
            } else if length[(a + 1) * width + b] >= length[a * width + b + 1] {
                a += 1;
            } else {
                b += 1;
            }
        }
        for (n, (count, chars)) in hits {
            // Metade de uma palavra por acaso não prova nada.
            let size = folded[n].chars().count();
            if count * 3 >= size * 2 && chars.len() <= 12 * size + 40 {
                places[n] = Some(Place { document, chars });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::pos2;

    fn printed(text: &str) -> Vec<PrintedWord> {
        text.split_whitespace()
            .enumerate()
            .map(|(i, word)| PrintedWord {
                is_split: word.ends_with('-'),
                text: word.trim_end_matches('-').into(),
                bounds: Rect::from_min_max(
                    pos2(i as f32 * 30., 100.),
                    pos2(i as f32 * 30. + 25., 110.),
                ),
            })
            .collect()
    }
    fn read(source: &str, print: &str) -> Vec<Option<String>> {
        let words = source_words(source);
        let chars: Vec<char> = source.chars().collect();
        align(&printed(print), &[&words], |_, _, _| Some(0.), |_, _| true)
            .into_iter()
            .map(|p| {
                p.map(|p| {
                    format!(
                        "{}@{}",
                        chars[p.chars.clone()].iter().collect::<String>(),
                        p.chars.start
                    )
                })
            })
            .collect()
    }

    #[test]
    fn words_of_typst_and_markdown() {
        let words = |text, format| -> Vec<(String, usize, bool)> {
            let words = words_of(text, format);
            assert!(words.is_sorted_by(|a, b| a.order < b.order));
            let words = words.into_iter();
            words.map(|w| (w.text, w.line, w.is_title)).collect()
        };
        let text = "#set page(width: 5cm)\n= Ação já\n100% certo `raw` // não\n";
        let found = words(text, Format::Typst);
        let expected = [
            ("acao", 1, true),
            ("ja", 1, true),
            ("100", 2, false),
            ("certo", 2, false),
            ("raw", 2, false),
        ];
        assert_eq!(found, expected.map(|(w, l, t)| (w.to_owned(), l, t)));
        let text = "# Ação 🙂\n\n100% certo [a](b.md)\n```\ncódigo\n```\n";
        let found = words(text, Format::Markdown);
        let expected = [
            ("acao", 0, true),
            ("100", 2, false),
            ("certo", 2, false),
            ("a", 2, false),
            ("codigo", 4, false),
        ];
        assert_eq!(found, expected.map(|(w, l, t)| (w.to_owned(), l, t)));
    }

    #[test]
    fn source_words_skip_what_is_not_printed() {
        let text = "\\section{Introdu\\c{c}\\~ao}\\label{sec:x} % não\n\\textbf{coração} 😀 \\cite{a} com\\-pi\\-la\\begin{tabular}[t]{lrr}";
        let words: Vec<_> = source_words(text)
            .into_iter()
            .map(|w| (w.line, w.text))
            .collect();
        assert_eq!(
            words,
            [(0, "introducao"), (1, "coracao"), (1, "compila")].map(|(l, t)| (l, t.to_owned()))
        );
    }

    #[test]
    fn slides_are_recorded_at_their_end() {
        let text = "\\section{Um}\n\\begin{frame}{Ação}\n\\begin{verbatim}\nx\n\\end{verbatim}\nfim 🙂\n\\end{frame}\ndepois";
        let words: Vec<_> = source_words(text)
            .into_iter()
            .map(|w| (w.text, w.line, w.boxes_at))
            .collect();
        let expected = [
            ("um", 0, 0),
            ("acao", 1, 6),
            ("x", 3, 6),
            ("fim", 5, 6),
            ("depois", 7, 7),
        ];
        assert_eq!(words, expected.map(|(text, a, b)| (text.to_owned(), a, b)));
    }

    #[test]
    fn repeated_words_keep_their_order() {
        let found = read("eco um eco dois eco três", "eco um eco dois eco três");
        let starts: Vec<_> = found.into_iter().flatten().collect();
        assert_eq!(
            starts,
            ["eco@0", "um@4", "eco@7", "dois@11", "eco@16", "três@20"]
        );
    }

    #[test]
    fn hyphens_accents_and_formulas_are_paired() {
        let source = "A compilação de $E = mc^2 + \\alpha_i$ terminou";
        let found = read(source, "A compi- lac¸˜ao de E mc 2 αi terminou");
        assert_eq!(found[1].as_deref(), Some("compilação@2"));
        assert_eq!(found[2].as_deref(), Some("compilação@2"));
        assert_eq!(found[5].as_deref(), Some("mc@21"));
        assert_eq!(found[7].as_deref(), Some("\\alpha_i@28"));
        assert_eq!(found[8].as_deref(), Some("terminou@38"));
    }
}
