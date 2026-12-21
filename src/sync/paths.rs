use crate::project::{standalone, strip_comments, tex};
use regex::Regex;
use std::{
    collections::HashSet,
    fs, io,
    path::{Path, PathBuf},
    sync::LazyLock,
};
use unicode_normalization::UnicodeNormalization;

pub(crate) fn raw_hash(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    format!("{:x}", Sha256::digest(bytes))
}

fn file_hash(path: &Path) -> io::Result<String> {
    use sha2::{Digest, Sha256};
    if !fs::symlink_metadata(path)?.is_file() {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut digest = Sha256::new();
    io::copy(&mut fs::File::open(path)?, &mut digest)?;
    Ok(format!("{:x}", digest.finalize()))
}

/// Digest the exact bytes used to build a comparison. Absence is distinct from an empty file.
#[derive(Clone, PartialEq)]
pub(crate) struct DiskRevision {
    root: PathBuf,
    hash: Option<String>,
}

impl DiskRevision {
    pub fn new(root: &Path, bytes: Option<&[u8]>) -> Self {
        Self {
            root: root.into(),
            hash: bytes.map(raw_hash),
        }
    }

    pub fn matches(&self, name: &str) -> bool {
        match confined_path(&self.root, Path::new(name)).and_then(|path| file_hash(&path)) {
            Ok(hash) => self.hash.as_ref() == Some(&hash),
            Err(e) => e.kind() == io::ErrorKind::NotFound && self.hash.is_none(),
        }
    }
}

/// Verify the actual displaced file, including changes racing the last read.
/// Never replace a second writer's new file, even during rollback.
pub(crate) fn publish_checked(
    path: &Path,
    temp: Option<tempfile::NamedTempFile>,
    expected: Option<&str>,
) -> io::Result<()> {
    publish_checked_by(path, temp, expected, file_hash)
}

pub(crate) fn publish_checked_by(
    path: &Path,
    temp: Option<tempfile::NamedTempFile>,
    expected: Option<&str>,
    hash: impl FnOnce(&Path) -> io::Result<String>,
) -> io::Result<()> {
    let previous = if expected.is_some() {
        let parent = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
        let parked = tempfile::NamedTempFile::new_in(parent)?.into_temp_path();
        fs::rename(path, &parked)?;
        Some(parked)
    } else {
        None
    };
    let publish = || -> io::Result<()> {
        if let Some(parked) = &previous
            && Some(hash(parked)?.as_str()) != expected
        {
            return Err(io::Error::other("File changed on disk. Review again."));
        }
        if let Some(tmp) = temp {
            tmp.persist_noclobber(path)?;
        } else if path.try_exists()? {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        Ok(())
    };
    if let Err(e) = publish() {
        if let Some(previous) = previous
            && let Err(err) = previous.persist_noclobber(path)
        {
            let mut parked = err.path;
            parked.disable_cleanup(true);
            return Err(io::Error::other(format!(
                "Another file arrived during write-back. Previous version retained at {}",
                parked.display()
            )));
        }
        return Err(e);
    }
    Ok(())
}

#[test]
fn checked_publication_restores_racing_edit_and_refuses_new_file() -> io::Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("ç ã é 🦀.tex");
    fs::write(&path, "external")?;
    for expected in [None, Some(raw_hash(b"old"))] {
        let tmp = tempfile::NamedTempFile::new_in(dir.path())?;
        assert!(publish_checked(&path, Some(tmp), expected.as_deref()).is_err());
        assert_eq!(fs::read_to_string(&path)?, "external");
    }
    Ok(())
}

/// For comparisons only. Never reconstruct an OS filename from a lookup key.
pub fn lookup_key(path: &Path) -> io::Result<String> {
    let name = path.to_str().ok_or(io::ErrorKind::InvalidData)?;
    let drive = name.as_bytes().get(1) == Some(&b':')
        && name.starts_with(|c: char| c.is_ascii_alphabetic());
    let mut key = if cfg!(windows) || drive {
        name.replace('\\', "/")
    } else {
        name.to_owned()
    };
    if cfg!(windows) {
        key = key.strip_prefix("//?/").unwrap_or(&key).to_lowercase();
    } else if drive {
        key.get_mut(..1).unwrap().make_ascii_lowercase();
    }
    Ok(key.nfc().collect())
}

/// Resolve existing sources physically, including links. Containment uses real
/// path components, never a case-folded or Unicode-normalized string prefix.
pub fn canonical_source(root: &Path, path: &Path) -> io::Result<PathBuf> {
    let root = root.canonicalize()?;
    let resolved = root.join(path).canonicalize()?;
    if !resolved.starts_with(&root) {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    Ok(resolved)
}

/// Collaboration never follows links, including Windows junctions. The
/// final component may be absent, but its physical parent must exist.
pub(crate) fn confined_path(root: &Path, relative: &Path) -> io::Result<PathBuf> {
    let mut path = root.to_owned();
    let mut parts = relative.components().peekable();
    while let Some(component) = parts.next() {
        let std::path::Component::Normal(name) = component else {
            return Err(io::ErrorKind::PermissionDenied.into());
        };
        path.push(name);
        match fs::symlink_metadata(&path) {
            Ok(meta) => {
                #[cfg(windows)]
                {
                    use std::os::windows::fs::MetadataExt;
                    if meta.file_attributes() & 0x400 != 0 {
                        return Err(io::ErrorKind::PermissionDenied.into());
                    }
                }
                if meta.is_symlink() || !(meta.is_dir() || meta.is_file()) {
                    return Err(io::ErrorKind::PermissionDenied.into());
                }
            }
            Err(e) if parts.peek().is_none() && e.kind() == io::ErrorKind::NotFound => {
                return Ok(canonical_source(root, path.parent().unwrap())?.join(name));
            }
            Err(e) => return Err(e),
        }
    }
    canonical_source(root, &path)
}

/// SyncTeX paths are relative to TeX's working directory, which may be
/// below the project root. Normalize separators before joining a verbatim
/// Windows path (where '/' would otherwise be a literal character).
pub(crate) fn input_path(dir: &Path, name: &Path) -> io::Result<PathBuf> {
    let dir = std::path::absolute(if dir.as_os_str().is_empty() {
        Path::new(".")
    } else {
        dir
    })?;
    #[cfg(windows)]
    if let Some(name) = name.to_str() {
        let name = name.replace('/', "\\");
        let name = name
            .strip_prefix(r"\\?\")
            .filter(|p| p.as_bytes().get(1) == Some(&b':'))
            .unwrap_or(&name);
        return Ok(dir.join(name));
    }
    Ok(dir.join(name))
}

/// Interpret foreign paths lexically before using any native path APIs.
/// Exclude host system packages and never follow a guest symlink.
pub(crate) fn guest_input(
    root: &Path,
    main: &Path,
    prefix: &str,
    input: &str,
) -> io::Result<PathBuf> {
    let relative = guest_relative(root, main, prefix, input)?;
    let path = confined_path(root, &relative)?;
    if !path.is_file() {
        return Err(io::ErrorKind::NotFound.into());
    }
    Ok(path)
}

pub(crate) fn guest_relative(
    root: &Path,
    main: &Path,
    prefix: &str,
    input: &str,
) -> io::Result<PathBuf> {
    let clean = |s: &str| s.replace('\\', "/").trim_start_matches("//?/").to_owned();
    let clean = |s: &str| {
        let mut path = clean(s);
        if path.as_bytes().get(1) == Some(&b':')
            && path.starts_with(|c: char| c.is_ascii_alphabetic())
        {
            path.get_mut(..1).unwrap().make_ascii_lowercase();
        }
        path
    };
    let prefix = clean(prefix);
    let prefix = prefix.trim_end_matches('/');
    let input = clean(input);
    let absolute = input.starts_with('/') || input.as_bytes().get(1) == Some(&b':');
    let mut relative = PathBuf::new();
    let name = if absolute {
        input
            .strip_prefix(prefix)
            .and_then(|s| s.strip_prefix('/'))
            .ok_or(io::ErrorKind::PermissionDenied)?
    } else {
        relative = main
            .parent()
            .and_then(|dir| dir.strip_prefix(root).ok())
            .ok_or(io::ErrorKind::PermissionDenied)?
            .to_owned();
        &input
    };
    for part in name.split('/') {
        match part {
            "" | "." => {}
            ".." if relative.pop() => {}
            ".." => return Err(io::ErrorKind::PermissionDenied.into()),
            component if component.contains(':') => {
                return Err(io::ErrorKind::PermissionDenied.into());
            }
            component => relative.push(component),
        }
    }
    Ok(relative)
}

#[test]
fn foreign_inputs_match_only_project_components() -> io::Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path().canonicalize()?;
    let main = root.join("main.tex");
    let sub = root.join("ç ã é 🙂.tex");
    fs::write(&sub, "")?;
    for input in [r"c:\Host\paper\ç ã é 🙂.tex", "./ç ã é 🙂.tex"] {
        assert_eq!(guest_input(&root, &main, "C:/Host/paper", input)?, sub);
    }
    for input in ["C:/Host/paper2/main.tex", "../escape.tex", "missing.tex"] {
        assert!(guest_input(&root, &main, "C:/Host/paper", input).is_err());
    }
    Ok(())
}

pub(crate) fn same_source(a: &Path, b: &Path) -> bool {
    a == b || matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
}

fn source_path(root: &Path, dir: &Path, name: &str) -> io::Result<PathBuf> {
    let mut path = dir.join(name.trim().trim_matches(['"', '\'']));
    if path.extension().is_none() {
        path.set_extension("tex");
    }
    canonical_source(root, &path)
}

/// Only a standalone include followed by a shipout can transfer attribution.
/// Blank lines and comments are common between the two commands.
pub(super) fn break_inputs(root: &Path, dir: &Path, text: &str) -> Vec<(usize, PathBuf)> {
    static INCLUDE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^\\(?:input|include)\s*\{([^{}\\%]+)\}$").unwrap());
    let mut inputs = Vec::new();
    let mut previous = "";
    for (line, raw) in text.lines().enumerate() {
        let code = raw.split('%').next().unwrap().trim();
        if code.is_empty() {
            continue;
        }
        if matches!(
            code,
            r"\clearpage" | r"\cleardoublepage" | r"\newpage" | r"\pagebreak" | r"\end{document}"
        ) && let Some(cap) = INCLUDE.captures(previous)
            && let Ok(child) = source_path(root, dir, &cap[1])
        {
            inputs.push((line, child));
        }
        previous = code;
    }
    inputs
}

fn directive(text: &str) -> Option<&str> {
    static ROOT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?im)^[ \t]*%+[ \t]*![ \t]*tex[ \t]+root[ \t]*=[ \t]*(.+?)[ \t]*\r?$").unwrap()
    });
    static MASTER: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?im)^[ \t]*%+[ \t]*TeX-master:[ \t]*("[^"\r\n]+"|[^\s]+)"#).unwrap()
    });
    let text = text.trim_start_matches('\u{feff}');
    ROOT.captures(text)
        .or_else(|| MASTER.captures(text))?
        .get(1)
        .map(|m| m.as_str().trim())
        .filter(|s| !matches!(*s, "t" | "nil"))
}

fn reaches(root: &Path, main: &Path, active: &Path) -> bool {
    static INCLUDE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"\\(?:input|include)\b\s*(?:\{([^}]+)\}|([^\s{}]+))").unwrap()
    });
    let mut pending = vec![main.to_owned()];
    let mut seen = HashSet::new();
    while let Some(path) = pending.pop() {
        if path == active {
            return true;
        }
        if !seen.insert(path.clone()) {
            continue;
        }
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        let code = strip_comments(&text);
        if path == main && !standalone(&code) {
            return false;
        }
        for cap in INCLUDE.captures_iter(&code) {
            let name = cap.get(1).or_else(|| cap.get(2)).unwrap().as_str();
            // TeX normally resolves from the main document's directory.
            let child = source_path(root, main.parent().unwrap(), name).or_else(|e| {
                if e.kind() == io::ErrorKind::NotFound {
                    source_path(root, path.parent().unwrap(), name)
                } else {
                    Err(e)
                }
            });
            if let Ok(child) = child {
                pending.push(child);
            }
        }
    }
    false
}

/// Explicit root chains take priority. Otherwise search for a standalone
/// document reaching the active file, preferring nearby directories.
pub fn resolve_root(root: &Path, active: &Path) -> io::Result<PathBuf> {
    let root = root.canonicalize()?;
    let mut active = canonical_source(&root, active)?;
    let mut seen = HashSet::new();
    loop {
        if !seen.insert(active.clone()) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "cyclic TeX root directive",
            ));
        }
        let text = fs::read_to_string(&active)?;
        if let Some(name) = directive(&text) {
            let next = source_path(&root, active.parent().unwrap(), name)?;
            if next == active {
                return Ok(active);
            }
            active = next;
        } else if seen.len() > 1 || standalone(&strip_comments(&text)) {
            return Ok(active);
        } else {
            break;
        }
    }
    let mut dirs = vec![root.clone()];
    let mut files = Vec::new();
    while let Some(dir) = dirs.pop() {
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let kind = entry.file_type()?;
            let path = entry.path();
            if kind.is_dir() {
                dirs.push(path);
            } else if kind.is_file() && tex(&path) && path != active {
                files.push(path);
            }
        }
    }
    files.sort_by_key(|p| {
        (
            active
                .ancestors()
                .position(|a| Some(a) == p.parent())
                .unwrap_or(usize::MAX),
            p.clone(),
        )
    });
    Ok(files
        .into_iter()
        .find(|p| reaches(&root, p, &active))
        .unwrap_or(active))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_and_physical_paths() -> io::Result<()> {
        assert_eq!(
            lookup_key(Path::new(r"D:\a\é"))?,
            lookup_key(Path::new("d:/a/e\u{301}"))?
        );
        let dir = tempfile::tempdir()?;
        let root = dir.path().join("projeto (ã)");
        fs::create_dir_all(root.join("sub"))?;
        let file = root.join("ç e\u{301} (😀).tex");
        fs::write(&file, "test")?;
        let resolved = canonical_source(&root, Path::new("./sub/./../ç e\u{301} (😀).tex"))?;
        assert_eq!(resolved, file.canonicalize()?);
        fs::File::open(&resolved)?;
        assert!(lookup_key(&resolved)?.contains("ç é"));
        fs::write(dir.path().join("outside.tex"), "")?;
        assert_eq!(
            canonical_source(&root, Path::new("../outside.tex"))
                .unwrap_err()
                .kind(),
            io::ErrorKind::PermissionDenied
        );
        Ok(())
    }

    #[test]
    fn links_preserve_containment() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path().join("project");
        fs::create_dir(&root)?;
        let inside = root.join("inside");
        let outside = dir.path().join("outside");
        #[cfg(unix)]
        use std::os::unix::fs::symlink;
        #[cfg(windows)]
        fn symlink(target: &Path, link: &Path) -> io::Result<()> {
            match std::os::windows::fs::symlink_dir(target, link) {
                // Standard Windows accounts may only create junctions.
                Err(e) if e.raw_os_error() == Some(1314) => {
                    let output = std::process::Command::new("powershell.exe")
                        .args(["-NoProfile", "-NonInteractive", "-Command",
                            "New-Item -ItemType Junction -Path $env:LINK_PATH -Target $env:LINK_TARGET -ErrorAction Stop"])
                        .env("LINK_PATH", link)
                        .env("LINK_TARGET", target)
                        .output()?;
                    if !output.status.success() {
                        return Err(io::Error::other(
                            String::from_utf8_lossy(&output.stderr).into_owned(),
                        ));
                    }
                    Ok(())
                }
                result => result,
            }
        }
        for (target, name) in [(&inside, "ok"), (&outside, "escape")] {
            fs::create_dir(target)?;
            fs::write(target.join("file.tex"), "")?;
            symlink(target, &root.join(name))?;
        }
        assert_eq!(
            canonical_source(&root, Path::new("ok/file.tex"))?,
            inside.join("file.tex").canonicalize()?
        );
        assert_eq!(
            canonical_source(&root, Path::new("escape/file.tex"))
                .unwrap_err()
                .kind(),
            io::ErrorKind::PermissionDenied
        );
        Ok(())
    }

    #[test]
    fn root_directives_and_cycles() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        fs::create_dir(root.join("sub"))?;
        let active = root.join("sub/ch.tex");
        let main = root.join("main (é).tex");
        fs::write(&main, "\\documentclass{book}\n\\include{sub/part}")?;
        fs::write(root.join("sub/part.tex"), "\\input{ch}\\input{part}")?;
        fs::write(
            root.join("a.tex"),
            "\\documentclass{book}\n% \\input{sub/ch}\n\\input{a}",
        )?;
        fs::write(&active, "")?;
        assert_eq!(resolve_root(root, &active)?, main.canonicalize()?);
        fs::write(&main, "")?;
        for text in [
            "\u{feff}%!TEX root = ../main (é).tex\r\n",
            "text\n%%% TeX-master: \"../main (é)\"",
        ] {
            fs::write(&active, text)?;
            assert_eq!(resolve_root(root, &active)?, main.canonicalize()?);
        }
        fs::write(&main, "% !TEX root = sub/ch")?;
        assert_eq!(
            resolve_root(root, &active).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
        Ok(())
    }
}
