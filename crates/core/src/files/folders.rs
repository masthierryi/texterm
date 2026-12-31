//! Where the files of texterm itself are, and the name each project gets.
//!
//! The idea: three folders of the system with three lifetimes: settings, which people
//! carry; cache, which can be deleted; and local data, which cannot. A project is the
//! SHA-256 of its path, so that the name of the folder does not tell the name of the
//! work. In: nothing, or the folder of the project. Out: a path. In tests, a folder
//! apart.
use std::{
    io,
    path::{Path, PathBuf},
};

use super::{
    paths::{lookup_key, normalize},
    sha256_hex,
};

#[cfg(any(test, feature = "testing"))]
fn test_data() -> PathBuf {
    static DIR: std::sync::LazyLock<PathBuf> = std::sync::LazyLock::new(|| {
        let own = std::env::temp_dir().join(format!("texterm-tests-{}", std::process::id()));
        // The system gives the number of a finished process to another one.
        let _ = std::fs::remove_dir_all(&own);
        own
    });
    DIR.clone()
}

/// Every test has its own settings: a window open in one of them reloads `config.toml` when
/// it changes, and would take what the test beside it wrote.
#[cfg(any(test, feature = "testing"))]
fn test_config() -> PathBuf {
    let thread = std::thread::current();
    let name = thread.name().unwrap_or("shared").replace("::", ".");
    test_data().join("config").join(name).join("texterm")
}

pub fn config_dir() -> PathBuf {
    #[cfg(any(test, feature = "testing"))]
    {
        test_config()
    }
    #[cfg(not(any(test, feature = "testing")))]
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("texterm")
}

pub fn cache_dir() -> PathBuf {
    #[cfg(any(test, feature = "testing"))]
    {
        test_data().join("cache").join("texterm")
    }
    #[cfg(not(any(test, feature = "testing")))]
    dirs::cache_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("texterm")
}

pub fn local_dir() -> PathBuf {
    #[cfg(any(test, feature = "testing"))]
    {
        test_data().join("local").join("texterm")
    }
    #[cfg(not(any(test, feature = "testing")))]
    dirs::data_local_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("texterm")
}

/// A profile that does not exist can never turn a session into temporary data.
pub fn collaboration_dir() -> io::Result<PathBuf> {
    #[cfg(any(test, feature = "testing"))]
    {
        Ok(std::env::var_os("TEXTERM_TEST_COLLAB_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(local_dir))
    }
    #[cfg(not(any(test, feature = "testing")))]
    dirs::data_local_dir()
        .filter(|d| d.is_absolute())
        .map(|d| d.join("texterm"))
        .ok_or_else(|| io::Error::other("Local application data directory unavailable"))
}

pub fn project_hash(source: &Path) -> io::Result<String> {
    let path = match source.canonicalize() {
        Ok(path) => path,
        Err(e) if e.kind() == io::ErrorKind::NotFound => normalize(&std::path::absolute(source)?),
        Err(e) => return Err(e),
    };
    canonical_project_hash(&path)
}

/// The parents of a physical folder are already in canonical form. Opening them again may
/// ask for a permission that who uses the project does not have.
pub fn canonical_project_hash(path: &Path) -> io::Result<String> {
    let hash = sha256_hex(lookup_key(path)?.as_bytes());
    Ok(hash.chars().take(24).collect())
}
