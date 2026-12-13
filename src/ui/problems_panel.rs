use crate::{
    compiler::runner::Diagnostic,
    editor::{buffer::DocumentBuffer, folding::Projection},
    i18n::Strings,
    theme::Palette,
};
use egui::{Ui, pos2};
impl Diagnostic {
    pub fn position(&self, b: &DocumentBuffer) -> usize {
        let line = self.line.saturating_sub(1).min(b.rope.len_lines() - 1);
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
}
pub fn panel(
    ui: &mut Ui,
    items: &[Diagnostic],
    s: &Strings,
    p: Palette,
    compiler: &mut bool,
    log: &str,
) -> (bool, Option<Diagnostic>) {
    let mut selected = None;
    let count = items.iter().filter(|d| d.compiler).count();
    let close = ui
        .horizontal_wrapped(|ui| {
            let close = ui.small_button(&s.expanded).clicked();
            for (v, title, n) in [
                (false, &s.diagnostics, items.len() - count),
                (true, &s.output, count),
            ] {
                ui.selectable_value(compiler, v, format!("{title}  {n}"));
            }
            close
        })
        .inner;
    egui::ScrollArea::vertical()
        .id_salt(("issues", *compiler))
        .show(ui, |ui| {
            if !items.iter().any(|d| d.compiler == *compiler) {
                ui.label(&s.clean);
            } else {
                egui::Grid::new("issues").show(ui, |ui| {
                    for title in [&s.severity, &s.source, &s.location, &s.msg] {
                        ui.strong(title);
                    }
                    ui.end_row();
                    for d in items.iter().filter(|d| d.compiler == *compiler) {
                        let pos = format!(
                            "{}:{}:{}",
                            d.path
                                .as_deref()
                                .and_then(|p| p.file_name())
                                .unwrap_or_default()
                                .to_string_lossy(),
                            d.line,
                            d.column
                        );
                        for label in [
                            if d.warning { &s.warning } else { &s.error },
                            d.source(s),
                            &pos,
                            &d.message,
                        ] {
                            if ui
                                .add(
                                    egui::Label::new(
                                        egui::RichText::new(label).color(if d.warning {
                                            p.warning
                                        } else {
                                            p.error
                                        }),
                                    )
                                    .sense(egui::Sense::click()),
                                )
                                .clicked()
                            {
                                selected = Some(d.clone());
                            }
                        }
                        ui.end_row();
                    }
                });
            }
            if *compiler && !log.is_empty() {
                ui.separator();
                ui.add(
                    egui::Label::new(egui::RichText::new(log).monospace())
                        .wrap()
                        .selectable(true),
                );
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

// During a splitter gesture only the pane origins and clipping bounds change.
// Reflow the text and rebuild interactive widgets once the pointer is released.
#[derive(Default)]
pub struct PaneCache {
    origin: egui::Pos2,
    shapes: Vec<egui::epaint::ClippedShape>,
}
impl PaneCache {
    pub fn start(ui: &Ui) -> usize {
        let layer = ui.layer_id();
        ui.ctx()
            .graphics(|layers| layers.get(layer).map_or(0, |list| list.next_idx().0))
    }
    pub fn capture(&mut self, ui: &Ui, start: usize, rect: egui::Rect) {
        self.origin = rect.min;
        let layer = ui.layer_id();
        ui.ctx().graphics(|layers| {
            self.shapes.clear();
            if let Some(list) = layers.get(layer) {
                self.shapes.extend(
                    list.all_entries()
                        .skip(start)
                        .filter(|e| {
                            e.clip_rect.intersects(rect)
                                && e.shape.visual_bounding_rect().intersects(rect)
                        })
                        .cloned(),
                );
            }
        });
    }
    pub fn paint(&self, ui: &Ui, rect: egui::Rect) {
        let offset = rect.min - self.origin;
        let layer = ui.layer_id();
        ui.ctx().graphics_mut(|layers| {
            let list = layers.entry(layer);
            for item in &self.shapes {
                let clip = item.clip_rect.translate(offset).intersect(rect);
                if clip.is_positive() {
                    let mut shape = item.shape.clone();
                    shape.translate(offset);
                    list.add(clip, shape);
                }
            }
        });
    }
}
