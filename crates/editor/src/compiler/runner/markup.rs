//! Compiles Markdown, through Pandoc, and Typst.
//!
//! The idea: both are programs the person installs; here only the arguments are built and
//! the answer read. Markdown goes through a filter of ours that draws the HTML of a
//! README in any engine and refuses a file from outside the project. The style (GitHub,
//! academic or custom) is a header for the chosen engine.
//!
//! In: the document and the engine. Out: the PDF in the folder of the compilation.
use super::*;
use crate::{format::Format, programs};

/// What can write the PDF for Pandoc, the best first.
pub const ENGINES: [&str; 6] = [
    "lualatex",
    "xelatex",
    "typst",
    "pdflatex",
    "weasyprint",
    "wkhtmltopdf",
];

/// The language an engine reads, which is the one of its styles.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Backend {
    Tex,
    Typst,
    Html,
}
pub fn backend(engine: &str) -> Backend {
    match engine {
        "typst" => Backend::Typst,
        "weasyprint" | "wkhtmltopdf" => Backend::Html,
        _ => Backend::Tex,
    }
}

fn find_engine(name: &str, config: &Config) -> Option<PathBuf> {
    let chosen = match name {
        "typst" => config.typst_program.as_str(),
        _ if backend(name) == Backend::Tex && config.tex_distribution == "Custom" => {
            &config.tex_custom_bin_dir
        }
        _ => "",
    };
    programs::find(name, chosen)
}
/// The engine of the settings, or the first this computer has.
pub fn pdf_engine(config: &Config) -> Option<(&'static str, PathBuf)> {
    ENGINES
        .into_iter()
        .filter(|name| ["auto", name].contains(&&*config.markdown_engine))
        .find_map(|name| Some((name, find_engine(name, config)?)))
}

/// Writes the PDF in the cache and publishes it as any other compilation.
pub(super) fn build(
    format: Format,
    cache: &Cache,
    config: &Config,
    emit: &(impl Fn(Progress) + Sync),
    control: &Control,
) -> io::Result<bool> {
    let pdf = cache.output().with_extension("pdf");
    let text = fs::read_to_string(&cache.source)?;
    let (name, mut cmd) = match format {
        Format::Typst => ("typst", typst("compile", cache, config, &pdf)?),
        _ => ("pandoc", pandoc(cache, config, &pdf, &text, emit)?),
    };
    let folder = cache.source.parent().filter(|p| !p.as_os_str().is_empty());
    let folder = folder.unwrap_or(Path::new("."));
    cmd.current_dir(folder);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd.stdin(Stdio::null());
    // A program opened from the desktop may have no language at all, and then Pandoc
    // cannot name a file with an accent.
    let is_utf8 = |name| {
        std::env::var(name).is_ok_and(|v| v.to_ascii_lowercase().replace('-', "").contains("utf8"))
    };
    if cfg!(unix) && !["LC_ALL", "LC_CTYPE", "LANG"].into_iter().any(is_utf8) {
        let locale = if cfg!(target_os = "macos") {
            "en_US.UTF-8"
        } else {
            "C.UTF-8"
        };
        cmd.env("LC_ALL", locale);
    }
    emit(Progress::Step(1, 1, name.into()));
    let mut done = None;
    if let (Format::Typst, Some((live, since)), false) = (format, &cache.live, cache.tools.hosted) {
        // A file only for it: the one of `typst compile` may be written at the same time.
        let own = cache.output().with_extension("live.pdf");
        let mut cmd = typst("watch", cache, config, &own)?;
        cmd.current_dir(folder);
        done = live.compile(cmd, *since, control)?;
        if done.as_ref().is_some_and(|(is_good, _)| *is_good) {
            fs::rename(own, &pdf)?;
        }
    }
    let (success, output) = match done {
        Some(done) => {
            done.1
                .lines()
                .for_each(|line| emit(Progress::Line(line.to_owned())));
            done
        }
        None => {
            build_state::clear_scratch(&pdf)?;
            execute(cmd, control, emit)?
        }
    };
    emit(Progress::Diagnostics(problems(
        &output,
        &cache.source,
        &text,
    )));
    if !success || !pdf.is_file() {
        return Ok(false);
    }
    let mut sources = build_state::Sources::default();
    sources.capture(&cache.source, &text);
    publish(cache, control, &sources, emit)?;
    Ok(true)
}

fn missing(program: &str, site: &str, setting: &str, config: &Config) -> io::Error {
    let text = if setting.is_empty() {
        crate::i18n::tr(
            "{program} was not found on PATH nor in its usual folders. Install it from {site}, or choose the program in Settings > {tab}.",
        )
    } else {
        crate::i18n::tr("{program} is not in {setting}. Fix the program in Settings > {tab}.")
    };
    io::Error::other(
        text.replace("{program}", program)
            .replace("{site}", site)
            .replace("{setting}", setting)
            .replace("{tab}", tr(config.modules.markup_tab())),
    )
}

fn typst(verb: &str, cache: &Cache, config: &Config, pdf: &Path) -> io::Result<Command> {
    let program = programs::find("typst", &config.typst_program).ok_or_else(|| {
        missing(
            "Typst",
            "https://typst.app/open-source",
            &config.typst_program,
            config,
        )
    })?;
    let mut cmd = Command::new(program);
    cmd.args([verb, "--diagnostic-format", "short"]);
    let root = config.typst_root.trim();
    // Who writes these files is a guest of the session: nothing from outside the project.
    if !root.is_empty() && !cache.tools.hosted {
        cmd.arg("--root").arg(root);
    } else if let Some(root) = &cache.root {
        cmd.arg("--root").arg(root);
    }
    for folder in std::env::split_paths(config.typst_font_path.trim()) {
        if !folder.as_os_str().is_empty() {
            cmd.arg("--font-path").arg(folder);
        }
    }
    for (flag, value) in [
        ("--pdf-standard", &config.typst_pdf_standard),
        ("--features", &config.typst_features),
    ] {
        if !value.trim().is_empty() {
            cmd.arg(flag).arg(value.trim());
        }
    }
    cmd.arg(&cache.source).arg(pdf);
    Ok(cmd)
}

fn pandoc(
    cache: &Cache,
    config: &Config,
    pdf: &Path,
    text: &str,
    emit: &(impl Fn(Progress) + Sync),
) -> io::Result<Command> {
    if cache.tools.hosted {
        return Err(io::Error::other(crate::i18n::tr(
            "Markdown is not compiled for guests: Pandoc can read files outside the project.",
        )));
    }
    let program = programs::find("pandoc", &config.pandoc_program).ok_or_else(|| {
        missing(
            "Pandoc",
            "https://pandoc.org",
            &config.pandoc_program,
            config,
        )
    })?;
    let (engine, path) = pdf_engine(config).ok_or_else(|| {
        let text = if config.markdown_engine == "auto" {
            crate::i18n::tr(
                "Pandoc is installed, but it needs another program to write the PDF, and none was found: LuaLaTeX, XeLaTeX, pdfLaTeX, Typst, WeasyPrint or wkhtmltopdf. Typst is the smallest one.",
            )
        } else {
            crate::i18n::tr(
                "Pandoc is installed, but its PDF engine {engine} was not found. Choose another one in Settings > {tab}.",
            )
        };
        io::Error::other(
            text.replace("{engine}", &config.markdown_engine)
                .replace("{tab}", tr(config.modules.markup_tab())),
        )
    })?;
    emit(Progress::Line(format!(
        "pandoc: {}  ·  {}: {engine} ({})  ·  {}: {}",
        program.display(),
        tr("PDF engine"),
        path.display(),
        tr("Style of the document"),
        config.markdown_style
    )));
    let mut cmd = Command::new(program);
    cmd.arg(&cache.source).args(["--standalone", "-o"]).arg(pdf);
    // Engines such as LuaLaTeX call others of the same folder.
    if let Some(folder) = path.parent() {
        let old = std::env::var_os("PATH").unwrap_or_default();
        let folders = std::iter::once(folder.to_owned()).chain(std::env::split_paths(&old));
        if let Ok(folders) = std::env::join_paths(folders) {
            cmd.env("PATH", folders);
        }
    }
    cmd.arg(format!("--pdf-engine={}", path.display()));
    add_style(&mut cmd, cache, config, backend(engine), emit)?;
    add_html(&mut cmd, cache)?;
    if text.contains("<style") && backend(engine) != Backend::Html {
        emit(Progress::Line(
            crate::i18n::tr(
                "[texterm] A <style> sheet only works when the PDF is made from HTML: choose WeasyPrint or wkhtmltopdf in Settings > {tab}.",
            )
            .replace("{tab}", tr(config.modules.markup_tab())),
        ));
    }
    // `[@key]` needs a bibliography: the one the header cites, or `references.bib`, where
    // the references window writes.
    let beside = cache.source.with_file_name("references.bib");
    if text.contains("\nbibliography:") {
        cmd.arg("--citeproc");
    } else if text.contains("@") && beside.is_file() {
        cmd.arg("--citeproc").arg("--bibliography").arg(beside);
    }
    Ok(cmd)
}

/// The filter that understands the HTML inside the text and does not let a file from
/// outside the project through. It comes before the citations, which it keeps as they
/// are.
fn add_html(cmd: &mut Command, cache: &Cache) -> io::Result<()> {
    let filter = cache.output().with_file_name("html.lua");
    fs::write(&filter, include_str!("../../../data/markdown/html.lua"))?;
    cmd.arg("--lua-filter").arg(filter);
    let folder = cache.source.parent().unwrap_or(Path::new(""));
    let folder = std::path::absolute(folder)?;
    let root = cache.root.clone().unwrap_or_else(|| folder.clone());
    let depth = folder
        .strip_prefix(&root)
        .map_or(0, |inside| inside.components().count());
    let root = root.to_string_lossy().replace('\\', "/");
    cmd.env("TEXTERM_ROOT", format!("{}/", root.trim_end_matches('/')));
    // A figure may be in another folder of the project.
    cmd.env("TYPST_ROOT", root.trim_end_matches('/'));
    cmd.env("TEXTERM_DEPTH", depth.to_string());
    cmd.env(
        "TEXTERM_OFFLINE",
        if crate::network::is_offline() {
            "1"
        } else {
            "0"
        },
    );
    cmd.env("TEXTERM_BLOCKED", tr("Image blocked"));
    cmd.env("TEXTERM_WARNING", tr("Warning"));
    cmd.env(
        "TEXTERM_SVG",
        tr("SVG omitted to avoid shell escape in TeX. Use PNG or PDF."),
    );
    cmd.env("TEXTERM_DOWNLOAD", tr("Image download failed"));
    Ok(())
}

/// The options of a style, the lines for the header of the document and the colors of the
/// code. What the document says in its own header counts more.
fn style(name: &str, backend: Backend) -> (String, &'static str) {
    macro_rules! data {
        ($file:literal) => {
            include_str!(concat!("../../../data/markdown/", $file))
        };
    }
    let (settings, header, margin) = match (name, backend) {
        ("github", Backend::Tex) => (data!("github.yaml"), data!("github.tex"), "2.2cm"),
        ("github", Backend::Typst) => (data!("github.yaml"), data!("github.typ"), "2.2cm"),
        ("github", Backend::Html) => (data!("github.yaml"), data!("github.css"), ""),
        ("academic", Backend::Tex) => (data!("academic.yaml"), data!("academic.tex"), "2.5cm"),
        ("academic", Backend::Typst) => (data!("academic.yaml"), data!("academic.typ"), "2.5cm"),
        ("academic", Backend::Html) => (data!("academic.yaml"), data!("academic.css"), ""),
        _ => ("", "", ""),
    };
    let mut settings = settings.to_owned();
    if !margin.is_empty() {
        settings.push_str(&match backend {
            Backend::Tex => format!("geometry: margin={margin}\n"),
            _ => format!("margin:\n  x: {margin}\n  y: {margin}\n"),
        });
    }
    if backend == Backend::Typst {
        // Pandoc's Typst template calls rgb() on the color values and
        // interpolates mainfont as a single string. Only adapt our defaults.
        settings = settings
            .replace("RoyalBlue", "'0969da'")
            .replace("MidnightBlue", "'191970'")
            .replace(": black", ": '000000'");
        let font = if name == "github" && cfg!(windows) {
            "Segoe UI"
        } else {
            "New Computer Modern"
        };
        settings.push_str(&format!("mainfont: {font}\n"));
    }
    (settings, header)
}

fn highlighting(help: &str) -> &'static str {
    if help.contains("--syntax-highlighting") {
        "--syntax-highlighting=tango"
    } else {
        "--highlight-style=tango"
    }
}

#[test]
fn highlighting_matches_pandoc_capabilities() {
    assert_eq!(
        highlighting("--highlight-style=STYLE"),
        "--highlight-style=tango"
    );
    assert_eq!(
        highlighting("--highlight-style=STYLE --syntax-highlighting=STYLE"),
        "--syntax-highlighting=tango"
    );
}

fn add_style(
    cmd: &mut Command,
    cache: &Cache,
    config: &Config,
    backend: Backend,
    emit: &(impl Fn(Progress) + Sync),
) -> io::Result<()> {
    let folder = cache.output().with_file_name("style");
    fs::create_dir_all(&folder)?;
    let (settings, header) = style(&config.markdown_style, backend);
    if config.markdown_style == "github" {
        cmd.arg("--from=markdown+autolink_bare_uris+emoji+lists_without_preceding_blankline");
        let mut help = Command::new(cmd.get_program());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            help.creation_flags(0x0800_0000);
        }
        crate::network::confine(&mut help);
        let help = help.arg("--help").output()?;
        cmd.arg(highlighting(&String::from_utf8_lossy(&help.stdout)));
    }
    let mut own = Path::new(config.markdown_style_file.trim()).to_owned();
    if !own.as_os_str().is_empty() && !own.is_absolute() {
        own = cache.source.with_file_name(&own);
    }
    let extension = own.extension().and_then(|e| e.to_str()).unwrap_or_default();
    let (reads, flag) = match backend {
        Backend::Tex => ("tex", "--include-in-header"),
        Backend::Typst => ("typ", "--include-in-header"),
        Backend::Html => ("css", "--css"),
    };
    if !settings.is_empty() {
        let file = folder.join("settings.yaml");
        fs::write(&file, settings)?;
        cmd.arg("--metadata-file").arg(file);
    }
    if !header.is_empty() {
        let file = folder.join(format!("style.{reads}"));
        fs::write(&file, header)?;
        cmd.arg(flag).arg(file);
    }
    if backend == Backend::Html {
        cmd.arg("--embed-resources");
    }
    match extension {
        "" => {}
        "yaml" | "yml" => {
            cmd.arg("--metadata-file").arg(own);
        }
        _ if extension.eq_ignore_ascii_case(reads) => {
            cmd.arg(flag).arg(own);
        }
        _ => emit(Progress::Line(
            crate::i18n::tr(
                "[texterm] {file} was not used: this PDF engine reads a .{reads} file.",
            )
            .replace("{file}", &own.display().to_string())
            .replace("{reads}", reads),
        )),
    }
    Ok(())
}

/// Reads `main.typ:3:5: error: unknown variable`.
fn problems(text: &str, source: &Path, input: &str) -> Vec<Diagnostic> {
    static LINE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"(?m)^(.+?):(\d+):(\d+): (error|warning): (.+)$").unwrap()
    });
    let folder = source.parent().unwrap_or(Path::new("."));
    // Pandoc: `Error at "a.md" (line 3, column 4): …`, or what TeX said.
    static PANDOC: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(
            r#"(?m)^Error at .*?\(?line (\d+),? column (\d+)\)?:?\s*\n?(.*)$|^! (.+)$|^(.+ not found\. Please select a different --pdf-engine.*)$"#,
        )
        .unwrap()
    });
    let of_pandoc = PANDOC.captures_iter(text).map(|found| {
        let number = |i| found.get(i).and_then(|n| n.as_str().parse().ok());
        let message = (3..=5).find_map(|i| found.get(i));
        crate::editor::linter::Diagnostic {
            path: Some(source.to_owned()),
            line: number(1).unwrap_or(1),
            column: number(2).unwrap_or(1),
            warning: false,
            message: message.map_or("", |m| m.as_str()).trim().to_owned(),
            compiler: true,
            length: 1,
            package: None,
        }
    });
    let warnings = text.lines().filter_map(|line| {
        let message = line.strip_prefix("[texterm] ")?;
        let name = message.strip_suffix(')')?.rsplit_once(" (")?.1;
        let (line, column) = input
            .lines()
            .enumerate()
            .find_map(|(i, line)| {
                let (before, _) = line.split_once(name)?;
                Some((i + 1, before.chars().count() + 1))
            })
            .unwrap_or((1, 1));
        Some(Diagnostic {
            path: Some(source.to_owned()),
            line,
            column,
            warning: true,
            message: message.to_owned(),
            compiler: true,
            length: 1,
            package: None,
        })
    });
    LINE.captures_iter(text)
        .filter_map(|found| {
            Some(crate::editor::linter::Diagnostic {
                // Typst on Windows prints a verbatim path. Keep the editor's
                // spelling for the same file so highlights reach the open tab.
                path: Some({
                    let path = folder.join(&found[1]);
                    if crate::files::paths::lookup_key(&path).is_ok_and(|k| {
                        crate::files::paths::lookup_key(source).is_ok_and(|s| s == k)
                    }) {
                        source.to_owned()
                    } else {
                        path
                    }
                }),
                line: found[2].parse().ok()?,
                column: found[3].parse().ok()?,
                warning: &found[4] == "warning",
                message: found[5].to_owned(),
                compiler: true,
                length: 1,
                package: None,
            })
        })
        .chain(of_pandoc)
        .chain(warnings)
        .collect()
}

#[test]
fn typst_problems_have_a_place() {
    let found = problems(
        "main.typ:3:5: error: unknown variable: ação\nother",
        Path::new("/a/main.typ"),
        "",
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

#[test]
fn a_missing_program_is_not_confused_with_one_that_failed() {
    let folder = tempfile::tempdir().unwrap();
    let source = folder.path().join("ação 🙂.md");
    fs::write(&source, "# Oi").unwrap();
    let cache = Cache::new(source, BuildMode::Full).unwrap();
    let config = Config {
        pandoc_program: "/no/such/folder".into(),
        ..Default::default()
    };
    let error = |config: &Config| {
        let lines = std::sync::Mutex::new(Vec::new());
        let done = pipeline(&cache, config, &|event| {
            if let Progress::Diagnostics(found) = event {
                lines.lock().unwrap().extend(found);
            }
        });
        let found = lines.into_inner().unwrap();
        match done {
            Err(error) => error.to_string(),
            Ok(done) => format!("{done}: {}", found.first().map_or("", |d| &d.message)),
        }
    };
    assert!(error(&config).contains("Pandoc is not in /no/such/folder"));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut config = config;
        // A Pandoc that runs and fails has to show what it said.
        let program = folder.path().join("pandoc");
        fs::write(
            &program,
            "#!/bin/sh\necho 'pdflatex not found. Please select a different --pdf-engine' >&2\nexit 47\n",
        )
        .unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
        // A test beside this one that starts a program inherits the open file for an
        // instant, and Linux refuses to run what somebody still writes.
        let is_busy = || {
            let started = std::process::Command::new(&program).output();
            started.is_err_and(|error| error.kind() == io::ErrorKind::ExecutableFileBusy)
        };
        while is_busy() {
            std::thread::yield_now();
        }
        config.pandoc_program = program.display().to_string();
        config.typst_program = program.display().to_string();
        config.markdown_engine = "typst".into();
        assert!(error(&config).starts_with("false: pdflatex not found"));
        config.typst_program = "/no/such/folder".into();
        assert!(error(&config).contains("PDF engine typst was not found"));
    }
}

#[test]
fn pandoc_problems_have_a_place() {
    let text = "Error at \"a.md\" (line 3, column 4):\nunexpected ç\n";
    let found = problems(text, Path::new("/a/a.md"), "");
    assert_eq!((found[0].line, found[0].column), (3, 4));
    assert_eq!(found[0].message, "unexpected ç");
    let found = problems(
        "Error producing PDF.\n! Undefined control sequence.\n",
        Path::new("a.md"),
        "",
    );
    assert_eq!(
        (found[0].line, &*found[0].message),
        (1, "Undefined control sequence.")
    );
}

#[test]
#[ignore = "Requires Pandoc with LuaLaTeX, XeLaTeX, pdfLaTeX and Typst"]
fn every_engine_writes_every_style() {
    let folder = tempfile::tempdir().unwrap();
    let source = folder.path().join("ação.md");
    let text = "---\ntitle: Relatório\n---\n\n# Título\n\nTexto com *ênfase*, `código`, $x^2$ e https://a.br.\n\n## Dados\n\n| A | B |\n|---|--:|\n| 1 | ç |\n\n```python\nprint(\"oi\")\n```\n\n> citação\n\n- um\n- dois\n";
    fs::write(&source, text).unwrap();
    let cache = Cache::new(source.clone(), BuildMode::Full).unwrap();
    for engine in ENGINES {
        if programs::find(engine, "").is_none() {
            eprintln!("{engine}: not on this computer");
            continue;
        }
        for style in ["github", "academic", "plain"] {
            let config = Config {
                markdown_engine: engine.into(),
                markdown_style: style.into(),
                ..Default::default()
            };
            let lines = std::sync::Mutex::new(String::new());
            let done = pipeline(&cache, &config, &|event| {
                if let Progress::Line(line) = event {
                    lines.lock().unwrap().push_str(&format!("{line}\n"));
                }
            });
            let lines = lines.into_inner().unwrap();
            assert!(
                matches!(done, Ok(true)),
                "{engine} {style}: {done:?}\n{lines}"
            );
            if let Some(keep) = std::env::var_os("TEXTERM_KEEP") {
                let name = format!("{engine}-{style}.pdf");
                fs::copy(source.with_extension("pdf"), Path::new(&keep).join(name)).unwrap();
            }
        }
    }
}

#[test]
#[ignore = "Requires Pandoc with pdfLaTeX, Typst, WeasyPrint and wkhtmltopdf"]
fn html_of_a_readme_reaches_every_engine() {
    let dir = tempfile::tempdir().unwrap();
    let outside = dir.path().join("fora.png");
    let folder = dir.path().join("projeto ação");
    fs::create_dir_all(folder.join("docs")).unwrap();
    let logo = image::RgbaImage::from_pixel(60, 30, image::Rgba([200, 30, 90, 255]));
    logo.save(&outside).unwrap();
    logo.save(folder.join("logo.png")).unwrap();
    let source = folder.join("docs/README.md");
    let text = r##"<h1 align="center">Título ação</h1>
<p align="center"><img src="../logo.png" width="60"><br><b>negrito</b></p>

Tecla <kbd>Ctrl</kbd>, H<sub>2</sub>O, <mark>marca</mark> e <span style="color:#0a0">verde</span>.[^1]

<details><summary>Resumo <b>aqui</b></summary>

- dentro com $x^2$

</details>

<table><tr><th>A</th><th align="right">B</th></tr><tr><td>um</td><td>dois</td></tr></table>

<img src="../../fora.png"><img src="file:///etc/hostname"><script>alert("mau")</script>
<style>p { color: red } @import "x.css";</style>

[^1]: Uma nota.
"##;
    fs::write(&source, text).unwrap();
    for (engine, name) in [
        ("pdflatex", "github"),
        ("typst", "github"),
        ("typst", "plain"),
        ("weasyprint", "github"),
        ("wkhtmltopdf", "academic"),
    ] {
        let config = Config {
            markdown_engine: engine.into(),
            markdown_style: name.into(),
            ..Config::default()
        };
        let mut cache = Cache::new(source.clone(), BuildMode::Full).unwrap();
        cache.root = Some(folder.clone());
        let log = std::sync::Mutex::new(String::new());
        let emit = |progress| {
            if let Progress::Line(line) = progress {
                log.lock().unwrap().push_str(&(line + "\n"));
            }
        };
        let done = super::controlled(&Control::default(), &cache, &config, &emit);
        let log = log.into_inner().unwrap();
        assert!(matches!(done, Ok(true)), "{engine}: {done:?}\n{log}");
        let pdf = source.with_extension("pdf");
        let out = Command::new("pdftotext")
            .args(["-layout"])
            .arg(&pdf)
            .arg("-")
            .output();
        let out = String::from_utf8(out.unwrap().stdout).unwrap();
        for word in [
            "Título ação",
            "negrito",
            "Ctrl",
            "marca",
            "verde",
            "Resumo aqui",
            "dentro",
            "dois",
            "Uma nota",
        ] {
            assert!(out.contains(word), "{engine}: {word}\n{out}");
        }
        for word in ["align", "<b>", "alert", "mau"] {
            assert!(!out.contains(word), "{engine}: {word}\n{out}");
        }
        assert_eq!(out.matches("blocked").count(), 2, "{engine}\n{out}");
        assert_eq!(log.contains("<style>"), !engine.contains('w'), "{log}");
        println!("{engine}: {} bytes", fs::metadata(&pdf).unwrap().len());
    }
}

#[test]
#[ignore = "Requires Pandoc with Lua and pdfLaTeX"]
fn github_pdf_survives_bad_images() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("sample.md");
    let text = "Before\n\n![broken](https://example.invalid/400.png)\n\n![vector](local.svg)\n\n<details><summary>More</summary>\n\n<div align=\"center\">Centered</div>\n\n</details>\n\nAfter";
    fs::write(&source, text).unwrap();
    fs::write(
        dir.path().join("local.svg"),
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20"/>"#,
    )
    .unwrap();
    let cache = Cache::new(source.clone(), BuildMode::Full).unwrap();
    let config = Config {
        markdown_engine: "pdflatex".into(),
        markdown_style: "github".into(),
        ..Config::default()
    };
    let pdf = dir.path().join("test.pdf");
    let mut cmd = pandoc(&cache, &config, &pdf, text, &|_| {}).unwrap();
    crate::network::cut(&mut cmd);
    cmd.current_dir(dir.path());
    let filter = cache.output().with_file_name("html.lua");
    // Keep the test offline even when simulating a server error.
    let mock = r#"
pandoc.mediabag.fetch = function() error("HTTP 400 Bad Request") end
"#;
    fs::write(
        &filter,
        format!("{mock}\n{}", fs::read_to_string(&filter).unwrap()),
    )
    .unwrap();
    for offline in ["1", "0"] {
        cmd.env("TEXTERM_OFFLINE", offline);
        let out = cmd.output().unwrap();
        let log = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{log}");
        assert!(!log.contains("Deprecated") && log.contains("SVG"), "{log}");
        assert_eq!(log.contains("HTTP 400"), offline == "0", "{log}");
        let found = problems(&log, &source, text);
        assert_eq!(found.iter().map(|d| d.line).collect::<Vec<_>>(), [3, 5]);
        assert_eq!(found.len(), 2, "{log}");
        assert!(found.iter().all(|d| d.warning));
        let out = Command::new("pdftotext")
            .arg(&pdf)
            .arg("-")
            .output()
            .unwrap();
        let words = String::from_utf8_lossy(&out.stdout);
        for expected in ["Before", "More", "Centered", "After"] {
            assert!(words.contains(expected), "{words}");
        }
    }
}

#[test]
#[cfg(windows)]
fn typst_verbatim_path_targets_open_buffer() {
    let main = Path::new(r"C:\docs\ação.typ");
    let error = r"\\?\C:\docs\ação.typ:2:9: error: unclosed delimiter";
    let found = problems(error, main, "");
    assert_eq!(found[0].path.as_deref(), Some(main));
    assert_eq!((found[0].line, found[0].column), (2, 9));
}

#[test]
fn typst_presets_have_one_font_and_hex_colors() {
    for style_name in ["github", "academic", "plain"] {
        let (yaml, _) = style(style_name, Backend::Typst);
        assert!(yaml.lines().any(|line| line.starts_with("mainfont: ")));
        for (key, value) in yaml.lines().filter_map(|line| line.split_once(": ")) {
            if key.ends_with("color") {
                let hex = value.trim_matches('\'');
                assert!(
                    hex.len() == 6 && hex.chars().all(|c| c.is_ascii_hexdigit()),
                    "{yaml}"
                );
            }
        }
    }
}

#[test]
#[ignore = "Requires Pandoc with Lua"]
fn details_and_alignment_are_preserved_per_backend() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("sample.md");
    fs::write(
        &source,
        "<details><summary>Summary</summary>\n\n<div align=\"center\">Example</div>\n\n</details>",
    )
    .unwrap();
    let cache = Cache::new(source.clone(), BuildMode::Full).unwrap();
    fs::create_dir_all(&cache.directory).unwrap();
    for (to, heading, center) in [
        ("latex", r"\textbf{Summary}", r"\begin{center}"),
        ("typst", "#strong[Summary]", "#align(center)"),
        ("html", "<strong>Summary</strong>", "text-align: center"),
    ] {
        let mut cmd = Command::new("pandoc");
        cmd.arg(&source).args([
            "-t",
            to,
            "--from=markdown+autolink_bare_uris+emoji+lists_without_preceding_blankline",
        ]);
        add_html(&mut cmd, &cache).unwrap();
        crate::network::cut(&mut cmd);
        let out = cmd.output().unwrap();
        let result = String::from_utf8_lossy(&out.stdout);
        assert!(
            out.status.success()
                && result.contains(heading)
                && result.contains(center)
                && result.contains("Example"),
            "{to}: {result} {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
}
