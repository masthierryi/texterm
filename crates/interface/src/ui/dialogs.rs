//! As peças de toda janela que se abre sobre o editor.
//!
//! Ideia central: cabeçalho, conteúdo e rodapé são sempre os mesmos, com Esc e Enter
//! fazendo o de sempre; uma janela nova só escreve o seu conteúdo. A que precisa de
//! resposta não tem o X. Entra: o título e quem desenha. Sai: a escolha.
use super::{styles, widgets};
use crate::i18n::tr;
use crate::{config::Config, theme};
use egui::{Context, Id, Ui};

pub const HOST_WARNING: &str =
    "Host compile · trusted collaborators only. Partial hardening, not an OS sandbox.";

pub fn invite_field(
    ui: &mut Ui,
    c: &Config,
    text: &mut String,
    visible: &mut bool,
) -> egui::Response {
    ui.horizontal_top(|ui| {
        let width = ui.available_width()
            - widgets::visibility_width(ui, c, *visible)
            - ui.spacing().item_spacing.x;
        let input = if *visible {
            egui::TextEdit::multiline(text).desired_rows(2)
        } else {
            widgets::field(ui, text).password(true)
        };
        let field = ui.add(
            input
                .id_salt("join_invite")
                .hint_text(tr("Paste texterm:// invite..."))
                .char_limit(512)
                .desired_width(width.max(1.)),
        );
        let button = widgets::visibility_button(ui, c, *visible).on_hover_text(if *visible {
            "Hide invite"
        } else {
            "Show invite"
        });
        if button.clicked() {
            *visible = !*visible;
            field.request_focus();
        }
        button
    })
    .inner
}

#[test]
fn invite_visibility_keeps_unicode_text() {
    for style in &crate::ui::styles::names() {
        let style = style.as_str();
        let c = Config {
            ui_style: style.into(),
            ..Default::default()
        };
        let ctx = Context::default();
        let original = format!("texterm://ç ã é 😀{}", "x".repeat(300));
        let mut text = original.clone();
        let mut visible = false;
        let mut pos = egui::Pos2::ZERO;
        for step in 0..6 {
            let mut input = egui::RawInput::default();
            if step % 3 != 0 {
                input.events.push(egui::Event::PointerMoved(pos));
                input.events.push(egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: step % 3 == 1,
                    modifiers: Default::default(),
                });
            }
            let mut output = ctx.run_ui(input, |ui| {
                ui.set_width(440.);
                pos = invite_field(ui, &c, &mut text, &mut visible).rect.center();
            });
            output.textures_delta.clear();
            assert_eq!(visible, (2..5).contains(&step), "{style} step {step}");
            assert_eq!(text, original);
        }
    }
}

pub fn modal_shell<R>(
    ctx: &Context,
    c: &Config,
    id: &str,
    title: &str,
    body: impl FnOnce(&mut Ui) -> R,
) -> egui::ModalResponse<R> {
    let width = (c.ui_font_size * 36.).clamp(440., 620.);
    sized_modal(ctx, c, id, title, width, body)
}

/// Uma pergunta que precisa de resposta: sem o botão de fechar.
pub fn must_answer<R>(
    ctx: &Context,
    c: &Config,
    id: &str,
    title: &str,
    body: impl FnOnce(&mut Ui) -> R,
) -> egui::ModalResponse<R> {
    let width = (c.ui_font_size * 36.).clamp(440., 620.);
    window(ctx, c, id, width, |ui| {
        ui.heading(tr(title));
        widgets::divider(ui);
        body(ui)
    })
}

/// `width` é o máximo que a janela ocupa.
pub fn sized_modal<R>(
    ctx: &Context,
    c: &Config,
    id: &str,
    title: &str,
    width: f32,
    body: impl FnOnce(&mut Ui) -> R,
) -> egui::ModalResponse<R> {
    window(ctx, c, id, width, |ui| {
        modal_head(ui, c, title, |_| ());
        body(ui)
    })
}

fn window<R>(
    ctx: &Context,
    c: &Config,
    id: &str,
    width: f32,
    body: impl FnOnce(&mut Ui) -> R,
) -> egui::ModalResponse<R> {
    let p = theme::palette(c);
    let style = styles::active(c);
    super::help_modals::modal(Id::new(id))
        .frame(
            style
                .modal_frame(&ctx.global_style(), p)
                .stroke(if style.blocks() {
                    (3., styles::blocks::IRON)
                } else {
                    (1., p.border)
                }),
        )
        .show(ctx, |ui| {
            ui.set_width(
                (ctx.content_rect().width() - 4. * style.row_height(c))
                    .clamp(230., width.max(230.)),
            );
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
            ui.spacing_mut().item_spacing.y =
                style.row_height(c) * if style.terminal_labels() { 0.2 } else { 0.4 };
            body(ui)
        })
}

/// O título, os botões da janela e o que a fecha. Uma janela responde ao
/// fechar como responde ao Esc: por `should_close`.
pub fn modal_head(ui: &mut Ui, c: &Config, title: &str, buttons: impl FnOnce(&mut Ui)) {
    let style = styles::active(c);
    let height = style.row_height(c);
    if style.code() || style.blocks() {
        let bar = egui::Rect::from_min_size(
            ui.next_widget_position(),
            egui::vec2(ui.available_width(), height),
        );
        if style.blocks() {
            ui.painter().add(styles::blocks::wood(
                ui.painter(),
                bar.expand(8.),
                !theme::palette(c).is_dark(),
            ));
        } else {
            ui.painter()
                .rect_filled(bar.expand(8.), c.corner_radius, theme::palette(c).frame);
        }
    }
    ui.allocate_ui_with_layout(
        egui::vec2(ui.available_width(), height),
        egui::Layout::right_to_left(egui::Align::Center),
        |ui| {
            if super::shell::head_button(ui, c, "close", "Close", false).clicked() {
                ui.close();
            }
            buttons(ui);
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                let text = egui::RichText::new(tr(title)).heading();
                ui.add(egui::Label::new(text).truncate().selectable(false));
            });
        },
    );
    widgets::divider(ui);
}

/// O que uma janela mostra quando não há nada a mostrar: o que é, por quê e a
/// única coisa a fazer. Diz se o botão foi usado.
pub fn nothing_yet(ui: &mut Ui, c: &Config, icon: &str, title: &str, why: &str, act: &str) -> bool {
    let p = theme::palette(c);
    ui.vertical_centered(|ui| {
        ui.add_space(ui.available_height().min(420.) * 0.22);
        if !styles::active(c).terminal_labels() {
            let (rect, _) = ui.allocate_exact_size(egui::Vec2::splat(44.), egui::Sense::hover());
            super::icons::paint(ui.painter(), rect, icon, 36., p.muted);
        }
        ui.add_space(6.);
        ui.heading(tr(title));
        let why = egui::RichText::new(tr(why)).color(p.soft);
        ui.add(egui::Label::new(why).wrap());
        ui.add_space(10.);
        !act.is_empty() && widgets::primary(ui, c, act).clicked()
    })
    .inner
}
pub fn modal_callout(ui: &mut Ui, c: &Config, warning: bool, body: impl FnOnce(&mut Ui)) {
    let p = theme::palette(c);
    let tint = if warning { p.warning } else { p.accent };
    let style = styles::active(c);
    let light_card = style.blocks() && ui.visuals().text_color() == styles::blocks::INK;
    if light_card || style.has_shell() && !warning {
        let (fill, border) = if light_card && warning {
            (
                egui::Color32::from_rgb(239, 211, 155),
                egui::Color32::from_rgb(116, 76, 28),
            )
        } else if light_card {
            (ui.visuals().extreme_bg_color, styles::blocks::IRON)
        } else {
            (p.bg, p.border)
        };
        egui::Frame::new()
            .fill(fill)
            .stroke((1., border))
            .corner_radius(if style.blocks() { 0 } else { 8 })
            .inner_margin(10)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                body(ui);
            });
        return;
    }
    egui::Frame::new()
        .fill(p.bg.lerp_to_gamma(tint, 0.08))
        .stroke((1., tint))
        .corner_radius(style.button_radius(c))
        .inner_margin(ui.spacing().button_padding)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.visuals_mut().override_text_color = Some(tint);
            body(ui);
        });
}
/// Nomes um embaixo do outro. Uma lista longa termina em quantos faltam.
pub fn dot_list(ui: &mut Ui, names: impl ExactSizeIterator<Item = String>) {
    const SHOWN: usize = 12;
    let rest = names.len().saturating_sub(SHOWN);
    for name in names.take(SHOWN) {
        ui.add(egui::Label::new(format!("•  {name}")).truncate());
    }
    if rest > 0 {
        ui.label(tr("and {} more").replace("{}", &rest.to_string()));
    }
}

/// Uma resposta que diz o que faz. Para perguntas em que um clique errado custa texto,
/// um botão curto não basta.
pub fn explained_choice(ui: &mut Ui, c: &Config, title: &str, detail: &str) -> bool {
    let p = theme::palette(c);
    let style = styles::active(c);
    let mut frame = card(ui, c).fill(p.bg).begin(ui);
    {
        let ui = &mut frame.content_ui;
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 3.;
        ui.visuals_mut().override_text_color = Some(p.fg);
        ui.add(egui::Label::new(egui::RichText::new(tr(title)).strong()).selectable(false));
        let text = egui::RichText::new(tr(detail)).color(p.soft);
        ui.add(egui::Label::new(text).wrap().selectable(false));
    }
    let rect = frame.allocate_space(ui).rect;
    let response = ui
        .interact(rect, ui.id().with(title), egui::Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    if response.hovered() || response.has_focus() {
        frame.frame.stroke = (1.5, p.accent).into();
        frame.frame.fill = p.bg.lerp_to_gamma(p.accent, 0.08);
        frame.frame.corner_radius = style.button_radius(c).into();
    }
    frame.paint(ui);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, tr(title)));
    response.clicked()
}

pub fn card(ui: &Ui, c: &Config) -> egui::Frame {
    let style = styles::active(c);
    let p = theme::palette(c);
    egui::Frame::new()
        .fill(p.surface)
        .stroke((1., p.border))
        .inner_margin(ui.spacing().button_padding.x)
        .corner_radius(style.button_radius(c))
}

/// Uma etiqueta de uma linha: um estado ou algo que sai com um clique.
pub fn tag(
    ui: &mut Ui,
    c: &Config,
    text: &str,
    color: egui::Color32,
    interactive: bool,
) -> egui::Response {
    let style = styles::active(c);
    let p = theme::palette(c);
    let sense = if interactive {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let text = style.button_label(text);
    let button = if style.terminal_labels() {
        egui::Button::new(egui::RichText::new(text).monospace().color(color)).frame(false)
    } else {
        let font = super::fonts::medium(ui.ctx(), c.ui_font_size * 12. / 13.);
        egui::Button::new(egui::RichText::new(text).font(font).color(color))
            .fill(p.panel.lerp_to_gamma(p.fg, 0.08).to_opaque())
            .stroke(egui::Stroke::NONE)
            .corner_radius(6)
    };
    // Sem um `scope`: dentro dele a etiqueta não passa para a linha seguinte.
    let before = ui.spacing().clone();
    ui.spacing_mut().button_padding = egui::vec2(8., 3.);
    ui.spacing_mut().interact_size.y = 0.;
    let response = ui.add(button.truncate().sense(sense));
    *ui.spacing_mut() = before;
    response
}

/// Consome o Enter antes de o TextEdit o ver. Shift+Enter fica com o editor.
pub fn submit_enter(ui: &Ui, id: Id) -> bool {
    ui.is_enabled()
        && ui.memory(|m| m.has_focus(id))
        && ui.input_mut(|input| {
            let before = input.events.len();
            input.events.retain(|event| {
                !matches!(event, egui::Event::Key {
            key: egui::Key::Enter, pressed: true, modifiers, ..
        } if modifiers.is_none())
            });
            input.events.len() != before
        })
}

pub fn confirm_discard(
    ctx: &Context,
    c: &Config,
    id: &str,
    title: &str,
    detail: &str,
    danger: &str,
    cancel: &str,
) -> Option<bool> {
    let modal = modal_shell(ctx, c, id, title, |ui| {
        modal_callout(ui, c, true, |ui| {
            ui.label(tr(detail));
        });
        Footer {
            danger,
            cancel,
            esc: true,
            ..Default::default()
        }
        .modal_footer(ui, c)
    });
    match modal.inner {
        Some(Choice::Danger) => Some(true),
        Some(_) => Some(false),
        None => modal.should_close().then_some(false),
    }
}

pub fn badge(ui: &mut Ui, c: &Config, text: &str) {
    tag(ui, c, text, theme::palette(c).soft, false);
}
#[derive(Default)]
pub struct Footer<'a> {
    pub danger: &'a str,
    pub cancel: &'a str,
    pub primary: &'a str,
    #[allow(dead_code)]
    pub enter: bool,
    #[allow(dead_code)]
    pub esc: bool,
    pub blocked: bool,
}
#[derive(PartialEq, Clone, Copy)]
pub enum Choice {
    Primary,
    Danger,
    Cancel,
}
impl Footer<'_> {
    pub fn modal_footer(self, ui: &mut Ui, c: &Config) -> Option<Choice> {
        widgets::divider(ui);
        let mut result = None;
        let danger = |ui: &mut Ui| {
            if !self.danger.is_empty()
                && widgets::tinted_choice_button(
                    ui,
                    c,
                    self.danger,
                    false,
                    Some(theme::palette(c).error),
                )
                .clicked()
            {
                Some(Choice::Danger)
            } else {
                None
            }
        };
        let width = [self.danger, self.cancel, self.primary]
            .into_iter()
            .filter(|v| !v.is_empty())
            .map(|v| widgets::tool_width(ui, c, v) + ui.spacing().item_spacing.x)
            .sum::<f32>();
        let stacked = width > ui.available_width();
        if stacked {
            result = danger(ui);
        }
        ui.horizontal(|ui| {
            if !stacked {
                result = danger(ui);
            }
            ui.with_layout(
                egui::Layout::right_to_left(egui::Align::Center).with_main_wrap(true),
                |ui| {
                    if !self.primary.is_empty()
                        && ui
                            .add_enabled_ui(!self.blocked, |ui| {
                                widgets::primary(ui, c, self.primary)
                            })
                            .inner
                            .clicked()
                    {
                        result = Some(Choice::Primary);
                    }
                    if !self.cancel.is_empty()
                        && widgets::tool_text(ui, c, self.cancel.trim_end_matches(" (Esc)"))
                            .clicked()
                    {
                        result = Some(Choice::Cancel);
                    }
                },
            );
        });
        result
    }
}
