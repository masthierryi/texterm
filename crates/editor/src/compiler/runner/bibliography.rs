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

// BibTeX also follows \@input entries written by \include. Resolve them
// relative to the job directory, never outside it or in a cycle.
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

// An incompatible .aux or .bbl can abort the very first TeX pass, before
// the new backend gets a chance to replace it. Only touch this cached job.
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
    // A direct TeX pass recreates the control file. latexmk tracks its own
    // dependencies and may legitimately reuse it without running TeX.
    let bcf = output.with_extension("bcf");
    if (changed || direct_tex) && bcf.try_exists()? {
        fs::remove_file(bcf)?;
    }
    Ok(())
}

/// The first pass of a new cache would read a `.bbl` left in the project by
/// another program, maybe years ago. An empty one in the cache hides it until
/// the bibliography step writes the real one.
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

pub(super) fn preflight(output: &Path, tool: &str, optional: bool) -> io::Result<bool> {
    let bcf = output.with_extension("bcf");
    let aux = output.with_extension("aux");
    let has_control = bcf.is_file();
    if tool == "biber" && has_control {
        return Ok(true);
    }
    let has_data = has_bibdata(&aux)?;
    let reason = match tool {
        "biber" if has_data => {
            format!(
                "Missing {}. Found \\bibdata in {} or an included auxiliary file. Use a BibTeX recipe instead of Biber.",
                bcf.display(),
                aux.display()
            )
        }
        "biber" if optional => return Ok(false),
        "biber" => {
            format!(
                "Missing {}. Run LaTeX with biblatex (backend=biber) before Biber.",
                bcf.display()
            )
        }
        "bibtex" if !has_data && has_control => {
            format!(
                "Found {} but no \\bibdata in {}. Use a Biber recipe instead of BibTeX.",
                bcf.display(),
                aux.display()
            )
        }
        "bibtex" if !has_data => {
            format!(
                "Missing \\bibdata in {}. Run LaTeX with \\bibliography and \\bibliographystyle before BibTeX.",
                aux.display()
            )
        }
        _ => return Ok(true),
    };
    Err(io::Error::new(io::ErrorKind::InvalidData, reason))
}

// A .bcf records the names of databases, not their contents. Reuse only a
// successful Biber result with unchanged local inputs and unchanged output.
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
fn check_control_files_before_skipping_or_launching_a_backend() {
    let temp = tempfile::tempdir().unwrap();
    let job = temp.path().join("ç ã é 🧪.tex");
    assert!(!preflight(&job, "biber", true).unwrap());
    assert!(
        preflight(&job, "biber", false)
            .unwrap_err()
            .to_string()
            .contains("backend=biber")
    );
    assert!(
        preflight(&job, "bibtex", false)
            .unwrap_err()
            .to_string()
            .contains(r"\bibliography")
    );
    fs::write(job.with_extension("aux"), "\\relax\n\\bibdata{refs}\n").unwrap();
    assert!(preflight(&job, "bibtex", false).unwrap());
    assert!(
        preflight(&job, "biber", true)
            .unwrap_err()
            .to_string()
            .contains("BibTeX recipe")
    );
    fs::write(job.with_extension("aux"), "\\relax\n").unwrap();
    fs::write(job.with_extension("bcf"), "control").unwrap();
    assert!(
        preflight(&job, "bibtex", false)
            .unwrap_err()
            .to_string()
            .contains("Biber recipe")
    );
    assert!(preflight(&job, "biber", true).unwrap());
}
