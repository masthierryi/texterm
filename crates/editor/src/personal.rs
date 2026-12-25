//! As palavras que a pessoa ensinou ao corretor.
//!
//! Um só arquivo, `dictionary.toml`, vale para todos os idiomas e não muda
//! quando os dicionários mudam. Cada idioma é uma linha e só aparece quando
//! ganha a primeira palavra:
//!
//! ```toml
//! pt = ["abntex", "olá-mundo"]
//! ```
//!
//! Ideia central: o arquivo é da pessoa. Uma palavra nova entra no texto que
//! já está lá, sem escrever o resto de novo, e comentários e ordem ficam.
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

/// O arquivo como está, ou o começo dele. As versões anteriores guardavam uma
/// lista sem idioma, que entra no idioma dado e deixa de existir.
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

/// Todas as palavras, sem distinguir o idioma.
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

/// O texto com mais uma palavra na lista do idioma.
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
    // Um título de Markdown dentro de um snippet também começa com `# `.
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
    // A mesma palavra não entra duas vezes, em idioma nenhum.
    assert_eq!(with(&text, "en", "facto"), text);
    // Nenhum idioma aparece sem palavras.
    assert_eq!(words(HEADER).unwrap().len(), 0);
    assert!(!HEADER.lines().any(|line| line.starts_with("pt")));
}
