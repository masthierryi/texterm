//! Emoji in colors, in every text of the interface.
//!
//! egui draws emoji as letters, in a single color. The idea: at the end of the frame,
//! with everything drawn, each emoji found in a text loses its letter and gets the
//! picture of the emoji font of the system in the same place. The measure of the text
//! does not change; cursor, selection and line wrapping know nothing. A text without a
//! byte `E2` or greater, as almost all, is not even read; a screen full of text costs 17
//! µs for each frame, and 35 µs with 90 emoji in it.
//!
//! In: the shapes of the frame. Out: the same, with the pictures on top. Without an emoji
//! font in the system, the text stays as egui made it.
use egui::{
    Color32, ColorImage, Context, FullOutput, Rect, Shape, TextureHandle, epaint::ClippedShape,
};
use skrifa::{
    FontRef, GlyphId16, MetadataProvider,
    raw::{TableProvider, tables::gsub::SubstitutionSubtables},
};
use std::{
    collections::HashMap,
    ops::Range,
    path::PathBuf,
    sync::{Arc, OnceLock},
};
use vello_cpu::{
    Glyph, Pixmap, RenderContext, Resources,
    peniko::{Blob, FontData},
};

const VARIANT: char = '\u{fe0f}';
const JOINER: char = '\u{200d}';

#[derive(Default)]
pub struct Emoji {
    font: OnceLock<Option<FontData>>,
    /// By sequence and size in pixels. `None`: the font does not have it.
    figures: HashMap<(String, u32), Option<TextureHandle>>,
}

impl egui::Plugin for Emoji {
    fn debug_name(&self) -> &'static str {
        "emoji"
    }

    fn output_hook(&mut self, ctx: &Context, output: &mut FullOutput) {
        let mut at = 0;
        while at < output.shapes.len() {
            let mut figures = Vec::new();
            self.color(ctx, &mut output.shapes[at].shape, &mut figures);
            if !figures.is_empty() {
                let clip_rect = output.shapes[at].clip_rect;
                let shape = Shape::Vec(figures);
                at += 1;
                output.shapes.insert(at, ClippedShape { clip_rect, shape });
            }
            at += 1;
        }
    }
}

impl Emoji {
    /// Removes the letters of the emoji of each text and gathers the pictures.
    fn color(&mut self, ctx: &Context, shape: &mut Shape, figures: &mut Vec<Shape>) {
        let text = match shape {
            Shape::Vec(shapes) => {
                shapes
                    .iter_mut()
                    .for_each(|shape| self.color(ctx, shape, figures));
                return;
            }
            Shape::Text(text) if text.angle == 0. => text,
            _ => return,
        };
        if text.galley.text().bytes().all(|byte| byte < 0xe2) {
            return;
        }
        let scale = ctx.pixels_per_point();
        let tint = Color32::WHITE.gamma_multiply(text.opacity_factor);
        let source = text.galley.job.clone();
        let mut chars = source.text.chars();
        for row in 0..text.galley.rows.len() {
            let placed = &text.galley.rows[row];
            let glyphs = &placed.row.glyphs;
            // One glyph for each letter, but in a sequence they all claim to be the
            // first.
            let line: Vec<char> = chars.by_ref().take(glyphs.len()).collect();
            if placed.ends_with_newline {
                chars.next();
            }
            let origin = text.pos + placed.pos.to_vec2();
            let mut hidden = Vec::new();
            for range in sequences(&line) {
                let name = line[range.clone()].iter().collect();
                let glyphs = &glyphs[range];
                let area = glyphs.iter().map(egui::epaint::text::Glyph::logical_rect);
                let area = area.reduce(Rect::union).unwrap_or(Rect::NOTHING);
                // An emoji the text font does not have takes less than it should.
                let side = (area.width() * 1.6)
                    .min(glyphs[0].font_height * 0.88)
                    .max(1.);
                let Some(figure) = self.figure(ctx, name, (side * scale).round() as u32) else {
                    continue;
                };
                let place = Rect::from_center_size(area.center(), egui::Vec2::splat(side));
                let place = place.translate(origin.to_vec2());
                let whole = Rect::from_min_max(egui::pos2(0., 0.), egui::pos2(1., 1.));
                figures.push(Shape::image(figure, place, whole, tint));
                let drawn = glyphs.iter().filter(|glyph| !glyph.uv_rect.is_nothing());
                hidden.extend(drawn.map(|glyph| glyph.first_vertex as usize));
            }
            if hidden.is_empty() {
                continue;
            }
            // Four corners at the same point paint nothing.
            let row = Arc::make_mut(&mut Arc::make_mut(&mut text.galley).rows[row].row);
            for first in hidden {
                let corners = &mut row.visuals.mesh.vertices[first..first + 4];
                let point = corners[0].pos;
                corners.iter_mut().for_each(|corner| corner.pos = point);
            }
        }
    }

    /// A new picture only exists for the graphics card in the next frame; until then the
    /// letter stays.
    fn figure(&mut self, ctx: &Context, name: String, pixels: u32) -> Option<egui::TextureId> {
        let key = (name, pixels);
        if let Some(known) = self.figures.get(&key) {
            return known.as_ref().map(TextureHandle::id);
        }
        let font = self.font.get_or_init(system_font).as_ref();
        let image = font.and_then(|font| draw(font, &key.0, pixels as u16));
        let texture = image.map(|image| ctx.load_texture("emoji", image, Default::default()));
        if texture.is_some() {
            ctx.request_repaint();
        }
        self.figures.insert(key, texture);
        None
    }
}

/// The stretches that are emoji: one, with its variant, the skin tone and the ones tied
/// to it; or the two letters of a flag.
fn sequences(text: &[char]) -> Vec<Range<usize>> {
    let is_letter = |c: &char| ('\u{1f1e6}'..='\u{1f1ff}').contains(c);
    let is_tone = |c: &char| ('\u{1f3fb}'..='\u{1f3ff}').contains(c);
    let mut found = Vec::new();
    let mut at = 0;
    while at < text.len() {
        let start = at;
        at += 1;
        let is_chosen = text.get(at) == Some(&VARIANT) && text[start] > '\u{ff}';
        if is_letter(&text[start]) {
            if !text.get(at).is_some_and(is_letter) {
                continue;
            }
            at += 1;
        } else if is_emoji(text[start]) || is_chosen {
            loop {
                while text.get(at).is_some_and(|c| *c == VARIANT || is_tone(c)) {
                    at += 1;
                }
                if text.get(at) != Some(&JOINER) || at + 1 >= text.len() {
                    break;
                }
                at += 2;
            }
        } else {
            continue;
        }
        found.push(start..at);
    }
    found
}

/// The ones Unicode orders to draw in colors even without the variant. The others, such
/// as ☀ and ✔, are text symbols and only change when it is asked for.
fn is_emoji(c: char) -> bool {
    const BASIC: &str = "⌚⌛⏩⏪⏫⏬⏰⏳◽◾☔☕♈♉♊♋♌♍♎♏♐♑♒♓♿⚓⚡⚪⚫⚽⚾⛄⛅⛎⛔⛪⛲⛳⛵⛺⛽✅✊✋✨❌❎❓❔❕❗➕➖➗➰➿⬛⬜⭐⭕";
    const TEXT: [Range<u32>; 5] = [
        0x1f100..0x1f18e,
        0x1f321..0x1f32d,
        0x1f394..0x1f3a0,
        0x1f650..0x1f680,
        0x1f700..0x1f7e0,
    ];
    let code = c as u32;
    match code {
        0x1f000..0x1fb00 => !TEXT.iter().any(|range| range.contains(&code)),
        0x2300.. => BASIC.contains(c),
        _ => false,
    }
}

fn system_font() -> Option<FontData> {
    let path = if cfg!(windows) {
        PathBuf::from(std::env::var_os("WINDIR")?).join("Fonts/seguiemj.ttf")
    } else if cfg!(target_os = "macos") {
        "/System/Library/Fonts/Apple Color Emoji.ttc".into()
    } else {
        // The font the system itself would choose.
        let mut command = std::process::Command::new("fc-match");
        let output = command.args(["-f", "%{file}", ":lang=und-zsye"]).output();
        String::from_utf8(output.ok()?.stdout).ok()?.into()
    };
    let data = std::fs::read(path).ok()?;
    let font = FontRef::from_index(&data, 0).ok()?;
    let has_color = font.cbdt().is_ok() || font.colr().is_ok() || font.sbix().is_ok();
    has_color.then(|| FontData::new(Blob::new(Arc::new(data)), 0))
}

/// The picture of the sequence, without a margin, in a square of `pixels`.
fn draw(font: &FontData, name: &str, pixels: u16) -> Option<ColorImage> {
    let face = FontRef::from_index(font.data.as_ref(), font.index).ok()?;
    let map = face.charmap();
    let glyph = |c: char| Some(GlyphId16::try_from(map.map(c)?).ok()?).filter(|id| id.to_u16() > 0);
    // The fonts keep the sequences without the request for color.
    let parts: Option<Vec<_>> = name.chars().filter(|c| *c != VARIANT).map(glyph).collect();
    let first = glyph(name.chars().next()?)?;
    let whole = parts.as_deref().and_then(|parts| match parts {
        [one] => Some(*one),
        [first, rest @ ..] => ligature(&face, *first, rest),
        [] => None,
    });
    // Without the sequence, its first one represents it. A flag does not have one.
    let is_flag = name.starts_with(|c| ('\u{1f1e6}'..='\u{1f1ff}').contains(&c));
    let id = whole.or((!is_flag).then_some(first))?;
    // Draws with slack and crops: each font puts the picture in a place of the line.
    let size = pixels.saturating_mul(2).max(8);
    let mut context = RenderContext::new(size, size);
    let glyph = Glyph {
        id: id.to_u16().into(),
        x: f32::from(size) * 0.2,
        y: f32::from(size) * 0.75,
    };
    let mut resources = Resources::new();
    context
        .glyph_run(&mut resources, font)
        .font_size(f32::from(pixels))
        .hint(false)
        .fill_glyphs([glyph].into_iter());
    context.flush();
    let mut target = Pixmap::new(size, size);
    context.render(&mut target, &mut resources);
    let width = usize::from(size);
    let colors = target.data().iter();
    let colors = colors.map(|p| Color32::from_rgba_premultiplied(p.r, p.g, p.b, p.a));
    let image = ColorImage::new([width, width], colors.collect());
    square(&image, usize::from(pixels))
}

/// The painted part of the image, in the middle of a square of `side`.
fn square(image: &ColorImage, side: usize) -> Option<ColorImage> {
    let [width, height] = image.size;
    let is_painted = |x: usize, y: usize| image[(x, y)].a() > 0;
    let mut columns = (0..width).filter(|x| (0..height).any(|y| is_painted(*x, y)));
    let mut rows = (0..height).filter(|y| (0..width).any(|x| is_painted(x, *y)));
    let (left, right) = (columns.next()?, columns.next_back());
    let (top, bottom) = (rows.next()?, rows.next_back());
    let (right, bottom) = (right.unwrap_or(left), bottom.unwrap_or(top));
    let grown = (right + 1 - left).max(bottom + 1 - top).max(side);
    let mut result = ColorImage::filled([grown, grown], Color32::TRANSPARENT);
    let (x0, y0) = (
        (grown - (right + 1 - left)) / 2,
        (grown - (bottom + 1 - top)) / 2,
    );
    for y in top..=bottom {
        for x in left..=right {
            result[(x0 + x - left, y0 + y - top)] = image[(x, y)];
        }
    }
    Some(result)
}

/// The glyph the font has for this whole sequence.
fn ligature(face: &FontRef<'_>, first: GlyphId16, rest: &[GlyphId16]) -> Option<GlyphId16> {
    let list = face.gsub().ok()?.lookup_list().ok()?;
    for lookup in list.lookups().iter().flatten() {
        let Ok(SubstitutionSubtables::Ligature(tables)) = lookup.subtables() else {
            continue;
        };
        for table in tables.iter().flatten() {
            let Some(index) = table.coverage().ok()?.get(first) else {
                continue;
            };
            let set = table.ligature_sets().get(usize::from(index)).ok()?;
            for ligature in set.ligatures().iter().flatten() {
                let parts = ligature.component_glyph_ids().iter();
                if parts.map(|part| part.get()).eq(rest.iter().copied()) {
                    return Some(ligature.ligature_glyph());
                }
            }
        }
    }
    None
}

#[test]
fn a_sequence_is_one_emoji_and_a_symbol_is_none() {
    let chars = |text: &str| text.chars().collect::<Vec<_>>();
    let count = |text: &str| sequences(&chars(text)).len();
    for one in ["🌊", "👩🏽‍🔬", "👨‍👩‍👧‍👦", "🇧🇷", "❤️", "⭐", "🏴‍☠️"]
    {
        assert_eq!(
            sequences(&chars(one)),
            vec![0..one.chars().count()],
            "{one}"
        );
    }
    assert_eq!(count("ação — “fim” … ∑ α ☀ ✔ ● → 𝒜 中"), 0);
    assert_eq!(count("maré 🌊🌊 e ⚡"), 3);
    assert_eq!(count("🇧"), 0);
}

#[test]
fn the_system_font_draws_in_color() {
    let Some(font) = system_font() else { return };
    let colors = |name: &str| {
        let image = draw(&font, name, 32).unwrap();
        assert_eq!(image.size[0], image.size[1]);
        let is_colored = |c: &&Color32| c.r().abs_diff(c.g()).max(c.g().abs_diff(c.b())) > 40;
        image.pixels.iter().filter(is_colored).count()
    };
    assert!(colors("🌊") > 200);
    // The sequence is a single picture, and not its first person.
    let face = FontRef::from_index(font.data.as_ref(), font.index).unwrap();
    let family = draw(&font, "👨‍👩‍👧", 32).unwrap();
    let man = draw(&font, "👨", 32).unwrap();
    if face.sbix().is_ok() && face.morx().is_ok() {
        // The reader of ligatures uses GSUB. Without it, as in the font of a Mac, a common
        // sequence uses its first picture and a flag stays with egui.
        assert!(colors("👨‍👩‍👧") > 0);
        if face.gsub().is_err() {
            assert_eq!(family.pixels, man.pixels);
            assert!(draw(&font, "🇧🇷", 32).is_none());
        }
    } else if !cfg!(windows) {
        assert!(family.pixels != man.pixels);
        assert!(colors("🇧🇷") > 200);
    }
}

#[test]
fn a_text_keeps_its_place_and_gains_the_figure() {
    let ctx = Context::default();
    ctx.add_plugin(Emoji::default());
    if system_font().is_none() {
        return;
    }
    let frame = || {
        let mut output = ctx.run_ui(Default::default(), |ui| {
            ui.label("Ação 🌊 do mar");
        });
        output.textures_delta.clear();
        output.shapes
    };
    frame();
    frame();
    let shapes = frame();
    let at = shapes
        .iter()
        .position(|clipped| matches!(clipped.shape, Shape::Vec(_)));
    let at = at.expect("a figure");
    let Shape::Text(text) = &shapes[at - 1].shape else {
        panic!("the text comes before its figures")
    };
    assert_eq!(text.galley.text(), "Ação 🌊 do mar");
    let area = text.galley.rect.translate(text.pos.to_vec2()).expand(2.);
    assert!(area.contains_rect(shapes[at].shape.visual_bounding_rect()));
}

/// Measure: `cargo test --release -p texterm-interface emoji_speed -- --ignored
/// --nocapture`.
#[test]
#[ignore]
fn emoji_speed() {
    let ctx = Context::default();
    let mut emoji = Emoji::default();
    let line =
        "O vento explica a maior parte do que sobra, com “aspas” — e nada mais além disso.\n";
    for (name, text) in [
        ("without", line.repeat(60)),
        ("with", format!("{line}🌊🎉 e 🇧🇷\n").repeat(30)),
    ] {
        let mut shapes = Vec::new();
        let mut output = ctx.run_ui(Default::default(), |ui| {
            let font = egui::FontId::monospace(14.);
            let galley = ui
                .painter()
                .layout_no_wrap(text.clone(), font, Color32::WHITE);
            shapes.push(Shape::galley(egui::Pos2::ZERO, galley, Color32::WHITE));
        });
        output.textures_delta.clear();
        let mut figures = Vec::new();
        emoji.color(&ctx, &mut shapes[0].clone(), &mut figures);
        let mut total = std::time::Duration::ZERO;
        for _ in 0..1000 {
            let mut shape = shapes[0].clone();
            let start = std::time::Instant::now();
            emoji.color(&ctx, &mut shape, &mut figures);
            total += start.elapsed();
        }
        println!("{name}: {:?} a frame", total / 1000);
    }
}
