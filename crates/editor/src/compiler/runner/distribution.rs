//! Finds the TeX distribution and builds the command line of its programs.
//!
//! The idea: who uses it chooses the distribution, not each program; all of them come
//! from the same folder. It also knows when it is MiKTeX, which installs a missing
//! package by itself, and reads in the log what it installed. In: the choice and the
//! PATH. Out: a `Command` for each program.
use super::{CompileStep, Config, engine, program};
use std::{
    collections::{BTreeSet, HashSet},
    env, io,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::LazyLock,
};

#[derive(Clone, Default)]
pub(super) struct Tools {
    pub(super) hosted: bool,
    /// The folder the person wrote: a program that is not there is an error.
    bin: Option<PathBuf>,
    /// The folder found for the chosen distribution, which only comes first.
    found: Option<PathBuf>,
    miktex: HashSet<String>,
}

impl Tools {
    pub fn resolve(
        config: &Config,
        steps: &[CompileStep],
        control: &super::Control,
    ) -> io::Result<Self> {
        let mut tools = Self::default();
        let chosen = config.distribution();
        if chosen == "Custom" {
            let path = Path::new(config.tex_custom_bin_dir.trim());
            if !path.is_dir() {
                return Err(io::Error::other(
                    crate::i18n::Strings::default().tex_bin_missing,
                ));
            }
            tools.bin = Some(std::path::absolute(path)?);
        } else if chosen != "Auto" {
            let installed = installed().into_iter();
            tools.found = installed
                .filter(|(name, _)| *name == chosen)
                .map(|(_, folder)| folder)
                .next();
        }
        let mut checked = HashSet::new();
        for step in steps {
            // Biber, latexmk and Tectonic each read the command line in their own way.
            if !(engine(step) || matches!(program(step).as_str(), "bibtex" | "makeindex"))
                || !checked.insert(&step.program)
            {
                continue;
            }
            let miktex = match chosen {
                "MiKTeX" => true,
                "TeX Live" => false,
                _ => {
                    let mut cmd = tools.command(&step.program);
                    cmd.arg("--version");
                    let probe = super::execute(cmd, control, &|_| {});
                    if control.cancelled() {
                        return Err(io::ErrorKind::Interrupted.into());
                    }
                    probe.is_ok_and(|(_, version)| version.to_ascii_lowercase().contains("miktex"))
                }
            };
            if miktex {
                tools.miktex.insert(step.program.clone());
            }
        }
        Ok(tools)
    }

    pub fn installer(&self, program: &str) -> bool {
        self.miktex.contains(program)
    }

    pub fn command(&self, program: &str) -> Command {
        let path = Path::new(program);
        let mut cmd = match &self.bin {
            Some(dir) if path.components().count() == 1 => Command::new(dir.join(path)),
            _ => Command::new(path),
        };
        if let Some(dir) = self.bin.as_ref().or(self.found.as_ref()) {
            let path = env::var_os("PATH").unwrap_or_default();
            if let Ok(paths) =
                env::join_paths(std::iter::once(dir.clone()).chain(env::split_paths(&path)))
            {
                cmd.env("PATH", paths);
            }
        }
        if self.installer(program) {
            // Without a network, MiKTeX says which package is missing instead of waiting.
            let is_offline = crate::network::is_offline();
            cmd.arg(if is_offline {
                "--disable-installer"
            } else {
                "--enable-installer"
            });
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000);
        }
        cmd.stdin(Stdio::null()).env("LC_ALL", "C");
        cmd
    }
}

/// The distributions of this computer, the one of the PATH first, with the folder of their
/// programs. One that was just installed is found too, before the PATH is read again.
pub fn installed() -> Vec<(&'static str, PathBuf)> {
    let path = env::var_os("PATH").unwrap_or_default();
    among(env::split_paths(&path).chain(usual_folders()))
}

fn among(folders: impl Iterator<Item = PathBuf>) -> Vec<(&'static str, PathBuf)> {
    let mut found = Vec::<(&'static str, PathBuf)>::new();
    for folder in folders {
        let has = |name: &str| {
            let file = folder.join(format!("{name}{}", env::consts::EXE_SUFFIX));
            file.is_file()
        };
        if folder.as_os_str().is_empty() || !(has("pdflatex") || has("lualatex")) {
            continue;
        }
        let name = if has("miktex") { "MiKTeX" } else { "TeX Live" };
        if found.iter().all(|(known, _)| *known != name) {
            found.push((name, folder));
        }
    }
    found
}

fn usual_folders() -> Vec<PathBuf> {
    let mut folders = Vec::new();
    let inside = |folder: &Path| -> Vec<PathBuf> {
        let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
        let mut entries: Vec<_> = entries.map(|entry| entry.path()).collect();
        // The newest year first.
        entries.sort_unstable_by(|a, b| b.cmp(a));
        entries
    };
    let texlive = if cfg!(windows) {
        "C:\\texlive"
    } else {
        "/usr/local/texlive"
    };
    for year in inside(Path::new(texlive)) {
        folders.extend(inside(&year.join("bin")));
    }
    if cfg!(windows) {
        for (variable, place) in [("LOCALAPPDATA", "Programs"), ("ProgramFiles", "")] {
            if let Some(base) = env::var_os(variable) {
                folders.push(
                    Path::new(&base)
                        .join(place)
                        .join("MiKTeX\\miktex\\bin\\x64"),
                );
            }
        }
    } else {
        folders.push("/Library/TeX/texbin".into());
    }
    folders
}

#[test]
fn each_distribution_is_found_once_by_its_own_program() {
    let root = tempfile::tempdir().unwrap();
    let folder = |name: &str, programs: &[&str]| {
        let folder = root.path().join(name);
        std::fs::create_dir(&folder).unwrap();
        for program in programs {
            let file = format!("{program}{}", env::consts::EXE_SUFFIX);
            std::fs::write(folder.join(file), "").unwrap();
        }
        folder
    };
    let empty = folder("vazia", &[]);
    let miktex = folder("ação 🙂", &["pdflatex", "miktex"]);
    let live = folder("live", &["lualatex"]);
    let older = folder("older", &["pdflatex"]);
    let found = among([PathBuf::new(), empty, miktex.clone(), live.clone(), older].into_iter());
    assert_eq!(found, [("MiKTeX", miktex), ("TeX Live", live)]);
}

#[derive(Default)]
pub(super) struct Packages(BTreeSet<String>);

impl Packages {
    pub fn collect(&mut self, text: &str) {
        static EVENT: LazyLock<regex::Regex> = LazyLock::new(|| {
            regex::Regex::new(
            r#"(?i)\b(?:(?:auto[- ]?)?install(?:ing|ed)\s+(?:the\s+)?package\s*:?\s*['"‘]?([a-z0-9][a-z0-9._+-]*)|package\s+['"‘]?([a-z0-9][a-z0-9._+-]*)['"’]?\s+(?:has been |was )?(?:successfully )?installed\b)"#
        ).unwrap()
        });
        for event in EVENT.captures_iter(text) {
            if let Some(name) = event.get(1).or_else(|| event.get(2)) {
                self.0
                    .insert(name.as_str().trim_end_matches('.').to_string());
            }
        }
    }

    pub fn summary(self, strings: &crate::i18n::Strings) -> Option<String> {
        (!self.0.is_empty()).then(|| {
            strings.installed_packages.replace(
                "{packages}",
                &self.0.into_iter().collect::<Vec<_>>().join(", "),
            )
        })
    }
}

#[test]
fn package_report_combines_console_and_log_without_duplicates() {
    let mut packages = Packages::default();
    packages.collect("MiKTeX: installing package 'xcolor'...\nInstalling package: graphics\n");
    packages.collect("package \"xcolor\" has been installed\npackage foo is missing\n");
    assert_eq!(
        packages.summary(&Default::default()).unwrap(),
        "[texterm] Auto-installed MiKTeX packages: graphics, xcolor"
    );
}

#[test]
fn installer_is_limited_to_miktex_tools() {
    let mut c = Config {
        tex_distribution: "MiKTeX".into(),
        ..Default::default()
    };
    let steps = &c.recipes[1].steps;
    let tools = Tools::resolve(&c, steps, &super::Control::default()).unwrap();
    assert!(
        tools
            .command("lualatex")
            .get_args()
            .any(|a| a == "--enable-installer")
    );
    assert!(!tools.installer("biber"));
    c.tex_distribution = "TeX Live".into();
    assert!(
        !Tools::resolve(&c, steps, &super::Control::default())
            .unwrap()
            .installer("lualatex")
    );
    let dir = tempfile::tempdir().unwrap();
    c.tex_distribution = "Custom".into();
    c.tex_custom_bin_dir = dir.path().display().to_string();
    assert_eq!(
        Tools::resolve(&c, &[], &super::Control::default())
            .unwrap()
            .command("xelatex")
            .get_program(),
        dir.path().join("xelatex")
    );
}
