//! The background of the window: the glass of Windows (Acrylic, Mica) and the grain over
//! the colors.
//!
//! The idea: the glass belongs to the system; it is asked for it and the window is
//! painted with the half transparent color. The grain is a small repeated image, made
//! once. Where there is no glass, the color stays. In: the settings. Out: the window with
//! the requested background.
use crate::config::Config;
use crate::config::WindowBackdrop;

const GRAIN: usize = 128;

/// A value noise that repeats without a seam, always the same, around the middle gray.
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

#[test]
fn floating_fill_keeps_labels_opaque() {
    for name in ["tui", "modern_gui"] {
        let c = Config {
            ui_style: name.into(),
            window_opacity: 0.25,
            ..Default::default()
        };
        let ctx = egui::Context::default();
        crate::ui::styles::apply(&ctx, &c, egui::FontFamily::Proportional);
        let style = ctx.global_style();
        assert_eq!(style.visuals.text_color().a(), 255);
        assert_eq!(egui::Frame::menu(&style).fill.a(), 255);
        assert_eq!(
            super::active(&c)
                .popup_frame(&style, crate::theme::palette(&c))
                .fill
                .a(),
            255
        );
        assert_eq!(
            super::active(&c)
                .modal_frame(&style, crate::theme::palette(&c))
                .fill
                .a(),
            255
        );
    }
}
pub fn pane_base(c: &Config) -> egui::Color32 {
    super::active(c)
        .window_fill(crate::theme::palette(c))
        .to_opaque()
        .gamma_multiply(c.window_opacity.clamp(0., 1.))
}
pub fn grain_around(
    ctx: &egui::Context,
    rect: egui::Rect,
    hole: egui::Rect,
    c: &Config,
) -> egui::Shape {
    use egui::{Rect, pos2};
    if c.window_opacity >= 1. {
        return egui::Shape::Noop;
    }
    let hole = hole.intersect(rect);
    if !hole.is_positive() || c.backdrop_noise <= 0. {
        return grain(ctx, rect, c);
    }
    let parts = [
        Rect::from_min_max(rect.min, pos2(rect.right(), hole.top())),
        Rect::from_min_max(pos2(rect.left(), hole.bottom()), rect.max),
        Rect::from_min_max(pos2(rect.left(), hole.top()), hole.left_bottom()),
        Rect::from_min_max(hole.right_top(), pos2(rect.right(), hole.bottom())),
    ];
    egui::Shape::Vec(parts.into_iter().map(|r| grain(ctx, r, c)).collect())
}
fn grain_texture(ctx: &egui::Context) -> egui::TextureHandle {
    let id = egui::Id::new("backdrop_grain");
    let cached = ctx.data(|d| d.get_temp::<egui::TextureHandle>(id));
    cached.unwrap_or_else(|| {
        let texture = ctx.load_texture(
            "backdrop_grain",
            grain_image(),
            egui::TextureOptions::NEAREST_REPEAT,
        );
        ctx.data_mut(|d| d.insert_temp(id, texture.clone()));
        texture
    })
}
#[test]
fn rendering_grain_is_available_without_main_viewport_preload() {
    let ctx = egui::Context::default();
    let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::splat(100.));
    let config = Config {
        backdrop_noise: 0.6,
        window_opacity: 0.5,
        ..Default::default()
    };
    assert!(matches!(grain(&ctx, rect, &config), egui::Shape::Mesh(_)));
}

#[test]
fn grain_texture_is_reused() {
    let ctx = egui::Context::default();
    let c = Config {
        backdrop_noise: 0.5,
        ..Default::default()
    };
    let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::splat(50.));
    let texture = || match grain(&ctx, rect, &c) {
        egui::Shape::Mesh(m) => m.texture_id,
        _ => panic!(),
    };
    let first = texture();
    assert_eq!(first, texture());
}
fn transparency_backend(acrylic_available: bool) -> WindowBackdrop {
    if acrylic_available {
        WindowBackdrop::Acrylic
    } else {
        WindowBackdrop::PlainAlpha
    }
}
pub fn set_transparency(c: &mut Config, enabled: bool) {
    if enabled {
        c.window_backdrop = transparency_backend(cfg!(windows));
        if c.window_opacity >= 0.999 {
            c.window_opacity = 0.85;
        }
    } else {
        c.window_backdrop = WindowBackdrop::Solid;
        c.window_opacity = 1.;
    }
}

#[test]
fn opted_in_acrylic_has_alpha_fallback() {
    let mut c = Config::default();
    assert!(!c.needs_alpha());
    assert_eq!(transparency_backend(true), WindowBackdrop::Acrylic);
    assert_eq!(transparency_backend(false), WindowBackdrop::PlainAlpha);
    set_transparency(&mut c, true);
    assert_eq!(c.window_backdrop, transparency_backend(cfg!(windows)));
    assert!(c.needs_alpha() && c.window_opacity < 1.);
    set_transparency(&mut c, false);
    assert!(!c.needs_alpha());
}
pub fn supports_mica() -> bool {
    #[cfg(windows)]
    {
        windows_build() >= SYSTEM_BACKDROP_BUILD
    }
    #[cfg(not(windows))]
    {
        false
    }
}

pub fn grain(ctx: &egui::Context, rect: egui::Rect, c: &Config) -> egui::Shape {
    if c.backdrop_noise <= 0. || !rect.is_positive() {
        return egui::Shape::Noop;
    }
    let texture = grain_texture(ctx);
    let ppp = ctx.pixels_per_point();
    let uv = egui::Rect::from_min_size(
        (rect.min.to_vec2() * ppp / GRAIN as f32).to_pos2(),
        rect.size() * ppp / GRAIN as f32,
    );
    // Zero alpha makes the color additive: the grain lightens and never darkens the
    // glass.
    let k = (c.backdrop_noise.clamp(0., 1.) * 0.12 * 255.) as u8;
    let tint = egui::Color32::from_rgba_premultiplied(k, k, k, 0);
    egui::Shape::image(texture.id(), rect, uv, tint)
}

#[cfg(windows)]
static HWND: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

#[cfg(windows)]
fn strip_native_caption(hwnd: windows_sys::Win32::Foundation::HWND) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GWL_STYLE, GetWindowLongPtrW, SWP_FRAMECHANGED, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
        SetWindowLongPtrW, SetWindowPos, WS_CAPTION, WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_POPUP,
        WS_SYSMENU, WS_THICKFRAME,
    };
    if hwnd.is_null() {
        return;
    }
    // SAFETY: `hwnd` is a live Win32 window that belongs to this process.
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
        // An overlapped window without a frame (without WS_POPUP, which turns off the
        // backgrounds of Windows 11) and without WS_CAPTION nor WS_SYSMENU, so that the
        // system never draws its own buttons.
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

/// The version number of Windows by `RtlGetVersion`, which unlike `GetVersionEx` is not
/// limited by the manifest of the program.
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
    // SAFETY: ntdll is in every process; the signature is the one of
    // RtlGetVersion(PRTL_OSVERSIONINFOW), and `info` outlives the call.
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

/// The first Windows 11 with `DWMWA_SYSTEMBACKDROP_TYPE` (22H2).
#[cfg(windows)]
const SYSTEM_BACKDROP_BUILD: u32 = 22621;

// Only the materials of the system need the whole glass frame. The simple transparency
// uses the transparent area of winit, also in the old settings below 100%.
#[cfg(any(windows, test))]
fn client_composition(c: &Config, system_materials: bool) -> (i32, bool) {
    match c.window_backdrop {
        WindowBackdrop::Mica | WindowBackdrop::Acrylic => {
            (if system_materials { -1 } else { 0 }, false)
        }
        WindowBackdrop::PlainAlpha | WindowBackdrop::Solid => (0, c.transparent_surface()),
    }
}

#[test]
fn frame_tracks_live_backdrop_switches() {
    use WindowBackdrop::*;
    for (mode, opacity, modern, transparent) in [
        (Solid, 1., 0, false),
        (PlainAlpha, 0.45, 0, true),
        (PlainAlpha, 1., 0, true),
        (Solid, 0.45, 0, true),
        (Mica, 1., -1, false),
        (Acrylic, 0.45, -1, false),
    ] {
        let c = Config {
            window_backdrop: mode,
            window_opacity: opacity,
            ..Default::default()
        };
        assert_eq!(client_composition(&c, true), (modern, transparent));
        assert_eq!(client_composition(&c, false), (0, transparent));
    }
}

// Gives back the empty region winit installs with with_transparent(true). Changing the
// material after the window exists may undo it.
#[cfg(windows)]
fn transparent_client(hwnd: windows_sys::Win32::Foundation::HWND, enable: bool) {
    use windows_sys::Win32::Graphics::{
        Dwm::{DWM_BB_BLURREGION, DWM_BB_ENABLE, DWM_BLURBEHIND, DwmEnableBlurBehindWindow},
        Gdi::{CreateRectRgn, DeleteObject},
    };
    // SAFETY: hwnd belongs to the thread of the interface. DWM copies the region during
    // the call, and our handle may be released right after.
    unsafe {
        let mut settings = DWM_BLURBEHIND {
            dwFlags: DWM_BB_ENABLE,
            fEnable: i32::from(enable),
            ..Default::default()
        };
        if enable {
            settings.hRgnBlur = CreateRectRgn(0, 0, -1, -1);
            if settings.hRgnBlur.is_null() {
                return;
            }
            settings.dwFlags |= DWM_BB_BLURREGION;
        }
        let result = DwmEnableBlurBehindWindow(hwnd, &settings);
        if enable {
            DeleteObject(settings.hRgnBlur);
        }
        if result < 0 {
            eprintln!("DWM client transparency failed ({result:#x})");
        }
    }
}

/// Applies the background. The translucency comes from the transparency of each pixel,
/// and the text and the icons stay sharp.
#[cfg(windows)]
pub fn apply(c: &Config) {
    let hwnd = HWND.load(std::sync::atomic::Ordering::Relaxed);
    // SAFETY: attach records the editor created by eframe on this thread.
    unsafe { apply_to(hwnd as _, c) }
}

/// eframe does not expose the native handle of a deferred viewport. Match only a
/// sibling on the editor thread, with the same class and the exact PDF title.
#[cfg(windows)]
pub fn pdf_window(title: &str) -> Option<windows_sys::Win32::Foundation::HWND> {
    use windows_sys::Win32::{Foundation::HWND as Handle, UI::WindowsAndMessaging::*};
    struct Search {
        root: Handle,
        title: Vec<u16>,
        found: Option<Handle>,
    }
    unsafe extern "system" fn visit(window: Handle, data: isize) -> i32 {
        // SAFETY: EnumThreadWindows calls synchronously with our Search.
        let search = unsafe { &mut *(data as *mut Search) };
        if window != search.root
            && unsafe { GetClassLongW(window, GCW_ATOM) == GetClassLongW(search.root, GCW_ATOM) }
        {
            let mut text = vec![0; search.title.len() + 2];
            let n = unsafe { GetWindowTextW(window, text.as_mut_ptr(), text.len() as i32) };
            if text[..n as usize] == search.title {
                search.found = Some(window);
                return 0;
            }
        }
        1
    }
    let root = HWND.load(std::sync::atomic::Ordering::Relaxed) as Handle;
    if root.is_null() {
        return None;
    }
    let mut search = Search {
        root,
        title: title.encode_utf16().collect(),
        found: None,
    };
    unsafe {
        let thread = GetWindowThreadProcessId(root, std::ptr::null_mut());
        EnumThreadWindows(thread, Some(visit), (&mut search as *mut Search) as isize);
    }
    search.found
}

/// Applies the same material to either viewport.
///
/// # Safety
/// The handle must be null or a live texterm window on the calling thread.
#[cfg(windows)]
pub unsafe fn apply_to(hwnd: windows_sys::Win32::Foundation::HWND, c: &Config) {
    use windows_sys::Win32::{
        Graphics::Dwm::{
            DWMSBT_MAINWINDOW, DWMSBT_NONE, DWMSBT_TRANSIENTWINDOW, DWMWA_SYSTEMBACKDROP_TYPE,
            DWMWA_USE_IMMERSIVE_DARK_MODE, DwmExtendFrameIntoClientArea, DwmSetWindowAttribute,
        },
        UI::Controls::MARGINS,
    };
    if hwnd.is_null() {
        return;
    }
    strip_native_caption(hwnd);
    let palette = crate::theme::palette(c);
    let dark = i32::from(palette.bg.r() < 128);
    let win11 = windows_build() >= SYSTEM_BACKDROP_BUILD;

    // SAFETY: hwnd is the live window of this process; the pointers outlive the calls.
    unsafe {
        // DWMWA_COLOR_NONE removes the border of DWM with the window active or not.
        let none = 0xffff_fffeu32;
        DwmSetWindowAttribute(
            hwnd,
            windows_sys::Win32::Graphics::Dwm::DWMWA_BORDER_COLOR as u32,
            (&none as *const u32).cast(),
            4,
        );
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
            (&dark as *const i32).cast(),
            4,
        );
    }

    let (extend, transparent) = client_composition(c, win11);
    let mut acrylic_ok = true;
    if !transparent {
        transparent_client(hwnd, false);
    }
    let margins = MARGINS {
        cxLeftWidth: extend,
        cxRightWidth: extend,
        cyTopHeight: extend,
        cyBottomHeight: extend,
    };
    if win11 {
        let kind = match c.window_backdrop {
            WindowBackdrop::Solid | WindowBackdrop::PlainAlpha => DWMSBT_NONE,
            WindowBackdrop::Acrylic => DWMSBT_TRANSIENTWINDOW,
            WindowBackdrop::Mica => DWMSBT_MAINWINDOW,
        };
        // SAFETY: hwnd is alive, and Windows 11 from 22621 on accepts
        // DWMWA_SYSTEMBACKDROP_TYPE.
        unsafe {
            let extended = DwmExtendFrameIntoClientArea(hwnd, &margins) >= 0;
            let applied = DwmSetWindowAttribute(
                hwnd,
                DWMWA_SYSTEMBACKDROP_TYPE as u32,
                (&kind as *const i32).cast(),
                4,
            ) >= 0;
            acrylic_ok = extended && applied;
        }
    } else if matches!(
        c.window_backdrop,
        WindowBackdrop::Solid | WindowBackdrop::PlainAlpha
    ) {
        // Windows 10 / early 11 regular per-pixel transparency (no blur).
        accent_policy(hwnd, 0, 0);
        // SAFETY: hwnd is alive.
        unsafe {
            DwmExtendFrameIntoClientArea(hwnd, &margins);
        }
    } else {
        // The Acrylic of Windows 10: does not extend the margins of DWM over it and keeps
        // the color with a transparency of at least 0x18, so that DWM does not paint it
        // black. SAFETY: hwnd is alive.
        unsafe {
            DwmExtendFrameIntoClientArea(hwnd, &margins);
        }
        let [r, g, b, _] = palette.bg.to_array();
        let alpha: u32 = 0x18;
        let tint = (alpha << 24) | ((b as u32) << 16) | ((g as u32) << 8) | (r as u32);
        acrylic_ok = accent_policy(hwnd, 4, tint);
    }
    if c.window_backdrop == WindowBackdrop::Acrylic && !acrylic_ok {
        // Tries once without the glass of the system, cleaning what was applied halfway.
        let mut fallback = c.clone();
        fallback.window_backdrop = transparency_backend(false);
        unsafe { apply_to(hwnd, &fallback) };
    } else if transparent {
        transparent_client(hwnd, true);
    }
}

#[cfg(not(windows))]
pub fn apply(_: &Config) {}

#[cfg(windows)]
fn accent_policy(hwnd: windows_sys::Win32::Foundation::HWND, state: u32, tint: u32) -> bool {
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
    // SAFETY: user32 is always loaded in a process with windows; the signature is the
    // documented one of SetWindowCompositionAttribute.
    unsafe {
        let user32 = GetModuleHandleW(module.as_ptr());
        if user32.is_null() {
            return false;
        }
        let Some(proc) = GetProcAddress(user32, c"SetWindowCompositionAttribute".as_ptr().cast())
        else {
            return false;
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
        set(hwnd, &mut data) != 0
    }
}

#[test]
fn grain_is_deterministic_and_varied() {
    let a = grain_image();
    assert_eq!(a.pixels, grain_image().pixels);
    let distinct: std::collections::HashSet<_> = a.pixels.iter().map(|p| p.r()).collect();
    assert!(distinct.len() > 200);
}
