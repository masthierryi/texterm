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
    Outline,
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
pub const LIST: [Info; 26] = [
    info(Latex, "latex", "Formats", "LaTeX", "Compilation, SyncTeX and diagnostics for .tex files"),
    Info { network: "Packages imported from @preview, downloaded by the typst program",
        ..info(Typst, "typst", "Formats", "Typst", "Compilation and editing of .typ files") },
    info(Markdown, "markdown", "Formats", "Markdown", "Editing of .md files, with the two parts below"),
    Info { parent: Some(Markdown), network: "Remote images and styles referenced by a document, read by Pandoc",
        ..info(MarkdownPdf, "markdown_pdf", "Formats", "Markdown to PDF", "Compilation with Pandoc") },
    Info { parent: Some(Markdown),
        ..info(MarkdownFast, "markdown_fast", "Formats", "Markdown in Fast Mode", "Rendering in the editor, without compilation") },
    info(Fast, "fast_mode", "Views", "Fast Mode", "Formulas, tables and figures rendered in the editor, and the preview strip"),
    info(Pdf, "pdf_viewer", "Views", "Built-in PDF viewer", "PDF pane and synchronization with the source"),
    info(Autocomplete, "autocomplete", "Writing tools", "Autocomplete", "Completion of commands, citations, labels and files"),
    info(Snippets, "snippets", "Writing tools", "Snippets", "Text expansion from short triggers"),
    info(Linter, "linter", "Writing tools", "Diagnostics while typing", "Unclosed environments, missing files and packages, and references that nothing defines"),
    info(Folding, "folding", "Writing tools", "Folding", "Collapsing of sections and environments"),
    info(Outline, "outline", "Writing tools", "Outline", "The titles of the document, across its files"),
    info(Symbols, "symbols", "Writing tools", "Symbol palette", "Symbol search by appearance or name"),
    info(Equations, "equations", "Writing tools", "Equation editor", "Assisted construction of formulas"),
    info(Tables, "tables", "Writing tools", "Table and matrix editor", "Spreadsheet-style editing of tables"),
    Info { network: "Searches in Crossref, arXiv, DOI, Zotero and Mendeley",
        ..info(References, "references", "Writing tools", "Reference search", "Crossref, arXiv, DOI, Zotero and Mendeley") },
    Info { network: "The template gallery, when its list is opened",
        ..info(Templates, "templates", "Writing tools", "Templates", "Projects created from a template") },
    info(Images, "images", "Writing tools", "Pasted and dropped images", "Saves the image and inserts its figure"),
    info(Tikz, "tikz", "Writing tools", "TikZ tools", "Drawings in another program, cache of compiled pictures and collapsing of their code"),
    Info { network: "Dictionaries, downloaded once when selected",
        ..info(Spelling, "spelling", "Proofreading", "Spell check", "Dictionaries loaded in memory, about 20 MB per language") },
    info(Grammar, "grammar", "Proofreading", "Grammar check", "Repeated words, agreement and other frequent errors, offline"),
    info(History, "history", "Project", "Version history", "Periodic snapshots of the project"),
    Info { network: "The remote of the repository, on synchronization",
        ..info(Git, "git", "Project", "Git", "Commits, branches and synchronization") },
    Info { starts_on: false, network: "The address of the AI service, which may be local",
        ..info(Ai, "ai", "Project", "AI assistant", "Chat and suggestions with the selected model") },
    Info { starts_on: false, network: "Participants of the session, on Tailscale or, in a direct session, on any network, with the help of a relay",
        ..info(Collab, "collaboration", "Project", "Collaboration", "Simultaneous editing, hosted by this computer") },
    Info { starts_on: false,
        ..info(Sounds, "sounds", "Views", "Interface sounds", "Notification at the end of a build or on an error") },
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
