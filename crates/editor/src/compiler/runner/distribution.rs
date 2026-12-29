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
    bin: Option<PathBuf>,
    miktex: HashSet<String>,
}

impl Tools {
    pub fn resolve(
        config: &Config,
        steps: &[CompileStep],
        control: &super::Control,
    ) -> io::Result<Self> {
        let mut tools = Self::default();
        if config.tex_distribution == "Custom" {
            let path = Path::new(config.tex_custom_bin_dir.trim());
            if !path.is_dir() {
                return Err(io::Error::other(
                    crate::i18n::Strings::default().tex_bin_missing,
                ));
            }
            tools.bin = Some(std::path::absolute(path)?);
        }
        let mut checked = HashSet::new();
        for step in steps {
            // Biber, latexmk and Tectonic each read the command line in their own way.
            if !(engine(step) || matches!(program(step).as_str(), "bibtex" | "makeindex"))
                || !checked.insert(&step.program)
            {
                continue;
            }
            let miktex = match config.tex_distribution.as_str() {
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
        if let Some(dir) = &self.bin {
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
