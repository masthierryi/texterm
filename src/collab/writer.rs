//! Shared GUI leases exclude the server, including during the first-ever
//! server startup. Keep lock files in place: unlinking a locked file would
//! allow a second writer to acquire a different inode.
use crate::sync::paths;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions, TryLockError},
    io,
    path::{Path, PathBuf},
};

fn at(path: &Path) -> impl FnOnce(io::Error) -> io::Error + '_ {
    move |e| {
        io::Error::new(
            e.kind(),
            format!(
                "writer lock {}: {e}",
                super::redact(&path.to_string_lossy())
            ),
        )
    }
}

fn lock(path: &Path, exclusive: bool) -> io::Result<File> {
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)
        .map_err(at(path))?;
    let result = if exclusive {
        file.try_lock()
    } else {
        file.try_lock_shared()
    };
    result.map_err(|error| match error {
        TryLockError::WouldBlock => io::Error::new(
            io::ErrorKind::WouldBlock,
            "Project is in use by another writer. Stop texterm serve before saving locally.",
        ),
        TryLockError::Error(e) => e,
    })?;
    Ok(file)
}

pub fn canonical_project(root: &Path) -> io::Result<PathBuf> {
    let root = paths::canonical_source(root, Path::new("."))?;
    if !root.is_dir() {
        return Err(io::ErrorKind::NotADirectory.into());
    }
    Ok(root)
}

#[must_use = "hold the guard until the write completes"]
pub struct ProjectWriter {
    _locks: Vec<File>,
}

impl ProjectWriter {
    pub fn acquire(project: &Path) -> io::Result<Self> {
        let root = canonical_project(project)?;
        let mut guard = Self::leases(&root, true)?;
        // Also exclude servers under other user accounts or on shared storage.
        let dir = paths::confined_path(&root, Path::new(".texterm"))?;
        fs::create_dir_all(&dir).map_err(at(&dir))?;
        guard._locks.push(lock(&dir.join("writer.lock"), true)?);
        Ok(guard)
    }

    /// A save can target a nested file or a new path, even with no GUI
    /// project open. Lease every possible containing project before writing.
    pub fn local(path: &Path) -> io::Result<Self> {
        let absolute = std::path::absolute(path)?;
        let mut dir = absolute.as_path();
        while !dir.try_exists()? || !dir.is_dir() {
            dir = dir.parent().ok_or(io::ErrorKind::NotFound)?;
        }
        Self::leases(&dir.canonicalize()?, false)
    }

    fn leases(dir: &Path, server: bool) -> io::Result<Self> {
        // These are transient coordination handles, not app configuration.
        // A headless process may have no write access to the GUI profile.
        #[cfg(windows)]
        let base = std::env::temp_dir().join("texterm-writer-locks");
        #[cfg(not(windows))]
        let base = dirs::runtime_dir()
            .unwrap_or_else(crate::config::local_dir)
            .join("texterm-writer-locks");
        fs::create_dir_all(&base).map_err(at(&base))?;
        let mut locks = Vec::new();
        for ancestor in dir.ancestors() {
            let exclusive = server && ancestor == dir;
            let key = Sha256::digest(paths::lookup_key(ancestor)?.as_bytes());
            locks.push(lock(&base.join(format!("{key:x}.lock")), exclusive)?);
            if !exclusive {
                let marker = ancestor.join(".texterm").join("writer.lock");
                if marker.try_exists().map_err(at(&marker))? {
                    locks.push(lock(&marker, false)?);
                }
            }
        }
        Ok(Self { _locks: locks })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exclusive_across_aliases_local_saves_and_restarts() -> io::Result<()> {
        let root = tempfile::tempdir()?;
        let nested = root.path().join("ç ã é 😀");
        fs::create_dir(&nested)?;
        let path = nested.join("paper.tex");
        let _server = ProjectWriter::acquire(root.path())?;
        assert!(
            matches!(ProjectWriter::acquire(&nested.join("..")), Err(e) if e.kind() == io::ErrorKind::WouldBlock)
        );
        assert!(
            matches!(ProjectWriter::local(&path), Err(e) if e.kind() == io::ErrorKind::WouldBlock)
        );
        drop(_server);
        let gui = ProjectWriter::local(&path)?;
        assert!(ProjectWriter::acquire(root.path()).is_err());
        drop(gui);
        drop(ProjectWriter::acquire(root.path())?);
        Ok(())
    }
}
