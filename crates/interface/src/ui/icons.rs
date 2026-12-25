//! The icons of the graphical interface, in five sets, one for each style.
//!
//! The idea: every icon has a line drawing in `data/icons/line.txt`, in a grid of 24, and
//! a set is a way of finishing it. Lines are drawn in white and take their colour when
//! painted, so a new theme makes no new image. Files and tools also have a colour and a
//! mark (`marks.txt`), and a set may paint those in full: a tile with a white glyph, a
//! drawing out of register, a sticker, or 16 by 16 pixels drawn by hand (`pixel.txt`).
//!
//! In: a name, a place and a colour. Out: an image, made once per size by resvg.
use egui::{Color32, ColorImage, Context, Painter, Rect, TextureOptions, Vec2, pos2, vec2};

const LINES: &str = include_str!("../../data/icons/line.txt");
const MARKS: &str = include_str!("../../data/icons/marks.txt");
const STICKERS: &str = include_str!("../../data/icons/sticker.txt");
const PIXELS: &str = include_str!("../../data/icons/pixel.txt");

/// The size of an icon inside any button.
pub const SIZE: f32 = 18.;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Set {
    #[default]
    Lines,
    /// White glyphs on coloured tiles; files are coloured sheets.
    Tiles,
    /// Square ends, and the accent colour printed a little off the line.
    Drafting,
    /// Pixels.
    Pixels,
    /// Thick round lines with a white border, as cut stickers.
    Stickers,
}

/// The names of the sets in `icon_style`.
pub const SETS: [(&str, Set); 5] = [
    ("vector", Set::Lines),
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

/// A drawing of `pixel.txt`, with the colours of its letters.
fn pixels(name: &str) -> Option<ColorImage> {
    let mut lines = PIXELS.lines();
    let title = lines.find_map(|line| {
        let rest = line.strip_prefix('@')?.strip_prefix(name)?;
        (rest.is_empty() || rest.starts_with(" = ")).then_some(rest)
    })?;
    if let Some((other, swaps)) = title.strip_prefix(" = ").and_then(|t| t.split_once(' ')) {
        let mut image = pixels(other)?;
        for swap in swaps.split(' ') {
            let mut letters = swap.split(':').filter_map(|s| tone(s.chars().next()?));
            let (from, to) = (letters.next()?, letters.next()?);
            image
                .pixels
                .iter_mut()
                .filter(|p| **p == from)
                .for_each(|p| *p = to);
        }
        return Some(image);
    }
    let rows: Vec<&str> = lines.take(16).collect();
    let letters = rows.iter().flat_map(|row| row.chars());
    let colors = letters.map(|letter| tone(letter).unwrap_or(Color32::TRANSPARENT));
    Some(ColorImage::new([16, 16], colors.collect()))
}

fn tone(letter: char) -> Option<Color32> {
    const TONES: [(char, u32); 25] = [
        ('w', 0xf4f1ea),
        ('W', 0xc9c4bb),
        ('g', 0x9a948b),
        ('G', 0x5d5850),
        ('k', 0x1c1714),
        ('t', 0xb5803f),
        ('T', 0xd9a765),
        ('b', 0x855426),
        ('B', 0x4c2f15),
        ('r', 0xd8462f),
        ('R', 0x8c281b),
        ('o', 0xea8a28),
        ('y', 0xf6cf42),
        ('Y', 0xfbe9a4),
        ('e', 0x5cab37),
        ('E', 0x38701f),
        ('l', 0xa0e35e),
        ('c', 0x58d5d3),
        ('C', 0x2b918f),
        ('u', 0x4a7ade),
        ('U', 0x2d478c),
        ('p', 0x9c58d3),
        ('P', 0x5e2e87),
        ('n', 0x3f6fd0),
        ('N', 0x29488c),
    ];
    let (_, value) = TONES.iter().find(|(known, _)| *known == letter)?;
    let [_, r, g, b] = value.to_be_bytes();
    Some(Color32::from_rgb(r, g, b))
}

/// The line drawing in `side` by `side` hard pixels, white.
fn rough(name: &str, side: u32) -> Option<ColorImage> {
    let svg = wrap(&glyph(name, "#fff", 2.7, "round")?);
    let mut image = super::styles::rasterize(svg.as_bytes(), side)?;
    for pixel in &mut image.pixels {
        let is_on = pixel.a() > 105;
        *pixel = if is_on {
            Color32::WHITE
        } else {
            Color32::TRANSPARENT
        };
    }
    Some(image)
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
    let full = if is_plain { None } else { painted(set, name) };
    let is_big = size > 16.;
    let (image, side, is_tinted) = if set == Set::Pixels {
        // Two points to a pixel, and one in the small icons of the lists.
        match pixels(name) {
            Some(image) => (image, if is_big { 32. } else { 16. }, false),
            None => {
                let count = if is_big { 12 } else { 8 };
                (rough(name, count)?, count as f32 * 2., true)
            }
        }
    } else if let Some((svg, larger)) = full {
        let side = (size * larger).round();
        (render(&svg, side)?, side, false)
    } else {
        let (width, ends) = match set {
            Set::Drafting => (1.6, "square"),
            Set::Stickers => (2.5, "round"),
            Set::Tiles => (1.9, "round"),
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
    let options = if set == Set::Pixels {
        TextureOptions::NEAREST
    } else {
        TextureOptions::LINEAR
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
    draw(painter, rect, name, size, color, false);
}

/// The same with no colours of its own: for the bars, where a tile would shout.
pub fn paint_plain(painter: &Painter, rect: Rect, name: &str, size: f32, color: Color32) {
    draw(painter, rect, name, size, color, true);
}

fn draw(painter: &Painter, rect: Rect, name: &str, size: f32, color: Color32, is_plain: bool) {
    let ctx = painter.ctx();
    let Current(set, accent) = current(ctx);
    // Only the tiles are too loud for a bar.
    let is_plain = is_plain && set == Set::Tiles;
    let Some(drawn) = drawn(ctx, set, name, size, is_plain) else {
        debug_assert!(false, "no icon called {name}");
        return;
    };
    // Whole pixels keep thin lines sharp.
    let scale = ctx.pixels_per_point();
    let snap = |v: f32| (v * scale).round() / scale;
    let corner = rect.center() - Vec2::splat(drawn.side / 2.);
    let corner = pos2(snap(corner.x), snap(corner.y));
    let place = Rect::from_min_size(corner, Vec2::splat(drawn.side));
    let whole = Rect::from_min_max(pos2(0., 0.), pos2(1., 1.));
    let image = |offset: Vec2, tint: Color32| {
        painter.image(drawn.texture.id(), place.translate(offset), whole, tint);
    };
    if !drawn.is_tinted {
        let strength = f32::from(color.a()) / 255.;
        image(Vec2::ZERO, Color32::WHITE.gamma_multiply(strength));
        return;
    }
    if set == Set::Drafting && mark(name).is_some() {
        image(vec2(1.5, 1.5), accent.gamma_multiply(0.75));
    }
    if set == Set::Pixels && size > 16. {
        let shade = Color32::from_black_alpha(color.a() / 5);
        image(vec2(2., 2.), shade);
    }
    image(Vec2::ZERO, color);
}

#[test]
fn every_icon_draws_something_in_every_set() {
    let ink = |image: &ColorImage| image.pixels.iter().filter(|p| p.a() > 100).count();
    let render = |svg: String| super::styles::rasterize(svg.as_bytes(), 32).unwrap();
    for (name, ..) in lines() {
        let image = render(wrap(&glyph(name, "#fff", 1.75, "round").unwrap()));
        assert!((15..700).contains(&ink(&image)), "{name}: {}", ink(&image));
        assert!(ink(&rough(name, 12).unwrap()) > 3, "{name}");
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
fn marks_and_pixels_belong_to_known_icons() {
    let is_known = |name: &str| lines().any(|(known, ..)| known == name);
    for line in MARKS.lines().filter(|line| !line.starts_with('#')) {
        let name = line.split(' ').next().unwrap();
        assert!(is_known(name) && mark(name).is_some(), "{line}");
    }
    for line in PIXELS.lines().filter(|line| line.starts_with('@')) {
        let name = line[1..].split(' ').next().unwrap();
        let image = pixels(name).unwrap();
        assert!(is_known(name) && image.size == [16, 16], "{line}");
    }
    for line in PIXELS.lines().filter(|line| !line.starts_with(['#', '@'])) {
        let letters = line.chars().filter(|c| *c != '.');
        assert!(
            line.len() == 16 && letters.clone().all(|c| tone(c).is_some()),
            "{line}"
        );
    }
    assert_ne!(
        pixels("tex").unwrap().pixels,
        pixels("package").unwrap().pixels
    );
}
