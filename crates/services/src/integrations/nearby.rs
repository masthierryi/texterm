//! Chooses what the inline suggestion reads around the cursor.
//!
//! The idea: who continues a text needs the text. The paragraph of the cursor always goes,
//! whatever it is; around it, only paragraphs of prose and titles, the nearest first. A
//! table or a formula far from the cursor takes the place of a paragraph and invites the
//! model to talk about it. In: the text and the cursor. Out: the text before and after.
use crate::{
    format::{Format, heading},
    latex::display_math,
};
use ropey::Rope;
use std::ops::Range;

/// The most lines of the paragraph of the cursor, before and after.
const BLOCK: (usize, usize) = (40, 20);
/// How far prose is looked for, in lines, and how much of it goes, in characters.
const REACH: (usize, usize) = (400, 100);
const SIZE: (usize, usize) = (3000, 900);

/// The environments of LaTeX that are not running text.
const APART: &[&str] = &[
    "table",
    "figure",
    "tabular",
    "tabularx",
    "longtable",
    "tblr",
    "tikzpicture",
    "lstlisting",
    "minted",
    "verbatim",
    "algorithm",
    "algorithmic",
];

pub fn before_and_after(rope: &Rope, cursor: usize, format: Format) -> (String, String) {
    let line = rope.char_to_line(cursor);
    let is_blank = |line: &usize| rope.line(*line).chars().all(char::is_whitespace);
    let first = (0..line)
        .rev()
        .take(BLOCK.0)
        .take_while(|line| !is_blank(line))
        .last()
        .unwrap_or(line);
    let last = (line + 1..rope.len_lines())
        .take(BLOCK.1)
        .take_while(|line| !is_blank(line))
        .last()
        .unwrap_or(line);
    let text = |range: Range<usize>| rope.slice(range).to_string();
    let mut before = text(rope.line_to_char(first)..cursor);
    let mut after = text(cursor..rope.line_to_char(last + 1));
    // A paragraph cut in the middle has nothing else before it.
    if first == 0 || is_blank(&(first - 1)) {
        let mut found = paragraphs(rope, first.saturating_sub(REACH.0)..first, format);
        found.reverse();
        for part in within(found, SIZE.0) {
            before = format!("{part}\n{before}");
        }
    }
    let next = last + 1;
    if next < rope.len_lines() && is_blank(&next) {
        let end = (next + REACH.1).min(rope.len_lines());
        for part in within(paragraphs(rope, next..end, format), SIZE.1) {
            after = format!("{after}\n{part}");
        }
    }
    (before, after)
}

/// The first ones, up to a size.
fn within(parts: Vec<String>, size: usize) -> impl Iterator<Item = String> {
    let mut left = size;
    parts.into_iter().map_while(move |part| {
        left = left.checked_sub(part.chars().count())?;
        Some(part)
    })
}

/// The paragraphs of prose and the titles of a stretch of lines.
pub(super) fn paragraphs(rope: &Rope, lines: Range<usize>, format: Format) -> Vec<String> {
    let mut found = Vec::new();
    let mut part = String::new();
    // The end of the environment that is being left out.
    let mut skipped: Option<String> = None;
    for line in lines {
        let text = rope.line(line).to_string();
        if format == Format::Latex && text.starts_with("\\begin{document}") {
            // What comes before is the preamble.
            found.clear();
            part.clear();
            continue;
        }
        let apart = text.trim_start().strip_prefix("\\begin{");
        let apart = apart.and_then(|rest| rest.split_once('}')).map(|at| at.0);
        let is_apart =
            |name: &&str| display_math(name) || APART.contains(&name.trim_end_matches('*'));
        if skipped.is_none()
            && let Some(name) = apart.filter(is_apart)
        {
            skipped = Some(format!("\\end{{{name}}}"));
            found.push(std::mem::take(&mut part));
        }
        if let Some(end) = &skipped {
            if text.contains(end.as_str()) {
                skipped = None;
            }
        } else if text.trim().is_empty() {
            found.push(std::mem::take(&mut part));
        } else {
            part += &text;
        }
    }
    found.push(part);
    found.retain(|part| is_prose(part, format));
    found
}

/// Whether most of a paragraph is words, or it is a title.
fn is_prose(text: &str, format: Format) -> bool {
    let start = text.trim_start();
    let is_title = heading(start, format).is_some()
        || format == Format::Latex
            && ["\\part", "\\chapter", "\\section", "\\sub"]
                .iter()
                .any(|name| start.starts_with(name));
    if is_title {
        return true;
    }
    let is_grid = match format {
        Format::Typst => ["#table", "#figure", "#image"]
            .iter()
            .any(|name| start.starts_with(name)),
        Format::Markdown => start.starts_with('|') || text.contains("|--") || text.contains("|:-"),
        _ => false,
    };
    let (_, words) = crate::spelling::prose(text, format);
    let letters: usize = words.iter().map(Range::len).sum();
    let all = text.chars().filter(|c| !c.is_whitespace()).count();
    !is_grid && letters > 0 && letters * 5 >= all * 3
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The `‸` is the cursor.
    fn around(text: &str, format: Format) -> (String, String) {
        let at = text.chars().position(|c| c == '‸').unwrap();
        before_and_after(&Rope::from_str(&text.replace('‸', "")), at, format)
    }

    #[test]
    fn far_tables_and_formulas_give_place_to_prose() {
        for (format, table, formula, title) in [
            (
                Format::Latex,
                "\\begin{table}\n  \\begin{tabular}{ll}\n    Belém & Soure \\\\\n\n    um & dois\n  \\end{tabular}\n\\end{table}",
                "\\[\n  E = mc^2\n\\]",
                "\\section{Maré}",
            ),
            (
                Format::Typst,
                "#figure(\n  table(columns: 2, [Belém], [Soure]),\n)",
                "$ E = m c^2 $",
                "= Maré",
            ),
            (
                Format::Markdown,
                "| Belém | Soure |\n|---|---|\n| um | dois |",
                "$$\nE = mc^2\n$$",
                "# Maré",
            ),
        ] {
            let prose = "A maré sobe 🙂 duas vezes por dia.";
            let text = format!(
                "{title}\n\n{prose}\n\n{table}\n\n{formula}\n\nDepois ela ‸desce.\n\n{table}\n\nO fim da ação.\n"
            );
            let (before, after) = around(&text, format);
            assert_eq!(before, format!("{title}\n\n{prose}\n\nDepois ela "));
            assert_eq!(after, "desce.\n\nO fim da ação.\n");
        }
    }

    #[test]
    fn the_block_of_the_cursor_goes_whatever_it_is() {
        let text = "Seja a energia.\n\n\\begin{equation}\n  E = m‸\n\\end{equation}\n";
        let (before, after) = around(text, Format::Latex);
        assert_eq!(before, "Seja a energia.\n\n\\begin{equation}\n  E = m");
        assert_eq!(after, "\n\\end{equation}\n");
        assert_eq!(around("‸", Format::Typst), Default::default());
        // The preamble is not prose.
        let text = "\\documentclass{article}\n\nUm texto.\n\\begin{document}\n\nOi ‸";
        assert_eq!(around(text, Format::Latex).0, "Oi ");
    }

    #[test]
    fn a_long_text_is_cut_by_whole_paragraphs() {
        let text = "Uma frase de ação bem comum.\n\n".repeat(300) + "Aqui ‸";
        let (before, _) = around(&text, Format::Markdown);
        assert!(before.starts_with("Uma frase") && before.ends_with("comum.\n\nAqui "));
        assert!((2900..3300).contains(&before.chars().count()));
    }
}
