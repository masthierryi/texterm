//! The grammar check, without a network and without a model: a table of common mistakes.
//!
//! The idea: a mistake is a short sequence of words that is almost never right ("haviam
//! muitos", "could of"). `data/grammar.txt` has one line for each, and this file only
//! knows how to compare words. A rule is found by its first word, so the cost is that of
//! going once through the text, whatever the number of rules.
//!
//! In: the words of prose of the document (`spelling::prose`) and the languages turned
//! on; out: the stretches, in characters, with the proposal and the reason. Two rules do
//! not fit the table and are in code: the repeated word and the `a`/`an` of English. A
//! paragraph is only read by the rules of its language.
use std::{collections::HashMap, ops::Range, sync::LazyLock};

pub struct Mistake {
    pub chars: Range<usize>,
    pub proposal: String,
    /// In English, for `tr`.
    pub why: &'static str,
}

/// A word of the rule: the alternatives and what separates it from the previous one.
struct Part {
    options: Vec<&'static str>,
    glue: char,
}

struct Rule {
    parts: Vec<Part>,
    proposal: &'static str,
    why: &'static str,
}

#[derive(Default)]
struct Language {
    marks: Vec<&'static str>,
    /// By the first word.
    rules: HashMap<&'static str, Vec<Rule>>,
}

static LANGUAGES: LazyLock<HashMap<&str, Language>> =
    LazyLock::new(|| read(include_str!("../data/grammar.txt")));

fn read(table: &'static str) -> HashMap<&'static str, Language> {
    let mut languages: HashMap<_, Language> = HashMap::new();
    for line in table.lines().filter(|l| !l.starts_with('#')) {
        let fields: Vec<_> = line.split('|').map(str::trim).collect();
        let [name, pattern, proposal, why, ..] = fields[..] else {
            continue;
        };
        let language = languages.entry(name).or_default();
        if pattern == "marca" {
            language.marks = proposal.split(' ').collect();
            continue;
        }
        let mut parts = Vec::new();
        for word in pattern.split(' ') {
            let mut glue = ' ';
            let mut rest = word;
            while !rest.is_empty() {
                let end = rest.find(['-', '\'']).unwrap_or(rest.len());
                let options = rest[..end].split('/').collect();
                parts.push(Part { options, glue });
                glue = rest[end..].chars().next().unwrap_or(' ');
                rest = rest.get(end + 1..).unwrap_or("");
            }
        }
        // Each alternative of the first word leads to the same rule.
        let first = std::mem::take(&mut parts[0].options);
        for word in first {
            let parts = parts.iter().map(|part| Part {
                options: part.options.clone(),
                glue: part.glue,
            });
            language.rules.entry(word).or_default().push(Rule {
                parts: parts.collect(),
                proposal,
                why,
            });
        }
    }
    languages
}

/// A word of the text, as it is read.
struct Word {
    text: String,
    lower: String,
    chars: Range<usize>,
    /// What there is between it and the previous one: space, hyphen, apostrophe or
    /// something else.
    glue: char,
}

pub fn check(chars: &[char], prose: &[Range<usize>], languages: &[String]) -> Vec<Mistake> {
    let mut end = 0;
    let words: Vec<_> = prose
        .iter()
        .map(|range| {
            let text = crate::spelling::decode(&chars[range.clone()]);
            let glue = glue(&chars[end.min(range.start)..range.start]);
            end = range.end;
            Word {
                lower: text.to_lowercase(),
                text,
                chars: range.clone(),
                glue,
            }
        })
        .collect();
    let codes: Vec<&str> = languages
        .iter()
        .map(|code| code.split('-').next().unwrap_or_default())
        .filter(|code| LANGUAGES.contains_key(code))
        .collect();
    let of_document = language_of(&words, &codes);
    let mut found = Vec::new();
    for paragraph in words.chunk_by(|_, next| next.glue != '¶') {
        let code = language_of(paragraph, &codes).or(of_document);
        found.extend(repeated(paragraph));
        let Some(code) = code else { continue };
        if code == "en" {
            found.extend(paragraph.windows(2).filter_map(article));
        }
        let language = &LANGUAGES[code];
        for at in 0..paragraph.len() {
            let rules = language.rules.get(paragraph[at].lower.as_str());
            let rules = rules.into_iter().flatten();
            found.extend(
                rules
                    .filter_map(|rule| rule.matches(&paragraph[at..]))
                    .next(),
            );
        }
    }
    found.sort_by_key(|mistake| (mistake.chars.start, std::cmp::Reverse(mistake.chars.end)));
    // Of two that overlap, the longest stays.
    let mut last = 0;
    found.retain(|mistake| {
        let is_free = mistake.chars.start >= last;
        last = last.max(mistake.chars.end);
        is_free
    });
    found
}

/// `¶` at the end of a paragraph, a space inside a line or between two.
fn glue(between: &[char]) -> char {
    match between {
        ['-'] => '-',
        ['\'' | '’'] => '\'',
        _ if between.iter().all(|c| c.is_whitespace() || *c == '~') && !between.is_empty() => {
            if between.iter().filter(|c| **c == '\n').count() > 1 {
                '¶'
            } else {
                ' '
            }
        }
        _ if between.iter().filter(|c| **c == '\n').count() > 1 => '¶',
        _ => '\0',
    }
}

/// The language whose short words appear the most. Without two more than the runner-up,
/// there is no certainty.
fn language_of<'a>(words: &[Word], codes: &[&'a str]) -> Option<&'a str> {
    let mut votes: Vec<_> = codes
        .iter()
        .map(|code| {
            let marks = &LANGUAGES[code].marks;
            let count = words.iter().filter(|w| marks.contains(&w.lower.as_str()));
            (count.count(), *code)
        })
        .collect();
    votes.sort_unstable_by(|a, b| b.cmp(a));
    let (most, code) = *votes.first()?;
    let second = votes.get(1).map_or(0, |vote| vote.0);
    (most >= second + 2).then_some(code)
}

fn repeated(words: &[Word]) -> impl Iterator<Item = Mistake> {
    // "se se considera", "had had" and "logo logo" are right.
    const TWICE: &[&str] = &["se", "that", "had", "logo", "quase", "muito", "bem"];
    words.windows(2).filter_map(|pair| {
        let [first, second] = pair else { return None };
        let is_repeated = second.glue == ' '
            && first.lower == second.lower
            && first.lower.chars().count() > 1
            && first.lower.chars().all(char::is_alphabetic)
            && !TWICE.contains(&first.lower.as_str());
        is_repeated.then(|| Mistake {
            chars: first.chars.start..second.chars.end,
            proposal: first.text.clone(),
            why: "Repeated word",
        })
    })
}

/// `a apple` and `an book`. What counts is the sound: `an hour`, `a user`.
fn article(pair: &[Word]) -> Option<Mistake> {
    const VOWEL_SOUND: &[&str] = &["hour", "honor", "honour", "honest", "heir"];
    const CONSONANT_SOUND: &[&str] = &[
        "uni", "use", "usu", "usa", "uti", "ubi", "eu", "one", "once", "ufo",
    ];
    let [article, word] = pair else { return None };
    let next = word.lower.as_str();
    // Acronyms, names and symbols are read in another way.
    if word.glue != ' ' || word.text != next || next.len() < 3 || !next.is_ascii() {
        return None;
    }
    let starts = |list: &[&str]| list.iter().any(|start| next.starts_with(start));
    let is_negative = next.starts_with("unin") || next.starts_with("unim");
    let has_vowel = next.starts_with(['a', 'e', 'i', 'o', 'u'])
        && (is_negative || !starts(CONSONANT_SOUND))
        || starts(VOWEL_SOUND);
    let right = match (article.lower.as_str(), has_vowel) {
        ("a", true) => "an",
        ("an", false) => "a",
        _ => return None,
    };
    Some(Mistake {
        chars: article.chars.start..word.chars.end,
        proposal: like(&article.text, &format!("{right} {next}")),
        why: "Article before a vowel sound",
    })
}

impl Rule {
    fn matches(&self, words: &[Word]) -> Option<Mistake> {
        let words = words.get(..self.parts.len())?;
        for (part, word) in self.parts.iter().zip(words).skip(1) {
            // An upper case letter in the middle is a name: "de El Salvador".
            let is_name = word.text.chars().next().is_some_and(char::is_uppercase);
            let is_one = |option: &&str| match option.strip_prefix('*') {
                Some(end) => word.lower.len() > end.len() && word.lower.ends_with(end),
                None => word.lower == **option,
            };
            if part.glue != word.glue || is_name || !part.options.iter().any(is_one) {
                return None;
            }
        }
        Some(Mistake {
            chars: words[0].chars.start..words.last()?.chars.end,
            proposal: like(&words[0].text, &self.propose(words)),
            why: self.why,
        })
    }

    /// Replaces `$1` by the word and `*ções` by the beginning of the one that had `*`.
    fn propose(&self, words: &[Word]) -> String {
        let stem = self.parts.iter().zip(words).find_map(|(part, word)| {
            let ends = part.options.iter().filter_map(|o| o.strip_prefix('*'));
            ends.filter_map(|end| word.lower.strip_suffix(end)).next()
        });
        let mut text = self.proposal.replace('*', stem.unwrap_or_default());
        for (i, word) in words.iter().enumerate() {
            text = text.replace(&format!("${}", i + 1), &word.lower);
        }
        text
    }
}

/// With the upper case of what was written.
fn like(written: &str, text: &str) -> String {
    let mut letters = text.chars();
    match letters.next() {
        Some(first) if written.starts_with(char::is_uppercase) => {
            first.to_uppercase().chain(letters).collect()
        }
        _ => text.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::format::Format;

    fn found(text: &str, format: Format) -> Vec<(String, String)> {
        let languages = ["pt", "en", "es"].map(String::from);
        let (chars, prose) = crate::spelling::prose(text, format);
        let mistakes = check(&chars, &prose, &languages).into_iter();
        mistakes
            .map(|m| (chars[m.chars].iter().collect(), m.proposal))
            .collect()
    }
    fn proposals(text: &str) -> Vec<String> {
        found(text, Format::Latex)
            .into_iter()
            .map(|m| m.1)
            .collect()
    }

    #[test]
    fn each_language_has_its_own_mistakes() {
        let text = "Haviam muitos casos em que a medida que os dados chegam, não são de uso para o modelo 🙂.\n\nThe results are better then the ones that we could of had in an book, and this is a hour.\n\nSe observa que hubieron casos en los que el función no es la más mejor de las opciones.";
        assert_eq!(
            proposals(text),
            [
                "Havia muitos",
                "à medida que",
                "better than",
                "could have",
                "a book",
                "an hour",
                "hubo",
                "la función",
                "mejor"
            ]
        );
    }

    #[test]
    fn verbs_in_the_wrong_form_are_told() {
        let text = "This document targeted of compare the expressiveness two of markup formats:";
        assert_eq!(proposals(text), ["to compare"]);
        let text = "The results of the test can used by the team, and the data has been analyze. It should is in the list, and it did not had an effect with regards to the model.";
        assert_eq!(
            proposals(text),
            [
                "can be used",
                "been analyzed",
                "should be",
                "did not have",
                "with regard to"
            ]
        );
    }

    #[test]
    fn endings_agree_and_accents_of_latex_count() {
        let text = "Para as várias equa\\c{c}\\~ao do sistema, uma soluções não é mais do que os experimento. \
                    Com isso, em cada equações, as condição de que se trata.";
        let found = found(text, Format::Latex);
        assert_eq!(
            found[0],
            ("várias equa\\c{c}\\~ao".into(), "várias equações".into())
        );
        assert_eq!(found[1].1, "uma solução");
        assert_eq!(found[2].1, "cada equação");
    }

    #[test]
    fn right_texts_are_left_alone() {
        for right in [
            "Se se considera que o texto é de um autor de que não se sabe, bem bem.",
            "O modelo é independente do tempo e, para mim, usar a função não é difícil para os alunos.",
            "Chegamos a resultado semelhante com o sistema de El Salvador, por o caso ser de outra ordem.",
            "The fact that that is a unique user of a European one is in its important role for the unit.",
            "The part two of the book is the use of a set of data, for use in the analysis of compared models.",
            "All that was done is what the user can do, and the can is in the list of the things to provide.",
            "It is an MRI and a UFO from the U.S. with an x-ray that had had an honest use.",
            "Las leyes de El Salvador son para el que no se opone, y el corazón del que lo pide.",
            // In Portuguese, "a outra" is not an English article.
            "A outra coisa que se vê é que a ideia de a equação não ser a ideal para os dados.",
        ] {
            assert_eq!(proposals(right), [""; 0], "{right}");
        }
    }

    #[test]
    fn code_and_formulas_are_not_read() {
        let text = "Que não se leia de uma vez $a a$ \\ref{de de} % de de\ncom o que é de de fato.";
        assert_eq!(proposals(text), ["de"]);
        let text = "Que não se leia `de de` de uma vez com o que é de\nde fato.";
        assert_eq!(
            found(text, Format::Markdown),
            [("de\nde".into(), "de".into())]
        );
        // A comma or a paragraph between the two is not a repetition.
        assert!(proposals("Os que são, são de que\n\nque não para os de com.").is_empty());
    }

    #[test]
    fn every_rule_proposes_something_else() {
        for language in LANGUAGES.values() {
            assert!(language.marks.len() > 20);
            for rule in language.rules.values().flatten() {
                assert!(!rule.proposal.is_empty() && !rule.why.is_empty());
                assert!(!rule.proposal.contains('|'));
            }
        }
    }

    /// `cargo test --release -p texterm-editor grammar_speed -- --ignored --nocapture`
    #[test]
    #[ignore = "Measures"]
    fn grammar_speed() {
        let text = "Os resultados mostram que o método funciona para os casos de que se trata. \n"
            .repeat(12_000);
        let (chars, prose) = crate::spelling::prose(&text, Format::Latex);
        let start = std::time::Instant::now();
        assert!(check(&chars, &prose, &["pt".into(), "en".into()]).is_empty());
        println!(
            "{} KB, {} words: {:?}",
            text.len() / 1024,
            prose.len(),
            start.elapsed()
        );
    }
}
