//! Code: the arrangement of the code editors that most people know. The open tab opens in
//! two curves over the document, the project is in the middle of the bar on top, menus and
//! lists are compact, and the status line has the colour of the accent.
//!
//! What it arranges in another way is in `Places`: the box that finds anything, and the
//! actions at the end of the tabs.
use super::{
    ButtonKind,
    graphic::{
        Bar, Brush, Detail, Look, MODERN_LOOK, Menu, PLACES, Piece, Places, Settings, Skin, Touch,
        contrast, hover_fill, item, press_fill, shadow,
    },
};
use crate::{theme::Palette, ui::icons::Set};
use egui::{Color32, Rect, Shape, Stroke, StrokeKind, Vec2, layers::ShapeIdx, vec2};

pub struct Code;

pub(super) static LOOK: Look = Look {
    id: "code",
    name: "Code",
    about: "Curved tabs, compact menus and a project search bar",
    themes: ["Code Dark", "Code Light"],
    icons: Set::Tinted,
    radius: 6,
    gap: 4.,
    bar: 34.,
    side: 38.,
    tool: 30.,
    button: 25.,
    title: 20.,
    row: 21.,
    nav: 22.,
    tab: 28.,
    status: 23.,
    control: 46.,
    controls: "own",
    place: Places {
        is_file_with_tabs: true,
        is_search_a_tool: true,
        menu: Menu::Fixed,
        start: &[&[item(Piece::Menu, 0.).wide(416.)]],
        center: &[&[item(Piece::ProjectSearch, 0.).wide(600.)]],
        end: &[
            &[item(Piece::FileActions, 0.)],
            &[item(Piece::Chat, 0.)],
            &[item(Piece::Ai, 0.)],
            &[item(Piece::Pdf, 0.)],
            &[item(Piece::Tree, 0.)],
            &[item(Piece::Problems, 0.)],
        ],
        ..PLACES
    },
    settings: Settings {
        size: [1160., 750.],
        gap: 0.,
        is_stacked: true,
        has_search_bar: true,
        ..MODERN_LOOK.settings
    },
    detail: Detail {
        menu_gap: 1.,
        finder_top: 6.,
        finder_air: 4,
        is_finder_plain: true,
        tab_gap: 0.,
        are_tabs_small: true,
        is_dot_in_close: true,
        is_tree_tight: true,
        are_folders_bare: true,
        ..MODERN_LOOK.detail
    },
    ..MODERN_LOOK
};

/// Between the frame and the panels: the groove of the tabs and the side bar.
fn groove(p: Palette) -> Color32 {
    p.panel.lerp_to_gamma(p.frame, 0.5)
}

/// The lower edge opens in two arcs that touch the ground of the tab. Each piece is convex,
/// also in the hollow curves of the whole outline.
fn joined_tab(rect: Rect, fill: Color32) -> Shape {
    let r = (rect.height() * 0.23).min(rect.width() / 4.);
    let top = egui::CornerRadius {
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

impl Skin for Code {
    fn look(&self) -> &'static Look {
        &LOOK
    }
    fn button_radius(&self, chosen: u8) -> u8 {
        chosen.min(3)
    }
    fn bar(&self, b: Brush, rect: Rect, bar: Bar) {
        let line = (1., b.p.border);
        match bar {
            Bar::Top => {
                b.painter.hline(rect.x_range(), rect.bottom() - 0.5, line);
            }
            Bar::Left => {
                b.painter.rect_filled(rect, 0., groove(b.p));
                b.painter.vline(rect.right() - 0.5, rect.y_range(), line);
            }
            Bar::Status => {
                b.painter.rect_filled(rect, 0., b.p.accent.to_opaque());
            }
        }
    }
    fn status_ink(&self, p: Palette) -> Color32 {
        contrast(p.accent)
    }
    fn head(&self, _: Brush, _: Rect) {}
    fn button(&self, b: Brush, rect: Rect, kind: ButtonKind, touch: Touch, radius: f32) {
        let p = b.p;
        let fill = match (kind, touch) {
            (ButtonKind::Primary, Touch::Hover) => p.accent.lerp_to_gamma(p.hot, 0.6),
            (ButtonKind::Primary, _) => p.accent,
            (_, Touch::On) => p.selection,
            (_, Touch::Hover) => p.strong,
            _ => p.raised,
        };
        b.painter.rect_filled(rect, radius, fill);
    }
    fn tool_ink(&self, p: Palette, icon: &str, touch: Touch) -> Color32 {
        match icon {
            "play" => p.success,
            "stop" => p.error,
            _ if touch == Touch::Rest => p.soft,
            _ => p.fg,
        }
    }
    fn tool_icon(&self, side: f32) -> f32 {
        side * 0.72
    }
    fn nav(&self, b: Brush, rect: Rect, touch: Touch) {
        b.painter
            .rect_filled(rect, 2., super::graphic::touch_fill(b.p, touch));
    }
    /// A box with a mark, before the name.
    fn switch_size(&self) -> Vec2 {
        vec2(16., 16.)
    }
    fn is_switch_first(&self) -> bool {
        true
    }
    fn switch(&self, b: Brush, rect: Rect, on: f32) {
        let line = (1., b.p.muted);
        b.painter
            .rect(rect, 2., b.p.raised, line, StrokeKind::Inside);
        let ink = b.p.fg.gamma_multiply(on);
        crate::ui::icons::paint(b.painter, rect, "check", 14., ink);
    }
    fn row(&self, b: Brush, rect: Rect, is_lit: bool) {
        if is_lit {
            b.painter.rect_filled(rect, 0., b.p.selection);
        }
    }
    fn tree_row(&self, b: Brush, rect: Rect) {
        let row = rect.shrink2(vec2(6., 0.));
        b.painter.rect_filled(row, 3., press_fill(b.p));
    }
    fn tab_track(&self, _: &egui::Context, rect: Rect, p: Palette) -> Shape {
        Shape::rect_filled(rect, 0., groove(p))
    }
    fn tab(&self, _: &egui::Context, rect: Rect, p: Palette, touch: Touch) -> Shape {
        match touch {
            Touch::On => joined_tab(rect, p.bg),
            Touch::Hover => Shape::rect_filled(rect.shrink(2.), 4., hover_fill(p)),
            Touch::Rest => Shape::Noop,
        }
    }
    fn window_button(&self, b: Brush, slot: Rect, index: usize, lit: f32, _: f32) {
        let fill = if index == 3 {
            b.p.error
        } else {
            hover_fill(b.p)
        };
        b.painter.rect_filled(slot, 0., fill.gamma_multiply(lit));
    }
    fn window_ink(&self, p: Palette, index: usize, lit: f32) -> Color32 {
        let over = if index == 3 { contrast(p.error) } else { p.fg };
        p.soft.lerp_to_gamma(over, lit)
    }
    fn modal_head(&self, b: Brush, rect: Rect, radius: u8) {
        b.painter.rect_filled(rect, radius, b.p.frame);
    }
    fn finder_field(&self, p: Palette) -> egui::Frame {
        egui::Frame::NONE
            .fill(p.raised)
            .corner_radius(3)
            .stroke((1., p.hot))
    }
    fn finder_row(&self, b: Brush, behind: ShapeIdx, rect: Rect) {
        b.painter
            .set(behind, Shape::rect_filled(rect, 2., b.p.selection));
    }
    /// The column of the pages has no surface of its own.
    fn settings_rail(&self, _: Brush, _: Rect, _: egui::CornerRadius) {}
    fn dropdown(&self, b: Brush, rect: Rect, _: bool, _: bool, is_lit: bool) {
        if is_lit {
            b.painter
                .rect_stroke(rect, 3., (1., b.p.hot), StrokeKind::Inside);
        }
    }
    fn modal_frame(&self, style: &egui::Style, p: Palette) -> egui::Frame {
        super::graphic::window_frame(style, p.bg).inner_margin(12)
    }
    fn visuals(&self, style: &mut egui::Style, p: Palette) {
        style.spacing.button_padding = vec2(7., 2.);
        style.spacing.menu_margin = egui::Margin::same(3);
        let v = &mut style.visuals;
        v.extreme_bg_color = p.raised;
        v.widgets.inactive.weak_bg_fill = p.raised;
        v.widgets.inactive.bg_stroke = Stroke::NONE;
        v.widgets.active.bg_stroke = Stroke::new(1., p.hot);
        v.window_shadow = shadow(6, 20, 95);
        v.popup_shadow = shadow(6, 12, 100);
    }
}

#[test]
fn code_tabs_meet_the_editor_on_both_sides() {
    use egui::pos2;
    let rect = Rect::from_min_size(pos2(20., 10.), vec2(120., 28.));
    let Shape::Vec(parts) = joined_tab(rect, Color32::WHITE) else {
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
