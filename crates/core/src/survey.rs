//! What a project says about itself when read from beginning to end: the outline of the
//! document, and what one file names and no file defines.
//!
//! The idea: start at the main file and follow `\input`, `#include` and the like in
//! reading order. Everything is collected in one walk; only then are references compared
//! with labels, citations with the bibliography, and commands with the packages in the
//! preamble. A check says nothing when it cannot be sure: a class it does not know, a
//! label made by a macro, or a bibliography it did not find turn it off. In: the main
//! file and a function that reads a file. Out: headings and problems with their place.
use crate::{
    bibtex,
    files::paths::normalize,
    format::{self, Format},
    latex,
};
use regex::Regex;
use std::{
    borrow::Cow,
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::LazyLock,
};

/// A title in the outline.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Heading {
    pub path: PathBuf,
    pub line: usize,
    /// 0 is a part, 1 a chapter, 2 a section; in Typst and Markdown, 1 is `=` and `#`.
    pub depth: usize,
    pub title: String,
}

/// Something that will not come out as it was written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    pub path: PathBuf,
    /// From zero, in characters.
    pub line: usize,
    pub column: usize,
    pub length: usize,
    pub message: String,
    /// The package that the preamble needs.
    pub package: Option<&'static str>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Survey {
    /// The files of the document, in reading order.
    pub files: Vec<PathBuf>,
    pub outline: Vec<Heading>,
    pub problems: Vec<Problem>,
}

/// A name in the text of a file, with the bytes it takes.
struct Mention {
    file: usize,
    at: usize,
    name: String,
}

struct File {
    path: PathBuf,
    /// The text with comments and literal passages blanked, byte for byte.
    code: String,
}

#[derive(Default)]
struct Walk {
    files: Vec<File>,
    seen: HashSet<PathBuf>,
    outline: Vec<Heading>,
    labels: Vec<Mention>,
    references: Vec<Mention>,
    citations: Vec<Mention>,
    /// Keys, and what each entry lacks.
    works: HashMap<String, Vec<&'static str>>,
    repeated: Vec<Mention>,
    missing: Vec<Mention>,
    /// A label or a key may exist in a way that this reading does not see.
    has_hidden_labels: bool,
    has_hidden_works: bool,
    has_bibliography: bool,
    /// The class is one of `CLASSES`, and so adds no folder or package unseen.
    has_plain_class: bool,
}

/// `\ref` and its family take one name; `\cref` takes a list.
static LATEX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"\\(?:",
        r"(?P<title>part|chapter|(?:sub){0,2}section|paragraph)\*?\s*(?:\[[^\]]*\])?\s*\{",
        r"|(?P<input>input|include|subfile|subfileinclude)\s*\{(?P<file>[^{}]+)\}",
        r"|(?:sub)?import\s*\{(?P<folder>[^{}]*)\}\s*\{(?P<imported>[^{}]+)\}",
        r"|label\s*\{(?P<label>[^{}]+)\}",
        r"|(?:eq|page|auto|name|v|V|[cC]|full|thm|title)?refs?\*?\s*(?:\[[^\]]*\])?\s*\{(?P<ref>[^{}]+)\}",
        r"|(?P<cite>[a-zA-Z]*[cC]ite[a-zA-Z]*)\*?\s*(?:\[[^\]]*\]\s*){0,2}\{(?P<keys>[^{}]+)\}",
        r"|(?:bibliography|addbibresource)\s*(?:\[[^\]]*\])?\s*\{(?P<bib>[^{}]+)\}",
        r"|bibitem\s*(?:\[[^\]]*\])?\s*\{(?P<item>[^{}]+)\}",
        r"|includegraphics\*?\s*(?:\[[^\]]*\])?\s*\{(?P<picture>[^{}]+)\}",
        r"|begin\s*\{[a-zA-Z]+\*?\}\s*\[[^\]]*\blabel\s*=\s*\{?(?P<option>[\w:.-]+)\s*[},\]]",
        r"|(?P<external>externaldocument|newtcbtheorem|MakeShortVerb|DefineShortVerb)",
        r")",
    ))
    .unwrap()
});

static TYPST: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r#"#include\s+"(?P<file>[^"]+)""#,
        r#"|#import\s+"(?P<module>[^"@][^"]*\.typ)""#,
        r#"|\bimage\(\s*"(?P<picture>[^"]+)""#,
        r#"|\bbibliography\(\s*"(?P<bib>[^"]+\.(?:bib|ya?ml))""#,
        r"|(?:#cite|#ref|\bcite|\bref)\(\s*<(?P<key>[^<>\s]+)>",
        r"|(?:^|[^\w@/.])@(?P<at>[\p{L}\d_][\p{L}\d_:.-]*)",
        r"|(?:[^\w<(]|^)<(?P<label>[\p{L}\d_][\p{L}\d_:.-]*)>",
    ))
    .unwrap()
});

static MARKDOWN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"!\[[^\]]*\]\(\s*<?(?P<picture>[^)\s>"]+)"#).unwrap());

/// Reads everything from `main` on. `read` gives the text of a file, from the editor when
/// it is open there.
pub fn survey(main: &Path, read: &dyn Fn(&Path) -> Option<String>) -> Survey {
    let main = normalize(main);
    let format = Format::by_name(&main);
    let Some(text) = read(&main) else {
        return Survey::default();
    };
    let mut walk = Walk {
        has_plain_class: class_packages(&text).is_some(),
        ..Default::default()
    };
    walk.visit(&main, &main, &text, format, read, 0);
    let mut problems = Vec::new();
    let mut say = |mention: &Mention, text: String, package| {
        let file = &walk.files[mention.file];
        let before = &file.code[..mention.at];
        let start = before.rfind('\n').map_or(0, |at| at + 1);
        problems.push(Problem {
            path: file.path.clone(),
            line: before.matches('\n').count(),
            column: before[start..].chars().count(),
            length: mention.name.chars().count().max(1),
            message: text,
            package,
        });
    };
    let mut labels = HashSet::new();
    for label in &walk.labels {
        if !labels.insert(label.name.as_str()) {
            say(label, format!("Duplicate label: {}", label.name), None);
        }
    }
    let is_defined = |name: &str| labels.contains(name) || walk.works.contains_key(name);
    if !walk.has_hidden_labels {
        for used in &walk.references {
            // In Typst one mark serves for both, and the bibliography may be unread.
            let is_sure = format == Format::Latex || !walk.has_hidden_works;
            if is_sure && !is_defined(&used.name) {
                say(used, format!("Undefined reference: {}", used.name), None);
            }
        }
    }
    let can_know = walk.has_bibliography && !walk.has_hidden_works;
    let mut told = HashSet::new();
    for used in walk.citations.iter().filter(|_| can_know) {
        match walk.works.get(&used.name) {
            None => say(used, format!("Undefined citation: {}", used.name), None),
            Some(lacks) if !lacks.is_empty() && told.insert(&used.name) => {
                let text = format!("{} has no {}", used.name, lacks.join(", "));
                say(used, text, None);
            }
            _ => {}
        }
    }
    for key in &walk.repeated {
        say(key, format!("Duplicate key: {}", key.name), None);
    }
    for file in &walk.missing {
        say(file, format!("File not found: {}", file.name), None);
    }
    for (mention, package) in packages(&walk, format) {
        let text = format!("{} requires the package {package}", mention.name);
        say(&mention, text, Some(package));
    }
    let order = |problem: &Problem| {
        let place = walk.files.iter().position(|f| f.path == problem.path);
        (place, problem.line, problem.column)
    };
    problems.sort_by_key(order);
    Survey {
        files: walk.files.into_iter().map(|file| file.path).collect(),
        outline: walk.outline,
        problems,
    }
}

impl Walk {
    fn visit(
        &mut self,
        path: &Path,
        main: &Path,
        text: &str,
        format: Format,
        read: &dyn Fn(&Path) -> Option<String>,
        depth: usize,
    ) {
        if depth > 24 || !self.seen.insert(path.to_owned()) {
            return;
        }
        let file = self.files.len();
        let code = match format {
            Format::Latex => latex::prose(text),
            _ => markup_prose(text, format),
        };
        self.files.push(File {
            path: path.to_owned(),
            code: code.clone(),
        });
        match format {
            Format::Latex => self.latex(file, path, main, &code, read, depth),
            Format::Typst => self.typst(file, path, main, &code, read, depth),
            _ => self.markdown(file, path, &code),
        }
    }

    /// The first of `folders` that has the file, with one of the endings.
    fn find(folders: &[&Path], name: &str, endings: &[&str]) -> Option<PathBuf> {
        folders.iter().find_map(|folder| {
            let plain = folder.join(name);
            endings.iter().find_map(|ending| {
                let mut path = plain.clone().into_os_string();
                path.push(ending);
                let path = PathBuf::from(path);
                path.is_file().then(|| normalize(&path))
            })
        })
    }

    fn latex(
        &mut self,
        file: usize,
        path: &Path,
        main: &Path,
        code: &str,
        read: &dyn Fn(&Path) -> Option<String>,
        depth: usize,
    ) {
        let base = main.parent().unwrap_or(Path::new(""));
        let own = path.parent().unwrap_or(Path::new(""));
        let mention = |found: regex::Match| Mention {
            file,
            at: found.start() + found.as_str().len() - found.as_str().trim_start().len(),
            name: found.as_str().trim().to_owned(),
        };
        let is_plain = |name: &str| !name.contains(['#', '\\', '$']);
        for found in LATEX.captures_iter(code) {
            let whole = found.get(0).unwrap();
            if let Some(kind) = found.name("title") {
                let title = readable(argument(&code[whole.end()..]));
                if !title.trim().is_empty() && !title.contains('#') {
                    self.outline.push(Heading {
                        path: path.to_owned(),
                        line: code[..whole.start()].matches('\n').count(),
                        depth: match kind.as_str() {
                            "part" => 0,
                            "chapter" => 1,
                            "section" => 2,
                            "subsection" => 3,
                            "subsubsection" => 4,
                            _ => 5,
                        },
                        title: title.trim().to_owned(),
                    });
                }
            } else if let Some(label) = found.name("label").or_else(|| found.name("option")) {
                if is_plain(label.as_str()) {
                    self.labels.push(mention(label));
                } else {
                    self.has_hidden_labels = true;
                }
            } else if let Some(name) = found.name("file").or_else(|| found.name("imported")) {
                let folder = found.name("folder").map_or("", |folder| folder.as_str());
                let wanted = Path::new(folder.trim()).join(name.as_str().trim());
                let wanted = wanted.to_string_lossy().into_owned();
                if !is_plain(&wanted) {
                    continue;
                }
                match Self::find(&[base, own], &wanted, &[".tex", ""]) {
                    Some(next) => {
                        let text = read(&next).unwrap_or_default();
                        self.visit(&next, main, &text, Format::Latex, read, depth + 1);
                    }
                    // A file with an extension may come with TeX, such as `tikz.code.tex`.
                    None if !wanted.contains('.') || wanted.contains('/') => {
                        self.missing.push(mention(name));
                    }
                    None => {}
                }
            } else if let Some(names) = found.name("ref") {
                self.names(file, names, |walk, used| walk.references.push(used));
            } else if let (Some(command), Some(keys)) = (found.name("cite"), found.name("keys")) {
                let command = command.as_str().to_ascii_lowercase();
                let is_setting = [
                    "style", "set", "index", "reset", "declare", "alias", "text", "option",
                ];
                if !is_setting.iter().any(|word| command.contains(word)) {
                    self.names(file, keys, |walk, used| walk.citations.push(used));
                }
            } else if let Some(names) = found.name("bib") {
                self.has_bibliography = true;
                for name in names.as_str().split(',').map(str::trim) {
                    match Self::find(&[base, own], name, &["", ".bib"]) {
                        Some(bib) => self.bibliography(&bib, read),
                        None => self.has_hidden_works = true,
                    }
                }
            } else if let Some(item) = found.name("item") {
                self.has_bibliography = true;
                self.works.insert(item.as_str().trim().into(), vec![]);
            } else if let Some(picture) = found.name("picture") {
                let name = picture.as_str().trim();
                let mut folders = vec![base.to_owned(), own.to_owned()];
                folders.extend(self.picture_folders(base));
                let folders: Vec<_> = folders.iter().map(PathBuf::as_path).collect();
                let endings = [
                    "", ".pdf", ".png", ".jpg", ".jpeg", ".eps", ".PDF", ".PNG", ".JPG",
                ];
                let is_example = name.starts_with("example-") || name.starts_with("mwe");
                let is_known = self.has_plain_class && is_plain(name) && !is_example;
                if is_known && Self::find(&folders, name, &endings).is_none() {
                    self.missing.push(mention(picture));
                }
            } else if found.name("external").is_some() {
                self.has_hidden_labels = true;
            }
        }
    }

    /// Each name of a list separated by commas.
    fn names(&mut self, file: usize, list: regex::Match, mut add: impl FnMut(&mut Self, Mention)) {
        let mut at = list.start();
        for piece in list.as_str().split(',') {
            let name = piece.trim();
            let start = at + (piece.len() - piece.trim_start().len());
            at += piece.len() + 1;
            if !name.is_empty() && !name.contains(['#', '\\', '*']) {
                let name = name.to_owned();
                add(
                    self,
                    Mention {
                        file,
                        at: start,
                        name,
                    },
                );
            }
        }
    }

    /// The folders of `\graphicspath{{a/}{b/}}`.
    fn picture_folders(&self, base: &Path) -> Vec<PathBuf> {
        static FOLDERS: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"\\graphicspath\s*\{((?:\s*\{[^{}]*\})+)").unwrap());
        let lists = self.files.iter().filter_map(|f| FOLDERS.captures(&f.code));
        lists
            .flat_map(|list| {
                let list = list[1].to_owned();
                let names = list.split(['{', '}']).map(str::trim);
                let names = names.filter(|name| !name.is_empty());
                names.map(|name| base.join(name)).collect::<Vec<_>>()
            })
            .collect()
    }

    fn bibliography(&mut self, path: &Path, read: &dyn Fn(&Path) -> Option<String>) {
        if !self.seen.insert(path.to_owned()) {
            return;
        }
        let Some(text) = read(path) else {
            self.has_hidden_works = true;
            return;
        };
        let file = self.files.len();
        for entry in bibtex::parse(&text) {
            let lacks = entry.lacks();
            if self.works.insert(entry.key.clone(), lacks).is_some() {
                let at = entry.span.start;
                let at = at + text[entry.span.clone()].find(&entry.key).unwrap_or(0);
                let name = entry.key;
                self.repeated.push(Mention { file, at, name });
            }
        }
        self.files.push(File {
            path: path.to_owned(),
            code: text,
        });
    }

    fn typst(
        &mut self,
        file: usize,
        path: &Path,
        main: &Path,
        code: &str,
        read: &dyn Fn(&Path) -> Option<String>,
        depth: usize,
    ) {
        let own = path.parent().unwrap_or(Path::new(""));
        let base = main.parent().unwrap_or(Path::new(""));
        let mention = |found: regex::Match| Mention {
            file,
            at: found.start(),
            name: found.as_str().trim_end_matches(['.', ':']).to_owned(),
        };
        // `/a.typ` starts at the root, and the rest at the folder of the file.
        let find = |name: &str| match name.strip_prefix('/') {
            Some(name) => Self::find(&[base], name, &[""]),
            None => Self::find(&[own], name, &[""]),
        };
        let mut line_start = 0;
        for (number, line) in code.split_inclusive('\n').enumerate() {
            if let Some(depth) = format::heading(line, Format::Typst) {
                let title = line.trim().trim_start_matches('=');
                let title = title.split(" <").next().unwrap_or(title).trim();
                self.outline.push(Heading {
                    path: path.to_owned(),
                    line: number,
                    depth,
                    title: title.to_owned(),
                });
            }
            let range = line_start..line_start + line.len();
            line_start = range.end;
            for found in TYPST.captures_iter(&code[range.clone()]) {
                let moved = |name: &str| {
                    found.name(name).map(|m| {
                        let mut mention = mention(m);
                        mention.at += range.start;
                        mention
                    })
                };
                if let Some(name) = moved("file") {
                    match find(&name.name) {
                        Some(next) => {
                            let text = read(&next).unwrap_or_default();
                            self.visit(&next, main, &text, Format::Typst, read, depth + 1);
                        }
                        None => self.missing.push(name),
                    }
                } else if let Some(name) = moved("module").or_else(|| moved("picture")) {
                    if find(&name.name).is_none() {
                        self.missing.push(name);
                    }
                } else if let Some(name) = moved("bib") {
                    self.has_bibliography = true;
                    match find(&name.name) {
                        Some(bib) if bib.extension().is_some_and(|e| e == "bib") => {
                            self.bibliography(&bib, read);
                        }
                        _ => self.has_hidden_works = true,
                    }
                } else if let Some(name) = moved("label") {
                    self.labels.push(name);
                } else if let Some(name) = moved("at").or_else(|| moved("key")) {
                    self.references.push(name);
                }
            }
        }
        // `#bibliography(files)` and labels made in code are not read.
        self.has_hidden_works |= !self.has_bibliography && code.contains("bibliography(");
        self.has_hidden_labels |= code.contains("label(");
    }

    fn markdown(&mut self, file: usize, path: &Path, code: &str) {
        let own = path.parent().unwrap_or(Path::new(""));
        for (line, text) in code.lines().enumerate() {
            if let Some(depth) = format::heading(text, Format::Markdown) {
                let title = text.trim().trim_matches('#').trim();
                self.outline.push(Heading {
                    path: path.to_owned(),
                    line,
                    depth,
                    title: title.to_owned(),
                });
            }
        }
        for found in MARKDOWN.captures_iter(code) {
            let picture = found.name("picture").unwrap();
            let name = picture.as_str();
            let is_address = name.contains("://") || name.starts_with("data:");
            let decoded = name.replace("%20", " ");
            if !is_address && Self::find(&[own], &decoded, &[""]).is_none() {
                self.missing.push(Mention {
                    file,
                    at: picture.start(),
                    name: name.to_owned(),
                });
            }
        }
    }
}

/// A title without its commands: `Ação e \\emph{reação}` is `Ação e reação`.
pub fn readable(title: &str) -> String {
    static COMMAND: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\\[A-Za-z@]{2,}\*?\s*").unwrap());
    // Accents, which have one letter, are for `plain`.
    bibtex::plain(&COMMAND.replace_all(title, ""))
}

/// Up to the brace that closes the one already open.
fn argument(text: &str) -> &str {
    let mut depth = 1;
    let end = text.find(|c| {
        depth += i32::from(c == '{') - i32::from(c == '}');
        depth == 0
    });
    &text[..end.unwrap_or(0)]
}

/// Typst and Markdown with the lines of code and the comments blanked.
fn markup_prose(text: &str, format: Format) -> String {
    let code = format::code_lines(text.lines().map(Cow::from), format);
    let mut out = String::with_capacity(text.len());
    for (number, line) in text.split_inclusive('\n').enumerate() {
        let is_code = code.iter().any(|lines| lines.contains(&number));
        let comment = match format {
            Format::Typst => line
                .match_indices("//")
                .map(|(at, _)| at)
                .find(|at| !line[..*at].ends_with(':')),
            _ => None,
        };
        let kept = if is_code {
            0
        } else {
            comment.unwrap_or(line.len())
        };
        let mut in_code = false;
        for (at, c) in line.char_indices() {
            in_code ^= c == '`';
            if c == '\n' || at < kept && !in_code && c != '`' {
                out.push(c);
            } else {
                out.extend(std::iter::repeat_n(' ', c.len_utf8()));
            }
        }
    }
    out
}

/// Classes that load few packages, all of them listed.
const CLASSES: [(&str, &[&str]); 15] = [
    ("article", &[]),
    ("report", &[]),
    ("book", &[]),
    ("letter", &[]),
    ("extarticle", &[]),
    ("extreport", &[]),
    ("extbook", &[]),
    ("scrartcl", &[]),
    ("scrreprt", &[]),
    ("scrbook", &[]),
    ("subfiles", &[]),
    ("standalone", &[]),
    ("amsart", &["amsmath", "amssymb", "amsthm"]),
    ("amsbook", &["amsmath", "amssymb", "amsthm"]),
    (
        "beamer",
        &[
            "amsmath", "amssymb", "amsthm", "graphicx", "xcolor", "hyperref",
        ],
    ),
];

/// The packages that the class of a document loads, when it is a class known here.
fn class_packages(text: &str) -> Option<&'static [&'static str]> {
    static CLASS: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"\\documentclass\s*(?:\[[^\]]*\]\s*)?\{\s*([^}]+?)\s*\}").unwrap()
    });
    let class = CLASS.captures(text)?.get(1)?.as_str();
    let known = CLASSES.iter().find(|(name, _)| *name == class);
    known.map(|(_, packages)| *packages)
}

/// Common packages that load none of the owners below. One that is not here nor in
/// `BRINGS` may load anything, and then nothing is said.
const QUIET: &str = "inputenc fontenc babel polyglossia geometry fancyhdr titlesec tocloft enumitem \
    amsmath amssymb amsthm amsfonts bm graphicx xcolor hyperref cleveref booktabs multirow array \
    tabularx longtable siunitx caption listings natbib biblatex cite csquotes setspace parskip \
    microtype lmodern times helvet courier float placeins subfig wrapfig rotating lscape pdflscape \
    url xspace xparse etoolbox ifthen calc indentfirst lastpage nameref varioref footmisc soul ulem \
    cancel units nicefrac textcomp gensymb eurosym marvosym pifont lipsum blindtext todonotes \
    algorithm algorithmic algorithm2e algpseudocode algorithmicx minted fancyvrb verbatim comment \
    appendix pdfpages mhchem chemformula fontspec luatexja mathrsfs dsfont stmaryrd bbm esint \
    cmap color makeidx imakeidx glossaries nomencl acronym acro bookmark epigraph lettrine multicol \
    ragged2e hyphenat tabulary threeparttable makecell diagbox sectsty titling authblk abstract \
    mathptmx libertine kpfonts charter fouriernc wasysym xfrac relsize datetime2 currfile import \
    subfiles standalone emptypage flafter afterpage dcolumn arydshln hhline svg media9 qrcode";

/// A package that brings another one along.
const BRINGS: [(&str, &[&str]); 21] = [
    ("mathtools", &["amsmath"]),
    ("empheq", &["amsmath"]),
    ("tikz", &["graphicx", "xcolor"]),
    ("pgfplots", &["tikz", "graphicx", "xcolor"]),
    ("tikz-cd", &["tikz", "graphicx", "xcolor"]),
    ("circuitikz", &["tikz", "graphicx", "xcolor"]),
    ("tcolorbox", &["tikz", "graphicx", "xcolor", "listings"]),
    ("mdframed", &["tikz", "graphicx", "xcolor"]),
    ("beamerposter", &["graphicx"]),
    ("physics", &["amsmath"]),
    ("unicode-math", &["amsmath", "amssymb"]),
    ("newtxmath", &["amsmath", "amssymb"]),
    ("newpxmath", &["amsmath", "amssymb"]),
    ("stix2", &["amsmath", "amssymb"]),
    ("fourier", &["amsmath", "amssymb"]),
    ("mathpazo", &["amssymb"]),
    ("amsfonts", &["amssymb"]),
    ("epstopdf", &["graphicx"]),
    ("adjustbox", &["graphicx"]),
    ("subcaption", &["caption"]),
    ("colortbl", &["xcolor"]),
];

/// Commands and environments (`{name}`) that belong to a package.
const OWNERS: [(&str, &str); 62] = [
    (r"\includegraphics", "graphicx"),
    (r"\rotatebox", "graphicx"),
    (r"\resizebox", "graphicx"),
    (r"\scalebox", "graphicx"),
    (r"\toprule", "booktabs"),
    (r"\midrule", "booktabs"),
    (r"\bottomrule", "booktabs"),
    (r"\cmidrule", "booktabs"),
    (r"\multirow", "multirow"),
    (r"\textcolor", "xcolor"),
    (r"\definecolor", "xcolor"),
    (r"\colorbox", "xcolor"),
    (r"\rowcolors", "xcolor"),
    (r"\cellcolor", "colortbl"),
    (r"\rowcolor", "colortbl"),
    (r"\href", "hyperref"),
    (r"\hypersetup", "hyperref"),
    (r"\autoref", "hyperref"),
    (r"\cref", "cleveref"),
    (r"\Cref", "cleveref"),
    (r"\SI", "siunitx"),
    (r"\qty", "siunitx"),
    (r"\unit", "siunitx"),
    (r"\si", "siunitx"),
    (r"\num", "siunitx"),
    (r"\mathbb", "amssymb"),
    (r"\mathfrak", "amssymb"),
    (r"\checkmark", "amssymb"),
    (r"\text", "amsmath"),
    (r"\eqref", "amsmath"),
    (r"\dfrac", "amsmath"),
    (r"\tfrac", "amsmath"),
    (r"\binom", "amsmath"),
    (r"\DeclareMathOperator", "amsmath"),
    (r"\operatorname", "amsmath"),
    (r"\iint", "amsmath"),
    (r"\bm", "bm"),
    (r"\subcaption", "subcaption"),
    (r"\captionof", "caption"),
    (r"\captionsetup", "caption"),
    (r"\lstinputlisting", "listings"),
    (r"\lstset", "listings"),
    (r"\ce", "mhchem"),
    (r"\citep", "natbib"),
    (r"\citet", "natbib"),
    (r"\onehalfspacing", "setspace"),
    (r"\doublespacing", "setspace"),
    (r"\enquote", "csquotes"),
    ("{align}", "amsmath"),
    ("{align*}", "amsmath"),
    ("{gather}", "amsmath"),
    ("{multline}", "amsmath"),
    ("{equation*}", "amsmath"),
    ("{pmatrix}", "amsmath"),
    ("{bmatrix}", "amsmath"),
    ("{cases}", "amsmath"),
    ("{tikzpicture}", "tikz"),
    ("{tabularx}", "tabularx"),
    ("{longtable}", "longtable"),
    ("{lstlisting}", "listings"),
    ("{minted}", "minted"),
    ("{proof}", "amsthm"),
];

/// The first use of each package that nothing loads.
fn packages(walk: &Walk, format: Format) -> Vec<(Mention, &'static str)> {
    static LOAD: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"\\(?:usepackage|RequirePackage)\s*(?:\[[^\]]*\])?\s*\{([^}]*)\}").unwrap()
    });
    static DEFINED: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"\\(?:(?:re|provide)?newcommand|providecommand|DeclareMathOperator|(?:New|Renew|Provide|Declare)Document(?:Command|Environment)|newenvironment|newtheorem|def|let|DeclareRobustCommand)\*?\s*\{?\s*(\\?[A-Za-z@*]+)").unwrap()
    });
    static USED: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\\begin\s*(\{[A-Za-z]+\*?\})|\\[A-Za-z]+").unwrap());
    let codes = || walk.files.iter().map(|file| file.code.as_str());
    let own = codes().next().and_then(class_packages);
    let (Some(own), Format::Latex) = (own, format) else {
        return vec![];
    };
    let mut loaded: HashSet<&str> = own.iter().copied().collect();
    let mut names = Vec::new();
    for code in codes() {
        for list in LOAD.captures_iter(code) {
            let list = list.get(1).unwrap().as_str();
            names.extend(list.split(',').map(str::trim));
        }
    }
    let is_quiet = |name: &&str| QUIET.split_whitespace().any(|known| known == *name);
    let brings = |name: &&str| BRINGS.iter().any(|(known, _)| known == name);
    let is_known = |name: &&str| name.is_empty() || is_quiet(name) || brings(name);
    if !names.iter().all(is_known) {
        return vec![];
    }
    for name in names {
        loaded.insert(name);
        let brought = BRINGS.iter().find(|(known, _)| *known == name);
        loaded.extend(brought.map_or(&[][..], |(_, brought)| brought));
    }
    let defined: HashSet<&str> = codes()
        .flat_map(|code| DEFINED.captures_iter(code))
        .map(|found| found.get(1).unwrap().as_str().trim_start_matches('\\'))
        .collect();
    let mut told = HashSet::new();
    let mut found = Vec::new();
    for (file, code) in codes().enumerate() {
        for used in USED.captures_iter(code) {
            let name = used.get(1).or_else(|| used.get(0)).unwrap();
            let owner = OWNERS.iter().find(|(command, _)| *command == name.as_str());
            let Some((command, package)) = owner else {
                continue;
            };
            let bare = command.trim_matches(['\\', '{', '}']);
            // biblatex has `\citep` too, with an option, and memoir its own tables.
            let has_other = *package == "natbib" && loaded.contains("biblatex")
                || matches!(*package, "amsmath" | "amssymb") && loaded.contains("unicode-math");
            if loaded.contains(package) || has_other || defined.contains(bare) {
                continue;
            }
            if told.insert(package) {
                let mention = Mention {
                    file,
                    at: name.start(),
                    name: name.as_str().to_owned(),
                };
                found.push((mention, *package));
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn project(files: &[(&str, &str)]) -> (tempfile::TempDir, Survey) {
        let folder = tempfile::tempdir().unwrap();
        for (name, text) in files {
            let path = folder.path().join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        let main = folder.path().join(files[0].0);
        let survey = survey(&main, &|path| fs::read_to_string(path).ok());
        (folder, survey)
    }

    fn messages(survey: &Survey) -> Vec<(usize, usize, &str)> {
        let place = |p: &Problem| (p.line, p.column);
        let all = survey.problems.iter();
        all.map(|p| (place(p).0, place(p).1, p.message.as_str()))
            .collect()
    }

    #[test]
    fn the_outline_follows_the_files_in_reading_order() {
        let (folder, survey) = project(&[
            (
                "main.tex",
                "\\documentclass{book}\n\\part{Início}\n\\chapter{A \\emph{ação} 🙂}\n% \\section{no}\n\\input{parts/two}\n\\section*{Fim}",
            ),
            (
                "parts/two.tex",
                "\\section[s]{Dois}\n\\begin{verbatim}\n\\section{no}\n\\end{verbatim}\n\\input{three}",
            ),
            ("three.tex", "\\subsection{Três}\\input{main}"),
        ]);
        let list: Vec<_> = survey.outline.iter().collect();
        let list: Vec<_> = list
            .iter()
            .map(|h| (h.depth, h.line, h.title.as_str()))
            .collect();
        assert_eq!(
            list,
            [
                (0, 1, "Início"),
                (1, 2, "A ação 🙂"),
                (2, 0, "Dois"),
                (3, 0, "Três"),
                (2, 5, "Fim")
            ]
        );
        assert_eq!(
            survey.outline[2].path,
            normalize(&folder.path().join("parts/two.tex"))
        );
        assert_eq!(messages(&survey), []);
    }

    #[test]
    fn names_that_nothing_defines_are_found_across_files() {
        let (_folder, survey) = project(&[
            (
                "main.tex",
                "\\documentclass{article}\\usepackage{graphicx}\n\\input{a}\\input{gone/b}\n\\ref{sec:é} ção \\ref{no} \\cite[p.~1]{knuth, ausente}\n\\bibliography{r}\\verb|\\ref{x}|",
            ),
            (
                "a.tex",
                "\\label{sec:é}\\label{sec:é}\n\\includegraphics{pic}\\includegraphics{example-image}",
            ),
            (
                "r.bib",
                "@book{knuth, title={TeX}, author={K}, year=1984, publisher={A}}\n@misc{knuth, title={x}}",
            ),
        ]);
        assert_eq!(
            messages(&survey),
            [
                (1, 16, "File not found: gone/b"),
                (2, 21, "Undefined reference: no"),
                (2, 44, "Undefined citation: ausente"),
                (0, 20, "Duplicate label: sec:é"),
                (1, 17, "File not found: pic"),
                (1, 6, "Duplicate key: knuth"),
            ]
        );
    }

    /// Every document of a folder, to look for false alarms: `DOCUMENTS=/usr/share/doc`.
    #[test]
    #[ignore = "reads the documents of this computer"]
    fn real_documents_have_few_problems() {
        let root = std::env::var_os("DOCUMENTS").expect("DOCUMENTS is a folder");
        let mut folders = vec![PathBuf::from(root)];
        let read = |path: &Path| fs::read_to_string(path).ok();
        let (mut count, mut problems) = (0, 0);
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    folders.push(path);
                } else if crate::project::compiles(&path)
                    && read(&path).is_some_and(|text| latex::standalone(&text))
                {
                    count += 1;
                    let start = std::time::Instant::now();
                    let found = survey(&path, &read);
                    problems += found.problems.len();
                    println!("{} {:?}", path.display(), start.elapsed());
                    for problem in found.problems.iter().take(6) {
                        println!("    {}:{}", problem.line + 1, problem.message);
                    }
                }
            }
        }
        println!("{count} documents, {problems} problems");
    }

    #[test]
    fn a_check_is_silent_when_it_cannot_be_sure() {
        let (_folder, survey) = project(&[(
            "main.tex",
            "\\documentclass{strange}\\newcommand{\\s}[1]{\\label{s:#1}}\n\\ref{s:a}\\cite{b}\\bibliography{elsewhere}\\toprule",
        )]);
        assert_eq!(messages(&survey), []);
    }

    #[test]
    fn a_command_asks_for_its_package_once() {
        let (_folder, survey) = project(&[(
            "main.tex",
            "\\documentclass{article}\n\\usepackage{mathtools, tikz}\\newcommand{\\bm}{b}\n\\toprule\\midrule \\begin{align}\\bm\\end{align}\\textcolor{red}{a}\n\\begin{tabularx}\\end{tabularx}",
        )]);
        let packages: Vec<_> = survey.problems.iter().filter_map(|p| p.package).collect();
        assert_eq!(packages, ["booktabs", "tabularx"]);
        assert_eq!(
            survey.problems[0].message,
            "\\toprule requires the package booktabs"
        );
    }

    #[test]
    fn typst_and_markdown_are_read_too() {
        let (_folder, survey) = project(&[
            (
                "main.typ",
                "= Ação <a>\n#include \"b.typ\"\n@a @c @k. `@code` // @no\n#image(\"x.png\") me@home.org\n#bibliography(\"r.bib\")",
            ),
            ("b.typ", "== Dois 🙂\n#figure[] <fig:é>\n@fig:é"),
            ("r.bib", "@misc{k, title={x}, author={y}, year=1}"),
        ]);
        let titles: Vec<_> = survey
            .outline
            .iter()
            .map(|h| (h.depth, h.title.as_str()))
            .collect();
        assert_eq!(titles, [(1, "Ação"), (2, "Dois 🙂")]);
        assert_eq!(
            messages(&survey),
            [
                (2, 4, "Undefined reference: c"),
                (3, 8, "File not found: x.png")
            ]
        );
        let (_folder, survey) = project(&[(
            "a.md",
            "# Um #\n```\n# no\n![](no.png)\n```\n### Três\n![á](fig%20a.png) ![](https://x.org/a.png)",
        )]);
        let titles: Vec<_> = survey
            .outline
            .iter()
            .map(|h| (h.depth, h.title.as_str()))
            .collect();
        assert_eq!(titles, [(1, "Um"), (3, "Três")]);
        assert_eq!(messages(&survey), [(6, 5, "File not found: fig%20a.png")]);
    }
}
