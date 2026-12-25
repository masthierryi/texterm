//! Everything that writes to the disk goes through here.
//!
//! The idea: nothing is ever written over. The new text goes to a file beside, is taken
//! to the disk and only then takes the name of the old one, in an operation the system
//! does whole or does not do: a power cut leaves one or the other. When saving a
//! document, it first checks that who is there is still who was read.
//!
//! In: a path and who writes to it. Out: the file replaced, or an error with the old one
//! in place.
pub mod folders;
pub mod paths;
pub mod schema;
pub mod watch;
pub mod writer_lock;

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use paths::confined_path;

/// The `write_file` of the data of the program, in the folders of settings, cache and
/// recovery: first creates the folders that are missing, because a new installation has
/// none (`os error 3`). The documents of the person use `write_file`, which never creates
/// a folder.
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

/// Writes a temporary file beside `path`, ready to take its place. Keeps the permissions
/// of the file it replaces; a new one belongs only to the person.
pub fn stage_file(
    path: &Path,
    write: impl FnOnce(&mut fs::File) -> io::Result<()>,
) -> io::Result<tempfile::NamedTempFile> {
    stage(path, 0o600, write)
}

/// The document of the person about to be saved, beside the real file.
pub struct StagedDocument {
    temporary: tempfile::NamedTempFile,
    target: PathBuf,
}

impl StagedDocument {
    pub fn publish(self) -> io::Result<()> {
        self.temporary
            .persist(self.target)
            .map_err(|error| error.error)?;
        Ok(())
    }
}

/// Saves through a symbolic link instead of replacing it, and gives the usual permissions
/// to a new file.
pub fn stage_document(
    path: &Path,
    write: impl FnOnce(&mut fs::File) -> io::Result<()>,
) -> io::Result<StagedDocument> {
    let target = if path.is_symlink() {
        path.canonicalize()?
    } else {
        path.to_owned()
    };
    let temporary = stage(&target, 0o666, write)?;
    Ok(StagedDocument { temporary, target })
}

#[cfg_attr(not(unix), allow(unused_variables))]
fn stage(
    path: &Path,
    new_file_mode: u32,
    write: impl FnOnce(&mut fs::File) -> io::Result<()>,
) -> io::Result<tempfile::NamedTempFile> {
    let directory = path
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    #[cfg(unix)]
    let mut builder = tempfile::Builder::new();
    #[cfg(unix)]
    builder.permissions(
        <fs::Permissions as std::os::unix::fs::PermissionsExt>::from_mode(new_file_mode),
    );
    #[cfg(not(unix))]
    let builder = tempfile::Builder::new();
    let mut temporary = builder.tempfile_in(directory)?;
    #[cfg(unix)]
    if let Ok(replaced) = fs::metadata(path) {
        temporary
            .as_file()
            .set_permissions(replaced.permissions())?;
    }
    write(temporary.as_file_mut())?;
    temporary.as_file().sync_all()?;
    Ok(temporary)
}

pub fn sha256_hex(bytes: &[u8]) -> String {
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

/// The digest of the exact bytes the comparison was made with. Not existing is different
/// from being empty.
#[derive(Clone, PartialEq)]
pub struct DiskRevision {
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

/// Checks the file that actually left the place, also if it changed after the last read.
/// Never replaces the new file of another program, not even when undoing.
pub fn publish_checked(
    path: &Path,
    temp: Option<tempfile::NamedTempFile>,
    expected: Option<&str>,
) -> io::Result<()> {
    publish_checked_by(path, temp, expected, file_hash)
}

pub fn publish_checked_by(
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

#[cfg(unix)]
#[test]
fn document_saves_keep_symlinks_and_permissions() -> io::Result<()> {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let folder = tempfile::tempdir()?;
    let shared = folder.path().join("compartilhado.tex");
    let link = folder.path().join("tese.tex");
    fs::write(&shared, "antigo")?;
    fs::set_permissions(&shared, fs::Permissions::from_mode(0o664))?;
    symlink(&shared, &link)?;
    stage_document(&link, |file| io::Write::write_all(file, b"novo"))?.publish()?;
    assert!(link.is_symlink());
    assert_eq!(fs::read_to_string(&shared)?, "novo");
    assert_eq!(fs::metadata(&shared)?.permissions().mode() & 0o777, 0o664);
    Ok(())
}
