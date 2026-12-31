//! The buttons of the window: pin, minimize, maximize and close.
//!
//! The window does not have the frame of the system, so they are drawn here. The idea:
//! who does not want them in sight only sees them when getting near the corner. In: the
//! state of the window. Out: the command to the system.
use crate::{
    config::{Config, PinIndicator},
    i18n::Strings,
    theme,
};
use egui::{Color32, Context, CursorIcon, Pos2, Rect, pos2, vec2};

/// The width of a control and the height of the line: a main bar has more space.
fn size(c: &Config) -> egui::Vec2 {
    let style = super::styles::active(c);
    let mut size = if !style.is_terminal() {
        // The bar starts after the border of the window.
        let border = 2. * c.border_width.round();
        let width = style.skin().look().control;
        vec2(width, super::shell::toolbar_height(c) + 2. * border)
    } else {
        vec2(23., 24.)
    };
    if kind(c) == "mac" {
        size.x = 18.;
    }
    size
}

/// `dots`, `mac`, `symbols` or `own`.
fn kind(c: &Config) -> &str {
    match c.window_controls_style.as_str() {
        "auto" => super::styles::active(c).window_controls(),
        chosen => chosen,
    }
}

/// The lights of a Mac are close to each other and not to the edge.
fn inset(c: &Config) -> f32 {
    if kind(c) == "mac" { 8. } else { 0. }
}

fn width(c: &Config) -> f32 {
    4. * size(c).x + inset(c)
}

/// What the controls take from one side of the first row.
pub fn room(c: &Config, side: &str) -> f32 {
    if c.window_controls_side == side {
        width(c)
    } else {
        0.
    }
}

fn is_left(c: &Config) -> bool {
    c.window_controls_side == "left"
}

/// The height of the line on top.
pub fn height(c: &Config) -> f32 {
    size(c).y
}

/// The most a window in the middle of this one takes, with the controls still free.
pub fn free(ctx: &Context, c: &Config) -> egui::Vec2 {
    ctx.content_rect().size() - vec2(32., 2. * height(c))
}

/// How much of the right of `rect`, a row of buttons, lies under the controls. They show
/// up under the pointer even when nothing is there, so no button may stay below them.
pub fn overlap(ctx: &Context, rect: Rect, c: &Config) -> f32 {
    let area = zone(ctx.viewport_rect(), c);
    if !is_left(c) && area.shrink(1.).intersects(rect) {
        (rect.right() - area.left()).max(0.)
    } else {
        0.
    }
}

fn zone(rect: Rect, c: &Config) -> Rect {
    let size = size(c) * vec2(4., 1.);
    let right = if is_left(c) {
        rect.left() + inset(c) + size.x
    } else {
        rect.right() - inset(c)
    };
    Rect::from_min_size(pos2(right - size.x, rect.top()), size)
}

/// Pin, minimize, maximize and close, from left to right; on the left of the window,
/// close comes first, as people who have them there expect.
fn order(index: usize, c: &Config) -> usize {
    if is_left(c) {
        [3, 1, 2, 0][index]
    } else {
        index
    }
}

pub fn hit(rect: Rect, pos: Pos2, c: &Config) -> Option<usize> {
    let area = zone(rect, c);
    let place = (((pos.x - area.left()) / (area.width() / 4.)).max(0.) as usize).min(3);
    area.contains(pos).then(|| order(place, c))
}

fn slot_x(area: Rect, index: usize, c: &Config) -> f32 {
    area.left() + area.width() / 4. * (order(index, c) as f32 + 0.5)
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

pub fn click_ready(ctx: &Context, index: usize) -> bool {
    ctx.data(|data| data.get_temp::<[bool; 4]>("window_controls_ready".into()))
        .is_some_and(|ready| ready.get(index).copied().unwrap_or(false))
}

pub fn show(ui: &egui::Ui, c: &Config, s: &Strings) {
    let ctx = ui.ctx();
    let rect = ctx.viewport_rect();
    let area = zone(rect, c);
    let active = ctx
        .input(|i| i.pointer.hover_pos())
        .and_then(|pos| hit(rect, pos, c));
    let maximize = if ctx.input(|i| i.viewport().maximized.unwrap_or(false)) {
        "Restore"
    } else {
        "Maximize"
    };
    for (i, name) in ["Always on Top", "Minimize", maximize, "Close"]
        .into_iter()
        .enumerate()
    {
        let slot = Rect::from_center_size(
            pos2(slot_x(area, i, c), area.center().y),
            vec2(area.width() / 4., area.height()),
        );
        let response = ui.interact(
            slot,
            ui.id().with(("window_control", i)),
            egui::Sense::hover(),
        );
        response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, name));
        response.on_hover_text(name);
    }
    // Each window has its own controls.
    let id = |name: &str| egui::Id::new((name, ctx.viewport_id()));
    let ui_style = super::styles::active(c);
    let pinned = ui_style.pinned_window_controls(c);
    let reveal_t =
        ctx.animate_bool_with_time(id("controls_hover"), pinned || active.is_some(), 0.15);
    // The control under the pointer is already known. The animation cannot delay a click
    // made on purpose.
    let ready = [true; 4];
    ctx.data_mut(|data| data.insert_temp("window_controls_ready".into(), ready));
    if !c.always_on_top && reveal_t <= 0. {
        return;
    }
    if active.is_some() {
        ctx.set_cursor_icon(CursorIcon::PointingHand);
    }
    // The lights of a Mac show what they do only under the pointer, all together.
    let near = ctx.animate_bool_with_time(id("controls_near"), active.is_some(), 0.1);
    let p = theme::palette(c);
    let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, "controls".into()));
    for i in 0..4 {
        let (x, opacity) = if i == 0 && c.always_on_top {
            (
                egui::lerp(slot_x(area, 3, c)..=slot_x(area, 0, c), reveal_t),
                egui::lerp(0.18..=1.0, reveal_t),
            )
        } else {
            (slot_x(area, i, c), reveal_t)
        };
        if opacity <= 0. {
            continue;
        }
        let center = pos2(x, area.center().y);
        let hover = ctx.animate_bool_with_time(id("window_hover").with(i), active == Some(i), 0.15);
        if i == 0 && c.always_on_top {
            paint_pin_backing(&painter, center, p, c.always_on_top_indicator, reveal_t);
        }
        let is_maximized = maximize == "Restore";
        paint_control(
            &painter,
            c,
            s,
            i,
            center,
            [hover, opacity, near],
            is_maximized,
        );
    }
}

/// A control as it is in the corner of the window, for the texts that talk about it.
pub fn example(ui: &mut egui::Ui, c: &Config, s: &Strings, index: usize) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(24., 24.), egui::Sense::hover());
    paint_control(
        ui.painter(),
        c,
        s,
        index,
        rect.center(),
        [0., 1., 1.],
        false,
    );
    response
}

/// Pin, minimize, maximize and close, from 0 to 3. `amounts` is how much the pointer
/// lights it, how visible it is and how visible the symbol of a Mac light is.
fn paint_control(
    painter: &egui::Painter,
    c: &Config,
    s: &Strings,
    i: usize,
    center: Pos2,
    amounts: [f32; 3],
    is_maximized: bool,
) {
    let ctx = painter.ctx();
    let [hover, opacity, near] = amounts;
    let ui_style = super::styles::active(c);
    let p = theme::palette(c);
    let kind = kind(c);
    let (mac, symbols) = (kind == "mac", kind == "symbols");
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
    let label = match i {
        0 => &s.pin_symbol,
        1 => &s.min_symbol,
        2 if mac => &s.plus_symbol,
        2 => &s.max_symbol,
        _ => &s.close_symbol,
    };
    let scale = 0.85 + 0.15 * opacity;
    // A custom style may bring its own SVG icons for the buttons of the window.
    let name = ["pin", "minimize", "maximize", "close"][i];
    if let Some(icon) = super::styles::icon(ctx, c, name, 14.) {
        painter.image(
            icon.id(),
            Rect::from_center_size(center, vec2(14., 14.) * scale),
            Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
            Color32::WHITE
                .lerp_to_gamma(colors[i], hover)
                .gamma_multiply(opacity),
        );
        return;
    }
    let icon = ["pin", "minimize", "maximize", "close"][i];
    let icon = if icon == "maximize" && is_maximized {
        "restore"
    } else {
        icon
    };
    if kind == "own" {
        let slot = Rect::from_center_size(center, size(c));
        let skin = ui_style.skin();
        skin.window_button(
            super::styles::graphic::Brush { painter, p },
            slot,
            i,
            hover,
            opacity,
        );
        let ink = skin.window_ink(p, i, hover);
        super::icons::paint(painter, slot, icon, 14., ink.gamma_multiply(opacity));
        return;
    }
    if symbols && !ui_style.is_terminal() {
        let slot = Rect::from_center_size(center, vec2(28., 28.));
        let is_close = i == 3;
        let fill = if is_close {
            p.error
        } else {
            super::styles::graphic::hover_fill(p)
        };
        painter.rect_filled(slot, 6., fill.gamma_multiply(hover));
        let is_pinned = i == 0 && c.always_on_top;
        let resting = if is_pinned { p.accent } else { p.soft };
        let lit = if is_close { Color32::WHITE } else { p.fg };
        let color = resting.lerp_to_gamma(lit, hover);
        super::icons::paint(painter, slot, icon, 16., color.gamma_multiply(opacity));
        return;
    }
    if !symbols {
        painter.circle_filled(
            center,
            scale * 4.5,
            colors[i].lerp_to_gamma(p.fg, 0.4 * hover).gamma_multiply(
                if i == 0 && !c.always_on_top {
                    opacity * 0.55
                } else {
                    opacity
                },
            ),
        );
    }
    if symbols || mac {
        let color = if mac {
            Color32::BLACK
        } else if i == 0 && c.always_on_top {
            p.accent
        } else {
            p.fg
        }
        .lerp_to_gamma(
            if mac {
                Color32::BLACK
            } else if i == 0 && c.always_on_top {
                p.fg
            } else {
                colors[i]
            },
            hover,
        )
        .gamma_multiply(if mac { opacity * near } else { opacity });
        if symbols && i == 0 {
            painter.circle_stroke(
                center,
                3.5 * scale,
                egui::Stroke::new(1. / ctx.pixels_per_point(), color),
            );
        } else {
            painter.text(
                center,
                egui::Align2::CENTER_CENTER,
                label,
                egui::FontId::monospace(if mac { 9. } else { 15. } * scale),
                color,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::PinIndicator;

    #[test]
    fn clicks_are_ready_during_controls_animation() {
        let ctx = Context::default();
        let c = Config {
            always_on_top: true,
            ..Default::default()
        };
        let rect = Rect::from_min_size(Pos2::ZERO, vec2(400., 200.));
        let area = zone(rect, &c);
        let run = |time, index| {
            let pointer = pos2(slot_x(area, index, &c), area.center().y);
            ctx.run_ui(
                egui::RawInput {
                    time: Some(time),
                    screen_rect: Some(rect),
                    events: vec![egui::Event::PointerMoved(pointer)],
                    ..Default::default()
                },
                |ui| show(ui, &c, &Strings::default()),
            )
            .textures_delta
            .clear();
        };
        run(0., 0);
        run(0.01, 1);
        assert!(click_ready(&ctx, 1));
        run(0.3, 1);
        assert!(click_ready(&ctx, 1));
        run(0.31, 2);
        assert!(click_ready(&ctx, 2));
        run(0.32, 3);
        run(0.55, 3);
        assert!(click_ready(&ctx, 3));
        let fresh = Context::default();
        let reveal = |time, index| {
            fresh
                .run_ui(
                    egui::RawInput {
                        time: Some(time),
                        screen_rect: Some(rect),
                        events: vec![egui::Event::PointerMoved(pos2(
                            slot_x(area, index, &c),
                            area.center().y,
                        ))],
                        ..Default::default()
                    },
                    |ui| show(ui, &c, &Strings::default()),
                )
                .textures_delta
                .clear();
        };
        reveal(0., 0);
        reveal(0.399, 0);
        assert!(click_ready(&fresh, 0));
        reveal(0.4, 0);
        assert!(click_ready(&fresh, 0));
    }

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
            |ui| show(ui, c, &s),
        );
        out.textures_delta.clear();
        out.shapes.into_iter().map(|s| s.shape).collect()
    }

    #[test]
    fn pinned_symbol_changes_tint_on_hover() {
        let c = Config {
            ui_style: crate::ui::styles::MODERN.into(),
            always_on_top: true,
            ..Default::default()
        };
        let area = zone(Rect::from_min_size(Pos2::ZERO, vec2(400., 200.)), &c);
        let tint = |slot| {
            let pointer = pos2(slot_x(area, slot, &c), area.center().y);
            render(&Context::default(), &c, Some(pointer))
                .into_iter()
                .find_map(|shape| match shape {
                    egui::Shape::Mesh(icon) => {
                        let at = icon.calc_bounds().center();
                        let pin = pos2(slot_x(area, 0, &c), area.center().y);
                        assert!(at.distance(pin) <= 1., "{at:?} {pin:?}");
                        Some(icon.vertices[0].color)
                    }
                    egui::Shape::Rect(icon) if icon.brush.is_some() => Some(icon.fill),
                    _ => None,
                })
                .unwrap()
        };
        assert_ne!(tint(0), tint(1));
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
        assert!((rest_x - slot_x(zone(rect, &c), 3, &c)).abs() < 0.5);

        let hovered = render(&ctx, &c, Some(pos2(390., 10.)));
        // 1 circle and 4 dots.
        assert_eq!(hovered.len(), 5);
    }
}
