//! Only on Windows: messages of the window that egui does not take care of.
//!
//! The idea: to listen to the window before it and answer only what is missing, such as
//! Alt alone, which would open a menu that does not exist. In: messages of the system.
//! Out: the answer, or the message passed on.
use super::*;

use std::cell::Cell;
use windows_sys::Win32::Foundation::HWND;

thread_local! {
    static WINDOW_SCALE: Cell<f32> = const { Cell::new(1.) };
    static PDF_SCALE: Cell<f32> = const { Cell::new(1.) };
    static ALT_MOUSE: Cell<bool> = const { Cell::new(true) };
    static PDF: Cell<Option<(HWND, config::WindowBackdrop, bool, egui::Color32)>> = const { Cell::new(None) };
}

pub(super) fn window_input(ctx: &Context, config: &Config) {
    WINDOW_SCALE.set(ctx.pixels_per_point());
    ALT_MOUSE.set(config.alt_mouse_window);
}

pub(super) fn pdf_input(ctx: &Context, title: &str, c: &Config) {
    use ui::styles::backdrop;
    PDF_SCALE.set(ctx.pixels_per_point());
    let previous = PDF.get();
    let hwnd = if let Some((hwnd, ..)) = previous {
        hwnd
    } else {
        let Some(hwnd) = backdrop::pdf_window(title) else {
            return;
        };
        if !install(hwnd, 2) {
            return;
        }
        hwnd
    };
    let next = (
        hwnd,
        c.window_backdrop,
        c.transparent_surface(),
        crate::theme::palette(c).bg,
    );
    if previous != Some(next) {
        PDF.set(Some(next));
        // The subclass clears PDF as soon as the native window is destroyed.
        unsafe { backdrop::apply_to(hwnd, c) };
    }
}
pub(super) mod resize_outline;

pub(super) fn suppress_windows_key_menu(context: &eframe::CreationContext<'_>) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    if let Ok(window) = context.window_handle()
        && let RawWindowHandle::Win32(window) = window.as_raw()
        && install(window.hwnd.get() as HWND, 1)
    {
        crate::desktop::set_dialog_owner(Some(window));
    }
}

fn install(hwnd: HWND, id: usize) -> bool {
    use windows_sys::Win32::{
        Foundation::{LPARAM, LRESULT, WPARAM},
        UI::{
            Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_MENU},
            Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
            WindowsAndMessaging::{
                GWL_STYLE, SC_KEYMENU, STYLESTRUCT, WM_NCDESTROY, WM_STYLECHANGING, WM_SYSCOMMAND,
                WS_CAPTION, WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_POPUP, WS_SYSMENU, WS_THICKFRAME,
            },
        },
    };

    unsafe extern "system" fn window_proc(
        window: HWND,
        event: u32,
        wparam: WPARAM,
        lparam: LPARAM,
        id: usize,
        _: usize,
    ) -> LRESULT {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            IsZoomed, WM_ERASEBKGND, WM_NCACTIVATE, WM_NCCALCSIZE, WM_NCPAINT,
        };
        match event {
            // winit needs the activation AND the keyboard focus to emit Focused. -1
            // prevents the system from painting the frame without swallowing the
            // activation.
            WM_NCACTIVATE => return unsafe { DefSubclassProc(window, event, wparam, -1) },
            WM_NCPAINT => return 0,
            // The swap chain supplies every pixel. A GDI erase flashes between frames.
            WM_ERASEBKGND => return 1,
            windows_sys::Win32::UI::WindowsAndMessaging::WM_GETMINMAXINFO if lparam != 0 => {
                use windows_sys::Win32::{
                    Graphics::Gdi::{
                        GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
                    },
                    UI::WindowsAndMessaging::MINMAXINFO,
                };
                // Keeps the limits of winit, but also limits the outer frame.
                let result = unsafe { DefSubclassProc(window, event, wparam, lparam) };
                let monitor = unsafe { MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST) };
                let mut info = MONITORINFO {
                    cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                    ..Default::default()
                };
                if unsafe { GetMonitorInfoW(monitor, &mut info) } != 0 {
                    let limits = unsafe { &mut *(lparam as *mut MINMAXINFO) };
                    let work = info.rcWork;
                    limits.ptMaxPosition.x = work.left - info.rcMonitor.left;
                    limits.ptMaxPosition.y = work.top - info.rcMonitor.top;
                    limits.ptMaxSize.x = work.right - work.left;
                    limits.ptMaxSize.y = work.bottom - work.top;
                }
                return result;
            }
            WM_NCCALCSIZE => {
                // The first RECT has the same address in both forms of WM_NCCALCSIZE. A
                // thick maximized frame goes beyond the useful area of the monitor.
                if lparam != 0 && unsafe { IsZoomed(window) } != 0 {
                    use windows_sys::Win32::Graphics::Gdi::{
                        GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromRect,
                    };
                    let bounds =
                        unsafe { &mut *(lparam as *mut windows_sys::Win32::Foundation::RECT) };
                    let mut info = MONITORINFO {
                        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                        ..Default::default()
                    };
                    let monitor = unsafe { MonitorFromRect(bounds, MONITOR_DEFAULTTONEAREST) };
                    if unsafe { GetMonitorInfoW(monitor, &mut info) } != 0 {
                        *bounds = info.rcWork;
                    }
                }
                return 0;
            }
            _ => {}
        }
        let scale = if id == 1 {
            WINDOW_SCALE.get()
        } else {
            PDF_SCALE.get()
        };
        if resize_outline::handle(window, event, wparam, lparam, scale) {
            return 0;
        }
        // Keeps the moving of the system, and goes back to its resizing if the outline
        // fails.
        if event == windows_sys::Win32::UI::WindowsAndMessaging::WM_LBUTTONDOWN {
            use windows_sys::Win32::{
                Foundation::{POINT, RECT},
                Graphics::Gdi::ClientToScreen,
                UI::WindowsAndMessaging::*,
            };
            let mut client = RECT::default();
            let mut point = POINT {
                x: lparam as i16 as i32,
                y: (lparam >> 16) as i16 as i32,
            };
            if unsafe { GetClientRect(window, &mut client) } != 0 {
                let bounds = Rect::from_min_size(
                    Pos2::ZERO,
                    vec2(client.right as f32, client.bottom as f32) / scale,
                );
                let pos = pos2(point.x as f32 / scale, point.y as f32 / scale);
                let alt_drag = ALT_MOUSE.get()
                    && unsafe {
                        GetKeyState(VK_MENU as i32) < 0 && GetKeyState(VK_CONTROL as i32) >= 0
                    };
                let hit = if alt_drag {
                    Some(HTCAPTION)
                } else if let Some((edge, _)) =
                    resize_zone(bounds, pos).filter(|_| unsafe { IsZoomed(window) == 0 })
                {
                    Some(match edge {
                        ResizeDirection::North => HTTOP,
                        ResizeDirection::South => HTBOTTOM,
                        ResizeDirection::East => HTRIGHT,
                        ResizeDirection::West => HTLEFT,
                        ResizeDirection::NorthEast => HTTOPRIGHT,
                        ResizeDirection::NorthWest => HTTOPLEFT,
                        ResizeDirection::SouthEast => HTBOTTOMRIGHT,
                        ResizeDirection::SouthWest => HTBOTTOMLEFT,
                    })
                } else {
                    None
                };
                if let Some(hit) = hit
                    && unsafe { ClientToScreen(window, &mut point) } != 0
                {
                    let screen = (point.x as u16 as usize) | ((point.y as u16 as usize) << 16);
                    return unsafe {
                        DefWindowProcW(window, WM_NCLBUTTONDOWN, hit as usize, screen as isize)
                    };
                }
            }
        }
        if event == WM_STYLECHANGING && wparam as i32 == GWL_STYLE {
            // Prevents the style changes of winit from bringing back WS_CAPTION and
            // WS_SYSMENU.
            let styles = unsafe { &mut *(lparam as *mut STYLESTRUCT) };
            styles.styleNew = (styles.styleNew & !(WS_POPUP | WS_CAPTION | WS_SYSMENU))
                | WS_THICKFRAME
                | WS_MINIMIZEBOX
                | WS_MAXIMIZEBOX;
            return 0;
        }
        if event == WM_SYSCOMMAND && wparam & 0xfff0 == SC_KEYMENU as usize {
            return 0;
        }
        // Windows calls this on the thread of the window, with the live handle.
        unsafe {
            if event == WM_NCDESTROY {
                if id == 1 {
                    crate::desktop::set_dialog_owner(None);
                } else {
                    PDF.set(None);
                }
                RemoveWindowSubclass(window, Some(window_proc), id);
            }
            DefSubclassProc(window, event, wparam, lparam)
        }
    }

    // Both viewports are created by eframe on this thread.
    unsafe { SetWindowSubclass(hwnd, Some(window_proc), id, 0) != 0 }
}
