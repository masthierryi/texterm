//! Shows the result of a fixed Writing Helper example.
//!
//! Fast Mode draws ordinary examples. Drawings use bundled SVGs, rasterized on a worker.
//! In: a result and its format. Out: a read-only preview beside the code.
use super::{Format, Way, index, insertion};
use crate::{
    config::Config,
    i18n::Strings,
    preview::renderer::{Card, Preview},
    ui::styles::rasterize,
};
use std::{
    collections::HashMap,
    sync::mpsc::{self, Receiver},
};

/// The larger side of a drawing, in pixels.
const SIDE: u32 = 320;

#[derive(Default)]
pub(super) struct Previews {
    entries: HashMap<(&'static str, Format), Entry>,
}

enum Entry {
    Fast(Box<Preview>, Vec<Card>),
    Loading(Receiver<Option<egui::ColorImage>>),
    Image(Option<egui::TextureHandle>),
}

fn drawing(title: &str) -> Option<&'static [u8]> {
    Some(match title {
        "List of references" => include_bytes!("../../../../data/writing-previews/references.svg"),
        "Article to start from" => include_bytes!("../../../../data/writing-previews/article.svg"),
        "Table of contents" => include_bytes!("../../../../data/writing-previews/contents.svg"),
        "Language of the document" => {
            include_bytes!("../../../../data/writing-previews/language.svg")
        }
        "Page size and margins" => include_bytes!("../../../../data/writing-previews/margins.svg"),
        "Space between lines" => include_bytes!("../../../../data/writing-previews/spacing.svg"),
        "Drawing with TikZ" => include_bytes!("../../../../data/writing-previews/tikz.svg"),
        "Function plot with pgfplots" => {
            include_bytes!("../../../../data/writing-previews/pgfplots.svg")
        }
        "Commutative diagram with tikz-cd" => {
            include_bytes!("../../../../data/writing-previews/tikz-cd.svg")
        }
        "Electrical circuit with circuitikz" => {
            include_bytes!("../../../../data/writing-previews/circuitikz.svg")
        }
        "Drawing with CeTZ" => include_bytes!("../../../../data/writing-previews/cetz.svg"),
        "Diagram with Fletcher" => include_bytes!("../../../../data/writing-previews/fletcher.svg"),
        "Figure with a caption" => include_bytes!("../../../../data/writing-previews/figure.svg"),
        "Two pictures side by side" => {
            include_bytes!("../../../../data/writing-previews/figures.svg")
        }
        "Text in columns" => include_bytes!("../../../../data/writing-previews/columns.svg"),
        "Centered text" => include_bytes!("../../../../data/writing-previews/centered.svg"),
        "New page" => include_bytes!("../../../../data/writing-previews/page.svg"),
        _ => return None,
    })
}

/// What Fast Mode reads to draw an example. LaTeX draws for all the formats that have it.
fn source(way: &Way, format: Format) -> String {
    let format = if way.codes[0].is_empty() {
        format
    } else {
        Format::Latex
    };
    let example = insertion(way, format);
    if example.is_math {
        format!("\\[{}\\]", example.text)
    } else {
        example.text
    }
}

impl Previews {
    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        config: &Config,
        strings: &Strings,
        way: &Way,
        format: Format,
    ) {
        let entry = self.entries.entry((way.title, format)).or_insert_with(|| {
            if let Some(bytes) = drawing(way.title) {
                let (tx, rx) = mpsc::channel();
                let ctx = ui.ctx().clone();
                std::thread::spawn(move || {
                    let _ = tx.send(rasterize(bytes, SIDE, false));
                    ctx.request_repaint();
                });
                return Entry::Loading(rx);
            }
            let mut preview = Preview::default();
            let cards = preview.examples(&source(way, format));
            Entry::Fast(Box::new(preview), cards)
        });
        if let Entry::Loading(rx) = entry
            && let Ok(image) = rx.try_recv()
        {
            *entry = Entry::Image(image.map(|image| {
                ui.ctx()
                    .load_texture("writing preview", image, egui::TextureOptions::LINEAR)
            }));
        }
        match entry {
            Entry::Loading(_) => {
                ui.spinner();
            }
            Entry::Image(Some(texture)) => {
                let size = texture.size_vec2();
                let scale = (ui.available_width().min(300.) / size.x)
                    .min(190. / size.y)
                    .min(1.);
                ui.add_space(((ui.available_height() - size.y * scale) * 0.5).max(0.));
                ui.vertical_centered(|ui| {
                    egui::Frame::new()
                        .fill(egui::Color32::WHITE)
                        .show(ui, |ui| {
                            ui.image((texture.id(), size * scale));
                        });
                });
            }
            Entry::Image(None) => {}
            Entry::Fast(preview, cards) => {
                let width = ui.available_width().max(1.);
                let mut style = crate::preview::strip::style(config, strings);
                style.font.size *= 1.5;
                style.mono.size *= 1.5;
                preview.measure(ui, cards, &style, width, config.editor_font_size * 2.);
                let total: f32 = cards.iter().map(|card| card.height).sum();
                ui.add_space(((ui.available_height() - total.min(190.)) * 0.5).max(0.));
                egui::ScrollArea::vertical()
                    .max_height(190.)
                    .id_salt((way.title, index(format)))
                    .show(ui, |ui| {
                        for card in cards {
                            let (rect, _) = ui.allocate_exact_size(
                                egui::vec2(width, card.height),
                                egui::Sense::hover(),
                            );
                            let natural = card.width().min(width);
                            let rect = if card.bounded() || natural <= 0. {
                                rect
                            } else {
                                egui::Rect::from_center_size(
                                    rect.center(),
                                    egui::vec2(natural, rect.height()),
                                )
                            };
                            card.paint(ui, rect, config);
                        }
                    });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_example_has_a_local_preview() {
        for way in super::super::WAYS.iter() {
            if let Some(bytes) = drawing(way.title) {
                // resvg comes without letters: they have to be paths.
                let svg = std::str::from_utf8(bytes).unwrap();
                assert!(!svg.contains("<text"), "{}", way.title);
                assert!(rasterize(bytes, SIDE, false).is_some(), "{}", way.title);
                continue;
            }
            for format in [Format::Latex, Format::Typst, Format::Markdown] {
                if way.codes[index(format)].is_empty() {
                    continue;
                }
                assert!(
                    !Preview::default().examples(&source(way, format)).is_empty(),
                    "{} {format:?}",
                    way.title
                );
            }
        }
    }
}
