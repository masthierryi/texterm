//! Named temporary documents, for a text that does not deserve a folder yet.
//!
//! The idea: only names registered here may expire, so putting unrelated files in the same
//! directory never schedules them for deletion. In: a name and a format. Out: the file, and
//! the ones that expired.
use crate::{
    files::{folders::local_dir, paths::same_source, write_data_file},
    format::Format,
};
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    time::Duration,
};

const LIFETIME: Duration = Duration::from_secs(3 * 24 * 3600);

pub fn folder() -> io::Result<PathBuf> {
    let dir = local_dir().join("temporary");
    fs::create_dir_all(&dir)?;
    if dir.is_symlink() {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    Ok(dir)
}

fn valid(name: &str) -> bool {
    !name.is_empty()
        && !name.ends_with(['.', ' '])
        && !name.contains(['/', '\\', ':'])
        && !name.contains(char::is_control)
        && Path::new(name).file_name().is_some_and(|n| n == name)
}

fn names(dir: &Path) -> io::Result<Vec<String>> {
    match fs::read_to_string(dir.with_extension("txt")) {
        Ok(s) => Ok(s.lines().filter(|s| valid(s)).map(String::from).collect()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e),
    }
}

fn store(dir: &Path, names: &[String]) -> io::Result<()> {
    write_data_file(&dir.with_extension("txt"), |file| {
        file.write_all(names.join("\n").as_bytes())
    })
}

pub fn recent() -> Vec<PathBuf> {
    let dir = local_dir().join("temporary");
    if dir.is_symlink() {
        return vec![];
    }
    names(&dir)
        .unwrap_or_default()
        .iter()
        .map(|name| dir.join(name))
        .filter(|p| p.is_file() && !p.is_symlink())
        .collect()
}

pub fn create(name: &str, format: Format) -> io::Result<PathBuf> {
    create_in(&folder()?, name, format)
}

fn create_in(dir: &Path, name: &str, format: Format) -> io::Result<PathBuf> {
    let mut name = name.trim().to_owned();
    if !valid(&name) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    if format != Format::Plain
        && !name
            .to_ascii_lowercase()
            .ends_with(&format!(".{}", format.extension()))
    {
        name.push('.');
        name.push_str(format.extension());
    }
    let path = dir.join(&name);
    let mut list = names(dir)?;
    fs::File::create_new(&path)?;
    list.retain(|old| old != &name);
    list.insert(0, name);
    store(dir, &list)?;
    Ok(path)
}

pub fn expire<'a>(open: impl Iterator<Item = &'a Path>) {
    let dir = local_dir().join("temporary");
    if dir.is_dir() && !dir.is_symlink() {
        let _ = cleanup(&dir, &open.collect::<Vec<_>>());
    }
}

fn cleanup(dir: &Path, open: &[&Path]) -> io::Result<()> {
    let mut list = names(dir)?;
    let before = list.len();
    list.retain(|name| {
        let path = dir.join(name);
        let meta = match path.symlink_metadata() {
            Ok(m) if m.is_file() => m,
            Ok(_) => return false,
            Err(e) => return e.kind() != io::ErrorKind::NotFound,
        };
        let expired = meta
            .modified()
            .ok()
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|age| age >= LIFETIME);
        !expired || open.iter().any(|p| same_source(p, &path)) || fs::remove_file(path).is_err()
    });
    if list.len() != before {
        store(dir, &list)?;
    }
    Ok(())
}

#[test]
fn only_expired_closed_registered_files_are_removed() -> io::Result<()> {
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path().join("docs");
    fs::create_dir(&dir)?;
    for bad in ["", "..", "../outside", r"..\outside", "a:b"] {
        assert!(create_in(&dir, bad, Format::Plain).is_err());
    }
    for format in [
        Format::Latex,
        Format::Typst,
        Format::Markdown,
        Format::Plain,
    ] {
        let path = create_in(&dir, "ç ã é 🙂", format)?;
        assert_eq!(Format::by_name(&path), format);
        fs::write(&path, "preserve")?;
        assert!(create_in(&dir, "ç ã é 🙂", format).is_err());
        assert_eq!(fs::read_to_string(path)?, "preserve");
    }
    let expired = create_in(&dir, "old.txt", Format::Plain)?;
    let open = create_in(&dir, "open", Format::Markdown)?;
    let other = dir.join("untracked");
    fs::write(&other, "safe")?;
    for p in [&expired, &open, &other] {
        fs::File::options()
            .write(true)
            .open(p)?
            .set_modified(std::time::SystemTime::now() - LIFETIME)?;
    }
    cleanup(&dir, &[&open])?;
    assert!(!expired.exists() && open.exists() && other.exists());
    fs::write(&open, "new edit")?;
    cleanup(&dir, &[])?;
    assert!(open.exists());
    assert_eq!(names(&dir)?.len(), 5);
    Ok(())
}
