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

/// Um perfil que não existe nunca pode transformar uma sessão em dado temporário.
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

/// Os pais de uma pasta física já estão na forma canônica. Abri-los de novo pode pedir
/// uma permissão que quem usa o projeto não tem.
pub fn canonical_project_hash(path: &Path) -> io::Result<String> {
    let hash = sha256_hex(lookup_key(path)?.as_bytes());
    Ok(hash.chars().take(24).collect())
}
