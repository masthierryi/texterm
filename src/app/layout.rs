//! Onde cada painel vai num quadro, e o que se pinta atrás deles.
//!
//! `workspace` percorre a lista de painéis à vista, da borda para o meio, e
//! cada um tira a sua parte do espaço que sobrou (`Panes::dock`). O editor
//! fica com o resto. A lista vem de `config.panels`; o que F1 a F4 escondem
//! está em `self.hidden` e não toca na configuração.
use super::*;
use crate::panels::{Hide, Panel, Side};
use egui::Color32;
use ui::styles::{PaneFrame, graphic::Brush};

/// O que os painéis de um quadro dividem enquanto são dispostos.
pub(super) struct Panes {
    /// Como o estilo gráfico emoldura cada painel.
    frame: Option<PaneFrame>,
    shadow: Option<egui::Shadow>,
    /// Metade do espaço entre dois painéis.
    gap: f32,
    row_height: f32,
    rects: Vec<(Rect, Color32)>,
    dividers: Vec<Divider>,
    /// As páginas do PDF, que pintam o próprio fundo.
    canvas: Rect,
}

impl Panes {
    pub(super) fn new(config: &Config) -> Self {
        let style = ui::styles::active(config);
        let palette = crate::theme::palette(config);
        let frame = style.pane_frame(config, palette);
        Self {
            frame,
            shadow: style
                .skin()
                .pane_shadow(palette)
                .filter(|_| frame.is_some()),
            gap: frame.map_or(0., |f| (f.gap / 2.).round()),
            row_height: style.row_height(config),
            rects: vec![],
            dividers: vec![],
            canvas: Rect::NOTHING,
        }
    }
    pub(super) fn is_framed(&self) -> bool {
        self.frame.is_some()
    }
    /// O espaço de um painel sozinho na janela dele.
    pub(super) fn inside(&self, mut area: Rect) -> Rect {
        let gap = 2. * self.gap;
        area.min.x += gap;
        area.max -= vec2(gap, gap);
        area
    }
    /// O único painel de uma janela.
    pub(super) fn place(&mut self, rect: Rect, canvas: Rect) {
        self.canvas = canvas;
        self.add(rect.expand(self.gap), false);
    }

    fn margin(&self) -> Margin {
        Margin::same(self.gap as i8)
    }

    /// Encosta um painel no seu lado do que sobrou, e registra a sua divisa.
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

    /// Um painel com moldura que ocupa `rect` até a margem. As janelas de ferramenta
    /// têm um fundo próprio.
    fn add(&mut self, rect: Rect, is_tool: bool) {
        if let Some(frame) = self.frame {
            let fill = if is_tool { frame.panel } else { frame.fill };
            self.rects.push((rect.shrink(self.gap), fill));
        }
    }

    /// Os painéis de cantos redondos. A janela atrás deles é recortada em retângulos,
    /// para um painel translúcido não ficar duas vezes opaco: cada canto recebe de
    /// volta a parte de fora da curva.
    pub(super) fn surfaces(&self, window: Color32) -> Vec<egui::Shape> {
        let Some(frame) = self.frame else {
            return vec![];
        };
        let radius = frame.radius as u8;
        let mut shapes = vec![];
        if let Some(shadow) = self.shadow {
            let around = self.rects.iter();
            shapes.extend(around.map(|(rect, _)| shadow.as_shape(*rect, radius).into()));
        }
        for &(mut rect, fill) in &self.rects {
            // Painéis encostados têm a borda em comum: o do PDF contém o meio dele.
            let is_viewer = rect.contains(self.canvas.center());
            if is_viewer {
                // O leitor pinta o resto: só ficam as abas.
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
            shapes.push(egui::Shape::rect_filled(rect, corners, fill));
        }
        shapes
    }
}

impl Texterm {
    /// Se F1 a F4 não o esconderam.
    pub(super) fn sees(&self, panel: Panel) -> bool {
        let sides = self.config.panels.sides(self.config.modules);
        let own = sides.iter().find(|(own, _)| *own == panel);
        let side = own.map_or_else(|| crate::panels::fixed_side(panel), |(_, side)| *side);
        !self.hidden.iter().any(|hide| hide.covers(panel, side))
    }

    /// F1 a F4: esconde, ou mostra de novo.
    pub(super) fn toggle_hidden(&mut self, hide: Hide) {
        match self.hidden.iter().position(|own| *own == hide) {
            Some(at) => drop(self.hidden.remove(at)),
            None => self.hidden.push(hide),
        }
        self.focus_editor = true;
    }

    /// Quem pede um painel quer vê-lo: tira o que o escondia. Diz se havia.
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

    /// Os ajustes como a tela os mostra: sem as barras escondidas.
    pub(super) fn seen_config(&self) -> Config {
        let mut config = self.settings.as_ref().unwrap_or(&self.config).clone();
        config.show_status_bar &= self.sees(Panel::Status);
        config.enable_viewer_tabs &= self.sees(Panel::Tabs);
        // Sem a barra de cima, os botões da janela ficariam sobre o texto.
        config.pin_window_controls &= self.sees(Panel::Menu);
        if !self.sees(Panel::Menu) {
            // On the left they would be over the first button of the side bar.
            config.window_controls_side = "right".into();
        }
        config
    }

    /// Os painéis à vista, da borda para o meio.
    pub(super) fn docks(&self) -> Vec<(Panel, Side)> {
        let is_open = |panel| match panel {
            Panel::Tree => self.config.show_project_tree,
            Panel::Outline => self.config.show_outline,
            Panel::Chat => self.chat.as_ref().is_some_and(|chat| chat.open),
            Panel::Pdf => self.show_pdf && !self.config.pdf_window,
            Panel::Strip => {
                self.config.live_preview_strip
                    && self.diffs.active.is_none()
                    && self.active().kind == BufferKind::Document
            }
            _ => self.config.show_problems_panel,
        };
        let sides = self.config.panels.sides(self.config.modules).into_iter();
        sides
            .filter(|(panel, _)| is_open(*panel) && self.sees(*panel))
            .collect()
    }

    /// Dispõe e pinta todos os painéis.
    pub(super) fn workspace(&mut self, ui: &mut Ui, ctx: &Context, show_menu: bool) {
        let background =
            ui::styles::backdrop::pane_base(self.settings.as_ref().unwrap_or(&self.config));
        let style = ui::styles::active(&self.config);
        // Uma borda grossa nunca pode cobrir o conteúdo, então ela aumenta a margem.
        let padding = (self.config.padding + self.config.border_width)
            .round()
            .clamp(0., 127.) as i8;
        let backdrop = ui.painter().add(egui::Shape::Noop);
        let palette = crate::theme::palette(&self.config);
        // A translucent window shows what is behind it, not a pattern.
        if style.has_shell() && background.a() == 255 {
            let painter = ui.painter();
            let brush = Brush {
                painter,
                p: palette,
            };
            style.skin().window(brush, ui.max_rect());
        }
        let surfaces = ui.painter().add(egui::Shape::Noop);
        let grain = ui.painter().add(egui::Shape::Noop);
        let mut panes = Panes::new(&self.config);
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
                    self.shell(ui, show_menu);
                }
                if show_menu && !has_shell && self.sees(Panel::Menu) {
                    egui::Panel::top("menu")
                        .resizable(false)
                        .frame(UiFrame::new().inner_margin(Margin::symmetric(12, 0)))
                        .show(ui, |ui| {
                            self.menu(ui);
                        });
                }
                // A linha de estado do TUI fica sob o texto, ao lado das colunas.
                let is_command = self.vim.mode == VimMode::Command;
                let has_status = !has_shell && (seen.show_status_bar || is_command);
                let docks = self.docks();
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
                // Cantos redondos precisam de algum ar.
                let inside = if panes.gap > 0. { 6 } else { 0 };
                if topbar {
                    let bar = egui::Panel::top("editor_topbar")
                        .resizable(false)
                        .show_separator_line(true)
                        .frame(
                            UiFrame::new()
                                .inner_margin(Margin::symmetric(inside, 0))
                                .outer_margin(Margin {
                                    bottom: 0,
                                    ..panes.margin()
                                }),
                        )
                        .show(ui, |ui| self.editor_tabs(ui));
                    tabs = bar.response.rect;
                }
                self.center_panel(ui, &mut panes, topbar, tabs);
            });
        let holes = panes.rects.iter().map(|(rect, _)| *rect);
        let holes: Vec<_> = holes.chain([panes.canvas]).collect();
        ui.painter().set(
            backdrop,
            ui::widgets::background_around(frame.response.rect, holes, background),
        );
        ui.painter()
            .set(surfaces, egui::Shape::Vec(panes.surfaces(background)));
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
        if let Some(f) = panes.frame {
            for (rect, _) in &panes.rects {
                ui.painter()
                    .rect_stroke(*rect, f.radius, f.stroke, egui::StrokeKind::Inside);
                let painter = ui.painter();
                let brush = Brush {
                    painter,
                    p: palette,
                };
                style.skin().pane(brush, *rect, f.radius);
            }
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

    fn tree_panel(&mut self, ui: &mut Ui, ctx: &Context, panes: &mut Panes, split: Divider) {
        let old = (self.config.hide_build_files, self.config.show_project_tree);
        let request = panes.dock(ui, split, Margin::ZERO, |ui| {
            self.tree.show(
                ui,
                &self.strings,
                &self.project,
                &mut self.config,
                self.git.as_ref().and_then(|g| g.repo.as_ref()),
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
        // Uma coluna inteira passa ao lado da linha de estado do TUI.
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
            self.cancel_figure();
            self.completion = None;
            self.tabstops = None;
            edit.apply(&mut self.buffers[self.active]);
            self.focus_editor = true;
            self.reveal_cursor = true;
        }
    }

    fn pdf_panel(&mut self, ui: &mut Ui, panes: &mut Panes, split: Divider) {
        self.pdf_bounds = split.bounds;
        let row_height = panes.row_height;
        panes.canvas = panes.dock(ui, split, Margin::ZERO, |ui| self.pdf_pane(ui, row_height));
    }

    /// A fórmula ou a tabela sob o cursor. Embaixo ou em cima ela só aparece
    /// quando há uma; ao lado fica sempre, para o texto não andar.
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
        // Uma moldura redonda precisa de ar por dentro.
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
            None => {}
        }
    }

    /// Abre o arquivo do problema e põe o cursor nele.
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

    /// O editor ou uma comparação. `tabs` é a faixa de cima, se houver.
    fn center_panel(&mut self, ui: &mut Ui, panes: &mut Panes, topbar: bool, tabs: Rect) {
        let gap = panes.gap as i8;
        let central = egui::CentralPanel::default()
            .frame(
                UiFrame::new()
                    .inner_margin(Margin::symmetric(12, 0))
                    .outer_margin(Margin {
                        left: gap,
                        right: gap,
                        // A faixa de abas acima já tem o espaço de cima.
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
