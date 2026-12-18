//! Offline only. Run with 'cargo test --test sync_bench -- --ignored --nocapture'.
//! Review inputs before running: this also discovers unlabelled .tex projects.
//! The printed temporary output directory contains maps, labels and report.
#[path = "oracle_pdf.rs"]
mod pdf;
#[path = "rewrite.rs"]
mod rewrite;
#[path = "oracle_view.rs"]
mod view;

use super::{Fixture, SPLITS, fixtures, root, span};
use pdfium_render::prelude::Pdfium;
use rewrite::Shadow;
use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    ops::Range,
    path::{Path, PathBuf},
    process::Command,
};
use unicode_normalization::UnicodeNormalization;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
type Sources = BTreeMap<PathBuf, Shadow>;
type Labels = BTreeMap<(usize, usize), (PathBuf, Range<usize>)>;

fn word_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '\'' | '’' | '-')
}

// Manual gold is scored by the benchmark only, never by shadow compilation.
const MANUAL: &str = "manual";

fn collect(base: &Path, dir: &Path, files: &mut Vec<PathBuf>) -> Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path == base.join(MANUAL) {
            continue;
        }
        let kind = entry.file_type()?;
        if kind.is_dir() {
            collect(base, &path, files)?;
        } else if kind.is_file() {
            files.push(path.strip_prefix(base)?.to_owned());
        }
    }
    Ok(())
}

fn prepare(split: &str, output: &Path) -> Result<(Vec<Fixture>, Vec<PathBuf>, Sources)> {
    let base = root(split);
    let mut files = vec![];
    collect(&base, &base, &mut files)?;
    let mut cases = fixtures(split);
    cases.retain(|case| !Path::new(&case.main).starts_with(MANUAL));
    let mut sources = Sources::new();
    for path in &files {
        if path.extension().is_some_and(|s| s == "tex") {
            let raw = fs::read_to_string(base.join(path))?;
            sources.insert(path.clone(), rewrite::rewrite(&raw));
            if !cases
                .iter()
                .flat_map(Fixture::inputs)
                .any(|input| Path::new(input) == path)
            {
                cases.push(Fixture {
                    main: path.to_str().ok_or("non-UTF8 filename")?.replace('\\', "/"),
                    probes: vec![],
                    errors: false,
                });
            }
        }
    }
    cases.sort_by(|a, b| a.main.cmp(&b.main));
    serde_json::to_writer(
        fs::File::create(output.join(format!("{split}-lines.json")))?,
        &sources,
    )?;
    Ok((cases, files, sources))
}

#[test]
fn manual_gold_stays_out_of_shadow_compilation() -> Result<()> {
    let deck = "manual/borracha_beamer.tex";
    assert!(fixtures("held_out").iter().any(|case| case.main == deck));
    let output = tempfile::tempdir()?;
    let (cases, files, sources) = prepare("held_out", output.path())?;
    assert!(!cases.iter().any(|case| case.main == deck));
    assert!(!files.contains(&PathBuf::from(deck)));
    assert!(!sources.contains_key(Path::new(deck)));
    Ok(())
}

struct Batch<'a> {
    pdfium: &'a Pdfium,
    split: &'a str,
    engine: &'a str,
    cache: &'a Path,
    files: &'a [PathBuf],
    sources: &'a Sources,
}

impl Batch<'_> {
    fn compile(&self, case: &Fixture, dir: &Path, shadow: bool) -> Result<PathBuf> {
        let main = dir.join(&case.main);
        for file in self.files {
            let dest = dir.join(file);
            if dest == main.with_extension("pdf")
                || dest == main.with_extension("synctex")
                || dest == main.with_extension("synctex.gz")
            {
                continue;
            }
            fs::create_dir_all(dest.parent().unwrap())?;
            if shadow && let Some(source) = self.sources.get(file) {
                fs::write(dest, &source.text)?;
            } else {
                fs::copy(root(self.split).join(file), dest)?;
            }
        }
        let cwd = main.parent().unwrap();
        let mut cmd = Command::new(self.engine);
        // LuaTeX in restricted mode needs a relative writable font cache.
        // Reuse it across compilations without sharing any .aux or .pdf.
        let cache = cwd.join(".oracle-cache");
        if self.engine == "lualatex" {
            fs::rename(self.cache, &cache)?;
            cmd.env("TEXMFCACHE", "./.oracle-cache");
        }
        let result = cmd
            .current_dir(cwd)
            .args([
                "-no-shell-escape",
                "-interaction=nonstopmode",
                "-synctex=-1",
            ])
            .arg(format!("./{}", main.file_name().unwrap().to_string_lossy()))
            .output();
        if self.engine == "lualatex" {
            fs::rename(cache, self.cache)?;
        }
        let result = result?;
        let log = String::from_utf8_lossy(&result.stdout);
        let errors: Vec<_> = log.lines().filter(|l| l.starts_with('!')).collect();
        let expected = if case.errors {
            !result.status.success()
                && errors.len() == 1
                && errors[0].contains("Undefined control sequence")
        } else {
            result.status.success()
        };
        let pdf = main.with_extension("pdf");
        if !expected || !pdf.is_file() || !main.with_extension("synctex").is_file() {
            return Err(format!(
                "{} errors={errors:?} pdf={} synctex={} {}",
                result.status,
                pdf.is_file(),
                main.with_extension("synctex").is_file(),
                String::from_utf8_lossy(&result.stderr)
            )
            .into());
        }
        Ok(pdf)
    }

    fn run(&self, case: &Fixture) -> Result<(Vec<pdf::Page>, Labels)> {
        let work = tempfile::tempdir()?;
        let original = self.compile(case, &work.path().join("original"), false);
        let base = work.path().join("shadow");
        let copy = self.compile(case, &base, true);
        let original = original.map_err(|e| format!("original: {e}"))?;
        let copy = copy.map_err(|e| format!("shadow: {e}"))?;
        let pages = pdf::read(self.pdfium, &original)?;
        pdf::equivalent(&pages, &pdf::read(self.pdfium, &copy)?)?;
        let raw = fs::read_to_string(copy.with_extension("synctex"))?;
        let stops = view::witnesses(&raw, copy.parent().unwrap(), &base)?;
        let mut claims = BTreeMap::new();
        for ((file, line), positions) in stops {
            let [stop] = positions.as_slice() else {
                continue;
            };
            let Some(Some((range, spelling))) = self
                .sources
                .get(&file)
                .and_then(|s| s.candidates.get(line.wrapping_sub(1)))
            else {
                continue;
            };
            let Some(page) = pages.get(stop.page.wrapping_sub(1)) else {
                continue;
            };
            let Some(area) = view::view(&copy, &base.join(&file), line, *stop)? else {
                continue;
            };
            let Some(i) = view::project(page, area) else {
                continue;
            };
            // Spelling can veto an overlap, never choose or disambiguate one.
            if !spelling.nfkc().eq(page.words[i].0.chars()) {
                continue;
            }
            claims
                .entry((stop.page, i))
                .and_modify(|slot| *slot = None)
                .or_insert(Some((file, range.clone())));
        }
        let labels = claims
            .into_iter()
            .filter_map(|(k, v)| v.map(|label| (k, label)))
            .collect();
        Ok((pages, labels))
    }
}

#[derive(Default)]
struct Agreement {
    total: usize,
    matched: usize,
    wrong: usize,
}

fn compare(
    split: &str,
    case: &Fixture,
    pages: &[pdf::Page],
    labels: &Labels,
    stats: &mut Agreement,
    report: &mut String,
) -> Result<()> {
    for probe in &case.probes {
        let click: String = probe
            .click
            .as_ref()
            .unwrap_or(&probe.source)
            .nfkc()
            .collect();
        let nth = probe.nth.unwrap_or(1);
        let found = pages
            .iter()
            .enumerate()
            .flat_map(|(p, page)| {
                page.words
                    .iter()
                    .enumerate()
                    .map(move |(i, (s, _))| ((p + 1, i), s))
            })
            .filter(|(_, s)| **s == click)
            .nth(nth - 1);
        let Some((key, _)) = found else { continue };
        let Some(actual) = labels.get(&key) else {
            continue;
        };
        // Labels are for the original compilation, before stale buffer edits.
        let file = PathBuf::from(probe.file.as_ref().unwrap_or(&case.main));
        let source = fs::read_to_string(root(split).join(&file))?;
        let (_, start, end) = span(&source, &probe.source, nth);
        if actual == &(file.clone(), start..end) {
            stats.matched += 1;
        } else {
            stats.wrong += 1;
            report.push_str(&format!("DISAGREE {} page {} word {} {click:?} expected {file:?} {start}..{end}, got {actual:?}\n",probe.id,key.0,key.1+1));
        }
    }
    Ok(())
}

fn percent(n: usize, d: usize) -> String {
    if d == 0 {
        "n/a".into()
    } else {
        format!("{:.2}%", 100. * n as f64 / d as f64)
    }
}

#[test]
#[ignore = "Offline shadow compilation requires reviewed fixtures, TeX Live, synctex and PDFium"]
fn shadow_oracle() -> Result<()> {
    let pdfium = pdf::bind()?;
    let output = tempfile::Builder::new()
        .prefix("texterm-oracle-")
        .tempdir()?
        .keep();
    println!("Oracle output {}", output.display());
    let mut json = std::io::BufWriter::new(fs::File::create(output.join("labels.jsonl"))?);
    let cache = tempfile::tempdir()?;
    let mut report = String::new();
    let mut table =
        String::from("Gold engine split exact/overlap agreement disagreements skipped total\n");
    let (mut passed, mut rejected, mut skipped) = (0, 0, 0);
    let mut total = Agreement::default();
    for split in SPLITS {
        let (cases, files, sources) = prepare(split, &output)?;
        for engine in ["pdflatex", "xelatex", "lualatex"] {
            let batch = Batch {
                pdfium: &pdfium,
                split,
                engine,
                cache: cache.path(),
                files: &files,
                sources: &sources,
            };
            let mut stats = Agreement::default();
            let available = Command::new(engine)
                .arg("--version")
                .output()
                .is_ok_and(|r| r.status.success());
            for case in &cases {
                stats.total += case.probes.len();
                let id = format!("{engine} {split}/{}", case.main);
                if !available {
                    skipped += 1;
                    report.push_str(&format!("SKIP {id} engine unavailable\n"));
                    continue;
                }
                let (pages, labels) = match batch.run(case) {
                    Ok(pair) => pair,
                    Err(e) => {
                        rejected += 1;
                        report.push_str(&format!("REJECT {id} drops=n/a {e}\n"));
                        continue;
                    }
                };
                passed += 1;
                let words: usize = pages.iter().map(|p| p.words.len()).sum();
                let dropped = words - labels.len();
                report.push_str(&format!(
                    "PASS {id} labels={} dropped={dropped}/{words} {}\n",
                    labels.len(),
                    percent(dropped, words)
                ));
                for (&(page, i), (file, range)) in &labels {
                    let (word, r) = &pages[page - 1].words[i];
                    serde_json::to_writer(
                        &mut json,
                        &serde_json::json!({
                            "split":split, "engine":engine, "main":case.main, "page":page,
                            "word":word, "box_pt":[r.left(),r.top(),r.right(),r.bottom()],
                            "orig_file":file, "orig_char_start":range.start, "orig_char_end":range.end
                        }),
                    )?;
                    writeln!(json)?;
                }
                compare(split, case, &pages, &labels, &mut stats, &mut report)?;
            }
            let overlap = stats.matched + stats.wrong;
            table.push_str(&format!(
                "Gold {engine} {split} {}/{overlap} {} {} {} {}\n",
                stats.matched,
                percent(stats.matched, overlap),
                stats.wrong,
                stats.total - overlap,
                stats.total
            ));
            total.total += stats.total;
            total.matched += stats.matched;
            total.wrong += stats.wrong;
        }
    }
    json.flush()?;
    let overlap = total.matched + total.wrong;
    report.push_str(&table);
    report.push_str(&format!(
        "Gold all all {}/{overlap} {} {} {} {}\n",
        total.matched,
        percent(total.matched, overlap),
        total.wrong,
        total.total - overlap,
        total.total
    ));
    report.push_str(&format!(
        "Oracle fixtures passed={passed} failed={rejected} ignored=0 skipped={skipped}\n"
    ));
    print!("{report}");
    fs::write(output.join("report.txt"), report)?;
    assert!(
        overlap > 0,
        "no gold overlap, oracle validation unavailable"
    );
    Ok(())
}
