//! Spell checker, without a network, in several languages at the same time.
//!
//! The idea: to use the dictionaries of Hunspell, which exist for almost every language,
//! with a reader of our own: the ready words in a table and the suffix rules applied only
//! in doubt. A word is right if one of the languages turned on accepts it. Only running
//! text is checked: commands, formulas and code stay out.
//!
//! In: the text and the dictionaries. Out: the strange words and what to propose.
use crate::{
    compiler::alignment::words_of,
    files::folders::config_dir,
    format::Format,
    latex::{accent, display_math},
    personal,
    symbols::fold,
};
use std::{
    collections::{HashMap, HashSet},
    io,
    ops::Range,
    path::{Path, PathBuf},
    sync::Mutex,
};

/// The languages that can be downloaded: code, name and where they come from.
pub const LANGUAGES: &[(&str, &str)] = &[
    ("pt", "Português (Brasil)"),
    ("pt-PT", "Português (Portugal)"),
    ("en", "English (US)"),
    ("en-GB", "English (UK)"),
    ("es", "Español"),
    ("fr", "Français"),
    ("de", "Deutsch"),
    ("it", "Italiano"),
];

pub fn folder() -> PathBuf {
    config_dir().join("dictionaries")
}

/// Word endings, or beginnings, that an entry of the dictionary accepts.
struct Rule {
    flag: u32,
    is_suffix: bool,
    /// May join one of the other end of the word.
    crosses: bool,
    strip: String,
    add: String,
    condition: Vec<(bool, String)>,
    /// The marks the word has after this is added.
    next: Vec<u32>,
}

impl Rule {
    /// The word without this ending or beginning.
    fn undo(&self, word: &str) -> Option<String> {
        let stem = if self.is_suffix {
            format!("{}{}", word.strip_suffix(self.add.as_str())?, self.strip)
        } else {
            format!("{}{}", self.strip, word.strip_prefix(self.add.as_str())?)
        };
        let allows = |(letter, (is_negated, set)): (Option<char>, &(bool, String))| {
            letter.is_some_and(|c| set.is_empty() || set.contains(c) != *is_negated)
        };
        let fits = if self.is_suffix {
            let letters = stem.chars().rev().map(Some).chain(std::iter::repeat(None));
            letters.zip(self.condition.iter().rev()).all(allows)
        } else {
            let letters = stem.chars().map(Some).chain(std::iter::repeat(None));
            letters.zip(&self.condition).all(allows)
        };
        (fits && !stem.is_empty()).then_some(stem)
    }
}

#[derive(Default)]
pub struct Dictionary {
    words: HashMap<Box<str>, Box<[u32]>>,
    rules: Vec<Rule>,
    /// The rules by the last letter they add, or by the first in the beginnings.
    suffixes: HashMap<Option<char>, Vec<usize>>,
    prefixes: HashMap<Option<char>, Vec<usize>>,
    /// Common mistakes and what was meant.
    replacements: Vec<(String, String)>,
    letters: Vec<char>,
    needs_affix: Option<u32>,
    forbidden: Option<u32>,
}

#[derive(Clone, Copy, Default)]
enum Flags {
    #[default]
    Letters,
    Pairs,
    Numbers,
}
impl Flags {
    fn read(self, text: &str) -> Vec<u32> {
        match self {
            Self::Letters => text.chars().map(u32::from).collect(),
            Self::Pairs => {
                let chars: Vec<char> = text.chars().collect();
                let pair = |p: &[char]| p.iter().fold(0, |n, c| (n << 16) | *c as u32);
                chars.chunks(2).map(pair).collect()
            }
            Self::Numbers => text
                .split(',')
                .filter_map(|n| n.trim().parse().ok())
                .collect(),
        }
    }
}

fn condition(text: &str) -> Vec<(bool, String)> {
    let mut parts = Vec::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        parts.push(match c {
            '.' => (false, String::new()),
            '[' => {
                let set: String = chars.by_ref().take_while(|c| *c != ']').collect();
                match set.strip_prefix('^') {
                    Some(set) => (true, set.to_owned()),
                    None => (false, set),
                }
            }
            c => (false, c.to_string()),
        });
    }
    parts
}

impl Dictionary {
    pub fn load(path: &Path) -> io::Result<Self> {
        let rules = std::fs::read(path.with_extension("aff"))?;
        // The old dictionaries are in Latin-1.
        let is_latin =
            String::from_utf8_lossy(&rules[..rules.len().min(4096)]).contains("ISO8859-1");
        let decode = |bytes: Vec<u8>| {
            if is_latin {
                bytes.iter().map(|b| char::from(*b)).collect()
            } else {
                String::from_utf8_lossy(&bytes).into_owned()
            }
        };
        Ok(Self::parse(&decode(rules), &decode(std::fs::read(path)?)))
    }

    pub fn parse(rules: &str, words: &str) -> Self {
        let mut dictionary = Self::default();
        let mut flags = Flags::default();
        let mut aliases: Vec<Vec<u32>> = Vec::new();
        let mut crossing: HashMap<(bool, u32), bool> = HashMap::new();
        for line in rules.lines() {
            let fields: Vec<&str> = line.split_whitespace().collect();
            let one = |flags: Flags| fields.get(1).and_then(|f| flags.read(f).first().copied());
            let read = |text: &str, aliases: &[Vec<u32>]| match text.parse::<usize>() {
                Ok(n) if !aliases.is_empty() => aliases.get(n - 1).cloned().unwrap_or_default(),
                _ => flags.read(text),
            };
            match fields[..] {
                ["FLAG", "long", ..] => flags = Flags::Pairs,
                ["FLAG", "num", ..] => flags = Flags::Numbers,
                ["AF", list, ..] if fields.len() > 2 || list.parse::<usize>().is_err() => {
                    aliases.push(flags.read(list));
                }
                ["TRY", letters, ..] => dictionary.letters = letters.chars().collect(),
                ["NEEDAFFIX" | "PSEUDOROOT", ..] => dictionary.needs_affix = one(flags),
                ["FORBIDDENWORD", ..] => dictionary.forbidden = one(flags),
                ["REP", from, to, ..] => {
                    let clean = |t: &str| t.trim_matches(['^', '$']).replace('_', " ");
                    dictionary.replacements.push((clean(from), clean(to)));
                }
                [kind @ ("SFX" | "PFX"), flag, crosses @ ("Y" | "N"), count]
                    if count.parse::<usize>().is_ok() =>
                {
                    let flag = flags.read(flag)[0];
                    crossing.insert((kind == "SFX", flag), crosses == "Y");
                }
                [kind @ ("SFX" | "PFX"), flag, strip, add, ..] => {
                    let flag = flags.read(flag)[0];
                    let is_suffix = kind == "SFX";
                    let (add, next) = add.split_once('/').unwrap_or((add, ""));
                    let empty_or = |t: &str| {
                        if t == "0" {
                            String::new()
                        } else {
                            t.to_owned()
                        }
                    };
                    let rule = Rule {
                        flag,
                        is_suffix,
                        crosses: crossing.get(&(is_suffix, flag)).copied().unwrap_or(false),
                        strip: empty_or(strip),
                        add: empty_or(add),
                        condition: condition(fields.get(4).copied().unwrap_or(".")),
                        next: if next.is_empty() {
                            Vec::new()
                        } else {
                            read(next, &aliases)
                        },
                    };
                    let index = dictionary.rules.len();
                    if is_suffix {
                        let key = rule.add.chars().next_back();
                        dictionary.suffixes.entry(key).or_default().push(index);
                    } else {
                        let key = rule.add.chars().next();
                        dictionary.prefixes.entry(key).or_default().push(index);
                    }
                    dictionary.rules.push(rule);
                }
                _ => {}
            }
        }
        for line in words.lines().skip(1) {
            let entry = line.split(['\t', ' ']).next().unwrap_or_default();
            let (word, list) = entry.split_once('/').unwrap_or((entry, ""));
            if word.is_empty() {
                continue;
            }
            let mut found = match list.parse::<usize>() {
                Ok(n) if !aliases.is_empty() => aliases.get(n - 1).cloned().unwrap_or_default(),
                _ if list.is_empty() => Vec::new(),
                _ => flags.read(list),
            };
            if let Some(known) = dictionary.words.get(word) {
                found.extend(known.iter());
            }
            dictionary.words.insert(word.into(), found.into());
        }
        dictionary
    }

    fn rules_for<'a>(
        &'a self,
        index: &'a HashMap<Option<char>, Vec<usize>>,
        letter: Option<char>,
    ) -> impl Iterator<Item = &'a Rule> {
        let with_letter = index.get(&letter).into_iter().flatten();
        let empty = index.get(&None).into_iter().flatten();
        with_letter.chain(empty).map(|i| &self.rules[*i])
    }

    /// Exactly this spelling, with the upper case.
    fn has(&self, word: &str) -> bool {
        if let Some(flags) = self.words.get(word) {
            let has = |flag: Option<u32>| flag.is_some_and(|f| flags.contains(&f));
            if has(self.forbidden) {
                return false;
            }
            if !has(self.needs_affix) {
                return true;
            }
        }
        let accepts = |stem: &str, needed: &[u32]| {
            self.words.get(stem).is_some_and(|flags| {
                needed.iter().all(|flag| flags.contains(flag))
                    && !self.forbidden.is_some_and(|f| flags.contains(&f))
            })
        };
        let last = |word: &str| word.chars().next_back();
        for suffix in self.rules_for(&self.suffixes, last(word)) {
            let Some(stem) = suffix.undo(word) else {
                continue;
            };
            if accepts(&stem, &[suffix.flag]) {
                return true;
            }
            // Two endings, one after the other.
            for inner in self.rules_for(&self.suffixes, last(&stem)) {
                if inner.next.contains(&suffix.flag)
                    && inner
                        .undo(&stem)
                        .is_some_and(|root| accepts(&root, &[inner.flag]))
                {
                    return true;
                }
            }
            if suffix.crosses {
                for prefix in self.rules_for(&self.prefixes, stem.chars().next()) {
                    if prefix.crosses
                        && prefix.undo(&stem).is_some_and(|root| {
                            accepts(&root, &[suffix.flag, prefix.flag])
                                || suffix.next.contains(&prefix.flag)
                                    && accepts(&root, &[suffix.flag])
                        })
                    {
                        return true;
                    }
                }
            }
        }
        self.rules_for(&self.prefixes, word.chars().next())
            .any(|prefix| {
                prefix
                    .undo(word)
                    .is_some_and(|root| accepts(&root, &[prefix.flag]))
            })
    }

    fn knows(&self, word: &str) -> bool {
        if self.has(word) {
            return true;
        }
        let lower = word.to_lowercase();
        // `casa` allows `Casa` and `CASA`, but `Brasil` does not allow `brasil`.
        lower != word && {
            let mut letters = lower.chars();
            let title: String = letters
                .next()
                .map(|c| c.to_uppercase().chain(letters).collect())
                .unwrap_or_default();
            self.has(&lower) || word.chars().all(|c| !c.is_lowercase()) && self.has(&title)
        }
    }
}

#[derive(Default)]
pub struct Speller {
    dictionaries: Vec<Dictionary>,
    /// The first chosen language: where a new word is written.
    language: String,
    /// A chosen language still has no dictionary.
    lacks_language: bool,
    personal: Mutex<HashSet<String>>,
    checked: Mutex<HashMap<String, bool>>,
}

impl Speller {
    /// Loads the installed dictionaries among these languages.
    pub fn load(languages: &[String]) -> io::Result<Self> {
        let mut speller = Self::default();
        for language in languages {
            if let Some(path) = installed(language) {
                speller.dictionaries.push(Dictionary::load(&path)?);
            } else {
                speller.lacks_language = true;
            }
        }
        speller.language = languages.first().map_or("en", String::as_str).to_owned();
        // A typing mistake in the file does not turn the spell checker off.
        if let Ok(words) = personal::words(&personal::open(&speller.language)?) {
            speller.personal = Mutex::new(words);
        }
        Ok(speller)
    }

    pub fn is_empty(&self) -> bool {
        self.dictionaries.is_empty()
    }

    pub fn is_right(&self, word: &str) -> bool {
        if let Some(known) = self.checked.lock().unwrap().get(word) {
            return *known;
        }
        let personal = self.personal.lock().unwrap();
        let known = personal.contains(word)
            || personal.contains(&word.to_lowercase())
            || self.dictionaries.iter().any(|d| d.knows(word));
        self.checked.lock().unwrap().insert(word.to_owned(), known);
        known
    }

    /// Adds a word to the dictionary of the person.
    pub fn learn(&self, word: &str) -> io::Result<()> {
        self.personal.lock().unwrap().insert(word.to_owned());
        self.checked.lock().unwrap().clear();
        personal::learn(&self.language, word)
    }

    /// Up to seven corrections, the most likely first.
    pub fn suggest(&self, word: &str) -> Vec<String> {
        const ACCENTS: &[&str] = &[
            "aáàãâäå",
            "eéèêë",
            "iíìîï",
            "oóòõôöø",
            "uúùûü",
            "cç",
            "nñ",
            "sß",
        ];
        let is_title = word.chars().next().is_some_and(char::is_uppercase);
        let lower = word.to_lowercase();
        let mut found: Vec<String> = Vec::new();
        let mut keep = |candidate: String| {
            if found.len() < 7
                && !found.contains(&candidate)
                && candidate
                    .split(' ')
                    .all(|w| !w.is_empty() && self.is_known(w))
            {
                found.push(candidate);
            }
        };
        let letters: Vec<char> = lower.chars().collect();
        let with = |at: usize, c: char| -> Vec<char> {
            let mut changed = letters.clone();
            changed[at] = c;
            changed
        };
        let accents = |c: char| {
            ACCENTS
                .iter()
                .find(|set| set.contains(c))
                .map_or("", |set| *set)
        };
        // Missing or extra accents come first: `acao` is `ação`.
        for i in 0..letters.len() {
            for a in accents(letters[i]).chars() {
                keep(with(i, a).into_iter().collect());
                for j in i + 1..letters.len() {
                    for b in accents(letters[j]).chars().filter(|b| *b != letters[j]) {
                        let mut both = with(i, a);
                        both[j] = b;
                        keep(both.into_iter().collect());
                    }
                }
            }
        }
        for (from, to) in self.dictionaries.iter().flat_map(|d| &d.replacements) {
            for (at, _) in lower.match_indices(from.as_str()) {
                keep(format!("{}{to}{}", &lower[..at], &lower[at + from.len()..]));
            }
        }
        for i in 0..letters.len().saturating_sub(1) {
            let mut swapped = letters.clone();
            swapped.swap(i, i + 1);
            keep(swapped.into_iter().collect());
        }
        for i in 0..letters.len() {
            let mut shorter = letters.clone();
            shorter.remove(i);
            keep(shorter.into_iter().collect());
        }
        let mut alphabet: Vec<char> = self
            .dictionaries
            .iter()
            .flat_map(|d| d.letters.iter().copied())
            .filter(|c| c.is_lowercase())
            .collect();
        alphabet.extend('a'..='z');
        let mut seen = HashSet::new();
        alphabet.retain(|c| seen.insert(*c));
        for i in 0..=letters.len() {
            for &c in &alphabet {
                if i < letters.len() {
                    keep(with(i, c).into_iter().collect());
                }
                let mut longer = letters.clone();
                longer.insert(i, c);
                keep(longer.into_iter().collect());
            }
        }
        for i in 2..letters.len().saturating_sub(1) {
            let (a, b) = letters.split_at(i);
            keep(a.iter().chain([&' ']).chain(b).collect());
        }
        if is_title {
            for word in &mut found {
                let mut rest = word.chars();
                *word = rest
                    .next()
                    .map(|c| c.to_uppercase().chain(rest).collect())
                    .unwrap_or_default();
            }
        }
        // The same letters without accents: certainly the same word.
        found.sort_by_key(|candidate| fold(candidate) != fold(word));
        found
    }

    fn is_known(&self, word: &str) -> bool {
        self.dictionaries.iter().any(|d| d.knows(word))
    }

    /// The wrong words of a document, in characters.
    pub fn check(&self, text: &str, format: Format) -> Vec<Range<usize>> {
        let mut wrong = self.unknown_words(text, format);
        if self.lacks_language {
            // A line in which a third of the words is unknown is not wrong: it is in the
            // language whose dictionary is missing.
            let mut start = 0;
            for line in text.split_inclusive('\n') {
                let end = start + line.chars().count();
                let is_here = |range: &Range<usize>| range.start >= start && range.start < end;
                let unknown = wrong.iter().filter(|range| is_here(range)).count();
                if unknown * 3 >= words_of(line, format).len() {
                    wrong.retain(|range| !is_here(range));
                }
                start = end;
            }
        }
        wrong
    }

    fn unknown_words(&self, text: &str, format: Format) -> Vec<Range<usize>> {
        let (chars, words) = prose(text, format);
        let is_quote = |i: usize| matches!(chars.get(i), Some('\'' | '’'));
        let mut wrong = Vec::new();
        for (i, range) in words.iter().enumerate() {
            let range = range.clone();
            let written = decode(&chars[range.clone()]);
            let letters = written.chars().count();
            let is_acronym = letters > 1 && written.chars().all(|c| !c.is_lowercase());
            if letters < 2
                || is_acronym && letters < 6
                || written.chars().any(|c| !c.is_alphabetic())
            {
                continue;
            }
            // `don't` is a single word; in `l'eau`, only the second part is checked.
            let with_next = is_quote(range.end)
                .then(|| words.get(i + 1))
                .flatten()
                .filter(|next| next.start == range.end + 1);
            let with_last = (range.start > 1 && is_quote(range.start - 1))
                .then(|| i.checked_sub(1).map(|i| &words[i]))
                .flatten()
                .filter(|last| last.end + 1 == range.start);
            let joined = |a: &Range<usize>, b: &Range<usize>| {
                format!(
                    "{}'{}",
                    decode(&chars[a.clone()]),
                    decode(&chars[b.clone()])
                )
            };
            let is_right = self.is_right(&written)
                || with_next.is_some_and(|next| self.is_right(&joined(&range, next)))
                || with_last.is_some_and(|last| self.is_right(&joined(last, &range)));
            if !is_right {
                wrong.push(range);
            }
        }
        wrong
    }
}

/// The characters of the text and, in them, the words that are prose: neither formula,
/// nor code, nor `width=`, `user@site`, `a/b.tex` or `x_1`.
pub fn prose(text: &str, format: Format) -> (Vec<char>, Vec<Range<usize>>) {
    let chars: Vec<char> = text.chars().collect();
    let skipped = match format {
        Format::Latex | Format::Plain => unchecked_ranges(&chars),
        _ => crate::editor::syntax::not_prose(&chars, format),
    };
    let glued =
        |c: Option<&char>| c.is_some_and(|c| matches!(c, '=' | '@' | '/' | '_' | '^' | '#' | '&'));
    let mut skip = 0;
    let mut words = Vec::new();
    for word in words_of(text, format) {
        let range = word.chars;
        while skipped.get(skip).is_some_and(|s| s.end <= range.start) {
            skip += 1;
        }
        let is_skipped = skipped.get(skip).is_some_and(|s| s.start < range.end);
        let before = range.start.checked_sub(1).and_then(|i| chars.get(i));
        let after = chars.get(range.end);
        if !is_skipped && !glued(before) && (!glued(after) || after == Some(&'&')) {
            words.push(range);
        }
    }
    (chars, words)
}

/// The word a piece of code prints, with the accents.
pub fn decode(chars: &[char]) -> String {
    let mut text = String::new();
    let mut i = 0;
    while i < chars.len() {
        if let Some((letter, length)) = accent(chars[i..].iter().copied()) {
            text.push(letter);
            i += length;
        } else {
            if chars[i].is_alphanumeric() {
                text.push(chars[i]);
            }
            i += 1;
        }
    }
    text
}

/// The mathematics, the code and the preamble, in order.
fn unchecked_ranges(chars: &[char]) -> Vec<Range<usize>> {
    let starts_with = |at: usize, text: &str| {
        text.chars()
            .enumerate()
            .all(|(n, c)| chars.get(at + n) == Some(&c))
    };
    let find = |from: usize, text: &str| (from..chars.len()).find(|&i| starts_with(i, text));
    let mut ranges = Vec::new();
    let mut i = 0;
    if (0..chars.len().min(4000)).any(|i| starts_with(i, "\\documentclass"))
        && let Some(begin) = find(0, "\\begin{document}")
    {
        ranges.push(0..begin);
        i = begin + 16;
    }
    while i < chars.len() {
        let start = i;
        let close = match chars[i] {
            '%' => Some("\n".to_owned()),
            '$' if starts_with(i, "$$") => Some("$$".into()),
            '$' => Some("$".into()),
            '\\' if starts_with(i, "\\[") => Some("\\]".into()),
            '\\' if starts_with(i, "\\(") => Some("\\)".into()),
            '\\' if starts_with(i, "\\begin{") => {
                let name: String = chars[i + 7..].iter().take_while(|c| **c != '}').collect();
                let is_code = matches!(
                    name.trim_end_matches('*'),
                    "verbatim"
                        | "lstlisting"
                        | "minted"
                        | "tikzpicture"
                        | "Verbatim"
                        | "algorithmic"
                        | "thebibliography"
                );
                (display_math(&name) || is_code).then(|| format!("\\end{{{name}}}"))
            }
            '\\' => {
                i += 2;
                continue;
            }
            _ => None,
        };
        let Some(close) = close else {
            i += 1;
            continue;
        };
        i += if chars[start] == '\\' {
            2
        } else {
            close.chars().count()
        };
        while i < chars.len() && !starts_with(i, &close) {
            // `\$` does not close, and an open `$` ends with the paragraph.
            if chars[i] == '\\' && close.starts_with('$') {
                i += 1;
            } else if close == "$" && starts_with(i, "\n\n") {
                break;
            }
            i += 1;
        }
        i = (i + close.chars().count()).min(chars.len());
        ranges.push(start..i);
    }
    ranges
}

/// The `.dic` of a language: the one of the person, or one the system has.
pub fn installed(language: &str) -> Option<PathBuf> {
    let own = folder().join(format!("{language}.dic"));
    let names: &[&str] = match language {
        "pt" => &["pt_BR"],
        "pt-PT" => &["pt_PT"],
        "en" => &["en_US"],
        "en-GB" => &["en_GB"],
        "es" => &["es_ES", "es"],
        "fr" => &["fr_FR", "fr"],
        "de" => &["de_DE", "de_DE_frami"],
        "it" => &["it_IT"],
        _ => &[],
    };
    let system = [
        "/usr/share/hunspell",
        "/usr/share/myspell/dicts",
        "/Library/Spelling",
    ];
    let system = system.iter().flat_map(|folder| {
        names
            .iter()
            .map(move |name| Path::new(folder).join(format!("{name}.dic")))
    });
    std::iter::once(own)
        .chain(system)
        .find(|path| path.is_file() && path.with_extension("aff").is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    const RULES: &str = "SET UTF-8\nTRY aeéç\nNEEDAFFIX X\nREP 1\nREP ss ç\nSFX S Y 2\nSFX S 0 s [^r]\nSFX S r res r\nSFX D Y 1\nSFX D er ido/S er\nPFX R Y 1\nPFX R 0 re .\n";
    const WORDS: &str = "7\ncasa/S\ncor/S\nler/DR\nação\nBrasil\nnous/X\ndon't\n";

    fn speller() -> Speller {
        Speller {
            dictionaries: vec![Dictionary::parse(RULES, WORDS)],
            ..Default::default()
        }
    }

    #[test]
    fn affixes_and_capitals() {
        let speller = speller();
        for right in [
            "casas", "Casa", "CASAS", "cores", "lido", "lidos", "reler", "relido", "Brasil",
            "BRASIL", "ação",
        ] {
            assert!(speller.is_right(right), "{right}");
        }
        for wrong in ["cors", "corses", "brasil", "nous", "lers", "acao"] {
            assert!(!speller.is_right(wrong), "{wrong}");
        }
        assert_eq!(speller.suggest("Acao")[0], "Ação");
        assert_eq!(speller.suggest("csas")[0], "casas");
    }

    #[test]
    fn only_prose_is_checked() {
        let text = "\\documentclass{artigo}\\begin{document}\nA\\c{c}\\~ao casas eror 😀 $xyz abc$ \\ref{errada} % errado\n\\begin{equation}foo\\end{equation} don't site@casaz ABC \\includegraphics[width=cors]{x} \\textbf{casaz}";
        let chars: Vec<char> = text.chars().collect();
        let wrong: Vec<String> = speller()
            .check(text, Format::Latex)
            .into_iter()
            .map(|r| chars[r].iter().collect())
            .collect();
        assert_eq!(wrong, ["eror", "casaz"]);
        let found = |text, format| speller().check(text, format).len();
        // A `%` is only a comment in LaTeX.
        assert_eq!(found("10% casaz `eror`", Format::Markdown), 1);
        assert_eq!(found("#set eror(casaz: 1)\ncasas casaz", Format::Typst), 1);
        let labels = "$ x $ <eror:casaz>\nação 🙂 @eror:casaz: casas @casaz";
        assert_eq!(found(labels, Format::Typst), 0);
    }

    #[test]
    fn text_in_a_language_without_dictionary_is_left_alone() {
        let mut speller = speller();
        speller.lacks_language = true;
        let text = "casas cores ação lido casa eror\nThis line is not Portuguese 😀 ç\n";
        let found = speller.check(text, Format::Latex);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0], 27..31);
        speller.lacks_language = false;
        assert!(speller.check(text, Format::Latex).len() > 4);
    }

    /// `TEXTERM_DICTIONARIES` is a folder with `pt.dic` and `en.dic`.
    #[test]
    #[ignore = "Requires the Portuguese and English dictionaries"]
    fn real_dictionaries_know_common_words() {
        let folder = PathBuf::from(std::env::var_os("TEXTERM_DICTIONARIES").unwrap());
        let started = std::time::Instant::now();
        let load = |name: &str| Dictionary::load(&folder.join(name)).unwrap();
        let speller = Speller {
            dictionaries: vec![load("pt.dic"), load("en.dic")],
            ..Default::default()
        };
        println!("loaded in {:?}", started.elapsed());
        for right in "você está escrevendo rapidamente as conclusões inconstitucionalíssimas dos experimentos realizados reescrevemos equações running unhappiness doesn't quickly children analyses colour's".split(' ').take(18) {
            assert!(speller.is_right(right), "{right}");
        }
        for (wrong, right) in [
            ("excessão", "exceção"),
            ("possivel", "possível"),
            ("conclusao", "conclusão"),
            ("recieve", "receive"),
            ("equacoes", "equações"),
        ] {
            assert!(!speller.is_right(wrong), "{wrong}");
            let found = speller.suggest(wrong);
            assert!(
                found.iter().take(3).any(|s| s == right),
                "{wrong}: {found:?}"
            );
        }
        let text = "Os resultados mostram que o método funciona. ".repeat(5000);
        let started = std::time::Instant::now();
        assert!(speller.check(&text, Format::Latex).is_empty());
        println!(
            "checked {} KB in {:?}",
            text.len() / 1024,
            started.elapsed()
        );
    }
}
