//! O ícone de cada tipo de arquivo na árvore.
//!
//! Ideia central: o nome do arquivo dá o tipo e o tipo dá o ícone, em três feições:
//! desenho, etiqueta de terminal ou um caractere. Entra: o nome. Sai: o ícone pintado.
use super::styles::IconStyle;
use crate::{config::Config, i18n::Strings, theme::Palette};
use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Stroke, vec2};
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

/// O ícone de uma entrada da árvore. `build` marca os arquivos intermediários da
/// compilação.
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

/// A feição dos ícones em `icon_style`; com `match`, a do estilo da interface.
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

/// A largura da coluna dos ícones: 16 pt, ou três células de `font`.
pub fn width(painter: &Painter, style: IconStyle, s: &Strings, font: &FontId) -> f32 {
    match style {
        IconStyle::Ascii => painter
            .layout_no_wrap(s.badge_tex.clone(), font.clone(), Color32::WHITE)
            .size()
            .x
            .max(16.),
        IconStyle::Vector | IconStyle::Tinted | IconStyle::Symbols => 16.,
        IconStyle::Pixel => 20.,
    }
}

/// Pinta o ícone de `kind` com a borda esquerda em `left`, centrado na altura.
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
        IconStyle::Pixel => {
            let sprite = match kind {
                Kind::FolderClosed => "folder",
                Kind::FolderOpen => "open_folder",
                Kind::Tex => "tex",
                Kind::Pdf => "pdf",
                Kind::Bib => "book",
                Kind::Image | Kind::Vector => "palette",
                Kind::Config => "settings",
                Kind::Typst | Kind::Markdown => "markdown",
                Kind::Package | Kind::Archive => "modules",
                Kind::Code => "code",
                _ => "reference",
            };
            let r = Rect::from_center_size(left + vec2(10., 0.), vec2(20., 20.));
            super::styles::blocks::item(painter, r, sprite, 20., Color32::WHITE);
        }
        IconStyle::Vector | IconStyle::Tinted => {
            let ink = if style == IconStyle::Tinted {
                color
            } else {
                p.soft
            };
            let place = Rect::from_center_size(left + vec2(8., 0.), vec2(16., 16.));
            super::icons::paint(painter, place, drawing(kind), 16., ink);
        }
    }
}

/// O desenho de cada tipo em `icons.txt`.
fn drawing(kind: Kind) -> &'static str {
    match kind {
        Kind::FolderOpen => "folder_open",
        Kind::FolderClosed => "folder",
        Kind::Tex => "tex",
        Kind::Package => "package",
        Kind::Bib => "bib",
        Kind::Pdf => "pdf",
        Kind::Image => "image",
        Kind::Vector => "vector",
        Kind::Markdown => "markdown",
        Kind::Typst => "typst",
        Kind::Text => "page",
        Kind::Config => "config",
        Kind::Code => "source",
        Kind::Archive => "archive",
        Kind::Build => "built",
        Kind::Other => "file",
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
        for style in [
            IconStyle::Vector,
            IconStyle::Tinted,
            IconStyle::Pixel,
            IconStyle::Ascii,
            IconStyle::Symbols,
        ] {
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
