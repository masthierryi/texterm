//! The words the person taught to the spell checker.
//!
//! A single file, `dictionary.toml`, serves all the languages and does not change when
//! the dictionaries change. Each language is a line and only appears when it gets the
//! first word:
//!
//! ```toml
//! pt = ["abntex", "olá-mundo"]
//! ```
//!
//! The idea: the file belongs to the person. A new word enters the text that is already
//! there, without writing the rest again, and comments and order stay.
use crate::{
    files::{folders::config_dir, write_data_file},
    i18n::tr_comments,
};
use std::{collections::HashSet, fs, io, path::PathBuf};

const HEADER: &str = "\
# Words that the spell checker accepts, whatever the language of the text.
# One line for each language, as in: pt = [\"palavra\", \"outra\"]
schema_version = 1
";

pub fn path() -> PathBuf {
    config_dir().join("dictionary.toml")
}

/// The file as it is, or its beginning. Earlier versions kept a list without a language,
/// which enters the given language and ceases to exist.
pub fn open(language: &str) -> io::Result<String> {
    let old = config_dir().join("dictionaries/personal.txt");
    let mut text = match fs::read_to_string(path()) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => tr_comments(HEADER),
        Err(error) => return Err(error),
    };
    if let Ok(words) = fs::read_to_string(&old) {
        for word in words.lines().map(str::trim).filter(|w| !w.is_empty()) {
            text = with(&text, language, word);
        }
        write(&text)?;
        fs::remove_file(old)?;
    }
    Ok(text)
}

fn write(text: &str) -> io::Result<()> {
    write_data_file(&path(), |file| io::Write::write_all(file, text.as_bytes()))
}

/// All the words, whatever the language.
pub fn words(text: &str) -> Result<HashSet<String>, toml::de::Error> {
    let table: toml::Table = text.parse()?;
    let lists = table.values().filter_map(toml::Value::as_array).flatten();
    let words = lists.filter_map(toml::Value::as_str);
    Ok(words.map(|word| word.trim().to_owned()).collect())
}

pub fn learn(language: &str, word: &str) -> io::Result<()> {
    let text = open(language)?;
    write(&with(&text, language, word))
}

/// The text with one more word in the list of the language.
fn with(text: &str, language: &str, word: &str) -> String {
    if words(text).is_ok_and(|words| words.contains(word)) {
        return text.to_owned();
    }
    let word = toml::Value::String(word.to_owned()).to_string();
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        let list = line.split_once('=').filter(|(key, rest)| {
            key.trim().trim_matches('"') == language && rest.trim_start().starts_with('[')
        });
        if list.is_some() {
            let open = at + line.find('[').expect("a list") + 1;
            let is_empty = text[open..].trim_start().starts_with(']');
            let comma = if is_empty { "" } else { ", " };
            return format!("{}{word}{comma}{}", &text[..open], &text[open..]);
        }
        at += line.len();
    }
    let end = if text.is_empty() || text.ends_with('\n') {
        ""
    } else {
        "\n"
    };
    format!("{text}{end}{language} = [{word}]\n")
}

#[test]
fn settings_files_of_the_editor_explain_themselves_in_portuguese() {
    use crate::{i18n::untranslated_comments, keybinds, snippets::store};
    for file in [HEADER, keybinds::template()] {
        assert_eq!(untranslated_comments(file), [""; 0]);
    }
    // A Markdown title inside a snippet also starts with `# `.
    let (header, _) = store::DEFAULT.split_once("[tex]\nDelimiters").unwrap();
    assert_eq!(untranslated_comments(header), [""; 0]);
}

#[test]
fn a_new_word_keeps_what_the_person_wrote() {
    let mine = "# minhas\nschema_version = 1\npt = [\n  \"ação\", # comum\n]\nen = []";
    let text = with(mine, "pt", "maçã \"🙂\"");
    assert!(text.contains("[\"maçã \\\"🙂\\\"\"") || text.contains("['maçã \"🙂\"'"));
    assert!(text.contains("\"ação\", # comum") && text.starts_with("# minhas"));
    let text = with(&with(&text, "en", "foo"), "pt-PT", "facto");
    let known = words(&text).unwrap();
    assert_eq!(known.len(), 4, "{text}");
    assert!(known.contains("maçã \"🙂\"") && known.contains("facto"));
    // The same word does not enter twice, in any language.
    assert_eq!(with(&text, "en", "facto"), text);
    // No language appears without words.
    assert_eq!(words(HEADER).unwrap().len(), 0);
    assert!(!HEADER.lines().any(|line| line.starts_with("pt")));
}
