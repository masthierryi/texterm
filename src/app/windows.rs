//! Só no Windows: mensagens da janela de que o egui não cuida.
//!
//! Ideia central: ouvir a janela antes dele e responder só ao que falta, como o Alt
//! sozinho, que abriria um menu que não existe. Entra: mensagens do sistema. Sai: a
//! resposta, ou a mensagem adiante.
use super::*;

thread_local! {
    pub(super) static WINDOW_SCALE:std::cell::Cell<f32>=const{std::cell::Cell::new(1.)};
    pub(super) static TREE_FOCUSED: std::cell::Cell<bool> = const {std::cell::Cell::new(false)};
    pub(super) static CLIPBOARD_KEYS:std::cell::RefCell<Vec<Event>>=const{std::cell::RefCell::new(Vec::new())};
}
pub(super) mod resize_outline;

pub(super) fn suppress_windows_key_menu(context: &eframe::CreationContext<'_>) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        UI::{
            Input::KeyboardAndMouse::{GetKeyState, VK_C, VK_CONTROL, VK_MENU, VK_SHIFT, VK_V},
            Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
            WindowsAndMessaging::{
                GWL_STYLE, SC_KEYMENU, STYLESTRUCT, WM_KEYDOWN, WM_NCDESTROY, WM_STYLECHANGING,
                WM_SYSCOMMAND, WM_SYSKEYDOWN, WS_CAPTION, WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_POPUP,
                WS_SYSMENU, WS_THICKFRAME,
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
            IsZoomed, WM_NCACTIVATE, WM_NCCALCSIZE, WM_NCPAINT,
        };
        match event {
            // O winit precisa da ativação E do foco do teclado para emitir Focused. -1
            // impede o sistema de pintar a moldura sem engolir a ativação.
            WM_NCACTIVATE => return unsafe { DefSubclassProc(window, event, wparam, -1) },
            WM_NCPAINT => return 0,
            windows_sys::Win32::UI::WindowsAndMessaging::WM_GETMINMAXINFO if lparam != 0 => {
                use windows_sys::Win32::{
                    Graphics::Gdi::{
                        GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
                    },
                    UI::WindowsAndMessaging::MINMAXINFO,
                };
                // Mantém os limites do winit, mas também limita a moldura de fora.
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
                // O primeiro RECT tem o mesmo endereço nas duas formas de WM_NCCALCSIZE. Uma
                // moldura grossa maximizada passa da área útil do monitor.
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
        if resize_outline::handle(window, event, wparam, lparam) {
            return 0;
        }
        // Mantém o mover do sistema, e volta ao redimensionar dele se o contorno
        // falhar.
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
            let scale = WINDOW_SCALE.get();
            if unsafe { GetClientRect(window, &mut client) } != 0 {
                let bounds = Rect::from_min_size(
                    Pos2::ZERO,
                    vec2(client.right as f32, client.bottom as f32) / scale,
                );
                let pos = pos2(point.x as f32 / scale, point.y as f32 / scale);
                let alt_drag = unsafe {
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
        // O egui-winit consome os atalhos da área de transferência e descarta o colar
        // quando não há texto nela. A árvore usa a sua própria, de arquivos.
        if matches!(event, WM_KEYDOWN | WM_SYSKEYDOWN) && matches!(wparam as u16, VK_V | VK_C) {
            let down = |key: u16| unsafe { GetKeyState(key as i32) < 0 };
            let alt = down(VK_MENU);
            let shift = down(VK_SHIFT);
            if down(VK_CONTROL)
                && (matches!(
                    (wparam as u16, alt, shift),
                    (VK_V, true, false) | (VK_C, false, true)
                ) || TREE_FOCUSED.get() && wparam as u16 == VK_V && !alt && !shift)
            {
                let key = if wparam as u16 == VK_V {
                    Key::V
                } else {
                    Key::C
                };
                let modifiers = egui::Modifiers {
                    ctrl: true,
                    command: true,
                    alt,
                    shift,
                    ..Default::default()
                };
                if lparam & (1 << 30) == 0 {
                    CLIPBOARD_KEYS.with_borrow_mut(|events| {
                        events.push(Event::Key {
                            key,
                            physical_key: Some(key),
                            modifiers,
                            pressed: true,
                            repeat: false,
                        })
                    });
                    unsafe {
                        windows_sys::Win32::Graphics::Gdi::InvalidateRect(
                            window,
                            std::ptr::null(),
                            0,
                        );
                    }
                }
                return 0;
            }
        }
        if event == WM_STYLECHANGING && wparam as i32 == GWL_STYLE {
            // Impede que as mudanças de estilo do winit tragam de volta WS_CAPTION e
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
        // O Windows chama isto na linha da janela, com o identificador vivo.
        unsafe {
            if event == WM_NCDESTROY {
                crate::desktop::set_dialog_owner(None);
                RemoveWindowSubclass(window, Some(window_proc), id);
            }
            DefSubclassProc(window, event, wparam, lparam)
        }
    }

    if let Ok(window) = context.window_handle()
        && let RawWindowHandle::Win32(window) = window.as_raw()
    {
        // O eframe cria a janela nesta linha antes de construir o programa.
        unsafe {
            if SetWindowSubclass(window.hwnd.get() as HWND, Some(window_proc), 1, 0) != 0 {
                crate::desktop::set_dialog_owner(Some(window));
            }
        }
    }
}
