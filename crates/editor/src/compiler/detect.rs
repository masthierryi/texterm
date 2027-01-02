//! Reads the document and chooses the engine and the bibliography program.
//!
//! The idea: the document itself says what it needs (`fontspec` asks for LuaLaTeX or
//! XeLaTeX, `biblatex` asks for Biber), and so nobody needs to know what a recipe is.
//! Neither Perl nor latexmk takes part. In: the preamble and what is installed. Out: the
//! steps of the compilation.
use super::runner::{distribution, retex};
use crate::latex::{included_files, strip_comments};
use crate::{
    config::Config,
    recipes::{AUTO_RECIPE, CompileRecipe, CompileStep, RecipeOption},
};
use regex::Regex;
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    sync::LazyLock,
};

/// Packages and classes that stop with an error in the other engines.
const LUA_ONLY: &[&str] = &[
    "fontspec",
    "unicode-math",
    "polyglossia",
    "luacode",
    "luatexja",
    "luatexja-fontspec",
    "luamplib",
    "lua-ul",
    "emoji",
    "selnolig",
    "tikz-feynman",
    "ltjsarticle",
    "ltjsbook",
];
const XE_ONLY: &[&str] = &[
    "xeCJK", "xltxtra", "xunicode", "mathspec", "bidi", "ctex", "ctexart", "ctexbook", "ctexrep",
    "pstricks", "pst-plot", "pst-node", "pst-all",
];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Needs {
    pub engine: &'static str,
    pub bibliography: Option<&'static str>,
    pub has_index: bool,
    /// The package that no engine like LuaLaTeX reads.
    pub xelatex_only: Option<&'static str>,
}

/// The document and each local file it loads: chapters, classes, packages.
fn sources(main: &Path, text: String) -> Vec<String> {
    static LOADED: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"\\(documentclass|usepackage|RequirePackage)\s*(?:\[[^\]]*\]\s*)?\{([^}]+)\}")
            .unwrap()
    });
    let folder = main.parent().unwrap_or(Path::new("."));
    let mut seen = HashSet::from([main.to_owned()]);
    let mut texts = vec![strip_comments(&text)];
    let mut next = 0;
    while next < texts.len() && next < 400 {
        let mut files: Vec<PathBuf> = included_files(&texts[next])
            .map(|name| folder.join(name))
            .collect();
        for loaded in LOADED.captures_iter(&texts[next]) {
            let extension = if &loaded[1] == "documentclass" {
                "cls"
            } else {
                "sty"
            };
            let names = loaded[2].split(',');
            files.extend(names.map(|name| folder.join(format!("{}.{extension}", name.trim()))));
        }
        for mut file in files {
            if file.extension().is_none() {
                file.set_extension("tex");
            }
            if seen.insert(file.clone())
                && let Ok(bytes) = fs::read(&file)
            {
                texts.push(strip_comments(&String::from_utf8_lossy(&bytes)));
            }
        }
        next += 1;
    }
    texts
}

/// `% !TeX program = xelatex` and `% !BIB program = biber`, as other editors write
/// them.
fn asked_for(text: &str, what: &str) -> Option<String> {
    static ASKED: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?im)^[ \t]*%+[ \t]*![ \t]*(tex|bib)[ \t]+(?:ts-)?program[ \t]*=[ \t]*([a-z0-9]+)",
        )
        .unwrap()
    });
    ASKED
        .captures_iter(text)
        .find(|found| found[1].eq_ignore_ascii_case(what))
        .map(|found| found[2].to_ascii_lowercase())
}

fn known<'a>(name: &str, list: &[&'a str]) -> Option<&'a str> {
    list.iter().find(|known| **known == name).copied()
}

/// Letters for which pdfLaTeX has no font: emoji and writing systems of Asia.
fn is_beyond_pdftex(c: char) -> bool {
    matches!(c, '\u{590}'..='\u{109f}' | '\u{2e80}'..='\u{a4ff}' | '\u{ac00}'..='\u{d7ff}')
        || c >= '\u{1f000}'
}

pub fn read(main: &Path) -> Needs {
    static NAMES: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"\\(?:documentclass|usepackage|RequirePackage)\s*(?:\[([^\]]*)\]\s*)?\{([^}]+)\}",
        )
        .unwrap()
    });
    let text = fs::read(main).unwrap_or_default();
    let text = String::from_utf8_lossy(&text).into_owned();
    let engine = asked_for(&text, "tex");
    let backend = asked_for(&text, "bib");
    let texts = sources(main, text);
    let mut names = HashSet::new();
    let mut backend_option = None;
    for loaded in texts.iter().flat_map(|text| NAMES.captures_iter(text)) {
        for name in loaded[2].split(',') {
            names.insert(name.trim().to_owned());
            let options = loaded.get(1).map_or("", |options| options.as_str());
            if name.trim() == "biblatex" && options.replace(' ', "").contains("backend=bibtex") {
                backend_option = Some("bibtex");
            }
        }
    }
    let uses = |list: &[&str]| list.iter().any(|name| names.contains(*name));
    let has = |command: &str| texts.iter().any(|text| text.contains(command));
    let engine = engine
        .and_then(|name| known(&name, &["pdflatex", "lualatex", "xelatex", "latex"]))
        .unwrap_or_else(|| {
            let is_foreign = || {
                !names.contains("CJKutf8")
                    && texts.iter().any(|text| text.chars().any(is_beyond_pdftex))
            };
            if uses(XE_ONLY) {
                "xelatex"
            } else if uses(LUA_ONLY) || has("\\directlua") || is_foreign() {
                "lualatex"
            } else {
                "pdflatex"
            }
        });
    let bibliography = backend
        .and_then(|name| known(&name, &["biber", "bibtex"]))
        .or_else(|| {
            let is_biblatex = names.contains("biblatex") || has("\\addbibresource");
            if is_biblatex {
                Some(backend_option.unwrap_or("biber"))
            } else {
                has("\\bibliography{").then_some("bibtex")
            }
        });
    Needs {
        engine,
        bibliography,
        // imakeidx runs makeindex by itself.
        xelatex_only: XE_ONLY.iter().find(|name| names.contains(**name)).copied(),
        has_index: has("\\makeindex") && !names.contains("imakeidx"),
    }
}

/// Whether the automatic recipe runs retex. A TeX that was already in use stays: "Auto" is
/// what the settings had before retex came along, and only changes where there is no TeX.
pub fn uses_retex(config: &Config) -> bool {
    match config.distribution() {
        retex::NAME => retex::program().is_some() || distribution::installed().is_empty(),
        "Auto" => distribution::installed().is_empty() && retex::program().is_some(),
        _ => false,
    }
}

/// Replaces the automatic recipe by the steps this document needs.
pub fn settle(config: &mut Config, main: &Path) {
    if config.active_recipe != AUTO_RECIPE {
        return;
    }
    if uses_retex(config) {
        config.active_recipe = format!("auto: {}", retex::NAME);
        config.recipes.push(CompileRecipe {
            name: config.active_recipe.clone(),
            option: None,
            steps: vec![CompileStep {
                program: retex::NAME.into(),
                args: vec!["%DOC%".into()],
            }],
        });
        return;
    }
    let needs = read(main);
    let step = |program: &str, args: &[&str]| CompileStep {
        program: program.into(),
        args: args.iter().map(|arg| (*arg).to_owned()).collect(),
    };
    let engine = step(
        needs.engine,
        &["-interaction=nonstopmode", "-synctex=1", "%DOC%"],
    );
    let mut steps = vec![engine.clone()];
    if needs.has_index {
        steps.push(step("makeindex", &["%DOC_NO_EXT%"]));
    }
    if let Some(program) = needs.bibliography {
        steps.push(step(program, &["%DOC_NO_EXT%"]));
        steps.push(engine.clone());
    }
    steps.push(engine);
    let name = steps[..steps.len() - 1]
        .iter()
        .map(|step| step.program.as_str())
        .take(1 + usize::from(needs.has_index) + usize::from(needs.bibliography.is_some()))
        .collect::<Vec<_>>()
        .join(" + ");
    config.active_recipe = format!("auto: {name}");
    config.recipes.push(CompileRecipe {
        name: config.active_recipe.clone(),
        option: Some(RecipeOption::Optimized),
        steps,
    });
}

#[test]
fn the_document_says_what_it_needs() {
    let folder = tempfile::tempdir().unwrap();
    let main = folder.path().join("ação.tex");
    fs::create_dir(folder.path().join("caps")).unwrap();
    fs::write(folder.path().join("caps/um.tex"), "Um 🙂 emoji").unwrap();
    fs::write(
        folder.path().join("minha.cls"),
        "\\RequirePackage{fontspec}",
    )
    .unwrap();
    let needs = |text: &str| {
        fs::write(&main, text).unwrap();
        let needs = read(&main);
        (needs.engine, needs.bibliography, needs.has_index)
    };
    let plain = "\\documentclass{article}\\usepackage[utf8]{inputenc} ação ç";
    assert_eq!(needs(plain), ("pdflatex", None, false));
    assert_eq!(
        needs("\\documentclass[12pt]{abntex2}\\usepackage[alf]{abntex2cite}\\bibliography{refs}"),
        ("pdflatex", Some("bibtex"), false)
    );
    assert_eq!(
        needs("\\usepackage[style=abnt]{biblatex}\\addbibresource{a.bib}\\makeindex"),
        ("pdflatex", Some("biber"), true)
    );
    assert_eq!(
        needs("\\usepackage[style=alphabetic, backend = bibtex]{biblatex}"),
        ("pdflatex", Some("bibtex"), false)
    );
    // Comments do not count, except the ones made for this.
    assert_eq!(needs("% \\usepackage{fontspec}\nx").0, "pdflatex");
    assert_eq!(
        needs("% !TeX program = xelatex\n%!BIB program = biber\nx"),
        ("xelatex", Some("biber"), false)
    );
    assert_eq!(needs("% !TEX TS-program = LuaLaTeX\nx").0, "lualatex");
    // A chapter with emoji, a class of the project with fonts of its own.
    assert_eq!(needs("\\input{caps/um}").0, "lualatex");
    assert_eq!(needs("\\documentclass{minha}").0, "lualatex");
    assert_eq!(needs("\\usepackage{amsmath, xeCJK}").0, "xelatex");

    assert_eq!(read(&main).xelatex_only, Some("xeCJK"));

    let mut config = Config {
        tex_distribution: "TeX Live".into(),
        active_recipe: AUTO_RECIPE.into(),
        ..Default::default()
    };
    needs("\\usepackage{fontspec}\\addbibresource{a.bib}");
    settle(&mut config, &main);
    let recipe = config.selected_recipe();
    let programs: Vec<_> = recipe.steps.iter().map(|s| s.program.as_str()).collect();
    assert_eq!(programs, ["lualatex", "biber", "lualatex", "lualatex"]);
    assert_eq!(recipe.name, "auto: lualatex + biber");
}
