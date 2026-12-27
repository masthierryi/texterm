//! Cenário e objetos do Blocks a partir da ilustração fornecida para o estilo.
//! Cada recorte usa coordenadas da arte de 1422 × 704, sem copiar texto ou controles.
//! Recebe as áreas disponíveis e entrega as texturas e molduras de cada peça.
use egui::{Color32 as C, ColorImage, Painter, Rect, Shape, StrokeKind, TextureHandle, vec2};

pub const GREEN: C = C::from_rgb(47, 135, 47);
pub const IRON: C = C::from_gray(92);
pub const SILVER: C = C::from_gray(199);
pub const INK: C = C::from_gray(27);

/// Um atlas de itens com contorno próprio. Os demais ícones seguem a folha comum.
pub(crate) fn item(p: &Painter, rect: Rect, icon: &str, size: f32, tint: C) {
    let id = egui::Id::new(("blocks_item", icon));
    let ctx = p.ctx();
    let texture = ctx.data(|d| d.get_temp::<TextureHandle>(id)).or_else(|| {
        let mut lines = include_str!("../../../data/blocks.txt").lines();
        lines.find(|s| *s == icon)?;
        let colors = [
            0x211c18, 0xf8f4d9, 0x99979a, 0xffd674, 0xa56c39, 0x764025, 0xfd6552, 0xa32b30,
            0x81f1eb, 0x209099, 0x81bf3e, 0x407523, 0xc175dc, 0x813e95,
        ];
        let pixels = lines
            .take(10)
            .flat_map(str::chars)
            .map(|c| {
                "#wgybBrRcClLpP"
                    .chars()
                    .position(|ch| ch == c)
                    .map_or(C::TRANSPARENT, |i| {
                        let [_, r, g, b] = u32::to_be_bytes(colors[i]);
                        C::from_rgb(r, g, b)
                    })
            })
            .collect();
        let handle = ctx.load_texture(
            icon,
            ColorImage::new([10, 10], pixels),
            egui::TextureOptions::NEAREST,
        );
        ctx.data_mut(|d| d.insert_temp(id, handle.clone()));
        Some(handle)
    });
    if let Some(texture) = texture {
        let bounds = Rect::from_center_size(rect.center(), egui::Vec2::splat(size));
        p.image(
            texture.id(),
            bounds,
            Rect::from_min_size(egui::Pos2::ZERO, vec2(1., 1.)),
            C::from_white_alpha(tint.a()),
        );
    } else {
        crate::ui::icons::paint(p, rect, icon, size, tint);
    }
}

/// O painel de ajustes usa tinta escura mesmo quando o editor usa letras claras.
pub fn settings_visuals(v: &mut egui::Visuals) {
    v.override_text_color = Some(INK);
    v.dark_mode = false;
    v.weak_text_color = Some(egui::Color32::from_gray(66));
    v.extreme_bg_color = egui::Color32::from_gray(220);
    v.text_cursor.stroke.color = INK;
    v.hyperlink_color = egui::Color32::from_rgb(28, 71, 125);
    v.selection.stroke.color = INK;
    v.selection.bg_fill = egui::Color32::from_rgb(143, 189, 129);
    for w in [
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.noninteractive,
        &mut v.widgets.open,
    ] {
        w.bg_fill = SILVER;
        w.weak_bg_fill = C::from_gray(217);
        w.fg_stroke.color = INK;
        w.bg_stroke.color = IRON;
    }
}

/// O desenho original é uma folha de texturas. A interface continua independente.
fn atlas(p: &Painter) -> egui::TextureId {
    let ctx = p.ctx();
    let id = egui::Id::new("blocks_room");
    let t = ctx
        .data(|d| d.get_temp::<TextureHandle>(id))
        .unwrap_or_else(|| {
            let image = image::load_from_memory(include_bytes!("../../../data/blocks.png"))
                .expect("blocks.png")
                .into_rgba8();
            let pixels = ColorImage::from_rgba_unmultiplied([1422, 704], image.as_raw());
            let t = ctx.load_texture("blocks_room", pixels, egui::TextureOptions::LINEAR);
            ctx.data_mut(|d| d.insert_temp(id, t.clone()));
            t
        });
    t.id()
}

fn crop(p: &Painter, r: Rect, [x, y, w, h]: [f32; 4], tint: C) -> Shape {
    let uv = Rect::from_min_size(egui::pos2(x / 1422., y / 704.), vec2(w / 1422., h / 704.));
    Shape::image(atlas(p), r, uv, tint)
}

pub fn wood(p: &Painter, r: Rect, light: bool) -> Shape {
    let oak = crop(p, r, [856., 1., 367., 40.], C::WHITE);
    if !light {
        return oak;
    }
    Shape::Vec(vec![
        oak,
        Shape::rect_filled(r, 0., C::from_rgba_unmultiplied(255, 218, 158, 191)),
    ])
}

pub fn masonry(p: &Painter, r: Rect, fill: C) -> Shape {
    let count = (r.height() / 268.).round().max(1.) as usize;
    let h = r.height() / count as f32;
    let mut wall = Vec::new();
    for i in 0..count {
        let band = Rect::from_min_size(r.min + vec2(0., h * i as f32), vec2(r.width(), h));
        let src = if i % 2 == 0 {
            [1098., 300., 218., 270.]
        } else {
            [1098., 570., 218., -270.]
        };
        wall.push(crop(p, band, src, C::WHITE));
    }
    wall.push(Shape::rect_filled(
        r,
        0.,
        fill.gamma_multiply(if fill.r() > 128 { 0.84 } else { 0.22 }),
    ));
    Shape::Vec(wall)
}

/// O teto continua atrás da barra e da segunda linha de menus. O miolo da
/// imagem tem uma faixa livre de texto entre a busca e os controles.
pub fn ceiling(p: &Painter, r: Rect) {
    let tiles = (r.width() / 370.).round().max(1.) as usize;
    let rows = (r.height() / 44.).round().max(1.) as usize;
    let size = vec2(r.width() / tiles as f32, r.height() / rows as f32);
    for y in 0..rows {
        for x in 0..tiles {
            let tile =
                Rect::from_min_size(r.min + vec2(x as f32 * size.x, y as f32 * size.y), size);
            let (u, w) = if x % 2 == 0 {
                (856., 365.)
            } else {
                (1221., -365.)
            };
            let (v, h) = if y % 2 == 0 { (0., 42.) } else { (42., -42.) };
            p.add(crop(p, tile, [u, v, w, h], C::WHITE));
        }
    }
}

pub fn floor(p: &Painter, r: Rect) {
    let n = (r.width() / 440.).round().max(1.) as usize;
    let w = r.width() / n as f32;
    for i in 0..n {
        let band = Rect::from_min_size(r.min + vec2(i as f32 * w, 0.), vec2(w, r.height()));
        let src = if i % 2 == 0 {
            [901., 625., 420., 77.]
        } else {
            [1321., 625., -420., 77.]
        };
        p.add(crop(p, band, src, C::WHITE));
    }
}

/// A lombada contorna a mesa do leitor sem esticar os cantos do livro.
pub fn binding(p: &Painter, r: Rect) {
    p.rect_stroke(r, 0., (6., C::from_rgb(103, 63, 40)), StrokeKind::Inside);
    p.rect_stroke(
        r.shrink(6.),
        0.,
        (1., C::from_rgb(180, 140, 93)),
        StrokeKind::Inside,
    );
    for at in [
        r.left_top(),
        r.right_top(),
        r.left_bottom(),
        r.right_bottom(),
    ] {
        let corner = Rect::from_center_size(at, vec2(19., 19.)).intersect(r);
        p.rect_filled(corner, 0., C::from_rgb(132, 91, 52));
        p.rect_filled(corner.shrink(2.), 0., C::from_rgb(218, 170, 89));
    }
}

pub fn window(p: &Painter, r: Rect, right: bool) {
    let src = if right {
        [1329., 36., 92., 585.]
    } else {
        [0., 36., 112., 563.]
    };
    p.add(crop(p, r, src, C::WHITE));
}

/// Um coração ou uma coxa tem duas metades. Perde-se uma por diagnóstico.
/// O contador continua aumentando mesmo depois de esvaziar a barra.
fn halves(count: usize, index: usize) -> usize {
    20usize
        .saturating_sub(count)
        .saturating_sub(2 * index)
        .min(2)
}

// Um pixel do desenho ocupa dois pontos no tamanho normal do HUD.
const HEART: [&str; 8] = [
    ".##..##.", "#hh##rr#", "#whrrrr#", "#rrrrrd#", ".#rrrd#.", "..#rd#..", "...##...", "........",
];
const FOOD: [&str; 8] = [
    ".####...", "#yyoo#..", "#yoob#..", "#oobb#..", ".###bs#.", "....#ww#", ".....#s#", "......#.",
];

fn sprite(food: bool, remaining: usize) -> ColorImage {
    let mut img = ColorImage::filled([8, 8], C::TRANSPARENT);
    for (y, row) in (if food { FOOD } else { HEART }).iter().enumerate() {
        for (x, ch) in row.chars().enumerate() {
            img[(x, y)] = match ch {
                '.' => C::TRANSPARENT,
                '#' => C::from_rgb(25, 12, 12),
                _ if remaining == 0 || remaining == 1 && (x >= 4) != food => {
                    C::from_rgb(62, 40, 36)
                }
                'w' => C::from_rgb(255, 246, 213),
                's' => C::from_rgb(194, 170, 139),
                'y' => C::from_rgb(204, 156, 105),
                'o' => C::from_rgb(156, 89, 60),
                'b' => C::from_rgb(99, 51, 39),
                'h' => C::from_rgb(255, 102, 94),
                'r' => C::from_rgb(237, 39, 45),
                _ => C::from_rgb(164, 14, 34),
            };
        }
    }
    img
}

fn experience(lines: usize) -> (usize, f32) {
    (lines / 100, (lines % 100) as f32 / 100.)
}

#[test]
fn experience_resets_at_each_hundred() {
    assert_eq!(experience(0), (0, 0.));
    assert_eq!(experience(99), (0, 0.99));
    assert_eq!(experience(100), (1, 0.));
    assert_eq!(experience(235), (2, 0.35));
}

pub fn gauges(p: &Painter, r: Rect, warnings: usize, errors: usize, lines: usize) {
    let (level, progress) = experience(lines);
    let k = r.width() / 362.;
    let area = |x: f32, y: f32, w: f32, h: f32| {
        Rect::from_min_size(r.min + vec2(x, y) * k, vec2(w, h) * k)
    };
    let ctx = p.ctx();
    for (food, count) in [(false, errors), (true, warnings)] {
        for i in 0..10 {
            let remaining = halves(count, i);
            let id = egui::Id::new(("gauge", food, remaining));
            let tex = ctx
                .data(|d| d.get_temp::<TextureHandle>(id))
                .unwrap_or_else(|| {
                    let tex = ctx.load_texture(
                        "gauge",
                        sprite(food, remaining),
                        egui::TextureOptions::NEAREST,
                    );
                    ctx.data_mut(|d| d.insert_temp(id, tex.clone()));
                    tex
                });
            let x = if food {
                346. - i as f32 * 16.
            } else {
                i as f32 * 16.
            };
            p.image(
                tex.id(),
                area(x, 1., 16., 16.),
                Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.)),
                C::WHITE,
            );
        }
    }
    p.rect_filled(area(0., 20., 362., 10.), 0., INK);
    for i in 0..18 {
        let x = 2. + 20. * i as f32;
        p.rect_filled(area(x, 22., 18., 6.), 0., C::from_rgb(42, 58, 36));
        let width = 18. * (progress * 18. - i as f32).clamp(0., 1.);
        if width > 0. {
            p.rect_filled(area(x, 22., width, 6.), 0., GREEN);
            p.rect_filled(area(x, 22., width, 3.), 0., C::from_rgb(166, 231, 70));
        }
    }
    let font = crate::ui::fonts::strong(ctx, (if level > 999 { 11. } else { 16. }) * k);
    let at = area(160., 1., 42., 17.).center();
    for (offset, color) in [(1.5, C::BLACK), (0., C::from_rgb(182, 241, 86))] {
        p.text(
            at + vec2(offset, offset),
            egui::Align2::CENTER_CENTER,
            level,
            font.clone(),
            color,
        );
    }
}

pub fn frame(p: &Painter, r: Rect) {
    let outer = r.expand(2.);
    p.rect_stroke(outer, 0., (1., INK), StrokeKind::Inside);
    p.rect_stroke(r, 0., (3., IRON), StrokeKind::Middle);
    p.rect_stroke(r.shrink(2.), 0., (1., INK), StrokeKind::Inside);
    p.hline(r.x_range(), r.top() - 1., (1., SILVER));
    p.vline(r.left() - 1., r.y_range(), (1., SILVER));
    for at in [
        r.left_top(),
        r.right_top(),
        r.left_bottom(),
        r.right_bottom(),
    ] {
        let corner = Rect::from_center_size(at, vec2(6., 6.));
        p.rect_filled(corner, 0., IRON);
        p.rect_filled(corner.shrink(1.), 0., SILVER);
        p.rect_filled(corner.shrink(2.), 0., INK);
    }
}

#[test]
fn items_have_ten_rows_of_ten_pixels() {
    let mut lines = include_str!("../../../data/blocks.txt").lines().skip(1);
    while let Some(name) = lines.next() {
        for _ in 0..10 {
            let row = lines.next().unwrap();
            assert_eq!(row.len(), 10, "{name}");
            assert!(row.chars().all(|c| ".#wgybBrRcClLpP".contains(c)));
        }
    }
}

#[test]
fn half_sprites_keep_the_outline_and_fill_only_one_side() {
    for food in [false, true] {
        let (empty, half, full) = (sprite(food, 0), sprite(food, 1), sprite(food, 2));
        assert_ne!(half.pixels, empty.pixels);
        assert_ne!(half.pixels, full.pixels);
        for y in 0..8 {
            for x in 0..8 {
                let expected = if (x < 4) ^ food { &full } else { &empty };
                assert_eq!(half[(x, y)], expected[(x, y)]);
            }
        }
    }
}

#[test]
fn each_diagnostic_costs_one_half() {
    for count in 0..=25 {
        let left: usize = (0..10).map(|i| halves(count, i)).sum();
        assert_eq!(left, 20usize.saturating_sub(count));
        assert!((0..10).all(|i| halves(count, i) <= 2));
    }
    assert_eq!(halves(1, 9), 1);
    assert_eq!(halves(19, 0), 1);
}
