//! O que um projeto define: rótulos, citações, arquivos, comandos e ambientes.
//!
//! Ideia central: um passeio pelos arquivos junta os nomes em listas ordenadas; quem
//! completa só procura nelas. Entra: o texto de cada arquivo. Sai: `Names`.
use crate::{
    bibtex,
    format::{Format, landmarks},
    latex::Landmark,
};
use regex::Regex;
use std::{path::Path, sync::LazyLock};

#[derive(Clone, Debug, PartialEq)]
pub struct Name {
    pub text: String,
    /// O título da seção em volta de um rótulo, ou o resumo de uma referência.
    pub detail: String,
}

#[derive(Default, Clone, Debug)]
pub struct Names {
    pub labels: Vec<Name>,
    pub citations: Vec<Name>,
    pub files: Vec<Name>,
    pub commands: Vec<Name>,
    pub environments: Vec<Name>,
}

impl Names {
    /// Lê o texto de um documento ou de um `.bib`.
    pub fn read(&mut self, path: &Path, text: &str) {
        static DEFINITION: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"\\(?:re|provide)?(newcommand|newenvironment|command|DeclareMathOperator|NewDocumentCommand|NewDocumentEnvironment|newtheorem)\*?\s*\{?\\?([A-Za-z@]+)\}?(?:\[(\d)\])?").unwrap()
        });
        let file = path.file_name().unwrap_or_default().to_string_lossy();
        if path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("bib"))
        {
            self.citations
                .extend(bibtex::parse(text).into_iter().map(|entry| Name {
                    detail: entry.summary(),
                    text: entry.key,
                }));
            return;
        }
        let format = Format::of(path);
        let mut section = String::new();
        for (_, kind, text) in landmarks(format, text) {
            match kind {
                Landmark::Section => section = text,
                Landmark::Label => self.labels.push(Name {
                    text,
                    detail: if section.is_empty() {
                        file.to_string()
                    } else {
                        section.clone()
                    },
                }),
            }
        }
        if format != Format::Latex {
            return;
        }
        let code = crate::latex::strip_comments(text);
        for found in DEFINITION.captures_iter(&code) {
            let arguments = found
                .get(3)
                .and_then(|n| n.as_str().parse().ok())
                .unwrap_or(0);
            let is_environment = matches!(
                &found[1],
                "newenvironment" | "NewDocumentEnvironment" | "newtheorem"
            );
            let name = Name {
                text: format!(
                    "{}{}",
                    &found[2],
                    if is_environment {
                        String::new()
                    } else {
                        "{}".repeat(arguments)
                    }
                ),
                detail: file.to_string(),
            };
            if is_environment {
                self.environments.push(name);
            } else {
                self.commands.push(name);
            }
        }
    }

    /// Acrescenta um arquivo que `\input` ou `\includegraphics` pode citar.
    pub fn add_file(&mut self, relative: &str) {
        self.files.push(Name {
            text: relative.to_owned(),
            detail: String::new(),
        });
    }

    pub fn finish(&mut self) {
        for names in [
            &mut self.labels,
            &mut self.citations,
            &mut self.files,
            &mut self.commands,
            &mut self.environments,
        ] {
            names.sort_by(|a, b| a.text.cmp(&b.text));
            names.dedup_by(|a, b| a.text == b.text);
        }
    }
}

#[test]
fn a_project_lists_what_it_defines() {
    let mut names = Names::default();
    let text = "\\newcommand{\\vetor}[2]{x}\\newtheorem{teorema}{Teorema}\n\\section{Ação}\\label{sec:acao}\n% \\label{sec:nao}\n\\DeclareMathOperator*{\\argmax}{arg}";
    names.read(Path::new("a.tex"), text);
    names.read(
        Path::new("r.bib"),
        "@book{knuth, author={Knuth}, title={TeX}, year={1984}}",
    );
    names.finish();
    let list = |names: &[Name]| names.iter().map(|n| n.text.clone()).collect::<Vec<_>>();
    assert_eq!(list(&names.labels), ["sec:acao"]);
    assert_eq!(names.labels[0].detail, "Ação");
    assert_eq!(names.citations[0].detail, "Knuth (1984) TeX");
    assert_eq!(list(&names.commands), ["argmax", "vetor{}{}"]);
    assert_eq!(list(&names.environments), ["teorema"]);
}
