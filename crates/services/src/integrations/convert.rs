//! Brings documents of other programs, and takes the document to them, with Pandoc.
//!
//! No conversion is perfect, so what did not cross is part of the answer: Pandoc says what
//! it skipped, and here that becomes a short list.
//!
//! The idea: nothing of the document is trusted. A LaTeX file may name any file of the computer
//! and any address, and Pandoc would open them. So the document is read in two steps. First
//! Pandoc turns the text into a tree inside its `--sandbox`, where it opens nothing else.
//! Then the figures of the tree are looked at here: the ones inside the project stay, the
//! rest becomes a note. Only then the tree is written in the other format, with the network
//! closed. An imported file is read inside the sandbox too.
//!
//! In: the main file and where to write, or the file of the other program. Out: the new
//! file and the list of losses. It takes seconds: it is for a background thread.
use crate::{
    files::paths::{confined_path, relative_to},
    format::Format,
};
use regex::Regex;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::LazyLock,
    time::{Duration, Instant},
};

/// The extension and the name Pandoc gives to it.
pub const TARGETS: [(&str, &str); 10] = [
    ("docx", "docx"),
    ("odt", "odt"),
    ("html", "html"),
    ("epub", "epub"),
    ("pptx", "pptx"),
    ("rtf", "rtf"),
    ("tex", "latex"),
    ("typ", "typst"),
    ("md", "markdown"),
    ("txt", "plain"),
];
pub const SOURCES: [(&str, &str); 12] = [
    ("docx", "docx"),
    ("odt", "odt"),
    ("html", "html"),
    ("htm", "html"),
    ("epub", "epub"),
    ("rtf", "rtf"),
    ("ipynb", "ipynb"),
    ("org", "org"),
    ("rst", "rst"),
    ("tex", "latex"),
    ("typ", "typst"),
    ("md", "markdown"),
];
const PATIENCE: Duration = Duration::from_secs(120);
/// How many different losses the list shows.
const SHOWN: usize = 30;

fn named<const N: usize>(list: [(&str, &'static str); N], path: &Path) -> Option<&'static str> {
    let extension = path.extension()?.to_str()?.to_lowercase();
    let found = list.into_iter().find(|(own, _)| *own == extension);
    found.map(|(_, name)| name)
}

fn language(format: Format) -> &'static str {
    match format {
        Format::Typst => "typst",
        Format::Markdown => "markdown",
        Format::Latex | Format::Plain => "latex",
    }
}

/// Runs Pandoc with nothing to ask the network, and gives what it said it lost.
fn run(pandoc: &Path, folder: &Path, log: &Path, arguments: &[&str]) -> Result<Vec<Value>, String> {
    let said = log.with_extension("txt");
    let errors = fs::File::create(&said).map_err(|error| error.to_string())?;
    let mut command = Command::new(pandoc);
    command
        .args(["--verbose", "--log"])
        .arg(log)
        .args(arguments)
        .current_dir(folder)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(errors);
    crate::network::cut(&mut command);
    // Without a locale Pandoc does not find a file with an accent in its name.
    #[cfg(target_os = "linux")]
    command.env("LC_ALL", "C.UTF-8");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000); // CREATE_NO_WINDOW
    }
    let mut child = command.spawn().map_err(|error| error.to_string())?;
    let limit = Instant::now() + PATIENCE;
    let status = loop {
        match child.try_wait().map_err(|error| error.to_string())? {
            Some(status) => break status,
            None if Instant::now() > limit => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("The conversion took too long and was stopped.".into());
            }
            None => std::thread::sleep(Duration::from_millis(20)),
        }
    };
    if !status.success() {
        let said = fs::read_to_string(&said).unwrap_or_default();
        if said.contains("--sandbox") {
            return Err("Install Pandoc 2.15 or later to convert documents.".into());
        }
        let is_reason = |line: &&str| !line.starts_with('[') && !line.trim().is_empty();
        let reason: Vec<_> = said.lines().filter(is_reason).take(3).collect();
        let reason = crate::privacy::redact(&reason.join(" "));
        return Err(format!("Pandoc stopped: {reason}"));
    }
    let log = fs::read(log).ok();
    let log = log.and_then(|text| serde_json::from_slice(&text).ok());
    Ok(log.unwrap_or_default())
}

/// Writes the document in another format. `draw` turns a PDF figure into a PNG, for the
/// formats that show no PDF.
pub fn export(
    pandoc: &Path,
    main: &Path,
    root: &Path,
    out: &Path,
    draw: impl Fn(&Path, &Path) -> bool,
) -> Result<Vec<String>, String> {
    let to = named(TARGETS, out).ok_or("texterm does not know this format.")?;
    let say = |error: io::Error| error.to_string();
    let folder = main.parent().unwrap_or(Path::new("."));
    let from = language(Format::of(main));
    let apart = tempfile::tempdir().map_err(say)?;
    let place = |name: &str| apart.path().join(name);
    let mut losses = Losses::default();

    let text = fs::read_to_string(main).map_err(say)?;
    let text = match from {
        "latex" => join_parts(&text, folder, root, 0),
        _ => text,
    };
    fs::write(place("document"), &text).map_err(say)?;
    let (document, tree) = (place("document"), place("tree.json"));
    let (document, tree) = (document.to_string_lossy(), tree.to_string_lossy());
    let read = [
        "--sandbox",
        "-f",
        from,
        "-t",
        "json",
        "-o",
        &tree,
        &document,
    ];
    losses.read(&run(pandoc, folder, &place("read.json"), &read)?);

    let mut parsed: Value = fs::read(place("tree.json"))
        .ok()
        .and_then(|text| serde_json::from_slice(&text).ok())
        .ok_or("Pandoc gave a tree that texterm cannot read.")?;
    let figures = Figures {
        folder,
        root,
        apart: apart.path(),
        shows_pdf: matches!(to, "latex" | "typst"),
        others: figure_folders(&text),
    };
    figures.check(&mut parsed, &draw, &mut losses);
    let books = bibliographies(&mut parsed, folder, root);
    fs::write(place("tree.json"), parsed.to_string()).map_err(say)?;

    let out = out.to_string_lossy();
    let mut write = vec!["-f", "json", "-t", to, "--standalone", "-o", &out, &tree];
    if to == "html" {
        write.extend(["--mathml", "--embed-resources"]);
    }
    let books: Vec<_> = books
        .iter()
        .map(|book| format!("--bibliography={}", book.display()))
        .collect();
    if !books.is_empty() && !matches!(to, "latex" | "typst") {
        write.push("--citeproc");
        write.extend(books.iter().map(String::as_str));
    }
    losses.read(&run(pandoc, folder, &place("write.json"), &write)?);
    Ok(losses.told())
}

/// Reads a file of another program as a new document in `folder`, never over another.
pub fn import(
    pandoc: &Path,
    file: &Path,
    folder: &Path,
    format: Format,
) -> Result<(PathBuf, Vec<String>), String> {
    let from = named(SOURCES, file).ok_or("texterm does not know this format.")?;
    let say = |error: io::Error| error.to_string();
    let apart = tempfile::tempdir().map_err(say)?;
    let stem = file.file_stem().unwrap_or_default().to_string_lossy();
    let stem: String = stem
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '-' })
        .collect();
    let stem = stem.trim_matches('-');
    let stem = if stem.is_empty() { "document" } else { stem };
    let names = std::iter::once(stem.to_owned()).chain((2..).map(|n| format!("{stem}-{n}")));
    let is_free = |name: &String| {
        !folder
            .join(name)
            .with_extension(format.extension())
            .exists()
            && !folder.join(format!("{name}-media")).exists()
    };
    let name = names.into_iter().find(is_free).unwrap();
    let out = folder.join(&name).with_extension(format.extension());
    let media = format!("--extract-media={name}-media");
    let (file, written) = (file.to_string_lossy(), out.to_string_lossy());
    let mut losses = Losses::default();
    let to = language(format);
    let arguments = [
        "--sandbox",
        "-f",
        from,
        "-t",
        to,
        "--standalone",
        "--columns=90",
        &media,
        "-o",
        &written,
        &file,
    ];
    losses.read(&run(
        pandoc,
        folder,
        &apart.path().join("log.json"),
        &arguments,
    )?);

    // The review of Word has no place in the new text: count what stays behind.
    if from == "docx" {
        let tree = apart.path().join("tree.json");
        let tree_name = tree.to_string_lossy();
        let review = [
            "--sandbox",
            "--track-changes=all",
            "-f",
            from,
            "-t",
            "json",
            "-o",
            &tree_name,
            &file,
        ];
        run(pandoc, folder, &apart.path().join("review.json"), &review)?;
        let text = fs::read_to_string(tree).unwrap_or_default();
        let count = |class: &str| text.matches(&format!("[\"{class}\"]")).count();
        losses.add(
            "Comments left out: {}",
            &count("comment-start").to_string(),
            count("comment-start"),
        );
        let changes = count("insertion") + count("deletion");
        losses.add(
            "Tracked changes accepted: {}",
            &changes.to_string(),
            changes,
        );
    }
    let text = fs::read_to_string(&out).map_err(say)?;
    for kind in ["emf", "wmf"] {
        let count = text.matches(&format!(".{kind}")).count();
        losses.add(
            "Figures in a format of Windows, which have to be converted: {}",
            kind,
            count,
        );
    }
    Ok((out, losses.told()))
}

/// The document with the files of `\input` and `\include` in their places, when they are in
/// the project. Pandoc says the names of the ones that stay.
fn join_parts(text: &str, folder: &Path, root: &Path, depth: usize) -> String {
    static PART: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\\(?:input|include|subfile)\s*\{([^{}%\\]+)\}").unwrap());
    let mut whole = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        let comment = line
            .char_indices()
            .find(|(at, c)| *c == '%' && !line[..*at].ends_with('\\'));
        let (code, rest) = line.split_at(comment.map_or(line.len(), |(at, _)| at));
        whole += &PART.replace_all(code, |found: &regex::Captures<'_>| {
            let part = inside(folder, root, found[1].trim(), &["tex", ""]).filter(|_| depth < 10);
            let part = part.and_then(|path| fs::read_to_string(path).ok());
            match part {
                Some(part) => join_parts(&part, folder, root, depth + 1),
                None => found[0].to_owned(),
            }
        });
        whole += rest;
    }
    whole
}

/// The file a document names, if it exists inside the project.
fn inside(folder: &Path, root: &Path, name: &str, extensions: &[&str]) -> Option<PathBuf> {
    let start = relative_to(folder, root);
    extensions.iter().find_map(|extension| {
        let name = match extension.is_empty() {
            true => name.to_owned(),
            false => format!("{name}.{extension}"),
        };
        let path = crate::files::paths::normalize(&start.join(name));
        confined_path(root, &path)
            .ok()
            .filter(|path| path.is_file())
    })
}

/// `\graphicspath{{figures/}{img/}}`
fn figure_folders(text: &str) -> Vec<String> {
    static FOLDERS: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\\graphicspath\s*\{((?:\s*\{[^{}]*\})+)\s*\}").unwrap());
    let found = FOLDERS
        .captures(text)
        .map_or(String::new(), |found| found[1].to_owned());
    let folders = found
        .split(['{', '}'])
        .map(str::trim)
        .filter(|name| !name.is_empty());
    folders.map(str::to_owned).collect()
}

struct Figures<'a> {
    folder: &'a Path,
    root: &'a Path,
    /// Where the drawn ones go.
    apart: &'a Path,
    shows_pdf: bool,
    others: Vec<String>,
}

impl Figures<'_> {
    /// Goes through the tree: each figure points to a file of the project or is a note.
    fn check(&self, tree: &mut Value, draw: &impl Fn(&Path, &Path) -> bool, losses: &mut Losses) {
        match tree {
            Value::Array(items) => items
                .iter_mut()
                .for_each(|item| self.check(item, draw, losses)),
            Value::Object(fields) if fields.get("t") == Some(&json!("Image")) => {
                let name = fields["c"][2][0].as_str().unwrap_or_default().to_owned();
                match self.place(&name, draw) {
                    Some(path) => fields["c"][2][0] = json!(path),
                    None => {
                        losses.add("Figure not found in the project: {}", &name, 1);
                        *tree = json!({"t": "Str", "c": format!("[{name}]")});
                    }
                }
            }
            Value::Object(fields) => {
                fields
                    .values_mut()
                    .for_each(|item| self.check(item, draw, losses));
            }
            _ => {}
        }
    }

    fn place(&self, name: &str, draw: &impl Fn(&Path, &Path) -> bool) -> Option<String> {
        let kinds = ["", "png", "jpg", "jpeg", "pdf", "svg", "gif", "webp"];
        let folders = std::iter::once("").chain(self.others.iter().map(String::as_str));
        let names = folders.map(|folder| Path::new(folder).join(name));
        let mut found = names
            .filter_map(|name| inside(self.folder, self.root, &name.to_string_lossy(), &kinds));
        let path = found.next()?;
        let is_pdf = path
            .extension()
            .is_some_and(|kind| kind.eq_ignore_ascii_case("pdf"));
        if !is_pdf || self.shows_pdf {
            // For a text format, the name as it is written in a document of this folder.
            let near = relative_to(&path, self.folder);
            return Some(near.to_string_lossy().replace('\\', "/"));
        }
        let key = crate::files::sha256_hex(path.to_string_lossy().as_bytes());
        let drawn = self.apart.join(format!("{}.png", &key[..16]));
        (drawn.exists() || draw(&path, &drawn)).then(|| drawn.to_string_lossy().into_owned())
    }
}

/// Takes the names of the bibliographies out of the tree and gives the ones in the project.
fn bibliographies(tree: &mut Value, folder: &Path, root: &Path) -> Vec<PathBuf> {
    fn words(value: &Value, found: &mut Vec<String>) {
        match value {
            Value::Object(fields) if fields.get("t") == Some(&json!("Str")) => {
                found.extend(fields["c"].as_str().map(str::to_owned));
            }
            Value::Object(fields) => {
                // Without quotes a name with `_` may come as a string of the metadata.
                if fields.get("t") == Some(&json!("MetaString")) {
                    found.extend(fields["c"].as_str().map(str::to_owned));
                }
                fields.values().for_each(|value| words(value, found));
            }
            Value::Array(items) => items.iter().for_each(|value| words(value, found)),
            _ => {}
        }
    }
    let mut names = Vec::new();
    if let Some(meta) = tree["meta"].as_object_mut()
        && let Some(value) = meta.remove("bibliography")
    {
        words(&value, &mut names);
    }
    let names = names.iter().flat_map(|name| name.split(','));
    names
        .filter_map(|name| inside(folder, root, name.trim(), &["", "bib"]))
        .collect()
}

/// What did not cross, each once, with how many times.
#[derive(Default)]
struct Losses(BTreeMap<(&'static str, String), usize>);

impl Losses {
    fn add(&mut self, pattern: &'static str, what: &str, count: usize) {
        if count > 0 {
            *self.0.entry((pattern, what.to_owned())).or_default() += count;
        }
    }

    /// The log of Pandoc: a list of objects, each with its `type`.
    fn read(&mut self, log: &[Value]) {
        for entry in log {
            let text = |field: &str| entry[field].as_str().unwrap_or_default();
            match text("type") {
                "SkippedContent" => {
                    if let Some(what) = skipped(text("contents")) {
                        self.add("Not converted: {}", &what, 1);
                    }
                }
                "CouldNotLoadIncludeFile" => {
                    // Packages are read by TeX, not by Pandoc.
                    let path = text("path");
                    if ![".sty", ".cls", ".def"]
                        .iter()
                        .any(|kind| path.ends_with(kind))
                    {
                        self.add("File not found in the project: {}", path, 1);
                    }
                }
                "CouldNotConvertTeXMath" => {
                    self.add("Formula kept as LaTeX: {}", text("contents"), 1)
                }
                "CouldNotFetchResource" => {
                    self.add("Figure not found in the project: {}", text("path"), 1)
                }
                "CiteprocWarning" => self.add("Bibliography: {}", text("message"), 1),
                "ReferenceNotFound" => self.add("Reference to nothing: {}", text("contents"), 1),
                _ => {}
            }
        }
    }

    fn told(self) -> Vec<String> {
        let count = self.0.len();
        let one = |((pattern, what), times): ((&str, String), usize)| {
            let short: String = what.chars().take(80).collect();
            let text = pattern.replace("{}", &short);
            match times {
                1 => text,
                // The number is the count itself.
                _ if what == times.to_string() => text,
                _ => format!("{text} (×{times})"),
            }
        };
        let mut told: Vec<_> = self.0.into_iter().map(one).take(SHOWN).collect();
        if count > SHOWN {
            told.push(format!("And {} more.", count - SHOWN));
        }
        told
    }
}

/// The command or environment that was skipped; `None` for what has no content.
fn skipped(contents: &str) -> Option<String> {
    const EMPTY: [&str; 14] = [
        "\\maketitle",
        "\\label",
        "\\tableofcontents",
        "\\centering",
        "\\clearpage",
        "\\newpage",
        "\\noindent",
        "\\hline",
        "\\pagestyle",
        "\\thispagestyle",
        "\\vspace",
        "\\hspace",
        "\\bibliographystyle",
        "\\setlength",
    ];
    let contents = contents.trim();
    if contents.starts_with("\\end{") || contents.is_empty() {
        return None;
    }
    if let Some(environment) = contents.strip_prefix("\\begin{") {
        return Some(environment.split('}').next()?.to_owned());
    }
    let end = contents[1..].find(|c: char| !c.is_alphabetic() && c != '@');
    let name = &contents[..end.map_or(contents.len(), |end| end + 1)];
    match contents.starts_with('\\') {
        true if EMPTY.contains(&name) => None,
        true => Some(name.to_owned()),
        false => Some(contents.lines().next()?.to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_document_is_joined_only_with_its_own_files() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().join("tese");
        fs::create_dir_all(root.join("capítulos")).unwrap();
        fs::write(folder.path().join("secret.tex"), "segredo").unwrap();
        fs::write(root.join("capítulos/um.tex"), "Um. \\input{capítulos/dois}").unwrap();
        fs::write(
            root.join("capítulos/dois.tex"),
            "Dois. \\input{capítulos/um}",
        )
        .unwrap();
        let text = "\\input{capítulos/um.tex} 100\\% % \\input{capítulos/dois}\n\\input{../secret}\\input{/etc/passwd}\n";
        let whole = join_parts(text, &root, &root, 0);
        assert!(whole.starts_with("Um. Dois. Um."), "{whole}");
        assert!(
            whole.contains("100\\% % \\input{capítulos/dois}\n"),
            "a comment stays one"
        );
        assert!(whole.ends_with("\\input{../secret}\\input{/etc/passwd}\n"));
        assert!(
            !whole.contains("segredo") && whole.len() < 2000,
            "a circle ends"
        );
        assert_eq!(
            figure_folders("\\graphicspath{{figuras/}{ img }}"),
            ["figuras/", "img"]
        );
    }

    #[test]
    fn the_log_becomes_a_short_list() {
        let mut losses = Losses::default();
        let skipped = |text: &str| json!({"type": "SkippedContent", "contents": text});
        losses.read(&[
            skipped("\\maketitle"),
            skipped("\\begin{tikzpicture}\\draw (0,0);\\end{tikzpicture}"),
            skipped("\\begin{tikzpicture}[x=1]"),
            skipped("\\end{tikzpicture}"),
            skipped("\\foo{ação 🙂}"),
            json!({"type": "CouldNotLoadIncludeFile", "path": "amsmath.sty"}),
            json!({"type": "CouldNotLoadIncludeFile", "path": "/etc/passwd.tex"}),
        ]);
        losses.add("Comments left out: {}", "2", 2);
        assert_eq!(
            losses.told(),
            [
                "Comments left out: 2",
                "File not found in the project: /etc/passwd.tex",
                "Not converted: \\foo",
                "Not converted: tikzpicture (×2)",
            ]
        );
    }

    /// With the Pandoc of this computer: a document that tries to read what is not its own,
    /// taken to Word and brought back.
    #[test]
    #[ignore = "Requires Pandoc"]
    fn to_word_and_back() {
        let pandoc = crate::programs::find("pandoc", "").expect("Pandoc");
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().join("tese");
        fs::create_dir_all(root.join("figuras")).unwrap();
        // A gray pixel, as PNG; the PDF is drawn as one.
        let png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\0\0\0\0:~\x9bU\0\0\0\nIDATx\x9cc`\0\0\0\x02\0\x01H\xaf\xa4q\0\0\0\0IEND\xaeB`\x82";
        fs::write(root.join("figuras/maré.png"), png).unwrap();
        fs::write(root.join("figuras/curva.pdf"), "%PDF-1.4").unwrap();
        fs::write(folder.path().join("fora.png"), png).unwrap();
        fs::write(folder.path().join("fora.tex"), "SEGREDO").unwrap();
        fs::write(
            root.join("refs.bib"),
            "@book{knuth, title={The TeXbook}, author={Knuth, Donald}, year=1984}",
        )
        .unwrap();
        fs::write(root.join("cap.tex"), "Capítulo \\textbf{dois}, ação 🙂.").unwrap();
        let main = root.join("main.tex");
        let text = r"\documentclass{article}
\usepackage{graphicx}\graphicspath{{figuras/}}
\title{Marés}\author{Zé}
\begin{document}\maketitle
\section{Um} Texto com $x \in \mathbb{R}$, \foo{algo} e \cite{knuth}.
\includegraphics{maré} \includegraphics{curva.pdf}
\includegraphics{../fora} \includegraphics{https://example.org/x.png}
\input{cap} \input{../fora}
\begin{tikzpicture}\draw (0,0)--(1,1);\end{tikzpicture}
\bibliography{refs}
\end{document}";
        fs::write(&main, text).unwrap();
        let out = folder.path().join("saída.docx");
        let draw = |from: &Path, to: &Path| {
            // Another content, or Word would keep one figure for both.
            let drawn = [&png[..], b" "].concat();
            from.ends_with("curva.pdf") && fs::write(to, drawn).is_ok()
        };
        let losses = export(&pandoc, &main, &root, &out, draw)
            .unwrap()
            .join("\n");

        for expected in [
            "\\foo",
            "tikzpicture",
            "https://example.org/x.png",
            "../fora",
        ] {
            assert!(losses.contains(expected), "{expected}: {losses}");
        }

        let place = folder.path().join("volta");
        fs::create_dir(&place).unwrap();
        for (format, bold) in [
            (Format::Latex, "\\textbf{dois}"),
            (Format::Markdown, "**dois**"),
        ] {
            let (file, _) = import(&pandoc, &out, &place, format).unwrap();
            let text = fs::read_to_string(&file).unwrap();
            for expected in [bold, "ação 🙂", "Knuth", "1984", "-media/"] {
                assert!(text.contains(expected), "{expected}: {text}");
            }
            assert!(!text.contains("SEGREDO"));
        }
        let media = fs::read_dir(place.join("saída-media/media"))
            .unwrap()
            .count();
        assert_eq!(
            media, 2,
            "the figure and the drawn one, and nothing from outside"
        );
        let (again, _) = import(&pandoc, &out, &place, Format::Latex).unwrap();
        assert!(again.ends_with("saída-3.tex"));
        assert!(import(&pandoc, &root.join("refs.bib"), &place, Format::Latex).is_err());
        let error = import(
            &pandoc,
            &folder.path().join("nada.docx"),
            &place,
            Format::Latex,
        );
        assert!(error.unwrap_err().starts_with("Pandoc stopped"));

        for name in [
            "a.odt", "a.html", "a.epub", "a.rtf", "a.typ", "a.md", "a.txt", "a.pptx",
        ] {
            let out = folder.path().join(name);
            export(&pandoc, &main, &root, &out, draw).unwrap();
            assert!(out.metadata().unwrap().len() > 50, "{name}");
        }
    }
}
