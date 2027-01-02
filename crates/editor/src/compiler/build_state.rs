//! What a compilation leaves on the disk, and when it can be replaced.
//!
//! The idea: the PDF and the map of jumps are a pair. Each compilation writes a new pair,
//! with a number of its own, and only when it is complete does it become the current one;
//! the old one stays until the screen lets it go. A record beside it keeps which texts
//! the pair came from, and that is what says whether it is still valid. TeX never writes
//! to these files.
//!
//! In: the working folder of the compilation. Out: the pair the screen can open.
use super::remap::Snapshot;
use crate::files::paths::lookup_key;
use flate2::read::GzDecoder;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    io::{self, BufRead, BufReader, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::Mutex,
};
use tempfile::TempDir;

const STATE: &str = ".sync";
const AUX: &[&str] = &[
    "aux", "retex", "toc", "lof", "lot", "bbl", "bcf", "blg", "out", "idx", "ind", "nav", "snm",
];

const CANCELLED: &[&str] = &["aux", "bbl", "bcf", "fdb_latexmk", "fls"];

fn visit(
    dir: &Path,
    extensions: &[&str],
    f: &mut impl FnMut(&Path) -> io::Result<()>,
) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let path = entry.path();
        if kind.is_dir() {
            if ![STATE, "tikz", "tikz-input"].iter().any(|s| {
                entry
                    .file_name()
                    .eq_ignore_ascii_case(std::ffi::OsStr::new(s))
            }) {
                visit(&path, extensions, f)?;
            }
        } else if kind.is_file()
            && path.extension().is_some_and(|e| {
                extensions
                    .iter()
                    .any(|s| e.eq_ignore_ascii_case(std::ffi::OsStr::new(s)))
            })
        {
            f(&path)?;
        }
    }
    Ok(())
}

pub struct Sidecar {
    root: PathBuf,
    backup: Option<TempDir>,
    files: BTreeMap<PathBuf, u64>,
}

impl Sidecar {
    pub fn begin(root: &Path, clean: bool) -> io::Result<Self> {
        retry_locked();
        let state = root.join(STATE);
        fs::create_dir_all(&state)?;
        let backup = (!clean).then(|| tempfile::tempdir_in(state)).transpose()?;
        let mut files = BTreeMap::new();
        visit(root, AUX, &mut |path| {
            let Some(dir) = &backup else {
                return fs::remove_file(path);
            };
            let relative = path.strip_prefix(root).unwrap();
            let dest = dir.path().join(relative);
            fs::create_dir_all(dest.parent().unwrap())?;
            files.insert(relative.to_owned(), fs::copy(path, dest)?);
            Ok(())
        })?;
        Ok(Self {
            root: root.into(),
            backup,
            files,
        })
    }

    pub fn commit(&mut self) {
        self.backup = None;
    }

    // The canceled run cannot safely reuse even a state of Biber or latexmk that seems
    // complete. The common way back from a failure does not go through these files.
    pub fn cancel(&mut self) -> io::Result<()> {
        self.commit();
        let mut error = None;
        visit(&self.root, CANCELLED, &mut |file| {
            if let Err(e) = fs::remove_file(file) {
                error = Some(e);
            }
            Ok(())
        })?;
        error.map_or(Ok(()), Err)
    }

    fn restore(&self, dir: &Path) {
        // Only the files without a previous copy that serves, and with a sign of an
        // interrupted write, fall here. The complete ones, the logs, the formats and the
        // caches stay.
        let Ok(root) = self.root.canonicalize() else {
            return;
        };
        for (relative, size) in &self.files {
            let dest = self.root.join(relative);
            let mut parent = root.clone();
            // A program in the middle may have removed a folder of an include. Creates
            // again what is missing without following links put in its place.
            if !relative.parent().unwrap().components().all(|part| {
                parent.push(part);
                fs::create_dir(&parent).is_ok()
                    || parent.symlink_metadata().is_ok_and(|m| m.is_dir())
            }) {
                continue;
            }
            if fs::rename(dir.join(relative), &dest).is_err() {
                cleanup_truncated(&dest, *size);
            }
        }
        let _ = visit(&self.root, AUX, &mut |p| {
            if !self.files.contains_key(p.strip_prefix(&self.root).unwrap()) {
                // A new and empty file has no copy from before to return to.
                cleanup_truncated(p, 1);
            }
            Ok(())
        });
    }
}

impl Drop for Sidecar {
    fn drop(&mut self) {
        if let Some(dir) = &self.backup {
            self.restore(dir.path());
        }
    }
}

fn cleanup_truncated(path: &Path, prior: u64) {
    if !path
        .symlink_metadata()
        .is_ok_and(|m| m.is_file() && m.len() < prior)
    {
        return;
    }
    let Ok(mut file) = fs::File::open(path) else {
        return;
    };
    let mut last = [0];
    if file.metadata().is_ok_and(|m| m.len() == 0)
        || (file.seek(SeekFrom::End(-1)).is_ok()
            && file.read_exact(&mut last).is_ok()
            && !matches!(last[0], b'\n' | b'\r'))
    {
        let _ = fs::remove_file(path);
    }
}

#[derive(Default, Serialize, Deserialize)]
pub struct Sources(BTreeMap<String, Snapshot>);

impl Sources {
    pub fn capture(&mut self, path: &Path, text: &str) {
        if let Ok(key) = lookup_key(&path.canonicalize().unwrap_or_else(|_| path.to_owned())) {
            self.0.insert(key, Snapshot::new(text));
        }
    }
    pub fn get(&self, path: &Path) -> Option<&Snapshot> {
        self.0.get(&lookup_key(&path.canonicalize().ok()?).ok()?)
    }
}

#[derive(Clone, Serialize, Deserialize)]
struct Build {
    id: String,
    has_errors: bool,
}
#[derive(Serialize, Deserialize)]
struct Pointers {
    current: Build,
    last_clean: Option<Build>,
    show_clean: bool,
}
impl Pointers {
    fn active(&self) -> &Build {
        if self.show_clean
            && let Some(clean) = &self.last_clean
        {
            return clean;
        }
        &self.current
    }
    fn read(state: &Path) -> Option<Self> {
        let p: Self = serde_json::from_slice(&fs::read(state.join("pointers.json")).ok()?).ok()?;
        for build in std::iter::once(&p.current).chain(&p.last_clean) {
            if !build.id.starts_with("pair-")
                || Path::new(&build.id).file_name()? != build.id.as_str()
            {
                return None;
            }
        }
        Some(p)
    }
}

pub fn active(root: &Path) -> Option<(Sources, bool)> {
    let state = root.join(STATE);
    let pointers = Pointers::read(&state)?;
    let build = pointers.active();
    let data = fs::read(state.join(&build.id).join("sources.json")).ok()?;
    Some((serde_json::from_slice(&data).ok()?, build.has_errors))
}

// The reader may still be reading the previous pair when this one is published. The
// removal waits for the screen to let the pair go, with the map.
static VIEWED: Mutex<BTreeMap<PathBuf, (usize, bool)>> = Mutex::new(BTreeMap::new());

pub struct Revision {
    pub main: PathBuf,
    pub dir: PathBuf,
}

impl Revision {
    pub fn open(main: &Path) -> Option<Self> {
        let root = crate::compiler::runner::build_directory(main).ok()?;
        Self::pin(main, &root)
    }

    fn pin(main: &Path, root: &Path) -> Option<Self> {
        let mut viewed = VIEWED.lock().unwrap();
        let state = root.join(STATE);
        let dir = state.join(&Pointers::read(&state)?.active().id);
        if !dir.join("document.pdf").is_file() || !dir.join("synctex.gz").is_file() {
            return None;
        }
        viewed.entry(dir.clone()).or_default().0 += 1;
        Some(Self {
            main: main.into(),
            dir,
        })
    }

    pub fn pdf(&self) -> PathBuf {
        self.dir.join("document.pdf")
    }

    pub fn root(&self) -> &Path {
        self.dir.parent().unwrap().parent().unwrap()
    }

    pub fn sources(&self) -> io::Result<Sources> {
        Ok(serde_json::from_slice(&fs::read(
            self.dir.join("sources.json"),
        )?)?)
    }
}

impl Drop for Revision {
    fn drop(&mut self) {
        let mut viewed = VIEWED.lock().unwrap();
        let (count, retired) = viewed.get_mut(&self.dir).unwrap();
        *count -= 1;
        if *count == 0 {
            if *retired {
                remove_pair(&self.dir);
            }
            viewed.remove(&self.dir);
        }
    }
}

pub fn viewer(main: &Path) -> Option<PathBuf> {
    let root = crate::compiler::runner::build_directory(main).ok()?;
    let path = root
        .join(main.file_name()?)
        .with_extension("viewer.synctex.gz");
    let modified = path.metadata().ok()?.modified().ok()?;
    if main
        .with_extension("synctex.gz")
        .metadata()
        .and_then(|m| m.modified())
        .is_ok_and(|t| t > modified)
    {
        return None;
    }
    Some(path)
}

// A removed generation number never comes back. The working PDF, in turn, may be replaced
// in the next pass.
static LOCKED: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
type Stamp = (std::time::SystemTime, u64);
static SCRATCH: Mutex<BTreeMap<PathBuf, Stamp>> = Mutex::new(BTreeMap::new());

fn stamp(path: &Path) -> io::Result<Stamp> {
    let meta = path.metadata()?;
    Ok((meta.modified()?, meta.len()))
}
pub fn clear_scratch(path: &Path) -> io::Result<()> {
    let mut pending = SCRATCH.lock().unwrap();
    pending.remove(path);
    match fs::remove_file(path) {
        Err(e) if e.raw_os_error() == Some(32) => {
            pending.insert(path.into(), stamp(path)?);
            Ok(())
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

fn unchanged_locked(path: &Path) -> bool {
    SCRATCH
        .lock()
        .unwrap()
        .get(path)
        .is_some_and(|old| stamp(path).as_ref().ok() == Some(old))
}

pub fn shutdown() {
    retry_locked();
    for (path, old) in std::mem::take(&mut *SCRATCH.lock().unwrap()) {
        if stamp(&path).ok() == Some(old) {
            let _ = fs::remove_file(path);
        }
    }
}
fn retire(path: PathBuf, remove: impl FnOnce(&Path) -> io::Result<()>) {
    if let Err(e) = remove(&path)
        && (e.raw_os_error() == Some(32) || e.kind() == io::ErrorKind::PermissionDenied)
    {
        LOCKED.lock().unwrap().push(path);
    }
}
pub fn retry_locked() {
    let pending = std::mem::take(&mut *LOCKED.lock().unwrap());
    for path in pending {
        retire(path.clone(), |p| fs::remove_file(p));
        if let Some(parent) = path.parent() {
            let _ = fs::remove_dir(parent);
        }
    }
}

fn prune(state: &Path, keep: &Pointers) {
    let Ok(entries) = fs::read_dir(state) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(id) = name.to_str() else { continue };
        if !id.starts_with("pair-")
            || keep.current.id == id
            || keep.last_clean.as_ref().is_some_and(|b| b.id == id)
            || !entry.file_type().is_ok_and(|t| t.is_dir())
        {
            continue;
        }
        let dir = entry.path();
        if let Some((_, retired)) = VIEWED.lock().unwrap().get_mut(&dir) {
            *retired = true;
        } else {
            remove_pair(&dir);
        }
    }
}

fn remove_pair(dir: &Path) {
    for name in ["sources.json", "synctex.gz"] {
        let _ = fs::remove_file(dir.join(name));
    }
    retire(dir.join("document.pdf"), |p| fs::remove_file(p));
    let _ = fs::remove_dir(dir);
}

// Publishing asks for a complete gzip, with its end, and not for a whole index. On
// Windows, the names may come in the encoding of the engine.
/// Reads only a complete and limited pair of the private folder of who hosts.
pub fn host_pair(output: &Path, cap: u64) -> io::Result<(Vec<u8>, Vec<u8>)> {
    checked_pair(
        output.with_extension("pdf"),
        output.with_extension("synctex.gz"),
        cap,
    )
}

pub fn checked_pair(pdf: PathBuf, map: PathBuf, cap: u64) -> io::Result<(Vec<u8>, Vec<u8>)> {
    let mut remaining = cap;
    for path in [&pdf, &map] {
        let meta = path.symlink_metadata()?;
        if !meta.is_file() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        remaining = remaining
            .checked_sub(meta.len())
            .ok_or(io::ErrorKind::FileTooLarge)?;
    }
    if io::copy(
        &mut GzDecoder::new(fs::File::open(&map)?).take(cap + 1),
        &mut io::sink(),
    )? > cap
    {
        return Err(io::ErrorKind::FileTooLarge.into());
    }
    if !valid_pdf(&pdf)? || !valid_map(&map)? {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok((fs::read(pdf)?, fs::read(map)?))
}

pub fn install_guest(main: &Path, sources: &Sources, pdf: &[u8], map: &[u8]) -> io::Result<()> {
    let directory = crate::compiler::runner::build_directory(main)?;
    fs::create_dir_all(&directory)?;
    let output = directory.join(main.file_name().ok_or(io::ErrorKind::InvalidInput)?);
    fs::write(output.with_extension("pdf"), pdf)?;
    fs::write(output.with_extension("synctex.gz"), map)?;
    if let Some(warning) = Publication::prepare(&output, main, sources, false, false)?
        .ok_or(io::ErrorKind::InvalidData)?
        .commit()?
    {
        eprintln!("{warning}");
    }
    Ok(())
}

/// A complete map: gzip checks the content, and TeX only writes the last record when it
/// finishes. The engines disagree on the records in the middle.
fn valid_map(path: &Path) -> io::Result<bool> {
    let mut reader = BufReader::new(GzDecoder::new(fs::File::open(path)?));
    let mut line = Vec::new();
    reader.by_ref().take(64).read_until(b'\n', &mut line)?;
    if !line.starts_with(b"SyncTeX Version:") {
        return Ok(false);
    }
    let mut finished = false;
    loop {
        line.clear();
        if reader.read_until(b'\n', &mut line)? == 0 {
            return Ok(finished);
        }
        finished |= line.starts_with(b"Post scriptum:");
    }
}

// Checks the classic xref tables and the streams of PDF 1.5 without needing PDFium in an
// installation with only a compiler.
fn valid_pdf(path: &Path) -> io::Result<bool> {
    let mut file = fs::File::open(path)?;
    let size = file.metadata()?.len();
    let mut header = [0; 8];
    if size < 32 || file.read_exact(&mut header).is_err() || !header.starts_with(b"%PDF-") {
        return Ok(false);
    }
    file.seek(SeekFrom::Start(size.saturating_sub(4096)))?;
    let mut tail = Vec::new();
    file.read_to_end(&mut tail)?;
    let tail = String::from_utf8_lossy(&tail);
    let Some(offset) = tail
        .trim_end()
        .strip_suffix("%%EOF")
        .and_then(|s| s.rsplit_once("startxref"))
        .and_then(|(_, n)| n.trim().parse::<u64>().ok())
        .filter(|n| (8..size).contains(n))
    else {
        return Ok(false);
    };
    file.seek(SeekFrom::Start(offset))?;
    let mut buf = Vec::new();
    file.take(4096).read_to_end(&mut buf)?;
    let xref = String::from_utf8_lossy(&buf);
    Ok(
        (xref.starts_with("xref") && tail.contains("trailer") && tail.contains("/Root"))
            || (xref.contains("obj") && xref.contains("/XRef") && xref.contains("/Root")),
    )
}

// Prepares the slow copies before taking the lock of Stop. If a rename fails, undoes the
// others in the reverse order. The manifest is always the last.
struct Replacement {
    target: PathBuf,
    dir: TempDir,
}

impl Replacement {
    fn stage(source: &Path, target: PathBuf, link: bool) -> io::Result<Self> {
        let dir = tempfile::tempdir_in(target.parent().unwrap())?;
        let next = dir.path().join("next");
        if !link || fs::hard_link(source, &next).is_err() {
            fs::copy(source, &next)?;
        }
        if target.try_exists()? {
            let old = dir.path().join("old");
            if fs::hard_link(&target, &old).is_err() {
                fs::copy(&target, old)?;
            }
        }
        Ok(Self { target, dir })
    }
    fn rollback(&self) -> io::Result<()> {
        let old = self.dir.path().join("old");
        if old.exists() {
            fs::rename(old, &self.target)
        } else {
            fs::remove_file(&self.target)
        }
    }
}

pub struct Publication {
    generation: TempDir,
    aliases: Vec<Replacement>,
    project_pdf: PathBuf,
    copy: io::Result<tempfile::NamedTempFile>,
    pointers: Pointers,
    metadata: tempfile::NamedTempFile,
    pub has_no_map: bool,
}

impl Publication {
    pub fn prepare(
        output: &Path,
        source: &Path,
        sources: &Sources,
        errors: bool,
        prefer_clean: bool,
    ) -> io::Result<Option<Self>> {
        let pdf = output.with_extension("pdf");
        let map = output.with_extension("synctex.gz");
        if unchanged_locked(&pdf) || !pdf.is_file() || !valid_pdf(&pdf)? {
            return Ok(None);
        }
        let has_no_map = !valid_map(&map).unwrap_or(false);
        if has_no_map && errors {
            // The engine stopped in the middle: the last good pair stays.
            return Ok(None);
        }
        let state = output.parent().unwrap().join(STATE);
        fs::create_dir_all(&state)?;
        let generation = tempfile::Builder::new()
            .prefix("pair-")
            .tempdir_in(&state)?;
        let dir = generation.path();
        // LaTeX reads its own PDF the next time; the others write a new one, and renaming
        // spares the disk a copy on each compilation.
        let kept = dir.join("document.pdf");
        let is_spare = crate::format::Format::of(source) != crate::format::Format::Latex;
        if !is_spare || fs::rename(&pdf, &kept).is_err() {
            fs::copy(pdf, kept)?;
        }
        if has_no_map {
            // The PDF deserves to be shown even so.
            let file = fs::File::create(dir.join("synctex.gz"))?;
            flate2::write::GzEncoder::new(file, flate2::Compression::fast()).finish()?;
        } else {
            fs::copy(map, dir.join("synctex.gz"))?;
        }
        let current = Build {
            id: dir.file_name().unwrap().to_string_lossy().into_owned(),
            has_errors: errors,
        };
        let last_clean = if errors {
            Pointers::read(&state).and_then(|p| p.last_clean)
        } else {
            Some(current.clone())
        };
        let pointers = Pointers {
            current,
            last_clean,
            show_clean: errors && prefer_clean,
        };
        let selected = state.join(&pointers.active().id);
        if selected == dir {
            fs::write(dir.join("sources.json"), serde_json::to_vec(sources)?)?;
        }
        let viewed = selected.join("document.pdf");
        let aliases = vec![
            Replacement::stage(
                &selected.join("synctex.gz"),
                output.with_extension("viewer.synctex.gz"),
                true,
            )?,
            Replacement::stage(&viewed, output.with_extension("viewer.pdf"), true)?,
        ];
        // A reader from outside may prevent the replacement. Prepares on the volume of
        // the project, but never includes this copy in the transaction of the cache.
        let project_pdf = source.with_extension("pdf");
        let copy = crate::files::stage_file(&project_pdf, |file| {
            io::copy(&mut fs::File::open(viewed)?, file)?;
            Ok(())
        });
        let metadata = crate::files::stage_file(&state.join("pointers.json"), |file| {
            serde_json::to_writer(file, &pointers)?;
            Ok(())
        })?;
        Ok(Some(Self {
            generation,
            aliases,
            project_pdf,
            copy,
            pointers,
            metadata,
            has_no_map,
        }))
    }
    pub fn commit(self) -> io::Result<Option<String>> {
        let state = self.generation.path().parent().unwrap().to_owned();
        let mut applied = 0;
        let result = (|| {
            for alias in &self.aliases {
                fs::rename(alias.dir.path().join("next"), &alias.target)?;
                applied += 1;
            }
            self.metadata
                .persist(state.join("pointers.json"))
                .map_err(|e| e.error)?;
            Ok::<_, io::Error>(())
        })();
        if result.is_err() {
            for alias in self.aliases[..applied].iter().rev() {
                alias.rollback()?;
            }
        } else {
            let _ = self.generation.keep();
            prune(&state, &self.pointers);
        }
        result?;
        Ok(self
            .copy
            .and_then(|file| file.persist(&self.project_pdf).map_err(|e| e.error))
            .err()
            .map(|e| {
                format!(
                    "Warning: could not update {}: {e}",
                    self.project_pdf.display()
                )
            }))
    }
}

/// Writes a minimal PDF and its SyncTeX, as a compiler would.
#[cfg(any(test, feature = "testing"))]
pub fn write_test_pair(output: &Path, name: &str) -> io::Result<()> {
    use flate2::{Compression, write::GzEncoder};
    use std::io::Write;
    let mut pdf = format!("%PDF-1.4\n%{name}\n");
    let mut offsets = Vec::new();
    for object in [
        "<< /Type /Catalog /Pages 2 0 R >>",
        "<< /Type /Pages /Count 1 /Kids [3 0 R] >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] >>",
    ] {
        offsets.push(pdf.len());
        pdf.push_str(&format!("{} 0 obj\n{object}\nendobj\n", offsets.len()));
    }
    let xref = pdf.len();
    pdf.push_str("xref\n0 4\n0000000000 65535 f \n");
    for n in offsets {
        pdf.push_str(&format!("{n:010} 00000 n \n"));
    }
    pdf.push_str(&format!(
        "trailer\n<< /Size 4 /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n"
    ));
    fs::write(output.with_extension("pdf"), pdf)?;
    let mut gz = GzEncoder::new(
        fs::File::create(output.with_extension("synctex.gz"))?,
        Compression::fast(),
    );
    gz.write_all(b"SyncTeX Version:1\nInput:1:main.tex\nContent:\n{1\n}1\nPostamble:\nCount:2\nPost scriptum:\n")?;
    gz.finish()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versioned_swap_waits_for_viewer_and_survives_copy_failure() -> io::Result<()> {
        let project = tempfile::tempdir()?;
        let root = project.path().join("cache");
        fs::create_dir(&root)?;
        let source = project.path().join("ç ã é 🙂.tex");
        let output = root.join(source.file_name().unwrap());
        let run = |text| -> io::Result<_> {
            fs::write(&source, text)?;
            write_test_pair(&output, text)?;
            let mut sources = Sources::default();
            sources.capture(&source, text);
            Publication::prepare(&output, &source, &sources, false, false)?
                .unwrap()
                .commit()
        };
        assert!(run("first")?.is_none());
        let old = Revision::pin(&source, &root).unwrap();
        let previous = old.pdf();
        let project_pdf = source.with_extension("pdf");
        #[cfg(windows)]
        let _reader = {
            use std::os::windows::fs::OpenOptionsExt;
            fs::OpenOptions::new()
                .read(true)
                .share_mode(1)
                .open(&project_pdf)?
        };
        #[cfg(not(windows))]
        {
            fs::remove_file(&project_pdf)?;
            fs::create_dir(&project_pdf)?;
        }
        assert!(run("second")?.is_some());
        let current = Revision::pin(&source, &root).unwrap();
        assert_ne!(previous, current.pdf());
        assert!(previous.exists());
        for (revision, text) in [(&old, "first"), (&current, "second")] {
            let index = crate::compiler::synctex::Index::load_revision(revision, None)?;
            assert_eq!(index.sources.get(&source).unwrap().text, text);
        }
        drop(old);
        assert!(!previous.exists());
        assert!(current.pdf().exists());
        assert!(current.dir.join("synctex.gz").exists());
        Ok(())
    }

    #[test]
    fn nonstopmode_current_and_last_clean_stay_paired_and_bounded() -> io::Result<()> {
        let project = tempfile::tempdir()?;
        let root = project.path().join("cache");
        fs::create_dir(&root)?;
        let state = root.join(STATE);
        let source = project.path().join("main.tex");
        let output = root.join("main.tex");
        let run = |name: &str, errors, prefer| -> io::Result<()> {
            fs::write(&source, name)?;
            let mut sources = Sources::default();
            sources.capture(&source, name);
            write_test_pair(&output, name)?;
            Publication::prepare(&output, &source, &sources, errors, prefer)?
                .unwrap()
                .commit()
                .map(|_| ())
        };
        run("clean", false, false)?;
        let clean = Pointers::read(&state).unwrap().current.id;
        run("nonstopmode", true, false)?;
        let p = Pointers::read(&state).unwrap();
        assert!(p.current.has_errors);
        assert_eq!(p.last_clean.unwrap().id, clean);
        let (sources, errors) = active(&root).unwrap();
        assert!(errors);
        assert_eq!(sources.get(&source).unwrap().text, "nonstopmode");
        assert!(fs::read_to_string(output.with_extension("viewer.pdf"))?.contains("nonstopmode"));
        run("other", true, true)?;
        assert!(!state.join(p.current.id).exists());
        assert_eq!(active(&root).unwrap().0.get(&source).unwrap().text, "clean");
        assert!(fs::read_to_string(source.with_extension("pdf"))?.contains("clean"));
        assert!(output.with_extension("viewer.synctex.gz").is_file());
        fs::write(output.with_extension("synctex.gz"), "unfinished")?;
        assert!(
            Publication::prepare(&output, &source, &Sources::default(), true, false)?.is_none()
        );
        write_test_pair(&output, "bad")?;
        fs::write(output.with_extension("pdf"), "%PDF-1.4\n%%EOF\n")?;
        assert!(
            Publication::prepare(&output, &source, &Sources::default(), true, false)?.is_none()
        );
        assert_eq!(Pointers::read(&state).unwrap().active().id, clean);
        run("new", false, false)?;
        assert!(!state.join(clean).exists());
        assert_eq!(fs::read_dir(state)?.count(), 2);
        Ok(())
    }

    #[test]
    fn restore_failure_only_removes_truncated_aux() -> io::Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        for name in ["main.aux", "main.toc", "main.bbl", "main.idx"] {
            fs::write(root.join(name), "previous contents\n")?;
        }
        let guard = Sidecar::begin(root, false)?;
        fs::remove_dir_all(guard.backup.as_ref().unwrap().path())?;
        fs::write(root.join("main.aux"), "\\broken{")?;
        fs::write(root.join("main.idx"), "")?;
        fs::write(root.join("main.toc"), "ok\n")?;
        fs::write(root.join("main.fmt"), "")?;
        drop(guard);
        for name in ["main.toc", "main.bbl", "main.fmt"] {
            assert!(root.join(name).exists());
        }
        for name in ["main.aux", "main.idx"] {
            assert!(!root.join(name).exists());
        }
        Ok(())
    }

    #[test]
    fn clean_aux_rebuild_never_restores_corruption_or_touches_tikz() -> io::Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        fs::create_dir(root.join("tikz"))?;
        fs::write(root.join("tikz/cache.aux"), "cache")?;
        for ext in AUX {
            fs::write(root.join("main").with_extension(ext), "bad")?;
        }
        drop(Sidecar::begin(root, true)?);
        for ext in AUX {
            assert!(!root.join("main").with_extension(ext).exists());
        }
        assert_eq!(fs::read_to_string(root.join("tikz/cache.aux"))?, "cache");
        Ok(())
    }

    #[test]
    fn stop_restores_nested_aux_and_excludes_large_outputs() -> io::Result<()> {
        let tmp = tempfile::tempdir()?;
        let root = tmp.path();
        fs::create_dir_all(root.join("sub/ç ã é 🙂"))?;
        fs::create_dir(root.join("tikz"))?;
        for ext in AUX {
            fs::write(
                root.join("sub/ç ã é 🙂/chapter").with_extension(ext),
                "before\n",
            )?;
        }
        for other in [
            "main.fmt",
            "main.png",
            "tikz/cache.aux",
            "main.fls",
            "main.viewer.pdf",
        ] {
            fs::write(root.join(other), "keep")?;
        }
        let guard = Sidecar::begin(root, false)?;
        assert_eq!(guard.files.len(), AUX.len());
        fs::remove_dir_all(root.join("sub"))?;
        drop(guard);
        for ext in AUX {
            assert_eq!(
                fs::read_to_string(root.join("sub/ç ã é 🙂/chapter").with_extension(ext))?,
                "before\n"
            );
        }
        Ok(())
    }

    #[test]
    fn windows_sharing_violation_retries_retired_pdf() -> io::Result<()> {
        let temp = tempfile::tempdir()?;
        let old = temp.path().join("retired.pdf");
        fs::write(&old, "old")?;
        let replacement = temp.path().join("main.pdf");
        fs::write(&replacement, "new")?;
        retire(old.clone(), |_| Err(io::Error::from_raw_os_error(32)));
        retry_locked();
        assert!(!old.exists());
        assert_eq!(fs::read_to_string(replacement)?, "new");
        Ok(())
    }
}
