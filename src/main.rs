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

/// Lê os ajustes, as receitas e os atalhos. O que falha vira um aviso e o
/// programa abre com o valor de fábrica; o que era de outra versão foi
/// copiado, e o aviso diz onde.
fn load_settings() -> (config::Config, bool, Option<String>, i18n::Strings) {
    let (mut config, mut first_launch) = (config::Config::default(), false);
    let (mut copies, mut errors) = (vec![], vec![]);
    match config::Config::load() {
        Ok((own, is_new, copy)) => {
            (config, first_launch) = (own, is_new);
            copies.extend(copy);
        }
        Err(error) => errors.push(error),
    }
    for result in [config.initialize_recipes(), keybinds::initialize()] {
        match result {
            Ok(copy) => copies.extend(copy),
            Err(error) => errors.push(error),
        }
    }
    let strings = i18n::Strings::load(&config.language);
    strings.activate();
    let mut notice: Vec<String> = errors
        .iter()
        .map(|error| i18n::message(&strings.config_error, "error", &error.to_string()))
        .collect();
    if !copies.is_empty() {
        let text = "Some settings files came from another version, and were written again. What still means the same was kept. The old files are here:";
        notice.push(i18n::tr(text).to_owned());
        notice.extend(copies.iter().map(|path| path.display().to_string()));
    }
    (
        config,
        first_launch,
        (!notice.is_empty()).then(|| notice.join("\n")),
        strings,
    )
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
    let (config, first_launch, notice, strings) = load_settings();
    if config.auto_prune_build_cache {
        std::thread::spawn(compiler::runner::prune_build_cache);
    }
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
            let mut app = app::Texterm::new(context, config, strings, notice, first_launch);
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
