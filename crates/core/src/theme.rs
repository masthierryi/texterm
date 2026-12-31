//! The color themes: the built-in ones, `themes.toml` and the theme files of Zed.
//!
//! The idea: a theme says a few colors and the rest is derived from them (frame, panel,
//! weak text), so a short theme already serves the whole interface. There is one palette
//! in use for the program. In: TOML or JSON. Out: `Palette`.
use crate::{config::Config, files::schema};
use egui::Color32 as C;
use serde::{Deserialize, Serialize};
use std::{
    io,
    path::{Path, PathBuf},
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
/// The themes made for a style of the interface: they always come, as those of Zed. The
/// six colours of `COLORS`, then the frame and the panels.
#[rustfmt::skip]
const OF_STYLES: [(&str, [u32; 8]); 8] = [
    ("Terminal Dark",  [0x14161b, 0xd9dce3, 0x8ccfc7, 0xc3a8f5, 0xabd99a, 0xe8b974, 0x1b1e25, 0x16181e]),
    ("Terminal Light", [0xf1f1ee, 0x24272c, 0x0b6b66, 0x6b46b5, 0x2f6f2a, 0x8a4b08, 0xe6e6e1, 0xeeeeea]),
    ("Orchard Dark",  [0x1c1c21, 0xf2f2f7, 0x4a9dff, 0xc583f0, 0x5ed37a, 0xffa94d, 0x26262e, 0x25252c]),
    ("Orchard Light", [0xfdfdff, 0x1d1d1f, 0x0a68d8, 0x8a3fc7, 0x1f7a3a, 0xa35400, 0xe9edf6, 0xf4f6fb]),
    ("Studio Dark",   [0x1b1b22, 0xdcdce4, 0x8f7bff, 0xd08cd8, 0x63c7a8, 0xe0a070, 0x25252e, 0x212129]),
    ("Studio Light",  [0xffffff, 0x1f1f24, 0x5a3fc0, 0x8a2f94, 0x1d6f52, 0x9a4a12, 0xeceaf6, 0xf6f5fb]),
    ("Doll Night",    [0x2b1424, 0xffe6f3, 0xff6fb5, 0xd6a2ff, 0x8fe3c4, 0xffc46b, 0x54204a, 0x381a30]),
    ("Doll Day",      [0xfffafd, 0x55203c, 0xe0217f, 0x8b3fb8, 0x1d7a62, 0xa8541a, 0xffc9e2, 0xfff0f7]),
];
/// The ones of Blocks derive the frame and the panels from the six colours.
#[rustfmt::skip]
const OF_BLOCKS: [(&str, [u32; 6]); 2] = [
    ("Blocks Night", [0x1c2024, 0xf6f3e9, 0x81d9d4, 0xffca83, 0x81d461, 0xf7b34d]),
    ("Blocks Day",   [0xfff7e1, 0x36291e, 0x116769, 0x944f35, 0x39722b, 0x934712]),
];

fn of_styles() -> impl Iterator<Item = (String, Palette)> {
    let mixed = OF_STYLES.iter().map(|(name, colors)| {
        let [a, b, c, d, e, f, frame, panel] = *colors;
        let mut palette = mix([a, b, c, d, e, f]);
        (palette.frame, palette.panel) = (rgb(frame), rgb(panel));
        palette.raised = palette.panel.lerp_to_gamma(palette.fg, 0.11);
        (*name, palette)
    });
    let blocks = OF_BLOCKS.iter().map(|(name, colors)| (*name, mix(*colors)));
    let whole = PALETTES.iter().map(|(name, p)| (*name, *p));
    let all = whole.chain(mixed).chain(blocks);
    all.map(|(name, palette)| (name.to_owned(), palette))
}

const fn rgb(v: u32) -> C {
    C::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

/// The themes that say every color. Graphite is the usual one, with the colors of fea
/// (`theme.h`): the frame is a neutral gray, so as not to pull the color of the document;
/// blue is selection and action, green is right, amber is care and red is error. In the
/// text of the editor the colors are the ones of the chart series, in the same lightness.
/// Code goes with the style of the same name.
#[rustfmt::skip]
const PALETTES: [(&str, Palette); 4] = [
    ("Graphite Dark", Palette {
        bg: rgb(0x1d1d1d), fg: rgb(0xe4e4e4), accent: rgb(0x3f72f5), surface: rgb(0x272727),
        border: rgb(0x363636), muted: rgb(0x878787), line: rgb(0x252525), selection: rgb(0x2c437e),
        cursor: rgb(0xe4e4e4), keyword: rgb(0xa88ff8), command: rgb(0x5b8bff),
        environment: rgb(0x2fc9b6), brace: rgb(0xb0b0b0), math: rgb(0xe8c84c),
        comment: rgb(0x878787), string: rgb(0x3fc07c), number: rgb(0xff8f42),
        error: rgb(0xf76d67), warning: rgb(0xeba534), frame: rgb(0x1f1f1f), panel: rgb(0x272727),
        soft: rgb(0xb0b0b0), success: rgb(0x3fc07c), raised: rgb(0x3b3b3b), strong: rgb(0x4b4b4b),
        hot: rgb(0x5b8bff),
    }),
    ("Graphite Light", Palette {
        bg: rgb(0xffffff), fg: rgb(0x222222), accent: rgb(0x2f5fe8), surface: rgb(0xf9f9f9),
        border: rgb(0xe0e0e0), muted: rgb(0x7a7a7a), line: rgb(0xf4f4f4), selection: rgb(0xc0cff8),
        cursor: rgb(0x222222), keyword: rgb(0x6d4fd6), command: rgb(0x2f5fe8),
        environment: rgb(0x0a8074), brace: rgb(0x545454), math: rgb(0x9c7a00),
        comment: rgb(0x7a7a7a), string: rgb(0x137a40), number: rgb(0xcf560c),
        error: rgb(0xc92a25), warning: rgb(0x9a6100), frame: rgb(0xf0f0f0), panel: rgb(0xf9f9f9),
        soft: rgb(0x545454), success: rgb(0x137a40), raised: rgb(0xe6e6e6), strong: rgb(0xc7c7c7),
        hot: rgb(0x204dcc),
    }),
    ("Code Dark", Palette {
        bg: rgb(0x1e1e1e), fg: rgb(0xd4d4d4), accent: rgb(0x007acc), surface: rgb(0x252526),
        border: rgb(0x454545), muted: rgb(0x929292), line: rgb(0x252526), selection: rgb(0x264f78),
        cursor: rgb(0xaeafad), keyword: rgb(0xc586c0), command: rgb(0x569cd6),
        environment: rgb(0x4ec9b0), brace: rgb(0xffd700), math: rgb(0xdcdcaa),
        comment: rgb(0x6a9955), string: rgb(0xce9178), number: rgb(0xb5cea8),
        error: rgb(0xf48771), warning: rgb(0xcca700), frame: rgb(0x3c3c3c), panel: rgb(0x252526),
        soft: rgb(0xbababa), success: rgb(0x89d185), raised: rgb(0x3c3c3c), strong: rgb(0x585858),
        hot: rgb(0x0098ff),
    }),
    ("Code Light", Palette {
        bg: rgb(0xffffff), fg: rgb(0x333333), accent: rgb(0x007acc), surface: rgb(0xf8f8f8),
        border: rgb(0xd4d4d4), muted: rgb(0x707070), line: rgb(0xf6f6f6), selection: rgb(0xadd6ff),
        cursor: rgb(0x000000), keyword: rgb(0xaf00db), command: rgb(0x0000ff),
        environment: rgb(0x267f99), brace: rgb(0x795e26), math: rgb(0x795e26),
        comment: rgb(0x008000), string: rgb(0xa31515), number: rgb(0x098658),
        error: rgb(0xcd3131), warning: rgb(0x996f00), frame: rgb(0xdddddd), panel: rgb(0xf3f3f3),
        soft: rgb(0x555555), success: rgb(0x167b28), raised: rgb(0xf0f0f0), strong: rgb(0xbbbbbb),
        hot: rgb(0x005a9e),
    }),
];

/// The colors of a theme and how `themes.toml` writes them. A file may leave out the ones
/// after the `;`: they are derived from the others.
macro_rules! palette {
    ($($name:ident)*; $($extra:ident)*) => {
        #[derive(Clone, Copy, Debug, PartialEq)]
        pub struct Palette {
            $(pub $name: C,)*
            $(pub $extra: C,)*
        }

        /// The color of a name, for who chooses it while the program runs.
        pub fn role(name: &str) -> Option<fn(&Palette) -> C> {
            Some(match name {
                $(stringify!($name) => |p| p.$name,)*
                $(stringify!($extra) => |p| p.$extra,)*
                _ => return None,
            })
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
    // The frame, the panels, the faded text and "it worked"; then the background of what
    // is chosen or toggled, the strong line and the highlight as ink.
    frame panel soft success raised strong hot
}

impl Palette {
    pub fn is_dark(&self) -> bool {
        let [r, g, b, _] = self.bg.to_array();
        0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32 <= 128.
    }

    /// The colors a theme may not say, taken from the ones it says.
    fn derive(&mut self) {
        let (bg, fg) = (self.bg, self.fg);
        self.frame = bg.lerp_to_gamma(fg, if self.is_dark() { 0.11 } else { 0.13 });
        self.panel = bg.lerp_to_gamma(fg, if self.is_dark() { 0.035 } else { 0.045 });
        self.soft = fg.lerp_to_gamma(bg, 0.35);
        self.success = self.environment;
        self.raised = self.panel.lerp_to_gamma(fg, 0.11);
        self.strong = self.border.lerp_to_gamma(fg, 0.12);
        self.hot = self.accent.lerp_to_gamma(fg, 0.14);
    }
}

fn builtin(index: usize) -> Palette {
    mix(COLORS[index])
}

/// Six colors are enough: the others are mixes of them.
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
        raised: bg,
        strong: fg,
        hot: accent,
    };
    palette.derive();
    palette
}

static LOADED: RwLock<Vec<(String, Palette)>> = RwLock::new(Vec::new());
/// The themes of the installed packages of styles, after all the others.
static OF_PACKAGES: RwLock<Vec<(String, Palette)>> = RwLock::new(Vec::new());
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
/// The themes of Zed put here enter the list with the others.
pub fn folder() -> PathBuf {
    crate::files::folders::config_dir().join("themes")
}

/// The version of the format of `themes.toml`.
const SCHEMA: i64 = 1;

/// Writes the file of the first time. The alphas did not say the version, and the format
/// is the same: the colors the person made stay. Says where the copy of the previous file
/// went.
pub fn initialize() -> io::Result<Option<PathBuf>> {
    initialize_at(&path())
}

fn initialize_at(path: &Path) -> io::Result<Option<PathBuf>> {
    let write = |old: Option<&str>| {
        let mine = old.map(|old| format!("{} = {SCHEMA}\n{old}", schema::KEY));
        mine.filter(|text| Catalog::parse(text).is_ok())
            .unwrap_or_else(template)
    };
    Ok(schema::open(path, SCHEMA, write)?.backup)
}

pub fn template() -> String {
    let themes = NAMES
        .iter()
        .enumerate()
        .map(|(i, name)| Entry::new(name, builtin(i)))
        .collect();
    format!(
        "{} = {SCHEMA}\n# texterm color palettes. Save this file to reload the theme selector.\n# Duplicate an entire [[themes]] block and choose a unique name to add a theme.\n# Use quoted #RRGGBB or #RRGGBBAA values. bg and fg are the editor background and text.\n# line highlights the current row, muted colors the gutter, and surface colors popups.\n# Optional: frame (behind the panes), panel (tool windows), soft (secondary text), success.\n# Zed themes need no conversion: put their .json files in the themes folder beside this file.\n\n{}",
        schema::KEY,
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
    pub fn themes(self) -> Vec<(String, Palette)> {
        self.0
    }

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

    /// Lists these themes, then the Zed ones of the person and then the ones that come
    /// with the program. Of equal names, the first counts.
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
    let text = match std::fs::read_to_string(path()) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => template(),
        text => text?,
    };
    Catalog::parse(&text)?.install();
    Ok(text)
}

/// Lists the themes of the installed packages, in place of the ones listed before.
pub fn set_packages(themes: Vec<(String, Palette)>) {
    *OF_PACKAGES.write().unwrap() = themes;
}

/// All the themes, the dark ones first, by name.
pub fn all() -> Vec<(String, Palette)> {
    let mut all = LOADED.read().unwrap().clone();
    if all.is_empty() {
        let names = NAMES.iter().enumerate();
        all = names
            .map(|(i, n)| (n.to_string(), self::builtin(i)))
            .collect();
        all.extend(zed::shipped());
    }
    for (name, palette) in OF_PACKAGES.read().unwrap().iter() {
        if !all.iter().any(|(known, _)| known == name) {
            all.push((name.clone(), *palette));
        }
    }
    all.sort_by_key(|(name, p)| (!p.is_dark(), name.to_lowercase()));
    all
}

pub fn set_system_light(is_light: bool) {
    SYSTEM_IS_LIGHT.store(is_light, Ordering::Relaxed);
}

/// The name of the theme in use.
pub fn current(c: &Config) -> &str {
    if c.theme_mode != "system" {
        &c.theme
    } else if SYSTEM_IS_LIGHT.load(Ordering::Relaxed) {
        &c.theme_light
    } else {
        &c.theme_dark
    }
}

/// Uses a theme and keeps it as the light or the dark one.
pub fn choose(c: &mut Config, name: &str) {
    let is_dark = find(name).is_none_or(|p| p.is_dark());
    let slot = if is_dark {
        &mut c.theme_dark
    } else {
        &mut c.theme_light
    };
    *slot = name.to_owned();
    if current(c) != name {
        // A light theme on a dark system, or the opposite.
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
        .or_else(|| {
            let packages = OF_PACKAGES.read().unwrap();
            let theme = packages.iter().find(|(n, _)| n == name);
            theme.map(|(_, p)| *p)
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

/// Who comes from an alpha keeps the colors they made.
#[test]
fn an_alpha_file_keeps_its_palettes() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("themes.toml");
    let alpha = template().replacen("schema_version = 1\n", "", 1);
    let alpha = alpha.replacen("Gruvbox", "Meu tema 🙂", 1);
    assert!(alpha.contains("Meu tema 🙂"));
    std::fs::write(&path, alpha).unwrap();
    let backup = initialize_at(&path).unwrap();
    assert_eq!(backup, Some(path.with_file_name("themes.toml.v0.bak")));
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.starts_with("schema_version = 1\n") && text.contains("Meu tema 🙂"));
    assert_eq!(initialize_at(&path).unwrap(), None);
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
    // The system is dark: a light theme only appears alone.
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
