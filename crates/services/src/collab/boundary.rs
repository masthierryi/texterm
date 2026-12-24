//! O que de um projeto pode atravessar a rede.
//!
//! Ideia central: um arquivo tem um nome portátil, em UTF-8, com `/`, a partir da raiz,
//! e que valha em qualquer sistema: nada de `CON`, de ponto no fim ou de dois nomes que
//! só mudam a maiúscula. Os produtos da compilação e os segredos (`.git`, `texmf.cnf`)
//! nunca atravessam. Entra: um caminho. Sai: o nome portátil, ou uma recusa.
use crate::files::paths;
use std::{
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
};

pub const FILE_LIMIT: u64 = 16 * 1024 * 1024;
pub const SNAPSHOT_LIMIT: u64 = 128 * 1024 * 1024;

pub fn check_size(size: u64, other: u64) -> io::Result<()> {
    if size > FILE_LIMIT || other > SNAPSHOT_LIMIT - size {
        return Err(io::ErrorKind::FileTooLarge.into());
    }
    Ok(())
}

pub fn read(path: &Path, other: u64) -> io::Result<Vec<u8>> {
    let file = fs::File::open(path)?;
    check_size(file.metadata()?.len(), other)?;
    let mut bytes = Vec::new();
    file.take(FILE_LIMIT + 1).read_to_end(&mut bytes)?;
    check_size(bytes.len() as u64, other)?;
    Ok(bytes)
}

pub fn portable(path: &Path) -> io::Result<String> {
    let name = path.to_str().ok_or(io::ErrorKind::InvalidData)?;
    Ok(if cfg!(windows) {
        name.replace('\\', "/")
    } else {
        name.to_owned()
    })
}

pub fn key(path: &Path) -> io::Result<String> {
    Ok(paths::lookup_key(path)?.to_uppercase())
}

fn component(name: &str) -> bool {
    let stem = name.split('.').next().unwrap().trim_end();
    !name.is_empty()
        && !name.ends_with([' ', '.'])
        && !name.contains(['\\', ':', '<', '>', '"', '|', '?', '*'])
        && !name.chars().any(char::is_control)
        && !matches!(stem, "con" | "prn" | "aux" | "nul" | "conin$" | "conout$")
        && !["com", "lpt"].iter().any(|p| name_device(stem, p))
        && !matches!(
            name,
            "texmf.cnf" | ".texterm" | ".git" | "appdata" | "recipes" | "texterm" | "termtex"
        )
        && ![".fmt", ".log", ".aux"].iter().any(|s| name.ends_with(s))
        && !name.contains(".synctex")
}

fn name_device(stem: &str, prefix: &str) -> bool {
    stem.strip_prefix(prefix).is_some_and(|n| {
        matches!(
            n,
            "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
        )
    })
}

fn directory(name: &str) -> bool {
    component(name)
        && !matches!(
            name,
            "build"
                | "_build"
                | ".build"
                | "build-output"
                | "build_output"
                | ".out"
                | "_out"
                | "out"
                | "output"
                | "dist"
                | "target"
                | "latex.out"
                | ".latexmk"
                | "latexmkrc"
                | ".latexmkrc"
        )
}

/// Os nomes que podem ser compartilhados. Em um PDF a pasta também conta: veja
/// `Boundary::file`.
pub fn allowed(relative: &str, rc: bool) -> bool {
    let lower = relative.to_lowercase();
    let mut parts = lower.split('/');
    let name = parts.next_back().unwrap();
    if !component(name) || !parts.clone().all(directory) {
        return false;
    }
    if matches!(name, "latexmkrc" | ".latexmkrc") {
        return rc;
    }
    match name.rsplit_once('.') {
        Some(("", _)) | None => false,
        Some((_, ext)) => matches!(
            ext,
            "tex"
                | "typ"
                | "markdown"
                | "yaml"
                | "css"
                | "pdf"
                | "bib"
                | "sty"
                | "cls"
                | "bst"
                | "tikz"
                | "pgf"
                | "csv"
                | "dat"
                | "cfg"
                | "def"
                | "ltx"
                | "txt"
                | "md"
                | "png"
                | "jpg"
                | "jpeg"
                | "svg"
                | "eps"
        ),
    }
}

/// Pastas cujos PDFs são figuras, use quem usar.
fn is_figure_folder(name: &str) -> bool {
    matches!(
        name,
        "fig"
            | "figs"
            | "figure"
            | "figures"
            | "figura"
            | "figuras"
            | "images"
            | "imagens"
            | "graphics"
            | "assets"
    )
}

/// Os PDFs que os documentos de uma pasta incluem, e quando foram lidos.
type Figures = Option<(std::time::Instant, std::collections::HashSet<String>)>;

pub struct Boundary {
    pub root: PathBuf,
    pub rc: bool,
    excluded: Vec<PathBuf>,
    figures: std::sync::Mutex<Figures>,
}

impl Boundary {
    pub fn new(root: PathBuf, data: &Path, rc: bool) -> Self {
        Self::with_workspace(root, data, rc, false)
    }

    pub fn with_workspace(root: PathBuf, data: &Path, rc: bool, isolated: bool) -> Self {
        let mut excluded = Vec::new();
        if data != root && data.starts_with(&root) {
            excluded.push(data.to_owned());
        }
        for dir in [
            std::env::var_os("APPDATA").map(PathBuf::from),
            dirs::config_dir().map(|d| d.join("texterm")),
            dirs::cache_dir().map(|d| d.join("texterm")),
        ]
        .into_iter()
        .flatten()
        {
            if let Ok(path) = paths::canonical_source(&dir, Path::new("."))
                && !(isolated && root.starts_with(&path))
            {
                excluded.push(path);
            }
        }
        Self {
            root,
            rc,
            excluded,
            figures: Default::default(),
        }
    }

    /// Um PDF é compartilhado quando é uma figura do trabalho: está em uma pasta de
    /// figuras, ou algum documento o inclui. Os outros ficam privados.
    fn is_figure(&self, relative: &Path) -> io::Result<bool> {
        let mut folders = relative.parent().into_iter().flatten();
        if folders.any(|name| is_figure_folder(&name.to_string_lossy().to_lowercase())) {
            return Ok(true);
        }
        let wanted = key(relative)?;
        let mut figures = self.figures.lock().unwrap();
        let limit = std::time::Duration::from_secs(2);
        if let Some((read_at, names)) = &*figures
            && (names.contains(&wanted) || read_at.elapsed() < limit)
        {
            return Ok(names.contains(&wanted));
        }
        let names = self.included_pdfs();
        let is_known = names.contains(&wanted);
        *figures = Some((std::time::Instant::now(), names));
        Ok(is_known)
    }

    /// O que `\\includegraphics` e `\\includepdf` citam em cada documento.
    fn included_pdfs(&self) -> std::collections::HashSet<String> {
        static INCLUDED: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
            regex::Regex::new(concat!(
                r"\\include(?:graphics|pdf)\*?\s*(?:<[^>]*>)?\s*(?:\[[^\]]*\]\s*)*\{([^{}]+)\}",
                r"|\\graphicspath\s*\{((?:\s*\{[^{}]*\}\s*)+)\}"
            ))
            .unwrap()
        });
        let mut texts = Vec::new();
        let mut folders = vec![PathBuf::new()];
        while let Some(folder) = folders.pop() {
            let Ok(entries) = self.resolve(&folder).and_then(fs::read_dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = folder.join(entry.file_name());
                let Ok(kind) = entry.file_type() else {
                    continue;
                };
                let name = entry.file_name().to_string_lossy().to_lowercase();
                if kind.is_dir() && directory(&name) {
                    folders.push(path);
                } else if kind.is_file()
                    && crate::project::tex(&path)
                    && let Ok(bytes) = read(&self.root.join(&path), 0)
                {
                    let text = crate::latex::strip_comments(&String::from_utf8_lossy(&bytes));
                    texts.push((folder.clone(), text));
                }
            }
        }
        let mut places = vec![PathBuf::new()];
        let mut names = Vec::new();
        for (folder, text) in &texts {
            places.push(folder.clone());
            for found in INCLUDED.captures_iter(text) {
                if let Some(paths) = found.get(2) {
                    let paths = paths.as_str().split(['{', '}']).map(str::trim);
                    places.extend(paths.filter(|p| !p.is_empty()).map(PathBuf::from));
                } else {
                    names.push(found[1].trim().trim_matches('"').to_owned());
                }
            }
        }
        places.sort();
        places.dedup();
        let mut included = std::collections::HashSet::new();
        for name in &names {
            for place in &places {
                for ending in ["", ".pdf"] {
                    let path = paths::normalize(&place.join(format!("{name}{ending}")));
                    included.extend(key(&path));
                }
            }
        }
        included
    }

    fn resolve(&self, relative: &Path) -> io::Result<PathBuf> {
        let path = paths::confined_path(&self.root, relative)?;
        // Recusa outras grafias do sistema (como os nomes curtos do Windows) que levam
        // a um caminho diferente do conferido.
        let expected = self.root.join(relative.components().collect::<PathBuf>());
        if path != expected || self.excluded.iter().any(|dir| path.starts_with(dir)) {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        Ok(path)
    }

    pub fn file(&self, relative: &Path) -> io::Result<PathBuf> {
        if !allowed(&portable(relative)?, self.rc) {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let path = self.resolve(relative)?;
        if path.is_dir() {
            return Err(io::ErrorKind::IsADirectory.into());
        }
        if path
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("pdf"))
        {
            if !self.is_figure(relative)? {
                return Err(io::ErrorKind::PermissionDenied.into());
            }
            let stem = key(&path.with_extension(""))?;
            for entry in fs::read_dir(path.parent().unwrap())? {
                let sibling = entry?.path();
                if sibling.extension().is_some_and(|s| {
                    ["tex", "ltx", "typ", "md"]
                        .iter()
                        .any(|e| s.eq_ignore_ascii_case(e))
                }) && key(&sibling.with_extension(""))? == stem
                {
                    return Err(io::ErrorKind::PermissionDenied.into());
                }
            }
        }
        Ok(path)
    }

    // Confere cada nível de pasta, também os nomes que não são compartilhados.
    pub fn destination(&self, relative: &Path) -> io::Result<PathBuf> {
        let path = self.file(relative)?;
        let mut parent = self.root.clone();
        for part in relative {
            let wanted = key(Path::new(part))?;
            for entry in fs::read_dir(&parent)? {
                let name = entry?.file_name();
                if name != part && key(Path::new(&name))? == wanted {
                    return Err(io::ErrorKind::AlreadyExists.into());
                }
            }
            parent.push(part);
        }
        Ok(path)
    }

    pub fn scan(&self) -> io::Result<Vec<PathBuf>> {
        self.scan_with_exclusions(|_, _| {})
    }

    /// Diz quais arquivos foram pulados sem entrar em pastas excluídas, links,
    /// metadados ou dados do programa. O mesmo passeio decide o que se compartilha.
    pub fn scan_with_exclusions(
        &self,
        mut skipped: impl FnMut(&Path, u64),
    ) -> io::Result<Vec<PathBuf>> {
        let mut dirs = vec![PathBuf::new()];
        let mut files = Vec::new();
        let mut names = std::collections::HashSet::new();
        while let Some(dir) = dirs.pop() {
            for entry in fs::read_dir(self.resolve(&dir)?)? {
                let entry = entry?;
                let path = dir.join(entry.file_name());
                let ty = entry.file_type()?;
                let Some(name) = entry.file_name().to_str().map(str::to_lowercase) else {
                    continue;
                };
                if ty.is_dir() && directory(&name) {
                    match self.resolve(&path) {
                        Ok(_) => dirs.push(path.clone()),
                        Err(e) if e.kind() == io::ErrorKind::PermissionDenied => continue,
                        Err(e) => return Err(e),
                    }
                } else if ty.is_file() {
                    match self.file(&path) {
                        Ok(_) => files.push(path.clone()),
                        Err(e) if e.kind() == io::ErrorKind::PermissionDenied => {
                            if let Ok(meta) = entry.metadata()
                                && meta.len() >= 1024 * 1024
                                && self.resolve(&path).is_ok()
                            {
                                skipped(&path, meta.len());
                            }
                            continue;
                        }
                        Err(e) => return Err(e),
                    }
                } else {
                    continue;
                }
                if !names.insert(key(&path)?) {
                    return Err(io::ErrorKind::AlreadyExists.into());
                }
            }
        }
        Ok(files)
    }
}

#[test]
fn only_pdfs_that_are_figures_are_shared() {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path().canonicalize().unwrap();
    fs::create_dir_all(root.join("caps")).unwrap();
    fs::create_dir_all(root.join("Figuras")).unwrap();
    fs::create_dir_all(root.join("dados")).unwrap();
    for name in [
        "main.pdf",
        "mapa ção.pdf",
        "caps/curva.pdf",
        "dados/gráfico.pdf",
        "Figuras/solta.pdf",
        "artigo-lido.pdf",
        "comentado.pdf",
    ] {
        fs::write(root.join(name), "%PDF").unwrap();
    }
    fs::write(
        root.join("main.tex"),
        "\\graphicspath{{dados/}{./outra/}}\\includegraphics[width=1cm]{mapa ção}\\includepdf[pages=-]{gráfico.pdf}\n% \\includegraphics{comentado}",
    )
    .unwrap();
    fs::write(
        root.join("caps/um.tex"),
        "\\includegraphics<2>[scale=2]{curva.pdf}",
    )
    .unwrap();
    let boundary = Boundary::new(root.clone(), &root.join(".texterm"), false);
    let mut shared: Vec<_> = boundary.scan().unwrap();
    shared.retain(|p| p.extension().is_some_and(|e| e == "pdf"));
    shared.sort();
    let expected = [
        "Figuras/solta.pdf",
        "caps/curva.pdf",
        "dados/gráfico.pdf",
        "mapa ção.pdf",
    ];
    assert_eq!(shared, expected.map(PathBuf::from));
}
