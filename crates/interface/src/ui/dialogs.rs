//! The pieces of every window that opens over the editor.
//!
//! The idea: header, content and footer are always the same, with Esc and Enter doing the
//! usual; a new window only writes its content. The one that needs an answer has no X.
//! In: the title and who draws. Out: the choice.
use super::{styles, widgets};
use crate::i18n::tr;
use crate::{config::Config, theme};
use egui::{Context, Id, Ui};

pub const HOST_WARNING: &str = "A build runs the documents of the guests as your user. This is not a sandbox: allow only people you trust.";

/// The invite, hidden until asked for. Gives back the field and the button that shows it.
pub fn invite_field(
    ui: &mut Ui,
    c: &Config,
    text: &mut String,
    visible: &mut bool,
) -> [egui::Response; 2] {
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
                .id(Id::new("join_invite"))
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
        [field, button]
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
                pos = invite_field(ui, &c, &mut text, &mut visible)[1]
                    .rect
                    .center();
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

/// A question that needs an answer: without the close button.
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

/// `width` is the most the window takes.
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
    let mut frame = style.modal_frame(&ctx.global_style(), p);
    if !style.skin().look().detail.are_frames_whole {
        frame = frame.stroke((1., p.border));
    }
    super::help_modals::modal(Id::new(id))
        .frame(frame)
        .show(ctx, |ui| {
            ui.set_width(
                (ctx.content_rect().width() - 4. * style.row_height(c))
                    .clamp(230., width.max(230.)),
            );
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
            ui.spacing_mut().item_spacing.y =
                style.row_height(c) * if style.is_terminal() { 0.2 } else { 0.4 };
            body(ui)
        })
}

/// The title, the buttons of the window and what closes it. A window answers to closing
/// as it answers to Esc: through `should_close`.
pub fn modal_head(ui: &mut Ui, c: &Config, title: &str, buttons: impl FnOnce(&mut Ui)) {
    let style = styles::active(c);
    let height = style.row_height(c);
    let size = egui::vec2(ui.available_width(), height);
    let band = egui::Rect::from_min_size(ui.next_widget_position(), size).expand(8.);
    let p = theme::palette(c);
    let painter = ui.painter();
    let brush = styles::graphic::Brush { painter, p };
    style.skin().modal_head(brush, band, c.corner_radius);
    ui.allocate_ui_with_layout(
        size,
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

/// What a window shows when there is nothing to show: what it is, why and the only thing
/// to do. Says whether the button was used.
pub fn nothing_yet(ui: &mut Ui, c: &Config, icon: &str, title: &str, why: &str, act: &str) -> bool {
    let p = theme::palette(c);
    ui.vertical_centered(|ui| {
        ui.add_space(ui.available_height().min(420.) * 0.22);
        if !styles::active(c).is_terminal() {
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
    // In a window with an ink of its own, the card is of that window and not of the theme.
    let detail = style.skin().look().detail;
    let is_own = detail.has_own_ink && ui.visuals().text_color() != p.fg;
    if is_own || !style.is_terminal() && !warning {
        // A plain card: color is for what asks for attention.
        let (fill, border) = match warning {
            true => (
                egui::Color32::from_rgb(239, 211, 155),
                egui::Color32::from_rgb(116, 76, 28),
            ),
            false if is_own => (
                ui.visuals().extreme_bg_color,
                ui.visuals().widgets.inactive.bg_stroke.color,
            ),
            false => (p.bg, p.border),
        };
        egui::Frame::new()
            .fill(fill)
            .stroke((1., border))
            .corner_radius(detail.card)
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
/// Names one below the other. A long list ends with how many are missing.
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

/// An answer that says what it does. For questions in which a wrong click costs text, a
/// short button is not enough.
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

/// A label of one line: a state or something that leaves with a click.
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
    let button = if style.is_terminal() {
        egui::Button::new(egui::RichText::new(text).monospace().color(color)).frame(false)
    } else {
        let font = super::fonts::medium(ui.ctx(), c.ui_font_size * 12. / 13.);
        egui::Button::new(egui::RichText::new(text).font(font).color(color))
            .fill(p.panel.lerp_to_gamma(p.fg, 0.08).to_opaque())
            .stroke(egui::Stroke::NONE)
            .corner_radius(6)
    };
    // Without a `scope`: inside it the label does not go to the next line.
    let before = ui.spacing().clone();
    ui.spacing_mut().button_padding = egui::vec2(8., 3.);
    ui.spacing_mut().interact_size.y = 0.;
    let response = ui.add(button.truncate().sense(sense));
    *ui.spacing_mut() = before;
    response
}

/// Consumes Enter before the TextEdit sees it. Shift+Enter stays with the editor.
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
