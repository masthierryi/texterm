//! Hospedar a partir de uma cópia, quando a pasta original é sincronizada.
//!
//! O OneDrive e a sessão escrevendo no mesmo arquivo não acabam bem. Ideia central: a
//! sessão trabalha em uma cópia que guarda o resumo de cada arquivo no começo; no fim,
//! o que só mudou de um lado volta sozinho e o que mudou nos dois é perguntado. Nenhum
//! participante escolhe o caminho da pasta original.
//!
//! Entra: o projeto. Sai: a cópia e, depois, a junção.
use super::boundary::{self, Boundary};
use crate::{
    files::{
        folders::project_hash,
        paths::confined_path,
        sha256_hex,
        writer_lock::{ProjectWriter, canonical_project},
    },
    history::History,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    sync::LazyLock,
};

const MANIFEST: &str = ".texterm-session.json";
const WARN_BYTES: u64 = 256 * 1024 * 1024;
type Files = BTreeMap<String, Vec<u8>>;

pub fn workspace(original: &Path) -> io::Result<PathBuf> {
    Ok(crate::files::folders::collaboration_dir()?
        .join("sessions")
        .join(project_hash(original)?))
}

pub fn cloud_hint(root: &Path, isolated: bool) -> bool {
    !isolated
        && root.iter().any(|part| {
            ["OneDrive", "Dropbox", "Google Drive", "iCloud"]
                .iter()
                .any(|s| part.eq_ignore_ascii_case(s))
        })
}

fn escapes(target: &str, mut depth: usize) -> bool {
    let name = target.replace('\\', "/");
    if name.starts_with('/') || name.as_bytes().get(1) == Some(&b':') {
        return true;
    }
    for piece in name.split('/') {
        match piece {
            ".." if depth == 0 => return true,
            ".." => depth -= 1,
            "" | "." => (),
            _ => depth += 1,
        }
    }
    false
}

fn external_paths(file: &str, text: &str) -> Vec<String> {
    static COMMAND: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(concat!(
            r"\\(?:input|include)\b\s*(?:\{([^{}]*)\}|([^\s{}]+))",
            r"|\\graphicspath\s*\{((?:\s*\{[^{}]*\}\s*)+)\}"
        ))
        .unwrap()
    });
    static GROUP: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r"\{([^{}]*)\}").unwrap());
    let code = crate::latex::strip_comments(text);
    let depth = file.matches('/').count();
    let mut lines = code.match_indices('\n').peekable();
    let mut line = 1;
    let mut found = vec![];
    let mut check = |pos: usize, value: &str| {
        let target = value.trim().trim_matches('"');
        if escapes(target, depth) {
            while lines.next_if(|(at, _)| *at < pos).is_some() {
                line += 1;
            }
            found.push(format!("{file}:{line} -> {target}"));
        }
    };
    for captures in COMMAND.captures_iter(&code) {
        if let Some(path) = captures.get(1).or_else(|| captures.get(2)) {
            check(captures.get(0).unwrap().start(), path.as_str());
        } else if let Some(group) = captures.get(3) {
            for entry in GROUP.captures_iter(group.as_str()) {
                check(group.start() + entry.get(1).unwrap().start(), &entry[1]);
            }
        }
    }
    found
}

fn size(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KiB", bytes as f64 / 1024.)
    } else {
        format!("{:.1} MiB", bytes as f64 / 1048576.)
    }
}

#[derive(Default, Serialize, Deserialize, Debug)]
pub struct Preflight {
    pub bytes: u64,
    pub external: Vec<String>,
    pub blocked: bool,
    largest: Vec<(u64, String)>,
    skipped: Vec<(u64, String)>,
}

/// Mantém os maiores.
fn keep(files: &mut Vec<(u64, String)>, limit: usize, bytes: u64, name: String) {
    files.push((bytes, name));
    files.sort_unstable_by(|a, b| b.cmp(a));
    files.truncate(limit);
}

impl Preflight {
    /// Uma linha para cada coisa a saber, com os arquivos em lista.
    pub fn summary(&self) -> String {
        let item = |text: &str| format!("  • {text}");
        let files = |files: &[(u64, String)]| {
            let lines = files.iter();
            let lines = lines.map(|(bytes, path)| item(&format!("{path} · {}", size(*bytes))));
            lines.collect::<Vec<_>>()
        };
        let mut lines = vec![format!("Eligible files · {}", size(self.bytes))];
        if !self.external.is_empty() {
            lines.push("External references may break in the copy".into());
            lines.extend(self.external.iter().map(|text| item(text)));
        }
        if self.bytes > WARN_BYTES {
            lines.push("Large copy · over 256 MiB".into());
        }
        if self.blocked {
            if self.bytes > boundary::SNAPSHOT_LIMIT {
                lines.push("Reduce eligible files to 128 MiB total before hosting.".into());
            }
            if self
                .largest
                .iter()
                .any(|(len, _)| *len > boundary::FILE_LIMIT)
            {
                lines.push("Move or reduce files over 16 MiB before hosting.".into());
            }
            lines.push("Largest eligible files".into());
            lines.extend(files(&self.largest));
        }
        if !self.skipped.is_empty() {
            lines.push("Skipped by the sharing rules (excluded from total)".into());
            lines.extend(files(&self.skipped));
        }
        lines.join("\n")
    }
}

#[derive(Serialize, Deserialize)]
struct Baseline {
    // Os manifestos de sessões antigas só têm resumos e usam a comparação de dois
    // lados.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    text: Option<String>,
    sha256: String,
    size: u64,
    ending: Ending,
}
#[derive(Serialize, Deserialize, PartialEq, Debug)]
enum Ending {
    Lf,
    Crlf,
    Mixed,
    None,
    Binary,
}

fn ending(name: &str, bytes: &[u8]) -> Ending {
    if super::guest::binary(name) || bytes.contains(&0) {
        return Ending::Binary;
    }
    let Ok(text) = std::str::from_utf8(bytes) else {
        return Ending::Binary;
    };
    let crlf = text.matches("\r\n").count();
    match (crlf, text.matches('\n').count()) {
        (0, 0) => Ending::None,
        (0, _) => Ending::Lf,
        (a, b) if a == b => Ending::Crlf,
        _ => Ending::Mixed,
    }
}

#[derive(Serialize, Deserialize)]
struct Manifest {
    original: PathBuf,
    data: PathBuf,
    rc: bool,
    // Caminhos portáteis a partir da raiz, com todos os arquivos binários.
    files: BTreeMap<String, Baseline>,
    #[serde(default)]
    resolved: BTreeMap<String, (Option<String>, Option<String>)>,
}

fn scan(boundary: &Boundary) -> io::Result<Files> {
    let mut files = Files::new();
    let mut size = 0;
    for path in boundary.scan()? {
        let bytes = boundary::read(&boundary.file(&path)?, size)?;
        size += bytes.len() as u64;
        files.insert(boundary::portable(&path)?, bytes);
    }
    Ok(files)
}

/// Grava os arquivos e espera o disco tê-los, vários ao mesmo tempo: um a um, uma pasta
/// com milhares deles custa o mesmo número de esperas.
fn write_all(root: &Path, files: &Files) -> io::Result<()> {
    let files: Vec<_> = files.iter().collect();
    let write = |(name, bytes): &(&String, &Vec<u8>)| {
        let path = root.join(Path::new(name).components().collect::<PathBuf>());
        fs::create_dir_all(path.parent().unwrap())?;
        let mut file = fs::File::create_new(&path)?;
        file.write_all(bytes)?;
        file.sync_all()
    };
    std::thread::scope(|scope| {
        let part = files.len().div_ceil(16).max(1);
        let work = |files| scope.spawn(move || <[_]>::iter(files).try_for_each(write));
        let workers: Vec<_> = files.chunks(part).map(work).collect();
        workers
            .into_iter()
            .try_for_each(|worker| worker.join().expect("a copy worker panicked"))
    })
}

/// Quem chama tem a trava do original desde a aprovação até o fim da sessão.
pub fn prepare(
    original: &Path,
    data: &Path,
    rc: bool,
    confirm: impl FnOnce(&Preflight) -> io::Result<bool>,
) -> io::Result<Option<PathBuf>> {
    let target = workspace(original)?;
    let base = target.parent().unwrap();
    fs::create_dir_all(base)?;
    if target.try_exists()?
        || base.canonicalize()?.starts_with(original)
        || data.starts_with(&target)
    {
        return Err(super::invalid(
            "Session already exists or overlaps project data",
        ));
    }
    let source = Boundary::new(original.to_owned(), data, rc);
    let mut report = Preflight::default();
    let paths = source.scan_with_exclusions(|path, bytes| {
        keep(&mut report.skipped, 30, bytes, path.display().to_string());
    })?;
    for path in &paths {
        let len = source.file(path)?.metadata()?.len();
        report.bytes = report.bytes.saturating_add(len);
        keep(&mut report.largest, 3, len, boundary::portable(path)?);
        report.blocked |= len > boundary::FILE_LIMIT || report.bytes > boundary::SNAPSHOT_LIMIT;
    }
    let mut files = Files::new();
    let mut read = 0;
    for path in paths {
        let name = boundary::portable(&path)?;
        // Com arquivos grandes demais, ainda examina as referências das fontes dentro
        // do limite de leitura de sempre. Os grandes nunca são carregados.
        if report.blocked
            && (!crate::project::tex(&path)
                || boundary::check_size(source.file(&path)?.metadata()?.len(), read).is_err())
        {
            continue;
        }
        let bytes = boundary::read(&source.file(&path)?, read)?;
        read += bytes.len() as u64;
        if !super::guest::binary(&name)
            && let Ok(text) = std::str::from_utf8(&bytes)
        {
            report.external.extend(external_paths(&name, text));
        }
        files.insert(name, bytes);
    }
    if report.blocked {
        confirm(&report)?;
        return Ok(None);
    }
    report.bytes = read;
    if !confirm(&report)? {
        return Ok(None);
    }
    // Publica a pasta completa em uma troca de nome. Uma queda durante a cópia não pode
    // transformar meia árvore em um monte de exclusões.
    let stage = tempfile::tempdir_in(base)?;
    let mut manifest = Manifest {
        original: original.to_owned(),
        data: data.to_owned(),
        rc,
        files: BTreeMap::new(),
        resolved: BTreeMap::new(),
    };
    write_all(stage.path(), &files)?;
    for (name, bytes) in files {
        manifest.files.insert(
            name.clone(),
            Baseline {
                text: (!super::guest::binary(&name) && crate::diff::textual(&bytes))
                    .then(|| String::from_utf8(bytes.clone()).unwrap()),
                sha256: sha256_hex(&bytes),
                size: bytes.len() as u64,
                ending: ending(&name, &bytes),
            },
        );
    }
    crate::files::write_file(&stage.path().join(MANIFEST), |f| {
        f.write_all(&serde_json::to_vec(&manifest)?)
    })?;
    fs::rename(stage.path(), &target)?;
    Ok(Some(target))
}

fn load(dir: &Path) -> io::Result<Manifest> {
    let base = crate::files::folders::collaboration_dir()?.join("sessions");
    let name = dir.file_name().ok_or(io::ErrorKind::InvalidData)?;
    if dir.parent() != Some(&base)
        || confined_path(&base, Path::new(name))? != dir.canonicalize()?
    {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let m: Manifest =
        // De uma leitura só: byte a byte, um projeto grande levava meio minuto.
        serde_json::from_slice(&fs::read(confined_path(dir, Path::new(MANIFEST))?)?)?;
    if !m.original.is_absolute()
        || workspace(&m.original)? != dir
        || m.files.keys().any(|n| !boundary::allowed(n, m.rc))
    {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(m)
}

// Procurar nunca pode tomar, nem por um instante, a trava de quem salva ou junta. Esta
// outra só vive enquanto o anfitrião vive, também em uma queda.
fn activity_path(dir: &Path) -> io::Result<PathBuf> {
    let name = dir.file_name().ok_or(io::ErrorKind::InvalidInput)?;
    Ok(crate::files::folders::collaboration_dir()?
        .join("collab")
        .join(name)
        .with_extension("active"))
}

pub fn activity(dir: &Path) -> io::Result<fs::File> {
    let marker = fs::File::options()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(activity_path(dir)?)?;
    marker.lock()?;
    Ok(marker)
}

pub fn pending() -> io::Result<Vec<PathBuf>> {
    let base = crate::files::folders::collaboration_dir()?.join("sessions");
    let mut dirs = vec![];
    if base.try_exists()? {
        for entry in fs::read_dir(base)? {
            let entry = entry?;
            let path = entry.path();
            if entry.file_type()?.is_dir()
                && entry
                    .file_name()
                    .to_str()
                    .is_some_and(|s| s.len() == 24 && s.bytes().all(|b| b.is_ascii_hexdigit()))
            {
                if let Ok(marker) = fs::File::open(activity_path(&path)?)
                    && matches!(marker.try_lock_shared(), Err(fs::TryLockError::WouldBlock))
                {
                    continue;
                }
                dirs.push(path);
            }
        }
    }
    Ok(dirs)
}

pub fn original(dir: &Path) -> io::Result<PathBuf> {
    Ok(load(dir)?.original)
}

use crate::diff::DiffDocument;

#[derive(Clone)]
pub enum Resolution {
    Session,
    Original,
    Edited(String),
}
use std::sync::Arc;

/// Congela exatamente as revisões comparadas. A tela não pode reabrir um caminho que
/// talvez já seja outra revisão da nuvem.
#[derive(Clone, PartialEq)]
pub struct Conflict {
    pub name: String,
    pub reason: &'static str,
    base: Option<Arc<str>>,
    original: Option<Arc<[u8]>>,
    session: Option<Arc<[u8]>>,
}
impl Conflict {
    pub fn revisions(&self, root: &Path, dir: &Path) -> Vec<crate::files::DiskRevision> {
        use crate::files::DiskRevision;
        vec![
            DiskRevision::new(root, self.original.as_deref()),
            DiskRevision::new(dir, self.session.as_deref()),
        ]
    }

    pub fn reload(&mut self, dir: &Path) -> io::Result<()> {
        let m = load(dir)?;
        let read = |root: Boundary| match root
            .file(Path::new(&self.name))
            .and_then(|p| boundary::read(&p, 0))
        {
            Ok(bytes) => Ok(Some(Arc::from(bytes))),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        };
        let original = read(Boundary::new(
            canonical_project(&m.original)?,
            &m.data,
            m.rc,
        ))?;
        let session = read(Boundary::with_workspace(
            canonical_project(dir)?,
            &m.data,
            m.rc,
            true,
        ))?;
        self.original = original;
        self.session = session;
        Ok(())
    }

    pub fn document(&self, dir: &Path) -> DiffDocument {
        let mut doc = DiffDocument::session(
            &self.name,
            format!("session:{}", dir.display()),
            self.base.as_deref().map(str::as_bytes),
            self.original.as_deref(),
            self.session.as_deref(),
            super::guest::binary(&self.name),
        );
        if self
            .base
            .as_deref()
            .and_then(crate::line_endings::LineEnding::detect)
            == Some(crate::line_endings::LineEnding::Crlf)
        {
            doc.line_ending = crate::line_endings::LineEnding::Crlf;
        }
        doc
    }
    #[cfg(any(test, feature = "testing"))]
    pub fn versions(&self) -> (String, String) {
        let text = |b: &Option<Arc<[u8]>>| {
            String::from_utf8(b.as_deref().unwrap_or_default().to_vec()).unwrap()
        };
        (text(&self.session), text(&self.original))
    }
    pub fn comparison(&self) -> String {
        let doc = self.document(Path::new(""));
        if let Some(reason) = doc.non_textual_reason {
            return reason.into();
        }
        let mut text = String::from("- Original\n+ Session\n");
        for h in &doc.hunks {
            for (prefix, body) in [(' ', &h.context), ('-', &h.left), ('+', &h.right)] {
                for line in body.lines() {
                    text.push_str(&format!("{prefix} {line}\n"));
                }
            }
        }
        text.push_str(&doc.tail);
        text
    }
}

pub type Decisions = Vec<(Conflict, Resolution)>;
#[derive(Default)]
pub struct Recovered {
    pub root: PathBuf,
    pub written: usize,
    pub sources: Vec<PathBuf>,
}

#[derive(Default)]
pub struct MergeReport {
    pub sources: Vec<PathBuf>,
    pub conflicts: Vec<Conflict>,
    pub written: usize,
}

fn current(root: &Boundary, name: &str) -> io::Result<Option<String>> {
    match root
        .file(Path::new(name))
        .and_then(|p| boundary::read(&p, 0))
    {
        Ok(bytes) => Ok(Some(sha256_hex(&bytes))),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

fn formatted(bytes: &[u8], prior: Option<&Baseline>) -> Vec<u8> {
    if let Some(base) = prior
        && matches!(base.ending, Ending::Crlf | Ending::Lf)
        && !bytes.contains(&0)
        && let Ok(text) = std::str::from_utf8(bytes)
    {
        let normalized = crate::line_endings::fragment_lf(text);
        if base.ending == Ending::Crlf {
            return normalized.replace('\n', "\r\n").into_bytes();
        }
        return normalized.into_owned().into_bytes();
    }
    bytes.to_owned()
}

fn install(
    root: &Boundary,
    name: &str,
    bytes: Option<&Vec<u8>>,
    prior: Option<&Baseline>,
    expected: &Option<String>,
) -> io::Result<()> {
    let relative = Path::new(name);
    if bytes.is_some() {
        super::guest::checked(&root.root, name)?;
    }
    let path = root.destination(relative)?;
    let temp = bytes
        .map(|bytes| {
            crate::files::stage_file(&path, |file| file.write_all(&formatted(bytes, prior)))
        })
        .transpose()?;
    if current(root, name)? != *expected {
        return Err(super::invalid(
            "Original changed during write-back. Review again.",
        ));
    }
    crate::files::publish_checked_by(&path, temp, expected.as_deref(), |parked| {
        let moved = confined_path(
            &root.root,
            parked.strip_prefix(&root.root).map_err(io::Error::other)?,
        )?;
        Ok(sha256_hex(&boundary::read(&moved, 0)?))
    })
}

/// As escolhas são conferidas contra os dois resumos, e uma edição feita com a janela
/// aberta anula a aprovação. Os arquivos sem conflito podem ser gravados à parte.
pub fn merge(dir: &Path, choices: &Decisions) -> io::Result<Vec<Conflict>> {
    Ok(merge_report(dir, choices)?.conflicts)
}

pub fn merge_report(dir: &Path, choices: &Decisions) -> io::Result<MergeReport> {
    let mut m = load(dir)?;
    // No Windows, as travas de outro processo podem durar um instante depois do fim
    // dele.
    let acquire = |path: &Path| {
        let start = std::time::Instant::now();
        loop {
            match ProjectWriter::acquire(path) {
                Err(e)
                    if e.kind() == io::ErrorKind::WouldBlock
                        && start.elapsed() < std::time::Duration::from_secs(1) =>
                {
                    std::thread::sleep(std::time::Duration::from_millis(20))
                }
                result => return result,
            }
        }
    };
    let _writer = acquire(&m.original)?;
    let _copy = acquire(dir)?;
    let root = Boundary::new(canonical_project(&m.original)?, &m.data, m.rc);
    let copy = Boundary::with_workspace(canonical_project(dir)?, &m.data, m.rc, true);
    let session = scan(&copy)?;
    let names: BTreeSet<_> = m.files.keys().chain(session.keys()).collect();
    let mut conflicts = Vec::new();
    let mut changes = Vec::new();
    let mut backup = Files::new();
    let mut size = 0;
    for name in names {
        let disk = match root
            .file(Path::new(name))
            .and_then(|p| boundary::read(&p, size))
        {
            Ok(bytes) => Some(bytes),
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(e) => return Err(e),
        };
        // A maioria dos arquivos não mudou, e saber isso não precisa de resumo.
        if disk.is_some() && session.get(name) == disk.as_ref() {
            continue;
        }
        let baseline = m.files.get(name).map(|b| &b.sha256);
        let edited = session.get(name).map(|b| sha256_hex(b));
        let old = disk.as_deref().map(sha256_hex);
        if m.resolved
            .get(name)
            .is_some_and(|(disk, copy)| *disk == old && *copy == edited)
        {
            continue;
        }
        if old == edited
            || session
                .get(name)
                .zip(disk.as_ref())
                .is_some_and(|(b, d)| formatted(b, m.files.get(name)) == *d)
        {
            continue;
        }
        let mut manual = None;
        if old.as_ref() != baseline
            || edited.is_none()
            || choices.iter().any(|(item, _)| item.name == *name)
        {
            let reason = match (baseline, &old, &edited) {
                (None, _, _) => "Added in both folders",
                (_, None, _) => "Original deleted",
                (_, _, None) => "Deleted in session · keeping session removes the original",
                _ => "Original modified outside the session",
            };
            let conflict = Conflict {
                name: name.clone(),
                reason,
                base: m
                    .files
                    .get(name)
                    .and_then(|b| {
                        b.text
                            .as_deref()
                            .filter(|s| sha256_hex(s.as_bytes()) == b.sha256)
                    })
                    .map(Arc::from),
                original: disk.as_deref().map(Arc::from),
                session: session.get(name).map(|v| Arc::from(v.as_slice())),
            };
            match choices.iter().find(|(c, _)| c == &conflict) {
                Some((_, Resolution::Session)) => (),
                Some((_, Resolution::Original)) => {
                    m.resolved.insert(name.clone(), (old, edited));
                    continue;
                }
                Some((_, Resolution::Edited(text))) => {
                    boundary::check_size(text.len() as u64, 0)?;
                    manual = Some(text.as_bytes().to_vec());
                }
                None => {
                    // As revisões originais congeladas entram no mesmo limite de memória dos
                    // backups, mesmo em conflitos não resolvidos.
                    size += disk.as_ref().map_or(0, |bytes| bytes.len() as u64);
                    conflicts.push(conflict);
                    continue;
                }
            }
        }
        if let Some(bytes) = disk {
            size += bytes.len() as u64;
            backup.insert(name.clone(), bytes);
        }
        changes.push((name, old, manual));
    }
    let written = changes.len();
    let mut sources = Vec::new();
    if !changes.is_empty() {
        History::new(&root.root)?.before_session_merge(&backup)?;
        for (name, expected, manual) in changes {
            install(
                &root,
                name,
                manual.as_ref().or_else(|| session.get(name)),
                if manual.is_some() {
                    None
                } else {
                    m.files.get(name)
                },
                &expected,
            )?;
            if choices.iter().any(|(c, _)| c.name == *name) {
                let applied = manual.as_ref().map(|v| sha256_hex(v)).or_else(|| {
                    session
                        .get(name)
                        .map(|v| sha256_hex(&formatted(v, m.files.get(name))))
                });
                m.resolved.insert(
                    name.clone(),
                    (applied, session.get(name).map(|v| sha256_hex(v))),
                );
            }
            if !super::guest::binary(name) && (manual.is_some() || session.contains_key(name)) {
                sources.push(PathBuf::from(name));
            }
        }
    }
    if conflicts.is_empty() {
        if scan(&copy)? != session {
            return Err(super::invalid(
                "Session changed during write-back. Review again.",
            ));
        }
        retire(dir, false)?;
    } else if !choices.is_empty() {
        crate::files::write_file(&confined_path(dir, Path::new(MANIFEST))?, |file| {
            file.write_all(&serde_json::to_vec(&m)?)
        })?;
    }
    Ok(MergeReport {
        conflicts,
        written,
        sources,
    })
}

pub fn discard(dir: &Path) -> io::Result<()> {
    let _copy = ProjectWriter::acquire(dir)?;
    retire(dir, true)
}

fn retire(dir: &Path, discard: bool) -> io::Result<()> {
    let local = crate::files::folders::collaboration_dir()?;
    let base = local.join("sessions");
    let name = dir.file_name().ok_or(io::ErrorKind::InvalidInput)?;
    if dir.parent() != Some(&base)
        || confined_path(&base, Path::new(name))? != dir.canonicalize()?
    {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    if discard {
        fs::remove_dir_all(dir)
    } else {
        // Guarda os arquivos não acompanhados (inclusive os PDFs gerados) e as versões
        // exatas da sessão, mesmo que a escolha tenha sido o original.
        let archive = local.join("session-archive");
        fs::create_dir_all(&archive)?;
        fs::rename(dir, archive.join(yrs::uuid_v4().to_string()))
    }
}

#[cfg(test)]
mod tests;
