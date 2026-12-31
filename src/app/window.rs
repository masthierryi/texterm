//! Moving and resizing a window without a frame.
//!
//! The idea: the edges are an invisible strip of a few points; the system does the
//! dragging when it knows how, and we do it where it does not. Each new size is laid out
//! again; only where that is slow, the last drawing stays until the drag rests. In: the
//! pointer. Out: requests to the system.
use super::*;
use crate::i18n::tr;
use crate::panels::Panel;

pub(super) fn apply_window_level(ctx: &Context, pinned: bool) {
    ctx.send_viewport_cmd(ViewportCommand::WindowLevel(if pinned {
        egui::WindowLevel::AlwaysOnTop
    } else {
        egui::WindowLevel::Normal
    }));
}

pub(super) fn resize_direction(rect: Rect, pos: Pos2) -> ResizeDirection {
    use ResizeDirection::*;
    let nx = ((pos.x - rect.left()) / rect.width().max(1.)).clamp(0., 1.);
    let ny = ((pos.y - rect.top()) / rect.height().max(1.)).clamp(0., 1.);
    let third = |n: f32| {
        if n < 1. / 3. {
            0
        } else if n > 2. / 3. {
            2
        } else {
            1
        }
    };
    match (third(nx), third(ny)) {
        (0, 0) => NorthWest,
        (1, 0) => North,
        (2, 0) => NorthEast,
        (0, 1) => West,
        (2, 1) => East,
        (0, 2) => SouthWest,
        (1, 2) => South,
        (2, 2) => SouthEast,
        _ if (nx - 0.5).abs() > (ny - 0.5).abs() => {
            if nx < 0.5 {
                West
            } else {
                East
            }
        }
        _ => {
            if ny < 0.5 {
                North
            } else {
                South
            }
        }
    }
}

pub(super) fn resize_zone(rect: Rect, position: Pos2) -> Option<(ResizeDirection, CursorIcon)> {
    if !rect.contains(position) {
        return None;
    }
    let left = position.x < rect.left() + 4.0;
    let right = position.x > rect.right() - 4.0;
    let top = position.y < rect.top() + 4.0;
    let bottom = position.y > rect.bottom() - 4.0;
    let zone = match (left, right, top, bottom) {
        (true, _, true, _) => (ResizeDirection::NorthWest, CursorIcon::ResizeNorthWest),
        (_, true, true, _) => (ResizeDirection::NorthEast, CursorIcon::ResizeNorthEast),
        (true, _, _, true) => (ResizeDirection::SouthWest, CursorIcon::ResizeSouthWest),
        (_, true, _, true) => (ResizeDirection::SouthEast, CursorIcon::ResizeSouthEast),
        (true, _, _, _) => (ResizeDirection::West, CursorIcon::ResizeWest),
        (_, true, _, _) => (ResizeDirection::East, CursorIcon::ResizeEast),
        (_, _, true, _) => (ResizeDirection::North, CursorIcon::ResizeNorth),
        (_, _, _, true) => (ResizeDirection::South, CursorIcon::ResizeSouth),
        _ => return None,
    };
    Some(zone)
}

pub(super) struct ResizeDrag {
    pub(super) geometry: WindowResize,
    pub(super) pending: Option<Pos2>,
    pub(super) last_sent: Option<std::time::Instant>,
    pub(super) captured: bool,
}
impl ResizeDrag {
    pub(super) fn flush(&mut self, ctx: &Context, now: std::time::Instant) {
        const INTERVAL: std::time::Duration = std::time::Duration::from_millis(16);
        let Some(pointer) = self.pending else { return };
        if let Some(last) = self.last_sent
            && let Some(wait) = (last + INTERVAL).checked_duration_since(now)
            && !wait.is_zero()
        {
            ctx.request_repaint_after_for(wait, self.geometry.viewport);
            return;
        }
        self.geometry.update(ctx, pointer);
        self.pending = None;
        self.last_sent = Some(now);
    }
}
pub(super) struct WindowResize {
    /// The window being resized.
    pub(super) viewport: egui::ViewportId,
    pub(super) outer: Rect,
    pub(super) inner_size: egui::Vec2,
    pub(super) pointer: Pos2,
    pub(super) direction: ResizeDirection,
}
impl WindowResize {
    pub(super) fn target(&self, pointer: Pos2) -> Rect {
        use ResizeDirection::*;
        let delta = pointer - self.pointer;
        let mut origin = self.outer.min;
        let mut size = self.inner_size;
        match self.direction {
            West | NorthWest | SouthWest => {
                size.x = (size.x - delta.x).max(360.);
                origin.x += self.inner_size.x - size.x;
            }
            East | NorthEast | SouthEast => size.x = (size.x + delta.x).max(360.),
            _ => {}
        }
        match self.direction {
            North | NorthWest | NorthEast => {
                size.y = (size.y - delta.y).max(240.);
                origin.y += self.inner_size.y - size.y;
            }
            South | SouthEast | SouthWest => size.y = (size.y + delta.y).max(240.),
            _ => {}
        }
        Rect::from_min_size(origin, size)
    }
    pub(super) fn update(&self, ctx: &Context, pointer: Pos2) -> Rect {
        let target = self.target(pointer);
        let id = self.viewport;
        if !matches!(
            self.direction,
            ResizeDirection::East | ResizeDirection::South | ResizeDirection::SouthEast
        ) {
            ctx.send_viewport_cmd_to(id, ViewportCommand::OuterPosition(target.min));
        }
        ctx.send_viewport_cmd_to(id, ViewportCommand::InnerSize(target.size()));
        ctx.request_repaint_of(id);
        target
    }
}

/// More than this, and a frame at 60 per second has no time for the graphics card.
const SLOW_LAYOUT: std::time::Duration = std::time::Duration::from_millis(12);

/// How full is the image where egui keeps the letters, from 0 to 1.
pub(super) fn letters_filled(ctx: &Context) -> f32 {
    ctx.fonts(|fonts| fonts.font_atlas_fill_ratio())
}

impl Texterm {
    /// Serves the requests to move, close or change the style of the window.
    pub(super) fn window_requests(&mut self, ctx: &Context) {
        if ctx.input(|input| !input.focused) {
            self.split_drag = None;
            self.secondary_resize = None;
            self.suppress_pointer_release = false;
        }
        if self.permit_close
            && let Some(deadline) = self.quit_notice
        {
            let remaining = deadline.saturating_duration_since(std::time::Instant::now());
            if remaining.is_zero() {
                ctx.send_viewport_cmd(ViewportCommand::Close);
            } else {
                egui::Area::new(Id::new("session-sync-notice")).order(egui::Order::Tooltip).anchor(egui::Align2::CENTER_TOP,vec2(0.,12.)).show(ctx,|ui|{
egui::Frame::popup(ui.style()).show(ui,|ui|ui.label(tr("Server stopped. Git Sync pending. Reopen the project to review changes.")));
});
                ctx.request_repaint_after(remaining);
            }
        }
        if let Some(command) = self.native_gesture.take() {
            if command == ViewportCommand::Close {
                self.request(Pending::Quit, ctx)
            } else {
                ctx.send_viewport_cmd(command);
            }
        }
        if ctx.input(|input| input.viewport().close_requested())
            && !self.permit_close
            && (self.collaboration.running()
                || self.collaboration.copy_busy()
                || self.dirty_for(Pending::Quit).is_some()
                || self
                    .buffers
                    .iter()
                    .any(|b| !b.session_created_images.is_empty()))
        {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.cancel_figure();
            self.request(Pending::Quit, ctx);
        }
        // egui draws the letters in one image and starts it again with other fonts, or when it
        // is almost full. What was laid out before would show whatever is in those places now.
        let is_new_image = letters_filled(ctx) < self.letters_filled;
        let fonts = self.next_fonts.take();
        if is_new_image || fonts.is_some() {
            self.layout_cache.fonts_reloaded();
            self.live_strip = Default::default();
            self.page = Default::default();
            if let Some(preview) = &mut self.fast_preview {
                *preview = Default::default();
            }
        }
        if let Some((editor, gui)) = fonts {
            self.font = editor;
            self.ui_font = gui;
        }
    }

    /// Follows the resizing of the window. True when an image of the last frame was
    /// painted instead of laying everything out again.
    pub(super) fn follow_window_resize(&mut self, ui: &mut Ui, ctx: &Context) -> bool {
        let viewport = ctx.viewport_rect().size();
        let changing = self.last_viewport != viewport
            && self.last_viewport.is_finite()
            && self.last_viewport != egui::Vec2::ZERO;
        self.last_viewport = viewport;
        let now = std::time::Instant::now();
        if self
            .secondary_resize
            .as_ref()
            .is_some_and(|drag| drag.captured)
        {
            self.resize_cache.paint(ui, ui.max_rect());
            return true;
        }
        // Waits for the window to confirm the last command. A manager with limits may
        // choose another size.
        let committing = self.resize_commit.is_some();
        if let Some((size, deadline)) = self.resize_commit {
            if (viewport - size).abs().max_elem() > 1. && now < deadline {
                ctx.request_repaint_after(deadline - now);
                self.resize_cache.paint(ui, ui.max_rect());
                return true;
            }
            self.resize_commit = None;
        }
        let cached_resize = self.resize_until.is_some();
        if changing && !committing && self.secondary_resize.is_none() && self.split_drag.is_none() {
            self.resize_until = Some(now + std::time::Duration::from_millis(90));
        }
        if let Some(wait) = self
            .resize_until
            .and_then(|t| t.checked_duration_since(now))
        {
            ctx.request_repaint_after(wait);
            // The kept drawing has the old size: the panels stop while what is over them
            // follows the window, and at the end all jumps. It is only for when the layout
            // does not fit in a frame. A menu that misses a frame closes.
            if cached_resize
                && self.layout_time > SLOW_LAYOUT
                && !egui::Popup::is_any_open(ctx)
                && (changing
                    || ctx.input(|i| {
                        i.events.iter().all(|event| {
                            matches!(
                                event,
                                Event::PointerMoved(_) | Event::MouseMoved(_) | Event::PointerGone
                            )
                        })
                    }))
            {
                self.resize_cache.paint(ui, ui.max_rect());
                return true;
            }
        } else {
            self.resize_until = None;
        }
        false
    }

    /// Follows the drag of a divider between panels, like `follow_window_resize`.
    pub(super) fn follow_divider(&mut self, ui: &mut Ui, ctx: &Context) -> bool {
        if let Some(drag) = self.split_drag {
            let (pointer, down, released) = ctx.input(|i| {
                (
                    i.pointer.interact_pos(),
                    i.pointer.primary_down(),
                    i.pointer.primary_released(),
                )
            });
            if down {
                // Repeats the frame of the click while dragging. Only the guide moves;
                // the editor, the PDF and the other panels are laid out again on release.
                self.resize_cache.paint(ui, ui.max_rect());
                if let Some(pos) = pointer {
                    drag.preview(ui, pos, crate::theme::palette(&self.config));
                }
                return true;
            }
            self.split_drag = None;
            if released
                && let Some(pos) = pointer
                && drag.finish(pos, &mut self.project.splits)
            {
                if let Some(root) = &self.project.project_root {
                    if self.config.remember_project_state
                        && let Err(e) = self.project.splits.save(root)
                    {
                        self.notices = Some(message(
                            &self.strings.project_error,
                            "error",
                            &e.to_string(),
                        ));
                    }
                } else {
                    // Keeps the factory values of the documents without a project.
                    let mut c = self.config.clone();
                    let splits = &mut self.project.splits;
                    let (tree, problems) = (Panel::Tree as usize, Panel::Problems as usize);
                    if splits.columns[tree] > 0. {
                        c.project_tree_width = std::mem::take(&mut splits.columns[tree]);
                    }
                    if splits.rows[problems] > 0. {
                        c.problems_panel_height = std::mem::take(&mut splits.rows[problems]);
                    }
                    if c != self.config {
                        self.persist(c, ctx);
                    }
                }
            }
            ctx.request_repaint();
        }
        false
    }

    /// Takes the image that the next frames of a resize are going to paint.
    pub(super) fn capture_resize(&mut self, ui: &mut Ui, ctx: &Context) {
        let palette = crate::theme::palette(&self.config);
        if self.split_drag.is_some()
            || self.resize_until.is_some()
            || self.secondary_resize.is_some()
        {
            self.resize_cache.capture(ui);
            // The line that moves stays out of the kept content of the panel.
            if let Some(drag) = self.split_drag
                && let Some(pos) = ctx.input(|i| i.pointer.interact_pos())
            {
                drag.preview(ui, pos, palette);
            }
            if let Some(drag) = &mut self.secondary_resize {
                drag.captured = true;
            }
        }
    }
}
