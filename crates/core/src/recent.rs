//! Os projetos abertos por último, do mais novo para o mais antigo.
//!
//! Um arquivo de texto (`recent.toml`, na pasta de dados desta máquina) com o
//! caminho e o instante de cada um. Não vai para o Git nem para outro
//! computador: a lista diz respeito a esta máquina. Abrir um projeto chama
//! `add`; a tela inicial lê com `load` e tira com `remove`.
use crate::files::{folders::local_dir, write_data_file};
use serde::{Deserialize, Serialize};
use std::{
    io,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

/// Quantos a lista guarda. Além disso a pessoa procura pela pasta.
const MOST: usize = 40;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Recent {
    pub path: PathBuf,
    /// Segundos desde 1970.
    pub opened: u64,
}

#[derive(Default, Serialize, Deserialize)]
struct File {
    #[serde(default)]
    projects: Vec<Recent>,
}

fn file() -> PathBuf {
    local_dir().join("recent.toml")
}

/// Um arquivo ausente ou estragado é uma lista vazia: nada se perde com isso.
pub fn load() -> Vec<Recent> {
    read(&file())
}

fn read(file: &Path) -> Vec<Recent> {
    let text = std::fs::read_to_string(file).unwrap_or_default();
    toml::from_str::<File>(&text).unwrap_or_default().projects
}

fn write(file: &Path, projects: Vec<Recent>) -> io::Result<()> {
    let text = toml::to_string_pretty(&File { projects }).map_err(io::Error::other)?;
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder)?;
    }
    write_data_file(file, |out| io::Write::write_all(out, text.as_bytes()))
}

pub fn add(path: &Path) -> io::Result<()> {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    add_to(&file(), path, now.unwrap_or_default().as_secs())
}

fn add_to(file: &Path, path: &Path, opened: u64) -> io::Result<()> {
    let mut all = read(file);
    all.retain(|own| own.path != path);
    let path = path.to_owned();
    all.insert(0, Recent { path, opened });
    all.truncate(MOST);
    write(file, all)
}

pub fn remove(path: &Path) -> io::Result<()> {
    let mut all = load();
    all.retain(|own| own.path != path);
    write(&file(), all)
}

#[test]
fn the_last_opened_comes_first_and_only_once() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("dados/recent.toml");
    assert!(read(&file).is_empty());
    for (i, name) in ["/a", "/ação 😀", "/a"].into_iter().enumerate() {
        add_to(&file, Path::new(name), i as u64).unwrap();
    }
    let paths: Vec<_> = read(&file)
        .into_iter()
        .map(|p| (p.path, p.opened))
        .collect();
    assert_eq!(paths, [("/a".into(), 2), ("/ação 😀".into(), 1)]);
    for i in 0..60 {
        add_to(&file, &PathBuf::from(format!("/{i}")), i).unwrap();
    }
    assert_eq!(read(&file).len(), MOST);
    std::fs::write(&file, "não é toml =").unwrap();
    assert!(read(&file).is_empty());
}
