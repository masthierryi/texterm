//! Where each pane goes in a frame, and what is painted behind them.
use super::*;
use egui::Color32;
use ui::styles::PaneFrame;

/// What the panes of one frame share while they are laid out.
struct Panes {
    /// The frame that some styles draw around each pane.
    frame: Option<PaneFrame>,
    /// Half of the space between two panes.
    gap: f32,
    row_height: f32,
    rects: Vec<Rect>,
    raised: Vec<Rect>,
    dividers: Vec<Divider>,
    /// The PDF pages, which paint their own background.
    canvas: Rect,
}

impl Panes {
    fn margin(&self) -> Margin {
        let gap = self.gap as i8;
        Margin {
            left: gap,
            right: gap,
            top: gap,
            bottom: 0,
        }
    }

    /// `rect` without its outer margin and without a bottom row of `bottom`.
    fn inset(&self, rect: Rect, bottom: f32) -> Rect {
        Rect::from_min_max(
            rect.min + vec2(self.gap, self.gap),
            rect.max - vec2(self.gap, bottom),
        )
    }

    fn add(&mut self, rect: Rect, bottom: f32) {
        if self.frame.is_some() {
            self.rects.push(self.inset(rect, bottom));
        }
    }

    fn surfaces(&self, raised_fill: Option<Color32>) -> Vec<egui::Shape> {
        let mut lifted = Vec::new();
        let radius = self.frame.map_or(0., |f| f.radius);
        if let Some(f) = self.frame {
            for rect in &self.rects {
                lifted.push(if rect.intersects(self.canvas) {
                    // Only the tab row remains above the viewer's own fill.
                    let mut tabs = *rect;
                    tabs.max.y = self.canvas.top();
                    if !tabs.is_positive() {
                        continue;
                    }
                    egui::Shape::rect_filled(
                        tabs,
                        egui::CornerRadius {
                            nw: radius as u8,
                            ne: radius as u8,
                            ..Default::default()
                        },
                        f.fill,
                    )
                } else {
                    egui::Shape::rect_filled(*rect, radius, f.fill)
                });
            }
        }
        if let Some(fill) = raised_fill {
            lifted.extend(self.raised.iter().map(|&rect| {
                let r = if self.rects.contains(&rect) {
                    radius
                } else {
                    0.
                };
                egui::Shape::rect_filled(rect, r, fill)
            }));
        }
        lifted
    }
}

impl Texterm {
    fn problems_open(&self) -> bool {
        self.config.show_problems_panel && self.problems_before_status_hide.is_none()
    }

    fn status_height(&self) -> f32 {
        if self.config.show_status_bar {
            ui::styles::active(&self.config).row_height(&self.config)
        } else {
            0.
        }
    }

    /// Lays out and paints every pane.
    pub(super) fn workspace(&mut self, ui: &mut Ui, ctx: &Context, show_menu: bool) {
        let background =
            ui::styles::backdrop::pane_base(self.settings.as_ref().unwrap_or(&self.config));
        let style = ui::styles::active(&self.config);
        let cards = style.layout() == ui::styles::PanelLayout::FloatingCards;
        // Thick borders must never overlap content, so they widen the inset.
        let padding = (self.config.padding
            + self.config.border_width
            + if cards { style.geometry().card_gap } else { 0. })
        .round()
        .clamp(0., 127.) as i8;
        let backdrop = ui.painter().add(egui::Shape::Noop);
        let raised = ui.painter().add(egui::Shape::Noop);
        let grain = ui.painter().add(egui::Shape::Noop);
        // Modern GUI frames each pane.
        let frame = style.pane_frame(
            &self.config,
            crate::theme::palette(&self.config),
            background,
        );
        let mut panes = Panes {
            frame,
            gap: frame.map_or(0., |f| (f.gap / 2.).round()),
            row_height: style.row_height(&self.config),
            rects: vec![],
            raised: vec![],
            dividers: vec![],
            canvas: Rect::NOTHING,
        };
        let frame = UiFrame::new()
            .stroke(egui::Stroke::new(
                self.config.border_width,
                crate::theme::palette(&self.config).border,
            ))
            .inner_margin(Margin::same(padding))
            .show(ui, |ui| {
                let size = ui.available_size();
                ui.set_min_size(size);
                if self.config.show_project_tree {
                    self.tree_panel(ui, ctx, &mut panes);
                }
                if show_menu {
                    egui::Panel::top("menu")
                        .resizable(false)
                        .frame(UiFrame::new().inner_margin(Margin::symmetric(12, 0)))
                        .show(ui, |ui| {
                            self.menu(ui);
                        });
                }
                if self.chat.as_ref().is_some_and(|chat| chat.open) {
                    self.chat_panel(ui, ctx, &mut panes);
                }
                if self.show_pdf && self.config.pdf_window {
                    self.pdf_window(ctx, panes.row_height);
                } else if self.show_pdf {
                    self.pdf_panel(ui, &mut panes);
                }
                let topbar = !self.diffs.views.is_empty()
                    || self.config.enable_editor_tabs
                    || self.buffers.iter().any(|b| b.review_snapshot);
                let mut tabs = Rect::NOTHING;
                if topbar {
                    let bar = egui::Panel::top("editor_topbar")
                        .resizable(false)
                        .show_separator_line(!cards)
                        .frame(UiFrame::new().outer_margin(panes.margin()))
                        .show(ui, |ui| self.editor_tabs(ui));
                    tabs = panes.inset(bar.response.rect, 0.);
                }
                let mut dropup_open = false;
                if self.config.show_status_bar || self.vim.mode == VimMode::Command {
                    egui::Panel::bottom("statusline")
                        .show_separator_line(!cards)
                        .exact_size(panes.row_height)
                        .resizable(false)
                        .frame(UiFrame::new().inner_margin(Margin::symmetric(12, 0)))
                        .show(ui, |ui| {
                            ui.style_mut().override_font_id =
                                Some(FontId::new(self.config.ui_font_size, self.ui_font.clone()));
                            dropup_open = self.statusline(ui);
                        });
                }
                if self.config.live_preview_strip
                    && self.diffs.active.is_none()
                    && !dropup_open
                    && self.buffers[self.active].kind == BufferKind::Tex
                {
                    self.live_strip.show(
                        ui,
                        &self.buffers[self.active],
                        &self.config,
                        &self.strings,
                    );
                }
                if self.problems_open() {
                    self.problems_panel(ui, ctx, &mut panes);
                }
                self.center_panel(ui, &mut panes, topbar, tabs);
            });
        ui.painter().set(
            backdrop,
            ui::widgets::background_around(frame.response.rect, [panes.canvas], background),
        );
        let lifted = panes.surfaces(style.raised_fill(&self.config, background));
        ui.painter().set(raised, egui::Shape::Vec(lifted));
        ui.painter().set(
            grain,
            ui::styles::backdrop::grain_around(
                ctx,
                frame.response.rect,
                panes.canvas,
                self.settings.as_ref().unwrap_or(&self.config),
            ),
        );
        let palette = crate::theme::palette(&self.config);
        if self.config.padding > 0. && self.config.padding_border {
            let inner = frame
                .response
                .rect
                .shrink(f32::from(padding) + self.config.border_width);
            ui.painter().rect_stroke(
                inner.expand(0.5),
                if cards {
                    style.button_radius(&self.config)
                } else {
                    0
                },
                (self.config.border_width, palette.border),
                egui::StrokeKind::Outside,
            );
        }
        if let Some(f) = panes.frame {
            // Each surface rounds its own fill. A second translucent mask
            // over the workbench would darken all four corners.
            for rect in &panes.rects {
                ui.painter()
                    .rect_stroke(*rect, f.radius, f.stroke, egui::StrokeKind::Inside);
            }
        }
        let enabled = !self.menu_open
            && self.settings.is_none()
            && self.info.is_none()
            && !ctx.memory(|m| m.top_modal_layer().is_some());
        for divider in panes.dividers {
            if let Some(drag) = divider.show(ui, palette, enabled && self.split_drag.is_none()) {
                self.split_drag = Some(drag);
            }
        }
    }

    fn tree_panel(&mut self, ui: &mut Ui, ctx: &Context, panes: &mut Panes) {
        let old = self.config.hide_build_files;
        let area = ui.available_rect_before_wrap();
        let split = Divider::tree(
            area,
            &self.config,
            self.project.splits,
            self.show_pdf,
            self.chat.as_ref().is_some_and(|chat| chat.open),
        );
        panes.dividers.push(split);
        let panel = match self.config.project_tree_side {
            config::PaneSide::Left => egui::Panel::left("tree"),
            config::PaneSide::Right => egui::Panel::right("tree"),
        };
        let tree_panel = panel
            .resizable(false)
            .show_separator_line(false)
            .exact_size(split.size)
            .frame(UiFrame::new().outer_margin(panes.margin()))
            .show(ui, |ui| {
                self.tree.show(
                    ui,
                    &self.strings,
                    &self.project,
                    &mut self.config,
                    self.git.as_ref().and_then(|g| g.repo.as_ref()),
                )
            });
        if panes.frame.is_some() {
            // The tree toolbar stays outside, level with the status bar.
            let tools = if self.project.project_root.is_some() {
                panes.row_height
            } else {
                0.
            };
            panes.add(tree_panel.response.rect, tools);
            panes.raised.extend(panes.rects.last());
        } else {
            panes.raised.push(tree_panel.response.rect);
        }
        let request = tree_panel.inner;
        if old != self.config.hide_build_files
            && (!self.config.remember_project_state || self.project.project_root.is_none())
        {
            self.persist(self.config.clone(), ctx);
        }
        if let Some(request) = request {
            let from_tree = matches!(request, Request::Open(_));
            self.project_request(request);
            if from_tree {
                self.focus_editor = false;
                ctx.memory_mut(|m| m.request_focus(Tree::focus_id()));
            }
        }
    }

    fn chat_panel(&mut self, ui: &mut Ui, ctx: &Context, panes: &mut Panes) {
        let status_height = self.status_height();
        let Some(chat) = &mut self.chat else { return };
        let bounds = ui.available_rect_before_wrap();
        let split = Divider::chat(
            bounds,
            self.project.splits,
            self.show_pdf && !self.config.pdf_window,
        );
        panes.dividers.push(split);
        let panel = egui::Panel::right("ai_dock")
            .resizable(false)
            .exact_size(split.size)
            .show_separator_line(false)
            .frame(
                UiFrame::new()
                    .inner_margin(Margin::symmetric(7, 4))
                    .outer_margin(panes.margin()),
            )
            .show(ui, |ui| {
                if self.config.show_status_bar {
                    ui.set_max_height((ui.available_height() - panes.row_height).max(0.));
                }
                ui.set_clip_rect(ui.clip_rect().intersect(ui.max_rect()));
                chat.show(
                    ui,
                    self.settings.as_ref().unwrap_or(&self.config),
                    &self.strings,
                    &self.project,
                    &self.buffers[self.active],
                )
            });
        if !chat.open {
            self.focus_editor = true;
            ctx.request_repaint();
        }
        panes.add(panel.response.rect, status_height);
        if let Some(config) = chat.config_change(&self.config) {
            self.persist(config, ctx);
        }
        if let Some(edit) = panel.inner {
            self.cancel_figure();
            self.completion = None;
            self.tabstops = None;
            edit.apply(&mut self.buffers[self.active]);
            self.focus_editor = true;
            self.reveal_cursor = true;
        }
    }

    /// The viewer in a window of its own, for a second monitor. Closing it
    /// brings the PDF back beside the text.
    fn pdf_window(&mut self, ctx: &Context, row_height: f32) {
        let main = self.build_path();
        let name = main
            .as_deref()
            .and_then(Path::file_stem)
            .unwrap_or_default();
        let window = egui::ViewportBuilder::default()
            .with_title(format!("{} — PDF", name.to_string_lossy()))
            .with_inner_size([720., 900.])
            .with_min_inner_size([320., 240.]);
        let id = egui::ViewportId::from_hash_of("pdf_window");
        let is_closed = ctx.show_viewport_immediate(id, window, |ui, _| {
            let palette = crate::theme::palette(&self.config);
            let area = ui.max_rect();
            ui.painter().rect_filled(area, 0., palette.bg.to_opaque());
            self.pdf_pane(ui, row_height);
            ui.input(|i| i.viewport().close_requested())
        });
        if is_closed {
            let mut config = self.config.clone();
            config.pdf_window = false;
            self.persist(config, ctx);
        }
    }

    fn pdf_panel(&mut self, ui: &mut Ui, panes: &mut Panes) {
        self.pdf_bounds = ui.available_rect_before_wrap();
        let split = Divider::pdf(self.pdf_bounds, &self.config, self.project.splits);
        panes.dividers.push(split);
        let panel = match self.config.pdf_viewer_side {
            config::PaneSide::Right => egui::Panel::right("pdf_dock"),
            config::PaneSide::Left => egui::Panel::left("pdf_dock"),
        };
        let panel = panel
            .resizable(false)
            .exact_size(split.size)
            .show_separator_line(false)
            .frame(UiFrame::new().outer_margin(panes.margin()))
            .show(ui, |ui| self.pdf_pane(ui, panes.row_height));
        panes.canvas = panel.inner;
        let pdf_rect = panel.response.rect;
        // The viewer's own bottom row lines up with the status bar.
        panes.add(pdf_rect, self.status_height());
    }

    fn problems_panel(&mut self, ui: &mut Ui, ctx: &Context, panes: &mut Panes) {
        let mut bounds = ui.available_rect_before_wrap();
        if panes.canvas.is_positive() {
            match self.config.pdf_viewer_side {
                config::PaneSide::Right => bounds.max.x = bounds.max.x.min(panes.canvas.left()),
                config::PaneSide::Left => bounds.min.x = bounds.min.x.max(panes.canvas.right()),
            }
        }
        let split = Divider::problems(bounds, &self.config, self.project.splits);
        panes.dividers.push(split);
        let main = self.build_path();
        let panel = egui::Panel::bottom("problems")
            .resizable(false)
            .show_separator_line(false)
            .exact_size(split.size)
            .frame(
                UiFrame::new()
                    .inner_margin(Margin {
                        top: 4,
                        ..Default::default()
                    })
                    .outer_margin(panes.margin()),
            )
            .show(ui, |ui| {
                ui.set_clip_rect(ui.clip_rect().intersect(bounds));
                ui::problems_panel::panel(
                    ui,
                    &self.issues,
                    &self.strings,
                    &self.config,
                    &mut self.compiler_tab,
                    (&self.build_log, &self.build_summary),
                    main.as_deref().and_then(Path::parent),
                )
            });
        panes.add(panel.response.rect.intersect(bounds), 0.);
        let (close, jump) = panel.inner;
        if close {
            self.action(Action::Problems, ctx)
        }
        if let Some(d) = jump
            && d.target(main.as_deref()).is_none_or(|path| {
                Some(&path) == self.active().path.as_ref() || self.open_project_file(path)
            })
        {
            if let Some(main) = main {
                self.project.main_tex = Some(main);
            }
            let pos = d.position(self.active());
            self.jump_to(pos, ctx);
        }
    }

    /// The editor or a comparison. `tabs` is the row above, if any.
    fn center_panel(&mut self, ui: &mut Ui, panes: &mut Panes, topbar: bool, tabs: Rect) {
        let gap = panes.gap as i8;
        let central = egui::CentralPanel::default()
            .frame(
                UiFrame::new()
                    .inner_margin(Margin::symmetric(12, 0))
                    .outer_margin(Margin {
                        left: gap,
                        right: gap,
                        // The tab bar above already holds the top gap.
                        top: if topbar { 0 } else { gap },
                        bottom: if self.problems_open() { gap } else { 0 },
                    }),
            )
            .show(ui, |ui| {
                if self.diffs.active.is_some() {
                    self.diff_pane(ui);
                } else {
                    self.conflict_banner(ui);
                    self.editor(ui);
                }
            });
        if panes.frame.is_some() {
            let r = central.response.rect;
            let top = if topbar { 0. } else { panes.gap };
            let bottom = if self.problems_open() { panes.gap } else { 0. };
            let body = Rect::from_min_max(
                r.min + vec2(panes.gap, top),
                r.max - vec2(panes.gap, bottom),
            );
            panes.rects.push(tabs.union(body));
        }
    }
}
