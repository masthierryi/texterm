//! Decide se o BibTeX ou o Biber precisa rodar de novo.
//!
//! Ideia central: a bibliografia é uma função das citações, do estilo e dos `.bib`.
//! Guarda-se o resumo disso junto com o `.bbl`; igual, reaproveita-se o que já há e
//! economizam-se duas passadas do TeX. Um `.bbl` de outro programa é tirado antes da
//! primeira passada, porque o LaTeX para nele. Entra: a pasta da compilação. Sai: o
//! programa a rodar, ou nenhum.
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

// O BibTeX também segue os \@input que o \include grava. São resolvidos a partir da
// pasta do trabalho, nunca fora dela nem em círculo.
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

// Um .aux ou .bbl de outro programa pode parar a primeira passada do TeX, antes que o
// novo o troque. Só se mexe neste trabalho do cache.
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
    // Uma passada direta do TeX recria o arquivo de controle. O latexmk cuida das
    // próprias dependências e pode reaproveitá-lo sem rodar o TeX.
    let bcf = output.with_extension("bcf");
    if (changed || direct_tex) && bcf.try_exists()? {
        fs::remove_file(bcf)?;
    }
    Ok(())
}

/// A primeira passada de um cache novo leria um `.bbl` deixado no projeto por outro
/// programa, talvez há anos. Um vazio no cache o esconde até que o passo da
/// bibliografia grave o verdadeiro.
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

/// O programa de que este documento precisa, diga a receita o que disser. `None` quando
/// ele não tem bibliografia.
pub(super) fn backend(output: &Path) -> io::Result<Option<&'static str>> {
    if output.with_extension("bcf").is_file() {
        return Ok(Some("biber"));
    }
    let has_data = has_bibdata(&output.with_extension("aux"))?;
    Ok(has_data.then_some("bibtex"))
}

// O .bcf guarda os nomes dos bancos, não o conteúdo. Só se reaproveita um resultado bom
// do Biber com as entradas locais e a saída sem mudança.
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
