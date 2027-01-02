//! Compiles real documents with each engine and each bibliography program.
//!
//! Needs TeX Live on the PATH, so it does not run by itself: `cargo test engine_matrix_
//! -- --ignored --nocapture`.
use super::*;
use std::sync::Mutex;

const BOOK: &str =
    "@book{key,author={Silva, Ana},title={Primeiro},publisher={Editora},year={2025}}";
const CLASSIC: &str = r"\documentclass{article}
\usepackage{hyperref}
\begin{document}
\tableofcontents\section{Teste}\cite{key}
\bibliographystyle{plain}\bibliography{main}
\end{document}";
const MODERN: &str = r"\documentclass{article}
\usepackage[backend=biber]{biblatex}
\addbibresource{\jobname.bib}
\usepackage{hyperref}
\begin{document}
\tableofcontents\section{Teste}\cite{key}
\printbibliography
\end{document}";

struct Project {
    cache: Cache,
    _temp: tempfile::TempDir,
}

impl Project {
    fn new(name: &str, doc: &str) -> Self {
        let temp = tempfile::tempdir().unwrap();
        let edge = name != "main.tex";
        let src = temp
            .path()
            .join(if edge { "Minha Tese (Final)" } else { "src" });
        fs::create_dir(&src).unwrap();
        let source = src.join(name);
        fs::write(&source, doc).unwrap();
        fs::write(src.join("main.bib"), BOOK).unwrap();
        Self {
            cache: Cache {
                tools: Tools::default(),
                directory: temp
                    .path()
                    .join(if edge { "saída (cache)" } else { "build" }),
                source,
                root: None,
                mode: BuildMode::Full,
                downloads: false,
                live: None,
            },
            _temp: temp,
        }
    }

    fn artifact(&self, ext: &str) -> String {
        let path = self.cache.output().with_extension(ext);
        let bytes = fs::read(&path).unwrap_or_else(|e| panic!("{} {e}", path.display()));
        assert!(!bytes.is_empty(), "{}", path.display());
        String::from_utf8_lossy(&bytes).into_owned()
    }

    fn build(&self, config: &Config) -> io::Result<(bool, Report)> {
        let report = Mutex::new(Report::default());
        let ok = pipeline(&self.cache, config, &|event| {
            let mut report = report.lock().unwrap();
            match event {
                Progress::Step(i, _, _) => report.steps.push(i),
                Progress::Diagnostics(items) => report.diagnostics = items,
                Progress::Line(line) => {
                    report.log.push_str(&line);
                    report.log.push('\n');
                }
                _ => {}
            }
        })?;
        Ok((ok, report.into_inner().unwrap()))
    }

    fn check(&self, config: &Config, fmt: bool) -> Report {
        let (ok, report) = self.build(config).unwrap();
        assert!(ok, "{}", report.log);
        let log = self.artifact("log");
        assert_eq!(
            log.replace(['\r', '\n'], "").contains("preamble_"),
            fmt,
            "{}",
            report.log
        );
        assert!(!self.cache.directory.join("fmt_load_error.log").exists());
        assert!(self.cache.source.with_extension("pdf").is_file());
        for ext in ["aux", "toc", "synctex.gz"] {
            self.artifact(ext);
        }
        for ext in ["aux", "toc", "log", "bbl", "bcf", "blg", "synctex.gz"] {
            assert!(
                !self.cache.source.with_extension(ext).exists(),
                "{ext} leaked"
            );
        }
        let log = log.to_ascii_lowercase();
        assert!(
            !log.lines()
                .any(|line| line.contains("undefined") && line.contains("citation"))
                && !log.contains("undefined references")
                && !log.contains("please (re)run biber"),
            "{log}"
        );
        report
    }
}

#[derive(Default)]
struct Report {
    steps: Vec<usize>,
    diagnostics: Vec<Diagnostic>,
    log: String,
}

fn recipe(engine: &str, backend: Option<&str>, fmt: bool) -> Config {
    let mut config = Config {
        precompile_preamble: fmt,
        ..Default::default()
    };
    let steps = &mut config.recipes[0].steps;
    steps[0].program = engine.into();
    if engine == "latexmk" {
        steps[0].args.clear();
    } else {
        let tex = steps[0].clone();
        if let Some(backend) = backend {
            steps.push(CompileStep {
                program: backend.into(),
                args: vec![],
            });
            steps.push(tex.clone());
        }
        steps.push(tex);
    }
    config
}

#[test]
#[ignore = "Requires pdfLaTeX and BibTeX"]
fn engine_matrix_pdflatex_bibtex() {
    for fmt in [false, true] {
        let project = Project::new("main.tex", CLASSIC);
        project.check(&recipe("pdflatex", Some("bibtex"), fmt), fmt);
        assert!(project.artifact("bbl").contains(r"\bibitem{key}"));
        assert!(!project.cache.output().with_extension("bcf").exists());
    }
}

#[test]
#[ignore = "Requires LuaLaTeX, biblatex and Biber"]
fn engine_matrix_lualatex_biber() {
    for fmt in [false, true] {
        let project = Project::new("main.tex", MODERN);
        project.check(&recipe("lualatex", Some("biber"), fmt), fmt);
        assert!(project.artifact("bcf").contains(">main.bib<"));
        assert!(project.artifact("bbl").contains(r"\entry{key}"));
    }
}

#[test]
#[ignore = "Requires XeLaTeX and fontspec"]
fn engine_matrix_xelatex_fontspec() {
    for fmt in [false, true] {
        let project = Project::new(
            "main.tex",
            r"\documentclass{article}
\usepackage{fontspec}
\usepackage{hyperref}
\begin{document}
\tableofcontents\section{Ação}ç ã é
\end{document}",
        );
        project.check(&recipe("xelatex", None, fmt), fmt);
        assert!(!project.artifact("log").contains("Missing character:"));
    }
}

#[test]
#[ignore = "Requires latexmk, pdfLaTeX, BibTeX and Biber"]
fn engine_matrix_latexmk_auto() {
    for (doc, backend) in [(CLASSIC, "bibtex"), (MODERN, "biber")] {
        let project = Project::new("main.tex", doc);
        project.check(&recipe("latexmk", None, false), false);
        assert!(
            project
                .artifact("blg")
                .to_ascii_lowercase()
                .contains(backend)
        );
        assert!(project.artifact("bbl").contains("key"));
    }
}

#[test]
#[ignore = "Requires LuaLaTeX and BibTeX"]
fn engine_matrix_thesis_benchmark() {
    // Keeps the published PDF in the temporary copy. The untouched chapters and
    // references are found by TEXINPUTS and BIBINPUTS.
    let mut project = Project::new(
        "main.tex",
        include_str!("../../../../../examples/thesis_benchmark/main.tex"),
    );
    project.cache.root =
        Some(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/thesis_benchmark"));
    let mut mismatch = recipe("lualatex", Some("biber"), true);
    mismatch.recipes[0].steps.truncate(3);
    let (_, report) = project.build(&mismatch).unwrap();
    assert!(report.log.contains("needs bibtex"), "{}", report.log);
    project.check(&recipe("lualatex", Some("bibtex"), true), true);
    let bbl = project.artifact("bbl");
    for key in ["knuth1984", "burden2011"] {
        assert!(bbl.contains(key), "{bbl}");
        assert!(
            project
                .artifact("aux")
                .contains(&format!(r"\bibcite{{{key}}}"))
        );
    }
}

#[test]
#[ignore = "Requires pdfLaTeX, graphicx and BibTeX"]
fn engine_matrix_multifile_paths() {
    let project = Project::new(
        "capítulo 1.tex",
        r"\documentclass{book}
\usepackage{graphicx}
\begin{document}
\tableofcontents
\input{chapters/intro}
\include{chapters/results}
\end{document}",
    );
    let src = project.cache.source.parent().unwrap();
    for dir in ["chapters", "images", "data"] {
        fs::create_dir(src.join(dir)).unwrap();
    }
    fs::write(src.join("data/books.bib"), BOOK).unwrap();
    fs::write(
        src.join("chapters/intro.tex"),
        r"\chapter{Introdução}\cite{key}",
    )
    .unwrap();
    fs::write(
        src.join("chapters/results.tex"),
        r"\chapter{Resultados}\includegraphics{images/sample.png}
\bibliographystyle{plain}\bibliography{data/books}",
    )
    .unwrap();
    image::RgbImage::from_pixel(8, 8, image::Rgb([255, 0, 0]))
        .save(src.join("images/sample.png"))
        .unwrap();
    project.check(&recipe("pdflatex", Some("bibtex"), true), true);
    assert!(
        project
            .cache
            .directory
            .join("chapters/results.aux")
            .is_file()
    );
    assert!(!src.join("chapters/results.aux").exists());
    assert!(!project.artifact("aux").contains(r"\bibdata"));
    assert!(project.artifact("bbl").contains("key"));
}

#[test]
#[ignore = "Requires pdfLaTeX"]
fn engine_matrix_rerun_limit() {
    let project = Project::new(
        "main.tex",
        r"\documentclass{article}
\begin{document}
\tableofcontents\section{Never settled}
\typeout{LaTeX Warning: Rerun to get cross-references right.}
\end{document}",
    );
    let mut config = recipe("pdflatex", None, true);
    config.recipes[0].option = Some(RecipeOption::Optimized);
    let report = project.check(&config, true);
    assert_eq!(report.steps, [1, 2]);
    assert!(rerun_needed(&project.artifact("log")));
}

#[test]
#[ignore = "Requires LuaLaTeX, BibTeX, biblatex and Biber"]
fn engine_matrix_switch_and_edit() {
    let project = Project::new("main.tex", CLASSIC);
    let classic = recipe("lualatex", Some("bibtex"), true);
    let mut builtin = Config::default();
    assert_eq!(builtin.selected_recipe().steps.len(), 1);
    builtin.active_recipe = builtin.recipes[1].name.clone();
    // The Biber recipe runs BibTeX when that is what the document uses.
    let (ok, report) = project.build(&builtin).unwrap();
    assert!(ok && report.log.contains("needs bibtex"), "{}", report.log);
    project.check(&classic, true);
    fs::write(&project.cache.source, MODERN).unwrap();
    let (ok, report) = project.build(&classic).unwrap();
    assert!(ok && report.log.contains("needs biber"), "{}", report.log);
    project.check(&builtin, true);
    assert!(project.artifact("bbl").contains("Primeiro"));
    assert!(!project.check(&builtin, true).steps.contains(&2));
    fs::write(
        project.cache.source.with_extension("bib"),
        BOOK.replace("Primeiro", "Segundo"),
    )
    .unwrap();
    assert!(project.check(&builtin, true).steps.contains(&2));
    assert!(project.artifact("bbl").contains("Segundo"));
    fs::write(&project.cache.source, CLASSIC).unwrap();
    project.check(&classic, true);
    assert!(!project.cache.output().with_extension("bcf").exists());
    assert!(project.artifact("bbl").contains(r"\bibitem{key}"));
    assert!(!project.artifact("aux").contains(r"\abx@aux"));
}

#[test]
#[ignore = "Requires pdfLaTeX"]
fn engine_matrix_halts_on_errors() {
    for (bad, expected) in [
        (
            r"\begin{document}\undefinedtestmacro",
            "Undefined control sequence",
        ),
        (
            r"\usepackage{texterm-missing-xyz}\begin{document}",
            "texterm-missing-xyz.sty",
        ),
    ] {
        let doc = format!("\\documentclass{{article}}\n{bad}\n\\end{{document}}");
        let project = Project::new("main.tex", &doc);
        let (ok, report) = project
            .build(&recipe("pdflatex", Some("bibtex"), false))
            .unwrap();
        assert!(!ok);
        assert_eq!(report.steps, [1]);
        assert!(
            report.diagnostics.iter().any(|d| !d.warning
                && d.path.as_ref() == Some(&project.cache.source)
                && d.message.contains(expected)),
            "{:?}",
            report.diagnostics
        );
        assert!(!project.cache.source.with_extension("pdf").exists());
    }
}

/// A recipe made for another document, and none.
#[test]
#[ignore = "Requires pdfLaTeX, LuaLaTeX, BibTeX, biblatex and Biber"]
fn engine_matrix_any_recipe_follows_the_document() {
    let plain = "\\documentclass{article}\\begin{document}Ação sem bibliografia.\\end{document}";
    let unicode = "\\documentclass{article}\\usepackage{fontspec}\\usepackage{imakeidx}\\makeindex\\begin{document}Ação.\\end{document}";
    let index = "\\documentclass{article}\\usepackage{makeidx}\\makeindex\\begin{document}Ação\\index{acao}.\\printindex\\end{document}";
    for (doc, bibliography) in [
        (plain, None),
        (CLASSIC, Some("bibtex")),
        (MODERN, Some("biber")),
    ] {
        for backend in ["biber", "bibtex"] {
            for optimized in [false, true] {
                let project = Project::new("main.tex", doc);
                let config = recipe("pdflatex", Some(backend), optimized);
                let (ok, report) = project.build(&config).unwrap();
                assert!(ok, "{backend} {optimized}\n{}", report.log);
                let has_list = project.cache.output().with_extension("bbl").is_file();
                assert_eq!(has_list, bibliography.is_some(), "{backend} {optimized}");
            }
        }
    }
    for (doc, program) in [
        (plain, "auto: pdflatex"),
        (unicode, "auto: lualatex"),
        (index, "auto: pdflatex + makeindex"),
        (CLASSIC, "auto: pdflatex + bibtex"),
        (MODERN, "auto: pdflatex + biber"),
    ] {
        let project = Project::new("main.tex", doc);
        let mut config = Config {
            active_recipe: crate::recipes::AUTO_RECIPE.into(),
            ..Default::default()
        };
        crate::compiler::detect::settle(&mut config, &project.cache.source);
        assert_eq!(config.active_recipe, program);
        let (ok, report) = project.build(&config).unwrap();
        assert!(ok, "{program}\n{}", report.log);
        let log = project.artifact("log");
        assert!(!log.contains("undefined references"), "{program}\n{log}");
    }
}
