//! Os módulos: as partes do programa que podem dormir.
//!
//! Um módulo dormindo não abre thread, não vigia arquivo, não carrega
//! dicionário nem guarda cache, e some da interface: painel, botão, menu,
//! atalho e aba de ajustes. Só a aba "Modules" dos ajustes mostra todos,
//! para que qualquer um possa acordar de novo. Nada é cortado do binário.
//!
//! Ideia central: `Modules` é um conjunto de bits, um por módulo, e a tabela
//! `LIST` diz o resto (chave no `config.toml`, nome, texto, valor inicial).
//! Entra pela tabela `[modules]` do `config.toml`; sai por `config.has(…)`,
//! que é a única pergunta que o resto do código faz.
//!
//! Trava: ao menos um formato fica acordado (`Modules::with_a_format`).
use serde::{Deserialize, Deserializer, Serialize, Serializer, ser::SerializeMap};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Module {
    Latex,
    Typst,
    Markdown,
    MarkdownPdf,
    MarkdownFast,
    Fast,
    Pdf,
    Autocomplete,
    Snippets,
    Linter,
    Folding,
    Symbols,
    Equations,
    Tables,
    References,
    Templates,
    Images,
    Tikz,
    Spelling,
    Grammar,
    History,
    Git,
    Ai,
    Collab,
    Sounds,
}
use Module::*;

/// Os três que não podem dormir ao mesmo tempo.
pub const FORMATS: [Module; 3] = [Latex, Typst, Markdown];

pub struct Info {
    pub module: Module,
    pub key: &'static str,
    pub name: &'static str,
    pub help: &'static str,
    pub group: &'static str,
    /// Se vem acordado na primeira vez.
    pub starts_on: bool,
    /// De quem é parte: dorme junto com ele.
    pub parent: Option<Module>,
    /// O que ele procura na rede, ou vazio. A lista do modo offline vem daqui.
    pub network: &'static str,
}

const fn info(
    module: Module,
    key: &'static str,
    group: &'static str,
    name: &'static str,
    help: &'static str,
) -> Info {
    Info {
        module,
        key,
        name,
        help,
        group,
        starts_on: true,
        parent: None,
        network: "",
    }
}

/// Na ordem do `enum`: `LIST[m as usize].module == m`.
#[rustfmt::skip]
pub const LIST: [Info; 25] = [
    info(Latex, "latex", "Formats", "LaTeX", "Recipes, SyncTeX, log and everything about .tex files"),
    Info { network: "Packages that a document imports from @preview, downloaded by the typst program",
        ..info(Typst, "typst", "Formats", "Typst", "Compiling and editing .typ files") },
    info(Markdown, "markdown", "Formats", "Markdown", "Editing .md files, by the two parts below"),
    Info { parent: Some(Markdown), network: "Pictures and styles that a document names by an address, read by pandoc",
        ..info(MarkdownPdf, "markdown_pdf", "Formats", "Markdown to PDF", "Compiling with Pandoc") },
    Info { parent: Some(Markdown),
        ..info(MarkdownFast, "markdown_fast", "Formats", "Markdown in Fast Mode", "Drawing the text itself, without compiling") },
    info(Fast, "fast_mode", "Views", "Fast Mode", "Formulas, tables and figures drawn in the text, and the live preview strip"),
    info(Pdf, "pdf_viewer", "Views", "Built-in PDF viewer", "The PDF beside the text, and the jumps between both"),
    info(Autocomplete, "autocomplete", "Writing helpers", "Autocomplete", "Suggestions of commands, citations, labels and files"),
    info(Snippets, "snippets", "Writing helpers", "Snippets", "Short triggers that become longer texts"),
    info(Linter, "linter", "Writing helpers", "Problems while typing", "Unclosed environments, missing files and repeated labels, before compiling"),
    info(Folding, "folding", "Writing helpers", "Folding", "Hiding sections and environments"),
    info(Symbols, "symbols", "Writing helpers", "Symbol palette", "Finding a symbol by its look or name"),
    info(Equations, "equations", "Writing helpers", "Equation editor", "Building a formula by clicking"),
    info(Tables, "tables", "Writing helpers", "Table and matrix editor", "Editing tables as a spreadsheet"),
    Info { network: "Searches in Crossref, arXiv, DOI and Zotero",
        ..info(References, "references", "Writing helpers", "Reference search", "Crossref, arXiv, DOI and Zotero") },
    info(Templates, "templates", "Writing helpers", "Template gallery", "Starting a document from a model"),
    info(Images, "images", "Writing helpers", "Pictures by paste and drop", "Saving a pasted or dropped picture and writing its figure"),
    info(Tikz, "tikz", "Writing helpers", "TikZ helpers", "Keeping compiled TikZ pictures and folding their code"),
    Info { network: "Dictionaries, downloaded once when chosen",
        ..info(Spelling, "spelling", "Checking", "Spell check", "Dictionaries in memory: about 20 MB for each language") },
    info(Grammar, "grammar", "Checking", "Grammar check", "Repeated words, agreement and other common slips, offline"),
    info(History, "history", "Project", "Version history", "Copies of the project while you write"),
    Info { network: "The remote of the repository, when you sync",
        ..info(Git, "git", "Project", "Git", "Commits, branches and sync") },
    Info { starts_on: false, network: "The address of the AI service, which may be this computer",
        ..info(Ai, "ai", "Project", "AI assistant", "Chat and suggestions, with a model that you choose") },
    Info { starts_on: false, network: "The people of the session, on this network or Tailscale",
        ..info(Collab, "collaboration", "Project", "Collaboration", "Writing together, with this computer as the server") },
    Info { starts_on: false,
        ..info(Sounds, "sounds", "Views", "Interface sounds", "Short sounds when a build ends or an error shows up") },
];

/// Quais módulos estão acordados: um bit para cada.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Modules(u32);

impl Default for Modules {
    fn default() -> Self {
        let on = |set, info: &Info| set | u32::from(info.starts_on) << info.module as u32;
        Self(LIST.iter().fold(0, on))
    }
}

impl Modules {
    pub const ALL: Self = Self((1 << LIST.len()) - 1);
    pub const NONE: Self = Self(0);

    /// Acordado, e a parte maior dele também.
    pub fn has(self, module: Module) -> bool {
        let parent = LIST[module as usize].parent;
        self.is_set(module) && parent.is_none_or(|parent| self.is_set(parent))
    }

    /// O valor guardado, mesmo que a parte maior durma.
    pub fn is_set(self, module: Module) -> bool {
        self.0 & 1 << module as u32 != 0
    }

    pub fn set(&mut self, module: Module, on: bool) {
        let bit = 1 << module as u32;
        self.0 = if on { self.0 | bit } else { self.0 & !bit };
    }

    pub fn with(mut self, module: Module, on: bool) -> Self {
        self.set(module, on);
        self
    }

    /// Markdown sem PDF e sem modo rápido não faz nada: conta como dormindo.
    pub fn has_format(self, format: Module) -> bool {
        let has_part = self.has(MarkdownPdf) || self.has(MarkdownFast);
        self.has(format) && (format != Markdown || has_part)
    }

    /// Sem nenhum formato o editor não teria o que editar: LaTeX volta.
    pub fn with_a_format(self) -> Self {
        let has_one = FORMATS.iter().any(|format| self.has_format(*format));
        if has_one {
            self
        } else {
            self.with(Latex, true)
        }
    }

    /// Se dormir agora deixaria o programa sem formato.
    pub fn is_last_format(self, module: Module) -> bool {
        let without = self.with(module, false);
        self.is_set(module) && without != without.with_a_format()
    }
}

impl Serialize for Modules {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(LIST.len()))?;
        for info in &LIST {
            map.serialize_entry(info.key, &self.is_set(info.module))?;
        }
        map.end()
    }
}

/// O que falta fica como na primeira vez, e nomes desconhecidos não contam.
impl<'de> Deserialize<'de> for Modules {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let table = toml::Table::deserialize(deserializer)?;
        let mut modules = Self::default();
        for info in &LIST {
            if let Some(on) = table.get(info.key).and_then(toml::Value::as_bool) {
                modules.set(info.module, on);
            }
        }
        Ok(modules.with_a_format())
    }
}

/// Cópia para quem não recebe a configuração, como `Format::of`, chamado em
/// laços por toda parte. O programa a renova a cada quadro.
#[cfg(not(any(test, feature = "testing")))]
mod published {
    use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
    static AWAKE: AtomicU32 = AtomicU32::new(super::Modules::ALL.0);
    pub fn set(bits: u32) {
        AWAKE.store(bits, Relaxed);
    }
    pub fn get() -> u32 {
        AWAKE.load(Relaxed)
    }
}

/// Os testes correm juntos no mesmo processo: cada thread tem a sua cópia.
#[cfg(any(test, feature = "testing"))]
mod published {
    use std::cell::Cell;
    thread_local!(static AWAKE: Cell<u32> = const { Cell::new(super::Modules::ALL.0) });
    pub fn set(bits: u32) {
        AWAKE.set(bits);
    }
    pub fn get() -> u32 {
        AWAKE.get()
    }
}

pub fn publish(modules: Modules) {
    published::set(modules.0);
}

pub fn awake() -> Modules {
    Modules(published::get())
}

#[test]
fn the_table_follows_the_enum() {
    for (index, info) in LIST.iter().enumerate() {
        assert_eq!(info.module as usize, index);
        assert_eq!(LIST.iter().filter(|other| other.key == info.key).count(), 1);
    }
}

#[test]
fn one_format_is_always_awake() {
    let read = |text: &str| toml::from_str::<Modules>(text).unwrap();
    let modules = read("latex = false\ntypst = false\nmarkdown = false\n'ação' = true");
    assert!(modules.has(Latex) && !modules.has(Typst));
    // Markdown com as duas partes dormindo não é um formato.
    let modules = read("latex = false\ntypst = false\nmarkdown_pdf = false\nmarkdown_fast = false");
    assert!(modules.has(Latex));
    let modules = read("latex = false\nmarkdown = false");
    assert!(!modules.has(Latex) && modules.is_last_format(Typst));
    assert!(!modules.has(MarkdownPdf) && modules.is_set(MarkdownPdf));
    assert!(!Modules::default().is_last_format(Latex));
    let text = toml::to_string(&modules).unwrap();
    assert_eq!(read(&text), modules);
}
