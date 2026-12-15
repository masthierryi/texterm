//! Structural look of the interface. Themes only carry colors; everything about
//! geometry, panel framing, tab shapes, button painting and icons lives here.
use crate::{config::Config, theme::Palette};
use egui::{Color32, CornerRadius, Painter, Rect, Stroke, StrokeKind};
use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    path::PathBuf,
    sync::{Arc, RwLock},
};

pub mod backdrop;

pub const TUI: &str = "tui";
pub const MODERN: &str = "modern";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PanelLayout {
    #[default]
    DockedGrid,
    FloatingCards,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Geometry {
    pub base: String,
    pub layout: PanelLayout,
    pub tab_radius: u8,
    pub button_radius: u8,
    pub card_gap: f32,
    pub filled_buttons: bool,
}

impl Default for Geometry {
    fn default() -> Self {
        Tui.geometry()
    }
}

pub trait UiStyle: Send + Sync {
    fn id(&self) -> &str;
    fn geometry(&self) -> Geometry;
    fn layout(&self) -> PanelLayout {
        self.geometry().layout
    }
    /// Folder tabs round their top corners only.
    fn tab_corners(&self) -> CornerRadius {
        let r = self.geometry().tab_radius;
        CornerRadius {
            nw: r,
            ne: r,
            sw: 0,
            se: 0,
        }
    }
    /// The user's rounding override wins over the style default.
    fn button_radius(&self, c: &Config) -> u8 {
        c.corner_radius.max(self.geometry().button_radius)
    }
    fn paint_button(
        &self,
        painter: &Painter,
        rect: Rect,
        p: Palette,
        c: &Config,
        hovered: bool,
        selected: bool,
    ) {
        let radius = self.button_radius(c);
        let g = self.geometry();
        if g.filled_buttons {
            painter.rect_filled(rect, radius, p.surface);
        }
        if hovered {
            painter.rect_filled(rect, radius, p.accent.gamma_multiply(0.25));
        }
        if selected {
            painter.rect_filled(rect.shrink(1.), radius, p.accent.gamma_multiply(0.2));
        }
        painter.rect_stroke(rect, radius, (1., p.border), StrokeKind::Inside);
    }
    fn icon_dir(&self) -> Option<PathBuf> {
        None
    }
}

pub struct Tui;
impl UiStyle for Tui {
    fn id(&self) -> &str {
        TUI
    }
    fn geometry(&self) -> Geometry {
        Geometry {
            base: TUI.into(),
            layout: PanelLayout::DockedGrid,
            tab_radius: 0,
            button_radius: 0,
            card_gap: 0.,
            filled_buttons: false,
        }
    }
}

pub struct Modern;
impl UiStyle for Modern {
    fn id(&self) -> &str {
        MODERN
    }
    fn geometry(&self) -> Geometry {
        Geometry {
            base: MODERN.into(),
            layout: PanelLayout::FloatingCards,
            tab_radius: 6,
            button_radius: 6,
            card_gap: 6.,
            filled_buttons: true,
        }
    }
    fn paint_button(
        &self,
        painter: &Painter,
        rect: Rect,
        p: Palette,
        c: &Config,
        hovered: bool,
        selected: bool,
    ) {
        let radius = self.button_radius(c);
        let fill = if selected {
            p.accent.gamma_multiply(0.28)
        } else if hovered {
            p.selection
        } else {
            p.surface
        };
        painter.rect_filled(rect, radius, fill);
        painter.rect_stroke(
            rect,
            radius,
            Stroke::new(1., if hovered { p.accent } else { p.border }),
            StrokeKind::Inside,
        );
    }
}

/// A user style saved under `%APPDATA%\termtex\styles\<name>\`.
pub struct Custom {
    name: String,
    geometry: Geometry,
}
impl UiStyle for Custom {
    fn id(&self) -> &str {
        &self.name
    }
    fn geometry(&self) -> Geometry {
        self.geometry.clone()
    }
    fn paint_button(
        &self,
        painter: &Painter,
        rect: Rect,
        p: Palette,
        c: &Config,
        hovered: bool,
        selected: bool,
    ) {
        // Painters come from the base style; geometry comes from the saved file.
        if self.geometry.base == MODERN {
            Modern.paint_button(painter, rect, p, c, hovered, selected)
        } else {
            Tui.paint_button(painter, rect, p, c, hovered, selected)
        }
    }
    fn icon_dir(&self) -> Option<PathBuf> {
        Some(dir().join(&self.name).join("icons"))
    }
}

type Registry = Vec<Arc<dyn UiStyle>>;
static STYLES: RwLock<Option<Registry>> = RwLock::new(None);

pub fn dir() -> PathBuf {
    crate::config::config_dir().join("styles")
}

fn builtin() -> Registry {
    vec![Arc::new(Tui), Arc::new(Modern)]
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 48
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | ' '))
        && ![TUI, MODERN].contains(&name.to_ascii_lowercase().as_str())
}

fn scan(root: &std::path::Path) -> Registry {
    let mut styles = builtin();
    let Ok(entries) = fs::read_dir(root) else {
        return styles;
    };
    let mut custom: Vec<_> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            let text = fs::read_to_string(entry.path().join("style.toml")).ok()?;
            let geometry = toml::from_str::<Geometry>(&text).ok()?;
            valid_name(&name).then_some(Custom { name, geometry })
        })
        .collect();
    custom.sort_by(|a, b| a.name.cmp(&b.name));
    styles.extend(custom.into_iter().map(|s| Arc::new(s) as Arc<dyn UiStyle>));
    styles
}

/// Reads user styles from disk. Call on startup and after saving a style, never per frame.
pub fn refresh() {
    *STYLES.write().unwrap() = Some(scan(&dir()));
}

pub fn names() -> Vec<String> {
    let styles = STYLES.read().unwrap();
    styles
        .as_ref()
        .map_or_else(builtin, Clone::clone)
        .iter()
        .map(|s| s.id().to_owned())
        .collect()
}

pub fn active(c: &Config) -> Arc<dyn UiStyle> {
    let styles = STYLES.read().unwrap();
    styles
        .as_ref()
        .and_then(|all| all.iter().find(|s| s.id() == c.ui_style).cloned())
        .unwrap_or_else(|| {
            if c.ui_style == MODERN {
                Arc::new(Modern)
            } else {
                Arc::new(Tui)
            }
        })
}

/// Saves the active style's geometry plus the user's rounding and button
/// customizations as a new named style with an empty `icons` folder.
pub fn save_as(name: &str, c: &Config) -> io::Result<()> {
    save_in(&dir(), name, c)?;
    refresh();
    Ok(())
}

fn save_in(root: &std::path::Path, name: &str, c: &Config) -> io::Result<()> {
    let name = name.trim();
    if !valid_name(name) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("invalid style name: {name}"),
        ));
    }
    let mut geometry = active(c).geometry();
    geometry.button_radius = c.corner_radius;
    geometry.tab_radius = geometry.tab_radius.max(c.corner_radius.min(12));
    geometry.filled_buttons |= c.toolbar_style == "filled";
    let folder = root.join(name);
    fs::create_dir_all(folder.join("icons"))?;
    let text = toml::to_string_pretty(&geometry).map_err(io::Error::other)?;
    crate::config::write_file(&folder.join("style.toml"), |f| {
        io::Write::write_all(f, text.as_bytes())
    })
}

/// Rasterizes `<icons>/<name>.svg` of the active style once and caches the texture.
pub fn icon(ctx: &egui::Context, c: &Config, name: &str, size: f32) -> Option<egui::TextureHandle> {
    let folder = active(c).icon_dir()?;
    let px = (size * ctx.pixels_per_point()).round().max(1.) as u32;
    let id = egui::Id::new(("style_icon", &folder, name, px));
    if let Some(cached) = ctx.data(|d| d.get_temp::<Option<egui::TextureHandle>>(id)) {
        return cached;
    }
    let texture = fs::read(folder.join(format!("{name}.svg")))
        .ok()
        .and_then(|bytes| rasterize(&bytes, px))
        .map(|image| ctx.load_texture(format!("icon_{name}"), image, Default::default()));
    ctx.data_mut(|d| d.insert_temp(id, texture.clone()));
    texture
}

fn rasterize(svg: &[u8], px: u32) -> Option<egui::ColorImage> {
    use resvg::{tiny_skia, usvg};
    let tree = usvg::Tree::from_data(svg, &usvg::Options::default()).ok()?;
    let mut pixmap = tiny_skia::Pixmap::new(px, px)?;
    let size = tree.size();
    let scale = px as f32 / size.width().max(size.height()).max(1.);
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    Some(egui::ColorImage::from_rgba_premultiplied(
        [px as usize, px as usize],
        pixmap.data(),
    ))
}

/// Outline of a folder tab: left, top and right edges with rounded top corners.
pub fn folder_tab(
    painter: &Painter,
    rect: Rect,
    corners: CornerRadius,
    side: Color32,
    top: Color32,
) {
    let r = corners.nw as f32;
    let (l, rt, t, b) = (
        rect.left() + 0.5,
        rect.right() - 0.5,
        rect.top() + 0.5,
        rect.bottom(),
    );
    if r <= 0. {
        painter.vline(l, rect.y_range(), (1., side));
        painter.vline(rt, rect.y_range(), (1., side));
        painter.hline(rect.x_range(), t, (1., top));
        return;
    }
    painter.vline(l, t + r..=b, (1., side));
    painter.vline(rt, t + r..=b, (1., side));
    painter.hline(l + r..=rt - r, t, (1., top));
    for (center, from) in [
        (egui::pos2(l + r, t + r), std::f32::consts::PI),
        (egui::pos2(rt - r, t + r), std::f32::consts::PI * 1.5),
    ] {
        let points = (0..=6)
            .map(|i| {
                center + egui::Vec2::angled(from + i as f32 / 6. * std::f32::consts::FRAC_PI_2) * r
            })
            .collect();
        painter.add(egui::Shape::line(points, Stroke::new(1., top)));
    }
}

#[test]
fn styles_load_custom_geometry_and_render_icons() {
    let root = tempfile::tempdir().unwrap();
    let c = Config {
        ui_style: MODERN.into(),
        corner_radius: 9,
        ..Default::default()
    };
    assert!(save_in(root.path(), "tui", &c).is_err());
    assert!(save_in(root.path(), "../escape", &c).is_err());
    save_in(root.path(), "Mine", &c).unwrap();
    assert!(root.path().join("Mine/icons").is_dir());
    let styles = scan(root.path());
    assert_eq!(
        styles.iter().map(|s| s.id()).collect::<Vec<_>>(),
        [TUI, MODERN, "Mine"]
    );
    let g = styles[2].geometry();
    assert_eq!(
        (g.layout, g.button_radius, g.tab_radius),
        (PanelLayout::FloatingCards, 9, 9)
    );
    assert_eq!(Tui.tab_corners().sw, 0);
    assert_eq!(
        Modern.tab_corners(),
        CornerRadius {
            nw: 6,
            ne: 6,
            sw: 0,
            se: 0
        }
    );
    let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"><rect width="8" height="8" fill="red"/></svg>"#;
    let image = rasterize(svg, 16).unwrap();
    assert_eq!(image.size, [16, 16]);
    assert_eq!(image.pixels[0], Color32::RED);
}
