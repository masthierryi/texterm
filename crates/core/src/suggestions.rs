//! Suggested changes that travel in a file, through Git or any other way.
//!
//! The idea: who suggests writes nothing in the document. The suggestion goes to
//! `suggestions/<author>.toml`, one file for each person, so that two people never touch the
//! same one and Git has nothing to join. It carries the words it replaces and the ones around
//! them, because the document will have changed by the time somebody reads it.
//!
//! In: a stretch of a document and its replacement. Out: the list for the project, and where
//! each one is in the text of now, if its words still exist.
use serde::{Deserialize, Serialize};
use std::{fs, io, ops::Range, path::Path};

pub const FOLDER: &str = "suggestions";
const HEAD: &str = "# Suggested changes. Edit > Suggestions in texterm shows each beside the document.\n# The documents change only when someone accepts.\n\n";
/// How many characters of the neighborhood help to find the place.
const AROUND: usize = 60;
const LIMIT: u64 = 4 * 1024 * 1024;

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Suggestion {
    /// From the folder of the project, with `/`.
    pub file: String,
    pub author: String,
    pub date: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub reason: String,
    pub before: String,
    pub after: String,
    /// What came right before and right after, in the text it was made for.
    #[serde(default)]
    around: [String; 2],
}

#[derive(Serialize, Deserialize, Default)]
struct List {
    #[serde(default)]
    suggestion: Vec<Suggestion>,
}

impl Suggestion {
    /// `range` is in bytes of `text`.
    pub fn new(file: String, author: &str, text: &str, range: Range<usize>, after: String) -> Self {
        let left = text[..range.start]
            .chars()
            .rev()
            .take(AROUND)
            .collect::<Vec<_>>();
        Self {
            file,
            author: author.trim().into(),
            date: crate::calendar::today(),
            reason: String::new(),
            before: text[range.clone()].into(),
            after,
            around: [
                left.into_iter().rev().collect(),
                text[range.end..].chars().take(AROUND).collect(),
            ],
        }
    }

    /// Where it applies now, in bytes: the same words, in the most similar neighborhood.
    pub fn place(&self, text: &str) -> Option<Range<usize>> {
        let [left, right] = &self.around;
        let likeness = |at: &usize| {
            let before = text[..*at].chars().rev().zip(left.chars().rev());
            let after = text[at + self.before.len()..].chars().zip(right.chars());
            let same = |(a, b): &(char, char)| a == b;
            before.take_while(same).count() + after.take_while(same).count()
        };
        if self.before.is_empty() {
            // Something new has only the neighborhood.
            let at = text.find(&format!("{left}{right}"))? + left.len();
            return (!left.is_empty() || !right.is_empty()).then_some(at..at);
        }
        let places = text.match_indices(&self.before).map(|(at, _)| at);
        let at = places.max_by_key(|at| (likeness(at), usize::MAX - at))?;
        Some(at..at + self.before.len())
    }
}

/// The name of the file of a person.
fn file_name(author: &str) -> String {
    let plain = crate::symbols::fold(author);
    let words = plain
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty());
    let name = words.collect::<Vec<_>>().join("-");
    let name = if name.is_empty() { "someone" } else { &name };
    format!("{name}.toml")
}

fn read(path: &Path) -> io::Result<List> {
    if fs::metadata(path)?.len() > LIMIT {
        return Err(io::ErrorKind::FileTooLarge.into());
    }
    toml::from_str(&fs::read_to_string(path)?).map_err(io::Error::other)
}

fn write(path: &Path, list: &List) -> io::Result<()> {
    if list.suggestion.is_empty() {
        fs::remove_file(path)?;
        // The folder only stays while it has something.
        let _ = path.parent().map(fs::remove_dir);
        return Ok(());
    }
    let text = HEAD.to_owned() + &toml::to_string_pretty(list).map_err(io::Error::other)?;
    crate::files::write_file(path, |file| io::Write::write_all(file, text.as_bytes()))
}

/// All of a project, by person. A file that cannot be read is told, and the others come.
pub fn all(root: &Path) -> (Vec<Suggestion>, Vec<String>) {
    let entries = fs::read_dir(root.join(FOLDER))
        .into_iter()
        .flatten()
        .flatten();
    let mut paths: Vec<_> = entries.map(|entry| entry.path()).collect();
    paths.retain(|path| path.extension().is_some_and(|kind| kind == "toml") && path.is_file());
    paths.sort();
    let (mut all, mut broken) = (vec![], vec![]);
    for path in paths {
        match read(&path) {
            Ok(list) => all.extend(list.suggestion),
            Err(_) => broken.push(path.file_name().unwrap().to_string_lossy().into_owned()),
        }
    }
    (all, broken)
}

pub fn add(root: &Path, suggestion: Suggestion) -> io::Result<()> {
    let folder = root.join(FOLDER);
    fs::create_dir_all(&folder)?;
    let path = folder.join(file_name(&suggestion.author));
    let mut list = match path.exists() {
        true => read(&path)?,
        false => List::default(),
    };
    list.suggestion.push(suggestion);
    write(&path, &list)
}

/// Accepted or refused: it leaves the file of who made it, wherever that is.
pub fn remove(root: &Path, done: &Suggestion) -> io::Result<()> {
    for entry in fs::read_dir(root.join(FOLDER))?.flatten() {
        let Ok(mut list) = read(&entry.path()) else {
            continue;
        };
        if let Some(at) = list.suggestion.iter().position(|one| one == done) {
            list.suggestion.remove(at);
            return write(&entry.path(), &list);
        }
    }
    Ok(())
}

#[test]
fn a_suggestion_finds_its_words_after_the_document_changed() {
    let text = "O erro é pequeno. Depois, o erro é grande 🙂.\nFim.";
    let at = text.rfind("erro").unwrap();
    let made = Suggestion::new("a.tex".into(), "Zé", text, at..at + 4, "desvio".into());
    let now = "Ação nova.\nO erro é pequeno. O erro cresce. Depois, o erro é grande 🙂.\nFim.";
    let place = made.place(now).unwrap();
    assert_eq!(place.start, now.rfind("erro").unwrap());
    assert_eq!(made.place("sem a palavra"), None);
    let new = Suggestion::new("a.tex".into(), "Zé", text, at..at, "grande ".into());
    assert_eq!(new.place(text), Some(at..at));
    assert_eq!(new.place("outro"), None);
    assert_eq!(
        Suggestion::new(String::new(), "", "", 0..0, "x".into()).place(""),
        None
    );
}

#[test]
fn each_person_has_a_file_that_goes_when_it_is_empty() {
    let root = tempfile::tempdir().unwrap();
    let make = |author: &str, after: &str| {
        Suggestion::new(
            "cap/um.tex".into(),
            author,
            "Olá\nmundo",
            0..4,
            after.into(),
        )
    };
    for (author, after) in [
        ("Zé da Ação 🙂", "Oi\n"),
        ("Zé da Ação 🙂", "E aí\n"),
        ("Bia", "Ei\n"),
    ] {
        add(root.path(), make(author, after)).unwrap();
    }
    let folder = root.path().join(FOLDER);
    fs::write(folder.join("broken.toml"), "not toml [").unwrap();
    let (found, broken) = all(root.path());
    assert_eq!(
        found.iter().map(|s| s.after.as_str()).collect::<Vec<_>>(),
        ["Ei\n", "Oi\n", "E aí\n"]
    );
    assert_eq!(broken, ["broken.toml"]);
    let text = fs::read_to_string(folder.join("ze-da-acao.toml")).unwrap();
    assert!(
        text.starts_with("# Suggested changes.") && text.contains("Olá"),
        "{text}"
    );
    fs::remove_file(folder.join("broken.toml")).unwrap();
    for one in &found {
        remove(root.path(), one).unwrap();
    }
    assert!(!folder.exists());
}
