#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
//! The beginning of the program: reads the arguments and the settings and opens the
//! window.
//!
//! The idea: nothing slow before the first screen. The fonts of the system and the
//! cleaning of the cache start on another thread, and a settings file with an error
//! becomes a notice with the factory value, never a program that does not open.

use eframe::wgpu;
use texterm_interface::*;
use winit::event_loop::EventLoop;

mod app;
mod benchmark;
mod cli;
mod keys;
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
// A transparent window from the start. eframe chooses how the system presents it and
// configures the surface when creating it.
fn window_options() -> eframe::NativeOptions {
    let mut graphics = eframe::egui_wgpu::WgpuConfiguration::default();
    if let eframe::egui_wgpu::WgpuSetup::CreateNew(setup) = &mut graphics.wgpu_setup {
        // A text editor needs few and small textures. By default the graphics library
        // reserves blocks of 64 and 128 MiB, as for a game; these start at 4 and 8.
        let usual = setup.device_descriptor.clone();
        setup.device_descriptor = std::sync::Arc::new(move |adapter| wgpu::DeviceDescriptor {
            memory_hints: wgpu::MemoryHints::MemoryUsage,
            ..usual(adapter)
        });
    }
    let window = workspace::Window::load();
    let mut viewport = egui::ViewportBuilder::default()
        .with_icon(WINDOW_ICON.clone())
        .with_decorations(false)
        .with_transparent(TRANSPARENT_VIEWPORT)
        .with_inner_size(window.size.unwrap_or([900., 640.]))
        .with_min_inner_size([360., 240.])
        .with_maximized(window.maximized);
    if let Some(position) = window.position {
        viewport = viewport.with_position(position);
    }
    eframe::NativeOptions {
        wgpu_options: graphics,
        // FAST and tool glyphs are triangle meshes without egui's feathered edges.
        multisampling: 4,
        viewport,
        ..Default::default()
    }
}

/// Reads the settings, the recipes and the shortcuts. What fails becomes a notice and the
/// program opens with the factory value; what belonged to another version was copied, and
/// the notice says where.
fn load_settings() -> (config::Config, bool, Option<String>, i18n::Strings) {
    let (mut config, mut first_launch) = (config::Config::default(), false);
    let (mut copies, mut errors) = (vec![], vec![]);
    match config::Config::load() {
        Ok((own, is_new, copy)) => {
            let again = std::env::var_os("TEXTERM_FIRST_LAUNCH").is_some();
            (config, first_launch) = (own, is_new || again);
            copies.extend(copy);
        }
        Err(error) => errors.push(error),
    }
    let strings = i18n::Strings::load(&config.language);
    strings.activate();
    for result in [
        config.initialize_recipes(),
        keybinds::initialize(),
        theme::initialize(),
    ] {
        match result {
            Ok(copy) => copies.extend(copy),
            Err(error) => errors.push(error),
        }
    }
    let mut notice: Vec<String> = errors
        .iter()
        .map(|error| i18n::message(&strings.config_error, "error", &error.to_string()))
        .collect();
    if !copies.is_empty() {
        let text = "The following settings files belonged to another version and were updated. Compatible values were preserved. Backup copies:";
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
    let requested = cli::read(std::env::args_os().skip(1));
    ui::fonts::scan_in_background();
    let options = window_options();
    let (config, first_launch, notice, strings) = load_settings();
    let old_keys = files::folders::local_dir().join("secrets.toml");
    if old_keys.exists() {
        let ai_address = config.ai_base_url.clone();
        std::thread::spawn(move || vault::adopt(&old_keys, &ai_address));
    }
    if config.auto_prune_build_cache {
        std::thread::spawn(compiler::runner::prune_build_cache);
    }
    let title = strings.app_title.clone();
    let opened = std::rc::Rc::new(std::cell::Cell::new(false));
    let is_open = opened.clone();
    let events = EventLoop::<eframe::UserEvent>::with_user_event().build()?;
    let app = eframe::create_native(
        &title,
        options,
        Box::new(move |context| {
            is_open.set(true);
            context
                .egui_ctx
                .tessellation_options_mut(|options| options.feathering = true);
            // The fonts become available at the beginning of the first frame.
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
            match recovery::Recovery::open(&crate::files::folders::local_dir().join("recovery")) {
                Ok(recovery) => {
                    recovery.install_hook();
                    app.recovery = Some(recovery);
                }
                Err(error) => app.recovery_error(error),
            }
            app.resume_desktop(requested, first_launch);
            Ok(Box::new(app))
        }),
        &events,
    );
    let modifiers = Default::default();
    events.run_app(&mut keys::Keys { app, modifiers })?;
    if !opened.get() {
        // The graphics library chooses one way of drawing and gives up when its driver fails.
        // OpenGL is the way that nearly every computer has: the program opens again with it,
        // once.
        if std::env::var_os("WGPU_BACKEND").is_none()
            && let Ok(program) = std::env::current_exe()
            && let Ok(end) = std::process::Command::new(program)
                .args(std::env::args_os().skip(1))
                .env("WGPU_BACKEND", "gl")
                .envs(first_launch.then_some(("TEXTERM_FIRST_LAUNCH", "1")))
                .status()
        {
            std::process::exit(end.code().unwrap_or(1));
        }
        eprintln!("texterm: no window could be opened. Check the graphics driver.");
        std::process::exit(1);
    }
    Ok(())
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
