//! The graphical styles: panes, a bar on top, icons on the sides and a status line.
//!
//! The idea: they share the layout and the measures, and differ in a `Skin`, which says
//! how each piece is made. The functions of the trait already draw Modern; another style
//! is a file that replaces the ones where it has something to say: `orchard`, `studio`,
//! `blocks` and `doll`; or a package, which is only data (`package.rs`), as Code is. `Look` is what is data and not drawing: font, measures,
//! themes and icons. Blocks and Code also arrange the window in another way, which is in
//! `app/shell`.
//!
//! Modern follows the design guide of fea. The document has the colour and the frame is
//! neutral grey; blue is selection and action; what is pressed is a pill, what is filled
//! in has a corner of 6; one full button per pane. Measures come from a grid of 4 with
//! text at 13: rows and fields 28, bar 52, tabs 40, icon 18, and grow with the text.
//!
//! The drawings of Modern, Orchard, Studio, Doll and Code are made here, with no picture.
//! Blocks uses a sheet of textures, `data/blocks.png`.
use super::{
    ButtonKind, IconStyle, MODERN, MODERN_SCHEMA, Marker, PaneFrame, RowLook, StyleParamSpec,
    UiStyle, table, unbracket,
};
use crate::{
    config::Config,
    theme::Palette,
    ui::{fonts, icons::Set},
};
use egui::{
    Color32, Painter, Rect, Response, Sense, Shape, Stroke, StrokeKind, Ui, Vec2, layers::ShapeIdx,
    pos2, vec2,
};
use toml::Value;

#[derive(Clone, Copy)]
pub struct Look {
    pub id: &'static str,
    pub name: &'static str,
    pub about: &'static str,
    /// The themes made for it, dark and light.
    pub themes: [&'static str; 2],
    /// The one of the two it opens with.
    pub is_light: bool,
    pub icons: Set,
    pub font: &'static str,
    pub radius: u8,
    /// The space between the panes.
    pub gap: f32,
    /// The height of the main bar, as all the measures below, with text at 13.
    pub bar: f32,
    /// The width of the side bars, and the side of their buttons.
    pub side: f32,
    pub tool: f32,
    /// The buttons of the main bar and the ones in the title of a pane.
    pub button: f32,
    pub title: f32,
    /// A row of a menu or a list, and one of a column of pages.
    pub row: f32,
    pub nav: f32,
    pub tab: f32,
    pub status: f32,
    /// The width of a button of the window.
    pub control: f32,
    /// The side of the PDF where its controls start.
    pub pdf_bar: &'static str,
    /// `symbols`, `mac` or `own`, when `Skin::window_button` draws them.
    pub controls: &'static str,
    pub controls_side: &'static str,
    pub place: Places,
    pub settings: Settings,
    pub detail: Detail,
    /// It has something to draw behind the panes, which the person may turn off.
    pub is_decorated: bool,
}

/// Where the parts of the program are around the panes.
#[derive(Clone, Copy)]
pub struct Places {
    /// The tools in a row at the bottom, with the state of the document around them, instead
    /// of at the left.
    pub are_tools_below: bool,
    /// The width of what is seen at the left and at the right of the panes, when the tools
    /// are below, as a share of the free one.
    pub outside: [f32; 2],
    /// The problems over the panes, as a log, instead of in a panel.
    pub do_problems_float: bool,
    /// A line under each problem of the text.
    pub are_problems_underlined: bool,
    /// The path and the actions of the open file with the tabs, instead of in the bars.
    pub is_file_with_tabs: bool,
    /// The box that finds anything also has a button with the tools.
    pub is_search_a_tool: bool,
    pub menu: Menu,
    /// The menu takes a line of its own when it does not fit in the bar.
    pub can_menu_go_below: bool,
    /// Commands with another icon in the menus, by the name they have in `keybinds.toml`.
    pub menu_icons: &'static [(&'static str, &'static str)],
    /// The bar on top, in the order of the screen.
    pub start: Slots,
    pub center: Slots,
    pub end: Slots,
}

/// The menus of the bar on top.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Menu {
    /// As the person chose for all the styles.
    Chosen,
    /// In sight from the start, with a choice of its own.
    Shown,
    /// Always there.
    Fixed,
}

/// Each slot shows the first of its items that fits.
pub type Slots = &'static [&'static [Item]];

/// What the bar on top may have. Which commands are awake is not a matter of the style.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Piece {
    /// The symbol and the menus.
    Menu,
    Project,
    Search,
    SearchBox,
    /// The name of the project as a search box, with the arrows of the open files.
    ProjectSearch,
    CompileOnSave,
    Recipe,
    /// Only the arrow of the recipe, which Stop covers.
    RecipeArrow,
    Compile,
    CompileIcon,
    Draft,
    /// Source and Fast, side by side.
    Modes,
    FastIcon,
    Chat,
    /// These three only while the tools are hidden.
    Ai,
    Pdf,
    Settings,
    Tree,
    Problems,
    /// The actions of the file, while there are no tabs.
    FileActions,
    /// A small space.
    Gap,
}

#[derive(Clone, Copy, Debug)]
pub struct Item {
    pub piece: Piece,
    /// The width of the window from which it fits, with text at 13.
    pub from: f32,
    /// The widest it may be, and 0 for any.
    pub width: f32,
    /// It leaves while the menu is in sight.
    pub yields: bool,
    /// Instead of the usual icon.
    pub icon: &'static str,
}

pub const fn item(piece: Piece, from: f32) -> Item {
    Item {
        piece,
        from,
        width: 0.,
        yields: false,
        icon: "",
    }
}
impl Item {
    pub const fn wide(self, width: f32) -> Self {
        Self { width, ..self }
    }
    pub const fn yields(self) -> Self {
        Self {
            yields: true,
            ..self
        }
    }
    pub const fn icon(self, icon: &'static str) -> Self {
        Self { icon, ..self }
    }
}

/// The window of the settings.
#[derive(Clone, Copy)]
pub struct Settings {
    /// Around a page, and around the column of the pages.
    pub margin: f32,
    pub pad: f32,
    /// The size it wants; a height of 0 follows the window.
    pub size: [f32; 2],
    pub footer: f32,
    /// What its edge takes.
    pub inset: f32,
    /// Between the names of the pages.
    pub gap: f32,
    /// The name of an option over its control, always.
    pub is_stacked: bool,
    /// A bar with the title and the search over the column and the page.
    pub has_search_bar: bool,
}

/// Small measures and choices of the pieces.
#[derive(Clone, Copy)]
pub struct Detail {
    /// The menus and the settings have an ink of their own, and not the one of the theme.
    pub has_own_ink: bool,
    /// Every row of a menu is full: the icon and the shortcut take the ink of the name.
    pub are_rows_full: bool,
    /// The frame of a window or of a menu is already whole.
    pub are_frames_whole: bool,
    /// Between the rows of a menu; 0 is a share of the row.
    pub menu_gap: f32,
    /// The letters of the numbers of a slider, in heights of a letter.
    pub number_width: f32,
    /// The rounding of a card with an explanation.
    pub card: u8,
    /// The finder: how far from the top (0 follows the window) and the air of the field.
    pub finder_top: f32,
    pub finder_air: i8,
    /// The finder has the colour of a panel and does not dim the window.
    pub is_finder_plain: bool,
    pub tab_gap: f32,
    pub are_tabs_small: bool,
    /// The dot of a tab with changes takes the place of its close button, which only
    /// appears under the pointer.
    pub is_dot_in_close: bool,
    /// In the project tree: the tools under the title, the rows together, folders without an
    /// icon, and how much the names are over the plain colour of the theme.
    pub are_tree_tools_below: bool,
    pub is_tree_tight: bool,
    pub are_folders_bare: bool,
    pub tree_veil: f32,
    pub is_tree_mark_plain: bool,
    /// The width of the assistant, and the share of the PDF.
    pub chat: f32,
    pub pdf: f32,
    /// Aged paper is a book with a binding.
    pub has_binding: bool,
}

/// Modern, which the other tables copy to say only what changes.
pub const MODERN_LOOK: Look = Look {
    id: MODERN,
    name: "Modern",
    about: "Neutral gray and thin rules; color is reserved for meaning",
    themes: ["Graphite Dark", "Graphite Light"],
    is_light: false,
    icons: Set::Lines,
    font: fonts::SCREEN,
    radius: 10,
    gap: 0.,
    bar: 52.,
    side: 48.,
    tool: 32.,
    button: 32.,
    title: 28.,
    row: 28.,
    nav: 34.,
    tab: 40.,
    status: 28.,
    control: 32.,
    pdf_bar: "bottom",
    controls: "symbols",
    controls_side: "right",
    place: PLACES,
    settings: Settings {
        margin: 24.,
        pad: 12.,
        size: [920., 0.],
        footer: 14.,
        inset: 0.,
        gap: 4.,
        is_stacked: false,
        has_search_bar: false,
    },
    detail: Detail {
        has_own_ink: false,
        are_rows_full: false,
        are_frames_whole: false,
        menu_gap: 0.,
        number_width: 3.,
        card: 8,
        finder_top: 0.,
        finder_air: 9,
        is_finder_plain: false,
        tab_gap: 3.,
        are_tabs_small: false,
        is_dot_in_close: false,
        are_tree_tools_below: false,
        is_tree_tight: false,
        are_folders_bare: false,
        tree_veil: 0.,
        is_tree_mark_plain: false,
        chat: 340.,
        pdf: 0.5,
        has_binding: false,
    },
    is_decorated: false,
};

/// The places of Modern: the menu, the project and, at the right, everything else.
pub const PLACES: Places = Places {
    are_tools_below: false,
    outside: [0.; 2],
    do_problems_float: false,
    are_problems_underlined: true,
    is_file_with_tabs: false,
    is_search_a_tool: false,
    menu: Menu::Chosen,
    can_menu_go_below: false,
    menu_icons: &[],
    start: &[
        &[item(Piece::Menu, 0.)],
        &[item(Piece::Project, 0.).yields()],
    ],
    center: &[],
    end: &[
        &[
            item(Piece::SearchBox, 1080.).wide(210.),
            item(Piece::Search, 0.),
        ],
        &[item(Piece::Gap, 1080.)],
        &[item(Piece::CompileOnSave, 560.)],
        &[item(Piece::Recipe, 980.), item(Piece::RecipeArrow, 560.)],
        &[item(Piece::Compile, 480.), item(Piece::CompileIcon, 0.)],
        &[item(Piece::Modes, 480.), item(Piece::FastIcon, 0.)],
        &[item(Piece::Gap, 0.)],
        &[item(Piece::Chat, 0.)],
        &[item(Piece::Ai, 0.)],
        &[item(Piece::Pdf, 0.)],
        &[item(Piece::Settings, 0.)],
    ],
};

/// The places of the styles whose panes float: the menu has a line of its own where it does
/// not fit, and the bar has less.
pub const FLOATING: Places = Places {
    can_menu_go_below: true,
    start: &[&[item(Piece::Menu, 0.)]],
    end: &[
        &[
            item(Piece::SearchBox, 1080.).wide(210.).yields(),
            item(Piece::Search, 660.).yields(),
        ],
        &[item(Piece::Gap, 1080.).yields()],
        &[item(Piece::CompileOnSave, 900.)],
        &[
            item(Piece::Recipe, 1150.).yields(),
            item(Piece::RecipeArrow, 560.),
        ],
        &[item(Piece::Compile, 480.), item(Piece::CompileIcon, 0.)],
        &[item(Piece::Draft, 560.)],
        &[item(Piece::Modes, 480.), item(Piece::FastIcon, 0.)],
        &[item(Piece::Gap, 0.)],
        &[item(Piece::Chat, 0.)],
        &[item(Piece::Ai, 760.)],
        &[item(Piece::Pdf, 760.)],
        &[item(Piece::Settings, 760.)],
    ],
    ..PLACES
};

pub static SKINS: std::sync::LazyLock<[&'static dyn Skin; 6]> = std::sync::LazyLock::new(|| {
    [
        &Modern,
        &super::orchard::Orchard,
        &super::studio::Studio,
        &super::blocks::Blocks,
        &super::doll::Doll,
        super::package::Package::code(),
    ]
});

/// Where to paint and with which colours.
#[derive(Clone, Copy)]
pub struct Brush<'a> {
    pub painter: &'a Painter,
    pub p: Palette,
}

/// The surfaces around the panes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bar {
    Top,
    Left,
    Status,
}

/// What a piece that is pressed is doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Touch {
    Rest,
    Hover,
    /// What it opens is open.
    On,
}

impl Touch {
    pub fn of(is_on: bool, is_hovered: bool) -> Self {
        match (is_on, is_hovered) {
            (true, _) => Self::On,
            (_, true) => Self::Hover,
            _ => Self::Rest,
        }
    }
}

struct Modern;
impl Skin for Modern {
    fn look(&self) -> &'static Look {
        &MODERN_LOOK
    }
}

/// How each piece is made. What is written here is Modern.
pub trait Skin: Sync {
    fn look(&self) -> &'static Look;

    /// The corner of buttons and fields, from the corner chosen for the interface.
    fn button_radius(&self, chosen: u8) -> u8 {
        chosen.min(6)
    }
    /// One uncovered rectangle of the window. Patterns use window coordinates so
    /// neighboring pieces meet without restarting at each pane.
    fn window(&self, _: &egui::Context, _: Palette, _: Rect, rect: Rect, fill: Color32) -> Shape {
        Shape::rect_filled(rect, 0., fill)
    }
    /// The colour of `window` at one point, for the pieces outside a round corner.
    fn window_at(&self, _: Palette, _whole: Rect, _at: egui::Pos2, fill: Color32) -> Color32 {
        fill
    }
    /// Behind the start page. The styles with space between the panes have one.
    fn scene(&self, b: Brush, rect: Rect) {
        b.painter
            .add(self.window(b.painter.ctx(), b.p, rect, rect, b.p.frame));
    }
    fn bar(&self, b: Brush, rect: Rect, bar: Bar) {
        let line = (1., b.p.border);
        match bar {
            Bar::Top => b.painter.hline(rect.x_range(), rect.bottom() - 0.5, line),
            Bar::Left => b.painter.vline(rect.right() - 0.5, rect.y_range(), line),
            Bar::Status => b.painter.hline(rect.x_range(), rect.top() + 0.5, line),
        };
    }
    /// The colour of the words in the status line.
    fn status_ink(&self, p: Palette) -> Color32 {
        p.soft
    }
    /// The strip with the title of a pane, or with the tabs.
    fn head(&self, b: Brush, rect: Rect) {
        let line = (1., b.p.border);
        b.painter.hline(rect.x_range(), rect.bottom() - 0.5, line);
    }
    fn title(&self, text: &str) -> String {
        text.to_owned()
    }
    /// The line around a pane.
    fn pane_line(&self, _: Palette) -> Stroke {
        Stroke::NONE
    }
    /// What goes over that line.
    fn pane(&self, _: Brush, _: Rect, _radius: f32) {}
    /// Inside a pane. The tool windows, and not the text nor the PDF, are `is_tool`.
    fn pane_fill(
        &self,
        _: &egui::Context,
        _: Palette,
        rect: Rect,
        corners: egui::CornerRadius,
        fill: Color32,
        _is_tool: bool,
    ) -> Shape {
        Shape::rect_filled(rect, corners, fill)
    }
    /// Behind a pane, before it is filled.
    fn pane_shadow(&self, _: Palette) -> Option<egui::Shadow> {
        None
    }

    /// A button with a name.
    fn button(&self, b: Brush, rect: Rect, kind: ButtonKind, touch: Touch, radius: f32) {
        let p = b.p;
        let is_hovered = touch == Touch::Hover;
        let fill = match kind {
            ButtonKind::Primary if is_hovered => p.accent.lerp_to_gamma(p.hot, 0.6),
            ButtonKind::Primary => p.accent,
            _ => touch_fill(p, touch),
        };
        // What is pressed and has a name is a pill.
        let radius = if radius > 0. { rect.height() / 2. } else { 0. };
        b.painter.rect_filled(rect, radius, fill);
        if kind == ButtonKind::Secondary {
            let color = if touch == Touch::On { p.soft } else { p.strong };
            b.painter
                .rect_stroke(rect, radius, (1., color), StrokeKind::Inside);
        }
    }
    fn button_text(&self, p: Palette, kind: ButtonKind) -> Color32 {
        match kind {
            ButtonKind::Primary => contrast(p.accent),
            ButtonKind::Secondary => p.fg,
            ButtonKind::Icon => p.soft,
        }
    }
    /// The square behind an icon, in the bars and in the titles.
    fn tool(&self, b: Brush, rect: Rect, touch: Touch) {
        b.painter.rect_filled(rect, 6., touch_fill(b.p, touch));
    }
    /// The colour of a line icon over it.
    fn tool_ink(&self, p: Palette, _icon: &str, touch: Touch) -> Color32 {
        if touch == Touch::Rest { p.soft } else { p.fg }
    }
    /// The size of the icon in a button of this side.
    fn tool_icon(&self, side: f32) -> f32 {
        crate::ui::icons::SIZE.min(side - 6.)
    }
    /// Behind a name of the main bar, such as the one of the project.
    fn name(&self, b: Brush, rect: Rect, touch: Touch) {
        if touch != Touch::Rest {
            self.tool(b, rect, touch);
        }
    }
    /// A page of a column of pages, and the colour of its name.
    fn nav(&self, b: Brush, rect: Rect, touch: Touch) {
        if touch == Touch::On {
            self.tree_row(b, rect.expand2(vec2(6., 0.)));
        } else {
            self.tool(b, rect, touch);
        }
    }
    fn nav_ink(&self, p: Palette, _is_on: bool) -> Color32 {
        p.fg
    }
    /// A button of a side bar.
    fn side_tool(&self, b: Brush, rect: Rect, touch: Touch) {
        self.tool(b, rect, touch);
    }
    /// The groove of options side by side, and the piece that slides in it.
    fn track(&self, b: Brush, rect: Rect) {
        let fill = if b.p.is_dark() { b.p.bg } else { b.p.raised };
        b.painter.rect_filled(rect, 6., fill);
    }
    fn knob(&self, b: Brush, rect: Rect) {
        let fill = if b.p.is_dark() { b.p.raised } else { b.p.bg };
        b.painter.rect_filled(rect.shrink(2.), 5., fill);
    }
    /// The words over the groove, `is_on` over the piece.
    fn track_ink(&self, p: Palette, is_on: bool, is_hovered: bool) -> Color32 {
        if is_on || is_hovered { p.fg } else { p.soft }
    }
    /// The words in it.
    fn field_ink(&self, p: Palette) -> Color32 {
        p.muted
    }
    /// The search box of the main bar.
    fn field(&self, b: Brush, rect: Rect, is_hovered: bool) {
        let line = if is_hovered { b.p.muted } else { b.p.border };
        b.painter
            .rect(rect, 6., b.p.bg, (1., line), StrokeKind::Inside);
    }
    fn switch_size(&self) -> Vec2 {
        vec2(28., 16.)
    }
    /// Whether it is before the name, and not at the right edge.
    fn is_switch_first(&self) -> bool {
        false
    }
    /// `on` goes from 0 to 1 while it moves. Off, it is an outline with a small dot; on,
    /// it is full.
    fn switch(&self, b: Brush, rect: Rect, on: f32) {
        let p = b.p;
        let half = rect.height() / 2.;
        b.painter
            .rect_filled(rect, half, p.accent.gamma_multiply(on));
        let line = p.muted.gamma_multiply(1. - on);
        b.painter
            .rect_stroke(rect, half, (1., line), StrokeKind::Inside);
        let ink = p.soft.lerp_to_gamma(contrast(p.accent), on);
        b.painter
            .circle_filled(knob_center(rect, on), 4. + 1.6 * on, ink);
    }

    /// A value between two others: `x` is where the knob is.
    fn slider(&self, b: Brush, track: Rect, x: f32, is_lit: bool) {
        plain_slider(b, track, x, is_lit, 5.);
    }

    /// A row of a menu or a list, `is_lit` under the pointer.
    fn row(&self, b: Brush, rect: Rect, is_lit: bool) {
        if is_lit {
            b.painter.rect_filled(rect, 6., press_fill(b.p));
        }
    }
    /// The colour of its text.
    fn row_ink(&self, p: Palette, _is_lit: bool) -> Color32 {
        p.fg
    }
    /// The chosen row of the project tree.
    fn tree_row(&self, b: Brush, rect: Rect) {
        let row = rect.shrink2(vec2(6., 0.));
        b.painter
            .rect_filled(row, 6., b.p.accent.gamma_multiply(0.24));
    }
    /// The groove behind the tabs.
    fn tab_track(&self, _: &egui::Context, rect: Rect, p: Palette) -> Shape {
        Shape::hline(rect.x_range(), rect.bottom() - 0.5, (1., p.border))
    }
    /// A tab, which goes behind its name. The line is the colour of the text: blue is
    /// selection.
    fn tab(&self, _: &egui::Context, rect: Rect, p: Palette, touch: Touch) -> Shape {
        let mut line = rect.shrink2(vec2(8., 0.));
        line.min.y = line.max.y - 2.;
        let is_on = touch == Touch::On;
        Shape::rect_filled(line, 0., if is_on { p.fg } else { Color32::TRANSPARENT })
    }
    /// A button of the window, 0 to 3: pin, minimize, maximize, close. `lit` is how much
    /// the pointer lights it, and `seen` how much it shows.
    fn window_button(&self, _: Brush, _: Rect, _index: usize, _lit: f32, _seen: f32) {}
    /// The colour of its symbol.
    fn window_ink(&self, p: Palette, _index: usize, lit: f32) -> Color32 {
        p.soft.lerp_to_gamma(p.fg, lit)
    }
    /// The frame of a window over the others, and the one of a menu.
    fn modal_frame(&self, style: &egui::Style, p: Palette) -> egui::Frame {
        window_frame(style, p.panel)
    }
    fn popup_frame(&self, style: &egui::Style, _: Palette) -> egui::Frame {
        egui::Frame::menu(style)
    }
    /// The surface under the controls of the PDF.
    fn pdf_bar(
        &self,
        _: &egui::Context,
        rect: Rect,
        corners: egui::CornerRadius,
        _: Palette,
        fill: Color32,
    ) -> Shape {
        Shape::rect_filled(rect, corners, fill)
    }
    /// Around a page of aged paper, with `has_binding`.
    fn binding(&self, _: Brush, _: Rect) {}
    /// Behind the title of a window over the others.
    fn modal_head(&self, _: Brush, _: Rect, _radius: u8) {}
    /// The field of the finder, and its chosen row; `behind` goes under the words.
    fn finder_field(&self, _: Palette) -> egui::Frame {
        egui::Frame::NONE
    }
    fn finder_row(&self, b: Brush, behind: ShapeIdx, rect: Rect) {
        b.painter
            .set(behind, Shape::rect_filled(rect, 6., press_fill(b.p)));
    }
    /// The settings: the frame, the whole surface, the column of the pages and one page.
    fn settings_frame(&self, frame: egui::Frame, _: Palette) -> egui::Frame {
        frame
    }
    fn settings(&self, _: Brush, _: Rect) {}
    fn settings_rail(&self, b: Brush, rect: Rect, corners: egui::CornerRadius) {
        b.painter.rect_filled(rect, corners, b.p.frame);
    }
    fn settings_page(&self, _: Brush, _: Rect) {}
    /// The colours of the menus and of the settings, with `has_own_ink`.
    fn menu_visuals(&self, _: &mut egui::Visuals, _: Palette) {}
    /// The name of a menu in the bar on top.
    fn menu_name(&self, button: egui::Button<'static>, _: Palette) -> egui::Button<'static> {
        button
    }
    /// The button of a list, over its fill.
    fn dropdown(&self, _: Brush, _: Rect, _is_own: bool, _is_down: bool, _is_lit: bool) {}
    /// The line between two groups of a menu.
    fn divider(&self, b: Brush, rect: Rect) {
        b.painter
            .hline(rect.x_range(), rect.center().y, (1., b.p.border));
    }
    /// With the tools below: the surface under them, and what is seen at one side of the
    /// panes.
    fn floor(&self, _: Brush, _: Rect, _alpha: u8, _is_decorated: bool) {}
    fn outside(&self, _: Brush, _: Rect, _is_right: bool) {}
    /// The errors, the warnings and the lines of the project, over the edge of the panes.
    fn gauges(&self, _: Brush, _: Rect, _warnings: usize, _errors: usize, _lines: usize) {}
    /// The egui visuals that are of the style, after the ones all of them have.
    fn visuals(&self, _: &mut egui::Style, _: Palette) {}
}

/// A line with a ring in it, full on the left.
pub fn plain_slider(b: Brush, track: Rect, x: f32, is_lit: bool, radius: f32) {
    let y = track.center().y;
    let hole = 7.;
    for (from, to, color) in [
        (track.left(), x - hole, b.p.hot),
        (x + hole, track.right(), b.p.strong),
    ] {
        if to > from {
            b.painter.hline(from..=to, y, (2., color));
        }
    }
    let knob = Rect::from_center_size(pos2(x, y), Vec2::splat(10.));
    let ring = Stroke::new(1.6, if is_lit { b.p.hot } else { b.p.fg });
    b.painter
        .rect_stroke(knob, radius, ring, StrokeKind::Inside);
}

/// What every window over the others has, in the shape that `visuals` gave.
pub fn window_frame(style: &egui::Style, fill: Color32) -> egui::Frame {
    egui::Frame::popup(style)
        .fill(fill.to_opaque())
        .inner_margin(20)
        .stroke(style.visuals.window_stroke)
        .corner_radius(style.visuals.window_corner_radius)
        .shadow(style.visuals.window_shadow)
}

/// The middle of the knob of a switch.
pub fn knob_center(rect: Rect, on: f32) -> egui::Pos2 {
    let half = rect.height() / 2.;
    let x = egui::lerp(rect.left() + half..=rect.right() - half, on);
    pos2(x, rect.center().y)
}

pub struct Graphic(pub &'static dyn Skin);

/// The measures are for text at 13 and grow with it.
pub fn unit(c: &Config, at_13: f32) -> f32 {
    (at_13 * c.ui_font_size / 13.).round()
}

/// Black or white, whichever reads better over `fill`.
pub fn contrast(fill: Color32) -> Color32 {
    let [r, g, b, _] = fill.to_array();
    let luma = 0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32;
    if luma > 150. {
        Color32::from_gray(20)
    } else {
        Color32::WHITE
    }
}

/// What is under the pointer, and what is on or open.
pub fn hover_fill(p: Palette) -> Color32 {
    p.fg.gamma_multiply(0.07)
}
pub fn press_fill(p: Palette) -> Color32 {
    p.fg.gamma_multiply(0.12)
}
pub fn touch_fill(p: Palette, touch: Touch) -> Color32 {
    match touch {
        Touch::Rest => Color32::TRANSPARENT,
        Touch::Hover => hover_fill(p),
        Touch::On => press_fill(p),
    }
}

pub fn shadow(down: i8, blur: u8, alpha: u8) -> egui::Shadow {
    egui::Shadow {
        offset: [0, down],
        blur,
        spread: 0,
        color: Color32::from_black_alpha(alpha),
    }
}

/// The mark of a chosen item, in the column that starts at `left`.
fn checkmark(b: Brush, left: egui::Pos2, color: Color32) {
    let place = Rect::from_center_size(left + vec2(16., 0.), vec2(16., 16.));
    crate::ui::icons::paint(b.painter, place, "check", 16., color);
}

/// An item of the status line that can be clicked, with no border and lit by the pointer.
fn status_item(ui: &mut Ui, c: &Config, text: &str, color: Color32) -> Response {
    let font = egui::TextStyle::Small.resolve(ui.style());
    // In a narrow bar the name is cut with an ellipsis instead of running over the next.
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width((ui.available_width() - 14.).max(0.));
    let galley = ui.painter().layout_job(job);
    let height = ui.available_height().max(galley.size().y + 4.);
    let width = (galley.size().x + 14.).min(ui.available_width().max(0.));
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    if response.hovered() {
        let radius = f32::from(super::active(c).button_radius(c));
        let fill = color.gamma_multiply(0.12);
        ui.painter()
            .rect_filled(rect.shrink2(vec2(0., 2.)), radius, fill);
    }
    ui.painter()
        .galley(rect.center() - galley.size() * 0.5, galley, color);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, text));
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

impl UiStyle for Graphic {
    fn skin(&self) -> &'static dyn Skin {
        self.0
    }
    fn schema(&self) -> &'static [StyleParamSpec] {
        match self.0.look().is_decorated {
            true => MODERN_SCHEMA,
            false => &MODERN_SCHEMA[1..],
        }
    }
    fn defaults(&self) -> toml::Table {
        let look = self.0.look();
        let text = |value: &str| Value::String(value.into());
        table(&[
            ("style_decorations", Value::Boolean(true)),
            ("corner_radius", Value::Integer(look.radius.into())),
            ("pin_window_controls", Value::Boolean(true)),
            ("window_controls_side", text(look.controls_side)),
            ("sidebar_width", Value::Float(250.)),
            ("panel_elevation", Value::Float(0.5)),
            ("scrollbar_behavior", text("hover")),
            ("scrollbar_width", Value::Float(8.)),
            ("pdf_bar", text(look.pdf_bar)),
            // Fixed: thin dividers, panes to the edge and drawn icons.
            ("border_width", Value::Float(1.)),
            ("workspace_padding", Value::Float(0.)),
            ("padding_border", Value::Boolean(false)),
        ])
    }
    fn themes(&self) -> ([&'static str; 2], bool) {
        let look = self.0.look();
        (look.themes, look.is_light)
    }
    fn button_radius(&self, c: &Config) -> u8 {
        self.0.button_radius(c.corner_radius)
    }
    fn visuals(&self, style: &mut egui::Style, p: Palette, c: &Config) {
        let radius = egui::CornerRadius::same(self.button_radius(c));
        style.spacing.interact_size.y = self.row_height(c);
        style.spacing.button_padding = vec2(10., 4.);
        style.spacing.menu_margin = egui::Margin::same(6);
        let v = &mut style.visuals;
        v.window_corner_radius = egui::CornerRadius::same(c.corner_radius.min(16));
        v.menu_corner_radius = v.window_corner_radius;
        v.window_shadow = shadow(6, 40, 110);
        v.popup_shadow = shadow(6, 24, 110);
        v.window_stroke = Stroke::new(1., p.strong);
        v.panel_fill = Color32::TRANSPARENT;
        v.window_fill = p.surface.to_opaque();
        v.extreme_bg_color = p.bg.to_opaque();
        v.slider_trailing_fill = true;
        v.weak_text_color = Some(p.soft);
        for w in [
            &mut v.widgets.noninteractive,
            &mut v.widgets.inactive,
            &mut v.widgets.hovered,
            &mut v.widgets.open,
            &mut v.widgets.active,
        ] {
            w.corner_radius = radius;
            w.bg_stroke = Stroke::NONE;
            w.expansion = 0.;
        }
        // A field is a well with an outline; the one with the focus gets the blue ring.
        v.widgets.inactive.weak_bg_fill = p.bg.to_opaque();
        v.widgets.inactive.bg_fill = p.strong;
        v.widgets.inactive.fg_stroke.color = p.fg;
        v.widgets.hovered.weak_bg_fill = p.bg.lerp_to_gamma(p.fg, 0.04).to_opaque();
        v.widgets.hovered.bg_fill = p.fg;
        v.widgets.open.weak_bg_fill = v.widgets.hovered.weak_bg_fill;
        v.widgets.inactive.bg_stroke = Stroke::new(1., p.strong);
        v.widgets.hovered.bg_stroke = Stroke::new(1., p.muted);
        v.widgets.active.bg_fill = p.hot;
        v.widgets.active.bg_stroke = Stroke::new(2., p.hot);
        v.selection.stroke = Stroke::new(2., p.hot);
        self.0.visuals(style, p);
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
        let b = Brush { painter, p };
        let touch = Touch::of(selected, hovered);
        if kind == ButtonKind::Icon {
            self.0.tool(b, rect, touch);
        } else {
            let radius = f32::from(self.button_radius(c));
            self.0.button(b, rect, kind, touch, radius);
        }
    }
    fn button_margin(&self) -> f32 {
        26.
    }
    fn button_text(&self, p: Palette, kind: ButtonKind) -> Color32 {
        self.0.button_text(p, kind)
    }
    fn button_label(&self, label: &str) -> String {
        unbracket(label).to_owned()
    }
    fn badge(&self, ui: &mut Ui, c: &Config, text: &str) -> Response {
        let ink = self.0.status_ink(super::status_palette(c));
        status_item(ui, c, &unbracket(text).replace("] [", " "), ink)
    }
    fn mode_block(&self, ui: &mut Ui, c: &Config, text: &str) -> Response {
        let ink = self.0.status_ink(super::status_palette(c));
        status_item(ui, c, text, ink)
    }
    /// The name on the left and the switch on the right edge; in a row with other things
    /// there is no edge, and the switch comes before the name.
    fn toggle(&self, ui: &mut Ui, p: Palette, label: &str, value: bool) -> bool {
        let size = self.0.switch_size();
        let font = egui::TextStyle::Body.resolve(ui.style());
        let is_inline = self.0.is_switch_first() || ui.layout().is_horizontal();
        let room = ui.available_width();
        let widest = (room - size.x - 10.).max(20.);
        let text = ui.painter().layout(label.to_owned(), font, p.fg, widest);
        let height = text.size().y.max(size.y).max(ui.spacing().interact_size.y);
        let width = if is_inline {
            text.size().x + size.x + 10.
        } else {
            room
        };
        let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
        let on = ui.ctx().animate_bool(response.id, value);
        let left = if is_inline {
            rect.left()
        } else {
            rect.right() - size.x
        };
        let place = Rect::from_min_size(pos2(left, rect.center().y - size.y / 2.), size);
        let b = Brush {
            painter: ui.painter(),
            p,
        };
        self.0.switch(b, place, on);
        let x = if is_inline {
            place.right() + 10.
        } else {
            rect.left()
        };
        let at = pos2(x, rect.center().y - text.size().y / 2.);
        ui.painter().galley(at, text, p.fg);
        if response.has_focus() {
            let ring = Stroke::new(1.5, p.hot);
            ui.painter().rect_stroke(
                place.expand(2.),
                size.y / 2. + 2.,
                ring,
                StrokeKind::Outside,
            );
        }
        response.widget_info(|| {
            let is_enabled = ui.is_enabled();
            egui::WidgetInfo::selected(egui::WidgetType::Checkbox, is_enabled, value, label)
        });
        response.clicked()
    }
    /// A small dim name, and under it the controls, with no indent.
    fn section(&self, ui: &mut Ui, c: &Config, title: &str, body: &mut dyn FnMut(&mut Ui)) {
        let p = crate::theme::palette(c);
        ui.add_space(14.);
        let font = fonts::medium(ui.ctx(), c.ui_font_size * 12. / 13.);
        let title = self.0.title(title);
        // A window with an ink of its own also dims with it.
        let ink = match ui.visuals().text_color() {
            ink if ink == p.fg => p.muted,
            _ => ui.visuals().weak_text_color(),
        };
        ui.label(egui::RichText::new(title).font(font).color(ink));
        ui.add_space(6.);
        ui.scope(|ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 8.;
            body(ui);
        });
        ui.add_space(6.);
    }
    fn modal_frame(&self, style: &egui::Style, p: Palette) -> egui::Frame {
        self.0.modal_frame(style, p)
    }
    /// The same as the menus of the bar (the menu frame of egui, made by `visuals`).
    fn popup_frame(&self, style: &egui::Style, p: Palette) -> egui::Frame {
        self.0.popup_frame(style, p)
    }
    fn row_height(&self, c: &Config) -> f32 {
        unit(c, self.0.look().row).max(20.)
    }
    fn row_look(&self, p: Palette, highlighted: bool, _: bool, _: Option<Option<bool>>) -> RowLook {
        RowLook {
            text: self.0.row_ink(p, highlighted),
            inset: 30.,
            mark: "",
            mark_color: p.accent,
            column: "",
        }
    }
    /// The row under the pointer, with a column for the mark of the active item.
    fn paint_row(
        &self,
        painter: &Painter,
        rect: Rect,
        p: Palette,
        highlighted: bool,
        selected: bool,
        check: Option<Option<bool>>,
    ) {
        let b = Brush { painter, p };
        let ink = self.0.row_ink(p, highlighted);
        self.0.row(b, rect, highlighted);
        match check {
            Some(Some(true)) => checkmark(b, rect.left_center(), ink),
            Some(None) => {
                painter.circle_filled(rect.left_center() + vec2(16., 0.), 2.5, ink);
            }
            _ if selected => checkmark(b, rect.left_center(), ink),
            _ => {}
        }
    }
    fn status_gap(&self) -> f32 {
        2.
    }
    fn icon_padding(&self) -> f32 {
        2.
    }
    fn icon_style(&self) -> IconStyle {
        IconStyle::Drawn(self.0.look().icons)
    }
    fn pinned_window_controls(&self, c: &Config) -> bool {
        c.pin_window_controls
    }
    fn default_ui_font(&self) -> (&'static str, egui::FontFamily) {
        (self.0.look().font, egui::FontFamily::Proportional)
    }
    fn paint_tab_track(
        &self,
        painter: &Painter,
        behind: ShapeIdx,
        rect: Rect,
        p: Palette,
        _: Option<Rect>,
        _: u8,
    ) {
        painter.set(behind, self.0.tab_track(painter.ctx(), rect, p));
    }
    fn paint_tab(
        &self,
        painter: &Painter,
        behind: ShapeIdx,
        rect: Rect,
        p: Palette,
        active: bool,
        hovered: bool,
    ) {
        let touch = Touch::of(active, hovered);
        painter.set(behind, self.0.tab(painter.ctx(), rect, p, touch));
    }
    fn tab_text(&self, p: Palette, active: bool) -> Color32 {
        if active { p.fg } else { p.soft }
    }
    fn paint_marker(&self, painter: &Painter, rect: Rect, p: Palette, kind: Marker, hovered: bool) {
        if hovered {
            let place = Rect::from_center_size(rect.center(), vec2(18., 18.));
            self.0.tool(Brush { painter, p }, place, Touch::Hover);
        }
        let color = if hovered { p.fg } else { p.soft };
        // What is open points down, and what is folded points right.
        let icon = match kind {
            Marker::Close => "close",
            Marker::Minus => "down",
            Marker::Plus => "right",
        };
        crate::ui::icons::paint(painter, rect, icon, 14., color);
    }
    /// An information symbol instead of the text `[?]`.
    fn paint_info(&self, painter: &Painter, rect: Rect, p: Palette, hovered: bool) {
        let color = if hovered { p.accent } else { p.soft };
        let center = rect.center();
        painter.circle_stroke(center, 6.5, Stroke::new(1.2, color));
        painter.circle_filled(center + vec2(0., -3.), 1., color);
        painter.vline(
            center.x,
            center.y - 1.0..=center.y + 3.5,
            Stroke::new(1.4, color),
        );
    }
    /// A row of the tree: a rounded highlight, faint guides and a drawn arrow.
    fn paint_tree_row(
        &self,
        painter: &Painter,
        rect: Rect,
        p: Palette,
        depth: usize,
        folder: Option<bool>,
        highlighted: bool,
    ) -> f32 {
        if highlighted {
            self.0.tree_row(Brush { painter, p }, rect);
        }
        for level in 0..depth {
            let x = (rect.left() + 16. + level as f32 * 13.).round() + 0.5;
            painter.vline(x, rect.y_range(), (1., p.border.gamma_multiply(0.6)));
        }
        let indent = depth as f32 * 13.;
        if let Some(is_open) = folder {
            let center = rect.left_center() + vec2(indent + 18., 0.);
            let place = Rect::from_center_size(center, vec2(16., 16.));
            let arrow = if is_open { "down" } else { "right" };
            crate::ui::icons::paint(painter, place, arrow, 16., p.muted);
        }
        indent + 34.
    }
    fn tab_height(&self, c: &Config) -> f32 {
        unit(c, self.0.look().tab).max(26.)
    }
    fn window_controls(&self) -> &'static str {
        self.0.look().controls
    }
    fn window_fill(&self, p: Palette) -> Color32 {
        p.frame
    }
    fn setting_row_hover(&self, p: Palette) -> Option<Color32> {
        Some(p.fg.gamma_multiply(0.04))
    }
    fn pane_frame(&self, c: &Config, p: Palette) -> Option<PaneFrame> {
        // A translucent window keeps its panes translucent.
        let alpha = c.window_opacity.clamp(0., 1.);
        let contrast = (c.panel_elevation * 2.).clamp(0., 1.);
        let look = self.0.look();
        Some(PaneFrame {
            gap: look.gap,
            radius: if look.gap == 0. || look.radius == 0 {
                0.
            } else {
                f32::from(c.corner_radius.min(16))
            },
            fill: p.bg.to_opaque().gamma_multiply(alpha),
            panel: p
                .bg
                .lerp_to_gamma(p.panel, contrast)
                .to_opaque()
                .gamma_multiply(alpha),
            stroke: self.0.pane_line(p),
        })
    }
}

#[test]
fn only_the_open_tab_is_underlined() {
    let ctx = egui::Context::default();
    let c = Config {
        ui_style: MODERN.into(),
        ..Config::default()
    };
    let p = crate::theme::palette(&c);
    let mut open = Rect::NOTHING;
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        crate::ui::widgets::sync_style(ui.ctx(), &c);
        crate::ui::widgets::tab_bar(ui, p, |ui| {
            crate::ui::widgets::tab(ui, p, "intro.tex", false);
            open = crate::ui::widgets::tab(ui, p, "main.tex", true).rect;
            crate::ui::widgets::tab(ui, p, "refs.bib", false);
        });
    });
    output.textures_delta.clear();
    let lines: Vec<_> = output
        .shapes
        .iter()
        .filter_map(|item| match &item.shape {
            Shape::Rect(rect) if rect.fill == p.fg => Some(rect.rect),
            _ => None,
        })
        .collect();
    assert_eq!(lines.len(), 1);
    assert!(open.contains_rect(lines[0]) && lines[0].height() == 2.);
}

#[test]
fn panes_differ_from_the_frame_and_follow_the_opacity() {
    for (name, p) in crate::theme::all() {
        let c = Config {
            ui_style: MODERN.into(),
            theme: name.clone(),
            ..Config::default()
        };
        let frame = Graphic(SKINS[0]).pane_frame(&c, p).unwrap();
        assert_ne!(frame.fill, Graphic(SKINS[0]).window_fill(p), "{name}");
        assert_eq!(frame.fill.a(), 255);
        let clear = Config {
            window_opacity: 0.4,
            ..c
        };
        assert_eq!(
            Graphic(SKINS[0]).pane_frame(&clear, p).unwrap().panel.a(),
            102
        );
    }
}

#[test]
fn status_items_ellipsize_instead_of_overlapping() {
    let ctx = egui::Context::default();
    let c = Config {
        ui_style: MODERN.into(),
        ..Config::default()
    };
    let mut rects = Vec::new();
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        ui.allocate_ui(vec2(120., 22.), |ui| {
            ui.horizontal(|ui| {
                for text in ["LuaLaTeX + Biber (full build)", "Ln 92, Col 1"] {
                    rects.push(Graphic(SKINS[0]).badge(ui, &c, text).rect);
                }
            });
        });
    });
    output.textures_delta.clear();
    assert!(rects[0].width() <= 120.5, "{rects:?}");
    assert!(rects[1].left() >= rects[0].right() - 0.5, "{rects:?}");
    // The long name was cut with an ellipsis.
    assert!(output.shapes.iter().any(|s| matches!(
        &s.shape,
        egui::Shape::Text(t) if t.galley.elided
    )));
}
