//! Guarda o preâmbulo já lido pelo TeX, para não lê-lo a cada compilação.
//!
//! Um preâmbulo com TikZ leva mais tempo que o texto. Ideia central: o próprio TeX
//! sabe gravar o seu estado em um `.fmt`; grava-se depois do preâmbulo, e as próximas
//! passadas começam dali. O difícil é o que não se pode gravar (fontes do sistema,
//! funções Lua, números de objetos do PDF): isso fica para rodar na hora. Um formato
//! que falha é marcado e a compilação segue sem ele.
//!
//! Entra: o documento e a pasta da compilação. Sai: o formato, ou nada.
use super::*;
use regex::Regex;
use std::{
    collections::HashSet,
    sync::{LazyLock, Mutex},
};

static REJECTED: LazyLock<Mutex<HashSet<PathBuf>>> = LazyLock::new(Default::default);
pub fn clear_rejected() {
    REJECTED.lock().unwrap().clear();
}

static PACKAGES: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\\(?:usepackage|RequirePackage)\s*(?:\[[^\]]*\]\s*)?\{([^}]+)\}").unwrap()
});

fn code(text: &str) -> String {
    // Cobre os comentários sem mudar as posições em bytes usadas para dividir a fonte.
    let mut result = String::with_capacity(text.len());
    let mut comment = false;
    let mut escaped = false;
    for c in text.chars() {
        if c == '\n' {
            comment = false;
        }
        if c == '%' && !escaped {
            comment = true;
        }
        if comment {
            result.extend(std::iter::repeat_n(' ', c.len_utf8()));
        } else {
            result.push(c);
        }
        escaped = c == '\\' && !escaped;
    }
    result
}

fn package(text: &str, names: &[&str]) -> Option<usize> {
    PACKAGES
        .captures_iter(text)
        .find(|c| c[1].split(',').any(|p| names.contains(&p.trim())))
        .map(|c| c.get(0).unwrap().start())
}

static INPUT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\\(include|input)\b\s*(?:\{([^}]+)\}|([^\s{}]+))").unwrap());

#[derive(Default)]
pub(super) struct Inputs {
    pub sources: build_state::Sources,
    pub tikz: bool,
    pub biblatex: bool,
    pub bibliography: bool,
}

pub(super) fn prepare_inputs(cache: &Cache, detect_tikz: bool) -> io::Result<Inputs> {
    let mut inputs = Inputs::default();
    let mut pending = vec![cache.source.clone()];
    let mut visited = HashSet::new();
    while let Some(path) = pending.pop() {
        if !visited.insert(path.canonicalize().unwrap_or_else(|_| path.clone())) {
            continue;
        }
        let Ok(bytes) = fs::read(&path) else {
            continue;
        };
        if crate::project::tex(&path)
            && let Ok(raw) = std::str::from_utf8(&bytes)
        {
            inputs.sources.capture(&path, raw);
        }
        let text = code(&String::from_utf8_lossy(&bytes));
        inputs.tikz |= detect_tikz && package(&text, &["tikz", "pgfplots"]).is_some();
        inputs.biblatex |= package(&text, &["biblatex"]).is_some()
            || text.contains(r"\addbibresource")
            || text.contains(r"\printbibliography");
        inputs.bibliography |= text.contains(r"\bibliography");
        for c in INPUT.captures_iter(&text) {
            let name = c
                .get(2)
                .or_else(|| c.get(3))
                .unwrap()
                .as_str()
                .trim()
                .trim_matches('"');
            // O TeX cria um auxiliar para cada inclusão, mas não as pastas dele.
            if &c[1] == "include"
                && let Some(parent) = Path::new(name).parent()
                && !parent.as_os_str().is_empty()
                && parent.components().all(|part| {
                    matches!(
                        part,
                        std::path::Component::Normal(_) | std::path::Component::CurDir
                    )
                })
            {
                fs::create_dir_all(cache.directory.join(parent))?;
            }
            for dir in cache
                .source
                .parent()
                .into_iter()
                .chain(cache.root.as_deref())
                .chain(path.parent())
            {
                let mut file = crate::files::paths::normalize(&dir.join(name));
                if file.extension().is_none() && !file.is_file() {
                    file.set_extension("tex");
                }
                if file.is_file() {
                    pending.push(file);
                    break;
                }
            }
        }
    }
    Ok(inputs)
}

pub(super) struct Format {
    pub path: PathBuf,
    _body: tempfile::TempPath,
}

pub(super) fn reject(path: PathBuf) {
    let _ = fs::remove_file(&path);
    REJECTED.lock().unwrap().insert(path);
}

fn split<'a>(source: &'a str, engine: &str, tikz: bool) -> Option<(&'a str, &'a str)> {
    static BEGIN: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\\begin\s*\{document\}").unwrap());
    let text = code(source);
    let end = BEGIN.find(&text)?.start();
    let mut cut = if engine == "xelatex" {
        package(&text[..end], &["fontspec", "polyglossia", "unicode-math"]).unwrap_or(end)
    } else if engine == "lualatex" {
        static FONT: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"\\(?:set(?:main|sans|mono)font|directlua|latelua)\b").unwrap()
        });
        // Um formato não restaura funções do Lua nem os números de objetos do PDF do
        // PGF.
        const RUNTIME_PACKAGES: &[&str] = &[
            "fontspec",
            "unicode-math",
            "polyglossia",
            "microtype",
            "babel",
            "luacode",
            "luatexja",
            "luaotfload",
            "luacolor",
            "luamplib",
            "luatexbase",
            "pgf",
            "pgfplots",
            "tikz",
        ];
        package(&text[..end], RUNTIME_PACKAGES)
            .into_iter()
            .chain(FONT.find(&text[..end]).map(|m| m.start()))
            .min()
            .unwrap_or(end)
    } else {
        end
    };
    // O biblatex expande nomes como \jobname.bib ao ser carregado. O nome e os objetos
    // do trabalho que grava o formato nunca podem vazar para o documento.
    cut = package(&text[..cut], &["biblatex", "hyperref"]).unwrap_or(cut);
    // A externalização e as entradas do projeto ficam para a hora de rodar, e o formato
    // nunca guarda o nome de uma figura nem um preâmbulo incluído que já mudou.
    if tikz {
        cut = package(&text[..cut], &["tikz", "pgfplots"]).unwrap_or(cut);
    }
    if let Some(input) = INPUT.find(&text[..cut]) {
        cut = input.start();
    }
    Some(source.split_at(cut))
}

/// O LuaLaTeX guarda as tabelas de Unicode em bytecode e só as lê fora do INITEX.
/// Classes como memoir e abntex2 precisam delas enquanto o formato é feito, então são
/// carregadas à mão e o bytecode fica para a próxima vez.
const LUA_TABLES: &str = r"\directlua{
  local token_name = '@expl@luadata@bytecode'
  local register = token.create(token_name).index
  local tables = register and lua.bytecode[register]
  if tables then
    local real = status
    status = setmetatable({ini_version = false}, {__index = real})
    package.loaded['expl3'] = nil
    require('expl3')
    status = real
    lua.bytecode[register] = tables
  end
}
";

fn dump_input(head: &str, engine: &str) -> String {
    let mut input = if matches!(engine, "xelatex" | "lualatex") {
        // O XeTeX não grava fontes do sistema, e o LuaTeX perde os dados de composição
        // delas. Mantêm-se as contas de linha de base da classe e escolhem-se as fontes
        // na hora.
        format!(
            "\\makeatletter\\let\\textermSelectFont\\selectfont\\def\\selectfont{{\\size@update}}\\makeatother\n{head}\n\\let\\selectfont\\textermSelectFont\n"
        )
    } else {
        format!("{head}\n")
    };
    if engine == "lualatex" {
        // As tabelas de Unicode do núcleo já estão prontas ao gravar de novo o
        // LuaLaTeX. Gravá-las uma segunda vez pode falhar.
        input.push_str(
            r#"\directlua{if luatexbase.in_callback("pre_dump","ltx.luadata") then luatexbase.remove_from_callback("pre_dump","ltx.luadata") end}"#,
        );
        input.push('\n');
    }
    if engine == "lualatex" {
        input.insert_str(0, LUA_TABLES);
    }
    if matches!(engine, "lualatex" | "xelatex") {
        input.push_str("\\RequirePackage{expl3}\n");
    }
    input.push_str("\\dump\n");
    input
}

pub(super) fn remove_superseded(directory: &Path, job: &str) -> io::Result<()> {
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        let file = entry.path();
        if let Some(stem) = file.file_stem().and_then(|s| s.to_str())
            && stem.starts_with("preamble_")
            && (stem != job || file.extension().is_some_and(|ext| ext == "tex"))
            && matches!(
                file.extension().and_then(|s| s.to_str()),
                Some("fmt" | "tex")
            )
            && entry.file_type()?.is_file()
        {
            fs::remove_file(file)?;
        }
    }
    Ok(())
}

pub(super) fn prepare(
    cache: &Cache,
    step: &CompileStep,
    tikz: bool,
    emit: &impl Fn(Progress),
    strings: &crate::i18n::Strings,
    packages: &mut Packages,
    control: &Control,
) -> Option<Format> {
    let mut attempt = || -> io::Result<Format> {
        let engine = program(step);
        let unsupported = || io::Error::other(strings.format_unsupported.clone());
        if !matches!(engine.as_str(), "pdflatex" | "lualatex" | "xelatex")
            || !(step.args.iter().all(|a| a.starts_with('-'))
                || step.args.iter().any(|a| document_arg(a, &cache.source)))
        {
            return Err(unsupported());
        }
        let source = fs::read_to_string(&cache.source)?;
        let (head, tail) =
            split(source.trim_start_matches('\u{feff}'), &engine, tikz).ok_or_else(unsupported)?;
        let input = dump_input(head, &engine);
        let executable = cache.tools.command(&step.program);
        let seed = format!("v6\0{:?}\0{input}", executable.get_program());
        let hash = sha256_hex(seed.as_bytes());
        let job = format!("preamble_{}", &hash[..24]);
        let path = cache.directory.join(format!("{job}.fmt"));
        if REJECTED.lock().unwrap().contains(&path) {
            return Err(io::Error::other(strings.format_rejected.clone()));
        }
        if !path.is_file() {
            let input_path = tempfile::TempPath::try_from_path(path.with_extension("tex"))?;
            fs::write(&input_path, input)?;
            // O INITEX exige o final .fmt; grava-se antes em uma pasta privada.
            let staging = tempfile::tempdir_in(&cache.directory)?;
            let mut dump = cache.clone();
            dump.directory = staging.path().to_owned();
            let generated = dump.directory.join(format!("{job}.fmt"));
            let (success, output) = execute(
                dump_command(&dump, step, &job, &input_path),
                control,
                &|_| {},
            )?;
            input_path.close()?;
            if cache.tools.installer(&step.program) {
                packages.collect(&output);
                if let Ok(log) = fs::read(generated.with_extension("log")) {
                    packages.collect(&String::from_utf8_lossy(&log));
                }
            }
            if !success || !generated.is_file() {
                REJECTED.lock().unwrap().insert(path);

                let reason = output
                    .lines()
                    .find(|line| line.starts_with("! "))
                    .unwrap_or(&strings.format_dump);
                return Err(io::Error::other(reason.to_owned()));
            }
            let temp = tempfile::TempPath::try_from_path(path.with_extension("fmt.tmp"))?;
            fs::rename(generated, &temp)?;
            let state = control.0.lock().unwrap();
            if state.dirty_after_cancel {
                return Err(io::ErrorKind::Interrupted.into());
            }
            temp.persist(&path).map_err(|e| e.error)?;
        }
        let body = tempfile::TempPath::try_from_path(cache.directory.join("texterm-body.tex"))?;
        let padding = "%\n".repeat(head.matches('\n').count());
        let resume = if matches!(engine.as_str(), "xelatex" | "lualatex") {
            r"\selectfont{}"
        } else {
            ""
        };
        fs::write(&body, format!("{padding}{resume}{tail}"))?;
        emit(Progress::Line(
            strings
                .format_ready
                .replace("{file}", &format!("{job}.fmt")),
        ));
        Ok(Format { path, _body: body })
    };
    attempt()
        .map_err(|err| {
            emit(Progress::Line(
                strings
                    .format_fallback
                    .replace("{reason}", &err.to_string()),
            ));
        })
        .ok()
}

#[test]
fn only_lualatex_and_xelatex_preload_expl3_immediately_before_dump() {
    let head = r"\documentclass{article}";
    for engine in ["lualatex", "xelatex"] {
        let input = dump_input(head, engine);
        assert!(input.contains(head));
        assert_eq!(input.contains(r"\directlua"), engine == "lualatex");
        assert!(input.ends_with("\n\\RequirePackage{expl3}\n\\dump\n"));
    }
    assert_eq!(dump_input(head, "pdflatex"), format!("{head}\n\\dump\n"));
}

#[test]
fn cleanup_only_removes_superseded_formats_and_inputs() {
    let dir = tempfile::tempdir().unwrap();
    let keep = [
        "preamble_new.fmt",
        "preamble_old.log",
        "main.tex",
        "other.fmt",
    ];
    let remove = ["preamble_old.fmt", "preamble_old.tex", "preamble_new.tex"];
    for name in keep.into_iter().chain(remove) {
        fs::write(dir.path().join(name), "").unwrap();
    }
    remove_superseded(dir.path(), "preamble_new").unwrap();
    assert!(keep.iter().all(|name| dir.path().join(name).is_file()));
    assert!(remove.iter().all(|name| !dir.path().join(name).exists()));
}

#[test]
fn lua_defers_font_packages_and_ignores_comments() {
    let text = "% \\begin{document}\n\\documentclass{book}\n\\usepackage[quiet]{fontspec}\n\\begin{document}";
    assert!(
        split(text, "lualatex", false)
            .unwrap()
            .1
            .starts_with("\\usepackage")
    );
    assert_eq!(
        split(text, "pdflatex", false).unwrap().1,
        "\\begin{document}"
    );
}

#[test]
fn lua_defers_runtime_packages_even_without_externalization() {
    let head = "\\documentclass{article}\n% \\usepackage{tikz}\n\\usepackage{amsmath}\n";
    for name in [
        "fontspec",
        "unicode-math",
        "polyglossia",
        "microtype",
        "babel",
        "luacode",
        "luatexbase",
        "pgf",
        "pgfplots",
        "tikz",
    ] {
        let tail = format!(
            "\\RequirePackage[opt]{{graphicx, {name}}}\n\\usepackage{{tikz}}\n\\begin{{document}}"
        );
        let source = format!("{head}{tail}");
        assert_eq!(
            split(&source, "lualatex", false),
            Some((head, tail.as_str()))
        );
        assert_eq!(
            split(&source, "pdflatex", false).unwrap().1,
            "\\begin{document}"
        );
    }
}

#[test]
fn xelatex_freezes_the_class_and_defers_native_fonts() {
    let head = "\\documentclass{article}\n\\usepackage{amsmath}\n";
    for package in ["fontspec", "polyglossia"] {
        let tail = format!(r"\usepackage{{{package}}}\begin{{document}}");
        let source = format!("{head}{tail}");
        assert_eq!(
            split(&source, "xelatex", false),
            Some((head, tail.as_str()))
        );
    }
}

#[test]
fn split_before_runtime_commands() {
    for command in [
        r"\setmainfont",
        r"\setsansfont",
        r"\setmonofont",
        r"\usepackage{amsmath,unicode-math}",
        r"\RequirePackage{fontspec}",
    ] {
        let source = format!(r"\documentclass{{article}}{command}{{Name}}\begin{{document}}");
        assert!(
            split(&source, "lualatex", false)
                .unwrap()
                .1
                .starts_with(command)
        );
    }
    assert_eq!(
        split(
            r"\documentclass{book}\usepackage{pgfplots}\begin{document}",
            "pdflatex",
            true
        )
        .unwrap()
        .0,
        r"\documentclass{book}"
    );
}

#[test]
fn runtime_resources_use_the_document_jobname() {
    let head = "% ç ã é 🧪 \\usepackage{biblatex}\n\\documentclass{article}\n";
    for engine in ["pdflatex", "lualatex", "xelatex"] {
        for command in [
            r"\usepackage[backend=biber]{biblatex}\addbibresource{\jobname.bib}",
            r"\RequirePackage{graphicx, hyperref}",
            r"\input{packages}",
            r"\usepackage{tikz}",
        ] {
            let tail = format!(r"{command}\begin{{document}}");
            let source = format!("{head}{tail}");
            assert_eq!(split(&source, engine, true), Some((head, tail.as_str())));
        }
    }
}
