//! The dividers between the panels: how much each takes and how it is dragged.
//!
//! A panel leans on a side (`Side`) of the space that was left (`bounds`) and has a size
//! on that axis. `limits` keeps the only table of sizes. Each divider reserves the
//! minimum of the editor and of the panels that still come after it; in a window that is
//! too small, what is missing is shared.
//!
//! In: the space, the list of panels and the saved sizes of the project; out: a
//! `Divider`, which draws itself and becomes a `Drag` when the mouse grabs it.
use crate::{
    config::{Config, SplitSizes},
    panels::{Panel, Side},
    theme::Palette,
};
use egui::{CursorIcon, Id, PointerButton, Pos2, Rect, Sense, Stroke, Ui, pos2};

const EDITOR_WIDTH: f32 = 200.;
const EDITOR_HEIGHT: f32 = 160.;

/// The factory size, the smallest and the largest of a panel on an axis that has `space`
/// points. The PDF is measured as a fraction of it.
fn limits(panel: Panel, is_row: bool, space: f32, c: &Config) -> [f32; 3] {
    let most = space * 0.8;
    match (panel, is_row) {
        (Panel::Tree, false) => [c.project_tree_width, 160., 560.],
        (Panel::Tree, true) => [180., 90., most],
        (Panel::Outline, false) => [230., 140., 480.],
        (Panel::Outline, true) => [space * 0.4, 90., most],
        // The windows of the room take a part of the width.
        (Panel::Chat, false) if super::styles::active(c).blocks() => [244., 216., f32::INFINITY],
        (Panel::Pdf, false) if super::styles::active(c).blocks() => [space * 0.55, 136., most],
        (Panel::Chat, false) => [340., 216., f32::INFINITY],
        (Panel::Chat, true) => [260., 140., most],
        (Panel::Pdf, _) => [space / 2., 136., most],
        (Panel::Strip, false) => [300., 160., most],
        (Panel::Strip, true) => [60., 26., 450.],
        (_, false) => [320., 200., most],
        (_, true) => [c.problems_panel_height, 90., 450.],
    }
}

#[derive(Clone, Copy)]
pub struct Divider {
    pub pane: Panel,
    pub side: Side,
    pub bounds: Rect,
    pub size: f32,
    min: f32,
    max: f32,
}

impl Divider {
    /// `later` are the panels that are still going to take their part of `bounds`.
    pub fn new(
        (pane, side): (Panel, Side),
        bounds: Rect,
        c: &Config,
        sizes: SplitSizes,
        later: &[(Panel, Side)],
    ) -> Self {
        let is_row = side.is_row();
        let (space, saved, editor) = if is_row {
            (bounds.height(), sizes.rows[pane as usize], EDITOR_HEIGHT)
        } else {
            (bounds.width(), sizes.columns[pane as usize], EDITOR_WIDTH)
        };
        let space = space.max(0.);
        let same_axis = later.iter().filter(|(_, side)| side.is_row() == is_row);
        let reserve = editor
            + same_axis
                .map(|(p, _)| limits(*p, is_row, 0., c)[1])
                .sum::<f32>();
        let [factory, min, cap] = limits(pane, is_row, space, c);
        let min = min * (space / (min + reserve)).min(1.);
        let max = (space - reserve).min(cap).max(min);
        let size = match (saved > 0., pane) {
            (false, _) => factory,
            (true, Panel::Pdf) => saved * space,
            (true, _) => saved,
        };
        Self {
            pane,
            side,
            bounds,
            size: size.clamp(min, max),
            min,
            max,
        }
    }

    /// The same, with the size the content asked for.
    pub fn sized(mut self, size: f32) -> Self {
        self.size = size.clamp(self.min, self.max);
        self
    }

    fn edge(self) -> [Pos2; 2] {
        let r = self.bounds;
        let (x, y) = match self.side {
            Side::Left => (r.left() + self.size, 0.),
            Side::Right => (r.right() - self.size, 0.),
            Side::Top => (0., r.top() + self.size),
            Side::Bottom => (0., r.bottom() - self.size),
        };
        if self.side.is_row() {
            [pos2(r.left(), y), pos2(r.right(), y)]
        } else {
            [pos2(x, r.top()), pos2(x, r.bottom())]
        }
    }

    fn cursor(self) -> CursorIcon {
        if self.side.is_row() {
            CursorIcon::ResizeVertical
        } else {
            CursorIcon::ResizeHorizontal
        }
    }

    /// Paints the divider and says whether it started to be dragged. Between panels with
    /// a gap (`has_gap`) there is no line.
    pub fn show(self, ui: &Ui, palette: Palette, enabled: bool, has_gap: bool) -> Option<Drag> {
        let edge = self.edge();
        let grip = Rect::from_two_pos(edge[0], edge[1])
            .expand(4.)
            .intersect(self.bounds);
        let mut hovered = false;
        if enabled {
            let response = ui.interact(grip, Id::new(("divider", self.pane)), Sense::drag());
            hovered = response.hovered() || ui.rect_contains_pointer(grip);
            if hovered {
                ui.ctx().set_cursor_icon(self.cursor());
            }
            // The mouse may have left the divider in the frame in which it pressed.
            if let Some(press) = ui.input(|i| {
                i.pointer
                    .button_pressed(PointerButton::Primary)
                    .then(|| i.pointer.press_origin())
                    .flatten()
            }) && grip.contains(press)
                && ui.clip_rect().contains(press)
                && ui
                    .ctx()
                    .layer_id_at(press)
                    .is_none_or(|layer| layer == ui.layer_id())
            {
                return Some(Drag {
                    initial: self,
                    press,
                });
            }
        }
        if hovered {
            ui.painter()
                .line_segment(edge, Stroke::new(2., palette.hot));
        } else if !has_gap {
            ui.painter()
                .line_segment(edge, Stroke::new(1., palette.border));
        }
        None
    }
}

#[derive(Clone, Copy)]
pub struct Drag {
    pub initial: Divider,
    press: Pos2,
}

impl Drag {
    fn at(self, pos: Pos2) -> Divider {
        let delta = pos - self.press;
        let change = match self.initial.side {
            Side::Left => delta.x,
            Side::Right => -delta.x,
            Side::Top => delta.y,
            Side::Bottom => -delta.y,
        };
        self.initial.sized(self.initial.size + change)
    }

    pub fn preview(self, ui: &Ui, pos: Pos2, palette: Palette) {
        let d = self.at(pos);
        ui.ctx().set_cursor_icon(d.cursor());
        ui.painter()
            .line_segment(d.edge(), Stroke::new(2., palette.hot));
    }

    /// Keeps the new size; says whether it changed.
    pub fn finish(self, pos: Pos2, sizes: &mut SplitSizes) -> bool {
        let d = self.at(pos);
        // A click on a squeezed divider cannot erase the preference.
        if d.size == self.initial.size {
            return false;
        }
        let (saved, space) = if d.side.is_row() {
            (&mut sizes.rows, d.bounds.height())
        } else {
            (&mut sizes.columns, d.bounds.width())
        };
        saved[d.pane as usize] = if d.pane == Panel::Pdf {
            d.size / space
        } else {
            d.size
        };
        true
    }
}

#[test]
fn every_panel_on_every_side_leaves_room_for_the_editor() {
    use crate::panels::MOVABLE;
    let c = Config::default();
    let panels = [
        Panel::Tree,
        Panel::Chat,
        Panel::Pdf,
        Panel::Strip,
        Panel::Problems,
    ];
    for size in [0., 1., 340., 9999.] {
        for turn in 0..256 {
            let side = |i: usize| {
                [Side::Left, Side::Right, Side::Top, Side::Bottom][turn >> (2 * (i % 4)) & 3]
            };
            let docks: Vec<_> = panels
                .iter()
                .enumerate()
                .map(|(i, p)| (*p, side(i)))
                .collect();
            let sizes = SplitSizes {
                columns: [size; MOVABLE],
                rows: [size; MOVABLE],
            };
            // A screen of 1600x1200 fits everything, up to five on the same side.
            let mut r = Rect::from_min_max(pos2(20., 100.), pos2(1580., 1180.));
            for (i, dock) in docks.iter().enumerate() {
                let d = Divider::new(*dock, r, &c, sizes, &docks[i + 1..]);
                let least = limits(d.pane, d.side.is_row(), 0., &c)[1];
                assert!(d.size > least - 0.1, "{docks:?}");
                match d.side {
                    Side::Left => r.min.x += d.size,
                    Side::Right => r.max.x -= d.size,
                    Side::Top => r.min.y += d.size,
                    Side::Bottom => r.max.y -= d.size,
                }
                // A click without dragging changes nothing.
                let press = d.edge()[0];
                let mut same = sizes;
                assert!(!Drag { initial: d, press }.finish(press, &mut same) && same == sizes);
            }
            let has_room = r.width() > EDITOR_WIDTH - 1. && r.height() > EDITOR_HEIGHT - 1.;
            assert!(has_room, "{docks:?} {r:?}");
        }
    }
}

#[test]
fn a_drag_moves_the_edge_with_the_pointer() {
    let c = Config::default();
    let r = Rect::from_min_max(pos2(0., 0.), pos2(1000., 800.));
    for (side, by, axis) in [
        (Side::Left, 50., 0),
        (Side::Right, -50., 0),
        (Side::Top, 50., 1),
        (Side::Bottom, -50., 1),
    ] {
        for pane in [Panel::Tree, Panel::Pdf] {
            let mut sizes = SplitSizes::default();
            let d = Divider::new((pane, side), r, &c, sizes, &[]);
            let press = d.edge()[0];
            let mut to = press;
            to[axis] += by;
            assert!(
                Drag { initial: d, press }.finish(to, &mut sizes),
                "{side:?}"
            );
            let after = Divider::new((pane, side), r, &c, sizes, &[]);
            assert!((after.edge()[0] - to).length() < 0.01, "{side:?} {pane:?}");
        }
    }
}
