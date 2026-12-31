//! What Blocks arranges in its own way: at the bottom, over the floor, the inventory with the
//! tools, the hearts, the food and the lines written; at the sides, the windows of the room;
//! and the problems as a chat that floats over the panels.
//!
//! In: the space that the bar on top leaves. Out: the tool or the message that was clicked.
//! The errors and warnings are the ones of the panel of problems.
mod xp;
use super::*;
use egui::{Align2, Color32 as C, Sense};
use ui::styles::blocks;

/// The width, with text at 13, from which each piece fits.
const ROOM_FOR_MENU: f32 = 970.;
const ROOM_FOR_FINDER: f32 = 1140.;
const ROOM_FOR_RECIPE: f32 = 1320.;
const ROOM_FOR_SWITCH: f32 = 825.;

const WHITE: C = C::WHITE;
const GOLD: C = C::from_rgb(255, 210, 106);
const RED: C = C::from_rgb(255, 126, 100);

/// Whether the menu needs a line of its own.
pub(in crate::app) fn is_narrow(width: f32, c: &Config) -> bool {
    width < unit(c, ROOM_FOR_MENU)
}

/// Text with a shadow of one pixel, cut where its column ends.
fn label(ui: &Ui, r: Rect, text: &str, color: C, right: bool) {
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
    pub(super) fn blocks_toolbar(&mut self, ui: &mut Ui, show_menu: bool, asked: &mut Asked) {
        let bar = ui.max_rect();
        let width = bar.width() * 13. / self.config.ui_font_size;
        let is_document = self.active().kind == BufferKind::Document;
        let right_edge = right_side(ui, &self.config, |ui| {
            let no_sidebar = !self.sees(Panel::LeftBar);
            self.panel_buttons(
                ui,
                no_sidebar && width >= 800.,
                no_sidebar && width >= 1050.,
                asked,
            );
            ui.add_space(4.);
            self.compile_button(
                ui,
                width < 540.,
                (width > ROOM_FOR_EXTRAS).then_some(width > ROOM_FOR_RECIPE),
                asked,
            );
            if is_document && self.config.has(Module::Fast) {
                if width > ROOM_FOR_SWITCH {
                    self.mode_switch(ui, asked);
                } else {
                    let toggle = Action::TogglePreview;
                    ui.add_enabled_ui(toggle.fits(self.format()), |ui| {
                        self.bar_button(ui, "bolt", toggle, self.is_fast(), asked)
                    });
                }
            }
            if width <= ROOM_FOR_FINDER {
                self.bar_button(ui, "search", Action::Quick, self.finder.is_some(), asked);
            }
        });
        let room = bar.with_max_x(right_edge - 8.);
        let most = 32. * self.config.ui_font_size;
        let is_wide = width >= ROOM_FOR_MENU;
        let left_edge = left_side(ui, &self.config.clone(), room, |ui| {
            // A narrow window has the menu in a line of its own.
            if !self.menu_button(ui, show_menu && is_wide, most) && !show_menu {
                asked.action = asked.action.or(self.project_names(ui, width));
            }
        });
        let free = Rect::from_x_y_ranges(left_edge + 8.0..=right_edge - 8., bar.y_range());
        let field = free.width().min(280.);
        if width > ROOM_FOR_FINDER && field > 80. {
            let x = (bar.center().x - field / 2.).clamp(free.left(), free.right() - field);
            let place = Rect::from_min_size(pos2(x, bar.top()), vec2(field, bar.height()));
            in_line(ui, place, |ui| self.finder_box(ui, field, asked));
        }
    }

    /// The floor and the windows. Gives back the place of the gauges.
    pub(super) fn blocks_room(&mut self, ui: &mut Ui, c: &Config, command: bool) -> Option<Rect> {
        let mut gauges = None;
        let mut action = None;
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
            action = side(egui::Panel::bottom("blocks_hud"), height)
                .show(ui, |ui| {
                    let (painter, rect) = (ui.painter(), ui.max_rect());
                    if c.style_decorations {
                        blocks::floor(painter, rect, alpha);
                    } else {
                        blocks::plain_floor(painter, rect, alpha);
                    }
                    self.blocks_hud(ui, command, &mut gauges)
                })
                .inner;
        }
        let room = ui.available_rect_before_wrap();
        let wide = ((room.width() - 880.) * 0.23)
            .min(room.height() * 0.2)
            .min(120.);
        if wide >= 44. {
            for (panel, is_right, width) in [
                (egui::Panel::left("west"), false, wide),
                (egui::Panel::right("east"), true, wide * 0.83),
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
                    blocks::outside(ui.painter(), place, is_right);
                }
            }
        }
        if let Some(action) = action {
            self.toolbar_action(action, ui.ctx());
        }
        gauges
    }

    fn blocks_hud(
        &mut self,
        ui: &mut Ui,
        command: bool,
        gauges: &mut Option<Rect>,
    ) -> Option<Action> {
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

    /// What the compiler and the checks say, as a chat that floats over the panels, and the
    /// gauges. Only the chat takes clicks and the wheel.
    pub(in crate::app) fn blocks_messages(&mut self, ui: &Ui, window: Rect, gauges: Option<Rect>) {
        let ctx = ui.ctx();
        let warnings = self.issues.iter().filter(|d| d.warning).count();
        if let Some(area) = gauges {
            let total = xp::lines(ctx, self);
            blocks::gauges(
                ui.painter(),
                area,
                warnings,
                self.issues.len() - warnings,
                total,
            );
            let count = format!("{} {}", total, tr("lines"));
            let info = Rect::from_min_size(area.right_top() + vec2(5., 0.), vec2(112., 16.));
            if info.right() < window.right() {
                label(ui, info, &count, WHITE, false);
            }
            ui.interact(area, ui.id().with("xp"), Sense::hover())
                .on_hover_text(format!("{count}  -  {} / 100", total % 100));
        }
        let expanded = self.config.show_problems_panel;
        // The chat would float over the welcome page.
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
        let id = egui::Id::new("blocks_messages");
        egui::Area::new(id)
            .order(egui::Order::Middle)
            .fixed_pos(at)
            .movable(false)
            .fade_in(false)
            .show(ctx, |ui| {
                ui.set_min_size(vec2(w, h));
                let area = Rect::from_min_size(ui.min_rect().min, vec2(w, h));

                self.blocks_chat(ui, area, warnings, self.issues.len() - warnings);
            });
    }

    fn blocks_chat(&mut self, ui: &mut Ui, area: Rect, warnings: usize, errors: usize) {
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
                        (tr("System"), WHITE, self.document_state().1)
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
