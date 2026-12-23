use crate::files::{
    folders::{config_dir, local_dir, project_hash},
    watch::FileWatch,
    write_data_file,
};
use serde::{Deserialize, Serialize};
use std::{fs, io, path::PathBuf};

pub const DEFAULT_CONFIG: &str = r#"# texterm settings. Changes are reloaded after this file is saved.

# Modules loaded on startup
collab_enabled = false
collab_bind_mode = "Localhost"
collab_port = 8420
collab_host_compile = false
collab_isolated_copy = false
allow_latexmkrc = false
git_mode = "advanced"
git_sync_on_session_end = true
pdf_viewer_enabled = true
fast_mode_enabled = true

# AI Assistant
ai_enabled = false
ghost_text_enabled = false
ai_include_active_context = true
ai_base_url = "http://localhost:11434/v1"
ai_model = "llama3.2"

# Appearance. Colors use red, green, blue, and alpha channels (0 to 255).
theme = "One Dark"
# single: always `theme`. system: `theme_light` or `theme_dark`, as the system asks
theme_mode = "single"
theme_light = "One Light"
theme_dark = "One Dark"
relative_line_numbers = false
tab_sizing = "fit_text"
tab_width_ch = 18
ui_style = "modern_gui" # modern_gui, tui, or a style of the styles folder
window_backdrop = "solid"
backdrop_noise = 0.0
fast_blocks_inherit = true
fast_blocks_opacity = 0.5
pdf_transparency = true
undo_grouping = "smart"
cursor_width = 2.0
f4_action = "default"
enable_editor_tabs = true
enable_viewer_tabs = false
hide_build_files = false
image_default_dir = "images"
image_drop_figure = true # false: only \includegraphics for a dropped image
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
show_project_tree = true
line_number_min_width = 16.0
scrollbar_mode = "hover" # always, hover (overlay), or hidden
scrollbar_width = 8.0
window_opacity = 1.0
problems_panel_height = 150.0
project_tree_width = 250.0
remember_project_state = true
window_controls_style = "auto" # auto (the interface style's), dots, mac, or symbols
icon_style = "match" # project tree icons: match (the interface style's), vector, ascii, or symbols
show_status_bar = true
show_menu_hint = false
border_width = 1.0
interface_font = "" # empty: the font of the interface style, Iosevka in TUI and Inter in Modern GUI
ui_font_size = 13.0
language = "auto"
# List every option in Settings, not only the common ones
advanced_settings = false

# Show the PDF in a window of its own
pdf_window = false

# Spell check with the dictionaries chosen in Settings
spell_check = true
spell_languages = ["pt", "en"]

# zotero.org library. Without a key, the Zotero on this computer is used
zotero_user = ""
zotero_key = ""
editor_font_size = 14.0
editor_font_family = "JetBrains Mono" # comes with the program; or monospace, proportional, or an installed font family
# bg_color = [24, 26, 31, 255]
# fg_color = [223, 227, 233, 255]
# accent_color = [133, 185, 241, 255]
line_numbers = true
padding = 0.0

# Menus and discovery.
menu_bar_mode = "hidden" # hover, always, or hidden
show_hints_on_startup = true

# Editing.
toolbar_style = "filled"
corner_radius = 10
pin_window_controls = true
editor_mode = "standard" # standard or vim
live_preview_strip = true
inline_preview = false
snippets_enabled = true
indent_width = 4

# LaTeX. Steps run in the document directory. %DOC% includes the extension, %DOC_NO_EXT% omits it.
tex_distribution = "Auto" # Auto, MiKTeX, TeX Live, or Custom
tex_custom_bin_dir = ""
log_hide_user = true # changed in the log itself
active_recipe = "auto" # auto reads the document; or the name of a recipe, or last_used
last_used_recipe = "LuaLaTeX"
# Edit compile steps in recipes.toml.

# Typst and Markdown. Each one is a module that can be turned off.
enable_typst = true
enable_markdown = true
markdown_use = "both" # both, pdf (no fast mode) or fast (no PDF)
typst_program = "" # empty: found by itself; or the program, or its folder
typst_root = "" # --root; empty: the folder of the project
typst_font_path = "" # --font-path
typst_pdf_standard = "" # --pdf-standard, such as a-2b
typst_features = "" # --features
pandoc_program = "" # as typst_program
# What writes the PDF for Pandoc: auto, lualatex, xelatex, pdflatex, typst, weasyprint or wkhtmltopdf
markdown_engine = "auto"
markdown_style = "github" # github, academic, or plain (Pandoc's own)
# Your own: .tex, .typ or .css, whichever the engine above reads, or .yaml with settings of Pandoc
markdown_style_file = ""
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
synctex_focus_editor = true # after a double click on the PDF
synctex_focus_pdf = false # after a double click on the text
synctex_color = [255, 32, 144, 120]
pdf_scrollbar = "hover" # always, hover or hidden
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
# Optimized builds cache preambles and skip settled passes.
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
    let invalid = || io::Error::new(io::ErrorKind::InvalidData, RECIPE_INVALID);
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
                || matches!(r.name.as_str(), "last_used" | AUTO_RECIPE)
                || recipes[..i].iter().any(|other| other.name == r.name)
                || r.steps.is_empty()
                || r.steps.iter().any(|step| step.program.trim().is_empty())
        })
    {
        return Err(io::Error::new(io::ErrorKind::InvalidData, RECIPE_INVALID));
    }
    Ok(recipes)
}

const RECIPE_INVALID: &str = "Give each recipe a unique name other than last_used or auto and at least one step with balanced quotes. Options can contain either optimized or draft.";

// Preset names are also stable identifiers in existing configuration files.
/// Not a recipe: the document is read before each build to make one.
pub const AUTO_RECIPE: &str = "auto";
pub const LUA_RECIPE: &str = "LuaLaTeX";
const BIBER_RECIPE: &str = "LuaLaTeX + Biber";
const TECTONIC_RECIPE: &str = "Tectonic";
const OPTIMIZED_RECIPES: [(&str, &str); 3] = [
    ("LuaLaTeX (optimized)", "lualatex"),
    ("pdfLaTeX (optimized)", "pdflatex"),
    ("XeLaTeX (optimized)", "xelatex"),
];

pub fn recipe_presets() -> Vec<CompileRecipe> {
    let lua = CompileStep {
        program: "lualatex".into(),
        args: ["-interaction=nonstopmode", "-synctex=1", "%DOC%"]
            .map(String::from)
            .into(),
    };
    let mut recipes = vec![
        CompileRecipe {
            name: LUA_RECIPE.into(),
            options: vec![],
            steps: vec![lua.clone()],
        },
        CompileRecipe {
            name: BIBER_RECIPE.into(),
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
    for (name, program) in OPTIMIZED_RECIPES {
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
        name: TECTONIC_RECIPE.into(),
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
    pub git_mode: GitMode,
    pub git_sync_on_session_end: bool,
    pub pdf_viewer_enabled: bool,
    pub fast_mode_enabled: bool,
    pub tex_distribution: String,
    pub tex_custom_bin_dir: String,
    pub enable_typst: bool,
    pub enable_markdown: bool,
    pub markdown_use: String,
    pub typst_program: String,
    pub typst_root: String,
    pub typst_font_path: String,
    pub typst_pdf_standard: String,
    pub typst_features: String,
    pub pandoc_program: String,
    pub markdown_engine: String,
    pub markdown_style: String,
    pub markdown_style_file: String,
    pub ai_enabled: bool,
    #[serde(alias = "ai_inline_copilot")]
    pub ghost_text_enabled: bool,
    pub ai_include_active_context: bool,
    pub ai_base_url: String,
    /// Stored apart from config.toml, which people publish with their dotfiles.
    #[serde(skip_serializing)]
    pub ai_api_key: String,
    pub ai_model: String,
    pub theme: String,
    /// `single`, or `system` to follow its light and dark modes.
    pub theme_mode: String,
    pub theme_light: String,
    pub theme_dark: String,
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
    /// A dropped image comes inside a figure, with caption and label.
    pub image_drop_figure: bool,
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
    pub advanced_settings: bool,
    pub pdf_window: bool,
    pub spell_check: bool,
    pub spell_languages: Vec<String>,
    pub zotero_user: String,
    pub zotero_key: String,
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
    pub log_hide_user: bool,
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
    pub synctex_focus_pdf: bool,
    /// The mark of a jump, in the text and in the PDF.
    pub synctex_color: [u8; 4],
    pub pdf_scrollbar: String,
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
            git_mode: GitMode::default(),
            git_sync_on_session_end: true,
            pdf_viewer_enabled: true,
            fast_mode_enabled: true,
            tex_distribution: "Auto".into(),
            tex_custom_bin_dir: String::new(),
            enable_typst: true,
            enable_markdown: true,
            markdown_use: "both".into(),
            typst_program: String::new(),
            typst_root: String::new(),
            typst_font_path: String::new(),
            typst_pdf_standard: String::new(),
            typst_features: String::new(),
            pandoc_program: String::new(),
            markdown_engine: "auto".into(),
            markdown_style: "github".into(),
            markdown_style_file: String::new(),
            ai_enabled: false,
            ghost_text_enabled: false,
            ai_include_active_context: true,
            ai_base_url: "http://localhost:11434/v1".into(),
            ai_api_key: String::new(),
            ai_model: "llama3.2".into(),
            theme: "Gruvbox Material Dark".into(),
            theme_mode: "single".into(),
            theme_light: "One Light".into(),
            theme_dark: "One Dark".into(),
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
            image_drop_figure: true,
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
            language: "auto".into(),
            advanced_settings: false,
            pdf_window: false,
            spell_check: true,
            spell_languages: vec!["pt".into(), "en".into()],
            zotero_user: String::new(),
            zotero_key: String::new(),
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
            log_hide_user: true,
            last_used_recipe: LUA_RECIPE.into(),
            active_recipe: LUA_RECIPE.into(),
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
            synctex_focus_pdf: false,
            synctex_color: [255, 32, 144, 120],
            pdf_scrollbar: "hover".into(),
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

/// Only explicit divider changes override the configured workspace defaults.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SplitSizes {
    pub tree_width: Option<f32>,
    pub problems_height: Option<f32>,
    /// Without it, the live preview strip is as high as what it shows.
    pub strip_height: Option<f32>,
    pub chat_width: f32,
    pub editor_ratio: f32,
}

impl Default for SplitSizes {
    fn default() -> Self {
        Self {
            tree_width: None,
            problems_height: None,
            strip_height: None,
            chat_width: 340.,
            editor_ratio: 0.5,
        }
    }
}

impl SplitSizes {
    fn path(root: &std::path::Path) -> io::Result<PathBuf> {
        let key = project_hash(root)?;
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
                    && sizes
                        .strip_height
                        .is_none_or(|h| (10.0..=450.0).contains(&h))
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
        strip_height: Some(180.),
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

fn api_key_path() -> PathBuf {
    local_dir().join("ai_api_key")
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
    pub fn modules(&self) -> Modules {
        Modules {
            collab: self.collab_enabled,
            ai: self.ai_enabled,
            git: self.git_mode != GitMode::Disabled,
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
        if table.get("git_enabled").and_then(|v| v.as_bool()) == Some(false) {
            config.git_mode = GitMode::Disabled;
        }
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
        config.tab_width_ch = config.tab_width_ch.clamp(8, 48);
        config.auto_save_delay_ms = config.auto_save_delay_ms.clamp(100, 60000);
        config.corner_radius = config.corner_radius.min(12);
        if !table.contains_key("scrollbar_mode")
            && table.get("show_scrollbar").and_then(|v| v.as_bool()) == Some(true)
        {
            config.scrollbar_mode = "always".into();
        }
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
        if !table.contains_key("pdf_status_mode")
            && table.get("pdf_status_match_bg").and_then(|v| v.as_bool()) == Some(true)
        {
            config.pdf_status_mode = "page".into();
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
        config.column_guide_position = config.column_guide_position.clamp(1, 1000);
        config.indent_width = config.indent_width.clamp(1, 32);
        // An unknown choice becomes the first one.
        for (value, choices) in [
            // `dots_9x9` was the old written default; explicit dots are `dots` now.
            (
                &mut config.window_controls_style,
                &["auto", "dots", "mac", "symbols"][..],
            ),
            (
                &mut config.icon_style,
                &["match", "vector", "ascii", "symbols"],
            ),
            (&mut config.editor_mode, &["standard", "vim"]),
            (&mut config.scrollbar_mode, &["hidden", "always", "hover"]),
            (&mut config.pdf_status_mode, &["theme", "canvas", "page"]),
            (&mut config.pdf_view_mode, &["single", "continuous"]),
            (&mut config.pdf_scrollbar, &["hover", "always", "hidden"]),
            (&mut config.equation_alignment, &["center", "left"]),
            (&mut config.title_alignment, &["center", "left"]),
            (&mut config.author_alignment, &["center", "left"]),
            (&mut config.date_alignment, &["center", "left"]),
            (&mut config.caption_alignment, &["center", "left"]),
        ] {
            if !choices.contains(&value.as_str()) {
                *value = choices[0].into();
            }
        }
        // A value that is not a number falls back to the last column.
        for (value, range, fallback) in [
            (&mut config.backdrop_noise, 0.0..=1., 0.),
            (&mut config.cursor_width, 1.0..=8., 2.),
            (&mut config.line_number_min_width, 0.0..=160., 16.),
            (&mut config.scrollbar_width, 2.0..=24., 6.),
            (&mut config.window_opacity, 0.0..=1., 1.),
            (&mut config.problems_panel_height, 90.0..=450., 150.),
            (&mut config.project_tree_width, 160.0..=560., 220.),
            (&mut config.fast_comment_opacity, 0.15..=1., 0.45),
            (&mut config.pdf_opacity, 0.0..=1., 1.),
            (&mut config.column_guide_width, 0.5..=8., 1.),
            (&mut config.ui_font_size, 8.0..=96., 14.),
            (&mut config.border_width, 0.5..=2.5, 1.),
            (&mut config.fast_blocks_opacity, 0.0..=1., 1.),
            (&mut config.editor_font_size, 8.0..=36., 14.),
            (&mut config.padding, 0.0..=48., 10.),
        ] {
            *value = if value.is_finite() {
                value.clamp(*range.start(), *range.end())
            } else {
                fallback
            };
        }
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
            .or_else(|| self.recipes.iter().find(|r| r.name == LUA_RECIPE))
            .unwrap_or(&self.recipes[0])
    }
    /// Runs with this recipe from now on.
    pub fn choose_recipe(&mut self, name: &str) {
        if self.active_recipe == "last_used" && name != AUTO_RECIPE {
            self.last_used_recipe = name.into();
        } else {
            self.active_recipe = name.into();
        }
    }
    /// What the run button says it will use.
    pub fn recipe_label(&self) -> &str {
        if self.active_recipe == AUTO_RECIPE {
            crate::i18n::tr("Automatic")
        } else {
            &self.selected_recipe().name
        }
    }
    pub fn install_recipes(&mut self, recipes: Vec<CompileRecipe>) {
        self.recipes = recipes;
        if !matches!(self.active_recipe.as_str(), "last_used" | AUTO_RECIPE) {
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
        if !config.ai_api_key.is_empty() {
            config.save()?;
        }
        Ok((config.with_api_key(), created))
    }

    fn with_api_key(mut self) -> Self {
        if self.ai_api_key.is_empty() {
            self.ai_api_key = fs::read_to_string(api_key_path()).unwrap_or_default();
        }
        self
    }

    fn save_api_key(&self) -> io::Result<()> {
        let path = api_key_path();
        if fs::read_to_string(&path).unwrap_or_default() == self.ai_api_key {
            return Ok(());
        }
        if self.ai_api_key.is_empty() {
            return fs::remove_file(path);
        }
        write_data_file(&path, |file| {
            io::Write::write_all(file, self.ai_api_key.as_bytes())
        })
    }

    pub fn save(&self) -> io::Result<()> {
        self.save_api_key()?;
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
            "sync_engine",
            "git_enabled",
            "pdf_last_clean_on_error",
            "ai_api_key",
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
    file: FileWatch,
    last_read: Option<String>,
    saved_at: Option<std::time::Instant>,
    repaint: egui::Context,
}

impl ConfigWatch {
    pub fn new(repaint: egui::Context) -> notify::Result<Self> {
        let path = config_path();
        let file = FileWatch::file(&path, repaint.clone())?;
        let last_read = fs::read_to_string(path).ok();
        Ok(Self {
            file,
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
        if !self.file.changed() {
            return None;
        }
        let text = fs::read_to_string(config_path()).ok()?;
        if self.last_read.as_ref() == Some(&text) {
            return None;
        }
        self.last_read = Some(text.clone());
        Some(
            Config::parse(&text)
                .map(Config::with_api_key)
                .map_err(|error| error.to_string()),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn git_modes_keep_old_module_preferences() {
        assert_eq!(Config::parse("").unwrap().git_mode, GitMode::Advanced);
        let mut c = Config::parse("git_enabled=false").unwrap();
        assert!(c.git_sync_on_session_end);
        c.git_sync_on_session_end = false;
        assert!(!c.modules().git);
        for mode in [GitMode::Simple, GitMode::Advanced, GitMode::Disabled] {
            c.git_mode = mode;
            let saved = Config::parse(&c.update_document(DEFAULT_CONFIG).unwrap()).unwrap();
            assert!(!saved.git_sync_on_session_end);
            assert_eq!(saved.git_mode, mode);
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
    assert!(fresh.show_status_bar && fresh.show_project_tree && !fresh.show_problems_panel);
    assert_eq!(
        (fresh.ui_style.as_str(), fresh.theme.as_str()),
        ("modern_gui", "One Dark")
    );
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
    assert!(c.enable_editor_tabs && !c.enable_viewer_tabs);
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
fn display_name_round_trip() {
    let mut c = Config::parse("collab_enabled = true").unwrap();
    assert!(c.display_name.is_empty());
    c.display_name = "ç ã é 🚀".into();
    let text = c.update_document(DEFAULT_CONFIG).unwrap();
    assert_eq!(Config::parse(&text).unwrap().display_name, c.display_name);
}

#[test]
fn api_key_never_reaches_the_settings_file() {
    let old = "ai_api_key = \"segredo\"\n";
    let config = Config::parse(old).unwrap();
    assert_eq!(config.ai_api_key, "segredo");
    let saved = config.update_document(old).unwrap();
    assert!(!saved.contains("segredo") && !saved.contains("ai_api_key"));
}
