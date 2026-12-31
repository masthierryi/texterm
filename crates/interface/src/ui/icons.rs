//! The icons of the graphical interface, in six sets, one for each style.
//!
//! The idea: every icon has a line drawing in `data/icons/line.txt`, in a grid of 24, and
//! a set is a way of finishing it. Lines are drawn in white and take their colour when
//! painted, so a new theme makes no new image. Files and tools also have a colour and a
//! mark (`marks.txt`), and a set may paint those in full: a tile with a white glyph, a
//! drawing out of register, a sticker, or an object of 10 by 10 pixels (`objects.txt`).
//!
//! In: a name, a place and a colour. Out: an image, made once per size by resvg.
use egui::{Color32, ColorImage, Context, Painter, Rect, Shape, TextureOptions, Vec2, pos2};
use std::collections::BTreeMap;

const LINES: &str = include_str!("../../data/icons/line.txt");
const MARKS: &str = include_str!("../../data/icons/marks.txt");
const STICKERS: &str = include_str!("../../data/icons/sticker.txt");
const OBJECTS: &str = include_str!("../../data/icons/objects.txt");

/// The size of an icon inside any button.
pub const SIZE: f32 = 18.;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Set {
    #[default]
    Lines,
    /// The same lines, with the colour of each kind of file in the tree.
    Tinted,
    /// White glyphs on coloured tiles; files are coloured sheets.
    Tiles,
    /// Square ends, and the accent colour printed a little off the line.
    Drafting,
    /// Things of an inventory, in pixels.
    Pixels,
    /// Thick round lines with a white border, as cut stickers.
    Stickers,
    /// The ones of a package.
    Own(&'static Pack),
}

/// How a package finishes the icons, and the drawings it brings.
#[derive(Debug, Default)]
pub struct Pack {
    /// Tells the sets of all the packages apart.
    pub id: u64,
    /// The name of the set in `icon_style`.
    pub name: String,
    /// The line of the drawings that the package does not have.
    pub width: f32,
    pub is_square: bool,
    /// The colour of each kind of file in the tree.
    pub is_tinted: bool,
    /// The bars have the plain lines.
    pub is_plain_in_bars: bool,
    /// The accent colour under the icons of files and tools, this far from the line.
    pub print: Option<([f32; 2], f32)>,
    /// The smallest an icon is, for drawings that lose their shape.
    pub least: f32,
    /// An SVG in the grid of 24 by the name of the icon. The one that uses `currentColor`
    /// takes the ink of its place.
    pub drawings: BTreeMap<String, Vec<u8>>,
}

impl PartialEq for Pack {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}
impl Eq for Pack {}
impl std::hash::Hash for Pack {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.id.hash(state);
    }
}

pub fn is_known(name: &str) -> bool {
    lines().any(|(known, ..)| known == name)
}

/// The names of the sets in `icon_style`.
pub const SETS: [(&str, Set); 6] = [
    ("vector", Set::Lines),
    ("tinted", Set::Tinted),
    ("tiles", Set::Tiles),
    ("drafting", Set::Drafting),
    ("pixels", Set::Pixels),
    ("stickers", Set::Stickers),
];

/// The set in use and the accent colour, which `styles::apply` sets every frame.
#[derive(Clone, Copy, Default)]
struct Current(Set, Color32);

pub fn choose(ctx: &Context, set: Set, accent: Color32) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::new("icon_set"), Current(set, accent)));
}

fn current(ctx: &Context) -> Current {
    ctx.data(|d| d.get_temp(egui::Id::new("icon_set")))
        .unwrap_or_default()
}

/// Name, whether the inside is full, and the SVG elements of each line.
fn lines() -> impl Iterator<Item = (&'static str, bool, &'static str)> {
    let lines = LINES.lines().filter(|line| !line.starts_with('#'));
    lines
        .filter_map(|line| line.split_once(" | "))
        .map(|(name, shapes)| {
            let is_filled = name.starts_with('*');
            (name.trim_start_matches(['*', '+']), is_filled, shapes)
        })
}

/// The colour of a file or a tool, and the mark of a file.
fn mark(name: &str) -> Option<(Color32, &'static str)> {
    let mut lines = MARKS.lines().filter(|line| !line.starts_with('#'));
    let rest = lines.find_map(|line| line.strip_prefix(name)?.strip_prefix(" | "))?;
    let (color, shapes) = rest.split_once(" |")?;
    let [_, r, g, b] = u32::from_str_radix(color, 16).ok()?.to_be_bytes();
    Some((Color32::from_rgb(r, g, b), shapes.trim()))
}

fn is_file(name: &str) -> bool {
    name == "file" || mark(name).is_some_and(|(_, shapes)| !shapes.is_empty())
}

fn hex(color: Color32) -> String {
    let [r, g, b, _] = color.to_array();
    format!("#{r:02x}{g:02x}{b:02x}")
}

fn wrap(inside: &str) -> String {
    format!("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 24 24\">{inside}</svg>")
}

/// The line drawing with a stroke of its own.
fn glyph(name: &str, color: &str, width: f32, ends: &str) -> Option<String> {
    let (_, is_filled, shapes) = lines().find(|(known, ..)| *known == name)?;
    let fill = if is_filled { color } else { "none" };
    let [cap, join] = if ends == "round" {
        ["round"; 2]
    } else {
        ["butt", "miter"]
    };
    Some(format!(
        "<g fill=\"{fill}\" stroke=\"{color}\" stroke-width=\"{width}\" \
         stroke-linecap=\"{cap}\" stroke-linejoin=\"{join}\">{shapes}</g>"
    ))
}

/// From light at the top to dark at the bottom, called `g`.
fn gradient(color: Color32) -> String {
    let (top, bottom) = (
        hex(color.lerp_to_gamma(Color32::WHITE, 0.22)),
        hex(color.lerp_to_gamma(Color32::BLACK, 0.1)),
    );
    format!(
        "<defs><linearGradient id=\"g\" x2=\"0\" y2=\"1\"><stop stop-color=\"{top}\"/>\
         <stop offset=\"1\" stop-color=\"{bottom}\"/></linearGradient></defs>"
    )
}

/// A file or a tool painted in full, and how much larger than the line icon it is.
fn painted(set: Set, name: &str) -> Option<(String, f32)> {
    let (color, shapes) = mark(name)?;
    let open = name == "folder_open";
    let is_folder = open || name == "folder";
    let ink = |color: &str, width: f32, cap: &str| {
        format!(
            "<g fill=\"none\" stroke=\"{color}\" stroke-width=\"{width}\" \
             stroke-linecap=\"{cap}\" stroke-linejoin=\"round\">{shapes}</g>"
        )
    };
    let dark = hex(color.lerp_to_gamma(Color32::BLACK, 0.28));
    let drawing = match set {
        Set::Tiles if is_folder => {
            let front = if open {
                "M4.800 11.200a2 2 0 0 1 1.900-1.400H22a1.600 1.600 0 0 1 1.500 2.100l-2 6.500a2.300 2.300 0 0 1-2.200 1.600H4a2 2 0 0 1-1.900-2.600z"
            } else {
                "M2 11a2 2 0 0 1 2-2h16a2 2 0 0 1 2 2v6.500a2.500 2.500 0 0 1-2.500 2.500h-15A2.500 2.500 0 0 1 2 17.500z"
            };
            format!(
                "{}<path fill=\"{dark}\" d=\"M2 6.500A2.500 2.500 0 0 1 4.500 4h4.200l2.300 2.500h8.500A2.500 2.500 0 0 1 22 9v8.500a2.500 2.500 0 0 1-2.500 2.500h-15A2.500 2.500 0 0 1 2 17.500z\"/><path fill=\"url(#g)\" d=\"{front}\"/>",
                gradient(color)
            )
        }
        Set::Tiles if is_file(name) => format!(
            "{}<path fill=\"url(#g)\" d=\"M4.500 4.500A2.500 2.500 0 0 1 7 2h7.500l5 5v12.500A2.500 2.500 0 0 1 17 22H7a2.500 2.500 0 0 1-2.500-2.500z\"/><path fill=\"#fff\" fill-opacity=\".5\" d=\"M14.500 2v3.500A1.500 1.500 0 0 0 16 7h3.500z\"/>{}",
            gradient(color),
            ink("#fff", 1.9, "round")
        ),
        Set::Tiles => format!(
            "{}<rect x=\"1\" y=\"1\" width=\"22\" height=\"22\" rx=\"6\" fill=\"url(#g)\"/><rect x=\"1.500\" y=\"1.500\" width=\"21\" height=\"21\" rx=\"5.500\" fill=\"none\" stroke=\"#fff\" stroke-opacity=\".28\"/><g transform=\"translate(12 12) scale(.62) translate(-12 -12)\">{}</g>",
            gradient(color),
            glyph(name, "#fff", 2.5, "round")?
        ),
        Set::Drafting if is_folder => {
            let front = if open {
                "M4 11h20l-3 9H1z"
            } else {
                "M2 9h20v11H2z"
            };
            format!(
                "<path fill=\"#b07a1c\" d=\"M2 4h7.500l2 3H22v13H2z\"/><path fill=\"#e2ae4a\" d=\"{front}\"/>"
            )
        }
        Set::Drafting if is_file(name) => format!(
            "<path fill=\"{}\" d=\"M4.500 2H14l5.500 5.500V22h-15z\"/><path fill=\"{dark}\" d=\"M14 2v5.500h5.500z\"/>{}",
            hex(color),
            ink("#fff", 2., "butt")
        ),
        Set::Stickers => {
            let light = hex(color.lerp_to_gamma(Color32::WHITE, 0.62));
            let around = "stroke=\"#fff\" stroke-width=\"5.500\" stroke-linejoin=\"round\" stroke-linecap=\"round\" fill=\"#fff\"";
            let line = format!(
                "stroke=\"{dark}\" stroke-width=\"1.700\" stroke-linejoin=\"round\" stroke-linecap=\"round\""
            );
            const HEART: &str = "M12 16.800c-2.500-1.700-3.500-2.800-3.500-4.200a1.850 1.850 0 0 1 3.500-.8 1.850 1.850 0 0 1 3.500.8c0 1.400-1 2.500-3.500 4.200z";
            if is_folder {
                // A bag with a heart for a clasp.
                let bag = "M3.500 10a3 3 0 0 1 3-3h11a3 3 0 0 1 3 3v7.500a3.500 3.500 0 0 1-3.500 3.500H7a3.500 3.500 0 0 1-3.500-3.500z";
                let strap = if open {
                    "M7 7C5 1.500 19 1.500 17 7"
                } else {
                    "M8.500 7a3.500 3.500 0 0 1 7 0"
                };
                format!(
                    "<path {around} d=\"{bag}\"/><path stroke=\"#fff\" stroke-width=\"5.500\" fill=\"none\" d=\"{strap}\"/><path {line} fill=\"none\" d=\"{strap}\"/><path {line} fill=\"#ffa9d2\" d=\"{bag}\"/><path fill=\"#fff\" d=\"{HEART}\"/>"
                )
                .replace(&dark, "#c22f7e")
            } else if is_file(name) {
                let sheet = "M5 5.500A2.500 2.500 0 0 1 7.500 3H14l5 5v10.500a2.500 2.500 0 0 1-2.500 2.500h-9A2.500 2.500 0 0 1 5 18.500z";
                format!(
                    "<path {around} d=\"{sheet}\"/><path {line} fill=\"{light}\" d=\"{sheet}\"/>{}",
                    ink(&dark, 1.8, "round")
                )
            } else {
                let mut own = STICKERS.lines();
                let own = own.find_map(|line| line.strip_prefix(name)?.strip_prefix(" | "));
                let shapes = match own {
                    Some(shapes) => shapes,
                    None => lines().find(|(known, ..)| *known == name)?.2,
                };
                let fill = if own.is_some() { &light } else { "none" };
                format!(
                    "<g transform=\"translate(12 12) scale(.88) translate(-12 -12)\"><g stroke=\"#fff\" stroke-width=\"6\" stroke-linejoin=\"round\" stroke-linecap=\"round\" fill=\"none\">{shapes}</g><g stroke=\"{}\" stroke-width=\"2.300\" stroke-linejoin=\"round\" stroke-linecap=\"round\" fill=\"{fill}\">{shapes}</g></g>",
                    hex(color.lerp_to_gamma(Color32::from_rgb(230, 50, 140), 0.35))
                )
            }
        }
        _ => return None,
    };
    let scale = if is_file(name) || is_folder {
        1.12
    } else {
        1.28
    };
    Some((wrap(&drawing), scale))
}

/// A drawing of `objects.txt`, with the colours of its letters.
fn object(name: &str) -> Option<ColorImage> {
    const LETTERS: &str = "#wgybBrRcClLpP";
    const COLORS: [u32; 14] = [
        0x211c18, 0xf8f4d9, 0x99979a, 0xffd674, 0xa56c39, 0x764025, 0xfd6552, 0xa32b30, 0x81f1eb,
        0x209099, 0x81bf3e, 0x407523, 0xc175dc, 0x813e95,
    ];
    let mut lines = OBJECTS.lines().filter(|line| !line.starts_with("# "));
    lines.find(|line| line.split(' ').any(|known| known == name))?;
    let letters = lines.take(10).flat_map(str::chars);
    let color = |letter| {
        let Some(i) = LETTERS.find(letter) else {
            return Color32::TRANSPARENT;
        };
        let [_, r, g, b] = COLORS[i].to_be_bytes();
        Color32::from_rgb(r, g, b)
    };
    Some(ColorImage::new([10, 10], letters.map(color).collect()))
}

/// An image ready to paint.
#[derive(Clone)]
struct Drawn {
    texture: egui::TextureHandle,
    side: f32,
    /// White, to take the colour asked for; otherwise it has its own.
    is_tinted: bool,
}

fn drawn(ctx: &Context, set: Set, name: &str, size: f32, is_plain: bool) -> Option<Drawn> {
    let scale = ctx.pixels_per_point();
    let px = |side: f32| (side * scale).round().max(1.) as u32;
    let id = egui::Id::new(("icon", set, name, px(size), is_plain));
    if let Some(drawn) = ctx.data(|d| d.get_temp::<Drawn>(id)) {
        return Some(drawn);
    }
    let render = |svg: &str, side: f32| super::styles::rasterize(svg.as_bytes(), px(side));
    let own = match set {
        Set::Own(pack) if !is_plain => pack.drawings.get(name),
        _ => None,
    };
    let full = if is_plain { None } else { painted(set, name) };
    let object = (set == Set::Pixels).then(|| object(name)).flatten();
    let options = if object.is_some() {
        TextureOptions::NEAREST
    } else {
        TextureOptions::LINEAR
    };
    let (image, side, is_tinted) = if let Some(svg) = own {
        let svg = std::str::from_utf8(svg).ok()?;
        let least = if let Set::Own(pack) = set {
            pack.least
        } else {
            0.
        };
        let is_tinted = svg.contains("currentColor");
        let svg = svg.replace("currentColor", "#fff");
        // A drawing larger than the grid is larger than the others.
        let side = (size * super::styles::svg_side(&svg)? / 24.).round();
        let side = side.max(least);
        (render(&svg, side)?, side, is_tinted)
    } else if let Some(image) = object {
        // Two points to a pixel in the lists and in the bars.
        (image, size.max(20.), false)
    } else if let Some((svg, larger)) = full {
        let side = (size * larger).round();
        (render(&svg, side)?, side, false)
    } else {
        let (width, ends) = match set {
            Set::Drafting => (1.6, "square"),
            Set::Stickers => (2.5, "round"),
            Set::Tiles => (1.9, "round"),
            Set::Own(pack) if pack.is_square => (pack.width, "square"),
            Set::Own(pack) => (pack.width, "round"),
            _ => (1.75, "round"),
        };
        let own = (set == Set::Stickers && name == "check").then(|| {
            let heart = STICKERS
                .lines()
                .find_map(|line| line.strip_prefix("check | "));
            format!("<g fill=\"#fff\">{}</g>", heart.unwrap_or_default())
        });
        let svg = own.or_else(|| glyph(name, "#fff", width, ends))?;
        (render(&wrap(&svg), size)?, size, true)
    };
    let texture = ctx.load_texture(name, image, options);
    let drawn = Drawn {
        texture,
        side,
        is_tinted,
    };
    ctx.data_mut(|d| d.insert_temp(id, drawn.clone()));
    Some(drawn)
}

/// Draws an icon in the middle of `rect`, as the set in use finishes it.
pub fn paint(painter: &Painter, rect: Rect, name: &str, size: f32, color: Color32) {
    let set = current(painter.ctx()).0;
    draw(painter, rect, set, name, size, color, false);
}

/// The same with no colours of its own: for the bars, where a tile would shout.
pub fn paint_plain(painter: &Painter, rect: Rect, name: &str, size: f32, color: Color32) {
    let set = current(painter.ctx()).0;
    let is_loud = match set {
        Set::Own(pack) => pack.is_plain_in_bars,
        _ => set == Set::Tiles,
    };
    draw(painter, rect, set, name, size, color, is_loud);
}

/// The line drawing, in any set: for the mark of a button with a name.
pub fn paint_line(painter: &Painter, rect: Rect, name: &str, size: f32, color: Color32) {
    draw(painter, rect, Set::Lines, name, size, color, false);
}

/// The same as `paint`, for who joins it with other shapes.
pub fn shapes(ctx: &Context, rect: Rect, name: &str, size: f32, color: Color32) -> Vec<Shape> {
    images(ctx, rect, current(ctx).0, name, size, color, false)
}

fn draw(
    painter: &Painter,
    rect: Rect,
    set: Set,
    name: &str,
    size: f32,
    color: Color32,
    is_plain: bool,
) {
    painter.extend(images(
        painter.ctx(),
        rect,
        set,
        name,
        size,
        color,
        is_plain,
    ));
}

fn images(
    ctx: &Context,
    rect: Rect,
    set: Set,
    name: &str,
    size: f32,
    color: Color32,
    is_plain: bool,
) -> Vec<Shape> {
    let Some(drawn) = drawn(ctx, set, name, size, is_plain) else {
        debug_assert!(false, "no icon called {name}");
        return vec![];
    };
    // Whole pixels keep thin lines sharp.
    let scale = ctx.pixels_per_point();
    let snap = |v: f32| (v * scale).round() / scale;
    let corner = rect.center() - Vec2::splat(drawn.side / 2.);
    let corner = pos2(snap(corner.x), snap(corner.y));
    let place = Rect::from_min_size(corner, Vec2::splat(drawn.side));
    let whole = Rect::from_min_max(pos2(0., 0.), pos2(1., 1.));
    let image = |offset: Vec2, tint: Color32| {
        Shape::image(drawn.texture.id(), place.translate(offset), whole, tint)
    };
    if !drawn.is_tinted {
        let strength = f32::from(color.a()) / 255.;
        return vec![image(Vec2::ZERO, Color32::WHITE.gamma_multiply(strength))];
    }
    let print = match set {
        Set::Drafting => Some(([1.5; 2], 0.75)),
        Set::Own(pack) => pack.print,
        _ => None,
    };
    let print = print.filter(|_| mark(name).is_some());
    let accent = current(ctx).1;
    let under = print.map(|(offset, alpha)| image(offset.into(), accent.gamma_multiply(alpha)));
    under
        .into_iter()
        .chain([image(Vec2::ZERO, color)])
        .collect()
}

#[test]
fn every_icon_draws_something_in_every_set() {
    let ink = |image: &ColorImage| image.pixels.iter().filter(|p| p.a() > 100).count();
    let render = |svg: String| super::styles::rasterize(svg.as_bytes(), 32).unwrap();
    for (name, ..) in lines() {
        let image = render(wrap(&glyph(name, "#fff", 1.75, "round").unwrap()));
        assert!((15..700).contains(&ink(&image)), "{name}: {}", ink(&image));
        for set in [Set::Tiles, Set::Drafting, Set::Stickers] {
            if let Some((svg, _)) = painted(set, name) {
                let count = ink(&render(svg));
                assert!((90..1000).contains(&count), "{set:?} {name}: {count}");
            }
        }
    }
    assert!(glyph("no such icon", "#fff", 1., "round").is_none());
}

#[test]
fn marks_and_objects_belong_to_known_icons() {
    for line in MARKS.lines().filter(|line| !line.starts_with('#')) {
        let name = line.split(' ').next().unwrap();
        assert!(is_known(name) && mark(name).is_some(), "{line}");
    }
    let objects: Vec<&str> = OBJECTS.lines().filter(|l| !l.starts_with("# ")).collect();
    for drawing in objects.chunks(11) {
        for row in &drawing[1..] {
            let is_good = |letter| ".#wgybBrRcClLpP".contains(letter);
            assert!(row.len() == 10 && row.chars().all(is_good), "{row}");
        }
        for name in drawing[0].split(' ') {
            // `run` and `switch` are only in the menus of Blocks.
            assert!(
                is_known(name) || ["run", "switch"].contains(&name),
                "{name}"
            );
            assert_eq!(object(name).unwrap().size, [10, 10]);
        }
    }
    assert!(object("no such object").is_none());
}
