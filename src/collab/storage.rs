//! Persistent project data. Credentials and live session state are never serialized.
use super::{
    boundary::{self, Boundary},
    sync::Shared,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Metadata {
    #[serde(default)]
    pub seq: u64,
    #[serde(default)]
    pub initialized: bool,
    #[serde(default)]
    pub project_id: Option<String>,
    #[serde(default)]
    pub main_id: Option<String>,
    pub files: BTreeMap<String, PathBuf>,
    pub comments: Vec<Comment>,
    // Full Yrs updates preserve the item IDs referenced by StickyIndex.
    #[serde(default)]
    pub reviews: BTreeMap<String, Vec<u8>>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Comment {
    pub file_id: String,
    pub text: String,
}

impl Metadata {
    pub(super) fn validate(&self) -> io::Result<()> {
        let mut paths = HashSet::new();
        for (id, path) in &self.files {
            if id.is_empty()
                || id.len() > 128
                || !boundary::allowed(&boundary::portable(path)?, true)
                || !paths.insert(boundary::key(path)?)
            {
                return Err(io::ErrorKind::InvalidData.into());
            }
        }
        if self
            .comments
            .iter()
            .any(|c| !self.files.contains_key(&c.file_id))
        {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(())
    }
}

/// All mutable project state lives behind the same lock as command sequencing.
pub(super) struct Project {
    pub id: String,
    pub isolated: bool,
    pub boundary: Boundary,
    pub store: Storage,
    pub meta: Metadata,
    pub files: BTreeMap<String, super::bundle::Blob>,
    pub text: HashMap<String, Shared>,
    pub sizes: HashMap<String, u64>,
}

impl Project {
    pub fn open(root: &Path, data: &Path, rc: bool, initialize: bool) -> io::Result<Self> {
        Self::open_at(root, root, data, rc, initialize)
    }

    pub fn open_at(
        original: &Path,
        root: &Path,
        data: &Path,
        rc: bool,
        initialize: bool,
    ) -> io::Result<Self> {
        let original = crate::files::writer_lock::canonical_project(original)?;
        let root = crate::files::writer_lock::canonical_project(root)?;
        let isolated = original != root;
        if isolated && root != super::isolation::workspace(&original)?.canonicalize()? {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let (store, mut meta) = Storage::open(data)?;
        let id = project_id(&original)?;
        if meta.project_id.as_ref().is_some_and(|old| old != &id) {
            return Err(super::invalid(
                "collaboration data belongs to another project",
            ));
        }
        meta.project_id = Some(id.clone());
        let boundary = Boundary::with_workspace(root, &store.0, rc, isolated);
        let previous = meta.files.clone();
        meta.initialized |= initialize;

        // A migration is a flat map of current files, never a replay of local history.
        // Match exact portable paths first. Never infer identity solely from equal contents.
        let dormant = |path: &Path| {
            !rc && path.file_name().is_some_and(|n| {
                n.eq_ignore_ascii_case("latexmkrc") || n.eq_ignore_ascii_case(".latexmkrc")
            })
        };
        if meta.initialized {
            let mut known = HashMap::new();
            for (id, relative) in &meta.files {
                known.insert(boundary::portable(relative)?, id.clone());
            }
            meta.files.retain(|_, path| dormant(path));
            for relative in boundary.scan()? {
                let name = boundary::portable(&relative)?;
                let file_id = known
                    .remove(&name)
                    .unwrap_or_else(|| yrs::uuid_v4().to_string());
                meta.files.insert(file_id, name.into());
            }
        }
        let mut files = BTreeMap::new();
        let mut sizes = HashMap::new();
        let mut total = 0;
        for (key, relative) in &meta.files {
            if !boundary::allowed(&boundary::portable(relative)?, rc) {
                continue;
            }
            let checked = if meta.initialized {
                boundary.file(relative)
            } else {
                boundary.destination(relative)
            };
            let bytes = match checked.and_then(|path| boundary::read(&path, total)) {
                Ok(bytes) => bytes,
                Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
                Err(e) => return Err(e),
            };
            total += bytes.len() as u64;
            sizes.insert(key.clone(), bytes.len() as u64);
            files.insert(key.clone(), bytes);
        }
        meta.files
            .retain(|k, path| files.contains_key(k) || dormant(path));
        if !meta
            .main_id
            .as_ref()
            .is_some_and(|id| meta.files.contains_key(id))
        {
            meta.main_id = meta
                .files
                .iter()
                .find(|(_, p)| {
                    p.to_str()
                        .is_some_and(|s| s.eq_ignore_ascii_case("main.tex"))
                })
                .map(|(id, _)| id.clone());
        }
        meta.comments
            .retain(|c| meta.files.contains_key(&c.file_id));
        meta.reviews.retain(|id, _| meta.files.contains_key(id));
        if previous != meta.files {
            meta.seq = meta.seq.checked_add(1).ok_or(io::ErrorKind::InvalidData)?;
        }
        let mut text = HashMap::new();
        for (key, relative) in &meta.files {
            if crate::project::tex(relative)
                && let Some(bytes) = files.remove(key)
            {
                let mut shared = Shared::seed(key, &bytes)?;
                if let Some(update) = meta.reviews.get_mut(key) {
                    shared.restore_reviews(update)?;
                }
                text.insert(key.clone(), shared);
            }
        }
        store.save(&meta)?;
        Ok(Self {
            id,
            isolated,
            boundary,
            store,
            meta,
            files: files
                .into_iter()
                .map(|(id, bytes)| (id, super::bundle::Blob::new(bytes)))
                .collect(),
            text,
            sizes,
        })
    }

    pub fn other_bytes(&self, except: Option<&str>) -> u64 {
        self.sizes
            .iter()
            .filter(|(id, _)| Some(id.as_str()) != except)
            .map(|(_, size)| size)
            .sum()
    }

    pub fn path(&self, key: &str) -> io::Result<PathBuf> {
        let path = self.meta.files.get(key).ok_or(io::ErrorKind::NotFound)?;
        self.boundary.file(path)
    }

    pub fn fetch(&self, key: &str) -> io::Result<Vec<u8>> {
        if !self.path(key)?.is_file() {
            return Err(io::ErrorKind::NotFound.into());
        }
        let bytes = self
            .text
            .get(key)
            .map(Shared::bytes)
            .or_else(|| self.files.get(key).map(|b| (*b.data).clone()))
            .ok_or(io::ErrorKind::NotFound)?;
        boundary::check_size(bytes.len() as u64, self.other_bytes(Some(key)))?;
        Ok(bytes)
    }
}

fn project_id(root: &Path) -> io::Result<String> {
    Ok(format!(
        "{:x}",
        Sha256::digest(crate::files::paths::lookup_key(root)?)
    ))
}

/// Called only while holding the original project's exclusive lease. Reviews
/// live in Metadata. Bundles are the only separate objects in this format.
pub(super) fn data_dir(original: &Path, explicit: Option<PathBuf>) -> io::Result<PathBuf> {
    use crate::files::paths::confined_path;
    if let Some(dir) = explicit {
        return Ok(dir);
    }
    let base = crate::files::folders::collaboration_dir()?.join("collab");
    let key = crate::files::folders::project_hash(original)?;
    fs::create_dir_all(&base)?;
    let destination = confined_path(&base, Path::new(&key))?;
    if destination.try_exists()? {
        return Ok(destination);
    }
    let legacy = match confined_path(original, Path::new(".texterm/collab/collab_meta.json")) {
        Ok(file) if file.try_exists()? => file,
        Ok(_) => return Ok(destination),
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(destination),
        Err(e) => return Err(e),
    };
    let meta: Metadata = serde_json::from_reader(fs::File::open(&legacy)?)?;
    meta.validate()?;
    let id = project_id(original)?;
    if meta.project_id.as_ref().is_some_and(|old| old != &id) {
        return Err(super::invalid(
            "legacy collaboration data belongs to another project",
        ));
    }
    let stage = tempfile::tempdir_in(&base)?;
    let store = Storage(stage.path().to_owned());
    store.save(&meta)?;
    if fs::read(stage.path().join("collab_meta.json"))? != serde_json::to_vec(&meta)? {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let parent = legacy.parent().unwrap();
    for entry in fs::read_dir(parent)? {
        let name = entry?.file_name();
        let Some(name) = name.to_str() else { continue };
        let Some((hash, "pdf" | "synctex.gz")) = name.split_once('.') else {
            continue;
        };
        if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            continue;
        }
        let from = confined_path(parent, Path::new(name))?;
        let to = stage.path().join(name);
        let mut file = fs::File::create_new(&to)?;
        io::copy(&mut fs::File::open(&from)?, &mut file)?;
        file.sync_all()?;
        let mut verify = Sha256::new();
        io::copy(&mut fs::File::open(&to)?, &mut verify)?;
        if format!("{:x}", verify.finalize()) != hash {
            return Err(super::invalid("damaged legacy collaboration bundle"));
        }
    }
    fs::rename(stage.path(), &destination)?;
    Ok(destination)
}

pub enum BundleKind {
    Pdf,
    SyncTex,
}

#[derive(Clone)]
pub struct Storage(PathBuf);

impl Storage {
    pub fn open(dir: &Path) -> io::Result<(Self, Metadata)> {
        fs::create_dir_all(dir)?;
        let store = Self(crate::files::writer_lock::canonical_project(dir)?);
        let meta = match fs::File::open(crate::files::paths::confined_path(
            &store.0,
            Path::new("collab_meta.json"),
        )?) {
            Ok(file) => {
                let meta: Metadata = serde_json::from_reader(file)?;
                meta.validate()?;
                meta
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                let meta = Metadata::default();
                store.save(&meta)?;
                meta
            }
            Err(e) => return Err(e),
        };
        Ok((store, meta))
    }

    pub fn save(&self, meta: &Metadata) -> io::Result<()> {
        meta.validate()?;
        self.replace("collab_meta.json", &serde_json::to_vec(meta)?)
    }

    pub fn put_bundle(&self, kind: BundleKind, bytes: &[u8]) -> io::Result<PathBuf> {
        let suffix = match kind {
            BundleKind::Pdf => "pdf",
            BundleKind::SyncTex => "synctex.gz",
        };
        let name = format!("{:x}.{suffix}", Sha256::digest(bytes));
        self.replace(&name, bytes)?;
        Ok(self.0.join(name))
    }

    fn replace(&self, name: &str, bytes: &[u8]) -> io::Result<()> {
        let mut tmp = NamedTempFile::new_in(&self.0)?;
        tmp.write_all(bytes)?;
        tmp.as_file().sync_all()?;
        tmp.persist(self.0.join(name))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_override_and_verified_once_only_migration() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path().canonicalize()?;
        let _writer = crate::files::writer_lock::ProjectWriter::acquire(&root)?;
        assert!(!root.join(".texterm").exists());
        let expected = crate::files::folders::local_dir().join("collab").join(
            crate::compiler::runner::build_directory(&root)?
                .file_name()
                .unwrap(),
        );
        assert_eq!(
            data_dir(&root, None)?,
            expected
                .parent()
                .unwrap()
                .canonicalize()?
                .join(expected.file_name().unwrap())
        );
        assert!(!expected.starts_with(&root));
        let legacy = root.join(".texterm/collab");
        let (old, mut meta) = Storage::open(&legacy)?;
        meta.files.insert("main".into(), "ç ã é 😀.tex".into());
        meta.reviews.insert("main".into(), vec![1, 2, 3]);
        old.save(&meta)?;
        fs::write(legacy.join("invite.txt"), "texterm://test#secret")?;
        let pdf = old.put_bundle(BundleKind::Pdf, b"good")?;
        let map = old.put_bundle(BundleKind::SyncTex, b"map")?;
        let custom = root.join("private");
        assert_eq!(data_dir(&root, Some(custom.clone()))?, custom);
        assert!(!expected.exists());
        fs::write(&pdf, b"damaged")?;
        assert!(data_dir(&root, None).is_err());
        assert!(!expected.exists());
        fs::write(&pdf, b"good")?;
        let to = data_dir(&root, None)?;
        assert_eq!(to, expected.canonicalize()?);
        assert_eq!(fs::read_dir(&to)?.count(), 3);
        assert_eq!(fs::read(to.join(map.file_name().unwrap()))?, b"map");
        assert_eq!(fs::read(to.join(pdf.file_name().unwrap()))?, b"good");
        assert!(pdf.exists() && map.exists() && legacy.join("invite.txt").exists());
        assert!(!fs::read_to_string(to.join("collab_meta.json"))?.contains("secret"));
        old.save(&Metadata::default())?;
        let migrated = Storage::open(&data_dir(&root, None)?)?.1;
        assert_eq!(migrated.reviews["main"], vec![1, 2, 3]);
        Ok(())
    }

    #[test]
    fn metadata_and_content_addressed_bundles() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let (store, mut meta) = Storage::open(dir.path())?;
        meta.files.insert("one".into(), "ç ã é 😀.tex".into());
        meta.comments.push(Comment {
            file_id: "one".into(),
            text: "abc".into(),
        });
        store.save(&meta)?;
        meta.files.insert("two".into(), "../escape".into());
        assert!(store.save(&meta).is_err());
        assert_eq!(Storage::open(dir.path())?.1.files.len(), 1);
        let path = store.put_bundle(BundleKind::Pdf, b"test")?;
        assert_eq!(
            path.file_name().unwrap(),
            "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08.pdf"
        );
        store.put_bundle(BundleKind::SyncTex, b"test")?;
        assert_eq!(fs::read_dir(dir.path())?.count(), 3);
        Ok(())
    }
}
