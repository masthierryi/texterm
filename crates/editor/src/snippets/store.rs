use super::{
    engine::{self, Tabstops},
    parser::{self, Definition},
};
use crate::{editor::buffer::DocumentBuffer, files::watch::FileWatch, format::Format};
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

/// A snippet as the cheatsheet explains it.
pub struct Reference<'a> {
    pub format: Format,
    pub typed: String,
    pub result: String,
    pub description: &'a str,
    pub is_automatic: bool,
    pub context: &'a str,
    pub category: &'a str,
}
pub const DEFAULT: &str = include_str!("../../../../assets/default_tex.snippets");
/// The name of a file starts with the format of its snippets. The others,
/// such as `personal.snippets`, are of LaTeX.
const OTHERS: [(Format, &str, &str); 2] = [
    (
        Format::Typst,
        "typst",
        include_str!("../../../../assets/default_typst.snippets"),
    ),
    (
        Format::Markdown,
        "markdown",
        include_str!("../../../../assets/default_markdown.snippets"),
    ),
];
pub fn path() -> PathBuf {
    crate::files::folders::config_dir().join("snippets/tex.snippets")
}

pub struct SnippetStore {
    definitions: Vec<Definition>,
    directory: Option<PathBuf>,
    watch: Option<FileWatch>,
}
impl SnippetStore {
    pub fn parse(source: &str) -> Self {
        Self {
            definitions: parser::parse(source),
            directory: None,
            watch: None,
        }
    }
    pub fn open(directory: &Path, ctx: egui::Context) -> io::Result<Self> {
        fs::create_dir_all(directory)?;
        let target = directory.join("tex.snippets");
        match fs::File::create_new(&target) {
            Ok(mut file) => file.write_all(DEFAULT.as_bytes())?,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
        for (_, name, text) in OTHERS {
            let target = directory.join(format!("{name}.snippets"));
            if let Ok(mut file) = fs::File::create_new(target) {
                file.write_all(text.as_bytes())?;
            }
        }
        let mut store = Self::parse("");
        let watch = FileWatch::folder(
            directory,
            notify::RecursiveMode::NonRecursive,
            ctx,
            |event| event.paths.iter().any(|p| is_snippet(p)),
        );
        store.watch = Some(watch.map_err(io::Error::other)?);
        store.directory = Some(directory.to_owned());
        store.reload()?;
        Ok(store)
    }
    pub fn poll(&mut self) -> io::Result<()> {
        if self.watch.as_ref().is_some_and(FileWatch::changed) {
            self.reload()?;
        }
        Ok(())
    }
    pub fn reload(&mut self) -> io::Result<()> {
        let Some(directory) = &self.directory else {
            return Ok(());
        };
        let mut paths = Vec::new();
        for entry in fs::read_dir(directory)? {
            let entry = entry?;
            if is_snippet(&entry.path()) && entry.file_type()?.is_file() {
                paths.push(entry.path());
            }
        }
        paths.sort_by_key(|p| (p.file_name().is_none_or(|n| n != "tex.snippets"), p.clone()));
        let mut definitions = Vec::new();
        for path in paths {
            let source = fs::read_to_string(&path)?;
            if path.file_name().is_some_and(|n| n == "tex.snippets") {
                definitions.extend(upgrade_wrappers(&source));
            } else {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                let format = OTHERS
                    .iter()
                    .find(|(_, start, _)| name.to_ascii_lowercase().starts_with(start))
                    .map_or(Format::Latex, |(format, ..)| *format);
                let mut read = parser::parse(&source);
                read.iter_mut().for_each(|found| found.format = format);
                definitions.extend(read);
            }
        }
        self.definitions = definitions;
        Ok(())
    }
    pub fn reference(&self) -> impl Iterator<Item = Reference<'_>> {
        self.definitions.iter().map(|d| {
            let (typed, result) = d.sample();
            Reference {
                format: d.format,
                typed,
                result,
                description: &d.description,
                is_automatic: d.automatic,
                context: &d.context,
                category: &d.category,
            }
        })
    }
    pub fn expand(&self, b: &mut DocumentBuffer, auto: bool) -> Option<Tabstops> {
        engine::expand(&self.definitions, b, auto, 0)
    }
    pub fn after_input(
        &self,
        b: &mut DocumentBuffer,
        session: &mut Option<Tabstops>,
        automatic: bool,
    ) {
        engine::after_input(&self.definitions, b, session, automatic);
    }
}
// Upgrade only known stock bodies. Preserve custom definitions and all user files.
fn upgrade_wrappers(source: &str) -> Vec<Definition> {
    let mut entries = parser::parse(source);
    let defaults = parser::parse(DEFAULT);
    let mut stock_root = false;
    for entry in &mut entries {
        let Some(template) = defaults.iter().find(|d| {
            d.trigger == entry.trigger && d.automatic == entry.automatic
                || d.trigger == "beg" && entry.trigger == "beg"
        }) else {
            continue;
        };
        if entry.category.is_empty()
            && entry.description == template.description
            && entry.body == template.body
        {
            entry.category.clone_from(&template.category);
        }
        if !template.body.contains("${VISUAL}") {
            continue;
        }
        let plain = template
            .body
            .replace("${1:${VISUAL}}", "$1")
            .replace("${2:${VISUAL}}", "$2");
        let legacy = template.body.replace("${1:${VISUAL}}", "${VISUAL}$1");
        if entry.body == plain || entry.body == legacy || entry.body == template.body {
            if entry.trigger == "beg" && entry.description == template.description {
                entry.automatic = true;
            }
            stock_root |= entry.trigger == "sq";
            entry.use_body(&template.body);
            if entry.category.is_empty() && entry.description == template.description {
                entry.category.clone_from(&template.category);
            }
        }
    }
    let add_subscript = entries
        .iter()
        .any(|d| d.trigger == r"([A-Za-z])(\d)" && d.description == "Single digit subscript")
        && !entries.iter().any(|d| d.trigger == "([A-Za-z])_");
    let add_root = stock_root && !entries.iter().any(|d| d.trigger == "sq" && !d.automatic);
    entries.extend(defaults.into_iter().filter(|d| {
        add_root && d.trigger == "sq" && !d.automatic || add_subscript && d.trigger == "([A-Za-z])_"
    }));
    entries
}
fn is_snippet(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("snippets"))
}

#[test]
fn stock_root_migration_preserves_custom_wrappers() {
    let defs = upgrade_wrappers(
        "context \"math()\"\nsnippet sq \"Square root\" iA\n\\sqrt{$1}$0\nendsnippet\nsnippet bf \"Custom\" w\n\\mybold{$1}\nendsnippet",
    );
    assert_eq!(defs.len(), 3);
    assert_eq!(defs[1].body, r"\mybold{$1}");
    assert_eq!(defs[0].body, defs[2].body);
    assert!(!defs[2].automatic);
}
#[test]
fn directory_loads_overrides_and_reloads_on_change() {
    let root = tempfile::tempdir().unwrap();
    let mut store = SnippetStore::open(root.path(), Default::default()).unwrap();
    assert_eq!(
        fs::read_to_string(root.path().join("tex.snippets")).unwrap(),
        DEFAULT
    );
    let extra = root.path().join("personal.snippets");
    fs::write(
        &extra,
        "snippet custom \"Personal definition\"\nhello\nendsnippet",
    )
    .unwrap();
    for _ in 0..100 {
        std::thread::sleep(std::time::Duration::from_millis(20));
        store.poll().unwrap();
        if store.reference().any(|d| d.typed == "custom") {
            break;
        }
    }
    assert!(store.reference().any(|d| d.typed == "custom"));
    fs::write(
        root.path().join("tex.snippets"),
        "snippet x \"Custom\"\nx\nendsnippet",
    )
    .unwrap();
    let reopened = SnippetStore::open(root.path(), Default::default()).unwrap();
    let of_latex = |d: &Reference| d.format == Format::Latex;
    assert_eq!(reopened.reference().filter(of_latex).count(), 2);
}
