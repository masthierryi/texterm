//! The files of a package of a style, from a ZIP or from a folder, all of them in memory.
//!
//! The idea: a package comes from a stranger. Nothing goes to the disk while a file may
//! still be refused, and no size that the ZIP says is believed: what counts are the bytes
//! that come out. In: the bytes of a ZIP, or a folder. Out: the content of each file by
//! its path, or why the package was refused.
use crate::i18n::{message, tr};
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Cursor, Read, Write},
    path::Path,
};
use zip::{CompressionMethod, ZipArchive};

pub type Files = BTreeMap<String, Vec<u8>>;

/// What a whole package may have, and what each picture may.
const BYTES: usize = 20 * 1024 * 1024;
const COUNT: usize = 500;
const DEPTH: usize = 6;

fn refused(why: &str, name: &str) -> String {
    message(tr(why), "name", name)
}

/// A path that is the same file on every system, and inside the package.
pub fn is_safe(path: &str) -> bool {
    let is_reserved = |part: &str| {
        let stem = part.split('.').next().unwrap_or_default();
        let stem = stem.trim_end().to_ascii_lowercase();
        let numbered = |name: &str| {
            let number = stem.strip_prefix(name);
            number.is_some_and(|n| n.len() == 1 && n.as_bytes()[0].is_ascii_digit())
        };
        ["con", "prn", "aux", "nul"].contains(&stem.as_str()) || numbered("com") || numbered("lpt")
    };
    path.len() <= 160
        && path.split('/').count() <= DEPTH
        && path.split('/').all(|part| {
            !part.is_empty()
                && !part.starts_with([' ', '.'])
                && !part.ends_with([' ', '.'])
                && !is_reserved(part)
                && part
                    .chars()
                    .all(|c| c.is_alphanumeric() || " -_.()+".contains(c))
        })
}

/// Joins the files and counts what they take.
#[derive(Default)]
struct Gathered {
    files: Files,
    bytes: usize,
}

impl Gathered {
    fn add(&mut self, name: &str, content: impl Read) -> Result<(), String> {
        if !is_safe(name) {
            return Err(refused("The name of a file is not accepted: {name}", name));
        }
        let lower = name.to_lowercase();
        if self.files.keys().any(|known| known.to_lowercase() == lower) {
            return Err(refused("Two files have the same name: {name}", name));
        }
        if self.files.len() == COUNT {
            return Err(tr("The package has more than 500 files").into());
        }
        let mut bytes = Vec::new();
        let room = BYTES - self.bytes;
        content
            .take(room as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| refused("A file is damaged: {name}", name))?;
        if bytes.len() > room {
            return Err(tr("The package has more than 20 MB").into());
        }
        self.bytes += bytes.len();
        self.files.insert(name.to_owned(), bytes);
        Ok(())
    }
}

/// How many files the end of the ZIP says there are. The reader keeps one of each name, and
/// this is how a repeated one is found.
fn count(bytes: &[u8], comment: usize) -> Option<usize> {
    let end = bytes.get(bytes.len().checked_sub(22 + comment)?..)?;
    let is_end = end.starts_with(b"PK\x05\x06");
    is_end.then(|| usize::from(u16::from_le_bytes([end[10], end[11]])))
}

pub fn unzip(bytes: &[u8]) -> Result<Files, String> {
    let broken = || tr("The file is not a ZIP that can be read").to_owned();
    if bytes.len() > BYTES {
        return Err(tr("The package has more than 20 MB").into());
    }
    let mut zip = ZipArchive::new(Cursor::new(bytes)).map_err(|_| broken())?;
    if zip.is_empty() {
        return Err(broken());
    }
    if count(bytes, zip.comment().len()) != Some(zip.len()) {
        return Err(tr("The list of files of the ZIP is not consistent").into());
    }
    let mut gathered = Gathered::default();
    for i in 0..zip.len() {
        // A file that has to be decrypted also fails here.
        let file = zip.by_index(i).map_err(|_| broken())?;
        let name = file.name().map_err(|_| broken())?.into_owned();
        if file.is_symlink() {
            return Err(refused("The package has a link: {name}", &name));
        }
        if !matches!(
            file.compression(),
            CompressionMethod::Stored | CompressionMethod::Deflated
        ) {
            return Err(broken());
        }
        if let Some(folder) = name.strip_suffix('/') {
            if !is_safe(folder) {
                return Err(refused("The name of a file is not accepted: {name}", &name));
            }
            continue;
        }
        gathered.add(&name, file)?;
    }
    Ok(without_folder(gathered.files))
}

/// Reads no more of the file than a package may have.
pub fn open_zip(path: &Path) -> Result<Files, String> {
    let mut bytes = Vec::new();
    fs::File::open(path)
        .and_then(|file| file.take(BYTES as u64 + 1).read_to_end(&mut bytes))
        .map_err(|error| error.to_string())?;
    unzip(&bytes)
}

/// A ZIP made from a folder usually has the folder itself, and the package is inside it.
fn without_folder(files: Files) -> Files {
    let first = files.keys().next().and_then(|name| name.split_once('/'));
    let Some((folder, _)) = first else {
        return files;
    };
    let folder = format!("{folder}/");
    if files.contains_key("style.toml") || !files.keys().all(|name| name.starts_with(&folder)) {
        return files;
    }
    let inside = files.into_iter();
    inside
        .filter_map(|(name, bytes)| Some((name.strip_prefix(&folder)?.to_owned(), bytes)))
        .collect()
}

pub fn read_folder(root: &Path) -> Result<Files, String> {
    let mut gathered = Gathered::default();
    let mut pending = vec![String::new()];
    while let Some(folder) = pending.pop() {
        let entries = fs::read_dir(root.join(&folder)).map_err(|error| error.to_string())?;
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            // What a system or an editor leaves in every folder.
            if name.starts_with('.') || ["Thumbs.db", "desktop.ini"].contains(&name.as_str()) {
                continue;
            }
            let name = format!("{folder}{name}");
            let kind = entry.file_type().map_err(|error| error.to_string())?;
            if kind.is_symlink() {
                return Err(refused("The package has a link: {name}", &name));
            } else if kind.is_dir() {
                if name.split('/').count() >= DEPTH {
                    return Err(refused("The name of a file is not accepted: {name}", &name));
                }
                pending.push(format!("{name}/"));
            } else {
                let file = fs::File::open(entry.path()).map_err(|error| error.to_string())?;
                gathered.add(&name, file)?;
            }
        }
    }
    Ok(gathered.files)
}

pub fn write_folder(root: &Path, files: &Files) -> io::Result<()> {
    for (name, bytes) in files {
        let path = root.join(name);
        fs::create_dir_all(path.parent().unwrap_or(root))?;
        fs::write(path, bytes)?;
    }
    Ok(())
}

/// The same files always make the same bytes: the ZIP says no date.
pub fn zip(files: &Files) -> io::Result<Vec<u8>> {
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .last_modified_time(zip::DateTime::default());
    for (name, bytes) in files {
        writer.start_file(name.as_str(), options)?;
        writer.write_all(bytes)?;
    }
    Ok(writer.finish()?.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn package(names: &[&str]) -> Files {
        let file = |name: &&str| ((*name).to_owned(), name.as_bytes().to_vec());
        names.iter().map(file).collect()
    }

    #[test]
    fn a_zip_gives_back_its_files() {
        let files = package(&["style.toml", "assets/ação.svg"]);
        let bytes = zip(&files).unwrap();
        assert_eq!(bytes, zip(&files).unwrap());
        assert_eq!(unzip(&bytes).unwrap(), files);
        let inside = package(&["mine/style.toml", "mine/assets/a.svg"]);
        let names: Vec<_> = unzip(&zip(&inside).unwrap()).unwrap().into_keys().collect();
        assert_eq!(names, ["assets/a.svg", "style.toml"]);
        let folder = tempfile::tempdir().unwrap();
        write_folder(folder.path(), &files).unwrap();
        fs::write(folder.path().join(".DS_Store"), "x").unwrap();
        assert_eq!(read_folder(folder.path()).unwrap(), files);
    }

    #[test]
    fn hostile_names_are_refused() {
        for name in [
            "../style.toml",
            "a/../../b",
            "/etc/passwd",
            "C:/windows/a",
            "a\\b",
            "\\\\server\\share",
            "a//b",
            "./a",
            "nul",
            "aux.toml",
            "assets/COM1.png",
            "name.",
            "name ",
            "a:stream",
            "a\0b",
            ".hidden",
            "a/b/c/d/e/f/g",
        ] {
            assert!(!is_safe(name), "{name:?}");
            assert!(unzip(&zip(&package(&["style.toml", name])).unwrap()).is_err());
        }
        assert!(unzip(&zip(&package(&["a.png", "A.PNG"])).unwrap()).is_err());
        for name in ["console.toml", "assets/coração (1).svg", "com10.png"] {
            assert!(is_safe(name), "{name:?}");
        }
    }

    #[test]
    fn a_repeated_name_a_link_and_garbage_are_refused() {
        // The writer does not repeat a name: it is changed in the bytes.
        let mut twice = zip(&package(&["a.toml", "b.toml"])).unwrap();
        for i in 0..twice.len() - 6 {
            if twice[i..].starts_with(b"b.toml") {
                twice[i] = b'a';
            }
        }
        assert!(unzip(&twice).is_err());

        let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let options = zip::write::SimpleFileOptions::default();
        writer
            .add_symlink("a.toml", "/etc/passwd", options)
            .unwrap();
        assert!(unzip(&writer.finish().unwrap().into_inner()).is_err());

        let whole = zip(&package(&["style.toml", "look.toml"])).unwrap();
        assert!(unzip(b"").is_err() && unzip(b"PK").is_err());
        for cut in 0..whole.len() {
            assert!(unzip(&whole[..cut]).is_err(), "{cut}");
        }
        // Any wrong byte is refused or read, and never ends the program.
        for i in 0..whole.len() {
            let mut wrong = whole.clone();
            wrong[i] ^= 0xff;
            let _ = unzip(&wrong);
        }
    }

    #[test]
    fn a_small_zip_does_not_open_into_a_large_one() {
        let bomb = Files::from([("a.png".to_owned(), vec![0; BYTES + 1])]);
        let bytes = zip(&bomb).unwrap();
        assert!(bytes.len() < 100_000);
        assert!(unzip(&bytes).unwrap_err().contains("20 MB"));
        // The size it says does not matter.
        let mut lying = bytes.clone();
        let said = (BYTES as u32 + 1).to_le_bytes();
        for i in 0..lying.len() - 4 {
            if lying[i..i + 4] == said {
                lying[i..i + 4].copy_from_slice(&1u32.to_le_bytes());
            }
        }
        assert_ne!(lying, bytes);
        assert!(unzip(&lying).is_err());
        let many: Vec<String> = (0..=COUNT).map(|i| format!("{i}.svg")).collect();
        let many: Vec<&str> = many.iter().map(String::as_str).collect();
        assert!(unzip(&zip(&package(&many)).unwrap()).is_err());
    }
}
