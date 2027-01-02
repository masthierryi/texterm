//! The shape of the interface: frames, tabs, buttons, switches, lines and icons. The
//! colors belong to the themes; here lives the geometry.
//!
//! The idea: `UiStyle` is the list of what is painted, and there are two painters, the
//! one of the terminal (`tui.rs`) and the graphical one (`graphic.rs`, which draws the
//! other styles from a package). `Style` is a painter with a name, and a
//! `styles/<name>.toml` file of the user is just one more `Style` on top of them.
//!
//! In: the settings; `active(c)` gives back the style, `apply` puts colors and font in
//! egui, `load` and `commit` read and write the options of each style.
use crate::{
    config::{Config, TabSizing},
    i18n::{Strings, tr},
    theme::{MOVED, Palette},
    ui::{
        fonts,
        icons::{Pack, Set},
    },
};
use egui::{Color32, Painter, Rect, Response, StrokeKind, Ui};
use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::{Arc, RwLock},
};

pub mod backdrop;
pub mod graphic;
pub mod package;
pub mod tui;

pub use graphic::{Graphic, Look, Menu};
use package::{CODE, Package};
pub use tui::Tui;

pub const TUI: &str = "tui";
/// What an old file of a style is based on when it does not say.
pub const MODERN: &str = "modern_gui";
pub const SKINNED: &str = "skinned";
/// Where the packages of the project are.
const PACKAGES: &str = "https://github.com/masthierryi/texterm/tree/main/styles";
/// The kind of control the settings use to show an option of a style.
#[derive(Clone, Copy, Debug)]
pub enum ParamKind {
    Slider { min: f64, max: f64, integer: bool },
    Toggle,
    Select(&'static [&'static str]),
}

#[derive(Clone, Copy, Debug)]
pub struct StyleParamSpec {
    pub key: &'static str,
    pub kind: ParamKind,
    /// Only appears while another option has the given value.
    pub when: Option<(&'static str, &'static str)>,
}

const fn slider(key: &'static str, min: f64, max: f64, integer: bool) -> StyleParamSpec {
    StyleParamSpec {
        key,
        kind: ParamKind::Slider { min, max, integer },
        when: None,
    }
}
const fn toggle(key: &'static str) -> StyleParamSpec {
    StyleParamSpec {
        key,
        kind: ParamKind::Toggle,
        when: None,
    }
}
const fn select(key: &'static str, options: &'static [&'static str]) -> StyleParamSpec {
    StyleParamSpec {
        key,
        kind: ParamKind::Select(options),
        when: None,
    }
}
const TAB_SIZING: StyleParamSpec = select("tab_sizing", &["fit_text", "equal_width"]);
const TAB_WIDTH: StyleParamSpec = StyleParamSpec {
    when: Some(("tab_sizing", "equal_width")),
    ..slider("tab_width_ch", 8., 48., true)
};

pub const TAB_OPTIONS: &[StyleParamSpec] = &[TAB_SIZING, TAB_WIDTH];

pub const TUI_SCHEMA: &[StyleParamSpec] = &[
    slider("border_width", 0.5, 2.5, false),
    slider("workspace_padding", 0., 48., false),
    toggle("padding_border"),
];

pub const GRAPHIC_SCHEMA: &[StyleParamSpec] = &[
    toggle("style_decorations"),
    slider("corner_radius", 0., 16., true),
    toggle("pin_window_controls"),
    select("window_controls_side", &["left", "right"]),
    slider("sidebar_width", 160., 560., false),
    slider("panel_elevation", 0., 1., false),
    select("scrollbar_behavior", &["always", "hover", "hidden"]),
    slider("scrollbar_width", 2., 24., false),
    select("pdf_bar", &["bottom", "top"]),
];

pub fn param_label<'a>(s: &'a Strings, key: &str) -> &'a str {
    match key {
        "style_decorations" => tr("Background decorations"),
        "border_width" => &s.border,
        "workspace_padding" => &s.padding,
        "padding_border" => &s.padding_border,
        "tab_sizing" => &s.tab_sizing,
        "tab_width_ch" => &s.equal_width_ch,
        "corner_radius" => &s.rounding,
        "pin_window_controls" => &s.pin_window_controls,
        "sidebar_width" => &s.sidebar_width,
        "panel_elevation" => &s.panel_elevation,
        "scrollbar_behavior" => &s.scrollbar,
        "scrollbar_width" => &s.scroll_width,
        "pdf_bar" => tr("PDF viewer controls"),
        "window_controls_side" => tr("Window button side"),
        _ => "",
    }
}

pub fn option_label<'a>(s: &'a Strings, value: &'a str) -> &'a str {
    match value {
        "fit_text" => &s.fit_text,
        "equal_width" => &s.equal_width,
        "always" => &s.always,
        "hover" => &s.hover,
        "hidden" => &s.hidden,
        "left" => tr("Left"),
        "right" => tr("Right"),
        "bottom" => tr("Bottom"),
        "top" => tr("Top"),
        other => other,
    }
}

fn num(v: &toml::Value) -> Option<f64> {
    v.as_float()
        .or_else(|| v.as_integer().map(|i| i as f64))
        .filter(|v| v.is_finite())
}

/// The value of a style option while the program runs.
pub fn read(c: &Config, key: &str) -> Option<toml::Value> {
    use toml::Value::{Boolean, Float, Integer, String as Text};
    Some(match key {
        "style_decorations" => Boolean(c.style_decorations),
        "border_width" => Float(c.border_width.into()),
        "workspace_padding" => Float(c.padding.into()),
        "padding_border" => Boolean(c.padding_border),
        "tab_sizing" => Text(
            match c.tab_sizing {
                TabSizing::FitText => "fit_text",
                TabSizing::EqualWidth => "equal_width",
            }
            .into(),
        ),
        "tab_width_ch" => Integer(c.tab_width_ch.into()),
        "corner_radius" => Integer(c.corner_radius.into()),
        "pin_window_controls" => Boolean(c.pin_window_controls),
        "sidebar_width" => Float(c.project_tree_width.into()),
        "panel_elevation" => Float(c.panel_elevation.into()),
        "scrollbar_behavior" => Text(c.scrollbar_mode.clone()),
        "scrollbar_width" => Float(c.scrollbar_width.into()),
        "pdf_bar" => Text(c.pdf_bar.clone()),
        "window_controls_side" => Text(c.window_controls_side.clone()),
        "theme" => Text(c.theme.clone()),
        "theme_mode" => Text(c.theme_mode.clone()),
        "theme_dark" => Text(c.theme_dark.clone()),
        "theme_light" => Text(c.theme_light.clone()),
        "icon_style" => Text(c.icon_style.clone()),
        "interface_font" => Text(c.interface_font.clone()),
        "window_controls_style" => Text(c.window_controls_style.clone()),
        _ => return None,
    })
}

/// Keeps a style option, limiting the values that come from files edited by hand.
pub fn write(c: &mut Config, key: &str, v: &toml::Value) {
    let f = |lo: f64, hi: f64| num(v).map(|n| n.clamp(lo, hi) as f32);
    match key {
        "style_decorations" => c.style_decorations = v.as_bool().unwrap_or(c.style_decorations),
        "border_width" => c.border_width = f(0.5, 2.5).unwrap_or(c.border_width),
        "workspace_padding" => c.padding = f(0., 48.).unwrap_or(c.padding),
        "padding_border" => c.padding_border = v.as_bool().unwrap_or(c.padding_border),
        "tab_sizing" => match v.as_str() {
            Some("fit_text") => c.tab_sizing = TabSizing::FitText,
            Some("equal_width") => c.tab_sizing = TabSizing::EqualWidth,
            _ => {}
        },
        "tab_width_ch" => c.tab_width_ch = f(8., 48.).map_or(c.tab_width_ch, |n| n as u16),
        "corner_radius" => c.corner_radius = f(0., 16.).map_or(c.corner_radius, |n| n as u8),
        "pin_window_controls" => {
            c.pin_window_controls = v.as_bool().unwrap_or(c.pin_window_controls)
        }
        "sidebar_width" => c.project_tree_width = f(160., 560.).unwrap_or(c.project_tree_width),
        "panel_elevation" => c.panel_elevation = f(0., 1.).unwrap_or(c.panel_elevation),
        "scrollbar_behavior" => {
            if let Some(mode @ ("always" | "hover" | "hidden")) = v.as_str() {
                c.scrollbar_mode = mode.into();
            }
        }
        "scrollbar_width" => c.scrollbar_width = f(2., 24.).unwrap_or(c.scrollbar_width),
        "pdf_bar" => {
            if let Some(side @ ("bottom" | "top")) = v.as_str() {
                c.pdf_bar = side.into();
            }
        }
        "window_controls_side" => {
            if let Some(side @ ("left" | "right")) = v.as_str() {
                c.window_controls_side = side.into();
            }
        }
        // An unknown name of a theme, an icon set or a font falls back where it is used.
        "theme" => set_text(&mut c.theme, v),
        "theme_mode" => set_text(&mut c.theme_mode, v),
        "theme_dark" => set_text(&mut c.theme_dark, v),
        "theme_light" => set_text(&mut c.theme_light, v),
        "icon_style" => set_text(&mut c.icon_style, v),
        "interface_font" => set_text(&mut c.interface_font, v),
        "window_controls_style" => set_text(&mut c.window_controls_style, v),
        _ => {}
    }
}

fn set_text(target: &mut String, v: &toml::Value) {
    if let Some(text) = v.as_str() {
        *target = text.to_owned();
    }
}

fn table(pairs: &[(&str, toml::Value)]) -> toml::Table {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), v.clone()))
        .collect()
}

/// What a button is for; the styles paint each kind in their own way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonKind {
    /// The icons of the bar, of the status line and of the tree.
    Icon,
    /// Actions in text, such as `Cancel` or `Refresh`.
    Secondary,
    /// The main action of a window: `Save`, `Send`, `Confirm`.
    Primary,
}

/// The small square controls of the tabs, of the panels and of the tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Marker {
    Minus,
    Plus,
    Close,
}

/// How a line of a list (menu item, option) writes its text. The indicator uses the font
/// of the name, and the column stays aligned to the cells.
pub struct RowLook {
    pub text: Color32,
    /// The distance from the column of the indicator to the left edge of the line.
    pub inset: f32,
    /// The text of the indicator (`[x]`, `[ ]`, `*`), empty for none.
    pub mark: &'static str,
    pub mark_color: Color32,
    /// The text whose width the column of the indicator reserves, so that the names align
    /// with or without it.
    pub column: &'static str,
}

/// The icons of the project tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IconStyle {
    /// Drawings of one of the sets of `ui/icons.rs`.
    Drawn(Set),
    /// Short terminal labels (`tex`, `bib`, `[+]`).
    Ascii,
    /// A Unicode character.
    Symbols,
}

/// Rounded boxes around the tree, the editor, the PDF, the conversation and the problems,
/// separated by `gap` over the background.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PaneFrame {
    pub gap: f32,
    pub radius: f32,
    /// Inside the editor and the PDF.
    pub fill: Color32,
    /// Inside the tool windows: project, problems, assistant.
    pub panel: Color32,
    pub stroke: egui::Stroke,
}

pub trait UiStyle: Send + Sync {
    /// How the pieces around the panes are painted. The terminal has none of them.
    fn skin(&self) -> &'static Package {
        Package::tui()
    }
    /// The interface of a terminal: words instead of icons (`NORMAL`, `[COMPILE]`, `12:4`)
    /// and a menu and lines of text, instead of the bars around the panes.
    fn is_terminal(&self) -> bool {
        false
    }
    /// The themes made for the style, dark and light, and whether it opens with the
    /// light one.
    fn themes(&self) -> ([&'static str; 2], bool);
    /// The options the settings show and `styles/<id>.toml` keeps.
    fn schema(&self) -> &'static [StyleParamSpec];
    /// The values applied on activation: the factory ones of the list and the fixed ones
    /// of all the other style options, so that a style never inherits the look of
    /// another.
    fn defaults(&self) -> toml::Table;
    /// The rounding of buttons and fields.
    fn button_radius(&self, c: &Config) -> u8;
    /// The part of the egui visuals that belongs to the style: radii, shadows, outlines.
    /// Runs after the colors of the theme.
    fn visuals(&self, style: &mut egui::Style, p: Palette, c: &Config);
    #[allow(clippy::too_many_arguments)]
    fn paint_button(
        &self,
        painter: &Painter,
        rect: Rect,
        p: Palette,
        c: &Config,
        kind: ButtonKind,
        hovered: bool,
        selected: bool,
    );
    /// The color of the name on a button of `kind`.
    fn button_text(&self, p: Palette, kind: ButtonKind) -> Color32 {
        let _ = kind;
        p.accent
    }
    /// The name of the button as the style writes it (`[Save]` or `Save`).
    fn button_label(&self, label: &str) -> String;
    /// How much wider a button is than its name.
    fn button_margin(&self) -> f32 {
        14.
    }
    /// A clickable label of the status line, such as the one of the working mode.
    fn badge(&self, ui: &mut Ui, c: &Config, text: &str) -> Response;
    /// The editing mode, at the beginning of the status line.
    fn mode_block(&self, ui: &mut Ui, c: &Config, text: &str) -> Response {
        self.badge(ui, c, text)
    }
    /// A yes or no control with a name. True when clicked.
    fn toggle(&self, ui: &mut Ui, p: Palette, label: &str, value: bool) -> bool;
    /// A section of the settings, with a title.
    fn section(&self, ui: &mut Ui, c: &Config, title: &str, body: &mut dyn FnMut(&mut Ui));
    /// The frame of the centered windows (settings, Git, sheets, questions).
    fn modal_frame(&self, style: &egui::Style, p: Palette) -> egui::Frame;
    /// The frame of the menus that open.
    fn popup_frame(&self, style: &egui::Style, p: Palette) -> egui::Frame;
    /// The height of every line of the interface (menu, tabs, tree, status line, buttons,
    /// lists, settings), taken only from the font of the interface.
    fn row_height(&self, c: &Config) -> f32;
    /// The colors of the text and the column of the indicator of a line. `selected` marks
    /// the current value of a menu; `check` is the state of a yes or no item
    /// (`Some(None)` for one of three values).
    fn row_look(
        &self,
        p: Palette,
        highlighted: bool,
        selected: bool,
        check: Option<Option<bool>>,
    ) -> RowLook;
    /// The background and the drawn indicators of a line.
    fn paint_row(
        &self,
        painter: &Painter,
        rect: Rect,
        p: Palette,
        highlighted: bool,
        selected: bool,
        check: Option<Option<bool>>,
    );
    /// The space between the items of the status line.
    fn status_gap(&self) -> f32 {
        4.
    }
    /// The extra width of the icon buttons around the symbol.
    fn icon_padding(&self) -> f32 {
        0.
    }
    /// The icons of the tree with `icon_style = "match"`.
    fn icon_style(&self) -> IconStyle;
    /// Whether the buttons of the window stay in sight instead of appearing with the
    /// pointer.
    fn pinned_window_controls(&self, _c: &Config) -> bool {
        false
    }
    /// The font of the interface when nobody chose one: the name of a family and the
    /// built-in one that replaces it.
    fn default_ui_font(&self) -> (&'static str, egui::FontFamily);
    fn symbol(&self, gui: &'static str, terminal: &'static str) -> &'static str {
        if self.is_terminal() { terminal } else { gui }
    }
    /// Fills the strip behind the tabs (`behind`) and draws the edges; `active` is the
    /// rectangle of the open tab, if one is in sight.
    fn paint_tab_track(
        &self,
        painter: &Painter,
        behind: egui::layers::ShapeIdx,
        rect: Rect,
        p: Palette,
        active: Option<Rect>,
        outer_radius: u8,
    );
    /// Fills a tab behind the name (`behind`) and draws the edges.
    #[allow(clippy::too_many_arguments)]
    fn paint_tab(
        &self,
        painter: &Painter,
        behind: egui::layers::ShapeIdx,
        rect: Rect,
        p: Palette,
        active: bool,
        hovered: bool,
    );
    /// Full contrast for the open tab, weaker for the others.
    fn tab_text(&self, p: Palette, active: bool) -> Color32 {
        if active { p.fg } else { p.muted }
    }
    fn paint_marker(&self, painter: &Painter, rect: Rect, p: Palette, kind: Marker, hovered: bool);
    /// The help button beside an option (`[?]` or a symbol).
    fn paint_info(&self, painter: &Painter, rect: Rect, p: Palette, hovered: bool);
    /// The highlight, the guides and the arrow of a line of the tree; gives back the
    /// distance from `rect.left()` to the center of the icon.
    #[allow(clippy::too_many_arguments)]
    fn paint_tree_row(
        &self,
        painter: &Painter,
        rect: Rect,
        p: Palette,
        depth: usize,
        folder: Option<bool>,
        highlighted: bool,
    ) -> f32;
    fn tab_height(&self, c: &Config) -> f32 {
        self.row_height(c)
    }
    /// What is behind the panels.
    fn window_fill(&self, p: Palette) -> Color32 {
        p.bg
    }
    /// The background of a line of the settings under the pointer.
    fn setting_row_hover(&self, _p: Palette) -> Option<Color32> {
        None
    }
    /// Panels with a frame over the background of the window; `None` leaves them from
    /// edge to edge, with dividers.
    fn pane_frame(&self, _c: &Config, _p: Palette) -> Option<PaneFrame> {
        None
    }
    /// The buttons of the window in the `auto` mode: `dots`, `mac`, `symbols` or `own`,
    /// which the skin draws.
    fn window_controls(&self) -> &'static str;
}

/// Removes a pair of brackets around: `[Save]` -> `Save`.
pub fn unbracket(text: &str) -> &str {
    text.strip_prefix('[')
        .and_then(|t| t.strip_suffix(']'))
        .unwrap_or(text)
}

/// A style with a name: the painter of a built-in one and, if it came from a file of the
/// user, its icons and textures.
pub struct Style {
    id: String,
    /// The style that paints, or `skinned`. It may be one that is not installed, and then
    /// Code paints.
    base: String,
    painter: &'static dyn UiStyle,
    icons: Option<PathBuf>,
    assets: Option<PathBuf>,
    /// Of an installed package, which has it, or why it cannot be used and Code is seen.
    package: Option<Result<&'static Package, String>>,
    /// It was chosen and is not installed.
    is_missing: bool,
}

impl std::ops::Deref for Style {
    type Target = dyn UiStyle;
    fn deref(&self) -> &Self::Target {
        self.painter
    }
}

impl Style {
    pub fn id(&self) -> &str {
        &self.id
    }
    pub fn package(&self) -> Option<&'static Package> {
        self.package.as_ref()?.as_ref().ok().copied()
    }
    pub fn is_package(&self) -> bool {
        self.package.is_some()
    }
    /// Why it is seen as Code.
    pub fn problem(&self) -> Option<&str> {
        if self.is_missing {
            return Some(tr("it is not installed"));
        }
        let problem = self.package.as_ref()?.as_ref().err();
        problem.map(String::as_str)
    }
    /// Paints the button with `button.png` when the style brings one.
    #[allow(clippy::too_many_arguments)]
    pub fn paint_button(
        &self,
        painter: &Painter,
        rect: Rect,
        p: Palette,
        c: &Config,
        kind: ButtonKind,
        hovered: bool,
        selected: bool,
    ) {
        let file = self.assets.as_ref().map(|dir| dir.join("button.png"));
        let Some(texture) = file.and_then(|path| texture(painter.ctx(), &path)) else {
            let style = self.painter;
            return style.paint_button(painter, rect, p, c, kind, hovered, selected);
        };
        nine_slice(painter, rect, &texture, Color32::WHITE);
        if hovered || selected {
            let radius = self.button_radius(c);
            painter.rect_filled(rect, radius, p.accent.gamma_multiply(0.2));
        }
    }
}

/// The built-in painters, in the order Settings lists them.
fn painters() -> &'static [(&'static str, &'static dyn UiStyle)] {
    type Painter = (&'static str, &'static dyn UiStyle);
    static ALL: std::sync::LazyLock<Vec<Painter>> = std::sync::LazyLock::new(|| {
        let code: &'static Graphic = Box::leak(Box::new(Graphic(Package::code())));
        vec![(TUI, &Tui), (CODE, code)]
    });
    &ALL
}

/// The colors of the status line. The accent fills it only in the themes made for the style:
/// with another theme the line is as neutral as the panels.
pub fn status_palette(c: &Config) -> Palette {
    let p = crate::theme::palette(c);
    let (own, _) = active(c).themes();
    match own.contains(&crate::theme::shown(c)) && c.accent_color.is_none() {
        true => p,
        false => Palette {
            accent: p.frame,
            ..p
        },
    }
}

/// TUI and the styles that open with the menu in sight keep that choice apart.
pub fn menu_mode(c: &Config) -> &str {
    let style = active(c);
    match style.skin().look().place.menu {
        _ if style.is_terminal() => &c.tui_menu_bar_mode,
        Menu::Fixed => "always",
        Menu::Shown => &c.blocks_menu_bar_mode,
        Menu::Chosen => &c.menu_bar_mode,
    }
}

/// Whether the menu cannot be hidden.
pub fn is_menu_fixed(c: &Config) -> bool {
    let style = active(c);
    !style.is_terminal() && style.skin().look().place.menu == Menu::Fixed
}

pub fn set_menu_mode(c: &mut Config, mode: &str) {
    let style = active(c);
    match style.skin().look().place.menu {
        _ if style.is_terminal() => c.tui_menu_bar_mode = mode.into(),
        Menu::Shown => c.blocks_menu_bar_mode = mode.into(),
        _ => c.menu_bar_mode = mode.into(),
    }
}

/// The painter of a built-in style, or Code.
fn painter(id: &str) -> (&'static str, &'static dyn UiStyle) {
    let all = painters();
    *all.iter()
        .find(|(known, _)| *known == id)
        .unwrap_or(&all[1])
}

/// The table of a style of the program or of a package.
pub fn look(id: &str) -> Option<&'static Look> {
    let find = |all: &[Arc<Style>]| {
        let style = all.iter().find(|style| style.id == id && style.base == id);
        style.filter(|style| !style.is_terminal()).cloned()
    };
    Some(with_all(find)?.skin().look())
}

fn builtin() -> Vec<Arc<Style>> {
    let make = |&(id, painter): &(&'static str, &'static dyn UiStyle)| {
        Arc::new(Style {
            id: id.to_owned(),
            base: id.to_owned(),
            painter,
            icons: None,
            assets: None,
            package: None,
            is_missing: false,
        })
    };
    let styles = painters().iter().map(make);
    #[cfg(any(test, feature = "testing"))]
    let styles = styles.chain(of_repository().iter().cloned());
    styles.collect()
}

/// The tests see the packages of `styles/` as if they were installed, except in a process
/// that asks for the program as people get it.
#[cfg(any(test, feature = "testing"))]
fn of_repository() -> &'static [Arc<Style>] {
    static ALL: std::sync::LazyLock<Vec<Arc<Style>>> = std::sync::LazyLock::new(|| {
        if std::env::var_os("TEXTERM_ONLY_BUILTIN_STYLES").is_some() {
            return vec![];
        }
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../styles");
        let styles = packages(Path::new(root));
        offer(&styles);
        styles
    });
    &ALL
}

/// The content of `styles/<id>.toml`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct StyleFile {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_style: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icons_dir: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assets_dir: Option<String>,
    #[serde(flatten)]
    pub params: toml::Table,
}

static STYLES: RwLock<Vec<Arc<Style>>> = RwLock::new(Vec::new());

pub fn dir() -> PathBuf {
    crate::files::folders::config_dir().join("styles")
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 48
        && !name.starts_with(['_', ' '])
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | ' '))
        && !name.eq_ignore_ascii_case(SKINNED)
        && painters()
            .iter()
            .map(|(id, _)| id)
            .chain(MOVED.iter().map(|(id, _)| id))
            .all(|id| !name.eq_ignore_ascii_case(id))
}

/// Resolves a folder relative to the style; an absolute path stays as it is.
fn resolve(root: &Path, dir: &Option<String>) -> Option<PathBuf> {
    dir.as_ref()
        .filter(|d| !d.trim().is_empty())
        .map(|d| root.join(d))
}

fn read_file(root: &Path, id: &str) -> Option<StyleFile> {
    toml::from_str(&fs::read_to_string(root.join(format!("{id}.toml"))).ok()?).ok()
}

/// The packages of the folder of the styles: each has a folder with its own name.
fn packages(root: &Path) -> Vec<Arc<Style>> {
    let entries = fs::read_dir(root).into_iter().flatten().flatten();
    let mut packages: Vec<_> = entries
        .filter_map(|entry| {
            let id = entry.file_name().into_string().ok()?;
            let folder = entry.path();
            if !package::is_valid_id(&id) || !folder.join("style.toml").is_file() {
                return None;
            }
            let package = Package::open(&folder).and_then(|package| {
                let is_own = package.look().id == id;
                is_own
                    .then(|| &*Box::leak(Box::new(package)))
                    .ok_or_else(|| tr("The folder of a style has the name of the style").to_owned())
            });
            let style = match &package {
                Ok(package) => (
                    package.look().id,
                    &*Box::leak(Box::new(Graphic(package))) as &dyn UiStyle,
                ),
                Err(_) => painter(CODE),
            };
            Some(Arc::new(Style {
                id,
                base: style.0.to_owned(),
                painter: style.1,
                icons: None,
                assets: None,
                package: Some(package),
                is_missing: false,
            }))
        })
        .collect();
    packages.sort_by(|a, b| a.id.cmp(&b.id));
    packages
}

fn scan(root: &Path) -> Vec<Arc<Style>> {
    let mut styles = builtin();
    // A package takes the place of a style of the program with its name.
    for package in packages(root) {
        match styles.iter_mut().find(|style| style.id == package.id) {
            Some(style) => *style = package,
            None => styles.push(package),
        }
    }
    let Ok(entries) = fs::read_dir(root) else {
        return styles;
    };
    let mut custom: Vec<_> = entries
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            if path.extension()? != "toml" {
                return None;
            }
            let name = path.file_stem()?.to_str()?.to_owned();
            // Beside a package, the file has the options the person chose for it.
            if !valid_name(&name) || styles.iter().any(|style| style.id == name) {
                return None;
            }
            let file = read_file(root, &name)?;
            let base = file.base_style.as_deref().unwrap_or(MODERN);
            // The options of a package that was removed.
            if base == name {
                return None;
            }
            let own = if base == SKINNED { MODERN } else { base };
            let own = styles.iter().find(|style| style.id == own);
            Some(Arc::new(Style {
                id: name,
                base: base.to_owned(),
                painter: own.map_or(painter(CODE).1, |style| style.painter),
                icons: resolve(root, &file.icons_dir),
                assets: resolve(root, &file.assets_dir),
                package: None,
                is_missing: false,
            }))
        })
        .collect();
    custom.sort_by(|a, b| a.id.cmp(&b.id));
    styles.extend(custom);
    styles
}

/// Reads the styles of the person from the disk. Call it at the start and after saving
/// one, never on each frame.
pub fn refresh() {
    let styles = scan(&dir());
    offer(&styles);
    *STYLES.write().unwrap() = styles;
}

/// Lists the themes and the fonts of the packages with the others.
fn offer(styles: &[Arc<Style>]) {
    let packages = || styles.iter().filter_map(|style| style.package());
    let themes = packages().flat_map(|package| package.themes.iter().cloned());
    crate::theme::set_packages(themes.collect());
    let fonts = packages().flat_map(|package| package.fonts.iter());
    crate::ui::fonts::set_packages(
        fonts
            .map(|(name, bytes)| (name.as_str(), &**bytes))
            .collect(),
    );
}

/// The icons and the font that each of the styles of `MOVED` took with it.
const MOVED_WITH: [(&str, &str, &str); 4] = [
    ("orchard", "tiles", ""),
    ("studio", "drafting", ""),
    ("blocks", "pixels", "Pixelify Sans"),
    ("doll", "stickers", "Nunito"),
];

/// The packages that have what the person chose when it was still in the program.
fn wanted(c: &Config) -> Vec<&'static str> {
    let style = active(c);
    let base = if style.base == SKINNED {
        MODERN
    } else {
        &style.base
    };
    let theme = crate::theme::current(c);
    let has_theme = crate::theme::find(theme).is_some();
    let has_icons = icon_set(&c.icon_style).is_some();
    let wants = |id: &str, themes: &[&str]| {
        let with = MOVED_WITH.iter().find(|(known, ..)| *known == id);
        [style.id(), base].contains(&id)
            || !has_theme && themes.contains(&theme)
            || with.is_some_and(|(_, icons, font)| {
                !has_icons && c.icon_style == *icons
                    || c.interface_font == *font && !font.is_empty() && !fonts::is_here(font)
            })
    };
    let is_here = |id: &str| with_all(|all| all.iter().any(|style| style.id == id));
    let moved = MOVED.iter().filter(|(id, _)| !is_here(id));
    let wanted = moved.filter(|(id, themes)| wants(id, themes));
    wanted.map(|(id, _)| *id).collect()
}

/// Why what was chosen is seen as Code, for a message to the person.
pub fn problem(c: &Config) -> Option<String> {
    use crate::i18n::message;
    let wanted = wanted(c);
    if !wanted.is_empty() {
        let files: Vec<_> = wanted.iter().map(|id| format!("{id}.zip")).collect();
        let text = tr(
            "Part of the look you chose is now a package, and Code is in its place. Download {files} from {address} and import it in Settings, Appearance. Your choice is kept.",
        );
        let text = message(text, "files", &files.join(", "));
        return Some(message(&text, "address", PACKAGES));
    }
    let style = active(c);
    let text = tr("The style {name} cannot be used, and Code is in its place: {why}");
    let text = message(text, "name", style.id());
    Some(message(&text, "why", style.problem()?))
}

/// The set of icons that a package calls `name`.
pub fn icon_set(name: &str) -> Option<Set> {
    let mut sets = icon_sets().into_iter();
    let (_, pack) = sets.find(|(_, pack)| pack.name == name)?;
    Some(Set::Own(pack))
}

/// The icons of each package, with the name of its style.
pub fn icon_sets() -> Vec<(&'static str, &'static Pack)> {
    let of = |style: &Arc<Style>| {
        let look = style.package()?.look();
        match look.icons {
            Set::Own(pack) => Some((look.name, pack)),
            _ => None,
        }
    };
    with_all(|all| all.iter().filter_map(of).collect())
}

/// The built-in ones and, if `refresh` already ran, the ones of the user.
fn with_all<T>(look: impl Fn(&[Arc<Style>]) -> T) -> T {
    let styles = STYLES.read().unwrap();
    if styles.is_empty() {
        look(&builtin())
    } else {
        look(&styles)
    }
}

pub fn names() -> Vec<String> {
    with_all(|all| all.iter().map(|s| s.id.clone()).collect())
}

pub fn active(c: &Config) -> Arc<Style> {
    named(&c.ui_style)
}

/// The style called `id`. One that is not here is seen as Code, and keeps its name.
pub fn named(id: &str) -> Arc<Style> {
    let known = with_all(|all| all.iter().find(|style| style.id == id).cloned());
    known.unwrap_or_else(|| {
        Arc::new(Style {
            id: id.to_owned(),
            base: CODE.to_owned(),
            painter: painter(CODE).1,
            icons: None,
            assets: None,
            package: None,
            is_missing: true,
        })
    })
}

fn field_caret(cursor: Color32, fill: Color32) -> Color32 {
    let luminance = |color: Color32| {
        let rgb = egui::Rgba::from(color.to_opaque());
        0.2126 * rgb.r() + 0.7152 * rgb.g() + 0.0722 * rgb.b()
    };
    let bg = luminance(fill) + 0.05;
    let fg = luminance(cursor) + 0.05;
    if fg.max(bg) >= 3. * fg.min(bg) {
        cursor.to_opaque()
    } else if bg * bg > 0.05 * 1.05 {
        Color32::BLACK
    } else {
        Color32::WHITE
    }
}

/// Applies to egui the colors of the theme, the font and the style of the interface.
pub fn apply(ctx: &egui::Context, c: &Config, font: egui::FontFamily) {
    let p = crate::theme::palette(c);
    let ui_style = active(c);
    if let IconStyle::Drawn(set) = crate::ui::file_icons::resolve(c) {
        crate::ui::icons::choose(ctx, set, p.accent);
    } else if let IconStyle::Drawn(set) = ui_style.icon_style() {
        crate::ui::icons::choose(ctx, set, p.accent);
    }
    let strong = (!ui_style.is_terminal()).then(|| {
        let title = crate::ui::fonts::strong(ctx, c.ui_font_size * 15. / 13.);
        [title, crate::ui::fonts::medium(ctx, c.ui_font_size)]
    });
    ctx.all_styles_mut(|style| {
        let v = &mut style.visuals;
        v.dark_mode = p.bg.r() < 128;
        v.override_text_color = Some(p.fg);
        v.window_corner_radius = c.corner_radius.into();
        v.menu_corner_radius = c.corner_radius.into();
        v.window_fill = p.surface;
        v.panel_fill = p.bg;
        v.extreme_bg_color = p.bg;
        v.faint_bg_color = p.line;
        v.selection.bg_fill = p.selection;
        v.selection.stroke.color = p.accent;
        v.window_stroke = egui::Stroke::new(c.border_width, p.border);
        v.error_fg_color = p.error;
        v.warn_fg_color = p.warning;
        for w in [
            &mut v.widgets.noninteractive,
            &mut v.widgets.inactive,
            &mut v.widgets.hovered,
            &mut v.widgets.active,
            &mut v.widgets.open,
        ] {
            w.corner_radius = c.corner_radius.into();
            w.bg_fill = p.surface;
            w.weak_bg_fill = p.surface;
            w.fg_stroke.color = p.fg;
            w.bg_stroke = v.window_stroke;
        }
        v.hyperlink_color = p.accent;
        for w in [
            &mut v.widgets.inactive,
            &mut v.widgets.hovered,
            &mut v.widgets.active,
        ] {
            w.bg_fill = p.border.to_opaque();
            w.bg_stroke = egui::Stroke::new(c.border_width.max(1.), p.muted.to_opaque());
        }
        v.widgets.hovered.bg_fill = p.selection.to_opaque();
        v.widgets.active.bg_fill = p.selection.to_opaque();
        v.widgets.open.weak_bg_fill = p.selection;
        v.widgets.hovered.weak_bg_fill = p.selection;
        v.widgets.active.weak_bg_fill = p.selection;
        style.spacing.window_margin = egui::Margin::same(c.padding as i8);
        for f in style.text_styles.values_mut() {
            *f = egui::FontId::new(c.ui_font_size, font.clone())
        }
        // Code keeps its columns in every style.
        let code = egui::FontId::monospace(c.ui_font_size);
        style.text_styles.insert(egui::TextStyle::Monospace, code);
        // The terminal has a single letter; the graphical interface uses weight and size.
        if let Some([title, button]) = &strong {
            let small = egui::FontId::new(c.ui_font_size * 12. / 13., font.clone());
            let styles = &mut style.text_styles;
            styles.insert(egui::TextStyle::Heading, title.clone());
            styles.insert(egui::TextStyle::Button, button.clone());
            styles.insert(egui::TextStyle::Small, small);
        }
        // Radii, shadows and outlines belong to the style of the interface.
        ui_style.visuals(style, p, c);
        let v = &mut style.visuals;
        v.text_cursor.stroke = egui::Stroke::new(2., field_caret(p.cursor, v.extreme_bg_color));
        v.text_cursor.blink = false;
    });
}

/// What each style wears besides its shape: its colours, icons and letters. They are
/// ordinary options of `config.toml`, and `styles/<id>.toml` remembers them for when the
/// person comes back to the style.
const CLOTHES: [&str; 7] = [
    "theme",
    "theme_mode",
    "theme_dark",
    "theme_light",
    "icon_style",
    "interface_font",
    "window_controls_style",
];

/// The clothes of a style that was never changed.
fn first_clothes(style: &Style) -> toml::Table {
    let ([dark, light], is_light) = style.themes();
    let text = |value: &str| toml::Value::String(value.into());
    table(&[
        ("theme", text(if is_light { light } else { dark })),
        ("theme_mode", text("single")),
        ("theme_dark", text(dark)),
        ("theme_light", text(light)),
        ("icon_style", text("match")),
        ("interface_font", text("")),
        ("window_controls_style", text("auto")),
    ])
}

/// The options of the active style and its clothes, as `styles/<id>.toml` keeps them.
pub fn params(c: &Config) -> toml::Table {
    let style = active(c);
    let shape = style.schema().iter().map(|spec| spec.key);
    shape
        .chain(CLOTHES)
        .filter_map(|key| Some((key.to_owned(), read(c, key)?)))
        .collect()
}

/// Applies the active style: its fixed values and then the saved options. With `migrate`,
/// a style of the program without a file keeps the current values of its options; those of
/// a package may be the ones of Code, which was in its place.
pub fn load(c: &mut Config, migrate: bool) {
    load_in(&dir(), c, migrate)
}

/// The options kept for a style: the draft of the settings, or the file.
fn saved_params(root: &Path, c: &Config, id: &str) -> Option<toml::Table> {
    let draft = c.style_drafts.get(id).cloned();
    draft.or_else(|| read_file(root, id).map(|file| file.params))
}

fn load_in(root: &Path, c: &mut Config, migrate: bool) {
    let style = active(c);
    let is_code = style.problem().is_some();
    let saved = saved_params(root, c, if is_code { CODE } else { style.id() });
    let migrate = migrate && !is_code && !style.is_package();
    let schema = style.schema();
    for (key, value) in style.defaults() {
        let option = schema.iter().any(|spec| spec.key == key);
        match saved.as_ref().and_then(|t| t.get(&key)) {
            Some(value) if option => write(c, &key, value),
            _ if option && saved.is_none() && migrate => {}
            _ => write(c, &key, &value),
        }
    }
}

/// The settings went from the style `old` to `c.ui_style`: keeps what the old one had on
/// until they are saved, and dresses the new one as it was left, or as it was made.
pub fn switch(c: &mut Config, old: &str) {
    switch_in(&dir(), c, old)
}

fn switch_in(root: &Path, c: &mut Config, old: &str) {
    let mut previous = c.clone();
    previous.ui_style = old.to_owned();
    let left = active(&previous);
    // What is on is of Code, and not of the style that is not here.
    if left.problem().is_none() {
        c.style_drafts
            .insert(left.id().to_owned(), params(&previous));
    }
    load_in(root, c, false);
    let style = active(c);
    let saved = saved_params(root, c, style.id()).unwrap_or_default();
    for (key, first) in first_clothes(&style) {
        write(c, &key, saved.get(&key).unwrap_or(&first));
    }
}

/// Writes the options of all the styles the draft went through, and clears the drafts.
pub fn commit(c: &mut Config) -> io::Result<()> {
    commit_in(&dir(), c)
}

fn commit_in(root: &Path, c: &mut Config) -> io::Result<()> {
    let active_id = active(c).id().to_owned();
    let mut pending = std::mem::take(&mut c.style_drafts);
    pending.insert(active_id, params(c));
    for (id, options) in pending {
        // What is on now is of Code, and not of the style that could not be used.
        let style = named(&id);
        if style.problem().is_some() {
            continue;
        }
        let mut file = read_file(root, &id).unwrap_or_default();
        if style.is_package() {
            // Without its package, the file is not one more style.
            file.base_style = Some(id.clone());
        }
        if file.params == options && root.join(format!("{id}.toml")).exists() {
            continue;
        }
        file.params = options;
        write_style(root, &id, &file)?;
    }
    Ok(())
}

fn write_style(root: &Path, id: &str, file: &StyleFile) -> io::Result<()> {
    let text = toml::to_string_pretty(file).map_err(io::Error::other)?;
    crate::files::write_data_file(&root.join(format!("{id}.toml")), |f| {
        io::Write::write_all(f, text.as_bytes())
    })
}

/// Saves the options of the active style as a new named style, on the same base.
pub fn save_as(name: &str, c: &Config) -> io::Result<()> {
    save_in(&dir(), name, c)?;
    refresh();
    Ok(())
}

fn save_in(root: &Path, name: &str, c: &Config) -> io::Result<()> {
    let name = name.trim();
    if !valid_name(name) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("invalid style name: {name}"),
        ));
    }
    let style = active(c);
    let current = read_file(root, style.id()).unwrap_or_default();
    let file = StyleFile {
        base_style: Some(style.base.clone()),
        icons_dir: current.icons_dir,
        assets_dir: current.assets_dir,
        params: params(c),
    };
    fs::create_dir_all(root)?;
    write_style(root, name, &file)
}

/// Writes a guide in Markdown and a commented template to create a style, also with the
/// help of an AI.
pub fn export_spec() -> io::Result<PathBuf> {
    export_in(&dir())
}

fn describe(spec: &StyleParamSpec) -> String {
    match spec.kind {
        ParamKind::Slider { min, max, integer } if integer => {
            format!("integer {min}..={max}")
        }
        ParamKind::Slider { min, max, .. } => format!("number {min}..={max}"),
        ParamKind::Toggle => "true | false".into(),
        ParamKind::Select(options) => options
            .iter()
            .map(|o| format!("\"{o}\""))
            .collect::<Vec<_>>()
            .join(" | "),
    }
}

fn export_in(root: &Path) -> io::Result<PathBuf> {
    let mut md = String::from(
        "# texterm style specification\n\n\
         A style changes the structure of the interface (geometry, framing, buttons, \
         icons). Its colors come from the theme in use: `themes.toml` or a Zed theme in \
         `themes/`. Each built-in style opens with a dark and a light theme of its own.\n\n\
         Save a style as `styles/<name>.toml` next to this file. Names use letters, \
         digits, `-`, `_` and spaces, may not start with `_`, and may not be the \
         name of a built-in style or `skinned`. Pick it in Settings -> Appearance -> Interface style.\n\n\
         ## Top-level keys\n\n\
         - `base_style`: `\"tui\"` (terminal look), `\"code\"` (panes and icon bars), the id of an \
         installed package, or `\"skinned\"` (the package `modern_gui` plus your assets).\n\
         - `icons_dir` (optional): folder of SVG icons, relative to this folder. Window control \
         icons: `pin.svg`, `minimize.svg`, `maximize.svg`, `close.svg`. Missing icons fall \
         back to the built-in glyphs.\n\
         - `assets_dir` (optional): folder of PNG textures, relative to this folder. \
         `button.png` is drawn as a 9-slice: each edge keeps one third of the image.\n\n",
    );
    let mut template = String::from(
        "# texterm style template. Copy to styles/<name>.toml and edit.\n\
         # Colors come from themes; this file only shapes the interface.\n\n\
         base_style = \"code\" # tui | code | skinned | the id of a package\n\
         # icons_dir = \"my-style/icons\"   # explorer.svg, git.svg, ai.svg, settings.svg\n\
         # assets_dir = \"my-style/assets\" # button.png (9-slice)\n\n",
    );
    for (base, style) in [painter(TUI), painter(CODE)] {
        md.push_str(&format!("## Options when `base_style = \"{base}\"`\n\n"));
        md.push_str("| key | values | default |\n|---|---|---|\n");
        let defaults = style.defaults();
        template.push_str(&format!("# Options for base_style = \"{base}\"\n"));
        for spec in style.schema() {
            let default = defaults
                .get(spec.key)
                .map(ToString::to_string)
                .unwrap_or_default();
            let mut values = describe(spec);
            if let Some((key, value)) = spec.when {
                values.push_str(&format!(" (used when `{key} = \"{value}\"`)"));
            }
            md.push_str(&format!("| `{}` | {values} | {default} |\n", spec.key));
            let line = format!("{} = {default}", spec.key);
            if base == CODE {
                template.push_str(&format!("{line:<32} # {values}\n"));
            } else {
                template.push_str(&format!("# {line:<30} # {values}\n"));
            }
        }
        md.push('\n');
        template.push('\n');
    }
    fs::create_dir_all(root)?;
    let guide = root.join("STYLE_SPEC.md");
    for (path, text) in [(&guide, md), (&root.join("_template.toml"), template)] {
        crate::files::write_data_file(path, |f| io::Write::write_all(f, text.as_bytes()))?;
    }
    Ok(guide)
}

/// Draws `<icons>/<name>.svg` of the active style once and keeps the texture.
pub fn icon(ctx: &egui::Context, c: &Config, name: &str, size: f32) -> Option<egui::TextureHandle> {
    let folder = active(c).icons.clone()?;
    let px = (size * ctx.pixels_per_point()).round().max(1.) as u32;
    let id = egui::Id::new(("style_icon", &folder, name, px));
    if let Some(cached) = ctx.data(|d| d.get_temp::<Option<egui::TextureHandle>>(id)) {
        return cached;
    }
    let texture = fs::read(folder.join(format!("{name}.svg")))
        .ok()
        .and_then(|bytes| rasterize(&bytes, px, true))
        .map(|image| ctx.load_texture(format!("icon_{name}"), image, Default::default()));
    ctx.data_mut(|d| d.insert_temp(id, texture.clone()));
    texture
}

/// Reads a drawing that may be of a stranger: what it asks from the disk is not there.
fn drawing(svg: &[u8]) -> Option<resvg::usvg::Tree> {
    use resvg::usvg;
    let options = usvg::Options {
        image_href_resolver: usvg::ImageHrefResolver {
            resolve_string: Box::new(|_, _| None),
            ..Default::default()
        },
        ..Default::default()
    };
    usvg::Tree::from_data(svg, &options).ok()
}

/// The larger side of a drawing, in its own points.
pub(super) fn svg_side(svg: &str) -> Option<f32> {
    let size = drawing(svg.as_bytes())?.size();
    Some(size.width().max(size.height()))
}

/// Draws an SVG with its larger side in `px`. `is_square` keeps the empty part of the
/// smaller side, for an icon that goes in a square place.
pub(super) fn rasterize(svg: &[u8], px: u32, is_square: bool) -> Option<egui::ColorImage> {
    use resvg::tiny_skia;
    let tree = drawing(svg)?;
    let size = tree.size();
    let scale = px as f32 / size.width().max(size.height()).max(1.);
    let side = |length: f32| match is_square {
        true => px,
        false => ((length * scale).ceil() as u32).clamp(1, px),
    };
    let (width, height) = (side(size.width()), side(size.height()));
    let mut pixmap = tiny_skia::Pixmap::new(width, height)?;
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    Some(egui::ColorImage::from_rgba_premultiplied(
        [width as usize, height as usize],
        pixmap.data(),
    ))
}

/// Loads the texture of a PNG once for each path and keeps it, also when it fails.
fn texture(ctx: &egui::Context, path: &Path) -> Option<egui::TextureHandle> {
    let id = egui::Id::new(("style_texture", path));
    if let Some(cached) = ctx.data(|d| d.get_temp::<Option<egui::TextureHandle>>(id)) {
        return cached;
    }
    let texture = image::open(path).ok().map(|image| {
        let image = image.into_rgba8();
        let size = [image.width() as usize, image.height() as usize];
        ctx.load_texture(
            path.to_string_lossy(),
            egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw()),
            egui::TextureOptions::LINEAR,
        )
    });
    ctx.data_mut(|d| d.insert_temp(id, texture.clone()));
    texture
}

/// The nine pairs of rectangles of an image in nine parts, whose edges take a third of
/// it.
fn nine_slice_parts(rect: Rect, image: egui::Vec2) -> Vec<(Rect, Rect)> {
    let edge = (image / 3.).min(egui::Vec2::splat(rect.height().min(rect.width()) / 2.));
    let xs = [
        rect.left(),
        rect.left() + edge.x,
        rect.right() - edge.x,
        rect.right(),
    ];
    let ys = [
        rect.top(),
        rect.top() + edge.y,
        rect.bottom() - edge.y,
        rect.bottom(),
    ];
    let uv = [0., 1. / 3., 2. / 3., 1.];
    let mut parts = Vec::with_capacity(9);
    for row in 0..3 {
        for col in 0..3 {
            let target = Rect::from_min_max(
                egui::pos2(xs[col], ys[row]),
                egui::pos2(xs[col + 1], ys[row + 1]),
            );
            let source = Rect::from_min_max(
                egui::pos2(uv[col], uv[row]),
                egui::pos2(uv[col + 1], uv[row + 1]),
            );
            parts.push((target, source));
        }
    }
    parts
}

fn nine_slice(painter: &Painter, rect: Rect, texture: &egui::TextureHandle, tint: Color32) {
    for (target, source) in nine_slice_parts(rect, texture.size_vec2()) {
        if target.is_positive() {
            painter.image(texture.id(), target, source, tint);
        }
    }
}

/// The inner outline of one pixel that the built-in styles use.
fn outline(painter: &Painter, rect: Rect, radius: u8, color: Color32) {
    painter.rect_stroke(rect, radius, (1., color), StrokeKind::Inside);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The program as people get it, with no package installed, in a process of its own.
    #[test]
    fn who_used_a_moved_style_gets_it_back() {
        let program = std::env::current_exe().unwrap();
        let output = std::process::Command::new(program)
            .args(["--exact", "ui::styles::tests::an_upgrade", "--ignored"])
            .env("TEXTERM_ONLY_BUILTIN_STYLES", "1")
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&output.stdout);
        let is_good = output.status.success() && said.contains("1 passed");
        assert!(is_good, "{said}{}", String::from_utf8_lossy(&output.stderr));
    }

    #[test]
    #[ignore = "in a process that `who_used_a_moved_style_gets_it_back` opens"]
    fn an_upgrade() {
        if std::env::var_os("TEXTERM_ONLY_BUILTIN_STYLES").is_none() {
            return;
        }
        let zips = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../styles");
        refresh();
        assert_eq!(names(), [TUI, CODE]);
        for (id, [dark, light]) in MOVED {
            let zip = format!("{id}.zip");
            let used = |theme: &str| Config {
                ui_style: id.into(),
                theme: theme.into(),
                ..Default::default()
            };
            // Only one of the things of the style, in another one.
            let mut parts = vec![Config {
                ui_style: TUI.into(),
                theme: dark.into(),
                ..Default::default()
            }];
            for (_, icons, font) in MOVED_WITH.iter().filter(|(known, ..)| *known == id) {
                parts.push(Config {
                    icon_style: (*icons).into(),
                    ..Default::default()
                });
                parts.push(Config {
                    interface_font: (*font).into(),
                    ..Default::default()
                });
            }
            parts.retain(|c| *c != Config::default());
            // A style the person made from it.
            let mine = format!("from_{id}");
            fs::create_dir_all(dir()).unwrap();
            let file = format!("base_style = \"{id}\"\ncorner_radius = 3\n");
            fs::write(dir().join(format!("{mine}.toml")), file).unwrap();
            // What the person chose in it, as the last version wrote it.
            let own = "corner_radius = 5\n";
            fs::write(dir().join(format!("{id}.toml")), own).unwrap();
            refresh();
            parts.push(Config {
                ui_style: mine.clone(),
                ..Default::default()
            });

            for (theme, code) in [(dark, "Code Dark"), (light, "Code Light")] {
                let mut c = used(theme);
                load(&mut c, true);
                assert_eq!((c.ui_style.as_str(), c.theme.as_str()), (id, theme));
                assert_eq!(active(&c).skin().look().id, CODE, "{id}");
                assert_eq!(crate::theme::shown(&c), code);
                assert!(problem(&c).unwrap().contains(&zip), "{id}");
                // Saving the settings does not lose the choice.
                commit(&mut c).unwrap();
                assert_eq!((c.ui_style.as_str(), c.theme.as_str()), (id, theme));
                let kept = fs::read_to_string(dir().join(format!("{id}.toml"))).unwrap();
                assert_eq!(kept, own);
            }
            for c in &parts {
                assert!(problem(c).is_some_and(|why| why.contains(&zip)), "{id}");
            }

            package::install::Incoming::open(&zips.join(&zip))
                .and_then(|incoming| incoming.install())
                .unwrap();
            for theme in [dark, light] {
                let mut c = used(theme);
                load(&mut c, true);
                assert_eq!(problem(&c), None);
                assert_eq!(active(&c).skin().look().id, id);
                assert_eq!(crate::theme::shown(&c), theme);
                assert_eq!(c.corner_radius, 5);
            }
            for c in &parts {
                assert_eq!(problem(c), None, "{id}");
            }
            assert_eq!(named(&mine).skin().look().id, id);
        }
    }

    #[test]
    fn styles_load_custom_files_and_render_icons() {
        let root = tempfile::tempdir().unwrap();
        let c = Config {
            ui_style: MODERN.into(),
            corner_radius: 9,
            ..Default::default()
        };
        assert!(save_in(root.path(), "tui", &c).is_err());
        assert!(save_in(root.path(), "../escape", &c).is_err());
        assert!(save_in(root.path(), "_template", &c).is_err());
        save_in(root.path(), "Mine", &c).unwrap();
        export_in(root.path()).unwrap();
        assert!(root.path().join("STYLE_SPEC.md").is_file());
        let styles = scan(root.path());
        assert_eq!(
            styles.iter().map(|s| s.id()).collect::<Vec<_>>(),
            [
                TUI, CODE, "blocks", "doll", MODERN, "orchard", "studio", "Mine"
            ]
        );
        assert_eq!(styles[7].base, MODERN);
        let saved = read_file(root.path(), "Mine").unwrap();
        assert_eq!(saved.base_style.as_deref(), Some(MODERN));
        assert_eq!(saved.params["corner_radius"].as_integer(), Some(9));
        // The exported template is read as a style.
        let template: StyleFile =
            toml::from_str(&fs::read_to_string(root.path().join("_template.toml")).unwrap())
                .unwrap();
        assert_eq!(template.params["pin_window_controls"].as_bool(), Some(true));
        assert_eq!(Tui.button_radius(&c), 0);
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"><rect width="8" height="8" fill="red"/></svg>"#;
        let image = rasterize(svg, 16, true).unwrap();
        assert_eq!(image.size, [16, 16]);
        assert_eq!(image.pixels[0], Color32::RED);
        let parts = nine_slice_parts(
            Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(90., 30.)),
            egui::vec2(12., 12.),
        );
        assert_eq!(parts.len(), 9);
        assert_eq!(parts[4].0.min, egui::pos2(4., 4.));
        assert_eq!(parts[8].1.max, egui::pos2(1., 1.));
    }

    #[test]
    fn a_package_is_installed_by_its_folder() {
        let root = tempfile::tempdir().unwrap();
        let write = |path: &str, text: &str| {
            let path = root.path().join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        };
        write("mine/style.toml", "format = 1\nid = \"mine\"");
        write("mine/look.toml", "[measures]\nbar = 60");
        // The options of a package are beside it, and are not one more style.
        write("mine.toml", "corner_radius = 2");
        write("child.toml", "base_style = \"mine\"");
        write("old/style.toml", "format = 99\nid = \"old\"");
        write("other/style.toml", "format = 1\nid = \"another\"");
        write("empty/readme.txt", "");
        let styles = scan(root.path());
        let find = |id: &str| styles.iter().find(|style| style.id == id).unwrap();
        let count = styles.iter().filter(|style| style.id == "mine").count();
        assert_eq!((count, find("mine").skin().look().bar), (1, 60.));
        assert_eq!(find("child").skin().look().bar, 60.);
        // A broken one stays in the list, looks like Code and says why.
        for id in ["old", "other"] {
            assert!(find(id).problem().is_some(), "{id}");
            assert_eq!(find(id).skin().look().id, "code");
        }
        assert!(styles.iter().all(|style| style.id != "empty"));
    }

    /// Doll opens all pink; what the person changes in it is there when they come back,
    /// and nothing of it goes to the other styles.
    #[test]
    fn each_style_remembers_its_clothes() {
        let root = tempfile::tempdir().unwrap();
        let mut c = Config {
            ui_style: MODERN.into(),
            theme: "Nord".into(),
            theme_dark: "Nord".into(),
            ..Default::default()
        };
        let go = |c: &mut Config, to: &str| {
            let old = std::mem::replace(&mut c.ui_style, to.into());
            switch_in(root.path(), c, &old);
        };
        let icons = |c: &Config| crate::ui::file_icons::resolve(c);
        let drawn = |set| IconStyle::Drawn(set);
        use crate::ui::icons::Set;
        go(&mut c, "doll");
        assert_eq!((c.theme.as_str(), c.corner_radius), ("Doll Day", 16));
        assert_eq!(icons(&c), drawn(icon_set("stickers").unwrap()));
        (c.theme, c.icon_style) = ("Dracula".into(), "pixels".into());
        go(&mut c, "blocks");
        assert_eq!(c.theme, "Blocks Night");
        assert_eq!(icons(&c), drawn(icon_set("pixels").unwrap()));
        go(&mut c, MODERN);
        assert_eq!((c.theme.as_str(), icons(&c)), ("Nord", drawn(Set::Lines)));
        // The same after saving and opening the program again.
        commit_in(root.path(), &mut c).unwrap();
        assert!(c.style_drafts.is_empty());
        go(&mut c, "doll");
        assert_eq!(
            (c.theme.as_str(), icons(&c)),
            ("Dracula", drawn(icon_set("pixels").unwrap()))
        );
        go(&mut c, "orchard");
        assert_eq!(c.window_controls_side, "left");
        go(&mut c, TUI);
        assert_eq!(c.window_controls_side, "right");
        // A theme written by hand in config.toml is not undone by the file of the style.
        c.theme = "One Light".into();
        load_in(root.path(), &mut c, true);
        assert_eq!(c.theme, "One Light");
    }

    #[test]
    fn every_skin_draws_every_piece_in_every_theme() {
        use graphic::{Bar, Brush, Touch};
        let ctx = egui::Context::default();
        let rect = Rect::from_min_size(egui::pos2(3.5, 7.), egui::vec2(240., 41.));
        let ids = [CODE, MODERN, "orchard", "studio", "blocks", "doll"];
        let styles = ids.map(named);
        assert!(styles.iter().all(|style| style.problem().is_none()));
        for (name, p) in crate::theme::all() {
            for style in &styles {
                let skin = style.skin();
                let look = skin.look();
                for theme in look.themes {
                    assert!(crate::theme::find(theme).is_some(), "{theme}");
                }
                let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                    let painter = ui.painter();
                    let b = Brush { painter, p };
                    painter.add(skin.window(&ctx, p, rect, rect, p.frame));
                    skin.scene(b, rect);
                    for bar in [Bar::Top, Bar::Left, Bar::Status] {
                        skin.bar(b, rect, bar);
                    }
                    skin.head(b, rect);
                    painter.add(skin.pane_fill(&ctx, p, rect, 8.into(), p.panel, true));
                    skin.pane(b, rect, 8.);
                    skin.track(b, rect);
                    skin.knob(b, rect);
                    skin.field(b, rect, true);
                    skin.row(b, rect, true);
                    skin.tree_row(b, rect);
                    skin.switch(b, rect, 0.5);
                    skin.slider(b, rect, 80., true);
                    skin.name(b, rect, Touch::Hover);
                    for touch in [Touch::Rest, Touch::Hover, Touch::On] {
                        skin.nav(b, rect, touch);
                        skin.tool(b, rect, touch);
                        skin.side_tool(b, rect, touch);
                        for kind in [ButtonKind::Primary, ButtonKind::Secondary] {
                            skin.button(b, rect, kind, touch, 6.);
                        }
                        painter.add(skin.tab(&ctx, rect, p, touch));
                    }
                    for index in 0..4 {
                        skin.window_button(b, rect, index, 0.5, 1.);
                    }
                });
                output.textures_delta.clear();
                assert!(output.shapes.len() > 20, "{} in {name}", look.id);
            }
        }
    }

    #[test]
    fn layout_regression_global_tabs_and_menu() {
        let root = tempfile::tempdir().unwrap();
        let mut c = Config {
            tab_sizing: TabSizing::EqualWidth,
            tab_width_ch: 31,
            ..Default::default()
        };
        for &(id, _) in painters() {
            let old = std::mem::replace(&mut c.ui_style, id.into());
            switch_in(root.path(), &mut c, &old);
            assert_eq!(
                (c.tab_sizing, c.tab_width_ch),
                (TabSizing::EqualWidth, 31),
                "{id}"
            );
            if id == TUI {
                assert_eq!(menu_mode(&c), "always");
            }
        }
    }

    #[test]
    fn rendering_decorations_are_saved_per_style() {
        let root = tempfile::tempdir().unwrap();
        let mut c = Config::default();
        for id in ["studio", "orchard", "blocks", "doll"] {
            c.ui_style = id.into();
            load_in(root.path(), &mut c, false);
            assert_eq!(read(&c, "style_decorations"), Some(true.into()));
            write(&mut c, "style_decorations", &false.into());
            commit_in(root.path(), &mut c).unwrap();
        }
        for id in ["studio", "orchard", "blocks", "doll"] {
            c.ui_style = id.into();
            write(&mut c, "style_decorations", &true.into());
            load_in(root.path(), &mut c, false);
            assert_eq!(read(&c, "style_decorations"), Some(false.into()));
        }
    }

    #[test]
    fn each_style_keeps_its_own_options() {
        let root = tempfile::tempdir().unwrap();
        let mut c = Config {
            ui_style: TUI.into(),
            border_width: 2.,
            padding: 20.,
            corner_radius: 7,
            ..Default::default()
        };
        // A new installation does not have the styles/ folder, and changing the style
        // still has to save.
        commit_in(&root.path().join("fresh").join("styles"), &mut c.clone()).unwrap();
        assert!(root.path().join("fresh/styles/tui.toml").is_file());
        // The first time without style files keeps the values the person already had.
        load_in(root.path(), &mut c, true);
        assert_eq!((c.border_width, c.padding, c.corner_radius), (2., 20., 0));
        commit_in(root.path(), &mut c).unwrap();
        // Changing to Modern applies its values, and not the border of the TUI.
        c.style_drafts.insert(TUI.into(), params(&c));
        c.ui_style = MODERN.into();
        load_in(root.path(), &mut c, false);
        assert_eq!((c.border_width, c.padding, c.corner_radius), (1., 0., 10));
        assert!(c.pin_window_controls);
        c.corner_radius = 7;
        c.pin_window_controls = false;
        commit_in(root.path(), &mut c).unwrap();
        assert!(c.style_drafts.is_empty());
        // Going back to the TUI gives back the border and the gap saved in it.
        c.ui_style = TUI.into();
        load_in(root.path(), &mut c, false);
        assert_eq!((c.border_width, c.padding, c.corner_radius), (2., 20., 0));
        assert!(!c.pin_window_controls);
        c.ui_style = MODERN.into();
        load_in(root.path(), &mut c, false);
        assert_eq!((c.corner_radius, c.pin_window_controls), (7, false));
        // Values edited by hand are limited or ignored.
        fs::write(
            root.path().join("tui.toml"),
            "border_width = 9\ntab_sizing = \"x\"",
        )
        .unwrap();
        c.ui_style = TUI.into();
        load_in(root.path(), &mut c, false);
        assert_eq!(c.border_width, 2.5);
        assert_eq!(c.tab_sizing, TabSizing::FitText);
    }
}

#[test]
fn completion_menu_is_visible_in_local_and_shared_buffers() {
    use crate::editor::{
        autocomplete::Completion,
        buffer::{BufferKind, DocumentBuffer},
    };
    for style in ["tui", "modern_gui", "blocks", "code"] {
        for shared in [false, true] {
            let ctx = egui::Context::default();
            let c = crate::config::Config {
                ui_style: style.into(),
                ..Default::default()
            };
            apply(&ctx, &c, egui::FontFamily::Monospace);
            let mut b = DocumentBuffer::new(None, BufferKind::Document, "ç ã é 😀\r\n\\begin{doc}");
            if shared {
                b.seed_shared_text("secondary").unwrap();
            }
            b.move_to(b.len(), false);
            let menu = Completion::detect(&b, &Default::default()).unwrap();
            let render = || {
                ctx.run_ui(Default::default(), |_| {
                    menu.show(
                        &ctx,
                        egui::pos2(40., 40.),
                        crate::theme::palette(&c),
                        |_, _, _| {},
                    );
                })
            };
            render().textures_delta.clear();
            let mut out = render();
            out.textures_delta.clear();
            assert!(out.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()=="document" && s.clip_rect.intersects(egui::Rect::from_min_size(t.pos,t.galley.size())))));
            menu.accept(&mut b, 4, 0, &mut None);
            assert_eq!(
                b.rope().to_string(),
                "ç ã é 😀\r\n\\begin{document}\r\n\r\n\\end{document}"
            );
        }
    }
}
