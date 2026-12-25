//! The document templates. Each one is a folder in `templates/` with a main file and, if
//! wanted, `cover.png`; a loose file is also valid.
//!
//! The ones that come with the program are written in that folder only once. After that
//! they belong to the person: they are changed, some or all deleted, and they do not come
//! back (`local_dir()/templates-written` marks that they already went). Name and
//! description stay in comments at the beginning of the file, which `create` removes from
//! the new document.
use crate::{
    files::folders::{config_dir, local_dir},
    format::Format,
    i18n::{message, tr},
};
use std::{
    io,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug)]
pub struct Template {
    pub name: String,
    pub about: String,
    pub format: Format,
    /// The folder of the template, or the loose file.
    pub path: PathBuf,
    /// The main document.
    main: PathBuf,
}

macro_rules! shipped {
    ($($format:ident $extension:literal: $($file:literal),*;)*) => {
        &[$($((
            $file,
            Format::$format,
            include_str!(concat!("../../../data/templates/", $file, ".", $extension)),
            include_bytes!(concat!("../../../data/templates/covers/", $file, ".png")),
        ),)*)*]
    };
}
/// The first lines are comments with `name: …` and `about: …`.
const SHIPPED: &[(&str, Format, &str, &[u8])] = shipped![
    Latex "tex": "article", "report", "abnt", "ieee", "beamer", "book", "letter", "resume",
        "exam", "poster", "notes";
    Typst "typ": "typst_article", "typst_thesis", "typst_slides", "typst_notes";
    Markdown "md": "markdown_article", "markdown_report", "markdown_notes";
];
const REFERENCES: &str = "@book{knuth1984texbook,\n  author    = {Knuth, Donald E.},\n  title     = {The {\\TeX}book},\n  publisher = {Addison-Wesley},\n  address   = {Reading},\n  year      = {1984},\n}\n";

/// The value of `% name: value`, in the comments of any format.
fn described<'a>(line: &'a str, name: &str) -> Option<&'a str> {
    let line = line.trim_start_matches(['%', '/', '<', '!', '-', ' ']);
    let value = line.strip_prefix(name)?.strip_prefix(':')?;
    Some(value.trim_end_matches("-->").trim())
}

pub fn folder() -> PathBuf {
    config_dir().join("templates")
}

/// Writes the templates of the program, the first time.
pub fn install() -> io::Result<()> {
    install_in(&folder(), &local_dir().join("templates-written"))
}

fn install_in(folder: &Path, mark: &Path) -> io::Result<()> {
    if mark.exists() {
        return Ok(());
    }
    for (name, format, text, cover) in SHIPPED {
        let own = folder.join(name);
        if own.exists() {
            continue;
        }
        std::fs::create_dir_all(&own)?;
        let main = own.join("main").with_extension(format.extension());
        std::fs::write(main, text)?;
        std::fs::write(own.join("cover.png"), cover)?;
        if text.contains("references") {
            std::fs::write(own.join("references.bib"), REFERENCES)?;
        }
    }
    std::fs::create_dir_all(mark.parent().unwrap_or(folder))?;
    std::fs::write(mark, "")
}

/// The least that LaTeX compiles. An empty file is enough for the other formats.
const BLANK_LATEX: &str = "\\documentclass{article}\n\n\\begin{document}\n\n\\end{document}\n";

impl Template {
    /// A blank project of each awake format, and then the ones of the folder, by format and
    /// name.
    pub fn all() -> Vec<Self> {
        let blank = Format::all_awake().map(Self::blank);
        blank.chain(Self::all_in(&folder())).collect()
    }

    /// Not a folder of the person: it is always there, even with every template deleted.
    fn blank(format: Format) -> Self {
        Self {
            name: "Blank project".into(),
            about: "An empty document, without a template.".into(),
            format,
            path: PathBuf::new(),
            main: PathBuf::new(),
        }
    }

    pub fn is_blank(&self) -> bool {
        self.path.as_os_str().is_empty()
    }

    fn all_in(folder: &Path) -> Vec<Self> {
        let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
        let mut all: Vec<_> = entries.filter_map(|e| Self::read(e.path())).collect();
        all.sort_by_key(|t| (t.format as u8, t.name.to_lowercase()));
        all
    }

    fn read(path: PathBuf) -> Option<Self> {
        let main = if path.is_dir() {
            crate::project::source_of(&path.join("main.pdf"))
        } else {
            path.clone()
        };
        if !crate::project::compiles(&main) {
            return None;
        }
        let text = std::fs::read_to_string(&main).ok()?;
        let line = |name: &str| text.lines().take(4).find_map(|line| described(line, name));
        let own_name = path.file_stem()?.to_string_lossy().into_owned();
        Some(Self {
            name: line("name").map_or(own_name, str::to_owned),
            about: line("about").unwrap_or_default().to_owned(),
            format: Format::of(&main),
            path,
            main,
        })
    }

    /// Writes the project in an empty or new folder and gives back the main file.
    pub fn create(&self, folder: &Path) -> io::Result<PathBuf> {
        let main = folder.join("main").with_extension(self.format.extension());
        if main.exists() {
            let name = main.file_name().unwrap_or_default().to_string_lossy();
            let text = message(tr("The folder already contains {file}."), "file", &name);
            return Err(io::Error::other(text));
        }
        std::fs::create_dir_all(folder)?;
        if self.path.is_dir() {
            // The cover and the compiled document belong to the template.
            copy_folder(&self.path, folder, &["cover.png", "main.pdf"])?;
        }
        let text = match (self.is_blank(), self.format) {
            (true, Format::Latex) => BLANK_LATEX.to_owned(),
            (true, _) => String::new(),
            _ => std::fs::read_to_string(&self.main)?,
        };
        let is_label = |line: &&str| {
            let mut names = ["name", "about"].iter();
            names.any(|name| described(line, name).is_some())
        };
        let body: Vec<&str> = text.split_inclusive('\n').skip_while(is_label).collect();
        std::fs::write(&main, body.concat())?;
        Ok(main)
    }
}

fn copy_folder(from: &Path, to: &Path, skipped: &[&str]) -> io::Result<()> {
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        if skipped.iter().any(|name| entry.file_name() == *name) {
            continue;
        }
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            std::fs::create_dir_all(&target)?;
            copy_folder(&entry.path(), &target, &[])?;
        } else if !target.exists() {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::home::cover;

    /// The templates of the program, in a test folder.
    fn shipped() -> (tempfile::TempDir, Vec<Template>) {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().join("templates");
        install_in(&folder, &root.path().join("dados/mark")).unwrap();
        let all = Template::all_in(&folder);
        assert_eq!(all.len(), SHIPPED.len());
        (root, all)
    }

    #[test]
    fn a_blank_project_has_one_document_that_opens() {
        for format in [Format::Latex, Format::Typst, Format::Markdown] {
            let folder = tempfile::tempdir().unwrap();
            let place = folder.path().join("ação 😀");
            let blank = Template::blank(format);
            assert!(blank.is_blank() && blank.create(&place).is_ok());
            assert_eq!(std::fs::read_dir(&place).unwrap().count(), 1);
            let project = crate::project::Project::open(place.clone()).unwrap();
            let main = project.main_tex.expect("the document is the main one");
            let text = std::fs::read_to_string(main).unwrap();
            assert_eq!(text.is_empty(), format != Format::Latex);
            assert!(
                blank.create(&place).is_err(),
                "it never writes over another"
            );
        }
    }

    #[test]
    fn deleted_templates_never_come_back() {
        let (root, all) = shipped();
        let folder = root.path().join("templates");
        let mark = root.path().join("dados/mark");
        std::fs::remove_dir_all(&all[0].path).unwrap();
        install_in(&folder, &mark).unwrap();
        assert_eq!(Template::all_in(&folder).len(), SHIPPED.len() - 1);
        std::fs::remove_dir_all(&folder).unwrap();
        install_in(&folder, &mark).unwrap();
        assert!(Template::all_in(&folder).is_empty() && !folder.exists());
    }

    #[test]
    fn shipped_templates_are_described_and_written_once() {
        for template in shipped().1 {
            assert!(
                !template.name.is_empty() && !template.about.is_empty(),
                "{template:?}"
            );
            let folder = tempfile::tempdir().unwrap();
            let main = template.create(&folder.path().join("ação 😀")).unwrap();
            let text = std::fs::read_to_string(&main).unwrap();
            let start = match template.format {
                Format::Latex => "\\documentclass",
                Format::Typst => "#",
                _ if template.name == "Notes" => "# ",
                _ => "---\n",
            };
            assert!(
                text.trim_start_matches("%!TeX program = lualatex\n")
                    .starts_with(start),
                "{text}"
            );
            assert_eq!(Format::of(&main), template.format);
            assert_eq!(
                text.contains("knuth1984"),
                main.with_file_name("references.bib").is_file()
            );
            assert!(template.create(main.parent().unwrap()).is_err());
        }
    }

    #[test]
    fn every_shipped_template_has_a_cover() {
        let (root, all) = shipped();
        for template in all {
            let picture = cover(&template.path, 560).unwrap();
            assert_eq!(picture.size[0], 560, "{template:?}");
        }
        let folder = root.path().join("templates/ação 🙂");
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(folder.join("main.typ"), "// name: Meu -> 1\n= Olá\n").unwrap();
        let mine = Template::read(folder.clone()).unwrap();
        assert_eq!(
            (mine.name.as_str(), mine.format),
            ("Meu -> 1", Format::Typst)
        );
        assert!(cover(&folder, 560).is_none());
        let picture = image::RgbImage::new(1120, 1500);
        picture.save(folder.join("cover.png")).unwrap();
        assert_eq!(cover(&folder, 560).unwrap().size, [560, 750]);
        let main = mine.create(&root.path().join("novo")).unwrap();
        assert_eq!(std::fs::read_to_string(main).unwrap(), "= Olá\n");
    }

    /// With TEXTERM_COVERS, writes the images of `data/templates/covers`.
    #[test]
    #[ignore = "Requires LuaLaTeX, abntex2, IEEEtran, beamer, Typst and Pandoc"]
    fn shipped_templates_compile() {
        for (i, template) in shipped().1.iter().enumerate() {
            let folder = tempfile::tempdir().unwrap();
            let main = template.create(folder.path()).unwrap();
            let program = match template.format {
                Format::Latex => "lualatex",
                Format::Typst => "typst",
                _ => "pandoc",
            };
            let arguments: &[&str] = match template.format {
                Format::Latex => &["-interaction=nonstopmode", "-halt-on-error"],
                Format::Typst => &["compile"],
                _ => &[
                    "--standalone",
                    "--citeproc",
                    "--pdf-engine=lualatex",
                    "-o",
                    "main.pdf",
                ],
            };
            let done = std::process::Command::new(program)
                .args(arguments)
                .arg(main.file_name().unwrap())
                .current_dir(folder.path())
                .output()
                .unwrap();
            let log = String::from_utf8_lossy(&done.stdout) + String::from_utf8_lossy(&done.stderr);
            let lines = log
                .lines()
                .skip_while(|l| program == "lualatex" && !l.starts_with('!'));
            let error: Vec<_> = lines.take(6).collect();
            assert!(done.status.success(), "{}: {error:#?}", template.name);
            if program != "lualatex" {
                assert!(error.is_empty(), "{}: {error:#?}", template.name);
            }
            if let Some(covers) = std::env::var_os("TEXTERM_COVERS") {
                let pdf = Path::new(&covers).join(format!("{i:02}.pdf"));
                std::fs::copy(main.with_extension("pdf"), pdf).unwrap();
            }
        }
    }
}
