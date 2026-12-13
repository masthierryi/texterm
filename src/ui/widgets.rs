use egui::{Response, Shape, Stroke, Ui, vec2};
pub fn indicator(ui: &mut Ui, state: Option<bool>) -> Response {
    let (r, response) = ui.allocate_exact_size(vec2(9., 16.), egui::Sense::click());
    paint(ui, r.center(), state);
    response
}
pub fn paint(ui: &Ui, center: egui::Pos2, state: Option<bool>) {
    let color = ui.visuals().selection.stroke.color;
    ui.painter()
        .circle_stroke(center, 4.5, Stroke::new(1.3, color));
    if state == Some(true) {
        ui.painter().circle_filled(center, 4.5, color);
    }
    if state.is_none() {
        let points = (0..=16)
            .map(|i| {
                center + egui::Vec2::angled(std::f32::consts::PI * (0.5 + i as f32 / 16.)) * 4.5
            })
            .collect();
        ui.painter()
            .add(Shape::convex_polygon(points, color, Stroke::NONE));
    }
}
pub fn labeled(ui: &mut Ui, label: &str, state: Option<bool>) -> bool {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.;
        let clicked = ui
            .add(egui::Label::new(label).sense(egui::Sense::click()))
            .clicked();
        indicator(ui, state).clicked() || clicked
    })
    .inner
}
pub fn toggle(ui: &mut Ui, label: &str, value: &mut bool) {
    if labeled(ui, label, Some(*value)) {
        *value = !*value;
    }
}
pub fn tool(
    ui: &mut egui::Ui,
    c: &crate::config::Config,
    width: f32,
) -> (egui::Rect, egui::Response) {
    let p = crate::theme::palette(c);
    let (rect, r) = ui.allocate_exact_size(
        egui::vec2(width, c.ui_font_size * 1.4),
        egui::Sense::click(),
    );
    let radius = c.corner_radius;
    if r.hovered() {
        ui.painter()
            .rect_filled(rect, radius, p.accent.gamma_multiply(0.25));
    }
    ui.painter()
        .rect_stroke(rect, radius, (1., p.border), egui::StrokeKind::Inside);
    (rect, r)
}
pub fn dropdown_button(ui: &mut Ui, text: &str, width: f32) -> Response {
    let button = ui.add_sized([width, ui.spacing().interact_size.y], egui::Button::new(""));
    button
        .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), text));
    let color = ui.style().interact(&button).text_color();
    let mut text_rect = button.rect.shrink2(vec2(8., 0.));
    text_rect.max.x -= 14.;
    let mut job = egui::text::LayoutJob::simple(
        text.into(),
        egui::TextStyle::Button.resolve(ui.style()),
        color,
        text_rect.width().max(0.),
    );
    job.wrap.max_rows = 1;
    let galley = ui.painter().layout_job(job);
    let height = galley.size().y;
    ui.painter().with_clip_rect(text_rect).galley(
        text_rect.left_center() - vec2(0., height * 0.5),
        galley,
        color,
    );
    let tip = button.rect.right_center() - vec2(10., -2.);
    ui.painter().add(Shape::line(
        vec![tip + vec2(-4., -4.), tip, tip + vec2(4., -4.)],
        Stroke::new(1.3, color),
    ));
    button
}

pub fn glyph(ui: &Ui, points: Vec<egui::Pos2>, color: egui::Color32, filled: bool) {
    ui.painter().add(if filled {
        Shape::convex_polygon(points, color, Stroke::NONE)
    } else {
        Shape::closed_line(points, Stroke::new(1.3, color))
    });
}

pub fn tool_text(ui: &mut Ui, c: &crate::config::Config, label: &str) -> Response {
    let accent = crate::theme::palette(c).accent;
    let text = ui.painter().layout_no_wrap(
        label.into(),
        egui::FontId::monospace(c.ui_font_size),
        accent,
    );
    let (rect, response) = tool(ui, c, text.size().x + 14.);
    ui.painter()
        .galley(rect.center() - text.size() * 0.5, text, accent);
    response
}
pub fn diagnostics(
    ui: &mut Ui,
    c: &crate::config::Config,
    s: &crate::i18n::Strings,
    errors: usize,
    warnings: usize,
) -> Response {
    if c.toolbar_style == "ascii" {
        return tool_text(
            ui,
            c,
            &s.ascii_counts
                .replace("{errors}", &errors.to_string())
                .replace("{warnings}", &warnings.to_string()),
        );
    }
    let accent = crate::theme::palette(c).accent;
    let size = c.ui_font_size;
    let labels = [errors, warnings].map(|n| {
        ui.painter()
            .layout_no_wrap(n.to_string(), egui::FontId::monospace(size), accent)
    });
    let (rect, response) = tool(ui, c, labels[0].size().x + labels[1].size().x + size * 3.8);
    let mut center = rect.left_center() + vec2(size, 0.);
    let filled = c.toolbar_style == "filled";
    let mark = if filled {
        crate::theme::palette(c).bg
    } else {
        accent
    };
    let stroke = Stroke::new(1.3, mark);
    for (i, label) in labels.into_iter().enumerate() {
        let p = |x, y| center + vec2(x, y) * size;
        if i == 0 {
            if filled {
                ui.painter().circle_filled(center, size * 0.46, accent);
            } else {
                ui.painter().circle_stroke(center, size * 0.46, stroke);
            }
            for sign in [-1., 1.] {
                ui.painter()
                    .line_segment([p(-0.19, -0.19 * sign), p(0.19, 0.19 * sign)], stroke);
            }
        } else {
            glyph(
                ui,
                vec![p(0., -0.51), p(-0.52, 0.42), p(0.52, 0.42)],
                accent,
                filled,
            );
            ui.painter()
                .line_segment([p(0., -0.16), p(0., 0.1)], stroke);
            ui.painter().circle_filled(p(0., 0.26), 0.8, mark);
        }
        let width = label.size().x;
        ui.painter()
            .galley(p(0.78, 0.) - vec2(0., label.size().y * 0.5), label, accent);
        center.x += width + size * 1.9;
    }
    response
}
pub fn row(ui: &mut Ui, label: &str, chord: &str, state: Option<Option<bool>>) -> egui::Response {
    let font = egui::TextStyle::Button.resolve(ui.style());
    let size = ui.available_width();
    let (rect, r) = ui.allocate_exact_size(
        egui::vec2(size, font.size.max(16.) + 8.),
        egui::Sense::click(),
    );

    if r.hovered() || r.has_focus() {
        ui.painter().rect_filled(
            rect,
            3.,
            ui.visuals().selection.bg_fill.gamma_multiply(0.45),
        );
    }
    let color = ui.visuals().text_color();
    let text = ui.painter().text(
        rect.left_center() + egui::vec2(7., 0.),
        egui::Align2::LEFT_CENTER,
        label,
        font.clone(),
        color,
    );
    if let Some(value) = state {
        paint(ui, text.right_center() + egui::vec2(10.5, 0.), value);
    }
    if !chord.is_empty() {
        ui.painter().text(
            rect.right_center() - egui::vec2(7., 0.),
            egui::Align2::RIGHT_CENTER,
            chord,
            font,
            ui.visuals().weak_text_color(),
        );
    }
    r
}

pub fn label_width<'a>(ui: &Ui, labels: impl Iterator<Item = &'a str>, padding: f32) -> f32 {
    let font = egui::TextStyle::Button.resolve(ui.style());
    labels
        .map(|name| {
            ui.painter()
                .layout_no_wrap(name.into(), font.clone(), ui.visuals().text_color())
                .size()
                .x
                + padding
        })
        .fold(0., f32::max)
        .ceil()
}
pub fn popup_width(ui: &mut Ui, labels: &[&str]) {
    ui.set_width(label_width(ui, labels.iter().copied(), 22.));
}
pub fn item(ui: &mut Ui, label: &str) -> Response {
    row(ui, label, "", None)
}

#[test]
fn popup_row_accepts_clicks_at_the_far_edge() {
    use egui::{Context, Event, PointerButton, RawInput};
    let ctx = Context::default();
    let mut rect = egui::Rect::NOTHING;
    let mut clicked = false;
    let mut run = |events| {
        ctx.run_ui(
            RawInput {
                events,
                ..Default::default()
            },
            |ui| {
                ui.set_width(340.);
                let response = item(ui, &crate::i18n::Strings::default().save);
                rect = response.rect;
                clicked = response.clicked();
            },
        )
        .textures_delta
        .clear();
        (rect, clicked)
    };
    let (bounds, _) = run(vec![]);
    assert_eq!(bounds.width(), 340.);
    let pos = bounds.right_center() - vec2(2., 0.);
    let button = |pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    assert!(run(vec![Event::PointerMoved(pos), button(true), button(false)]).1);
}

pub fn hover_scrollbar(ui: &mut Ui, width: f32) {
    let scroll = &mut ui.spacing_mut().scroll;
    scroll.floating = true;
    scroll.floating_allocated_width = 0.;
    scroll.bar_width = width;
    scroll.floating_width = width;
    scroll.dormant_background_opacity = 0.;
    scroll.dormant_handle_opacity = 0.;
    scroll.active_handle_opacity = 0.;
    scroll.active_background_opacity = 0.;
    scroll.interact_handle_opacity = 1.;
}

// Paint each background pixel once, leaving the vertically ordered cutouts transparent.
pub fn background_around(
    mut area: egui::Rect,
    holes: impl IntoIterator<Item = egui::Rect>,
    color: egui::Color32,
) -> Shape {
    let mut shapes = Vec::new();
    let mut fill = |rect: egui::Rect| {
        if rect.is_positive() {
            shapes.push(Shape::rect_filled(rect, 0., color));
        }
    };
    for hole in holes {
        let hole = area.intersect(hole);
        if !hole.is_positive() {
            continue;
        }
        let (top, rest) = area.split_top_bottom_at_y(hole.top());
        let (row, bottom) = rest.split_top_bottom_at_y(hole.bottom());
        fill(top);
        fill(row.split_left_right_at_x(hole.left()).0);
        fill(row.split_left_right_at_x(hole.right()).1);
        area = bottom;
    }
    fill(area);
    Shape::Vec(shapes)
}
