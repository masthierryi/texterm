//! Local, content-addressed project snapshots.
use std::collections::{BTreeMap, HashSet};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime};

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

use crate::files::sha256_hex;

const SNAPSHOT_INTERVAL: Duration = Duration::from_secs(20 * 60);
/// Older automatic versions beyond this many are removed. Pinned ones stay.
pub const MAX_UNPINNED: usize = 200;

impl Snapshot {
    // BTreeMap order, length-prefixed UTF-8 paths and fixed-width hashes of raw bytes.
    // Deriving this from the manifest works for old snapshots without reading blobs.
    fn aggregate(&self) -> [u8; 32] {
        let mut digest = Sha256::new();
        for (name, hash) in &self.files {
            digest.update((name.len() as u64).to_be_bytes());
            digest.update(name.as_bytes());
            digest.update(hash.as_bytes());
        }
        digest.finalize().into()
    }

    fn append(&mut self, manifest: &mut Vec<Self>, automatic: bool) -> bool {
        if automatic
            && let Some(last) = manifest.last()
            && last.aggregate() == self.aggregate()
        {
            return false;
        }
        self.id = manifest.last().map_or(1, |last| last.id + 1);
        manifest.push(self.clone());
        true
    }
}

fn utf8(path: &Path) -> io::Result<&str> {
    path.to_str()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "non-UTF-8 history path"))
}

pub struct History {
    root: PathBuf,
    dir: PathBuf,
}

enum Capture {
    Open,
    Timer,
    Exit,
    Checkpoint(Option<String>),
}

struct Job {
    root: PathBuf,
    capture: Capture,
    limit: usize,
}

struct Worker {
    jobs: mpsc::Sender<Job>,
    errors: mpsc::Receiver<String>,
    thread: std::thread::JoinHandle<()>,
}

impl Worker {
    fn start(ctx: egui::Context) -> Self {
        let (jobs, queue) = mpsc::channel::<Job>();
        let (report, errors) = mpsc::channel();
        let thread = std::thread::spawn(move || {
            for job in queue {
                if let Err(error) = History::new(&job.root)
                    .and_then(|history| history.capture(job.capture, job.limit))
                {
                    let message = format!("Local history ({}): {error}", job.root.display());
                    eprintln!("{message}");
                    let _ = report.send(message);
                    ctx.request_repaint();
                }
            }
        });
        Self {
            jobs,
            errors,
            thread,
        }
    }
}

#[derive(Default)]
pub struct Sessions {
    worker: Option<Worker>,
    active: Option<(PathBuf, Instant)>,
}

impl Sessions {
    // Explicitly reopening the same folder also starts a new session.
    pub fn reset_project(&mut self) {
        self.active = None;
    }

    pub fn poll(
        &mut self,
        ctx: &egui::Context,
        root: Option<&Path>,
        config: &crate::config::Config,
    ) {
        let Some(root) = root.filter(|_| config.history_enabled) else {
            self.active = None;
            return;
        };
        let interval = SNAPSHOT_INTERVAL;
        let capture = match &self.active {
            Some((path, start)) if path == root => {
                if let Some(wait) = interval.checked_sub(start.elapsed()) {
                    ctx.request_repaint_after(wait);
                    return;
                }
                Capture::Timer
            }
            _ => Capture::Open,
        };
        self.worker
            .get_or_insert_with(|| Worker::start(ctx.clone()));
        self.active = Some((root.to_owned(), Instant::now()));
        self.enqueue(capture, MAX_UNPINNED);
        ctx.request_repaint_after(interval);
    }

    pub fn take_error(&self) -> Option<String> {
        self.worker.as_ref()?.errors.try_recv().ok()
    }

    fn enqueue(&self, capture: Capture, limit: usize) {
        if let (Some(worker), Some((root, _))) = (&self.worker, &self.active) {
            let _ = worker.jobs.send(Job {
                root: root.clone(),
                capture,
                limit,
            });
        }
    }

    pub fn checkpoint(&self, label: String, limit: usize) {
        let label = label.trim();
        self.enqueue(
            Capture::Checkpoint((!label.is_empty()).then(|| label.to_owned())),
            limit,
        );
    }

    pub fn finish(&mut self, limit: usize) {
        self.enqueue(Capture::Exit, limit);
        if let Some(worker) = self.worker.take() {
            drop(worker.jobs);
            let _ = worker.thread.join();
        }
    }
}

impl History {
    pub fn new(project: &Path) -> io::Result<Self> {
        Self::in_cache(project, &crate::files::folders::cache_dir())
    }

    fn in_cache(project: &Path, cache: &Path) -> io::Result<Self> {
        let root = project.canonicalize()?;
        let id = sha256_hex(utf8(&root)?.as_bytes());
        let dir = cache.join("history").join(id);
        Ok(Self { root, dir })
    }

    // Legacy and current histories may both contain snapshots of the same project.
    pub fn migrate_from(source: &Path, destination: &Path) -> io::Result<()> {
        if !source.try_exists()? {
            return Ok(());
        }
        for entry in fs::read_dir(source)? {
            let entry = entry?;
            if !entry.file_type()?.is_dir() {
                continue;
            }
            let legacy = Self {
                root: PathBuf::new(),
                dir: entry.path(),
            };
            let current = Self {
                root: PathBuf::new(),
                dir: destination.join(entry.file_name()),
            };
            let _lock = current.writer_lock()?;
            let mut versions = current.snapshots()?;
            let incoming = legacy.snapshots()?;
            crate::files::copy_missing(&legacy.dir.join("blobs"), &current.dir.join("blobs"))?;
            if versions.is_empty() {
                current.publish(&incoming)?;
                continue;
            }
            let previous_len = versions.len();
            for version in incoming {
                if versions.iter().any(|v| {
                    v.timestamp == version.timestamp
                        && v.trigger == version.trigger
                        && v.label == version.label
                        && v.pinned == version.pinned
                        && v.files == version.files
                }) {
                    continue;
                }
                versions.push(version);
            }
            if versions.len() == previous_len {
                continue;
            }
            versions.sort_by_key(|v| v.timestamp);
            for (i, v) in versions.iter_mut().enumerate() {
                v.id = i as u64 + 1;
            }
            current.publish(&versions)?;
        }
        Ok(())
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
        self.record(
            trigger,
            label,
            pinned,
            trigger != Trigger::Checkpoint,
            usize::MAX,
        )
    }

    pub fn before_git_sync(&self) -> io::Result<()> {
        let saved = self.record(
            Trigger::Checkpoint,
            Some("Before Git Sync".into()),
            true,
            true,
            usize::MAX,
        )?;
        // A previously stored blob may have been damaged since its first capture.
        for name in saved.files.keys() {
            self.contents(&saved, name)?;
        }
        Ok(())
    }

    /// Keep the ordinary timeline text-only. Preserve assets and sources
    /// outside its size/type filters alongside the pre-merge snapshot.
    pub fn before_session_merge(&self, originals: &BTreeMap<String, Vec<u8>>) -> io::Result<()> {
        let saved = self.snapshot(
            Trigger::PreRestore,
            Some("Before isolated session write-back".into()),
            true,
        )?;
        let extra = self.dir.join("session-backups").join(saved.id.to_string());
        for (name, bytes) in originals {
            if saved.files.get(name) == Some(&sha256_hex(bytes)) {
                if self.contents(&saved, name)?.as_bytes() != bytes {
                    return Err(io::ErrorKind::InvalidData.into());
                }
            } else {
                self.path(name)?;
                // A repeated text snapshot may still have different excluded assets.
                let mut path = extra.join(name);
                if path.try_exists()? && fs::read(&path)? != *bytes {
                    path = extra.join(sha256_hex(bytes)).join(name);
                }
                fs::create_dir_all(path.parent().unwrap())?;
                if !path.try_exists()? {
                    crate::files::stage_file(&path, |f| f.write_all(bytes))?
                        .persist_noclobber(&path)?;
                }
                if fs::read(path)? != *bytes {
                    return Err(io::ErrorKind::InvalidData.into());
                }
            }
        }
        Ok(())
    }

    fn capture(&self, request: Capture, limit: usize) -> io::Result<()> {
        let (trigger, label, changed_only) = match request {
            Capture::Open | Capture::Exit => (Trigger::Session, None, true),
            Capture::Timer => (Trigger::Auto20m, None, true),
            Capture::Checkpoint(label) => (Trigger::Checkpoint, label, false),
        };
        self.record(
            trigger,
            label,
            trigger == Trigger::Checkpoint,
            changed_only,
            limit,
        )
        .map(drop)
    }

    fn writer_lock(&self) -> io::Result<File> {
        let blobs = self.dir.join("blobs");
        fs::create_dir_all(&blobs)?;
        // Serialize writers across windows even when the manifest is replaced.
        let lock = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(self.dir.join("history.lock"))?;
        lock.lock()?;
        Ok(lock)
    }

    fn snapshot_data(
        &self,
        trigger: Trigger,
        label: Option<String>,
        pinned: bool,
    ) -> io::Result<Snapshot> {
        let blobs = self.dir.join("blobs");
        let mut snapshot = Snapshot {
            id: 0,
            timestamp: SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .map_err(io::Error::other)?
                .as_millis() as u64,
            trigger,
            label,
            pinned: pinned || trigger == Trigger::Checkpoint,
            files: BTreeMap::new(),
        };
        visit_files(&self.root, "", &mut |relative, path| {
            let mut bytes = Vec::new();
            File::open(path)?
                .take(MAX_BYTES + 1)
                .read_to_end(&mut bytes)?;
            if bytes.len() as u64 <= MAX_BYTES {
                snapshot.files.insert(relative, store_blob(&blobs, &bytes)?);
            }
            Ok(())
        })?;
        Ok(snapshot)
    }

    fn publish(&self, manifest: &[Snapshot]) -> io::Result<()> {
        let mut temp = NamedTempFile::new_in(&self.dir)?;
        temp.write_all(&serde_json::to_vec(manifest)?)?;
        temp.persist(self.dir.join("manifest.json"))?;
        Ok(())
    }

    pub fn working_files(&self) -> io::Result<std::collections::BTreeSet<String>> {
        let mut files = std::collections::BTreeSet::new();
        visit_files(&self.root, "", &mut |name, _| {
            files.insert(name);
            Ok(())
        })?;
        Ok(files)
    }

    pub fn path(&self, name: &str) -> io::Result<PathBuf> {
        let mut path = self.root.clone();
        for part in name.split('/') {
            if matches!(part, "" | "." | "..") || part.contains(['\\', ':']) {
                return Err(io::Error::other("Unsafe snapshot path"));
            }
            path.push(part);
            match path.symlink_metadata() {
                Ok(meta) if meta.is_symlink() || !path.canonicalize()?.starts_with(&self.root) => {
                    return Err(io::Error::other("Snapshot path crosses a link"));
                }
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
                _ => {}
            }
        }
        Ok(path)
    }

    pub fn contents(&self, version: &Snapshot, name: &str) -> io::Result<String> {
        String::from_utf8(self.bytes(version, name)?)
            .map_err(|_| io::Error::other("Non-UTF-8 snapshot file"))
    }
    pub fn bytes(&self, version: &Snapshot, name: &str) -> io::Result<Vec<u8>> {
        let hash = version
            .files
            .get(name)
            .ok_or_else(|| io::Error::other("Unknown snapshot file"))?;
        if hash.len() != 64 || !hash.bytes().all(|c| c.is_ascii_hexdigit()) {
            return Err(io::Error::other("Invalid snapshot hash"));
        }
        let file = File::open(self.dir.join("blobs").join(format!("{hash}.zlib")))?;
        let mut text = Vec::new();
        flate2::read::ZlibDecoder::new(file)
            .take(MAX_BYTES + 1)
            .read_to_end(&mut text)?;
        if text.len() as u64 > MAX_BYTES || sha256_hex(&text) != *hash {
            return Err(io::Error::other("Damaged snapshot file"));
        }
        Ok(text)
    }

    pub fn restore(
        &self,
        version: &Snapshot,
        only: Option<&str>,
        edits: &BTreeMap<String, String>,
        reload: impl FnMut(&str, &str),
    ) -> io::Result<()> {
        self.restore_with(version, only, edits, None, None, reload)
    }

    pub fn restore_with(
        &self,
        version: &Snapshot,
        only: Option<&str>,
        edits: &BTreeMap<String, String>,
        replacement: Option<String>,
        reviewed: Option<&crate::files::DiskRevision>,
        mut reload: impl FnMut(&str, &str),
    ) -> io::Result<()> {
        let _lock = self.writer_lock()?;
        let mut planned = Vec::new();
        let mut writers = std::collections::BTreeMap::new();
        for name in version
            .files
            .keys()
            .filter(|n| only.is_none_or(|file| file == *n))
        {
            let path = self.path(name)?;
            let parent = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
            if !writers.contains_key(parent) {
                writers.insert(
                    parent.to_owned(),
                    crate::files::writer_lock::ProjectWriter::local(parent)?,
                );
            }
            let text = self.contents(version, name)?;
            planned.push((name, path, text));
        }
        if planned.is_empty() {
            return Err(io::Error::other("No files selected"));
        }
        let mut backup = self.snapshot_data(Trigger::PreRestore, None, false)?;
        for (name, path, _) in &planned {
            if let Some(revision) = reviewed
                && !revision.matches(name)
            {
                return Err(io::Error::other(
                    "File changed on disk. Reload the comparison.",
                ));
            }
            if path.try_exists()? && !backup.files.contains_key(*name) {
                return Err(io::Error::other(format!("Cannot back up {name}")));
            }
        }
        let mut manifest = self.snapshots()?;
        let mut changed = backup.append(&mut manifest, true);
        let disk_index = manifest.len() - 1;
        if !edits.is_empty() {
            backup.label = Some("Unsaved edits".into());
            for (name, text) in edits {
                if text.len() as u64 > MAX_BYTES {
                    return Err(io::Error::other("Unsaved file exceeds history size limit"));
                }
                backup.files.insert(
                    name.clone(),
                    store_blob(&self.dir.join("blobs"), text.as_bytes())?,
                );
            }
            changed |= backup.append(&mut manifest, true);
        }
        // An existing content-addressed blob can be corrupt even after a successful capture.
        for (name, _, _) in &planned {
            for saved in &manifest[disk_index..] {
                if saved.files.contains_key(*name) {
                    self.contents(saved, name)?;
                }
            }
        }
        if let Some(text) = replacement {
            if planned.len() != 1 || text.len() as u64 > MAX_BYTES {
                return Err(io::Error::other("Invalid hunk restore"));
            }
            planned[0].2 = text;
        }
        if changed {
            self.publish(&manifest)?;
        }
        for (name, path, text) in planned {
            let parent = path.parent().unwrap();
            fs::create_dir_all(parent)?;
            let mut tmp = NamedTempFile::new_in(parent)?;
            tmp.write_all(text.as_bytes())?;
            if path.exists() {
                tmp.as_file()
                    .set_permissions(path.metadata()?.permissions())?;
            }
            crate::files::publish_checked(
                &path,
                Some(tmp),
                manifest[disk_index].files.get(name).map(String::as_str),
            )?;
            reload(name, &text);
        }
        Ok(())
    }

    fn record(
        &self,
        trigger: Trigger,
        label: Option<String>,
        pinned: bool,
        changed_only: bool,
        limit: usize,
    ) -> io::Result<Snapshot> {
        let _lock = self.writer_lock()?;
        let blobs = self.dir.join("blobs");
        let mut manifest = self.snapshots()?;
        let mut snapshot = self.snapshot_data(trigger, label, pinned)?;
        let unchanged = !snapshot.append(&mut manifest, changed_only);
        if unchanged {
            snapshot.clone_from(manifest.last().unwrap());
        }
        let mut excess = manifest
            .iter()
            .filter(|s| !s.pinned)
            .count()
            .saturating_sub(limit);
        if unchanged && excess == 0 {
            return Ok(snapshot);
        }
        manifest.retain(|s| {
            if s.pinned || excess == 0 {
                return true;
            }
            excess -= 1;
            false
        });
        self.publish(&manifest)?;
        // Publish the manifest first, keeping the writer lock through garbage collection.
        let live: HashSet<_> = manifest
            .iter()
            .flat_map(|s| s.files.values().map(String::as_str))
            .collect();
        for entry in fs::read_dir(blobs)? {
            let entry = entry?;
            if let Some(hash) = entry
                .file_name()
                .to_str()
                .and_then(|name| name.strip_suffix(".zlib"))
                && !live.contains(hash)
                && entry.file_type()?.is_file()
            {
                fs::remove_file(entry.path())?;
            }
        }
        Ok(snapshot)
    }
}

fn store_blob(blobs: &Path, bytes: &[u8]) -> io::Result<String> {
    let hash = sha256_hex(bytes);
    let blob = blobs.join(format!("{hash}.zlib"));
    if !blob.try_exists()? {
        let temp = NamedTempFile::new_in(blobs)?;
        let mut encoder = ZlibEncoder::new(temp, Compression::default());
        encoder.write_all(bytes)?;
        encoder.finish()?.persist(blob)?;
    }
    Ok(hash)
}

fn visit_files(
    dir: &Path,
    prefix: &str,
    visit: &mut impl FnMut(String, &Path) -> io::Result<()>,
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
            visit_files(&path, &format!("{prefix}{name}/"), visit)?;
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
            let name = entry.file_name();
            let relative = format!("{prefix}{}", utf8(Path::new(&name))?);
            visit(relative, &path)?;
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
    fn canonical_projects_never_share_snapshots() {
        let tmp = tempfile::tempdir().unwrap();
        for name in ["a", "b"] {
            let root = tmp.path().join(name).join("ç ã é 😀");
            fs::create_dir_all(root.join(".git")).unwrap();
            fs::write(root.join("main.tex"), name).unwrap();
            let history = History::in_cache(&root, tmp.path()).unwrap();
            assert!(history.snapshots().unwrap().is_empty());
            history
                .snapshot(Trigger::Checkpoint, Some(name.into()), true)
                .unwrap();
        }
        for name in ["a", "b"] {
            let root = tmp.path().join(name).join("ç ã é 😀").join(".");
            let history = History::in_cache(&root, tmp.path()).unwrap();
            let versions = history.snapshots().unwrap();
            assert_eq!(versions.len(), 1);
            assert_eq!(versions[0].label.as_deref(), Some(name));
            assert_eq!(history.contents(&versions[0], "main.tex").unwrap(), name);
        }
    }

    #[test]
    fn merges_both_histories_without_losing_labels_or_blobs() {
        let (tmp, history) = fixture();
        let legacy = History::in_cache(&history.root, &tmp.path().join("legacy")).unwrap();
        let file = history.root.join("main.tex");
        fs::write(&file, "first").unwrap();
        legacy
            .snapshot(Trigger::Checkpoint, Some("old".into()), true)
            .unwrap();
        fs::write(&file, "second").unwrap();
        history
            .snapshot(Trigger::Checkpoint, Some("new".into()), true)
            .unwrap();
        for _ in 0..2 {
            History::migrate_from(legacy.dir.parent().unwrap(), history.dir.parent().unwrap())
                .unwrap();
        }
        let versions = history.snapshots().unwrap();
        assert_eq!(versions.len(), 2);
        let old = versions
            .iter()
            .find(|v| v.label.as_deref() == Some("old"))
            .unwrap();
        assert_eq!(history.contents(old, "main.tex").unwrap(), "first");
        assert!(old.pinned);
    }
    #[test]
    fn paths_have_one_app_directory() {
        let (_tmp, h) = fixture();
        for dir in [
            crate::files::folders::config_dir(),
            crate::files::folders::local_dir(),
            crate::files::folders::cache_dir(),
        ] {
            assert!(dir.ends_with("texterm"));
            assert!(!dir.ends_with("texterm/texterm"));
        }
        assert_eq!(
            History::new(&h.root).unwrap().dir.parent().unwrap(),
            crate::files::folders::cache_dir().join("history")
        );
    }

    #[test]
    fn restore_hunk_then_file_preserves_both_safety_snapshots() {
        let (_tmp, h) = fixture();
        let name = "main.tex";
        let path = h.root.join(name);
        let old = "ç ã é 🦀\nkeep\nold\n";
        let current = "new\r\nkeep\r\nother\r\n";
        fs::write(&path, old).unwrap();
        let version = h.snapshot(Trigger::Checkpoint, None, true).unwrap();
        fs::write(&path, current).unwrap();
        let doc = crate::diff::DiffDocument::history(
            name,
            "snapshot".into(),
            old.as_bytes(),
            current.as_bytes(),
        );
        h.restore_with(
            &version,
            Some(name),
            &BTreeMap::new(),
            Some(doc.restore_hunk(0).unwrap()),
            None,
            |_, _| {},
        )
        .unwrap();
        let partial = "ç ã é 🦀\r\nkeep\r\nother\r\n";
        assert_eq!(fs::read_to_string(&path).unwrap(), partial);
        h.restore(&version, Some(name), &BTreeMap::new(), |_, _| {})
            .unwrap();
        assert_eq!(fs::read_to_string(path).unwrap(), old);
        let saved = h.snapshots().unwrap();
        for (snapshot, text) in saved[1..].iter().zip([current, partial]) {
            assert_eq!(snapshot.trigger, Trigger::PreRestore);
            assert_eq!(h.contents(snapshot, name).unwrap(), text);
        }
        assert_eq!(saved.len(), 3);
    }

    #[test]
    fn restore_backs_up_disk_and_edits_before_reloading() {
        let (_tmp, h) = fixture();
        let file = h.root.join("main.tex");
        let other = h.root.join("other.tex");
        fs::write(&file, "original").unwrap();
        fs::write(&other, "other").unwrap();
        let old = h
            .snapshot(Trigger::Checkpoint, Some("pinned".into()), false)
            .unwrap();
        fs::write(&file, "disk").unwrap();
        fs::write(&other, "changed").unwrap();
        let edits = BTreeMap::from([("main.tex".into(), "buffer".into())]);
        h.restore(&old, Some("main.tex"), &edits, |_, text| {
            let versions = h.snapshots().unwrap();
            assert_eq!(versions[1].trigger, Trigger::PreRestore);
            assert_eq!(h.contents(&versions[1], "main.tex").unwrap(), "disk");
            assert_eq!(h.contents(&versions[2], "main.tex").unwrap(), "buffer");
            assert_eq!(text, "original");
        })
        .unwrap();
        assert_eq!(fs::read_to_string(file).unwrap(), "original");
        assert_eq!(fs::read_to_string(&other).unwrap(), "changed");
        h.restore(&old, None, &BTreeMap::new(), |_, _| {}).unwrap();
        assert_eq!(fs::read_to_string(other).unwrap(), "other");
        assert!(h.path("../outside.tex").is_err());
    }

    #[test]
    fn full_restore_publishes_both_originals_before_first_reload() {
        let (_tmp, h) = fixture();
        let first = h.root.join("a.tex");
        let second = h.root.join("ç ã é 🦀.tex");
        fs::write(&first, "old A").unwrap();
        fs::write(&second, "old B").unwrap();
        let old = h.snapshot(Trigger::Session, None, false).unwrap();
        fs::write(&first, "current A").unwrap();
        fs::write(&second, "current B").unwrap();
        let mut reloaded = Vec::new();
        h.restore(&old, None, &BTreeMap::new(), |name, text| {
            if reloaded.is_empty() {
                let versions = h.snapshots().unwrap();
                assert_eq!(versions.len(), 2);
                let backup = &versions[1];
                assert_eq!(backup.trigger, Trigger::PreRestore);
                assert_eq!(h.contents(backup, "a.tex").unwrap(), "current A");
                assert_eq!(h.contents(backup, "ç ã é 🦀.tex").unwrap(), "current B");
                assert_eq!(fs::read_to_string(&second).unwrap(), "current B");
            }
            assert_eq!(fs::read_to_string(h.path(name).unwrap()).unwrap(), text);
            reloaded.push(text.to_owned());
        })
        .unwrap();
        assert_eq!(reloaded, ["old A", "old B"]);
    }

    #[test]
    fn corrupt_backup_blob_aborts_before_any_write() {
        let (_tmp, h) = fixture();
        for name in ["a.tex", "b.tex"] {
            fs::write(h.root.join(name), "old").unwrap();
        }
        let old = h.snapshot(Trigger::Session, None, false).unwrap();
        fs::write(h.root.join("a.tex"), "current A").unwrap();
        fs::write(h.root.join("b.tex"), "current B").unwrap();
        let hash = sha256_hex(b"current B");
        fs::write(h.dir.join("blobs").join(format!("{hash}.zlib")), "broken").unwrap();
        for only in [None, Some("b.tex")] {
            h.restore(&old, only, &BTreeMap::new(), |_, _| panic!("reloaded"))
                .unwrap_err();
            assert_eq!(h.snapshots().unwrap(), std::slice::from_ref(&old));
            assert_eq!(
                fs::read_to_string(h.root.join("a.tex")).unwrap(),
                "current A"
            );
            assert_eq!(
                fs::read_to_string(h.root.join("b.tex")).unwrap(),
                "current B"
            );
        }
    }

    #[test]
    fn failed_pre_restore_leaves_files_and_buffers_intact() {
        let (_tmp, h) = fixture();
        let path = h.root.join("main.tex");
        fs::write(&path, "original").unwrap();
        let old = h.snapshot(Trigger::Session, None, false).unwrap();
        fs::write(&path, "current").unwrap();
        fs::write(h.dir.join("manifest.json"), "broken").unwrap();
        for only in [None, Some("main.tex")] {
            assert!(
                h.restore(&old, only, &BTreeMap::new(), |_, _| panic!("reloaded"))
                    .is_err()
            );
            assert_eq!(fs::read_to_string(&path).unwrap(), "current");
        }
    }

    #[test]
    fn idle_timer_reopen_and_exit_skip_unchanged_files() {
        let (_tmp, history) = fixture();
        let path = history.root.join("main.tex");
        fs::write(&path, "one").unwrap();
        history.capture(Capture::Open, 10).unwrap();
        history.capture(Capture::Open, 10).unwrap();
        fs::write(history.root.join("main.log"), "ignored").unwrap();
        history.capture(Capture::Timer, 10).unwrap();
        assert_eq!(history.snapshots().unwrap().len(), 1);
        fs::write(&path, "two").unwrap();
        history.capture(Capture::Timer, 10).unwrap();
        fs::remove_file(path).unwrap();
        history.capture(Capture::Timer, 10).unwrap();
        history.capture(Capture::Exit, 10).unwrap();
        let versions = history.snapshots().unwrap();
        assert_eq!(
            versions.iter().map(|s| s.trigger).collect::<Vec<_>>(),
            [Trigger::Session, Trigger::Auto20m, Trigger::Auto20m]
        );
        assert!(versions[2].files.is_empty());
    }

    #[test]
    fn automatic_snapshots_compare_paths_and_raw_bytes_across_triggers() -> io::Result<()> {
        let (_tmp, h) = fixture();
        let path = h.root.join("ç ã é 🦀.tex");
        fs::write(&path, "ç ã é 🦀\r\n")?;
        let first = h.snapshot(Trigger::Session, None, false)?;
        assert_eq!(h.snapshot(Trigger::PreRestore, None, false)?, first);
        h.restore(&first, None, &BTreeMap::new(), |_, _| {})?;
        h.before_git_sync()?;
        let mut excluded = BTreeMap::from([("figure.png".into(), vec![0, 1])]);
        h.before_session_merge(&excluded)?;
        h.before_session_merge(&excluded)?;
        excluded.insert("figure.png".into(), vec![0, 2]);
        h.before_session_merge(&excluded)?;
        assert_eq!(h.snapshots()?, [first]);
        for _ in 0..2 {
            h.capture(Capture::Checkpoint(Some("Before Git Sync".into())), 20)?;
            h.before_git_sync()?;
        }
        assert_eq!(h.snapshots()?.len(), 3);
        fs::write(&path, "ç ã é 🦀\n")?;
        h.before_git_sync()?;
        fs::write(&path, "other\n")?;
        h.before_session_merge(&BTreeMap::new())?;
        fs::rename(&path, h.root.join("main.tex"))?;
        h.capture(Capture::Exit, 20)?;
        let saved = h.snapshots()?;
        assert_eq!(saved.len(), 6);
        assert!(saved[1..5].iter().all(|s| s.pinned));
        assert!(!saved[0].pinned && !saved[5].pinned);
        Ok(())
    }

    #[test]
    fn pruning_preserves_pinned_checkpoints_and_newest_unpinned() {
        let (_tmp, history) = fixture();
        let label = Some("ç ã é 🦀".to_owned());
        history
            .capture(Capture::Checkpoint(label.clone()), 1)
            .unwrap();
        fs::write(history.root.join("main.tex"), "one").unwrap();
        history.capture(Capture::Exit, 1).unwrap();
        fs::write(history.root.join("main.tex"), "two").unwrap();
        history.capture(Capture::Exit, 1).unwrap();
        let versions = history.snapshots().unwrap();
        assert_eq!(versions.len(), 2);
        assert_eq!(versions[0].label, label);
        assert!(versions[0].pinned);
        assert_eq!(versions[0].trigger, Trigger::Checkpoint);
        assert_eq!(versions[1].id, 3);
        history.capture(Capture::Open, 0).unwrap();
        assert_eq!(history.snapshots().unwrap(), versions[..1]);
    }

    #[test]
    fn pruning_removes_only_orphaned_blobs() {
        let (_tmp, history) = fixture();
        let path = history.root.join("main.tex");
        let blob = |bytes: &[u8]| {
            history
                .dir
                .join("blobs")
                .join(format!("{}.zlib", sha256_hex(bytes)))
        };
        fs::write(&path, "shared").unwrap();
        history.capture(Capture::Checkpoint(None), 1).unwrap();
        history.capture(Capture::Exit, 1).unwrap();
        fs::write(&path, "obsolete").unwrap();
        history.capture(Capture::Timer, 1).unwrap();
        fs::write(&path, "latest").unwrap();
        history.capture(Capture::Timer, 1).unwrap();
        assert!(blob(b"shared").exists());
        assert!(blob(b"latest").exists());
        assert!(!blob(b"obsolete").exists());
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
        assert_eq!(first.id, next.id);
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
        fs::write(history.root.join("main.tex"), "changed").unwrap();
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
            sha256_hex("olá".as_bytes())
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
