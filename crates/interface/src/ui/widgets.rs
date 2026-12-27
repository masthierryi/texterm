//! As peças pequenas da interface: linhas, chaves, campos, abas, menus.
//!
//! Ideia central: cada peça existe uma vez, com a medida vinda da fonte da interface e
//! o desenho vindo do estilo em uso; duas telas com a mesma peça ficam iguais sem
//! combinar. Entra: o texto e o estado. Sai: a resposta do egui.
use super::styles::ButtonKind;
pub use super::styles::Marker;
use crate::i18n::tr;
use crate::modules::Module;
use egui::{Response, Shape, Stroke, Ui, vec2};

pub fn tab(ui: &mut Ui, palette: crate::theme::Palette, label: &str, active: bool) -> Response {
    tab_with_layout(ui, palette, label, active, |ui, button| ui.add(button))
}

/// Uma linha de abas sobre a faixa que o estilo ativo desenha.
pub fn tab_bar<R>(
    ui: &mut Ui,
    palette: crate::theme::Palette,
    body: impl FnOnce(&mut Ui) -> R,
) -> R {
    let behind = ui.painter().add(Shape::Noop);
    take_active_tab(ui.ctx());
    let inner = ui.horizontal(body);
    let rect = egui::Rect::from_x_y_ranges(
        ui.max_rect()
            .x_range()
            .intersection(ui.clip_rect().x_range()),
        inner.response.rect.y_range(),
    );
    let (style, _) = active_style(ui);
    let active = take_active_tab(ui.ctx());
    style.paint_tab_track(ui.painter(), behind, rect, palette, active, 0);
    inner.inner
}

const ACTIVE_TAB: &str = "active_tab_rect";

/// O retângulo da aba aberta disposta desde a última chamada, se houve uma.
pub fn take_active_tab(ctx: &egui::Context) -> Option<egui::Rect> {
    let id = egui::Id::new(ACTIVE_TAB);
    ctx.data_mut(|d| {
        let rect = d.get_temp::<egui::Rect>(id);
        d.remove::<egui::Rect>(id);
        rect
    })
}

pub fn tab_with_layout(
    ui: &mut Ui,
    palette: crate::theme::Palette,
    label: &str,
    active: bool,
    layout: impl FnOnce(&mut Ui, egui::Button<'static>) -> Response,
) -> Response {
    let (style, _) = active_style(ui);
    let text = style.tab_text(palette, active);
    let label = egui::RichText::new(label).color(text);
    let label = if style.code() {
        label.small()
    } else {
        label.strong()
    };
    let button = egui::Button::new(label)
        .selected(active)
        .fill(egui::Color32::TRANSPARENT)
        .stroke(Stroke::NONE)
        .corner_radius(0)
        .min_size(vec2(0., row_height(ui)));
    // O estilo pinta a aba; o botão só dispõe o nome.
    let behind = ui.painter().add(Shape::Noop);
    let saved_widgets = ui.visuals().widgets.clone();
    let mut resting = saved_widgets.inactive;
    resting.expansion = 0.;
    resting.bg_stroke = Stroke::NONE;
    resting.weak_bg_fill = egui::Color32::TRANSPARENT;
    let w = &mut ui.visuals_mut().widgets;
    w.inactive = resting;
    w.hovered = resting;
    w.active = resting;
    w.open = resting;
    let saved = ui.visuals().selection.bg_fill;
    ui.visuals_mut().selection.bg_fill = egui::Color32::TRANSPARENT;
    let response = layout(ui, button);
    ui.visuals_mut().selection.bg_fill = saved;
    ui.visuals_mut().widgets = saved_widgets;
    style.paint_tab(
        ui.painter(),
        behind,
        response.rect,
        palette,
        active,
        response.hovered(),
    );
    if active {
        let visible = response.rect.intersect(ui.clip_rect());
        ui.data_mut(|d| d.insert_temp(egui::Id::new(ACTIVE_TAB), visible));
    }
    response
}

const ACTIVE_STYLE: &str = "active_ui_style";
const ROW_HEIGHT: &str = "active_row_height";

type ActiveStyle = (std::sync::Arc<super::styles::Style>, crate::theme::Palette);

/// Publica o estilo ativo uma vez por quadro para as peças que não recebem `Config`.
pub fn sync_style(ctx: &egui::Context, c: &crate::config::Config) {
    let style = super::styles::active(c);
    let row = style.row_height(c);
    let active: ActiveStyle = (style, crate::theme::palette(c));
    ctx.data_mut(|d| {
        d.insert_temp(egui::Id::new(ACTIVE_STYLE), active);
        d.insert_temp(egui::Id::new(ROW_HEIGHT), row);
    });
}

/// A altura única de linha do estilo ativo: menu, abas, árvore, linha de estado,
/// botões, listas e configurações.
pub fn row_height(ui: &Ui) -> f32 {
    row_height_in(ui.ctx())
}

pub fn row_height_in(ctx: &egui::Context) -> f32 {
    ctx.data(|d| d.get_temp::<f32>(egui::Id::new(ROW_HEIGHT)))
        .unwrap_or_else(|| {
            let c = crate::config::Config::default();
            super::styles::active(&c).row_height(&c)
        })
}

pub fn active_style(ui: &Ui) -> ActiveStyle {
    active_style_in(ui.ctx())
}

fn active_style_in(ctx: &egui::Context) -> ActiveStyle {
    ctx.data(|d| d.get_temp::<ActiveStyle>(egui::Id::new(ACTIVE_STYLE)))
        .unwrap_or_else(|| {
            let c = crate::config::Config::default();
            (super::styles::active(&c), crate::theme::palette(&c))
        })
}

pub fn pane_separator(ui: &Ui, edge: [egui::Pos2; 2], palette: crate::theme::Palette, width: f32) {
    ui.painter()
        .line_segment(edge, Stroke::new(width, palette.border));
}

/// Um pequeno indicador de ligado dentro de um botão, com a borda esquerda perto de
/// `center`; devolve onde ele termina.
pub fn paint(ui: &Ui, center: egui::Pos2, state: Option<bool>) -> f32 {
    let color = ui.visuals().selection.stroke.color;
    let (style, palette) = active_style(ui);
    if style.terminal_labels() {
        // O mesmo `[x]` / `[ ]` das configurações e dos menus.
        let look = style.row_look(palette, false, false, Some(state));
        let rect = ui.painter().text(
            center - vec2(4., 0.),
            egui::Align2::LEFT_CENTER,
            look.mark,
            egui::TextStyle::Button.resolve(ui.style()),
            look.mark_color,
        );
        return rect.right();
    }
    ui.painter()
        .circle_stroke(center, 4.5, Stroke::new(1.3, color));
    if state == Some(true) {
        ui.painter().circle_filled(center, 4.5, color);
    }
    if state.is_none() {
        let points = (0..=16)
            .map(|i| {
                center + egui::Vec2::angled(std::f32::consts::PI * (0.5 + i as f32 / 16.)) * 4.5
            })
            .collect();
        ui.painter()
            .add(Shape::convex_polygon(points, color, Stroke::NONE));
    }
    center.x + 4.5
}
/// Um sim ou não com nome, desenhado pelo estilo ativo (`[x]` ou uma chave).
pub fn toggle(ui: &mut Ui, label: &str, value: &mut bool) {
    let (style, palette) = active_style(ui);
    let mut palette = palette;
    if style.blocks() {
        palette.fg = ui.visuals().text_color();
    }
    if style.toggle(ui, palette, tr(label), *value) {
        *value = !*value;
    }
}
pub fn auto_compile(ui: &mut Ui, s: &crate::i18n::Strings, armed: &mut bool, auto_save: bool) {
    toggle(ui, &s.compile_on_save, armed);
    if *armed && !auto_save {
        ui.label(
            egui::RichText::new(tr("Auto-Save is off — runs on manual save (Ctrl+S)."))
                .small()
                .weak(),
        );
    }
}

pub fn tool(
    ui: &mut egui::Ui,
    c: &crate::config::Config,
    width: f32,
) -> (egui::Rect, egui::Response) {
    button_shape(ui, c, width, ButtonKind::Icon, false)
}
fn button_shape(
    ui: &mut egui::Ui,
    c: &crate::config::Config,
    width: f32,
    kind: ButtonKind,
    selected: bool,
) -> (egui::Rect, egui::Response) {
    let p = crate::theme::palette(c);
    let style = super::styles::active(c);
    let padding = if kind == ButtonKind::Icon {
        style.icon_padding()
    } else {
        0.
    };
    let (rect, r) = ui.allocate_exact_size(
        egui::vec2(width + padding, style.row_height(c)),
        egui::Sense::click(),
    );
    style.paint_button(ui.painter(), rect, p, c, kind, r.hovered(), selected);
    (rect, r)
}
/// O botão de uma lista: preenchido, sem contorno, com a seta à direita.
pub fn dropdown_button(ui: &mut Ui, text: &str, width: f32) -> Response {
    let text = tr(text);
    let (style, p) = active_style(ui);
    let mut button = egui::Button::new("").fill(ui.visuals().extreme_bg_color.to_opaque());
    if style.has_shell() {
        button = button.fill(p.raised).stroke(Stroke::NONE);
    }
    let button = ui.add_sized([width, ui.spacing().interact_size.y], button);
    button
        .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), text));
    if style.blocks() {
        let light = ui.visuals().text_color() == super::styles::blocks::INK || !p.is_dark();
        let fill = if light {
            super::styles::blocks::SILVER
        } else {
            super::styles::blocks::IRON
        };
        super::styles::graphic::bevel(
            ui.painter(),
            button.rect,
            fill,
            button.is_pointer_button_down_on(),
        );
        if button.has_focus() || button.hovered() {
            ui.painter().rect_stroke(
                button.rect,
                0.,
                (2., super::styles::blocks::GREEN),
                egui::StrokeKind::Inside,
            );
        }
    }
    if style.code() && (button.has_focus() || button.hovered()) {
        ui.painter()
            .rect_stroke(button.rect, 3., (1., p.hot), egui::StrokeKind::Inside);
    }
    let color = ui.style().interact(&button).text_color();
    let mut text_rect = button.rect.shrink2(vec2(10., 0.));
    text_rect.max.x -= 16.;
    let mut job = egui::text::LayoutJob::simple(
        text.into(),
        egui::TextStyle::Body.resolve(ui.style()),
        color,
        text_rect.width().max(0.),
    );
    job.wrap.max_rows = 1;
    let galley = ui.painter().layout_job(job);
    let height = galley.size().y;
    ui.painter().with_clip_rect(text_rect).galley(
        text_rect.left_center() - vec2(0., height * 0.5),
        galley,
        color,
    );
    let arrow = button.rect.right_center() - vec2(14., 0.);
    let arrow = egui::Rect::from_center_size(arrow, vec2(16., 16.));
    super::icons::paint(
        ui.painter(),
        arrow,
        "down",
        16.,
        if style.blocks() { color } else { p.soft },
    );
    button
}

/// Um valor entre dois limites: o trilho se interrompe em volta do botão, que
/// é vazado. As setas do teclado andam um centésimo da faixa, ou um inteiro.
pub fn slider<T: egui::emath::Numeric>(
    ui: &mut Ui,
    value: &mut T,
    range: std::ops::RangeInclusive<T>,
    width: f32,
) -> Response {
    let (style, p) = active_style(ui);
    let size = vec2(width, ui.spacing().interact_size.y);
    let (rect, mut response) = ui.allocate_exact_size(size, egui::Sense::click_and_drag());
    let (low, high) = (range.start().to_f64(), range.end().to_f64());
    let track = rect.shrink2(vec2(7., 0.)).x_range();
    let old = value.to_f64();
    let mut new = old;
    if let Some(pointer) = response.interact_pointer_pos() {
        let share = f64::from((pointer.x - track.min) / track.span());
        new = low + share.clamp(0., 1.) * (high - low);
    }
    if response.has_focus() {
        let step = if T::INTEGRAL { 1. } else { (high - low) / 100. };
        let keys = |key| ui.input(|i| i.num_presses(key)) as f64;
        new += step * (keys(egui::Key::ArrowRight) - keys(egui::Key::ArrowLeft));
    }
    if T::INTEGRAL {
        new = new.round();
    }
    new = new.clamp(low, high);
    if new != old {
        *value = T::from_f64(new);
        response.mark_changed();
    }
    let share = ((new - low) / (high - low)).clamp(0., 1.) as f32;
    let (x, y) = (track.min + track.span() * share, rect.center().y);
    if style.blocks() {
        use super::styles::{blocks, graphic::bevel};
        let r = egui::Rect::from_center_size(rect.center(), vec2(rect.width(), 8.));
        bevel(ui.painter(), r, blocks::IRON, true);
        if x > r.left() + 2. {
            ui.painter()
                .rect_filled(r.shrink(2.).with_max_x(x), 0., blocks::GREEN);
        }
        let knob = egui::Rect::from_center_size(egui::pos2(x, y), vec2(14., 20.));
        bevel(
            ui.painter(),
            knob,
            if response.has_focus() || response.hovered() {
                egui::Color32::WHITE
            } else {
                blocks::SILVER
            },
            false,
        );
        response.widget_info(|| egui::WidgetInfo::slider(ui.is_enabled(), new, ""));
        return response;
    }
    let hole = 7.;
    let line = |from: f32, to: f32, color| {
        if to > from {
            ui.painter().hline(from..=to, y, (2., color));
        }
    };
    line(track.min, x - hole, p.hot);
    line(x + hole, track.max, p.strong);
    let is_hot = response.hovered() || response.dragged() || response.has_focus();
    let knob = egui::Rect::from_center_size(egui::pos2(x, y), egui::Vec2::splat(10.));
    let radius = if style.terminal_labels() { 0. } else { 5. };
    let ring = Stroke::new(1.6, if is_hot { p.hot } else { p.fg });
    ui.painter()
        .rect_stroke(knob, radius, ring, egui::StrokeKind::Inside);
    response.widget_info(|| egui::WidgetInfo::slider(ui.is_enabled(), new, ""));
    response
}

pub fn glyph(ui: &Ui, points: Vec<egui::Pos2>, color: egui::Color32, filled: bool) {
    ui.painter().add(if filled {
        Shape::convex_polygon(points, color, Stroke::NONE)
    } else {
        Shape::closed_line(points, Stroke::new(1.3, color))
    });
}

pub fn info_badge(ui: &mut Ui, c: &crate::config::Config, label: &str, help: &str) -> bool {
    let (label, help) = (tr(label), tr(help));
    let palette = crate::theme::palette(c);
    let width = ui
        .painter()
        .layout_no_wrap(
            label.into(),
            egui::TextStyle::Small.resolve(ui.style()),
            palette.muted,
        )
        .size()
        .x
        .max(14.);
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(width + 10., super::styles::active(c).row_height(c)),
        egui::Sense::click(),
    );
    super::styles::active(c).paint_info(ui.painter(), rect, palette, response.hovered());
    let id = response.id.with("expanded");
    let mut expanded = ui.data(|data| data.get_temp::<bool>(id).unwrap_or(false));
    if response.clicked() {
        expanded = !expanded;
        ui.data_mut(|data| data.insert_temp(id, expanded));
    }
    if !expanded {
        response.on_hover_text(egui::RichText::new(help).color(palette.muted));
    }
    expanded
}

/// Um arquivo e o que mudou nele. A linha inteira é o botão; `action` diz, na
/// dica, o que o clique faz.
pub fn file_row(
    ui: &mut Ui,
    c: &crate::config::Config,
    path: &str,
    metadata: &str,
    action: &str,
) -> bool {
    let p = crate::theme::palette(c);
    let size = egui::vec2(ui.available_width(), row_height(ui));
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    if response.hovered() || response.has_focus() {
        let fill = p.bg.lerp_to_gamma(p.fg, 0.08);
        let radius = super::styles::active(c).button_radius(c).min(6);
        ui.painter().rect_filled(rect, radius, fill);
    }
    let font = egui::TextStyle::Small.resolve(ui.style());
    let mut job = egui::text::LayoutJob::default();
    for (i, word) in tr(metadata).split(' ').enumerate() {
        let color = match word.chars().next() {
            Some('+') => p.success,
            Some('-') => p.error,
            _ => p.muted,
        };
        let format = egui::TextFormat::simple(font.clone(), color);
        job.append(word, if i == 0 { 0. } else { 4. }, format);
    }
    job.wrap = egui::text::TextWrapping::truncate_at_width(size.x * 0.6);
    let facts = ui.painter().layout_job(job);
    let left = rect.left() + 8.;
    let right = rect.right() - 8. - facts.size().x;
    let middle = |height: f32| rect.center().y - height / 2.;
    let mut name = egui::text::LayoutJob::simple_singleline(
        path.replace(['\r', '\n'], " "),
        egui::TextStyle::Body.resolve(ui.style()),
        p.fg,
    );
    name.wrap = egui::text::TextWrapping::truncate_at_width((right - left - 12.).max(0.));
    let name = ui.painter().layout_job(name);
    let place = egui::pos2(left, middle(name.size().y));
    ui.painter().galley(place, name, p.fg);
    let place = egui::pos2(right, middle(facts.size().y));
    ui.painter().galley(place, facts, p.muted);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, tr(action)));
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(format!("{path}\n{}", tr(action)))
        .clicked()
}

/// Um campo de uma linha, da altura de uma linha do estilo: o mesmo em toda janela.
pub fn field<'t>(ui: &Ui, text: &'t mut dyn egui::TextBuffer) -> egui::TextEdit<'t> {
    let spare = row_height(ui) - ui.text_style_height(&egui::TextStyle::Body);
    let side = if active_style(ui).0.terminal_labels() {
        4.
    } else {
        8.
    };
    egui::TextEdit::singleline(text).margin(egui::vec2(side, (spare / 2.).max(2.)))
}

fn visibility_label(visible: bool) -> &'static str {
    if visible { "Hide" } else { "Show" }
}

pub fn visibility_width(ui: &Ui, c: &crate::config::Config, visible: bool) -> f32 {
    let style = super::styles::active(c);
    if style.terminal_labels() {
        tool_width(ui, c, visibility_label(visible))
    } else {
        25. + style.icon_padding()
    }
}

pub fn visibility_button(ui: &mut Ui, c: &crate::config::Config, visible: bool) -> Response {
    let label = visibility_label(visible);
    if super::styles::active(c).terminal_labels() {
        return tool_text(ui, c, label);
    }
    let (rect, button) = tool(ui, c, 25.);
    let stroke = (1., crate::theme::palette(c).accent);
    let center = rect.center();
    ui.painter().add(egui::epaint::EllipseShape::stroke(
        center,
        egui::vec2(7., 4.),
        stroke,
    ));
    ui.painter().circle_filled(center, 2., stroke.1);
    if visible {
        let delta = egui::vec2(7., -6.);
        ui.painter()
            .line_segment([center - delta, center + delta], stroke);
    }
    button.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), label)
    });
    button
}

pub fn tool_width(ui: &Ui, c: &crate::config::Config, label: &str) -> f32 {
    let style = super::styles::active(c);
    let text = style.button_label(tr(label));
    label_width(ui, [text.as_str()].into_iter(), style.button_margin())
}
pub fn tool_text(ui: &mut Ui, c: &crate::config::Config, label: &str) -> Response {
    choice_button(ui, c, label, false)
}

/// A ação principal de uma janela (`Salvar`, `Enviar`, `Confirmar`).
pub fn primary(ui: &mut Ui, c: &crate::config::Config, label: &str) -> Response {
    text_button(ui, c, label, ButtonKind::Primary, false, None)
}

pub fn choice_button(
    ui: &mut Ui,
    c: &crate::config::Config,
    label: &str,
    selected: bool,
) -> Response {
    tinted_choice_button(ui, c, label, selected, None)
}

pub fn tinted_choice_button(
    ui: &mut Ui,
    c: &crate::config::Config,
    label: &str,
    selected: bool,
    tint: Option<egui::Color32>,
) -> Response {
    text_button(ui, c, label, ButtonKind::Secondary, selected, tint)
}

fn text_button(
    ui: &mut Ui,
    c: &crate::config::Config,
    label: &str,
    kind: ButtonKind,
    selected: bool,
    tint: Option<egui::Color32>,
) -> Response {
    let label = tr(label);
    let style = super::styles::active(c);
    let color = style.button_text(crate::theme::palette(c), kind);
    let text = ui.painter().layout_no_wrap(
        style.button_label(label),
        egui::TextStyle::Button.resolve(ui.style()),
        color,
    );
    let (rect, response) =
        button_shape(ui, c, text.size().x + style.button_margin(), kind, selected);
    if let Some(color) = tint {
        ui.painter().rect_stroke(
            rect,
            style.button_radius(c),
            (1., color),
            egui::StrokeKind::Inside,
        );
    }
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), label)
    });
    ui.painter().galley(
        rect.center() - text.size() * 0.5,
        text,
        tint.unwrap_or(color),
    );
    response
}

pub fn marker(
    painter: &egui::Painter,
    control: &Response,
    config: &crate::config::Config,
    kind: Marker,
) {
    let p = crate::theme::palette(config);
    super::styles::active(config).paint_marker(painter, control.rect, p, kind, control.hovered());
}
pub fn diagnostics(
    ui: &mut Ui,
    c: &crate::config::Config,
    s: &crate::i18n::Strings,
    errors: usize,
    warnings: usize,
) -> Response {
    if c.toolbar_style == "ascii" {
        return tool_text(
            ui,
            c,
            &s.ascii_counts
                .replace("{errors}", &errors.to_string())
                .replace("{warnings}", &warnings.to_string()),
        );
    }
    let accent = crate::theme::palette(c).accent;
    let size = c.ui_font_size;
    let labels = [errors, warnings].map(|n| {
        ui.painter()
            .layout_no_wrap(n.to_string(), egui::FontId::monospace(size), accent)
    });
    let (rect, response) = tool(ui, c, labels[0].size().x + labels[1].size().x + size * 3.8);
    let mut center = rect.left_center() + vec2(size, 0.);
    let filled = c.toolbar_style == "filled";
    let mark = if filled {
        crate::theme::palette(c).bg
    } else {
        accent
    };
    let stroke = Stroke::new(1.3, mark);
    for (i, label) in labels.into_iter().enumerate() {
        let p = |x, y| center + vec2(x, y) * size;
        if i == 0 {
            if filled {
                ui.painter().circle_filled(center, size * 0.46, accent);
            } else {
                ui.painter().circle_stroke(center, size * 0.46, stroke);
            }
            for sign in [-1., 1.] {
                ui.painter()
                    .line_segment([p(-0.19, -0.19 * sign), p(0.19, 0.19 * sign)], stroke);
            }
        } else {
            glyph(
                ui,
                vec![p(0., -0.51), p(-0.52, 0.42), p(0.52, 0.42)],
                accent,
                filled,
            );
            ui.painter()
                .line_segment([p(0., -0.16), p(0., 0.1)], stroke);
            ui.painter().circle_filled(p(0., 0.26), 0.8, mark);
        }
        let width = label.size().x;
        ui.painter()
            .galley(p(0.78, 0.) - vec2(0., label.size().y * 0.5), label, accent);
        center.x += width + size * 1.9;
    }
    response
}
pub fn row(ui: &mut Ui, label: &str, chord: &str, state: Option<Option<bool>>) -> egui::Response {
    icon_row(ui, None, label, chord, state)
}

/// Uma linha de menu. O ícone ocupa a coluna da marca, e a marca tem
/// preferência; o terminal só mostra a marca.
pub fn icon_row(
    ui: &mut Ui,
    icon: Option<&str>,
    label: &str,
    chord: &str,
    state: Option<Option<bool>>,
) -> egui::Response {
    let label = tr(label);
    let (rect, r) = row_rect(ui);
    let highlighted = r.hovered() || r.has_focus();
    let (style, palette) = active_style(ui);
    let look = style.row_look(palette, highlighted, false, state);
    style.paint_row(ui.painter(), rect, palette, highlighted, false, state);
    if let Some(icon) =
        icon.filter(|_| style.has_shell() && !matches!(state, Some(Some(true) | None)))
    {
        let center = rect.left_center() + vec2(16., 0.);
        let place = egui::Rect::from_center_size(center, egui::Vec2::splat(16.));
        let color = if ui.is_enabled() {
            palette.soft
        } else {
            palette.muted
        };
        if style.blocks() {
            super::styles::blocks::item(ui.painter(), place, icon, 18., egui::Color32::WHITE);
        } else {
            super::icons::paint(ui.painter(), place, icon, 16., color);
        }
    }
    let font = row_font(ui);
    let mut label_rect = rect;
    if !chord.is_empty() {
        let color = if style.blocks() {
            egui::Color32::from_gray(222)
        } else if highlighted && look.text != palette.fg {
            look.text
        } else {
            ui.visuals().weak_text_color()
        };
        let value = ui.painter().text(
            rect.right_center() - egui::vec2(ROW_RIGHT, 0.),
            egui::Align2::RIGHT_CENTER,
            chord,
            egui::TextStyle::Small.resolve(ui.style()),
            color,
        );
        label_rect.max.x = value.left() - CHORD_GAP + ROW_RIGHT;
    }
    paint_row_text(ui, label_rect, &look, egui::WidgetText::from(label), &font);
    r
}

/// A letra das linhas de uma lista.
fn row_font(ui: &Ui) -> egui::FontId {
    egui::TextStyle::Body.resolve(ui.style())
}

/// A folga à direita das linhas de lista, depois da coluna do atalho.
const ROW_RIGHT: f32 = 8.;
/// O menor espaço entre o nome de uma linha e o atalho dela.
const CHORD_GAP: f32 = 24.;

/// Desenha o indicador e o nome de uma linha; devolve onde o nome começa.
fn paint_row_text(
    ui: &Ui,
    rect: egui::Rect,
    look: &super::styles::RowLook,
    label: egui::WidgetText,
    font: &egui::FontId,
) {
    let measure = |text: &str| {
        ui.painter()
            .layout_no_wrap(text.to_owned(), font.clone(), look.text)
            .size()
            .x
    };
    let left = rect.left() + look.inset;
    if !look.mark.is_empty() {
        ui.painter().text(
            egui::pos2(left, rect.center().y),
            egui::Align2::LEFT_CENTER,
            look.mark,
            font.clone(),
            look.mark_color,
        );
    }
    let x = left + measure(look.column);
    // O tema força uma cor de texto, que sumiria em uma linha realçada.
    let label = match label {
        egui::WidgetText::Text(text) => egui::RichText::new(text).color(look.text).into(),
        colored => colored,
    };
    let galley = label.into_galley(
        ui,
        Some(egui::TextWrapMode::Truncate),
        (rect.right() - x - ROW_RIGHT).max(0.),
        egui::FontSelection::FontId(font.clone()),
    );
    ui.painter().galley(
        egui::pos2(x, rect.center().y - galley.size().y * 0.5),
        galley,
        look.text,
    );
}

/// A largura de que uma linha precisa para mostrar `label` e `chord` sem se tocarem:
/// indicador, nome, espaço, atalho e folga.
pub fn row_width(ui: &Ui, label: &str, chord: &str) -> f32 {
    let label = tr(label);
    let (style, palette) = active_style(ui);
    let look = style.row_look(palette, false, false, None);
    let font = row_font(ui);
    let measure = |text: &str| {
        ui.painter()
            .layout_no_wrap(text.to_owned(), font.clone(), palette.fg)
            .size()
            .x
    };
    let chord = if chord.is_empty() {
        0.
    } else {
        CHORD_GAP + measure(chord)
    };
    (look.inset + measure(look.column) + measure(label) + chord + ROW_RIGHT + 6.).ceil()
}

/// A maior de `labels` como linhas de lista (veja `row_width`).
pub fn rows_width<'a>(ui: &Ui, labels: impl IntoIterator<Item = &'a str>) -> f32 {
    labels
        .into_iter()
        .map(|label| row_width(ui, label, ""))
        .fold(0., f32::max)
}

fn row_rect(ui: &mut Ui) -> (egui::Rect, Response) {
    let size = egui::vec2(ui.available_width(), row_height(ui));
    ui.allocate_exact_size(size, egui::Sense::click())
}

/// Uma opção de menu; `selected` marca o valor atual. `highlighted` é o cursor do
/// teclado (`None`: segue o mouse). `family` escreve o nome em outra fonte, para
/// escolher fontes.
pub fn option_row(
    ui: &mut Ui,
    label: &str,
    selected: bool,
    highlighted: Option<bool>,
    family: Option<egui::FontFamily>,
) -> Response {
    described_row(ui, label, false, selected, highlighted, family)
}
pub fn described_row(
    ui: &mut Ui,
    label: &str,
    default: bool,
    selected: bool,
    highlighted: Option<bool>,
    family: Option<egui::FontFamily>,
) -> Response {
    let label = tr(label);
    let (rect, r) = row_rect(ui);
    let highlighted = highlighted.unwrap_or_else(|| r.hovered());
    let (style, palette) = active_style(ui);
    let look = style.row_look(palette, highlighted, selected, None);
    style.paint_row(ui.painter(), rect, palette, highlighted, selected, None);
    let mut font = row_font(ui);
    let mut text = egui::RichText::new(label);
    if let Some(family) = family {
        font.family = family.clone();
        text = text.family(family);
    }
    let mut text_rect = rect;
    if default {
        let tag = if style.terminal_labels() {
            "[default]"
        } else {
            "default"
        };
        let tag_rect = ui.painter().text(
            rect.right_center() - egui::vec2(ui.spacing().button_padding.x, 0.),
            egui::Align2::RIGHT_CENTER,
            tag,
            egui::TextStyle::Small.resolve(ui.style()),
            look.text,
        );
        text_rect.max.x = tag_rect.left() - ui.spacing().button_padding.x;
    }
    paint_row_text(ui, text_rect, &look, text.into(), &font);
    r.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, selected, label)
    });
    r.on_hover_text(label)
}

/// Um menu desenhado pelo estilo ativo para `button`, que se percorre com o mouse e com
/// as setas e Enter. Devolve o índice escolhido.
pub fn options_popup(
    button: &Response,
    labels: &[&str],
    selected: Option<usize>,
    width: f32,
    default: Option<usize>,
    describe: impl Fn(usize) -> String,
) -> Option<usize> {
    let ctx = button.ctx.clone();

    let cursor_id = button.id.with("options_cursor");
    let last = labels.len().saturating_sub(1);
    let mut chosen = None;
    let popup = dropdown(button).width(width).show(|ui| {
        dropdown_spacing(ui);
        let default_width = default.and_then(|i| labels.get(i)).map_or(0., |label| {
            rows_width(ui, [*label]) + label_width(ui, ["[default]"].into_iter(), 12.)
        });
        let width = width
            .max(rows_width(ui, labels.iter().copied()).max(default_width) + 12.)
            .min(ctx.content_rect().width() - ui.spacing().window_margin.sum().x);
        let mut cursor = ui
            .data(|d| d.get_temp::<usize>(cursor_id))
            .unwrap_or(selected.unwrap_or(0))
            .min(last);
        let (up, down, enter) = if ctx.text_edit_focused() {
            (false, false, false)
        } else {
            ui.input_mut(|i| {
                (
                    i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp),
                    i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown),
                    i.consume_key(egui::Modifiers::NONE, egui::Key::Enter),
                )
            })
        };
        if up {
            cursor = cursor.saturating_sub(1);
        }
        if down {
            cursor = (cursor + 1).min(last);
        }
        let moved =
            ui.input(|i| i.pointer.delta() != egui::Vec2::ZERO || i.smooth_scroll_delta.y != 0.);
        let keyboard =
            up || down || (!moved && ui.data(|d| d.get_temp::<bool>(cursor_id)).unwrap_or(false));
        ui.data_mut(|d| d.insert_temp(cursor_id, keyboard));
        let inner = (width - ui.spacing().menu_margin.sum().x - 2.).max(40.);
        ui.set_width(inner);
        egui::ScrollArea::vertical()
            .max_height(240.)
            .show(ui, |ui| {
                ui.set_width((inner - 12.).max(32.));
                for (index, label) in labels.iter().enumerate() {
                    let row = described_row(
                        ui,
                        label,
                        default == Some(index),
                        selected == Some(index),
                        Some(index == cursor),
                        None,
                    );
                    if row.hovered() && !keyboard {
                        cursor = index;
                    }
                    if (up || down) && index == cursor {
                        row.scroll_to_me(None);
                    }
                    if row.clicked() || enter && index == cursor {
                        chosen = Some(index);
                        ui.close();
                    }
                }
            });
        if !labels.is_empty() {
            description(ui, describe(cursor));
        }
        ui.data_mut(|d| d.insert_temp(cursor_id, cursor));
    });
    match popup {
        // As teclas são da lista enquanto ela está aberta, e não do botão.
        Some(_) => ctx.memory_mut(|m| m.surrender_focus(button.id)),
        None => ctx.data_mut(|d| {
            d.remove::<usize>(cursor_id);
            d.remove::<bool>(cursor_id);
        }),
    }
    chosen
}

pub fn label_width<'a>(ui: &Ui, labels: impl Iterator<Item = &'a str>, padding: f32) -> f32 {
    let font = egui::TextStyle::Button.resolve(ui.style());
    labels
        .map(|name| {
            ui.painter()
                .layout_no_wrap(tr(name).into(), font.clone(), ui.visuals().text_color())
                .size()
                .x
                + padding
        })
        .fold(0., f32::max)
        .ceil()
}
/// Dá a um menu a largura da maior linha dele; as linhas ficam encostadas.
pub fn popup_width(ui: &mut Ui, labels: &[&str]) {
    ui.spacing_mut().item_spacing.y = 0.;
    ui.set_width(rows_width(ui, labels.iter().copied()));
}
pub fn item(ui: &mut Ui, label: &str) -> Response {
    row(ui, label, "", None)
}

#[test]
fn popup_row_accepts_clicks_at_the_far_edge() {
    use egui::{Context, Event, PointerButton, RawInput};
    let ctx = Context::default();
    let mut rect = egui::Rect::NOTHING;
    let mut clicked = false;
    let mut run = |events| {
        ctx.run_ui(
            RawInput {
                events,
                ..Default::default()
            },
            |ui| {
                ui.set_width(340.);
                let response = item(ui, &crate::i18n::Strings::default().save);
                rect = response.rect;
                clicked = response.clicked();
            },
        )
        .textures_delta
        .clear();
        (rect, clicked)
    };
    let (bounds, _) = run(vec![]);
    assert_eq!(bounds.width(), 340.);
    let pos = bounds.right_center() - vec2(2., 0.);
    let button = |pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    assert!(run(vec![Event::PointerMoved(pos), button(true), button(false)]).1);
}

fn endpoint_label(url: &str) -> &'static str {
    let local = url.trim().split_once("://").is_some_and(|(scheme, rest)| {
        let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
        let host = authority
            .rsplit('@')
            .next()
            .unwrap_or_default()
            .split(':')
            .next()
            .unwrap_or_default();
        (scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https"))
            && (host.eq_ignore_ascii_case("localhost") || host == "127.0.0.1")
    });
    if local {
        "Local / Offline"
    } else {
        "Remote API"
    }
}

pub fn chat_mode(c: &crate::config::Config) -> &'static str {
    if endpoint_label(&c.ai_base_url) == "Remote API" {
        "Remote API"
    } else {
        "Local"
    }
}

pub fn endpoint_badge(ui: &mut Ui, c: &crate::config::Config) {
    ui.label(
        egui::RichText::new(endpoint_label(&c.ai_base_url))
            .small()
            .strong()
            .background_color(ui.visuals().faint_bg_color),
    )
    .on_hover_text(&c.ai_base_url);
}

#[test]
fn endpoint_badge_checks_the_host() {
    for url in ["http://LOCALHOST:11434/v1", "https://127.0.0.1/"] {
        assert_eq!(endpoint_label(url), "Local / Offline");
    }
    for url in [
        "https://localhost.example",
        "http://localhost@remote",
        "https://remote/localhost",
    ] {
        assert_eq!(endpoint_label(url), "Remote API");
    }
}

#[derive(Default)]
pub struct Models {
    models: std::collections::BTreeMap<String, bool>,
    pending: Option<std::sync::mpsc::Receiver<Option<std::collections::BTreeMap<String, bool>>>>,
    source: String,
}
impl Models {
    pub fn refresh(&mut self, ctx: &egui::Context, c: &crate::config::Config) {
        self.source = c.ai_base_url.clone();
        self.models.clear();
        self.pending = None;
        if !c.has(Module::Ai) || self.source.trim().is_empty() {
            return;
        }
        let url = self.source.clone();
        let key = c.ai_api_key.clone();
        self.pending = Some(crate::integrations::background(ctx, move || {
            crate::integrations::ai::fetch_available_models(&url, &key)
        }));
    }
    pub fn selector(
        &mut self,
        ui: &mut Ui,
        c: &crate::config::Config,
        s: &crate::i18n::Strings,
        model: &mut String,
        width: f32,
    ) -> bool {
        let width = width - tool_width(ui, c, &s.ai_refresh) - ui.spacing().item_spacing.x;
        let changed = self.field(ui, c, s, model, width, true);
        if tool_text(ui, c, &s.ai_refresh).clicked() {
            self.refresh(ui.ctx(), c);
        }
        changed
    }
    pub fn field(
        &mut self,
        ui: &mut Ui,
        c: &crate::config::Config,
        s: &crate::i18n::Strings,
        model: &mut String,
        width: f32,
        show_usage: bool,
    ) -> bool {
        if self.source != c.ai_base_url {
            self.models.clear();
            self.pending = None;
            self.source = c.ai_base_url.clone();
        }
        if let Some(rx) = &self.pending
            && let Ok(models) = rx.try_recv()
        {
            self.models = models.unwrap_or_default();
            self.pending = None;
        }
        let width = width.max(24.);
        let badge = |id: &str, free: Option<bool>| {
            let stats = crate::integrations::ai::usage(id);
            let n = stats.prompt_tokens + stats.completion_tokens;
            let tokens = if n >= 1000 {
                format!("{:.1}k", n as f64 / 1000.)
            } else {
                n.to_string()
            };
            let detail = if free.unwrap_or(stats.is_free) {
                s.ai_free.clone()
            } else if let (Some(left), Some(limit)) =
                (stats.rate_limit_remaining, stats.rate_limit_limit)
            {
                s.ai_left
                    .replace("{remaining}", &left.to_string())
                    .replace("{limit}", &limit.to_string())
            } else {
                s.ai_daily.clone()
            };
            format!(
                "{}  {}",
                id,
                detail
                    .replace("{tokens}", &tokens)
                    .replace("{n}", &stats.requests.to_string())
            )
        };
        let label = badge(model, self.models.get(model).copied());
        let button = dropdown_button(ui, if show_usage { &label } else { model }, width)
            .on_hover_text(&label);
        let mut changed = false;
        dropdown(&button)
            .width(420_f32.min(ui.ctx().content_rect().width() - 24.))
            .show(|ui| {
                dropdown_spacing(ui);
                if self.pending.is_some() {
                    ui.weak(&s.ai_loading);
                } else if self.models.is_empty() {
                    ui.weak(&s.ai_offline);
                }
                ui.label(&s.ai_custom);
                let custom = ui.add(
                    field(ui, model)
                        .id_salt("custom_model")
                        .desired_width(f32::INFINITY),
                );
                changed |= custom.changed();
                if custom.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    ui.close();
                }
                let mut preview = model.clone();
                let default = crate::config::Config::default().ai_model;
                egui::ScrollArea::vertical().max_height(220.).show_rows(
                    ui,
                    row_height(ui),
                    self.models.len(),
                    |ui, range| {
                        for (id, free) in self.models.iter().skip(range.start).take(range.len()) {
                            let name = badge(id, Some(*free));
                            let row =
                                described_row(ui, &name, *id == default, id == model, None, None);
                            if row.hovered() {
                                preview.clone_from(id);
                            }
                            if row.clicked() {
                                *model = id.clone();
                                changed = true;
                                ui.close();
                            }
                        }
                    },
                );
                description(
                    ui,
                    format!("Send AI requests to the configured provider using {preview}."),
                );
            });
        changed
    }
}

/// A força da marca de um salto, alguns segundos depois dele: inteira por um instante,
/// para o olho achá-la, e depois sumindo.
pub fn jump_glow(seconds: f64) -> Option<f32> {
    let glow = 1. - ((seconds - 0.7) / 1.5).max(0.) as f32;
    (glow > 0.).then_some(glow)
}

pub fn hover_scrollbar(ui: &mut Ui, width: f32) {
    let scroll = &mut ui.spacing_mut().scroll;
    scroll.floating = true;
    scroll.floating_allocated_width = 0.;
    scroll.bar_width = width;
    scroll.floating_width = width;
    scroll.dormant_background_opacity = 0.;
    scroll.dormant_handle_opacity = 0.;
    scroll.active_handle_opacity = 0.;
    scroll.active_background_opacity = 0.;
    scroll.interact_handle_opacity = 1.;
}

// Pinta cada pixel do fundo uma vez e deixa os recortes transparentes, em ordem.
/// Preenche o espaço entre cada canto escolhido de `rect` (`[nw, ne, se, sw]`) e o seu
/// arco de raio `radius`, para um conteúdo quadrado ganhar cantos redondos.
pub fn corner_masks(
    rect: egui::Rect,
    radius: f32,
    color: egui::Color32,
    corners: [bool; 4],
) -> Shape {
    use std::f32::consts::{FRAC_PI_2, PI};
    let r = radius.min(rect.width() * 0.5).min(rect.height() * 0.5);
    if r < 0.5 || color.a() == 0 {
        return Shape::Noop;
    }
    let specs = [
        (rect.left_top(), egui::vec2(r, r), PI),
        (rect.right_top(), egui::vec2(-r, r), PI + FRAC_PI_2),
        (rect.right_bottom(), egui::vec2(-r, -r), 0.),
        (rect.left_bottom(), egui::vec2(r, -r), FRAC_PI_2),
    ];
    let mut mesh = egui::Mesh::default();
    let steps = 8;
    for ((corner, offset, start), on) in specs.into_iter().zip(corners) {
        if !on {
            continue;
        }
        let center = corner + offset;
        let base = mesh.vertices.len() as u32;
        mesh.colored_vertex(corner, color);
        for i in 0..=steps {
            let a = start + FRAC_PI_2 * i as f32 / steps as f32;
            mesh.colored_vertex(center + r * egui::vec2(a.cos(), a.sin()), color);
        }
        for i in 1..=steps {
            mesh.add_triangle(base, base + i, base + i + 1);
        }
    }
    Shape::mesh(mesh)
}

/// Pinta `area` em retângulos que deixam os buracos de fora.
pub fn background_regions(
    area: egui::Rect,
    holes: impl IntoIterator<Item = egui::Rect>,
    paint: impl FnMut(egui::Rect),
) {
    let mut parts = vec![area];
    for hole in holes {
        parts = parts
            .into_iter()
            .flat_map(|part| {
                let cut = part.intersect(hole);
                if !cut.is_positive() {
                    return [Some(part), None, None, None];
                }
                let (top, rest) = part.split_top_bottom_at_y(cut.top());
                let (row, bottom) = rest.split_top_bottom_at_y(cut.bottom());
                let left = row.split_left_right_at_x(cut.left()).0;
                let right = row.split_left_right_at_x(cut.right()).1;
                [top, left, right, bottom].map(|r| r.is_positive().then_some(r))
            })
            .flatten()
            .collect();
    }
    parts
        .into_iter()
        .filter(|r| r.is_positive())
        .for_each(paint);
}

#[test]
fn backgrounds_leave_out_holes_in_any_order() {
    let rect =
        |x: f32, y: f32, w: f32, h: f32| egui::Rect::from_min_size(egui::pos2(x, y), vec2(w, h));
    let holes = [
        rect(60., 10., 30., 80.),
        rect(10., 20., 40., 30.),
        rect(10., 55., 40., 60.),
    ];
    let mut painted = 0.;
    background_regions(rect(0., 0., 100., 100.), holes, |part| {
        assert!(
            holes
                .iter()
                .all(|hole| !part.intersect(*hole).is_positive())
        );
        painted += part.area();
    });
    assert_eq!(painted, 10000. - 2400. - 1200. - 1800.);
}

pub fn background_around(
    area: egui::Rect,
    holes: impl IntoIterator<Item = egui::Rect>,
    color: egui::Color32,
) -> Shape {
    let mut shapes = Vec::new();
    background_regions(area, holes, |rect| {
        shapes.push(Shape::rect_filled(rect, 0., color))
    });
    Shape::Vec(shapes)
}

#[test]
fn every_row_family_shares_the_style_row_height() {
    for style in &crate::ui::styles::names() {
        let style = style.as_str();
        let c = crate::config::Config {
            ui_style: style.into(),
            editor_font_size: 30.,
            ..Default::default()
        };
        let ctx = egui::Context::default();
        crate::ui::styles::apply(&ctx, &c, egui::FontFamily::Proportional);
        let expected = super::styles::active(&c).row_height(&c);
        let p = crate::theme::palette(&c);
        let mut heights = Vec::new();
        let mut widths = (0., 0.);
        ctx.run_ui(egui::RawInput::default(), |ui| {
            sync_style(ui.ctx(), &c);
            heights.push(
                row(ui, "Git Source Control", "F10", Some(Some(true)))
                    .rect
                    .height(),
            );
            heights.push(option_row(ui, "Option", true, None, None).rect.height());
            heights.push(tab(ui, p, "main.tex", true).rect.height());
            heights.push(tool(ui, &c, 20.).0.height());
            heights.push(dropdown_button(ui, "Value", 120.).rect.height());
            widths = (
                row_width(ui, "Git Source Control", "F10"),
                row_width(ui, "Git Source Control", ""),
            );
        })
        .textures_delta
        .clear();
        // Não depende do tamanho da fonte do editor; uma linha da grade em toda parte.
        assert!(
            heights.iter().all(|h| (h - expected).abs() < 0.5),
            "{style}: {heights:?} vs {expected}"
        );
        // A coluna do atalho acrescenta espaço em vez de cobrir o nome.
        assert!(widths.0 > widths.1 + 24., "{widths:?}");
    }
}

pub fn dropdown(button: &Response) -> egui::Popup<'_> {
    let (style, p) = active_style_in(&button.ctx);
    let frame = style.popup_frame(&button.ctx.global_style(), p);
    let frame = if style.blocks() {
        frame
    } else {
        frame.stroke((
            1.,
            if style.has_shell() {
                p.strong
            } else {
                p.border
            },
        ))
    };
    egui::Popup::menu(button)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .frame(frame)
}
pub fn dropdown_spacing(ui: &mut Ui) {
    let (style, _) = active_style(ui);
    if style.blocks() {
        super::styles::blocks::settings_visuals(ui.visuals_mut());
    }
    ui.spacing_mut().item_spacing.y = if style.terminal_labels() || style.code() {
        1.
    } else {
        row_height(ui) * 0.12
    };
}
pub fn divider(ui: &mut Ui) {
    let (_, p) = active_style(ui);
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), row_height(ui) * 0.35),
        egui::Sense::hover(),
    );
    if active_style(ui).0.blocks() {
        ui.painter().hline(
            rect.x_range(),
            rect.center().y,
            (1., super::styles::blocks::IRON),
        );
        ui.painter().hline(
            rect.x_range(),
            rect.center().y + 1.,
            (1., egui::Color32::WHITE),
        );
    } else {
        pane_separator(ui, [rect.left_center(), rect.right_center()], p, 1.);
    }
}
/// O nome de um grupo de linhas, pequeno e apagado.
pub fn group_name(ui: &mut Ui, name: &str) {
    let (_, p) = active_style(ui);
    ui.horizontal(|ui| {
        ui.add_space(8.);
        ui.label(egui::RichText::new(tr(name)).small().color(p.muted));
    });
}
pub fn description(ui: &mut Ui, text: String) {
    divider(ui);
    ui.add(egui::Label::new(egui::RichText::new(crate::i18n::tr_message(&text)).weak()).wrap());
}

#[test]
fn dropdown_hover_description_and_selection() {
    use egui::{Event, PointerButton, Pos2};
    let ctx = egui::Context::default();
    let frame = |events| {
        let mut chosen = None;
        let mut out = ctx.run_ui(
            egui::RawInput {
                events,
                ..Default::default()
            },
            |ui| {
                let button = dropdown_button(ui, "Select", 240.);
                if let Some(i) = options_popup(
                    &button,
                    &["Alpha", "ç ã é 😀"],
                    Some(0),
                    240.,
                    Some(0),
                    |i| format!("Description {i}"),
                ) {
                    chosen = Some(i);
                }
            },
        );
        out.textures_delta.clear();
        let labels = out
            .shapes
            .iter()
            .filter_map(|s| {
                if let egui::Shape::Text(t) = &s.shape {
                    Some((t.galley.text().to_owned(), t.pos + egui::vec2(3., 4.)))
                } else {
                    None
                }
            })
            .collect::<Vec<_>>();
        (chosen, labels)
    };
    let click = |pos: Pos2| {
        let button = |pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        frame(vec![Event::PointerMoved(pos), button(true), button(false)])
    };
    let locate = |label: &str| {
        frame(vec![])
            .1
            .into_iter()
            .find(|(s, _)| s == label)
            .unwrap()
            .1
    };
    frame(vec![]);
    click(locate("Select"));
    frame(vec![]);
    let pos = locate("ç ã é 😀");
    let (_, labels) = frame(vec![Event::PointerMoved(pos)]);
    assert!(
        labels.iter().any(|(s, _)| s == "Description 1"),
        "{labels:?}"
    );
    assert_eq!(click(pos).0, Some(1));
    assert!(!frame(vec![]).1.iter().any(|(s, _)| s == "Alpha"));
}
