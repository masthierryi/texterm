//! Everything that writes to disk: atomic saves, checked replacement, hashes.
pub mod folders;
pub mod paths;
pub mod writer_lock;

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use paths::confined_path;

/// `write_file` for app data under the config, cache or recovery folders:
/// creates missing parents first, since a fresh install has none of them yet
/// (`os error 3`). User documents keep `write_file`, which never creates folders.
pub fn write_data_file(
    path: &Path,
    write: impl FnOnce(&mut fs::File) -> io::Result<()>,
) -> io::Result<()> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)?;
    }
    write_file(path, write)
}

pub fn write_file(
    path: &Path,
    write: impl FnOnce(&mut fs::File) -> io::Result<()>,
) -> io::Result<()> {
    stage_file(path, write)?
        .persist(path)
        .map_err(|error| error.error)?;
    Ok(())
}
pub fn stage_file(
    path: &Path,
    write: impl FnOnce(&mut fs::File) -> io::Result<()>,
) -> io::Result<tempfile::NamedTempFile> {
    let directory = path
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let mut temporary = tempfile::NamedTempFile::new_in(directory)?;
    write(temporary.as_file_mut())?;
    temporary.as_file().sync_all()?;
    Ok(temporary)
}

pub(crate) fn copy_missing(source: &Path, target: &Path) -> io::Result<()> {
    let meta = match fs::symlink_metadata(source) {
        Ok(meta) => meta,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    if meta.is_dir() {
        fs::create_dir_all(target)?;
        for child in fs::read_dir(source)? {
            let child = child?;
            copy_missing(&child.path(), &target.join(child.file_name()))?;
        }
    } else if meta.is_file() && !target.try_exists()? {
        fs::create_dir_all(target.parent().unwrap())?;
        write_file(target, |out| {
            io::copy(&mut fs::File::open(source)?, out).map(|_| ())
        })?;
    }
    Ok(())
}

pub(crate) fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    format!("{:x}", Sha256::digest(bytes))
}

fn file_hash(path: &Path) -> io::Result<String> {
    use sha2::{Digest, Sha256};
    if !fs::symlink_metadata(path)?.is_file() {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut digest = Sha256::new();
    io::copy(&mut fs::File::open(path)?, &mut digest)?;
    Ok(format!("{:x}", digest.finalize()))
}

/// Digest the exact bytes used to build a comparison. Absence is distinct from an empty file.
#[derive(Clone, PartialEq)]
pub(crate) struct DiskRevision {
    root: PathBuf,
    hash: Option<String>,
}

impl DiskRevision {
    pub fn new(root: &Path, bytes: Option<&[u8]>) -> Self {
        Self {
            root: root.into(),
            hash: bytes.map(sha256_hex),
        }
    }

    pub fn matches(&self, name: &str) -> bool {
        match confined_path(&self.root, Path::new(name)).and_then(|path| file_hash(&path)) {
            Ok(hash) => self.hash.as_ref() == Some(&hash),
            Err(e) => e.kind() == io::ErrorKind::NotFound && self.hash.is_none(),
        }
    }
}

/// Verify the actual displaced file, including changes racing the last read.
/// Never replace a second writer's new file, even during rollback.
pub(crate) fn publish_checked(
    path: &Path,
    temp: Option<tempfile::NamedTempFile>,
    expected: Option<&str>,
) -> io::Result<()> {
    publish_checked_by(path, temp, expected, file_hash)
}

pub(crate) fn publish_checked_by(
    path: &Path,
    temp: Option<tempfile::NamedTempFile>,
    expected: Option<&str>,
    hash: impl FnOnce(&Path) -> io::Result<String>,
) -> io::Result<()> {
    let previous = if expected.is_some() {
        let parent = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
        let parked = tempfile::NamedTempFile::new_in(parent)?.into_temp_path();
        fs::rename(path, &parked)?;
        Some(parked)
    } else {
        None
    };
    let publish = || -> io::Result<()> {
        if let Some(parked) = &previous
            && Some(hash(parked)?.as_str()) != expected
        {
            return Err(io::Error::other("File changed on disk. Review again."));
        }
        if let Some(tmp) = temp {
            tmp.persist_noclobber(path)?;
        } else if path.try_exists()? {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        Ok(())
    };
    if let Err(e) = publish() {
        if let Some(previous) = previous
            && let Err(err) = previous.persist_noclobber(path)
        {
            let mut parked = err.path;
            parked.disable_cleanup(true);
            return Err(io::Error::other(format!(
                "Another file arrived during write-back. Previous version retained at {}",
                parked.display()
            )));
        }
        return Err(e);
    }
    Ok(())
}

#[test]
fn checked_publication_restores_racing_edit_and_refuses_new_file() -> io::Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("ç ã é 🦀.tex");
    fs::write(&path, "external")?;
    for expected in [None, Some(sha256_hex(b"old"))] {
        let tmp = tempfile::NamedTempFile::new_in(dir.path())?;
        assert!(publish_checked(&path, Some(tmp), expected.as_deref()).is_err());
        assert_eq!(fs::read_to_string(&path)?, "external");
    }
    Ok(())
}

#[test]
fn data_files_create_missing_parents_but_documents_do_not() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("styles").join("nested").join("tui.toml");
    assert!(write_file(&path, |f| io::Write::write_all(f, b"x")).is_err());
    write_data_file(&path, |f| io::Write::write_all(f, b"border_width = 1.0")).unwrap();
    assert_eq!(fs::read_to_string(path).unwrap(), "border_width = 1.0");
}
