//! Os estilos gráficos: painéis com moldura, barra de ferramentas e barras
//! de botões dos lados. São cinco, e um só código desenha todos.
//!
//! Ideia central: `Look` é uma tabela de dados (fonte, raio, espaço, cores
//! sugeridas) e `Face` diz como se pinta uma peça: botão, aba, chave, linha e
//! moldura. As medidas e os textos são iguais em todos, então um estilo novo
//! é uma linha em `LOOKS` e, se quiser peças próprias, um caso em `Face`.
//!
//! Entram a paleta do tema e o retângulo; saem formas do egui. Nenhuma cor
//! nasce aqui: o rosa do `doll` vem do tema que ele sugere.
//!
//! Os desenhos são nossos: lembram o jeito de um tipo de programa, sem copiar
//! marca, ícone nem fonte de ninguém.
use super::{
    ButtonKind, IconStyle, MODERN, MODERN_SCHEMA, Marker, PaneFrame, RowLook, StyleParamSpec,
    UiStyle, table, unbracket,
};
use crate::{config::Config, theme::Palette};
use egui::{
    Color32, Painter, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind, Ui, layers::ShapeIdx,
    pos2, vec2,
};
use toml::Value;

/// Como se pinta uma peça.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Face {
    /// Sem relevo: só a cor de quem está sob o mouse.
    Flat,
    /// Macio: peças claras com uma sombra fina, chave larga, abas num trilho.
    Soft,
    /// Reto e compacto: aba com um traço em cima, barra de estado colorida.
    Square,
    /// Blocos com luz em cima e sombra embaixo, sem nenhum canto redondo.
    Block,
    /// Brilhante e todo redondo.
    Candy,
}

pub struct Look {
    pub id: &'static str,
    pub name: &'static str,
    pub about: &'static str,
    /// Os temas feitos para ele, escuro e claro.
    pub themes: Option<[&'static str; 2]>,
    font: &'static str,
    radius: u8,
    gap: f32,
    face: Face,
}

#[rustfmt::skip]
pub static LOOKS: [Look; 5] = [
    Look { id: MODERN, name: "Modern GUI", about: "Rounded panes over a darker frame",
        themes: None, font: crate::ui::fonts::INTER, radius: 10, gap: 6., face: Face::Flat },
    Look { id: "orchard", name: "Orchard", about: "Soft and airy, as the apps of a Mac",
        themes: Some(["Orchard Dark", "Orchard Light"]), font: crate::ui::fonts::INTER, radius: 12, gap: 8., face: Face::Soft },
    Look { id: "studio", name: "Studio", about: "Straight and compact, as a big development tool",
        themes: Some(["Studio Dark", "Studio Light"]), font: crate::ui::fonts::INTER, radius: 2, gap: 4., face: Face::Square },
    Look { id: "blocks", name: "Blocks", about: "Pixels and blocks, as a building game",
        themes: Some(["Blocks Night", "Blocks Day"]), font: crate::ui::fonts::PIXEL, radius: 0, gap: 4., face: Face::Block },
    Look { id: "doll", name: "Doll", about: "Pink, round and shiny, as a doll house",
        themes: Some(["Doll Night", "Doll Day"]), font: crate::ui::fonts::ROUND, radius: 12, gap: 8., face: Face::Candy },
];

/// Os temas (escuro e claro) que acompanham a troca para o estilo `id`: os
/// dele, ou os de sempre quando o tema em uso era de outro estilo. `None`
/// mantém o que a pessoa escolheu.
pub fn themes_for(id: &str, now: &str) -> Option<[&'static str; 2]> {
    let is_borrowed = LOOKS
        .iter()
        .any(|look| look.themes.is_some_and(|t| t.contains(&now)));
    look(id)
        .and_then(|look| look.themes)
        .or(is_borrowed.then_some(["One Dark", "One Light"]))
}

pub fn look(id: &str) -> Option<&'static Look> {
    LOOKS.iter().find(|look| look.id == id)
}

pub struct Graphic(pub &'static Look);

/// Luz em cima e à esquerda, sombra embaixo e à direita: a peça parece alta,
/// ou funda quando `is_sunken`. São dois pontos, para se ver que é pixel.
fn bevel(painter: &Painter, rect: Rect, fill: Color32, is_sunken: bool) {
    let light = fill.lerp_to_gamma(Color32::WHITE, 0.32);
    let dark = fill.lerp_to_gamma(Color32::BLACK, 0.42);
    let (top, bottom) = if is_sunken {
        (dark, light)
    } else {
        (light, dark)
    };
    painter.rect_filled(rect, 0., fill);
    let edge = |a: Pos2, b: Pos2, color| {
        painter.rect_filled(Rect::from_two_pos(a, b), 0., color);
    };
    let (min, max) = (rect.min, rect.max);
    edge(pos2(min.x, max.y - 2.), max, bottom);
    edge(pos2(max.x - 2., min.y), max, bottom);
    edge(min, pos2(max.x - 2., min.y + 2.), top);
    edge(min, pos2(min.x + 2., max.y - 2.), top);
}

/// Uma pílula com brilho: a metade de cima recebe uma faixa clara.
fn candy(painter: &Painter, rect: Rect, fill: Color32) {
    let radius = rect.height() / 2.;
    painter.rect_filled(rect, radius, fill);
    let mut shine = rect.shrink2(vec2(rect.height() * 0.22, rect.height() * 0.12));
    shine.max.y = shine.min.y + rect.height() * 0.34;
    let gloss = Color32::from_white_alpha((fill.a() / 5).min(60));
    painter.rect_filled(shine, shine.height() / 2., gloss);
}

fn star(center: Pos2, radius: f32) -> Vec<Pos2> {
    let point = |i: usize| {
        let long = if i % 2 == 0 { radius } else { radius * 0.52 };
        let angle = std::f32::consts::PI * (i as f32 / 5. - 0.5);
        center + long * vec2(angle.cos(), angle.sin())
    };
    (0..10).map(point).collect()
}

/// Black or white, whichever reads better on `fill`.
fn contrast(fill: Color32) -> Color32 {
    let [r, g, b, _] = fill.to_array();
    let luma = 0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32;
    if luma > 150. {
        Color32::from_gray(20)
    } else {
        Color32::WHITE
    }
}

/// Over buttons and rows under the pointer.
pub fn hover_fill(p: Palette) -> Color32 {
    p.fg.gamma_multiply(0.08)
}

/// Text inputs and dropdown fields.
fn field_fill(p: Palette) -> Color32 {
    if p.is_dark() {
        p.bg.lerp_to_gamma(Color32::BLACK, 0.12)
    } else {
        p.bg.lerp_to_gamma(Color32::WHITE, 0.6)
    }
}

fn dialog_fill(p: Palette) -> Color32 {
    p.panel.to_opaque()
}

fn shadow(blur: u8, alpha: u8) -> egui::Shadow {
    egui::Shadow {
        offset: [0, 4],
        blur,
        spread: 0,
        color: Color32::from_black_alpha(alpha),
    }
}

/// A checkmark in the 26 pt check column starting at `left`.
fn checkmark(painter: &Painter, left: Pos2, color: Color32) {
    let at = |x: f32, y: f32| left + vec2(x, y);
    painter.add(Shape::line(
        vec![at(8., 0.), at(11.5, 3.5), at(18., -4.)],
        Stroke::new(1.6, color),
    ));
}

/// A borderless clickable status bar item with a hover highlight.
fn status_item(ui: &mut Ui, c: &Config, text: &str, color: Color32) -> Response {
    let p = crate::theme::palette(c);
    let family = egui::TextStyle::Body.resolve(ui.style()).family;
    let font = egui::FontId::new(c.ui_font_size * 0.92, family);
    // Narrow bars ellipsize the label instead of overflowing its neighbours.
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width((ui.available_width() - 20.).max(0.));
    let galley = ui.painter().layout_job(job);
    let height = ui.available_height().max(galley.size().y + 4.);
    let width = (galley.size().x + 20.).min(ui.available_width().max(0.));
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    if response.hovered() {
        ui.painter()
            .rect_filled(rect.shrink2(vec2(0., 2.)), 5., hover_fill(p));
    }
    ui.painter()
        .galley(rect.center() - galley.size() * 0.5, galley, color);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, text));
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

impl UiStyle for Graphic {
    fn schema(&self) -> &'static [StyleParamSpec] {
        MODERN_SCHEMA
    }
    fn defaults(&self) -> toml::Table {
        table(&[
            ("corner_radius", Value::Integer(self.0.radius.into())),
            ("pin_window_controls", Value::Boolean(true)),
            ("sidebar_width", Value::Float(250.)),
            ("panel_elevation", Value::Float(0.5)),
            ("tab_sizing", Value::String("fit_text".into())),
            ("tab_width_ch", Value::Integer(18)),
            ("scrollbar_behavior", Value::String("hover".into())),
            ("scrollbar_width", Value::Float(8.)),
            // Fixed: hairline dividers, edge-to-edge panels and vector toolbar icons.
            ("border_width", Value::Float(1.)),
            ("workspace_padding", Value::Float(0.)),
            ("padding_border", Value::Boolean(false)),
            ("toolbar_buttons", Value::String("filled".into())),
        ])
    }
    fn button_radius(&self, c: &Config) -> u8 {
        match self.0.face {
            Face::Block => 0,
            Face::Candy => 12,
            Face::Soft => c.corner_radius.min(8),
            Face::Flat | Face::Square => c.corner_radius.min(6),
        }
    }
    fn visuals(&self, style: &mut egui::Style, p: Palette, c: &Config) {
        let radius = egui::CornerRadius::same(self.button_radius(c));
        style.spacing.interact_size.y = self.row_height(c);
        style.spacing.button_padding = vec2(8., 3.);
        style.spacing.menu_margin = egui::Margin::same(5);
        let v = &mut style.visuals;
        v.window_corner_radius = egui::CornerRadius::same(c.corner_radius.min(12));
        v.menu_corner_radius = egui::CornerRadius::same(c.corner_radius.min(8));
        v.window_shadow = shadow(32, 90);
        v.popup_shadow = shadow(18, 70);
        v.window_stroke = Stroke::new(1., p.border);
        v.panel_fill = Color32::TRANSPARENT;
        // Menus and every other popup share this surface.
        v.window_fill = p.surface.to_opaque();
        v.extreme_bg_color = field_fill(p);
        v.slider_trailing_fill = true;
        v.weak_text_color = Some(p.soft);
        for w in [
            &mut v.widgets.noninteractive,
            &mut v.widgets.inactive,
            &mut v.widgets.hovered,
            &mut v.widgets.open,
        ] {
            w.corner_radius = radius;
            w.bg_stroke = Stroke::NONE;
            w.expansion = 0.;
        }
        // Slider rails and check boxes stand out; fields sink in.
        v.widgets.inactive.bg_fill = p.surface.lerp_to_gamma(p.fg, 0.22);
        v.widgets.inactive.weak_bg_fill = field_fill(p);
        v.widgets.inactive.fg_stroke.color = p.fg;
        v.widgets.hovered.weak_bg_fill = hover_fill(p);
        v.widgets.open.weak_bg_fill = hover_fill(p);
        v.widgets.hovered.bg_fill = p.fg.gamma_multiply(0.8);
        v.widgets.active.bg_fill = p.accent;
        v.widgets.active.corner_radius = radius;
        // Only what has the focus gets a ring.
        v.widgets.active.bg_stroke = Stroke::new(1.5, p.accent);
        v.selection.stroke = Stroke::new(1.5, p.accent);
    }
    fn paint_button(
        &self,
        painter: &Painter,
        rect: Rect,
        p: Palette,
        c: &Config,
        kind: ButtonKind,
        hovered: bool,
        selected: bool,
    ) {
        let radius = self.button_radius(c);
        let is_flat = kind == ButtonKind::Icon;
        match self.0.face {
            Face::Block if !is_flat || hovered || selected => {
                let base = if kind == ButtonKind::Primary {
                    p.accent
                } else {
                    p.surface
                };
                let fill = if hovered {
                    base.lerp_to_gamma(Color32::WHITE, 0.14)
                } else {
                    base
                };
                return bevel(painter, rect, fill.to_opaque(), selected);
            }
            Face::Candy if !is_flat || selected => {
                let base = if kind == ButtonKind::Primary || selected {
                    p.accent
                } else {
                    p.accent.gamma_multiply(0.28)
                };
                return candy(
                    painter,
                    rect,
                    if hovered {
                        base.lerp_to_gamma(p.fg, 0.12)
                    } else {
                        base
                    },
                );
            }
            Face::Soft if kind == ButtonKind::Secondary => {
                // Uma peça clara pousada na janela.
                let mut fill =
                    p.bg.lerp_to_gamma(Color32::WHITE, if p.is_dark() { 0.14 } else { 1. });
                if hovered {
                    fill = fill.lerp_to_gamma(p.fg, 0.05);
                }
                let shade = Color32::from_black_alpha(40);
                painter.rect_filled(rect.translate(vec2(0., 1.)), radius, shade);
                painter.rect_filled(
                    rect,
                    radius,
                    if selected { p.accent } else { fill.to_opaque() },
                );
                return;
            }
            _ => {}
        }
        let fill = match kind {
            ButtonKind::Primary if hovered => p.accent.lerp_to_gamma(p.fg, 0.16),
            ButtonKind::Primary => p.accent,
            _ if selected => p.accent.gamma_multiply(0.26),
            _ if hovered => hover_fill(p),
            _ => Color32::TRANSPARENT,
        };
        painter.rect_filled(rect, radius, fill);
        if kind == ButtonKind::Secondary {
            let color = if selected {
                p.accent
            } else {
                p.border
                    .lerp_to_gamma(p.fg, if hovered { 0.3 } else { 0.12 })
            };
            painter.rect_stroke(rect, radius, (1., color), StrokeKind::Inside);
        }
    }
    fn button_text(&self, p: Palette, kind: ButtonKind) -> Color32 {
        match kind {
            ButtonKind::Primary => contrast(p.accent),
            ButtonKind::Secondary => p.fg,
            ButtonKind::Icon => p.soft,
        }
    }
    fn button_label(&self, label: &str) -> String {
        unbracket(label).to_owned()
    }
    fn badge(&self, ui: &mut Ui, c: &Config, text: &str) -> Response {
        let p = crate::theme::palette(c);
        status_item(ui, c, &unbracket(text).replace("] [", " "), self.quiet(p))
    }
    fn mode_block(&self, ui: &mut Ui, c: &Config, text: &str) -> Response {
        let p = crate::theme::palette(c);
        status_item(ui, c, text, self.quiet(p))
    }
    fn toggle(&self, ui: &mut Ui, p: Palette, label: &str, value: bool) -> bool {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.;
            let size = match self.0.face {
                Face::Soft => vec2(32., 19.),
                Face::Square => vec2(16., 16.),
                _ => vec2(28., 16.),
            };
            let (rect, switch) = ui.allocate_exact_size(size, Sense::click());
            let on = ui.ctx().animate_bool(switch.id, value);
            let off = p.surface.lerp_to_gamma(p.fg, 0.22);
            self.paint_switch(
                ui.painter(),
                rect,
                on,
                if value { p.accent } else { off },
                p,
            );
            switch.widget_info(|| {
                egui::WidgetInfo::selected(egui::WidgetType::Checkbox, true, value, label)
            });
            let text = ui.add(
                egui::Label::new(label)
                    .selectable(false)
                    .sense(Sense::click()),
            );
            switch.clicked() || text.clicked()
        })
        .inner
    }
    /// A title with a line to the right, and the controls set in below it.
    fn section(&self, ui: &mut Ui, c: &Config, title: &str, body: &mut dyn FnMut(&mut Ui)) {
        let p = crate::theme::palette(c);
        ui.add_space(14.);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 10.;
            let font = crate::ui::fonts::strong(ui.ctx(), c.ui_font_size);
            ui.label(egui::RichText::new(title).font(font).color(p.fg));
            let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.), Sense::hover());
            ui.painter()
                .hline(line.x_range(), line.center().y, (1., p.border));
        });
        egui::Frame::new()
            .inner_margin(egui::Margin {
                left: 14,
                right: 4,
                top: 8,
                bottom: 6,
            })
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 10.;
                body(ui);
            });
    }
    fn modal_frame(&self, style: &egui::Style, p: Palette) -> egui::Frame {
        egui::Frame::popup(style)
            .fill(dialog_fill(p))
            .inner_margin(16)
            .stroke(Stroke::new(1., p.border))
            .corner_radius(style.visuals.window_corner_radius)
            .shadow(style.visuals.window_shadow)
    }
    /// Identical to the menu bar's dropdowns (egui's menu frame from `visuals`).
    fn popup_frame(&self, style: &egui::Style, _: Palette) -> egui::Frame {
        egui::Frame::menu(style)
    }
    fn row_height(&self, c: &Config) -> f32 {
        (c.ui_font_size * 1.75).round().max(20.)
    }
    fn row_look(&self, p: Palette, _: bool, _: bool, _: Option<Option<bool>>) -> RowLook {
        RowLook {
            text: p.fg,
            inset: 26.,
            mark: "",
            mark_color: p.accent,
            column: "",
        }
    }
    /// Rounded hover row with a checkmark column for the active item.
    fn paint_row(
        &self,
        painter: &Painter,
        rect: Rect,
        p: Palette,
        highlighted: bool,
        selected: bool,
        check: Option<Option<bool>>,
    ) {
        if highlighted {
            match self.0.face {
                Face::Block => bevel(painter, rect, p.selection.to_opaque(), false),
                Face::Square => {
                    painter.rect_filled(rect, 0., p.selection);
                }
                Face::Candy => {
                    painter.rect_filled(rect, rect.height() / 2., p.selection);
                }
                _ => {
                    painter.rect_filled(rect, 5., p.selection);
                }
            }
        }
        let at = |x: f32, y: f32| rect.left_center() + vec2(x, y);
        match check {
            Some(Some(true)) => checkmark(painter, at(0., 0.), p.accent),
            Some(None) => {
                painter.circle_filled(at(13., 0.), 2.5, p.accent);
            }
            _ if selected => checkmark(painter, at(0., 0.), p.accent),
            _ => {}
        }
    }
    fn status_gap(&self) -> f32 {
        2.
    }
    fn icon_padding(&self) -> f32 {
        2.
    }
    fn icon_style(&self) -> IconStyle {
        IconStyle::Vector
    }
    fn pinned_window_controls(&self, c: &Config) -> bool {
        c.pin_window_controls
    }
    fn default_ui_font(&self) -> (&'static str, egui::FontFamily) {
        (self.0.font, egui::FontFamily::Proportional)
    }
    fn terminal_labels(&self) -> bool {
        false
    }
    /// Só o macio tem trilho: um fundo rebaixado onde a aba aberta desliza.
    fn paint_tab_track(
        &self,
        painter: &Painter,
        behind: ShapeIdx,
        rect: Rect,
        p: Palette,
        _: Option<Rect>,
        _: u8,
    ) {
        match self.0.face {
            Face::Soft => {
                let track = rect.shrink2(vec2(0., (rect.height() * 0.1).round()));
                painter.set(
                    behind,
                    Shape::rect_filled(track, 8., p.fg.gamma_multiply(0.06)),
                );
            }
            Face::Square => {
                painter.hline(rect.x_range(), rect.bottom() - 0.5, (1., p.border));
            }
            _ => {}
        }
    }
    fn paint_tab(
        &self,
        painter: &Painter,
        behind: ShapeIdx,
        rect: Rect,
        p: Palette,
        active: bool,
        hovered: bool,
    ) {
        if !active && !hovered {
            return;
        }
        let pill = rect.shrink2(vec2(0., (rect.height() * 0.12).round()));
        let quiet = hover_fill(p);
        let shape = match self.0.face {
            Face::Flat => {
                let line = Stroke::new(1., p.accent.gamma_multiply(0.45));
                let (fill, stroke) = match active {
                    true => (p.accent.gamma_multiply(0.16), line),
                    false => (quiet, Stroke::NONE),
                };
                egui::epaint::RectShape::new(pill, 6., fill, stroke, StrokeKind::Inside).into()
            }
            Face::Soft => {
                let knob = pill.shrink2(vec2(2., 1.));
                let fill =
                    p.bg.lerp_to_gamma(Color32::WHITE, if p.is_dark() { 0.16 } else { 1. });
                let fill = if active { fill.to_opaque() } else { quiet };
                let shade = Color32::from_black_alpha(if active { 45 } else { 0 });
                Shape::Vec(vec![
                    Shape::rect_filled(knob.translate(vec2(0., 1.)), 7., shade),
                    Shape::rect_filled(knob, 7., fill),
                ])
            }
            Face::Square => {
                let mut top = rect;
                top.max.y = top.min.y + 2.;
                let fill = if active {
                    p.bg.lerp_to_gamma(p.fg, 0.05)
                } else {
                    quiet
                };
                let line = if active {
                    p.accent
                } else {
                    Color32::TRANSPARENT
                };
                Shape::Vec(vec![
                    Shape::rect_filled(rect, 0., fill),
                    Shape::rect_filled(top, 0., line),
                ])
            }
            Face::Block => {
                let fill = if active { p.surface } else { p.panel };
                let mut light = pill;
                light.max.y = light.min.y + 2.;
                let mut dark = pill;
                dark.min.y = dark.max.y - 2.;
                Shape::Vec(vec![
                    Shape::rect_filled(pill, 0., fill.to_opaque()),
                    Shape::rect_filled(light, 0., fill.lerp_to_gamma(Color32::WHITE, 0.3)),
                    Shape::rect_filled(dark, 0., if active { p.accent } else { p.border }),
                ])
            }
            Face::Candy => {
                let fill = if active {
                    p.accent.gamma_multiply(0.34)
                } else {
                    quiet
                };
                let line = Stroke::new(if active { 1.5 } else { 0. }, p.accent);
                let radius = pill.height() / 2.;
                egui::epaint::RectShape::new(pill, radius, fill, line, StrokeKind::Inside).into()
            }
        };
        painter.set(behind, shape);
    }
    fn tab_text(&self, p: Palette, active: bool) -> Color32 {
        if active { p.fg } else { p.soft }
    }
    fn paint_marker(&self, painter: &Painter, rect: Rect, p: Palette, kind: Marker, hovered: bool) {
        let center = rect.center();
        if hovered {
            painter.rect_filled(
                Rect::from_center_size(center, vec2(16., 16.)),
                4.,
                hover_fill(p),
            );
        }
        let color = if hovered { p.fg } else { p.soft };
        let stroke = Stroke::new(1.2, color);
        match kind {
            Marker::Close => {
                for y in [-3., 3.] {
                    let d = vec2(3., y);
                    painter.line_segment([center - d, center + d], stroke);
                }
            }
            // What is open points down, and what is folded points right.
            Marker::Minus | Marker::Plus => {
                let turn = |x: f32, y: f32| {
                    if kind == Marker::Minus {
                        vec2(x, y)
                    } else {
                        vec2(y, -x)
                    }
                };
                let points = [turn(-3.5, -1.5), turn(0., 2.), turn(3.5, -1.5)];
                painter.add(Shape::line(points.map(|d| center + d).to_vec(), stroke));
            }
        }
    }
    /// An info glyph instead of bracketed `[?]` text.
    fn paint_info(&self, painter: &Painter, rect: Rect, p: Palette, hovered: bool) {
        let color = if hovered { p.accent } else { p.soft };
        let center = rect.center();
        painter.circle_stroke(center, 6.5, Stroke::new(1.2, color));
        painter.circle_filled(center + vec2(0., -3.), 1., color);
        painter.vline(
            center.x,
            center.y - 1.0..=center.y + 3.5,
            Stroke::new(1.4, color),
        );
    }
    /// Explorer row: rounded highlight, faint guides and a vector chevron.
    fn paint_tree_row(
        &self,
        painter: &Painter,
        rect: Rect,
        p: Palette,
        depth: usize,
        folder: Option<bool>,
        highlighted: bool,
    ) -> f32 {
        if highlighted {
            painter.rect_filled(
                rect.shrink2(vec2(4., 0.)),
                5.,
                p.accent.gamma_multiply(0.18),
            );
        }
        for level in 0..depth {
            let x = (rect.left() + 16. + level as f32 * 13.).round() + 0.5;
            painter.vline(x, rect.y_range(), (1., p.border.gamma_multiply(0.6)));
        }
        let indent = depth as f32 * 13.;
        if let Some(expanded) = folder {
            let c = rect.left_center() + vec2(indent + 16., 0.);
            let points = if expanded {
                vec![c + vec2(-3.5, -1.5), c + vec2(0., 2.), c + vec2(3.5, -1.5)]
            } else {
                vec![c + vec2(-1.5, -3.5), c + vec2(2., 0.), c + vec2(-1.5, 3.5)]
            };
            painter.add(Shape::line(points, Stroke::new(1.3, p.soft)));
        }
        indent + 34.
    }
    fn has_shell(&self) -> bool {
        true
    }
    fn tab_height(&self, c: &Config) -> f32 {
        let rows = if self.0.face == Face::Square {
            2.1
        } else {
            2.6
        };
        (c.ui_font_size * rows).round().max(26.)
    }
    fn status_fill(&self, p: Palette) -> Option<Color32> {
        let tint = if p.is_dark() { 0.42 } else { 0.24 };
        (self.0.face == Face::Square).then(|| p.frame.lerp_to_gamma(p.accent, tint).to_opaque())
    }
    fn window_controls(&self) -> &'static str {
        if self.0.face == Face::Soft {
            "mac"
        } else {
            "symbols"
        }
    }
    fn window_fill(&self, p: Palette) -> Color32 {
        p.frame
    }
    /// Recessed fields keep a crisp hairline that brightens on hover.
    fn field_stroke(&self, p: Palette) -> Option<(Stroke, Stroke)> {
        Some((
            Stroke::new(1., p.border),
            Stroke::new(1., p.border.lerp_to_gamma(p.fg, 0.35)),
        ))
    }
    fn setting_row_hover(&self, p: Palette) -> Option<Color32> {
        Some(p.fg.gamma_multiply(0.04))
    }
    fn pane_frame(&self, c: &Config, p: Palette) -> Option<PaneFrame> {
        // A translucent window keeps translucent panes.
        let alpha = c.window_opacity.clamp(0., 1.);
        let contrast = (c.panel_elevation * 2.).clamp(0., 1.);
        Some(PaneFrame {
            gap: self.0.gap,
            radius: match self.0.face {
                Face::Block => 0.,
                _ => f32::from(c.corner_radius.min(12)),
            },
            fill: p.bg.to_opaque().gamma_multiply(alpha),
            panel: p
                .bg
                .lerp_to_gamma(p.panel, contrast)
                .to_opaque()
                .gamma_multiply(alpha),
            stroke: match self.0.face {
                Face::Block => Stroke::new(2., p.bg.lerp_to_gamma(Color32::BLACK, 0.5)),
                Face::Candy => Stroke::new(1.5, p.accent.gamma_multiply(0.55)),
                _ => Stroke::new(1., p.border.gamma_multiply(0.7)),
            },
        })
    }
}

impl Graphic {
    /// O texto da barra de estado: apagado, ou cheio sobre a barra colorida.
    fn quiet(&self, p: Palette) -> Color32 {
        self.status_fill(p).map_or(p.soft, |_| p.fg)
    }
    /// A chave de ligar. `on` vai de 0 a 1 enquanto ela anda.
    fn paint_switch(&self, painter: &Painter, rect: Rect, on: f32, track: Color32, p: Palette) {
        let half = rect.height() / 2.;
        let x = egui::lerp(rect.left() + half..=rect.right() - half, on);
        let center = pos2(x, rect.center().y);
        let knob = if on > 0.5 {
            contrast(p.accent)
        } else {
            contrast(p.fg).lerp_to_gamma(p.fg, if p.is_dark() { 0.75 } else { 0. })
        };
        match self.0.face {
            Face::Flat => {
                painter.rect_filled(rect, half, track);
                painter.circle_filled(center, half - 2.5, knob);
            }
            Face::Soft => {
                painter.rect_filled(rect, half, track);
                painter.circle_filled(
                    center + vec2(0., 0.7),
                    half - 1.5,
                    Color32::from_black_alpha(50),
                );
                painter.circle_filled(center, half - 2., Color32::WHITE);
            }
            Face::Square => {
                painter.rect(
                    rect,
                    2.,
                    if on > 0.5 { track } else { p.bg },
                    (1., track),
                    StrokeKind::Inside,
                );
                if on > 0.5 {
                    checkmark(painter, rect.left_center() + vec2(-5., 0.), knob);
                }
            }
            Face::Block => {
                bevel(painter, rect, track.to_opaque(), true);
                let block = Rect::from_center_size(center, vec2(rect.height(), rect.height()));
                bevel(
                    painter,
                    block,
                    p.surface.lerp_to_gamma(p.fg, 0.4).to_opaque(),
                    false,
                );
            }
            Face::Candy => {
                candy(painter, rect, track);
                painter.add(Shape::convex_polygon(
                    star(center, half - 1.),
                    knob,
                    Stroke::NONE,
                ));
            }
        }
    }
}

#[test]
fn only_the_open_tab_is_a_pill() {
    let ctx = egui::Context::default();
    let c = Config {
        ui_style: MODERN.into(),
        ..Config::default()
    };
    let p = crate::theme::palette(&c);
    let mut open = Rect::NOTHING;
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        crate::ui::widgets::sync_style(ui.ctx(), &c);
        crate::ui::widgets::tab_bar(ui, p, |ui| {
            crate::ui::widgets::tab(ui, p, "intro.tex", false);
            open = crate::ui::widgets::tab(ui, p, "main.tex", true).rect;
            crate::ui::widgets::tab(ui, p, "refs.bib", false);
        });
    });
    output.textures_delta.clear();
    let outlined: Vec<_> = output
        .shapes
        .iter()
        .filter_map(|item| match &item.shape {
            Shape::Rect(rect) if rect.stroke.width > 0. => Some(rect.rect),
            _ => None,
        })
        .collect();
    assert_eq!(outlined.len(), 1);
    assert!(open.contains_rect(outlined[0]));
}

#[test]
fn panes_differ_from_the_frame_and_follow_the_opacity() {
    for (name, p) in crate::theme::all() {
        let c = Config {
            ui_style: MODERN.into(),
            theme: name.clone(),
            ..Config::default()
        };
        let frame = Graphic(&LOOKS[0]).pane_frame(&c, p).unwrap();
        assert_ne!(frame.fill, Graphic(&LOOKS[0]).window_fill(p), "{name}");
        assert_eq!(frame.fill.a(), 255);
        let clear = Config {
            window_opacity: 0.4,
            ..c
        };
        assert_eq!(
            Graphic(&LOOKS[0]).pane_frame(&clear, p).unwrap().panel.a(),
            102
        );
    }
}

#[test]
fn status_items_ellipsize_instead_of_overlapping() {
    let ctx = egui::Context::default();
    let c = Config {
        ui_style: MODERN.into(),
        ..Config::default()
    };
    let mut rects = Vec::new();
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        ui.allocate_ui(vec2(120., 22.), |ui| {
            ui.horizontal(|ui| {
                for text in ["LuaLaTeX + Biber (full build)", "Ln 92, Col 1"] {
                    rects.push(Graphic(&LOOKS[0]).badge(ui, &c, text).rect);
                }
            });
        });
    });
    output.textures_delta.clear();
    assert!(rects[0].width() <= 120.5, "{rects:?}");
    assert!(rects[1].left() >= rects[0].right() - 0.5, "{rects:?}");
    // The long label was cut with an ellipsis.
    assert!(output.shapes.iter().any(|s| matches!(
        &s.shape,
        egui::Shape::Text(t) if t.galley.elided
    )));
}
