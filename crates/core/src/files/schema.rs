//! The version of the format of each settings file (`schema_version`).
//!
//! The idea: there is no migration. A file of another version gets a copy beside it
//! (`config.toml.v0.bak`) and is written again; who calls decides whether the new text is
//! just the default or uses what it still understands of the old one. Migrating key by
//! key took 400 lines that nobody tested in use.
//!
//! In: the path, the version of this program and who writes the new text; out: the text,
//! already in this version, and where the copy went. The files of the alpha versions do
//! not have the key: they count as version 0.
use super::write_data_file;
use std::{
    fs, io,
    path::{Path, PathBuf},
};

pub const KEY: &str = "schema_version";

pub struct Opened {
    pub text: String,
    pub is_new: bool,
    /// The copy of the file of another version.
    pub backup: Option<PathBuf>,
}

/// `write` receives the old text, when there is one of another version.
pub fn open(
    path: &Path,
    version: i64,
    write: impl FnOnce(Option<&str>) -> String,
) -> io::Result<Opened> {
    let old = match fs::read_to_string(path) {
        Ok(text) => Some(text),
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => return Err(error),
    };
    let mut backup = None;
    if let Some(text) = &old {
        // A file with a typing mistake is not of another version: who reads it shows the
        // wrong line, and nothing is lost.
        let Ok(table) = text.parse::<toml::Table>() else {
            return Ok(Opened {
                text: text.clone(),
                is_new: false,
                backup,
            });
        };
        let found = table
            .get(KEY)
            .and_then(toml::Value::as_integer)
            .unwrap_or(0);
        if found == version {
            return Ok(Opened {
                text: text.clone(),
                is_new: false,
                backup,
            });
        }
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let mut copies = (0..).map(|n| match n {
            0 => path.with_file_name(format!("{name}.v{found}.bak")),
            n => path.with_file_name(format!("{name}.v{found}-{n}.bak")),
        });
        let free = copies.find(|copy| !copy.exists()).expect("endless");
        fs::copy(path, &free)?;
        backup = Some(free);
    }
    let text = crate::i18n::tr_comments(&write(old.as_deref()));
    write_data_file(path, |file| io::Write::write_all(file, text.as_bytes()))?;
    Ok(Opened {
        text,
        is_new: old.is_none(),
        backup,
    })
}

#[test]
fn another_version_is_copied_and_written_again() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("ação/a 🙂.toml");
    let fresh = |_: Option<&str>| "schema_version = 2\n".to_owned();
    let first = open(&path, 2, fresh).unwrap();
    assert!(first.is_new && first.backup.is_none());
    fs::write(&path, "schema_version = 2\nmine = 1").unwrap();
    assert_eq!(
        open(&path, 2, fresh).unwrap().text,
        "schema_version = 2\nmine = 1"
    );
    for old in ["mine = 'é'", "schema_version = 3\nmine = 'é'", "mine = 'é'"] {
        fs::write(&path, old).unwrap();
        let opened = open(&path, 2, |text| {
            assert_eq!(text, Some(old));
            fresh(None)
        });
        let opened = opened.unwrap();
        assert!(!opened.is_new);
        assert_eq!(fs::read_to_string(opened.backup.unwrap()).unwrap(), old);
        assert_eq!(fs::read_to_string(&path).unwrap(), "schema_version = 2\n");
    }
    // A typing mistake stays for who typed it.
    fs::write(&path, "mine = ").unwrap();
    assert!(open(&path, 2, fresh).unwrap().backup.is_none());
    assert_eq!(fs::read_to_string(&path).unwrap(), "mine = ");
}
