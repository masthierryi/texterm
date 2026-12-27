//! O que uma sessão guarda entre uma abertura e outra: a identidade de cada
//! arquivo, os comentários e as revisões, em um SQLite (`session.db`).
//!
//! O jeito anterior era um JSON escrito inteiro a cada mudança, com os bytes
//! das revisões em decimal. Ideia central: uma linha para cada arquivo, e só a
//! linha que mudou é escrita, numa transação. Com 40 arquivos revisados, uma
//! revisão nova custava 27 ms (8,4 MB escritos) e custa 3 ms (`storage_speed`).
//!
//! Os PDFs ficam fora, em arquivos com o nome do próprio hash. Senhas, convites
//! e a conversa da sessão nunca são gravados. O banco só abre com uma sessão.
use super::{
    boundary::{self, Boundary},
    sync::Shared,
};
use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};
use tempfile::NamedTempFile;

#[derive(Clone, Default, PartialEq, Debug, Serialize, Deserialize)]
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
    // Uma atualização completa do Yrs mantém as identidades que o StickyIndex cita.
    #[serde(default)]
    pub reviews: BTreeMap<String, Vec<u8>>,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Comment {
    pub file_id: String,
    pub text: String,
}

impl Metadata {
    pub fn validate(&self) -> io::Result<()> {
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

/// Todo estado do projeto que muda está atrás da mesma trava que ordena os comandos.
pub struct Project {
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
        let boundary = Boundary::with_workspace(root, &store.folder, rc, isolated);
        let previous = meta.files.clone();
        meta.initialized |= initialize;

        // Uma migração é uma lista dos arquivos de agora, nunca a repetição do
        // histórico local. Casa primeiro os caminhos iguais. Conteúdo igual, sozinho,
        // nunca diz que é o mesmo arquivo.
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

/// Só é chamada com a trava exclusiva do projeto original. Os comentários ficam em
/// Metadata; os pacotes são os únicos objetos à parte deste formato.
pub fn data_dir(original: &Path, explicit: Option<PathBuf>) -> io::Result<PathBuf> {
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
    let legacy = match confined_path(original, &Path::new(".texterm/collab").join(OLD_FILE)) {
        Ok(file) if file.try_exists()? => file,
        Ok(_) => return Ok(destination),
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(destination),
        Err(e) => return Err(e),
    };
    let meta: Metadata = serde_json::from_slice(&fs::read(&legacy)?)?;
    meta.validate()?;
    let id = project_id(original)?;
    if meta.project_id.as_ref().is_some_and(|old| old != &id) {
        return Err(super::invalid(
            "legacy collaboration data belongs to another project",
        ));
    }
    let stage = tempfile::tempdir_in(&base)?;
    {
        // Fechado antes de a pasta mudar de nome: o Windows não move um arquivo aberto.
        let (store, _) = Storage::open(stage.path())?;
        store.save(&meta)?;
        if store.load()? != meta {
            return Err(io::ErrorKind::InvalidData.into());
        }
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

const FILE: &str = "session.db";
/// O arquivo das versões anteriores.
const OLD_FILE: &str = "collab_meta.json";
const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS facts (name TEXT PRIMARY KEY, value TEXT) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS files (id TEXT PRIMARY KEY, path TEXT NOT NULL) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS comments (place INTEGER PRIMARY KEY, file_id TEXT NOT NULL, text TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS reviews (file_id TEXT PRIMARY KEY, data BLOB NOT NULL) WITHOUT ROWID;
PRAGMA user_version = 1;";

#[derive(Clone)]
pub struct Storage {
    pub folder: PathBuf,
    db: Arc<Mutex<Connection>>,
}

fn failed(error: rusqlite::Error) -> io::Error {
    io::Error::other(error)
}

impl Storage {
    #[cfg(test)]
    pub(super) fn fail_writes(&self) {
        self.db
            .lock()
            .unwrap()
            .execute_batch("PRAGMA query_only = ON;")
            .unwrap();
    }

    pub fn open(dir: &Path) -> io::Result<(Self, Metadata)> {
        use crate::files::paths::confined_path;
        fs::create_dir_all(dir)?;
        let folder = crate::files::writer_lock::canonical_project(dir)?;
        let db = Connection::open(confined_path(&folder, Path::new(FILE))?).map_err(failed)?;
        db.execute_batch("PRAGMA synchronous = FULL;")
            .map_err(failed)?;
        let version: i64 = db
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .map_err(failed)?;
        if version > 1 {
            return Err(super::invalid(
                "collaboration data comes from a newer version of texterm",
            ));
        }
        db.execute_batch(SCHEMA).map_err(failed)?;
        let store = Self {
            folder,
            db: Arc::new(Mutex::new(db)),
        };
        let old = confined_path(&store.folder, Path::new(OLD_FILE))?;
        if version == 0 && old.is_file() {
            let meta: Metadata = serde_json::from_slice(&fs::read(&old)?)?;
            store.save(&meta)?;
            fs::rename(&old, old.with_extension("json.imported"))?;
        }
        let meta = store.load()?;
        meta.validate()?;
        Ok((store, meta))
    }

    pub fn load(&self) -> io::Result<Metadata> {
        let db = self.db.lock().unwrap();
        let read = || -> rusqlite::Result<Metadata> {
            let fact = |name: &str| -> rusqlite::Result<Option<String>> {
                let query = "SELECT value FROM facts WHERE name = ?1";
                db.query_row(query, [name], |row| row.get(0)).optional()
            };
            let mut files = db.prepare("SELECT id, path FROM files")?;
            let mut comments = db.prepare("SELECT file_id, text FROM comments ORDER BY place")?;
            let mut reviews = db.prepare("SELECT file_id, data FROM reviews")?;
            Ok(Metadata {
                seq: fact("seq")?.and_then(|n| n.parse().ok()).unwrap_or(0),
                initialized: fact("initialized")?.is_some(),
                project_id: fact("project_id")?,
                main_id: fact("main_id")?,
                files: files
                    .query_map([], |row| Ok((row.get(0)?, row.get::<_, String>(1)?.into())))?
                    .collect::<Result<_, _>>()?,
                comments: comments
                    .query_map([], |row| {
                        let (file_id, text) = (row.get(0)?, row.get(1)?);
                        Ok(Comment { file_id, text })
                    })?
                    .collect::<Result<_, _>>()?,
                reviews: reviews
                    .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
                    .collect::<Result<_, _>>()?,
            })
        };
        read().map_err(failed)
    }

    /// Grava a diferença, ou nada: uma queda no meio deixa o estado anterior.
    pub fn save(&self, meta: &Metadata) -> io::Result<()> {
        meta.validate()?;
        let old = self.load()?;
        let mut db = self.db.lock().unwrap();
        let mut write = || -> rusqlite::Result<()> {
            let all = db.transaction()?;
            let seq = meta.seq.to_string();
            for (name, value) in [
                ("seq", Some(seq.as_str())),
                ("initialized", meta.initialized.then_some("1")),
                ("project_id", meta.project_id.as_deref()),
                ("main_id", meta.main_id.as_deref()),
            ] {
                match value {
                    Some(value) => all.execute(
                        "INSERT INTO facts VALUES (?1, ?2) ON CONFLICT DO UPDATE SET value = ?2",
                        [name, value],
                    )?,
                    None => all.execute("DELETE FROM facts WHERE name = ?1", [name])?,
                };
            }
            for id in old.files.keys().filter(|id| !meta.files.contains_key(*id)) {
                all.execute("DELETE FROM files WHERE id = ?1", [id])?;
            }
            for (id, path) in meta
                .files
                .iter()
                .filter(|(id, path)| old.files.get(*id) != Some(path))
            {
                all.execute(
                    "INSERT INTO files VALUES (?1, ?2) ON CONFLICT DO UPDATE SET path = ?2",
                    [id.as_str(), &path.to_string_lossy()],
                )?;
            }
            if old.comments != meta.comments {
                all.execute("DELETE FROM comments", [])?;
                for comment in &meta.comments {
                    all.execute(
                        "INSERT INTO comments (file_id, text) VALUES (?1, ?2)",
                        [&comment.file_id, &comment.text],
                    )?;
                }
            }
            for id in old
                .reviews
                .keys()
                .filter(|id| !meta.reviews.contains_key(*id))
            {
                all.execute("DELETE FROM reviews WHERE file_id = ?1", [id])?;
            }
            for (id, data) in meta
                .reviews
                .iter()
                .filter(|(id, data)| old.reviews.get(*id) != Some(data))
            {
                all.execute(
                    "INSERT INTO reviews VALUES (?1, ?2) ON CONFLICT DO UPDATE SET data = ?2",
                    rusqlite::params![id, data],
                )?;
            }
            all.commit()
        };
        write().map_err(failed)
    }

    pub fn put_bundle(&self, kind: BundleKind, bytes: &[u8]) -> io::Result<PathBuf> {
        let suffix = match kind {
            BundleKind::Pdf => "pdf",
            BundleKind::SyncTex => "synctex.gz",
        };
        let name = format!("{:x}.{suffix}", Sha256::digest(bytes));
        self.replace(&name, bytes)?;
        Ok(self.folder.join(name))
    }

    fn replace(&self, name: &str, bytes: &[u8]) -> io::Result<()> {
        let mut tmp = NamedTempFile::new_in(&self.folder)?;
        tmp.write_all(bytes)?;
        tmp.as_file().sync_all()?;
        tmp.persist(self.folder.join(name))?;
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
        fs::create_dir_all(&legacy)?;
        let mut meta = Metadata::default();
        meta.files.insert("main".into(), "ç ã é 😀.tex".into());
        meta.reviews.insert("main".into(), vec![1, 2, 3]);
        fs::write(legacy.join(OLD_FILE), serde_json::to_vec(&meta)?)?;
        fs::write(legacy.join("invite.txt"), "texterm://test#secret")?;
        let side = tempfile::tempdir()?;
        let (other, _) = Storage::open(side.path())?;
        let bundle = |kind, bytes: &[u8]| -> io::Result<PathBuf> {
            let made = other.put_bundle(kind, bytes)?;
            let path = legacy.join(made.file_name().unwrap());
            fs::copy(made, &path)?;
            Ok(path)
        };
        let pdf = bundle(BundleKind::Pdf, b"good")?;
        let map = bundle(BundleKind::SyncTex, b"map")?;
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
        let written = fs::read(to.join(FILE))?;
        assert!(!written.windows(6).any(|bytes| bytes == b"secret"));
        fs::write(
            legacy.join(OLD_FILE),
            serde_json::to_vec(&Metadata::default())?,
        )?;
        let migrated = Storage::open(&data_dir(&root, None)?)?.1;
        assert_eq!(migrated.reviews["main"], vec![1, 2, 3]);
        Ok(())
    }

    #[test]
    fn only_what_changed_is_written_and_the_old_file_enters_once() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let mut meta = Metadata {
            seq: 7,
            initialized: true,
            project_id: Some("p".into()),
            ..Default::default()
        };
        for name in ["ação 🙂", "b", "c"] {
            meta.files.insert(name.into(), format!("{name}.tex").into());
            meta.reviews.insert(name.into(), name.as_bytes().to_vec());
            let comment = Comment {
                file_id: name.into(),
                text: "é".into(),
            };
            meta.comments.push(comment);
        }
        fs::write(dir.path().join(OLD_FILE), serde_json::to_vec(&meta)?)?;
        let (store, read) = Storage::open(dir.path())?;
        assert_eq!(read, meta);
        assert!(!dir.path().join(OLD_FILE).exists());
        meta.files.remove("b");
        meta.reviews.remove("b");
        meta.comments.remove(1);
        meta.files.insert("c".into(), "outra/c.tex".into());
        meta.reviews.insert("c".into(), vec![0, 255]);
        meta.main_id = Some("c".into());
        store.save(&meta)?;
        assert_eq!(store.load()?, meta);
        drop(store);
        assert_eq!(Storage::open(dir.path())?.1, meta);
        let version = Connection::open(dir.path().join(FILE)).unwrap();
        version.execute_batch("PRAGMA user_version = 9").unwrap();
        assert!(Storage::open(dir.path()).is_err());
        Ok(())
    }

    /// `cargo test --release storage_speed -- --ignored --nocapture`
    #[test]
    #[ignore = "Measures"]
    fn storage_speed() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let (store, mut meta) = Storage::open(dir.path())?;
        for number in 0..40u32 {
            let id = format!("file{number}");
            meta.files.insert(id.clone(), format!("{id}.tex").into());
            let data = (0..60_000u32).map(|i| (i * 31 + number) as u8);
            meta.reviews.insert(id, data.collect());
        }
        store.save(&meta)?;
        let mut json = std::time::Duration::ZERO;
        let mut sqlite = json;
        for round in 0..10 {
            meta.reviews.get_mut("file7").unwrap().push(round);
            meta.seq += 1;
            let start = std::time::Instant::now();
            store.replace("old.json", &serde_json::to_vec(&meta)?)?;
            json += start.elapsed() / 10;
            let start = std::time::Instant::now();
            store.save(&meta)?;
            sqlite += start.elapsed() / 10;
        }
        println!(
            "JSON {json:.1?} ({} KB), SQLite {sqlite:.1?}",
            fs::metadata(dir.path().join("old.json"))?.len() / 1024
        );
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
