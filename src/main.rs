#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod compiler;
mod config;
mod editor;
mod fonts;
mod i18n;
mod keybinds;
mod pdf_viewer;
mod preview;
mod project;
mod snippets;
mod theme;
mod ui;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        multisampling: 4,
        viewport: eframe::egui::ViewportBuilder::default()
            .with_decorations(false)
            .with_transparent(true)
            .with_inner_size([900.0, 640.0])
            .with_min_inner_size([360.0, 240.0]),
        ..Default::default()
    };
    let (mut config, config_error) = config::Config::start();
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
    let title = strings.app_title.clone();
    eframe::run_native(
        &title,
        options,
        Box::new(move |context| {
            context
                .egui_ctx
                .tessellation_options_mut(|options| options.feathering = true);
            Ok(Box::new(app::Texterm::new(
                context,
                config,
                strings,
                config_error,
            )))
        }),
    )
}
