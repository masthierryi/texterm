//! A style that is only data: the package of a folder, of a ZIP or of the program.
//!
//! The idea: Code is a package too, `data/code`, read by the same code as the ones people
//! import, so whatever Code does a package can do. What a package does not say is as in
//! Code. `files` reads the bytes, `read` the TOML, `paint` draws the layers, and here a
//! package says how each piece is made.
//!
//! In: the files of a package. Out: the style and its warnings, or why it cannot be used.
use super::{
    ButtonKind,
    graphic::{
        Bar, Brush, Item, Look, Menu, Piece as Part, START, Slots, Touch, contrast, item,
        knob_center, window_frame,
    },
};
use crate::{
    i18n::{message, tr},
    theme::{self, Palette},
    ui::icons::{Pack, Set},
};
use egui::{Color32, Context, CornerRadius, Rect, Shape, Stroke, Vec2, layers::ShapeIdx, vec2};
use std::{
    collections::BTreeMap,
    path::Path,
    sync::{
        Arc, LazyLock,
        atomic::{AtomicU64, Ordering},
    },
};
use toml::{Table, Value};

pub mod files;
pub mod install;
mod paint;
mod read;

use files::Files;
use paint::{Ink, Layer, Picture, Pictures, Scope, Values, draw};
use read::{Inks, Reader, number};

pub const CODE: &str = "code";
/// The version of the format that this Texterm writes, and the last it reads.
const FORMAT: i64 = 1;
/// The larger side of a picture, and the pixels of all of them together.
const SIDE: u32 = 4096;
const PIXELS: u64 = 64_000_000;
const DRAWING: usize = 256 * 1024;

/// The pieces a style draws, by the name they have in `paint.toml`.
const PIECES: [&str; 50] = [
    "window",
    "scene",
    "top_bar",
    "left_bar",
    "status_bar",
    "head",
    "modal_head",
    "panel",
    "paper",
    "pane",
    "pane_shadow",
    "pdf_bar",
    "button",
    "primary",
    "tool",
    "side_tool",
    "name",
    "nav",
    "field",
    "track",
    "knob",
    "switch",
    "switch_knob",
    "slider",
    "slider_full",
    "slider_knob",
    "row",
    "tree_row",
    "finder_row",
    "divider",
    "dropdown",
    "own_dropdown",
    "tabs",
    "tab",
    "window_button",
    "pin_button",
    "minimize_button",
    "maximize_button",
    "close_button",
    "settings",
    "settings_rail",
    "settings_page",
    "window_shadow",
    "menu_shadow",
    "floor",
    "plain_floor",
    "west",
    "east",
    "gauges",
    "binding",
];

/// The inks of the menus and of the settings, when they are not the ones of the theme.
const OWN: [&str; 9] = [
    "text", "weak", "field", "faint", "link", "chosen", "control", "button", "line",
];

/// The gauges are drawn as if they were this wide, and take the size of their place.
const GAUGES: f32 = 362.;

/// What fills a piece in each state, and the ink of what is written over it.
#[derive(Clone, Debug, Default)]
struct Piece {
    base: Vec<Layer>,
    /// At rest, under the pointer, and on.
    states: [Vec<Layer>; 3],
    inks: [Option<Ink>; 3],
}

/// The letters, the fields and the frames that egui draws by itself.
#[derive(Clone, Debug)]
struct Chrome {
    button_padding: [f32; 2],
    menu_margin: f32,
    modal: Ink,
    modal_margin: f32,
    window_line: (Ink, f32),
    field: Ink,
    field_line: (Ink, f32),
    focus_line: (Ink, f32),
    pane_line: (Ink, f32),
    finder: Ink,
    finder_radius: f32,
    finder_line: (Ink, f32),
    /// Where it is not said, as egui makes them from the ones above.
    modal_line: Option<(Ink, f32)>,
    menu: Option<Ink>,
    menu_line: Option<(Ink, f32)>,
    settings: Option<Ink>,
    settings_line: Option<(Ink, f32)>,
    lit: Option<Ink>,
    menu_name: Option<(Ink, Ink)>,
    /// By the order of `OWN`.
    own: Option<[Ink; OWN.len()]>,
}

#[derive(Clone)]
pub struct Package {
    pub version: String,
    pub authors: Vec<String>,
    /// What was not understood, and was left as in Code.
    pub warnings: Vec<String>,
    pub themes: Vec<(String, Palette)>,
    pub fonts: Vec<(String, Vec<u8>)>,
    look: &'static Look,
    pieces: BTreeMap<&'static str, Piece>,
    chrome: Chrome,
    /// The ink of single icons, over the one of the button.
    icon_inks: Vec<(String, Ink)>,
    /// The most a button is rounded.
    button_radius: f32,
    /// The side of an icon as a share of its button, and 0 for the usual one.
    tool_icon: f32,
    switch: [f32; 2],
    switch_knob: [f32; 2],
    is_switch_first: bool,
    does_switch_jump: bool,
    slider_knob: [f32; 2],
    /// Around the knob, where the line of a slider stops.
    slider_gap: f32,
    is_title_upper: bool,
}

/// Lives as long as the program: a style changes only when the person installs one.
fn keep(text: &str) -> &'static str {
    Box::leak(text.to_owned().into_boxed_str())
}

fn next_id() -> u64 {
    static LAST: AtomicU64 = AtomicU64::new(0);
    LAST.fetch_add(1, Ordering::Relaxed) + 1
}

pub fn is_valid_id(id: &str) -> bool {
    let is_letter = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || "-_".contains(c);
    (1..=48).contains(&id.len())
        && id.chars().all(is_letter)
        && !id.starts_with('_')
        && ![super::TUI, CODE, super::SKINNED].contains(&id)
        && files::is_safe(id)
}

/// The names of the parts of the bar on top.
const PARTS: [(&str, Part); 20] = [
    ("menu", Part::Menu),
    ("project", Part::Project),
    ("search", Part::Search),
    ("search_box", Part::SearchBox),
    ("project_search", Part::ProjectSearch),
    ("compile_on_save", Part::CompileOnSave),
    ("recipe", Part::Recipe),
    ("recipe_arrow", Part::RecipeArrow),
    ("compile", Part::Compile),
    ("compile_icon", Part::CompileIcon),
    ("draft", Part::Draft),
    ("modes", Part::Modes),
    ("fast_icon", Part::FastIcon),
    ("chat", Part::Chat),
    ("ai", Part::Ai),
    ("pdf", Part::Pdf),
    ("settings", Part::Settings),
    ("tree", Part::Tree),
    ("problems", Part::Problems),
    ("file_actions", Part::FileActions),
];

/// `"menu"`, or `{ item = "menu", from = 480, width = 210, yields = true, icon = "bolt" }`.
fn slot_item(value: &Value) -> Option<Item> {
    let named = |name: &str| {
        let part = PARTS.iter().find(|(known, _)| *known == name);
        part.map_or((name == "gap").then_some(Part::Gap), |(_, part)| {
            Some(*part)
        })
    };
    if let Some(name) = value.as_str() {
        return Some(item(named(name)?, 0.));
    }
    let table = value.as_table()?;
    let amount = |key| table.get(key).map_or(Some(0.), number);
    let mut read = item(
        named(table.get("item")?.as_str()?)?,
        amount("from")?.max(0.),
    );
    read.width = amount("width")?.max(0.);
    read.yields = table.get("yields").map_or(Some(false), Value::as_bool)?;
    if let Some(icon) = table.get("icon") {
        let icon = icon
            .as_str()
            .filter(|icon| crate::ui::icons::is_known(icon));
        read.icon = keep(icon?);
    }
    Some(read)
}

/// The slots of one side of the bar. One that is not known, such as the one of a newer
/// Texterm, is left out without taking the others.
fn slots(reader: &mut Reader, key: &str, base: Slots) -> Slots {
    let Some(list) = reader.take(key, |value| value.as_array().cloned()) else {
        return base;
    };
    let mut slots: Vec<&'static [Item]> = vec![];
    for value in list {
        let choices = value.as_array().cloned().unwrap_or_else(|| vec![value]);
        let mut items = vec![];
        for choice in choices {
            match slot_item(&choice) {
                Some(item) => items.push(item),
                None => reader.warn(key, &format!("unknown item {choice}")),
            }
        }
        if !items.is_empty() {
            slots.push(Box::leak(items.into_boxed_slice()));
        }
    }
    Box::leak(slots.into_boxed_slice())
}

/// Refuses the elements that make a small file a long work, or that read other files.
fn is_simple_drawing(svg: &str) -> bool {
    const KNOWN: [&str; 15] = [
        "svg",
        "g",
        "defs",
        "path",
        "rect",
        "circle",
        "ellipse",
        "line",
        "polyline",
        "polygon",
        "linearGradient",
        "radialGradient",
        "stop",
        "title",
        "desc",
    ];
    svg.split('<').skip(1).all(|tag| {
        let name = tag.trim_start_matches('/');
        let end = |c: char| c.is_whitespace() || c == '>' || c == '/';
        let name = name.split(end).next().unwrap_or_default();
        name.starts_with("?xml") || name.starts_with("!--") || KNOWN.contains(&name)
    })
}

fn read_svg(bytes: &[u8]) -> Option<Vec2> {
    let svg = std::str::from_utf8(bytes).ok()?;
    if bytes.len() > DRAWING || !is_simple_drawing(svg) {
        return None;
    }
    let size = super::drawing(bytes)?.size();
    let size = vec2(size.width(), size.height());
    (size.max_elem() <= 1024. && size.min_elem() >= 1.).then_some(size)
}

fn read_png(bytes: &[u8], pixels: &mut u64) -> Option<Vec2> {
    let format = image::ImageFormat::Png;
    let reader = |bytes| image::ImageReader::with_format(std::io::Cursor::new(bytes), format);
    // The size comes before the pixels, which may be many more than the bytes.
    let (width, height) = reader(bytes).into_dimensions().ok()?;
    *pixels += u64::from(width) * u64::from(height);
    if width.max(height) > SIDE || width.min(height) == 0 || *pixels > PIXELS {
        return None;
    }
    reader(bytes).decode().ok()?;
    Some(vec2(width as f32, height as f32))
}

/// egui ends the program with a font that it cannot read, and with a letter that does not
/// fit in its picture of the letters.
fn is_good_font(bytes: &[u8]) -> bool {
    use skrifa::{
        FontRef, MetadataProvider,
        instance::{LocationRef, Size},
        outline::{DrawSettings, pen::ControlBoundsPen},
    };
    let Ok(font) = FontRef::from_index(bytes, 0) else {
        return false;
    };
    let metrics = font.metrics(Size::unscaled(), LocationRef::default());
    let em = f32::from(metrics.units_per_em);
    let is_near = |value: f32| value.is_finite() && value.abs() <= 4. * em;
    if !(16. ..=16384.).contains(&em) || ![metrics.ascent, metrics.descent].into_iter().all(is_near)
    {
        return false;
    }
    let outlines = font.outline_glyphs();
    let mut letters = 0;
    let are_good = font.charmap().mappings().all(|(_, glyph)| {
        letters += 1;
        let Some(outline) = outlines.get(glyph) else {
            return true;
        };
        let mut pen = ControlBoundsPen::new();
        let settings = DrawSettings::unhinted(Size::unscaled(), LocationRef::default());
        outline.draw(settings, &mut pen).is_ok()
            && pen.bounding_box().is_none_or(|b| {
                [b.x_min, b.x_max, b.y_min, b.y_max]
                    .into_iter()
                    .all(is_near)
            })
    });
    are_good && letters > 0
}

/// The drawn icons of a set of the program, as a package starts from.
fn pack_of(set: Set) -> Pack {
    Pack {
        width: 1.75,
        is_tinted: set == Set::Tinted,
        ..Default::default()
    }
}

fn read_layout(look: &mut Look, mut r: Reader, files: &Files) {
    let place = &mut look.place;
    if let Some(side) = r.choice("tools", &["side", "bottom"]) {
        place.are_tools_below = side == 1;
    }
    place.outside = r.pair("sides", place.outside, 0., 1.);
    if let Some(problems) = r.choice("problems", &["dock", "float"]) {
        place.do_problems_float = problems == 1;
    }
    place.are_problems_underlined = r.flag("underline_problems", place.are_problems_underlined);
    if let Some(actions) = r.choice("file_actions", &["bars", "tabs"]) {
        place.is_file_with_tabs = actions == 1;
    }
    place.is_search_a_tool = r.flag("search_tool", place.is_search_a_tool);
    if let Some(menu) = r.choice("menu", &["chosen", "shown", "fixed"]) {
        place.menu = [Menu::Chosen, Menu::Shown, Menu::Fixed][menu];
    }
    place.can_menu_go_below = r.flag("menu_below", place.can_menu_go_below);
    if let Some(side) = r.choice("pdf_bar", &["bottom", "top"]) {
        look.pdf_bar = ["bottom", "top"][side];
    }
    const BUTTONS: [&str; 3] = ["symbols", "mac", "own"];
    if let Some(controls) = r.choice("window_buttons", &BUTTONS) {
        look.controls = BUTTONS[controls];
    }
    if let Some(side) = r.choice("window_buttons_side", &["left", "right"]) {
        look.controls_side = ["left", "right"][side];
    }
    look.detail.chat = r.number("chat_width", look.detail.chat, 160., 640.);
    look.detail.pdf = r.number("pdf_share", look.detail.pdf, 0.2, 0.8);

    if r.has("menu_icons") {
        let mut icons = r.table("menu_icons");
        let mut list = vec![];
        for command in icons.keys() {
            let known = |value: &Value| {
                let icon = value.as_str()?;
                let is_own = files.contains_key(&format!("icons/{icon}.svg"));
                (is_own || crate::ui::icons::is_known(icon)).then(|| keep(icon))
            };
            if let Some(icon) = icons.take(&command, known) {
                list.push((keep(&command), icon));
            }
        }
        place.menu_icons = Box::leak(list.into_boxed_slice());
    }

    let mut bar = r.table("bar");
    place.start = slots(&mut bar, "start", place.start);
    place.center = slots(&mut bar, "center", place.center);
    place.end = slots(&mut bar, "end", place.end);
    bar.finish();
    // The menu leads to everything else, also to the settings.
    let all = [place.start, place.center, place.end];
    let has_menu = all.iter().flat_map(|slots| slots.iter()).any(|slot| {
        let menu = slot.iter().find(|item| item.piece == Part::Menu);
        menu.is_some_and(|item| item.from == 0. && !item.yields)
    });
    if !has_menu {
        const MENU: &[Item] = &[item(Part::Menu, 0.)];
        let mut start = vec![MENU];
        start.extend(place.start);
        place.start = Box::leak(start.into_boxed_slice());
    }

    let own = &mut look.settings;
    let mut s = r.table("settings");
    own.size = s.pair("size", own.size, 0., 2000.);
    // A height of 0 follows the window, and a page needs some width.
    own.size[0] = own.size[0].max(480.);
    if own.size[1] > 0. {
        own.size[1] = own.size[1].max(320.);
    }
    own.margin = s.number("margin", own.margin, 0., 48.);
    own.pad = s.number("pad", own.pad, 0., 48.);
    own.footer = s.number("footer", own.footer, 0., 48.);
    own.inset = s.number("inset", own.inset, 0., 32.);
    own.gap = s.number("gap", own.gap, 0., 24.);
    own.is_stacked = s.flag("stacked", own.is_stacked);
    own.has_search_bar = s.flag("search_bar", own.has_search_bar);
    s.finish();

    let detail = &mut look.detail;
    let mut f = r.table("finder");
    detail.finder_top = f.number("top", detail.finder_top, 0., 200.);
    detail.finder_air = f.number("air", detail.finder_air.into(), 0., 24.) as i8;
    detail.is_finder_plain = f.flag("plain", detail.is_finder_plain);
    f.finish();

    let mut t = r.table("tree");
    detail.are_tree_tools_below = t.flag("tools_below", detail.are_tree_tools_below);
    detail.is_tree_tight = t.flag("tight", detail.is_tree_tight);
    detail.are_folders_bare = t.flag("bare_folders", detail.are_folders_bare);
    detail.is_tree_mark_plain = t.flag("plain_mark", detail.is_tree_mark_plain);
    detail.tree_veil = t.number("veil", detail.tree_veil, 0., 1.);
    t.finish();

    let mut t = r.table("tabs");
    detail.tab_gap = t.number("gap", detail.tab_gap, 0., 24.);
    detail.are_tabs_small = t.flag("small", detail.are_tabs_small);
    detail.is_dot_in_close = t.flag("dot_in_close", detail.is_dot_in_close);
    t.finish();
    r.finish();
}

fn read_icons(look: &mut Look, mut r: Reader, files: &Files) -> Result<(), String> {
    let mut pack = match look.icons {
        Set::Own(pack) => Pack {
            name: pack.name.clone(),
            drawings: pack.drawings.clone(),
            ..*pack
        },
        set => pack_of(set),
    };
    pack.id = next_id();
    pack.name = r.text("name").unwrap_or_else(|| look.id.to_owned());
    pack.width = r.number("line", pack.width, 0.5, 4.);
    if let Some(ends) = r.choice("ends", &["round", "square"]) {
        pack.is_square = ends == 1;
    }
    pack.least = r.number("least", pack.least, 0., 32.);
    pack.is_tinted = r.flag("tinted_files", pack.is_tinted);
    pack.is_plain_in_bars = r.flag("plain_bars", pack.is_plain_in_bars);
    if r.has("print") {
        let offset = r.pair("print", [0.; 2], -4., 4.);
        pack.print = Some((offset, r.number("print_alpha", 1., 0., 1.)));
    }
    r.finish();
    for (path, bytes) in files {
        let Some(name) = path
            .strip_prefix("icons/")
            .and_then(|p| p.strip_suffix(".svg"))
        else {
            continue;
        };
        let refused = || message(tr("An image cannot be used: {name}"), "name", path);
        // The grid is of 24, and no icon is twice as large.
        let size = read_svg(bytes).filter(|size| size.max_elem() <= 48.);
        size.ok_or_else(refused)?;
        pack.drawings.insert(name.to_owned(), bytes.clone());
    }
    // The lines of the program, as they are, are not one more set to choose.
    let is_drawn = pack.width != 1.75 || pack.is_square || pack.least > 0.;
    let is_own = is_drawn || pack.print.is_some() || !pack.drawings.is_empty();
    look.icons = match pack.is_tinted {
        _ if is_own || pack.is_plain_in_bars => Set::Own(Box::leak(Box::new(pack))),
        true => Set::Tinted,
        false => Set::Lines,
    };
    Ok(())
}

impl Package {
    /// Code, which is in the program.
    pub fn code() -> &'static Package {
        static CODE_PACKAGE: LazyLock<Package> = LazyLock::new(|| {
            Package::shipped(&[
                ("style.toml", include_str!("../../../data/code/style.toml")),
                (
                    "layout.toml",
                    include_str!("../../../data/code/layout.toml"),
                ),
                ("look.toml", include_str!("../../../data/code/look.toml")),
                ("paint.toml", include_str!("../../../data/code/paint.toml")),
            ])
        });
        &CODE_PACKAGE
    }

    /// What the terminal shares with the others, over the places and measures of `START`.
    pub fn tui() -> &'static Package {
        static TUI_PACKAGE: LazyLock<Package> = LazyLock::new(|| {
            Package::shipped(&[
                ("style.toml", include_str!("../../../data/tui/style.toml")),
                ("look.toml", include_str!("../../../data/tui/look.toml")),
                ("paint.toml", include_str!("../../../data/tui/paint.toml")),
            ])
        });
        &TUI_PACKAGE
    }

    fn shipped(files: &[(&str, &str)]) -> Self {
        let files = files
            .iter()
            .map(|(name, text)| ((*name).to_owned(), text.as_bytes().to_vec()));
        Self::read_over(&files.collect(), None).expect("a package of the program")
    }

    /// A package of a person: what it does not say is as in Code.
    pub fn read(files: &Files) -> Result<Self, String> {
        Self::read_over(files, Some(Self::code()))
    }

    pub fn open(folder: &Path) -> Result<Self, String> {
        Self::read(&files::read_folder(folder)?)
    }

    fn read_over(files: &Files, base: Option<&Self>) -> Result<Self, String> {
        let mut tables = BTreeMap::new();
        for name in ["style.toml", "layout.toml", "look.toml", "paint.toml"] {
            let table: Table = match files.get(name) {
                Some(bytes) => {
                    let text = std::str::from_utf8(bytes).ok();
                    let table = text.and_then(|text| text.parse().ok());
                    table.ok_or_else(|| {
                        message(
                            tr("{name} is not a TOML file that can be read"),
                            "name",
                            name,
                        )
                    })?
                }
                None => Table::new(),
            };
            tables.insert(name, table);
        }
        let mut warnings = vec![];
        let mut open = |name: &str| tables.remove(name).unwrap_or_default();
        let mut style = Reader::new(open("style.toml"), "style.toml", &mut warnings);
        match style.take("format", Value::as_integer) {
            Some(FORMAT) => {}
            Some(format) if format > FORMAT => {
                return Err(tr("The style needs a newer Texterm").into());
            }
            _ => return Err(tr("The file is not a style of Texterm").into()),
        }
        let id = style.text("id").unwrap_or_default();
        if base.is_some() && !is_valid_id(&id) {
            return Err(message(
                tr("The name of the style is not accepted: {name}"),
                "name",
                &id,
            ));
        }
        let mut line = |key: &str, most: usize| -> String {
            let text = style.text(key).unwrap_or_default();
            let text = text.chars().filter(|c| !c.is_control()).take(most);
            text.collect::<String>().trim().to_owned()
        };
        let name = Some(line("name", 48)).filter(|name| !name.is_empty());
        let name = name.unwrap_or_else(|| id.clone());
        let (version, about) = (line("version", 24), line("about", 200));
        let authors = style.take("authors", |value| {
            let names = value
                .as_array()?
                .iter()
                .map(|name| Some(name.as_str()?.to_owned()));
            names.collect::<Option<Vec<_>>>()
        });
        if style.text("base").is_some_and(|base| base != CODE) {
            style.warn("base", "only code is a base");
        }
        style.finish();

        let pictures = Self::pictures(files)?;
        let themes = match files.get("themes.toml") {
            Some(bytes) => {
                let text = std::str::from_utf8(bytes).ok();
                let themes = text.and_then(|text| theme::Catalog::parse(text).ok());
                themes.map(theme::Catalog::themes).ok_or_else(|| {
                    message(
                        tr("{name} is not a TOML file that can be read"),
                        "name",
                        "themes.toml",
                    )
                })?
            }
            None => vec![],
        };

        let mut package = base.cloned().unwrap_or_else(Self::empty);
        let mut look = Look {
            id: keep(&id),
            name: keep(&name),
            about: keep(&about),
            ..*package.look
        };
        (package.version, package.authors) = (version, authors.unwrap_or_default());
        package.themes = themes;
        package.fonts = vec![];

        let layout = Reader::new(open("layout.toml"), "layout.toml", &mut warnings);
        read_layout(&mut look, layout, files);
        let reader = Reader::new(open("look.toml"), "look.toml", &mut warnings);
        let inks = package.read_look(&mut look, reader, files)?;
        let mut paint = Reader::new(open("paint.toml"), "paint.toml", &mut warnings);
        let paint_names = paint.keys();
        for name in PIECES {
            if paint.has(name) {
                let piece = package.pieces.remove(name).unwrap_or_default();
                let piece = Self::read_piece(paint.table(name), piece, &inks, &pictures);
                package.pieces.insert(name, piece);
            }
        }
        paint.finish();
        for theme in look.themes {
            let is_own = package.themes.iter().any(|(name, _)| name == theme);
            if !is_own && theme::find(theme).is_none() {
                warnings.push(format!("look.toml themes: there is no theme {theme}"));
            }
        }
        // Code is plain: what a package puts behind the panes, the person may turn off.
        let has = |name: &str| paint_names.iter().any(|known| known == name);
        look.is_decorated = base.is_some() && ["window", "panel", "scene"].into_iter().any(has);
        look.detail.has_binding = package.pieces.contains_key("binding");
        package.look = Box::leak(Box::new(look));
        package.warnings = warnings;
        Ok(package)
    }

    /// Where Code and the terminal start from: nothing drawn, and the measures of `START`.
    fn empty() -> Self {
        let none = || (Ink::Fixed(Color32::TRANSPARENT), 0.);
        Self {
            version: String::new(),
            authors: vec![],
            warnings: vec![],
            themes: vec![],
            fonts: vec![],
            look: &START,
            pieces: BTreeMap::new(),
            chrome: Chrome {
                button_padding: [10., 4.],
                menu_margin: 6.,
                modal: Ink::Role(|p| p.panel),
                modal_margin: 20.,
                window_line: none(),
                field: Ink::Role(|p| p.bg),
                field_line: none(),
                focus_line: none(),
                pane_line: none(),
                finder: Ink::Fixed(Color32::TRANSPARENT),
                finder_radius: 0.,
                finder_line: none(),
                modal_line: None,
                menu: None,
                menu_line: None,
                settings: None,
                settings_line: None,
                lit: None,
                menu_name: None,
                own: None,
            },
            icon_inks: vec![],
            button_radius: 6.,
            tool_icon: 0.,
            switch: [28., 16.],
            switch_knob: [8., 8.],
            is_switch_first: false,
            does_switch_jump: false,
            slider_knob: [10., 10.],
            slider_gap: 7.,
            is_title_upper: false,
        }
    }

    fn pictures(files: &Files) -> Result<Pictures, String> {
        let mut pictures = Pictures::new();
        let mut pixels = 0;
        for (name, bytes) in files.iter().filter(|(name, _)| name.starts_with("assets/")) {
            let is_svg = name.ends_with(".svg");
            let size = match () {
                _ if is_svg => read_svg(bytes),
                _ if name.ends_with(".png") => read_png(bytes, &mut pixels),
                _ => continue,
            };
            let size =
                size.ok_or_else(|| message(tr("An image cannot be used: {name}"), "name", name))?;
            let picture = Picture {
                id: next_id(),
                bytes: bytes.clone(),
                is_svg,
                size,
            };
            pictures.insert(name.clone(), Arc::new(picture));
        }
        Ok(pictures)
    }

    fn read_look(&mut self, look: &mut Look, mut r: Reader, files: &Files) -> Result<Inks, String> {
        if let Some([dark, light]) = r.take("themes", |value| {
            let names = value.as_array()?.iter().map(Value::as_str);
            let names: Option<Vec<&str>> = names.collect();
            <[&str; 2]>::try_from(names?)
                .ok()
                .map(|names| names.map(keep))
        }) {
            look.themes = [dark, light];
        }
        if let Some(first) = r.choice("opens", &["dark", "light"]) {
            look.is_light = first == 1;
        }
        let mut m = r.table("measures");
        look.radius = m.number("radius", look.radius.into(), 0., 16.) as u8;
        look.gap = m.number("gap", look.gap, 0., 24.);
        look.bar = m.number("bar", look.bar, 28., 96.);
        look.side = m.number("side", look.side, 28., 96.);
        look.tool = m.number("tool", look.tool, 18., 72.);
        look.button = m.number("button", look.button, 18., 72.);
        look.title = m.number("title", look.title, 16., 56.);
        look.row = m.number("row", look.row, 18., 48.);
        look.nav = m.number("nav", look.nav, 18., 56.);
        look.tab = m.number("tab", look.tab, 22., 72.);
        look.status = m.number("status", look.status, 18., 56.);
        look.control = m.number("window_button", look.control, 20., 72.);
        look.detail.menu_gap = m.number("menu_gap", look.detail.menu_gap, 0., 16.);
        look.detail.card = m.number("card", look.detail.card.into(), 0., 32.) as u8;
        look.detail.number_width = m.number("number", look.detail.number_width, 2., 8.);
        self.button_radius = m.number("button_radius", self.button_radius, 0., 16.);
        self.tool_icon = m.number("tool_icon", self.tool_icon, 0., 1.);
        self.switch = m.pair("switch", self.switch, 10., 64.);
        self.switch_knob = m.pair("switch_knob", self.switch_knob, 0., 64.);
        self.slider_knob = m.pair("slider_knob", self.slider_knob, 6., 32.);
        self.slider_gap = m.number("slider_gap", self.slider_gap, 0., 24.);
        m.finish();

        let mut o = r.table("options");
        self.is_switch_first = o.flag("switch_first", self.is_switch_first);
        self.does_switch_jump = o.flag("switch_jumps", self.does_switch_jump);
        self.is_title_upper = o.flag("upper_titles", self.is_title_upper);
        look.detail.are_rows_full = o.flag("full_rows", look.detail.are_rows_full);
        look.detail.are_frames_whole = o.flag("whole_frames", look.detail.are_frames_whole);
        o.finish();

        // A name may lead to another one: each turn reads the ones whose names are known.
        let mut inks = Inks::new();
        let mut colors = r.table("colors");
        let mut left = colors.keys();
        let mut table = Table::new();
        for name in &left {
            if let Some(value) = colors.take(name, |value| Some(value.clone())) {
                table.insert(name.clone(), value);
            }
        }
        loop {
            let before = left.len();
            left.retain(|name| match Ink::read(&table[name], &inks) {
                Some(ink) => {
                    inks.insert(name.clone(), ink);
                    false
                }
                None => true,
            });
            if left.is_empty() || left.len() == before {
                break;
            }
        }
        for name in left {
            colors.warn(&name, "not a value this setting accepts");
        }
        colors.finish();

        if r.has("icon_colors") {
            let mut icons = r.table("icon_colors");
            self.icon_inks = icons
                .keys()
                .into_iter()
                .filter_map(|name| Some((name.clone(), icons.ink(&name, &inks)?)))
                .collect();
        }
        read_icons(look, r.table("icons"), files)?;

        let mut fonts = r.table("fonts");
        for name in fonts.keys() {
            let Some(path) = fonts.text(&name) else {
                continue;
            };
            let refused = || message(tr("A font cannot be used: {name}"), "name", &path);
            let bytes = files.get(&path).filter(|bytes| is_good_font(bytes));
            self.fonts.push((name, bytes.ok_or_else(refused)?.clone()));
        }
        if let Some(font) = r.text("font") {
            look.font = keep(&font);
        }

        let chrome = &mut self.chrome;
        let mut c = r.table("frames");
        chrome.button_padding = c.pair("button_padding", chrome.button_padding, 0., 24.);
        chrome.menu_margin = c.number("menu_margin", chrome.menu_margin, 0., 24.);
        chrome.modal_margin = c.number("modal_margin", chrome.modal_margin, 0., 48.);
        chrome.finder_radius = c.number("finder_radius", chrome.finder_radius, 0., 32.);
        for (key, ink) in [
            ("modal", &mut chrome.modal),
            ("field", &mut chrome.field),
            ("finder_field", &mut chrome.finder),
            ("window_line", &mut chrome.window_line.0),
            ("field_line", &mut chrome.field_line.0),
            ("focus_line", &mut chrome.focus_line.0),
            ("pane_line", &mut chrome.pane_line.0),
            ("finder_line", &mut chrome.finder_line.0),
        ] {
            if let Some(own) = c.ink(key, &inks) {
                *ink = own;
            }
        }
        for (key, width) in [
            ("window_line_width", &mut chrome.window_line.1),
            ("field_line_width", &mut chrome.field_line.1),
            ("focus_line_width", &mut chrome.focus_line.1),
            ("pane_line_width", &mut chrome.pane_line.1),
            ("finder_line_width", &mut chrome.finder_line.1),
        ] {
            *width = c.number(key, *width, 0., 8.);
        }
        for (key, ink) in [
            ("menu", &mut chrome.menu),
            ("settings", &mut chrome.settings),
            ("lit", &mut chrome.lit),
        ] {
            *ink = c.ink(key, &inks).or(ink.take());
        }
        for (key, line) in [
            ("modal_line", &mut chrome.modal_line),
            ("menu_line", &mut chrome.menu_line),
            ("settings_line", &mut chrome.settings_line),
        ] {
            let width = c.number(&format!("{key}_width"), 1., 0., 8.);
            *line = c.ink(key, &inks).map(|ink| (ink, width)).or(line.take());
        }
        let name = c
            .ink("menu_name", &inks)
            .zip(c.ink("menu_name_line", &inks));
        chrome.menu_name = name.or(chrome.menu_name.take());
        c.finish();
        if r.has("own") {
            let mut o = r.table("own");
            let own: Option<Vec<Ink>> = OWN.iter().map(|key| o.ink(key, &inks)).collect();
            chrome.own = own.and_then(|own| own.try_into().ok());
            if chrome.own.is_none() {
                o.warn("", "every ink of this table is needed");
            }
            o.finish();
        }
        look.detail.has_own_ink = chrome.own.is_some();
        r.finish();
        Ok(inks)
    }

    /// What is drawn changes as a whole, and so do the inks: the rest stays as in the base.
    fn read_piece(mut r: Reader, base: Piece, inks: &Inks, pictures: &Pictures) -> Piece {
        let mut piece = base;
        const STATES: [&str; 3] = ["rest", "hover", "on"];
        const INKS: [&str; 3] = ["ink", "hover_ink", "on_ink"];
        let layer = |table: &Table| Layer::read(table, inks, pictures);
        if r.has("base") || STATES.iter().any(|key| r.has(key)) {
            piece.base = r.layers("base", layer).unwrap_or_default();
            let rest = r.layers("rest", layer).unwrap_or_default();
            // A state that is not there looks as at rest.
            let hover = r.layers("hover", layer).unwrap_or_else(|| rest.clone());
            let on = r.layers("on", layer).unwrap_or_else(|| rest.clone());
            piece.states = [rest, hover, on];
        }
        if INKS.iter().any(|key| r.has(key)) {
            piece.inks = INKS.map(|key| r.ink(key, inks));
        }
        r.finish();
        piece
    }

    fn scope<'a>(&self, ctx: &'a Context, p: Palette) -> Scope<'a> {
        Scope {
            ctx,
            p,
            given: p.frame,
            corners: CornerRadius::ZERO,
            is_straight: false,
            window: ctx.content_rect(),
            seen: 1.,
            values: Values::default(),
        }
    }

    fn shapes(&self, scope: &Scope, name: &str, rect: Rect, touch: Touch) -> Vec<Shape> {
        let Some(piece) = self.pieces.get(name) else {
            return vec![];
        };
        let mut shapes = draw(&piece.base, scope, rect);
        shapes.extend(draw(&piece.states[touch as usize], scope, rect));
        shapes
    }

    /// A piece that goes from one state to another: `on` is drawn over the rest.
    fn blended(&self, scope: Scope, name: &str, rect: Rect, on: f32, touch: Touch) -> Vec<Shape> {
        let mut shapes = self.shapes(&scope, name, rect, Touch::Rest);
        if let Some(piece) = self.pieces.get(name).filter(|_| on > 0.) {
            let seen = scope.seen * on;
            let over = &piece.states[touch as usize];
            shapes.extend(draw(over, &Scope { seen, ..scope }, rect));
        }
        shapes
    }

    fn paint(&self, b: Brush, name: &str, rect: Rect, touch: Touch) {
        let scope = self.scope(b.painter.ctx(), b.p);
        b.painter.extend(self.shapes(&scope, name, rect, touch));
    }

    /// The same, with the corners the program chose.
    fn paint_round(&self, b: Brush, name: &str, rect: Rect, corners: CornerRadius) {
        let scope = Scope {
            corners,
            ..self.scope(b.painter.ctx(), b.p)
        };
        b.painter
            .extend(self.shapes(&scope, name, rect, Touch::Rest));
    }

    fn ink(&self, name: &str, p: Palette, touch: Touch) -> Color32 {
        let inks = self.pieces.get(name).map(|piece| &piece.inks);
        let ink = inks.and_then(|inks| inks[touch as usize].as_ref().or(inks[0].as_ref()));
        ink.map_or(p.fg, |ink| ink.color(&p, p.frame))
    }

    fn line(&self, p: Palette, (ink, width): &(Ink, f32)) -> Stroke {
        if *width == 0. {
            return Stroke::NONE;
        }
        Stroke::new(*width, ink.color(&p, p.frame))
    }

    fn framed(
        &self,
        frame: egui::Frame,
        p: Palette,
        fill: &Option<Ink>,
        line: &Option<(Ink, f32)>,
    ) -> egui::Frame {
        let fill = fill
            .as_ref()
            .map_or(frame.fill, |ink| ink.color(&p, p.frame));
        let line = line
            .as_ref()
            .map_or(frame.stroke, |line| self.line(p, line));
        frame.fill(fill).stroke(line)
    }

    fn shadow(&self, name: &str, p: Palette) -> Option<egui::Shadow> {
        let piece = self.pieces.get(name)?;
        let layers = piece.base.iter().chain(&piece.states[0]);
        layers.filter_map(|layer| layer.shadow(&p)).next()
    }

    /// Each button of the window may be drawn in its own way.
    fn window_piece(&self, index: usize) -> &'static str {
        const OWN: [&str; 4] = [
            "pin_button",
            "minimize_button",
            "maximize_button",
            "close_button",
        ];
        let own = OWN[index.min(3)];
        if self.pieces.contains_key(own) {
            own
        } else {
            "window_button"
        }
    }
}

fn lit(is_lit: bool) -> Touch {
    Touch::of(false, is_lit)
}

/// Fills behind words that are already written.
fn whole(shapes: Vec<Shape>) -> Shape {
    Shape::Vec(shapes)
}

/// How each piece is made.
impl Package {
    pub fn look(&self) -> &'static Look {
        self.look
    }
    /// The corner of buttons and fields, from the corner chosen for the interface.
    pub fn button_radius(&self, chosen: u8) -> u8 {
        chosen.min(self.button_radius as u8)
    }
    /// One uncovered rectangle of the window. Patterns use window coordinates so
    /// neighboring pieces meet without restarting at each pane.
    pub fn window(
        &self,
        ctx: &Context,
        p: Palette,
        window: Rect,
        rect: Rect,
        given: Color32,
    ) -> Shape {
        let scope = Scope {
            window,
            given,
            ..self.scope(ctx, p)
        };
        whole(self.shapes(&scope, "window", rect, Touch::Rest))
    }
    /// The colour of `window` at one point, for the pieces outside a round corner.
    pub fn window_at(&self, p: Palette, window: Rect, at: egui::Pos2, given: Color32) -> Color32 {
        // No picture is needed for one colour.
        static NONE: LazyLock<Context> = LazyLock::new(Context::default);
        let scope = Scope {
            window,
            given,
            ..self.scope(&NONE, p)
        };
        let layers = self.pieces.get("window").map(|piece| &piece.states[0]);
        let mut layers = layers.into_iter().flatten().rev();
        layers
            .find_map(|layer| layer.color_at(&scope, at))
            .unwrap_or(given)
    }
    /// Behind the start page. The styles with space between the panes have one.
    pub fn scene(&self, b: Brush, rect: Rect) {
        if self.pieces.contains_key("scene") {
            self.paint(b, "scene", rect, Touch::Rest);
        } else {
            let shape = self.window(b.painter.ctx(), b.p, rect, rect, b.p.frame);
            b.painter.add(shape);
        }
    }
    pub fn bar(&self, b: Brush, rect: Rect, bar: Bar) {
        let name = match bar {
            Bar::Top => "top_bar",
            Bar::Left => "left_bar",
            Bar::Status => "status_bar",
        };
        self.paint(b, name, rect, Touch::Rest);
    }
    /// The colour of the words in the status line.
    pub fn status_ink(&self, p: Palette) -> Color32 {
        self.ink("status_bar", p, Touch::Rest)
    }
    /// The strip with the title of a pane, or with the tabs.
    pub fn head(&self, b: Brush, rect: Rect) {
        self.paint(b, "head", rect, Touch::Rest);
    }
    pub fn title(&self, text: &str) -> String {
        if self.is_title_upper {
            text.to_uppercase()
        } else {
            text.to_owned()
        }
    }
    /// The line around a pane.
    pub fn pane_line(&self, p: Palette) -> Stroke {
        self.line(p, &self.chrome.pane_line)
    }
    /// What goes over that line.
    pub fn pane(&self, b: Brush, rect: Rect, radius: f32) {
        self.paint_round(b, "pane", rect, radius.into());
    }
    /// Inside a pane. The tool windows, and not the text nor the PDF, are `is_tool`.
    pub fn pane_fill(
        &self,
        ctx: &Context,
        p: Palette,
        rect: Rect,
        corners: CornerRadius,
        given: Color32,
        is_tool: bool,
    ) -> Shape {
        let scope = Scope {
            corners,
            given,
            ..self.scope(ctx, p)
        };
        let name = if is_tool { "panel" } else { "paper" };
        whole(self.shapes(&scope, name, rect, Touch::Rest))
    }
    /// Behind a pane, before it is filled.
    pub fn pane_shadow(&self, p: Palette) -> Option<egui::Shadow> {
        self.shadow("pane_shadow", p)
    }
    /// A button with a name.
    pub fn button(&self, b: Brush, rect: Rect, kind: ButtonKind, touch: Touch, radius: f32) {
        let scope = Scope {
            corners: radius.into(),
            is_straight: radius == 0.,
            ..self.scope(b.painter.ctx(), b.p)
        };
        let name = match kind {
            ButtonKind::Primary => "primary",
            _ => "button",
        };
        b.painter.extend(self.shapes(&scope, name, rect, touch));
    }
    pub fn button_text(&self, p: Palette, kind: ButtonKind) -> Color32 {
        let name = match kind {
            ButtonKind::Primary => "primary",
            ButtonKind::Secondary => "button",
            ButtonKind::Icon => "tool",
        };
        self.ink(name, p, Touch::Rest)
    }
    /// The square behind an icon, in the bars and in the titles.
    pub fn tool(&self, b: Brush, rect: Rect, touch: Touch) {
        self.paint(b, "tool", rect, touch);
    }
    /// The colour of a line icon over it.
    pub fn tool_ink(&self, p: Palette, icon: &str, touch: Touch) -> Color32 {
        match self.icon_inks.iter().find(|(name, _)| name == icon) {
            Some((_, ink)) => ink.color(&p, p.frame),
            None => self.ink("tool", p, touch),
        }
    }
    /// The size of the icon in a button of this side.
    pub fn tool_icon(&self, side: f32) -> f32 {
        if self.tool_icon > 0. {
            side * self.tool_icon
        } else {
            crate::ui::icons::SIZE.min(side - 6.)
        }
    }
    /// Behind a name of the main bar, such as the one of the project.
    pub fn name(&self, b: Brush, rect: Rect, touch: Touch) {
        self.paint(b, "name", rect, touch);
    }
    /// A page of a column of pages, and the colour of its name.
    pub fn nav(&self, b: Brush, rect: Rect, touch: Touch) {
        self.paint(b, "nav", rect, touch);
    }
    pub fn nav_ink(&self, p: Palette, is_on: bool) -> Color32 {
        self.ink("nav", p, Touch::of(is_on, false))
    }
    /// A button of a side bar.
    pub fn side_tool(&self, b: Brush, rect: Rect, touch: Touch) {
        self.paint(b, "side_tool", rect, touch);
    }
    /// The groove of options side by side, and the piece that slides in it.
    pub fn track(&self, b: Brush, rect: Rect) {
        self.paint(b, "track", rect, Touch::Rest);
    }
    pub fn knob(&self, b: Brush, rect: Rect) {
        self.paint(b, "knob", rect, Touch::Rest);
    }
    /// The words over the groove, `is_on` over the piece.
    pub fn track_ink(&self, p: Palette, is_on: bool, is_hovered: bool) -> Color32 {
        self.ink("track", p, Touch::of(is_on, is_hovered))
    }
    /// The search box of the main bar.
    pub fn field(&self, b: Brush, rect: Rect, is_hovered: bool) {
        self.paint(b, "field", rect, lit(is_hovered));
    }
    /// The words in it.
    pub fn field_ink(&self, p: Palette) -> Color32 {
        self.ink("field", p, Touch::Rest)
    }
    pub fn switch_size(&self) -> Vec2 {
        self.switch.into()
    }
    /// Whether it is before the name, and not at the right edge.
    pub fn is_switch_first(&self) -> bool {
        self.is_switch_first
    }
    /// `on` goes from 0 to 1 while it moves. Off, it is an outline with a small dot; on,
    /// it is full.
    pub fn switch(&self, b: Brush, rect: Rect, on: f32) {
        let on = if self.does_switch_jump {
            on.round()
        } else {
            on
        };
        let scope = self.scope(b.painter.ctx(), b.p);
        b.painter
            .extend(self.blended(scope, "switch", rect, on, Touch::On));
        let knob = Rect::from_center_size(knob_center(rect, on), self.switch_knob.into());
        b.painter
            .extend(self.blended(scope, "switch_knob", knob, on, Touch::On));
    }
    /// A value between two others: `x` is where the knob is.
    pub fn slider(&self, b: Brush, track: Rect, x: f32, is_lit: bool) {
        let gap = self.slider_gap;
        // With no space around the knob, the full part is over the whole line.
        let rest = if gap > 0. {
            track.with_min_x(x + gap)
        } else {
            track
        };
        self.paint(b, "slider", rest, Touch::Rest);
        self.paint(b, "slider_full", track.with_max_x(x - gap), Touch::Rest);
        let center = egui::pos2(x, track.center().y);
        let knob = Rect::from_center_size(center, self.slider_knob.into());
        self.paint(b, "slider_knob", knob, lit(is_lit));
    }
    /// A row of a menu or a list, `is_lit` under the pointer.
    pub fn row(&self, b: Brush, rect: Rect, is_lit: bool) {
        self.paint(b, "row", rect, lit(is_lit));
    }
    /// The colour of its text.
    pub fn row_ink(&self, p: Palette, is_lit: bool) -> Color32 {
        self.ink("row", p, lit(is_lit))
    }
    /// The chosen row of the project tree.
    pub fn tree_row(&self, b: Brush, rect: Rect) {
        self.paint(b, "tree_row", rect, Touch::Rest);
    }
    /// The groove behind the tabs.
    pub fn tab_track(&self, ctx: &Context, rect: Rect, p: Palette) -> Shape {
        whole(self.shapes(&self.scope(ctx, p), "tabs", rect, Touch::Rest))
    }
    /// A tab, which goes behind its name. The line is the colour of the text: blue is
    /// selection.
    pub fn tab(&self, ctx: &Context, rect: Rect, p: Palette, touch: Touch) -> Shape {
        whole(self.shapes(&self.scope(ctx, p), "tab", rect, touch))
    }
    /// A button of the window, 0 to 3: pin, minimize, maximize, close. `lit` is how much
    /// the pointer lights it, and `seen` how much it shows.
    pub fn window_button(&self, b: Brush, slot: Rect, index: usize, lit: f32, seen: f32) {
        let scope = Scope {
            seen,
            ..self.scope(b.painter.ctx(), b.p)
        };
        let name = self.window_piece(index);
        b.painter
            .extend(self.blended(scope, name, slot, lit, Touch::Hover));
    }
    /// The colour of its symbol.
    pub fn window_ink(&self, p: Palette, index: usize, lit: f32) -> Color32 {
        let name = self.window_piece(index);
        let [rest, hover] = [Touch::Rest, Touch::Hover].map(|touch| self.ink(name, p, touch));
        rest.lerp_to_gamma(hover, lit)
    }
    /// The frame of a window over the others, and the one of a menu.
    pub fn modal_frame(&self, style: &egui::Style, p: Palette) -> egui::Frame {
        let fill = self.chrome.modal.color(&p, p.frame);
        let frame = window_frame(style, fill).inner_margin(self.chrome.modal_margin);
        match &self.chrome.modal_line {
            Some(line) => frame.stroke(self.line(p, line)),
            None => frame,
        }
    }
    pub fn popup_frame(&self, style: &egui::Style, p: Palette) -> egui::Frame {
        self.framed(
            egui::Frame::menu(style),
            p,
            &self.chrome.menu,
            &self.chrome.menu_line,
        )
    }
    /// The settings: the frame, the whole surface, the column of the pages and one page.
    pub fn settings_frame(&self, frame: egui::Frame, p: Palette) -> egui::Frame {
        let chrome = &self.chrome;
        self.framed(frame, p, &chrome.settings, &chrome.settings_line)
    }
    /// The colours of the menus and of the settings, with `has_own_ink`.
    pub fn menu_visuals(&self, v: &mut egui::Visuals, p: Palette) {
        let Some(own) = &self.chrome.own else {
            return;
        };
        let own = own.each_ref().map(|ink| ink.color(&p, p.frame));
        let [
            text,
            weak,
            field,
            faint,
            link,
            chosen,
            control,
            button,
            line,
        ] = own;
        v.override_text_color = Some(text);
        v.dark_mode = contrast(field) == Color32::WHITE;
        v.weak_text_color = Some(weak);
        v.extreme_bg_color = field;
        v.faint_bg_color = faint;
        v.text_cursor.stroke.color = text;
        v.hyperlink_color = link;
        v.selection.stroke.color = text;
        v.selection.bg_fill = chosen;
        for w in [
            &mut v.widgets.inactive,
            &mut v.widgets.hovered,
            &mut v.widgets.active,
            &mut v.widgets.noninteractive,
            &mut v.widgets.open,
        ] {
            w.bg_fill = control;
            w.weak_bg_fill = button;
            w.fg_stroke.color = text;
            w.bg_stroke.color = line;
        }
    }
    /// The name of a menu in the bar on top.
    pub fn menu_name(&self, button: egui::Button<'static>, p: Palette) -> egui::Button<'static> {
        match &self.chrome.menu_name {
            Some((fill, line)) => button
                .fill(fill.color(&p, p.frame))
                .stroke((1., line.color(&p, p.frame))),
            None => button,
        }
    }
    /// With the tools below: the surface under them, and what is seen at one side of the
    /// panes.
    pub fn floor(&self, b: Brush, rect: Rect, alpha: u8, is_decorated: bool) {
        let scope = Scope {
            given: Color32::from_white_alpha(alpha),
            ..self.scope(b.painter.ctx(), b.p)
        };
        let name = if is_decorated { "floor" } else { "plain_floor" };
        b.painter
            .extend(self.shapes(&scope, name, rect, Touch::Rest));
    }
    pub fn outside(&self, b: Brush, rect: Rect, is_right: bool) {
        let name = if is_right { "east" } else { "west" };
        self.paint(b, name, rect, Touch::Rest);
    }
    /// The errors, the warnings and the lines of the project, over the edge of the panes.
    pub fn gauges(&self, b: Brush, rect: Rect, warnings: usize, errors: usize, lines: usize) {
        let scale = rect.width() / GAUGES;
        let scope = Scope {
            values: Values {
                errors,
                warnings,
                project_lines: lines,
            },
            ..self.scope(b.painter.ctx(), b.p)
        };
        let whole = Rect::from_min_size(egui::Pos2::ZERO, rect.size() / scale);
        let place = egui::emath::TSTransform::new(rect.min.to_vec2(), scale);
        let mut shapes = self.shapes(&scope, "gauges", whole, Touch::Rest);
        shapes.iter_mut().for_each(|shape| shape.transform(place));
        b.painter.extend(shapes);
    }
    /// Around a page of aged paper, with `has_binding`.
    pub fn binding(&self, b: Brush, rect: Rect) {
        self.paint(b, "binding", rect, Touch::Rest);
    }
    /// The surface under the controls of the PDF.
    pub fn pdf_bar(
        &self,
        ctx: &Context,
        rect: Rect,
        corners: CornerRadius,
        p: Palette,
        given: Color32,
    ) -> Shape {
        let scope = Scope {
            corners,
            given,
            ..self.scope(ctx, p)
        };
        whole(self.shapes(&scope, "pdf_bar", rect, Touch::Rest))
    }
    /// Behind the title of a window over the others.
    pub fn modal_head(&self, b: Brush, rect: Rect, radius: u8) {
        self.paint_round(b, "modal_head", rect, CornerRadius::same(radius));
    }
    /// The field of the finder, and its chosen row; `behind` goes under the words.
    pub fn finder_field(&self, p: Palette) -> egui::Frame {
        egui::Frame::NONE
            .fill(self.chrome.finder.color(&p, p.frame))
            .corner_radius(self.chrome.finder_radius)
            .stroke(self.line(p, &self.chrome.finder_line))
    }
    pub fn finder_row(&self, b: Brush, behind: ShapeIdx, rect: Rect) {
        let scope = self.scope(b.painter.ctx(), b.p);
        let shapes = self.shapes(&scope, "finder_row", rect, Touch::Rest);
        // A full row would hide what is behind it.
        if self.look.detail.are_rows_full {
            b.painter.extend(shapes);
        } else {
            b.painter.set(behind, whole(shapes));
        }
    }
    pub fn settings(&self, b: Brush, rect: Rect) {
        self.paint(b, "settings", rect, Touch::Rest);
    }
    pub fn settings_rail(&self, b: Brush, rect: Rect, corners: CornerRadius) {
        self.paint_round(b, "settings_rail", rect, corners);
    }
    pub fn settings_page(&self, b: Brush, rect: Rect) {
        self.paint(b, "settings_page", rect, Touch::Rest);
    }
    /// The button of a list, over its fill.
    pub fn dropdown(&self, b: Brush, rect: Rect, is_own: bool, is_down: bool, is_lit: bool) {
        let name = if is_own && self.pieces.contains_key("own_dropdown") {
            "own_dropdown"
        } else {
            "dropdown"
        };
        self.paint(b, name, rect, Touch::of(is_down, is_lit));
    }
    /// The line between two groups of a menu.
    pub fn divider(&self, b: Brush, rect: Rect) {
        self.paint(b, "divider", rect, Touch::Rest);
    }
    /// The egui visuals that are of the style, after the ones all of them have.
    pub fn visuals(&self, style: &mut egui::Style, p: Palette) {
        let chrome = &self.chrome;
        style.spacing.button_padding = chrome.button_padding.into();
        style.spacing.menu_margin = egui::Margin::same(chrome.menu_margin as i8);
        let v = &mut style.visuals;
        let field = chrome.field.color(&p, p.bg);
        v.extreme_bg_color = field.to_opaque();
        v.widgets.inactive.weak_bg_fill = v.extreme_bg_color;
        v.widgets.inactive.bg_stroke = self.line(p, &chrome.field_line);
        v.widgets.active.bg_stroke = self.line(p, &chrome.focus_line);
        v.window_stroke = self.line(p, &chrome.window_line);
        v.window_shadow = self.shadow("window_shadow", p).unwrap_or_default();
        v.popup_shadow = self.shadow("menu_shadow", p).unwrap_or_default();
        if let Some(lit) = &chrome.lit {
            v.widgets.hovered.weak_bg_fill = lit.color(&p, p.frame);
        }
    }
}

#[cfg(test)]
mod tests;
