//! Resizing and placing the frameless window.
use super::*;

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
            ctx.request_repaint_after(wait);
            return;
        }
        self.geometry.update(ctx, pointer);
        self.pending = None;
        self.last_sent = Some(now);
    }
}
pub(super) struct WindowResize {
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
        ctx.send_viewport_cmd(ViewportCommand::OuterPosition(target.min));
        ctx.send_viewport_cmd(ViewportCommand::InnerSize(target.size()));
        ctx.request_repaint();
        target
    }
}
