//! A aba "Layout": onde cada painel fica e o que F1 a F4 escondem.
//!
//! Mostra a lista `config.panels`, da borda para o meio, com o lado de cada
//! painel, setas para trocar a ordem e uma miniatura da janela que usa a
//! mesma conta que a janela de verdade (`Places::sides`).
use super::*;
use crate::panels::{Hide, Panel, Places, Side};
use egui::{Rect, vec2};

pub(super) fn show(ui: &mut Ui, c: &mut Config) {
    let p = c.clone();
    card(ui, &p, "Place of the panels", |ui| {
        if query(ui).is_empty() {
            ui.weak(tr(
                "From the edge of the window to the middle. The editor takes the rest.",
            ));
            miniature(ui, c);
        }
        let sides = c.panels.sides(c.modules);
        for (index, (panel, now)) in sides.iter().enumerate() {
            let at = c
                .panels
                .0
                .iter()
                .position(|(own, _)| own == panel)
                .expect("same list");
            let automatic = format!("{} ({})", tr("Automatic"), tr(now.name()));
            let mut items = vec![(None, automatic.as_str())];
            let all = [Side::Left, Side::Right, Side::Top, Side::Bottom];
            items.extend(all.map(|side| (Some(side), tr(side.name()))));
            row(ui, panel.name(), |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().button_padding.x = 2.;
                    let arrow = ui.spacing().interact_size.y;
                    let width = ui.available_width() - 2. * (arrow + ui.spacing().item_spacing.x);
                    let selected = items.iter().position(|(side, _)| *side == c.panels.0[at].1);
                    let text = selected.map_or("", |i| items[i].1);
                    let button = crate::ui::widgets::dropdown_button(ui, text, width);
                    let names: Vec<&str> = items.iter().map(|(_, name)| *name).collect();
                    let chosen = crate::ui::widgets::options_popup(
                        &button,
                        &names,
                        selected,
                        width,
                        Some(0),
                        |i| items[i].1.into(),
                    );
                    if let Some(i) = chosen {
                        c.panels.0[at].1 = items[i].0;
                    }
                    for (inward, sign, tip) in [
                        (false, "⏶", "Closer to the edge"),
                        (true, "⏷", "Closer to the middle"),
                    ] {
                        let is_end = if inward {
                            index + 1 == sides.len()
                        } else {
                            index == 0
                        };
                        let button = egui::Button::new(sign);
                        if ui
                            .add_enabled_ui(!is_end, |ui| ui.add_sized([arrow, arrow], button))
                            .inner
                            .on_hover_text(tr(tip))
                            .clicked()
                        {
                            c.panels.shift(*panel, inward);
                        }
                    }
                });
            });
        }
        if c.panels != Places::default() && buttons(ui, &p, &["Factory layout"]).is_some() {
            c.panels = Places::default();
        }
    });
    card(ui, &p, "What F1 to F4 hide", |ui| {
        if query(ui).is_empty() {
            ui.weak(tr(
                "As h, j, k and l in Vim. A whole side never takes the PDF or the live preview strip. The same key shows it again.",
            ));
        }
        let choices: Vec<(Hide, &str)> = Hide::all()
            .map(|hide| (hide, tr(hide_name(hide))))
            .collect();
        let factory = Config::default().hide_keys;
        for (index, key) in ["F1", "F2", "F3", "F4"].into_iter().enumerate() {
            let default = choices.iter().position(|(hide, _)| *hide == factory[index]);
            picker(ui, key, &mut c.hide_keys[index], &choices, default, |i| {
                choices[i].1.into()
            });
        }
    });
}

fn hide_name(hide: Hide) -> &'static str {
    match hide {
        Hide::Side(Side::Left) => "Everything on the left",
        Hide::Side(Side::Bottom) => "Everything at the bottom",
        Hide::Side(Side::Top) => "Everything at the top",
        Hide::Side(Side::Right) => "Everything on the right",
        Hide::Panel(panel) => panel.name(),
    }
}

/// A janela em miniatura: cada painel corta a sua faixa do que sobrou.
fn miniature(ui: &mut Ui, c: &Config) {
    let palette = theme::palette(c);
    let size = vec2(ui.available_width().min(300.), 112.);
    let (whole, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let mut rest = whole;
    let font = egui::FontId::proportional((c.ui_font_size * 0.72).max(9.));
    let paint = |rect: Rect, fill, name: &str| {
        let rect = rect.shrink(1.5);
        ui.painter().rect(
            rect,
            3.,
            fill,
            (1., palette.border),
            egui::StrokeKind::Inside,
        );
        let color = palette.fg;
        let text = ui
            .painter()
            .layout(name.into(), font.clone(), color, rect.width() - 4.);
        let at = rect.center() - text.size() / 2.;
        ui.painter().with_clip_rect(rect).galley(at, text, color);
    };
    for (panel, side) in c.panels.sides(c.modules) {
        let part = if side.is_row() { 0.24 } else { 0.27 };
        let thick = if panel == Panel::Pdf {
            part * 1.4
        } else {
            part
        };
        let (own, left) = match side {
            Side::Left => rest.split_left_right_at_fraction(thick),
            Side::Top => rest.split_top_bottom_at_fraction(thick),
            Side::Right => {
                let (left, own) = rest.split_left_right_at_fraction(1. - thick);
                (own, left)
            }
            Side::Bottom => {
                let (left, own) = rest.split_top_bottom_at_fraction(1. - thick);
                (own, left)
            }
        };
        paint(own, palette.panel, tr(panel.name()));
        rest = left;
    }
    paint(rest, palette.selection, tr("Editor"));
}
