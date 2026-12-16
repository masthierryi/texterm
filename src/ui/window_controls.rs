use crate::{config::Config, i18n::Strings, theme};
use egui::{Color32, Context, CursorIcon, Pos2, Rect, pos2, vec2};
fn zone(rect: Rect) -> Rect {
    Rect::from_min_size(rect.right_top() - vec2(92., 0.), vec2(92., 24.))
}
pub fn hit(rect: Rect, pos: Pos2) -> Option<usize> {
    let area = zone(rect);
    area.contains(pos)
        .then(|| (((pos.x - area.left()) / 23.) as usize).min(3))
}
pub fn show(ctx: &Context, c: &Config, s: &Strings) {
    let rect = ctx.viewport_rect();
    let area = zone(rect);
    let active = ctx
        .input(|i| i.pointer.hover_pos())
        .and_then(|pos| hit(rect, pos));
    let ui_style = super::styles::active(c);
    let pinned = ui_style.pinned_window_controls(c);
    let opacity = ctx.animate_bool(
        "controls_hover".into(),
        pinned || active.is_some() || c.always_on_top,
    );
    if opacity <= 0. {
        return;
    }
    if active.is_some() {
        ctx.set_cursor_icon(CursorIcon::PointingHand);
    }
    let p = theme::palette(c);
    let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, "controls".into()));
    let mac = c.window_controls_style == "mac";
    // `auto`: VS Code glyphs in Modern GUI, minimal dots in TUI.
    let symbols = c.window_controls_style == "symbols"
        || c.window_controls_style == "auto" && !ui_style.terminal_labels();
    let colors = if mac {
        [
            p.accent,
            Color32::from_rgb(255, 190, 48),
            Color32::from_rgb(48, 204, 86),
            Color32::from_rgb(255, 93, 86),
        ]
    } else {
        [p.accent, p.warning, p.environment, p.error]
    };
    for (i, label) in [
        &s.pin_symbol,
        &s.min_symbol,
        if mac { &s.plus_symbol } else { &s.max_symbol },
        &s.close_symbol,
    ]
    .into_iter()
    .enumerate()
    {
        let center = pos2(area.left() + 11.5 + 23. * i as f32, area.center().y);
        let scale = 0.85 + 0.15 * opacity;
        if i == 0 && c.always_on_top {
            painter.circle_stroke(center, 9., (1.3, p.accent));
        }
        // Custom styles may ship their own SVG icons for the window controls.
        let name = ["pin", "minimize", "maximize", "close"][i];
        if let Some(icon) = super::styles::icon(ctx, c, name, 14.) {
            painter.image(
                icon.id(),
                Rect::from_center_size(center, vec2(14., 14.) * scale),
                Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                Color32::WHITE.gamma_multiply(opacity),
            );
            continue;
        }
        if !symbols {
            painter.circle_filled(
                center,
                scale * if mac { 7. } else { 4.5 },
                colors[i].gamma_multiply(if i == 0 && !c.always_on_top {
                    opacity * 0.55
                } else {
                    opacity
                }),
            );
        }
        if symbols || mac {
            painter.text(
                center,
                egui::Align2::CENTER_CENTER,
                label,
                egui::FontId::proportional(if mac { 12. } else { 15. } * scale),
                if mac {
                    Color32::BLACK
                } else if i == 0 && c.always_on_top {
                    p.accent
                } else {
                    p.fg
                }
                .gamma_multiply(opacity),
            );
        }
    }
}
