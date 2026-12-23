use crate::config::{Config, PaneSide, SplitSizes};
use crate::theme::Palette;
use egui::{CursorIcon, Id, PointerButton, Pos2, Rect, Sense, Stroke, Ui, pos2};

const EDITOR: f32 = 200.;
const PDF: f32 = 136.;
const CHAT: f32 = 216.;
const EDITOR_HEIGHT: f32 = 160.;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Pane {
    Tree,
    Chat,
    Pdf,
    Problems,
    /// The live preview strip.
    Strip,
}

impl Pane {
    /// Below the text, and not beside it.
    fn is_row(self) -> bool {
        matches!(self, Self::Problems | Self::Strip)
    }
}

#[derive(Clone, Copy)]
pub struct Divider {
    pub pane: Pane,
    pub bounds: Rect,
    pub size: f32,
    left: bool,
    min: f32,
    max: f32,
}

impl Divider {
    // Each dock reserves the minimum for all panes still to be laid out.
    // On exceptionally small windows share the shortage proportionally.
    fn new(
        pane: Pane,
        bounds: Rect,
        size: f32,
        min: f32,
        cap: f32,
        reserve: f32,
        left: bool,
    ) -> Self {
        let space = if pane.is_row() {
            bounds.height()
        } else {
            bounds.width()
        }
        .max(0.);
        let min = min * (space / (min + reserve)).min(1.);
        let max = (space - reserve).min(cap).max(min);
        Self {
            pane,
            bounds,
            left,
            size: size.clamp(min, max),
            min,
            max,
        }
    }

    pub fn tree(bounds: Rect, c: &Config, sizes: SplitSizes, pdf: bool, chat: bool) -> Self {
        let reserve = EDITOR + if pdf { PDF } else { 0. } + if chat { CHAT } else { 0. };
        Self::new(
            Pane::Tree,
            bounds,
            sizes.tree_width.unwrap_or(c.project_tree_width),
            160.,
            560.,
            reserve,
            c.project_tree_side == PaneSide::Left,
        )
    }

    pub fn chat(bounds: Rect, sizes: SplitSizes, pdf: bool) -> Self {
        Self::new(
            Pane::Chat,
            bounds,
            sizes.chat_width,
            CHAT,
            f32::INFINITY,
            EDITOR + if pdf { PDF } else { 0. },
            false,
        )
    }

    pub fn pdf(bounds: Rect, c: &Config, sizes: SplitSizes) -> Self {
        let w = bounds.width();
        Self::new(
            Pane::Pdf,
            bounds,
            w * (1. - sizes.editor_ratio),
            PDF.max(w * 0.2),
            w * 0.8,
            EDITOR,
            c.pdf_viewer_side == PaneSide::Left,
        )
    }

    pub fn problems(bounds: Rect, c: &Config, sizes: SplitSizes) -> Self {
        Self::new(
            Pane::Problems,
            bounds,
            sizes.problems_height.unwrap_or(c.problems_panel_height),
            90.,
            450.,
            EDITOR_HEIGHT,
            false,
        )
    }

    pub fn strip(bounds: Rect, height: f32) -> Self {
        let reserve = EDITOR_HEIGHT;
        Self::new(Pane::Strip, bounds, height, 26., 450., reserve, false)
    }

    fn edge(self) -> [Pos2; 2] {
        let r = self.bounds;
        if self.pane.is_row() {
            let y = r.bottom() - self.size;
            [pos2(r.left(), y), pos2(r.right(), y)]
        } else {
            let x = if self.left {
                r.left() + self.size
            } else {
                r.right() - self.size
            };
            [pos2(x, r.top()), pos2(x, r.bottom())]
        }
    }

    fn cursor(self) -> CursorIcon {
        if self.pane.is_row() {
            CursorIcon::ResizeVertical
        } else {
            CursorIcon::ResizeHorizontal
        }
    }

    pub fn show(self, ui: &Ui, palette: Palette, enabled: bool) -> Option<Drag> {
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
            // The pointer may already have moved beyond the grip on the press frame.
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
        // Framed panes already have space between them.
        if !hovered && super::widgets::active_style(ui).0.has_shell() {
            return None;
        }
        ui.painter().line_segment(
            edge,
            Stroke::new(
                1.,
                if hovered {
                    palette.accent
                } else {
                    palette.border
                },
            ),
        );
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
        let mut d = self.initial;
        let delta = pos - self.press;
        let change = if d.pane.is_row() {
            -delta.y
        } else if d.left {
            delta.x
        } else {
            -delta.x
        };
        d.size = (d.size + change).clamp(d.min, d.max);
        d
    }

    pub fn preview(self, ui: &Ui, pos: Pos2, palette: Palette) {
        let d = self.at(pos);
        ui.ctx().set_cursor_icon(d.cursor());
        ui.painter()
            .line_segment(d.edge(), Stroke::new(1., palette.accent));
    }

    pub fn finish(self, pos: Pos2, sizes: &mut SplitSizes) -> bool {
        let d = self.at(pos);
        // Clicking a temporarily clamped divider must not replace the preference.
        if d.size == self.initial.size {
            return false;
        }
        match d.pane {
            Pane::Tree => sizes.tree_width = Some(d.size),
            Pane::Chat => sizes.chat_width = d.size,
            Pane::Pdf => sizes.editor_ratio = (1. - d.size / d.bounds.width()).clamp(0.2, 0.8),
            Pane::Problems => sizes.problems_height = Some(d.size),
            Pane::Strip => sizes.strip_height = Some(d.size),
        }
        true
    }
}

#[test]
fn all_docks_reserve_the_editor_and_keep_unclamped_preferences() {
    let c = Config::default();
    for ratio in [0.2, 0.5, 0.8] {
        for size in [1., 340., 10000.] {
            let mut sizes = SplitSizes {
                tree_width: Some(size),
                chat_width: size,
                editor_ratio: ratio,
                problems_height: Some(size),
                strip_height: Some(size),
            };
            let original = sizes;
            // Allow for outer padding, menu, tabs, status and preview at 800x600.
            let mut r = Rect::from_min_max(pos2(20., 100.), pos2(780., 480.));
            let tree = Divider::tree(r, &c, sizes, true, true);
            assert!(tree.size >= 160.);
            r.min.x += tree.size;
            let chat = Divider::chat(r, sizes, true);
            assert!(chat.size >= CHAT);
            r.max.x -= chat.size;
            let pdf = Divider::pdf(r, &c, sizes);
            assert!(pdf.size >= PDF);
            r.max.x -= pdf.size;
            let problems = Divider::problems(r, &c, sizes);
            assert!(problems.size >= 90.);
            assert!(r.width() >= EDITOR && r.height() - problems.size >= EDITOR_HEIGHT);
            let press = tree.edge()[0];
            assert!(
                !Drag {
                    initial: tree,
                    press
                }
                .finish(press, &mut sizes)
            );
            assert_eq!(sizes, original);
        }
    }
}
