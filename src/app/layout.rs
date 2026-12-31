//! Where each panel goes in a frame, and what is painted behind them.
//!
//! `workspace` goes through the list of panels in sight, from the edge to the middle, and
//! each takes its part of the space that was left (`Panes::dock`). The editor gets the
//! rest. The list comes from `config.panels`; what F1 to F4 hide is in `self.hidden` and
//! does not touch the settings.
use super::*;
use crate::panels::{Hide, Panel, Side};
use egui::Color32;
use ui::styles::{PaneFrame, graphic::Brush};

/// What the panels of a frame share while they are laid out.
pub(super) struct Panes {
    skin: &'static dyn ui::styles::Skin,
    /// How the graphical style frames each panel.
    frame: Option<PaneFrame>,
    shadow: Option<egui::Shadow>,
    /// Half of the space between two panels.
    gap: f32,
    row_height: f32,
    rects: Vec<(Rect, bool)>,
    decorations: bool,
    dividers: Vec<Divider>,
    /// The pages of the PDF, which paint their own background.
    canvas: Rect,
}

impl Panes {
    pub(super) fn new(config: &Config) -> Self {
        let style = ui::styles::active(config);
        let palette = crate::theme::palette(config);
        let frame = style.pane_frame(config, palette);
        Self {
            skin: style.skin(),
            frame,
            shadow: style
                .skin()
                .pane_shadow(palette)
                .filter(|_| frame.is_some()),
            gap: frame.map_or(0., |f| (f.gap / 2.).round()),
            row_height: style.row_height(config),
            decorations: config.style_decorations,
            rects: vec![],
            dividers: vec![],
            canvas: Rect::NOTHING,
        }
    }
    pub(super) fn is_framed(&self) -> bool {
        self.frame.is_some()
    }
    /// The space of a panel alone in its window.
    pub(super) fn inside(&self, mut area: Rect) -> Rect {
        let gap = 2. * self.gap;
        area.min.x += gap;
        area.max -= vec2(gap, gap);
        area
    }
    /// The only panel of a window.
    pub(super) fn place(&mut self, rect: Rect, canvas: Rect) {
        self.canvas = canvas;
        self.add(rect.expand(self.gap), false);
    }

    fn margin(&self) -> Margin {
        Margin::same(self.gap as i8)
    }

    /// Leans a panel on its side of what was left, and records its divider.
    pub(super) fn dock<R>(
        &mut self,
        ui: &mut Ui,
        split: Divider,
        inner: Margin,
        show: impl FnOnce(&mut Ui) -> R,
    ) -> R {
        self.dividers.push(split);
        let id = ("dock", split.pane);
        let panel = match split.side {
            Side::Left => egui::Panel::left(Id::new(id)),
            Side::Right => egui::Panel::right(Id::new(id)),
            Side::Top => egui::Panel::top(Id::new(id)),
            Side::Bottom => egui::Panel::bottom(Id::new(id)),
        };
        let frame = UiFrame::new()
            .inner_margin(inner)
            .outer_margin(self.margin());
        let docked = panel
            .resizable(false)
            .show_separator_line(false)
            .exact_size(split.size)
            .frame(frame)
            .show(ui, show);
        self.add(docked.response.rect, split.pane != Panel::Pdf);
        docked.inner
    }

    /// A panel with a frame that takes `rect` up to the margin. The tool windows have a
    /// background of their own.
    fn add(&mut self, rect: Rect, is_tool: bool) {
        if self.frame.is_some() {
            self.rects.push((rect.shrink(self.gap), is_tool));
        }
    }

    /// The line around each panel and what the style puts over it.
    pub(super) fn trim(&self, painter: &egui::Painter, mut p: crate::theme::Palette) {
        let Some(frame) = self.frame else { return };
        if frame.fill.a() < 255 {
            // Nothing covers a corner without also covering what shows through it.
            p.frame = Color32::TRANSPARENT;
        }
        for (rect, _) in &self.rects {
            let inside = egui::StrokeKind::Inside;
            painter.rect_stroke(*rect, frame.radius, frame.stroke, inside);
            if self.decorations {
                self.skin.pane(Brush { painter, p }, *rect, frame.radius);
            }
        }
    }

    /// The panels with round corners. The window behind them is cut in rectangles, so
    /// that a translucent panel does not become twice opaque: each corner gets back the
    /// part outside the curve.
    pub(super) fn surfaces(&self, window: Color32, ctx: &Context) -> Vec<egui::Shape> {
        let Some(frame) = self.frame else {
            return vec![];
        };
        let radius = frame.radius as u8;
        let mut shapes = vec![];
        if let Some(shadow) = self.shadow {
            let around = self.rects.iter();
            shapes.extend(around.map(|(rect, _)| shadow.as_shape(*rect, radius).into()));
        }
        for &(mut rect, is_tool) in &self.rects {
            let fill = if is_tool { frame.panel } else { frame.fill };
            // Panels side by side have the edge in common: the one of the PDF contains
            // its middle.
            let is_viewer = rect.contains(self.canvas.center());
            if is_viewer {
                // The reader paints the rest: only the tabs stay.
                rect.max.y = self.canvas.top();
            }
            if !rect.is_positive() {
                continue;
            }
            let mut corners = egui::CornerRadius::same(radius);
            if is_viewer {
                (corners.sw, corners.se) = (0, 0);
            }
            let cut = [true, true, !is_viewer, !is_viewer];
            shapes.push(ui::widgets::corner_masks(rect, frame.radius, window, cut));
            shapes.push(
                self.skin
                    .pane_fill(ctx, rect, corners, fill, is_tool && self.decorations),
            );
        }
        shapes
    }
}

impl Texterm {
    /// If F1 to F4 did not hide it.
    pub(super) fn sees(&self, panel: Panel) -> bool {
        let sides = self.config.panels.sides(self.config.modules);
        let own = sides.iter().find(|(own, _)| *own == panel);
        let side = own.map_or_else(|| crate::panels::fixed_side(panel), |(_, side)| *side);
        !self.hidden.iter().any(|hide| hide.covers(panel, side))
    }

    /// F1 to F4: hides, or shows again.
    pub(super) fn toggle_hidden(&mut self, hide: Hide) {
        match self.hidden.iter().position(|own| *own == hide) {
            Some(at) => drop(self.hidden.remove(at)),
            None => self.hidden.push(hide),
        }
        self.focus_editor = true;
    }

    /// Who asks for a panel wants to see it: removes what hid it. Says whether there was
    /// something.
    pub(super) fn reveal(&mut self, panel: Panel) -> bool {
        let was_hidden = !self.sees(panel);
        let own_side = crate::panels::fixed_side(panel);
        let sides = self.config.panels.sides(self.config.modules);
        let side = sides
            .iter()
            .find(|(own, _)| *own == panel)
            .map_or(own_side, |(_, s)| *s);
        self.hidden.retain(|hide| !hide.covers(panel, side));
        was_hidden
    }

    /// The settings as the screen shows them: without the hidden bars.
    pub(super) fn seen_config(&self) -> Config {
        let mut config = self.settings.as_ref().unwrap_or(&self.config).clone();
        config.show_status_bar &= self.sees(Panel::Status);
        config.enable_viewer_tabs &= self.sees(Panel::Tabs);
        // Without the bar on top, the buttons of the window would be over the text.
        config.pin_window_controls &= self.sees(Panel::Menu);
        if !self.sees(Panel::Menu) {
            // On the left they would be over the first button of the side bar.
            config.window_controls_side = "right".into();
        }
        config
    }

    /// The panels in sight, from the edge to the middle.
    pub(super) fn docks(&self) -> Vec<(Panel, Side)> {
        let is_open = |panel| match panel {
            Panel::Tree => self.config.show_project_tree,
            Panel::Outline => self.config.show_outline,
            Panel::Chat => self.chat.as_ref().is_some_and(|chat| chat.open),
            Panel::Pdf => self.show_pdf && !self.config.pdf_window && self.diffs.active.is_none(),
            Panel::Strip => {
                self.config.live_preview_strip
                    && self.diffs.active.is_none()
                    && self.active().kind == BufferKind::Document
            }
            // In Blocks they are a chat over the panels.
            _ => self.config.show_problems_panel && !ui::styles::active(&self.config).blocks(),
        };
        let sides = self.config.panels.sides(self.config.modules).into_iter();
        sides
            .filter(|(panel, _)| is_open(*panel) && self.sees(*panel))
            .collect()
    }

    /// The outline leaves the list when it goes below the tree, in the same column. Says
    /// whether it does.
    fn take_outline(&self, docks: &mut Vec<(Panel, Side)>) -> bool {
        let is_column = |(panel, side): &(Panel, Side)| *panel == Panel::Tree && !side.is_row();
        if !self.config.panels.is_outline_with_tree() || !docks.iter().any(is_column) {
            return false;
        }
        let before = docks.len();
        docks.retain(|(panel, _)| *panel != Panel::Outline);
        docks.len() < before
    }

    /// Lays out and paints all the panels.
    pub(super) fn workspace(&mut self, ui: &mut Ui, ctx: &Context, show_menu: bool) {
        let background =
            ui::styles::backdrop::pane_base(self.settings.as_ref().unwrap_or(&self.config));
        let style = ui::styles::active(&self.config);
        // A thick border can never cover the content, so it increases the margin.
        let padding = (self.config.padding + self.config.border_width)
            .round()
            .clamp(0., 127.) as i8;
        let backdrop = ui.painter().add(egui::Shape::Noop);
        let palette = crate::theme::palette(&self.config);
        let surfaces = ui.painter().add(egui::Shape::Noop);
        let grain = ui.painter().add(egui::Shape::Noop);
        let mut panes = Panes::new(self.settings.as_ref().unwrap_or(&self.config));
        let mut gauges = None;
        let frame = UiFrame::new()
            .stroke(egui::Stroke::new(
                self.config.border_width,
                crate::theme::palette(&self.config).border,
            ))
            .inner_margin(Margin::same(padding))
            .show(ui, |ui| {
                let size = ui.available_size();
                ui.set_min_size(size);
                let has_shell = style.has_shell();
                let seen = self.seen_config();
                if has_shell {
                    gauges = self.shell(ui, show_menu);
                }
                if show_menu && !has_shell && self.sees(Panel::Menu) {
                    egui::Panel::top("menu")
                        .resizable(false)
                        .frame(UiFrame::new().inner_margin(Margin::symmetric(12, 0)))
                        .show(ui, |ui| {
                            self.menu(ui);
                        });
                }
                // The status line of the TUI stays below the text, beside the columns.
                let is_command = self.vim.mode == VimMode::Command;
                let has_status = !has_shell && (seen.show_status_bar || is_command);
                let mut docks = self.docks();
                let is_shared = self.take_outline(&mut docks);
                let first_row = docks.iter().position(|(_, side)| side.is_row());
                let first_row = first_row.unwrap_or(docks.len());
                let mut dropup_open = false;
                for index in 0..=docks.len() {
                    if index == first_row && has_status {
                        egui::Panel::bottom("statusline")
                            .show_separator_line(true)
                            .exact_size(panes.row_height)
                            .resizable(false)
                            .frame(UiFrame::new().inner_margin(Margin::symmetric(12, 0)))
                            .show(ui, |ui| {
                                let font =
                                    FontId::new(self.config.ui_font_size, self.ui_font.clone());
                                ui.style_mut().override_font_id = Some(font);
                                dropup_open = self.statusline(ui);
                            });
                    }
                    let Some(dock) = docks.get(index) else { break };
                    let split = Divider::new(
                        *dock,
                        ui.available_rect_before_wrap(),
                        &self.config,
                        self.project.splits,
                        &docks[index + 1..],
                    );
                    match split.pane {
                        Panel::Tree if is_shared => {
                            self.tree_and_outline(ui, ctx, &mut panes, split)
                        }
                        Panel::Tree => self.tree_panel(ui, ctx, &mut panes, split),
                        Panel::Outline => self.outline_panel(ui, ctx, &mut panes, split),
                        Panel::Chat => self.chat_panel(ui, ctx, &mut panes, split),
                        Panel::Pdf => self.pdf_panel(ui, &mut panes, split),
                        Panel::Strip if dropup_open => {}
                        Panel::Strip => self.strip_panel(ui, &mut panes, split),
                        _ => self.problems_panel(ui, ctx, &mut panes, split),
                    }
                }
                let topbar = !self.diffs.views.is_empty()
                    || self.config.enable_editor_tabs && self.sees(Panel::Tabs)
                    || self.buffers.iter().any(|b| b.review_snapshot);
                let mut tabs = Rect::NOTHING;
                // Round corners need some air; the tabs of Code touch the edge.
                let code = style.code();
                let inside = if panes.gap > 0. && !code { 6 } else { 0 };
                if topbar {
                    let bar = egui::Panel::top("editor_topbar")
                        .resizable(false)
                        .show_separator_line(!code)
                        .frame(
                            UiFrame::new()
                                .inner_margin(Margin::symmetric(inside, 0))
                                .outer_margin(Margin {
                                    bottom: 0,
                                    ..panes.margin()
                                }),
                        )
                        .show(ui, |ui| match code {
                            true => self.code_tabs(ui),
                            false => self.editor_tabs(ui),
                        });
                    tabs = bar.response.rect;
                }
                self.center_panel(ui, &mut panes, topbar, tabs);
            });
        let holes = panes.rects.iter().map(|(rect, _)| *rect);
        let holes: Vec<_> = holes.chain([panes.canvas]).collect();
        ui.painter().set(
            backdrop,
            ui::widgets::background_around(
                frame.response.rect,
                holes,
                ctx,
                self.settings.as_ref().unwrap_or(&self.config),
            ),
        );
        ui.painter()
            .set(surfaces, egui::Shape::Vec(panes.surfaces(background, ctx)));
        ui.painter().set(
            grain,
            ui::styles::backdrop::grain_around(
                ctx,
                frame.response.rect,
                panes.canvas,
                self.settings.as_ref().unwrap_or(&self.config),
            ),
        );
        if self.config.padding > 0. && self.config.padding_border {
            let inner = frame
                .response
                .rect
                .shrink(f32::from(padding) + self.config.border_width);
            ui.painter().rect_stroke(
                inner.expand(0.5),
                0,
                (self.config.border_width, palette.border),
                egui::StrokeKind::Outside,
            );
        }
        panes.trim(ui.painter(), palette);
        if style.blocks() {
            self.blocks_messages(ui, frame.response.rect, gauges);
        }
        let enabled = !self.menu_open
            && self.settings.is_none()
            && self.info.is_none()
            && !ctx.memory(|m| m.top_modal_layer().is_some());
        let has_gap = panes.gap > 0.;
        for divider in panes.dividers {
            if let Some(drag) =
                divider.show(ui, palette, enabled && self.split_drag.is_none(), has_gap)
            {
                self.split_drag = Some(drag);
            }
        }
    }

    /// The tree above and the outline below. The divider of the column belongs to the tree,
    /// and the one between the two to the outline.
    fn tree_and_outline(&mut self, ui: &mut Ui, ctx: &Context, panes: &mut Panes, split: Divider) {
        let column = match split.side {
            Side::Left => egui::Panel::left("tree_column"),
            _ => egui::Panel::right("tree_column"),
        };
        let column = column.resizable(false).show_separator_line(false);
        let column = column.exact_size(split.size).frame(UiFrame::NONE);
        column.show(ui, |ui| {
            let bounds = ui.available_rect_before_wrap();
            let place = (Panel::Outline, Side::Bottom);
            let low = Divider::new(place, bounds, &self.config, self.project.splits, &[]);
            self.outline_panel(ui, ctx, panes, low);
            let mut rest = split;
            (rest.side, rest.size) = (Side::Top, ui.available_height());
            self.tree_panel(ui, ctx, panes, rest);
        });
        panes.dividers.retain(|own| own.pane != Panel::Tree);
        panes.dividers.push(split);
    }

    fn tree_panel(&mut self, ui: &mut Ui, ctx: &Context, panes: &mut Panes, split: Divider) {
        self.tree.root_locked = self.root_locked();
        let focused = self.pdf_window.focused_path(ctx).or_else(|| {
            if self.show_pdf && PdfView::focused(ctx) {
                self.viewer.selected.clone().or_else(|| self.compiled_tab())
            } else {
                self.active().path.clone()
            }
        });
        let old = (self.config.hide_build_files, self.config.show_project_tree);
        let request = panes.dock(ui, split, Margin::ZERO, |ui| {
            self.tree.show(
                ui,
                &self.strings,
                &self.project,
                &mut self.config,
                self.git.as_ref().and_then(|g| g.repo.as_ref()),
                focused.as_deref(),
            )
        });
        let is_global = !self.config.remember_project_state || self.project.project_root.is_none();
        if old.1 != self.config.show_project_tree
            || old.0 != self.config.hide_build_files && is_global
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

    fn chat_panel(&mut self, ui: &mut Ui, ctx: &Context, panes: &mut Panes, split: Divider) {
        // A whole column goes beside the status line of the TUI.
        let beside_status =
            !split.side.is_row() && panes.frame.is_none() && self.seen_config().show_status_bar;
        let row_height = panes.row_height;
        let Some(chat) = &mut self.chat else { return };
        let edit = panes.dock(ui, split, Margin::ZERO, |ui| {
            if beside_status {
                ui.set_max_height((ui.available_height() - row_height).max(0.));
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
        if let Some(config) = chat.config_change(&self.config) {
            self.persist(config, ctx);
        }
        if let Some(edit) = edit {
            self.propose(edit);
        }
    }

    fn pdf_panel(&mut self, ui: &mut Ui, panes: &mut Panes, split: Divider) {
        self.pdf_bounds = split.bounds;
        let row_height = panes.row_height;
        panes.canvas = panes.dock(ui, split, Margin::ZERO, |ui| self.pdf_pane(ui, row_height));
    }

    /// The formula or the table under the cursor. Below or above, it only appears when
    /// there is one; beside, it always stays, so that the text does not move.
    fn strip_panel(&mut self, ui: &mut Ui, panes: &mut Panes, split: Divider) {
        let buffer = &self.buffers[self.active];
        let is_row = split.side.is_row();
        let saved = self.project.splits.rows[Panel::Strip as usize];
        let chosen = (is_row && saved > 0.).then_some(saved);
        let width = if is_row {
            split.bounds.width()
        } else {
            split.size
        };
        let height =
            self.live_strip
                .height(ui, buffer, &self.config, &self.strings, width - 32., chosen);
        // A round frame needs air inside.
        let air = if panes.is_framed() { 6 } else { 0 };
        let split = match height {
            None if is_row => return,
            Some(height) if is_row && chosen.is_none() => {
                let around = panes.margin().sum().y + 2. * f32::from(air);
                split.sized(height.min(split.bounds.height() * 0.3) + around)
            }
            _ => split,
        };
        panes.dock(ui, split, Margin::symmetric(10, air), |ui| {
            if height.is_some() {
                self.live_strip.paint(ui, &self.config);
            } else {
                ui.weak(tr("The formula or table at the cursor is displayed here."));
            }
        });
    }

    fn problems_panel(&mut self, ui: &mut Ui, ctx: &Context, panes: &mut Panes, split: Divider) {
        let main = self.build_path();
        let mut hide_user = self.config.log_hide_user;
        let (close, jump) = panes.dock(ui, split, Margin::ZERO, |ui| {
            ui.set_clip_rect(ui.clip_rect().intersect(split.bounds));
            ui::problems_panel::panel(
                ui,
                &self.issues,
                &self.strings,
                &self.config,
                (&mut self.compiler_tab, &mut hide_user),
                (&self.build_log, &self.build_summary),
                main.as_deref().and_then(Path::parent),
            )
        });
        if hide_user != self.config.log_hide_user {
            let mut config = self.config.clone();
            config.log_hide_user = hide_user;
            self.persist(config, ctx);
        }
        if close {
            self.action(Action::Problems, ctx)
        }
        match jump {
            Some(ui::problems_panel::Pick::Go(problem)) => self.go_to_problem(&problem, ctx),
            Some(ui::problems_panel::Pick::Package(package)) => self.require_package(package),
            Some(ui::problems_panel::Pick::Explain(problem)) => self.explain_problem(&problem, ctx),
            None => {}
        }
    }

    /// Opens the file of the problem and puts the cursor on it.
    pub(super) fn go_to_problem(&mut self, problem: &Diagnostic, ctx: &Context) {
        let main = self.build_path();
        let is_open = problem.target(main.as_deref()).is_none_or(|path| {
            Some(&path) == self.active().path.as_ref() || self.open_project_file(path)
        });
        if is_open {
            self.project.main_tex = main.or(self.project.main_tex.take());
            let position = problem.position(self.active());
            self.jump_to(position, ctx);
        }
    }

    /// The editor or a comparison. `tabs` is the strip on top, if there is one.
    fn center_panel(&mut self, ui: &mut Ui, panes: &mut Panes, topbar: bool, tabs: Rect) {
        let gap = panes.gap as i8;
        let central = egui::CentralPanel::default()
            .frame(
                UiFrame::new()
                    .inner_margin(Margin::symmetric(12, 0))
                    .outer_margin(Margin {
                        left: gap,
                        right: gap,
                        // The strip of tabs above already has the space on top.
                        top: if topbar { 0 } else { gap },
                        bottom: gap,
                    }),
            )
            .show(ui, |ui| {
                if self.diffs.active.is_some() {
                    self.diff_pane(ui);
                } else {
                    self.conflict_banner(ui);
                    self.editor_and_page(ui);
                }
            });
        let mut whole = central.response.rect;
        if topbar {
            whole = whole.union(tabs);
        }
        panes.add(whole, false);
    }
}

#[test]
fn rendering_trims_leave_no_opaque_corner_on_a_translucent_window() {
    for style in ui::styles::names() {
        for opacity in [1., 0.5] {
            let config = Config {
                ui_style: style.clone(),
                window_opacity: opacity,
                ..Default::default()
            };
            let mut panes = Panes::new(&config);
            let rect = Rect::from_min_size(Pos2::ZERO, vec2(300., 200.));
            panes.place(rect, Rect::NOTHING);
            let palette = crate::theme::palette(&config);
            let mut output = Context::default().run_ui(Default::default(), |ui| {
                panes.trim(ui.painter(), palette);
            });
            output.textures_delta.clear();
            let is_masked = output.shapes.iter().any(
                |s| matches!(&s.shape, egui::Shape::Mesh(m) if m.vertices[0].color.a() == 255),
            );
            assert_eq!(is_masked, style == "orchard" && opacity == 1., "{style}");
        }
    }
}
