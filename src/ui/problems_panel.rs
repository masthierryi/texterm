use super::widgets;
use crate::{
    compiler::runner::Diagnostic,
    editor::{buffer::DocumentBuffer, folding::Projection},
    i18n::Strings,
    theme::Palette,
};
use egui::{Ui, pos2};
impl Diagnostic {
    pub fn target(&self, main: Option<&std::path::Path>) -> Option<std::path::PathBuf> {
        let path = self.path.as_ref()?;
        if path.is_absolute() {
            return Some(path.clone());
        }
        let nested = main
            .and_then(std::path::Path::parent)
            .map(|dir| dir.join(path));
        nested
            .map(|p| {
                if !p.is_file() && p.extension().is_none() && p.with_extension("tex").is_file() {
                    p.with_extension("tex")
                } else {
                    p
                }
            })
            .filter(|p| p.is_file() || !path.is_file())
            .or_else(|| Some(path.clone()))
    }
    pub fn position(&self, b: &DocumentBuffer) -> usize {
        let line = self.line.saturating_sub(1).min(b.rope().len_lines() - 1);
        b.line_range(line)
            .start
            .saturating_add(self.column.saturating_sub(1))
            .min(b.line_end(line))
    }
    fn source<'a>(&self, s: &'a Strings) -> &'a str {
        if self.compiler {
            &s.compiler_source
        } else {
            &s.lint
        }
    }
    fn severity<'a>(&self, s: &'a Strings) -> &'a str {
        if self.warning { &s.warning } else { &s.error }
    }

    fn location(&self, base: Option<&std::path::Path>) -> String {
        let file = self
            .path
            .as_deref()
            .map(|p| {
                base.and_then(|root| p.strip_prefix(root).ok())
                    .unwrap_or(p)
                    .to_string_lossy()
                    .replace('\\', "/")
            })
            .unwrap_or_default();
        if self.compiler && self.column == 1 {
            format!("{file}:{}", self.line)
        } else {
            format!("{file}:{}:{}", self.line, self.column)
        }
    }

    fn formatted(&self, s: &Strings, base: Option<&std::path::Path>) -> String {
        format!(
            "[{}] {}: {}",
            self.severity(s),
            self.location(base),
            self.message.trim()
        )
    }
}

pub fn panel(
    ui: &mut Ui,
    items: &[Diagnostic],
    s: &Strings,
    config: &crate::config::Config,
    compiler: &mut bool,
    output: (&str, &str),
    base: Option<&std::path::Path>,
) -> (bool, Option<Diagnostic>) {
    let (log, summary) = output;
    let p = crate::theme::palette(config);
    let mut selected = None;
    let count = items.iter().filter(|d| d.compiler).count();
    let close = widgets::tab_bar(ui, p, |ui| {
        ui.add_space(7.);
        let (_, collapse) = ui.allocate_exact_size(
            egui::vec2(17., widgets::row_height(ui)),
            egui::Sense::click(),
        );
        let collapse = collapse.on_hover_cursor(egui::CursorIcon::PointingHand);
        widgets::marker(ui.painter(), &collapse, config, widgets::Marker::Minus);
        let close = collapse.on_hover_text(&s.close).clicked();
        for (v, title, n) in [
            (false, &s.diagnostics, items.len()),
            (true, &s.output, count),
        ] {
            if widgets::tab(ui, p, &format!("{title}  {n}"), *compiler == v).clicked() {
                *compiler = v;
            }
        }
        if *compiler {
            if widgets::tool_text(ui, config, &s.copy_log).clicked() {
                ui.ctx().copy_text(format!("{summary}\n{log}"));
            }
        } else if widgets::tool_text(ui, config, &s.copy_all).clicked() {
            ui.ctx().copy_text(
                items
                    .iter()
                    .map(|d| d.formatted(s, base))
                    .collect::<Vec<_>>()
                    .join("\n"),
            );
        }
        close
    });
    if *compiler && !summary.is_empty() {
        ui.add(egui::Label::new(summary).truncate())
            .on_hover_text(summary);
    }
    egui::ScrollArea::both()
        .auto_shrink([false, false])
        .id_salt(("issues", *compiler))
        .show(ui, |ui| {
            if *compiler {
                ui.add(
                    egui::Label::new(egui::RichText::new(log).monospace())
                        .extend()
                        .selectable(true),
                );
            } else if items.is_empty() {
                ui.label(&s.clean);
            } else {
                egui::Grid::new("issues").show(ui, |ui| {
                    for d in items {
                        if widgets::tool_text(ui, config, &s.tree_copy).clicked() {
                            ui.ctx().copy_text(d.formatted(s, base));
                        }
                        let color = if d.warning { p.warning } else { p.error };
                        let pill = egui::Frame::new()
                            .corner_radius(6)
                            .inner_margin(egui::Margin::symmetric(5, 1))
                            .fill(color.gamma_multiply(0.16))
                            .show(ui, |ui| {
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(d.severity(s)).color(color).strong(),
                                    )
                                    .extend()
                                    .selectable(true)
                                    .sense(egui::Sense::click()),
                                )
                            });
                        let mut row = pill.response.rect;
                        if pill.inner.clicked() {
                            selected = Some(d.clone());
                        }
                        for text in [&d.location(base), &d.message] {
                            let label = ui.add(
                                egui::Label::new(text)
                                    .extend()
                                    .selectable(true)
                                    .sense(egui::Sense::click()),
                            );
                            row = row.union(label.rect);
                            if label.clicked() {
                                selected = Some(d.clone());
                            }
                        }
                        row.max.x = row.right().max(ui.clip_rect().right());
                        if ui.rect_contains_pointer(row)
                            && ui.input(|i| {
                                i.pointer.primary_clicked()
                                    && i.pointer.press_origin().is_some_and(|p| row.contains(p))
                            })
                        {
                            selected = Some(d.clone());
                        }
                        ui.end_row();
                    }
                });
            }
        });
    (close, selected)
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
                    ui.label(format!("{} {}", d.source(s), d.message));
                });
            }
        }
    }
}

// Keep the last painted content fixed while the divider guide moves.
#[derive(Default)]
pub struct PaneCache {
    shapes: Vec<egui::epaint::ClippedShape>,
}
impl PaneCache {
    pub fn capture(&mut self, ui: &Ui) {
        let layer = ui.layer_id();
        ui.ctx().graphics(|layers| {
            self.shapes.clear();
            if let Some(list) = layers.get(layer) {
                self.shapes.extend(list.all_entries().cloned());
            }
        });
    }
    pub fn paint(&self, ui: &Ui, rect: egui::Rect) {
        let layer = ui.layer_id();
        ui.ctx().graphics_mut(|layers| {
            let list = layers.entry(layer);
            for item in &self.shapes {
                let clip = item.clip_rect.intersect(rect);
                if clip.is_positive() {
                    list.add(clip, item.shape.clone());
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
                    &mut false,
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
    let d = render(vec![button(false)])
        .1
        .expect("click selects nested file");
    let path = d.target(Some(std::path::Path::new("book/main.tex")));
    assert_eq!(path, Some("book/sub/a.tex".into()));
    let b = DocumentBuffer::new(path, crate::editor::buffer::BufferKind::Tex, "🙂\r\nçãé");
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
    };
    let base = Some(std::path::Path::new("book"));
    assert_eq!(
        d.formatted(&Strings::default(), base),
        "[Error] sub/file.tex:42: Undefined control sequence."
    );
    d.compiler = false;
    assert_eq!(d.location(base), "sub/file.tex:42:1");
}
