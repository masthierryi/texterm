//! Runs TeX until the document is ready.
//!
//! The idea: to compile outside the folder of the project, in one folder for each
//! document, and only copy the PDF back. The number of passes is not fixed: it runs again
//! while TeX asks, and the bibliography only when what it reads changed. Stopping takes
//! down the whole group of processes, because TeX calls others.
//!
//! In: the document, the recipe and the settings. Out: a channel of `Progress`, from the
//! first line of the log to the final pair.
use super::build_state::{self, Publication, Sidecar};
use super::diagnostics;
use crate::editor::linter::Diagnostic;
use crate::files::{folders::project_hash, sha256_hex};
use crate::format::Format;
use crate::i18n::{tr, tr_message};
use crate::{
    config::Config,
    modules::Module,
    recipes::{CompileStep, RecipeOption},
};
mod bibliography;
pub mod distribution;
use distribution::{Packages, Tools};
pub use preamble::clear_rejected;
use std::{
    fs,
    io::{self, BufRead, BufReader},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::mpsc::{self, Receiver},
};

pub enum Progress {
    Step(usize, usize, String),
    Skipped(usize, usize, String),
    Line(String),
    /// A package on its way, and its bytes.
    Download(String, u64),
    /// Packages the document needs and retex may not download yet.
    Missing(Vec<String>),
    Diagnostics(Vec<Diagnostic>),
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
pub enum BuildMode {
    Draft,
    Full,
    CleanAux,
}

#[derive(Clone)]
pub struct Cache {
    tools: Tools,
    directory: PathBuf,
    pub root: Option<PathBuf>,
    source: PathBuf,
    mode: BuildMode,
    /// Somebody agreed to download what this compilation needs.
    pub downloads: bool,
    /// An open Typst that compiles what was saved at this moment.
    pub live: Option<(typst_live::Live, std::time::Instant)>,
}

pub fn build_directory(source: &Path) -> io::Result<PathBuf> {
    Ok(build_root().join(project_hash(source)?))
}

fn build_root() -> PathBuf {
    crate::files::folders::cache_dir().join("build")
}

use std::time::{Duration, SystemTime};

static CACHE_ACCESS: std::sync::RwLock<()> = std::sync::RwLock::new(());
const RETENTION: Duration = Duration::from_secs(50 * 86400);
const CACHE_LIMIT: u64 = 600 * 1024 * 1024;

fn measure(path: &Path) -> io::Result<(SystemTime, u64)> {
    let meta = fs::symlink_metadata(path)?;
    let mut latest = meta.modified()?;
    let mut size = 0;
    if meta.is_dir() {
        for entry in fs::read_dir(path)? {
            let (modified, bytes) = measure(&entry?.path())?;
            latest = latest.max(modified);
            size += bytes;
        }
    } else if meta.is_file() {
        size = meta.len();
    }
    Ok((latest, size))
}

pub fn cache_usage() -> io::Result<u64> {
    let root = build_root();
    if !root.try_exists()? {
        return Ok(0);
    }
    Ok(measure(&root)?.1)
}

fn projects(root: &Path) -> io::Result<Vec<PathBuf>> {
    let mut paths = Vec::new();
    if root.try_exists()? && fs::symlink_metadata(root)?.is_dir() {
        for entry in fs::read_dir(root)? {
            let entry = entry?;
            let name = entry.file_name();
            let bytes = name.as_encoded_bytes();
            if bytes.len() == 24
                && bytes.iter().all(u8::is_ascii_hexdigit)
                && entry.file_type()?.is_dir()
            {
                paths.push(entry.path());
            }
        }
    }
    Ok(paths)
}

fn remove_project(path: &Path) -> io::Result<()> {
    let lock = path.join("build.lock");
    let _guard = if lock.try_exists()? {
        let file = fs::OpenOptions::new().write(true).open(lock)?;
        file.try_lock().map_err(io::Error::other)?;
        Some(file)
    } else {
        None
    };
    fs::remove_dir_all(path)
}

pub fn clear_build_caches() -> io::Result<()> {
    let _access = CACHE_ACCESS
        .try_write()
        .map_err(|_| io::Error::other(crate::i18n::Strings::default().cache_busy))?;
    for path in projects(&build_root())? {
        remove_project(&path)?;
    }
    clear_rejected();
    Ok(())
}

fn prune(root: &Path, now: SystemTime, limit: u64) -> io::Result<()> {
    let mut entries = Vec::new();
    let mut total = 0;
    for path in projects(root)? {
        if let Ok((modified, bytes)) = measure(&path) {
            total += bytes;
            entries.push((modified, bytes, path));
        }
    }
    entries.sort_unstable_by_key(|entry| entry.0);
    for (modified, bytes, path) in entries {
        let expired = now
            .duration_since(modified)
            .is_ok_and(|age| age > RETENTION);
        if !expired && total <= limit {
            break;
        }
        if remove_project(&path).is_ok() {
            total -= bytes;
        }
    }
    Ok(())
}

pub fn prune_build_cache() {
    let _access = CACHE_ACCESS.write().unwrap();
    let _ = prune(&build_root(), SystemTime::now(), CACHE_LIMIT);
}

pub fn clean_build(main: &Path, root: Option<&Path>) -> io::Result<()> {
    let _access = CACHE_ACCESS
        .try_read()
        .map_err(|_| io::Error::other(crate::i18n::Strings::default().cache_busy))?;
    clear_rejected();
    let cache = build_directory(main)?;
    if cache.try_exists()? {
        fs::remove_dir_all(cache)?;
    }
    if Format::of(main) != Format::Latex {
        // Only TeX leaves files beside the document: a `.log` there is not ours.
        return Ok(());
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
    pub fn restrict_host(&mut self) {
        self.tools.hosted = true;
    }

    pub fn synctex(&self, source: &Path) -> Option<PathBuf> {
        (self.source == source).then(|| self.output().with_extension("viewer.synctex.gz"))
    }
    pub fn new(source: PathBuf, mode: BuildMode) -> io::Result<Self> {
        let source = std::path::absolute(source)?;
        let directory = build_directory(&source)?;
        Ok(Self {
            tools: Tools::default(),
            directory,
            root: None,
            source,
            mode,
            downloads: false,
            live: None,
        })
    }

    fn output(&self) -> PathBuf {
        self.directory
            .join(self.source.file_name().unwrap_or_default())
    }
}
/// Partial protection, only between trusted collaborators. A fixed recipe avoids
/// inheriting the shell escape of the local TikZ, commands of its own or ready formats.
/// Tectonic has another command line and never takes the place of this recipe.
///
/// On Windows, TeX Live 2026 accepted the strict file rules with the font cache of Lua
/// writable, as usual; a read-only cache breaks the start of luaotfload. LuaHBTeX still
/// read a file of the folder above with io.open and shell_escape=0: neither kpathsea nor
/// the rule of the engine holds Lua.
fn host_command(source: &Path) -> io::Result<Command> {
    let mut cmd = Tools::default().command("latexmk");
    let name = source
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or(io::ErrorKind::InvalidInput)?;
    if name.starts_with('-')
        || name.contains([
            '"', '%', '$', '&', '|', '<', '>', '\n', '\r', '\'', ';', '\x60',
        ])
    {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    cmd.current_dir(source.parent().ok_or(io::ErrorKind::InvalidInput)?)
        .env("openin_any", "p")
        .env("openout_any", "p")
        .env("shell_escape", "f")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    crate::network::confine(&mut cmd);
    cmd.args([
        // A latexmkrc is a Perl program: the one of the project never runs here.
        "-norc",
        "-pdf",
        "-no-shell-escape",
        "-interaction=nonstopmode",
        "-halt-on-error",
        "-synctex=1",
        "-outdir=texterm-out",
        name,
    ]);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    Ok(cmd)
}

// The output of the compiler stays at home. Only a fixed message crosses.
pub fn host_missing_input(error: &io::Error) -> bool {
    error.kind() == io::ErrorKind::NotFound
        && error.get_ref().is_some_and(|e| e.is::<MissingInput>())
}

#[derive(Debug)]
struct MissingInput;

impl std::fmt::Display for MissingInput {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("A file of the document was not found")
    }
}
impl std::error::Error for MissingInput {}

fn host_recipe_error(output: &Path) -> io::Error {
    use std::io::Read;
    let mut log = Vec::new();
    if let Ok(file) = fs::File::open(output.with_extension("log"))
        && file.take(1024 * 1024).read_to_end(&mut log).is_ok()
        && String::from_utf8_lossy(&log).lines().any(|line| {
            line.contains("I can't find file")
                || line.contains("File ") && line.contains("not found")
        })
    {
        return io::Error::new(io::ErrorKind::NotFound, MissingInput);
    }
    io::Error::other("host recipe failed")
}

pub fn host_compile(
    source: &Path,
    timeout: std::time::Duration,
    cap: u64,
) -> io::Result<(Vec<u8>, Vec<u8>)> {
    let mut command = host_command(source)?;
    let dir = source.parent().unwrap().join("texterm-out");
    fs::create_dir(&dir)?;
    let output = dir.join(source.file_name().unwrap());
    let started = std::time::Instant::now();
    #[cfg(unix)]
    let mut child = command.spawn()?;
    #[cfg(windows)]
    let (mut child, job) = process_tree::spawn(&mut command)?;
    let result = loop {
        let error = match child.try_wait() {
            Ok(Some(status)) if status.success() => break Ok(()),
            Ok(Some(_)) => break Err(host_recipe_error(&output)),
            Err(e) => e,
            Ok(None) if started.elapsed() >= timeout => io::ErrorKind::TimedOut.into(),
            Ok(None)
                if [
                    "pdf",
                    "synctex.gz",
                    "synctex(busy)",
                    "synctex.gz(busy)",
                    "log",
                ]
                .iter()
                .any(|ext| {
                    output
                        .with_extension(ext)
                        .metadata()
                        .is_ok_and(|m| m.len() > cap)
                }) =>
            {
                io::ErrorKind::FileTooLarge.into()
            }
            Ok(None) => {
                std::thread::sleep(std::time::Duration::from_millis(25));
                continue;
            }
        };
        #[cfg(windows)]
        if !process_tree::terminate(&job) {
            kill_process_tree(&mut child);
        }
        #[cfg(unix)]
        kill_process_tree(&mut child);
        let _ = child.wait();
        break Err(error);
    };
    for ext in ["synctex(busy)", "synctex.gz(busy)"] {
        let _ = fs::remove_file(output.with_extension(ext));
    }
    result?;
    build_state::host_pair(&output, cap)
}

#[test]
#[ignore = "requires TeX Live"]
fn engine_matrix_renamed_main_missing_input() -> io::Result<()> {
    let dir = tempfile::tempdir()?;
    let main = dir.path().join("maain.tex");
    fs::write(
        &main,
        r"\documentclass{article}\begin{document}\input{sec_crlf}\end{document}",
    )?;
    let err = host_compile(&main, std::time::Duration::from_secs(45), 1 << 24).unwrap_err();
    assert!(dir.path().join("texterm-out").is_dir());
    assert!(host_missing_input(&err), "{err}");
    Ok(())
}

#[test]
fn host_policy_never_enables_shell_escape() {
    let cmd = host_command(Path::new("project/main.tex")).unwrap();
    let args: Vec<_> = cmd.get_args().collect();
    assert!(args.iter().any(|a| *a == "-norc"));
    assert!(args.iter().any(|a| *a == "-no-shell-escape"));
    for name in ["openin_any", "openout_any"] {
        assert!(
            cmd.get_envs()
                .any(|(k, v)| k == name && v == Some("p".as_ref()))
        );
    }
}

#[test]
#[ignore = "requires TeX Live"]
fn engine_matrix_host_strict_subpaths_outdir_and_norc() -> io::Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let main = root.join("main.tex");
    fs::create_dir(root.join("chapters"))?;
    fs::write(root.join("chapters/sub.tex"), "Subpath")?;
    fs::write(
        root.join("latexmkrc"),
        r#"open(my $fh, '>', 'read-rc.txt') or die; print $fh "ok"; close $fh;"#,
    )?;
    fs::write(
        &main,
        r"\documentclass{article}\begin{document}\input{chapters/sub}\end{document}",
    )?;
    let (pdf, map) = host_compile(&main, std::time::Duration::from_secs(45), 1 << 24)?;
    assert!(pdf.starts_with(b"%PDF") && !map.is_empty());
    assert!(!root.join("read-rc.txt").exists());
    assert!(build_state::host_pair(&root.join("texterm-out/main.tex"), 8).is_err());
    assert!(!root.join("main.pdf").exists());
    Ok(())
}

#[test]
#[ignore = "requires LuaLaTeX"]
fn engine_matrix_host_lua_policy_probe() -> io::Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let sub = root.join("work");
    fs::create_dir(&sub)?;
    fs::write(root.join("probe.txt"), "test")?;
    fs::write(
        sub.join("main.tex"),
        r#"\documentclass{article}
\begin{document}
\directlua{local f=io.open("../probe.txt","r"); texio.write_nl("HOST-PROBE io="..tostring(not (f==nil)).." os.execute="..tostring(os.execute("echo probe")).." shell="..tostring(status.shell_escape))}
Probe\end{document}"#,
    )?;
    let out = Command::new("lualatex")
        .current_dir(sub)
        .env("openin_any", "p")
        .env("openout_any", "p")
        .args([
            "-no-shell-escape",
            "-halt-on-error",
            "-interaction=nonstopmode",
            "main.tex",
        ])
        .output()?;
    let log = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{log}");
    println!(
        "{}",
        log.lines().find(|s| s.contains("HOST-PROBE")).unwrap()
    );
    Ok(())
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

fn rerun_needed(log: &str) -> bool {
    let text = log.to_ascii_lowercase();
    [
        "label(s) may have changed",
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

fn file_hash(path: &Path) -> io::Result<Option<String>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(sha256_hex(&bytes))),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

fn tex_path(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

/// TeX reads the first line up to a space, and a folder such as `C:/Users/John Doe` needs
/// quotes there.
fn first_line_path(path: &Path) -> String {
    let path = tex_path(path);
    if path.contains(' ') {
        format!("\"{path}\"")
    } else {
        path
    }
}

/// MiKTeX also puts the `-fmt` in that first line, where quotes do not help.
fn format_path(path: &Path) -> String {
    let path = path.with_extension("");
    #[cfg(windows)]
    if path.to_string_lossy().contains(' ')
        && let Some(folder) = path.parent().and_then(crate::files::paths::short_path)
        && let Some(name) = path.file_name()
    {
        return tex_path(&folder.join(name));
    }
    tex_path(&path)
}

fn document_arg(arg: &str, source: &Path) -> bool {
    matches!(arg, "%DOC%" | "%DOC_NO_EXT%")
        || Path::new(arg) == source
        || source.file_name().is_some_and(|name| name == arg)
}

fn command(cache: &Cache, program: &str, tikz: bool) -> Command {
    let mut cmd = cache.tools.command(program);
    let parent = cache
        .source
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    cmd.current_dir(parent);
    if cache.tools.hosted {
        cmd.env("openin_any", "p")
            .env("openout_any", "p")
            .env("shell_escape", "f");
    }
    for key in ["TEXINPUTS", "BIBINPUTS", "BSTINPUTS"] {
        let mut paths = std::ffi::OsString::new();
        let wrapper = (tikz && key == "TEXINPUTS").then(|| cache.directory.join("tikz-input"));
        for dir in wrapper
            .iter()
            .map(PathBuf::as_path)
            .chain([parent])
            .chain(cache.root.as_deref())
            // LuaTeX does not look for figures in the output folder.
            .chain(tikz.then_some(cache.directory.as_path()))
        {
            paths.push(tex_path(dir));
            paths.push(if cfg!(windows) { ";" } else { ":" });
        }
        paths.push(std::env::var_os(key).unwrap_or_default());
        cmd.env(key, paths);
    }
    cmd
}

fn dump_command(cache: &Cache, step: &CompileStep, job: &str, input: &Path) -> Command {
    let mut cmd = command(cache, &step.program, false);
    if cache.tools.hosted {
        cmd.arg("-no-shell-escape");
    }
    cmd.args(["-ini", "-interaction=nonstopmode"])
        .arg(format!("-output-directory={}", tex_path(&cache.directory)))
        .arg(format!("-jobname={job}"))
        // INITEX needs the base format of LaTeX right before the input.
        .arg(format!("&{}", program(step)))
        .arg(first_line_path(input));
    cmd
}

#[derive(Default, Clone)]
pub struct Control(std::sync::Arc<std::sync::Mutex<Process>>);

#[cfg(windows)]
pub mod process_tree;

#[derive(Default)]
struct Process {
    dirty_after_cancel: bool,
    finished: bool,
}

impl Control {
    pub fn cancelled(&self) -> bool {
        self.0.lock().unwrap().dirty_after_cancel
    }
    pub fn cancel(&self) -> bool {
        let mut state = self.0.lock().unwrap();
        if state.finished || state.dirty_after_cancel {
            return false;
        }
        state.dirty_after_cancel = true;
        true
    }
}

#[cfg(unix)]
fn signal_group(pid: u32, signal: &str) -> bool {
    #[cfg(target_os = "macos")]
    {
        let sig = match signal {
            "-TERM" => libc::SIGTERM,
            "-KILL" => libc::SIGKILL,
            _ => 0,
        };
        // SAFETY: the child leads its group and was not collected yet.
        unsafe { libc::killpg(pid as libc::pid_t, sig) == 0 }
    }
    #[cfg(not(target_os = "macos"))]
    {
        Command::new("kill")
            .args([signal, "--", &format!("-{pid}")])
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    }
}

pub fn kill_process_tree(child: &mut std::process::Child) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = Command::new("taskkill.exe")
            .args(["/PID", &child.id().to_string(), "/T", "/F"])
            .creation_flags(0x08000000)
            .output();
    }
    #[cfg(unix)]
    {
        let pid = child.id();
        signal_group(pid, "-TERM");
        std::thread::sleep(Duration::from_millis(150));
        if signal_group(pid, "-0") {
            signal_group(pid, "-KILL");
        }
    }
    let _ = child.kill();
}
fn execute(
    mut cmd: Command,
    control: &Control,
    emit: &(impl Fn(Progress) + Sync),
) -> io::Result<(bool, String)> {
    if control.cancelled() {
        return Err(io::ErrorKind::Interrupted.into());
    }
    crate::network::confine(&mut cmd);
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(unix)]
    let spawned = {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0).spawn().map(|child| (child, ()))
    };
    #[cfg(windows)]
    let spawned = process_tree::spawn(&mut cmd);
    let (mut child, _job) = spawned.map_err(|err| {
        io::Error::new(
            err.kind(),
            tr_message(&format!(
                "Cannot run {}. {err}",
                cmd.get_program().to_string_lossy()
            )),
        )
    })?;
    let stdout = child.stdout.take().unwrap();
    let stderr = child.stderr.take().unwrap();
    std::thread::scope(|scope| {
        let mut stdout = stdout;
        let mut stderr = stderr;
        let read = |input: &mut dyn io::Read| {
            let mut text = String::new();
            for bytes in BufReader::new(input).split(b'\n').map_while(Result::ok) {
                let line = String::from_utf8_lossy(&bytes);
                let line = line.trim_end_matches('\r');
                text.push_str(line);
                text.push('\n');
                emit(Progress::Line(line.to_owned()));
            }
            text
        };
        let output = scope.spawn(move || read(&mut stdout));
        let errors = scope.spawn(move || read(&mut stderr));
        // A program in the middle may end before a child of it closes the inherited
        // channels. The PID and the whole tree are ours until both channels end.
        loop {
            if control.cancelled() {
                #[cfg(windows)]
                if !process_tree::terminate(&_job) {
                    kill_process_tree(&mut child);
                }
                #[cfg(unix)]
                kill_process_tree(&mut child);
                child.wait()?;
                return Err(io::ErrorKind::Interrupted.into());
            }
            if output.is_finished()
                && errors.is_finished()
                && let Some(status) = child.try_wait()?
            {
                return Ok((
                    status.success(),
                    output.join().unwrap() + &errors.join().unwrap(),
                ));
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    })
}

fn arguments(
    step: &CompileStep,
    cache: &Cache,
    prefix: &str,
    format: Option<&Path>,
    tikz: bool,
) -> Command {
    let tool = program(step);
    let tex = engine(step);
    let mut cmd = command(cache, &step.program, tex && tikz);
    let directory = cache.directory.to_string_lossy();
    let stem = expand("%DOC_NO_EXT%", &cache.source);
    if tool == "tectonic" {
        cmd.args(["-X", "compile"])
            .arg(expand("%DOC%", &cache.source))
            .arg("-o")
            .arg(&cache.directory)
            .arg("--synctex");
        let mut skip_value = false;
        for arg in &step.args {
            if skip_value {
                skip_value = false;
            } else if matches!(arg.as_str(), "-o" | "--outdir") {
                skip_value = true;
            } else if !document_arg(arg, &cache.source)
                && !arg.starts_with("--outdir=")
                && !matches!(arg.as_str(), "-X" | "compile" | "--synctex")
            {
                cmd.arg(expand(arg, &cache.source));
            }
        }
        return cmd;
    }
    if tex || tool == "latexmk" {
        if cache.tools.hosted {
            if tool == "latexmk" {
                cmd.arg("-norc");
            }
            cmd.arg("-no-shell-escape");
        }
        if tool == "latexmk"
            && !step.args.iter().any(|arg| {
                matches!(
                    arg.trim_start_matches('-'),
                    "pdf"
                        | "pdflua"
                        | "pdfxe"
                        | "pdfdvi"
                        | "pdfps"
                        | "lualatex"
                        | "xelatex"
                        | "dvi"
                        | "ps"
                        | "pdf-"
                )
            })
        {
            cmd.arg("-pdf");
        }
        cmd.arg(format!("-output-directory={directory}"));
        if !step.args.iter().any(|a| a.contains("synctex")) {
            cmd.arg("-synctex=1");
        }
        if tikz {
            cmd.arg("-shell-escape");
        }
        if tex {
            cmd.arg(format!("-jobname={stem}"));
            if let Some(fmt) = format {
                // MiKTeX may ignore a %& line. A written path also works when the hook of
                // TikZ comes before the input on the command line.
                cmd.arg(format!("-fmt={}", format_path(fmt)));
            }
        }
    } else if tool == "biber" {
        cmd.arg(format!("--input-directory={directory}"))
            .arg(format!("--output-directory={directory}"));
    } else if tool == "bibtex" {
        // BibTeX reads the .aux and writes the .bbl and the .blg in the folder where it
        // runs. BIBINPUTS and BSTINPUTS keep pointing to the project.
        cmd.current_dir(&cache.directory);
    }
    let mut skip_value = false;
    let mut implicit_input = tex || matches!(tool.as_str(), "biber" | "bibtex" | "latexmk");
    let input = if matches!(tool.as_str(), "biber" | "bibtex") {
        "%DOC_NO_EXT%"
    } else {
        "%DOC%"
    };
    for index in 0..=step.args.len() {
        let arg = if let Some(arg) = step.args.get(index) {
            arg.as_str()
        } else if implicit_input {
            input
        } else {
            break;
        };
        if skip_value {
            skip_value = false;
            continue;
        }
        if tex || matches!(tool.as_str(), "biber" | "latexmk") {
            let key = arg.split('=').next().unwrap().trim_start_matches('-');
            if tikz && arg.starts_with('-') && key == "shell-escape" {
                continue;
            }
            if arg.starts_with('-')
                && (matches!(
                    key,
                    "output-directory" | "aux-directory" | "outdir" | "auxdir" | "jobname"
                ) || tool == "biber"
                    && matches!(key, "input-directory" | "output-file" | "logfile")
                    || format.is_some() && key == "fmt")
            {
                skip_value = !arg.contains('=');
                continue;
            }
        }
        implicit_input &= arg.starts_with('-');
        if matches!(tool.as_str(), "bibtex" | "biber") && document_arg(arg, &cache.source) {
            cmd.arg(&stem);
        } else if tex
            && document_arg(arg, &cache.source)
            && (format.is_some() || !prefix.is_empty())
        {
            let file = if format.is_some() {
                tex_path(&cache.directory.join("texterm-body.tex"))
            } else if tikz {
                tex_path(&cache.source)
            } else {
                expand("%DOC%", &cache.source)
            };
            if tikz {
                cmd.arg(format!(r"{prefix}\input{{{file}}}"));
            } else {
                cmd.arg(format!(r#"{prefix}\input{{"{file}"}}"#));
            }
        } else {
            cmd.arg(expand(arg, &cache.source));
        }
    }
    cmd
}

fn tikz_hook(cache: &Cache, step: &CompileStep) -> io::Result<String> {
    let engine = program(step);
    let installer = if cache.tools.installer(&step.program) {
        "--enable-installer "
    } else {
        ""
    };
    let dir = tex_path(&cache.directory);
    fs::create_dir_all(cache.directory.join("tikz"))?;
    // With openout_any=p, an absolute \openout is refused, including the .md5 of TikZ.
    // The relative beginning resolves to the same output folder in both jobs.
    let output = format!(r#"-output-directory="{dir}" "#);
    let hook =
        r"\AddToHook{package/tikz/after}{\usetikzlibrary{external}\tikzexternalize[prefix=tikz/]";
    // The \texsource of TikZ opens the job again by its name. An intermediate file, first
    // in TEXINPUTS, makes the child extract one figure instead of the whole PDF.
    let wrapper = cache.directory.join("tikz-input");
    fs::create_dir_all(&wrapper)?;
    fs::write(
        wrapper.join(cache.source.file_name().unwrap_or_default()),
        format!(r"{hook}}}\input{{{}}}", tex_path(&cache.source)),
    )?;
    Ok(format!(
        r#"{hook}\tikzset{{external/system call={{{engine} {installer}\tikzexternalcheckshellescape -halt-on-error -interaction=batchmode {output}-jobname "\image" "\texsource"}}}}}}"#
    ))
}

fn format_error_summary(text: &str) -> Option<String> {
    let mut lines = text.lines().map(str::trim);
    let error = lines.find(|line| line.starts_with('!'))?;
    let location = lines
        .take_while(|line| !line.starts_with('!'))
        .find(|line| {
            line.strip_prefix("l.")
                .is_some_and(|rest| rest.trim_start().starts_with(|c: char| c.is_ascii_digit()))
        });
    Some(match location {
        Some(line) => format!("{error} {line}"),
        None => error.to_owned(),
    })
}

fn format_failure(log: &Path, output: &str, strings: &crate::i18n::Strings) -> String {
    // A damaged format may fail before the engine opens the log.
    let contents = fs::read(log).unwrap_or_default();
    let bytes = if contents.is_empty() {
        output.as_bytes()
    } else {
        &contents
    };
    let summary = format_error_summary(&String::from_utf8_lossy(bytes))
        .or_else(|| format_error_summary(output))
        .unwrap_or_else(|| strings.format_load.clone());
    let file = if log
        .file_name()
        .is_some_and(|name| name.eq_ignore_ascii_case("fmt_load_error.log"))
    {
        "fmt_load_error_1.log"
    } else {
        "fmt_load_error.log"
    };
    match fs::write(log.with_file_name(file), bytes) {
        Ok(()) => strings.format_load_failed.replace("{file}", file),
        Err(err) => strings
            .format_log_failed
            .replace("{file}", file)
            .replace("{error}", &err.to_string()),
    }
    .replace("{summary}", &summary)
}

fn build_steps<'a>(
    cache: &Cache,
    config: &'a Config,
    strings: &crate::i18n::Strings,
) -> io::Result<&'a [CompileStep]> {
    let steps = &config.selected_recipe().steps;
    let supports_draft = |step: &CompileStep| {
        engine(step) || matches!(program(step).as_str(), "tectonic" | retex::NAME)
    };
    if cache.mode == BuildMode::Full
        || config.draft_resolve_references && steps.iter().any(supports_draft)
    {
        return Ok(steps);
    }
    steps
        .iter()
        .find(|step| supports_draft(step))
        .map(std::slice::from_ref)
        .ok_or_else(|| io::Error::other(strings.draft_engine.clone()))
}

fn draft_prefix(mode: BuildMode, config: &Config) -> String {
    let mut prefix = String::new();
    if mode == BuildMode::Full {
        return prefix;
    }
    if !config.draft_show_images {
        prefix.push_str(r"\PassOptionsToPackage{draft}{graphicx}");
    }
    if !config.draft_show_tikz {
        prefix.push_str(r"\AddToHook{package/tikz/after}{\RequirePackage{environ}\RenewEnviron{tikzpicture}[1][]{\fbox{\texttt{[TikZ figure (draft)]}}}}");
    }
    if !config.draft_show_tables {
        prefix.push_str(r"\AddToHook{begindocument/before}{\AtBeginDocument{\renewenvironment{table}[1][]{\setbox0=\vbox\bgroup}{\egroup\par\medskip\noindent\fbox{\texttt{[Table (draft)]}}\par\medskip}}}");
    }
    if !config.draft_show_listings {
        prefix.push_str(r"\PassOptionsToPackage{draft}{listings}");
    }
    prefix
}

#[cfg(test)]
fn pipeline(cache: &Cache, config: &Config, emit: &(impl Fn(Progress) + Sync)) -> io::Result<bool> {
    controlled(&Control::default(), cache, config, emit)
}
fn controlled(
    control: &Control,
    cache: &Cache,
    config: &Config,
    emit: &(impl Fn(Progress) + Sync),
) -> io::Result<bool> {
    let strings = crate::i18n::Strings::load(&config.language);
    let mut packages = Packages::default();
    let result = build(cache, config, emit, &strings, &mut packages, control);
    if let Some(summary) = packages.summary(&strings) {
        emit(Progress::Line(summary));
    }
    result
}

fn publish(
    cache: &Cache,
    control: &Control,
    sources: &build_state::Sources,
    emit: &(impl Fn(Progress) + Sync),
) -> io::Result<()> {
    let pending = Publication::prepare(&cache.output(), &cache.source, sources, false, false)?;
    // Stopping and publishing do not happen together. Here no process is alive.
    let mut state = control.0.lock().unwrap();
    if state.dirty_after_cancel {
        return Err(io::ErrorKind::Interrupted.into());
    }
    let publication = pending.ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            tr("The compiler left an incomplete PDF"),
        )
    })?;
    if publication.has_no_map && Format::of(&cache.source) == Format::Latex {
        emit(Progress::Line(
            tr("[texterm] The SyncTeX map is incomplete. Jumps use the text of the PDF alone.")
                .into(),
        ));
    }
    if let Some(warning) = publication.commit()? {
        emit(Progress::Line(tr_message(&warning)));
    }
    state.finished = true;
    Ok(())
}

pub fn build_lock(directory: &Path) -> io::Result<fs::File> {
    fs::create_dir_all(directory)?;
    let lock = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(directory.join("build.lock"))?;
    lock.try_lock()
        .map_err(|_| io::Error::other(crate::i18n::Strings::default().cache_busy))?;
    Ok(lock)
}

fn build(
    cache: &Cache,
    config: &Config,
    emit: &(impl Fn(Progress) + Sync),
    strings: &crate::i18n::Strings,
    packages: &mut Packages,
    control: &Control,
) -> io::Result<bool> {
    let _access = CACHE_ACCESS.read().unwrap();
    let clean = cache.mode == BuildMode::CleanAux;
    let mut job = cache.clone();
    if clean {
        job.mode = BuildMode::Full;
    }
    if config.selected_recipe().option == Some(RecipeOption::Draft) {
        job.mode = BuildMode::Draft;
    }
    // The recipes belong to LaTeX: the other formats have one program each.
    let format = Format::of(&cache.source);
    let steps = if format == Format::Latex {
        build_steps(&job, config, strings)?
    } else {
        &[]
    };
    if cache.tools.hosted {
        // Never loads rules of TeX that are in the project, nor auxiliary commands, on
        // behalf of a collaborator.
        if cache
            .source
            .parent()
            .is_some_and(|dir| dir.join("texmf.cnf").exists())
            || cache
                .root
                .as_ref()
                .is_some_and(|dir| dir.join("texmf.cnf").exists())
            || steps.iter().any(|step| {
                !(engine(step)
                    || matches!(
                        program(step).as_str(),
                        "latexmk" | "biber" | "bibtex" | "tectonic" | retex::NAME
                    ))
                    || step.args.iter().any(|arg| {
                        let key = arg.trim_start_matches('-').split('=').next().unwrap();
                        matches!(
                            key,
                            "shell-escape" | "enable-write18" | "r" | "e" | "untrusted-" | "Z"
                        )
                    })
            })
        {
            return Err(io::Error::other(tr(
                "Unsafe settings to compile on the host",
            )));
        }
    }
    job.tools = Tools::resolve(config, steps, control)?;
    job.tools.hosted = cache.tools.hosted;
    let cache = &job;
    let _lock = build_lock(&cache.directory)?;
    let mut sidecar = Sidecar::begin(&cache.directory, clean)?;
    let result = run_steps(cache, config, steps, emit, strings, packages, control);
    // Nothing new starts until the previous one has collected the processes and tidied
    // the folder, with the lock. A common failure keeps the way back from before.
    control.0.lock().unwrap().finished = true;
    if control.cancelled() {
        if let Err(error) = sidecar.cancel() {
            emit(Progress::Line(tr_message(&format!(
                "Warning: cancelled build cleanup: {error}"
            ))));
        }
        return Err(io::ErrorKind::Interrupted.into());
    }
    if matches!(result, Ok(true)) {
        sidecar.commit();
    }
    result
}

fn run_steps(
    cache: &Cache,
    config: &Config,
    steps: &[CompileStep],
    emit: &(impl Fn(Progress) + Sync),
    strings: &crate::i18n::Strings,
    packages: &mut Packages,
    control: &Control,
) -> io::Result<bool> {
    let format = Format::of(&cache.source);
    if format != Format::Latex {
        return markup::build(format, cache, config, emit, control);
    }
    if steps.iter().any(|step| program(step) == retex::NAME) {
        return retex::build(cache, config, emit, control);
    }
    let optimized = config.selected_recipe().option == Some(RecipeOption::Optimized);
    let mut format_used = None;
    let mut rejected_format = None;
    let full = cache.mode == BuildMode::Full;
    let output = cache.output();
    let pdf = output.with_extension("pdf");
    let log = output.with_extension("log");
    let stamp = output.with_extension("biber.hash");
    let mut first = true;
    let mut settled_pass = None;
    let mut issues = Vec::new();
    let mut tool_issues = Vec::new();
    let prefix = draft_prefix(cache.mode, config);
    let inputs = if steps
        .iter()
        .any(|step| engine(step) || matches!(program(step).as_str(), "latexmk" | "tectonic"))
    {
        preamble::prepare_inputs(
            cache,
            full && config.tikz_externalize && config.has(Module::Tikz),
        )?
    } else {
        preamble::Inputs::default()
    };
    let tikz = !cache.tools.hosted && inputs.tikz && steps.iter().any(engine);
    let mut tikz_announced = false;
    let backends = ["biber", "bibtex"].map(|program| CompileStep {
        program: program.into(),
        args: vec!["%DOC_NO_EXT%".into()],
    });
    for (i, mut step) in steps.iter().enumerate() {
        let tex = engine(step);
        let mut tool = program(step);
        if first && (tex || tool == "latexmk") {
            bibliography::prepare(&output, &inputs, tex)?;
            let has_backend = steps
                .iter()
                .any(|step| matches!(program(step).as_str(), "biber" | "bibtex"));
            if tex && has_backend {
                bibliography::hide_project_copy(&output, &inputs, &cache.source)?;
            }
        }
        let is_backend =
            tool == "bibtex" || tool == "biber" && !step.args.iter().any(|arg| arg == "--tool");
        if is_backend {
            // The document decides. A recipe made for another still works.
            let Some(needed) = bibliography::backend(&output)? else {
                emit(Progress::Line(
                    tr("This document has no bibliography to process.").into(),
                ));
                emit(Progress::Skipped(
                    i + 1,
                    steps.len(),
                    format!("{} ({})", step.program, tr("no bibliography")),
                ));
                continue;
            };
            if needed != tool {
                emit(Progress::Line(tr_message(&format!(
                    "This document needs {needed}, not {tool}. Running {needed}."
                ))));
                step = backends.iter().find(|step| step.program == needed).unwrap();
                tool = needed.into();
            }
        }
        if tool == "makeindex" && !output.with_extension("idx").is_file() {
            emit(Progress::Skipped(
                i + 1,
                steps.len(),
                format!("{} ({})", step.program, tr("no index")),
            ));
            continue;
        }
        let biber = is_backend && tool == "biber";
        if is_backend {
            if optimized
                && biber
                && !first
                && let Some(key) = bibliography::fingerprint(cache)?
                && fs::read_to_string(&stamp).is_ok_and(|saved| saved == key)
            {
                emit(Progress::Line(strings.skipped_biber.clone()));
                emit(Progress::Skipped(
                    i + 1,
                    steps.len(),
                    format!("{} ({})", step.program, tr("unchanged inputs")),
                ));
                continue;
            }
            if stamp.try_exists()? {
                fs::remove_file(&stamp)?;
            }
        }
        if optimized && settled_pass == Some(step) && pdf.is_file() {
            emit(Progress::Skipped(
                i + 1,
                steps.len(),
                format!("{} ({})", step.program, tr("references settled")),
            ));
            continue;
        }
        settled_pass = None;
        emit(Progress::Step(i + 1, steps.len(), step.program.clone()));
        let mut prefix = prefix.clone();
        if tikz && tex {
            prefix.push_str(&tikz_hook(cache, step)?);
            if !tikz_announced {
                emit(Progress::Line(strings.tikz_active.clone()));
                tikz_announced = true;
            }
        }
        let managed = tex || matches!(tool.as_str(), "latexmk" | "tectonic");
        if managed && output.with_extension("synctex.gz").try_exists()? {
            fs::remove_file(output.with_extension("synctex.gz"))?;
        }
        if managed {
            build_state::clear_scratch(&pdf)?;
        }
        if managed && log.try_exists()? {
            fs::remove_file(&log)?;
        }
        let format = if full
            && !cache.tools.hosted
            && (optimized || config.precompile_preamble)
            && tex
            && rejected_format.is_none()
        {
            preamble::prepare(cache, step, tikz, emit, strings, packages, control)
        } else {
            None
        };
        let mut run = |fmt: Option<&Path>| -> io::Result<_> {
            let (success, text) =
                execute(arguments(step, cache, &prefix, fmt, tikz), control, emit)?;
            let contents = managed
                .then(|| fs::read(&log).ok())
                .flatten()
                .map(|bytes| String::from_utf8_lossy(&bytes).into_owned());
            if cache.tools.installer(&step.program) {
                packages.collect(&text);
                if let Some(log) = &contents {
                    packages.collect(log);
                }
            }
            Ok((success, text, contents))
        };
        let (mut success, mut text, mut contents) =
            run(format.as_ref().map(|fmt| fmt.path.as_path()))?;
        if let Some(fmt) = &format {
            format_used = fmt
                .path
                .file_stem()
                .map(|stem| stem.to_string_lossy().into_owned());
        }
        if let Some(fmt) = format
            && (!success || !pdf.is_file())
        {
            emit(Progress::Line(format_failure(&log, &text, strings)));
            // A pass that fails may be an error of the document. The format is only
            // discarded if the whole recipe succeeds without it.
            rejected_format = Some(fmt.path.clone());
            drop(fmt);
            build_state::clear_scratch(&pdf)?;
            if output.with_extension("synctex.gz").try_exists()? {
                fs::remove_file(output.with_extension("synctex.gz"))?;
            }
            (success, text, contents) = run(None)?;
        }
        if managed {
            first = false;
            if tex && contents.as_deref().is_some_and(|log| !rerun_needed(log)) {
                settled_pass = Some(step);
            }
            issues = diagnostics::parse(
                &cache.source,
                cache.root.as_deref(),
                contents.as_deref().unwrap_or(&text),
            );
            for issue in &mut issues {
                if issue.path.as_deref() == Some(&output)
                    || issue.path.as_deref() == Some(&cache.directory.join("texterm-body.tex"))
                {
                    issue.path = Some(cache.source.clone());
                }
            }
            if let Some(parent) = cache.source.parent() {
                issues.retain(|d| {
                    d.path
                        .as_deref()
                        .is_some_and(|p| p.starts_with(parent) && crate::project::tex(p))
                });
            }
        } else {
            tool_issues.extend(diagnostics::parse(
                &cache.source,
                cache.root.as_deref(),
                &text,
            ));
        }
        emit(Progress::Diagnostics(
            issues.iter().chain(&tool_issues).cloned().collect(),
        ));
        if !success {
            return Ok(false);
        }
        if biber
            && optimized
            && let Some(key) = bibliography::fingerprint(cache)?
        {
            fs::write(&stamp, key)?;
        }
    }
    if !first {
        if !pdf.is_file() {
            return Err(io::Error::other(strings.missing_pdf.clone()));
        }
        let errors = issues.iter().chain(&tool_issues).any(|d| !d.warning);
        if errors {
            return Ok(false);
        }
        publish(cache, control, &inputs.sources, emit)?;
        if let Some(path) = rejected_format {
            preamble::reject(path);
        } else if let Some(job) = format_used {
            let _ = preamble::remove_superseded(&cache.directory, &job);
        }
    }
    Ok(true)
}

#[cfg(test)]
mod engine_matrix;
pub mod markup;
mod preamble;
pub mod retex;
pub mod typst_live;

#[cfg(any(test, feature = "testing"))]
pub fn run(ctx: &egui::Context, config: &Config, cache: Cache) -> Receiver<Progress> {
    start(ctx, config, cache, Control::default(), false)
}
static ACTIVE: std::sync::Mutex<Vec<std::path::PathBuf>> = std::sync::Mutex::new(Vec::new());
struct Lease(std::path::PathBuf);
impl Lease {
    fn acquire(path: &Path) -> Option<Self> {
        let path = path.canonicalize().unwrap_or_else(|_| path.into());
        let mut active = ACTIVE.lock().unwrap();
        if active.contains(&path) {
            return None;
        }
        active.push(path.clone());
        Some(Self(path))
    }
}
impl Drop for Lease {
    fn drop(&mut self) {
        ACTIVE.lock().unwrap().retain(|p| p != &self.0);
    }
}
#[test]
fn cancelled_cycle_preserves_published_pair_and_formats() {
    let dir = tempfile::tempdir().unwrap();
    let mut cache = Cache::new(dir.path().join("ç ã é 🙂.tex"), BuildMode::Full).unwrap();
    cache.directory = dir.path().join("build");
    fs::create_dir_all(cache.directory.join("chapters")).unwrap();
    let aux = cache.directory.join("chapters/a.aux");
    fs::write(&aux, "ç ã é 🙂\n").unwrap();
    for file in [
        "main.fmt",
        "other.xml",
        "main.log",
        "main.run.xml",
        "main.fdb_latexmk",
        "main.fls",
        "photo.png",
    ] {
        fs::write(cache.directory.join(file), "keep").unwrap();
    }
    let pair = [
        cache.source.with_extension("pdf"),
        cache.output().with_extension("viewer.pdf"),
        cache.synctex(&cache.source).unwrap(),
    ];
    for file in &pair {
        fs::write(file, "good").unwrap();
    }
    build_state::write_test_pair(&cache.output(), "prior").unwrap();
    Publication::prepare(
        &cache.output(),
        &cache.source,
        &build_state::Sources::default(),
        false,
        false,
    )
    .unwrap()
    .unwrap()
    .commit()
    .unwrap();
    let prior = fs::read(cache.directory.join(".sync/pointers.json")).unwrap();
    let bytes = pair.each_ref().map(|path| fs::read(path).unwrap());
    let control = Control::default();
    let mut sidecar = Sidecar::begin(&cache.directory, false).unwrap();
    fs::write(cache.directory.join("keep.tex"), "ç ã é 🙂").unwrap();
    for ext in ["bbl", "bcf"] {
        fs::write(cache.output().with_extension(ext), "broken").unwrap();
    }
    fs::write(&aux, "broken").unwrap();
    for ext in ["pdf", "synctex.gz"] {
        fs::write(cache.output().with_extension(ext), "bad").unwrap();
    }
    assert!(control.cancel());
    assert_eq!(
        publish(&cache, &control, &build_state::Sources::default(), &|_| {})
            .unwrap_err()
            .kind(),
        io::ErrorKind::Interrupted
    );
    sidecar.cancel().unwrap();
    drop(sidecar);
    assert!(!aux.exists());
    for ext in ["bbl", "bcf"] {
        assert!(!cache.output().with_extension(ext).exists());
    }
    assert!(!cache.directory.join("main.fdb_latexmk").exists());
    assert!(!cache.directory.join("main.fls").exists());
    assert_eq!(
        fs::read_to_string(cache.directory.join("keep.tex")).unwrap(),
        "ç ã é 🙂"
    );
    for file in [
        "main.fmt",
        "other.xml",
        "main.log",
        "main.run.xml",
        "photo.png",
    ] {
        assert_eq!(
            fs::read_to_string(cache.directory.join(file)).unwrap(),
            "keep"
        );
    }
    for (file, saved) in pair.into_iter().zip(bytes) {
        assert_eq!(fs::read(file).unwrap(), saved);
    }
    assert_eq!(
        fs::read(cache.directory.join(".sync/pointers.json")).unwrap(),
        prior
    );
}

#[cfg(windows)]
#[test]
fn stop_terminates_wrapper_and_descendant_with_inherited_pipes() {
    use std::os::windows::process::CommandExt;
    let mut cmd = Command::new("cmd.exe");
    cmd.creation_flags(0x08000000).args([
        "/D",
        "/C",
        "powershell.exe",
        "-NoProfile",
        "-NonInteractive",
        "-Command",
        "Write-Output ready; Start-Sleep -Seconds 20",
    ]);
    let control = Control::default();
    let (tx, rx) = mpsc::channel();
    let worker = control.clone();
    let job = std::thread::spawn(move || {
        execute(cmd, &worker, &|event| {
            if matches!(event, Progress::Line(ref line) if line.trim()=="ready") {
                let _ = tx.send(());
            }
        })
    });
    let ready = rx.recv_timeout(std::time::Duration::from_secs(12));
    let start = std::time::Instant::now();
    assert!(control.cancel());
    ready.unwrap();
    assert_eq!(
        job.join().unwrap().unwrap_err().kind(),
        io::ErrorKind::Interrupted
    );
    assert!(start.elapsed() < std::time::Duration::from_secs(10));
}
#[test]
fn cancelled_job_cannot_spawn_another_step() {
    let control = Control::default();
    control.cancel();
    let result = execute(Command::new("missing-tex-engine"), &control, &|_| {});
    assert_eq!(result.unwrap_err().kind(), io::ErrorKind::Interrupted);
}
#[test]
fn duplicate_compilation_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let lease = Lease::acquire(dir.path()).unwrap();
    assert!(Lease::acquire(dir.path()).is_none());
    drop(lease);
    assert!(Lease::acquire(dir.path()).is_some());
}
pub fn start(
    ctx: &egui::Context,
    config: &Config,
    cache: Cache,
    control: Control,
    automatic: bool,
) -> Receiver<Progress> {
    let mut config = config.clone();
    let (send, result) = mpsc::channel();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let emit = |event| {
            let _ = send.send(event);
            ctx.request_repaint();
        };
        let started = std::time::Instant::now();
        let format = Format::of(&cache.source);
        let recipe = if format == Format::Latex {
            super::detect::settle(&mut config, &cache.source);
            format!("recipe={}", config.selected_recipe().name)
        } else {
            format!("format={}", format.name())
        };
        let outcome =
            if let Some(_lease) = Lease::acquire(cache.root.as_deref().unwrap_or(&cache.source)) {
                controlled(&control, &cache, &config, &emit)
            } else {
                Err(io::Error::other(tr("Compilation already running")))
            };
        control.0.lock().unwrap().finished = true;
        let trigger = if automatic { "auto" } else { "manual" };
        let status = if control.cancelled() {
            "cancelled"
        } else if matches!(outcome, Ok(true)) {
            "ok"
        } else {
            "failed"
        };
        let line = format!(
            "{recipe} trigger={trigger} outcome={status} elapsed={:.3}s",
            started.elapsed().as_secs_f64()
        );
        eprintln!("{line}");
        let report = format!(
            "{} {}={} {}={} {}={:.3}s",
            tr_message(&recipe),
            tr("trigger"),
            tr(trigger),
            tr("outcome"),
            tr(status),
            tr("elapsed"),
            started.elapsed().as_secs_f64()
        );
        emit(Progress::Line(report));
        emit(Progress::Done(outcome));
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
#[test]
fn failed_recipe_halts_and_reports_progress() {
    let tmp = tempfile::tempdir().unwrap();
    let mut c = Config::default();
    c.active_recipe = c.recipes[0].name.clone();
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
        Cache {
            tools: Tools::default(),
            directory: tmp.path().to_owned(),
            source: tmp.path().join("test.tex"),
            root: None,
            mode: BuildMode::Full,
            downloads: false,
            live: None,
        },
    );
    let mut steps = Vec::new();
    let mut logged = false;
    loop {
        match result
            .recv_timeout(std::time::Duration::from_secs(20))
            .unwrap()
        {
            Progress::Step(i, _, _) => steps.push(i),
            Progress::Diagnostics(_) | Progress::Download(..) | Progress::Missing(_) => {}
            Progress::Skipped(..) => panic!("Unexpected skipped command"),
            Progress::Line(line) => logged |= line.contains("rustc"),
            Progress::Done(outcome) => {
                let err = outcome.unwrap_err();
                assert_eq!(err.kind(), io::ErrorKind::NotFound);
                assert!(err.to_string().contains("texterm-missing-test-program"));
                break;
            }
        }
    }
    assert!(logged);
    assert_eq!(steps, [1, 2]);
}

#[test]
fn quoted_recipe_keeps_expanded_filenames_in_one_argument() {
    let recipes = crate::recipes::parse_recipes(
        r#"[test]
name = "Test"
steps = ["lualatex '-jobname=My Book' %DOC%", "biber %DOC_NO_EXT%"]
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
    let cache = Cache::new(main.clone(), BuildMode::Full).unwrap();
    let bucket = build_directory(&main).unwrap();
    fs::create_dir_all(&bucket).unwrap();
    fs::write(bucket.join("old.log"), "").unwrap();
    assert_eq!(cache.directory, bucket);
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

#[test]
fn draft_command_and_cache_flags_keep_paths_intact() {
    let cache = Cache {
        tools: Tools::default(),
        directory: "cache dir".into(),
        source: "book/a b.tex".into(),
        root: Some("book".into()),
        mode: BuildMode::Draft,
        downloads: false,
        live: None,
    };
    let mut step = crate::recipes::recipe_presets()[0].steps[0].clone();
    step.args.insert(0, "--output-directory=outside".into());
    let cmd = arguments(
        &step,
        &cache,
        r"\PassOptionsToPackage{draft}{graphicx}",
        None,
        false,
    );
    let args: Vec<_> = cmd.get_args().map(|a| a.to_string_lossy()).collect();
    assert!(args.iter().any(|a| a == "-output-directory=cache dir"));
    assert!(!args.iter().any(|a| a.contains("outside")));
    assert_eq!(
        args.last().unwrap(),
        r#"\PassOptionsToPackage{draft}{graphicx}\input{"a b.tex"}"#
    );
    assert_eq!(cmd.get_current_dir(), Some(Path::new("book")));
}

#[test]
fn format_failure_preserves_the_job_log_before_fallback() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("main.log");
    let saved = dir.path().join("fmt_load_error.log");
    let strings = crate::i18n::Strings::default();
    let original =
        b"\xff\r\n! Undefined control sequence.\r\n<argument>\r\nl.27 \\bad\r\n! Another error\r\n";
    fs::write(&log, original).unwrap();
    let line = format_failure(&log, "! Console error", &strings);
    fs::write(&log, "Normal compilation").unwrap();
    assert_eq!(fs::read(&saved).unwrap(), original);
    assert!(line.contains(r"! Undefined control sequence. l.27 \bad"));
    assert!(line.contains("fmt_load_error.log"));
    assert!(!line.contains("Another error"));

    let output = "! Invalid format\n! Other error\nl.42 \\bad";
    let line = format_failure(&dir.path().join("missing.log"), output, &strings);
    assert_eq!(fs::read_to_string(saved).unwrap(), output);
    assert!(line.contains("! Invalid format"));
    assert!(!line.contains("l.42"));
}

#[test]
fn format_arguments_preload_latex_and_use_the_cached_stem() {
    let cache = Cache {
        tools: Tools::default(),
        directory: "cache dir".into(),
        source: "book/main.tex".into(),
        root: None,
        mode: BuildMode::Full,
        downloads: false,
        live: None,
    };
    let input = cache.directory.join("preamble_abc.tex");
    let mut step = crate::recipes::recipe_presets()[0].steps[0].clone();
    for engine in ["pdflatex", "lualatex", "xelatex"] {
        step.program = format!("TeX Live/{engine}.exe");
        let dump = dump_command(&cache, &step, "preamble_abc", &input);
        let args: Vec<_> = dump.get_args().map(|a| a.to_str().unwrap()).collect();
        assert_eq!(
            args,
            [
                "-ini",
                "-interaction=nonstopmode",
                "-output-directory=cache dir",
                "-jobname=preamble_abc",
                &format!("&{engine}"),
                "\"cache dir/preamble_abc.tex\"",
            ]
        );
        let run = arguments(&step, &cache, "", Some(&input.with_extension("fmt")), false);
        assert!(run.get_args().any(|a| a == "-fmt=cache dir/preamble_abc"));
        assert!(run.get_args().any(|a| a == "-jobname=main"));
    }
}

#[test]
fn nested_tikz_inputs_enable_shell_escape_before_the_document() {
    let dir = tempfile::tempdir().unwrap();
    let cache = Cache {
        tools: Tools::default(),
        directory: dir.path().join("cache"),
        source: dir.path().join("main.tex"),
        root: None,
        mode: BuildMode::Full,
        downloads: false,
        live: None,
    };
    let parts = dir.path().join("parts");
    fs::create_dir(&parts).unwrap();
    fs::write(
        &cache.source,
        r"% \usepackage{tikz}
\include{parts/chapter}",
    )
    .unwrap();
    fs::write(parts.join("chapter.tex"), r"\input{preamble.tex}").unwrap();
    let preamble = parts.join("preamble.tex");
    fs::write(&preamble, r"\input{main}").unwrap();
    assert!(!preamble::prepare_inputs(&cache, true).unwrap().tikz);
    fs::write(
        &preamble,
        r"\input{main}\RequirePackage[options]{amsmath, pgfplots}",
    )
    .unwrap();
    assert!(preamble::prepare_inputs(&cache, true).unwrap().tikz);
    assert!(!preamble::prepare_inputs(&cache, false).unwrap().tikz);
    let mut step = crate::recipes::recipe_presets()[0].steps[0].clone();
    step.args.push("-shell-escape".into());
    let hook = tikz_hook(&cache, &step).unwrap();
    assert!(cache.directory.join("tikz").is_dir());
    assert!(hook.contains("prefix=tikz/"));
    assert!(hook.contains(&format!(r#"lualatex \tikzexternalcheckshellescape -halt-on-error -interaction=batchmode -output-directory="{}" -jobname "\image" "\texsource""#, tex_path(&cache.directory))));
    let cmd = arguments(&step, &cache, &hook, None, true);
    let args: Vec<_> = cmd.get_args().map(|a| a.to_str().unwrap()).collect();
    assert_eq!(args.iter().filter(|a| **a == "-shell-escape").count(), 1);
    assert_eq!(
        *args.last().unwrap(),
        format!(r"{hook}\input{{{}}}", tex_path(&cache.source))
    );
}

#[test]
fn rerun_indicators_and_content_hash() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("main.log");
    assert_eq!(file_hash(&log).unwrap(), None);
    fs::write(&log, "ok").unwrap();
    let before = file_hash(&log).unwrap();
    assert!(!rerun_needed("ok"));
    for marker in [
        "Label(s) may have changed",
        "Rerun to get cross-references right",
        "Rerun LaTeX",
        "undefined references",
    ] {
        fs::write(&log, marker).unwrap();
        assert!(rerun_needed(marker));
        assert_ne!(before, file_hash(&log).unwrap());
    }
}

#[test]
#[ignore = "Requires pdfLaTeX and TikZ"]
fn external_figures_and_formats() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("main.tex");
    let cache = Cache::new(path.clone(), BuildMode::Full).unwrap();
    let mut c = Config::default();
    c.recipes[0].steps[0].program = "pdflatex".into();
    c.precompile_preamble = true;
    fs::write(
        &path,
        r"\documentclass{article}
\begin{document}
Test
\end{document}",
    )
    .unwrap();
    let report = |event| {
        if let Progress::Line(line) = event {
            println!("{line}")
        }
    };
    assert!(pipeline(&cache, &c, &report).unwrap());
    let log = fs::read_to_string(cache.output().with_extension("log")).unwrap();
    assert!(log.contains("preamble_"), "{}", &log[..log.len().min(300)]);
    // A damaged format cannot prevent a common compilation.
    let fmt = fs::read_dir(&cache.directory)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|e| e == "fmt"))
        .unwrap();
    assert!(!fmt.with_extension("tex").exists());
    fs::write(&fmt, b"invalid format").unwrap();
    assert!(pipeline(&cache, &c, &report).unwrap());
    assert!(
        cache
            .directory
            .join("fmt_load_error.log")
            .metadata()
            .unwrap()
            .len()
            > 0
    );
    assert!(pipeline(&cache, &c, &report).unwrap());
    c.tikz_externalize = true;
    fs::write(
        &path,
        r"\documentclass{article}
\usepackage{tikz}
\begin{document}
\begin{tikzpicture}\draw (0,0) -- (1,1);\end{tikzpicture}
\end{document}",
    )
    .unwrap();
    assert!(pipeline(&cache, &c, &report).unwrap());
    let figure = cache.directory.join("tikz/main-figure0.pdf");
    assert!(figure.with_extension("dpth").is_file());
    let modified = figure.metadata().unwrap().modified().unwrap();
    assert!(pipeline(&cache, &c, &report).unwrap());
    assert_eq!(figure.metadata().unwrap().modified().unwrap(), modified);
    assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 2);
    let published = fs::read(path.with_extension("pdf")).unwrap();
    c.tikz_externalize = false;
    c.precompile_preamble = false;
    fs::create_dir(tmp.path().join("sections")).unwrap();
    let child = tmp.path().join("sections/first.tex");
    fs::write(&child, "Line one\n\\undefinedtestmacro\n").unwrap();
    fs::write(
        &path,
        r"\documentclass{article}
\begin{document}
\include{sections/first}
\end{document}",
    )
    .unwrap();
    let errors = std::sync::Mutex::new(Vec::new());
    assert!(
        !pipeline(
            &cache,
            &c,
            &|event| if let Progress::Diagnostics(items) = event {
                *errors.lock().unwrap() = items
            }
        )
        .unwrap()
    );
    let errors = errors.into_inner().unwrap();
    assert!(
        errors
            .iter()
            .any(|d| d.path.as_ref() == Some(&child) && d.line == 2 && !d.warning),
        "{errors:?}"
    );
    assert!(cache.directory.join("sections/first.aux").is_file());
    assert_eq!(fs::read(path.with_extension("pdf")).unwrap(), published);
    clean_build(&path, None).unwrap();
}

#[test]
#[ignore = "Requires LuaLaTeX and TikZ"]
fn lua_reuses_a_format_with_inline_tikz() {
    let tmp = tempfile::tempdir().unwrap();
    let main = tmp.path().join("main.tex");
    fs::write(
        &main,
        r"\documentclass{article}
\usepackage{amsmath}
\usepackage{tikz}
\usepackage{hyperref}
\begin{document}
\begin{tikzpicture}\draw[->] (0,0) -- (1,1);\end{tikzpicture}
\end{document}",
    )
    .unwrap();
    let cache = Cache::new(main.clone(), BuildMode::Full).unwrap();
    let config = Config {
        precompile_preamble: true,
        ..Default::default()
    };
    let build = || {
        assert!(pipeline(&cache, &config, &|_| {}).unwrap());
        let log = fs::read_to_string(cache.output().with_extension("log")).unwrap();
        assert!(log.contains("preamble_"), "{log}");
        assert!(!cache.directory.join("fmt_load_error.log").exists());
        assert!(!cache.directory.join("tikz").exists());
    };
    build();
    let fmt = fs::read_dir(&cache.directory)
        .unwrap()
        .flatten()
        .map(|entry| entry.path())
        .find(|path| path.extension().is_some_and(|ext| ext == "fmt"))
        .unwrap();
    let modified = fmt.metadata().unwrap().modified().unwrap();
    build();
    assert_eq!(fmt.metadata().unwrap().modified().unwrap(), modified);
    clean_build(&main, None).unwrap();
}

#[test]
#[ignore = "Requires LuaLaTeX and TikZ"]
fn lua_externalizes_an_included_preamble() {
    let tmp = tempfile::tempdir().unwrap();
    let main = tmp.path().join("main.tex");
    fs::write(tmp.path().join("preamble.tex"), r"\usepackage{tikz}").unwrap();
    fs::write(
        &main,
        r"\documentclass{article}
\input{preamble}
\begin{document}
Drawing \begin{tikzpicture}\draw (0,0) -- (1,1);\end{tikzpicture}
\end{document}",
    )
    .unwrap();
    let cache = Cache::new(main.clone(), BuildMode::Full).unwrap();
    let config = Config {
        tikz_externalize: true,
        precompile_preamble: true,
        ..Default::default()
    };
    let log = std::sync::Mutex::new(String::new());
    let success = pipeline(&cache, &config, &|event| {
        if let Progress::Line(line) = event {
            log.lock().unwrap().push_str(&line);
        }
    })
    .unwrap();
    let log = log.into_inner().unwrap();
    assert!(success, "{log}");
    assert!(log.contains(&crate::i18n::Strings::default().tikz_active));
    assert!(
        fs::read_to_string(cache.output().with_extension("log"))
            .unwrap()
            .contains("preamble_")
    );
    assert!(
        log.contains("system commands enabled.")
            && !log.contains("restricted system commands enabled."),
        "{log}"
    );
    let figure = cache.directory.join("tikz/main-figure0.pdf");
    assert!(
        figure.is_file() && figure.with_extension("dpth").is_file(),
        "{log}"
    );
    clean_build(&main, None).unwrap();
}

#[test]
#[ignore = "Requires LuaLaTeX and fontspec"]
fn lua_format_with_fontspec() {
    check_format_with_fontspec("lualatex");
}

#[test]
#[ignore = "Requires XeLaTeX and fontspec"]
fn xe_format_with_fontspec() {
    check_format_with_fontspec("xelatex");
}

#[cfg(test)]
fn check_format_with_fontspec(engine: &str) {
    let dir = tempfile::tempdir().unwrap();
    let main = dir.path().join("book.tex");
    fs::write(
        &main,
        r"\documentclass{article}
\usepackage{amsmath}
\usepackage{fontspec}
\begin{document}
\section{Test}\label{test}First.
\newpage
Second, see \ref{test}.
\end{document}",
    )
    .unwrap();
    let cache = Cache::new(main.clone(), BuildMode::Full).unwrap();
    let mut config = Config::default();
    config.recipes[0].steps[0].program = engine.into();
    config.precompile_preamble = true;
    assert!(pipeline(&cache, &config, &|_| {}).unwrap());
    let log = fs::read_to_string(cache.output().with_extension("log")).unwrap();
    assert!(log.contains("preamble_"), "{}", &log[..log.len().min(300)]);
    clean_build(&main, None).unwrap();
}

#[test]
fn draft_only_runs_the_primary_engine() {
    let mut config = Config::default();
    config.active_recipe = config.recipes[1].name.clone();
    config.precompile_preamble = true;
    let main = PathBuf::from("main.tex");
    let cache = Cache::new(main, BuildMode::Draft).unwrap();
    let steps = build_steps(&cache, &config, &crate::i18n::Strings::default()).unwrap();
    assert_eq!(steps, &config.recipes[1].steps[..1]);
    config.draft_resolve_references = true;
    let steps = build_steps(&cache, &config, &crate::i18n::Strings::default()).unwrap();
    assert_eq!(steps, &config.recipes[1].steps);
}

#[test]
fn draft_visibility_is_independent_of_full_builds() {
    let mut config = Config::default();
    let prefix = draft_prefix(BuildMode::Draft, &config);
    assert!(prefix.contains("{graphicx}") && prefix.contains("{listings}"));
    assert!(prefix.contains("{tikzpicture}") && !prefix.contains("{table}"));
    config.draft_show_images = true;
    config.draft_show_listings = true;
    config.draft_show_tikz = true;
    assert!(draft_prefix(BuildMode::Draft, &config).is_empty());
    config.draft_show_tables = false;
    assert!(draft_prefix(BuildMode::Draft, &config).contains("{table}"));
    assert!(draft_prefix(BuildMode::Full, &config).is_empty());
}

#[test]
fn pruning_uses_nested_activity_then_evicts_oldest_first() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let make = |n: usize| {
        let path = root.join(format!("{n:024x}"));
        fs::create_dir_all(path.join("tikz")).unwrap();
        fs::write(path.join("tikz/output.pdf"), b"1234").unwrap();
        path
    };
    let expired = make(1);
    let older = make(2);
    let newer = make(3);
    let now = SystemTime::now() + RETENTION + Duration::from_secs(86400);
    for (path, age) in [(&older, 3600), (&newer, 60)] {
        fs::File::options()
            .write(true)
            .open(path.join("tikz/output.pdf"))
            .unwrap()
            .set_modified(now - Duration::from_secs(age))
            .unwrap();
    }
    prune(root, now, 100).unwrap();
    assert!(!expired.exists() && older.exists() && newer.exists());
    prune(root, now, 4).unwrap();
    assert!(!older.exists() && newer.exists());
}

#[test]
fn tectonic_and_biber_shorthands_use_the_isolated_directory() {
    let cache = Cache::new("book/My File.tex".into(), BuildMode::Full).unwrap();
    let step = CompileStep {
        program: "tectonic".into(),
        args: vec![],
    };
    let cmd = arguments(&step, &cache, "", None, false);
    let args = cmd
        .get_args()
        .map(|s| s.to_string_lossy())
        .collect::<Vec<_>>();
    assert_eq!(&args[..4], ["-X", "compile", "My File.tex", "-o"]);
    assert_eq!(args[4], cache.directory.to_string_lossy());
    assert_eq!(args[5], "--synctex");
    let step = CompileStep {
        program: "biber".into(),
        args: vec![],
    };
    let cmd = arguments(&step, &cache, "", None, false);
    assert_eq!(cmd.get_args().last().unwrap(), "My File");
    let mut step = CompileStep {
        program: "bibtex".into(),
        args: vec!["%DOC%".into()],
    };
    let cmd = arguments(&step, &cache, "", None, false);
    assert_eq!(cmd.get_current_dir(), Some(cache.directory.as_path()));
    assert_eq!(cmd.get_args().last().unwrap(), "My File");
    step.program = "latexmk".into();
    step.args = vec!["-outdir".into(), "outside".into(), "-xelatex".into()];
    let cmd = arguments(&step, &cache, "", None, false);
    assert_eq!(cmd.get_args().last().unwrap(), "My File.tex");
    assert!(cmd.get_args().any(|a| a == "-synctex=1"));
    assert!(!cmd.get_args().any(|a| a == "-pdf" || a == "outside"));
}

#[test]
#[ignore = "Requires LuaLaTeX, abntex2, BibTeX and TikZ"]
fn thesis_compiles_under_a_user_folder_with_a_space() {
    let home = tempfile::Builder::new()
        .prefix("John Doe ")
        .tempdir()
        .unwrap();
    let main = home.path().join("ação/main.tex");
    fs::create_dir_all(main.parent().unwrap()).unwrap();
    fs::write(
        &main,
        r"\documentclass{abntex2}
\usepackage{tikz}
\usepackage[alf]{abntex2cite}
\begin{document}
\chapter{Um} Texto \cite{knuth}. \begin{tikzpicture}\draw (0,0) circle (1);\end{tikzpicture}
\bibliography{refs}
\end{document}",
    )
    .unwrap();
    let book = "@book{knuth,title={The TeXbook},author={Donald Knuth},year={1984},publisher={AW},address={X}}";
    fs::write(main.with_file_name("refs.bib"), book).unwrap();
    // Left by another program, for another version of the document.
    fs::write(main.with_extension("bbl"), "\\OLDBIBLIOGRAPHY").unwrap();
    let mut cache = Cache::new(main.clone(), BuildMode::Full).unwrap();
    cache.directory = home.path().join("cache");
    fs::create_dir_all(&cache.directory).unwrap();
    let mut config = Config::default();
    let step = |program: &str| CompileStep {
        program: program.into(),
        args: Vec::new(),
    };
    config.precompile_preamble = true;
    config.recipes[0].steps = ["lualatex", "bibtex", "lualatex", "lualatex"]
        .map(step)
        .into();
    let lines = std::sync::Mutex::new(Vec::new());
    let done = pipeline(&cache, &config, &|event| {
        if let Progress::Line(line) = event {
            lines.lock().unwrap().push(line);
        }
    });
    let log = lines.into_inner().unwrap().join("\n");
    assert!(done.unwrap(), "{log}");
    let trouble = [
        "OLDBIBLIOGRAPHY",
        "can't find file",
        "Using normal",
        "shell-escape",
    ];
    assert!(!trouble.iter().any(|t| log.contains(t)), "{log}");
    let text = fs::read_to_string(cache.output().with_extension("log")).unwrap();
    assert!(text.contains("preamble_"), "{log}");
    assert!(!text.contains("\n system commands enabled"));
    assert!(main.with_extension("pdf").is_file());
}
