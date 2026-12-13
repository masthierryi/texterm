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
