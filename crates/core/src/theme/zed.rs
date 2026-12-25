//! Reads the theme files of Zed (https://zed.dev/schema/themes/v0.2.0.json).
//!
//! The idea: there are hundreds of them ready, and the format is public; only the keys
//! our `Palette` has are translated. In: the JSON. Out: one theme for each variant.
use super::{C, Palette, color};
use serde_json::Value;
use std::{path::Path, sync::OnceLock};

/// From `assets/themes` of Zed, with only the colors texterm uses. MIT; the licenses are
/// beside the files.
const SHIPPED: [&str; 3] = [
    include_str!("../../data/themes/one.json"),
    include_str!("../../data/themes/ayu.json"),
    include_str!("../../data/themes/gruvbox.json"),
];

pub fn shipped() -> Vec<(String, Palette)> {
    static THEMES: OnceLock<Vec<(String, Palette)>> = OnceLock::new();
    THEMES
        .get_or_init(|| {
            SHIPPED
                .iter()
                .flat_map(|text| parse(text))
                .chain(super::of_styles())
                .collect()
        })
        .clone()
}

/// The themes of each `.json` of a folder. A faulty file is skipped.
pub fn installed(folder: &Path) -> Vec<(String, Palette)> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return vec![];
    };
    let mut paths: Vec<_> = entries.flatten().map(|e| e.path()).collect();
    paths.retain(|p| {
        p.extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("json"))
    });
    paths.sort();
    paths
        .iter()
        .filter_map(|path| std::fs::read_to_string(path).ok())
        .flat_map(|text| parse(&text))
        .collect()
}

pub fn parse(text: &str) -> Vec<(String, Palette)> {
    let Ok(file) = serde_json::from_str::<Value>(&plain_json(text)) else {
        return vec![];
    };
    let themes = file["themes"].as_array().cloned().unwrap_or_default();
    themes
        .iter()
        .filter_map(|theme| {
            let name = theme["name"].as_str()?.to_owned();
            let is_dark = theme["appearance"].as_str() != Some("light");
            Some((name, read(&theme["style"], is_dark)))
        })
        .collect()
}

/// `text` without comments and without a comma before a closing bracket: Zed accepts
/// both, and JSON does not.
fn plain_json(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    let mut in_string = false;
    while let Some(c) = chars.next() {
        if in_string {
            out.push(c);
            if c == '\\' {
                out.extend(chars.next());
            }
            in_string = c != '"';
            continue;
        }
        match (c, chars.peek()) {
            ('/', Some('/')) => while chars.next_if(|&c| c != '\n').is_some() {},
            ('/', Some('*')) => {
                chars.next();
                let mut last = ' ';
                for c in chars.by_ref() {
                    if last == '*' && c == '/' {
                        break;
                    }
                    last = c;
                }
            }
            (']' | '}', _) => {
                let end = out.trim_end().len();
                if out[..end].ends_with(',') {
                    out.truncate(end - 1);
                }
                out.push(c);
            }
            _ => {
                in_string = c == '"';
                out.push(c);
            }
        }
    }
    out
}

fn read(style: &Value, is_dark: bool) -> Palette {
    let parse = |value: &Value| value.as_str().and_then(|text| color(text).ok());
    // The first color the theme has. The transparent ones are put over the one of the
    // editor.
    let over = |back: C, names: &[&str]| {
        let found = names
            .iter()
            .find_map(|name| match name.strip_prefix("syntax.") {
                Some(name) => parse(&style["syntax"][name]["color"]),
                None => parse(&style[*name]),
            });
        found.map(|c| back.blend(c))
    };
    let ground = if is_dark { C::BLACK } else { C::WHITE };
    let bg = over(ground, &["editor.background", "background"]).unwrap_or(if is_dark {
        C::from_gray(30)
    } else {
        C::from_gray(252)
    });
    let find = |names: &[&str]| over(bg, names);
    let fg = find(&["editor.foreground", "text"]).unwrap_or(if is_dark {
        C::from_gray(215)
    } else {
        C::from_gray(40)
    });
    let player = |key: &str| parse(&style["players"][0][key]).map(|c| bg.blend(c));
    let accent = find(&["text.accent"])
        .or(player("cursor"))
        .or(find(&["syntax.function"]))
        .unwrap_or(fg);
    let mix = |amount: f32| bg.lerp_to_gamma(fg, amount);
    let function = find(&["syntax.function"]).unwrap_or(accent);
    let number = find(&["syntax.number", "syntax.constant"]).unwrap_or(accent);
    let error = find(&["error"]).unwrap_or(C::from_rgb(210, 83, 86));
    let warning = find(&["warning"]).unwrap_or(number);
    let mut p = Palette {
        bg,
        fg,
        accent,
        surface: find(&["elevated_surface.background", "surface.background"]).unwrap_or(mix(0.07)),
        border: find(&["border.variant", "border"]).unwrap_or(mix(0.16)),
        muted: find(&["editor.line_number"]).unwrap_or(mix(0.35)),
        line: find(&["editor.active_line.background"]).unwrap_or(mix(0.05)),
        selection: player("selection").unwrap_or(bg.lerp_to_gamma(accent, 0.3)),
        cursor: player("cursor").unwrap_or(accent),
        keyword: find(&["syntax.keyword"]).unwrap_or(accent),
        command: function,
        environment: find(&["syntax.type", "syntax.tag"]).unwrap_or(function),
        brace: find(&["syntax.punctuation.bracket", "syntax.punctuation"]).unwrap_or(fg),
        math: find(&["syntax.constant", "syntax.variable.special"]).unwrap_or(number),
        comment: find(&["syntax.comment", "text.muted"]).unwrap_or(mix(0.5)),
        string: find(&["syntax.string"]).unwrap_or(fg),
        number,
        error,
        warning,
        frame: bg,
        panel: bg,
        soft: fg,
        success: fg,
        raised: bg,
        strong: fg,
        hot: accent,
    };
    p.derive();
    p.frame = find(&["background", "title_bar.background"]).unwrap_or(p.frame);
    p.panel = find(&["panel.background", "surface.background"]).unwrap_or(p.panel);
    p.soft = find(&["text.muted"]).unwrap_or(p.soft);
    p.success = find(&["success", "created"]).unwrap_or(p.success);
    p
}

#[test]
fn shipped_themes_keep_their_colors() {
    let themes = shipped();
    assert_eq!(themes.len(), 11 + super::of_styles().count());
    let find = |name| themes.iter().find(|(n, _)| n == name).unwrap().1;
    let one = find("One Dark");
    assert_eq!(one.bg, C::from_rgb(0x28, 0x2c, 0x33));
    assert_eq!(one.frame, C::from_rgb(0x3b, 0x41, 0x4d));
    assert_eq!(one.panel, C::from_rgb(0x2f, 0x34, 0x3e));
    assert_eq!(one.keyword, C::from_rgb(0xb4, 0x77, 0xcf));
    assert_eq!(one.selection.a(), 255);
    for (name, p) in &themes {
        let is_light = name.contains("Light") || name.ends_with("Day");
        assert_eq!(p.is_dark(), !is_light, "{name}");
        assert_ne!(p.bg, p.fg);
    }
}

#[test]
fn hand_written_zed_themes_are_read() {
    let text = r##"{
        // Meu tema: ação "entre aspas" 🎨
        "name": "Família", /* two
        lines */
        "themes": [
            { "name": "Só o básico ç 🎨", "appearance": "light", "style": {} },
            { "name": "http://a", "appearance": "dark", "style": {
                "editor.background": "#101010", "text": "#ffffff80",
                "border": null, "syntax": { "keyword": { "color": "#ff0000", }, },
            }, },
        ],
    }"##;
    let themes = parse(text);
    assert_eq!(themes[0].0, "Só o básico ç 🎨");
    assert!(!themes[0].1.is_dark());
    let (name, p) = &themes[1];
    assert_eq!(name, "http://a");
    assert_eq!(p.keyword, C::from_rgb(255, 0, 0));
    assert_eq!(p.fg.a(), 255);
    assert!(p.fg.r() > 100 && p.fg.r() < 160);
    assert!(parse("{").is_empty() && parse("[]").is_empty());
}
