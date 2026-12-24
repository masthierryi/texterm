//! O programa pela linha de comando.
//!
//! Ideia central: uma tabela. Cada comando é um nome, o que ele recebe, uma
//! frase de ajuda e a função que o faz; `--help` é a tabela impressa, então a
//! ajuda não tem como ficar para trás. Um caminho abre a janela com ele; o que
//! começa com `-` e não está na tabela é um erro, e não uma janela vazia.
//!
//! Entra: os argumentos. Sai: o caminho a abrir, ou o fim do programa com 0
//! (feito), 1 (falhou) ou 2 (comando errado).
use crate::*;
use std::{ffi::OsString, path::PathBuf, process::exit};

type Args<'a> = &'a mut dyn Iterator<Item = OsString>;

struct Command {
    name: &'static str,
    takes: &'static str,
    help: &'static str,
    run: fn(Args) -> Result<(), String>,
}

const COMMANDS: &[Command] = &[
    Command {
        name: "serve",
        takes: "[OPTIONS] FOLDER",
        help: "Hosts a shared editing session (serve --help lists the options)",
        run: |args| collab::run(args).map_err(|error| error.to_string()),
    },
    Command {
        name: "--install-dictionary",
        takes: "LANGUAGE",
        help: "Downloads a spelling dictionary: pt, pt-PT, en, en-GB, es, fr, de or it",
        run: install_dictionary,
    },
    Command {
        name: "--bench",
        takes: "FILE.tex",
        help: "Measures the editor with a document, without a window",
        run: |args| benchmark::run(&file(args)?).map_err(|error| error.to_string()),
    },
    Command {
        name: "--check-fast-mode",
        takes: "FILE.tex [--layout]",
        help: "Reads a document as Fast Mode does, without a window",
        run: check_fast_mode,
    },
    Command {
        name: "--version",
        takes: "",
        help: "Prints the version",
        run: |_| {
            println!("texterm {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        },
    },
    Command {
        name: "--help",
        takes: "",
        help: "Prints this text",
        run: |_| {
            println!("{}", help());
            Ok(())
        },
    },
];

/// Faz o comando e termina, ou devolve o arquivo ou a pasta a abrir.
pub fn read(mut args: impl Iterator<Item = OsString>) -> Option<PathBuf> {
    let first = args.next()?;
    let name = match first.to_str() {
        Some("-h") => "--help",
        Some("-V") => "--version",
        name => name.unwrap_or_default(),
    };
    let command = COMMANDS.iter().find(|command| command.name == name);
    if command.is_none() && !name.starts_with('-') {
        // `texterm tese.tex`, ou "Abrir com" em um gerenciador de arquivos.
        let path = std::path::absolute(&first).ok();
        return path.filter(|path| path.exists());
    }
    attach_console();
    let Some(command) = command else {
        eprintln!("texterm: unknown option {name}\n\n{}", help());
        exit(2);
    };
    if let Err(error) = (command.run)(&mut args) {
        eprintln!("texterm {name}: {error}");
        exit(1);
    }
    exit(0);
}

fn help() -> String {
    let mut text = String::from("Usage: texterm [FILE or FOLDER]\n");
    for command in COMMANDS {
        let line = format!("texterm {} {}", command.name, command.takes);
        text += &format!("       {}\n           {}\n", line.trim_end(), command.help);
    }
    text.trim_end().to_owned()
}

/// O programa de janela do Windows nasce sem terminal; toma o de quem o chamou.
fn attach_console() {
    #[cfg(all(windows, not(debug_assertions)))]
    {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn AttachConsole(process_id: u32) -> i32;
        }
        unsafe { AttachConsole(u32::MAX) };
    }
}

fn file(args: Args) -> Result<PathBuf, String> {
    args.next()
        .map(PathBuf::from)
        .ok_or_else(|| "expected the path of a file".into())
}

fn install_dictionary(args: Args) -> Result<(), String> {
    let language = args.next().unwrap_or_default();
    let known = spelling::LANGUAGES.iter().map(|(code, _)| *code);
    let Some(language) = known.clone().find(|code| language == *code) else {
        let known: Vec<_> = known.collect();
        return Err(format!("expected one of {}", known.join(", ")));
    };
    let (config, ..) = load_settings();
    network::publish(config.offline, config.offline_blocks_session);
    integrations::dictionaries::install(language)?;
    println!(
        "{} is installed in {}",
        language,
        spelling::folder().display()
    );
    Ok(())
}

fn check_fast_mode(args: Args) -> Result<(), String> {
    let source = benchmark::source(&file(args)?).map_err(|error| error.to_string())?;
    if args.next().is_some_and(|arg| arg == "--layout") {
        benchmark::layout(&source, true);
    } else {
        preview::parser::Parser::default().parse(&ropey::Rope::from_str(&source));
    }
    Ok(())
}

#[test]
fn the_help_lists_every_command_and_a_path_is_opened() {
    let help = help();
    for command in COMMANDS {
        assert!(help.contains(command.name) && help.contains(command.help));
    }
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("maré 🌊.tex");
    std::fs::write(&path, "").unwrap();
    assert_eq!(read([path.clone().into()].into_iter()), Some(path));
    assert_eq!(read(["não existe.tex".into()].into_iter()), None);
    assert_eq!(read(std::iter::empty()), None);
    let mut none = std::iter::empty();
    assert!(install_dictionary(&mut none).is_err_and(|error| error.contains("pt-PT")));
}
