//! Window backdrop: Windows DWM glass (Acrylic / Mica) and a procedural grain overlay.
use crate::config::Config;
#[cfg(windows)]
use crate::config::WindowBackdrop;

const GRAIN: usize = 128;

/// Deterministic tileable value noise, centered around mid-gray.
pub fn grain_image() -> egui::ColorImage {
    let mut state = 0x9E37_79B9_u32;
    let pixels = (0..GRAIN * GRAIN)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            let v = (state >> 24) as u8;
            egui::Color32::from_gray(v)
        })
        .collect();
    egui::ColorImage {
        size: [GRAIN, GRAIN],
        source_size: egui::vec2(GRAIN as f32, GRAIN as f32),
        pixels,
    }
}

/// Grain over `rect` when `backdrop_noise > 0`. The texture is created once.
pub fn grain(ctx: &egui::Context, rect: egui::Rect, c: &Config) -> egui::Shape {
    if c.backdrop_noise <= 0. || !rect.is_positive() {
        return egui::Shape::Noop;
    }
    let id = egui::Id::new("backdrop_grain");
    let texture = match ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)) {
        Some(t) => t,
        None => {
            let t = ctx.load_texture(
                "backdrop_grain",
                grain_image(),
                egui::TextureOptions::NEAREST_REPEAT,
            );
            ctx.data_mut(|d| d.insert_temp(id, t.clone()));
            t
        }
    };
    let ppp = ctx.pixels_per_point();
    let uv = egui::Rect::from_min_size(egui::Pos2::ZERO, rect.size() * ppp / GRAIN as f32);
    // Zero alpha makes the tint additive: grain lightens and never darkens the glass.
    let k = (c.backdrop_noise.clamp(0., 1.) * 0.12 * 255.) as u8;
    let tint = egui::Color32::from_rgba_premultiplied(k, k, k, 0);
    egui::Shape::image(texture.id(), rect, uv, tint)
}

#[cfg(windows)]
static HWND: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

#[cfg(windows)]
pub fn strip_native_caption(hwnd: windows_sys::Win32::Foundation::HWND) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GWL_STYLE, GetWindowLongPtrW, SWP_FRAMECHANGED, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
        SetWindowLongPtrW, SetWindowPos, WS_CAPTION, WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_POPUP,
        WS_SYSMENU, WS_THICKFRAME,
    };
    if hwnd.is_null() {
        return;
    }
    // SAFETY: `hwnd` is a live top-level Win32 window belonging to this process.
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
        // Overlapped frameless style (no WS_POPUP, which disables Win11 DWM backdrops)
        // without WS_CAPTION/WS_SYSMENU so DWM never draws native caption buttons.
        let next = (style & !(WS_POPUP | WS_CAPTION | WS_SYSMENU))
            | WS_THICKFRAME
            | WS_MINIMIZEBOX
            | WS_MAXIMIZEBOX;
        if next != style {
            SetWindowLongPtrW(hwnd, GWL_STYLE, next as isize);
            SetWindowPos(
                hwnd,
                std::ptr::null_mut(),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_FRAMECHANGED,
            );
        }
    }
}

#[cfg(windows)]
pub fn attach(context: &eframe::CreationContext<'_>, c: &Config) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    if let Ok(window) = context.window_handle()
        && let RawWindowHandle::Win32(window) = window.as_raw()
    {
        let hwnd = window.hwnd.get();
        HWND.store(hwnd, std::sync::atomic::Ordering::Relaxed);
        apply(c);
    }
}

#[cfg(not(windows))]
pub fn attach(_: &eframe::CreationContext<'_>, _: &Config) {}

/// Windows build number from `RtlGetVersion`, which unlike `GetVersionEx`
/// is not capped by the application manifest.
#[cfg(windows)]
fn windows_build() -> u32 {
    use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
    #[repr(C)]
    struct VersionInfo {
        size: u32,
        major: u32,
        minor: u32,
        build: u32,
        platform: u32,
        service_pack: [u16; 128],
    }
    type RtlGetVersion = unsafe extern "system" fn(*mut VersionInfo) -> i32;
    let module: Vec<u16> = "ntdll.dll\0".encode_utf16().collect();
    // SAFETY: ntdll is mapped into every process; the signature matches
    // RtlGetVersion(PRTL_OSVERSIONINFOW) and `info` outlives the call.
    unsafe {
        let ntdll = GetModuleHandleW(module.as_ptr());
        if ntdll.is_null() {
            return 0;
        }
        let Some(proc) = GetProcAddress(ntdll, c"RtlGetVersion".as_ptr().cast()) else {
            return 0;
        };
        let get: RtlGetVersion = std::mem::transmute(proc);
        let mut info = VersionInfo {
            size: std::mem::size_of::<VersionInfo>() as u32,
            major: 0,
            minor: 0,
            build: 0,
            platform: 0,
            service_pack: [0; 128],
        };
        if get(&mut info) == 0 { info.build } else { 0 }
    }
}

/// First Windows 11 build with `DWMWA_SYSTEMBACKDROP_TYPE` (22H2).
#[cfg(windows)]
const SYSTEM_BACKDROP_BUILD: u32 = 22621;

/// Applies the backdrop. Translucency comes from per-pixel swapchain alpha so
/// text and icons stay crisp.
#[cfg(windows)]
pub fn apply(c: &Config) {
    use windows_sys::Win32::{
        Foundation::HWND as Handle,
        Graphics::Dwm::{
            DWMSBT_MAINWINDOW, DWMSBT_NONE, DWMSBT_TRANSIENTWINDOW, DWMWA_SYSTEMBACKDROP_TYPE,
            DWMWA_USE_IMMERSIVE_DARK_MODE, DwmExtendFrameIntoClientArea, DwmSetWindowAttribute,
        },
        UI::Controls::MARGINS,
    };
    let hwnd = HWND.load(std::sync::atomic::Ordering::Relaxed) as Handle;
    if hwnd.is_null() {
        return;
    }
    strip_native_caption(hwnd);
    let palette = crate::theme::palette(c);
    let dark = i32::from(palette.bg.r() < 128);
    let needs_alpha = c.window_backdrop != WindowBackdrop::Solid || c.window_opacity < 0.999;
    let win11 = windows_build() >= SYSTEM_BACKDROP_BUILD;

    // SAFETY: hwnd belongs to this process' live eframe window; pointers outlive the calls.
    unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
            (&dark as *const i32).cast(),
            4,
        );
    }

    if win11 {
        let extend = if needs_alpha { -1 } else { 0 };
        let margins = MARGINS {
            cxLeftWidth: extend,
            cxRightWidth: extend,
            cyTopHeight: extend,
            cyBottomHeight: extend,
        };
        let kind = match c.window_backdrop {
            WindowBackdrop::Solid => DWMSBT_NONE,
            WindowBackdrop::Acrylic => DWMSBT_TRANSIENTWINDOW,
            WindowBackdrop::Mica => DWMSBT_MAINWINDOW,
        };
        // SAFETY: hwnd is live and Win11 >= 22621 supports DWMWA_SYSTEMBACKDROP_TYPE.
        unsafe {
            DwmExtendFrameIntoClientArea(hwnd, &margins);
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_SYSTEMBACKDROP_TYPE as u32,
                (&kind as *const i32).cast(),
                4,
            );
        }
    } else if c.window_backdrop == WindowBackdrop::Solid {
        // Windows 10 / early 11 regular per-pixel transparency (no blur).
        accent_policy(hwnd, 0, 0);
        let extend = if needs_alpha { -1 } else { 0 };
        let margins = MARGINS {
            cxLeftWidth: extend,
            cxRightWidth: extend,
            cyTopHeight: extend,
            cyBottomHeight: extend,
        };
        // SAFETY: hwnd is live.
        unsafe {
            DwmExtendFrameIntoClientArea(hwnd, &margins);
        }
    } else {
        // Windows 10 Acrylic/Blur fallback: avoid extending DWM margins over WCA
        // and keep tint alpha >= 0x18 so DWM does not black out Acrylic.
        let margins = MARGINS {
            cxLeftWidth: 0,
            cxRightWidth: 0,
            cyTopHeight: 0,
            cyBottomHeight: 0,
        };
        // SAFETY: hwnd is live.
        unsafe {
            DwmExtendFrameIntoClientArea(hwnd, &margins);
        }
        let [r, g, b, _] = palette.bg.to_array();
        let alpha: u32 = 0x18;
        let tint = (alpha << 24) | ((b as u32) << 16) | ((g as u32) << 8) | (r as u32);
        accent_policy(hwnd, 4, tint);
    }
}

#[cfg(not(windows))]
pub fn apply(_: &Config) {}

#[cfg(windows)]
fn accent_policy(hwnd: windows_sys::Win32::Foundation::HWND, state: u32, tint: u32) {
    use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
    #[repr(C)]
    struct Accent {
        state: u32,
        flags: u32,
        tint: u32,
        animation: u32,
    }
    #[repr(C)]
    struct Data {
        attribute: u32,
        data: *mut core::ffi::c_void,
        size: usize,
    }
    type SetWca = unsafe extern "system" fn(windows_sys::Win32::Foundation::HWND, *mut Data) -> i32;
    let module: Vec<u16> = "user32.dll\0".encode_utf16().collect();
    // SAFETY: user32 is always loaded in a GUI process; the transmuted signature
    // matches SetWindowCompositionAttribute's documented ABI.
    unsafe {
        let user32 = GetModuleHandleW(module.as_ptr());
        if user32.is_null() {
            return;
        }
        let Some(proc) = GetProcAddress(user32, c"SetWindowCompositionAttribute".as_ptr().cast())
        else {
            return;
        };
        let set: SetWca = std::mem::transmute(proc);
        let mut accent = Accent {
            state,
            flags: 2,
            tint,
            animation: 0,
        };
        let mut data = Data {
            attribute: 19, // WCA_ACCENT_POLICY
            data: (&mut accent as *mut Accent).cast(),
            size: std::mem::size_of::<Accent>(),
        };
        set(hwnd, &mut data);
    }
}

#[test]
fn grain_is_deterministic_and_varied() {
    let a = grain_image();
    assert_eq!(a.pixels, grain_image().pixels);
    let distinct: std::collections::HashSet<_> = a.pixels.iter().map(|p| p.r()).collect();
    assert!(distinct.len() > 200);
}
