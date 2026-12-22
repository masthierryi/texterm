//! Portable project names are UTF-8, slash separated, and relative to one root.
use crate::files::paths;
use std::{
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
};

pub(super) const FILE_LIMIT: u64 = 16 * 1024 * 1024;
pub(super) const SNAPSHOT_LIMIT: u64 = 128 * 1024 * 1024;

pub(super) fn check_size(size: u64, other: u64) -> io::Result<()> {
    if size > FILE_LIMIT || other > SNAPSHOT_LIMIT - size {
        return Err(io::ErrorKind::FileTooLarge.into());
    }
    Ok(())
}

pub(super) fn read(path: &Path, other: u64) -> io::Result<Vec<u8>> {
    let file = fs::File::open(path)?;
    check_size(file.metadata()?.len(), other)?;
    let mut bytes = Vec::new();
    file.take(FILE_LIMIT + 1).read_to_end(&mut bytes)?;
    check_size(bytes.len() as u64, other)?;
    Ok(bytes)
}

pub(super) fn portable(path: &Path) -> io::Result<String> {
    let name = path.to_str().ok_or(io::ErrorKind::InvalidData)?;
    Ok(if cfg!(windows) {
        name.replace('\\', "/")
    } else {
        name.to_owned()
    })
}

pub(super) fn key(path: &Path) -> io::Result<String> {
    Ok(paths::lookup_key(path)?.to_uppercase())
}

fn component(name: &str) -> bool {
    let stem = name.split('.').next().unwrap().trim_end();
    !name.is_empty()
        && !name.ends_with([' ', '.'])
        && !name.contains(['\\', ':', '<', '>', '"', '|', '?', '*'])
        && !name.chars().any(char::is_control)
        && !matches!(stem, "con" | "prn" | "aux" | "nul" | "conin$" | "conout$")
        && !["com", "lpt"].iter().any(|p| name_device(stem, p))
        && !matches!(
            name,
            "texmf.cnf" | ".texterm" | ".git" | "appdata" | "recipes" | "texterm" | "termtex"
        )
        && ![".fmt", ".log", ".aux"].iter().any(|s| name.ends_with(s))
        && !name.contains(".synctex")
}

fn name_device(stem: &str, prefix: &str) -> bool {
    stem.strip_prefix(prefix).is_some_and(|n| {
        matches!(
            n,
            "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
        )
    })
}

fn directory(name: &str) -> bool {
    component(name)
        && !matches!(
            name,
            "build"
                | "_build"
                | ".build"
                | "build-output"
                | "build_output"
                | ".out"
                | "_out"
                | "out"
                | "output"
                | "dist"
                | "target"
                | "latex.out"
                | ".latexmk"
                | "latexmkrc"
                | ".latexmkrc"
        )
}

pub(super) fn allowed(relative: &str, rc: bool) -> bool {
    let lower = relative.to_lowercase();
    let mut parts = lower.split('/');
    let name = parts.next_back().unwrap();
    if !component(name) || !parts.clone().all(directory) {
        return false;
    }
    if matches!(name, "latexmkrc" | ".latexmkrc") {
        return rc;
    }
    match name.rsplit_once('.') {
        Some(("", _)) | None => false,
        Some((_, "pdf")) => parts.any(|d| {
            matches!(
                d,
                "fig" | "figs" | "figure" | "figures" | "images" | "graphics" | "assets"
            )
        }),
        Some((_, ext)) => matches!(
            ext,
            "tex"
                | "bib"
                | "sty"
                | "cls"
                | "bst"
                | "tikz"
                | "pgf"
                | "csv"
                | "dat"
                | "cfg"
                | "def"
                | "ltx"
                | "txt"
                | "md"
                | "png"
                | "jpg"
                | "jpeg"
                | "svg"
                | "eps"
        ),
    }
}

pub(super) struct Boundary {
    pub root: PathBuf,
    pub rc: bool,
    excluded: Vec<PathBuf>,
}

impl Boundary {
    pub fn new(root: PathBuf, data: &Path, rc: bool) -> Self {
        Self::with_workspace(root, data, rc, false)
    }

    pub(super) fn with_workspace(root: PathBuf, data: &Path, rc: bool, isolated: bool) -> Self {
        let mut excluded = Vec::new();
        if data != root && data.starts_with(&root) {
            excluded.push(data.to_owned());
        }
        for dir in [
            std::env::var_os("APPDATA").map(PathBuf::from),
            dirs::config_dir().map(|d| d.join("texterm")),
            dirs::cache_dir().map(|d| d.join("texterm")),
        ]
        .into_iter()
        .flatten()
        {
            if let Ok(path) = paths::canonical_source(&dir, Path::new("."))
                && !(isolated && root.starts_with(&path))
            {
                excluded.push(path);
            }
        }
        Self { root, rc, excluded }
    }

    fn resolve(&self, relative: &Path) -> io::Result<PathBuf> {
        let path = paths::confined_path(&self.root, relative)?;
        // Reject alternate filesystem spellings (including Windows short
        // names) that resolve to a different path than the one checked.
        let expected = self.root.join(relative.components().collect::<PathBuf>());
        if path != expected || self.excluded.iter().any(|dir| path.starts_with(dir)) {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        Ok(path)
    }

    pub fn file(&self, relative: &Path) -> io::Result<PathBuf> {
        if !allowed(&portable(relative)?, self.rc) {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let path = self.resolve(relative)?;
        if path.is_dir() {
            return Err(io::ErrorKind::IsADirectory.into());
        }
        if path
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("pdf"))
        {
            let stem = key(&path.with_extension(""))?;
            for entry in fs::read_dir(path.parent().unwrap())? {
                let sibling = entry?.path();
                if sibling
                    .extension()
                    .is_some_and(|s| s.eq_ignore_ascii_case("tex") || s.eq_ignore_ascii_case("ltx"))
                    && key(&sibling.with_extension(""))? == stem
                {
                    return Err(io::ErrorKind::PermissionDenied.into());
                }
            }
        }
        Ok(path)
    }

    // Check every directory level, including names not currently shared.
    pub fn destination(&self, relative: &Path) -> io::Result<PathBuf> {
        let path = self.file(relative)?;
        let mut parent = self.root.clone();
        for part in relative {
            let wanted = key(Path::new(part))?;
            for entry in fs::read_dir(&parent)? {
                let name = entry?.file_name();
                if name != part && key(Path::new(&name))? == wanted {
                    return Err(io::ErrorKind::AlreadyExists.into());
                }
            }
            parent.push(part);
        }
        Ok(path)
    }

    pub fn scan(&self) -> io::Result<Vec<PathBuf>> {
        self.scan_with_exclusions(|_, _| {})
    }

    /// Report skipped regular files without traversing excluded directories,
    /// links, metadata or app data. The same scan decides what can be shared.
    pub fn scan_with_exclusions(
        &self,
        mut skipped: impl FnMut(&Path, u64),
    ) -> io::Result<Vec<PathBuf>> {
        let mut dirs = vec![PathBuf::new()];
        let mut files = Vec::new();
        let mut names = std::collections::HashSet::new();
        while let Some(dir) = dirs.pop() {
            for entry in fs::read_dir(self.resolve(&dir)?)? {
                let entry = entry?;
                let path = dir.join(entry.file_name());
                let ty = entry.file_type()?;
                let Some(name) = entry.file_name().to_str().map(str::to_lowercase) else {
                    continue;
                };
                if ty.is_dir() && directory(&name) {
                    match self.resolve(&path) {
                        Ok(_) => dirs.push(path.clone()),
                        Err(e) if e.kind() == io::ErrorKind::PermissionDenied => continue,
                        Err(e) => return Err(e),
                    }
                } else if ty.is_file() {
                    match self.file(&path) {
                        Ok(_) => files.push(path.clone()),
                        Err(e) if e.kind() == io::ErrorKind::PermissionDenied => {
                            if let Ok(meta) = entry.metadata()
                                && meta.len() >= 1024 * 1024
                                && self.resolve(&path).is_ok()
                            {
                                skipped(&path, meta.len());
                            }
                            continue;
                        }
                        Err(e) => return Err(e),
                    }
                } else {
                    continue;
                }
                if !names.insert(key(&path)?) {
                    return Err(io::ErrorKind::AlreadyExists.into());
                }
            }
        }
        Ok(files)
    }
}
