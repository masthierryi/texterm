//! Local, content-addressed project snapshots.
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use flate2::{Compression, write::ZlibEncoder};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tempfile::NamedTempFile;

const MAX_BYTES: u64 = 5 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum Trigger {
    Session,
    Auto20m,
    Checkpoint,
    PreRestore,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Snapshot {
    pub id: u64,
    /// Milliseconds since the Unix epoch.
    pub timestamp: u64,
    pub trigger: Trigger,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    pub pinned: bool,
    pub files: BTreeMap<String, String>,
}

fn sha256(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn utf8(path: &Path) -> io::Result<&str> {
    path.to_str()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "non-UTF-8 history path"))
}

pub struct History {
    root: PathBuf,
    dir: PathBuf,
}

impl History {
    pub fn new(project: &Path) -> io::Result<Self> {
        Self::in_cache(project, &crate::config::cache_dir())
    }

    fn in_cache(project: &Path, cache: &Path) -> io::Result<Self> {
        let root = project.canonicalize()?;
        let id = sha256(utf8(&root)?.as_bytes());
        let dir = cache.join("texterm").join("history").join(id);
        Ok(Self { root, dir })
    }

    pub fn snapshots(&self) -> io::Result<Vec<Snapshot>> {
        match File::open(self.dir.join("manifest.json")) {
            Ok(file) => Ok(serde_json::from_reader(io::BufReader::new(file))?),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(e) => Err(e),
        }
    }

    pub fn snapshot(
        &self,
        trigger: Trigger,
        label: Option<String>,
        pinned: bool,
    ) -> io::Result<Snapshot> {
        let blobs = self.dir.join("blobs");
        fs::create_dir_all(&blobs)?;
        // Serialize writers across windows even when the manifest is replaced.
        let lock = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(self.dir.join("history.lock"))?;
        lock.lock()?;
        let mut manifest = self.snapshots()?;
        let mut snapshot = Snapshot {
            id: manifest.last().map_or(1, |last| last.id + 1),
            timestamp: SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .map_err(io::Error::other)?
                .as_millis() as u64,
            trigger,
            label,
            pinned,
            files: BTreeMap::new(),
        };
        collect(&self.root, "", &blobs, &mut snapshot.files)?;
        manifest.push(snapshot.clone());
        let mut temp = NamedTempFile::new_in(&self.dir)?;
        temp.write_all(&serde_json::to_vec(&manifest)?)?;
        temp.persist(self.dir.join("manifest.json"))?;
        Ok(snapshot)
    }
}

fn collect(
    dir: &Path,
    prefix: &str,
    blobs: &Path,
    files: &mut BTreeMap<String, String>,
) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let path = entry.path();
        if kind.is_dir() {
            let name = entry.file_name();
            let name = utf8(Path::new(&name))?;
            if name.starts_with('.')
                || matches!(
                    name.to_ascii_lowercase().as_str(),
                    "build" | "target" | "out" | "dist" | "node_modules"
                )
            {
                continue;
            }
            collect(&path, &format!("{prefix}{name}/"), blobs, files)?;
        } else if kind.is_file()
            && path
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| {
                    matches!(
                        ext.to_ascii_lowercase().as_str(),
                        "tex" | "bib" | "cls" | "sty" | "md" | "typ"
                    )
                })
            && entry.metadata()?.len() <= MAX_BYTES
        {
            let mut bytes = Vec::new();
            File::open(&path)?
                .take(MAX_BYTES + 1)
                .read_to_end(&mut bytes)?;
            if bytes.len() as u64 > MAX_BYTES {
                continue;
            }
            let hash = sha256(&bytes);
            let blob = blobs.join(format!("{hash}.zlib"));
            if !blob.try_exists()? {
                let temp = NamedTempFile::new_in(blobs)?;
                let mut encoder = ZlibEncoder::new(temp, Compression::default());
                encoder.write_all(&bytes)?;
                encoder.finish()?.persist(blob)?;
            }
            let name = entry.file_name();
            files.insert(format!("{prefix}{}", utf8(Path::new(&name))?), hash);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::read::ZlibDecoder;

    fn fixture() -> (tempfile::TempDir, History) {
        let tmp = tempfile::tempdir().unwrap();
        let project = tmp.path().join("projeto ç ã é 🦀");
        fs::create_dir(&project).unwrap();
        let history = History::in_cache(&project, tmp.path()).unwrap();
        (tmp, history)
    }

    #[test]
    fn identical_snapshots_reuse_zlib_blob() {
        let (_tmp, history) = fixture();
        fs::write(history.root.join("main.tex"), b"abc").unwrap();
        let first = history.snapshot(Trigger::Session, None, false).unwrap();
        let hash = &first.files["main.tex"];
        assert_eq!(
            hash,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        let blobs = history.dir.join("blobs");
        let path = blobs.join(format!("{hash}.zlib"));
        File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(SystemTime::UNIX_EPOCH)
            .unwrap();
        let next = history.snapshot(Trigger::Auto20m, None, false).unwrap();
        assert_eq!(first.files, next.files);
        assert_ne!(first.id, next.id);
        assert_eq!(fs::read_dir(blobs).unwrap().count(), 1);
        assert_eq!(
            path.metadata().unwrap().modified().unwrap(),
            SystemTime::UNIX_EPOCH
        );
        let mut decoded = Vec::new();
        ZlibDecoder::new(File::open(path).unwrap())
            .read_to_end(&mut decoded)
            .unwrap();
        assert_eq!(decoded, b"abc");
    }

    #[test]
    fn manifest_round_trip() {
        let (tmp, history) = fixture();
        let first = history
            .snapshot(Trigger::Checkpoint, Some("revisão".into()), true)
            .unwrap();
        let next = history.snapshot(Trigger::PreRestore, None, false).unwrap();
        let reopened = History::in_cache(&history.root.join("."), tmp.path()).unwrap();
        assert_eq!(reopened.snapshots().unwrap(), [first, next]);
    }

    #[test]
    fn unicode_paths_use_forward_slashes() {
        let (_tmp, history) = fixture();
        let sub = history.root.join("seção");
        fs::create_dir(&sub).unwrap();
        fs::write(sub.join("ç ã é 🦀.tex"), "olá").unwrap();
        history.snapshot(Trigger::Session, None, false).unwrap();
        let snapshots = history.snapshots().unwrap();
        assert_eq!(
            snapshots[0].files["seção/ç ã é 🦀.tex"],
            sha256("olá".as_bytes())
        );
    }

    #[test]
    fn filters_project_files() {
        let (_tmp, history) = fixture();
        for dir in [".git", ".texterm_build", "build", "out", "target", "dist"] {
            let path = history.root.join(dir);
            fs::create_dir(&path).unwrap();
            fs::write(path.join("generated.tex"), "").unwrap();
        }
        for ext in ["tex", "bib", "cls", "sty", "md", "typ", "pdf", "aux"] {
            fs::write(history.root.join(format!("main.{ext}")), "").unwrap();
        }
        File::create(history.root.join("large.tex"))
            .unwrap()
            .set_len(MAX_BYTES + 1)
            .unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink("main.tex", history.root.join("link.tex")).unwrap();
        let snapshot = history.snapshot(Trigger::Session, None, false).unwrap();
        assert_eq!(snapshot.files.len(), 6);
    }
}
