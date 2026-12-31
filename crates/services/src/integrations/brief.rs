//! What the whole document is about, in few words, for the inline suggestion.
//!
//! The idea: far from the cursor, the model only needs the subject and the names. The
//! program gathers them by itself, without asking a model: the titles, the first paragraph
//! and the names that repeat. Each part has a limit, so a thesis costs the same as an
//! article. It is made with the survey of the project, in the background, and serves
//! every suggestion until the next one. In: the survey and a function that reads a file.
//! Out: the text, for the files of that document.
use super::nearby::paragraphs;
use crate::{files::paths::same_source, format::Format, spelling::prose, survey::Survey};
use ropey::Rope;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

/// The most characters of the titles, of the first paragraph and of the names.
const TITLES: usize = 1200;
const OPENING: usize = 500;
const NAMES: usize = 300;
/// A name used less than this says little about the document.
const REPEATED: usize = 3;
/// A paragraph with fewer words is a title, an author or a date.
const WORDS: usize = 15;

#[derive(Default)]
pub struct Brief {
    files: Vec<PathBuf>,
    text: String,
}

impl Brief {
    pub fn of(survey: &Survey, read: &dyn Fn(&Path) -> Option<String>) -> Self {
        let mut opening = None;
        let mut names = Vec::new();
        for path in &survey.files {
            let Some(text) = read(path) else { continue };
            let format = Format::by_name(path);
            opening = opening.or_else(|| first_paragraph(&text, format));
            names.extend(names_of(&text, format));
        }
        let parts = [
            ("Titles", titles(survey)),
            ("First paragraph", opening.unwrap_or_default()),
            ("Names", most_used(names)),
        ];
        let parts = parts.iter().filter(|(_, text)| !text.is_empty());
        let parts: Vec<_> = parts
            .map(|(name, text)| format!("{name}:\n{text}"))
            .collect();
        Self {
            files: survey.files.clone(),
            text: parts.join("\n\n"),
        }
    }

    /// Empty for a file of another document.
    pub fn about(&self, path: Option<&Path>) -> &str {
        let is_own = path.is_some_and(|path| self.files.iter().any(|own| same_source(own, path)));
        if is_own { &self.text } else { "" }
    }
}

/// All the levels that fit. When not even the first one does, its beginning.
fn titles(survey: &Survey) -> String {
    let mut depths: Vec<_> = survey.outline.iter().map(|title| title.depth).collect();
    depths.sort_unstable();
    depths.dedup();
    let first = depths.first().copied().unwrap_or(0);
    let upto = |depth: usize| {
        let shown = survey.outline.iter().filter(|title| title.depth <= depth);
        let lines = shown.map(|t| format!("{}- {}", "  ".repeat(t.depth - first), t.title));
        lines.collect::<Vec<_>>().join("\n")
    };
    let mut all = depths.iter().rev().map(|depth| upto(*depth));
    let fits = all.find(|text| text.chars().count() <= TITLES);
    fits.unwrap_or_else(|| cut(&upto(first), TITLES, '\n'))
}

fn first_paragraph(text: &str, format: Format) -> Option<String> {
    let rope = Rope::from_str(text);
    let mut all = paragraphs(&rope, 0..rope.len_lines(), format).into_iter();
    let found = all.find(|part| prose(part, format).1.len() >= WORDS)?;
    Some(cut(found.trim(), OPENING, ' '))
}

/// The words with a capital letter that do not begin a sentence.
fn names_of(text: &str, format: Format) -> Vec<String> {
    let (chars, words) = prose(text, format);
    let is_inside = |start: usize| {
        let before = chars[..start]
            .iter()
            .rev()
            .find(|c| !matches!(c, ' ' | '('));
        before.is_some_and(|c| c.is_alphanumeric() || matches!(c, ',' | ';'))
    };
    let names = words.into_iter().filter(|word| {
        word.len() > 1
            && chars[word.clone()].iter().any(|c| c.is_uppercase())
            && is_inside(word.start)
    });
    names.map(|word| chars[word].iter().collect()).collect()
}

fn most_used(names: Vec<String>) -> String {
    let mut counts: HashMap<String, (usize, usize)> = HashMap::new();
    for (at, name) in names.into_iter().enumerate() {
        counts.entry(name).or_insert((0, at)).0 += 1;
    }
    let mut names: Vec<_> = counts
        .into_iter()
        .filter(|(_, (n, _))| *n >= REPEATED)
        .collect();
    names.sort_by_key(|(_, (count, at))| (std::cmp::Reverse(*count), *at));
    let names: Vec<_> = names.into_iter().map(|(name, _)| name).collect();
    cut(&names.join(", "), NAMES, ',')
}

/// The beginning of a text, up to the last `end` that fits.
fn cut(text: &str, size: usize, end: char) -> String {
    let Some((limit, _)) = text.char_indices().nth(size) else {
        return text.to_owned();
    };
    let start = &text[..limit];
    start[..start.rfind(end).unwrap_or(limit)].to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::survey::survey;

    fn brief(main: &str, files: &[(&str, String)]) -> Brief {
        // The survey only follows files that exist.
        let root = tempfile::tempdir().unwrap();
        for (name, text) in files {
            std::fs::write(root.path().join(name), text).unwrap();
        }
        let read = |path: &Path| std::fs::read_to_string(path).ok();
        let mut brief = Brief::of(&survey(&root.path().join(main), &read), &read);
        for file in &mut brief.files {
            *file = file.file_name().unwrap().into();
        }
        brief
    }

    #[test]
    fn a_document_is_told_in_few_words() {
        let opening = "A maré em Soure 🙂 sobe duas vezes por dia, e a pesca em Soure muda com ela, como dizem as pessoas de Soure.";
        for (main, main_text, name, text) in [
            (
                "a.tex",
                "\\documentclass{article}\n\\title{Um título}\n\\begin{document}\n\\input{b}\n\\end{document}",
                "b.tex",
                format!("\\section{{Maré}}\n\n{opening}\n\n\\subsection{{Pesca}}\n"),
            ),
            (
                "a.typ",
                "#include \"b.typ\"",
                "b.typ",
                format!("= Maré\n\n{opening}\n\n== Pesca\n"),
            ),
        ] {
            let brief = brief(main, &[(main, main_text.into()), (name, text)]);
            let expected = format!(
                "Titles:\n- Maré\n  - Pesca\n\nFirst paragraph:\n{opening}\n\nNames:\nSoure"
            );
            assert_eq!(brief.about(Some(Path::new(name))), expected);
            assert_eq!(brief.about(Some(Path::new("other.tex"))), "");
            assert_eq!(brief.about(None), "");
        }
    }

    #[test]
    fn a_thesis_costs_no_more_than_an_article() {
        let mut text = String::new();
        for chapter in 0..40 {
            text += &format!("# Capítulo da ação {chapter}\n\n");
            for section in 0..30 {
                text += &format!("## Seção {chapter}.{section} 🙂\n\n");
                let name = format!("Éden{}", char::from(b'a' + section % 26));
                text += &format!("Foi em {name} e depois em {name}, perto de {name}. ").repeat(9);
                text += "\n\n";
            }
        }
        let brief = brief("a.md", &[("a.md", text)]);
        let text = brief.about(Some(Path::new("a.md")));
        assert!(text.contains("Capítulo da ação 39") && !text.contains("Seção"));
        assert!(text.contains("Édena, Édenb"));
        let size = text.chars().count();
        assert!(
            (1500..=TITLES + OPENING + NAMES + 60).contains(&size),
            "{size}"
        );
    }
}
