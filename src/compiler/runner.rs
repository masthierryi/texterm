use crate::config::{CompileStep, Config};
use std::{fs, sync::Arc};
use std::{
    io::{self, BufRead, BufReader},
    process::{Command, Stdio},
    sync::mpsc::{self, Receiver},
};
pub enum Progress {
    Step(usize, usize, String),
    Skipped(usize, usize, String),
    Line(String),
    Done(io::Result<bool>),
}
fn expand(arg: &str, path: &Path) -> String {
    arg.replace(
        "%DOC_NO_EXT%",
        &path.file_stem().unwrap_or_default().to_string_lossy(),
    )
    .replace(
        "%DOC%",
        &path.file_name().unwrap_or_default().to_string_lossy(),
    )
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Run {
    Draft,
    Full,
}

#[derive(Clone)]
pub struct Cache {
    directory: Arc<tempfile::TempDir>,
    source: PathBuf,
    mode: Run,
}

pub fn viewer_path(source: &Path, cache: Option<&Cache>) -> PathBuf {
    cache
        .and_then(|cache| cache.pdf(source))
        .unwrap_or_else(|| source.with_extension("pdf"))
}

fn build_directory(source: &Path) -> io::Result<PathBuf> {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut hash = DefaultHasher::new();
    crate::project::normalize(&std::path::absolute(source)?).hash(&mut hash);
    Ok(dirs::data_local_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("texterm")
        .join("build")
        .join(format!("{:016x}", hash.finish())))
}

pub fn clean_build(main: &Path, root: Option<&Path>) -> io::Result<()> {
    let cache = build_directory(main)?;
    if cache.try_exists()? {
        fs::remove_dir_all(cache)?;
    }
    let parent = main
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    for dir in std::iter::once(parent).chain(root.filter(|p| *p != parent)) {
        if !dir.is_dir() {
            continue;
        }
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            if !entry.file_type()?.is_file() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
            if [
                ".aux",
                ".log",
                ".toc",
                ".out",
                ".lof",
                ".lot",
                ".bbl",
                ".bcf",
                ".blg",
                ".fls",
                ".fdb_latexmk",
                ".synctex.gz",
                ".nav",
                ".snm",
                ".vrb",
            ]
            .iter()
            .any(|suffix| name.ends_with(suffix))
            {
                fs::remove_file(entry.path())?;
            }
        }
    }
    Ok(())
}

impl Cache {
    pub fn synctex(&self, source: &Path) -> Option<PathBuf> {
        (self.source == source).then(|| self.output().with_extension("synctex.gz"))
    }
    pub fn new(source: PathBuf, mode: Run) -> io::Result<Self> {
        let directory = build_directory(&source)?;
        fs::create_dir_all(&directory)?;
        Ok(Self {
            directory: Arc::new(tempfile::tempdir_in(directory)?),
            source,
            mode,
        })
    }

    pub fn pdf(&self, source: &Path) -> Option<PathBuf> {
        (self.source == source && self.mode == Run::Draft)
            .then(|| self.output().with_extension("pdf"))
    }

    fn output(&self) -> PathBuf {
        self.directory
            .path()
            .join(self.source.file_name().unwrap_or_default())
    }

    pub fn clear(self) -> io::Result<()> {
        // An in-flight worker retains ownership until its last file is closed.
        if let Some(directory) = Arc::into_inner(self.directory) {
            directory.close()?;
        }
        Ok(())
    }

    fn draft_file(&self) -> io::Result<PathBuf> {
        let mut bytes = fs::read(&self.source)?;
        let mut offset = if bytes.starts_with(b"\xef\xbb\xbf") {
            3
        } else {
            0
        };
        if bytes[offset..].starts_with(b"%&") {
            offset += bytes[offset..]
                .iter()
                .position(|&b| b == b'\n')
                .map_or(0, |p| p + 1);
        }
        // Keep log line numbers identical to the original document.
        bytes.splice(
            offset..offset,
            br"\PassOptionsToPackage{draft}{graphicx}".iter().copied(),
        );
        let target = self.output();
        fs::write(&target, bytes)?;
        Ok(target)
    }
}

fn program(step: &CompileStep) -> String {
    Path::new(&step.program)
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase()
}
fn engine(step: &CompileStep) -> bool {
    matches!(
        program(step).as_str(),
        "lualatex" | "xelatex" | "pdflatex" | "latex"
    )
}

fn rerun_needed(log: &Path) -> bool {
    let Ok(log) = fs::read(log) else { return true };
    let text = String::from_utf8_lossy(&log).to_ascii_lowercase();
    !text.contains("output written on")
        || [
            "rerun to get",
            "rerun latex",
            "re-run latex",
            "please rerun",
            "please (re)run",
            "labels may have changed",
            "undefined references",
            "undefined citations",
            "rerunfilecheck warning",
        ]
        .iter()
        .any(|marker| text.contains(marker))
}

fn skip_step(step: &CompileStep, last_engine: Option<&CompileStep>, output: &Path) -> bool {
    let Some(last) = last_engine else {
        return false;
    };
    if program(step) == "biber" && step.args.iter().any(|a| a == "%DOC_NO_EXT%") {
        return !output.with_extension("bcf").is_file();
    }
    last == step && !rerun_needed(&output.with_extension("log"))
}

pub fn run(ctx: &egui::Context, config: &Config, cache: Cache) -> Receiver<Progress> {
    let mut recipe = config.selected_recipe().clone();
    let draft = cache.mode == Run::Draft;
    if draft {
        // A draft is a single graphics-free engine pass, independent of postprocessors.
        let mut step = crate::config::recipe_presets().remove(0).steps.remove(0);
        if let Some(selected) = recipe.steps.iter().find(|s| engine(s)) {
            step.program = selected.program.clone();
        }
        recipe.steps = vec![step];
    }
    let (send, result) = mpsc::channel();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let emit = |event| {
            let _ = send.send(event);
            ctx.request_repaint();
        };
        let execute = || -> io::Result<bool> {
            let path = &cache.source;
            // Leave arbitrary tools and explicit output paths under recipe control.
            let isolated = recipe.steps.iter().all(|s| {
                (engine(s) || program(s) == "biber")
                    && !s.args.iter().any(|a| {
                        a.contains("output-directory")
                            || a.contains("aux-directory")
                            || a.contains("jobname")
                    })
            });
            let output = if isolated {
                cache.output()
            } else {
                path.clone()
            };
            let input = if draft {
                cache.draft_file()?
            } else {
                path.clone()
            };
            let mut last_engine = None;
            for (index, step) in recipe.steps.iter().enumerate() {
                if isolated && skip_step(step, last_engine, &output) {
                    emit(Progress::Skipped(
                        index + 1,
                        recipe.steps.len(),
                        step.program.clone(),
                    ));
                    continue;
                }
                emit(Progress::Step(
                    index + 1,
                    recipe.steps.len(),
                    step.program.clone(),
                ));
                // Arguments have already been tokenized. Expand each placeholder only
                // after splitting so filenames containing spaces stay in one argument.
                let mut command = Command::new(&step.program);
                if let Some(dir) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
                    command.current_dir(dir);
                }
                if isolated {
                    let directory = cache.directory.path().to_string_lossy();
                    if engine(step) {
                        command.arg(format!("-output-directory={directory}"));
                    } else {
                        command
                            .arg(format!("--input-directory={directory}"))
                            .arg(format!("--output-directory={directory}"));
                    }
                }
                last_engine = engine(step).then_some(step);
                if engine(step) && !step.args.iter().any(|arg| arg.contains("synctex")) {
                    command.arg("-synctex=1");
                }
                for arg in &step.args {
                    if draft && arg == "%DOC%" {
                        command.arg(&input);
                    } else {
                        command.arg(expand(arg, path));
                    }
                }
                #[cfg(windows)]
                {
                    use std::os::windows::process::CommandExt;
                    command.creation_flags(0x08000000);
                }
                let mut child = command
                    .stdin(Stdio::null())
                    .stdout(Stdio::piped())
                    .stderr(Stdio::piped())
                    .spawn()?;
                let stdout = child.stdout.take().unwrap();
                let stderr = child.stderr.take().unwrap();
                std::thread::scope(|scope| {
                    let read = |input: &mut dyn io::Read| {
                        for bytes in BufReader::new(input).split(b'\n').map_while(Result::ok) {
                            emit(Progress::Line(
                                String::from_utf8_lossy(&bytes)
                                    .trim_end_matches('\r')
                                    .to_owned(),
                            ));
                        }
                    };
                    scope.spawn(move || read(&mut { stdout }));
                    read(&mut { stderr });
                });
                if !child.wait()?.success() {
                    return Ok(false);
                }
            }
            if isolated && !draft && output.with_extension("pdf").is_file() {
                crate::config::write_file(&path.with_extension("pdf"), |target| {
                    io::copy(&mut fs::File::open(output.with_extension("pdf"))?, target)?;
                    Ok(())
                })?;
            }
            Ok(true)
        };
        emit(Progress::Done(execute()));
    });
    result
}
#[test]
fn placeholders_preserve_spaces() {
    assert_eq!(
        expand("%DOC% %DOC_NO_EXT%", Path::new("src/a b.tex")),
        "a b.tex a b"
    );
}
use regex::Regex;
use std::{
    path::{Path, PathBuf},
    sync::LazyLock,
};
#[derive(Clone, Debug)]
pub struct Diagnostic {
    pub path: Option<PathBuf>,
    pub line: usize,
    pub column: usize,
    pub warning: bool,
    pub message: String,
    pub compiler: bool,
    pub length: usize,
}
static LOCATION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(?:(error|warning):\s*)?(.+?\.(?:tex|sty|cls|bib)):(\d+):(?:(\d+):)?\s*(.*)")
        .unwrap()
});
static LINE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?:on input line |^l\.|at lines? )(\d+)").unwrap());
pub fn parse(path: &Path, text: &str) -> Vec<Diagnostic> {
    let mut result = Vec::new();
    let mut pending = None;
    for line in text.lines().map(str::trim) {
        let lower = line.to_lowercase();
        let mut file = path.to_owned();
        let mut column = 1;
        let (number, message) = if let Some(c) = LOCATION.captures(line) {
            file = path
                .parent()
                .unwrap_or(Path::new("."))
                .join(c[2].trim_start_matches("./"));
            column = c.get(4).and_then(|m| m.as_str().parse().ok()).unwrap_or(1);
            (c[3].parse().unwrap_or(1), c[5].to_owned())
        } else if let Some(msg) = line.strip_prefix("! ") {
            pending = Some(msg.to_owned());
            continue;
        } else if line.starts_with("l.")
            || lower.contains("warning:")
            || lower.starts_with("error:")
            || lower.contains("full \\")
        {
            let n = LINE
                .captures(line)
                .and_then(|c| c[1].parse().ok())
                .unwrap_or(1);
            (
                n,
                if line.starts_with("l.") {
                    pending.take().unwrap_or_else(|| line.into())
                } else {
                    line.into()
                },
            )
        } else {
            continue;
        };
        result.push(Diagnostic {
            path: Some(file),
            line: number.max(1),
            column: column.max(1),
            message,
            warning: lower.contains("warning") || lower.contains("full \\"),
            compiler: true,
            length: 1,
        });
    }
    if let Some(message) = pending {
        result.push(Diagnostic {
            path: Some(path.to_owned()),
            line: 1,
            column: 1,
            message,
            warning: false,
            compiler: true,
            length: 1,
        });
    }
    result
}
#[test]
fn file_and_log_positions() {
    let d = parse(
        Path::new("main.tex"),
        "error: main.tex:7:3: Missing token\n! Undefined command\nl.21 \\bad\nLaTeX Warning: Reference on input line 15.",
    );
    assert_eq!((d[0].line, d[0].column), (7, 3));
    assert_eq!(d[1].line, 21);
    assert!(d[2].warning);
}

#[test]
fn failed_recipe_halts_and_reports_progress() {
    use crate::config::{CompileStep, Config};
    let tmp = tempfile::tempdir().unwrap();
    let mut c = Config::default();
    let step = CompileStep {
        program: "rustc".into(),
        args: vec!["--version".into()],
    };
    c.recipes[0].steps = vec![
        step.clone(),
        CompileStep {
            program: "texterm-missing-test-program".into(),
            args: vec![],
        },
        step,
    ];
    let result = run(
        &egui::Context::default(),
        &c,
        Cache::new(tmp.path().join("test.tex"), Run::Full).unwrap(),
    );
    let mut steps = Vec::new();
    let mut logged = false;
    loop {
        match result
            .recv_timeout(std::time::Duration::from_secs(20))
            .unwrap()
        {
            Progress::Step(i, _, _) => steps.push(i),
            Progress::Skipped(..) => panic!("Unexpected skipped command"),
            Progress::Line(line) => logged |= line.contains("rustc"),
            Progress::Done(outcome) => {
                assert!(outcome.is_err());
                break;
            }
        }
    }
    assert!(logged);
    assert_eq!(steps, [1, 2]);
}

#[test]
fn draft_injection_keeps_source_and_line_numbers_intact() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("a b.tex");
    let text = "\u{feff}%&lualatex\r\n\\documentclass{article}\n\\begin{document}";
    fs::write(&path, text).unwrap();
    let cache = Cache::new(path.clone(), Run::Draft).unwrap();
    let draft = cache.draft_file().unwrap();
    assert_ne!(path, draft);
    assert_eq!(fs::read_to_string(&path).unwrap(), text);
    let rendered = fs::read_to_string(&draft).unwrap();
    assert_eq!(rendered.lines().count(), text.lines().count());
    assert!(
        rendered
            .lines()
            .nth(1)
            .unwrap()
            .starts_with(r"\PassOptionsToPackage{draft}{graphicx}\documentclass")
    );
    cache.clear().unwrap();
    assert!(!draft.exists() && path.exists());
}
#[test]
fn smart_passes_require_current_build_evidence() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("main.tex");
    let recipes = crate::config::recipe_presets();
    let steps = &recipes[1].steps;
    assert!(skip_step(&steps[1], Some(&steps[0]), &path));
    fs::write(path.with_extension("bcf"), "control").unwrap();
    assert!(!skip_step(&steps[1], Some(&steps[0]), &path));
    assert!(!skip_step(&steps[2], Some(&steps[0]), &path));
    fs::write(path.with_extension("log"), "Output written on main.pdf").unwrap();
    assert!(skip_step(&steps[3], Some(&steps[2]), &path));
    assert!(!skip_step(&steps[2], None, &path));
    fs::write(
        path.with_extension("log"),
        "Rerun to get cross-references right.\nOutput written on main.pdf",
    )
    .unwrap();
    assert!(!skip_step(&steps[3], Some(&steps[2]), &path));
}

#[test]
fn quoted_recipe_keeps_expanded_filenames_in_one_argument() {
    let recipes = crate::config::parse_recipes(
        r#"[recipes]
"Test" = ["lualatex '-jobname=My Book' %DOC%","biber %DOC_NO_EXT%"]
"#,
    )
    .unwrap();
    let steps = &recipes[0].steps;
    assert_eq!(steps[0].args, ["-jobname=My Book", "%DOC%"]);
    let source = Path::new("project/My Book.tex");
    assert_eq!(expand(&steps[0].args[1], source), "My Book.tex");
    assert_eq!(expand(&steps[1].args[0], source), "My Book");
}

#[test]
fn cleanup_removes_only_build_artifacts_and_the_active_cache() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let sub = root.join("book");
    fs::create_dir(&sub).unwrap();
    let main = sub.join("main.tex");
    fs::write(&main, "text").unwrap();
    let cache = Cache::new(main.clone(), Run::Full).unwrap();
    let bucket = build_directory(&main).unwrap();
    fs::write(bucket.join("old.log"), "").unwrap();
    cache.clear().unwrap();
    for file in [
        "main.pdf",
        "main.synctex.gz",
        "chap.AUX",
        "main.vrb",
        "other.log.bak",
    ] {
        fs::write(sub.join(file), "").unwrap();
    }
    fs::write(root.join("old.fdb_latexmk"), "").unwrap();
    clean_build(&main, Some(root)).unwrap();
    assert!(!bucket.exists());
    assert!(!root.join("old.fdb_latexmk").exists());
    for file in ["main.synctex.gz", "chap.AUX", "main.vrb"] {
        assert!(!sub.join(file).exists());
    }
    for file in ["main.tex", "main.pdf", "other.log.bak"] {
        assert!(sub.join(file).is_file());
    }
}
