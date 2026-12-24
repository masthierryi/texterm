//! Mede os saltos contra programas de verdade.
//!
//! O `.typ` e o `.md` não têm mapa: neles só o texto das páginas diz de onde veio uma
//! palavra. Cada documento é compilado duas vezes: como é, e com cada palavra do código
//! pintada de uma cor própria. As cores do segundo PDF dizem qual palavra do código
//! está por trás de cada palavra do primeiro.
use super::{pdfium, selection::read_words};
use crate::compiler::{
    alignment::{PrintedWord, source_words, words_of},
    synctex::Index,
};
use crate::format::Format;
use pdfium_render::prelude::*;
use std::{collections::HashMap, ops::Range, path::Path, process::Command, sync::Arc};

/// Palavras que podem ganhar um comando de cor sem mudar a página.
fn paintable(text: &str, format: Format) -> Vec<Range<usize>> {
    let chars: Vec<char> = text.chars().collect();
    if format != Format::Latex {
        let code = crate::editor::syntax::not_prose(&chars, format);
        let is_prose = |r: &Range<usize>| {
            let is_glued = |c: Option<&char>| c.is_some_and(|c| "@:/=_^#<-.".contains(*c));
            !code
                .iter()
                .any(|code| code.start < r.end && r.start < code.end)
                && !is_glued(r.start.checked_sub(1).and_then(|i| chars.get(i)))
        };
        let words = words_of(text, format).into_iter().map(|word| word.chars);
        return words.filter(is_prose).collect();
    }
    let begin = text
        .find("\\begin{document}")
        .map(|b| text[..b].chars().count());
    let Some(begin) = begin else {
        return Vec::new();
    };
    let mut in_math = vec![false; chars.len() + 1];
    let (mut dollar, mut bracket) = (false, 0usize);
    for (i, &c) in chars.iter().enumerate() {
        let escaped = i > 0 && chars[i - 1] == '\\';
        match c {
            '$' if !escaped => dollar = !dollar,
            '[' => bracket += 1,
            ']' => bracket = bracket.saturating_sub(1),
            '\n' if chars.get(i + 1) == Some(&'\n') => bracket = 0,
            _ => {}
        }
        in_math[i] = dollar || bracket > 0;
    }
    let mut skipped: Vec<Range<usize>> = Vec::new();
    for name in [
        "equation",
        "align",
        "tabular}{",
        "tabularx}",
        "lstlisting",
        "verbatim",
        "tikzpicture",
        "thebibliography",
        "multicols",
    ] {
        for (at, _) in text.match_indices(&format!("\\begin{{{name}")) {
            let end = if name == "multicols" || name.starts_with("tabular") {
                text[at..].find('\n')
            } else {
                text[at..].find(&format!("\\end{{{name}"))
            };
            let to_chars = |byte: usize| text[..byte].chars().count();
            skipped.push(to_chars(at)..to_chars(at + end.unwrap_or(0)));
        }
    }
    source_words(text)
        .into_iter()
        .map(|w| w.chars)
        .filter(|r| r.start > begin && chars[r.start].is_alphabetic() && !in_math[r.start])
        .filter(|r| !skipped.iter().any(|s| s.contains(&r.start)))
        // A cor desloca os títulos de capítulo do memoir e do abntex2.
        .filter(|r| {
            let line = chars[..r.start]
                .iter()
                .rposition(|c| *c == '\n')
                .map_or(0, |n| n + 1);
            let line: String = chars[line..r.start].iter().collect();
            !line.starts_with("\\chapter")
        })
        // Argumentos como medidas e chaves vêm colados nestes sinais.
        .filter(|r| {
            !matches!(
                chars[r.start - 1],
                '=' | '@' | '/' | '\\' | ':' | '.' | '_' | '^'
            )
        })
        .filter(|r| !matches!(chars.get(r.end), Some('=' | '@' | '/' | ':' | '_' | '^')))
        .collect()
}

fn paint(word: &str, [r, g, b]: [usize; 3], format: Format) -> String {
    match format {
        Format::Typst => format!("#text(fill: rgb({r}, {g}, {b}))[{word}];"),
        Format::Markdown => format!("\\textcolor[RGB]{{{r},{g},{b}}}{{{word}}}"),
        _ => format!("{{\\paint{{{r}}}{{{g}}}{{{b}}}{word}}}"),
    }
}

fn compile_as(dir: &Path, file: &Path) -> bool {
    let name = file.file_stem().unwrap().to_str().unwrap();
    let mut command = match Format::of(file) {
        Format::Typst => {
            let mut typst = Command::new("typst");
            typst.arg("compile").arg(file);
            typst
        }
        Format::Markdown => {
            let mut pandoc = Command::new("pandoc");
            pandoc.arg(file).args(["--pdf-engine=lualatex", "-o"]);
            pandoc.arg(format!("{name}.pdf")).env("LC_ALL", "C.UTF-8");
            pandoc.args(["-V", "header-includes=\\usepackage{xcolor}"]);
            pandoc
        }
        _ => return compile(dir, name),
    };
    let done = command.current_dir(dir).output();
    done.is_ok_and(|done| done.status.success())
}

fn compile(dir: &Path, name: &str) -> bool {
    for _ in 0..2 {
        let _ = Command::new("pdflatex")
            .args([
                "-synctex=1",
                "-interaction=nonstopmode",
                &format!("{name}.tex"),
            ])
            .current_dir(dir)
            .output();
    }
    dir.join(name).with_extension("pdf").is_file()
}

#[derive(Default)]
struct Score {
    words: usize,
    exact: usize,
    line: usize,
}
impl Score {
    fn percent(&self) -> [f32; 2] {
        let all = self.words.max(1) as f32 / 100.;
        [self.exact as f32 / all, self.line as f32 / all]
    }
}

#[test]
#[ignore = "Requires pdfLaTeX with babel and abntex2, Typst, Pandoc and Pdfium"]
fn jumps_find_the_exact_word() {
    let corpus = std::env::var_os("SYNC_CORPUS").map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/sync"),
        Into::into,
    );
    let mut total = [Score::default(), Score::default()];
    let mut slowest = 0f32;
    let mut names: Vec<_> = std::fs::read_dir(&corpus)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    names.sort();
    for path in names {
        let name = path.file_stem().unwrap().to_str().unwrap().to_owned();
        let raw = std::fs::read_to_string(&path).unwrap();
        let text = crate::line_endings::normalize_source_lf(&raw).0;
        let format = Format::of(&path);
        let words = paintable(&text, format);
        if words.is_empty() {
            continue;
        }
        let [plain, painted] = [(); 2].map(|_| tempfile::tempdir().unwrap());
        for dir in [&plain, &painted] {
            for file in std::fs::read_dir(&corpus).unwrap().flatten() {
                std::fs::copy(file.path(), dir.path().join(file.file_name())).unwrap();
            }
        }
        let mut colored = String::new();
        let chars: Vec<char> = text.chars().collect();
        let mut at = 0;
        for (id, word) in words.iter().enumerate() {
            let n = id + 1;
            let color = [n % 50, n / 50 % 50, n / 2500 % 50].map(|v| v * 5);
            colored.extend(&chars[at..word.start]);
            let body: String = chars[word.clone()].iter().collect();
            colored += &paint(&body, color, format);
            at = word.end;
        }
        colored.extend(&chars[at..]);
        let colored = colored.replacen(
            "\\begin{document}",
            "\\usepackage{xcolor}\\protected\\def\\paint#1#2#3{\\color[RGB]{#1,#2,#3}}\n\\begin{document}",
            1,
        );
        let file = path.file_name().unwrap();
        std::fs::write(painted.path().join(file), colored).unwrap();
        let [is_plain, is_painted] =
            [&plain, &painted].map(|dir| compile_as(dir.path(), Path::new(file)));
        if !is_plain || !is_painted {
            println!("{name:12} did not compile");
            if std::env::var_os("SYNC_KEEP").is_some() {
                println!("  kept in {:?} {:?}", plain.keep(), painted.keep());
            }
            continue;
        }
        let main = plain.path().join(file);
        let index = match format {
            Format::Latex => Index::load(&main, None, None).unwrap(),
            _ => Index::without_map([(main.clone(), text.clone())]),
        };
        let pdf = |dir: &Path| {
            let file = dir.join(format!("{name}.pdf"));
            pdfium().unwrap().load_pdf_from_file(&file, None).unwrap()
        };
        let (plain_pdf, painted_pdf) = (pdf(plain.path()), pdf(painted.path()));
        if plain_pdf.pages().len() != painted_pdf.pages().len() {
            println!("{name:12} changed when painted");
            continue;
        }
        let pages: Vec<(usize, Arc<[PrintedWord]>)> = (0..plain_pdf.pages().len() as usize)
            .map(|page| (page, read_words(&plain_pdf, page)))
            .collect();
        // De que palavra do código veio cada palavra impressa.
        let mut truth: HashMap<(usize, usize), usize> = HashMap::new();
        for (page, printed) in &pages {
            let sheet = painted_pdf.pages().get(*page as PdfPageIndex).unwrap();
            let height = sheet.height().value;
            for glyph in sheet.text().unwrap().chars().iter() {
                let (Ok(color), Ok(b)) = (glyph.fill_color(), glyph.loose_bounds()) else {
                    continue;
                };
                let step = |v: u8| (v as usize + 2) / 5;
                let id = step(color.red()) + 50 * step(color.green()) + 2500 * step(color.blue());
                let middle = egui::pos2(
                    (b.left().value + b.right().value) / 2.,
                    height - (b.top().value + b.bottom().value) / 2.,
                );
                if id > 0
                    && id <= words.len()
                    && let Some(i) = printed.iter().position(|w| w.bounds.contains(middle))
                {
                    truth.insert((*page, i), id - 1);
                }
            }
        }
        // Uma página pintada que saiu diferente não prova nada.
        truth.retain(|&(page, i), id| {
            use crate::symbols::fold;
            let body: String = chars[words[*id].clone()].iter().collect();
            let body = source_words(&body)
                .into_iter()
                .map(|w| w.text)
                .collect::<String>();
            body.contains(&fold(&pages[page].1[i].text))
        });
        let line_of = |at: usize| chars[..at].iter().filter(|c| **c == '\n').count();
        if std::env::var_os("SYNC_KEEP").is_some_and(|n| *n == *name) {
            println!("  kept in {:?} {:?}", plain.keep(), painted.keep());
            println!(
                "  page 2 {:?}",
                pages.get(1).map(|p| &p.1[..12.min(p.1.len())])
            );
            return;
        }
        let mut score = [Score::default(), Score::default()];
        for (&(page, i), &id) in &truth {
            let printed = &pages[page].1;
            let started = std::time::Instant::now();
            let found = index.source_at(page, printed[i].bounds.center(), printed);
            slowest = slowest.max(started.elapsed().as_secs_f32() * 1000.);
            score[0].words += 1;
            if let Some((document, at)) = found
                && document.path == main
            {
                let wanted = &words[id];
                let is_exact = at.start <= wanted.start && wanted.end <= at.end;
                score[0].exact += usize::from(is_exact);
                score[0].line += usize::from(line_of(at.start) == line_of(words[id].start));
            }
            if std::env::var_os("SYNC_MISSES").is_some()
                && !index
                    .source_at(page, printed[i].bounds.center(), printed)
                    .is_some_and(|(_, at)| at.start <= words[id].start && words[id].end <= at.end)
            {
                let at = index
                    .source_at(page, printed[i].bounds.center(), printed)
                    .map(|f| f.1);
                println!(
                    "  miss p{page} {:?} wanted {:?} got {at:?}",
                    printed[i].text, words[id]
                );
            }
        }
        for (id, word) in words.iter().enumerate() {
            let shown: Vec<_> = truth
                .iter()
                .filter(|(_, t)| **t == id)
                .map(|(k, _)| *k)
                .collect();
            if shown.is_empty() {
                continue;
            }
            score[1].words += 1;
            let wanted = index.pages_for(&main, line_of(word.start));
            let read: Vec<_> = pages
                .iter()
                // Sem mapa, qualquer página pode tê-la.
                .filter(|p| wanted.is_empty() || wanted.contains(&p.0))
                .cloned()
                .collect();
            if let Some(found) = index.print_of(&main, word.start + 1, &read) {
                let bounds = |&(page, i): &(usize, usize)| (page, pages[page].1[i].bounds);
                let hit = shown
                    .iter()
                    .map(bounds)
                    .any(|(p, r)| p == found.page && r.contains(found.point));
                let near = shown
                    .iter()
                    .map(bounds)
                    .any(|(p, r)| p == found.page && (r.center().y - found.point.y).abs() < 6.);
                if !hit && std::env::var_os("SYNC_MISSES").is_some() {
                    let body: String = chars[word.clone()].iter().collect();
                    println!("  lost {body:?} p{} {:?}", found.page, found.point);
                }
                score[1].exact += usize::from(hit);
                score[1].line += usize::from(near);
            }
        }
        let [[a, b], [c, d]] = [score[0].percent(), score[1].percent()];
        println!(
            "{name:12} {:5} words  PDF to source {a:5.1}% exact {b:5.1}% line   source to PDF {c:5.1}% exact {d:5.1}% line",
            score[0].words
        );
        for (total, score) in total.iter_mut().zip(score) {
            total.words += score.words;
            total.exact += score.exact;
            total.line += score.line;
        }
    }
    println!(
        "TOTAL {:?} {:?} words {} slowest {slowest:.1} ms",
        total[0].percent(),
        total[1].percent(),
        total[0].words
    );
    assert!(total[0].words > 1000);
    assert!(total.iter().all(|score| score.percent()[0] >= 97.));
}

#[test]
#[ignore = "Requires pdfLaTeX with hyperref and Pdfium"]
fn hyperref_links_are_read_with_their_targets() {
    use super::selection::{LinkTarget, extract};
    let dir = tempfile::tempdir().unwrap();
    let text = r"\documentclass{article}\usepackage{hyperref}\begin{document}
See \ref{far} and \url{https://example.org/a%20b}. \newpage \vspace*{5cm}\section{Far}\label{far}
\end{document}";
    std::fs::write(dir.path().join("links.tex"), text).unwrap();
    assert!(compile(dir.path(), "links"));
    let file = dir.path().join("links.pdf");
    let pdf = pdfium().unwrap().load_pdf_from_file(&file, None).unwrap();
    let targets: Vec<_> = extract(&pdf, 0)
        .unwrap()
        .1
        .into_iter()
        .map(|l| l.target)
        .collect();
    let [LinkTarget::Page(far), LinkTarget::Web(address)] = &targets[..] else {
        panic!("{targets:?}");
    };
    assert_eq!(address, "https://example.org/a%20b");
    assert!(
        far.page == 1 && far.point.y > 200. && far.point.y < 500.,
        "{far:?}"
    );
}

#[test]
#[ignore = "Requires Typst and Pdfium"]
fn words_are_paired_without_any_map() {
    let folder = tempfile::tempdir().unwrap();
    let paragraph = "A maré sobe e a maré desce. A maré sobe de novo quando a lua passa.\n\n";
    let text = format!("= Marés\n{}Fim da _maré_ alta.", paragraph.repeat(60));
    let source = folder.path().join("a.typ");
    std::fs::write(&source, &text).unwrap();
    let done = Command::new("typst")
        .arg("compile")
        .arg(&source)
        .status()
        .unwrap();
    assert!(done.success());
    let pdf = pdfium()
        .unwrap()
        .load_pdf_from_file(&source.with_extension("pdf"), None)
        .unwrap();
    let index = Index::without_map([(source.clone(), text.clone())]);
    let words = words_of(&text, Format::Typst);
    let mut next = 0;
    let (mut right, mut all) = (0, 0);
    for page in 0..pdf.pages().len() as usize {
        let printed = read_words(&pdf, page);
        // Nada é gerado neste documento, então a ordem é a verdade.
        for word in printed.iter() {
            let found = index.source_at(page, word.bounds.center(), &printed);
            right += usize::from(found.is_some_and(|(_, at)| at == words[next].chars));
            next += 1;
            all += 1;
        }
    }
    println!("{right} of {all} words without a map");
    assert_eq!((all, right), (words.len(), words.len()));
}

/// Quanto custa cada parte de um salto num documento comprido:
/// `cargo test --release jump_speed -- --ignored --nocapture`
#[test]
#[ignore = "Requires pdfLaTeX, Typst and Pdfium"]
fn jump_speed() {
    use std::time::Instant;
    let folder = tempfile::tempdir().unwrap();
    let prose = "Os resultados mostram que o método funciona bem para cada caso. ".repeat(40);
    for format in [Format::Latex, Format::Typst] {
        let mut text = String::new();
        for number in 0..200 {
            let title = if format == Format::Latex {
                format!("\\section{{Seção {number}}}\n")
            } else {
                format!("= Seção {number}\n")
            };
            text += &format!("{title}{prose}\nO valor{number} fecha a seção.\n\n");
        }
        let source = if format == Format::Latex {
            let head = "\\documentclass{article}\n\\usepackage[T1]{fontenc}\n\\begin{document}\n";
            text = format!("{head}{text}\\end{{document}}\n");
            folder.path().join("long.tex")
        } else {
            folder.path().join("long2.typ")
        };
        std::fs::write(&source, &text).unwrap();
        assert!(compile_as(folder.path(), &source));
        let pdf = pdfium()
            .unwrap()
            .load_pdf_from_file(&source.with_extension("pdf"), None)
            .unwrap();
        let count = pdf.pages().len() as usize;
        let start = Instant::now();
        let index = if format == Format::Latex {
            Index::load(&source, None, None).unwrap()
        } else {
            Index::without_map([(source.clone(), text.clone())])
        };
        let load = start.elapsed();
        let position = text
            .find("valor150")
            .map(|at| text[..at].chars().count())
            .unwrap();
        let start = Instant::now();
        let mut pages = Vec::new();
        if format == Format::Latex {
            let line = text[..text.find("valor150").unwrap()].matches('\n').count();
            pages = index.pages_for(&source, line);
        }
        if pages.is_empty() {
            pages = (0..count).collect();
        }
        let printed: Vec<_> = pages.iter().map(|&p| (p, read_words(&pdf, p))).collect();
        let read = start.elapsed();
        let start = Instant::now();
        let target = index.print_of(&source, position + 1, &printed).unwrap();
        let there = start.elapsed();
        let words = read_words(&pdf, target.page);
        let start = Instant::now();
        let (_, back) = index.source_at(target.page, target.point, &words).unwrap();
        println!(
            "{}: {count} pages, {} words; map {load:.1?}, text of {} pages {read:.1?}, there {there:.1?}, back {:.1?}",
            format.name(),
            printed.iter().map(|(_, words)| words.len()).sum::<usize>(),
            pages.len(),
            start.elapsed(),
        );
        assert!(back.contains(&(position + 1)));
    }
}
