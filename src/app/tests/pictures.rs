//! The pictures of every style, compared with the ones of `tests/pictures`.
//!
//! The idea: the renderer without a graphics card of Windows draws the same everywhere, so
//! a difference is a change of the interface. Each style runs in a process of its own, as
//! the active style and the folders belong to the whole program. A picture is
//! taken when the frames stop changing: what loads in the background has arrived.
//!
//! After a change that is wanted: `UPDATE_SNAPSHOTS=1 cargo test pictures`, and look at
//! each picture before keeping it.
use super::*;
use egui_kittest::Harness;
use image::{RgbaImage, imageops};

/// A style, or half of its pictures: `blocks`, `blocks:dark`.
const STYLE: &str = "TEXTERM_PICTURE";
const WIDE: egui::Vec2 = vec2(1100., 680.);
const NARROW: egui::Vec2 = vec2(600., 420.);
/// Another version of the renderer rounds the edges in its way: how far a channel may be,
/// and how many pixels may be farther than that.
const SHADE: u8 = 12;
const PIXELS: usize = 40;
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

/// The picture when nothing changes any more, in half of its size: what moves by a pixel
/// is still seen, and the repository stays small.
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

/// Says what is different, and leaves the new picture beside the old one.
fn compare(now: &RgbaImage, name: &str) -> Option<String> {
    let folder = Path::new("tests/pictures");
    let kept = folder.join(format!("{name}.webp"));
    let new = folder.join(format!("{name}.new.webp"));
    let _ = fs::remove_file(&new);
    let save = |path: &Path| {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        now.save(path).unwrap();
    };
    let old = image::open(&kept).map(|image| image.into_rgba8());
    let why = match &old {
        Err(error) => error.to_string(),
        Ok(old) if old.dimensions() != now.dimensions() => "another size".into(),
        Ok(old) => {
            let far = |(a, b): &(&image::Rgba<u8>, &image::Rgba<u8>)| {
                a.0.iter().zip(b.0).any(|(a, b)| a.abs_diff(b) > SHADE)
            };
            let count = old.pixels().zip(now.pixels()).filter(far).count();
            if count <= PIXELS {
                return None;
            }
            format!("{count} pixels")
        }
    };
    if std::env::var_os("UPDATE_SNAPSHOTS").is_some() {
        save(&kept);
        return None;
    }
    save(&new);
    Some(format!("{name}: {why}, see {}", new.display()))
}

#[test]
#[ignore = "one style, in a process that `pictures_of_every_style` opens"]
fn pictures_of_a_style() {
    let Ok(asked) = std::env::var(STYLE) else {
        return;
    };
    let (style, half) = asked.split_once(':').unwrap_or((&asked, ""));
    let style = style.to_owned();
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
    let mut different = vec![];
    let mut look = |harness, name: String| different.extend(compare(&settled(harness), &name));
    for (shade, theme) in [("dark", dark), ("light", light)] {
        if !half.is_empty() && half != shade {
            continue;
        }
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
                look(harness, format!("{style}/{shade}-{width}-{scene}"));
            }
        }
    }
    if half != "light" {
        let harness = picture(Scene::Editor, dressed(dark), &root, NARROW, 1.5);
        look(harness, format!("{style}/scaled"));
        let clear = Config {
            window_backdrop: config::WindowBackdrop::PlainAlpha,
            window_opacity: 0.5,
            ..dressed(dark)
        };
        let harness = picture(Scene::Editor, clear, &root, NARROW, 1.);
        look(harness, format!("{style}/translucent"));
    }
    assert!(different.is_empty(), "{}", different.join("\n"));
}

#[test]
fn pictures_of_every_style() {
    let program = std::env::current_exe().unwrap();
    let running: Vec<_> = ui::styles::names()
        .into_iter()
        .flat_map(|style| ["dark", "light"].map(|half| format!("{style}:{half}")))
        .map(|style| {
            let child = std::process::Command::new(&program)
                .args([
                    "--exact",
                    "app::tests::pictures::pictures_of_a_style",
                    "--ignored",
                ])
                .env(STYLE, &style)
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped())
                .spawn()
                .unwrap();
            (style, child)
        })
        .collect();
    let mut failed = String::new();
    for (style, child) in running {
        let output = child.wait_with_output().unwrap();
        let said =
            String::from_utf8_lossy(&output.stdout) + String::from_utf8_lossy(&output.stderr);
        if !output.status.success() || !said.contains("1 passed") {
            failed += &format!("{style}:\n{said}\n");
        }
    }
    assert!(failed.is_empty(), "{failed}");
}
