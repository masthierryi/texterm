//! The settings of the program, which live in `config.toml`.
//!
//! The idea: `Config` is a struct of plain data, equal to the file. `parse` reads, puts
//! each number in its range and each choice among the known ones; `update_document`
//! writes back without touching the comments of who edits by hand. The program clones the
//! struct, changes it and saves: there is no signal and no event.
//!
//! In: the texts of `config.toml` and `recipes.toml`; out: a valid `Config`. `SplitSizes`
//! are the sizes of the panels, kept for each project. `ConfigWatch` tells when another
//! program changed the file.
use crate::{
    files::{
        folders::{config_dir, local_dir, project_hash},
        schema,
        watch::FileWatch,
        write_data_file,
    },
    modules::{LIST, Module, Modules},
    panels::{Hide, MOVABLE, Places},
    recipes::{self, AUTO_RECIPE, CompileRecipe, LUA_RECIPE, recipe_presets},
};
use serde::{Deserialize, Serialize};
use std::{fs, io, path::PathBuf, sync::LazyLock};

/// The version of the format of `config.toml`.
pub const SCHEMA: i64 = 5;
/// The factory places of the panels until version 4.
const PANELS_OF_4: [&str; 6] = [
    "tree:left",
    "outline:left",
    "chat:auto",
    "pdf:auto",
    "strip:bottom",
    "problems:bottom",
];

const PLAIN_CONFIG: &str = r#"# texterm settings. Changes are reloaded after this file is saved.
# What the program loads is in the [modules] table, at the end.
schema_version = 5

# Collaboration, Git and network
display_name = "" # shown to the others in a session
offline = false # no access to the network at all, except for the line below
offline_blocks_session = true # false: a collaboration session still works while offline
collab_bind_mode = "Localhost" # Localhost, Tailscale, or Direct (people on any network, through iroh)
# Only for Tailscale. The accounts that may enter, verified by Tailscale: "ana@ufmg.br, *@ime.usp.br". Empty: everyone with the invite
collab_logins = ""
# Only for Direct. What helps the two computers find each other: public (run by n0, the makers of iroh), none, or the address of yours
collab_relay = "public"
collab_port = 8420
collab_host_compile = false
collab_isolated_copy = false
git_mode = "advanced"
git_sync_on_session_end = true

# AI Assistant
ghost_text_enabled = false
ai_include_active_context = true
ai_base_url = "http://localhost:11434/v1"
ai_model = "llama3.2"

# Appearance. Colors use red, green, blue, and alpha channels (0 to 255).
theme = "Code Dark"
# single: always `theme`. system: `theme_light` or `theme_dark`, as the system asks
theme_mode = "single"
theme_light = "Code Light"
theme_dark = "Code Dark"
relative_line_numbers = false
tab_sizing = "fit_text"
tab_width_ch = 18
ui_style = "code" # code, tui, or a style of the styles folder
window_backdrop = "solid"
alt_mouse_window = true
style_decorations = true
backdrop_noise = 0.0
fast_blocks_inherit = true
fast_blocks_opacity = 0.5
pdf_transparency = true
undo_grouping = "smart"
# \left( and \right) in the math of LaTeX and Markdown.
# smart: around a selection, and around what was typed when it has a fraction, a sum or alike;
# always: also when the bracket is typed; plain: never
math_delimiters = "smart"
cursor_width = 2.0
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
drawing_program = "" # opens the drawing at the cursor; empty: found by itself; or the program, or its folder
tikz_externalize = false
show_problems_panel = false
word_wrap = false
# In Ctrl+F and Ctrl+P: false makes "a" find "A" and "á".
search_match_case = true
search_match_accents = true
# Visual guide only. Position is measured in editor columns and width in pixels.
show_column_guide = false
column_guide_position = 80
column_guide_width = 1.0
show_project_tree = true
show_outline = false # the titles of the document, below the project tree
# From the edge of the window to the middle. Sides: left, right, top, bottom or auto, which
# for the outline is below the project tree
panels = ["tree:left", "outline:auto", "chat:auto", "pdf:auto", "strip:bottom", "problems:bottom"]
# What F1, F2, F3 and F4 hide, as h, j, k and l in Vim: a whole side (left, bottom, top, right)
# or one of: tree, outline, chat, pdf, strip, problems, menu, tabs, status, left_bar, right_bar
hide_keys = ["left", "bottom", "top", "right"]
line_number_min_width = 16.0
scrollbar_mode = "hover" # always, hover (overlay), or hidden
scrollbar_width = 8.0
window_opacity = 1.0
problems_panel_height = 150.0
project_tree_width = 250.0
remember_project_state = true
window_controls_style = "auto" # auto (the interface style's), dots, mac, or symbols
window_controls_side = "right" # or left
# match (the interface style's), vector, tinted, or the icons of an installed style;
# ascii and symbols change only the icons of the project tree
icon_style = "match"
show_status_bar = true
show_menu_hint = false
border_width = 1.0
interface_font = "" # empty: the font of the interface style, Iosevka in TUI and Inter in Code
ui_font_size = 13.0
language = "auto"
# The tabs of Settings that list every option, and not only the common ones
advanced_tabs = []

# Show the PDF in a window of its own
pdf_window = false

# Spell check with the dictionaries chosen in Settings
spell_check = true # Edit > Spell check turns it on and off without putting the module to sleep
grammar_check = true
spell_languages = ["pt", "en"]

# zotero.org library, with a key given in Settings. Without one, the Zotero on this computer is used
zotero_user = ""
# Mendeley: ID of the application registered by you at dev.mendeley.com. Its secret stays in the keyring of the system
mendeley_app = ""
# Where "More templates" looks, only when it is clicked. Empty: nowhere
template_index = "https://raw.githubusercontent.com/masthierryi/texterm/main/gallery/index.toml"
editor_font_size = 14.0
editor_font_family = "JetBrains Mono" # comes with the program; or monospace, proportional, or an installed font family
# bg_color = [24, 26, 31, 255]
# fg_color = [223, 227, 233, 255]
# accent_color = [133, 185, 241, 255]
line_numbers = true
padding = 0.0
padding_border = true
panel_elevation = 0.5

# Menus and discovery.
menu_bar_mode = "hidden" # hover, always, or hidden
blocks_menu_bar_mode = "always"
tui_menu_bar_mode = "always"
show_hints_on_startup = true # the welcome page, when no project is open
open_last_project = true

# Editing.
corner_radius = 6
pin_window_controls = true
editor_mode = "standard" # standard or vim
live_preview_strip = true
inline_preview = false
indent_width = 4

# LaTeX. Steps run in the document directory. %DOC% includes the extension, %DOC_NO_EXT% omits it.
tex_distribution = "retex" # retex, which comes with texterm; MiKTeX, TeX Live or Custom; or Auto, the TeX of the PATH
tex_custom_bin_dir = ""
latex_downloads = "ask" # packages that retex lacks: ask, always or never
hide_user = true # the folder of the person appears as ~, in the interface and in the log
active_recipe = "auto" # auto reads the document; or the name of a recipe, or last_used
last_used_recipe = "LuaLaTeX"
# Edit compile steps in recipes.toml.

# Typst and Markdown.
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
pdf_opacity = 1.0
pdf_match_interface_opacity = false
pdf_canvas_match_theme = true
pdf_fg_match_theme = false
pdf_bg_match_theme = false
pdf_status_mode = "theme"
pdf_bar = "bottom" # the buttons of the viewer in the graphical styles: bottom or top
pdf_view_mode = "single"
synctex_focus_editor = true # after a double click on the PDF
synctex_focus_pdf = false # after a double click on the text
synctex_color = [255, 32, 144, 120]
pdf_scrollbar = "hover" # always, hover or hidden
pdf_invert_colors = false
pdf_aged_paper = false
pdf_recolor_enabled = false
pdf_fg_color = [255, 255, 255, 255]
pdf_bg_color = [0, 0, 0, 255]
pdf_show_border = false
pdf_canvas_match_bg = true
pdf_canvas_color = [36, 36, 40, 255]
fast_render_enabled = true
fast_comment_opacity = 0.45
page_view = "off" # off, single, beside
page_columns = 84
page_share = 0.5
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

/// The file of the first time, with the table of modules at the end.
pub fn template() -> String {
    let mut text = format!(
        "{PLAIN_CONFIG}\n# A module that sleeps uses no memory and leaves no button.\n[modules]\n"
    );
    for info in &LIST {
        text.push_str(&format!(
            "{} = {} # {}\n",
            info.key, info.starts_on, info.help
        ));
    }
    text
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UndoGrouping {
    #[default]
    Smart,
    Character,
}

/// When a bracket in a formula grows with what is inside.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MathDelimiters {
    #[default]
    Smart,
    Always,
    Plain,
}

/// Fast Mode as a page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PageView {
    #[default]
    Off,
    /// In the place of the code.
    Single,
    /// At the right of the code, only to read.
    Beside,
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
pub enum GitMode {
    Simple,
    #[default]
    Advanced,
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
    /// Computers on any network, joined by iroh.
    Direct,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Config {
    pub schema_version: i64,
    pub modules: Modules,
    pub display_name: String,
    pub offline: bool,
    pub offline_blocks_session: bool,
    pub collab_bind_mode: CollabBindMode,
    pub collab_logins: String,
    pub collab_relay: String,
    pub collab_port: u16,
    pub collab_host_compile: bool,
    pub collab_isolated_copy: bool,
    pub collab_data_dir: Option<PathBuf>,
    pub git_mode: GitMode,
    pub git_sync_on_session_end: bool,
    pub tex_distribution: String,
    /// The one of the open project, when it has its own. It is kept with the project.
    #[serde(skip)]
    pub project_tex_distribution: Option<String>,
    pub latex_downloads: String,
    pub tex_custom_bin_dir: String,
    pub typst_program: String,
    pub typst_root: String,
    pub typst_font_path: String,
    pub typst_pdf_standard: String,
    pub typst_features: String,
    pub pandoc_program: String,
    pub markdown_engine: String,
    pub markdown_style: String,
    pub markdown_style_file: String,
    pub ghost_text_enabled: bool,
    pub ai_include_active_context: bool,
    pub ai_base_url: String,
    pub ai_model: String,
    pub theme: String,
    /// `single`, or `system` to follow its light and dark.
    pub theme_mode: String,
    pub theme_light: String,
    pub theme_dark: String,
    pub relative_line_numbers: bool,
    pub ui_style: String,
    /// The options of each style: saved in `styles/<id>.toml` and copied here.
    pub padding_border: bool,
    /// The window buttons always in sight, and not only with the pointer near.
    pub pin_window_controls: bool,
    pub panel_elevation: f32,
    /// The unsaved options of the styles the draft went through.
    #[serde(skip)]
    pub style_drafts: std::collections::BTreeMap<String, toml::Table>,
    pub window_backdrop: WindowBackdrop,
    pub alt_mouse_window: bool,
    pub style_decorations: bool,
    pub backdrop_noise: f32,
    pub fast_blocks_inherit: bool,
    pub fast_blocks_opacity: f32,
    pub pdf_transparency: bool,
    pub undo_grouping: UndoGrouping,
    pub math_delimiters: MathDelimiters,
    pub tab_width_ch: u16,
    pub cursor_width: f32,
    pub tab_sizing: TabSizing,
    pub enable_editor_tabs: bool,
    pub enable_viewer_tabs: bool,
    pub hide_build_files: bool,
    pub image_default_dir: String,
    /// A dropped image enters inside a figure, with caption and label.
    pub image_drop_figure: bool,
    pub image_placement: String,
    pub image_default_width: String,
    pub image_include_caption: bool,
    pub image_include_label: bool,
    pub auto_compile_on_save: bool,
    pub auto_prune_build_cache: bool,
    pub draft_show_images: bool,
    pub draft_show_tikz: bool,
    pub draft_show_tables: bool,
    pub draft_show_listings: bool,
    pub draft_resolve_references: bool,
    pub precompile_preamble: bool,
    pub drawing_program: String,
    pub tikz_externalize: bool,
    pub auto_save: bool,
    pub auto_save_on_pause: bool,
    pub auto_save_delay_ms: u64,
    pub auto_save_on_switch: bool,
    pub auto_save_on_focus_lost: bool,
    pub history_interval_mins: u32,
    pub history_max_unpinned: usize,
    pub show_problems_panel: bool,
    pub word_wrap: bool,
    pub search_match_case: bool,
    pub search_match_accents: bool,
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
    pub show_outline: bool,
    pub window_controls_style: String,
    pub window_controls_side: String,
    pub show_status_bar: bool,
    pub show_menu_hint: bool,
    pub border_width: f32,
    /// The font of the interface; empty is the one of the style in use.
    pub interface_font: String,
    /// The icons of the tree: `match`, `vector`, `ascii` or `symbols`.
    pub icon_style: String,
    pub ui_font_size: f32,
    pub language: String,
    pub advanced_tabs: Vec<String>,
    pub pdf_window: bool,
    pub spell_check: bool,
    pub grammar_check: bool,
    pub spell_languages: Vec<String>,
    pub zotero_user: String,
    pub mendeley_app: String,
    pub template_index: String,
    pub editor_font_size: f32,
    pub editor_font_family: String,
    pub bg_color: Option<[u8; 4]>,
    pub fg_color: Option<[u8; 4]>,
    pub accent_color: Option<[u8; 4]>,
    pub line_numbers: bool,
    pub padding: f32,
    pub menu_bar_mode: String,
    pub blocks_menu_bar_mode: String,
    pub tui_menu_bar_mode: String,
    pub show_hints_on_startup: bool,
    pub open_last_project: bool,
    pub corner_radius: u8,
    pub editor_mode: String,
    pub inline_preview: bool,
    pub indent_width: usize,
    pub always_on_top: bool,
    pub always_on_top_indicator: PinIndicator,
    pub panels: Places,
    pub hide_keys: [Hide; 4],
    pub hide_user: bool,
    pub active_recipe: String,
    pub last_used_recipe: String,
    #[serde(skip)]
    pub recipes: Vec<CompileRecipe>,
    pub pdf_opacity: f32,
    pub pdf_match_interface_opacity: bool,
    pub pdf_canvas_match_theme: bool,
    pub pdf_fg_match_theme: bool,
    pub pdf_bg_match_theme: bool,
    pub pdf_status_mode: String,
    pub pdf_bar: String,
    pub pdf_view_mode: String,
    pub live_preview_strip: bool,
    pub synctex_focus_editor: bool,
    pub synctex_focus_pdf: bool,
    /// The mark of a jump, in the text and in the PDF.
    pub synctex_color: [u8; 4],
    pub pdf_scrollbar: String,
    pub pdf_invert_colors: bool,
    pub pdf_aged_paper: bool,
    pub pdf_recolor_enabled: bool,
    pub pdf_fg_color: [u8; 4],
    pub pdf_bg_color: [u8; 4],
    pub pdf_show_border: bool,
    pub pdf_canvas_match_bg: bool,
    pub pdf_canvas_color: [u8; 4],
    pub fast_render_enabled: bool,
    pub fast_comment_opacity: f32,
    pub page_view: PageView,
    pub page_columns: u32,
    pub page_share: f32,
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

/// The factory values are the ones of the file of the first time: a single list.
impl Default for Config {
    fn default() -> Self {
        static CONFIG: LazyLock<Config> = LazyLock::new(|| Config::parse("").expect("template"));
        CONFIG.clone()
    }
}

/// The size the person gave to each movable panel by dragging the divider. One value for
/// each `Panel`, apart for when it is a column and when it is a row; zero is "never
/// touched". The PDF keeps the fraction it takes, the others, points.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SplitSizes {
    #[serde(deserialize_with = "padded")]
    pub columns: [f32; MOVABLE],
    #[serde(deserialize_with = "padded")]
    pub rows: [f32; MOVABLE],
}

/// A file from before a panel existed has fewer numbers.
fn padded<'de, D: serde::Deserializer<'de>>(source: D) -> Result<[f32; MOVABLE], D::Error> {
    let mut sizes = Vec::<f32>::deserialize(source)?;
    sizes.resize(MOVABLE, 0.);
    Ok(std::array::from_fn(|i| sizes[i]))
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
        let is_size = |size: &f32| size.is_finite() && (0. ..10_000.).contains(size);
        let is_valid = |s: &Self| s.columns.iter().chain(&s.rows).all(is_size);
        Ok(toml::from_str::<Self>(&text)
            .ok()
            .filter(is_valid)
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
        columns: [490., 480., 0.62, 0., 0., 0.],
        rows: [0., 0., 0., 180., 360., 0.],
    };
    let second = SplitSizes {
        columns: [0., 0., 0.31, 0., 0., 0.],
        ..Default::default()
    };
    first.save(&a)?;
    second.save(&b)?;
    assert_eq!(SplitSizes::load(&a.join("."))?, first);
    assert_eq!(SplitSizes::load(&b)?, second);
    assert_eq!(fs::read_dir(&a)?.count(), 0);
    for broken in [
        "bad [",
        "rows = [nan, 0.0, 0.0, 0.0, 0.0]",
        "columns = [-1.0]",
    ] {
        fs::write(SplitSizes::path(&a)?, broken)?;
        assert_eq!(SplitSizes::load(&a)?, SplitSizes::default());
    }
    first.save(&a)?;
    SplitSizes::clear(Some(&a), false)?;
    assert_eq!(SplitSizes::load(&a)?, SplitSizes::default());
    assert_eq!(SplitSizes::load(&b)?, second);
    fs::write(SplitSizes::path(&b)?, "columns = [1.0, 2.0]")?;
    assert_eq!(SplitSizes::load(&b)?.columns, [1., 2., 0., 0., 0., 0.]);
    Ok(())
}

pub fn config_path() -> PathBuf {
    config_dir().join("config.toml")
}

impl Config {
    pub fn block_alpha(&self) -> f32 {
        if self.fast_blocks_inherit {
            self.window_opacity
        } else {
            self.fast_blocks_opacity
        }
    }
    /// Whether a module is awake: the only question the program asks.
    pub fn has(&self, module: Module) -> bool {
        self.modules.has(module)
    }

    pub fn valid_width(&self) -> bool {
        let width = &self.image_default_width;
        width.bytes().all(|b| b.is_ascii_digit() || b == b'.')
            && width.parse::<f32>().is_ok_and(|v| v.is_finite() && v > 0.)
    }
    /// Reads the text of the file over the factory one, so what is missing has the
    /// factory value. A value of the wrong type is an error that says which one.
    pub fn parse(text: &str) -> Result<Self, toml::de::Error> {
        static DEFAULTS: LazyLock<toml::Table> =
            LazyLock::new(|| template().parse().expect("valid template"));
        let mut table = DEFAULTS.clone();
        for (key, value) in text.parse::<toml::Table>()? {
            match (table.get_mut(&key), value) {
                (Some(toml::Value::Table(all)), toml::Value::Table(own)) => all.extend(own),
                (_, value) => {
                    table.insert(key, value);
                }
            }
        }
        table.insert(schema::KEY.into(), SCHEMA.into());
        let mut config: Self = table.clone().try_into().map_err(|error: toml::de::Error| {
            let is_wrong = |(key, value): (&String, &toml::Value)| {
                let mut one = DEFAULTS.clone();
                one.insert(key.clone(), value.clone());
                one.try_into::<Self>().is_err()
            };
            let key = table
                .iter()
                .find(|entry| is_wrong(*entry))
                .map_or("", |(key, _)| key);
            serde::de::Error::custom(format!("{key}: {}", error.message()))
        })?;
        config.recipes = recipe_presets();
        config.tab_width_ch = config.tab_width_ch.clamp(8, 48);
        config.auto_save_delay_ms = config.auto_save_delay_ms.clamp(100, 60000);
        config.corner_radius = config.corner_radius.min(16);
        config.image_default_width = config
            .image_default_width
            .trim_end_matches(r"\linewidth")
            .to_owned();
        if !config.valid_width() {
            config.image_default_width = "0.5".into();
        }
        config.column_guide_position = config.column_guide_position.clamp(1, 1000);
        config.indent_width = config.indent_width.clamp(1, 32);
        config.page_columns = config.page_columns.clamp(40, 200);
        // An unknown choice becomes the first.
        for (value, choices) in [
            (
                &mut config.window_controls_style,
                &["auto", "dots", "mac", "symbols"][..],
            ),
            (&mut config.window_controls_side, &["right", "left"]),
            (&mut config.editor_mode, &["standard", "vim"]),
            (&mut config.latex_downloads, &["ask", "always", "never"]),
            (&mut config.scrollbar_mode, &["hidden", "always", "hover"]),
            (&mut config.pdf_status_mode, &["theme", "canvas", "page"]),
            (&mut config.pdf_bar, &["bottom", "top"]),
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
        // A value that is not a number goes back to the one in the last column.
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
            (&mut config.page_share, 0.2..=0.8, 0.5),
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

    pub fn transparent_surface(&self) -> bool {
        self.needs_alpha()
            || (self.pdf_transparency && !self.pdf_match_interface_opacity && self.pdf_opacity < 1.)
    }

    pub fn needs_alpha(&self) -> bool {
        self.window_backdrop != WindowBackdrop::Solid || self.window_opacity < 0.999
    }

    /// The TeX of the open project or, without one, of the settings.
    pub fn distribution(&self) -> &str {
        let own = self.project_tex_distribution.as_deref();
        own.unwrap_or(&self.tex_distribution)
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
    /// Runs with this recipe from here on.
    pub fn choose_recipe(&mut self, name: &str) {
        if self.active_recipe == "last_used" && name != AUTO_RECIPE {
            self.last_used_recipe = name.into();
        } else {
            self.active_recipe = name.into();
        }
    }
    /// What the compile button says it is going to use.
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
    pub fn initialize_recipes(&mut self) -> io::Result<Option<PathBuf>> {
        let write = |_: Option<&str>| recipes::recipe_template(&recipe_presets());
        let file = schema::open(&recipes::recipes_path(), recipes::SCHEMA, write)?;
        self.install_recipes(recipes::parse_recipes(&file.text)?);
        Ok(file.backup)
    }
    /// Reads the file, or writes the one of the first time. Says whether it is the first
    /// time and where the copy of a file of another version went.
    pub fn load() -> io::Result<(Self, bool, Option<PathBuf>)> {
        let file = schema::open(&config_path(), SCHEMA, |old| {
            // The language was not read yet, and the comments already come out in it.
            let old_table = old.and_then(|old| old.parse::<toml::Table>().ok());
            let language = old_table
                .as_ref()
                .and_then(|table| table.get("language")?.as_str());
            crate::i18n::Strings::load(language.unwrap_or("auto")).activate();
            old.map_or_else(template, Self::salvage)
        })?;
        let config = Self::parse(&file.text).map_err(io::Error::other)?;
        Ok((config, file.is_new, file.backup))
    }

    /// The new file with what is still valid of the old one: each option that exists and
    /// accepts the old value keeps it.
    fn salvage(old: &str) -> String {
        let fresh = template();
        let known: toml::Table = fresh.parse().expect("valid template");
        let mut kept = toml::Table::new();
        for (key, value) in old.parse::<toml::Table>().unwrap_or_default() {
            let mut one = toml::Table::new();
            one.insert(key.clone(), value.clone());
            let is_valid = known.contains_key(&key) && Self::parse(&one.to_string()).is_ok();
            // Up to version 4 the outline had a column of its own. Who never moved a panel
            // gets the new arrangement.
            let is_old_factory =
                key == "panels" && value == toml::Value::from(PANELS_OF_4.to_vec());
            if is_valid && key != schema::KEY && !is_old_factory {
                kept.insert(key, value);
            }
        }
        let config = Self::parse(&kept.to_string()).unwrap_or_default();
        config.update_document(&fresh).unwrap_or(fresh)
    }

    pub fn save(&self) -> io::Result<()> {
        let path = config_path();
        let existing = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) if error.kind() == io::ErrorKind::NotFound => template(),
            Err(error) => return Err(error),
        };
        let updated = self.update_document(&existing)?;
        if updated != existing || !path.exists() {
            write_data_file(&path, |file| io::Write::write_all(file, updated.as_bytes()))?;
        }
        Ok(())
    }

    /// The text of the file with the values of now. Comments and order stay as they were;
    /// an option that no longer exists, or that is empty again, leaves.
    fn update_document(&self, existing: &str) -> io::Result<String> {
        let values = toml::Table::try_from(self).map_err(io::Error::other)?;
        let mut document = existing
            .parse::<toml_edit::DocumentMut>()
            .map_err(io::Error::other)?;
        update_table(document.as_table_mut(), values)?;
        Ok(document.to_string())
    }
}

fn update_table(table: &mut dyn toml_edit::TableLike, values: toml::Table) -> io::Result<()> {
    let known: Vec<_> = table.iter().map(|(key, _)| key.to_owned()).collect();
    for key in known.iter().filter(|key| !values.contains_key(*key)) {
        table.remove(key);
    }
    for (key, value) in values {
        if let toml::Value::Table(values) = value {
            let item = table.entry(&key).or_insert(toml_edit::table());
            let inner = item.as_table_like_mut();
            let inner = inner.ok_or_else(|| io::Error::from(io::ErrorKind::InvalidData))?;
            update_table(inner, values)?;
            continue;
        }
        let value: toml_edit::Value = value.to_string().parse().map_err(io::Error::other)?;
        update_value(table.entry(&key).or_insert(toml_edit::Item::None), value);
    }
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
        Some(Config::parse(&text).map_err(|error| error.to_string()))
    }
}

/// Changes everything that can change without leaving its range.
#[cfg(test)]
fn changed_everywhere() -> Config {
    let mut table = toml::Table::try_from(Config::default()).unwrap();
    for (key, value) in table.iter_mut() {
        match value {
            toml::Value::Boolean(on) => *on = !*on,
            toml::Value::Float(number) => *number = *number * 0.9 + 0.05,
            toml::Value::String(text) if text.is_empty() => *text = "ção 🙂".into(),
            toml::Value::Table(modules) if key == "modules" => {
                modules.insert("latex".into(), false.into());
                modules.insert("ai".into(), true.into());
            }
            _ => {}
        }
    }
    table.insert("bg_color".into(), vec![10, 20, 30, 255].into());
    Config::parse(&table.to_string()).unwrap()
}

#[test]
fn every_setting_goes_to_the_file_and_back() {
    let config = changed_everywhere();
    assert_ne!(config, Config::default());
    for existing in ["", &template()] {
        let text = config.update_document(existing).unwrap();
        assert_eq!(Config::parse(&text).unwrap(), config);
        // Back to what it was: what was empty leaves the file.
        let back = Config::default().update_document(&text).unwrap();
        assert!(!back.contains("\nbg_color ="), "{back}");
        assert_eq!(Config::parse(&back).unwrap(), Config::default());
    }
}

#[test]
fn saving_keeps_the_comments_and_drops_what_does_not_exist() {
    let existing = "# Ação 🙂\nline_numbers = true # mine\nold_option = 1\n[modules]\ngit = true # também\n[older]\na = 1\n";
    let mut config = Config::parse(existing).unwrap();
    config.line_numbers = false;
    config.modules.set(Module::Git, false);
    let text = config.update_document(existing).unwrap();
    for part in [
        "# Ação 🙂",
        "line_numbers = false # mine",
        "git = false # também",
    ] {
        assert!(text.contains(part), "{part}: {text}");
    }
    assert!(
        !text.contains("old_option") && !text.contains("[older]"),
        "{text}"
    );
}

#[test]
fn a_wrong_value_names_its_option() {
    let error = Config::parse("padding = 3.0\nword_wrap = \"é\"")
        .unwrap_err()
        .to_string();
    assert!(error.contains("word_wrap"), "{error}");
}

#[test]
fn adding_paper_keeps_existing_pdf_and_menu_choices() {
    let migrated =
        Config::salvage("schema_version = 1\npdf_invert_colors = true\nmenu_bar_mode = 'hover'\n");
    let c = Config::parse(&migrated).unwrap();
    assert_eq!(c.schema_version, SCHEMA);
    assert!(c.pdf_invert_colors && !c.pdf_aged_paper);
    assert_eq!(c.menu_bar_mode, "hover");
    assert_eq!(c.blocks_menu_bar_mode, "always");
}

#[test]
fn the_outline_goes_below_the_tree_for_who_never_moved_a_panel() {
    let old = |chat: &str| {
        let text = format!(
            "schema_version = 4\npanels = ['tree:left', 'outline:left', '{chat}', 'pdf:auto', \
             'strip:bottom', 'problems:bottom']"
        );
        Config::parse(&Config::salvage(&text)).unwrap().panels
    };
    assert_eq!(old("chat:auto"), Config::default().panels);
    assert!(old("chat:auto").is_outline_with_tree());
    assert!(!old("chat:left").is_outline_with_tree());
}

/// A file of the alpha version loses only what changed name or type.
#[test]
fn an_alpha_file_keeps_what_is_still_understood() {
    let old = "theme = 'Nord'\ngit_mode = 'disabled'\nai_enabled = true\neditor_font_size = 17.0\n";
    let text = Config::salvage(old);
    let config = Config::parse(&text).unwrap();
    assert_eq!(
        (config.theme.as_str(), config.editor_font_size),
        ("Nord", 17.)
    );
    assert_eq!(config.git_mode, GitMode::Advanced);
    assert!(!config.has(Module::Ai) && !text.contains("ai_enabled"));
    assert_eq!(
        Config::parse(&Config::salvage("not toml [")).unwrap(),
        Config::default()
    );
}

/// What the first time cannot have: network, AI or a session that nobody asked for.
#[test]
fn nothing_talks_to_the_network_by_default() {
    let config = Config::default();
    assert!(!config.has(Module::Ai) && !config.has(Module::Collab));
    assert!(!config.ghost_text_enabled && !config.collab_host_compile);
    assert_eq!(config.ai_base_url, "http://localhost:11434/v1");
    assert_eq!(config.collab_bind_mode, CollabBindMode::Localhost);
    assert!(!config.offline && config.offline_blocks_session);
}

#[test]
fn numbers_stay_in_range() {
    let c = Config::parse("border_width=8\nbackdrop_noise=nan\ncursor_width=0\ntab_width_ch=99\npdf_opacity=nan\nwindow_opacity=-0.25\nimage_default_width='x'").unwrap();
    assert_eq!(
        (c.border_width, c.backdrop_noise, c.cursor_width),
        (2.5, 0., 1.)
    );
    assert_eq!(
        (c.tab_width_ch, c.pdf_opacity, c.block_alpha()),
        (48, 1., 0.)
    );
    assert_eq!(c.image_default_width, "0.5");
}
