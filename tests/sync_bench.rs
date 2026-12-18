//! Run with cargo test --test sync_bench -- --ignored --nocapture.
//! Exact is conditional on answers. Coverage, wrong-word FP and correct line
//! use all resolved probes (including abstentions). A missing stale flag is
//! counted on stale answers. Timing covers only SyncEngineMode::resolve.
#[path = "sync_bench/corpus.rs"]
mod corpus;
#[path = "sync_bench/oracle.rs"]
mod oracle;

use corpus::*;
use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::PathBuf,
    process::Command,
};

const CATEGORIES: [&str; 4] = [
    "clean_prose",
    "hard_prose",
    "hard_non_prose",
    "stale_remapped",
];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Gates {
    enforce: bool,
    clean_prose: Prose,
    hard_prose: Prose,
    hard_non_prose: NonProse,
    stale_remapped: Stale,
    latency: Latency,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Prose {
    exact: f64,
    coverage: f64,
    max_fp: f64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NonProse {
    max_fp: f64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Stale {
    line_or_better: f64,
    coverage: f64,
    missing_stale_flag: f64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Latency {
    p95_ms: f64,
    hard_cap_ms: f64,
}

fn gates() -> Gates {
    toml::from_str(include_str!("sync_gates.toml")).unwrap()
}

#[derive(Debug)]
struct Gold {
    file: PathBuf,
    line: usize,
    start: usize,
    end: usize,
    errors: bool,
}

// The hand labels specify a literal source spelling and a one-based occurrence.
// Derive LF scalar boundaries independently of SyncTeX and the engine.
fn span(raw: &str, token: &str, nth: usize) -> (usize, usize, usize) {
    assert!(nth > 0 && !token.is_empty());
    let source = raw
        .trim_start_matches('\u{feff}')
        .replace("\r\n", "\n")
        .replace('\r', "\n");
    let mut parts = source.split(token);
    let width = token.chars().count();
    let mut start = 0;
    for i in 0..nth {
        start += parts.next().unwrap().chars().count();
        if i != 0 {
            start += width;
        }
    }
    assert!(parts.next().is_some(), "missing {token} occurrence {nth}");
    let line = source.chars().take(start).filter(|c| *c == '\n').count();
    (line, start, start + width)
}

fn gold(split: &str, fixture: &Fixture, probe: &Probe) -> Gold {
    let file = PathBuf::from(probe.file.as_ref().unwrap_or(&fixture.main));
    let raw = fs::read_to_string(root(split).join(&file)).unwrap();
    let (line, start, end) = span(&probe.edited(&raw), &probe.source, probe.nth.unwrap_or(1));
    Gold {
        file,
        line,
        start,
        end,
        errors: fixture.errors,
    }
}

#[derive(Default, Debug)]
struct Scores {
    times: Vec<f64>,
    answered: usize,
    exact: usize,
    fp: usize,
    line: usize,
    missing: usize,
}

impl Scores {
    fn record(&mut self, category: &str, gold: &Gold, hit: Option<&Hit>, ms: f64) -> bool {
        self.times.push(ms);
        let Some(h) = hit else {
            return category == "hard_non_prose" && !gold.errors;
        };
        self.answered += 1;
        let line = h.file == gold.file && h.line == gold.line;
        let exact = line && h.word && h.start == gold.start && h.end == gold.end;
        // Legacy emits confidence 0 for everything. Treat a committed word
        // selection as a claim. A fragment of the right word loses exactness
        // but is not a jump to a different word.
        let fp = h.word && (!line || h.end <= gold.start || h.start >= gold.end);
        let stale = category == "stale_remapped";
        self.exact += usize::from(exact);
        self.line += usize::from(line);
        self.fp += usize::from(fp);
        self.missing += usize::from(stale && !h.stale);
        h.errors == gold.errors
            && h.stale == stale
            && !fp
            && match category {
                "hard_non_prose" | "stale_remapped" => line,
                _ => exact,
            }
    }

    fn report(&mut self, split: &str, category: &str, gates: &Gates) -> bool {
        let n = self.times.len();
        if n == 0 {
            println!("{split:9} {category:15}   0   -- no measurements --");
            return false;
        }
        self.times.sort_by(f64::total_cmp);
        let pct = |p: usize| self.times[(n * p).div_ceil(100) - 1];
        let (p50, p95, max) = (pct(50), pct(95), pct(100));
        let rate = |v: usize| v as f64 / n as f64;
        let exact = self.exact as f64 / self.answered.max(1) as f64;
        let (coverage, fp, line) = (rate(self.answered), rate(self.fp), rate(self.line));
        let missing = self.missing as f64 / self.answered.max(1) as f64;
        let prose = |g: &Prose| exact >= g.exact && coverage >= g.coverage && fp <= g.max_fp;
        let accuracy = match category {
            "clean_prose" => prose(&gates.clean_prose),
            "hard_prose" => prose(&gates.hard_prose),
            "hard_non_prose" => fp <= gates.hard_non_prose.max_fp,
            "stale_remapped" => {
                line >= gates.stale_remapped.line_or_better
                    && coverage >= gates.stale_remapped.coverage
                    && missing == gates.stale_remapped.missing_stale_flag
            }
            _ => unreachable!(),
        };
        let latency = p95 <= gates.latency.p95_ms && max <= gates.latency.hard_cap_ms;
        let verdict = |ok| if ok { "PASS" } else { "FAIL" };
        let exact = if self.answered == 0 {
            "n/a".into()
        } else {
            format!("{exact:.4}")
        };
        println!(
            "{split:9} {category:15} {n:3} {exact:>6} {coverage:.4} {fp:.4} {line:.4} {missing:.4} {p50:7.3} {p95:7.3} {max:7.3} {} {}",
            verdict(accuracy),
            verdict(latency)
        );
        accuracy && latency
    }
}

#[test]
fn labels_and_splits_are_valid() {
    let _ = gates();
    let mut documents = BTreeSet::new();
    let mut count = 1; // viewer disabled
    for split in SPLITS {
        let mut categories = BTreeSet::new();
        let mut ids = BTreeSet::new();
        let mut layouts = BTreeSet::new();
        for fixture in fixtures(split) {
            let raw = fs::read_to_string(root(split).join(&fixture.main)).unwrap();
            assert!(
                documents.insert(raw.replace("\r\n", "\n")),
                "duplicate fixture"
            );
            if fixture.main == "crlf.tex" {
                assert!(raw.contains("\r\n"));
            }
            if fixture.main == "long.tex" {
                assert!(raw.lines().any(|l| l.chars().count() > 3000));
            }
            if fixture.main == "hyphens.tex" {
                assert!(raw.contains('\u{ad}') && raw.contains(r"\u00AD") && raw.contains(r"\-"));
            }
            for probe in &fixture.probes {
                let expected = gold(split, &fixture, probe);
                assert_eq!(
                    probe.category == "stale_remapped",
                    probe.insert + probe.remove > 0
                );
                if probe.insert > 0 {
                    let (old, _, _) = span(&raw, &probe.source, probe.nth.unwrap_or(1));
                    assert_eq!(old + probe.insert, expected.line + probe.remove);
                }
                assert!(!probe.click.as_ref().is_some_and(String::is_empty));
                assert!(ids.insert(probe.id.clone()));
                categories.insert(probe.category.clone());
                layouts.insert(probe.continuous);
                count += 1;
            }
        }
        assert_eq!(categories, CATEGORIES.map(String::from).into());
        if split == "dev" {
            assert_eq!(layouts.len(), 2);
        }
    }
    println!(
        "Host probes: executed=0 passed=0 failed=0 ignored={count} skipped=0 (run --ignored --nocapture)"
    );
}

#[test]
fn scalar_offsets_and_occurrences() {
    assert_eq!(span("\u{feff}ç ã é 😀\r\nç ã é 😀", "😀", 2), (1, 14, 15));
    assert_eq!(span("alfa beta alfa", "alfa", 2), (0, 10, 14));
}

#[test]
fn abstentions_fragments_wrong_files_and_missing_flags() {
    let gold = Gold {
        file: "sub.tex".into(),
        line: 4,
        start: 42,
        end: 49,
        errors: false,
    };
    let mut h = Hit {
        file: gold.file.clone(),
        line: 4,
        start: 42,
        end: 49,
        word: true,
        stale: false,
        errors: false,
    };
    let mut s = Scores::default();
    assert!(s.record("hard_prose", &gold, Some(&h), 1.));
    assert!(s.record("hard_non_prose", &gold, None, 2.));
    assert!(!s.record("stale_remapped", &gold, Some(&h), 3.));
    h.end = 44;
    assert!(!s.record("hard_prose", &gold, Some(&h), 4.));
    h.file = "main.tex".into();
    assert!(!s.record("hard_prose", &gold, Some(&h), 5.));
    assert_eq!(
        (s.answered, s.exact, s.fp, s.line, s.missing),
        (4, 2, 1, 3, 1)
    );
}

#[test]
fn gates_use_answered_exact_all_probe_coverage_and_tail_latency() {
    let mut limits = gates();
    // Synthetic limits isolate the boundary conditions from the owner file.
    limits.clean_prose = Prose {
        exact: 1.0,
        coverage: 0.9,
        max_fp: 0.0,
    };
    limits.latency = Latency {
        p95_ms: 19.0,
        hard_cap_ms: 20.0,
    };
    let mut s = Scores {
        times: (1..=20).rev().map(f64::from).collect(),
        answered: 18,
        exact: 18,
        line: 18,
        ..Default::default()
    };
    assert!(s.report("sample", "clean_prose", &limits));
    s.times[19] = 21.0;
    assert!(!s.report("sample", "clean_prose", &limits));
    s.times[19] = 20.0;
    s.times[18] = 20.0;
    assert!(!s.report("sample", "clean_prose", &limits));
    s.times[18] = 19.0;
    s.answered -= 1;
    s.exact -= 1;
    assert!(!s.report("sample", "clean_prose", &limits));
}

// The binary has no library target. Run exactly the private test adapter and
// the existing disabled-viewer regression. No CLI or release code is added.
#[test]
#[ignore = "Requires pdflatex and PDFium"]
fn legacy_baseline() {
    const DISABLED: &str = "app::tests::disabled_modules_stay_unloaded_until_restart";
    let mut cmd = Command::new(env!("CARGO"));
    cmd.args([
        "test",
        "--locked",
        "--bin",
        "texterm",
        "--",
        "--include-ignored",
        "--nocapture",
        "--test-threads=1",
        "--exact",
        "pdf_viewer::selection::sync_bench::legacy",
        DISABLED,
    ]);
    let local = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join(pdfium_render::prelude::Pdfium::pdfium_platform_library_name());
    if std::env::var_os("TEXTERM_PDFIUM_PATH").is_none() && local.is_file() {
        cmd.env("TEXTERM_PDFIUM_PATH", local);
    }
    let output = cmd.output().expect("run private test adapter");
    let stdout = String::from_utf8_lossy(&output.stdout);
    if !output.status.success() {
        eprintln!("{stdout}\n{}", String::from_utf8_lossy(&output.stderr));
    }
    let mut runs = BTreeMap::new();
    for json in stdout
        .lines()
        .filter_map(|l| l.split_once("SYNC_RESULT ").map(|(_, s)| s))
    {
        let (split, id, run): (String, String, Run) = serde_json::from_str(json).unwrap();
        assert!(runs.insert((split, id), run).is_none());
    }
    let disabled = stdout.contains(&format!("test {DISABLED} ... ok"));
    let gates = gates();
    let mut passed = usize::from(disabled);
    let mut failed = Vec::new();
    let mut skipped = 0;
    let mut host_errors = Vec::new();
    if !disabled {
        failed.push("dev/viewer-disabled".to_string());
    }
    let mut green = true;
    println!("Legacy (enforce={})", gates.enforce);
    println!(
        "split     category          n  exact  cover     FP   line   miss  p50_ms  p95_ms  max_ms gate time"
    );
    for split in SPLITS {
        let mut rows = BTreeMap::<String, Scores>::new();
        for fixture in fixtures(split) {
            for probe in &fixture.probes {
                let id = format!("{split}/{}", probe.id);
                let expected = gold(split, &fixture, probe);
                match runs.remove(&(split.to_owned(), probe.id.clone())) {
                    Some(Run::Skipped(reason)) => {
                        skipped += 1;
                        println!("SKIP {id}: {reason}");
                    }
                    Some(Run::Resolved { ms, hit }) => {
                        if rows.entry(probe.category.clone()).or_default().record(
                            &probe.category,
                            &expected,
                            hit.as_ref(),
                            ms,
                        ) {
                            passed += 1;
                        } else {
                            failed.push(format!("{id}: expected {expected:?}, got {hit:?}"));
                        }
                    }
                    other => {
                        skipped += 1;
                        host_errors.push(format!("{id}: host failure {other:?}"));
                    }
                }
            }
        }
        for category in CATEGORIES {
            green &= rows
                .entry(category.into())
                .or_default()
                .report(split, category, &gates);
        }
    }
    println!(
        "dev/viewer-disabled (safety only): {}",
        if disabled { "PASS" } else { "FAIL" }
    );
    for error in &host_errors {
        println!("SKIP {error}");
    }
    println!("Legacy red-first failures:");
    for failure in &failed {
        println!("FAIL {failure}");
    }
    println!(
        "Legacy probes: executed={} passed={passed} failed={} ignored=0 skipped={skipped}",
        passed + failed.len(),
        failed.len()
    );
    assert!(
        output.status.success() && disabled && host_errors.is_empty() && runs.is_empty(),
        "incomplete or invalid benchmark host output"
    );
    assert!(
        !gates.enforce || (green && skipped == 0),
        "owner gates failed"
    );
}
