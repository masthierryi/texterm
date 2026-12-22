//! Starts a project from a template. Those in `data/templates` ship with the
//! app; a `.tex` file or a folder in the user's `templates` folder adds one.
use super::{Answer, Desk, Panel};
use crate::{
    files::folders::config_dir,
    i18n::tr,
    ui::{dialogs::*, widgets},
};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct Template {
    pub name: String,
    pub about: String,
    source: Source,
}
#[derive(Clone, Debug)]
enum Source {
    Shipped(&'static str),
    File(PathBuf),
    Folder(PathBuf),
}

macro_rules! shipped {
    ($($file:literal),* $(,)?) => {
        &[$(include_str!(concat!("../../../data/templates/", $file, ".tex")),)*]
    };
}
/// The first lines are `% name: …` and `% about: …`.
const SHIPPED: &[&str] = shipped![
    "article", "report", "abnt", "ieee", "beamer", "book", "letter", "resume", "exam", "poster",
    "notes",
];
const REFERENCES: &str = "@book{knuth1984texbook,\n  author    = {Knuth, Donald E.},\n  title     = {The {\\TeX}book},\n  publisher = {Addison-Wesley},\n  address   = {Reading},\n  year      = {1984},\n}\n";

impl Template {
    fn describe(text: &str, file_name: &str, source: Source) -> Self {
        let line = |mark: &str| {
            let found = text.lines().take(4).find_map(|l| l.strip_prefix(mark));
            found.map(|value| value.trim().to_owned())
        };
        Self {
            name: line("% name:").unwrap_or_else(|| file_name.to_owned()),
            about: line("% about:").unwrap_or_default(),
            source,
        }
    }

    pub fn all() -> Vec<Self> {
        let shipped = SHIPPED
            .iter()
            .map(|text| Self::describe(text, "", Source::Shipped(text)));
        let mut all: Vec<_> = shipped.collect();
        let entries = std::fs::read_dir(config_dir().join("templates"));
        for path in entries.into_iter().flatten().flatten().map(|e| e.path()) {
            let name = path
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            let main = if path.is_dir() {
                path.join("main.tex")
            } else {
                path.clone()
            };
            let is_tex = main.extension().is_some_and(|e| e == "tex");
            if is_tex && let Ok(text) = std::fs::read_to_string(&main) {
                let source = if path.is_dir() {
                    Source::Folder(path)
                } else {
                    Source::File(path)
                };
                all.push(Self::describe(&text, &name, source));
            }
        }
        all
    }

    /// Writes the project into an empty or new folder and returns its main file.
    pub fn create(&self, folder: &Path) -> std::io::Result<PathBuf> {
        std::fs::create_dir_all(folder)?;
        let main = folder.join("main.tex");
        if main.exists() {
            return Err(std::io::Error::other(tr(
                "This folder already has a main.tex.",
            )));
        }
        match &self.source {
            Source::Folder(from) => copy_folder(from, folder)?,
            Source::File(from) => {
                std::fs::copy(from, &main)?;
            }
            Source::Shipped(text) => {
                let body = text
                    .lines()
                    .skip_while(|l| l.starts_with("% name:") || l.starts_with("% about:"));
                let body: String = body.map(|l| format!("{l}\n")).collect();
                if body.contains("references") && !folder.join("references.bib").exists() {
                    std::fs::write(folder.join("references.bib"), REFERENCES)?;
                }
                std::fs::write(&main, body)?;
            }
        }
        Ok(main)
    }
}

fn copy_folder(from: &Path, to: &Path) -> std::io::Result<()> {
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            std::fs::create_dir_all(&target)?;
            copy_folder(&entry.path(), &target)?;
        } else if !target.exists() {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

pub struct Templates {
    all: Vec<Template>,
    selected: usize,
}
impl Default for Templates {
    fn default() -> Self {
        Self {
            all: Template::all(),
            selected: 0,
        }
    }
}

impl Panel for Templates {
    fn show(&mut self, ctx: &egui::Context, desk: &mut Desk<'_>) -> Option<Answer> {
        let config = desk.config.clone();
        let mut create = false;
        let modal = modal_shell(ctx, &config, "templates", tr("New from template"), |ui| {
            egui::ScrollArea::vertical()
                .max_height(330.)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    for (i, template) in self.all.iter().enumerate() {
                        let row = widgets::option_row(
                            ui,
                            tr(&template.name),
                            i == self.selected,
                            None,
                            None,
                        );
                        if row.clicked() {
                            self.selected = i;
                        }
                        create |= row.double_clicked();
                        if i == self.selected && !template.about.is_empty() {
                            ui.weak(tr(&template.about));
                        }
                    }
                });
            ui.weak(tr(
                "Your own templates: a .tex file or a folder with main.tex in",
            ));
            ui.monospace(config_dir().join("templates").display().to_string());
            Footer {
                primary: "Choose a folder…",
                cancel: &desk.strings.cancel,
                ..Default::default()
            }
            .modal_footer(ui, &config)
        });
        match modal.inner {
            Some(Choice::Primary) => create = true,
            Some(_) => return Some(Answer::Close),
            None => {}
        }
        if create {
            return Some(Answer::Create(self.all[self.selected].clone()));
        }
        modal.should_close().then_some(Answer::Close)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shipped_templates_are_described_and_written_once() {
        for template in Template::all() {
            assert!(
                !template.name.is_empty() && !template.about.is_empty(),
                "{template:?}"
            );
            let folder = tempfile::tempdir().unwrap();
            let main = template.create(&folder.path().join("ação 😀")).unwrap();
            let text = std::fs::read_to_string(&main).unwrap();
            assert!(text.contains("\\begin{document}") && !text.contains("% name:"));
            assert!(template.create(main.parent().unwrap()).is_err());
        }
    }

    #[test]
    #[ignore = "Requires LuaLaTeX, abntex2, IEEEtran and beamer"]
    fn shipped_templates_compile() {
        for template in Template::all() {
            let folder = tempfile::tempdir().unwrap();
            template.create(folder.path()).unwrap();
            let done = std::process::Command::new("lualatex")
                .args(["-interaction=nonstopmode", "-halt-on-error", "main.tex"])
                .current_dir(folder.path())
                .output()
                .unwrap();
            let log = String::from_utf8_lossy(&done.stdout);
            let error = log
                .lines()
                .skip_while(|l| !l.starts_with('!'))
                .take(6)
                .collect::<Vec<_>>();
            assert!(done.status.success(), "{}: {error:#?}", template.name);
        }
    }
}
