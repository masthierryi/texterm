//! Blocks: a room of oak and stone. The bar on top is the ceiling, the tool windows are
//! masonry, the title of each pane is a plank, and at the bottom, over the floor, there are
//! an inventory with the tools, hearts for the errors and food for the warnings.
//!
//! The picture of the room is `data/blocks.png`, a sheet with five pieces: two windows, a
//! wall, a plank and the floor. The objects are in `data/icons/objects.txt`. The pieces that
//! are lit from above and sunken are made here, with `bevel`. The tools below and the log of
//! the problems are in `app/shell`.
use super::{
    ButtonKind,
    graphic::{
        Bar, Brush, Detail, Look, MODERN_LOOK, Menu, PLACES, Piece, Places, Settings, Skin, Touch,
        item,
    },
    materials::{self, Material},
};
use crate::{
    theme::Palette,
    ui::{fonts, icons::Set},
};
use egui::{
    Color32 as C, ColorImage, Context, Painter, Rect, Shape, Stroke, StrokeKind, TextureHandle,
    Vec2, pos2, vec2,
};

const GREEN: C = C::from_rgb(47, 135, 47);
const IRON: C = C::from_gray(92);
const SILVER: C = C::from_gray(199);
const INK: C = C::from_gray(27);

pub struct Blocks;

static LOOK: Look = Look {
    id: "blocks",
    name: "Blocks",
    about: "A world of cubes: oak, stone, an inventory and a health bar",
    themes: ["Blocks Night", "Blocks Day"],
    icons: Set::Pixels,
    font: fonts::PIXEL,
    radius: 0,
    gap: 4.,
    bar: 44.,
    tab: 32.,
    // The hearts and the food are over the lower edge of the panes.
    pdf_bar: "top",
    controls: "own",
    place: Places {
        are_tools_below: true,
        outside: [1., 0.83],
        do_problems_float: true,
        are_problems_underlined: false,
        menu: Menu::Shown,
        can_menu_go_below: true,
        menu_icons: &[
            ("compile", "run"),
            ("toggle_preview", "bolt"),
            ("page_view", "eye"),
            ("page_beside", "book"),
            ("compile_on_save", "switch"),
        ],
        start: &[
            &[item(Piece::Menu, 0.).wide(416.)],
            &[item(Piece::Project, 0.).yields()],
        ],
        center: &[&[item(Piece::SearchBox, 1140.).wide(280.)]],
        end: &[
            &[item(Piece::Gap, 1140.), item(Piece::Search, 0.)],
            &[
                item(Piece::Modes, 825.),
                item(Piece::FastIcon, 0.).icon("bolt"),
            ],
            &[item(Piece::Recipe, 1320.), item(Piece::RecipeArrow, 560.)],
            &[item(Piece::Compile, 540.), item(Piece::CompileIcon, 0.)],
            &[item(Piece::Gap, 0.)],
            &[item(Piece::Chat, 0.)],
            &[item(Piece::Ai, 1050.)],
            &[item(Piece::Pdf, 800.)],
        ],
        ..PLACES
    },
    settings: Settings {
        margin: 12.,
        pad: 5.,
        size: [890., 705.],
        footer: 24.,
        inset: 9.,
        ..MODERN_LOOK.settings
    },
    detail: Detail {
        has_own_ink: true,
        are_rows_full: true,
        are_frames_whole: true,
        number_width: 4.5,
        card: 0,
        are_tree_tools_below: true,
        is_tree_tight: true,
        tree_veil: 0.75,
        is_tree_mark_plain: true,
        chat: 244.,
        pdf: 0.55,
        has_binding: true,
        ..MODERN_LOOK.detail
    },
    is_decorated: true,
    ..MODERN_LOOK
};

/// Light above and on the left, shade below and on the right: the piece looks high, or
/// sunken when `is_sunken`. Two points wide, so that it is seen to be a pixel.
fn bevel(painter: &Painter, rect: Rect, fill: C, is_sunken: bool) {
    let is_solid = fill.a() == 255;
    if is_solid {
        painter.rect_filled(rect, 0., INK);
    }
    let rect = rect.shrink(1.);
    let light = fill.lerp_to_gamma(C::WHITE.gamma_multiply(f32::from(fill.a()) / 255.), 0.32);
    let dark = fill.lerp_to_gamma(C::from_black_alpha(fill.a()), 0.42);
    let (top, bottom) = if is_sunken {
        (dark, light)
    } else {
        (light, dark)
    };
    painter.rect_filled(rect, 0., fill);
    let edge = |a: egui::Pos2, b: egui::Pos2, color| {
        painter.rect_filled(Rect::from_two_pos(a, b), 0., color);
    };
    let (min, max) = (rect.min, rect.max);
    edge(pos2(min.x, max.y - 2.), max, bottom);
    edge(pos2(max.x - 2., min.y), max, bottom);
    edge(min, pos2(max.x - 2., min.y + 2.), top);
    edge(min, pos2(min.x + 2., max.y - 2.), top);
}

/// Stone, lighter by day.
fn stone(p: Palette) -> C {
    if p.is_dark() { IRON } else { SILVER }
}

/// The chosen thing in a list of the theme.
fn chosen(p: Palette) -> C {
    if p.is_dark() { GREEN } else { p.selection }
}

/// The settings and the menus have dark ink, even when the editor has light letters.
fn settings_visuals(v: &mut egui::Visuals) {
    v.override_text_color = Some(INK);
    v.dark_mode = false;
    v.weak_text_color = Some(C::from_gray(66));
    v.extreme_bg_color = C::from_gray(220);
    v.faint_bg_color = SILVER;
    v.text_cursor.stroke.color = INK;
    v.hyperlink_color = C::from_rgb(28, 71, 125);
    v.selection.stroke.color = INK;
    v.selection.bg_fill = C::from_rgb(143, 189, 129);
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

#[test]
fn rendering_translucent_tool_panes_keep_the_wall() {
    let ctx = Context::default();
    let p = crate::theme::find("Blocks Night").unwrap();
    let rect = Rect::from_min_size(egui::Pos2::ZERO, vec2(240., 400.));
    let wall = Blocks.pane_fill(&ctx, p, rect, 0.into(), C::from_black_alpha(96), true);
    let Shape::Vec(layers) = wall else {
        panic!("missing wall")
    };
    let Shape::Vec(tiles) = &layers[0] else {
        panic!("missing tiles")
    };
    assert!(
        matches!(&tiles[0], Shape::Mesh(mesh) if mesh.vertices.iter().all(|v| v.color.a() > 0 && v.color.a() <= 96))
    );
}

#[test]
fn layout_regression_settings_contrast() {
    let mut v = egui::Visuals::dark();
    settings_visuals(&mut v);
    assert!(v.faint_bg_color.intensity() - v.text_color().intensity() > 0.45);
    for color in [v.weak_text_color(), v.hyperlink_color] {
        assert!(C::from_gray(177).intensity() - color.intensity() > 0.38);
    }
}

/// A piece of the sheet: where it starts and its size, in pixels.
type Part = [f32; 4];
const SHEET: Vec2 = vec2(632., 587.);
const WEST: Part = [1., 1., 112., 563.];
const EAST: Part = [116., 1., 92., 585.];
const WALL: Part = [211., 1., 218., 270.];
const OAK: Part = [211., 274., 367., 42.];
const FLOOR: Part = [211., 319., 420., 77.];

fn sheet(ctx: &Context) -> egui::TextureId {
    let id = egui::Id::new("blocks_room");
    let kept = ctx.data(|d| d.get_temp::<TextureHandle>(id));
    let texture = kept.unwrap_or_else(|| {
        let image = image::load_from_memory(include_bytes!("../../../data/blocks.png"))
            .expect("blocks.png")
            .into_rgba8();
        let size = [image.width() as usize, image.height() as usize];
        let pixels = ColorImage::from_rgba_unmultiplied(size, image.as_raw());
        let made = ctx.load_texture("blocks_room", pixels, egui::TextureOptions::LINEAR);
        ctx.data_mut(|d| d.insert_temp(id, made.clone()));
        made
    });
    texture.id()
}

/// `mirror` turns the piece over, across or down, so that two in a row meet. `alpha` is how
/// opaque it is.
fn piece(ctx: &Context, r: Rect, [x, y, w, h]: Part, mirror: [bool; 2], alpha: u8) -> Shape {
    let (mut min, mut max) = (vec2(x, y) / SHEET, vec2(x + w, y + h) / SHEET);
    if mirror[0] {
        std::mem::swap(&mut min.x, &mut max.x);
    }
    if mirror[1] {
        std::mem::swap(&mut min.y, &mut max.y);
    }
    let uv = Rect::from_min_max(min.to_pos2(), max.to_pos2());
    Shape::image(sheet(ctx), r, uv, C::from_white_alpha(alpha))
}

/// A piece repeated over `r` in tiles of about `size`, each one the mirror of the one before.
fn tiled(ctx: &Context, r: Rect, part: Part, size: Vec2, alpha: u8) -> Shape {
    let count = |space: f32, one: f32| (space / one).round().max(1.) as usize;
    let (across, down) = (count(r.width(), size.x), count(r.height(), size.y));
    let step = r.size() / vec2(across as f32, down as f32);
    let mut tiles = Vec::with_capacity(across * down);
    for y in 0..down {
        for x in 0..across {
            let min = r.min + vec2(x as f32, y as f32) * step;
            let mirror = [x % 2 == 1, y % 2 == 1];
            let place = Rect::from_min_size(min, step);
            tiles.push(piece(ctx, place, part, mirror, alpha));
        }
    }
    Shape::Vec(tiles)
}

/// A plank, lighter by day.
fn wood(ctx: &Context, r: Rect, is_dark: bool) -> Shape {
    let oak = piece(ctx, r, OAK, [false; 2], 255);
    if is_dark {
        return oak;
    }
    let day = C::from_rgba_unmultiplied(255, 218, 158, 191);
    Shape::Vec(vec![oak, Shape::rect_filled(r, 0., day)])
}

fn floor(p: &Painter, r: Rect, alpha: u8) {
    p.add(tiled(p.ctx(), r, FLOOR, vec2(440., r.height()), alpha));
}

/// The ground without its drawing. It stays dark, for the white words over it.
fn plain_floor(p: &Painter, r: Rect, alpha: u8) {
    p.rect_filled(r, 0., IRON.gamma_multiply(f32::from(alpha) / 255.));
}

/// A window of the room, on one of the sides.
fn outside(p: &Painter, r: Rect, is_right: bool) {
    let part = if is_right { EAST } else { WEST };
    p.add(piece(p.ctx(), r, part, [false; 2], 255));
}

/// The binding of a book around the page, with corners that do not stretch.
fn binding(p: &Painter, r: Rect) {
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

fn frame(p: &Painter, r: Rect) {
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

impl Skin for Blocks {
    fn look(&self) -> &'static Look {
        &LOOK
    }
    fn button_radius(&self, _: u8) -> u8 {
        0
    }
    /// A translucent window has glass where the picture of the room would be.
    fn window(&self, ctx: &Context, _: Palette, _: Rect, rect: Rect, fill: C) -> Shape {
        if fill.a() == 255 {
            return Shape::rect_filled(rect, 0., fill);
        }
        materials::cover(ctx, rect, Material::Glass, C::from_white_alpha(150), fill)
    }
    fn scene(&self, b: Brush, rect: Rect) {
        let (wall, ground) = rect.split_top_bottom_at_y(rect.bottom() - 70.);
        let shape = self.pane_fill(
            b.painter.ctx(),
            b.p,
            wall,
            0.into(),
            b.p.panel.to_opaque(),
            true,
        );
        b.painter.add(shape);
        let beams = wall.with_max_y(wall.top() + 44.);
        self.bar(b, beams, Bar::Top);
        floor(b.painter, ground, 255);
        let edge = (3., INK);
        b.painter.hline(rect.x_range(), beams.bottom(), edge);
        b.painter.hline(rect.x_range(), ground.top(), edge);
    }
    /// The ceiling goes on behind a second line of menus.
    fn bar(&self, b: Brush, rect: Rect, bar: Bar) {
        if bar == Bar::Top {
            b.painter
                .add(tiled(b.painter.ctx(), rect, OAK, vec2(370., 44.), 255));
        }
    }
    fn status_ink(&self, p: Palette) -> C {
        p.fg
    }
    fn head(&self, b: Brush, rect: Rect) {
        b.painter.add(wood(b.painter.ctx(), rect, b.p.is_dark()));
        b.painter
            .rect_stroke(rect, 0., (2., IRON), StrokeKind::Inside);
    }
    /// The tool windows are of stone, and the text is over the plain colour of the theme.
    fn pane_fill(
        &self,
        ctx: &Context,
        _: Palette,
        rect: Rect,
        corners: egui::CornerRadius,
        fill: C,
        is_tool: bool,
    ) -> Shape {
        if !is_tool {
            return Shape::rect_filled(rect, corners, fill);
        }
        let veil = fill.gamma_multiply(if fill.r() > 128 { 0.84 } else { 0.22 });
        let wall = tiled(ctx, rect, WALL, vec2(rect.width(), 268.), fill.a());
        Shape::Vec(vec![wall, Shape::rect_filled(rect, 0., veil)])
    }
    fn pane(&self, b: Brush, rect: Rect, _: f32) {
        frame(b.painter, rect);
    }
    fn button(&self, b: Brush, rect: Rect, kind: ButtonKind, touch: Touch, _: f32) {
        let base = match kind {
            ButtonKind::Primary => GREEN,
            _ if touch == Touch::On => b.p.selection,
            _ => stone(b.p),
        };
        let light = if touch == Touch::Hover { 0.14 } else { 0. };
        let fill = base.lerp_to_gamma(C::WHITE, light).to_opaque();
        bevel(b.painter, rect, fill, touch == Touch::On);
    }
    fn button_text(&self, p: Palette, kind: ButtonKind) -> C {
        match kind {
            ButtonKind::Primary => C::WHITE,
            ButtonKind::Secondary => p.fg,
            ButtonKind::Icon => p.soft,
        }
    }
    fn tool(&self, b: Brush, rect: Rect, touch: Touch) {
        let fill = match touch {
            Touch::On => GREEN,
            Touch::Hover => C::from_gray(125),
            Touch::Rest => C::from_gray(70),
        };
        bevel(b.painter, rect, fill, false);
    }
    fn tool_ink(&self, _: Palette, _: &str, _: Touch) -> C {
        C::WHITE
    }
    fn name(&self, b: Brush, rect: Rect, touch: Touch) {
        let is_lit = touch != Touch::Rest;
        let fill = if is_lit { b.p.raised } else { b.p.panel };
        bevel(b.painter, rect, fill.to_opaque(), false);
    }
    fn nav(&self, b: Brush, rect: Rect, touch: Touch) {
        let fill = match touch {
            Touch::On => GREEN,
            Touch::Hover => C::from_gray(224),
            Touch::Rest => SILVER,
        };
        bevel(b.painter, rect, fill, false);
    }
    fn nav_ink(&self, _: Palette, is_on: bool) -> C {
        if is_on { C::WHITE } else { INK }
    }
    fn track(&self, b: Brush, rect: Rect) {
        let fill = if b.p.is_dark() { b.p.bg } else { b.p.raised };
        bevel(b.painter, rect, fill.to_opaque(), true);
    }
    fn knob(&self, b: Brush, rect: Rect) {
        bevel(b.painter, rect, GREEN, false);
    }
    fn track_ink(&self, p: Palette, is_on: bool, is_hovered: bool) -> C {
        match (is_on, is_hovered) {
            (true, _) => C::WHITE,
            (_, true) => p.fg,
            _ => p.soft,
        }
    }
    fn field(&self, b: Brush, rect: Rect, is_hovered: bool) {
        let fill = if is_hovered { b.p.raised } else { b.p.bg };
        bevel(b.painter, rect, fill.to_opaque(), true);
    }
    fn field_ink(&self, p: Palette) -> C {
        p.soft
    }
    fn switch_size(&self) -> Vec2 {
        vec2(34., 18.)
    }
    /// It jumps from one side to the other: there is no half of a pixel.
    fn switch(&self, b: Brush, rect: Rect, on: f32) {
        let is_on = on > 0.5;
        let (groove, block) = if is_on {
            (GREEN, C::from_rgb(93, 211, 70))
        } else {
            (IRON, SILVER)
        };
        bevel(b.painter, rect.shrink2(vec2(0., 1.)), groove, true);
        let center = super::graphic::knob_center(rect, on.round());
        let place = Rect::from_center_size(center, Vec2::splat(rect.height()));
        bevel(b.painter, place, block, false);
    }
    fn slider(&self, b: Brush, track: Rect, x: f32, is_lit: bool) {
        let groove = Rect::from_center_size(track.center(), vec2(track.width(), 8.));
        bevel(b.painter, groove, IRON, true);
        if x > groove.left() + 2. {
            let full = groove.shrink(2.).with_max_x(x);
            b.painter.rect_filled(full, 0., GREEN);
        }
        let knob = Rect::from_center_size(pos2(x, track.center().y), vec2(14., 20.));
        let fill = if is_lit { C::WHITE } else { SILVER };
        bevel(b.painter, knob, fill, false);
    }
    /// Every row of a menu is a piece of stone.
    fn row(&self, b: Brush, rect: Rect, is_lit: bool) {
        let fill = if is_lit { GREEN } else { IRON };
        bevel(b.painter, rect, fill, false);
    }
    fn row_ink(&self, _: Palette, _: bool) -> C {
        C::WHITE
    }
    fn tree_row(&self, b: Brush, rect: Rect) {
        bevel(
            b.painter,
            rect.shrink2(vec2(6., 0.)),
            chosen(b.p).to_opaque(),
            false,
        );
    }
    fn tab_track(&self, ctx: &Context, rect: Rect, p: Palette) -> Shape {
        wood(ctx, rect, p.is_dark())
    }
    /// A plank, and the open one is lit from above.
    fn tab(&self, ctx: &Context, rect: Rect, p: Palette, touch: Touch) -> Shape {
        let r = rect
            .shrink2(vec2(0., (rect.height() * 0.12).round()))
            .shrink(1.);
        let veil = if touch == Touch::Rest {
            C::from_black_alpha(48)
        } else {
            C::from_white_alpha(26)
        };
        let edge = if touch == Touch::On {
            p.fg
        } else {
            C::from_white_alpha(45)
        };
        Shape::Vec(vec![
            wood(ctx, r, p.is_dark()),
            Shape::rect_filled(r, 0., veil),
            Shape::rect_stroke(r, 0., (1., INK), StrokeKind::Inside),
            Shape::rect_filled(r.shrink(1.).with_max_y(r.top() + 3.), 0., edge),
        ])
    }
    fn window_button(&self, b: Brush, slot: Rect, index: usize, lit: f32, seen: f32) {
        let over = if index == 3 {
            b.p.error
        } else {
            C::from_gray(150)
        };
        let side = slot.size().min(vec2(32., 32.)) - vec2(2., 2.);
        let place = Rect::from_center_size(slot.center(), side);
        let fill = stone(b.p).lerp_to_gamma(over, lit).gamma_multiply(seen);
        bevel(b.painter, place, fill, false);
    }
    fn window_ink(&self, p: Palette, _: usize, _: f32) -> C {
        p.fg
    }
    fn pdf_bar(&self, ctx: &Context, rect: Rect, _: egui::CornerRadius, p: Palette, _: C) -> Shape {
        wood(ctx, rect, p.is_dark())
    }
    fn binding(&self, b: Brush, rect: Rect) {
        binding(b.painter, rect);
    }
    fn modal_head(&self, b: Brush, rect: Rect, _: u8) {
        b.painter.add(wood(b.painter.ctx(), rect, b.p.is_dark()));
    }
    fn finder_field(&self, p: Palette) -> egui::Frame {
        egui::Frame::NONE.fill(p.bg).stroke((2., IRON))
    }
    /// Its rows are full: the chosen one gets an edge.
    fn finder_row(&self, b: Brush, _: egui::layers::ShapeIdx, rect: Rect) {
        b.painter
            .rect_stroke(rect, 0., (2., C::WHITE), StrokeKind::Inside);
    }
    fn settings_frame(&self, frame: egui::Frame, _: Palette) -> egui::Frame {
        frame.fill(SILVER).stroke((2., INK))
    }
    fn settings(&self, b: Brush, rect: Rect) {
        bevel(b.painter, rect, SILVER, false);
    }
    fn settings_rail(&self, b: Brush, rect: Rect, _: egui::CornerRadius) {
        bevel(b.painter, rect, C::from_gray(142), true);
    }
    fn settings_page(&self, b: Brush, rect: Rect) {
        bevel(b.painter, rect, C::from_gray(177), true);
    }
    fn menu_visuals(&self, v: &mut egui::Visuals, _: Palette) {
        settings_visuals(v);
    }
    fn menu_name(&self, button: egui::Button<'static>, p: Palette) -> egui::Button<'static> {
        button.fill(p.panel.gamma_multiply(0.48)).stroke((1., INK))
    }
    fn dropdown(&self, b: Brush, rect: Rect, is_light: bool, is_down: bool, is_lit: bool) {
        bevel(
            b.painter,
            rect,
            if is_light { SILVER } else { IRON },
            is_down,
        );
        if is_lit {
            b.painter
                .rect_stroke(rect, 0., (2., GREEN), StrokeKind::Inside);
        }
    }
    fn divider(&self, b: Brush, rect: Rect) {
        let y = rect.center().y;
        b.painter.hline(rect.x_range(), y, (1., IRON));
        b.painter.hline(rect.x_range(), y + 1., (1., C::WHITE));
    }
    fn floor(&self, b: Brush, rect: Rect, alpha: u8, is_decorated: bool) {
        if is_decorated {
            floor(b.painter, rect, alpha);
        } else {
            plain_floor(b.painter, rect, alpha);
        }
    }
    fn outside(&self, b: Brush, rect: Rect, is_right: bool) {
        outside(b.painter, rect, is_right);
    }
    fn gauges(&self, b: Brush, rect: Rect, warnings: usize, errors: usize, lines: usize) {
        gauges(b.painter, rect, warnings, errors, lines);
    }
    fn modal_frame(&self, style: &egui::Style, p: Palette) -> egui::Frame {
        egui::Frame::popup(style)
            .inner_margin(12)
            .fill(p.panel.to_opaque())
            .stroke((3., IRON))
            .shadow(style.visuals.window_shadow)
    }
    fn popup_frame(&self, style: &egui::Style, _: Palette) -> egui::Frame {
        egui::Frame::menu(style)
            .fill(SILVER)
            .stroke((2., INK))
            .corner_radius(0)
            .inner_margin(6)
    }
    fn visuals(&self, style: &mut egui::Style, p: Palette) {
        style.spacing.menu_margin = egui::Margin::same(4);
        style.spacing.button_padding = vec2(6., 3.);
        let v = &mut style.visuals;
        v.window_corner_radius = 0.into();
        v.menu_corner_radius = 0.into();
        v.window_stroke = Stroke::new(2., IRON);
        v.window_shadow = egui::Shadow {
            offset: [3, 4],
            blur: 0,
            spread: 1,
            color: C::from_black_alpha(150),
        };
        v.popup_shadow = v.window_shadow;
        v.widgets.hovered.weak_bg_fill = chosen(p);
    }
}

/// A heart, or a leg, has two halves, and each problem takes one. The counts go on after the
/// row is empty.
fn halves(count: usize, index: usize) -> usize {
    20usize
        .saturating_sub(count)
        .saturating_sub(2 * index)
        .min(2)
}

// A pixel of the drawing takes two points in the usual size of the bar.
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

fn gauges(p: &Painter, r: Rect, warnings: usize, errors: usize, lines: usize) {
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

#[test]
fn the_pieces_are_inside_the_sheet() {
    let sheet = image::load_from_memory(include_bytes!("../../../data/blocks.png")).unwrap();
    assert_eq!(
        (sheet.width() as f32, sheet.height() as f32),
        (SHEET.x, SHEET.y)
    );
    for [x, y, w, h] in [WEST, EAST, WALL, OAK, FLOOR] {
        assert!(x >= 1. && y >= 1. && x + w < SHEET.x && y + h < SHEET.y);
    }
}
