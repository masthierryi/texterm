use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    path::PathBuf,
    sync::mpsc::{self, Receiver},
};

pub const DEFAULT_CONFIG: &str = r#"# texterm settings. Changes are reloaded after this file is saved.

# Appearance. Colors use red, green, blue, and alpha channels (0 to 255).
theme = "Gruvbox Material Dark"
relative_line_numbers = false
tab_sizing = "fit_text"
enable_editor_tabs = true
enable_viewer_tabs = true
hide_build_files = false
image_default_dir = "images"
image_placement = "htbp"
image_default_width = "0.8"
image_include_caption = true
image_include_label = true
auto_save = false
compile_on_save = false
auto_prune_build_cache = true
draft_show_images = false
draft_show_tikz = false
draft_show_tables = true
draft_show_listings = false
draft_resolve_references = false
precompile_preamble = false
tikz_externalize = false
show_problems_panel = false
word_wrap = false
# Visual guide only. Position is measured in editor columns and width in pixels.
show_column_guide = true
column_guide_position = 80
column_guide_width = 1.0
show_project_tree = false
line_number_min_width = 16.0
scrollbar_mode = "hidden" # always, hover (overlay), or hidden
scrollbar_width = 6.0
window_opacity = 1.0
problems_panel_height = 150.0
project_tree_width = 220.0
remember_project_state = true
window_controls_style = "dots_9x9"
show_status_bar = false
show_menu_hint = false
border_width = 1.0
ui_font_family = "Iosevka"
ui_font_size = 14.0
language = "en"
editor_font_size = 14.0
editor_font_family = "Iosevka" # monospace, proportional, or an installed font family
# bg_color = [24, 26, 31, 255]
# fg_color = [223, 227, 233, 255]
# accent_color = [133, 185, 241, 255]
line_numbers = true
padding = 10.0

# Menus and discovery.
menu_bar_mode = "hidden" # hover, always, or hidden
show_hints_on_startup = true

# Editing and LaTeX.
toolbar_style = "contour"
corner_radius = 4
editor_mode = "standard" # standard or vim
inline_preview = false
snippets_enabled = true
indent_width = 4

# Steps run in the document directory. %DOC% includes the extension, %DOC_NO_EXT% omits it.
active_recipe = "LuaLaTeX"
last_used_recipe = "LuaLaTeX"
# Edit compile steps in recipes.toml.
always_on_top = false
pdf_opacity = 1.0
pdf_match_interface_opacity = false
pdf_canvas_match_theme = false
pdf_fg_match_theme = false
pdf_bg_match_theme = false
pdf_status_mode = "theme"
pdf_view_mode = "single"
pdf_invert_colors = false
pdf_recolor_enabled = false
pdf_fg_color = [255, 255, 255, 255]
pdf_bg_color = [0, 0, 0, 255]
pdf_show_border = false
pdf_canvas_match_bg = true
pdf_canvas_color = [36, 36, 40, 255]
fast_render_enabled = true
fast_comment_opacity = 0.45
cursor_blink = true
fold_part = true
fold_chapter = true
fold_section = true
fold_subsection = true
fold_subsubsection = true
fold_subsubsubsection = true
fold_subsubsubsubsection = true
fold_comments = true
fold_listings = true
fold_tikz = true
fold_math = false
fold_figures = false
equation_alignment = "center"
title_alignment = "center"
author_alignment = "center"
date_alignment = "center"
caption_alignment = "center"
pdf_selection_color = [100, 170, 255, 85]

# Keyboard shortcuts are stored in keybinds.toml.
"#;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct CompileStep {
    pub program: String,
    pub args: Vec<String>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CompileRecipe {
    pub name: String,
    pub steps: Vec<CompileStep>,
}
#[derive(Serialize, Deserialize)]
struct RecipeFile {
    recipes: Vec<CompileRecipe>,
}

pub fn recipes_path() -> PathBuf {
    config_dir().join("recipes.toml")
}

fn command_word(word: &String) -> String {
    if !word.is_empty() && !word.contains([' ', '\t', '\n', '\r', '\'', '"', '\\']) {
        word.clone()
    } else {
        format!("'{}'", word.replace('\'', r"'\''"))
    }
}

pub fn recipe_template(recipes: &[CompileRecipe]) -> String {
    let mut text = String::from(
        r#"# Each recipe is a list of commands, run in order without a shell.
# Quote paths or arguments containing spaces. Use single quotes for Windows paths.
# %DOC% is the main filename with its extension, e.g. main.tex.
# %DOC_NO_EXT% is the filename without its extension, e.g. main.
# Save to reload, then select a default recipe in Settings under LaTeX.

[recipes]
"#,
    );
    for recipe in recipes {
        text.push_str(&format!(
            "{} = [\n",
            toml_edit::Value::from(recipe.name.as_str())
        ));
        for step in &recipe.steps {
            let command = std::iter::once(&step.program)
                .chain(&step.args)
                .map(command_word)
                .collect::<Vec<_>>()
                .join(" ");
            text.push_str(&format!("    {},\n", toml_edit::Value::from(command)));
        }
        text.push_str("]\n");
    }
    text
}

fn command_step(command: &str) -> Option<CompileStep> {
    let mut tokens = Vec::new();
    let mut token = String::new();
    let mut quote = None;
    let mut started = false;
    let mut chars = command.chars().peekable();
    while let Some(ch) = chars.next() {
        if quote == Some(ch) {
            quote = None;
        } else if quote.is_none() && matches!(ch, '\'' | '"') {
            quote = Some(ch);
            started = true;
        } else if ch == '\\'
            && quote != Some('\'')
            && chars.peek().is_some_and(|&next| {
                matches!(next, '"' | '\\')
                    || quote.is_none() && (next.is_whitespace() || next == '\'')
            })
        {
            token.push(chars.next()?);
            started = true;
        } else if ch.is_whitespace() && quote.is_none() {
            if started {
                tokens.push(std::mem::take(&mut token));
                started = false;
            }
        } else {
            token.push(ch);
            started = true;
        }
    }
    if quote.is_some() {
        return None;
    }
    if started {
        tokens.push(token);
    }
    let mut words = tokens.into_iter();
    Some(CompileStep {
        program: words.next()?,
        args: words.collect(),
    })
}

pub fn parse_recipes(text: &str) -> io::Result<Vec<CompileRecipe>> {
    let invalid = || {
        io::Error::new(
            io::ErrorKind::InvalidData,
            crate::i18n::Strings::default().recipe_invalid,
        )
    };
    let doc = text
        .parse::<toml_edit::DocumentMut>()
        .map_err(io::Error::other)?;
    let recipes = if let Some(table) = doc.get("recipes").and_then(|item| item.as_table_like()) {
        table
            .iter()
            .map(|(name, commands)| {
                let steps = commands
                    .as_array()?
                    .iter()
                    .map(|v| command_step(v.as_str()?))
                    .collect::<Option<Vec<_>>>()?;
                Some(CompileRecipe {
                    name: name.into(),
                    steps,
                })
            })
            .collect::<Option<Vec<_>>>()
            .ok_or_else(invalid)?
    } else {
        toml::from_str::<RecipeFile>(text)
            .map_err(io::Error::other)?
            .recipes
    };
    if recipes.is_empty()
        || recipes.iter().enumerate().any(|(i, r)| {
            r.name.trim().is_empty()
                || r.name == "last_used"
                || recipes[..i].iter().any(|other| other.name == r.name)
                || r.steps.is_empty()
                || r.steps.iter().any(|step| step.program.trim().is_empty())
        })
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            crate::i18n::Strings::default().recipe_invalid,
        ));
    }
    Ok(recipes)
}

pub fn recipe_presets() -> Vec<CompileRecipe> {
    let lua = CompileStep {
        program: "lualatex".into(),
        args: ["-interaction=nonstopmode", "-synctex=1", "%DOC%"]
            .map(String::from)
            .into(),
    };
    vec![
        CompileRecipe {
            name: "LuaLaTeX".into(),
            steps: vec![lua.clone()],
        },
        CompileRecipe {
            name: "LuaLaTeX + Biber".into(),
            steps: vec![
                lua.clone(),
                CompileStep {
                    program: "biber".into(),
                    args: vec!["%DOC_NO_EXT%".into()],
                },
                lua.clone(),
                lua,
            ],
        },
    ]
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TabSizing {
    #[default]
    FitText,
    EqualWidth,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub theme: String,
    pub relative_line_numbers: bool,
    pub tab_sizing: TabSizing,
    pub enable_editor_tabs: bool,
    pub enable_viewer_tabs: bool,
    pub hide_build_files: bool,
    pub image_default_dir: String,
    pub image_placement: String,
    pub image_default_width: String,
    pub image_include_caption: bool,
    pub image_include_label: bool,
    pub compile_on_save: bool,
    pub auto_prune_build_cache: bool,
    pub draft_show_images: bool,
    pub draft_show_tikz: bool,
    pub draft_show_tables: bool,
    pub draft_show_listings: bool,
    pub draft_resolve_references: bool,
    pub precompile_preamble: bool,
    pub tikz_externalize: bool,
    pub auto_save: bool,
    pub show_problems_panel: bool,
    pub word_wrap: bool,
    pub show_column_guide: bool,
    pub column_guide_position: usize,
    pub column_guide_width: f32,
    pub line_number_min_width: f32,
    pub scrollbar_mode: String,
    pub scrollbar_width: f32,
    pub window_opacity: f32,
    pub problems_panel_height: f32,
    pub project_tree_width: f32,
    pub remember_project_state: bool,
    pub show_project_tree: bool,
    pub window_controls_style: String,
    pub show_status_bar: bool,
    pub show_menu_hint: bool,
    pub border_width: f32,
    pub ui_font_family: String,
    pub ui_font_size: f32,
    pub language: String,
    #[serde(alias = "font_size")]
    pub editor_font_size: f32,
    #[serde(alias = "font_family")]
    pub editor_font_family: String,
    pub bg_color: Option<[u8; 4]>,
    pub fg_color: Option<[u8; 4]>,
    pub accent_color: Option<[u8; 4]>,
    pub line_numbers: bool,
    pub padding: f32,
    pub menu_bar_mode: String,
    #[serde(alias = "show_hint_popup")]
    pub show_hints_on_startup: bool,
    #[serde(alias = "toolbar_button_style")]
    pub toolbar_style: String,
    pub corner_radius: u8,
    pub editor_mode: String,
    pub inline_preview: bool,
    pub snippets_enabled: bool,
    pub indent_width: usize,
    pub always_on_top: bool,
    pub active_recipe: String,
    pub last_used_recipe: String,
    #[serde(skip_serializing)]
    pub recipes: Vec<CompileRecipe>,
    pub pdf_opacity: f32,
    pub pdf_match_interface_opacity: bool,
    pub pdf_canvas_match_theme: bool,
    pub pdf_fg_match_theme: bool,
    pub pdf_bg_match_theme: bool,
    pub pdf_status_mode: String,
    pub pdf_view_mode: String,
    pub pdf_invert_colors: bool,
    pub pdf_recolor_enabled: bool,
    pub pdf_fg_color: [u8; 4],
    pub pdf_bg_color: [u8; 4],
    pub pdf_show_border: bool,
    pub pdf_canvas_match_bg: bool,
    pub pdf_canvas_color: [u8; 4],
    pub fast_render_enabled: bool,
    pub fast_comment_opacity: f32,
    pub vim_showcmd_color: Option<[u8; 4]>,
    pub cursor_color: Option<[u8; 4]>,
    pub cursor_blink: bool,
    pub fold_part: bool,
    pub fold_chapter: bool,
    pub fold_section: bool,
    pub fold_subsection: bool,
    pub fold_subsubsection: bool,
    pub fold_subsubsubsection: bool,
    pub fold_subsubsubsubsection: bool,
    pub fold_comments: bool,
    pub fold_listings: bool,
    pub fold_tikz: bool,
    pub fold_math: bool,
    pub fold_figures: bool,
    pub equation_alignment: String,
    pub title_alignment: String,
    pub author_alignment: String,
    pub date_alignment: String,
    pub caption_alignment: String,
    pub pdf_selection_color: [u8; 4],
}

impl Default for Config {
    fn default() -> Self {
        Self {
            theme: "Gruvbox Material Dark".into(),
            relative_line_numbers: false,
            tab_sizing: TabSizing::FitText,
            enable_editor_tabs: true,
            enable_viewer_tabs: true,
            hide_build_files: false,
            image_default_dir: "images".into(),
            image_placement: "htbp".into(),
            image_default_width: "0.8".into(),
            image_include_caption: true,
            image_include_label: true,
            compile_on_save: false,
            auto_prune_build_cache: true,
            draft_show_images: false,
            draft_show_tikz: false,
            draft_show_tables: true,
            draft_show_listings: false,
            draft_resolve_references: false,
            precompile_preamble: false,
            tikz_externalize: false,
            auto_save: false,
            show_problems_panel: false,
            word_wrap: false,
            show_column_guide: true,
            column_guide_position: 80,
            column_guide_width: 1.0,
            line_number_min_width: 16.0,
            scrollbar_mode: "hidden".into(),
            scrollbar_width: 6.0,
            window_opacity: 1.0,
            problems_panel_height: 150.0,
            project_tree_width: 220.,
            remember_project_state: true,
            show_project_tree: false,
            window_controls_style: "dots_9x9".into(),
            show_status_bar: true,
            show_menu_hint: true,
            border_width: 1.0,
            ui_font_family: "Iosevka".into(),
            ui_font_size: 14.0,
            language: "en".into(),
            editor_font_size: 14.0,
            editor_font_family: "Iosevka".into(),
            bg_color: None,
            fg_color: None,
            accent_color: None,
            line_numbers: true,
            padding: 10.0,
            menu_bar_mode: "hover".into(),
            show_hints_on_startup: true,
            toolbar_style: "contour".into(),
            corner_radius: 4,
            editor_mode: "standard".into(),
            inline_preview: false,
            snippets_enabled: true,
            indent_width: 4,
            always_on_top: false,
            last_used_recipe: "LuaLaTeX".into(),
            active_recipe: "LuaLaTeX".into(),
            recipes: recipe_presets(),
            pdf_opacity: 1.0,
            pdf_match_interface_opacity: false,
            pdf_canvas_match_theme: false,
            pdf_fg_match_theme: false,
            pdf_bg_match_theme: false,
            pdf_status_mode: "theme".into(),
            pdf_view_mode: "single".into(),
            pdf_invert_colors: false,
            pdf_recolor_enabled: false,
            pdf_fg_color: [255, 255, 255, 255],
            pdf_bg_color: [0, 0, 0, 255],
            pdf_show_border: false,
            pdf_canvas_match_bg: true,
            pdf_canvas_color: [36, 36, 40, 255],
            fast_render_enabled: true,
            fast_comment_opacity: 0.45,
            vim_showcmd_color: None,
            cursor_color: None,
            cursor_blink: true,
            fold_part: true,
            fold_chapter: true,
            fold_section: true,
            fold_subsection: true,
            fold_subsubsection: true,
            fold_subsubsubsection: true,
            fold_subsubsubsubsection: true,
            fold_comments: true,
            fold_listings: true,
            fold_tikz: true,
            fold_math: false,
            fold_figures: false,
            equation_alignment: "center".into(),
            title_alignment: "center".into(),
            author_alignment: "center".into(),
            date_alignment: "center".into(),
            caption_alignment: "center".into(),
            pdf_selection_color: [100, 170, 255, 85],
        }
    }
}

pub fn config_dir() -> PathBuf {
    dirs::home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".config")
        .join("texterm")
}

pub fn config_path() -> PathBuf {
    config_dir().join("config.toml")
}

impl Config {
    pub fn valid_width(&self) -> bool {
        let width = &self.image_default_width;
        width.bytes().all(|b| b.is_ascii_digit() || b == b'.')
            && width.parse::<f32>().is_ok_and(|v| v.is_finite() && v > 0.)
    }
    pub fn parse(text: &str) -> Result<Self, toml::de::Error> {
        let mut config: Self = toml::from_str(text)?;
        let table = text.parse::<toml::Table>()?;
        if !table.contains_key("draft_show_images")
            && let Some(skip) = table.get("draft_skip_images").and_then(|v| v.as_bool())
        {
            config.draft_show_images = !skip;
        }
        config.corner_radius = config.corner_radius.min(12);
        if config.editor_mode != "vim" {
            config.editor_mode = "standard".into();
        }
        if !table.contains_key("scrollbar_mode")
            && table.get("show_scrollbar").and_then(|v| v.as_bool()) == Some(true)
        {
            config.scrollbar_mode = "always".into();
        }
        if !matches!(
            config.scrollbar_mode.as_str(),
            "always" | "hover" | "hidden"
        ) {
            config.scrollbar_mode = "hidden".into();
        }
        config.line_number_min_width = if config.line_number_min_width.is_finite() {
            config.line_number_min_width.clamp(0.0, 160.0)
        } else {
            16.0
        };
        config.scrollbar_width = if config.scrollbar_width.is_finite() {
            config.scrollbar_width.clamp(2.0, 24.0)
        } else {
            6.0
        };
        config.window_opacity = if config.window_opacity.is_finite() {
            config.window_opacity.clamp(0.35, 1.0)
        } else {
            1.0
        };
        config.problems_panel_height = if config.problems_panel_height.is_finite() {
            config.problems_panel_height.clamp(90.0, 450.0)
        } else {
            150.0
        };
        config.project_tree_width = if config.project_tree_width.is_finite() {
            config.project_tree_width.clamp(160., 560.)
        } else {
            220.
        };
        config.image_default_width = config
            .image_default_width
            .trim_end_matches(r"\linewidth")
            .to_owned();
        config
            .recipes
            .retain(|r| !r.steps.is_empty() && !r.name.trim().is_empty());
        if !config.valid_width() {
            config.image_default_width = "0.8".into();
        }
        for alignment in [
            &mut config.equation_alignment,
            &mut config.title_alignment,
            &mut config.author_alignment,
            &mut config.date_alignment,
            &mut config.caption_alignment,
        ] {
            if alignment != "left" {
                *alignment = "center".into();
            }
        }
        config.fast_comment_opacity = if config.fast_comment_opacity.is_finite() {
            config.fast_comment_opacity.clamp(0.15, 1.)
        } else {
            0.45
        };
        config.pdf_opacity = if config.pdf_opacity.is_finite() {
            config.pdf_opacity.clamp(0., 1.)
        } else {
            1.
        };
        if !table.contains_key("pdf_status_mode")
            && table.get("pdf_status_match_bg").and_then(|v| v.as_bool()) == Some(true)
        {
            config.pdf_status_mode = "page".into();
        } else if !matches!(config.pdf_status_mode.as_str(), "canvas" | "page") {
            config.pdf_status_mode = "theme".into();
        }
        if config.pdf_view_mode != "continuous" {
            config.pdf_view_mode = "single".into();
        }
        if !table.contains_key("pdf_recolor_enabled")
            && let Some(old) = table.get("pdf_dark_invert").and_then(|v| v.as_bool())
        {
            config.pdf_recolor_enabled = old;
        }
        if config.recipes.is_empty() {
            config.recipes = recipe_presets();
        }
        if !table.contains_key("recipes")
            && let Some(cmd) = table.get("compiler_cmd").and_then(|v| v.as_str())
        {
            let mut args: Vec<String> = table
                .get("compiler_args")
                .and_then(|a| a.as_array())
                .into_iter()
                .flatten()
                .filter_map(|v| v.as_str().map(String::from))
                .collect();
            if cmd != "tectonic" || !args.is_empty() {
                args.push("%DOC%".into());
                config.active_recipe = format!("{cmd} (custom)");
                config.recipes.push(CompileRecipe {
                    name: config.active_recipe.clone(),
                    steps: vec![CompileStep {
                        program: cmd.into(),
                        args,
                    }],
                });
            }
        }
        // Migrate the original generated palette while retaining customized channels.
        if !text
            .lines()
            .any(|line| line.trim_start().starts_with("theme"))
        {
            if config.bg_color == Some([24, 26, 31, 255]) {
                config.bg_color = None;
            }
            if config.fg_color == Some([223, 227, 233, 255]) {
                config.fg_color = None;
            }
            if config.accent_color == Some([133, 185, 241, 255]) {
                config.accent_color = None;
            }
        }
        config.editor_font_size = config.editor_font_size.clamp(8.0, 36.0);
        config.column_guide_position = config.column_guide_position.clamp(1, 1000);
        config.column_guide_width = if config.column_guide_width.is_finite() {
            config.column_guide_width.clamp(0.5, 8.0)
        } else {
            1.0
        };
        config.ui_font_size = if config.ui_font_size.is_finite() {
            config.ui_font_size.clamp(8., 96.)
        } else {
            14.
        };
        config.border_width = if config.border_width.is_finite() {
            config.border_width.clamp(0., 8.)
        } else {
            1.
        };
        config.padding = config.padding.clamp(0.0, 48.0);
        if !config.editor_font_size.is_finite() {
            config.editor_font_size = 14.0;
        }
        if !config.padding.is_finite() {
            config.padding = 10.0;
        }
        config.indent_width = config.indent_width.clamp(1, 32);
        Ok(config)
    }

    pub fn selected_recipe(&self) -> &CompileRecipe {
        let name = if self.active_recipe == "last_used" {
            &self.last_used_recipe
        } else {
            &self.active_recipe
        };
        self.recipes
            .iter()
            .find(|r| r.name == *name)
            .or_else(|| self.recipes.iter().find(|r| r.name == "LuaLaTeX"))
            .unwrap_or(&self.recipes[0])
    }
    pub fn install_recipes(&mut self, recipes: Vec<CompileRecipe>) {
        self.recipes = recipes;
        if self.active_recipe != "last_used" {
            self.active_recipe = self.selected_recipe().name.clone();
        }
    }
    pub fn initialize_recipes(&mut self) -> io::Result<()> {
        let path = recipes_path();
        if !path.exists() {
            let template = recipe_template(&self.recipes);
            parse_recipes(&template)?;
            write_file(&path, |file| {
                std::io::Write::write_all(file, template.as_bytes())
            })?;
        }
        self.install_recipes(parse_recipes(&fs::read_to_string(path)?)?);
        Ok(())
    }
    pub fn start() -> (Self, bool, Option<String>) {
        match Self::load() {
            Ok((config, created)) => (config, created, None),
            Err(error) => (Self::default(), false, Some(error.to_string())),
        }
    }

    fn load() -> io::Result<(Self, bool)> {
        use std::io::Write;
        fs::create_dir_all(config_dir())?;
        let created = match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(config_path())
        {
            Ok(mut file) => {
                file.write_all(DEFAULT_CONFIG.as_bytes())?;
                true
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => false,
            Err(error) => return Err(error),
        };
        let config = Self::parse(&fs::read_to_string(config_path())?).map_err(io::Error::other)?;
        Ok((config, created))
    }

    pub fn save(&self) -> io::Result<()> {
        let path = config_path();
        let existing = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) if error.kind() == io::ErrorKind::NotFound => DEFAULT_CONFIG.into(),
            Err(error) => return Err(error),
        };
        let updated = self.update_document(&existing)?;
        if updated != existing || !path.exists() {
            fs::create_dir_all(config_dir())?;
            write_file(&path, |file| io::Write::write_all(file, updated.as_bytes()))?;
        }
        Ok(())
    }

    fn update_document(&self, existing: &str) -> io::Result<String> {
        let values = toml::Table::try_from(self).map_err(io::Error::other)?;
        let mut document = existing
            .parse::<toml_edit::DocumentMut>()
            .map_err(io::Error::other)?;
        for name in [
            "recipes",
            "draft_skip_images",
            "pdf_dark_invert",
            "pdf_status_match_bg",
            "pdf_status_color",
            "compiler_cmd",
            "compiler_args",
            "show_scrollbar",
            "show_hint_popup",
            "bottom_hint_hover",
            "keybinds",
            "inline_math",
            "display_math",
            "fold_environments",
            "fold_headings",
            "fold_subheadings",
            "toolbar_button_style",
            "vim_showcmd_color",
            "cursor_color",
            "cursor_width",
            "bg_color",
            "fg_color",
            "accent_color",
            "font_family",
            "font_size",
        ] {
            if !values.contains_key(name) {
                document.remove(name);
            }
        }
        for (key, value) in values {
            let mut entry = format!("value = {value}")
                .parse::<toml_edit::DocumentMut>()
                .map_err(io::Error::other)?;
            let value = entry
                .remove("value")
                .and_then(|item| item.into_value().ok())
                .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidData))?;
            update_value(&mut document[&key], value);
        }
        Ok(document.to_string())
    }
}

pub fn write_file(
    path: &std::path::Path,
    write: impl FnOnce(&mut fs::File) -> io::Result<()>,
) -> io::Result<()> {
    let directory = path
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(|| std::path::Path::new("."));
    let mut temporary = tempfile::NamedTempFile::new_in(directory)?;
    write(temporary.as_file_mut())?;
    temporary.as_file().sync_all()?;
    temporary.persist(path).map_err(|error| error.error)?;
    Ok(())
}

fn update_value(item: &mut toml_edit::Item, mut value: toml_edit::Value) {
    if let Some(previous) = item.as_value() {
        if previous.to_string().trim() == value.to_string().trim() {
            return;
        }
        *value.decor_mut() = previous.decor().clone();
    }
    *item = toml_edit::Item::Value(value);
}

pub struct ConfigWatch {
    _watcher: RecommendedWatcher,
    changes: Receiver<()>,
    last_read: Option<String>,
    saved_at: Option<std::time::Instant>,
    repaint: egui::Context,
}

impl ConfigWatch {
    pub fn new(repaint: egui::Context) -> notify::Result<Self> {
        let path = config_path();
        let (send, changes) = mpsc::channel();
        let wake = repaint.clone();
        let mut watcher =
            notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
                if let Ok(event) = event
                    && (event.kind.is_create() || event.kind.is_modify() || event.kind.is_remove())
                    && event
                        .paths
                        .iter()
                        .any(|path| path.file_name().is_some_and(|name| name == "config.toml"))
                {
                    let _ = send.send(());
                    wake.request_repaint();
                }
            })?;
        watcher.watch(&config_dir(), RecursiveMode::NonRecursive)?;
        let last_read = fs::read_to_string(path).ok();
        Ok(Self {
            _watcher: watcher,
            changes,
            last_read,
            saved_at: None,
            repaint,
        })
    }

    pub fn acknowledge_save(&mut self) {
        self.saved_at = Some(std::time::Instant::now());
        self.last_read = fs::read_to_string(config_path()).ok();
    }

    pub fn poll(&mut self) -> Option<Result<Config, String>> {
        if let Some(wait) = self
            .saved_at
            .and_then(|t| std::time::Duration::from_millis(500).checked_sub(t.elapsed()))
        {
            self.repaint.request_repaint_after(wait);
            return None;
        }
        if self.changes.try_iter().count() == 0 {
            return None;
        }
        let text = fs::read_to_string(config_path()).ok()?;
        if self.last_read.as_ref() == Some(&text) {
            return None;
        }
        self.last_read = Some(text.clone());
        Some(Config::parse(&text).map_err(|error| error.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tikz_externalization_round_trips_independently_of_preamble_caching() {
        let mut text = String::from("precompile_preamble = true\n");
        for enabled in [true, false] {
            let mut config = Config::parse(&text).unwrap();
            config.tikz_externalize = enabled;
            text = config.update_document(&text).unwrap();
            assert_eq!(text.matches("tikz_externalize =").count(), 1);
            let saved = Config::parse(&text).unwrap();
            assert_eq!(saved.tikz_externalize, enabled);
            assert!(saved.precompile_preamble);
        }
    }

    #[test]
    fn editor_preferences_migrate_and_roundtrip() {
        let mut config =
            Config::parse("editor_mode='normal'\nauthor_alignment='left'\ncursor_blink=false")
                .unwrap();
        assert_eq!(config.editor_mode, "standard");
        assert!(!config.inline_preview);
        assert_eq!(config.tab_sizing, TabSizing::FitText);
        config.tab_sizing = TabSizing::EqualWidth;
        config.vim_showcmd_color = Some([33, 44, 55, 129]);
        config.cursor_color = Some([1, 2, 3, 255]);
        let updated = config.update_document("").unwrap();
        assert_eq!(Config::parse(&updated).unwrap(), config);
        config.vim_showcmd_color = None;
        config.cursor_color = None;
        assert_eq!(
            Config::parse(&config.update_document(&updated).unwrap()).unwrap(),
            config
        );
    }
    #[test]
    fn settings_roundtrip_migrates_fonts_and_clears_overrides() {
        let original = "font_size = 17.0\nfont_family = \"Consolas\"\nbg_color = [10,20,30,255]\n";
        let mut config = Config::parse(original).unwrap();
        config.theme = "Nord".into();
        config.bg_color = None;
        config.ui_font_size = 18.;
        config.relative_line_numbers = true;
        let updated = config.update_document(original).unwrap();
        assert_eq!(Config::parse(&updated).unwrap(), config);
        assert_eq!(config.editor_font_family, "Consolas");
    }
    #[test]
    fn gui_updates_preserve_comments_and_remove_migrated_keys() {
        let existing = "# Appearance\nline_numbers = true # Keep this comment\nkeybinds = { save = \"Alt+S\" }\n";
        let mut config = Config::parse(existing).unwrap();
        config.line_numbers = false;
        let updated = config.update_document(existing).unwrap();
        assert!(updated.contains("# Appearance"));
        assert!(!updated.contains("[keybinds]"));
        assert!(!updated.contains("keybinds ="));
        assert!(updated.contains("line_numbers = false # Keep this comment"));
        assert_eq!(Config::parse(&updated).unwrap(), config);
    }
}

#[test]
fn column_guide_settings_round_trip() {
    let config = Config::parse("column_guide_position = 76\ncolumn_guide_width = 2.5").unwrap();
    assert!(config.show_column_guide && !config.word_wrap);
    assert_eq!(config.column_guide_position, 76);
    assert_eq!(config.column_guide_width, 2.5);
    assert_eq!(
        Config::parse(&config.update_document("").unwrap()).unwrap(),
        config
    );
}

#[test]
fn recipes_migrate_and_roundtrip() {
    let mut c = Config::parse(DEFAULT_CONFIG).unwrap();
    assert_eq!(c.recipes, Config::default().recipes);
    assert_eq!(c.recipes[1].steps.len(), 4);
    assert_eq!(c.recipes[1].steps[1].args, ["%DOC_NO_EXT%"]);
    c.active_recipe = c.recipes[1].name.clone();
    assert_eq!(
        Config::parse(&c.update_document(DEFAULT_CONFIG).unwrap()).unwrap(),
        c
    );
    let old = Config::parse(
        r#"image_default_width = '0.7\linewidth'
compiler_cmd = 'xelatex'
compiler_args = ['-synctex=1']"#,
    )
    .unwrap();
    assert_eq!(old.image_default_width, "0.7");
    assert_eq!(
        old.recipes.last().unwrap().steps[0].args,
        ["-synctex=1", "%DOC%"]
    );
}

#[test]
fn scrollbar_modes_migrate_and_persist() {
    assert_eq!(Config::default().line_number_min_width, 16.);
    for (old, mode) in [(true, "always"), (false, "hidden")] {
        let text = format!("show_scrollbar = {old}");
        let mut c = Config::parse(&text).unwrap();
        assert_eq!(c.scrollbar_mode, mode);
        c.scrollbar_mode = "hover".into();
        c.compile_on_save = true;
        let updated = c.update_document(&text).unwrap();
        assert!(!updated.contains("show_scrollbar"));
        assert_eq!(Config::parse(&updated).unwrap(), c);
    }
}

#[test]
fn external_recipes_roundtrip_and_last_used_fallback() {
    let mut c = Config::default();
    c.recipes[1].name = "Custom".into();
    c.recipes[1].steps[0].program = r"C:\TeX Live\lualatex.exe".into();
    let text = recipe_template(&c.recipes);
    assert!(text.contains("[recipes]"));
    assert_eq!(parse_recipes(&text).unwrap(), c.recipes);
    c.active_recipe = "last_used".into();
    c.last_used_recipe = "Custom".into();
    assert_eq!(c.selected_recipe().name, "Custom");
    let saved = c.update_document(&text).unwrap();
    assert!(
        !saved
            .parse::<toml::Table>()
            .unwrap()
            .contains_key("recipes")
    );
    assert_eq!(Config::parse(&saved).unwrap().active_recipe, "last_used");
    c.install_recipes(recipe_presets());
    assert_eq!(c.selected_recipe().name, "LuaLaTeX");
    assert!(parse_recipes("recipes=[]").is_err());
    assert!(parse_recipes(&format!("{text}\n{text}")).is_err());
}

#[test]
fn quoted_commands_and_legacy_recipes() {
    let step =
        command_step(r#""C:\Program Files\latex.exe" 'my file' --output="some folder" "" %DOC%"#)
            .unwrap();
    assert_eq!(step.program, r"C:\Program Files\latex.exe");
    assert_eq!(step.args, ["my file", "--output=some folder", "", "%DOC%"]);
    assert!(command_step("'unclosed").is_none());
    let legacy = toml::to_string(&RecipeFile {
        recipes: recipe_presets(),
    })
    .unwrap();
    assert_eq!(parse_recipes(&legacy).unwrap(), recipe_presets());
}

#[test]
fn startup_hints_and_first_launch_layout() {
    assert!(Config::default().show_hints_on_startup);
    let fresh = Config::parse(DEFAULT_CONFIG).unwrap();
    assert!(fresh.show_hints_on_startup);
    assert_eq!(fresh.menu_bar_mode, "hidden");
    assert!(!fresh.show_status_bar && !fresh.show_project_tree && !fresh.show_problems_panel);
    assert!(!fresh.show_menu_hint);

    let legacy = "show_hint_popup = false";
    let config = Config::parse(legacy).unwrap();
    assert!(!config.show_hints_on_startup);
    let updated = config.update_document(legacy).unwrap();
    assert!(!updated.contains("show_hint_popup"));
    assert!(updated.contains("show_hints_on_startup = false"));
    assert!(!Config::parse(&updated).unwrap().show_hints_on_startup);
}

#[test]
fn viewer_opacity_and_status_migration() {
    let config = Config::parse("pdf_opacity = 0.1\npdf_status_match_bg = true").unwrap();
    assert_eq!(config.pdf_opacity, 0.1);
    assert!(!config.pdf_match_interface_opacity);
    assert_eq!(config.pdf_status_mode, "page");
    let config = Config::parse("pdf_opacity = nan").unwrap();
    assert_eq!(config.pdf_opacity, 1.);
}

#[test]
fn legacy_draft_image_setting_migrates_on_save() {
    let old = "draft_skip_images = false";
    let config = Config::parse(old).unwrap();
    assert!(config.draft_show_images && config.auto_prune_build_cache);
    let saved = config.update_document(old).unwrap();
    assert!(!saved.contains("draft_skip_images"));
    assert!(Config::parse(&saved).unwrap().draft_show_images);
    assert!(
        !Config::parse("draft_skip_images = false\ndraft_show_images = false")
            .unwrap()
            .draft_show_images
    );
}
