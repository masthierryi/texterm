//! The comments of the margin: the balloon, the panel and the replies.
//!
//! The idea: the conversation is tied to a stretch and appears beside it; if the stretch
//! was deleted, it goes on in the panel and says so. In: clicks on the margin. Out:
//! actions in the journal of comments.
use super::{
    Collaboration, Config, DocumentBuffer,
    chat::{Places, message, pick_call, type_at_end},
};
use crate::i18n::tr;
use crate::{
    editor::buffer::replica::Thread,
    theme,
    ui::{dialogs, shell, styles, widgets},
};
use egui::{Context, Id, Pos2, Ui};

pub(super) struct ReviewPanel {
    file: String,
    row: usize,
    position: Pos2,
    rect: Option<egui::Rect>,
    reply: Option<String>,
    draft: String,
    /// The chosen line in the list that `@` opens.
    choice: usize,
    focus: bool,
    confirm: bool,
}

impl ReviewPanel {
    fn dismiss(&mut self) -> bool {
        self.confirm = !self.draft.is_empty();
        self.draft.is_empty()
    }
}

/// Where one writes, with the list of people that `@` opens. Says whether Enter sent it.
fn review_input(ui: &mut Ui, panel: &mut ReviewPanel, people: &Places, hint: &str) -> bool {
    let ReviewPanel {
        draft,
        choice,
        focus,
        ..
    } = panel;
    let id = ui.make_persistent_id("review-draft");
    let has_focus = ui.memory(|m| m.has_focus(id));
    if pick_call(ui, draft, choice, people, has_focus) | std::mem::take(focus) {
        type_at_end(ui.ctx(), id, draft);
    }
    let submit = dialogs::submit_enter(ui, id);
    egui::ScrollArea::vertical()
        .id_salt("review-draft-scroll")
        .max_height(ui.text_style_height(&egui::TextStyle::Body) * 5.)
        .min_scrolled_height(0.)
        .show(ui, |ui| {
            ui.add(
                egui::TextEdit::multiline(draft)
                    .id(id)
                    .hint_text(hint)
                    .desired_rows(2)
                    .desired_width(f32::INFINITY)
                    .char_limit(2048),
            );
        });
    submit
}

fn submit_label(c: &Config, replying: bool) -> &'static str {
    if replying {
        styles::active(c).symbol("↩ Reply", "<- Reply")
    } else {
        "Add comment"
    }
}

fn avatar(ui: &mut Ui, c: &Config, author: &str) {
    let p = theme::palette(c);
    let style = styles::active(c);
    let initial = author
        .trim()
        .chars()
        .next()
        .unwrap_or('?')
        .to_uppercase()
        .to_string();
    if style.terminal_labels() {
        dialogs::badge(ui, c, &initial);
    } else {
        let (rect, _) =
            ui.allocate_exact_size(egui::Vec2::splat(style.row_height(c)), egui::Sense::hover());
        ui.painter().circle(
            rect.center(),
            rect.width() * 0.5,
            p.bg.lerp_to_gamma(p.accent, 0.15),
            (1., p.border),
        );
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            initial,
            egui::TextStyle::Button.resolve(ui.style()),
            p.accent,
        );
    }
}

fn status(ui: &mut Ui, c: &Config, t: &Thread) {
    let p = theme::palette(c);
    let style = styles::active(c);
    let (text, color) = if t.span.is_none() {
        ("Orphaned", p.warning)
    } else if t.resolved {
        (style.symbol("✓ Resolved", "Resolved"), p.comment)
    } else {
        (style.symbol("• Open", "Open"), p.environment)
    };
    dialogs::tag(ui, c, text, color, false);
}

fn header(ui: &mut Ui, c: &Config, thread: Option<&Thread>, pinned: bool) -> bool {
    let mut close = false;
    ui.horizontal(|ui| {
        ui.strong(tr("Review"));
        if let Some(t) = thread {
            status(ui, c, t);
        }
        if pinned {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                close = shell::head_button(ui, c, "close", "Close", false).clicked();
            });
        }
    });
    widgets::divider(ui);
    close
}

/// The words that leave and the ones that enter.
fn change(ui: &mut Ui, c: &Config, before: &str, after: &str) {
    let p = theme::palette(c);
    for (text, color, is_gone) in [(before, p.error, true), (after, p.success, false)] {
        let text = egui::RichText::new(text.trim_end())
            .monospace()
            .color(color);
        let text = if is_gone { text.strikethrough() } else { text };
        ui.add(egui::Label::new(text).wrap());
    }
}

/// What a message says as a quotation: `> ` before each line, without what it quoted.
fn quoted(body: &str) -> String {
    let own = body.lines().filter(|line| !line.starts_with('>'));
    let own: Vec<_> = own.filter(|line| !line.trim().is_empty()).collect();
    let mut text = own.join("\n");
    if let Some((end, _)) = text.char_indices().nth(QUOTE) {
        text.truncate(end);
        text.push('…');
    }
    let lines = text.lines().map(|line| format!("> {line}\n"));
    lines.collect()
}

/// The characters of a quotation.
const QUOTE: usize = 280;

/// A message: who, the button that quotes it, and the text with its quotations apart.
/// Gives back the quotation asked for.
fn said(
    ui: &mut Ui,
    c: &Config,
    people: &mut Places,
    (author, body): &(String, String),
    writable: bool,
) -> Option<String> {
    let p = theme::palette(c);
    let mut quote = None;
    ui.horizontal(|ui| {
        avatar(ui, c, author);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if writable && shell::head_button(ui, c, "quote", "Quote", false).clicked() {
                quote = Some(quoted(body));
            }
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.add(egui::Label::new(egui::RichText::new(author).strong()).truncate());
            });
        });
    });
    // The lines of text are not as tall as a button.
    let button_height = std::mem::take(&mut ui.spacing_mut().interact_size.y);
    for line in body.lines() {
        let Some(line) = line.strip_prefix('>') else {
            message(ui, people, line, p.accent);
            continue;
        };
        let margin = egui::Margin {
            left: 8,
            ..Default::default()
        };
        let place = egui::Frame::new().inner_margin(margin).show(ui, |ui| {
            ui.visuals_mut().override_text_color = Some(p.soft);
            message(ui, people, line.trim_start(), p.soft);
        });
        let place = place.response.rect;
        ui.painter()
            .vline(place.left() + 2., place.y_range(), (2., p.accent));
    }
    ui.spacing_mut().interact_size.y = button_height;
    quote
}

/// The messages, with a line between two of them, and then the actions. Gives back the
/// quotation asked for.
fn thread_card(
    ui: &mut Ui,
    c: &Config,
    people: &mut Places,
    (t, before): (&Thread, &str),
    (multiple, writable): (bool, bool),
    actions: impl FnOnce(&mut Ui),
) -> Option<String> {
    let mut quote = None;
    // Only a conversation among others needs a box around it.
    let frame = match multiple {
        true => dialogs::card(ui, c),
        false => egui::Frame::NONE,
    };
    frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        if multiple {
            status(ui, c, t);
        }
        for (i, said_by) in t.messages.iter().enumerate() {
            if i > 0 {
                widgets::divider(ui);
            }
            quote = said(ui, c, people, said_by, writable).or(quote.take());
        }
        if let Some(after) = t.suggestion.as_ref().filter(|_| !t.resolved) {
            change(ui, c, before, after);
        }
        actions(ui);
    });
    quote
}

fn popover(
    ctx: &Context,
    c: &Config,
    pos: Pos2,
    pinned: bool,
    body: impl FnOnce(&mut Ui),
) -> egui::Rect {
    let style = styles::active(c);
    let width = (c.ui_font_size * 23.).min(ctx.content_rect().width() - 2. * style.row_height(c));
    let layer = if pinned {
        egui::Order::Middle
    } else {
        egui::Order::Tooltip
    };
    egui::Area::new(Id::new(("review-overlay", pinned)))
        .order(layer)
        .movable(false)
        .interactable(pinned)
        .fixed_pos(pos)
        .default_width(width)
        .constrain_to(ctx.content_rect())
        .fade_in(false)
        .show(ctx, |ui| {
            style
                .modal_frame(ui.style(), theme::palette(c))
                .stroke((1., theme::palette(c).border))
                .inner_margin(8)
                .show(ui, |ui| {
                    ui.set_width(width);
                    ui.spacing_mut().item_spacing = egui::Vec2::splat(style.status_gap().max(4.));
                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                    body(ui);
                });
        })
        .response
        .rect
}

impl Collaboration {
    pub fn review_writable(&self, b: &DocumentBuffer) -> bool {
        self.server
            .as_ref()
            .and_then(|s| s.files.get(b.path.as_ref()?))
            .is_some_and(|f| f.ready() && !f.viewer)
    }

    pub fn open_review(&mut self, file: &str, row: usize, position: Pos2) {
        if let Some(panel) = &mut self.review
            && !panel.draft.is_empty()
        {
            panel.confirm = true;
            return;
        }
        self.review = Some(ReviewPanel {
            file: file.into(),
            row,
            position,
            rect: None,
            reply: None,
            draft: String::new(),
            choice: 0,
            focus: true,
            confirm: false,
        });
    }

    pub fn confirming_review(&self) -> bool {
        self.review.as_ref().is_some_and(|panel| panel.confirm)
    }

    // Runs before the editor and the tabs, also in the frames in which another view takes
    // the place. A pending decision always owns the draft.
    pub fn review_guard(&mut self, ctx: &Context, c: &Config) -> Option<String> {
        let panel = self.review.as_mut()?;
        if !panel.confirm
            && ctx.input(|i| {
                i.pointer.any_pressed()
                    && i.pointer
                        .interact_pos()
                        .is_some_and(|p| panel.rect.is_some_and(|r| !r.contains(p)))
            })
            && panel.dismiss()
        {
            self.review = None;
            return None;
        }
        if panel.confirm {
            match dialogs::confirm_discard(
                ctx,
                c,
                "discard-review",
                "Discard draft?",
                "Your review text has not been submitted.",
                "Discard draft",
                "Keep editing",
            ) {
                Some(true) => self.review = None,
                Some(false) => {
                    panel.focus = true;
                    panel.confirm = false;
                    return Some(panel.file.clone());
                }
                None => {}
            }
        }
        None
    }

    pub fn review_overlay(
        &mut self,
        ctx: &Context,
        c: &Config,
        b: &mut DocumentBuffer,
        preview: Option<(usize, Pos2)>,
        display: impl Fn(usize) -> usize,
    ) {
        let writable = self.review_writable(b);
        let name = self.server.as_ref().map_or("", |s| s.profile.0.as_str());
        let row_of = |t: &Thread| {
            t.span
                .as_ref()
                .map_or(0, |r| b.rope().char_to_line(r.start))
        };
        let words = |t: &Thread| {
            let span = t.span.clone();
            span.map_or(String::new(), |span| b.rope().slice(span).to_string())
        };
        let max_height = ctx.content_rect().height() * 0.4;
        let online = self.server.as_ref().map(|s| s.presence.names());
        let people = |threads: &[Thread]| {
            let said = threads.iter().flat_map(|t| &t.messages);
            let mut names: Vec<_> = said.map(|(author, _)| author.clone()).collect();
            names.extend(online.clone().unwrap_or_default());
            names.sort();
            names.dedup();
            names.retain(|other| other != name);
            Places::people(names)
        };
        let Some(panel) = &mut self.review else {
            // With only the pointer over it there is no draft, action, focus request nor
            // clickable area.
            if let Some((row, pos)) = preview {
                let threads: Vec<_> = b
                    .reviews()
                    .into_iter()
                    .filter(|t| display(row_of(t)) == display(row))
                    .collect();
                if !threads.is_empty() {
                    let mut people = people(&threads);
                    popover(ctx, c, pos, false, |ui| {
                        ui.style_mut().interaction.selectable_labels = false;
                        header(ui, c, threads.first(), false);
                        egui::ScrollArea::vertical()
                            .max_height(max_height)
                            .show(ui, |ui| {
                                for t in &threads {
                                    let kind = (threads.len() > 1, false);
                                    let card = (t, words(t));
                                    let card = (card.0, card.1.as_str());
                                    thread_card(ui, c, &mut people, card, kind, |_| {});
                                }
                            });
                    });
                }
            }
            return;
        };
        if b.shared_id() != Some(&panel.file) {
            if panel.dismiss() {
                self.review = None;
            }
            return;
        }
        let mut threads = b.reviews();
        // Follows the current place of the chosen comment after simultaneous edits.
        if let Some(t) = threads.iter().find(|t| Some(&t.id) == panel.reply.as_ref()) {
            panel.row = row_of(t);
        }
        threads.retain(|t| display(row_of(t)) == display(panel.row));
        if panel.draft.is_empty() && !threads.iter().any(|t| Some(&t.id) == panel.reply.as_ref()) {
            panel.reply = threads.first().map(|t| t.id.clone());
        }
        let selected = threads.iter().find(|t| Some(&t.id) == panel.reply.as_ref());
        let words: Vec<String> = threads.iter().map(words).collect();
        let mut close = false;
        let mut accepted = None;
        let mut quote = None;
        let mut people = people(&threads);
        let rect = popover(ctx, c, panel.position, true, |ui| {
            if panel.confirm {
                ui.disable();
            }
            close = header(ui, c, selected, true);
            if !threads.is_empty() {
                egui::ScrollArea::vertical()
                    .max_height(max_height)
                    .show(ui, |ui| {
                        for (t, before) in threads.iter().zip(&words) {
                            let kind = (threads.len() > 1, writable);
                            let card = (t, before.as_str());
                            let asked = thread_card(ui, c, &mut people, card, kind, |ui| {
                                if !writable {
                                    return;
                                }
                                ui.horizontal_wrapped(|ui| {
                                    let current = Some(&t.id) == panel.reply.as_ref();
                                    // With a single conversation, the button below
                                    // answers it.
                                    if threads.len() > 1
                                        && ui
                                            .add_enabled_ui(
                                                current || panel.draft.is_empty(),
                                                |ui| {
                                                    widgets::choice_button(
                                                        ui,
                                                        c,
                                                        submit_label(c, true),
                                                        current,
                                                    )
                                                },
                                            )
                                            .inner
                                            .clicked()
                                    {
                                        panel.reply = Some(t.id.clone());
                                        panel.focus = true;
                                    }
                                    if t.suggestion.is_some()
                                        && t.span.is_some()
                                        && !t.resolved
                                        && widgets::primary(ui, c, "Accept").clicked()
                                    {
                                        accepted = Some(t.id.clone());
                                    }
                                    if widgets::tool_text(
                                        ui,
                                        c,
                                        if t.resolved { "Reopen" } else { "Resolve" },
                                    )
                                    .clicked()
                                    {
                                        b.resolve_review(&t.id, !t.resolved);
                                    }
                                    if ui
                                        .add_enabled_ui(!current || panel.draft.is_empty(), |ui| {
                                            widgets::tinted_choice_button(
                                                ui,
                                                c,
                                                "Delete",
                                                false,
                                                Some(theme::palette(c).error),
                                            )
                                        })
                                        .inner
                                        .clicked()
                                    {
                                        b.delete_review(&t.id);
                                        if current {
                                            panel.reply = None;
                                        }
                                        close = threads.len() == 1;
                                    }
                                });
                            });
                            if let Some(text) = asked {
                                quote = Some((t.id.clone(), text));
                            }
                        }
                    });
            }
            if !writable || close {
                return;
            }
            if let Some((thread, text)) = quote.take() {
                // A draft goes on in its conversation, with the quotation at its end.
                if panel.draft.is_empty() {
                    panel.reply = Some(thread);
                } else if !panel.draft.ends_with('\n') {
                    panel.draft.push('\n');
                }
                panel.draft += &text;
                panel.focus = true;
            }
            let reply = panel.reply.is_some();
            let missing = reply && selected.is_none();
            if missing {
                ui.weak(tr("This thread was deleted."));
            }
            let enter = review_input(
                ui,
                panel,
                &people,
                if reply {
                    "Write a reply…"
                } else {
                    "Add a review comment…"
                },
            );
            let mut span = b.selected();
            if span.is_empty() || display(b.rope().char_to_line(span.start)) != display(panel.row) {
                let row = panel.row.min(b.rope().len_lines() - 1);
                span = b.rope().line_to_char(row)..b.line_end(row);
            }
            let enabled = !missing && !panel.draft.trim().is_empty() && (reply || !span.is_empty());
            let clicked = ui
                .horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add_enabled_ui(enabled, |ui| {
                            widgets::primary(ui, c, submit_label(c, reply))
                        })
                        .inner
                        .clicked()
                    })
                    .inner
                })
                .inner;
            if enabled && (clicked || enter) {
                let sent = if let Some(id) = &panel.reply {
                    b.reply_review(id, &panel.draft, name).is_some()
                } else {
                    panel.reply = b.create_review_as(span, &panel.draft, name);
                    panel.reply.is_some()
                };
                if sent {
                    panel.draft.clear();
                    panel.focus = true;
                    ctx.request_repaint();
                }
            }
        });
        panel.rect = Some(rect);
        if let Some(id) = accepted {
            b.accept_review(&id);
        }
        if close && panel.dismiss() {
            self.review = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Key, Modifiers};

    #[test]
    fn hover_only_draws_preview_then_pin_follows_thread() {
        for style in &crate::ui::styles::names() {
            let style = style.as_str();
            let c = Config {
                ui_style: style.into(),
                ..Default::default()
            };
            let ctx = Context::default();
            let mut collab = Collaboration::default();
            let mut b = DocumentBuffer::new(
                None,
                crate::editor::buffer::BufferKind::Document,
                "ç ã é 🙂\nfim",
            );
            b.seed_shared_text("main").unwrap();
            let thread = b.create_review_as(0..5, "texto 🙂", "Maria").unwrap();
            let pos = egui::pos2(30., 40.);
            let id = Id::new("focused-editor");
            let mut out = ctx.run_ui(Default::default(), |ui| {
                ui.memory_mut(|m| m.request_focus(id));
                collab.review_overlay(&ctx, &c, &mut b, Some((0, pos)), |r| r);
                assert!(ui.memory(|m| m.has_focus(id)));
                assert!(collab.review.is_none());
            });
            out.textures_delta.clear();
            let mut out = ctx.run_ui(Default::default(), |_| {
                collab.review_overlay(&ctx, &c, &mut b, Some((0, pos)), |r| r)
            });
            out.textures_delta.clear();
            assert!(out.shapes.iter().any(
                |v| matches!(&v.shape,egui::Shape::Text(t) if t.galley.text().contains("texto"))
            ));
            assert!(collab.review.is_none());
            collab.open_review("main", 0, pos);
            let mut out = ctx.run_ui(Default::default(), |_| {
                collab.review_overlay(&ctx, &c, &mut b, None, |r| r)
            });
            out.textures_delta.clear();
            assert_eq!(
                collab.review.as_ref().unwrap().reply.as_ref(),
                Some(&thread)
            );
            b.replace(0..0, "first\n");
            ctx.run_ui(Default::default(), |_| {
                collab.review_overlay(&ctx, &c, &mut b, None, |r| r)
            })
            .textures_delta
            .clear();
            assert_eq!(collab.review.as_ref().unwrap().row, 1);
        }
    }

    #[test]
    fn outside_press_closes_only_empty_draft_and_confirms_unsaved_text() {
        for draft in ["", "ç ã é 🙂", " "] {
            let ctx = Context::default();
            let mut collab = Collaboration::default();
            let c = Config::default();
            collab.open_review("main", 0, Pos2::ZERO);
            let panel = collab.review.as_mut().unwrap();
            panel.rect = Some(egui::Rect::from_min_size(
                Pos2::ZERO,
                egui::vec2(270., 280.),
            ));
            panel.draft = draft.into();
            let pos = egui::pos2(600., 420.);
            let mut out = ctx.run_ui(
                egui::RawInput {
                    events: vec![
                        Event::PointerMoved(pos),
                        Event::PointerButton {
                            pos,
                            button: egui::PointerButton::Primary,
                            pressed: true,
                            modifiers: Modifiers::NONE,
                        },
                    ],
                    ..Default::default()
                },
                |_| {
                    collab.review_guard(&ctx, &c);
                },
            );
            out.textures_delta.clear();
            if draft.is_empty() {
                assert!(collab.review.is_none());
            } else {
                let panel = collab.review.as_ref().unwrap();
                assert!(panel.confirm);
                assert_eq!(panel.draft, draft);
                let mut out = ctx.run_ui(Default::default(), |_| {
                    collab.review_guard(&ctx, &c);
                });
                out.textures_delta.clear();
                let discard = draft == " ";
                let action = if discard {
                    "Discard draft"
                } else {
                    "Keep editing"
                };
                let pos = out
                    .shapes
                    .iter()
                    .find_map(|v| match &v.shape {
                        egui::Shape::Text(t)
                            if t.galley.text().trim_matches(['[', ']']) == action =>
                        {
                            Some(t.pos + t.galley.size() * 0.5)
                        }
                        _ => None,
                    })
                    .unwrap();
                let button = |pressed| Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                };
                ctx.run_ui(
                    egui::RawInput {
                        events: vec![Event::PointerMoved(pos), button(true), button(false)],
                        ..Default::default()
                    },
                    |_| {
                        collab.review_guard(&ctx, &c);
                    },
                )
                .textures_delta
                .clear();
                assert!(!collab.confirming_review());
                assert_eq!(collab.review.is_none(), discard);
                if !discard {
                    assert_eq!(collab.review.as_ref().unwrap().draft, draft);
                    assert!(collab.review.as_ref().unwrap().focus);
                }
            }
        }
    }

    #[test]
    fn submission_labels_and_multiline_keys() {
        for style in &crate::ui::styles::names() {
            let style = style.as_str();
            let c = Config {
                ui_style: style.into(),
                ..Default::default()
            };
            assert_eq!(submit_label(&c, false), "Add comment");
            assert!(submit_label(&c, true).ends_with("Reply"));
            let ctx = Context::default();
            let mut collab = Collaboration::default();
            collab.open_review("main", 0, Pos2::ZERO);
            let panel = collab.review.as_mut().unwrap();
            let people = Places::people(vec!["Maria Silva".into()]);
            let enter = |modifiers| Event::Key {
                key: Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers,
            };
            let mut frame = |events| {
                let mut sent = false;
                ctx.run_ui(
                    egui::RawInput {
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        sent = review_input(ui, panel, &people, "Reply");
                    },
                )
                .textures_delta
                .clear();
                sent
            };
            assert!(!frame(vec![]));
            assert!(!frame(vec![
                Event::Text("ç ã é 🙂".into()),
                enter(Modifiers::SHIFT)
            ]));
            assert!(frame(vec![enter(Modifiers::NONE)]));
            // The Enter that chooses a name does not send.
            assert!(!frame(vec![Event::Text("@mar".into())]));
            assert!(!frame(vec![enter(Modifiers::NONE)]));
            assert!(!frame(vec![Event::Text("oi".into())]));
            assert_eq!(panel.draft, "ç ã é 🙂\n@Maria.Silva oi");
        }
    }

    #[test]
    fn review_caret_is_focused_and_visible() {
        for style in &crate::ui::styles::names() {
            let style = style.as_str();
            let ctx = egui::Context::default();
            let c = Config {
                ui_style: style.into(),
                ..Default::default()
            };
            crate::ui::styles::apply(&ctx, &c, egui::FontFamily::Monospace);
            let mut collab = Collaboration::default();
            collab.open_review("main", 0, Pos2::ZERO);
            let panel = collab.review.as_mut().unwrap();
            panel.draft = "ç ã é 😀".into();
            let mut out = ctx.run_ui(Default::default(), |ui| {
                review_input(ui, panel, &Places::people(Vec::new()), "Write a reply…");
                assert!(ui.memory(|m| m.has_focus(ui.make_persistent_id("review-draft"))));
            });
            out.textures_delta.clear();
            assert!(out.shapes.iter().any(|s| matches!(&s.shape,egui::Shape::LineSegment {points,stroke} if stroke.width == 2. && stroke.color.a()>0 && points[1].y - points[0].y > 5.)));
        }
    }

    #[test]
    fn a_quotation_has_only_what_the_person_wrote() {
        assert_eq!(quoted("> antes\nç ã 🙂\n\nfim"), "> ç ã 🙂\n> fim\n");
        let long = quoted(&"é🙂 ".repeat(500));
        assert_eq!(long.chars().count(), QUOTE + 4);
    }
}
