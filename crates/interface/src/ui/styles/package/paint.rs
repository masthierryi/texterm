//! What a package draws with: colours that follow the theme, and layers one over the other.
//!
//! The idea: a piece of the interface is a rectangle, and a style says which layers fill
//! it. Each layer finds its own place inside, so the same few kinds make a button of
//! plastic, a cut corner or a wall of stone. In: a rectangle, the palette and what the
//! program knows of the piece. Out: shapes.
use super::read::{Inks, number, numbers};
use crate::theme::{Palette, role};
use egui::{
    Align2, Color32, ColorImage, Context, CornerRadius, Pos2, Rect, Shape, Stroke, StrokeKind,
    TextureHandle, TextureOptions, TextureWrapMode, Vec2, pos2, vec2,
};
use std::{
    collections::BTreeMap,
    sync::{Arc, LazyLock},
};
use toml::{Table, Value};

/// A colour, worked out when it is painted: the theme may change at any moment.
#[derive(Clone, Debug)]
pub enum Ink {
    /// The one the program gives to the piece, with the transparency of the window.
    Given,
    Role(fn(&Palette) -> Color32),
    Fixed(Color32),
    Mixed(Box<Ink>, Box<Ink>, f32),
    Faded(Box<Ink>, f32),
    Solid(Box<Ink>),
    /// As transparent as the window.
    Clear(Box<Ink>),
    /// Black or white, whichever reads better over it.
    On(Box<Ink>),
    /// One for the dark themes and one for the light ones.
    Shade(Box<Ink>, Box<Ink>),
}

fn hex(text: &str) -> Option<Color32> {
    let digits = text.strip_prefix('#')?;
    if !matches!(digits.len(), 6 | 8) || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let value = u32::from_str_radix(digits, 16).ok()?;
    let whole = if digits.len() == 6 {
        value << 8 | 255
    } else {
        value
    };
    let [r, g, b, a] = whole.to_be_bytes();
    Some(Color32::from_rgba_unmultiplied(r, g, b, a))
}

impl Ink {
    pub fn read(value: &Value, inks: &Inks) -> Option<Self> {
        if let Some(name) = value.as_str() {
            return match name {
                "given" => Some(Self::Given),
                "white" => Some(Self::Fixed(Color32::WHITE)),
                "black" => Some(Self::Fixed(Color32::BLACK)),
                "none" => Some(Self::Fixed(Color32::TRANSPARENT)),
                _ => inks
                    .get(name)
                    .cloned()
                    .or_else(|| role(name).map(Self::Role))
                    .or_else(|| hex(name).map(Self::Fixed)),
            };
        }
        let table = value.as_table()?;
        let part = |key: &str| Self::read(table.get(key)?, inks).map(Box::new);
        let share = |key: &str| Some(number(table.get(key)?)?.clamp(0., 1.));
        let known = [
            "dark", "light", "on", "color", "mix", "by", "alpha", "solid", "clear",
        ];
        if !table.keys().all(|key| known.contains(&key.as_str())) {
            return None;
        }
        let mut ink = if table.contains_key("dark") {
            Self::Shade(part("dark")?, part("light")?)
        } else if table.contains_key("on") {
            Self::On(part("on")?)
        } else {
            *part("color")?
        };
        if table.contains_key("mix") {
            ink = Self::Mixed(Box::new(ink), part("mix")?, share("by")?);
        }
        if table.contains_key("alpha") {
            ink = Self::Faded(Box::new(ink), share("alpha")?);
        }
        if table.get("solid").and_then(Value::as_bool) == Some(true) {
            ink = Self::Solid(Box::new(ink));
        }
        if table.get("clear").and_then(Value::as_bool) == Some(true) {
            ink = Self::Clear(Box::new(ink));
        }
        Some(ink)
    }

    pub fn color(&self, p: &Palette, given: Color32) -> Color32 {
        let of = |ink: &Self| ink.color(p, given);
        match self {
            Self::Given => given,
            Self::Role(role) => role(p),
            Self::Fixed(color) => *color,
            Self::Mixed(a, b, by) => of(a).lerp_to_gamma(of(b), *by),
            Self::Faded(ink, alpha) => of(ink).gamma_multiply(*alpha),
            Self::Solid(ink) => of(ink).to_opaque(),
            Self::Clear(ink) => of(ink).gamma_multiply(f32::from(given.a()) / 255.),
            Self::On(ink) => super::contrast(of(ink)),
            Self::Shade(dark, light) => of(if p.is_dark() { dark } else { light }),
        }
    }
}

/// A length in points, or a share of the piece.
#[derive(Clone, Copy, Debug)]
enum Length {
    Points(f32),
    Share(f32),
}

impl Length {
    fn read(value: &Value, low: f32, high: f32) -> Option<Self> {
        if let Some(share) = value.as_str().and_then(|text| text.strip_suffix('%')) {
            let share: f32 = share.trim().parse().ok()?;
            return (0. ..=400.)
                .contains(&share)
                .then_some(Self::Share(share / 100.));
        }
        Some(Self::Points(number(value)?.clamp(low, high)))
    }
    fn of(self, whole: f32) -> f32 {
        match self {
            Self::Points(points) => points,
            Self::Share(share) => whole * share,
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum Radius {
    /// The one the program gives, which may be a choice of the person.
    Given,
    Fixed([f32; 4]),
    /// Half of the height; straight when the person chose straight corners.
    Pill,
}

/// Where a layer is inside the piece.
#[derive(Clone, Copy, Debug)]
struct Place {
    /// From the left, the top, the right and the bottom; below zero it goes out.
    inset: [Length; 4],
    size: [Option<Length>; 2],
    at: Align2,
    offset: Vec2,
}

impl Place {
    fn of(&self, piece: Rect) -> Rect {
        let [left, top, right, bottom] = self.inset;
        let (width, height) = (piece.width(), piece.height());
        let mut room = piece;
        room.min += vec2(left.of(width), top.of(height));
        room.max -= vec2(right.of(width), bottom.of(height));
        if !room.is_positive() {
            return Rect::from_min_size(room.min, Vec2::ZERO);
        }
        let [width, height] = self.size;
        let size = vec2(
            width.map_or(room.width(), |width| width.of(room.width())),
            height.map_or(room.height(), |height| height.of(room.height())),
        );
        self.at
            .align_size_within_rect(size, room)
            .translate(self.offset)
    }
}

/// A PNG or an SVG of the package, already known to be good.
#[derive(Debug)]
pub struct Picture {
    /// Tells the pictures of all the packages apart.
    pub id: u64,
    pub bytes: Vec<u8>,
    pub is_svg: bool,
    pub size: Vec2,
}

/// The pictures of a package by their path.
pub type Pictures = BTreeMap<String, Arc<Picture>>;

/// A part of a picture, in its own points: where it starts and its size.
type Part = [u32; 4];

impl Picture {
    /// The picture, or one part of it, made once.
    fn texture(&self, ctx: &Context, part: Option<Part>, wrap: TextureWrapMode) -> TextureHandle {
        let scale = if self.is_svg {
            ctx.pixels_per_point()
        } else {
            1.
        };
        let id = egui::Id::new(("package", self.id, part, scale.to_bits(), wrap));
        if let Some(texture) = ctx.data(|d| d.get_temp::<TextureHandle>(id)) {
            return texture;
        }
        let image = self.decode(part, scale).unwrap_or_default();
        let options = TextureOptions {
            wrap_mode: wrap,
            ..TextureOptions::LINEAR
        };
        let texture = ctx.load_texture("package", image, options);
        ctx.data_mut(|d| d.insert_temp(id, texture.clone()));
        texture
    }

    fn decode(&self, part: Option<Part>, scale: f32) -> Option<ColorImage> {
        if self.is_svg {
            let side = self.size.max_elem() * scale;
            let whole = super::super::rasterize(&self.bytes, side.round().max(1.) as u32, true)?;
            // The drawing starts at the corner of a square.
            let used = (self.size * scale).round();
            let used = [used.x, used.y].map(|side| (side as usize).clamp(1, whole.width()));
            return Some(whole.region_by_pixels([0, 0], used));
        }
        let image = image::load_from_memory(&self.bytes).ok()?.into_rgba8();
        let [x, y, width, height] = part.unwrap_or([0, 0, image.width(), image.height()]);
        let image = image::imageops::crop_imm(&image, x, y, width, height).to_image();
        let size = [image.width() as usize, image.height() as usize];
        Some(ColorImage::from_rgba_unmultiplied(size, image.as_raw()))
    }
}

#[derive(Clone, Copy, Debug)]
enum Fit {
    /// Over the whole place.
    Stretch,
    /// The edges take a third of the picture and do not stretch.
    Nine,
    /// In tiles of this size, where 0 is the whole side. A mirrored tile turns every other
    /// one over, and there is always a whole number of them.
    Tiles { size: [f32; 2], is_mirrored: bool },
}

#[derive(Clone, Debug)]
enum Kind {
    Fill {
        ink: Ink,
        cut: f32,
        /// The lower edge opens in two arcs that touch the ground.
        is_flared: bool,
    },
    Border {
        ink: Ink,
        /// The lower and the right edges, when they are in the shade.
        shade: Option<Ink>,
        width: f32,
        side: StrokeKind,
        /// The left, the top, the right and the bottom.
        sides: [bool; 4],
        dash: Option<[f32; 2]>,
        cut: f32,
        /// Only the corners, with arms of this length.
        marks: f32,
    },
    Shadow {
        ink: Ink,
        offset: [f32; 2],
        blur: f32,
        spread: f32,
    },
    /// One colour for each corner, by rows; over the window it goes on from piece to piece.
    Gradient {
        inks: Box<[Ink; 4]>,
        is_over_window: bool,
    },
    Image {
        picture: Arc<Picture>,
        part: Option<Part>,
        tint: Ink,
        fit: Fit,
        is_over_window: bool,
    },
    Icon {
        name: String,
        ink: Ink,
        size: f32,
    },
    /// A picture repeated, which empties by steps: `images` go from the empty one to the
    /// full one.
    Meter {
        count: Count,
        images: Vec<Arc<Picture>>,
        pictures: usize,
        is_reversed: bool,
    },
    /// How far the count is from the next `of`.
    Progress {
        count: Count,
        of: usize,
        ink: Ink,
        rest: Ink,
        segments: usize,
        gap: f32,
    },
    /// How many times the count went over `of`.
    Number {
        count: Count,
        of: usize,
        ink: Ink,
        size: f32,
    },
}

#[derive(Clone, Debug)]
pub struct Layer {
    place: Place,
    radius: Radius,
    /// Only over a window that is clear, or only over a solid one.
    when: Option<bool>,
    kind: Kind,
}

/// The keys of each kind, whose first says which kind it is.
pub(super) const KINDS: [&[&str]; 9] = [
    &["fill", "cut", "flare"],
    &[
        "border", "shade", "width", "side", "sides", "dash", "cut", "marks",
    ],
    &["shadow", "blur", "spread"],
    &["gradient", "over"],
    &["image", "part", "tint", "tile", "mirror", "nine", "over"],
    &["icon", "tint", "points"],
    &["meter", "images", "count", "reverse"],
    &["progress", "of", "tint", "rest", "segments", "gap"],
    &["number", "of", "tint", "points"],
];

/// What the program counts, for the pieces that show it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Values {
    pub errors: usize,
    pub warnings: usize,
    pub project_lines: usize,
}

type Count = fn(&Values) -> usize;

fn count(name: &str) -> Option<Count> {
    Some(match name {
        "errors" => |values| values.errors,
        "warnings" => |values| values.warnings,
        "project_lines" => |values| values.project_lines,
        _ => return None,
    })
}

/// How full the picture `index` of a meter is: each unit that is counted takes one step, from
/// the last picture to the first.
fn steps_left(counted: usize, index: usize, pictures: usize, steps: usize) -> usize {
    (pictures * steps)
        .saturating_sub(counted)
        .saturating_sub(steps * index)
        .min(steps)
}
const PLACE: [&str; 6] = ["inset", "size", "at", "offset", "radius", "when"];

const EDGES: [&str; 4] = ["left", "top", "right", "bottom"];
const ANCHORS: [(&str, Align2); 9] = [
    ("top left", Align2::LEFT_TOP),
    ("top", Align2::CENTER_TOP),
    ("top right", Align2::RIGHT_TOP),
    ("left", Align2::LEFT_CENTER),
    ("center", Align2::CENTER_CENTER),
    ("right", Align2::RIGHT_CENTER),
    ("bottom left", Align2::LEFT_BOTTOM),
    ("bottom", Align2::CENTER_BOTTOM),
    ("bottom right", Align2::RIGHT_BOTTOM),
];

impl Layer {
    pub fn read(table: &Table, inks: &Inks, pictures: &Pictures) -> Result<Self, String> {
        let found = |kind: &&&[&str]| table.contains_key(kind[0]);
        let known = KINDS.iter().find(found).ok_or("no known kind of layer")?;
        let is_known =
            |key: &&String| known.contains(&key.as_str()) || PLACE.contains(&key.as_str());
        if let Some(key) = table.keys().find(|key| !is_known(key)) {
            return Err(format!("{key} is not of this layer"));
        }
        let wrong = |key: &str| format!("{key} is not accepted");
        let ink = |key: &str| match table.get(key) {
            Some(value) => Ink::read(value, inks).map(Some).ok_or_else(|| wrong(key)),
            None => Ok(None),
        };
        let amount = |key: &str, usual: f32, low: f32, high: f32| match table.get(key) {
            Some(value) => number(value)
                .map(|value| value.clamp(low, high))
                .ok_or_else(|| wrong(key)),
            None => Ok(usual),
        };
        let flag = |key: &str| match table.get(key) {
            Some(value) => value.as_bool().ok_or_else(|| wrong(key)),
            None => Ok(false),
        };
        let pair = |key: &str| match table.get(key) {
            Some(value) => numbers::<2>(value).map(Some).ok_or_else(|| wrong(key)),
            None => Ok(None),
        };
        let is_over_window = match table.get("over").map(|value| value.as_str()) {
            None => false,
            Some(Some("window")) => true,
            Some(_) => return Err(wrong("over")),
        };
        let offset = pair("offset")?.unwrap_or_default();
        let kind = match known[0] {
            "fill" => Kind::Fill {
                ink: ink("fill")?.unwrap_or(Ink::Given),
                cut: amount("cut", 0., 0., 64.)?,
                is_flared: flag("flare")?,
            },
            "border" => Kind::Border {
                ink: ink("border")?.unwrap_or(Ink::Given),
                shade: ink("shade")?,
                width: amount("width", 1., 0.5, 16.)?,
                side: match table.get("side").map(|value| value.as_str()) {
                    None | Some(Some("inside")) => StrokeKind::Inside,
                    Some(Some("middle")) => StrokeKind::Middle,
                    Some(Some("outside")) => StrokeKind::Outside,
                    Some(_) => return Err(wrong("side")),
                },
                sides: match table.get("sides") {
                    None => [true; 4],
                    Some(value) => {
                        let list = value.as_array().ok_or_else(|| wrong("sides"))?;
                        let names: Vec<_> = list.iter().filter_map(Value::as_str).collect();
                        if names.len() != list.len()
                            || !names.iter().all(|name| EDGES.contains(name))
                        {
                            return Err(wrong("sides"));
                        }
                        EDGES.map(|edge| names.contains(&edge))
                    }
                },
                // A dash of nothing would never reach the end of the line.
                dash: pair("dash")?.map(|dash| dash.map(|length| length.clamp(1., 512.))),
                cut: amount("cut", 0., 0., 64.)?,
                marks: amount("marks", 0., 0., 512.)?,
            },
            "shadow" => Kind::Shadow {
                ink: ink("shadow")?.unwrap_or(Ink::Given),
                offset,
                blur: amount("blur", 0., 0., 64.)?,
                spread: amount("spread", 0., 0., 64.)?,
            },
            "gradient" => {
                let list = table["gradient"].as_array();
                let list = list.ok_or_else(|| wrong("gradient"))?.iter();
                let inks: Option<Vec<Ink>> = list.map(|value| Ink::read(value, inks)).collect();
                let four = match inks.as_deref() {
                    Some([top, bottom]) => {
                        [top.clone(), top.clone(), bottom.clone(), bottom.clone()]
                    }
                    Some([a, b, c, d]) => [a.clone(), b.clone(), c.clone(), d.clone()],
                    _ => return Err(wrong("gradient")),
                };
                Kind::Gradient {
                    inks: Box::new(four),
                    is_over_window,
                }
            }
            "image" => {
                let name = table["image"].as_str().unwrap_or_default();
                let picture = pictures.get(name);
                let picture = picture.ok_or_else(|| format!("there is no image {name}"))?;
                let part = match table.get("part") {
                    None => None,
                    Some(value) => {
                        let part = numbers::<4>(value).ok_or_else(|| wrong("part"))?;
                        let [x, y, width, height] = part;
                        let is_inside = x >= 0.
                            && y >= 0.
                            && width >= 1.
                            && height >= 1.
                            && x + width <= picture.size.x
                            && y + height <= picture.size.y;
                        if !is_inside || picture.is_svg {
                            return Err(wrong("part"));
                        }
                        Some(part.map(|value| value as u32))
                    }
                };
                let is_mirrored = flag("mirror")?;
                let fit = match pair("tile")? {
                    // A tile smaller than this would only be noise, and slow.
                    Some(size) => Fit::Tiles {
                        size: size.map(|side| if side == 0. { 0. } else { side.max(4.) }),
                        is_mirrored,
                    },
                    None if flag("nine")? => Fit::Nine,
                    None => Fit::Stretch,
                };
                Kind::Image {
                    picture: picture.clone(),
                    part,
                    tint: ink("tint")?.unwrap_or(Ink::Fixed(Color32::WHITE)),
                    fit,
                    is_over_window,
                }
            }
            kind @ ("meter" | "progress" | "number") => {
                let count = table[kind].as_str().and_then(count);
                let count = count.ok_or_else(|| wrong(kind))?;
                let of = amount("of", 1., 1., 1e6)? as usize;
                let white = Ink::Fixed(Color32::WHITE);
                match kind {
                    "meter" => {
                        let names = table.get("images").and_then(Value::as_array);
                        let names = names.filter(|names| (2..=9).contains(&names.len()));
                        let images = names.ok_or_else(|| wrong("images"))?.iter();
                        let find = |name: &Value| pictures.get(name.as_str()?).cloned();
                        let images: Option<Vec<_>> = images.map(find).collect();
                        Kind::Meter {
                            count,
                            images: images.ok_or("there is no such image")?,
                            pictures: amount("count", 10., 1., 40.)? as usize,
                            is_reversed: flag("reverse")?,
                        }
                    }
                    "progress" => Kind::Progress {
                        count,
                        of,
                        ink: ink("tint")?.unwrap_or(white),
                        rest: ink("rest")?.unwrap_or(Ink::Fixed(Color32::TRANSPARENT)),
                        segments: amount("segments", 1., 1., 100.)? as usize,
                        gap: amount("gap", 0., 0., 16.)?,
                    },
                    _ => Kind::Number {
                        count,
                        of,
                        ink: ink("tint")?.unwrap_or(white),
                        size: amount("points", 13., 4., 64.)?,
                    },
                }
            }
            _ => {
                let name = table["icon"].as_str().unwrap_or_default();
                if !crate::ui::icons::is_known(name) {
                    return Err(format!("there is no icon {name}"));
                }
                Kind::Icon {
                    name: name.to_owned(),
                    ink: ink("tint")?.unwrap_or(Ink::Role(|p| p.fg)),
                    size: amount("points", crate::ui::icons::SIZE, 4., 64.)?,
                }
            }
        };
        let inset = match table.get("inset") {
            None => [Length::Points(0.); 4],
            Some(value) => {
                let one = std::slice::from_ref(value);
                let list = value.as_array().map_or(one, Vec::as_slice);
                let sides = list.iter().map(|side| Length::read(side, -64., 512.));
                match sides.collect::<Option<Vec<_>>>().as_deref() {
                    Some([all]) => [*all; 4],
                    Some([x, y]) => [*x, *y, *x, *y],
                    Some([left, top, right, bottom]) => [*left, *top, *right, *bottom],
                    _ => return Err(wrong("inset")),
                }
            }
        };
        let when = match table.get("when").map(|value| value.as_str()) {
            None => None,
            Some(Some("clear")) => Some(true),
            Some(Some("solid")) => Some(false),
            Some(_) => return Err(wrong("when")),
        };
        let size = match table.get("size") {
            None => [None; 2],
            Some(value) => {
                let list = value.as_array().filter(|list| list.len() == 2);
                let list = list.ok_or_else(|| wrong("size"))?;
                let side = |value: &Value| match value.as_str() {
                    Some("full") => Ok(None),
                    _ => Length::read(value, 0., 4096.)
                        .map(Some)
                        .ok_or_else(|| wrong("size")),
                };
                [side(&list[0])?, side(&list[1])?]
            }
        };
        let at = match table.get("at") {
            None => Align2::CENTER_CENTER,
            Some(value) => {
                let place = ANCHORS
                    .iter()
                    .find(|(name, _)| value.as_str() == Some(name));
                place.ok_or_else(|| wrong("at"))?.1
            }
        };
        let radius = match table.get("radius") {
            None => Radius::Given,
            Some(value) if value.as_str() == Some("pill") => Radius::Pill,
            Some(value) => {
                let all = number(value).map(|all| [all; 4]);
                let read = all.or_else(|| numbers::<4>(value));
                let read = read.ok_or_else(|| wrong("radius"))?;
                Radius::Fixed(read.map(|value| value.clamp(0., 255.)))
            }
        };
        // The offset of a shadow is its own.
        let offset = if matches!(kind, Kind::Shadow { .. }) {
            [0.; 2]
        } else {
            offset
        };
        Ok(Self {
            place: Place {
                inset,
                size,
                at,
                offset: offset.map(|value| value.clamp(-512., 512.)).into(),
            },
            radius,
            when,
            kind,
        })
    }

    /// The shadow it is, for who paints it apart from the piece.
    pub fn shadow(&self, p: &Palette) -> Option<egui::Shadow> {
        let Kind::Shadow {
            ink,
            offset,
            blur,
            spread,
        } = &self.kind
        else {
            return None;
        };
        Some(egui::Shadow {
            offset: offset.map(|value| value.clamp(-127., 127.) as i8),
            blur: *blur as u8,
            spread: *spread as u8,
            color: ink.color(p, Color32::BLACK),
        })
    }

    /// The colour at one point of the window, for a layer that covers it whole.
    pub fn color_at(&self, scope: &Scope, at: Pos2) -> Option<Color32> {
        match &self.kind {
            Kind::Fill { ink, .. } => Some(scope.color(ink)),
            Kind::Gradient { inks, .. } => {
                let share = (at - scope.window.min) / scope.window.size().max(Vec2::splat(1.));
                let inks = inks.each_ref().map(|ink| scope.color(ink));
                Some(between(inks, share))
            }
            _ => None,
        }
    }
}

fn between([a, b, c, d]: [Color32; 4], share: Vec2) -> Color32 {
    a.lerp_to_gamma(b, share.x)
        .lerp_to_gamma(c.lerp_to_gamma(d, share.x), share.y)
}

/// What the program knows of the piece it asks for.
#[derive(Clone, Copy)]
pub struct Scope<'a> {
    pub ctx: &'a Context,
    pub p: Palette,
    pub given: Color32,
    pub corners: CornerRadius,
    /// The person chose straight corners for the interface.
    pub is_straight: bool,
    /// The whole window, for what goes on from one piece to the next.
    pub window: Rect,
    /// How much of the piece is seen, while it appears or goes.
    pub seen: f32,
    pub values: Values,
}

impl Scope<'_> {
    pub fn color(&self, ink: &Ink) -> Color32 {
        let color = ink.color(&self.p, self.given);
        if self.seen < 1. {
            color.gamma_multiply(self.seen.max(0.))
        } else {
            color
        }
    }
}

/// A rectangle with its lower right corner cut.
fn cut_corner(rect: Rect, size: f32) -> Vec<Pos2> {
    let size = size.min(rect.width()).min(rect.height());
    vec![
        rect.left_top(),
        rect.right_top(),
        pos2(rect.right(), rect.bottom() - size),
        pos2(rect.right() - size, rect.bottom()),
        rect.left_bottom(),
    ]
}

/// The lower edge opens in two arcs that touch the ground of the tab. Each piece is convex,
/// also in the hollow curves of the whole outline.
fn flared(rect: Rect, fill: Color32) -> Shape {
    let r = (rect.height() * 0.23).min(rect.width() / 4.);
    let top = CornerRadius {
        nw: r as u8,
        ne: r as u8,
        ..Default::default()
    };
    let mut mesh = egui::Mesh::default();
    for (edge, side) in [(rect.left_bottom(), -1.), (rect.right_bottom(), 1.)] {
        let start = mesh.vertices.len() as u32;
        mesh.colored_vertex(edge, fill);
        for i in 0..=8 {
            let (sin, cos) = (std::f32::consts::FRAC_PI_2 * i as f32 / 8.).sin_cos();
            mesh.colored_vertex(edge + vec2(side * (1. - cos), sin - 1.) * r, fill);
            if i > 0 {
                mesh.add_triangle(start, start + i, start + i + 1);
            }
        }
    }
    Shape::Vec(vec![Shape::rect_filled(rect, top, fill), Shape::mesh(mesh)])
}

/// Two lines at each corner, on whole pixels.
fn corner_marks(rect: Rect, length: f32, line: Stroke) -> Vec<Shape> {
    let corners = [
        (rect.left_top(), 1., 1.),
        (rect.right_top(), -1., 1.),
        (rect.left_bottom(), 1., -1.),
        (rect.right_bottom(), -1., -1.),
    ];
    let marks = corners.into_iter().flat_map(|(corner, x, y)| {
        let corner = pos2(corner.x.round() + 0.5, corner.y.round() + 0.5);
        let across = [corner, corner + vec2(length * x, 0.)];
        let down = [corner, corner + vec2(0., length * y)];
        [across, down].map(|points| Shape::line_segment(points, line))
    });
    marks.collect()
}

/// The chosen edges, each one a band of the width of the line. With `is_lit` the first two
/// leave the corners to the other two.
fn edges(
    rect: Rect,
    sides: [bool; 4],
    width: f32,
    is_lit: bool,
) -> impl Iterator<Item = (usize, Rect)> {
    let light = if is_lit {
        rect.with_max_x(rect.right() - width)
            .with_max_y(rect.bottom() - width)
    } else {
        rect
    };
    let bands = [
        light.with_max_x(rect.left() + width),
        light.with_max_y(rect.top() + width),
        rect.with_min_x(rect.right() - width),
        rect.with_min_y(rect.bottom() - width),
    ];
    let bands = bands.into_iter().enumerate();
    bands.filter(move |(i, _)| sides[*i])
}

/// Four colours that blend over `rect`.
fn blend(rect: Rect, colors: [Color32; 4]) -> Shape {
    let mut mesh = egui::Mesh::default();
    let corners = [
        rect.left_top(),
        rect.right_top(),
        rect.left_bottom(),
        rect.right_bottom(),
    ];
    for (corner, color) in corners.into_iter().zip(colors) {
        mesh.colored_vertex(corner, color);
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 2, 3);
    Shape::mesh(mesh)
}

static WHOLE: LazyLock<Rect> = LazyLock::new(|| Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)));

/// The shapes of `layers` over `piece`, from the bottom to the top.
pub fn draw(layers: &[Layer], scope: &Scope, piece: Rect) -> Vec<Shape> {
    let mut shapes = vec![];
    for layer in layers {
        let rect = layer.place.of(piece);
        let is_clear = scope.given.a() < 255;
        if !rect.is_positive() || layer.when.is_some_and(|clear| clear != is_clear) {
            continue;
        }
        let corners = match layer.radius {
            Radius::Given => scope.corners,
            Radius::Fixed([nw, ne, sw, se]) => CornerRadius {
                nw: nw as u8,
                ne: ne as u8,
                sw: sw as u8,
                se: se as u8,
            },
            Radius::Pill if scope.is_straight => CornerRadius::ZERO,
            Radius::Pill => (rect.height() / 2.).into(),
        };
        match &layer.kind {
            Kind::Fill {
                ink,
                cut,
                is_flared,
            } => {
                let fill = scope.color(ink);
                shapes.push(if *is_flared {
                    flared(rect, fill)
                } else if *cut > 0. {
                    Shape::convex_polygon(cut_corner(rect, *cut), fill, Stroke::NONE)
                } else {
                    Shape::rect_filled(rect, corners, fill)
                });
            }
            Kind::Border {
                ink,
                shade,
                width,
                side,
                sides,
                dash,
                cut,
                marks,
            } => {
                let color = scope.color(ink);
                let line = Stroke::new(*width, color);
                if *marks > 0. {
                    shapes.extend(corner_marks(rect, *marks, line));
                } else if *cut > 0. {
                    shapes.push(Shape::closed_line(cut_corner(rect, *cut), line));
                } else if let Some([length, gap]) = dash {
                    for (i, band) in edges(rect, *sides, *width, false) {
                        let points = match i {
                            0 | 2 => [band.center_top(), band.center_bottom()],
                            _ => [band.left_center(), band.right_center()],
                        };
                        shapes.extend(Shape::dashed_line(&points, line, *length, *gap));
                    }
                } else if *sides == [true; 4] && shade.is_none() {
                    shapes.push(Shape::rect_stroke(rect, corners, line, *side));
                } else {
                    let shade = shade.as_ref().map_or(color, |ink| scope.color(ink));
                    let is_lit = shade != color;
                    for (i, band) in edges(rect, *sides, *width, is_lit) {
                        let color = if i > 1 { shade } else { color };
                        shapes.push(Shape::rect_filled(band, 0., color));
                    }
                }
            }
            Kind::Shadow { .. } => {
                if let Some(mut shadow) = layer.shadow(&scope.p) {
                    shadow.color = shadow.color.gamma_multiply(scope.seen.clamp(0., 1.));
                    shapes.push(shadow.as_shape(rect, corners).into());
                }
            }
            Kind::Gradient {
                inks,
                is_over_window,
            } => {
                let whole = if *is_over_window { scope.window } else { rect };
                let inks = inks.each_ref().map(|ink| scope.color(ink));
                let at = |corner: Pos2| {
                    between(
                        inks,
                        (corner - whole.min) / whole.size().max(Vec2::splat(1.)),
                    )
                };
                shapes.push(blend(
                    rect,
                    [
                        at(rect.left_top()),
                        at(rect.right_top()),
                        at(rect.left_bottom()),
                        at(rect.right_bottom()),
                    ],
                ));
            }
            Kind::Image {
                picture,
                part,
                tint,
                fit,
                is_over_window,
            } => {
                let tint = scope.color(tint);
                let wrap = match fit {
                    Fit::Tiles {
                        is_mirrored: true, ..
                    } => TextureWrapMode::MirroredRepeat,
                    Fit::Tiles { .. } => TextureWrapMode::Repeat,
                    _ => TextureWrapMode::ClampToEdge,
                };
                let texture = picture.texture(scope.ctx, *part, wrap);
                match fit {
                    Fit::Stretch => {
                        shapes.push(Shape::image(texture.id(), rect, *WHOLE, tint));
                    }
                    Fit::Nine => {
                        let size =
                            part.map_or(picture.size, |[_, _, w, h]| vec2(w as f32, h as f32));
                        let parts = super::super::nine_slice_parts(rect, size).into_iter();
                        let parts = parts.filter(|(target, _)| target.is_positive());
                        shapes.extend(parts.map(|(target, source)| {
                            Shape::image(texture.id(), target, source, tint)
                        }));
                    }
                    Fit::Tiles { size, is_mirrored } => {
                        let side = |size: f32, room: f32| match size {
                            0. => room,
                            size if *is_mirrored => room / (room / size).round().max(1.),
                            size => size,
                        };
                        let tile = vec2(side(size[0], rect.width()), side(size[1], rect.height()));
                        // Neighbours that start at the corner of the window have no seam.
                        let start = if *is_over_window {
                            Pos2::ZERO
                        } else {
                            rect.min
                        };
                        let uv = Rect::from_min_max(
                            ((rect.min - start) / tile).to_pos2(),
                            ((rect.max - start) / tile).to_pos2(),
                        );
                        shapes.push(Shape::image(texture.id(), rect, uv, tint));
                    }
                }
            }
            Kind::Icon { name, ink, size } => {
                let color = scope.color(ink);
                shapes.extend(crate::ui::icons::shapes(
                    scope.ctx, rect, name, *size, color,
                ));
            }
            Kind::Meter {
                count,
                images,
                pictures,
                is_reversed,
            } => {
                let counted = count(&scope.values);
                let width = rect.width() / *pictures as f32;
                for i in 0..*pictures {
                    let left = steps_left(counted, i, *pictures, images.len() - 1);
                    let place = if *is_reversed { pictures - 1 - i } else { i };
                    let place = rect.min + vec2(width * place as f32, 0.);
                    let place = Rect::from_min_size(place, vec2(width, rect.height()));
                    let wrap = TextureWrapMode::ClampToEdge;
                    let texture = images[left].texture(scope.ctx, None, wrap);
                    let tint = scope.color(&Ink::Fixed(Color32::WHITE));
                    shapes.push(Shape::image(texture.id(), place, *WHOLE, tint));
                }
            }
            Kind::Progress {
                count,
                of,
                ink,
                rest,
                segments,
                gap,
            } => {
                let share = (count(&scope.values) % of) as f32 / *of as f32;
                let step = (rect.width() + gap) / *segments as f32;
                for i in 0..*segments {
                    let left = rect.left() + step * i as f32;
                    let segment = rect.with_min_x(left).with_max_x(left + step - gap);
                    shapes.push(Shape::rect_filled(segment, corners, scope.color(rest)));
                    let part = (share * *segments as f32 - i as f32).clamp(0., 1.);
                    if part > 0. {
                        let full = segment.with_max_x(left + segment.width() * part);
                        shapes.push(Shape::rect_filled(full, corners, scope.color(ink)));
                    }
                }
            }
            Kind::Number {
                count,
                of,
                ink,
                size,
            } => {
                let text = (count(&scope.values) / of).to_string();
                // Four digits take the room of three.
                let size = size * (3. / text.len() as f32).min(1.);
                let font = crate::ui::fonts::strong(scope.ctx, size);
                let color = scope.color(ink);
                shapes.push(scope.ctx.fonts_mut(|fonts| {
                    let at = Align2::CENTER_CENTER;
                    Shape::text(fonts, rect.center(), at, text, font, color)
                }));
            }
        }
    }
    shapes
}

#[test]
fn each_problem_takes_one_step_of_a_meter() {
    for counted in 0..=25 {
        let left: usize = (0..10).map(|i| steps_left(counted, i, 10, 2)).sum();
        assert_eq!(left, 20usize.saturating_sub(counted));
        assert!((0..10).all(|i| steps_left(counted, i, 10, 2) <= 2));
    }
    assert_eq!(steps_left(1, 9, 10, 2), 1);
    assert_eq!(steps_left(19, 0, 10, 2), 1);
}

#[test]
fn an_open_tab_meets_the_editor_on_both_sides() {
    let rect = Rect::from_min_size(pos2(20., 10.), vec2(120., 28.));
    let Shape::Vec(parts) = flared(rect, Color32::WHITE) else {
        panic!()
    };
    let Shape::Mesh(base) = &parts[1] else {
        panic!()
    };
    assert!(base.is_valid());
    for side in [rect.left(), rect.right()] {
        let corner = pos2(side, rect.bottom());
        assert!(base.vertices.iter().any(|v| v.pos == corner));
    }
    assert!(base.vertices.iter().any(|v| v.pos.x < rect.left()));
    assert!(base.vertices.iter().any(|v| v.pos.x > rect.right()));
    assert!(base.vertices.iter().all(|v| v.pos.y <= rect.bottom()));
}

#[test]
fn colours_follow_the_theme() {
    let dark = crate::theme::find("Code Dark").unwrap();
    let light = crate::theme::find("Code Light").unwrap();
    let inks = Inks::from([("candy".to_owned(), Ink::Role(|p| p.accent))]);
    let read = |text: &str| {
        let table: Table = format!("ink = {text}").parse().unwrap();
        Ink::read(&table["ink"], &inks)
    };
    let of = |text: &str, p: &Palette| read(text).unwrap().color(p, Color32::RED);
    assert_eq!(of("\"accent\"", &dark), dark.accent);
    assert_eq!(of("\"candy\"", &light), light.accent);
    assert_eq!(of("\"given\"", &dark), Color32::RED);
    assert_eq!(of("\"#11223344\"", &dark).a(), 0x44);
    let shade = "{ dark = \"white\", light = { color = \"bg\", mix = \"fg\", by = 0.5 } }";
    assert_eq!(of(shade, &dark), Color32::WHITE);
    assert_eq!(of(shade, &light), light.bg.lerp_to_gamma(light.fg, 0.5));
    assert_eq!(of("{ on = \"white\" }", &dark), Color32::from_gray(20));
    for wrong in [
        "\"no such\"",
        "\"#12\"",
        "\"#ção123\"",
        "3",
        "{ color = \"bg\", mix = \"fg\" }",
        "{ dark = \"bg\" }",
        "{ color = \"bg\", what = 1 }",
    ] {
        assert!(read(wrong).is_none(), "{wrong}");
    }
}
