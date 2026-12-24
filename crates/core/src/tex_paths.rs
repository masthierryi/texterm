//! Qual arquivo é o documento principal, e a que arquivo um caminho do TeX se refere.
//!
//! Ideia central: o TeX procura a partir da pasta do documento principal, não da do
//! arquivo que inclui; e o principal é dito por `% !TeX root`, pelo `\documentclass`
//! ou por quem o inclui. Entra: um caminho como está no texto. Sai: um arquivo do
//! projeto, ou nada se ele sair da pasta.
use crate::{
    files::paths::{canonical_source, confined_path},
    latex::{included_files, root_directive, standalone, strip_comments},
    project::tex,
};
use std::{
    collections::HashSet,
    fs, io,
    path::{Path, PathBuf},
};

/// Os caminhos do SyncTeX partem da pasta de trabalho do TeX, que pode estar abaixo da
/// raiz. Os separadores são normalizados antes de juntar a um caminho literal do
/// Windows, em que `/` seria uma letra.
pub fn input_path(dir: &Path, name: &Path) -> io::Result<PathBuf> {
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

/// Um caminho de fora é lido como texto antes de qualquer função do sistema. Os pacotes
/// da distribuição ficam de fora, e um link de um convidado nunca é seguido.
pub fn guest_input(root: &Path, main: &Path, prefix: &str, input: &str) -> io::Result<PathBuf> {
    let relative = guest_relative(root, main, prefix, input)?;
    let path = confined_path(root, &relative)?;
    if !path.is_file() {
        return Err(io::ErrorKind::NotFound.into());
    }
    Ok(path)
}

pub fn guest_relative(root: &Path, main: &Path, prefix: &str, input: &str) -> io::Result<PathBuf> {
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

fn source_path(root: &Path, dir: &Path, name: &str) -> io::Result<PathBuf> {
    let mut path = dir.join(name.trim().trim_matches(['"', '\'']));
    if path.extension().is_none() {
        path.set_extension("tex");
    }
    canonical_source(root, &path)
}

fn reaches(root: &Path, main: &Path, active: &Path) -> bool {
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
        for name in included_files(&code) {
            // O TeX procura a partir da pasta do documento principal.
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

/// Uma cadeia de raízes escrita tem prioridade. Sem ela, procura-se um documento
/// completo que chegue ao arquivo ativo, primeiro nas pastas próximas.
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
        if let Some(name) = root_directive(&text) {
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
