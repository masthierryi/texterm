//! Only on Windows: the frame seen while resizing.
//!
//! Redrawing at each point of the drag stays behind the pointer. The idea: while
//! dragging, an outline is shown, and the window changes once, at the end. In: the
//! messages of the drag. Out: the outline and the final size.
use super::{ALT_MOUSE, WindowResize, resize_direction, resize_zone};
use egui::{Pos2, Rect, ResizeDirection, pos2};
use std::{cell::Cell, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, RECT, WPARAM},
    System::SystemServices::SS_WHITERECT,
    UI::{
        Input::KeyboardAndMouse::{
            GetCapture, GetKeyState, ReleaseCapture, SetCapture, VK_ESCAPE, VK_MENU,
        },
        WindowsAndMessaging::*,
    },
};

struct Outline {
    window: HWND,
    guides: [HWND; 4],
    scale: f32,
    release: u32,
    drag: WindowResize,
}

fn gesture(event: u32, alt: bool, client: Rect, pointer: Pos2) -> Option<(ResizeDirection, u32)> {
    match (event, alt) {
        (WM_LBUTTONDOWN, false) => Some((resize_zone(client, pointer)?.0, WM_LBUTTONUP)),
        (WM_RBUTTONDOWN, true) => Some((resize_direction(client, pointer), WM_RBUTTONUP)),
        _ => None,
    }
}

thread_local! {
    // Takes ownership before calling Windows, which may enter here again at the same
    // moment.
    static ACTIVE: Cell<Option<Outline>> = const { Cell::new(None) };
}

impl Drop for Outline {
    fn drop(&mut self) {
        // Both handles belong to the thread of the window that runs this subclass.
        unsafe {
            if GetCapture() == self.window {
                ReleaseCapture();
            }
            for guide in self.guides {
                DestroyWindow(guide);
            }
        }
    }
}

impl Outline {
    fn begin(window: HWND, event: u32, point: Pos2, scale: f32) -> Option<Self> {
        let mut bounds = RECT::default();
        // The editor uses a window without a border. The geometry stays in points until
        // the final conversion to pixels.
        unsafe {
            if IsZoomed(window) != 0 || GetWindowRect(window, &mut bounds) == 0 {
                return None;
            }
            let outer = Rect::from_min_max(
                pos2(bounds.left as f32, bounds.top as f32) / scale,
                pos2(bounds.right as f32, bounds.bottom as f32) / scale,
            );
            let client = Rect::from_min_size(Pos2::ZERO, outer.size());
            let pointer = point / scale;
            let alt = ALT_MOUSE.get() && GetKeyState(VK_MENU as i32) < 0;
            let (direction, release) = gesture(event, alt, client, pointer)?;
            let guides = std::array::from_fn(|_| {
                CreateWindowExW(
                    WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_LAYERED,
                    windows_sys::core::w!("STATIC"),
                    null_mut(),
                    WS_POPUP | WS_DISABLED | SS_WHITERECT,
                    0,
                    0,
                    0,
                    0,
                    window,
                    null_mut(),
                    null_mut(),
                    null_mut(),
                )
            });
            // Let DWM retain the strips while they move, including over acrylic.
            if guides
                .iter()
                .any(|g| g.is_null() || SetLayeredWindowAttributes(*g, 0, 255, LWA_ALPHA) == 0)
            {
                for guide in guides {
                    if !guide.is_null() {
                        DestroyWindow(guide);
                    }
                }
                return None;
            }
            let outline = Self {
                window,
                guides,
                scale,
                release,
                drag: WindowResize {
                    viewport: egui::ViewportId::ROOT,
                    outer,
                    inner_size: outer.size(),
                    pointer,
                    direction,
                },
            };
            SetCapture(window);
            (GetCapture() == window && outline.draw(outer)).then_some(outline)
        }
    }

    fn draw(&self, rect: Rect) -> bool {
        let width = (rect.width() * self.scale).round() as i32;
        let height = (rect.height() * self.scale).round() as i32;
        let edge = (1.5 * self.scale).round().max(1.) as i32;
        let x = (rect.left() * self.scale).round() as i32;
        let y = (rect.top() * self.scale).round() as i32;
        // Moves four fixed strips in a single update. No whole window, new region or
        // repainted background on each movement.
        let strips = [
            (x, y, width, edge),
            (x, y + height - edge, width, edge),
            (x, y + edge, edge, height - 2 * edge),
            (x + width - edge, y + edge, edge, height - 2 * edge),
        ];
        unsafe {
            let mut batch = BeginDeferWindowPos(4);
            for (guide, (left, top, w, h)) in self.guides.into_iter().zip(strips) {
                if batch.is_null() {
                    return false;
                }
                batch = DeferWindowPos(
                    batch,
                    guide,
                    null_mut(),
                    left,
                    top,
                    w,
                    h,
                    SWP_NOZORDER | SWP_SHOWWINDOW | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
                );
            }
            !batch.is_null() && EndDeferWindowPos(batch) != 0
        }
    }
}

pub(super) fn handle(window: HWND, event: u32, wparam: WPARAM, lparam: LPARAM, scale: f32) -> bool {
    if !matches!(
        event,
        WM_LBUTTONDOWN
            | WM_LBUTTONUP
            | WM_RBUTTONDOWN
            | WM_RBUTTONUP
            | WM_MOUSEMOVE
            | WM_CAPTURECHANGED
            | WM_CANCELMODE
            | WM_NCDESTROY
            | WM_KEYDOWN
            | WM_SYSKEYDOWN
    ) {
        return false;
    }
    let point = pos2(lparam as i16 as f32, (lparam >> 16) as i16 as f32);
    let Some(outline) = ACTIVE.take() else {
        if matches!(event, WM_LBUTTONDOWN | WM_RBUTTONDOWN)
            && let Some(outline) = Outline::begin(window, event, point, scale)
        {
            ACTIVE.set(Some(outline));
            return true;
        }
        return false;
    };
    if outline.window != window {
        ACTIVE.set(Some(outline));
        return false;
    }
    if matches!(event, WM_CAPTURECHANGED | WM_CANCELMODE | WM_NCDESTROY) {
        return false;
    }
    if matches!(event, WM_KEYDOWN | WM_SYSKEYDOWN) && wparam == VK_ESCAPE as usize {
        return true;
    }
    // The button that started owns the drag, even if Alt is released first.
    if event == outline.release {
        let rect = outline.drag.target(point / outline.scale);
        let scale = outline.scale;
        drop(outline);
        // Moves and resizes the real window in a single operation, on release.
        unsafe {
            SetWindowPos(
                window,
                null_mut(),
                (rect.left() * scale).round() as i32,
                (rect.top() * scale).round() as i32,
                (rect.width() * scale).round() as i32,
                (rect.height() * scale).round() as i32,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
    } else {
        if event == WM_MOUSEMOVE {
            outline.draw(outline.drag.target(point / outline.scale));
        }
        ACTIVE.set(Some(outline));
    }
    true
}

#[test]
fn alt_right_drag_uses_the_same_outline_as_edge_drag() {
    let client = Rect::from_min_max(Pos2::ZERO, pos2(900., 600.));
    for (inside, edge) in [
        (pos2(100., 100.), pos2(1., 1.)),
        (pos2(750., 300.), pos2(899., 300.)),
        (pos2(450., 500.), pos2(450., 599.)),
    ] {
        let (direction, release) = gesture(WM_RBUTTONDOWN, true, client, inside).unwrap();
        assert_eq!(release, WM_RBUTTONUP);
        assert_eq!(
            gesture(WM_LBUTTONDOWN, false, client, edge),
            Some((direction, WM_LBUTTONUP))
        );
        assert!(gesture(WM_RBUTTONDOWN, false, client, inside).is_none());
        assert!(gesture(WM_LBUTTONDOWN, false, client, inside).is_none());
        assert!(gesture(WM_LBUTTONDOWN, true, client, edge).is_none());
    }
}
