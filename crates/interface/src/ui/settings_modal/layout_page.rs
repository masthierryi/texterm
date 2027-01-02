//! The "Layout" tab: where each panel stays and what F1 to F4 hide.
//!
//! Shows the list `config.panels`, from the edge to the middle, with the side of each
//! panel, arrows to change the order and a miniature of the window that uses the same
//! arithmetic as the real window (`Places::sides`).
use super::*;
use crate::panels::{Hide, Panel, Places, Side};
use egui::{Rect, vec2};

pub(super) fn show(ui: &mut Ui, c: &mut Config) {
    let p = c.clone();
    card(ui, &p, "Panel positions", |ui| {
        if query(ui).is_empty() {
            ui.weak(tr(
                "Ordered from the window edge to the center. The editor occupies the remaining area.",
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
            let automatic = match panel {
                Panel::Outline => tr("Below the project tree").into(),
                _ => format!("{} ({})", tr("Automatic"), tr(now.name())),
            };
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
                        Some(0),
                        |i| items[i].1.into(),
                    );
                    if let Some(i) = chosen {
                        c.panels.0[at].1 = items[i].0;
                    }
                    for (inward, sign, tip) in [
                        (false, "⏶", "Move toward the edge"),
                        (true, "⏷", "Move toward the center"),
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
        if c.panels != Places::default() && buttons(ui, &p, &["Restore default layout"]).is_some() {
            c.panels = Places::default();
        }
    });
    if !advanced(ui, &p, Tab::Layout) {
        return;
    }
    card(ui, &p, "Function keys F1 to F4", |ui| {
        if query(ui).is_empty() {
            ui.weak(tr(
                "Each key toggles one side of the window or one panel. The PDF and the preview strip are not affected by a side.",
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
        Hide::Side(Side::Left) => "Left side",
        Hide::Side(Side::Bottom) => "Bottom side",
        Hide::Side(Side::Top) => "Top side",
        Hide::Side(Side::Right) => "Right side",
        Hide::Panel(panel) => panel.name(),
    }
}

/// The window in miniature: each panel cuts its strip from what was left.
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
            0.,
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
    let sides = c.panels.sides(c.modules);
    let has_outline = sides.iter().any(|(panel, _)| *panel == Panel::Outline);
    let is_column = |(panel, side): &(Panel, Side)| *panel == Panel::Tree && !side.is_row();
    let is_shared = has_outline && c.panels.is_outline_with_tree() && sides.iter().any(is_column);
    for (panel, side) in sides {
        if is_shared && panel == Panel::Outline {
            continue;
        }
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
        let own = if is_shared && panel == Panel::Tree {
            let (own, low) = own.split_top_bottom_at_fraction(0.6);
            paint(low, palette.panel, tr(Panel::Outline.name()));
            own
        } else {
            own
        };
        paint(own, palette.panel, tr(panel.name()));
        rest = left;
    }
    paint(rest, palette.selection, tr("Editor"));
}
