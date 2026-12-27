//! Os estilos gráficos: painéis encostados, uma barra em cima, ícones dos
//! lados e uma linha de estado. São cinco, e um só código desenha todos.
//!
//! O de sempre segue o padrão de design do fea. As regras: o documento é o que
//! tem cor, a moldura é cinza neutro; azul é seleção e ação; o que se aperta é
//! pílula, o que se preenche ou alterna tem canto de 6; só uma ação cheia por
//! painel. As medidas saem de uma grade de 4 com a letra em 13: linha e campo
//! 28, barra 52, abas 40, ícone 18, e crescem com a letra (`unit`).
//!
//! `Look` é uma linha de tabela (fonte, raio, espaço, temas) e `Face` diz como
//! se pinta uma peça. Um estilo novo é uma linha em `LOOKS` e, se quiser peças
//! próprias, um caso em `Face`. Entram a paleta e o retângulo, saem formas do
//! egui. Os desenhos dos outros quatro são nossos: lembram um tipo de programa
//! sem copiar marca, ícone nem fonte de ninguém.
use super::{
    ButtonKind, IconStyle, MODERN, MODERN_SCHEMA, Marker, PaneFrame, RowLook, StyleParamSpec,
    UiStyle, blocks, table, unbracket,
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
    /// O padrão: sem relevo, pílulas, aba com um traço embaixo.
    Flat,
    /// Macio: peças claras com uma sombra fina, chave larga, abas num trilho.
    Soft,
    /// Reto e compacto: aba com um traço em cima, barra de estado colorida.
    Square,
    /// Blocos com luz em cima e sombra embaixo, sem nenhum canto redondo.
    Block,
    /// Brilhante e todo redondo.
    Candy,
    /// Abas curvas, campos preenchidos e caixas de seleção.
    Code,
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
pub static LOOKS: [Look; 6] = [
    Look { id: MODERN, name: "Modern", about: "Neutral gray and thin rules; color is reserved for meaning",
        themes: Some(["Graphite Dark", "Graphite Light"]), font: crate::ui::fonts::SCREEN, radius: 10, gap: 0., face: Face::Flat },
    Look { id: "orchard", name: "Orchard", about: "Soft surfaces and generous spacing",
        themes: Some(["Orchard Dark", "Orchard Light"]), font: crate::ui::fonts::SCREEN, radius: 12, gap: 8., face: Face::Soft },
    Look { id: "studio", name: "Studio", about: "Straight edges and compact spacing",
        themes: Some(["Studio Dark", "Studio Light"]), font: crate::ui::fonts::SCREEN, radius: 2, gap: 4., face: Face::Square },
    Look { id: "blocks", name: "Blocks", about: "Pixel lettering and beveled blocks",
        themes: Some(["Blocks Night", "Blocks Day"]), font: crate::ui::fonts::PIXEL, radius: 0, gap: 4., face: Face::Block },
    Look { id: "doll", name: "Doll", about: "Pink palette with rounded, glossy controls",
        themes: Some(["Doll Night", "Doll Day"]), font: crate::ui::fonts::ROUND, radius: 12, gap: 8., face: Face::Candy },
    Look { id: "code", name: "Code", about: "Curved tabs, compact menus and a project search bar",
        themes: Some(["Code Dark", "Code Light"]), font: crate::ui::fonts::SCREEN, radius: 6, gap: 4., face: Face::Code },
];

/// Os temas (escuro e claro) que acompanham a troca para o estilo `id`. Um tema
/// que a pessoa escolheu fora destes fica: `None`.
pub fn themes_for(id: &str, now: &str) -> Option<[&'static str; 2]> {
    let mut own = LOOKS.iter().filter_map(|look| look.themes);
    let is_from_a_style = own.any(|themes| themes.contains(&now));
    let themes = look(id).map_or(LOOKS[0].themes, |look| look.themes);
    themes.filter(|_| is_from_a_style)
}

pub fn look(id: &str) -> Option<&'static Look> {
    LOOKS.iter().find(|look| look.id == id)
}

pub struct Graphic(pub &'static Look);

/// As medidas do padrão valem para a letra de 13 e crescem com ela.
pub fn unit(c: &Config, at_13: f32) -> f32 {
    (at_13 * c.ui_font_size / 13.).round()
}

/// Luz em cima e à esquerda, sombra embaixo e à direita: a peça parece alta,
/// ou funda quando `is_sunken`. São dois pontos, para se ver que é pixel.
pub(crate) fn bevel(painter: &Painter, rect: Rect, fill: Color32, is_sunken: bool) {
    painter.rect_filled(rect, 0., blocks::INK);
    let rect = rect.shrink(1.);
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
        let long = if i.is_multiple_of(2) {
            radius
        } else {
            radius * 0.52
        };
        let angle = std::f32::consts::PI * (i as f32 / 5. - 0.5);
        center + long * vec2(angle.cos(), angle.sin())
    };
    (0..10).map(point).collect()
}

/// A borda inferior se abre em dois arcos tangentes ao chão da aba.
/// Cada faixa é convexa, inclusive nas curvas côncavas do contorno inteiro.
fn joined_tab(rect: Rect, fill: Color32) -> Shape {
    let r = (rect.height() * 0.23).min(rect.width() / 4.);
    let top = egui::CornerRadius {
        nw: r as u8,
        ne: r as u8,
        ..Default::default()
    };
    let mut mesh = egui::Mesh::default();
    for (edge, side) in [(rect.left_bottom(), -1.), (rect.right_bottom(), 1.)] {
        let start = mesh.vertices.len() as u32;
        mesh.colored_vertex(edge, fill);
        for i in 0..=8 {
            let (sin, cos) = (std::f32::consts::FRAC_PI_2 * i as f32 / 8.).sin_cos();
            mesh.colored_vertex(edge + vec2(side * (1. - cos), sin - 1.) * r, fill);
            if i > 0 {
                mesh.add_triangle(start, start + i, start + i + 1);
            }
        }
    }
    Shape::Vec(vec![Shape::rect_filled(rect, top, fill), Shape::mesh(mesh)])
}

/// Preto ou branco, o que se ler melhor sobre `fill`.
fn contrast(fill: Color32) -> Color32 {
    let [r, g, b, _] = fill.to_array();
    let luma = 0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32;
    if luma > 150. {
        Color32::from_gray(20)
    } else {
        Color32::WHITE
    }
}

/// O que está sob o mouse, e o que está ligado ou aberto.
pub fn hover_fill(p: Palette) -> Color32 {
    p.fg.gamma_multiply(0.07)
}
pub fn press_fill(p: Palette) -> Color32 {
    p.fg.gamma_multiply(0.12)
}

fn shadow(blur: u8, alpha: u8) -> egui::Shadow {
    egui::Shadow {
        offset: [0, 6],
        blur,
        spread: 0,
        color: Color32::from_black_alpha(alpha),
    }
}

/// A marca de um item escolhido, na coluna que começa em `left`.
fn checkmark(painter: &Painter, left: Pos2, color: Color32) {
    let place = Rect::from_center_size(left + vec2(16., 0.), vec2(16., 16.));
    crate::ui::icons::paint(painter, place, "check", 16., color);
}

/// Um item clicável da linha de estado, sem borda e com realce sob o ponteiro.
fn status_item(ui: &mut Ui, c: &Config, text: &str, color: Color32) -> Response {
    let p = crate::theme::palette(c);
    let font = egui::TextStyle::Small.resolve(ui.style());
    // Em uma barra estreita, o nome é cortado com reticências em vez de invadir os
    // vizinhos.
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width((ui.available_width() - 14.).max(0.));
    let galley = ui.painter().layout_job(job);
    let height = ui.available_height().max(galley.size().y + 4.);
    let width = (galley.size().x + 14.).min(ui.available_width().max(0.));
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    if response.hovered() {
        ui.painter()
            .rect_filled(rect.shrink2(vec2(0., 2.)), 6., hover_fill(p));
    }
    ui.painter()
        .galley(rect.center() - galley.size() * 0.5, galley, color);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, text));
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

impl UiStyle for Graphic {
    fn blocks(&self) -> bool {
        self.0.face == Face::Block
    }
    fn code(&self) -> bool {
        self.0.face == Face::Code
    }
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
            // Fixo: divisores finos, painéis até a borda e ícones desenhados.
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
            Face::Code => c.corner_radius.min(3),
            Face::Flat | Face::Square => c.corner_radius.min(6),
        }
    }
    fn visuals(&self, style: &mut egui::Style, p: Palette, c: &Config) {
        let radius = egui::CornerRadius::same(self.button_radius(c));
        style.spacing.interact_size.y = self.row_height(c);
        style.spacing.button_padding = vec2(10., 4.);
        style.spacing.menu_margin = egui::Margin::same(6);
        let v = &mut style.visuals;
        v.window_corner_radius = egui::CornerRadius::same(c.corner_radius.min(12));
        v.menu_corner_radius = v.window_corner_radius;
        v.window_shadow = shadow(40, 110);
        v.popup_shadow = shadow(24, 110);
        v.window_stroke = Stroke::new(1., p.strong);
        v.panel_fill = Color32::TRANSPARENT;
        v.window_fill = p.surface.to_opaque();
        v.extreme_bg_color = p.bg.to_opaque();
        v.slider_trailing_fill = true;
        v.weak_text_color = Some(p.soft);
        for w in [
            &mut v.widgets.noninteractive,
            &mut v.widgets.inactive,
            &mut v.widgets.hovered,
            &mut v.widgets.open,
            &mut v.widgets.active,
        ] {
            w.corner_radius = radius;
            w.bg_stroke = Stroke::NONE;
            w.expansion = 0.;
        }
        // O campo é um poço com contorno; quem tem o foco ganha o anel azul.
        v.widgets.inactive.weak_bg_fill = p.bg.to_opaque();
        v.widgets.inactive.bg_fill = p.strong;
        v.widgets.inactive.fg_stroke.color = p.fg;
        v.widgets.hovered.weak_bg_fill = p.bg.lerp_to_gamma(p.fg, 0.04).to_opaque();
        v.widgets.hovered.bg_fill = p.fg;
        v.widgets.open.weak_bg_fill = v.widgets.hovered.weak_bg_fill;
        v.widgets.inactive.bg_stroke = Stroke::new(1., p.strong);
        v.widgets.hovered.bg_stroke = Stroke::new(1., p.muted);
        v.widgets.active.bg_fill = p.hot;
        v.widgets.active.bg_stroke = Stroke::new(2., p.hot);
        v.selection.stroke = Stroke::new(2., p.hot);
        if self.blocks() {
            style.spacing.menu_margin = egui::Margin::same(4);
            style.spacing.button_padding = vec2(6., 3.);
            v.window_corner_radius = egui::CornerRadius::ZERO;
            v.menu_corner_radius = egui::CornerRadius::ZERO;
            v.window_stroke = Stroke::new(2., blocks::IRON);
            v.window_shadow = egui::Shadow {
                offset: [3, 4],
                blur: 0,
                spread: 1,
                color: Color32::from_black_alpha(150),
            };
            v.popup_shadow = v.window_shadow;
            v.widgets.hovered.weak_bg_fill = if p.is_dark() {
                blocks::GREEN
            } else {
                p.selection
            };
            v.widgets.inactive.bg_stroke = Stroke::new(1., p.strong);
        }
        if self.code() {
            style.spacing.button_padding = vec2(7., 2.);
            style.spacing.menu_margin = egui::Margin::same(3);
            v.extreme_bg_color = p.raised;
            v.widgets.inactive.weak_bg_fill = p.raised;
            v.widgets.inactive.bg_stroke = Stroke::NONE;
            v.widgets.active.bg_stroke = Stroke::new(1., p.hot);
            v.window_shadow = shadow(20, 95);
            v.popup_shadow = shadow(12, 100);
        }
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
        let primary = kind == ButtonKind::Primary;
        let tint = |base: Color32, color, amount| {
            base.lerp_to_gamma(color, if hovered { amount } else { 0. })
        };
        match self.0.face {
            Face::Block => {
                let base = if primary {
                    blocks::GREEN
                } else if selected {
                    p.selection
                } else if p.is_dark() {
                    blocks::IRON
                } else {
                    blocks::SILVER
                };
                let fill = tint(base, Color32::WHITE, 0.14);
                return bevel(painter, rect, fill.to_opaque(), selected);
            }
            Face::Candy if !is_flat || selected => {
                let alpha = if primary || selected { 1. } else { 0.28 };
                return candy(
                    painter,
                    rect,
                    tint(p.accent.gamma_multiply(alpha), p.fg, 0.12),
                );
            }
            Face::Soft if kind == ButtonKind::Secondary => {
                // Uma peça clara pousada na janela.
                let white = if p.is_dark() { 0.14 } else { 1. };
                let base = p.bg.lerp_to_gamma(Color32::WHITE, white);
                let fill = if selected {
                    p.accent
                } else {
                    tint(base, p.fg, 0.05).to_opaque()
                };
                let shade = Color32::from_black_alpha(40);
                painter.rect_filled(rect.translate(vec2(0., 1.)), radius, shade);
                painter.rect_filled(rect, radius, fill);
                return;
            }
            _ => {}
        }
        let fill = match kind {
            ButtonKind::Primary => tint(p.accent, p.hot, 0.6),
            _ if selected && self.code() => p.selection,
            ButtonKind::Secondary if self.code() && hovered => p.strong,
            ButtonKind::Secondary if self.code() => p.raised,
            _ if selected => press_fill(p),
            _ if hovered => hover_fill(p),
            _ => Color32::TRANSPARENT,
        };
        // O que se aperta e tem nome é pílula; o ícone sozinho tem canto de 6.
        let is_pill = self.0.face == Face::Flat && !is_flat && radius > 0;
        let radius = if is_pill {
            rect.height() / 2.
        } else {
            f32::from(radius)
        };
        painter.rect_filled(rect, radius, fill);
        if kind == ButtonKind::Secondary && !self.code() {
            let color = if selected { p.soft } else { p.strong };
            painter.rect_stroke(rect, radius, (1., color), StrokeKind::Inside);
        }
    }
    fn button_margin(&self) -> f32 {
        26.
    }
    fn button_text(&self, p: Palette, kind: ButtonKind) -> Color32 {
        match kind {
            ButtonKind::Primary if self.blocks() => Color32::WHITE,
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
    /// O nome à esquerda e a chave na borda direita; em uma linha com outras
    /// coisas não há borda, e a chave vem antes do nome.
    fn toggle(&self, ui: &mut Ui, p: Palette, label: &str, value: bool) -> bool {
        let size = match self.0.face {
            Face::Soft => vec2(32., 19.),
            Face::Block => vec2(34., 18.),
            Face::Square | Face::Code => vec2(16., 16.),
            _ => vec2(28., 16.),
        };
        let font = egui::TextStyle::Body.resolve(ui.style());
        let is_inline = self.code() || ui.layout().is_horizontal();
        let room = ui.available_width();
        let widest = (room - size.x - 10.).max(20.);
        let text = ui.painter().layout(label.to_owned(), font, p.fg, widest);
        let height = text.size().y.max(size.y).max(ui.spacing().interact_size.y);
        let content = text.size().x + size.x + 10.;
        let width = if is_inline { content } else { room };
        let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
        let on = if self.blocks() {
            f32::from(value)
        } else {
            ui.ctx().animate_bool(response.id, value)
        };
        let (left, x) = if is_inline {
            (rect.left(), rect.left() + size.x + 10.)
        } else {
            (rect.right() - size.x, rect.left())
        };
        let place = Rect::from_min_size(pos2(left, rect.center().y - size.y / 2.), size);
        self.paint_switch(ui.painter(), place, on, p);
        let at = pos2(x, rect.center().y - text.size().y / 2.);
        ui.painter().galley(at, text, p.fg);
        if response.has_focus() {
            let ring = Stroke::new(1.5, p.hot);
            ui.painter().rect_stroke(
                place.expand(2.),
                size.y / 2. + 2.,
                ring,
                StrokeKind::Outside,
            );
        }
        response.widget_info(|| {
            let is_enabled = ui.is_enabled();
            egui::WidgetInfo::selected(egui::WidgetType::Checkbox, is_enabled, value, label)
        });
        response.clicked()
    }
    /// Um nome pequeno e apagado, e embaixo dele os controles, sem recuo.
    fn section(&self, ui: &mut Ui, c: &Config, title: &str, body: &mut dyn FnMut(&mut Ui)) {
        let p = crate::theme::palette(c);
        ui.add_space(if self.blocks() { 8. } else { 14. });
        let font = crate::ui::fonts::medium(ui.ctx(), c.ui_font_size * 12. / 13.);
        ui.label(
            egui::RichText::new(title)
                .font(font)
                .color(if self.blocks() {
                    ui.visuals().weak_text_color()
                } else {
                    p.muted
                }),
        );
        ui.add_space(6.);
        ui.scope(|ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 8.;
            body(ui);
        });
        ui.add_space(6.);
    }
    fn modal_frame(&self, style: &egui::Style, p: Palette) -> egui::Frame {
        if self.blocks() {
            return egui::Frame::popup(style)
                .inner_margin(12)
                .fill(p.panel.to_opaque())
                .stroke(Stroke::new(3., blocks::IRON))
                .shadow(style.visuals.window_shadow);
        }
        egui::Frame::popup(style)
            .fill(if self.code() { p.bg } else { p.panel }.to_opaque())
            .inner_margin(if self.code() { 12 } else { 20 })
            .stroke(Stroke::new(1., p.strong))
            .corner_radius(style.visuals.window_corner_radius)
            .shadow(style.visuals.window_shadow)
    }
    /// Igual aos menus da barra (a moldura de menu do egui, feita por `visuals`).
    fn popup_frame(&self, style: &egui::Style, _: Palette) -> egui::Frame {
        let frame = egui::Frame::menu(style);
        if self.blocks() {
            frame
                .fill(blocks::SILVER)
                .stroke((2., blocks::INK))
                .corner_radius(0)
                .inner_margin(6)
        } else {
            frame
        }
    }
    fn row_height(&self, c: &Config) -> f32 {
        unit(c, if self.code() { 21. } else { 28. }).max(20.)
    }
    fn row_look(&self, p: Palette, _: bool, _: bool, _: Option<Option<bool>>) -> RowLook {
        RowLook {
            text: if self.blocks() { Color32::WHITE } else { p.fg },
            inset: 30.,
            mark: "",
            mark_color: p.accent,
            column: "",
        }
    }
    /// Uma linha arredondada sob o ponteiro, com uma coluna de marca para o item ativo.
    fn paint_row(
        &self,
        painter: &Painter,
        rect: Rect,
        p: Palette,
        highlighted: bool,
        selected: bool,
        check: Option<Option<bool>>,
    ) {
        if self.blocks() && !highlighted {
            bevel(painter, rect, blocks::IRON, false);
        }
        if highlighted {
            match self.0.face {
                Face::Block => bevel(painter, rect, blocks::GREEN, false),
                Face::Square | Face::Code => {
                    painter.rect_filled(rect, 0., p.selection);
                }
                Face::Candy => {
                    painter.rect_filled(rect, rect.height() / 2., p.selection);
                }
                _ => {
                    painter.rect_filled(rect, 6., press_fill(p));
                }
            }
        }
        let at = |x: f32, y: f32| rect.left_center() + vec2(x, y);
        if self.blocks() && (selected || check == Some(Some(true))) {
            let place = Rect::from_center_size(at(16., 0.), vec2(18., 18.));
            blocks::item(painter, place, "check", 18., Color32::WHITE);
            return;
        }
        match check {
            Some(Some(true)) => checkmark(painter, at(0., 0.), p.fg),
            Some(None) => {
                painter.circle_filled(at(16., 0.), 2.5, p.fg);
            }
            _ if selected => checkmark(painter, at(0., 0.), p.fg),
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
        if self.blocks() {
            IconStyle::Pixel
        } else if self.code() {
            IconStyle::Tinted
        } else {
            IconStyle::Vector
        }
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
    /// O fio sob as abas, ou o trilho rebaixado do estilo macio.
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
            Face::Block => {
                painter.set(behind, blocks::wood(painter, rect, !p.is_dark()));
            }
            Face::Code => {
                painter.set(
                    behind,
                    Shape::rect_filled(rect, 0., p.panel.lerp_to_gamma(p.frame, 0.5)),
                );
            }
            Face::Soft => {
                let track = rect.shrink2(vec2(0., (rect.height() * 0.1).round()));
                painter.set(
                    behind,
                    Shape::rect_filled(track, 8., p.fg.gamma_multiply(0.06)),
                );
            }
            Face::Square | Face::Flat => {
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
        if !active && !hovered && !self.blocks() {
            return;
        }
        let pill = rect.shrink2(vec2(0., (rect.height() * 0.12).round()));
        let quiet = hover_fill(p);
        let highlighted = |fill| if active { fill } else { quiet };
        let shape = match self.0.face {
            Face::Code if active => joined_tab(rect, p.bg),
            Face::Code => Shape::rect_filled(rect.shrink(2.), 4., quiet),
            // O traço embaixo da aba aberta é da cor do texto: azul é seleção.
            Face::Flat => {
                let mut line = rect.shrink2(vec2(8., 0.));
                line.min.y = line.max.y - 2.;
                let color = if active { p.fg } else { Color32::TRANSPARENT };
                Shape::rect_filled(line, 0., color)
            }
            Face::Soft => {
                let knob = pill.shrink2(vec2(2., 1.));
                let fill =
                    p.bg.lerp_to_gamma(Color32::WHITE, if p.is_dark() { 0.16 } else { 1. });
                let fill = highlighted(fill.to_opaque());
                let shade = Color32::from_black_alpha(if active { 45 } else { 0 });
                Shape::Vec(vec![
                    Shape::rect_filled(knob.translate(vec2(0., 1.)), 7., shade),
                    Shape::rect_filled(knob, 7., fill),
                ])
            }
            Face::Square => {
                let top = rect.with_max_y(rect.top() + 2.);
                let fill = highlighted(p.bg.lerp_to_gamma(p.fg, 0.05));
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
                let r = pill.shrink(1.);
                Shape::Vec(vec![
                    blocks::wood(painter, r, !p.is_dark()),
                    Shape::rect_filled(
                        r,
                        0.,
                        if active || hovered {
                            Color32::from_white_alpha(26)
                        } else {
                            Color32::from_black_alpha(48)
                        },
                    ),
                    Shape::rect_stroke(r, 0., (1., blocks::INK), StrokeKind::Inside),
                    Shape::rect_filled(
                        r.shrink(1.).with_max_y(r.top() + 3.),
                        0.,
                        if active {
                            p.fg
                        } else {
                            Color32::from_white_alpha(45)
                        },
                    ),
                ])
            }
            Face::Candy => {
                let fill = highlighted(p.accent.gamma_multiply(0.34));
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
            // O que está aberto aponta para baixo, e o que está dobrado, para a
            // direita.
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
    /// Um símbolo de informação em vez do texto `[?]`.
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
    /// Linha da árvore: realce arredondado, guias fracas e uma seta desenhada.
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
            let row = rect.shrink2(vec2(6., 0.));
            if self.blocks() {
                bevel(
                    painter,
                    row,
                    if p.is_dark() {
                        blocks::GREEN
                    } else {
                        p.selection
                    },
                    false,
                );
            } else if self.code() {
                painter.rect_filled(row, 3., press_fill(p));
            } else {
                painter.rect_filled(row, 6., p.accent.gamma_multiply(0.24));
            }
        }
        for level in 0..depth {
            let x = (rect.left() + 16. + level as f32 * 13.).round() + 0.5;
            painter.vline(x, rect.y_range(), (1., p.border.gamma_multiply(0.6)));
        }
        let indent = depth as f32 * 13.;
        if let Some(is_open) = folder {
            let center = rect.left_center() + vec2(indent + 18., 0.);
            let place = Rect::from_center_size(center, vec2(16., 16.));
            let arrow = if is_open { "down" } else { "right" };
            crate::ui::icons::paint(painter, place, arrow, 16., p.muted);
        }
        indent + 34.
    }
    fn has_shell(&self) -> bool {
        true
    }
    fn tab_height(&self, c: &Config) -> f32 {
        let height = match self.0.face {
            Face::Code => 28.,
            Face::Square | Face::Block => 32.,
            _ => 40.,
        };
        unit(c, height).max(26.)
    }
    fn status_fill(&self, p: Palette) -> Option<Color32> {
        if self.code() {
            return Some(p.accent.to_opaque());
        }
        let tint = if p.is_dark() { 0.42 } else { 0.24 };
        (self.0.face == Face::Square).then(|| p.frame.lerp_to_gamma(p.accent, tint).to_opaque())
    }
    fn has_rules(&self) -> bool {
        matches!(self.0.face, Face::Flat | Face::Square)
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
    fn setting_row_hover(&self, p: Palette) -> Option<Color32> {
        Some(p.fg.gamma_multiply(0.04))
    }
    fn pane_frame(&self, c: &Config, p: Palette) -> Option<PaneFrame> {
        // Uma janela translúcida mantém os painéis translúcidos.
        let alpha = c.window_opacity.clamp(0., 1.);
        let contrast = (c.panel_elevation * 2.).clamp(0., 1.);
        Some(PaneFrame {
            gap: self.0.gap,
            radius: match self.0.face {
                _ if self.0.gap == 0. => 0.,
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
                // Encostados: quem separa os painéis é a divisa entre eles.
                _ if self.0.gap == 0. => Stroke::NONE,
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
        match self.0.face {
            Face::Block => p.fg,
            Face::Code => contrast(p.accent),
            Face::Square => p.fg,
            _ => p.soft,
        }
    }
    /// A chave de ligar. `on` vai de 0 a 1 enquanto ela anda. Desligada é só
    /// contorno, com o botão miúdo; ligada é cheia, com o botão grande.
    fn paint_switch(&self, painter: &Painter, rect: Rect, on: f32, p: Palette) {
        let half = rect.height() / 2.;
        let x = egui::lerp(rect.left() + half..=rect.right() - half, on);
        let center = pos2(x, rect.center().y);
        let is_on = on > 0.5;
        let knob = if is_on { contrast(p.accent) } else { p.soft };
        let track = if is_on { p.accent } else { p.raised };
        match self.0.face {
            Face::Flat => {
                painter.rect_filled(rect, half, p.accent.gamma_multiply(on));
                let line = p.muted.gamma_multiply(1. - on);
                painter.rect_stroke(rect, half, (1., line), StrokeKind::Inside);
                painter.circle_filled(
                    center,
                    4. + 1.6 * on,
                    p.soft.lerp_to_gamma(contrast(p.accent), on),
                );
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
            Face::Square | Face::Code => {
                let (fill, line, ink) = match self.0.face {
                    Face::Code => (p.raised, p.muted, p.fg),
                    _ if is_on => (track, track, knob),
                    _ => (p.bg, track, knob),
                };
                painter.rect(rect, 2., fill, (1., line), StrokeKind::Inside);
                if is_on {
                    checkmark(painter, rect.left_center() + vec2(-8., 0.), ink);
                }
            }
            Face::Block => {
                bevel(
                    painter,
                    rect.shrink2(vec2(0., 1.)),
                    if is_on { blocks::GREEN } else { blocks::IRON },
                    true,
                );
                let block = Rect::from_center_size(center, vec2(rect.height(), rect.height()));
                bevel(
                    painter,
                    block,
                    if is_on {
                        Color32::from_rgb(93, 211, 70)
                    } else {
                        blocks::SILVER
                    },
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
fn code_tabs_meet_the_editor_on_both_sides() {
    let rect = Rect::from_min_size(pos2(20., 10.), vec2(120., 28.));
    let Shape::Vec(parts) = joined_tab(rect, Color32::WHITE) else {
        panic!()
    };
    let Shape::Mesh(base) = &parts[1] else {
        panic!()
    };
    assert!(base.is_valid());
    for side in [rect.left(), rect.right()] {
        assert!(
            base.vertices
                .iter()
                .any(|v| v.pos == pos2(side, rect.bottom()))
        );
    }
    assert!(base.vertices.iter().any(|v| v.pos.x < rect.left()));
    assert!(base.vertices.iter().any(|v| v.pos.x > rect.right()));
    assert!(base.vertices.iter().all(|v| v.pos.y <= rect.bottom()));
}

#[test]
fn only_the_open_tab_is_underlined() {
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
    let lines: Vec<_> = output
        .shapes
        .iter()
        .filter_map(|item| match &item.shape {
            Shape::Rect(rect) if rect.fill == p.fg => Some(rect.rect),
            _ => None,
        })
        .collect();
    assert_eq!(lines.len(), 1);
    assert!(open.contains_rect(lines[0]) && lines[0].height() == 2.);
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
    // O nome longo foi cortado com reticências.
    assert!(output.shapes.iter().any(|s| matches!(
        &s.shape,
        egui::Shape::Text(t) if t.galley.elided
    )));
}
