//! Decides whether BibTeX or Biber has to run again.
//!
//! The idea: the bibliography is a function of the citations, the style and the `.bib`
//! files. The digest of these is kept with the `.bbl`; if equal, what exists is reused
//! and two passes of TeX are saved. A `.bbl` of another program is removed before the
//! first pass, because LaTeX stops on it. In: the folder of the compilation. Out: the
//! program to run, or none.
use super::{Cache, file_hash, preamble::Inputs};
use std::{
    collections::HashSet,
    fs, io,
    path::{Component, Path},
    sync::LazyLock,
};

fn read(path: &Path) -> io::Result<String> {
    match fs::read(path) {
        Ok(bytes) => Ok(String::from_utf8_lossy(&bytes).into_owned()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(e),
    }
}

fn bibdata(aux: &str) -> bool {
    aux.lines()
        .any(|line| line.trim_start().starts_with(r"\bibdata{"))
}

// BibTeX also follows the \@input that \include writes. They are resolved from the
// working folder, never outside it nor in a circle.
fn has_bibdata(aux: &Path) -> io::Result<bool> {
    let directory = aux.parent().unwrap_or(Path::new("."));
    let mut pending = vec![aux.to_owned()];
    let mut seen = HashSet::new();
    while let Some(path) = pending.pop() {
        if !seen.insert(path.clone()) {
            continue;
        }
        let text = read(&path)?;
        if bibdata(&text) {
            return Ok(true);
        }
        for line in text.lines() {
            if let Some(file) = line
                .trim()
                .strip_prefix(r"\@input{")
                .and_then(|s| s.strip_suffix('}'))
                && file.ends_with(".aux")
                && Path::new(file)
                    .components()
                    .all(|part| matches!(part, Component::Normal(_) | Component::CurDir))
            {
                pending.push(directory.join(file));
            }
        }
    }
    Ok(false)
}

// A .aux or .bbl of another program may stop the first pass of TeX before the new one
// replaces it. Only this job of the cache is touched.
pub(super) fn prepare(output: &Path, inputs: &Inputs, direct_tex: bool) -> io::Result<()> {
    let aux = read(&output.with_extension("aux"))?;
    let bbl = read(&output.with_extension("bbl"))?;
    let modern = bbl.starts_with("% $ biblatex") || aux.contains(r"\abx@aux@");
    let changed = if inputs.biblatex {
        (!bbl.is_empty() && !bbl.starts_with("% $ biblatex")) || (!modern && bibdata(&aux))
    } else {
        modern || (inputs.bibliography && output.with_extension("bcf").is_file())
    };
    if changed {
        for ext in ["aux", "bbl", "blg", "run.xml", "biber.hash"] {
            let path = output.with_extension(ext);
            if path.try_exists()? {
                fs::remove_file(path)?;
            }
        }
    }
    // A direct pass of TeX creates the control file again. latexmk takes care of its own
    // dependencies and may reuse it without running TeX.
    let bcf = output.with_extension("bcf");
    if (changed || direct_tex) && bcf.try_exists()? {
        fs::remove_file(bcf)?;
    }
    Ok(())
}

/// The first pass of a new cache would read a `.bbl` left in the project by another
/// program, maybe years ago. An empty one in the cache hides it until the step of the
/// bibliography writes the true one.
pub(super) fn hide_project_copy(output: &Path, inputs: &Inputs, source: &Path) -> io::Result<()> {
    let bbl = output.with_extension("bbl");
    if (inputs.biblatex || inputs.bibliography)
        && source.with_extension("bbl").is_file()
        && !bbl.try_exists()?
    {
        fs::write(bbl, "")?;
    }
    Ok(())
}

/// The program this document needs, whatever the recipe says. `None` when it has no
/// bibliography.
pub(super) fn backend(output: &Path) -> io::Result<Option<&'static str>> {
    if output.with_extension("bcf").is_file() {
        return Ok(Some("biber"));
    }
    let has_data = has_bibdata(&output.with_extension("aux"))?;
    Ok(has_data.then_some("bibtex"))
}

// The .bcf keeps the names of the databases, not the content. A good result of Biber is
// only reused with the local inputs and the output unchanged.
pub(super) fn fingerprint(cache: &Cache) -> io::Result<Option<String>> {
    static SOURCE: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r"<bcf:datasource\b[^>]*>([^<]+)</bcf:datasource>").unwrap()
    });
    let output = cache.output();
    let Some(mut key) = file_hash(&output.with_extension("bbl"))? else {
        return Ok(None);
    };
    let control = read(&output.with_extension("bcf"))?;
    key.push_str(&crate::files::sha256_hex(control.as_bytes()));
    let mut count = 0;
    for data in SOURCE.captures_iter(&control) {
        let Some(path) = cache
            .source
            .parent()
            .into_iter()
            .chain(cache.root.as_deref())
            .map(|root| root.join(&data[1]))
            .find(|path| path.is_file())
        else {
            return Ok(None);
        };
        let Some(hash) = file_hash(&path)? else {
            return Ok(None);
        };
        key.push_str(&hash);
        count += 1;
    }
    Ok(
        (count > 0 && count == control.matches("<bcf:datasource ").count())
            .then(|| crate::files::sha256_hex(key.as_bytes())),
    )
}

#[test]
fn the_control_files_name_the_program() {
    let temp = tempfile::tempdir().unwrap();
    let job = temp.path().join("ç ã é 🧪.tex");
    assert_eq!(backend(&job).unwrap(), None);
    fs::write(job.with_extension("aux"), "\\relax\n").unwrap();
    assert_eq!(backend(&job).unwrap(), None);
    fs::write(job.with_extension("aux"), "\\relax\n\\bibdata{refs}\n").unwrap();
    assert_eq!(backend(&job).unwrap(), Some("bibtex"));
    fs::write(job.with_extension("bcf"), "control").unwrap();
    assert_eq!(backend(&job).unwrap(), Some("biber"));
}
