//! The problems as a log that floats over the panels, and the gauges. The errors and warnings
//! are the ones of the panel of problems.
//!
//! In: the space of the window. Out: the message that was clicked. Only the log takes clicks
//! and the wheel.
use super::{
    below::{WHITE, label},
    *,
};
use egui::{Color32 as C, Sense};

const GOLD: C = C::from_rgb(255, 210, 106);
const RED: C = C::from_rgb(255, 126, 100);

fn copy_button(ui: &Ui, r: Rect, tip: &str) -> bool {
    let response = ui
        .interact(r, ui.auto_id_with(("copy", tip)), Sense::click())
        .on_hover_text(tip);
    let color = if response.hovered() { GOLD } else { WHITE };
    ui.painter().rect_filled(r, 0., C::from_black_alpha(154));
    ui::icons::paint(ui.painter(), r, "copy", r.height().min(15.) - 2., color);
    response.clicked()
}

impl Texterm {
    /// What the compiler and the checks say, over the panels.
    pub(in crate::app) fn floating_problems(
        &mut self,
        ui: &Ui,
        window: Rect,
        gauges: Option<Rect>,
    ) {
        let ctx = ui.ctx();
        let warnings = self.issues.iter().filter(|d| d.warning).count();
        if let Some(area) = gauges {
            let total = lines::lines(ctx, self);
            let b = Brush {
                painter: ui.painter(),
                p: crate::theme::palette(&self.config),
            };
            let errors = self.issues.len() - warnings;
            let skin = ui::styles::active(&self.config).skin();
            skin.gauges(b, area, warnings, errors, total);
            let count = format!("{} {}", total, tr("lines"));
            let info = Rect::from_min_size(area.right_top() + vec2(5., 0.), vec2(112., 16.));
            if info.right() < window.right() {
                label(ui, info, &count, WHITE, false);
            }
            ui.interact(area, ui.id().with("xp"), Sense::hover())
                .on_hover_text(format!("{count}  -  {} / 100", total % 100));
        }
        let expanded = self.config.show_problems_panel;
        // The log would float over the welcome page.
        if self.home.is_some()
            || !self.sees(Panel::Problems)
            || (!expanded && (!self.config.show_status_bar || !self.sees(Panel::Status)))
        {
            return;
        }
        let narrow = window.width() < 980. || window.height() < 540.;
        let space = (window.width() - (window.width() * 0.48).clamp(205., 362.)) / 2.;
        let w = if expanded {
            window.width().min(590.) - 12.
        } else if narrow {
            if space < 133. {
                147.
            } else {
                (space - 8.).min(147.)
            }
        } else {
            (window.width() * 0.27).min(435.)
        };
        let h = if expanded {
            (window.height() * 0.45).min(320.)
        } else if narrow {
            24.
        } else {
            96.
        };
        let lift = if (narrow && space < 133.)
            || (expanded && self.config.show_status_bar && self.sees(Panel::Status))
        {
            84.
        } else {
            4.
        };
        let at = window.left_bottom() + vec2(if narrow { 1. } else { 5. }, -lift - h);
        let id = egui::Id::new("floating_problems");
        egui::Area::new(id)
            .order(egui::Order::Middle)
            .fixed_pos(at)
            .movable(false)
            .fade_in(false)
            .show(ctx, |ui| {
                ui.set_min_size(vec2(w, h));
                let area = Rect::from_min_size(ui.min_rect().min, vec2(w, h));

                self.log(ui, area, warnings, self.issues.len() - warnings);
            });
    }

    fn log(&mut self, ui: &mut Ui, area: Rect, warnings: usize, errors: usize) {
        let id = ui.id().with("log_tab");
        let mut tab = ui.data(|d| d.get_temp::<usize>(id)).unwrap_or(0);
        let compact = area.height() <= 24.;
        let header = if compact { 24. } else { 19. };
        let tabs = if compact {
            [
                tr("Log").to_owned(),
                format!("W {warnings}"),
                format!("E {errors}"),
            ]
        } else {
            [
                tr("Log").to_owned(),
                format!("{} {warnings}", tr("Warnings")),
                format!("{} {errors}", tr("Errors")),
            ]
        };
        let ink = [WHITE, GOLD, RED];
        let width = ((area.width() - if compact { 22. } else { 48. }) / 3.).min(124.);
        let expanded = self.config.show_problems_panel;
        if expanded && !self.compiler_tab && tab == 0 {
            tab = if errors > 0 { 2 } else { 1 };
        }
        let button = Rect::from_min_size(area.right_top() - vec2(22., 0.), vec2(22., header));
        let toggle = ui
            .interact(button, id.with("expand"), Sense::click())
            .on_hover_text(&self.strings.problems);
        ui.painter().rect_filled(
            button,
            0.,
            C::from_black_alpha(if toggle.hovered() { 232 } else { 156 }),
        );
        ui::icons::paint(
            ui.painter(),
            button,
            if expanded { "close" } else { "up" },
            14.,
            WHITE,
        );
        if !compact
            && tab == 0
            && copy_button(ui, button.translate(vec2(-24., 0.)), &self.strings.copy_log)
        {
            ui.ctx().copy_text(crate::privacy::redact(&self.build_log));
        }
        if toggle.clicked() {
            self.action(Action::Problems, ui.ctx());
            self.compiler_tab = tab == 0;
        }
        for (i, title) in tabs.iter().enumerate() {
            let r = Rect::from_min_size(
                area.min + vec2(i as f32 * width, 0.),
                vec2(width - 1., header),
            );
            let b = ui
                .interact(r, id.with(i), Sense::click())
                .on_hover_text(title);
            if b.clicked() {
                if compact {
                    self.action(Action::Problems, ui.ctx());
                }
                tab = i;
                self.compiler_tab = i == 0;
                ui.data_mut(|d| d.insert_temp(id, tab));
            }
            let alpha = if i == tab {
                175
            } else if b.hovered() {
                150
            } else {
                98
            };
            ui.painter().rect_filled(r, 0., C::from_black_alpha(alpha));
            label(
                ui,
                r.shrink2(vec2(if compact { 3. } else { 6. }, 0.)),
                title,
                ink[i],
                false,
            );
        }
        if compact {
            return;
        }
        let body = area.with_min_y(area.top() + 19.);
        ui.painter().rect_filled(body, 0., C::from_black_alpha(148));
        let step = if expanded { 21. } else { 15. };
        let rows = (body.height() / step).floor() as usize;
        let mut jump = None;
        let mut enlarge = false;
        let mut lines = Vec::new();
        if tab == 0 {
            let take = if expanded {
                usize::MAX
            } else {
                rows.saturating_sub(1)
            };
            lines.extend(
                self.build_log
                    .lines()
                    .rev()
                    .filter(|s| !s.trim().is_empty())
                    .take(take)
                    .map(|s| (None, s)),
            );
            lines.reverse();
            lines.push((None, ""));
        } else {
            lines.extend(
                self.issues
                    .iter()
                    .filter(|d| d.warning == (tab == 1))
                    .map(|d| (Some(d), d.message.as_str())),
            );
            if lines.is_empty() {
                lines.push((None, tr("No problems")));
            }
        }
        let mut column = ui.new_child(egui::UiBuilder::new().max_rect(body));
        column.set_clip_rect(body);
        column.spacing_mut().item_spacing.y = 0.;
        egui::ScrollArea::vertical()
            .id_salt(("history", tab, expanded))
            .stick_to_bottom(tab == 0)
            .auto_shrink([false, false])
            .min_scrolled_height(0.)
            .show_rows(&mut column, step, lines.len(), |ui, range| {
                for i in range {
                    let (diagnostic, text) = lines[i];
                    let (prefix, color, message) = if let Some(d) = diagnostic {
                        (
                            d.severity(&self.strings),
                            ink[tab],
                            format!("{}  {}", d.location(None), crate::i18n::tr_message(text)),
                        )
                    } else if text.is_empty() {
                        (tr("System"), WHITE, self.document_state())
                    } else {
                        let found = self
                            .issues
                            .iter()
                            .find(|d| !d.message.is_empty() && text.contains(&d.message));
                        let (prefix, color) = found.map_or(("texterm", WHITE), |d| {
                            (
                                d.severity(&self.strings),
                                if d.warning { GOLD } else { RED },
                            )
                        });
                        (prefix, color, text.to_string())
                    };
                    let text = format!("[{prefix}] {}", crate::privacy::redact(&message));
                    let (mut r, _) =
                        ui.allocate_exact_size(vec2(ui.available_width(), step), Sense::hover());
                    if diagnostic.is_some() {
                        let copy = r.with_min_x(r.right() - 22.);
                        r.set_right(copy.left());
                        if copy_button(ui, copy, tr("Copy")) {
                            ui.ctx().copy_text(text.clone());
                        }
                    }
                    let b = ui.interact(r, ui.id().with(("message", i)), Sense::click());
                    if b.hovered() {
                        ui.painter().rect_filled(r, 0., C::from_white_alpha(24));
                    }
                    label(ui, r.shrink2(vec2(5., 0.)), &text, color, false);
                    if b.on_hover_text(text).clicked() {
                        jump = diagnostic.cloned();
                        enlarge = jump.is_none() && !expanded;
                    }
                }
            });
        if enlarge {
            self.action(Action::Problems, ui.ctx());
            self.compiler_tab = tab == 0;
        }
        if let Some(d) = jump {
            self.go_to_problem(&d, ui.ctx());
        }
    }
}
