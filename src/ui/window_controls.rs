use crate::{
    config::{Config, PinIndicator},
    i18n::Strings,
    theme,
};
use egui::{Color32, Context, CursorIcon, Pos2, Rect, pos2, vec2};

fn zone(rect: Rect) -> Rect {
    Rect::from_min_size(rect.right_top() - vec2(92., 0.), vec2(92., 24.))
}

pub fn hit(rect: Rect, pos: Pos2) -> Option<usize> {
    let area = zone(rect);
    area.contains(pos)
        .then(|| (((pos.x - area.left()) / 23.) as usize).min(3))
}

fn slot_x(area: Rect, index: usize) -> f32 {
    area.left() + 11.5 + 23. * index as f32
}

fn paint_pin_backing(
    painter: &egui::Painter,
    center: Pos2,
    p: theme::Palette,
    indicator: PinIndicator,
    strength: f32,
) {
    if strength <= 0. {
        return;
    }
    match indicator {
        PinIndicator::Glow => {
            let [r, g, b, _] = p.bg.to_array();
            let is_dark = 0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32 <= 128.;
            if is_dark {
                for (radius, alpha) in [(10.5, 0.06), (8.0, 0.10), (5.5, 0.14)] {
                    painter.circle_filled(
                        center,
                        radius,
                        Color32::WHITE.gamma_multiply(alpha * strength),
                    );
                }
            } else {
                let offset = center + vec2(0., 1.);
                for (radius, alpha) in [(10.5, 0.08), (8.0, 0.12), (5.5, 0.16)] {
                    painter.circle_filled(
                        offset,
                        radius,
                        Color32::BLACK.gamma_multiply(alpha * strength),
                    );
                }
            }
        }
        PinIndicator::Circle => {
            painter.circle_stroke(center, 9., (1.3, p.accent.gamma_multiply(strength)));
        }
    }
}

pub fn show(ctx: &Context, c: &Config, s: &Strings) {
    let rect = ctx.viewport_rect();
    let area = zone(rect);
    let active = ctx
        .input(|i| i.pointer.hover_pos())
        .and_then(|pos| hit(rect, pos));
    let ui_style = super::styles::active(c);
    let pinned = ui_style.pinned_window_controls(c);
    let reveal_t = ctx.animate_bool("controls_hover".into(), pinned || active.is_some());
    if !c.always_on_top && reveal_t <= 0. {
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
        let (x, opacity) = if i == 0 && c.always_on_top {
            (
                egui::lerp(slot_x(area, 3)..=slot_x(area, 0), reveal_t),
                egui::lerp(0.18..=1.0, reveal_t),
            )
        } else {
            (slot_x(area, i), reveal_t)
        };
        if opacity <= 0. {
            continue;
        }
        let center = pos2(x, area.center().y);
        let scale = 0.85 + 0.15 * opacity;
        if i == 0 && c.always_on_top {
            paint_pin_backing(&painter, center, p, c.always_on_top_indicator, reveal_t);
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::PinIndicator;

    fn render(ctx: &Context, c: &Config, pointer: Option<Pos2>) -> Vec<egui::Shape> {
        let s = Strings::default();
        let mut events = Vec::new();
        if let Some(pos) = pointer {
            events.push(egui::Event::PointerMoved(pos));
        } else {
            events.push(egui::Event::PointerGone);
        }
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400., 200.))),
                events,
                ..Default::default()
            },
            |_| show(ctx, c, &s),
        );
        out.textures_delta.clear();
        out.shapes.into_iter().map(|s| s.shape).collect()
    }

    #[test]
    fn always_on_top_off_hides_until_hovered() {
        let ctx = Context::default();
        let c = Config {
            ui_style: crate::ui::styles::TUI.into(),
            always_on_top: false,
            ..Default::default()
        };
        assert!(render(&ctx, &c, None).is_empty());
        let hovered = render(&ctx, &c, Some(pos2(390., 10.)));
        assert_eq!(hovered.len(), 4);
    }

    #[test]
    fn always_on_top_on_sits_rightmost_at_low_opacity_and_slides_left_on_hover() {
        let ctx = Context::default();
        let c = Config {
            ui_style: crate::ui::styles::TUI.into(),
            always_on_top: true,
            always_on_top_indicator: PinIndicator::Circle,
            ..Default::default()
        };
        let rest = render(&ctx, &c, None);
        assert_eq!(rest.len(), 1);
        let rest_x = rest[0].visual_bounding_rect().center().x;
        let rect = Rect::from_min_size(Pos2::ZERO, vec2(400., 200.));
        assert!((rest_x - slot_x(zone(rect), 3)).abs() < 0.5);

        let hovered = render(&ctx, &c, Some(pos2(390., 10.)));
        // 1 circle stroke + 4 control dots.
        assert_eq!(hovered.len(), 5);
    }
}
