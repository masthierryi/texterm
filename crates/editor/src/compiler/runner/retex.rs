//! Compiles LaTeX with retex, the engine that comes with texterm.
//!
//! The idea: one command does everything. retex runs the passes, the bibliography and the
//! index by itself, and answers in JSON lines, so nothing here reads a log made for a
//! terminal. It first runs without the network. When a package is missing, the build ends
//! saying which, the interface asks, and the same build runs again allowed to download.
//! retex never waits for an answer: with no terminal it would download without asking.
//!
//! In: the document and whether it may download. Out: the same `Progress` of the others.
use super::{
    BuildMode, Cache, Config, Control, Progress, build_state, command, draft_prefix, execute,
    first_line_path, preamble, publish,
};
use crate::{
    editor::linter::Diagnostic,
    i18n::{tr, tr_message},
    programs,
};
use serde_json::Value;
use std::{
    fs, io,
    path::{Path, PathBuf},
    process::Command,
    sync::Mutex,
};

/// The name in the settings and of the program.
pub const NAME: &str = "retex";
/// The TeX Live year of the packages that come along. Said always: otherwise a TeX Live of
/// another year on this computer would take their place, and the PDF would depend on it.
const YEAR: &str = "2026";
const PACKAGES: &str = "retex-texterm-2026.tar.xz";

pub fn program() -> Option<PathBuf> {
    programs::beside(NAME).or_else(|| programs::find(NAME, ""))
}

/// The downloaded packages, the unpacked ones and the formats.
pub fn folder() -> PathBuf {
    crate::files::folders::cache_dir().join("retex")
}

/// Whether the basic packages are on this computer. Without them everything is downloaded.
pub fn has_packages() -> bool {
    packages().is_some()
}

fn packages() -> Option<PathBuf> {
    let program = program()?;
    let folder = program.parent()?;
    // Inside an application of macOS only programs may be beside the program.
    [
        folder.join(PACKAGES),
        folder.join("../Resources").join(PACKAGES),
    ]
    .into_iter()
    .find(|path| path.is_file())
}

/// What these packages weigh, by the list of packages of TeX Live, which arrives with the
/// first download. What they need in turn is not counted.
pub fn download_size(names: &[String]) -> Option<u64> {
    let list = folder()
        .join("texlive")
        .join(YEAR)
        .join("tlpdb/texlive.tlpdb");
    size_in(&fs::read_to_string(list).ok()?, names)
}

fn size_in(list: &str, names: &[String]) -> Option<u64> {
    let (mut total, mut is_wanted) = (None, false);
    for line in list.lines() {
        if let Some(name) = line.strip_prefix("name ") {
            is_wanted = names.iter().any(|wanted| wanted == name);
        } else if is_wanted && let Some(size) = line.strip_prefix("containersize ") {
            total = Some(total.unwrap_or(0) + size.parse::<u64>().ok()?);
        }
    }
    total
}

#[test]
fn the_size_comes_from_the_list_of_packages() {
    let list = "name pgf\ncontainersize 7\n\nname pgfplots\ndepend pgf\ncontainersize 531216\n\
        doccontainersize 9\n\nname x\ncontainersize 4\n";
    let names = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
    assert_eq!(size_in(list, &names(&["pgfplots", "x"])), Some(531220));
    assert_eq!(size_in(list, &names(&["outro"])), None);
}

/// Deletes what retex downloaded and made; the basic packages are unpacked again.
pub fn clear() -> io::Result<()> {
    match fs::remove_dir_all(folder()) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

fn prepare(cache: &Cache, config: &Config, program: &Path, downloads: bool) -> Command {
    let mut cmd = command(cache, &program.to_string_lossy(), false);
    cmd.env("RETEX_CACHE", folder()).env("RETEX_TL", YEAR);
    if let Some(packages) = packages() {
        cmd.env("RETEX_BUNDLE", packages);
    }
    if downloads {
        cmd.env_remove("RETEX_OFFLINE");
        // After a network that did not answer, retex waits ten minutes before trying
        // again. Here somebody has just asked.
        let _ = fs::remove_file(folder().join("texlive/network-down"));
    } else {
        cmd.env("RETEX_OFFLINE", "1");
    }
    cmd.args(["--message-format=json", "-synctex=1"])
        .arg(format!("-output-directory={}", cache.directory.display()));
    if cache.tools.hosted {
        // The document is of a guest: no programs and no files opened from Lua.
        cmd.args(["-no-shell-escape", "-safer"]);
    }
    let mut prefix = String::new();
    if cache.mode == BuildMode::Draft {
        if !config.draft_resolve_references {
            cmd.arg("--passes=1");
        }
        prefix = draft_prefix(cache.mode, config);
    }
    let name = cache.source.file_name().unwrap_or_default();
    if prefix.is_empty() {
        cmd.arg(name);
    } else {
        let stem = cache.source.file_stem().unwrap_or_default();
        cmd.arg(format!("-jobname={}", stem.to_string_lossy()));
        let name = first_line_path(Path::new(name));
        cmd.arg(format!(r"{prefix}\input{{{name}}}"));
    }
    cmd
}

/// What was read so far of the answers of retex.
#[derive(Default)]
struct Reading {
    problems: Vec<Diagnostic>,
    /// Packages, or files when the list of packages was never downloaded.
    missing: Vec<String>,
    /// The name of a file is not in any package: no download helps.
    has_list: bool,
    status: String,
}

impl Reading {
    /// Reads one line and says what to show in its place.
    fn read(&mut self, line: &str, source: &Path) -> Option<Progress> {
        let Some(event) = line
            .starts_with('{')
            .then(|| serde_json::from_str::<Value>(line).ok())
            .flatten()
        else {
            return Some(Progress::Line(line.to_owned()));
        };
        let text = |key: &str| event[key].as_str().unwrap_or_default();
        match text("type") {
            "package-download" => {
                // The list of packages has no package name of its own.
                let name = event["package"].as_str().unwrap_or(text("file"));
                let bytes = event["bytes"].as_u64().unwrap_or_default();
                Some(Progress::Download(name.to_owned(), bytes))
            }
            "missing-packages" => {
                self.has_list = true;
                let names = event["packages"].as_array().into_iter().flatten();
                self.missing = names
                    .filter_map(|package| Some(package["name"].as_str()?.to_owned()))
                    .collect();
                None
            }
            "diagnostic" => {
                let problem = problem(&event, source);
                if !self.has_list && !problem.warning {
                    self.missing.extend(wanted(&event));
                }
                let line = format!(
                    "{}:{}: {}",
                    problem.path.as_deref().unwrap_or(source).display(),
                    problem.line,
                    tr_message(&problem.message)
                );
                self.problems.push(problem);
                Some(Progress::Line(line))
            }
            "finished" => {
                self.status = text("status").to_owned();
                None
            }
            _ => None,
        }
    }
}

/// What a package could bring, in an error read before the list of packages exists.
fn wanted(event: &Value) -> Option<String> {
    let message = event["message"].as_str()?;
    // "package `siunitx` not found", "font `TeX Gyre Pagella' not found"
    let quoted = || {
        let rest = message.split_once('`')?.1;
        Some(rest.split(['`', '\'']).next()?.to_owned())
    };
    if event["origin"] == "Package babel" && message.starts_with("Unknown option") {
        return Some(format!("babel: {}", message.split('\'').nth(1)?));
    }
    let is_missing = message.ends_with("not found");
    match event["category"].as_str()? {
        "fonts" if is_missing => quoted(),
        // An image or a chapter of the document is not in a package.
        "files" if is_missing && !message.starts_with("image") => quoted().filter(|name| {
            let extension = Path::new(name).extension();
            extension.is_none_or(|e| !matches!(e.to_str(), Some("tex" | "png" | "jpg" | "pdf")))
                || name.starts_with("loadhyph-")
        }),
        _ => None,
    }
}

fn problem(event: &Value, source: &Path) -> Diagnostic {
    let parent = source.parent().unwrap_or(Path::new(""));
    // What stops inside a package is shown in the document, which is what can be changed.
    let path = event["file"]
        .as_str()
        .map(|file| crate::files::paths::normalize(&parent.join(file)))
        .filter(|path| path.starts_with(parent) && crate::project::tex(path));
    let number = |key: &str| event[key].as_u64().map(|n| n as usize);
    let place = path.as_ref().and(number("line"));
    let column = place.and(number("column")).unwrap_or(1).max(1);
    let end = place.and(number("end_column")).unwrap_or(column + 1);
    let message = event["message"].as_str().unwrap_or_default();
    Diagnostic {
        path: Some(path.unwrap_or_else(|| source.to_owned())),
        line: place.unwrap_or(1).max(1),
        column,
        length: end.saturating_sub(column).max(1),
        message: match event["origin"].as_str() {
            Some(origin) => format!("{origin}: {message}"),
            None => message.to_owned(),
        },
        warning: event["severity"] != "error",
        compiler: true,
        package: None,
    }
}

pub(super) fn build(
    cache: &Cache,
    config: &Config,
    emit: &(impl Fn(Progress) + Sync),
    control: &Control,
) -> io::Result<bool> {
    let program = program().ok_or_else(|| {
        io::Error::other(tr(
            "retex was not found beside texterm. Install texterm again, or choose another engine in Settings > LaTeX.",
        ))
    })?;
    if let Some(package) = crate::compiler::detect::read(&cache.source).xelatex_only {
        return Err(io::Error::other(tr_message(&format!(
            "{package} only works with XeLaTeX. retex works as LuaLaTeX: choose TeX Live or MiKTeX for this project."
        ))));
    }
    let is_allowed = !cache.tools.hosted && !crate::network::is_offline();
    let downloads = is_allowed && (cache.downloads || config.latex_downloads == "always");
    let inputs = preamble::prepare_inputs(cache, false)?;
    let pdf = cache.output().with_extension("pdf");
    build_state::clear_scratch(&pdf)?;
    emit(Progress::Step(1, 1, NAME.into()));
    if !folder().exists() {
        emit(Progress::Line(tr(
            "First use of retex: unpacking the basic packages. Only this compilation takes longer.",
        ).into()));
    }
    let reading = Mutex::new(Reading::default());
    let cmd = prepare(cache, config, &program, downloads);
    let (success, _) = execute(cmd, control, &|event| {
        let shown = match event {
            Progress::Line(line) => reading.lock().unwrap().read(&line, &cache.source),
            event => Some(event),
        };
        shown.into_iter().for_each(emit);
    })?;
    let reading = reading.into_inner().unwrap();
    emit(Progress::Diagnostics(reading.problems));
    if success && reading.status == "ok" && pdf.is_file() {
        publish(cache, control, &inputs.sources, emit)?;
        return Ok(true);
    }
    if !reading.missing.is_empty() && !downloads {
        let mut missing = reading.missing;
        missing.dedup();
        if is_allowed && config.latex_downloads != "never" {
            emit(Progress::Missing(missing));
        } else {
            emit(Progress::Line(tr_message(&format!(
                "These LaTeX packages are missing, and downloads are off: {}",
                missing.join(", ")
            ))));
        }
    }
    Ok(false)
}

#[test]
fn answers_become_problems_downloads_and_missing_packages() {
    let source = std::path::absolute("ação/main.tex").unwrap();
    let mut reading = Reading::default();
    let mut read = |line: &str| reading.read(line, &source);
    assert!(matches!(
        read("retex: format built"),
        Some(Progress::Line(_))
    ));
    assert!(read(r#"{"type":"progress","pass":1}"#).is_none());
    let download =
        r#"{"type":"package-download","package":"siunitx","bytes":71204,"file":"siunitx.sty"}"#;
    assert!(matches!(read(download), Some(Progress::Download(name, 71204)) if name == "siunitx"));
    let list = r#"{"type":"package-download","package":null,"bytes":0,"file":"texlive.tlpdb"}"#;
    assert!(matches!(read(list), Some(Progress::Download(name, 0)) if name == "texlive.tlpdb"));
    for line in [
        r#"{"type":"diagnostic","severity":"error","message":"package `siunitx` not found","category":"files","origin":null,"file":"main.tex","line":1,"column":42,"end_column":49}"#,
        r#"{"type":"diagnostic","severity":"error","message":"Unknown option 'ngerman'","category":null,"origin":"Package babel","file":"/cache/babel.sty","line":4477,"column":10}"#,
        r#"{"type":"diagnostic","severity":"error","message":"font `ec-lmr10' not found","category":"fonts","origin":null,"file":"caps/um.tex","line":3,"column":1}"#,
        r#"{"type":"diagnostic","severity":"error","message":"file `cap/nada.tex` not found","category":"files","origin":null,"file":"main.tex","line":3,"column":57}"#,
        r#"{"type":"diagnostic","severity":"error","message":"image `nao.png` not found","category":"files","origin":null,"file":"main.tex","line":3,"column":41}"#,
        r#"{"type":"diagnostic","severity":"warning","message":"undefined citation `x`","category":null,"origin":null,"file":null,"line":null,"column":null}"#,
    ] {
        assert!(matches!(read(line), Some(Progress::Line(_))));
    }
    assert!(read(r#"{"type":"finished","status":"failed"}"#).is_none());
    assert_eq!(reading.missing, ["siunitx", "babel: ngerman", "ec-lmr10"]);
    assert_eq!(reading.status, "failed");
    let places: Vec<_> = reading
        .problems
        .iter()
        .map(|d| (d.line, d.column, d.length, d.warning))
        .collect();
    assert_eq!(
        places[..3],
        [(1, 42, 7, false), (1, 1, 1, false), (3, 1, 1, false)]
    );
    assert!(places[5].3);
    // An error inside a package is shown in the document.
    assert_eq!(reading.problems[1].path.as_ref(), Some(&source));
    assert!(
        reading.problems[2]
            .path
            .as_ref()
            .unwrap()
            .ends_with("caps/um.tex")
    );
    // With the list of packages, only what a package has counts.
    let line =
        r#"{"type":"missing-packages","packages":[{"name":"pgfplots"}],"not-in-texlive":[]}"#;
    assert!(reading.read(line, &source).is_none());
    assert_eq!(reading.missing, ["pgfplots"]);
}

/// Needs retex on the PATH with the basic packages beside it. What is here is what the
/// documentation says that works on a computer that never saw the network.
#[test]
#[ignore = "needs retex and the basic packages"]
fn common_documents_compile_without_the_network() {
    let pt = r"\documentclass[a4paper]{article}\usepackage[T1]{fontenc}\usepackage[utf8]{inputenc}
\usepackage[brazilian]{babel}\usepackage{amsmath,graphicx,booktabs,hyperref,geometry}";
    let documents = [
        ("artigo", format!(r"{pt}\begin{{document}}\tableofcontents\section{{Introdução}}\label{{a}}Ação, coração, \ref{{a}} e $x^2$.\begin{{equation}}a=b\end{{equation}}\end{{document}}")),
        ("beamer", r"\documentclass{beamer}\usetheme{Madrid}\usepackage[brazilian]{babel}\begin{document}\begin{frame}{Título}\begin{itemize}\item<1-> um\item<2-> dois\end{itemize}\end{frame}\end{document}".into()),
        ("tikz", r"\documentclass{article}\usepackage{tikz}\usetikzlibrary{arrows.meta,positioning}\begin{document}\begin{tikzpicture}\node[draw](a){A};\node[draw,right=of a](b){B};\draw[-Stealth](a)--(b);\end{tikzpicture}\end{document}".into()),
        ("bibtex", r"\documentclass{article}\begin{document}\cite{k}\bibliographystyle{plain}\bibliography{refs}\end{document}".into()),
        ("indice", r"\documentclass{article}\usepackage{makeidx}\makeindex\begin{document}palavra\index{palavra}\printindex\end{document}".into()),
    ];
    let folder = tempfile::tempdir().unwrap();
    let folder = folder.path().join("ação com espaço");
    fs::create_dir(&folder).unwrap();
    fs::write(
        folder.join("refs.bib"),
        "@book{k,author={José},title={Ação},publisher={P},year=2020}",
    )
    .unwrap();
    crate::network::publish(true, true);
    for (name, text) in documents {
        let main = folder.join(name).with_extension("tex");
        fs::write(&main, text).unwrap();
        for mode in [BuildMode::Full, BuildMode::Draft] {
            let mut config = Config::default();
            crate::compiler::detect::settle(&mut config, &main);
            assert_eq!(config.active_recipe, "auto: retex");
            let cache = Cache::new(main.clone(), mode).unwrap();
            let started = std::time::Instant::now();
            let mut log = String::new();
            let mut is_done = false;
            for event in super::run(&egui::Context::default(), &config, cache) {
                match event {
                    Progress::Line(line) => log += &format!("{line}\n"),
                    Progress::Missing(names) => log += &format!("missing {names:?}\n"),
                    Progress::Done(result) => is_done = result.unwrap(),
                    _ => {}
                }
            }
            println!("{name} {mode:?}: {:.2} s", started.elapsed().as_secs_f32());
            assert!(is_done, "{name}: {log}");
            let pdf = main.with_extension("pdf");
            assert!(fs::read(&pdf).unwrap().starts_with(b"%PDF"), "{name}");
        }
        // SyncTeX ties the last line, which has the text, to a page.
        let revision = build_state::Revision::open(&main).unwrap();
        let index = crate::compiler::synctex::Index::load_revision(&revision, None).unwrap();
        let last = fs::read_to_string(&main).unwrap().lines().count();
        assert!(!index.pages_for(&main, last).is_empty(), "{name}");
    }
    crate::network::publish(false, false);
}
