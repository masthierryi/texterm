//! The problems panel and the log of the compiler.
//!
//! The idea: the list says what is wrong and where, in a clickable line; the whole log
//! stays in the tab beside for who wants it. The log shown and copied goes through
//! `privacy`, because it is what people paste to ask for help. In: the diagnostics and
//! the log. Out: the chosen problem, and the underline in the text.
use super::widgets;
use crate::{
    editor::linter::Diagnostic,
    editor::{buffer::DocumentBuffer, folding::Projection},
    i18n::{Strings, tr},
    theme::Palette,
};
use egui::{Ui, pos2};

/// The log without the folder of the person, keys and addresses: it is what people paste
/// to ask for help. Kept, because it may have megabytes.
#[derive(Default)]
struct Mask;
type Masked = egui::cache::FrameCache<std::sync::Arc<str>, Mask>;
impl egui::cache::ComputerMut<&str, std::sync::Arc<str>> for Mask {
    fn compute(&mut self, log: &str) -> std::sync::Arc<str> {
        crate::privacy::redact(log).into()
    }
}

/// What was asked of a problem.
pub enum Pick {
    /// To see it in the text.
    Go(Diagnostic),
    /// To load the package it needs.
    Package(&'static str),
    /// To ask the AI about it.
    Explain(Diagnostic),
}

pub fn panel(
    ui: &mut Ui,
    items: &[Diagnostic],
    s: &Strings,
    config: &crate::config::Config,
    // The tab of the compiler is open; its log hides the name of the person.
    (compiler, hide_user): (&mut bool, &mut bool),
    output: (&str, &str),
    base: Option<&std::path::Path>,
) -> (bool, Option<Pick>) {
    let (log, summary) = output;
    let log: std::sync::Arc<str> = if *compiler && *hide_user {
        ui.memory_mut(|m| m.caches.cache::<Masked>().get(log).clone())
    } else if *compiler {
        log.into()
    } else {
        "".into()
    };
    let p = crate::theme::palette(config);
    let mut selected = None;
    let close = head(
        ui,
        items,
        s,
        config,
        (compiler, hide_user),
        (&log, summary),
        base,
    );
    let margin = egui::Margin::symmetric(8, 4);
    egui::Frame::new().inner_margin(margin).show(ui, |ui| {
        if *compiler && !summary.is_empty() {
            let text = egui::RichText::new(summary).color(p.soft);
            ui.add(egui::Label::new(text).truncate())
                .on_hover_text(summary);
        }
        egui::ScrollArea::both()
            .auto_shrink([false, false])
            .id_salt(("issues", *compiler))
            .show(ui, |ui| {
                if *compiler {
                    output_text(ui, &log, config);
                    return;
                }
                if items.is_empty() {
                    ui.label(egui::RichText::new(&s.clean).color(p.soft));
                }
                ui.spacing_mut().item_spacing.y = 1.;
                for d in items {
                    if let Some(pick) = row(ui, d, s, config, base) {
                        selected = Some(pick);
                    }
                }
            });
    });
    (close, selected)
}

/// The tabs at the left and, at the right, copy, hide the name and close.
fn head(
    ui: &mut Ui,
    items: &[Diagnostic],
    s: &Strings,
    c: &crate::config::Config,
    (compiler, hide_user): (&mut bool, &mut bool),
    (log, summary): (&str, &str),
    base: Option<&std::path::Path>,
) -> bool {
    use super::shell::head_button;
    let p = crate::theme::palette(c);
    let style = super::styles::active(c);
    let height = if style.terminal_labels() {
        widgets::row_height(ui)
    } else {
        style.tab_height(c)
    };
    let mut close = false;
    widgets::tab_bar(ui, p, |ui| {
        let size = egui::vec2(ui.available_width(), height);
        let layout = egui::Layout::right_to_left(egui::Align::Center);
        ui.allocate_ui_with_layout(size, layout, |ui| {
            ui.spacing_mut().item_spacing.x = 1.;
            ui.add_space(8.);
            close = head_button(ui, c, "close", "Close", false).clicked();
            let copy = if *compiler { &s.copy_log } else { &s.copy_all };
            if head_button(ui, c, "copy", copy, false).clicked() {
                let all = if *compiler {
                    format!("{summary}\n{log}")
                } else {
                    let lines: Vec<_> = items.iter().map(|d| d.formatted(s, base)).collect();
                    lines.join("\n")
                };
                ui.ctx().copy_text(all);
            }
            if *compiler {
                let button = head_button(ui, c, "people", "Hide my name", *hide_user);
                let tip = "Shows your folder as ~ in the log, also when copying";
                if button.on_hover_text(tr(tip)).clicked() {
                    *hide_user = !*hide_user;
                }
            }
            // The tabs get what is left: the buttons never leave the screen.
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.set_clip_rect(ui.clip_rect().intersect(ui.max_rect()));
                ui.add_space(8.);
                let problems = match items.len() {
                    0 => s.diagnostics.clone(),
                    n => format!("{}  {n}", s.diagnostics),
                };
                for (is_output, title) in [(false, &problems), (true, &s.output)] {
                    let is_open = *compiler == is_output;
                    let tab = widgets::tab_with_layout(ui, p, title, is_open, |ui, button| {
                        ui.add(button.min_size(egui::vec2(0., height)).truncate())
                    });
                    if tab.clicked() {
                        *compiler = is_output;
                    }
                }
            });
        });
    });
    close
}

/// A problem: the color says the severity, the text fits what there is and the place
/// stays at the right. The click goes to it; the right button copies.
fn row(
    ui: &mut Ui,
    d: &Diagnostic,
    s: &Strings,
    c: &crate::config::Config,
    base: Option<&std::path::Path>,
) -> Option<Pick> {
    let p = crate::theme::palette(c);
    let mut pick = None;
    let color = if d.warning { p.warning } else { p.error };
    let size = egui::vec2(ui.available_width(), widgets::row_height(ui));
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    if response.hovered() || response.has_focus() {
        let fill = p.panel.lerp_to_gamma(p.fg, 0.07);
        let radius = super::styles::active(c).button_radius(c).min(6);
        ui.painter().rect_filled(rect, radius, fill);
    }
    let middle = rect.center().y;
    let cut = |text: String, color, room: f32| {
        let font = egui::TextStyle::Body.resolve(ui.style());
        let text = text.replace(['\r', '\n'], " ");
        let mut job = egui::text::LayoutJob::simple_singleline(text, font, color);
        job.wrap = egui::text::TextWrapping::truncate_at_width(room.max(0.));
        ui.painter().layout_job(job)
    };
    let mut left = rect.left() + 8.;
    if super::styles::active(c).terminal_labels() {
        let name = cut(format!("[{}]", d.severity(s)), color, size.x);
        let at = pos2(left, middle - name.size().y / 2.);
        left += name.size().x + 8.;
        ui.painter().galley(at, name, color);
    } else {
        let place = egui::Rect::from_center_size(pos2(left + 8., middle), egui::vec2(16., 16.));
        super::icons::paint(ui.painter(), place, "problems", 15., color);
        left += 24.;
    }
    let place = cut(d.location(base), p.muted, size.x * 0.4);
    let mut right = rect.right() - 8. - place.size().x;
    let at = pos2(right, middle - place.size().y / 2.);
    ui.painter().galley(at, place, p.muted);
    let explain = tr("Explain with AI");
    let can_explain = c.has(crate::modules::Module::Ai) && d.path.is_some();
    let package = d.package.map(|package| {
        let label = tr("Add {package}").replace("{package}", package);
        let tip = format!("\\usepackage{{{package}}}");
        (label, tip, Pick::Package(package))
    });
    // For an error it is in sight; for the rest, in the menu.
    let question = (can_explain && !d.warning).then(|| {
        let tip = tr("Sends this message and the lines around it to the address in the settings.");
        (explain.to_owned(), tip.to_owned(), Pick::Explain(d.clone()))
    });
    for (label, tip, picked) in question.into_iter().chain(package) {
        let text = cut(label.clone(), p.hot, size.x * 0.3);
        right -= text.size().x + 20.;
        let place = egui::Rect::from_min_size(
            pos2(right, rect.top()),
            egui::vec2(text.size().x + 12., rect.height()),
        );
        let id = ui.id().with(("action", d.line, d.column, &label));
        let button = ui.interact(place, id, egui::Sense::click());
        if button.hovered() {
            let radius = super::styles::active(c).button_radius(c).min(6);
            let place = place.shrink2(egui::vec2(0., 2.));
            ui.painter()
                .rect_filled(place, radius, p.hot.gamma_multiply(0.18));
        }
        let at = place.center() - text.size() / 2.;
        ui.painter().galley(at, text, p.hot);
        let button = button.on_hover_cursor(egui::CursorIcon::PointingHand);
        if button.on_hover_text(tip).clicked() {
            pick = Some(picked);
        }
    }
    let words = crate::i18n::tr_message(&d.message);
    let message = cut(words.clone(), p.fg, right - left - 12.);
    let at = pos2(left, middle - message.size().y / 2.);
    ui.painter().galley(at, message, p.fg);
    let full = d.formatted(s, base);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &full));
    response.context_menu(|ui| {
        let widest = if can_explain { explain } else { &s.tree_copy };
        ui.set_min_width(widgets::row_width(ui, widest, ""));
        if can_explain && widgets::row(ui, explain, "", None).clicked() {
            pick = Some(Pick::Explain(d.clone()));
            ui.close();
        }
        if widgets::row(ui, &s.tree_copy, "", None).clicked() {
            ui.ctx().copy_text(full.clone());
            ui.close();
        }
    });
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    let is_chosen = response.on_hover_text(words).clicked();
    pick.or(is_chosen.then(|| Pick::Go(d.clone())))
}

/// The log as a field nobody writes in: it selects, copies with Ctrl+C and has its own
/// menu, as any text.
fn output_text(ui: &mut Ui, log: &str, config: &crate::config::Config) {
    use egui::{Id, TextEdit, text::LayoutJob};
    let id = Id::new("compiler_output");
    let color = crate::theme::palette(config).fg;
    let font = egui::FontId::monospace(config.ui_font_size);
    let mut layouter = |ui: &Ui, text: &dyn egui::TextBuffer, _width: f32| {
        let text = text.as_str().to_owned();
        let job = LayoutJob::simple(text, font.clone(), color, f32::INFINITY);
        ui.fonts_mut(|fonts| fonts.layout_job(job))
    };
    let selection = |ui: &Ui| TextEdit::load_state(ui.ctx(), id)?.cursor.char_range();
    let before = selection(ui);
    let mut text = log;
    let field = TextEdit::multiline(&mut text)
        .id(id)
        .frame(egui::Frame::NONE)
        .desired_width(ui.available_width())
        .clip_text(false)
        .layouter(&mut layouter)
        .show(ui)
        .response
        .response;
    let select = |ui: &Ui, range| {
        let mut state = TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
        state.cursor.set_char_range(range);
        state.store(ui.ctx(), id);
    };
    // The right button opens the menu and leaves the selection as it was.
    if field.contains_pointer() && ui.input(|i| i.pointer.secondary_down()) {
        select(ui, before);
    }
    field.context_menu(|ui| {
        let chosen = selection(ui).filter(|range| !range.is_empty());
        let (copy, all) = (tr("Copy"), tr("Select all"));
        ui.set_min_width(widgets::row_width(ui, all, "Ctrl+A"));
        ui.add_enabled_ui(chosen.is_some(), |ui| {
            if widgets::row(ui, copy, "Ctrl+C", None).clicked()
                && let Some(range) = chosen
            {
                ui.ctx().copy_text(range.slice_str(log).to_owned());
                ui.close();
            }
        });
        if widgets::row(ui, all, "Ctrl+A", None).clicked() {
            use egui::text::{CCursor, CCursorRange};
            let end = CCursor::new(log.chars().count());
            select(ui, Some(CCursorRange::two(CCursor::default(), end)));
            field.request_focus();
            ui.close();
        }
    });
}

pub fn paint(
    ui: &Ui,
    out: &egui::text_edit::TextEditOutput,
    view: &Projection,
    b: &DocumentBuffer,
    items: &[Diagnostic],
    s: &Strings,
    p: Palette,
) {
    for (id, d) in items.iter().enumerate().filter(|(_, d)| d.path == b.path) {
        let start = d.position(b);
        if view.hidden(start) {
            continue;
        }
        let pos = |i| {
            out.galley
                .pos_from_cursor(egui::text::CCursor::new(view.visible(i)))
                .translate(out.galley_pos.to_vec2())
        };
        let mut rectangles: Vec<egui::Rect> = Vec::new();
        for index in start..(start + d.length).min(b.len()).max(start + 1) {
            let mut r = pos(index);
            let end = pos((index + 1).min(b.len()));
            r.max.x = if end.top() > r.top() {
                r.left() + 6.
            } else {
                end.left().max(r.left() + 5.)
            };
            if let Some(previous) = rectangles.last_mut()
                && previous.top() == r.top()
            {
                *previous = previous.union(r);
            } else {
                rectangles.push(r);
            }
        }
        for r in rectangles {
            if !ui.is_rect_visible(r) {
                continue;
            }
            let points = (0..=(r.width() / 2.).ceil() as usize)
                .map(|i| {
                    pos2(
                        r.left() + 2. * i as f32,
                        r.bottom() - 1. - (i % 2) as f32 * 2.,
                    )
                })
                .collect();
            ui.painter().add(egui::Shape::line(
                points,
                egui::Stroke::new(1., if d.warning { p.warning } else { p.error }),
            ));
            if ui.rect_contains_pointer(r) {
                egui::Tooltip::always_open(
                    ui.ctx().clone(),
                    ui.layer_id(),
                    ui.id().with(("diagnostic", id)),
                    r,
                )
                .show(|ui| {
                    let message = crate::i18n::tr_message(&d.message);
                    ui.label(format!("{} {message}", d.source(s)));
                });
            }
        }
    }
}

// Keeps the last painted content still while the guide of the divider moves.
#[derive(Default)]
pub struct PaneCache {
    layers: Vec<(egui::LayerId, Vec<egui::epaint::ClippedShape>)>,
}
impl PaneCache {
    /// Keeps all that was drawn until now, with what floats over the panels.
    pub fn capture(&mut self, ui: &Ui) {
        let own = ui.layer_id();
        let floating = ui
            .ctx()
            .memory(|m| m.layer_ids().filter(|id| *id != own).collect::<Vec<_>>());
        ui.ctx().graphics(|layers| {
            let kept = [own].into_iter().chain(floating).filter_map(|id| {
                let shapes = layers.get(id)?.all_entries().cloned().collect();
                Some((id, shapes))
            });
            self.layers = kept.collect();
        });
    }
    pub fn paint(&self, ui: &Ui, rect: egui::Rect) {
        ui.ctx().graphics_mut(|layers| {
            for (layer, shapes) in &self.layers {
                let list = layers.entry(*layer);
                for item in shapes {
                    let clip = item.clip_rect.intersect(rect);
                    if clip.is_positive() {
                        list.add(clip, item.shape.clone());
                    }
                }
            }
        });
    }
}

#[test]
fn diagnostic_click_nested_unicode() {
    let d = Diagnostic {
        path: Some("sub/a.tex".into()),
        line: 2,
        column: 3,
        warning: false,
        message: String::new(),
        compiler: true,
        length: 1,
        package: None,
    };
    let ctx = egui::Context::default();
    let render = |events| {
        let mut hit = None;
        let mut out = ctx.run_ui(
            egui::RawInput {
                events,
                ..Default::default()
            },
            |ui| {
                hit = panel(
                    ui,
                    std::slice::from_ref(&d),
                    &Strings::default(),
                    &Default::default(),
                    (&mut false, &mut false),
                    ("", ""),
                    None,
                )
                .1;
            },
        );
        out.textures_delta.clear();
        (out, hit)
    };
    render(vec![]);
    let out = render(vec![]).0;
    let pos = out
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Text(t) if t.galley.text().contains("a.tex") => {
                Some(t.pos + t.galley.size() * 0.5)
            }
            _ => None,
        })
        .unwrap();
    let button = |pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    render(vec![egui::Event::PointerMoved(pos), button(true)]);
    let Some(Pick::Go(d)) = render(vec![button(false)]).1 else {
        panic!("click selects nested file");
    };
    let path = d.target(Some(std::path::Path::new("book/main.tex")));
    assert_eq!(path, Some("book/sub/a.tex".into()));
    let b = DocumentBuffer::new(
        path,
        crate::editor::buffer::BufferKind::Document,
        "🙂\r\nçãé",
    );
    assert_eq!(b.rope().char(d.position(&b)), 'é');
    let mut warning = d;
    warning.warning = true;
    warning.column = usize::MAX;
    warning.line = 1;
    assert_eq!(warning.position(&b), 1);
}
#[test]
fn clipboard_uses_relative_paths_and_live_columns() {
    let mut d = Diagnostic {
        path: Some("book/sub/file.tex".into()),
        line: 42,
        column: 1,
        warning: false,
        message: "Undefined control sequence.".into(),
        compiler: true,
        length: 1,
        package: None,
    };
    let base = Some(std::path::Path::new("book"));
    assert_eq!(
        d.formatted(&Strings::default(), base),
        "[Error] sub/file.tex:42: Undefined control sequence."
    );
    d.compiler = false;
    assert_eq!(d.location(base), "sub/file.tex:42:1");
}
