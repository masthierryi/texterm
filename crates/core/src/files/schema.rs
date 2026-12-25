//! A versão do formato de cada arquivo de ajustes (`schema_version`).
//!
//! Ideia central: não há migração. Um arquivo de outra versão ganha uma cópia
//! ao lado (`config.toml.v0.bak`) e é escrito de novo; quem chama decide se o
//! texto novo é só o padrão ou se aproveita o que ainda entende do antigo.
//! Migrar chave por chave custava 400 linhas que ninguém testava em uso.
//!
//! Entra o caminho, a versão deste programa e quem escreve o texto novo; sai
//! o texto, já nesta versão, e onde ficou a cópia. Os arquivos das versões
//! alfa não têm a chave: contam como versão 0.
use super::write_data_file;
use std::{
    fs, io,
    path::{Path, PathBuf},
};

pub const KEY: &str = "schema_version";

pub struct Opened {
    pub text: String,
    pub is_new: bool,
    /// A cópia do arquivo de outra versão.
    pub backup: Option<PathBuf>,
}

/// `write` recebe o texto antigo, quando há um de outra versão.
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
        // Um arquivo com erro de digitação não é de outra versão: quem o lê
        // mostra a linha errada, e nada se perde.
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
    // Um erro de digitação fica para quem digitou.
    fs::write(&path, "mine = ").unwrap();
    assert!(open(&path, 2, fresh).unwrap().backup.is_none());
    assert_eq!(fs::read_to_string(&path).unwrap(), "mine = ");
}
