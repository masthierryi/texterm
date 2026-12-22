use crate::i18n::Strings;
use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver},
};

pub const DEFAULT_CONFIG: &str = r#"# texterm settings. Changes are reloaded after this file is saved.

# Modules loaded on startup
collab_enabled = false
collab_bind_mode = "Localhost"
collab_port = 8420
collab_host_compile = false
collab_isolated_copy = false
allow_latexmkrc = false
git_enabled = true
git_mode = "advanced"
git_sync_on_session_end = true
pdf_viewer_enabled = true
fast_mode_enabled = true

# AI Assistant
ai_enabled = false
ghost_text_enabled = false
ai_include_active_context = true
ai_base_url = "http://localhost:11434/v1"
ai_api_key = ""
ai_model = "llama3.2"

# Appearance. Colors use red, green, blue, and alpha channels (0 to 255).
theme = "Gruvbox Material Dark"
relative_line_numbers = false
tab_sizing = "fit_text"
tab_width_ch = 18
ui_style = "tui"
window_backdrop = "solid"
backdrop_noise = 0.0
fast_blocks_inherit = true
fast_blocks_opacity = 0.5
pdf_transparency = true
undo_grouping = "smart"
cursor_width = 2.0
f4_action = "default"
enable_editor_tabs = false
enable_viewer_tabs = false
hide_build_files = false
image_default_dir = "images"
image_placement = "htbp"
image_default_width = "0.5"
image_include_caption = true
image_include_label = true
auto_save = false
auto_save_on_pause = true
auto_save_delay_ms = 800
auto_save_on_switch = true
auto_save_on_focus_lost = false
history_enabled = true
history_interval_mins = 20
history_max_unpinned = 200
auto_compile_on_save = false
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
window_controls_style = "auto" # auto (the interface style's), dots, mac, or symbols
icon_style = "match" # project tree icons: match (the interface style's), vector, ascii, or symbols
show_status_bar = false
show_menu_hint = false
border_width = 1.0
interface_font = "" # empty: TUI uses Iosevka, Modern GUI uses Segoe UI on Windows or proportional elsewhere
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
live_preview_strip = true
inline_preview = false
snippets_enabled = true
indent_width = 4

# Steps run in the document directory. %DOC% includes the extension, %DOC_NO_EXT% omits it.
tex_distribution = "Auto" # Auto, MiKTeX, TeX Live, or Custom
tex_custom_bin_dir = ""
active_recipe = "LuaLaTeX"
last_used_recipe = "LuaLaTeX"
# Edit compile steps in recipes.toml.
always_on_top = false
always_on_top_indicator = "glow"
project_tree_side = "left"
pdf_viewer_side = "right"
pdf_opacity = 1.0
pdf_match_interface_opacity = false
pdf_canvas_match_theme = true
pdf_fg_match_theme = false
pdf_bg_match_theme = false
pdf_status_mode = "theme"
pdf_view_mode = "single"
synctex_focus_editor = true
sync_engine = "Legacy"
# Show the last clean PDF instead of the current PDF on compilation errors.
pdf_last_clean_on_error = true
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
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RecipeOption {
    Optimized,
    Draft,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CompileRecipe {
    #[serde(default)]
    pub options: Vec<RecipeOption>,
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

fn command_word(word: &str) -> String {
    if !word.is_empty() && !word.contains([' ', '\t', '\n', '\r', '\'', '"', '\\']) {
        word.to_owned()
    } else {
        format!("'{}'", word.replace('\'', r"'\''"))
    }
}

pub fn recipe_template(recipes: &[CompileRecipe]) -> String {
    let mut text = String::from(
        r#"# Template for custom recipes:
# [my_custom_recipe]
# name = "My Custom Recipe"
# options = ["optimized"] # Optional: "optimized", "draft", or omit for literal step execution
# steps = ["lualatex", "biber", "lualatex"]
#
# Optimized builds cache preambles, skip settled passes and externalize TikZ.
# TikZ externalization enables shell escape. Use it only with trusted documents.
# Commands run without a shell. Quote paths with spaces using single quotes.
# %DOC% includes the extension. %DOC_NO_EXT% omits it.
# Save to reload, then select a default recipe in Settings under LaTeX.
"#,
    );
    for (index, recipe) in recipes.iter().enumerate() {
        text.push_str(&format!(
            "\n[recipe_{}]\nname = {}\n",
            index + 1,
            toml_edit::Value::from(recipe.name.as_str())
        ));
        if let Some(option) = recipe.options.first() {
            let mode = match option {
                RecipeOption::Optimized => "optimized",
                RecipeOption::Draft => "draft",
            };
            text.push_str(&format!("options = [\"{mode}\"]\n"));
        }
        text.push_str("steps = [\n");
        for step in &recipe.steps {
            let command = std::iter::once(&step.program)
                .chain(&step.args)
                .map(|word| command_word(word))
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
    let steps = |commands: &toml_edit::Item| {
        commands
            .as_array()?
            .iter()
            .map(|v| command_step(v.as_str()?))
            .collect::<Option<Vec<_>>>()
    };
    let recipes = if doc
        .get("recipes")
        .is_some_and(|item| item.is_array_of_tables())
    {
        toml::from_str::<RecipeFile>(text)
            .map_err(io::Error::other)?
            .recipes
    } else {
        let mut recipes = Vec::new();
        for (id, item) in doc.iter() {
            let table = item.as_table_like().ok_or_else(invalid)?;
            if id == "recipes" && !table.get("name").is_some_and(|v| v.is_str()) {
                for (name, commands) in table.iter() {
                    recipes.push(CompileRecipe {
                        name: name.into(),
                        options: vec![],
                        steps: steps(commands).ok_or_else(invalid)?,
                    });
                }
                continue;
            }
            let name = table
                .get("name")
                .and_then(|v| v.as_str())
                .ok_or_else(invalid)?;
            let options = match table.get("options") {
                None => vec![],
                Some(v) => v
                    .as_array()
                    .ok_or_else(invalid)?
                    .iter()
                    .map(|value| match value.as_str() {
                        Some("optimized") => Ok(RecipeOption::Optimized),
                        Some("draft") => Ok(RecipeOption::Draft),
                        _ => Err(invalid()),
                    })
                    .collect::<io::Result<Vec<_>>>()?,
            };
            recipes.push(CompileRecipe {
                name: name.into(),
                options,
                steps: table.get("steps").and_then(steps).ok_or_else(invalid)?,
            });
        }
        recipes
    };
    if recipes.is_empty()
        || recipes.iter().enumerate().any(|(i, r)| {
            r.name.trim().is_empty()
                || r.options.len() > 1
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
    let mut recipes = vec![
        CompileRecipe {
            name: Strings::LUA_RECIPE.into(),
            options: vec![],
            steps: vec![lua.clone()],
        },
        CompileRecipe {
            name: Strings::BIBER_RECIPE.into(),
            options: vec![RecipeOption::Optimized],
            steps: vec![
                lua.clone(),
                CompileStep {
                    program: "biber".into(),
                    args: vec!["%DOC_NO_EXT%".into()],
                },
                lua.clone(),
                lua.clone(),
            ],
        },
    ];
    for (name, program) in Strings::OPTIMIZED_RECIPES {
        let step = CompileStep {
            program: program.into(),
            args: lua.args.clone(),
        };
        recipes.push(CompileRecipe {
            name: name.into(),
            options: vec![RecipeOption::Optimized],
            steps: vec![step.clone(), step],
        });
    }
    recipes.push(CompileRecipe {
        name: Strings::TECTONIC_RECIPE.into(),
        options: vec![],
        steps: vec![CompileStep {
            program: "tectonic".into(),
            args: vec![],
        }],
    });
    recipes
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UndoGrouping {
    #[default]
    Smart,
    Character,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WindowBackdrop {
    #[default]
    #[serde(alias = "Solid")]
    Solid,
    PlainAlpha,
    #[serde(alias = "Acrylic")]
    Acrylic,
    #[serde(alias = "Mica")]
    Mica,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum F4Action {
    #[default]
    Default,
    None,
    ToggleProblems,
    ToggleProjectTree,
    CompileDraft,
    OpenGit,
    OpenAi,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GitMode {
    Simple,
    #[default]
    Advanced,
    Disabled,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PinIndicator {
    #[default]
    #[serde(alias = "Glow")]
    Glow,
    #[serde(alias = "Circle")]
    Circle,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PaneSide {
    #[serde(alias = "Left")]
    Left,
    #[serde(alias = "Right")]
    Right,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TabSizing {
    #[default]
    FitText,
    EqualWidth,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum CollabBindMode {
    #[default]
    Localhost,
    Tailscale,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    #[serde(default)]
    pub display_name: String,
    pub collab_enabled: bool,
    pub collab_bind_mode: CollabBindMode,
    pub collab_port: u16,
    pub collab_host_compile: bool,
    pub collab_isolated_copy: bool,
    pub allow_latexmkrc: bool,
    pub collab_data_dir: Option<PathBuf>,
    pub git_enabled: bool,
    pub git_mode: GitMode,
    pub git_sync_on_session_end: bool,
    pub pdf_viewer_enabled: bool,
    pub fast_mode_enabled: bool,
    pub tex_distribution: String,
    pub tex_custom_bin_dir: String,
    pub ai_enabled: bool,
    #[serde(alias = "ai_inline_copilot")]
    pub ghost_text_enabled: bool,
    pub ai_include_active_context: bool,
    pub ai_base_url: String,
    pub ai_api_key: String,
    pub ai_model: String,
    pub theme: String,
    pub relative_line_numbers: bool,
    pub ui_style: String,
    /// Per-style options (saved in `styles/<id>.toml`, mirrored here at runtime).
    pub padding_border: bool,
    /// Keep the window controls visible instead of revealing them on hover.
    pub pin_window_controls: bool,
    pub panel_elevation: f32,
    /// Unsaved option sets of styles the Settings draft switched away from.
    #[serde(skip)]
    pub style_drafts: std::collections::BTreeMap<String, toml::Table>,
    pub window_backdrop: WindowBackdrop,
    pub backdrop_noise: f32,
    pub fast_blocks_inherit: bool,
    pub fast_blocks_opacity: f32,
    pub pdf_transparency: bool,
    pub undo_grouping: UndoGrouping,
    pub tab_width_ch: u16,
    pub cursor_width: f32,
    pub f4_action: F4Action,
    pub tab_sizing: TabSizing,
    pub enable_editor_tabs: bool,
    pub enable_viewer_tabs: bool,
    pub hide_build_files: bool,
    pub image_default_dir: String,
    pub image_placement: String,
    pub image_default_width: String,
    pub image_include_caption: bool,
    pub image_include_label: bool,
    #[serde(default, alias = "compile_on_save")]
    pub auto_compile_on_save: bool,
    pub auto_prune_build_cache: bool,
    pub draft_show_images: bool,
    pub draft_show_tikz: bool,
    pub draft_show_tables: bool,
    pub draft_show_listings: bool,
    pub draft_resolve_references: bool,
    pub precompile_preamble: bool,
    pub tikz_externalize: bool,
    pub auto_save: bool,
    pub auto_save_on_pause: bool,
    pub auto_save_delay_ms: u64,
    pub auto_save_on_switch: bool,
    pub auto_save_on_focus_lost: bool,
    pub history_enabled: bool,
    pub history_interval_mins: u32,
    pub history_max_unpinned: usize,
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
    /// Interface font; empty means the active interface style's default.
    pub interface_font: String,
    /// Project tree icons: `match`, `vector`, `ascii` or `symbols`.
    pub icon_style: String,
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
    pub always_on_top_indicator: PinIndicator,
    pub project_tree_side: PaneSide,
    pub pdf_viewer_side: PaneSide,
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
    pub live_preview_strip: bool,
    pub synctex_focus_editor: bool,
    pub sync_engine: crate::sync::SyncEngineMode,
    pub pdf_last_clean_on_error: bool,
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
            display_name: String::new(),
            collab_enabled: false,
            collab_bind_mode: CollabBindMode::Localhost,
            collab_port: 8420,
            collab_host_compile: false,
            collab_isolated_copy: false,
            allow_latexmkrc: false,
            collab_data_dir: None,
            git_enabled: true,
            git_mode: GitMode::default(),
            git_sync_on_session_end: true,
            pdf_viewer_enabled: true,
            fast_mode_enabled: true,
            tex_distribution: "Auto".into(),
            tex_custom_bin_dir: String::new(),
            ai_enabled: false,
            ghost_text_enabled: false,
            ai_include_active_context: true,
            ai_base_url: "http://localhost:11434/v1".into(),
            ai_api_key: String::new(),
            ai_model: "llama3.2".into(),
            theme: "Gruvbox Material Dark".into(),
            relative_line_numbers: false,
            ui_style: "tui".into(),
            padding_border: true,
            pin_window_controls: false,
            panel_elevation: 0.5,
            style_drafts: Default::default(),
            window_backdrop: WindowBackdrop::Solid,
            backdrop_noise: 0.,
            fast_blocks_inherit: true,
            fast_blocks_opacity: 0.5,
            pdf_transparency: true,
            undo_grouping: UndoGrouping::Smart,
            tab_width_ch: 18,
            cursor_width: 2.,
            f4_action: F4Action::Default,
            tab_sizing: TabSizing::FitText,
            enable_editor_tabs: false,
            enable_viewer_tabs: false,
            hide_build_files: false,
            image_default_dir: "images".into(),
            image_placement: "htbp".into(),
            image_default_width: "0.5".into(),
            image_include_caption: true,
            image_include_label: true,
            auto_compile_on_save: false,
            auto_prune_build_cache: true,
            draft_show_images: false,
            draft_show_tikz: false,
            draft_show_tables: true,
            draft_show_listings: false,
            draft_resolve_references: false,
            precompile_preamble: false,
            tikz_externalize: false,
            auto_save: false,
            auto_save_on_pause: true,
            auto_save_delay_ms: 800,
            auto_save_on_switch: true,
            auto_save_on_focus_lost: false,
            history_enabled: true,
            history_interval_mins: 20,
            history_max_unpinned: 200,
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
            window_controls_style: "auto".into(),
            show_status_bar: true,
            show_menu_hint: true,
            border_width: 1.0,
            interface_font: String::new(),
            icon_style: "match".into(),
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
            always_on_top_indicator: PinIndicator::Glow,
            project_tree_side: PaneSide::Left,
            pdf_viewer_side: PaneSide::Right,
            last_used_recipe: Strings::LUA_RECIPE.into(),
            active_recipe: Strings::LUA_RECIPE.into(),
            recipes: recipe_presets(),
            pdf_opacity: 1.0,
            pdf_match_interface_opacity: false,
            pdf_canvas_match_theme: true,
            pdf_fg_match_theme: false,
            pdf_bg_match_theme: false,
            pdf_status_mode: "theme".into(),
            pdf_view_mode: "single".into(),
            live_preview_strip: true,
            synctex_focus_editor: true,
            sync_engine: Default::default(),
            pdf_last_clean_on_error: true,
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

#[cfg(test)]
fn test_data() -> PathBuf {
    static DIR: std::sync::LazyLock<PathBuf> = std::sync::LazyLock::new(|| {
        std::env::temp_dir().join(format!("texterm-tests-{}", std::process::id()))
    });
    DIR.clone()
}

pub fn config_dir() -> PathBuf {
    #[cfg(test)]
    {
        test_data().join("config").join("texterm")
    }
    #[cfg(not(test))]
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("texterm")
}

pub fn cache_dir() -> PathBuf {
    #[cfg(test)]
    {
        test_data().join("cache").join("texterm")
    }
    #[cfg(not(test))]
    dirs::cache_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("texterm")
}

pub fn local_dir() -> PathBuf {
    #[cfg(test)]
    {
        test_data().join("local").join("texterm")
    }
    #[cfg(not(test))]
    dirs::data_local_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("texterm")
}

/// Only explicit divider changes override the configured workspace defaults.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct SplitSizes {
    pub tree_width: Option<f32>,
    pub problems_height: Option<f32>,
    pub chat_width: f32,
    pub editor_ratio: f32,
}

impl Default for SplitSizes {
    fn default() -> Self {
        Self {
            tree_width: None,
            problems_height: None,
            chat_width: 340.,
            editor_ratio: 0.5,
        }
    }
}

impl SplitSizes {
    fn path(root: &std::path::Path) -> io::Result<PathBuf> {
        let key = crate::compiler::runner::project_hash(root)?;
        Ok(local_dir().join("splits").join(format!("{key}.toml")))
    }

    pub fn load(root: &std::path::Path) -> io::Result<Self> {
        let text = match fs::read_to_string(Self::path(root)?) {
            Ok(text) => text,
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::NotFound | io::ErrorKind::InvalidData
                ) =>
            {
                return Ok(Self::default());
            }
            Err(e) => return Err(e),
        };
        Ok(toml::from_str::<Self>(&text)
            .ok()
            .filter(|sizes| {
                sizes
                    .tree_width
                    .is_none_or(|w| (160.0..=560.0).contains(&w))
                    && sizes
                        .problems_height
                        .is_none_or(|h| (90.0..=450.0).contains(&h))
                    && sizes.chat_width.is_finite()
                    && sizes.chat_width > 0.
                    && (0.2..=0.8).contains(&sizes.editor_ratio)
            })
            .unwrap_or_default())
    }

    pub fn save(&self, root: &std::path::Path) -> io::Result<()> {
        let text = toml::to_string(self).map_err(io::Error::other)?;
        write_data_file(&Self::path(root)?, |f| {
            io::Write::write_all(f, text.as_bytes())
        })
    }

    pub fn clear(root: Option<&std::path::Path>, all: bool) -> io::Result<()> {
        let remove = |path| match fs::remove_file(path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            result => result,
        };
        if all {
            let files = match fs::read_dir(local_dir().join("splits")) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
                files => files?,
            };
            for file in files {
                let path = file?.path();
                if path.extension().is_some_and(|ext| ext == "toml")
                    && path
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .is_some_and(|s| s.len() == 24 && s.bytes().all(|b| b.is_ascii_hexdigit()))
                {
                    remove(path)?;
                }
            }
        } else if let Some(root) = root {
            remove(Self::path(root)?)?;
        }
        Ok(())
    }
}

#[test]
fn split_sizes_are_local_atomic_and_project_scoped() -> io::Result<()> {
    let tmp = tempfile::tempdir()?;
    let a = tmp.path().join("ç ã é 🙂");
    let b = tmp.path().join("second");
    fs::create_dir(&a)?;
    fs::create_dir(&b)?;
    assert_ne!(SplitSizes::path(&a)?, SplitSizes::path(&b)?);
    assert_eq!(SplitSizes::load(&a)?, SplitSizes::default());
    let first = SplitSizes {
        tree_width: Some(490.),
        problems_height: Some(360.),
        chat_width: 480.,
        editor_ratio: 0.62,
    };
    let second = SplitSizes {
        editor_ratio: 0.31,
        ..Default::default()
    };
    first.save(&a)?;
    second.save(&b)?;
    assert_eq!(SplitSizes::load(&a.join("."))?, first);
    assert_eq!(SplitSizes::load(&b)?, second);
    assert_eq!(fs::read_dir(&a)?.count(), 0);
    for broken in ["bad [", "editor_ratio = nan", "chat_width = -1"] {
        fs::write(SplitSizes::path(&a)?, broken)?;
        assert_eq!(SplitSizes::load(&a)?, SplitSizes::default());
    }
    first.save(&a)?;
    SplitSizes::clear(Some(&a), false)?;
    assert_eq!(SplitSizes::load(&a)?, SplitSizes::default());
    assert_eq!(SplitSizes::load(&b)?, second);
    Ok(())
}

/// A missing profile must never turn a persistent session into temporary data.
pub(crate) fn collaboration_dir() -> io::Result<PathBuf> {
    #[cfg(test)]
    {
        Ok(std::env::var_os("TEXTERM_TEST_COLLAB_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(local_dir))
    }
    #[cfg(not(test))]
    dirs::data_local_dir()
        .filter(|d| d.is_absolute())
        .map(|d| d.join("texterm"))
        .ok_or_else(|| io::Error::other("Local application data directory unavailable"))
}

pub(crate) fn copy_missing(source: &Path, target: &Path) -> io::Result<()> {
    let meta = match fs::symlink_metadata(source) {
        Ok(meta) => meta,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    if meta.is_dir() {
        fs::create_dir_all(target)?;
        for child in fs::read_dir(source)? {
            let child = child?;
            copy_missing(&child.path(), &target.join(child.file_name()))?;
        }
    } else if meta.is_file() && !target.try_exists()? {
        fs::create_dir_all(target.parent().unwrap())?;
        write_file(target, |out| {
            io::copy(&mut fs::File::open(source)?, out).map(|_| ())
        })?;
    }
    Ok(())
}

fn migrate(config: &Path, local: &Path, cache: &Path, home: Option<PathBuf>) -> io::Result<()> {
    let marker = config.join(".migration-v2");
    if marker.try_exists()? {
        return Ok(());
    }
    fs::create_dir_all(config)?;
    copy_missing(&config.with_file_name("termtex"), config)?;
    if let Some(home) = home {
        for name in ["termtex", "texterm"] {
            let source = home.join(".config").join(name);
            if source != config {
                copy_missing(&source, config)?;
            }
        }
    }
    for name in ["chats", "ai_usage.json", "usage.json"] {
        let destination = local.join(name);
        copy_missing(&local.with_file_name("termtex").join(name), &destination)?;
        if local != config {
            copy_missing(&config.join(name), &destination)?;
        }
    }
    let legacy = cache.with_file_name("termtex");
    for source in [
        legacy.join("texterm/history"),
        legacy.join("history"),
        cache.join("texterm/history"),
    ] {
        crate::history::History::migrate_from(&source, &cache.join("history"))?;
    }
    fs::write(marker, [])
}

pub fn config_path() -> PathBuf {
    config_dir().join("config.toml")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Modules {
    pub collab: bool,
    pub ai: bool,
    pub git: bool,
    pub pdf: bool,
    pub fast: bool,
}

#[test]
fn opacity_clamps_at_zero() {
    for opacity in ["0.0", "-0.25"] {
        let c = Config::parse(&format!("window_opacity={opacity}")).unwrap();
        assert_eq!(c.window_opacity, 0.);
        assert_eq!(c.block_alpha(), 0.);
    }
}

#[test]
fn auto_compile_on_save_migrates_once() {
    assert!(!Config::parse("").unwrap().auto_compile_on_save);
    let old = "compile_on_save = true\nauto_save = false\n";
    let config = Config::parse(old).unwrap();
    assert!(config.auto_compile_on_save && !config.auto_save);
    let saved = config.update_document(old).unwrap();
    assert!(
        !saved
            .parse::<toml::Table>()
            .unwrap()
            .contains_key("compile_on_save")
    );
    assert!(Config::parse(&saved).unwrap().auto_compile_on_save);
}

#[test]
fn legacy_surfaces_and_save_triggers() {
    let legacy = Config::parse("transparent_floating_surfaces=true\nwindow_opacity=0.4").unwrap();
    assert_eq!(legacy.window_opacity, 0.4);
    assert!(
        !toml::to_string(&legacy)
            .unwrap()
            .contains("transparent_floating_surfaces")
    );
    let c=Config::parse("floating_inherit=false\nfloating_opacity=0.2\npunch_through_surfaces=true\nauto_save=true\nauto_save_on_pause=false\nauto_save_delay_ms=1234\nauto_save_on_switch=false\nauto_save_on_focus_lost=true").unwrap();
    let text = toml::to_string(&c).unwrap();
    assert!(!text.contains("floating_"));
    let d = Config::parse(&text).unwrap();
    assert!(
        d.auto_save && !d.auto_save_on_pause && !d.auto_save_on_switch && d.auto_save_on_focus_lost
    );
    assert_eq!(d.auto_save_delay_ms, 1234);
}
#[test]
fn transparency_roundtrip() {
    let c = Config {
        fast_blocks_inherit: true,
        fast_blocks_opacity: 0.81,
        window_opacity: 0.62,
        window_backdrop: WindowBackdrop::PlainAlpha,
        pdf_transparency: false,
        pdf_match_interface_opacity: true,
        pdf_opacity: 0.43,
        backdrop_noise: 0.32,
        undo_grouping: UndoGrouping::Character,
        ..Default::default()
    };
    let d = Config::parse(&toml::to_string(&c).unwrap()).unwrap();
    assert_eq!((d.block_alpha(), d.fast_blocks_opacity), (0.62, 0.81));
    assert!(!d.pdf_transparency && d.pdf_match_interface_opacity);
    assert_eq!(
        (d.pdf_opacity, d.backdrop_noise, d.undo_grouping),
        (0.43, 0.32, UndoGrouping::Character)
    );
}
impl Config {
    pub fn block_alpha(&self) -> f32 {
        if self.fast_blocks_inherit {
            self.window_opacity
        } else {
            self.fast_blocks_opacity
        }
    }
    pub fn git_mode(&self) -> GitMode {
        if self.git_enabled {
            self.git_mode
        } else {
            GitMode::Disabled
        }
    }
    pub fn modules(&self) -> Modules {
        Modules {
            collab: self.collab_enabled,
            ai: self.ai_enabled,
            git: self.git_mode() != GitMode::Disabled,
            pdf: self.pdf_viewer_enabled,
            fast: self.fast_mode_enabled,
        }
    }

    pub fn valid_width(&self) -> bool {
        let width = &self.image_default_width;
        width.bytes().all(|b| b.is_ascii_digit() || b == b'.')
            && width.parse::<f32>().is_ok_and(|v| v.is_finite() && v > 0.)
    }
    pub fn parse(text: &str) -> Result<Self, toml::de::Error> {
        let mut config: Self = toml::from_str(text)?;
        if config.ai_model == "gemini" {
            config.ai_model = "gemini-2.5-flash".into();
        }
        let table = text.parse::<toml::Table>()?;
        if !table.contains_key("draft_show_images")
            && let Some(skip) = table.get("draft_skip_images").and_then(|v| v.as_bool())
        {
            config.draft_show_images = !skip;
        }
        // `ui_font_family` stored the old global default ("Iosevka"); an
        // explicit other font carries over, the default follows the style.
        if !table.contains_key("interface_font")
            && let Some(old) = table.get("ui_font_family").and_then(|v| v.as_str())
            && !old.eq_ignore_ascii_case("iosevka")
        {
            config.interface_font = old.to_owned();
        }
        // `dots_9x9` was the old written default; explicit dots are `dots` now.
        if !matches!(
            config.window_controls_style.as_str(),
            "dots" | "mac" | "symbols"
        ) {
            config.window_controls_style = "auto".into();
        }
        if !matches!(config.icon_style.as_str(), "vector" | "ascii" | "symbols") {
            config.icon_style = "match".into();
        }
        config.tab_width_ch = config.tab_width_ch.clamp(8, 48);
        config.auto_save_delay_ms = config.auto_save_delay_ms.clamp(100, 60000);
        let value = config.fast_blocks_opacity;
        config.fast_blocks_opacity = if value.is_finite() {
            value.clamp(0., 1.)
        } else {
            1.
        };
        config.backdrop_noise = if config.backdrop_noise.is_finite() {
            config.backdrop_noise.clamp(0., 1.)
        } else {
            0.
        };
        config.cursor_width = if config.cursor_width.is_finite() {
            config.cursor_width.clamp(1., 8.)
        } else {
            2.
        };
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
            config.window_opacity.clamp(0.0, 1.0)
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
            config.image_default_width = "0.5".into();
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
                    options: vec![],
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
            config.border_width.clamp(0.5, 2.5)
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

    pub fn needs_alpha(&self) -> bool {
        self.window_backdrop != WindowBackdrop::Solid || self.window_opacity < 0.999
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
            .or_else(|| self.recipes.iter().find(|r| r.name == Strings::LUA_RECIPE))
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
            write_data_file(&path, |file| {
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
        migrate(&config_dir(), &local_dir(), &cache_dir(), dirs::home_dir())?;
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
            write_data_file(&path, |file| io::Write::write_all(file, updated.as_bytes()))?;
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
            "compile_on_save",
            "ai_inline_copilot",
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
            "ui_font_family",
            "show_activity_bar",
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

/// `write_file` for app data under the config, cache or recovery folders:
/// creates missing parents first, since a fresh install has none of them yet
/// (`os error 3`). User documents keep `write_file`, which never creates folders.
pub fn write_data_file(
    path: &std::path::Path,
    write: impl FnOnce(&mut fs::File) -> io::Result<()>,
) -> io::Result<()> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)?;
    }
    write_file(path, write)
}

pub fn write_file(
    path: &std::path::Path,
    write: impl FnOnce(&mut fs::File) -> io::Result<()>,
) -> io::Result<()> {
    stage_file(path, write)?
        .persist(path)
        .map_err(|error| error.error)?;
    Ok(())
}
pub fn stage_file(
    path: &std::path::Path,
    write: impl FnOnce(&mut fs::File) -> io::Result<()>,
) -> io::Result<tempfile::NamedTempFile> {
    let directory = path
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(|| std::path::Path::new("."));
    let mut temporary = tempfile::NamedTempFile::new_in(directory)?;
    write(temporary.as_file_mut())?;
    temporary.as_file().sync_all()?;
    Ok(temporary)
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
    fn git_modes_keep_old_module_preferences() {
        assert_eq!(Config::parse("").unwrap().git_mode(), GitMode::Advanced);
        let mut c = Config::parse("git_enabled=false").unwrap();
        assert!(c.git_sync_on_session_end);
        c.git_sync_on_session_end = false;
        assert!(!c.modules().git);
        c.git_enabled = true;
        for mode in [GitMode::Simple, GitMode::Advanced, GitMode::Disabled] {
            c.git_mode = mode;
            let saved = Config::parse(&c.update_document(DEFAULT_CONFIG).unwrap()).unwrap();
            assert!(!saved.git_sync_on_session_end);
            assert_eq!(saved.git_mode(), mode);
            assert_eq!(saved.modules().git, mode != GitMode::Disabled);
        }
    }

    #[test]
    fn collaboration_settings_exclude_credentials() {
        for source in ["", DEFAULT_CONFIG] {
            let c = Config::parse(source).unwrap();
            assert!(!c.modules().collab && !c.collab_host_compile && !c.allow_latexmkrc);
            assert!(!c.collab_isolated_copy);
            assert_eq!(c.collab_bind_mode, CollabBindMode::Localhost);
            assert_eq!(c.collab_port, 8420);
            assert_eq!(c.collab_data_dir, None);
        }
        let mut c = Config::parse(
            "collab_token='secret-test'\ncollab_invite='texterm://example#secret-test'",
        )
        .unwrap();
        c.collab_enabled = true;
        c.collab_bind_mode = CollabBindMode::Tailscale;
        c.collab_port = 9001;
        c.collab_host_compile = true;
        c.collab_isolated_copy = true;
        c.allow_latexmkrc = true;
        c.collab_data_dir = Some("ç ã é 😀".into());
        let saved = toml::to_string(&c).unwrap();
        assert!(!saved.contains("secret-test") && !saved.contains("texterm://"));
        let loaded = Config::parse(&saved).unwrap();
        assert!(loaded.modules().collab && loaded.collab_host_compile && loaded.allow_latexmkrc);
        assert!(loaded.collab_isolated_copy);
        assert_eq!(loaded.collab_bind_mode, c.collab_bind_mode);
        assert_eq!(loaded.collab_port, 9001);
        assert_eq!(loaded.collab_data_dir, c.collab_data_dir);
    }

    #[test]
    fn history_defaults_and_overrides_round_trip() {
        for text in ["", DEFAULT_CONFIG] {
            let c = Config::parse(text).unwrap();
            assert!(c.history_enabled);
            assert_eq!((c.history_interval_mins, c.history_max_unpinned), (20, 200));
        }
        let c =
            Config::parse("history_enabled=false\nhistory_interval_mins=3\nhistory_max_unpinned=0")
                .unwrap();
        assert!(!c.history_enabled);
        assert_eq!((c.history_interval_mins, c.history_max_unpinned), (3, 0));
        assert_eq!(Config::parse(&c.update_document("").unwrap()).unwrap(), c);
    }

    #[test]
    fn ai_defaults_are_local_and_opt_in() {
        let c = Config::default();
        assert!(!c.ai_enabled);
        assert!(!c.ghost_text_enabled);
        assert_eq!(c.ai_base_url, "http://localhost:11434/v1");
        assert!(c.ai_api_key.is_empty());
    }

    #[test]
    fn legacy_inline_preference_survives_save() {
        let old = "ai_inline_copilot = true";
        let c = Config::parse(old).unwrap();
        assert!(c.ghost_text_enabled);
        assert!(
            Config::parse(&c.update_document(old).unwrap())
                .unwrap()
                .ghost_text_enabled
        );
    }

    #[test]
    fn ai_model_roundtrip_keeps_ai_disabled() {
        let mut config = Config::parse("ai_model = 'gemini'").unwrap();
        assert_eq!(config.ai_model, "gemini-2.5-flash");
        config.ai_model = "local/ação-🙂".into();
        let loaded = Config::parse(&config.update_document(DEFAULT_CONFIG).unwrap()).unwrap();
        assert_eq!(loaded.ai_model, config.ai_model);
        assert!(!loaded.ai_enabled);
    }

    #[test]
    fn ai_settings_migrate_and_round_trip() {
        let mut c = Config::parse("auto_save = false").unwrap();
        assert!(!c.ai_enabled && !c.ghost_text_enabled && c.ai_include_active_context);
        assert_eq!(c.ai_model, "llama3.2");
        assert_eq!(c.ai_base_url, "http://localhost:11434/v1");
        assert!(c.ai_api_key.is_empty());
        c.ai_enabled = true;
        c.ai_include_active_context = false;
        c.ai_model = "my-model".into();
        let loaded = Config::parse(&c.update_document(DEFAULT_CONFIG).unwrap()).unwrap();
        assert!(loaded.ai_enabled && !loaded.ai_include_active_context);
        assert_eq!(loaded.ai_model, "my-model");
    }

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
        c.auto_compile_on_save = true;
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
    assert!(text.starts_with("# Template for custom recipes:"));
    assert!(text.contains("[recipe_1]"));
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

#[test]
fn migration_merges_legacy_locations_once() {
    let root = tempfile::tempdir().unwrap();
    let config = root.path().join("roaming/texterm");
    let local = root.path().join("local/texterm");
    let home = root.path().join("home");
    for (file, text) in [
        ("roaming/termtex/config.toml", "settings"),
        ("roaming/termtex/existing", "old"),
        ("roaming/termtex/themes.toml", "palette"),
        ("local/termtex/texterm/history/id/manifest.json", "[]"),
        ("home/.config/texterm/recipes.toml", "recipes"),
        ("local/termtex/chats/a/chat_1.json", "chat"),
        ("local/termtex/ai_usage.json", "usage"),
    ] {
        let path = root.path().join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    fs::create_dir_all(&config).unwrap();
    fs::write(config.join("existing"), "keep").unwrap();
    migrate(&config, &local, &local, Some(home)).unwrap();
    assert_eq!(
        fs::read_to_string(config.join("config.toml")).unwrap(),
        "settings"
    );
    assert_eq!(
        fs::read_to_string(config.join("recipes.toml")).unwrap(),
        "recipes"
    );
    assert_eq!(
        fs::read_to_string(local.join("chats/a/chat_1.json")).unwrap(),
        "chat"
    );
    assert_eq!(
        fs::read_to_string(local.join("ai_usage.json")).unwrap(),
        "usage"
    );
    assert_eq!(fs::read_to_string(config.join("existing")).unwrap(), "keep");
    assert_eq!(
        fs::read_to_string(config.join("themes.toml")).unwrap(),
        "palette"
    );
    assert!(local.join("history/id/manifest.json").exists());
    fs::write(config.join("config.toml"), "updated").unwrap();
    migrate(&config, &local, &local, None).unwrap();
    assert_eq!(
        fs::read_to_string(config.join("config.toml")).unwrap(),
        "updated"
    );
}

#[test]
fn structured_recipes_validate_modes_and_preserve_order() {
    let recipes = parse_recipes(
        r#"
[custom]
name = "Custom"
options = ["optimized"]
steps = ["xelatex", "biber", "xelatex"]
[quick]
name = "Quick"
options = ["draft"]
steps = ["pdflatex"]
[plain]
name = "Plain"
steps = ["lualatex", "lualatex"]
"#,
    )
    .unwrap();
    assert_eq!(recipes[0].options, [RecipeOption::Optimized]);
    assert_eq!(recipes[1].options, [RecipeOption::Draft]);
    assert!(recipes[2].options.is_empty());
    assert_eq!(parse_recipes(&recipe_template(&recipes)).unwrap(), recipes);
    for options in ["['bad']", "['draft', 'optimized']", "'draft'"] {
        assert!(
            parse_recipes(&format!(
                "[custom]\nname='Recipe'\nsteps=['xelatex']\noptions={options}"
            ))
            .is_err()
        );
    }
}

#[test]
fn appearance_defaults_and_bounds() {
    let c = Config::parse(DEFAULT_CONFIG).unwrap();
    assert!(!c.enable_editor_tabs && !c.enable_viewer_tabs);
    assert_eq!(c.image_default_width, "0.5");
    let c = Config::parse("border_width=8\nbackdrop_noise=nan\nwindow_backdrop='Mica'\ncursor_width=0\ntab_width_ch=99").unwrap();
    assert_eq!(
        (
            c.border_width,
            c.backdrop_noise,
            c.cursor_width,
            c.tab_width_ch
        ),
        (2.5, 0., 1., 48)
    );
    assert_eq!(c.window_backdrop, WindowBackdrop::Mica);
    assert_eq!(Config::parse("border_width=0").unwrap().border_width, 0.5);
}

#[test]
fn data_files_create_missing_parents_but_documents_do_not() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("styles").join("nested").join("tui.toml");
    assert!(write_file(&path, |f| io::Write::write_all(f, b"x")).is_err());
    write_data_file(&path, |f| io::Write::write_all(f, b"border_width = 1.0")).unwrap();
    assert_eq!(fs::read_to_string(path).unwrap(), "border_width = 1.0");
}

#[test]
fn old_default_interface_font_follows_the_style() {
    assert_eq!(
        Config::parse("ui_font_family = 'Iosevka'")
            .unwrap()
            .interface_font,
        ""
    );
    assert_eq!(
        Config::parse("ui_font_family = 'Fira Sans'")
            .unwrap()
            .interface_font,
        "Fira Sans"
    );
    let explicit = Config::parse("interface_font = 'Iosevka'\nui_font_family = 'X'").unwrap();
    assert_eq!(explicit.interface_font, "Iosevka");
    let saved = explicit
        .update_document("ui_font_family = 'X'\nshow_activity_bar = true\n")
        .unwrap();
    assert!(!saved.contains("ui_font_family"), "{saved}");
    assert!(!saved.contains("show_activity_bar"), "{saved}");
    // The old written default follows the style; explicit choices stay.
    let old = Config::parse("window_controls_style = 'dots_9x9'\nicon_style = 'x'").unwrap();
    assert_eq!(
        (old.window_controls_style.as_str(), old.icon_style.as_str()),
        ("auto", "match")
    );
    let mac = Config::parse("window_controls_style = 'mac'\nicon_style = 'ascii'").unwrap();
    assert_eq!(
        (mac.window_controls_style.as_str(), mac.icon_style.as_str()),
        ("mac", "ascii")
    );
}

#[test]
fn live_preview_strip_roundtrip() {
    assert!(Config::parse("").unwrap().live_preview_strip);
    let mut config = Config::parse(DEFAULT_CONFIG).unwrap();
    assert!(config.live_preview_strip);
    config.live_preview_strip = false;
    let saved = config.update_document(DEFAULT_CONFIG).unwrap();
    assert!(!Config::parse(&saved).unwrap().live_preview_strip);
}

#[test]
fn layout_sides_and_pin_indicator_roundtrip() {
    let defaults = Config::parse(DEFAULT_CONFIG).unwrap();
    assert_eq!(defaults.always_on_top_indicator, PinIndicator::Glow);
    assert_eq!(defaults.project_tree_side, PaneSide::Left);
    assert_eq!(defaults.pdf_viewer_side, PaneSide::Right);

    let mut c = Config::parse(
        "always_on_top_indicator = 'circle'\nproject_tree_side = 'right'\npdf_viewer_side = 'left'",
    )
    .unwrap();
    assert_eq!(c.always_on_top_indicator, PinIndicator::Circle);
    assert_eq!(c.project_tree_side, PaneSide::Right);
    assert_eq!(c.pdf_viewer_side, PaneSide::Left);
    let saved = c.update_document(DEFAULT_CONFIG).unwrap();
    assert_eq!(Config::parse(&saved).unwrap(), c);
    c.project_tree_side = PaneSide::Left;
    c.pdf_viewer_side = PaneSide::Right;
    assert_eq!(
        Config::parse(&c.update_document(&saved).unwrap()).unwrap(),
        c
    );
}

#[test]
fn sync_engine_is_manual_and_defaults_to_legacy() {
    use crate::sync::SyncEngineMode;
    let old: Config = toml::from_str("").unwrap();
    assert_eq!(old.sync_engine, SyncEngineMode::Legacy);
    let changed: Config = toml::from_str("sync_engine = 'V2'").unwrap();
    assert_eq!(changed.sync_engine, SyncEngineMode::V2);
}

#[test]
fn display_name_round_trip() {
    let mut c = Config::parse("collab_enabled = true").unwrap();
    assert!(c.display_name.is_empty());
    c.display_name = "ç ã é 🚀".into();
    let text = c.update_document(DEFAULT_CONFIG).unwrap();
    assert_eq!(Config::parse(&text).unwrap().display_name, c.display_name);
}
