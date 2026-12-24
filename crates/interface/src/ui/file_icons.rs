//! Project tree file-type icons in three looks: vector glyphs (Modern GUI),
//! terminal badges (TUI) and single Unicode symbols.
use super::styles::IconStyle;
use crate::{config::Config, i18n::Strings, theme::Palette};
use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Shape, Stroke, vec2};
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    FolderOpen,
    FolderClosed,
    Tex,
    Package,
    Bib,
    Pdf,
    Image,
    Vector,
    Markdown,
    Typst,
    Text,
    Config,
    Code,
    Archive,
    Build,
    Other,
}

/// The icon of a tree entry. `build` marks intermediate build files.
pub fn kind(path: &Path, dir: bool, expanded: bool, build: bool) -> Kind {
    if dir {
        return if expanded {
            Kind::FolderOpen
        } else {
            Kind::FolderClosed
        };
    }
    if build {
        return Kind::Build;
    }
    let lower = |s: Option<&std::ffi::OsStr>| {
        s.map(|s| s.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default()
    };
    let ext = lower(path.extension());
    match ext.as_str() {
        "tex" | "ltx" | "latex" | "tikz" | "pgf" | "lco" => Kind::Tex,
        "sty" | "cls" | "dtx" | "ins" | "clo" | "def" | "fd" => Kind::Package,
        "bib" | "bst" | "bbx" | "cbx" | "lbx" | "ris" | "enl" => Kind::Bib,
        "pdf" => Kind::Pdf,
        "png" | "jpg" | "jpeg" | "gif" | "bmp" | "webp" | "tif" | "tiff" | "ico" | "avif" => {
            Kind::Image
        }
        "svg" | "eps" | "ps" | "ai" | "emf" | "wmf" => Kind::Vector,
        "typ" => Kind::Typst,
        "md" | "markdown" | "rst" | "org" | "adoc" => Kind::Markdown,
        "txt" | "text" | "csv" | "tsv" | "dat" => Kind::Text,
        "toml" | "yaml" | "yml" | "json" | "ini" | "cfg" | "conf" | "xml" | "latexmkrc" => {
            Kind::Config
        }
        "py" | "rs" | "js" | "ts" | "lua" | "sh" | "bash" | "zsh" | "ps1" | "bat" | "cmd" | "c"
        | "h" | "cpp" | "hpp" | "java" | "r" | "jl" | "m" | "go" | "rb" | "pl" | "mk" | "asy"
        | "mp" | "gp" | "ipynb" => Kind::Code,
        "zip" | "tar" | "gz" | "tgz" | "7z" | "rar" | "bz2" | "xz" | "zst" => Kind::Archive,
        _ => match lower(path.file_name()).as_str() {
            "makefile" | ".latexmkrc" | "latexmkrc" | ".gitignore" | ".gitattributes"
            | ".editorconfig" | ".chktexrc" => Kind::Config,
            _ => Kind::Other,
        },
    }
}

/// The icon look from `icon_style`, following the interface style on `match`.
pub fn resolve(c: &Config) -> IconStyle {
    match c.icon_style.as_str() {
        "vector" => IconStyle::Vector,
        "ascii" => IconStyle::Ascii,
        "symbols" => IconStyle::Symbols,
        _ => super::styles::active(c).icon_style(),
    }
}

fn tint(kind: Kind, p: Palette) -> Color32 {
    match kind {
        Kind::FolderOpen | Kind::FolderClosed => p.warning,
        Kind::Tex => p.command,
        Kind::Package => p.keyword,
        Kind::Bib => p.environment,
        Kind::Pdf => p.error,
        Kind::Image => p.string,
        Kind::Vector => p.math,
        Kind::Markdown => p.accent,
        Kind::Typst => p.string,
        Kind::Text => p.comment,
        Kind::Config => p.number,
        Kind::Code => p.brace,
        Kind::Archive => p.keyword.lerp_to_gamma(p.number, 0.5),
        Kind::Build => p.comment,
        Kind::Other => p.muted,
    }
}

fn badge(s: &Strings, kind: Kind) -> &str {
    match kind {
        Kind::FolderOpen => &s.badge_folder_open,
        Kind::FolderClosed => &s.badge_folder_closed,
        Kind::Tex => &s.badge_tex,
        Kind::Package => &s.badge_package,
        Kind::Bib => &s.badge_bib,
        Kind::Pdf => &s.badge_pdf,
        Kind::Image => &s.badge_image,
        Kind::Vector => &s.badge_vector,
        Kind::Markdown => &s.badge_markdown,
        Kind::Typst => &s.badge_typst,
        Kind::Text => &s.badge_text,
        Kind::Config => &s.badge_config,
        Kind::Code => &s.badge_code,
        Kind::Archive => &s.badge_archive,
        Kind::Build => &s.badge_build,
        Kind::Other => &s.badge_other,
    }
}

fn symbol(s: &Strings, kind: Kind) -> &str {
    match kind {
        Kind::FolderOpen => &s.folder_open,
        Kind::FolderClosed => &s.folder_closed,
        Kind::Tex => &s.icon_tex,
        Kind::Package => &s.icon_style,
        Kind::Bib => &s.icon_bib,
        Kind::Pdf => &s.icon_pdf,
        Kind::Image => &s.icon_image,
        Kind::Vector => &s.icon_vector,
        Kind::Markdown => &s.icon_markdown,
        Kind::Typst => &s.icon_typst,
        Kind::Text => &s.icon_text,
        Kind::Config => &s.icon_config,
        Kind::Code => &s.icon_code,
        Kind::Archive => &s.icon_archive,
        Kind::Build => &s.icon_build,
        Kind::Other => &s.icon_other,
    }
}

/// Width of the icon column: 16 pt glyphs, or three cells of `font`.
pub fn width(painter: &Painter, style: IconStyle, s: &Strings, font: &FontId) -> f32 {
    match style {
        IconStyle::Ascii => painter
            .layout_no_wrap(s.badge_tex.clone(), font.clone(), Color32::WHITE)
            .size()
            .x
            .max(16.),
        IconStyle::Vector | IconStyle::Symbols => 16.,
    }
}

/// Paints the icon of `kind` with its left edge at `left`, centered vertically.
pub fn paint(
    painter: &Painter,
    left: Pos2,
    style: IconStyle,
    kind: Kind,
    p: Palette,
    s: &Strings,
    font: &FontId,
) {
    let color = tint(kind, p);
    match style {
        IconStyle::Ascii => {
            painter.text(
                left,
                Align2::LEFT_CENTER,
                badge(s, kind),
                font.clone(),
                color,
            );
        }
        IconStyle::Symbols => {
            let center = left + vec2(8., 0.);
            let folder = matches!(kind, Kind::FolderOpen | Kind::FolderClosed);
            if !folder {
                painter.rect_stroke(
                    Rect::from_center_size(center, vec2(16., 18.)),
                    2.,
                    Stroke::new(1., color.gamma_multiply(0.55)),
                    egui::StrokeKind::Inside,
                );
            }
            let mut glyph = font.clone();
            if !folder {
                glyph.size = 11.;
            }
            painter.text(
                center,
                Align2::CENTER_CENTER,
                symbol(s, kind),
                glyph,
                color.gamma_multiply(0.83),
            );
        }
        IconStyle::Vector => vector(painter, left - vec2(0., 8.), kind, color, s),
    }
}

/// Vector glyphs on a 16 pt grid whose top-left corner is `o`.
fn vector(painter: &Painter, o: Pos2, kind: Kind, color: Color32, s: &Strings) {
    let at = |x: f32, y: f32| o + vec2(x, y);
    let rect = |x0, y0, x1, y1| Rect::from_min_max(at(x0, y0), at(x1, y1));
    let stroke = Stroke::new(1.2, color);
    let soft = color.gamma_multiply(0.85);
    match kind {
        Kind::FolderClosed => {
            painter.rect_filled(rect(1., 3.5, 6.5, 6.), 1., soft);
            painter.rect_filled(rect(1., 5., 15., 13.), 1.5, soft);
        }
        Kind::FolderOpen => {
            painter.rect_filled(rect(1., 3.5, 6.5, 6.), 1., soft);
            painter.rect_stroke(
                rect(1., 5., 14., 13.),
                1.5,
                stroke,
                egui::StrokeKind::Inside,
            );
            painter.add(Shape::convex_polygon(
                vec![at(3.5, 8.), at(15.5, 8.), at(13., 13.), at(1., 13.)],
                soft,
                Stroke::NONE,
            ));
        }
        Kind::Image => {
            painter.rect_stroke(
                rect(1.5, 2.5, 14.5, 13.5),
                2.,
                stroke,
                egui::StrokeKind::Inside,
            );
            painter.circle_filled(at(5.5, 6.), 1.5, color);
            for tri in [
                [at(3., 12.), at(6.5, 7.5), at(10., 12.)],
                [at(8., 12.), at(10.8, 8.8), at(13.5, 12.)],
            ] {
                painter.add(Shape::convex_polygon(tri.to_vec(), soft, Stroke::NONE));
            }
        }
        Kind::Vector => {
            painter.add(Shape::closed_line(
                vec![at(8., 2.), at(14., 8.), at(8., 14.), at(2., 8.)],
                stroke,
            ));
            painter.rect_filled(rect(6.5, 6.5, 9.5, 9.5), 0., color);
        }
        _ => {
            // A document with a folded corner and a type mark inside.
            painter.add(Shape::closed_line(
                vec![
                    at(3., 1.5),
                    at(10., 1.5),
                    at(13., 4.5),
                    at(13., 14.5),
                    at(3., 14.5),
                ],
                stroke,
            ));
            painter.add(Shape::line(
                vec![at(10., 1.5), at(10., 4.5), at(13., 4.5)],
                stroke,
            ));
            let mark = at(8., 9.5);
            let letter = |text: &str| {
                painter.text(
                    mark,
                    Align2::CENTER_CENTER,
                    text,
                    FontId::proportional(7.5),
                    color,
                );
            };
            match kind {
                Kind::Tex => letter(&s.icon_tex),
                Kind::Package => letter(&s.icon_style),
                Kind::Bib => letter(&s.icon_bib),
                Kind::Pdf => letter(&s.icon_pdf),
                Kind::Markdown => letter(&s.icon_markdown),
                Kind::Typst => letter(&s.icon_typst),
                Kind::Text => {
                    for y in [7., 9.5, 12.] {
                        painter.hline(o.x + 5.0..=o.x + 11., o.y + y, Stroke::new(1., color));
                    }
                }
                Kind::Config | Kind::Build => {
                    painter.circle_stroke(mark, 1.8, Stroke::new(1., color));
                    for i in 0..6 {
                        let d = egui::Vec2::angled(std::f32::consts::FRAC_PI_3 * i as f32);
                        painter.line_segment(
                            [mark + d * 2.6, mark + d * 3.8],
                            Stroke::new(1.2, color),
                        );
                    }
                }
                Kind::Code => {
                    for side in [-1., 1.] {
                        let x = 8. + 1.6 * side;
                        let tip = 8. + 3.4 * side;
                        painter.add(Shape::line(
                            vec![at(x, 7.), at(tip, 9.5), at(x, 12.)],
                            Stroke::new(1.1, color),
                        ));
                    }
                }
                Kind::Archive => {
                    for (i, y) in [3., 5., 7.].into_iter().enumerate() {
                        let x = if i % 2 == 0 { 7. } else { 8. };
                        painter.rect_filled(rect(x, y, x + 1.5, y + 1.3), 0., color);
                    }
                    painter.rect_stroke(
                        rect(6., 9.5, 10., 13.),
                        0.5,
                        Stroke::new(1., color),
                        egui::StrokeKind::Inside,
                    );
                }
                _ => {}
            }
        }
    }
}

#[test]
fn extensions_map_to_icon_kinds_and_every_style_draws() {
    let k = |name: &str| kind(Path::new(name), false, false, false);
    assert_eq!(k("main.tex"), Kind::Tex);
    assert_eq!(k("thesis.CLS"), Kind::Package);
    assert_eq!(k("refs.bib"), Kind::Bib);
    assert_eq!(k("figure.jpeg"), Kind::Image);
    assert_eq!(k("plot.svg"), Kind::Vector);
    assert_eq!(k("README.md"), Kind::Markdown);
    assert_eq!(k("ação.typ"), Kind::Typst);
    assert_eq!(k("data.csv"), Kind::Text);
    assert_eq!(k("latexmkrc"), Kind::Config);
    assert_eq!(k("Makefile"), Kind::Config);
    assert_eq!(k("plot.py"), Kind::Code);
    assert_eq!(k("sources.tar"), Kind::Archive);
    assert_eq!(k("out.pdf"), Kind::Pdf);
    assert_eq!(k("blob"), Kind::Other);
    assert_eq!(kind(Path::new("x.aux"), false, false, true), Kind::Build);
    assert_eq!(kind(Path::new("img"), true, true, false), Kind::FolderOpen);
    let tui = Config {
        ui_style: super::styles::TUI.into(),
        ..Config::default()
    };
    assert_eq!(resolve(&tui), IconStyle::Ascii);
    let modern = Config {
        ui_style: super::styles::MODERN.into(),
        ..Config::default()
    };
    assert_eq!(resolve(&modern), IconStyle::Vector);
    let manual = Config {
        icon_style: "symbols".into(),
        ..modern
    };
    assert_eq!(resolve(&manual), IconStyle::Symbols);
    let ctx = egui::Context::default();
    let s = Strings::default();
    let p = crate::theme::palette(&tui);
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        let font = egui::TextStyle::Body.resolve(ui.style());
        for style in [IconStyle::Vector, IconStyle::Ascii, IconStyle::Symbols] {
            assert!(width(ui.painter(), style, &s, &font) >= 16.);
            for kind in [
                Kind::FolderOpen,
                Kind::Tex,
                Kind::Image,
                Kind::Archive,
                Kind::Other,
            ] {
                paint(
                    ui.painter(),
                    egui::pos2(10., 10.),
                    style,
                    kind,
                    p,
                    &s,
                    &font,
                );
            }
        }
    });
    output.textures_delta.clear();
    assert!(output.shapes.len() > 15);
}
