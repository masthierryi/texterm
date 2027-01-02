//! The program through the command line.
//!
//! The idea: a table. Each command is a name, what it receives, a sentence of help and
//! the function that does it; `--help` is the printed table, so the help has no way of
//! falling behind. A path opens the window with it; what starts with `-` and is not in
//! the table is an error, and not an empty window.
//!
//! In: the arguments. Out: the path to open, or the end of the program with 0 (done), 1
//! (failed) or 2 (wrong command).
use crate::*;
use std::{ffi::OsString, path::PathBuf, process::exit};

mod style;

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
        takes: "[OPTIONS]",
        help: "Hosts a shared editing session (serve --help lists the options)",
        run: |args| collab::run(args).map_err(|error| error.to_string()),
    },
    Command {
        name: "--import-style",
        takes: "ZIP_OR_NAME",
        help: "Installs and uses a local style ZIP; the .zip extension is optional",
        run: style::import,
    },
    Command {
        name: "--reset-style",
        takes: "",
        help: "Goes back to the Code style, when another one cannot be used",
        run: |_| reset_style(),
    },
    Command {
        name: "--install-dictionary",
        takes: "LANGUAGE",
        help: "Downloads a spelling dictionary: pt, pt-PT, en, en-GB, es, fr, de or it",
        run: install_dictionary,
    },
    Command {
        name: "--install-tex-live",
        takes: "",
        help: "Downloads, checks and opens the official installer of TeX Live, on Windows",
        run: |_| {
            let (config, ..) = load_settings();
            network::publish(config.offline, config.offline_blocks_session);
            integrations::tex::install(integrations::tex::TEX_LIVE)
        },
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

/// Does the command and ends, or gives back the file or folder to open.
pub fn read(mut args: impl Iterator<Item = OsString>) -> Option<PathBuf> {
    let first = args.next()?;
    let name = match first.to_str() {
        Some("-h") => "--help",
        Some("-V") => "--version",
        name => name.unwrap_or_default(),
    };
    let command = COMMANDS.iter().find(|command| command.name == name);
    if command.is_none() && !name.starts_with('-') {
        // `texterm thesis.tex`, or "Open with" in a file manager.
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

/// The windowed program of Windows is born without a terminal; it takes the one of who
/// called it.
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

fn reset_style() -> Result<(), String> {
    let mut config = config::Config::load().map_err(|error| error.to_string())?.0;
    ui::styles::refresh();
    go_to_code(&mut config);
    ui::styles::commit(&mut config)
        .and_then(|()| config.save())
        .map_err(|error| error.to_string())?;
    println!("The style is Code. The other styles are still installed.");
    Ok(())
}

fn go_to_code(config: &mut config::Config) {
    let old = std::mem::replace(&mut config.ui_style, ui::styles::package::CODE.into());
    ui::styles::switch(config, &old);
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
    let mut config = config::Config {
        ui_style: "doll".into(),
        ..Default::default()
    };
    go_to_code(&mut config);
    assert_eq!((&*config.ui_style, &*config.theme), ("code", "Code Dark"));
    let mut none = std::iter::empty();
    assert!(install_dictionary(&mut none).is_err_and(|error| error.contains("pt-PT")));
}
