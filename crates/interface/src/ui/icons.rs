//! The icons of the graphical interface.
//!
//! The idea: every icon has a line drawing in `data/icons/line.txt`, in a grid of 24, and
//! a set is a way of finishing it. Lines are drawn in white and take their colour when
//! painted, so a new theme makes no new image. Files and tools also have a colour and a
//! mark (`marks.txt`). A package says how its lines are, and may bring finished drawings.
//!
//! In: a name, a place and a colour. Out: an image, made once per size by resvg.
use egui::{Color32, Context, Painter, Rect, Shape, TextureOptions, Vec2, pos2};
use std::collections::BTreeMap;

const LINES: &str = include_str!("../../data/icons/line.txt");
const MARKS: &str = include_str!("../../data/icons/marks.txt");

/// The size of an icon inside any button.
pub const SIZE: f32 = 18.;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Set {
    #[default]
    Lines,
    /// The same lines, with the colour of each kind of file in the tree.
    Tinted,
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
pub const SETS: [(&str, Set); 2] = [("vector", Set::Lines), ("tinted", Set::Tinted)];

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
    let render = |svg: &str, side: f32| super::styles::rasterize(svg.as_bytes(), px(side), true);
    let own = match set {
        Set::Own(pack) if !is_plain => pack.drawings.get(name),
        _ => None,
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
    } else {
        let (width, ends) = match set {
            Set::Own(pack) if pack.is_square => (pack.width, "square"),
            Set::Own(pack) => (pack.width, "round"),
            _ => (1.75, "round"),
        };
        let svg = glyph(name, "#fff", width, ends)?;
        (render(&wrap(&svg), size)?, size, true)
    };
    let texture = ctx.load_texture(name, image, TextureOptions::LINEAR);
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
    let is_loud = matches!(set, Set::Own(pack) if pack.is_plain_in_bars);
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
    let ink = |image: &egui::ColorImage| image.pixels.iter().filter(|p| p.a() > 100).count();
    let render = |svg: String| super::styles::rasterize(svg.as_bytes(), 32, true).unwrap();
    for (name, ..) in lines() {
        let image = render(wrap(&glyph(name, "#fff", 1.75, "round").unwrap()));
        assert!((15..700).contains(&ink(&image)), "{name}: {}", ink(&image));
    }
    // The drawings of the packages, which say nothing of the icons they do not have.
    let packs = super::styles::icon_sets();
    assert_eq!(packs.len(), 4);
    for (_, pack) in packs {
        for (name, svg) in &pack.drawings {
            let count = ink(&super::styles::rasterize(svg, 32, true).unwrap());
            // A window made of pixels covers the whole square.
            let most = if pack.name == "pixels" { 1025 } else { 1000 };
            assert!((60..most).contains(&count), "{} {name}: {count}", pack.name);
            // `run` and `switch` are only in the menus of Blocks.
            assert!(
                is_known(name) || ["run", "switch"].contains(&name.as_str()),
                "{name}"
            );
        }
    }
    assert!(glyph("no such icon", "#fff", 1., "round").is_none());
}

#[test]
fn marks_belong_to_known_icons() {
    for line in MARKS.lines().filter(|line| !line.starts_with('#')) {
        let name = line.split(' ').next().unwrap();
        assert!(is_known(name) && mark(name).is_some(), "{line}");
    }
}
