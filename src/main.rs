#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use texterm_interface::*;

mod app;
mod benchmark;
mod pdf_sync;

fn window_icon() -> egui::IconData {
    let image = image::load_from_memory(include_bytes!("../assets/logo/logo.ico"))
        .expect("Invalid embedded window icon")
        .into_rgba8();
    egui::IconData {
        width: image.width(),
        height: image.height(),
        rgba: image.into_raw(),
    }
}

static WINDOW_ICON: std::sync::LazyLock<std::sync::Arc<egui::IconData>> =
    std::sync::LazyLock::new(|| std::sync::Arc::new(window_icon()));

const TRANSPARENT_VIEWPORT: bool = true;
// Match the original transparent viewport. Let eframe choose the native
// presentation backend and configure its surface at window creation.
fn window_options() -> eframe::NativeOptions {
    eframe::NativeOptions {
        multisampling: 4,
        viewport: eframe::egui::ViewportBuilder::default()
            .with_icon(WINDOW_ICON.clone())
            .with_decorations(false)
            .with_transparent(TRANSPARENT_VIEWPORT)
            .with_inner_size([900.0, 640.0])
            .with_min_inner_size([360.0, 240.0]),
        ..Default::default()
    }
}

fn main() -> eframe::Result {
    let mut args = std::env::args_os().skip(1);
    let mut requested = None;
    if let Some(flag) = args.next() {
        // `texterm thesis.tex`, or "Open with" in a file manager.
        requested = std::path::absolute(&flag).ok().filter(|path| path.exists());
        #[cfg(all(windows, not(debug_assertions)))]
        if flag == "--bench"
            || flag == "--version"
            || flag == "--check-fast-mode"
            || flag == "serve"
        {
            #[link(name = "kernel32")]
            unsafe extern "system" {
                fn AttachConsole(process_id: u32) -> i32;
            }
            // Release GUI binaries need to attach to the invoking terminal.
            unsafe { AttachConsole(u32::MAX) };
        }
        if flag == "serve" {
            if let Err(error) = collab::run(args) {
                eprintln!("texterm serve: {error}");
                std::process::exit(1);
            }
            return Ok(());
        }
        if flag == "--version" {
            println!("texterm {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        if flag == "--bench" {
            let Some(path) = args.next() else {
                eprintln!("Expected a TeX file path");
                std::process::exit(2);
            };
            if let Err(error) = benchmark::run(std::path::Path::new(&path)) {
                eprintln!("Benchmark failed: {error}");
                std::process::exit(1);
            }
            return Ok(());
        }
        if flag == "--check-fast-mode" {
            let Some(path) = args.next() else {
                eprintln!("Expected a TeX file path");
                std::process::exit(2);
            };
            let source = benchmark::source(std::path::Path::new(&path)).unwrap_or_else(|error| {
                eprintln!("Cannot read TeX file: {error}");
                std::process::exit(1);
            });
            if args.next().is_some_and(|arg| arg == "--layout") {
                benchmark::layout(&source, true);
            } else {
                preview::parser::Parser::default().parse(&ropey::Rope::from_str(&source));
            }
            return Ok(());
        }
    }
    ui::fonts::scan_in_background();
    let options = window_options();
    let migration_error = migration::run().err().map(|error| error.to_string());
    let (mut config, first_launch, config_error) = config::Config::start();
    let config_error = migration_error.or(config_error);
    if config.auto_prune_build_cache {
        std::thread::spawn(compiler::runner::prune_build_cache);
    }
    let config_error =
        config_error.or_else(|| config.initialize_recipes().err().map(|e| e.to_string()));
    let config_error = config_error.or_else(|| keybinds::initialize().err().map(|e| e.to_string()));
    let config_error = config_error.or_else(|| {
        let text = std::fs::read_to_string(config::config_path()).ok()?;
        let table = text.parse::<toml::Table>().ok()?;
        if [
            "keybinds",
            "inline_math",
            "display_math",
            "recipes",
            "compiler_cmd",
        ]
        .iter()
        .any(|k| table.contains_key(*k))
        {
            config.save().err().map(|e| e.to_string())
        } else {
            None
        }
    });
    let strings = i18n::Strings::load(&config.language);
    strings.activate();
    let title = strings.app_title.clone();
    eframe::run_native(
        &title,
        options,
        Box::new(move |context| {
            context
                .egui_ctx
                .tessellation_options_mut(|options| options.feathering = true);
            // Font definitions become available at the beginning of the first pass.
            let warm = std::sync::Once::new();
            let key_size = config.ui_font_size;
            context.egui_ctx.on_begin_pass(
                "warm_key_pills",
                std::sync::Arc::new(move |ui| {
                    warm.call_once(|| {
                        let font = ui::help_modals::key_font(key_size);
                        ui.fonts_mut(|fonts| {
                            for ch in (' '..='~').chain(['←', '↑', '→', '↓', '↵', '⇧', '⌫'])
                            {
                                fonts.layout_no_wrap(
                                    ch.to_string(),
                                    font.clone(),
                                    egui::Color32::WHITE,
                                );
                            }
                        });
                    });
                }),
            );
            let mut app = app::Texterm::new(context, config, strings, config_error, first_launch);
            if let Some(path) = requested {
                app.open_argument(path, &context.egui_ctx);
            }
            match recovery::Recovery::open(&crate::files::folders::local_dir().join("recovery")) {
                Ok(recovery) => {
                    recovery.install_hook();
                    app.recovery = Some(recovery);
                }
                Err(error) => app.recovery_error(error),
            }
            Ok(Box::new(app))
        }),
    )
}

#[test]
fn embedded_window_icon_decodes() {
    let icon = window_icon();
    assert_eq!((icon.width, icon.height), (256, 256));
    let data = include_bytes!("../assets/logo/logo.ico");
    let count = u16::from_le_bytes([data[4], data[5]]) as usize;
    for size in [16, 24, 32, 48, 64, 0] {
        assert!(
            data[6..]
                .as_chunks::<16>()
                .0
                .iter()
                .take(count)
                .any(|entry| entry[..2] == [size, size])
        );
    }
    assert_eq!(icon.rgba.len(), (icon.width * icon.height * 4) as usize);
}
