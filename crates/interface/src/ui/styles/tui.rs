//! A cara de um terminal, inspirada no Neovim (lazy.nvim, telescope, which-key,
//! lualine, bufferline, neo-tree): uma só altura de linha em tudo, `theme.bg` em toda
//! barra, painel e janela, caixas retas de 1 px, a linha escolhida em vídeo reverso,
//! indicadores `[x]` e `[ ]` em texto, um bloco sólido para o modo e nenhuma sombra.
use super::{
    ButtonKind, IconStyle, Marker, RowLook, StyleParamSpec, TUI_SCHEMA, UiStyle, outline, table,
};
use crate::{config::Config, theme::Palette};
use egui::{
    Align2, Color32, FontId, Painter, Rect, Response, RichText, Sense, Shape, Stroke, Ui,
    layers::ShapeIdx, vec2,
};
use toml::Value;

pub struct Tui;

/// Escreve ` título ` sobre a borda de cima de `rect`, como em uma janela do Neovim.
fn border_title(painter: &Painter, rect: Rect, p: Palette, title: &str, font: FontId) {
    if title.is_empty() {
        return;
    }
    let galley = painter.layout_no_wrap(format!(" {title} "), font, p.accent);
    let pos = rect.left_top() + vec2(10., -galley.size().y * 0.5);
    painter.rect_filled(Rect::from_min_size(pos, galley.size()), 0., p.bg);
    painter.galley(pos, galley, p.accent);
}

impl UiStyle for Tui {
    fn schema(&self) -> &'static [StyleParamSpec] {
        TUI_SCHEMA
    }
    fn defaults(&self) -> toml::Table {
        table(&[
            ("border_width", Value::Float(1.)),
            ("workspace_padding", Value::Float(10.)),
            ("padding_border", Value::Boolean(true)),
            ("toolbar_buttons", Value::String("ascii".into())),
            ("tab_sizing", Value::String("fit_text".into())),
            ("tab_width_ch", Value::Integer(18)),
            // Fixo: um terminal não tem cantos redondos, botões de janela à vista nem
            // elevação.
            ("corner_radius", Value::Integer(0)),
            ("pin_window_controls", Value::Boolean(false)),
            ("window_controls_side", Value::String("right".into())),
            ("panel_elevation", Value::Float(0.)),
        ])
    }
    fn button_radius(&self, _: &Config) -> u8 {
        0
    }
    fn visuals(&self, style: &mut egui::Style, p: Palette, c: &Config) {
        // Uma linha da grade para cada controle, com o texto no meio dela.
        let row = self.row_height(c);
        style.spacing.interact_size.y = row;
        style.spacing.button_padding.y = 1.;
        style.spacing.menu_margin = egui::Margin::symmetric(1, 2);
        let v = &mut style.visuals;
        // As janelas usam o fundo do editor, e não uma caixa mais clara.
        v.window_fill = p.bg.to_opaque();
        v.panel_fill = Color32::TRANSPARENT;
        v.extreme_bg_color = p.bg;
        // O visual do egui persiste ao trocar de estilo: desfaz o que o Modern pôs.
        v.weak_text_color = None;
        v.slider_trailing_fill = false;
        v.window_corner_radius = egui::CornerRadius::ZERO;
        v.menu_corner_radius = egui::CornerRadius::ZERO;
        v.window_shadow = egui::Shadow::NONE;
        v.popup_shadow = egui::Shadow::NONE;
        v.window_stroke = Stroke::new(1., p.border);
        for w in [
            &mut v.widgets.noninteractive,
            &mut v.widgets.inactive,
            &mut v.widgets.hovered,
            &mut v.widgets.active,
            &mut v.widgets.open,
        ] {
            w.corner_radius = egui::CornerRadius::ZERO;
            w.expansion = 0.;
        }
        // Vídeo reverso para o título do menu aberto, como uma entrada escolhida.
        v.widgets.open.weak_bg_fill = p.accent;
        v.widgets.open.fg_stroke.color = p.bg;
    }
    fn paint_button(
        &self,
        painter: &Painter,
        rect: Rect,
        p: Palette,
        _: &Config,
        kind: ButtonKind,
        hovered: bool,
        selected: bool,
    ) {
        if hovered {
            painter.rect_filled(rect, 0, p.accent.gamma_multiply(0.25));
        }
        if selected {
            painter.rect_filled(rect.shrink(1.), 0, p.accent.gamma_multiply(0.2));
        }
        let edge = if kind == ButtonKind::Primary {
            p.accent
        } else {
            p.border
        };
        outline(painter, rect, 0, edge);
    }
    fn button_label(&self, label: &str) -> String {
        if label.starts_with('[') {
            label.to_owned()
        } else {
            format!("[{label}]")
        }
    }
    fn badge(&self, ui: &mut Ui, c: &Config, text: &str) -> Response {
        let label = RichText::new(text)
            .font(FontId::monospace(c.ui_font_size))
            .strong()
            .color(crate::theme::palette(c).accent);
        ui.add(
            egui::Label::new(label)
                .extend()
                .selectable(false)
                .sense(Sense::click()),
        )
        .on_hover_cursor(egui::CursorIcon::PointingHand)
    }
    /// O trecho do modo: um retângulo sólido na cor de destaque, com o modo em
    /// maiúsculas.
    fn mode_block(&self, ui: &mut Ui, c: &Config, text: &str) -> Response {
        let p = crate::theme::palette(c);
        let font = FontId::monospace(c.ui_font_size);
        let galley = ui.painter().layout_no_wrap(text.to_uppercase(), font, p.bg);
        let height = ui.available_height().max(galley.size().y + 4.);
        let (rect, response) =
            ui.allocate_exact_size(vec2(galley.size().x + 16., height), Sense::click());
        let fill = if response.hovered() {
            p.accent.gamma_multiply(0.85)
        } else {
            p.accent
        };
        ui.painter().rect_filled(rect, 0., fill);
        ui.painter()
            .galley(rect.center() - galley.size() * 0.5, galley, p.bg);
        response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, text));
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    }
    fn status_divider(&self, ui: &mut Ui, p: Palette) {
        let height = ui.available_height();
        let (rect, _) = ui.allocate_exact_size(vec2(1., height), Sense::hover());
        ui.painter()
            .vline(rect.center().x, rect.y_range(), (1., p.border));
    }
    fn toggle(&self, ui: &mut Ui, p: Palette, label: &str, value: bool) -> bool {
        let mark = if value { "[x]" } else { "[ ]" };
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.;
            let mark = ui.add(
                egui::Label::new(RichText::new(mark).monospace().color(p.accent))
                    .selectable(false)
                    .sense(Sense::click()),
            );
            let text = ui.add(
                egui::Label::new(label)
                    .selectable(false)
                    .sense(Sense::click()),
            );
            mark.widget_info(|| {
                egui::WidgetInfo::selected(egui::WidgetType::Checkbox, true, value, label)
            });
            mark.clicked() || text.clicked()
        })
        .inner
    }
    fn section(&self, ui: &mut Ui, c: &Config, title: &str, body: &mut dyn FnMut(&mut Ui)) {
        let p = crate::theme::palette(c);
        ui.add_space(10.);
        let frame = egui::Frame::new()
            .fill(p.bg.to_opaque())
            .stroke((1., p.border))
            .inner_margin(egui::Margin {
                left: 10,
                right: 10,
                top: 12,
                bottom: 8,
            })
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                body(ui);
            });
        let font = egui::TextStyle::Body.resolve(ui.style());
        border_title(ui.painter(), frame.response.rect, p, title, font);
    }
    fn modal_frame(&self, style: &egui::Style, p: Palette) -> egui::Frame {
        egui::Frame::popup(style)
            .fill(style.visuals.window_fill)
            .stroke((1., p.border))
            .inner_margin(10)
            .corner_radius(0)
            .shadow(egui::Shadow::NONE)
    }
    /// Os menus da barra usam esta mesma moldura (a de menu do egui, feita por
    /// `visuals`), e toda janela do estilo é igual.
    fn popup_frame(&self, style: &egui::Style, _: Palette) -> egui::Frame {
        egui::Frame::menu(style)
    }
    fn row_height(&self, c: &Config) -> f32 {
        (c.ui_font_size * 1.6).round().max(16.)
    }
    /// Linha de menu: uma coluna fixa para o indicador (`[x]`, `[ ]`, `*`) mantém os
    /// nomes alinhados às células; a linha do cursor é uma barra em vídeo reverso.
    fn row_look(
        &self,
        p: Palette,
        highlighted: bool,
        selected: bool,
        check: Option<Option<bool>>,
    ) -> RowLook {
        let text = if highlighted {
            p.bg
        } else if selected {
            p.accent
        } else {
            p.fg
        };
        RowLook {
            text,
            inset: 6.,
            mark: match check {
                Some(Some(true)) => "[x]",
                Some(Some(false)) => "[ ]",
                Some(None) => "[~]",
                None if selected => " * ",
                None => "",
            },
            mark_color: if highlighted { p.bg } else { p.accent },
            column: "[x] ",
        }
    }
    fn paint_row(
        &self,
        painter: &Painter,
        rect: Rect,
        p: Palette,
        highlighted: bool,
        _: bool,
        _: Option<Option<bool>>,
    ) {
        if highlighted {
            painter.rect_filled(rect, 0., p.accent);
        }
    }
    fn icon_style(&self) -> IconStyle {
        IconStyle::Ascii
    }
    fn default_ui_font(&self) -> (&'static str, egui::FontFamily) {
        ("Iosevka", egui::FontFamily::Monospace)
    }
    fn terminal_labels(&self) -> bool {
        true
    }
    fn window_controls(&self) -> &'static str {
        "dots"
    }
    /// As abas: uma barra transparente (`theme.bg` aparece) sobre um fio que cruza a
    /// largura toda.
    fn paint_tab_track(
        &self,
        painter: &Painter,
        _: ShapeIdx,
        rect: Rect,
        p: Palette,
        _: Option<Rect>,
        _: u8,
    ) {
        painter.hline(rect.x_range(), rect.bottom() - 0.5, (1., p.border));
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
        // O ponteiro só tinge; bordas, texto e tamanho nunca mudam.
        let fill = if hovered {
            p.fg.gamma_multiply(0.07)
        } else {
            Color32::TRANSPARENT
        };
        painter.set(behind, Shape::rect_filled(rect, 0., fill));
        if active {
            // bufferline's indicator, drawn as a top line.
            painter.hline(rect.x_range(), rect.top() + 1., (2., p.accent));
        }
        // O divisor `│` depois de cada aba.
        painter.vline(rect.right() + 1.5, rect.y_range(), (1., p.border));
    }
    fn paint_marker(&self, painter: &Painter, rect: Rect, p: Palette, kind: Marker, hovered: bool) {
        let color = if hovered || kind == Marker::Plus {
            p.accent
        } else {
            p.muted
        };
        let center = rect.center();
        let rect = Rect::from_center_size(center, vec2(11., 11.));
        outline(painter, rect, 0, color);
        match kind {
            Marker::Close => {
                for y in [-2., 2.] {
                    let d = vec2(2., y);
                    painter.line_segment([center - d, center + d], (1., color));
                }
            }
            Marker::Minus | Marker::Plus => {
                painter.hline(center.x - 2.5..=center.x + 2.5, center.y, (1., color));
                if kind == Marker::Plus {
                    painter.vline(center.x, center.y - 2.5..=center.y + 2.5, (1., color));
                }
            }
        }
    }
    fn paint_info(&self, painter: &Painter, rect: Rect, p: Palette, hovered: bool) {
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            "[?]",
            FontId::monospace((rect.height() - 6.).max(9.)),
            if hovered { p.accent } else { p.muted },
        );
    }
    /// Linha da árvore: um cursor reto, guias `│` e pastas `▾`/`▸`.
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
            painter.rect_filled(rect, 0., p.line);
        }
        for level in 0..depth {
            let x = rect.left() + 10. + level as f32 * 13.;
            painter.vline(x, rect.y_range(), (1., p.border.gamma_multiply(0.7)));
        }
        let indent = depth as f32 * 13.;
        if let Some(expanded) = folder {
            painter.text(
                rect.left_center() + vec2(indent + 6., 0.),
                Align2::LEFT_CENTER,
                if expanded { "▾" } else { "▸" },
                FontId::monospace(12.),
                p.muted,
            );
        }
        indent + 26.
    }
}
