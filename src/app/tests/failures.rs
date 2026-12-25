//! What goes wrong outside the program: damaged files, a full disk, missing things.
//!
//! The idea: each case is set up for real, with real bytes, and the demand is always the
//! same: the window opens, says what happened and does not damage what is left. What
//! touches the settings runs in a process of its own, because they belong to the program.
use super::*;
use std::io::Write;

/// Garbage that is not UTF-8, broken TOML, an empty file and one of the wrong type.
const GARBAGE: [&[u8]; 4] = [
    b"\xff\xfe\x00 nada \x80\x81",
    b"schema_version = \n[[[",
    b"",
    b"schema_version = 1\ntheme = 3\nui_style = []\nautocomplete_max = \"a\"\nmodules = 7\n",
];

#[test]
fn broken_settings_still_open_the_window() {
    apart("app::tests::failures::with_broken_settings");
}

#[test]
#[ignore = "broken_settings_still_open_the_window runs it"]
fn with_broken_settings() {
    let folder = crate::files::folders::config_dir();
    for garbage in GARBAGE {
        fs::create_dir_all(folder.join("styles")).unwrap();
        let names = [
            "config.toml",
            "keybinds.toml",
            "recipes.toml",
            "snippets.toml",
            "dictionary.toml",
            "themes.toml",
            "styles/modern.toml",
        ];
        for name in names {
            fs::write(folder.join(name), garbage).unwrap();
        }
        let (config, _, notice, strings) = crate::load_settings();
        let ctx = Context::default();
        let creation = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = Texterm::new(&creation, config, strings, notice, false);
        app.watch = None;
        for size in [vec2(800., 600.), vec2(1200., 800.)] {
            draw(&ctx, &mut app, size, vec![]);
        }
        app.notices = None;
        app.action(Action::Settings, &ctx);
        draw(&ctx, &mut app, vec2(1200., 800.), vec![]);
        // A file with an error belongs to who wrote it: it is not replaced by a factory
        // one.
        if garbage.starts_with(b"schema_version = \n") {
            assert_eq!(fs::read(folder.join("config.toml")).unwrap(), garbage);
        }
    }
}

#[test]
fn a_full_disk_leaves_the_old_file() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("tese ç 🌊.tex");
    fs::write(&path, "o texto de antes").unwrap();
    let full = crate::files::write_file(&path, |file| {
        file.write_all(b"metade do")?;
        Err(std::io::ErrorKind::StorageFull.into())
    });
    assert_eq!(full.unwrap_err().kind(), std::io::ErrorKind::StorageFull);
    assert_eq!(fs::read_to_string(&path).unwrap(), "o texto de antes");
    assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 1);
}

/// With PDFium present, a damaged PDF; without it, its absence. In both cases, a sentence
/// in the place of the page.
#[test]
fn a_broken_pdf_is_a_message_and_not_a_crash() {
    let folder = tempfile::tempdir().unwrap();
    let whole = include_bytes!("../../../examples/thesis_benchmark/main.pdf");
    let cases: [(&str, &[u8]); 4] = [
        ("vazio.pdf", b""),
        ("lixo.pdf", b"\x00\x01\x02 nada de PDF"),
        ("cabecalho.pdf", b"%PDF-1.7\n%%EOF"),
        ("partido.pdf", &whole[..whole.len() / 2]),
    ];
    for (name, bytes) in cases {
        let path = folder.path().join(name);
        fs::write(&path, bytes).unwrap();
        let (ctx, mut app) = bare_app(Config::default());
        app.open_project_file(path);
        for _ in 0..20 {
            draw(&ctx, &mut app, vec2(1100., 700.), vec![]);
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }
}
