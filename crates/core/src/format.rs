//! The language of a document, told by the name of the file.
//!
//! The idea: menus, shortcuts, colors and compiler ask here before assuming LaTeX, and so
//! a new format is a new variant and not an `if` on each screen. In: a path, or the text.
//! Out: the `Format`, the stretches of code and the titles.
use crate::{
    latex::Landmark,
    modules::{self, Module},
};
use regex::Regex;
use std::{borrow::Cow, ops::Range, path::Path, sync::LazyLock};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Format {
    /// Also `.bib`, `.sty` and the like.
    Latex,
    Typst,
    Markdown,
    /// Any other text, or a format whose module sleeps.
    Plain,
}

impl Format {
    pub fn of(path: &Path) -> Self {
        match Self::by_name(path) {
            format if format.is_awake() => format,
            _ => Self::Plain,
        }
    }

    /// The languages whose module is awake.
    pub fn all_awake() -> impl Iterator<Item = Self> {
        [Self::Latex, Self::Typst, Self::Markdown]
            .into_iter()
            .filter(|format| format.is_awake())
    }

    /// The language of a document that has no name yet.
    pub fn untitled() -> Self {
        Self::all_awake().next().unwrap_or(Self::Plain)
    }

    fn is_awake(self) -> bool {
        let module = match self {
            Self::Latex => Module::Latex,
            Self::Typst => Module::Typst,
            Self::Markdown => Module::Markdown,
            Self::Plain => return true,
        };
        modules::awake().has_format(module)
    }

    /// The same, with all the modules awake.
    pub fn by_name(path: &Path) -> Self {
        let extension = path.extension().map(|e| e.to_ascii_lowercase());
        match extension.as_deref().and_then(|e| e.to_str()) {
            Some("typ") => Self::Typst,
            Some("md" | "markdown") => Self::Markdown,
            Some(
                "tex" | "ltx" | "latex" | "sty" | "cls" | "bib" | "bst" | "bbx" | "cbx" | "lbx"
                | "def" | "cfg" | "clo" | "fd" | "dtx" | "ins" | "tikz" | "pgf" | "pgfplots",
            ) => Self::Latex,
            _ => Self::Plain,
        }
    }

    /// Whether it becomes a PDF.
    pub fn compiles(self) -> bool {
        match self {
            Self::Latex | Self::Typst => self.is_awake(),
            Self::Markdown => modules::awake().has(Module::MarkdownPdf),
            Self::Plain => false,
        }
    }

    /// Whether Fast Mode draws it. Typst compiles so quickly that the PDF itself is the
    /// preview.
    pub fn has_fast_mode(self) -> bool {
        let awake = modules::awake();
        match self {
            Self::Latex => awake.has(Module::Fast) && self.is_awake(),
            Self::Markdown => awake.has(Module::Fast) && awake.has(Module::MarkdownFast),
            _ => false,
        }
    }

    /// Text for people, even if it does not compile.
    pub fn is_prose(self) -> bool {
        matches!(self, Self::Typst | Self::Markdown)
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Latex => "LaTeX",
            Self::Typst => "Typst",
            Self::Markdown => "Markdown",
            Self::Plain => "text",
        }
    }

    /// The name of a new document.
    pub fn extension(self) -> &'static str {
        match self {
            Self::Latex => "tex",
            Self::Typst => "typ",
            Self::Markdown => "md",
            Self::Plain => "txt",
        }
    }

    /// The beginning and the end of a commented line.
    pub fn comment(self) -> Option<(&'static str, &'static str)> {
        match self {
            Self::Latex => Some(("%", "")),
            Self::Typst => Some(("//", "")),
            Self::Markdown => Some(("<!--", "-->")),
            Self::Plain => None,
        }
    }

    /// Whether what is between `$` is LaTeX.
    pub fn has_latex_math(self) -> bool {
        matches!(self, Self::Latex | Self::Markdown)
    }
}

/// The lines between ``` marks, with them, and a YAML header.
pub fn code_lines<'a>(
    lines: impl Iterator<Item = Cow<'a, str>>,
    format: Format,
) -> Vec<Range<usize>> {
    let mut found = Vec::new();
    if !matches!(format, Format::Markdown | Format::Typst) {
        return found;
    }
    let mut open: Option<(usize, String)> = None;
    let mut count = 0;
    for (line, text) in lines.enumerate() {
        count = line + 1;
        let starts = |mark: char| text.chars().find(|c| !c.is_whitespace()) == Some(mark);
        let is_header = line == 0 && format == Format::Markdown && starts('-');
        let in_header = open.as_ref().is_some_and(|(_, mark)| mark == "---");
        if !(starts('`') || starts('~') || is_header || in_header) {
            continue;
        }
        let text = text.trim();
        if let Some((start, mark)) = &open {
            let is_end = text.starts_with(mark.as_str())
                && text.trim_start_matches(&mark[..1]).is_empty()
                || in_header && text == "...";
            if is_end {
                found.push(*start..line + 1);
                open = None;
            }
            continue;
        }
        let mark: String = text.chars().take_while(|c| text.starts_with(*c)).collect();
        // ```one line``` closes itself.
        let is_open = mark.len() > 2 && !text[mark.len()..].contains(&mark);
        if is_open && (mark.starts_with(['`', '~']) || is_header && text == "---") {
            open = Some((line, mark));
        }
    }
    if let Some((start, mark)) = open
        && mark != "---"
    {
        found.push(start..count);
    }
    found
}

/// `= Title` and `# Title`: the depth of a title.
pub fn heading(line: &str, format: Format) -> Option<usize> {
    let sign = match format {
        Format::Markdown => '#',
        Format::Typst => '=',
        _ => return None,
    };
    let line = line.trim_start();
    let depth = line.chars().take_while(|c| *c == sign).count();
    let has_text = line[depth..].starts_with([' ', '\t']);
    (depth > 0 && (format == Format::Typst || depth < 7) && has_text).then_some(depth)
}

/// The titles and the labels of a file, with the lines.
pub fn landmarks(format: Format, text: &str) -> Vec<(usize, Landmark, String)> {
    static LABEL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<([\w:.-]+)>").unwrap());
    if format == Format::Latex {
        return crate::latex::landmarks(text);
    }
    let code = code_lines(text.lines().map(Cow::from), format);
    let mut found = Vec::new();
    for (line, text) in text.lines().enumerate() {
        if code.iter().any(|lines| lines.contains(&line)) {
            continue;
        }
        if heading(text, format).is_some() {
            let title = text.trim_start().trim_start_matches(['#', '=']);
            let title = match format {
                Format::Typst => LABEL.replace_all(title, "").trim().to_owned(),
                _ => title.trim().trim_end_matches('#').trim().to_owned(),
            };
            found.push((line, Landmark::Section, title));
        }
        if format == Format::Typst && !text.trim_start().starts_with("//") {
            for label in LABEL.captures_iter(text) {
                found.push((line, Landmark::Label, label[1].to_owned()));
            }
        }
    }
    found
}

#[test]
fn titles_and_labels_of_every_format() {
    let list = |format, text| {
        let found = landmarks(format, text);
        found
            .into_iter()
            .map(|(line, _, text)| (line, text))
            .collect::<Vec<_>>()
    };
    let own = |line: usize, text: &str| (line, text.to_owned());
    assert_eq!(
        list(Format::Markdown, "# Ação #\n```\n# não\n```\n### 🙂"),
        [own(0, "Ação"), own(4, "🙂")]
    );
    assert_eq!(
        list(Format::Typst, "= Título <sec:é>\n== B <sec:b>\n// <c>"),
        [
            own(0, "Título"),
            own(0, "sec:é"),
            own(1, "B"),
            own(1, "sec:b")
        ]
    );
    assert_eq!(list(Format::Latex, "\\section{X}"), [own(0, "X")]);
}

#[test]
fn headings_have_depth() {
    assert_eq!(heading("## Ação", Format::Markdown), Some(2));
    assert_eq!(heading("#tag", Format::Markdown), None);
    assert_eq!(heading("=== 🙂", Format::Typst), Some(3));
    assert_eq!(heading("# x", Format::Typst), None);
}

#[test]
fn the_name_of_the_file_tells_the_format() {
    for (name, format) in [
        ("ação.TEX", Format::Latex),
        ("Makefile", Format::Plain),
        ("a.b.typ", Format::Typst),
        ("LEIA-ME 🙂.md", Format::Markdown),
        ("notas.txt", Format::Plain),
        ("refs.bib", Format::Latex),
    ] {
        assert_eq!(Format::by_name(Path::new(name)), format, "{name}");
    }
}
