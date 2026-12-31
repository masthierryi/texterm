//! The snippets of the person: one file, `snippets.toml`, with a table for each format.
//!
//! The idea: a snippet is a line (`{ on = "mk", to = "$$1$$0" }`) inside a category, and
//! the order of the file decides who wins. The file is born with the ones of the program
//! (`assets/snippets.toml`) and from then on belongs to the person: to delete one is to
//! delete a line.
//!
//! Who comes from UltiSnips (Vim, or an earlier version of this) puts the `.snippets`
//! files in the `snippets/` folder: on the next opening they enter the TOML, once, and
//! the original stays beside with another name.
use super::{
    engine::{self, Tabstops},
    parser::{self, Definition, Entry},
};
use crate::{
    editor::buffer::DocumentBuffer,
    files::{folders::config_dir, schema, watch::FileWatch, write_data_file},
    format::Format,
};
use std::{
    fmt::Write,
    fs, io,
    path::{Path, PathBuf},
};

pub const DEFAULT: &str = include_str!("../../../../assets/snippets.toml");
const FORMATS: [(&str, Format); 3] = [
    ("tex", Format::Latex),
    ("typ", Format::Typst),
    ("md", Format::Markdown),
];

/// A snippet as the sheet explains it.
pub struct Reference<'a> {
    pub format: Format,
    pub typed: String,
    pub result: String,
    pub description: &'a str,
    pub is_automatic: bool,
    pub context: &'a str,
    pub category: &'a str,
}

pub fn path() -> PathBuf {
    config_dir().join("snippets.toml")
}

#[derive(Default)]
pub struct SnippetStore {
    definitions: Vec<Definition>,
    path: Option<PathBuf>,
    watch: Option<FileWatch>,
}

/// The error says the line: it is the person who writes this file.
fn read(source: &str) -> io::Result<Vec<Definition>> {
    let wrong = |text: String| io::Error::new(io::ErrorKind::InvalidData, text);
    let document: toml_edit::DocumentMut = source.parse().map_err(|e| wrong(format!("{e}")))?;
    let mut definitions = Vec::new();
    for (name, format) in FORMATS {
        let categories = document.get(name).and_then(toml_edit::Item::as_table_like);
        for (category, list) in categories.into_iter().flat_map(|table| table.iter()) {
            for item in list.as_array().into_iter().flatten() {
                let entry = item
                    .as_inline_table()
                    .and_then(Entry::read)
                    .ok_or_else(|| {
                        wrong(format!("[{name}] {category}: {}", item.to_string().trim()))
                    })?;
                definitions.push(Definition::new(format, category, entry).map_err(wrong)?);
            }
        }
    }
    Ok(definitions)
}

impl SnippetStore {
    /// The ones that come with the program.
    pub fn shipped() -> Self {
        Self::parse(DEFAULT).expect("The shipped snippets are right")
    }

    pub fn parse(source: &str) -> io::Result<Self> {
        Ok(Self {
            definitions: read(source)?,
            ..Self::default()
        })
    }

    /// Opens the file and starts to watch it.
    pub fn open(path: &Path, ctx: egui::Context) -> io::Result<Self> {
        schema::open(path, 1, |_| DEFAULT.to_owned())?;
        refresh(path)?;
        import(path, &path.with_extension(""))?;
        let mut store = Self {
            path: Some(path.to_owned()),
            ..Self::default()
        };
        store.watch = Some(FileWatch::file(path, ctx).map_err(io::Error::other)?);
        store.reload()?;
        Ok(store)
    }

    pub fn poll(&mut self) -> io::Result<()> {
        if self.watch.as_ref().is_some_and(FileWatch::changed) {
            self.reload()?;
        }
        Ok(())
    }

    /// A file with an error leaves the ones already loaded in force.
    pub fn reload(&mut self) -> io::Result<()> {
        if let Some(path) = &self.path {
            self.definitions = read(&fs::read_to_string(path)?)?;
        }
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

    /// The sheet follows the document, with LaTeX as the fallback for plain files.
    pub fn reference_for(&self, format: Format) -> impl Iterator<Item = Reference<'_>> {
        let format = if format == Format::Plain {
            Format::Latex
        } else {
            format
        };
        self.reference().filter(move |entry| entry.format == format)
    }

    pub fn tab_at(&self, b: &DocumentBuffer) -> bool {
        engine::tab_at(&self.definitions, b)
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

/// How many snippets the program brought until 0.6.1.
const FIRST: usize = 96;

/// The file belongs to the person. The new snippets of the program only enter one that is
/// still as the program wrote it: the first ones, all of them, in the same order.
fn refresh(path: &Path) -> io::Result<()> {
    let text = fs::read_to_string(path)?;
    let Ok(own) = read(&text) else {
        return Ok(());
    };
    let shipped = SnippetStore::shipped().definitions;
    let mut rest = shipped.iter();
    let is_same = |a: &Definition, b: &Definition| {
        let key = |d: &Definition| {
            let flags = (d.automatic, d.boundary, d.line_start);
            let texts = [&d.category, &d.trigger, &d.body, &d.context, &d.description];
            (d.format, flags, texts.map(String::clone))
        };
        key(a) == key(b)
    };
    let is_untouched = own.len() == FIRST && own.iter().all(|d| rest.any(|new| is_same(d, new)));
    if is_untouched {
        // What the person may have noted in the comments stays in the copy.
        fs::copy(path, path.with_extension("toml.bak"))?;
        let text = crate::i18n::tr_comments(DEFAULT);
        write_data_file(path, |out| io::Write::write_all(out, text.as_bytes()))?;
    }
    Ok(())
}

/// Takes the files of UltiSnips from the folder to the end of the TOML. The ones equal to
/// one the program brings stay out.
fn import(path: &Path, folder: &Path) -> io::Result<()> {
    let Ok(files) = fs::read_dir(folder) else {
        return Ok(());
    };
    let mut files: Vec<PathBuf> = files.flatten().map(|file| file.path()).collect();
    files.retain(|file| file.extension().is_some_and(|e| e == "snippets"));
    files.sort();
    let shipped = SnippetStore::shipped().definitions;
    let mut text = fs::read_to_string(path)?;
    for file in files {
        let name = file.file_stem().unwrap_or_default().to_string_lossy();
        // The name says the format: `typst.snippets`, `markdown.snippets`.
        let key = match name.to_lowercase() {
            name if name.starts_with("typst") => "typ",
            name if name.starts_with("markdown") => "md",
            _ => "tex",
        };
        let mut entries = parser::ultisnips(&fs::read_to_string(&file)?);
        entries.retain(|(_, entry)| {
            let is_shipped = |d: &Definition| d.trigger == entry.on && d.body == entry.to;
            !shipped.iter().any(is_shipped)
        });
        if !entries.is_empty() {
            text = with(&text, key, &name, &entries);
            text.parse::<toml_edit::DocumentMut>()
                .map_err(io::Error::other)?;
        }
        write_data_file(path, |out| io::Write::write_all(out, text.as_bytes()))?;
        fs::rename(&file, file.with_extension("imported"))?;
    }
    Ok(())
}

/// The text with one more category at the beginning of the table of the format.
fn with(text: &str, key: &str, category: &str, entries: &[(String, Entry)]) -> String {
    let value = |text: &str| {
        // Single quotes do not interpret `\`, which is what there is the most of here.
        if text.contains("'''") || text.contains('\'') && !text.contains('\n') {
            toml::Value::String(text.to_owned()).to_string()
        } else if text.contains('\n') {
            format!("'''\n{text}'''")
        } else {
            format!("'{text}'")
        }
    };
    let name = toml::Value::String(category.to_owned());
    let mut list = format!("{name} = [\n");
    for (_, entry) in entries {
        let fields = [
            ("on", &entry.on),
            ("about", &entry.about),
            ("options", &entry.options),
            ("when", &entry.when),
            ("to", &entry.to),
        ];
        let fields = fields.into_iter().filter(|(_, text)| !text.is_empty());
        let fields: Vec<_> = fields
            .map(|(k, text)| format!("{k} = {}", value(text)))
            .collect();
        let _ = writeln!(list, "    {{ {} }},", fields.join(", "));
    }
    list.push_str("]\n");
    let header = format!("[{key}]");
    let end = text.match_indices(&header).find_map(|(at, _)| {
        let rest = &text[at + header.len()..];
        if (at == 0 || text[..at].ends_with('\n'))
            && (rest.starts_with('\n') || rest.starts_with("\r\n"))
        {
            rest.find('\n')
                .map(|newline| at + header.len() + newline + 1)
        } else {
            None
        }
    });
    match end {
        Some(at) => {
            let (before, after) = text.split_at(at);
            format!("{before}{list}{after}")
        }
        None => format!("{text}\n{header}\n{list}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::buffer::BufferKind;

    #[test]
    fn imported_categories_are_indented_and_preserve_multiline_bodies() {
        let entry = Entry {
            on: "é".into(),
            to: "\\foo{$1}\n\tç 😀".into(),
            about: "Example".into(),
            ..Entry::default()
        };
        let text = with(
            "schema_version = 1\n[tex]\n",
            "tex",
            "Personal",
            &[(String::new(), entry)],
        );
        assert!(text.contains("    { on = 'é', about = 'Example', to = '''\n"));
        let store = SnippetStore::parse(&text).unwrap();
        assert_eq!(store.reference().next().unwrap().result, "\\foo{…}\n\tç 😀");
    }

    #[test]
    fn imports_into_windows_line_endings_without_repeating_the_table() {
        let entry = Entry {
            on: "x".into(),
            to: "y".into(),
            ..Entry::default()
        };
        let text = with(
            "schema_version = 1\r\n[tex]\r\n",
            "tex",
            "Personal",
            &[(String::new(), entry)],
        );
        assert_eq!(text.matches("[tex]").count(), 1);
        assert_eq!(
            SnippetStore::parse(&text)
                .unwrap()
                .reference()
                .next()
                .unwrap()
                .result,
            "y"
        );
    }

    #[test]
    fn reference_uses_the_open_format() {
        let store = SnippetStore::shipped();
        for (format, expected) in [
            (Format::Latex, Format::Latex),
            (Format::Typst, Format::Typst),
            (Format::Markdown, Format::Markdown),
            (Format::Plain, Format::Latex),
        ] {
            let entries: Vec<_> = store.reference_for(format).collect();
            assert!(!entries.is_empty());
            assert!(entries.iter().all(|entry| entry.format == expected));
        }
    }

    #[test]
    fn tab_hint_matches_only_available_manual_triggers() {
        let store = SnippetStore::parse(
            "[tex]\na = [{ on = 'ff', to = 'fraction', options = 'w' }, { on = 'auto', to = 'x', options = 'A' }]\n[typ]\na = [{ on = 'zz', to = 'z', options = 'w' }]",
        ).unwrap();
        for (path, text, cursor, expected) in [
            ("a.tex", "ç ff 😀", 3, true),
            ("a.tex", "ç ff 😀", 4, true),
            ("a.tex", "aff", 3, false),
            ("a.tex", "auto", 4, false),
            ("a.typ", "ff", 2, false),
            ("a.typ", "zz", 1, true),
            ("a.txt", "ff", 2, false),
        ] {
            let mut b = DocumentBuffer::new(Some(path.into()), BufferKind::Document, text);
            b.move_to(cursor, false);
            assert_eq!(store.tab_at(&b), expected, "{path} {text} {cursor}");
            assert_eq!(b.rope().to_string(), text);
        }
    }

    #[test]
    fn each_format_has_its_own_table() {
        let store = SnippetStore::shipped();
        for (_, format) in FORMATS {
            assert!(store.reference().filter(|r| r.format == format).count() > 5);
        }
        let mine =
            "[tex]\n'ação 🙂' = [{ on = 'é', to = '\\é' }]\n[md]\na = [{ on = 'b', to = \"c\" }]";
        let store = SnippetStore::parse(mine).unwrap();
        let first = store.reference().next().unwrap();
        assert_eq!((first.category, first.result.as_str()), ("ação 🙂", "\\é"));
        assert_eq!(store.reference().last().unwrap().format, Format::Markdown);
    }

    #[test]
    fn the_same_triggers_exist_in_every_format() {
        let store = SnippetStore::shipped();
        let triggers = |format| -> std::collections::BTreeSet<&str> {
            let own = store.definitions.iter().filter(|d| d.format == format);
            // In Markdown a formula uses the ones of LaTeX.
            let text = own.filter(|d| !d.context.starts_with("math()"));
            let text = text.filter(|d| d.context != "not comment()");
            text.map(|d| d.trigger.as_str()).collect()
        };
        // Pandoc has neither packages nor a contents in the text, and only Markdown has tasks.
        let alone = ["pac", "toc", "todo"];
        let common = |format| {
            let mut all = triggers(format);
            all.retain(|name| !alone.contains(name));
            all
        };
        assert_eq!(common(Format::Latex), common(Format::Typst));
        assert_eq!(common(Format::Latex), common(Format::Markdown));
        for (path, expected) in [
            ("a.tex", "\\section{Title}\n"),
            ("a.typ", "= Title\n"),
            ("a.md", "# Title\n"),
        ] {
            let mut b = DocumentBuffer::new(Some(path.into()), BufferKind::Document, "sec");
            b.move_to(3, false);
            assert!(store.expand(&mut b, false).is_some(), "{path}");
            assert_eq!(b.rope().to_string(), expected);
        }
        // In a formula of Typst, only Tab expands: `integral` can be typed.
        let math = store.definitions.iter();
        let mut math = math.filter(|d| d.format == Format::Typst && d.context == "math()");
        assert!(math.all(|d| !d.automatic));
    }

    #[test]
    fn only_an_untouched_file_receives_the_new_snippets() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("snippets.toml");
        // The file of 0.6.1, with the line indentation it had.
        let old = include_str!("../../tests/snippets_0_6_1.toml");
        fs::write(&path, old).unwrap();
        refresh(&path).unwrap();
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            crate::i18n::tr_comments(DEFAULT)
        );
        assert_eq!(
            fs::read_to_string(root.path().join("snippets.toml.bak")).unwrap(),
            old
        );
        for edited in [
            old.replace("\\section{", "\\section*{"),
            old.replacen("[typ]\n", "[typ]\nMine = [{ on = 'é', to = 'ê' }]\n", 1),
        ] {
            assert_ne!(edited, old);
            fs::write(&path, &edited).unwrap();
            refresh(&path).unwrap();
            assert_eq!(fs::read_to_string(&path).unwrap(), edited);
        }
    }

    #[test]
    fn an_error_says_where_it_is() {
        for (wrong, place) in [
            ("[tex]\nx = [\n{ on = 'é' to = 'b' }]", "line 3"),
            ("[md]\nPersonal = [{ on = 'é' }]", "Personal"),
            ("[tex]\nx = [{ on = '(', to = 'b', options = 'r' }]", "("),
        ] {
            let error = SnippetStore::parse(wrong).err().unwrap().to_string();
            assert!(error.contains(place), "{error}");
        }
    }

    #[test]
    fn files_of_ultisnips_enter_once_and_the_file_reloads() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("snippets.toml");
        let folder = root.path().join("snippets");
        fs::create_dir(&folder).unwrap();
        let old = "snippet mk \"Inline math\" iA\n$${1:${VISUAL}}$$0\nendsnippet\ncontext \"math()\"\nsnippet é' \"Minha ação 🙂\" A\n\\foo{$1}\n\t'x'$0\nendsnippet";
        fs::write(folder.join("personal.snippets"), old).unwrap();
        fs::write(
            folder.join("typst.snippets"),
            "snippet q \"Q\"\n#q[$1]\nendsnippet",
        )
        .unwrap();
        let mut store = SnippetStore::open(&path, Default::default()).unwrap();
        let mine = |store: &SnippetStore| {
            let all = store
                .reference()
                .filter(|r| r.typed == "é'" || r.typed == "q");
            let all = all.map(|r| (r.format, r.category.to_owned(), r.result));
            all.collect::<Vec<_>>()
        };
        let found = mine(&store);
        assert_eq!(found.len(), 2);
        assert_eq!(
            found[0],
            (Format::Latex, "personal".into(), "\\foo{…}\n\t'x'".into())
        );
        let is_mk = |r: &Reference| r.typed == "mk" && r.format == Format::Latex;
        assert_eq!(store.reference().filter(is_mk).count(), 1);
        assert!(folder.join("personal.imported").exists());
        assert_eq!(
            mine(&SnippetStore::open(&path, Default::default()).unwrap()).len(),
            2
        );

        fs::write(
            &path,
            "schema_version = 1\n[tex]\na = [{ on = 'custom', to = 'x' }]",
        )
        .unwrap();
        for _ in 0..100 {
            std::thread::sleep(std::time::Duration::from_millis(20));
            store.poll().unwrap();
            if store.reference().count() == 1 {
                break;
            }
        }
        assert_eq!(store.reference().next().unwrap().typed, "custom");
    }
}
