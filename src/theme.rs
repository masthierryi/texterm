use crate::config::Config;
use egui::Color32 as C;
pub const NAMES: [&str; 16] = [
    "Gruvbox Material Dark",
    "Gruvbox Material Light",
    "Nord",
    "Adwaita Dark",
    "Adwaita Light",
    "GitHub Dark",
    "GitHub Light",
    "Industrial (Overleaf)",
    "Catppuccin Mocha",
    "Catppuccin Latte",
    "Tokyo Night",
    "Dracula",
    "One Dark Pro",
    "Solarized Dark",
    "Solarized Light",
    "Kanagawa",
];
const COLORS: [[u32; 6]; 16] = [
    [0x282828, 0xd4be98, 0x7daea3, 0xd3869b, 0xa9b665, 0xe78a4e],
    [0xfbf1c7, 0x654735, 0x45707a, 0x945e80, 0x687927, 0xab591c],
    [0x2e3440, 0xd8dee9, 0x88c0d0, 0xb48ead, 0xa3be8c, 0xebcb8b],
    [0x242424, 0xf6f5f4, 0x78aeed, 0xdc8add, 0x8ff0a4, 0xffbe6f],
    [0xfafafa, 0x2e3436, 0x1c71d8, 0x813d9c, 0x267242, 0x995500],
    [0x0d1117, 0xc9d1d9, 0x79c0ff, 0xd2a8ff, 0x7ee787, 0xffa657],
    [0xffffff, 0x24292f, 0x0550ae, 0x8250df, 0x116329, 0x953800],
    [0x263238, 0xeceff1, 0x80cbc4, 0xc792ea, 0xc3e88d, 0xf78c6c],
    [0x1e1e2e, 0xcdd6f4, 0x89b4fa, 0xcba6f7, 0xa6e3a1, 0xfab387],
    [0xeff1f5, 0x4c4f69, 0x1e66f5, 0x8839ef, 0x407520, 0xd05b17],
    [0x1a1b26, 0xc0caf5, 0x7aa2f7, 0xbb9af7, 0x9ece6a, 0xe0af68],
    [0x282a36, 0xf8f8f2, 0x8be9fd, 0xbd93f9, 0x50fa7b, 0xffb86c],
    [0x282c34, 0xabb2bf, 0x61afef, 0xc678dd, 0x98c379, 0xd19a66],
    [0x002b36, 0x93a1a1, 0x268bd2, 0x6c71c4, 0x859900, 0xb58900],
    [0xfdf6e3, 0x586e75, 0x2175aa, 0x605bb0, 0x607600, 0x926900],
    [0x1f1f28, 0xdcd7ba, 0x7e9cd8, 0x957fb8, 0x98bb6c, 0xe6c384],
];
#[derive(Clone, Copy, PartialEq)]
pub struct Palette {
    pub bg: C,
    pub fg: C,
    pub accent: C,
    pub surface: C,
    pub border: C,
    pub muted: C,
    pub line: C,
    pub selection: C,
    pub cursor: C,
    pub keyword: C,
    pub command: C,
    pub environment: C,
    pub brace: C,
    pub math: C,
    pub comment: C,
    pub string: C,
    pub number: C,
    pub error: C,
    pub warning: C,
}
fn builtin(index: usize) -> Palette {
    let [bg, fg, accent, purple, green, orange] =
        COLORS[index].map(|v| C::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8));
    Palette {
        bg,
        fg,
        accent,
        surface: bg.lerp_to_gamma(fg, 0.07),
        border: bg.lerp_to_gamma(fg, 0.24),
        muted: bg.lerp_to_gamma(fg, 0.29),
        line: bg.lerp_to_gamma(fg, 0.055),
        selection: bg.lerp_to_gamma(accent, 0.42),
        cursor: accent,
        keyword: purple,
        command: accent,
        environment: green,
        brace: fg.lerp_to_gamma(orange, 0.45),
        math: purple.lerp_to_gamma(accent, 0.32),
        comment: bg.lerp_to_gamma(fg, 0.55),
        string: green.lerp_to_gamma(fg, 0.28),
        number: orange,
        error: C::from_rgb(210, 83, 86),
        warning: orange,
    }
}
fn field_caret(cursor: C, fill: C) -> C {
    let luminance = |color: C| {
        let rgb = egui::Rgba::from(color.to_opaque());
        0.2126 * rgb.r() + 0.7152 * rgb.g() + 0.0722 * rgb.b()
    };
    let bg = luminance(fill) + 0.05;
    let fg = luminance(cursor) + 0.05;
    if fg.max(bg) >= 3. * fg.min(bg) {
        cursor.to_opaque()
    } else if bg * bg > 0.05 * 1.05 {
        C::BLACK
    } else {
        C::WHITE
    }
}

pub fn style(ctx: &egui::Context, c: &Config, font: egui::FontFamily) {
    let p = palette(c);
    let ui_style = crate::ui::styles::active(c);
    ctx.all_styles_mut(|style| {
        let v = &mut style.visuals;
        v.dark_mode = p.bg.r() < 128;
        v.override_text_color = Some(p.fg);
        v.window_corner_radius = c.corner_radius.into();
        v.menu_corner_radius = c.corner_radius.into();
        v.window_fill = p.surface;
        v.panel_fill = p.bg;
        v.extreme_bg_color = p.bg;
        v.faint_bg_color = p.line;
        v.selection.bg_fill = p.selection;
        v.selection.stroke.color = p.accent;
        v.window_stroke = egui::Stroke::new(c.border_width, p.border);
        v.error_fg_color = p.error;
        v.warn_fg_color = p.warning;
        for w in [
            &mut v.widgets.noninteractive,
            &mut v.widgets.inactive,
            &mut v.widgets.hovered,
            &mut v.widgets.active,
            &mut v.widgets.open,
        ] {
            w.corner_radius = c.corner_radius.into();
            w.bg_fill = p.surface;
            w.weak_bg_fill = p.surface;
            w.fg_stroke.color = p.fg;
            w.bg_stroke = v.window_stroke;
        }
        v.hyperlink_color = p.accent;
        for w in [
            &mut v.widgets.inactive,
            &mut v.widgets.hovered,
            &mut v.widgets.active,
        ] {
            w.bg_fill = p.border.to_opaque();
            w.bg_stroke = egui::Stroke::new(c.border_width.max(1.), p.muted.to_opaque());
        }
        v.widgets.hovered.bg_fill = p.selection.to_opaque();
        v.widgets.active.bg_fill = p.selection.to_opaque();
        v.widgets.open.weak_bg_fill = p.selection;
        v.widgets.hovered.weak_bg_fill = p.selection;
        v.widgets.active.weak_bg_fill = p.selection;
        style.spacing.window_margin = egui::Margin::same(c.padding as i8);
        for f in style.text_styles.values_mut() {
            *f = egui::FontId::new(c.ui_font_size, font.clone())
        }
        // Radii, shadows and outlines belong to the interface style.
        ui_style.visuals(style, p, c);
        let v = &mut style.visuals;
        v.text_cursor.stroke = egui::Stroke::new(2., field_caret(p.cursor, v.extreme_bg_color));
        v.text_cursor.blink = false;
    });
}

use serde::{Deserialize, Serialize};
use std::{io, path::PathBuf, sync::RwLock};
static LOADED: RwLock<Vec<(String, Palette)>> = RwLock::new(Vec::new());
#[derive(Serialize, Deserialize)]
struct File {
    themes: Vec<Entry>,
}
#[derive(Serialize, Deserialize)]
struct Entry {
    name: String,
    bg: String,
    fg: String,
    accent: String,
    surface: String,
    border: String,
    muted: String,
    line: String,
    selection: String,
    cursor: String,
    keyword: String,
    command: String,
    environment: String,
    brace: String,
    math: String,
    comment: String,
    string: String,
    number: String,
    error: String,
    warning: String,
}
pub fn path() -> PathBuf {
    crate::files::folders::config_dir().join("themes.toml")
}
pub fn template() -> String {
    let hex = |c: C| {
        let [r, g, b, _] = c.to_srgba_unmultiplied();
        format!("#{r:02X}{g:02X}{b:02X}")
    };
    let themes = NAMES
        .iter()
        .enumerate()
        .map(|(i, name)| {
            let p = builtin(i);
            Entry {
                name: name.to_string(),
                bg: hex(p.bg),
                fg: hex(p.fg),
                accent: hex(p.accent),
                surface: hex(p.surface),
                border: hex(p.border),
                muted: hex(p.muted),
                line: hex(p.line),
                selection: hex(p.selection),
                cursor: hex(p.cursor),
                keyword: hex(p.keyword),
                command: hex(p.command),
                environment: hex(p.environment),
                brace: hex(p.brace),
                math: hex(p.math),
                comment: hex(p.comment),
                string: hex(p.string),
                number: hex(p.number),
                error: hex(p.error),
                warning: hex(p.warning),
            }
        })
        .collect();
    format!(
        "# texterm color palettes. Save this file to reload the theme selector.\n# Duplicate an entire [[themes]] block and choose a unique name to add a theme.\n# Use quoted #RRGGBB or #RRGGBBAA values. bg and fg are the editor background and text.\n# line highlights the current row, muted colors the gutter, and surface colors panels.\n\n{}",
        toml::to_string_pretty(&File { themes }).unwrap()
    )
}
fn color(value: &str) -> io::Result<C> {
    let invalid = || io::Error::from(io::ErrorKind::InvalidData);
    let hex = value.strip_prefix('#').ok_or_else(invalid)?;
    if !matches!(hex.len(), 6 | 8) || !hex.bytes().all(|v| v.is_ascii_hexdigit()) {
        return Err(invalid());
    }
    let n = u32::from_str_radix(hex, 16).map_err(io::Error::other)?;
    let [r, g, b, a] = if hex.len() == 6 { (n << 8) | 255 } else { n }.to_be_bytes();
    Ok(C::from_rgba_unmultiplied(r, g, b, a))
}
pub struct Catalog(Vec<(String, Palette)>);
impl Catalog {
    pub fn parse(text: &str) -> io::Result<Self> {
        let file: File = toml::from_str(text).map_err(io::Error::other)?;
        let mut themes = Vec::new();
        for e in file.themes {
            if e.name.trim().is_empty() || themes.iter().any(|(name, _)| name == &e.name) {
                return Err(io::ErrorKind::InvalidData.into());
            }
            themes.push((
                e.name,
                Palette {
                    bg: color(&e.bg)?,
                    fg: color(&e.fg)?,
                    accent: color(&e.accent)?,
                    surface: color(&e.surface)?,
                    border: color(&e.border)?,
                    muted: color(&e.muted)?,
                    line: color(&e.line)?,
                    selection: color(&e.selection)?,
                    cursor: color(&e.cursor)?,
                    keyword: color(&e.keyword)?,
                    command: color(&e.command)?,
                    environment: color(&e.environment)?,
                    brace: color(&e.brace)?,
                    math: color(&e.math)?,
                    comment: color(&e.comment)?,
                    string: color(&e.string)?,
                    number: color(&e.number)?,
                    error: color(&e.error)?,
                    warning: color(&e.warning)?,
                },
            ));
        }
        if themes.is_empty() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(Self(themes))
    }
    pub fn install(self) {
        *LOADED.write().unwrap() = self.0;
    }
}
pub fn reload() -> io::Result<String> {
    let text = std::fs::read_to_string(path())?;
    Catalog::parse(&text)?.install();
    Ok(text)
}
pub fn names() -> Vec<String> {
    let list = LOADED.read().unwrap();
    if list.is_empty() {
        return NAMES.map(String::from).into();
    }
    list.iter().map(|(n, _)| n.clone()).collect()
}
pub fn palette(c: &Config) -> Palette {
    let list = LOADED.read().unwrap();
    let mut palette = list
        .iter()
        .find(|(n, _)| n == &c.theme)
        .or_else(|| list.first())
        .map(|(_, p)| *p)
        .unwrap_or_else(|| builtin(NAMES.iter().position(|n| *n == c.theme).unwrap_or(0)));
    for (target, value) in [
        (&mut palette.bg, c.bg_color),
        (&mut palette.fg, c.fg_color),
        (&mut palette.accent, c.accent_color),
    ] {
        if let Some([r, g, b, a]) = value {
            *target = C::from_rgba_unmultiplied(r, g, b, a);
        }
    }
    palette
}
#[test]
fn editable_catalog() {
    let text = template();
    let list = Catalog::parse(&text).unwrap();
    assert_eq!(list.0.len(), 16);
    for (i, (_, p)) in list.0.iter().enumerate() {
        assert_eq!(p.bg, builtin(i).bg);
    }
    assert!(
        Catalog::parse(
            &text
                .replace("#282828", "invalid")
                .replace("bg = \"#", "bg = \"!")
        )
        .is_err()
    );
    assert_eq!(color("#11223380").unwrap().a(), 128);
}
