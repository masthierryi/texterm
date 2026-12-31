//! Manual pictures of one interface style, saved under `target/pictures`.
//!
//! Run the ignored test on Windows with `TEXTERM_PICTURE` set to a style ID.
//! The pictures are for inspection and are never compared with reference files.
use super::*;
use egui_kittest::Harness;
use image::{RgbaImage, imageops};

/// The style ID to capture.
const STYLE: &str = "TEXTERM_PICTURE";
const WIDE: egui::Vec2 = vec2(1100., 680.);
const NARROW: egui::Vec2 = vec2(600., 420.);
const TEXT: &str = "\\documentclass{article}\n\\begin{document}\n\\section{Introdução}\n\
Uma ação simples, com $a^2 + b^2 = c^2$ e um texto que ocupa mais de uma linha na janela \
estreita.\n\n% Um comentário\n\\begin{itemize}\n  \\item Primeiro\n  \\item Segundo\n\
\\end{itemize}\n\\end{document}\n";

#[derive(Clone, Copy, PartialEq, Debug)]
enum Scene {
    Editor,
    Home,
    Settings,
    Dialog,
    Finder,
}

fn problem(line: usize, warning: bool) -> Diagnostic {
    Diagnostic {
        path: Some("main.tex".into()),
        line,
        column: 1,
        warning,
        message: if warning {
            "Overfull line"
        } else {
            "Undefined command"
        }
        .into(),
        compiler: true,
        length: 3,
        package: None,
    }
}

fn picture(
    scene: Scene,
    config: Config,
    root: &Path,
    size: egui::Vec2,
    scale: f32,
) -> Harness<'static, Texterm> {
    let root = root.to_owned();
    let mut harness = Harness::builder()
        .with_size(size)
        .with_pixels_per_point(scale)
        .with_render_every_step(false)
        // The usual filter of the tests does not repeat a texture, and no pattern is seen.
        .with_render_options(eframe::egui_wgpu::RendererOptions {
            predictable_texture_filtering: false,
            ..eframe::egui_wgpu::RendererOptions::PREDICTABLE
        })
        .wgpu()
        .build_eframe(move |context| {
            let mut app = Texterm::new(context, config, Strings::default(), None, false);
            app.notices = None;
            app.watch = None;
            app.open_folder(root.clone(), false);
            app.open_project_file(root.join("main.tex"));
            app.compiler_issues = vec![problem(3, false), problem(4, true)];
            app
        });
    harness.run_steps(3);
    let ctx = harness.ctx.clone();
    let app = harness.state_mut();
    match scene {
        Scene::Editor => {}
        Scene::Home => {
            let place = PathBuf::from("Documents");
            app.home = Some(ui::home::Home::at(ui::home::Page::New, place));
        }
        Scene::Settings => app.settings = Some(app.config.clone()),
        Scene::Dialog => app.action(Action::TempFile, &ctx),
        Scene::Finder => app.action(Action::Quick, &ctx),
    }
    harness
}

/// Render a settled frame at half size for manual inspection.
fn settled(mut harness: Harness<'static, Texterm>) -> RgbaImage {
    // A frame counts as a quarter of a second, and the cursor blinks for ten.
    harness.run_steps(44);
    let mut quiet = 0;
    for _ in 0..200 {
        let last = harness.output().shapes.clone();
        std::thread::sleep(std::time::Duration::from_millis(20));
        harness.run_steps(1);
        let output = harness.output();
        // Who waits for another thread asks for a frame soon, with the screen still.
        let asked = output.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
        let rests = last == output.shapes && asked > std::time::Duration::from_millis(100);
        quiet = if rests { quiet + 1 } else { 0 };
        if quiet == 5 {
            break;
        }
    }
    assert_eq!(quiet, 5, "the screen never rests");
    let whole = harness.render().unwrap();
    let (width, height) = (whole.width() / 2, whole.height() / 2);
    imageops::resize(&whole, width, height, imageops::FilterType::Triangle)
}

#[test]
#[ignore = "manual GPU capture; writes target/pictures"]
fn capture_style_pictures() {
    let style = std::env::var(STYLE).unwrap_or_else(|_| "code".into());
    assert!(
        !style.is_empty()
            && style
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-'),
        "invalid style ID"
    );
    // A style that is a package is seen as who imports it sees it.
    let package = Path::new("styles").join(&style);
    if package.is_dir() {
        let files = ui::styles::package::files::read_folder(&package).unwrap();
        let place = ui::styles::dir().join(&style);
        ui::styles::package::files::write_folder(&place, &files).unwrap();
        ui::styles::refresh();
        let installed = ui::styles::named(&style);
        let warnings = &installed.package().expect("the package").warnings;
        assert!(warnings.is_empty(), "{warnings:?}");
    }
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path().join("Tese ção");
    fs::create_dir_all(root.join("capítulos")).unwrap();
    for (name, text) in [
        ("main.tex", TEXT),
        ("refs.bib", "@book{a, title = {A}}\n"),
        ("capítulos/um.tex", "Um\n"),
    ] {
        fs::write(root.join(name), text).unwrap();
    }
    let ([dark, light], _) = ui::styles::named(&style).themes();
    let dressed = |theme: &str| {
        let mut config = Config {
            ui_style: style.clone(),
            show_hints_on_startup: false,
            // "System" is written with the language of the computer.
            language: "en".into(),
            ..Default::default()
        };
        ui::styles::switch(&mut config, if style == "tui" { "code" } else { "tui" });
        config.theme = theme.into();
        if style == "tui" {
            // The usual letter of the terminal is not in every computer.
            config.interface_font = "JetBrains Mono".into();
        }
        config
    };
    assert!(
        ui::styles::names().contains(&style),
        "unknown style: {style}"
    );
    let output = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("target/pictures")
        .join(&style);
    fs::create_dir_all(&output).unwrap();
    let look = |harness, name: &str| {
        settled(harness)
            .save(output.join(format!("{name}.webp")))
            .unwrap()
    };
    for (shade, theme) in [("dark", dark), ("light", light)] {
        for (width, size) in [("wide", WIDE), ("narrow", NARROW)] {
            for scene in [
                Scene::Editor,
                Scene::Home,
                Scene::Settings,
                Scene::Dialog,
                Scene::Finder,
            ] {
                let harness = picture(scene, dressed(theme), &root, size, 1.);
                let scene = format!("{scene:?}").to_lowercase();
                look(harness, &format!("{shade}-{width}-{scene}"));
            }
        }
    }
    let harness = picture(Scene::Editor, dressed(dark), &root, NARROW, 1.5);
    look(harness, "scaled");
    let clear = Config {
        window_backdrop: config::WindowBackdrop::PlainAlpha,
        window_opacity: 0.5,
        ..dressed(dark)
    };
    let harness = picture(Scene::Editor, clear, &root, NARROW, 1.);
    look(harness, "translucent");
}
