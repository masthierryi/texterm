//! Color themes: the ones built in, `themes.toml`, and Zed theme files.
use crate::config::Config;
use egui::Color32 as C;
use serde::{Deserialize, Serialize};
use std::{
    io,
    path::PathBuf,
    sync::{
        RwLock,
        atomic::{AtomicBool, Ordering},
    },
};

mod zed;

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
/// Os temas feitos para um estilo da interface: vêm sempre, como os do Zed.
const OF_STYLES: [(&str, [u32; 6]); 8] = [
    (
        "Orchard Dark",
        [0x1e1e20, 0xf2f2f7, 0x4a9dff, 0xc583f0, 0x5ed37a, 0xffa94d],
    ),
    (
        "Orchard Light",
        [0xfbfbfd, 0x1d1d1f, 0x0a68d8, 0x8a3fc7, 0x1f7a3a, 0xa35400],
    ),
    (
        "Studio Dark",
        [0x1f1f23, 0xdcdcdc, 0x8f7bff, 0xd08cd8, 0x63c7a8, 0xe0a070],
    ),
    (
        "Studio Light",
        [0xffffff, 0x1f1f24, 0x5a3fc0, 0x8a2f94, 0x1d6f52, 0x9a4a12],
    ),
    (
        "Blocks Night",
        [0x2b2622, 0xefe6d8, 0x7cc04b, 0xc59be0, 0x8fd06a, 0xe8b04a],
    ),
    (
        "Blocks Day",
        [0xf0e4cc, 0x3a2f26, 0x3f7d22, 0x7a4a9a, 0x3f6d1c, 0x9a5410],
    ),
    (
        "Doll Night",
        [0x2d1626, 0xffe6f3, 0xff6fb5, 0xd6a2ff, 0x8fe3c4, 0xffc46b],
    ),
    (
        "Doll Day",
        [0xfff3f9, 0x55203c, 0xd61f7f, 0x8b3fb8, 0x1d7a62, 0xa8541a],
    ),
];

fn of_styles() -> impl Iterator<Item = (String, Palette)> {
    OF_STYLES
        .iter()
        .map(|(name, colors)| (name.to_string(), mix(*colors)))
}

/// The colors of a theme, and how `themes.toml` writes them. A file may leave
/// out the ones after `;`: they are then derived from the others.
macro_rules! palette {
    ($($name:ident)*; $($extra:ident)*) => {
        #[derive(Clone, Copy, Debug, PartialEq)]
        pub struct Palette {
            $(pub $name: C,)*
            $(pub $extra: C,)*
        }

        #[derive(Serialize, Deserialize)]
        struct Entry {
            name: String,
            $($name: String,)*
            $(#[serde(default, skip_serializing_if = "Option::is_none")]
            $extra: Option<String>,)*
        }

        impl Entry {
            fn new(name: &str, p: Palette) -> Self {
                Self {
                    name: name.to_owned(),
                    $($name: hex(p.$name),)*
                    $($extra: None,)*
                }
            }

            fn palette(&self) -> io::Result<Palette> {
                let mut p = Palette {
                    $($name: color(&self.$name)?,)*
                    $($extra: C::TRANSPARENT,)*
                };
                p.derive();
                $(if let Some(value) = &self.$extra {
                    p.$extra = color(value)?;
                })*
                Ok(p)
            }
        }
    };
}
palette! {
    bg fg accent surface border muted line selection cursor
    keyword command environment brace math comment string number error warning;
    // Behind the panes, tool windows, secondary text, and "it worked".
    frame panel soft success
}

impl Palette {
    pub fn is_dark(&self) -> bool {
        let [r, g, b, _] = self.bg.to_array();
        0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32 <= 128.
    }

    fn derive(&mut self) {
        let (bg, fg) = (self.bg, self.fg);
        self.frame = bg.lerp_to_gamma(fg, if self.is_dark() { 0.11 } else { 0.13 });
        self.panel = bg.lerp_to_gamma(fg, if self.is_dark() { 0.035 } else { 0.045 });
        self.soft = fg.lerp_to_gamma(bg, 0.35);
        self.success = self.environment;
    }
}

fn builtin(index: usize) -> Palette {
    mix(COLORS[index])
}

/// Seis cores bastam: as outras são misturas delas.
fn mix(colors: [u32; 6]) -> Palette {
    let [bg, fg, accent, purple, green, orange] =
        colors.map(|v| C::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8));
    let mut palette = Palette {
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
        frame: bg,
        panel: bg,
        soft: fg,
        success: green,
    };
    palette.derive();
    palette
}

static LOADED: RwLock<Vec<(String, Palette)>> = RwLock::new(Vec::new());
/// Whether the system asks for light windows.
static SYSTEM_IS_LIGHT: AtomicBool = AtomicBool::new(false);

#[derive(Serialize, Deserialize)]
struct File {
    themes: Vec<Entry>,
}

fn hex(c: C) -> String {
    let [r, g, b, _] = c.to_srgba_unmultiplied();
    format!("#{r:02X}{g:02X}{b:02X}")
}

pub fn path() -> PathBuf {
    crate::files::folders::config_dir().join("themes.toml")
}
/// Zed themes put here are listed with the others.
pub fn folder() -> PathBuf {
    crate::files::folders::config_dir().join("themes")
}

pub fn template() -> String {
    let themes = NAMES
        .iter()
        .enumerate()
        .map(|(i, name)| Entry::new(name, builtin(i)))
        .collect();
    format!(
        "# texterm color palettes. Save this file to reload the theme selector.\n# Duplicate an entire [[themes]] block and choose a unique name to add a theme.\n# Use quoted #RRGGBB or #RRGGBBAA values. bg and fg are the editor background and text.\n# line highlights the current row, muted colors the gutter, and surface colors popups.\n# Optional: frame (behind the panes), panel (tool windows), soft (secondary text), success.\n# Zed themes need no conversion: put their .json files in the themes folder beside this file.\n\n{}",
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
        let mut themes: Vec<(String, Palette)> = Vec::new();
        for e in file.themes {
            if e.name.trim().is_empty() || themes.iter().any(|(name, _)| name == &e.name) {
                return Err(io::ErrorKind::InvalidData.into());
            }
            let palette = e.palette()?;
            themes.push((e.name, palette));
        }
        if themes.is_empty() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(Self(themes))
    }

    /// Lists these themes, then the user's Zed themes, then the shipped ones.
    /// The first of a name wins.
    pub fn install(self) {
        let mut all = self.0;
        for (name, palette) in zed::installed(&folder()).into_iter().chain(zed::shipped()) {
            if !all.iter().any(|(known, _)| *known == name) {
                all.push((name, palette));
            }
        }
        *LOADED.write().unwrap() = all;
    }
}

pub fn reload() -> io::Result<String> {
    let text = std::fs::read_to_string(path())?;
    Catalog::parse(&text)?.install();
    Ok(text)
}

/// Every theme, dark ones first, by name.
pub fn all() -> Vec<(String, Palette)> {
    let mut all = LOADED.read().unwrap().clone();
    if all.is_empty() {
        let names = NAMES.iter().enumerate();
        all = names
            .map(|(i, n)| (n.to_string(), self::builtin(i)))
            .collect();
        all.extend(zed::shipped());
    }
    all.sort_by_key(|(name, p)| (!p.is_dark(), name.to_lowercase()));
    all
}

pub fn set_system_light(is_light: bool) {
    SYSTEM_IS_LIGHT.store(is_light, Ordering::Relaxed);
}

/// The name of the theme in use now.
pub fn current(c: &Config) -> &str {
    if c.theme_mode != "system" {
        &c.theme
    } else if SYSTEM_IS_LIGHT.load(Ordering::Relaxed) {
        &c.theme_light
    } else {
        &c.theme_dark
    }
}

/// Uses a theme, and remembers it as the light or the dark one.
pub fn choose(c: &mut Config, name: &str) {
    let is_dark = find(name).is_none_or(|p| p.is_dark());
    let slot = if is_dark {
        &mut c.theme_dark
    } else {
        &mut c.theme_light
    };
    *slot = name.to_owned();
    if current(c) != name {
        // A light theme on a dark system, or the other way around.
        c.theme_mode = "single".into();
    }
    c.theme = name.to_owned();
}

/// Goes from the dark theme to the light one, or back.
pub fn toggle_light(c: &mut Config) {
    let next = if find(current(c)).is_none_or(|p| p.is_dark()) {
        c.theme_light.clone()
    } else {
        c.theme_dark.clone()
    };
    c.theme_mode = "single".into();
    c.theme = next;
}

pub fn find(name: &str) -> Option<Palette> {
    let loaded = LOADED.read().unwrap();
    let known = loaded.iter().find(|(n, _)| n == name).map(|(_, p)| *p);
    drop(loaded);
    known
        .or_else(|| NAMES.iter().position(|n| *n == name).map(builtin))
        .or_else(|| {
            let mut shipped = zed::shipped().into_iter();
            shipped.find(|(n, _)| n == name).map(|(_, p)| p)
        })
}

pub fn palette(c: &Config) -> Palette {
    let mut palette = find(current(c)).unwrap_or_else(|| builtin(0));
    let custom = [
        (&mut palette.bg, c.bg_color),
        (&mut palette.fg, c.fg_color),
        (&mut palette.accent, c.accent_color),
    ];
    for (target, value) in custom {
        if let Some([r, g, b, a]) = value {
            *target = C::from_rgba_unmultiplied(r, g, b, a);
        }
    }
    if c.bg_color.is_some() || c.fg_color.is_some() {
        palette.derive();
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

#[test]
fn themes_follow_the_system_only_when_asked() {
    let mut c = Config::default();
    choose(&mut c, "One Light");
    assert_eq!(
        (current(&c), c.theme_light.as_str()),
        ("One Light", "One Light")
    );
    assert!(!palette(&c).is_dark());
    toggle_light(&mut c);
    assert_eq!(current(&c), c.theme_dark);
    assert!(palette(&c).is_dark());
    toggle_light(&mut c);
    assert_eq!(current(&c), "One Light");

    c.theme_mode = "system".into();
    assert_eq!(current(&c), c.theme_dark);
    choose(&mut c, "Ayu Dark");
    assert_eq!((current(&c), c.theme_mode.as_str()), ("Ayu Dark", "system"));
    // The system is dark: a light theme can only show by itself.
    choose(&mut c, "Ayu Light");
    assert_eq!(
        (current(&c), c.theme_mode.as_str()),
        ("Ayu Light", "single")
    );
}

#[test]
fn optional_colors_are_derived() {
    let line = "bg = \"#282828\"";
    let text = template().replacen(line, &format!("{line}\npanel = \"#112233\""), 1);
    let list = Catalog::parse(&text).unwrap();
    assert_eq!(list.0[0].1.panel, C::from_rgb(0x11, 0x22, 0x33));
    assert_eq!(list.0[0].1.soft, builtin(0).soft);
}
