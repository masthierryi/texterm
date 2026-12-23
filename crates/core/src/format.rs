//! The language of a document, told by the name of its file. Menus, shortcuts,
//! colors and the compiler ask here before they assume LaTeX.
use std::{
    path::Path,
    sync::atomic::{AtomicBool, Ordering::Relaxed},
};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Format {
    /// Also a document that was never saved, and `.bib`, `.sty` and the like.
    Latex,
    Typst,
    Markdown,
    /// Any other text, or a format whose module is off.
    Plain,
}

/// Typst and Markdown are modules: Settings turns them off, and Markdown may
/// have only its PDF or only its fast mode.
static TYPST: AtomicBool = AtomicBool::new(true);
static MARKDOWN_PDF: AtomicBool = AtomicBool::new(true);
static MARKDOWN_FAST: AtomicBool = AtomicBool::new(true);

pub fn set_modules(c: &crate::config::Config) {
    let has = |part| c.enable_markdown && ["both", part].contains(&&*c.markdown_use);
    TYPST.store(c.enable_typst, Relaxed);
    MARKDOWN_PDF.store(has("pdf"), Relaxed);
    MARKDOWN_FAST.store(has("fast"), Relaxed);
}

impl Format {
    pub fn of(path: &Path) -> Self {
        match Self::by_name(path) {
            Self::Typst if !TYPST.load(Relaxed) => Self::Plain,
            Self::Markdown if !Self::Markdown.compiles() && !Self::Markdown.has_fast_mode() => {
                Self::Plain
            }
            format => format,
        }
    }

    /// The same, with every module on.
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
            Self::Latex => true,
            Self::Typst => TYPST.load(Relaxed),
            Self::Markdown => MARKDOWN_PDF.load(Relaxed),
            Self::Plain => false,
        }
    }

    /// Whether the fast mode draws it. Typst compiles so fast that its own
    /// PDF is the preview.
    pub fn has_fast_mode(self) -> bool {
        self == Self::Latex || self == Self::Markdown && MARKDOWN_FAST.load(Relaxed)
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

    /// Starts and ends of a commented line.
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
