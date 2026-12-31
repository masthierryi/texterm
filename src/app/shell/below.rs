//! The tools below: a row of buttons over the floor, with the state of the document around
//! it, and what is seen at the sides of the panes.
//!
//! In: the space that the bar on top leaves. Out: the tool that was clicked, and where the
//! gauges go.
use super::*;
use egui::{Align2, Color32 as C, Sense};

pub(super) const WHITE: C = C::WHITE;

/// Text with a shadow of one pixel, cut where its column ends.
pub(super) fn label(ui: &Ui, r: Rect, text: &str, color: C, right: bool) {
    let font = ui::fonts::medium(ui.ctx(), r.height().min(16.));
    let mut job = egui::text::LayoutJob::simple_singleline(text.into(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(r.width().max(0.));
    let g = ui.painter().layout_job(job);
    let side = if right {
        Align2::RIGHT_CENTER
    } else {
        Align2::LEFT_CENTER
    };
    let at = side.align_size_within_rect(g.size(), r).min;
    ui.painter()
        .galley_with_override_text_color(at + vec2(1., 1.), g.clone(), C::BLACK);
    ui.painter().galley(at, g, color);
}

impl Texterm {
    /// The floor and the sides. Gives back the place of the gauges.
    pub(super) fn tools_below(&mut self, ui: &mut Ui, c: &Config, command: bool) -> Option<Rect> {
        let mut gauges = None;
        let mut action = None;
        let skin = ui::styles::active(c).skin();
        let p = crate::theme::palette(c);
        let shares = skin.look().place.outside;
        let alpha = ui::styles::backdrop::pane_base(c).a();
        let side = |panel: egui::Panel, size: f32| {
            panel
                .resizable(false)
                .show_separator_line(false)
                .exact_size(size)
                .frame(UiFrame::NONE)
        };
        if self.sees(Panel::LeftBar) || c.show_status_bar || command {
            let height = if ui.available_height() < 365. {
                52.
            } else {
                70.
            };
            action = side(egui::Panel::bottom("tools_below"), height)
                .show(ui, |ui| {
                    let painter = ui.painter();
                    skin.floor(
                        Brush { painter, p },
                        ui.max_rect(),
                        alpha,
                        c.style_decorations,
                    );
                    self.hud(ui, command, &mut gauges)
                })
                .inner;
        }
        let room = ui.available_rect_before_wrap();
        let wide = ((room.width() - 880.) * 0.23)
            .min(room.height() * 0.2)
            .min(120.);
        if wide >= 44. && shares != [0.; 2] {
            for (panel, is_right, width) in [
                (egui::Panel::left("west"), false, wide * shares[0]),
                (egui::Panel::right("east"), true, wide * shares[1]),
            ] {
                let mut place = side(panel, width.round())
                    .show(ui, |ui| ui.max_rect())
                    .inner;
                // The frame goes up under the beam.
                if self.sees(Panel::Menu) {
                    place.min.y -= 8.;
                }
                // Through a translucent window the glass of the style is seen instead.
                if c.style_decorations && alpha == 255 {
                    let painter = ui.painter();
                    skin.outside(Brush { painter, p }, place, is_right);
                }
            }
        }
        if let Some(action) = action {
            self.toolbar_action(action, ui.ctx());
        }
        gauges
    }

    fn hud(&mut self, ui: &mut Ui, command: bool, gauges: &mut Option<Rect>) -> Option<Action> {
        let r = ui.max_rect();
        let inventory = self.sees(Panel::LeftBar);
        let status = self.sees(Panel::Status) && self.config.show_status_bar;
        let compact = r.height() < 65.;
        let width = (r.width() * 0.48).clamp(205., 362.).min(r.width());
        let center = Rect::from_center_size(r.center(), vec2(width, r.height()));
        let b = self.active();
        let line = b.line() + 1;
        let mut action = None;
        if status && !compact && !command {
            // The first row goes 12 points over the edge of the panels.
            *gauges = Some(
                center
                    .with_min_y(center.top() - 12.)
                    .with_max_y(center.top() + 19.),
            );
        }
        if inventory {
            let slots = center.with_min_y(r.bottom() - 46.);
            action = ui
                .scope_builder(egui::UiBuilder::new().max_rect(slots), |ui| {
                    self.left_bar(ui)
                })
                .inner;
        }
        if command {
            let prompt = if self.vim.searching {
                &self.strings.search_prompt
            } else {
                &self.strings.command_prompt
            };
            let row = r.with_max_y(r.top() + 22.);
            ui.painter().rect_filled(row, 0., C::from_black_alpha(218));
            label(
                ui,
                row,
                &format!("{prompt}{}", self.vim.command),
                WHITE,
                false,
            );
            return action;
        }
        if !status {
            return action;
        }
        let right = r.with_min_x(center.right() + 6.).shrink2(vec2(6., 4.));
        let pos = message(&self.strings.status_position, "line", &line.to_string());
        let pos = message(&pos, "column", &(b.column() + 1).to_string());
        let ending = if b.newline() == "\r\n" { "CRLF" } else { "LF" };
        let mode = self.mode_name();
        let rows = [
            pos,
            format!("UTF-8 | {ending}"),
            tr(self.format().name()).to_owned(),
            mode,
        ];
        let count = if compact { 3 } else { 4 };
        for (i, text) in rows.iter().take(count).enumerate() {
            let size = vec2(right.width(), 15.);
            let row = Rect::from_min_size(
                right.left_bottom() - vec2(0., 15. * (count - i) as f32),
                size,
            );
            label(ui, row, text, WHITE, true);
            if i == 3
                && ui
                    .interact(row, ui.id().with("mode"), Sense::click())
                    .clicked()
            {
                action = Some(Action::SetVim(self.config.editor_mode != "vim"));
            }
        }
        action
    }
}
