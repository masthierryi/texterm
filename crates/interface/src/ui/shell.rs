//! O que fica em volta dos painéis na interface gráfica: as peças da barra de
//! cima, das barras de ícones dos lados e da linha de estado.
//!
//! São funções que recebem um `Ui` e desenham uma peça com as medidas do padrão
//! (`unit`: barra 52, botão 32, ícone 18). Nenhuma guarda estado: quem chama
//! diz o que está ligado e recebe a `Response` ou a escolha.
use super::{
    fonts,
    icons::{self, SIZE},
    styles::{
        ButtonKind, blocks,
        graphic::{bevel, hover_fill, press_fill, unit},
    },
    widgets,
};
use crate::{config::Config, editor::keymap::Action, i18n::tr, theme};
use egui::{Align, Color32, FontId, Layout, Rect, Response, Sense, StrokeKind, Ui, pos2, vec2};

fn measure(c: &Config, normal: f32, compact: f32) -> f32 {
    let code = super::styles::active(c).code();
    unit(c, if code { compact } else { normal })
}

pub fn toolbar_height(c: &Config) -> f32 {
    if super::styles::active(c).blocks() {
        unit(c, 44.)
    } else {
        measure(c, 52., 34.)
    }
}
/// A largura das barras dos lados.
pub fn side_width(c: &Config) -> f32 {
    measure(c, 48., 38.)
}
/// O lado de um botão de ícone e a altura do que fica na barra de cima.
fn button_size(c: &Config) -> f32 {
    measure(c, 32., 25.)
}
/// Um botão quadrado com um ícone. `lit` diz que o que ele abre está aberto.
pub fn icon_button(ui: &mut Ui, c: &Config, icon: &str, tip: &str, lit: bool) -> Response {
    let size = button_size(c).min(ui.available_height().max(22.));
    square_button(ui, c, icon, tip, lit, size)
}

fn square_button(ui: &mut Ui, c: &Config, icon: &str, tip: &str, lit: bool, size: f32) -> Response {
    let p = theme::palette(c);
    let (rect, response) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    let is_hot = response.hovered() || response.has_focus();
    let block = super::styles::active(c).blocks();
    if block {
        let fill = if lit {
            blocks::GREEN
        } else if is_hot {
            Color32::from_gray(125)
        } else {
            Color32::from_gray(70)
        };
        bevel(
            ui.painter(),
            rect,
            fill,
            response.is_pointer_button_down_on(),
        );
    } else if lit || is_hot {
        let fill = if lit { press_fill(p) } else { hover_fill(p) };
        ui.painter().rect_filled(rect, 6., fill);
    }
    let color = match icon {
        _ if block => Color32::WHITE,
        "play" => p.success,
        "stop" => p.error,
        _ if lit || is_hot => p.fg,
        _ => p.soft,
    };
    let color = if ui.is_enabled() {
        color
    } else {
        color.gamma_multiply(0.4)
    };
    let size = if super::styles::active(c).code() {
        size * 0.72
    } else {
        SIZE.min(size - 6.)
    };
    if block {
        blocks::item(
            ui.painter(),
            rect,
            icon,
            (rect.width() - 8.).clamp(10., 26.),
            color,
        )
    } else {
        icons::paint(ui.painter(), rect, icon, size, color);
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, tip));
    response.on_hover_text(tip)
}

/// A ação principal da janela: a única pílula cheia da barra. Enquanto compila,
/// ela para a compilação e diz isso.
pub fn run_button(ui: &mut Ui, c: &Config, label: &str, tip: &str, is_running: bool) -> Response {
    let p = theme::palette(c);
    let style = super::styles::active(c);
    let font = egui::TextStyle::Button.resolve(ui.style());
    let kind = if is_running {
        ButtonKind::Secondary
    } else {
        ButtonKind::Primary
    };
    let ink = if is_running {
        p.fg
    } else {
        style.button_text(p, kind)
    };
    let ink = if ui.is_enabled() {
        ink
    } else {
        ink.gamma_multiply(0.45)
    };
    let text = ui.painter().layout_no_wrap(label.to_owned(), font, ink);
    let inside = SIZE + 6. + text.size().x;
    let size = vec2(inside + 30., button_size(c));
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let painter = ui.painter();
    if ui.is_enabled() || is_running || style.blocks() {
        style.paint_button(painter, rect, p, c, kind, response.hovered(), false);
    } else {
        let faded = p.accent.gamma_multiply(0.45);
        painter.rect_filled(rect, rect.height() / 2., faded);
    }
    let left = rect.center().x - inside / 2.;
    let mark = Rect::from_center_size(pos2(left + SIZE / 2., rect.center().y), vec2(SIZE, SIZE));
    if is_running {
        egui::Spinner::new()
            .size(15.)
            .color(p.soft)
            .paint_at(ui, mark.shrink(1.5));
    } else {
        icons::paint(painter, mark, "play", 15., ink);
    }
    let at = pos2(mark.right() + 6., rect.center().y - text.size().y / 2.);
    ui.painter().galley(at, text, ink);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, tip));
    response.on_hover_text(tip)
}

/// Um nome na barra que abre um menu: projeto, ramo, receita.
pub fn name_button(
    ui: &mut Ui,
    c: &Config,
    icon: Option<&str>,
    text: &str,
    is_title: bool,
    max_width: f32,
) -> Response {
    let p = theme::palette(c);
    let font = if is_title {
        fonts::strong(ui.ctx(), c.ui_font_size)
    } else {
        egui::TextStyle::Body.resolve(ui.style())
    };
    let ink = if is_title { p.fg } else { p.soft };
    let before = if icon.is_some() { 32. } else { 10. };
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, ink);
    let room = max_width.min(ui.available_width()) - before - 24.;
    job.wrap = egui::text::TextWrapping::truncate_at_width(room.max(0.));
    let galley = ui.painter().layout_job(job);
    let size = vec2(before + galley.size().x + 24., button_size(c));
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    if super::styles::active(c).blocks() {
        bevel(
            ui.painter(),
            rect,
            if response.hovered() {
                p.raised
            } else {
                p.panel
            },
            false,
        );
    } else if response.hovered() || egui::Popup::is_id_open(ui.ctx(), response.id.with("popup")) {
        ui.painter().rect_filled(rect, 6., hover_fill(p));
    }
    if let Some(icon) = icon {
        let place = Rect::from_center_size(rect.left_center() + vec2(18., 0.), vec2(SIZE, SIZE));
        icons::paint(ui.painter(), place, icon, SIZE, p.soft);
    }
    let at = rect.left_center() + vec2(before, -galley.size().y / 2.);
    ui.painter().galley(at, galley, ink);
    let arrow = Rect::from_center_size(rect.right_center() - vec2(13., 0.), vec2(14., 14.));
    icons::paint(ui.painter(), arrow, "down", 14., p.muted);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, text));
    response
}

/// Uma página de uma coluna de navegação: ícone e nome.
pub fn nav_row(ui: &mut Ui, c: &Config, icon: &str, label: &str, is_on: bool) -> Response {
    let p = theme::palette(c);
    if super::styles::active(c).terminal_labels() {
        let row = widgets::row(ui, label, "", None);
        if is_on {
            let fill = p.accent.gamma_multiply(0.14);
            ui.painter().rect_filled(row.rect, 0., fill);
            ui.painter()
                .vline(row.rect.left() + 1., row.rect.y_range(), (2., p.accent));
        }
        return row;
    }
    let code = super::styles::active(c).code();
    let size = vec2(ui.available_width(), unit(c, if code { 22. } else { 34. }));
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let blocks = super::styles::active(c).blocks();
    let hot = response.hovered() || response.has_focus();
    if blocks {
        bevel(
            ui.painter(),
            rect,
            if is_on {
                blocks::GREEN
            } else if hot {
                Color32::from_gray(224)
            } else {
                blocks::SILVER
            },
            response.is_pointer_button_down_on(),
        );
    } else if is_on || hot {
        let fill = if is_on { press_fill(p) } else { hover_fill(p) };
        ui.painter()
            .rect_filled(rect, if code { 2. } else { 8. }, fill);
    }
    let place = Rect::from_center_size(rect.left_center() + vec2(20., 0.), vec2(SIZE, SIZE));
    let text_color = if blocks {
        if is_on { Color32::WHITE } else { blocks::INK }
    } else {
        p.fg
    };
    let ink = if blocks {
        if is_on { Color32::WHITE } else { blocks::INK }
    } else if is_on {
        p.fg
    } else {
        p.soft
    };
    if blocks {
        blocks::item(ui.painter(), place, icon, 20., ink)
    } else {
        icons::paint(ui.painter(), place, icon, SIZE, ink);
    }
    let text = if is_on {
        egui::TextStyle::Button
    } else {
        egui::TextStyle::Body
    };
    let font = text.resolve(ui.style());
    let mut job = egui::text::LayoutJob::simple_singleline(tr(label).into(), font, text_color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(rect.width() - 46.);
    let galley = ui.painter().layout_job(job);
    let at = rect.left_center() + vec2(38., -galley.size().y / 2.);
    ui.painter().galley(at, galley, text_color);
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, is_on, tr(label))
    });
    response
}

/// A ação principal de uma página, da largura da coluna.
pub fn wide_button(ui: &mut Ui, c: &Config, label: &str) -> Response {
    let p = theme::palette(c);
    let style = super::styles::active(c);
    let size = vec2(ui.available_width(), unit(c, 32.));
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let kind = ButtonKind::Primary;
    style.paint_button(ui.painter(), rect, p, c, kind, response.hovered(), false);
    let font = egui::TextStyle::Button.resolve(ui.style());
    let text = style.button_label(tr(label));
    let middle = egui::Align2::CENTER_CENTER;
    ui.painter().text(
        rect.center(),
        middle,
        text,
        font,
        style.button_text(p, kind),
    );
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, tr(label)));
    response
}

/// O símbolo do programa, que abre o menu.
pub fn logo_button(ui: &mut Ui, c: &Config, tip: &str, lit: bool) -> Response {
    let p = theme::palette(c);
    let height = button_size(c);
    let code = super::styles::active(c).code();
    let extra = if code { 0. } else { 20. };
    let (rect, response) = ui.allocate_exact_size(vec2(height + extra, height), Sense::click());
    if super::styles::active(c).blocks() {
        bevel(
            ui.painter(),
            rect,
            p.panel,
            response.is_pointer_button_down_on(),
        );
    } else if lit || response.hovered() {
        let fill = if lit { press_fill(p) } else { hover_fill(p) };
        ui.painter().rect_filled(rect, 6., fill);
    }
    if code {
        let blue = theme::Palette { fg: p.hot, ..p };
        symbol(ui.painter(), rect.center(), 18., blue);
    } else {
        symbol(ui.painter(), rect.left_center() + vec2(18., 0.), 22., p);
        let arrow = Rect::from_center_size(rect.right_center() - vec2(11., 0.), vec2(14., 14.));
        icons::paint(ui.painter(), arrow, "down", 14., p.soft);
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, tip));
    response.on_hover_text(tip)
}

/// O símbolo do programa em volta de `center`, o mesmo de `assets/logo`: uma
/// integral dentro de um quadrado e, depois dela, o cursor de um terminal.
pub fn symbol(painter: &egui::Painter, center: egui::Pos2, size: f32, p: theme::Palette) {
    let at = |x: f32, y: f32| center + vec2(x - 0.5, y - 0.5) * size;
    let line = |width: f32| egui::Stroke::new(size * width, p.fg);
    let frame = Rect::from_min_max(at(0.04, 0.04), at(0.96, 0.96));
    let radius = size * 0.2;
    painter.rect_stroke(frame, radius, line(0.075), egui::StrokeKind::Inside);
    let curves = [
        [at(0.24, 0.66), at(0.27, 0.84), at(0.38, 0.8), at(0.43, 0.5)],
        [at(0.43, 0.5), at(0.48, 0.2), at(0.59, 0.16), at(0.62, 0.34)],
    ];
    for points in curves {
        let clear = egui::Color32::TRANSPARENT;
        let curve =
            egui::epaint::CubicBezierShape::from_points_stroke(points, false, clear, line(0.09));
        painter.add(curve);
    }
    let cursor = Rect::from_min_max(at(0.56, 0.7), at(0.8, 0.79));
    painter.rect_filled(cursor, 0., p.accent);
}

/// Opções lado a lado das quais uma vale: o trilho é um campo e a escolhida, uma
/// peça clara que desliza. No terminal, são botões. Devolve a nova, se mudou.
pub fn segmented(
    ui: &mut Ui,
    c: &Config,
    id: &str,
    options: &[(&str, &str)],
    current: usize,
    height: f32,
) -> Option<usize> {
    if super::styles::active(c).terminal_labels() {
        let mut chosen = None;
        for (i, (text, tip)) in options.iter().enumerate() {
            let mut button = super::widgets::choice_button(ui, c, text, i == current);
            if !tip.is_empty() {
                button = button.on_hover_text(tr(tip));
            }
            if button.clicked() && i != current {
                chosen = Some(i);
            }
        }
        return chosen;
    }
    let p = theme::palette(c);
    let [body, strong] = [egui::TextStyle::Body, egui::TextStyle::Button];
    let measure = |text: &str| {
        let font = strong.resolve(ui.style());
        let galley = ui.painter().layout_no_wrap(tr(text).into(), font, p.fg);
        galley.size().x + 32.
    };
    let widths: Vec<f32> = options.iter().map(|(text, _)| measure(text)).collect();
    let total = widths.iter().sum::<f32>();
    // Em um painel estreito as opções dividem o que há.
    let shrink = (ui.available_width() / total).min(1.);
    let (rect, _) = ui.allocate_exact_size(vec2(total * shrink, height), Sense::hover());
    let (track, knob) = if p.is_dark() {
        (p.bg, p.raised)
    } else {
        (p.raised, p.bg)
    };
    let blocks = super::styles::active(c).blocks();
    if blocks {
        bevel(ui.painter(), rect, track, true)
    } else {
        ui.painter().rect_filled(rect, 6., track);
    }
    let key = ui.id().with(id);
    let start: f32 = widths[..current].iter().sum::<f32>() * shrink;
    let ctx = ui.ctx();
    let left = ctx.animate_value_with_time(key.with("x"), start, 0.12);
    let wide = ctx.animate_value_with_time(key.with("w"), widths[current] * shrink, 0.12);
    let place = Rect::from_min_size(rect.min + vec2(left, 0.), vec2(wide, height));
    if blocks {
        bevel(ui.painter(), place, blocks::GREEN, false)
    } else {
        ui.painter().rect_filled(place.shrink(2.), 5., knob);
    }
    let mut chosen = None;
    let mut x = rect.left();
    for (i, (text, tip)) in options.iter().enumerate() {
        let width = widths[i] * shrink;
        let cell = Rect::from_min_size(pos2(x, rect.top()), vec2(width, height));
        x += width;
        let response = ui.interact(cell, key.with(i), Sense::click());
        let is_on = i == current;
        let ink = if blocks && is_on {
            Color32::WHITE
        } else if is_on || response.hovered() {
            p.fg
        } else {
            p.soft
        };
        let font = if is_on { &strong } else { &body }.resolve(ui.style());
        let mut job = egui::text::LayoutJob::simple_singleline(tr(text).into(), font, ink);
        job.wrap = egui::text::TextWrapping::truncate_at_width(width - 8.);
        let galley = ui.painter().layout_job(job);
        ui.painter()
            .galley(cell.center() - galley.size() / 2., galley, ink);
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, is_on, tr(text))
        });
        if response.clicked() && !is_on {
            chosen = Some(i);
        }
        if !tip.is_empty() {
            response.on_hover_text(tr(tip));
        }
    }
    chosen
}

/// O que parece um campo de busca e abre a paleta de comandos.
pub fn search_box(ui: &mut Ui, c: &Config, width: f32, chord: &str, tip: &str) -> Response {
    let p = theme::palette(c);
    let (rect, response) = ui.allocate_exact_size(vec2(width, button_size(c)), Sense::click());
    let painter = ui.painter();
    let line = if response.hovered() {
        p.muted
    } else {
        p.border
    };
    if super::styles::active(c).blocks() {
        bevel(
            painter,
            rect,
            if response.hovered() { p.raised } else { p.bg },
            true,
        );
    } else {
        painter.rect(rect, 6., p.bg, (1., line), StrokeKind::Inside);
    }
    let place = Rect::from_center_size(rect.left_center() + vec2(18., 0.), vec2(SIZE, SIZE));
    icons::paint(painter, place, "search", SIZE, p.soft);
    let small = egui::TextStyle::Small.resolve(ui.style());
    let muted = if super::styles::active(c).blocks() {
        p.soft
    } else {
        p.muted
    };
    let keys = painter.layout_no_wrap(chord.to_owned(), small, muted);
    let body = egui::TextStyle::Body.resolve(ui.style());
    let text = painter.layout_no_wrap(tr("Search").into(), body, muted);
    let free = rect.width() - 34. - text.size().x - 12.;
    let at = pos2(rect.left() + 34., rect.center().y - text.size().y / 2.);
    painter.galley(at, text, muted);
    if keys.size().x < free {
        let at = rect.right_center() - vec2(12. + keys.size().x, keys.size().y / 2.);
        painter.galley(at, keys, muted);
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, tip));
    response.on_hover_text(tip)
}

/// Um ponto no canto de um botão: há algo para ver ali.
pub fn alert_dot(ui: &Ui, button: &Response, color: Color32, c: &Config) {
    let at = button.rect.right_top() + vec2(-7., 7.);
    ui.painter().circle_filled(at, 4.5, theme::palette(c).frame);
    ui.painter().circle_filled(at, 3., color);
}

/// Um botão de uma barra lateral.
pub struct Tool<'a> {
    pub icon: &'static str,
    pub label: &'a str,
    pub action: Action,
    pub is_open: bool,
    /// Algo para ver ali, como um erro.
    pub alert: Option<Color32>,
    /// Por que não faz nada aqui.
    pub misfit: Option<String>,
}

impl<'a> Tool<'a> {
    pub fn new(icon: &'static str, label: &'a str, action: Action, is_open: bool) -> Self {
        Self {
            icon,
            label,
            action,
            is_open,
            alert: None,
            misfit: None,
        }
    }

    pub fn disabled(mut self, why: Option<String>) -> Self {
        self.misfit = why;
        self
    }
}

/// Botões ao longo de um lado da janela: os de `top`, um vão e os de `bottom`. `None` é
/// um traço entre dois grupos.
pub fn side_bar(
    ui: &mut Ui,
    c: &Config,
    top: &[Option<Tool>],
    bottom: &[Option<Tool>],
    tip: impl Fn(Action, &str) -> String,
) -> Option<Action> {
    let p = theme::palette(c);
    let mut chosen = None;
    let code = super::styles::active(c).code();
    if code {
        ui.painter()
            .rect_filled(ui.max_rect(), 0., p.panel.lerp_to_gamma(p.frame, 0.5));
    }
    if super::styles::active(c).blocks() {
        let tools = top.iter().chain(bottom).flatten();
        let width = ui.available_width();
        let side = (width / tools.clone().count().max(1) as f32)
            .min(ui.available_height())
            .min(40.);
        let length = side * tools.clone().count() as f32;
        let bounds = Rect::from_center_size(ui.max_rect().center(), vec2(length, side));
        let layout = egui::UiBuilder::new()
            .max_rect(bounds)
            .layout(Layout::left_to_right(Align::Center));
        ui.scope_builder(layout, |ui| {
            ui.spacing_mut().item_spacing.x = 0.;
            for tool in tools {
                let hint = tip(tool.action, tool.label);
                let button = ui
                    .add_enabled_ui(tool.misfit.is_none(), |ui| {
                        let (r, b) = ui.allocate_exact_size(vec2(side, side), Sense::click());
                        let lit = b.hovered() || b.has_focus() || tool.is_open;
                        let p = ui.painter();
                        p.rect_filled(r, 0., Color32::from_black_alpha(if lit { 85 } else { 148 }));
                        p.rect_stroke(r, 0., (2., Color32::from_gray(30)), StrokeKind::Inside);
                        p.rect_stroke(
                            r.shrink(2.),
                            0.,
                            (2., Color32::from_gray(145)),
                            StrokeKind::Inside,
                        );
                        if lit {
                            p.rect_stroke(
                                r.expand(1.),
                                0.,
                                (3., Color32::from_rgb(223, 251, 208)),
                                StrokeKind::Inside,
                            );
                        }
                        blocks::item(p, r, tool.icon, side * 0.63, Color32::WHITE);
                        b.widget_info(|| {
                            egui::WidgetInfo::labeled(
                                egui::WidgetType::Button,
                                ui.is_enabled(),
                                &hint,
                            )
                        });
                        b.on_hover_text(hint)
                    })
                    .inner;
                if let Some(why) = &tool.misfit {
                    button.on_disabled_hover_text(why);
                    continue;
                }
                if let Some(color) = tool.alert {
                    alert_dot(ui, &button, color, c)
                }
                if button.clicked() {
                    chosen = Some(tool.action);
                }
            }
        });
        return chosen;
    }
    let side = measure(c, 32., 30.);
    let mut show = |ui: &mut Ui, tools: &mut dyn Iterator<Item = &Option<Tool>>| {
        ui.spacing_mut().item_spacing.y = if code { 6. } else { 4. };
        ui.add_space(if code { 4. } else { 8. });
        for tool in tools {
            // Uma janela baixa mostra o que cabe.
            if ui.available_height() < side {
                break;
            }
            let Some(tool) = tool else {
                let (line, _) = ui.allocate_exact_size(vec2(18., 9.), Sense::hover());
                ui.painter()
                    .hline(line.x_range(), line.center().y, (1., p.strong));
                continue;
            };
            let tip = tip(tool.action, tool.label);
            let is_enabled = tool.misfit.is_none();
            let button = ui
                .add_enabled_ui(is_enabled, |ui| {
                    square_button(ui, c, tool.icon, &tip, tool.is_open, side)
                })
                .inner;
            if let Some(why) = &tool.misfit {
                button.on_disabled_hover_text(why);
                continue;
            }
            if let Some(color) = tool.alert {
                alert_dot(ui, &button, color, c);
            }
            if button.clicked() {
                chosen = Some(tool.action);
            }
        }
    };
    ui.with_layout(Layout::bottom_up(Align::Center), |ui| {
        show(ui, &mut bottom.iter().rev());
        ui.with_layout(Layout::top_down(Align::Center), |ui| {
            show(ui, &mut top.iter())
        });
    });
    chosen
}

/// A primeira linha de uma janela de ferramenta: o título e os botões à direita.
pub fn pane_title<R>(
    ui: &mut Ui,
    c: &Config,
    title: &str,
    buttons: impl FnOnce(&mut Ui) -> R,
) -> (Response, R) {
    let height = super::styles::active(c).tab_height(c);
    let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    if super::styles::active(c).blocks() {
        let painter = ui.painter();
        painter.add(blocks::wood(painter, row, !theme::palette(c).is_dark()));
        painter.rect_stroke(row, 0., (2., blocks::IRON), StrokeKind::Inside);
    }
    let mut inside = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(row.shrink2(vec2(8., 0.)))
            .layout(Layout::right_to_left(Align::Center)),
    );
    inside.spacing_mut().item_spacing.x = 1.;
    // O mesmo fio que passa sob as abas do editor, na mesma altura.
    if super::styles::active(c).has_rules() {
        let p = theme::palette(c);
        ui.painter()
            .hline(row.x_range(), row.bottom() - 0.5, (1., p.border));
    }
    let result = buttons(&mut inside);
    let font = fonts::medium(ui.ctx(), c.ui_font_size);
    let title = inside
        .with_layout(Layout::left_to_right(Align::Center), |ui| {
            ui.add_space(6.);
            ui.add(
                egui::Label::new(egui::RichText::new(title).font(font))
                    .truncate()
                    .selectable(false)
                    .sense(Sense::click()),
            )
        })
        .inner;
    (title, result)
}

/// Um botão pequeno de ícone no título de uma janela de ferramenta.
pub fn title_button(ui: &mut Ui, c: &Config, icon: &str, tip: &str, lit: bool) -> Response {
    square_button(ui, c, icon, tip, lit, measure(c, 28., 20.))
}
/// Um botão da cabeça de um painel ou de uma janela: um ícone com dica ou, no
/// terminal, a palavra.
pub fn head_button(ui: &mut Ui, c: &Config, icon: &str, name: &str, lit: bool) -> Response {
    if !super::styles::active(c).terminal_labels() {
        return title_button(ui, c, icon, tr(name), lit);
    }
    let word = match icon {
        "close" => "x",
        "plus" => "+",
        "minus" => "-",
        "more" => "...",
        "file" => "@",
        _ => name,
    };
    super::widgets::choice_button(ui, c, word, lit).on_hover_text(tr(name))
}

/// `projeto > capitulos > intro.tex`, em que a última parte é a aberta.
pub fn breadcrumbs(ui: &mut Ui, c: &Config, parts: &[String]) {
    let p = theme::palette(c);
    let font: FontId = egui::TextStyle::Small.resolve(ui.style());
    ui.spacing_mut().item_spacing.x = 1.;
    for (i, part) in parts.iter().enumerate() {
        if i > 0 {
            let (arrow, _) = ui.allocate_exact_size(vec2(12., 12.), Sense::hover());
            icons::paint(ui.painter(), arrow, "right", 12., p.soft);
        }
        let color = if i + 1 == parts.len() { p.fg } else { p.soft };
        let text = egui::RichText::new(part).font(font.clone()).color(color);
        ui.add(egui::Label::new(text).truncate().selectable(false));
    }
}

/// O estado do documento: um ponto da cor do que há e o texto.
pub fn state_label(ui: &mut Ui, c: &Config, color: Color32, text: &str, tip: &str) -> Response {
    let p = theme::palette(c);
    let font = egui::TextStyle::Small.resolve(ui.style());
    let mut job = egui::text::LayoutJob::simple_singleline(text.into(), font, p.soft);
    let room = (ui.available_width() - 30.).max(20.);
    job.wrap = egui::text::TextWrapping::truncate_at_width(room);
    let galley = ui.painter().layout_job(job);
    let size = vec2(galley.size().x + 24., ui.available_height());
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    if response.hovered() {
        let place = rect.shrink2(vec2(0., 3.));
        ui.painter().rect_filled(place, 6., hover_fill(p));
    }
    let dot = rect.left_center() + vec2(9.5, 0.);
    ui.painter().circle_filled(dot, 3.5, color);
    let at = rect.left_center() + vec2(18., -galley.size().y / 2.);
    ui.painter().galley(at, galley, p.soft);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, text));
    response.on_hover_text(tip)
}

#[test]
fn side_bars_and_titles_fit_short_and_narrow_windows() {
    let c = Config {
        ui_style: super::styles::MODERN.into(),
        ..Default::default()
    };
    let tools = || -> Vec<_> {
        (0..12)
            .map(|_| Some(Tool::new("folder", "Ação 🎨", Action::Tree, false)))
            .collect()
    };
    let ctx = egui::Context::default();
    let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
        let room = Rect::from_min_size(pos2(0., 0.), vec2(side_width(&c), 200.));
        let mut bar = ui.new_child(egui::UiBuilder::new().max_rect(room));
        side_bar(&mut bar, &c, &tools(), &tools()[..2], |_, label| {
            label.into()
        });
        assert!(bar.min_rect().bottom() <= 200.5, "{:?}", bar.min_rect());

        let room = Rect::from_min_size(pos2(100., 0.), vec2(130., 40.));
        let mut row = ui.new_child(egui::UiBuilder::new().max_rect(room));
        let long = "Um título de painel muito comprido 🎨";
        let (title, _) = pane_title(&mut row, &c, long, |ui| {
            title_button(ui, &c, "hide", "Hide", false);
            title_button(ui, &c, "filter", "Filter", false);
        });
        assert!(title.rect.right() <= 230. - 50., "{:?}", title.rect);

        let name = name_button(ui, &c, Some("folder"), long, true, 120.);
        assert!(name.rect.width() <= 121., "{:?}", name.rect);
    });
    out.textures_delta.clear();
}
