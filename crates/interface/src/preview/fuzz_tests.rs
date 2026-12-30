//! Exercises document parsers with reproducible, malformed input.
//!
//! A seeded generator mutates small LaTeX, Markdown and BibTeX samples at character
//! boundaries. Each case checks source ranges and incremental parsing. Failures report
//! the seed and input.
use super::parser::Parser;
use crate::{bibtex, format::Format};
use ropey::Rope;
use std::panic::{AssertUnwindSafe, catch_unwind};

const SAMPLES: &[&str] = &[
    r"\documentclass{article}
\begin{document}
\section{ç ã é 😀}
\begin{align} x &= \frac{1}{2} \label{eq:x} \end{align}
\end{document}",
    "# Título 😀\n\n**Texto** com [link](a) e $x$.\n\n- item\n- [x] tarefa\n",
    "@article{key, title={Nested {text}}, author=\"A\", year=2025}\n",
    r"\begin{tabular}{ll}\hline a & b \\ \cline{1-2}\end{tabular}",
];

const INSERTS: &[&str] = &[
    "{",
    "}",
    "[",
    "]",
    "\\",
    "$",
    "%",
    "\n",
    "\r\n",
    "\"",
    "@",
    ",",
    "ç",
    "ã",
    "é",
    "😀",
    "\0",
    "\u{2028}",
    r"\begin{",
    r"\end{",
    "**",
    "99999999999999999999",
];

fn random(state: &mut u64, limit: usize) -> usize {
    *state ^= *state << 13;
    *state ^= *state >> 7;
    *state ^= *state << 17;
    (*state >> 32) as usize % limit
}

fn mutate(state: &mut u64) -> String {
    let mut chars: Vec<char> = SAMPLES[random(state, SAMPLES.len())].chars().collect();
    for _ in 0..=random(state, 8) {
        let at = random(state, chars.len() + 1);
        match random(state, 3) {
            0 if at < chars.len() => {
                chars.remove(at);
            }
            1 if at < chars.len() => {
                chars[at] = INSERTS[random(state, INSERTS.len())]
                    .chars()
                    .next()
                    .unwrap();
            }
            _ => {
                let insert = INSERTS[random(state, INSERTS.len())];
                chars.splice(at..at, insert.chars());
            }
        }
    }
    chars.into_iter().collect()
}

fn check(source: &str, parsers: &mut [Parser; 2]) {
    let mut end = 0;
    for entry in bibtex::parse(source) {
        assert!(entry.span.start >= end);
        assert!(source.get(entry.span.clone()).is_some());
        end = entry.span.end;
    }
    let _ = bibtex::format(source);
    let rope = Rope::from_str(source);
    for (parser, format) in parsers.iter_mut().zip([Format::Latex, Format::Markdown]) {
        parser.set_format(format);
        let ranges: Vec<_> = parser
            .parse(&rope)
            .iter()
            .map(|block| (block.start_line, block.end_line))
            .collect();
        assert!(
            ranges
                .iter()
                .all(|&(start, end)| start <= end && end < rope.len_lines())
        );
        assert!(ranges.windows(2).all(|pair| pair[0].1 < pair[1].0));
        let mut fresh = Parser::default();
        fresh.set_format(format);
        let expected: Vec<_> = fresh
            .parse(&rope)
            .iter()
            .map(|block| (block.start_line, block.end_line))
            .collect();
        assert_eq!(ranges, expected);
    }
}

fn run(seeds: std::ops::RangeInclusive<u64>, cases: usize) {
    for seed in seeds {
        let mut state = seed;
        let mut parsers = [Parser::default(), Parser::default()];
        for case in 0..cases {
            let source = mutate(&mut state);
            if catch_unwind(AssertUnwindSafe(|| check(&source, &mut parsers))).is_err() {
                panic!("parser fuzz failed at seed {seed}, case {case}, input {source:?}");
            }
        }
    }
}

#[test]
fn parser_fuzz() {
    run(1..=4, 128);
}

#[test]
#[ignore = "run explicitly for a longer parser fuzz session"]
fn parser_fuzz_extended() {
    run(1..=128, 1000);
}
