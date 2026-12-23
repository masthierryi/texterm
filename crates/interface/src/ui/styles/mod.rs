//! Structural look of the interface. Themes only carry colors; everything about
//! geometry, panel framing, tab shapes, buttons, toggles, badges, cards and icons
//! lives here. Each style declares its own options (`schema`), saved per style in
//! the application config directory under styles/<id>.toml and mirrored into Config at runtime.
use crate::{
    config::{Config, TabSizing},
    i18n::Strings,
    theme::Palette,
};
use egui::{Color32, Painter, Rect, Response, StrokeKind, Ui};
use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::{Arc, RwLock},
};

pub mod backdrop;
pub mod modern_gui;
pub mod tui;

pub use modern_gui::Modern;
pub use tui::Tui;

pub const TUI: &str = "tui";
pub const MODERN: &str = "modern_gui";
pub const SKINNED: &str = "skinned";
/// Pre-rename id of the Modern GUI style.
const LEGACY_MODERN: &str = "modern";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PanelLayout {
    #[default]
    DockedGrid,
    FloatingCards,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Geometry {
    pub layout: PanelLayout,
    pub button_radius: u8,
    pub card_gap: f32,
}

/// The kind of control Settings renders for a style option.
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
    /// Shown only while another option holds the given value.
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

pub const TUI_SCHEMA: &[StyleParamSpec] = &[
    slider("border_width", 0.5, 2.5, false),
    slider("workspace_padding", 0., 48., false),
    toggle("padding_border"),
    select("toolbar_buttons", &["ascii", "minimal"]),
    TAB_SIZING,
    TAB_WIDTH,
];

pub const MODERN_SCHEMA: &[StyleParamSpec] = &[
    slider("corner_radius", 0., 12., true),
    toggle("pin_window_controls"),
    slider("sidebar_width", 160., 560., false),
    slider("panel_elevation", 0., 1., false),
    TAB_SIZING,
    TAB_WIDTH,
    select("scrollbar_behavior", &["always", "hover", "hidden"]),
    slider("scrollbar_width", 2., 24., false),
];

pub fn param_label<'a>(s: &'a Strings, key: &str) -> &'a str {
    match key {
        "border_width" => &s.border,
        "workspace_padding" => &s.padding,
        "padding_border" => &s.padding_border,
        "toolbar_buttons" => &s.tool_style,
        "tab_sizing" => &s.tab_sizing,
        "tab_width_ch" => &s.equal_width_ch,
        "corner_radius" => &s.rounding,
        "pin_window_controls" => &s.pin_window_controls,
        "sidebar_width" => &s.sidebar_width,
        "panel_elevation" => &s.panel_elevation,
        "scrollbar_behavior" => &s.scrollbar,
        "scrollbar_width" => &s.scroll_width,
        _ => "",
    }
}

pub fn option_label<'a>(s: &'a Strings, value: &'a str) -> &'a str {
    match value {
        "ascii" => &s.tool_ascii,
        "minimal" => &s.tool_minimal,
        "fit_text" => &s.fit_text,
        "equal_width" => &s.equal_width,
        "always" => &s.always,
        "hover" => &s.hover,
        "hidden" => &s.hidden,
        other => other,
    }
}

fn num(v: &toml::Value) -> Option<f64> {
    v.as_float()
        .or_else(|| v.as_integer().map(|i| i as f64))
        .filter(|v| v.is_finite())
}

/// The runtime value of a style option.
pub fn read(c: &Config, key: &str) -> Option<toml::Value> {
    use toml::Value::{Boolean, Float, Integer, String as Text};
    Some(match key {
        "border_width" => Float(c.border_width.into()),
        "workspace_padding" => Float(c.padding.into()),
        "padding_border" => Boolean(c.padding_border),
        "toolbar_buttons" => Text(
            match c.toolbar_style.as_str() {
                "ascii" => "ascii",
                "filled" => "filled",
                _ => "minimal",
            }
            .into(),
        ),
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
        _ => return None,
    })
}

/// Stores a style option, clamping values that come from hand-edited files.
pub fn write(c: &mut Config, key: &str, v: &toml::Value) {
    let f = |lo: f64, hi: f64| num(v).map(|n| n.clamp(lo, hi) as f32);
    match key {
        "border_width" => c.border_width = f(0.5, 2.5).unwrap_or(c.border_width),
        "workspace_padding" => c.padding = f(0., 48.).unwrap_or(c.padding),
        "padding_border" => c.padding_border = v.as_bool().unwrap_or(c.padding_border),
        "toolbar_buttons" => {
            c.toolbar_style = match v.as_str() {
                Some("ascii") => "ascii",
                Some("filled") => "filled",
                Some("minimal") => "contour",
                _ => return,
            }
            .into()
        }
        "tab_sizing" => match v.as_str() {
            Some("fit_text") => c.tab_sizing = TabSizing::FitText,
            Some("equal_width") => c.tab_sizing = TabSizing::EqualWidth,
            _ => {}
        },
        "tab_width_ch" => c.tab_width_ch = f(8., 48.).map_or(c.tab_width_ch, |n| n as u16),
        "corner_radius" => c.corner_radius = f(0., 12.).map_or(c.corner_radius, |n| n as u8),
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
        _ => {}
    }
}

fn table(pairs: &[(&str, toml::Value)]) -> toml::Table {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), v.clone()))
        .collect()
}

/// What a button is for; styles paint each kind differently.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonKind {
    /// Toolbar, status bar and tree icons.
    Icon,
    /// Text actions such as `Cancel` or `Refresh`.
    Secondary,
    /// The main action of a dialog: `Save`, `Send`, `Confirm`.
    Primary,
}

/// The small square controls drawn inside tabs, panels and the tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Marker {
    Minus,
    Plus,
    Close,
}

/// How a list row (menu item, dropdown option) draws its text. Indicator
/// text is drawn in the label font so the column stays cell-aligned.
pub struct RowLook {
    pub text: Color32,
    /// Horizontal inset of the indicator column from the row's left edge.
    pub inset: f32,
    /// Indicator text (`[x]`, `[ ]`, `*`), empty for none.
    pub mark: &'static str,
    pub mark_color: Color32,
    /// Text whose width (in the label font) the indicator column reserves,
    /// so labels line up whether or not a row has an indicator.
    pub column: &'static str,
}

/// Icons of the project tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IconStyle {
    /// Drawn vector glyphs (documents, folders, gears).
    Vector,
    /// Short terminal badges (`tex`, `bib`, `[+]`).
    Ascii,
    /// Single Unicode symbols.
    Symbols,
}

/// Rounded containers around the Project Tree, Editor, PDF Viewer, AI chat
/// and Problems Panel, separated by `gap` over the workbench background.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PaneFrame {
    pub gap: f32,
    pub radius: f32,
    /// Inside the editor and the PDF.
    pub fill: Color32,
    /// Inside tool windows: project, problems, assistant.
    pub panel: Color32,
    pub stroke: egui::Stroke,
}

pub trait UiStyle: Send + Sync {
    fn id(&self) -> &str;
    /// `tui`, `modern_gui` or `skinned`: the painters a style builds on.
    fn base(&self) -> &str {
        self.id()
    }
    fn geometry(&self) -> Geometry;
    /// The options Settings shows and `styles/<id>.toml` stores.
    fn schema(&self) -> &'static [StyleParamSpec];
    /// Values applied on activation: schema defaults plus the fixed values of
    /// every other style-owned option, so one style never inherits another's look.
    fn defaults(&self) -> toml::Table;
    fn layout(&self) -> PanelLayout {
        self.geometry().layout
    }
    /// The user's rounding override wins over the style default.
    fn button_radius(&self, c: &Config) -> u8 {
        c.corner_radius.max(self.geometry().button_radius)
    }
    /// egui visuals that belong to the style: radii, shadows, outlines. Runs
    /// after the theme colors are set.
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
    /// Caption color on a button of `kind`.
    fn button_text(&self, p: Palette, kind: ButtonKind) -> Color32 {
        let _ = kind;
        p.accent
    }
    /// Button caption as this style spells it (`[Save]` vs `Save`).
    fn button_label(&self, label: &str) -> String;
    /// A clickable status bar badge such as the workflow.
    fn badge(&self, ui: &mut Ui, c: &Config, text: &str) -> Response;
    /// The editor mode at the far left of the status bar.
    fn mode_block(&self, ui: &mut Ui, c: &Config, text: &str) -> Response {
        self.badge(ui, c, text)
    }
    /// Separator between status bar segments.
    fn status_divider(&self, _ui: &mut Ui, _p: Palette) {}
    /// A labelled boolean control. Returns true when clicked.
    fn toggle(&self, ui: &mut Ui, p: Palette, label: &str, value: bool) -> bool;
    /// A titled Settings section.
    fn section(&self, ui: &mut Ui, c: &Config, title: &str, body: &mut dyn FnMut(&mut Ui));
    /// Frame of centered modals (Settings, Git, cheatsheets, dialogs).
    fn modal_frame(&self, style: &egui::Style, p: Palette) -> egui::Frame;
    /// Frame of dropdown popups.
    fn popup_frame(&self, style: &egui::Style, p: Palette) -> egui::Frame;
    /// Height of every interface row (menu bar, tabs, tree, status bar,
    /// buttons, dropdowns, list items, Settings rows), derived from the
    /// interface font only.
    fn row_height(&self, c: &Config) -> f32;
    /// Text colors and indicator column of a list row. `selected` marks the
    /// current value of a dropdown; `check` is the state of a boolean menu
    /// item (`Some(None)` for a three-way value).
    fn row_look(
        &self,
        p: Palette,
        highlighted: bool,
        selected: bool,
        check: Option<Option<bool>>,
    ) -> RowLook;
    /// Background and vector indicators of a list row.
    fn paint_row(
        &self,
        painter: &Painter,
        rect: Rect,
        p: Palette,
        highlighted: bool,
        selected: bool,
        check: Option<Option<bool>>,
    );
    /// Horizontal gap between status bar items.
    fn status_gap(&self) -> f32 {
        4.
    }
    /// Extra width of icon buttons around their glyph.
    fn icon_padding(&self) -> f32 {
        0.
    }
    /// Project tree icons when `icon_style = "match"`.
    fn icon_style(&self) -> IconStyle;
    /// Whether the window controls stay visible instead of fading in on hover.
    fn pinned_window_controls(&self, _c: &Config) -> bool {
        false
    }
    /// Interface font when the user picked none: a family name and the
    /// built-in family used when it is not installed.
    fn default_ui_font(&self) -> (&'static str, egui::FontFamily);
    /// Terminal vocabulary in labels: `NORMAL`, `[COMPILE]`, `12:4`.
    fn terminal_labels(&self) -> bool;
    fn symbol(&self, gui: &'static str, terminal: &'static str) -> &'static str {
        if self.terminal_labels() {
            terminal
        } else {
            gui
        }
    }
    /// Fills the tab bar track behind the tabs (`behind`) and draws its
    /// edges; `active` is the rect of the open tab, if any is visible.
    fn paint_tab_track(
        &self,
        painter: &Painter,
        behind: egui::layers::ShapeIdx,
        rect: Rect,
        p: Palette,
        active: Option<Rect>,
        outer_radius: u8,
    );
    /// Fills one tab behind its label (`behind`) and draws its edges.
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
    /// Full contrast for the open tab, muted for the rest.
    fn tab_text(&self, p: Palette, active: bool) -> Color32 {
        if active { p.fg } else { p.muted }
    }
    fn paint_marker(&self, painter: &Painter, rect: Rect, p: Palette, kind: Marker, hovered: bool);
    /// The help toggle next to a setting (`[?]` or an info glyph).
    fn paint_info(&self, painter: &Painter, rect: Rect, p: Palette, hovered: bool);
    /// Highlight, guides and chevron of a project tree row; returns the x
    /// offset from `rect.left()` where the file icon is centered.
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
    /// A main toolbar, bars of tool window buttons and a status bar around
    /// the panes, instead of a menu and rows of text buttons.
    fn has_shell(&self) -> bool {
        false
    }
    fn tab_height(&self, c: &Config) -> f32 {
        self.row_height(c)
    }
    /// What is behind the panes.
    fn window_fill(&self, p: Palette) -> Color32 {
        p.bg
    }
    /// Outline of text inputs and dropdown fields, at rest and hovered.
    fn field_stroke(&self, _p: Palette) -> Option<(egui::Stroke, egui::Stroke)> {
        None
    }
    /// Background of a Settings row under the pointer.
    fn setting_row_hover(&self, _p: Palette) -> Option<Color32> {
        None
    }
    /// Framed panes over the window fill; `None` keeps panes edge to edge
    /// with splitter lines.
    fn pane_frame(&self, _c: &Config, _p: Palette) -> Option<PaneFrame> {
        None
    }
    fn icon_dir(&self) -> Option<PathBuf> {
        None
    }
}

/// Removes one pair of surrounding brackets: `[Save]` -> `Save`.
pub fn unbracket(text: &str) -> &str {
    text.strip_prefix('[')
        .and_then(|t| t.strip_suffix(']'))
        .unwrap_or(text)
}

/// A user style saved under styles/<name>.toml in the application config directory.
pub struct Custom {
    name: String,
    base: Arc<dyn UiStyle>,
    skinned: bool,
    icons: Option<PathBuf>,
    assets: Option<PathBuf>,
}
impl UiStyle for Custom {
    fn id(&self) -> &str {
        &self.name
    }
    fn base(&self) -> &str {
        if self.skinned {
            SKINNED
        } else {
            self.base.base()
        }
    }
    fn geometry(&self) -> Geometry {
        self.base.geometry()
    }
    fn schema(&self) -> &'static [StyleParamSpec] {
        self.base.schema()
    }
    fn defaults(&self) -> toml::Table {
        self.base.defaults()
    }
    fn button_radius(&self, c: &Config) -> u8 {
        self.base.button_radius(c)
    }
    fn visuals(&self, style: &mut egui::Style, p: Palette, c: &Config) {
        self.base.visuals(style, p, c)
    }
    fn paint_button(
        &self,
        painter: &Painter,
        rect: Rect,
        p: Palette,
        c: &Config,
        kind: ButtonKind,
        hovered: bool,
        selected: bool,
    ) {
        if let Some(texture) = self
            .assets
            .as_ref()
            .and_then(|dir| texture(painter.ctx(), &dir.join("button.png")))
        {
            nine_slice(painter, rect, &texture, Color32::WHITE);
            if hovered || selected {
                let radius = self.button_radius(c);
                painter.rect_filled(rect, radius, p.accent.gamma_multiply(0.2));
            }
            return;
        }
        self.base
            .paint_button(painter, rect, p, c, kind, hovered, selected)
    }
    fn button_text(&self, p: Palette, kind: ButtonKind) -> Color32 {
        self.base.button_text(p, kind)
    }
    fn button_label(&self, label: &str) -> String {
        self.base.button_label(label)
    }
    fn badge(&self, ui: &mut Ui, c: &Config, text: &str) -> Response {
        self.base.badge(ui, c, text)
    }
    fn mode_block(&self, ui: &mut Ui, c: &Config, text: &str) -> Response {
        self.base.mode_block(ui, c, text)
    }
    fn status_divider(&self, ui: &mut Ui, p: Palette) {
        self.base.status_divider(ui, p)
    }
    fn toggle(&self, ui: &mut Ui, p: Palette, label: &str, value: bool) -> bool {
        self.base.toggle(ui, p, label, value)
    }
    fn section(&self, ui: &mut Ui, c: &Config, title: &str, body: &mut dyn FnMut(&mut Ui)) {
        self.base.section(ui, c, title, body)
    }
    fn modal_frame(&self, style: &egui::Style, p: Palette) -> egui::Frame {
        self.base.modal_frame(style, p)
    }
    fn popup_frame(&self, style: &egui::Style, p: Palette) -> egui::Frame {
        self.base.popup_frame(style, p)
    }
    fn row_height(&self, c: &Config) -> f32 {
        self.base.row_height(c)
    }
    fn row_look(
        &self,
        p: Palette,
        highlighted: bool,
        selected: bool,
        check: Option<Option<bool>>,
    ) -> RowLook {
        self.base.row_look(p, highlighted, selected, check)
    }
    fn paint_row(
        &self,
        painter: &Painter,
        rect: Rect,
        p: Palette,
        highlighted: bool,
        selected: bool,
        check: Option<Option<bool>>,
    ) {
        self.base
            .paint_row(painter, rect, p, highlighted, selected, check)
    }
    fn status_gap(&self) -> f32 {
        self.base.status_gap()
    }
    fn icon_padding(&self) -> f32 {
        self.base.icon_padding()
    }
    fn icon_style(&self) -> IconStyle {
        self.base.icon_style()
    }
    fn pinned_window_controls(&self, c: &Config) -> bool {
        self.base.pinned_window_controls(c)
    }
    fn default_ui_font(&self) -> (&'static str, egui::FontFamily) {
        self.base.default_ui_font()
    }
    fn terminal_labels(&self) -> bool {
        self.base.terminal_labels()
    }
    fn paint_tab_track(
        &self,
        painter: &Painter,
        behind: egui::layers::ShapeIdx,
        rect: Rect,
        p: Palette,
        active: Option<Rect>,
        outer_radius: u8,
    ) {
        self.base
            .paint_tab_track(painter, behind, rect, p, active, outer_radius)
    }
    fn paint_tab(
        &self,
        painter: &Painter,
        behind: egui::layers::ShapeIdx,
        rect: Rect,
        p: Palette,
        active: bool,
        hovered: bool,
    ) {
        self.base
            .paint_tab(painter, behind, rect, p, active, hovered)
    }
    fn tab_text(&self, p: Palette, active: bool) -> Color32 {
        self.base.tab_text(p, active)
    }
    fn paint_marker(&self, painter: &Painter, rect: Rect, p: Palette, kind: Marker, hovered: bool) {
        self.base.paint_marker(painter, rect, p, kind, hovered)
    }
    fn paint_info(&self, painter: &Painter, rect: Rect, p: Palette, hovered: bool) {
        self.base.paint_info(painter, rect, p, hovered)
    }
    fn paint_tree_row(
        &self,
        painter: &Painter,
        rect: Rect,
        p: Palette,
        depth: usize,
        folder: Option<bool>,
        highlighted: bool,
    ) -> f32 {
        self.base
            .paint_tree_row(painter, rect, p, depth, folder, highlighted)
    }
    fn has_shell(&self) -> bool {
        self.base.has_shell()
    }
    fn tab_height(&self, c: &Config) -> f32 {
        self.base.tab_height(c)
    }
    fn window_fill(&self, p: Palette) -> Color32 {
        self.base.window_fill(p)
    }
    fn pane_frame(&self, c: &Config, p: Palette) -> Option<PaneFrame> {
        self.base.pane_frame(c, p)
    }
    fn field_stroke(&self, p: Palette) -> Option<(egui::Stroke, egui::Stroke)> {
        self.base.field_stroke(p)
    }
    fn setting_row_hover(&self, p: Palette) -> Option<Color32> {
        self.base.setting_row_hover(p)
    }
    fn icon_dir(&self) -> Option<PathBuf> {
        self.icons.clone()
    }
}

/// Contents of `styles/<id>.toml`.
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

type Registry = Vec<Arc<dyn UiStyle>>;
static STYLES: RwLock<Option<Registry>> = RwLock::new(None);

pub fn dir() -> PathBuf {
    crate::files::folders::config_dir().join("styles")
}

fn builtin() -> Registry {
    vec![Arc::new(Tui), Arc::new(Modern)]
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 48
        && !name.starts_with(['_', ' '])
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | ' '))
        && ![TUI, MODERN, SKINNED, LEGACY_MODERN].contains(&name.to_ascii_lowercase().as_str())
}

/// Resolves a style-relative directory; absolute paths are taken as written.
fn resolve(root: &Path, dir: &Option<String>) -> Option<PathBuf> {
    dir.as_ref()
        .filter(|d| !d.trim().is_empty())
        .map(|d| root.join(d))
}

fn read_file(root: &Path, id: &str) -> Option<StyleFile> {
    toml::from_str(&fs::read_to_string(root.join(format!("{id}.toml"))).ok()?).ok()
}

fn scan(root: &Path) -> Registry {
    let mut styles = builtin();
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
            if !valid_name(&name) {
                return None;
            }
            let file = read_file(root, &name)?;
            let (base, skinned): (Arc<dyn UiStyle>, bool) = match file.base_style.as_deref() {
                Some(TUI) => (Arc::new(Tui), false),
                Some(SKINNED) => (Arc::new(Modern), true),
                _ => (Arc::new(Modern), false),
            };
            Some(Custom {
                name,
                base,
                skinned,
                icons: resolve(root, &file.icons_dir),
                assets: resolve(root, &file.assets_dir),
            })
        })
        .collect();
    custom.sort_by(|a, b| a.name.cmp(&b.name));
    styles.extend(custom.into_iter().map(|s| Arc::new(s) as Arc<dyn UiStyle>));
    styles
}

/// Reads user styles from disk. Call on startup and after saving a style, never per frame.
pub fn refresh() {
    *STYLES.write().unwrap() = Some(scan(&dir()));
}

pub fn names() -> Vec<String> {
    let styles = STYLES.read().unwrap();
    styles
        .as_ref()
        .map_or_else(builtin, Clone::clone)
        .iter()
        .map(|s| s.id().to_owned())
        .collect()
}

pub fn active(c: &Config) -> Arc<dyn UiStyle> {
    let styles = STYLES.read().unwrap();
    styles
        .as_ref()
        .and_then(|all| all.iter().find(|s| s.id() == c.ui_style).cloned())
        .unwrap_or_else(|| {
            if matches!(c.ui_style.as_str(), MODERN | LEGACY_MODERN) {
                Arc::new(Modern)
            } else {
                Arc::new(Tui)
            }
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

/// Applies the theme colors, the font and the interface style to egui.
pub fn apply(ctx: &egui::Context, c: &Config, font: egui::FontFamily) {
    let p = crate::theme::palette(c);
    let ui_style = active(c);
    let title = ui_style
        .has_shell()
        .then(|| crate::ui::fonts::strong(ctx, c.ui_font_size * 1.1));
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
        if let Some(title) = &title {
            style
                .text_styles
                .insert(egui::TextStyle::Heading, title.clone());
        }
        // Radii, shadows and outlines belong to the interface style.
        ui_style.visuals(style, p, c);
        let v = &mut style.visuals;
        v.text_cursor.stroke = egui::Stroke::new(2., field_caret(p.cursor, v.extreme_bg_color));
        v.text_cursor.blink = false;
    });
}

/// The schema values of the active style, as `styles/<id>.toml` stores them.
pub fn params(c: &Config) -> toml::Table {
    active(c)
        .schema()
        .iter()
        .filter_map(|spec| Some((spec.key.to_owned(), read(c, spec.key)?)))
        .collect()
}

/// Applies the active style: its fixed values, then the saved options. With
/// `migrate`, a style without a file keeps the current values of its options.
pub fn load(c: &mut Config, migrate: bool) {
    load_in(&dir(), c, migrate)
}

fn load_in(root: &Path, c: &mut Config, migrate: bool) {
    if c.ui_style == LEGACY_MODERN {
        c.ui_style = MODERN.into();
    }
    let style = active(c);
    let saved = c
        .style_drafts
        .get(style.id())
        .cloned()
        .or_else(|| read_file(root, style.id()).map(|f| f.params));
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

/// Settings switched the draft from style `old` to `c.ui_style`: keep the old
/// options aside until Save and show the new style's own options.
pub fn switch(c: &mut Config, old: &str) {
    let mut previous = c.clone();
    previous.ui_style = old.to_owned();
    let options = params(&previous);
    c.style_drafts
        .insert(active(&previous).id().to_owned(), options);
    load(c, false);
}

/// Writes the options of every style the draft touched, then clears the drafts.
pub fn commit(c: &mut Config) -> io::Result<()> {
    commit_in(&dir(), c)
}

fn commit_in(root: &Path, c: &mut Config) -> io::Result<()> {
    let active_id = active(c).id().to_owned();
    let mut pending = std::mem::take(&mut c.style_drafts);
    pending.insert(active_id, params(c));
    for (id, options) in pending {
        let mut file = read_file(root, &id).unwrap_or_default();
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

/// Saves the active style's options as a new named style built on the same base.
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
        base_style: Some(style.base().to_owned()),
        icons_dir: current.icons_dir,
        assets_dir: current.assets_dir,
        params: params(c),
    };
    fs::create_dir_all(root)?;
    write_style(root, name, &file)
}

/// Writes a Markdown skinning guide and a commented template for AI-assisted styling.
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
         icons). Colors belong to themes (`themes/*.toml`), never to styles.\n\n\
         Save a style as `styles/<name>.toml` next to this file. Names use letters, \
         digits, `-`, `_` and spaces, may not start with `_`, and may not be `tui`, \
         `modern_gui` or `skinned`. Pick it in Settings -> Appearance -> Interface style.\n\n\
         ## Top-level keys\n\n\
         - `base_style`: `\"tui\"` (terminal look), `\"modern_gui\"` (rounded panes and icon bars) or \
         `\"skinned\"` (Modern GUI painters plus your assets).\n\
         - `icons_dir` (optional): folder of SVG icons, relative to this folder. Window control \
         icons: `pin.svg`, `minimize.svg`, `maximize.svg`, `close.svg`. Missing icons fall \
         back to the built-in glyphs.\n\
         - `assets_dir` (optional): folder of PNG textures, relative to this folder. \
         `button.png` is drawn as a 9-slice: each edge keeps one third of the image.\n\n",
    );
    let mut template = String::from(
        "# texterm style template. Copy to styles/<name>.toml and edit.\n\
         # Colors come from themes; this file only shapes the interface.\n\n\
         base_style = \"modern_gui\" # tui | modern_gui | skinned\n\
         # icons_dir = \"my-style/icons\"   # explorer.svg, git.svg, ai.svg, settings.svg\n\
         # assets_dir = \"my-style/assets\" # button.png (9-slice)\n\n",
    );
    for (base, style) in [(TUI, &Tui as &dyn UiStyle), (MODERN, &Modern)] {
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
            if base == MODERN {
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

/// Rasterizes `<icons>/<name>.svg` of the active style once and caches the texture.
pub fn icon(ctx: &egui::Context, c: &Config, name: &str, size: f32) -> Option<egui::TextureHandle> {
    let folder = active(c).icon_dir()?;
    let px = (size * ctx.pixels_per_point()).round().max(1.) as u32;
    let id = egui::Id::new(("style_icon", &folder, name, px));
    if let Some(cached) = ctx.data(|d| d.get_temp::<Option<egui::TextureHandle>>(id)) {
        return cached;
    }
    let texture = fs::read(folder.join(format!("{name}.svg")))
        .ok()
        .and_then(|bytes| rasterize(&bytes, px))
        .map(|image| ctx.load_texture(format!("icon_{name}"), image, Default::default()));
    ctx.data_mut(|d| d.insert_temp(id, texture.clone()));
    texture
}

pub(super) fn rasterize(svg: &[u8], px: u32) -> Option<egui::ColorImage> {
    use resvg::{tiny_skia, usvg};
    let tree = usvg::Tree::from_data(svg, &usvg::Options::default()).ok()?;
    let mut pixmap = tiny_skia::Pixmap::new(px, px)?;
    let size = tree.size();
    let scale = px as f32 / size.width().max(size.height()).max(1.);
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    Some(egui::ColorImage::from_rgba_premultiplied(
        [px as usize, px as usize],
        pixmap.data(),
    ))
}

/// Loads a PNG skin texture once per path and caches it (also a failed load).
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

/// The nine target/uv rect pairs of a 9-slice whose edges keep a third of the image.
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

/// One-pixel inside outline shared by the built-in painters.
fn outline(painter: &Painter, rect: Rect, radius: u8, color: Color32) {
    painter.rect_stroke(rect, radius, (1., color), StrokeKind::Inside);
}

#[cfg(test)]
mod tests {
    use super::*;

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
            [TUI, MODERN, "Mine"]
        );
        assert_eq!(styles[2].base(), MODERN);
        let saved = read_file(root.path(), "Mine").unwrap();
        assert_eq!(saved.base_style.as_deref(), Some(MODERN));
        assert_eq!(saved.params["corner_radius"].as_integer(), Some(9));
        // The exported template parses as a style.
        let template: StyleFile =
            toml::from_str(&fs::read_to_string(root.path().join("_template.toml")).unwrap())
                .unwrap();
        assert_eq!(template.params["pin_window_controls"].as_bool(), Some(true));
        assert_eq!(Tui.button_radius(&c), 0);
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"><rect width="8" height="8" fill="red"/></svg>"#;
        let image = rasterize(svg, 16).unwrap();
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
    fn each_style_keeps_its_own_options() {
        let root = tempfile::tempdir().unwrap();
        let mut c = Config {
            ui_style: TUI.into(),
            border_width: 2.,
            padding: 20.,
            corner_radius: 7,
            ..Default::default()
        };
        // A fresh install has no styles/ folder; switching styles must still save.
        commit_in(&root.path().join("fresh").join("styles"), &mut c.clone()).unwrap();
        assert!(root.path().join("fresh/styles/tui.toml").is_file());
        // First start without style files keeps the user's existing values.
        load_in(root.path(), &mut c, true);
        assert_eq!((c.border_width, c.padding, c.corner_radius), (2., 20., 0));
        commit_in(root.path(), &mut c).unwrap();
        // Switching to Modern GUI applies its own defaults, not TUI's border.
        c.style_drafts.insert(TUI.into(), params(&c));
        c.ui_style = MODERN.into();
        load_in(root.path(), &mut c, false);
        assert_eq!((c.border_width, c.padding, c.corner_radius), (1., 0., 10));
        assert!(c.pin_window_controls);
        c.corner_radius = 7;
        c.pin_window_controls = false;
        commit_in(root.path(), &mut c).unwrap();
        assert!(c.style_drafts.is_empty());
        // The legacy id resolves to Modern GUI.
        c.ui_style = "modern".into();
        load_in(root.path(), &mut c, false);
        assert_eq!(c.ui_style, MODERN);
        // Back to TUI restores its saved border and padding.
        c.ui_style = TUI.into();
        load_in(root.path(), &mut c, false);
        assert_eq!((c.border_width, c.padding, c.corner_radius), (2., 20., 0));
        assert!(!c.pin_window_controls);
        c.ui_style = MODERN.into();
        load_in(root.path(), &mut c, false);
        assert_eq!((c.corner_radius, c.pin_window_controls), (7, false));
        // Hand-edited values are clamped or ignored.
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
    for style in ["tui", "modern_gui"] {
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
