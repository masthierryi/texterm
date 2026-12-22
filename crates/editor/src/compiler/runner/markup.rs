//! Markdown through Pandoc, and Typst.
use super::*;
use crate::project::Markup;

/// Writes the PDF to the cache and publishes it like any other build.
pub(super) fn build(
    kind: Markup,
    cache: &Cache,
    steps: &[CompileStep],
    emit: &(impl Fn(Progress) + Sync),
    control: &Control,
) -> io::Result<bool> {
    if cache.tools.hosted {
        return Err(io::Error::other("Unsafe host build settings"));
    }
    let output = cache.output();
    let pdf = output.with_extension("pdf");
    let name = match kind {
        Markup::Markdown => "pandoc",
        Markup::Typst => "typst",
    };
    let mut cmd = Command::new(name);
    let folder = cache.source.parent().filter(|p| !p.as_os_str().is_empty());
    cmd.current_dir(folder.unwrap_or(Path::new(".")));
    match kind {
        Markup::Markdown => {
            cmd.arg(&cache.source)
                .arg("--standalone")
                .arg("-o")
                .arg(&pdf);
            // Pandoc itself calls TeX: with the engine of the chosen recipe.
            if let Some(step) = steps
                .iter()
                .find(|step| engine(step) || program(step) == "tectonic")
            {
                cmd.arg(format!("--pdf-engine={}", program(step)));
            }
        }
        Markup::Typst => {
            cmd.args(["compile", "--diagnostic-format", "short"]);
            if let Some(root) = &cache.root {
                cmd.arg("--root").arg(root);
            }
            cmd.arg(&cache.source).arg(&pdf);
        }
    }
    emit(Progress::Step(1, 1, name.into()));
    build_state::clear_scratch(&pdf)?;
    let (success, text) = execute(cmd, control, emit).map_err(|error| match error.kind() {
        io::ErrorKind::NotFound => io::Error::other(match kind {
            Markup::Markdown => "Install Pandoc to turn Markdown into PDF: https://pandoc.org",
            Markup::Typst => "Install Typst to compile this file: https://typst.app/open-source",
        }),
        _ => error,
    })?;
    emit(Progress::Diagnostics(problems(&text, &cache.source)));
    if !success || !pdf.is_file() {
        return Ok(false);
    }
    let mut sources = build_state::Sources::default();
    sources.capture(&cache.source, &fs::read_to_string(&cache.source)?);
    publish(cache, control, &sources, emit)?;
    Ok(true)
}

/// Reads `main.typ:3:5: error: unknown variable`.
fn problems(text: &str, source: &Path) -> Vec<crate::editor::linter::Diagnostic> {
    static LINE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"(?m)^(.+?):(\d+):(\d+): (error|warning): (.+)$").unwrap()
    });
    let folder = source.parent().unwrap_or(Path::new("."));
    LINE.captures_iter(text)
        .filter_map(|found| {
            Some(crate::editor::linter::Diagnostic {
                path: Some(folder.join(&found[1])),
                line: found[2].parse().ok()?,
                column: found[3].parse().ok()?,
                warning: &found[4] == "warning",
                message: found[5].to_owned(),
                compiler: true,
                length: 1,
            })
        })
        .collect()
}

#[test]
fn typst_problems_have_a_place() {
    let found = problems(
        "main.typ:3:5: error: unknown variable: ação\nother",
        Path::new("/a/main.typ"),
    );
    assert_eq!((found.len(), found[0].line, found[0].column), (1, 3, 5));
    assert_eq!(found[0].path.as_deref(), Some(Path::new("/a/main.typ")));
}

#[test]
#[ignore = "Requires Pandoc, LuaLaTeX and Typst"]
fn markdown_and_typst_become_pdf() {
    let folder = tempfile::tempdir().unwrap();
    for (name, good, bad) in [
        ("ação.md", "# Título\n\nTexto com *ênfase* e $x^2$.", None),
        (
            "ação.typ",
            "= Título\nTexto com _ênfase_ e $x^2$.",
            Some("= Título\n#nada"),
        ),
    ] {
        let source = folder.path().join(name);
        fs::write(&source, good).unwrap();
        let cache = Cache::new(source.clone(), BuildMode::Full).unwrap();
        let config = Config::default();
        assert!(pipeline(&cache, &config, &|_| {}).unwrap(), "{name}");
        assert!(source.with_extension("pdf").is_file());
        let revision = build_state::Revision::open(&source).unwrap();
        let index = crate::compiler::synctex::Index::load_revision(&revision, None).unwrap();
        assert_eq!(index.documents()[0].snapshot.text, good);
        if let Some(bad) = bad {
            fs::write(&source, bad).unwrap();
            let lines = std::sync::Mutex::new(Vec::new());
            let done = pipeline(&cache, &config, &|event| {
                if let Progress::Diagnostics(found) = event {
                    lines.lock().unwrap().extend(found);
                }
            });
            assert!(!done.unwrap());
            assert_eq!(lines.into_inner().unwrap()[0].line, 2);
        }
    }
}
