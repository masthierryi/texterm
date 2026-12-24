//! O código de uma figura, de um arquivo incluído e de uma citação em cada formato.
//!
//! Ideia central: a janela pede "uma figura" e não sabe LaTeX; aqui há uma função por
//! peça, com um caso por formato. Entra: o que a peça tem. Sai: o texto a inserir.
use crate::{config::Config, format::Format, i18n::Strings};
use std::{ops::Range, path::Path};

/// Uma figura, com o lugar das partes dela, em caracteres.
pub struct FigureCode {
    pub text: String,
    pub path: Range<usize>,
    pub width: Range<usize>,
    pub caption: Option<Range<usize>>,
    pub label: Option<Range<usize>>,
}

/// `0.5` da linha é `50%` no Typst e no Markdown. Uma medida fica como é.
fn width_for(format: Format, width: &str) -> String {
    match width.trim().parse::<f32>() {
        Ok(part) if format != Format::Latex => format!("{}%", (part * 100.).round()),
        _ => width.to_owned(),
    }
}

/// As letras que um rótulo pode ter em todos os formatos.
pub fn label_for(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c.is_alphanumeric() || "-_.".contains(c) {
                c
            } else {
                '-'
            }
        })
        .collect()
}

pub fn figure(format: Format, path: &str, c: &Config, s: &Strings) -> FigureCode {
    let stem = Path::new(path).file_stem().unwrap_or_default();
    let label = label_for(&stem.to_string_lossy());
    let width = width_for(format, &c.image_default_width);
    let tab = " ".repeat(c.indent_width);
    let (has_caption, has_label) = (c.image_include_caption, c.image_include_label);
    let when = |on: bool, text: &str| if on { text.to_owned() } else { String::new() };
    // «nomes» são as partes que a pessoa edita.
    let plan = match format {
        Format::Typst => {
            let caption = when(has_caption, &format!("{tab}caption: [«caption»],\n"));
            let label = when(has_label, " <fig:«label»>");
            format!("#figure(\n{tab}image(\"«path»\", width: «width»),\n{caption}){label}")
        }
        Format::Markdown => {
            let [open, close] = if path.contains(' ') {
                ["<", ">"]
            } else {
                ["", ""]
            };
            let caption = when(has_caption, "«caption»");
            format!("![{caption}]({open}«path»{close}){{width=«width»}}")
        }
        _ => {
            let caption = when(has_caption, &format!("\n{tab}\\caption{{«caption»}}"));
            let label = when(has_label, &format!("\n{tab}\\label{{fig:«label»}}"));
            let place = &c.image_placement;
            format!(
                "\\begin{{figure}}[{place}]\n{tab}\\centering\n{tab}\\includegraphics[width=«width»\\linewidth]{{«path»}}{caption}{label}\n\\end{{figure}}"
            )
        }
    };
    let mut code = FigureCode {
        text: String::new(),
        path: 0..0,
        width: 0..0,
        caption: None,
        label: None,
    };
    let mut rest = plan.as_str();
    while let Some((before, after)) = rest.split_once('«') {
        let (name, after) = after.split_once('»').unwrap_or_default();
        code.text += before;
        let start = code.text.chars().count();
        code.text += match name {
            "path" => path,
            "width" => &width,
            "caption" => &s.figure_caption,
            _ => &label,
        };
        let range = start..code.text.chars().count();
        match name {
            "path" => code.path = range,
            "width" => code.width = range,
            "caption" => code.caption = Some(range),
            _ => code.label = Some(range),
        }
        rest = after;
    }
    code.text += rest;
    code
}

/// Só a imagem, sem legenda em volta.
pub fn picture(format: Format, path: &str, c: &Config) -> String {
    let width = width_for(format, &c.image_default_width);
    match format {
        Format::Typst => format!("#image(\"{path}\", width: {width})"),
        Format::Markdown if path.contains(' ') => format!("![](<{path}>){{width={width}}}"),
        Format::Markdown => format!("![]({path}){{width={width}}}"),
        _ => format!("\\includegraphics[width={width}\\linewidth]{{{path}}}"),
    }
}

/// Traz outro documento do projeto, ou as referências dele. `None` para um arquivo que
/// o formato não lê.
pub fn include(format: Format, path: &str) -> Option<String> {
    let file = Path::new(path);
    let is_references = file
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("bib"));
    Some(match format {
        Format::Latex if is_references => format!("\\addbibresource{{{path}}}"),
        Format::Latex if crate::project::tex(file) => {
            format!("\\input{{{}}}", path.trim_end_matches(".tex"))
        }
        Format::Typst if is_references => format!("#bibliography(\"{path}\")"),
        Format::Typst if Format::by_name(file) == Format::Typst => {
            format!("#include \"{path}\"")
        }
        Format::Markdown if Format::by_name(file) == Format::Markdown => {
            let name = file.file_stem()?.to_string_lossy();
            match path.contains(' ') {
                true => format!("[{name}](<{path}>)"),
                false => format!("[{name}]({path})"),
            }
        }
        _ => return None,
    })
}

/// Cita `key`. Dentro de uma lista de chaves, sendo `before` o que a linha tem até o
/// cursor, só a chave é acrescentada.
pub fn citation(format: Format, key: &str, before: &str) -> String {
    let open = match format {
        Format::Latex => before
            .rfind("cite")
            .filter(|at| before[*at..].contains('{') && !before[*at..].contains('}')),
        Format::Markdown => before.rfind("[@").filter(|at| !before[*at..].contains(']')),
        _ => None,
    };
    let last = before.trim_end().chars().last();
    match (format, open) {
        (Format::Typst, _) => format!("@{key}"),
        (Format::Markdown, None) => format!("[@{key}]"),
        (Format::Markdown, _) if last == Some(';') => format!(" @{key}"),
        (Format::Markdown, _) => format!("; @{key}"),
        (_, None) => format!("\\cite{{{key}}}"),
        (_, _) if matches!(last, Some('{' | ',')) => key.to_owned(),
        _ => format!(", {key}"),
    }
}

#[test]
fn figures_of_each_format() {
    let (c, s) = (Config::default(), Strings::default());
    let path = "images/ação 🙂.png";
    let part = |code: &FigureCode, range: &Range<usize>| -> String {
        let count = range.len();
        code.text.chars().skip(range.start).take(count).collect()
    };
    for (format, expected) in [
        (
            Format::Latex,
            "\\begin{figure}[htbp]\n    \\centering\n    \\includegraphics[width=0.5\\linewidth]{images/ação 🙂.png}\n    \\caption{Caption}\n    \\label{fig:ação--}\n\\end{figure}",
        ),
        (
            Format::Typst,
            "#figure(\n    image(\"images/ação 🙂.png\", width: 50%),\n    caption: [Caption],\n) <fig:ação-->",
        ),
        (
            Format::Markdown,
            "![Caption](<images/ação 🙂.png>){width=50%}",
        ),
    ] {
        let code = figure(format, path, &c, &s);
        assert_eq!(code.text, expected);
        assert_eq!(part(&code, &code.path), path);
        assert_eq!(part(&code, code.caption.as_ref().unwrap()), "Caption");
    }
    let c = Config {
        image_default_width: "3cm".into(),
        ..c
    };
    assert_eq!(
        picture(Format::Typst, "a.png", &c),
        "#image(\"a.png\", width: 3cm)"
    );
}

#[test]
fn files_and_citations_of_each_format() {
    let include = |format, path| include(format, path).unwrap_or_default();
    assert_eq!(include(Format::Latex, "caps/um.tex"), "\\input{caps/um}");
    assert_eq!(
        include(Format::Typst, "caps/ação.typ"),
        "#include \"caps/ação.typ\""
    );
    assert_eq!(
        include(Format::Typst, "refs.bib"),
        "#bibliography(\"refs.bib\")"
    );
    assert_eq!(
        include(Format::Markdown, "um dois.md"),
        "[um dois](<um dois.md>)"
    );
    assert_eq!(include(Format::Markdown, "um.tex"), "");
    let cite = |format, before| citation(format, "silva2020", before);
    assert_eq!(cite(Format::Latex, "como em "), "\\cite{silva2020}");
    assert_eq!(cite(Format::Latex, "como em \\cite{a"), ", silva2020");
    assert_eq!(cite(Format::Typst, "como em "), "@silva2020");
    assert_eq!(cite(Format::Markdown, "é "), "[@silva2020]");
    assert_eq!(cite(Format::Markdown, "é [@a"), "; @silva2020");
}
