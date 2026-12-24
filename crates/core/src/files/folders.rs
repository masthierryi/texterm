//! Onde ficam os arquivos do próprio texterm, e o nome que cada projeto recebe.
//!
//! Ideia central: três pastas do sistema com três durações: configurações, que se
//! levam; cache, que se pode apagar; e dados locais, que não. Um projeto é o resumo
//! SHA-256 do seu caminho, para o nome da pasta não contar o nome do trabalho.
//! Entra: nada, ou a pasta do projeto. Sai: um caminho. Nos testes, uma pasta à parte.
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
        std::env::temp_dir().join(format!("texterm-tests-{}", std::process::id()))
    });
    DIR.clone()
}

pub fn config_dir() -> PathBuf {
    #[cfg(any(test, feature = "testing"))]
    {
        test_data().join("config").join("texterm")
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

/// A missing profile must never turn a persistent session into temporary data.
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

/// Ancestors of a physical directory are already canonical. Opening them
/// again may require permissions that a user of the project doesn't have.
pub fn canonical_project_hash(path: &Path) -> io::Result<String> {
    let hash = sha256_hex(lookup_key(path)?.as_bytes());
    Ok(hash.chars().take(24).collect())
}
