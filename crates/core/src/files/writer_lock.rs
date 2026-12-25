//! The window has a shared lock, which excludes the server, even the first time it
//! starts. The lock file stays in place: deleting it while locked would let another
//! program lock a different file with the same name.
use super::{
    folders::{canonical_project_hash, collaboration_dir},
    paths,
};
use std::{
    fs::{self, File, OpenOptions, TryLockError},
    io,
    path::{Path, PathBuf},
};

fn at(path: &Path) -> impl FnOnce(io::Error) -> io::Error + '_ {
    move |e| io::Error::new(e.kind(), format!("writer lock {}: {e}", path.display()))
}

struct Lease(File);

impl Drop for Lease {
    fn drop(&mut self) {
        // A process born at the same time may inherit the open file until the exec. The
        // lock is released at the end of the operation even in that interval.
        let _ = self.0.unlock();
    }
}

fn lock(path: &Path, exclusive: bool) -> io::Result<Lease> {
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
    Ok(Lease(file))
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
    _locks: Vec<Lease>,
}

impl ProjectWriter {
    pub fn acquire(project: &Path) -> io::Result<Self> {
        let root = canonical_project(project)?;
        Self::leases(&root, true)
    }

    /// Saving may reach a deeper file or a new path, without an open project. All the
    /// projects that may contain it are locked before writing.
    pub fn local(path: &Path) -> io::Result<Self> {
        let absolute = std::path::absolute(path)?;
        let mut dir = absolute.as_path();
        while !dir.try_exists()? || !dir.is_dir() {
            dir = dir.parent().ok_or(io::ErrorKind::NotFound)?;
        }
        Self::leases(&dir.canonicalize()?, false)
    }

    /// Only a hint for the screen. Who changes something still needs the real lock.
    pub fn server_active(project: &Path) -> io::Result<bool> {
        let base = collaboration_dir()?.join("collab");
        for dir in canonical_project(project)?.ancestors() {
            let key = canonical_project_hash(dir)?;
            let file = match File::open(base.join(format!("{key}.lock"))) {
                Ok(file) => file,
                Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
                Err(e) => return Err(e),
            };
            match file.try_lock_shared() {
                Ok(()) => drop(Lease(file)),
                Err(TryLockError::WouldBlock) => return Ok(true),
                Err(TryLockError::Error(e)) => return Err(e),
            }
        }
        Ok(false)
    }

    fn leases(dir: &Path, server: bool) -> io::Result<Self> {
        // A lock beside does not create the metadata folder before the migration.
        let base = collaboration_dir()?.join("collab");
        fs::create_dir_all(&base).map_err(at(&base))?;
        let mut locks = Vec::new();
        for ancestor in dir.ancestors() {
            let exclusive = server && ancestor == dir;
            let key = canonical_project_hash(ancestor)?;
            locks.push(lock(&base.join(format!("{key}.lock")), exclusive)?);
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
        #[cfg(windows)]
        {
            use crate::files::folders::project_hash;
            let canonical = root.path().canonicalize()?;
            let alias = PathBuf::from(root.path().to_string_lossy().to_uppercase());
            assert_eq!(project_hash(&canonical)?, project_hash(&alias)?);
            assert!(
                matches!(ProjectWriter::acquire(&alias), Err(e) if e.kind()==io::ErrorKind::WouldBlock)
            );
        }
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
