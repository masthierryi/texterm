//! The table of symbols of LaTeX: the palette, completion and the search in the PDF read
//! it.
//!
//! The idea: one line for each symbol in `data/symbols.txt`, with the command, the
//! character and the words to look for it, in both languages. In: a word, with or without
//! accents. Out: the symbols, the ones with the most similar name first.
use std::{collections::HashMap, sync::LazyLock};

pub struct Symbol {
    pub command: &'static str,
    pub character: char,
    pub group: &'static str,
    pub package: Option<&'static str>,
    words: Vec<String>,
}

pub static SYMBOLS: LazyLock<Vec<Symbol>> = LazyLock::new(|| {
    let mut group = "";
    let mut symbols = Vec::new();
    for line in include_str!("../data/symbols.txt").lines() {
        if let Some(name) = line.strip_prefix("= ") {
            group = name;
            continue;
        }
        let mut fields = line.split_whitespace();
        let (Some(command), Some(character)) = (fields.next(), fields.next()) else {
            continue;
        };
        if !command.starts_with('\\') {
            continue;
        }
        let (packages, words): (Vec<_>, Vec<_>) = fields.partition(|f| f.starts_with('$'));
        symbols.push(Symbol {
            command,
            character: character.chars().next().unwrap(),
            group,
            package: packages.first().map(|p| &p[1..]),
            words: words.into_iter().map(fold).collect(),
        });
    }
    symbols
});

static BY_COMMAND: LazyLock<HashMap<&str, char>> =
    LazyLock::new(|| SYMBOLS.iter().map(|s| (s.command, s.character)).collect());

/// The character a command such as `\alpha` prints.
pub fn character(command: &str) -> Option<char> {
    BY_COMMAND.get(command).copied()
}

/// Lower case without accents or ligatures, so that `Equações` matches `equac¸o˜es`.
pub fn fold(text: &str) -> String {
    use unicode_normalization::UnicodeNormalization;
    text.nfkd()
        .filter(|c| !unicode_normalization::char::is_combining_mark(*c))
        .flat_map(char::to_lowercase)
        .collect()
}

/// The symbols that have all the words of `query`, the best first.
pub fn search(query: &str) -> Vec<&'static Symbol> {
    let query = fold(query);
    let terms: Vec<_> = query.split_whitespace().collect();
    let rank = |symbol: &Symbol| -> Option<usize> {
        let name = fold(symbol.command.trim_start_matches('\\'));
        let mut total = 0;
        for term in &terms {
            let term = term.trim_start_matches('\\');
            total += if name == term || symbol.character.to_string() == *term {
                0
            } else if name.starts_with(term) {
                1
            } else if symbol.words.iter().any(|w| w == term)
                // `inte` is on the way from `\int` to "integral".
                || name.len() > 2 && term.starts_with(&name)
            {
                2
            } else if symbol.words.iter().any(|w| w.starts_with(term)) {
                3
            } else if name.contains(term) || fold(symbol.group).starts_with(term) {
                4
            } else {
                return None;
            };
        }
        Some(total)
    };
    let mut found: Vec<_> = SYMBOLS
        .iter()
        .filter_map(|symbol| Some((rank(symbol)?, symbol)))
        .collect();
    found.sort_by_key(|(rank, _)| *rank);
    found.into_iter().map(|(_, symbol)| symbol).collect()
}

#[test]
fn symbols_are_found_by_name_synonym_and_character() {
    assert!(SYMBOLS.len() > 230);
    assert_eq!(search("somatório")[0].command, "\\sum");
    assert_eq!(search("not equal")[0].command, "\\neq");
    assert_eq!(search("∂")[0].command, "\\partial");
    assert_eq!(search("alpha")[0].character, 'α');
    assert_eq!(character("\\leqslant"), Some('⩽'));
    assert_eq!(fold("Equações ﬁm 😀"), "equacoes fim 😀");
}
