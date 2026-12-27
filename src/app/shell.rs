//! A barra de cima, a barra de ícones e a linha de estado da interface
//! gráfica: o que cada uma mostra agora. As peças estão em `ui::shell`.
//!
//! Da esquerda para a direita: o símbolo (menu), o projeto, o arquivo e o Git;
//! no meio, o modo de trabalho; à direita, a busca, compilar ao gravar, a
//! receita, compilar, os painéis da direita e os ajustes. Em uma janela estreita somem de fora para
//! dentro, na ordem das constantes.
mod blocks;
mod code;
use super::*;
use crate::panels::Panel;
use ui::shell::{self, Tool};

/// A largura da janela a partir da qual cada peça cabe.
const ROOM_FOR_SEARCH: f32 = 1080.;
const ROOM_FOR_RECIPE: f32 = 860.;
const ROOM_FOR_MODES: f32 = 760.;
const ROOM_FOR_BRANCH: f32 = 700.;
const ROOM_FOR_EXTRAS: f32 = 560.;

impl Texterm {
    fn tip(&self, action: Action, label: &str) -> String {
        let label = tr(label).trim_end_matches("...");
        let chord = self.bindings.active_chord(action, self.is_fast());
        match chord.split('|').next().map(str::trim) {
            Some(chord) if !chord.is_empty() => format!("{label}  ({chord})"),
            _ => label.to_owned(),
        }
    }

    /// Dispõe tudo o que está em volta dos painéis.
    pub(super) fn shell(&mut self, ui: &mut Ui, show_menu: bool) -> Option<Rect> {
        let mut gauges = None;
        let config = self.seen_config();
        let bar = |panel: egui::Panel, size: f32| {
            panel
                .resizable(false)
                .show_separator_line(false)
                .exact_size(size)
                .frame(UiFrame::NONE)
        };
        let blocks = ui::styles::active(&config).blocks();
        let height = shell::toolbar_height(&config);

        if self.sees(Panel::Menu) {
            let wrap = blocks
                && show_menu
                && ui.available_width() < ui::styles::graphic::unit(&config, 970.);
            let extra = ui::styles::active(&config).row_height(&config) + 4.;
            if blocks {
                let r = ui.available_rect_before_wrap();
                ui::styles::blocks::ceiling(
                    ui.painter(),
                    r.with_max_y(r.top() + height + if wrap { extra } else { 0. }),
                );
            }
            bar(egui::Panel::top("main_toolbar"), height)
                .show(ui, |ui| self.main_toolbar(ui, show_menu));
            if wrap {
                bar(egui::Panel::top("blocks_menu"), extra).show(ui, |ui| self.menu(ui));
            }
        }
        let mut action = None;
        let is_typing_command = config.editor_mode == "vim" && self.vim.mode == VimMode::Command;
        if blocks && (self.sees(Panel::LeftBar) || config.show_status_bar || is_typing_command) {
            let available = ui.available_rect_before_wrap();
            let h = if available.height() < 365. { 52. } else { 70. };
            action = bar(egui::Panel::bottom("blocks_hud"), h)
                .show(ui, |ui| self.blocks_hud(ui, is_typing_command, &mut gauges))
                .inner;
        } else if config.show_status_bar || is_typing_command {
            let style = ui::styles::active(&config);
            let fill = style.status_fill(crate::theme::palette(&config));
            let height = ui::styles::graphic::unit(&config, if style.code() { 23. } else { 28. });
            let bottom = bar(egui::Panel::bottom("status_bar"), height)
                .frame(UiFrame::NONE.fill(fill.unwrap_or(egui::Color32::TRANSPARENT)))
                .show(ui, |ui| self.status_bar(ui));
            let edge = bottom.response.rect;
            let color = crate::theme::palette(&config).border;
            ui.painter()
                .hline(edge.x_range(), edge.top() + 0.5, (1., color));
        }
        let width = shell::side_width(&config);
        let line = (1., crate::theme::palette(&config).border);
        if !blocks && self.sees(Panel::LeftBar) {
            let left = bar(egui::Panel::left("left_bar"), width);
            let left = left.show(ui, |ui| self.left_bar(ui));
            let edge = left.response.rect;
            ui.painter().vline(edge.right() - 0.5, edge.y_range(), line);
            action = left.inner;
        }
        if blocks {
            let r = ui.available_rect_before_wrap();
            let w = ((r.width() - 880.) * 0.23).min(r.height() * 0.20).min(120.);
            if w >= 44. {
                for (panel, right, width) in [
                    (egui::Panel::left("west"), false, w),
                    (egui::Panel::right("east"), true, w * 0.83),
                ] {
                    let mut area = bar(panel, width.round()).show(ui, |ui| ui.max_rect()).inner;
                    if self.sees(Panel::Menu) {
                        area.min.y -= 8.;
                    }
                    ui::styles::blocks::window(ui.painter(), area, right);
                }
            }
        }
        if let Some(action) = action {
            self.toolbar_action(action, ui.ctx());
        }
        gauges
    }

    fn left_bar(&self, ui: &mut Ui) -> Option<Action> {
        let c = &self.config;
        let s = &self.strings;
        let palette = crate::theme::palette(c);
        let format = self.format();
        let insert = |icon, tool: keymap::Tool| {
            let action = Action::Tool(tool);
            let button = Tool::new(icon, action.label(s), action, false);
            Some(button.disabled((!action.fits(format)).then(|| action.misfit(format))))
        };
        let code = ui::styles::active(c).code();
        let button =
            |icon, action: Action, lit| Some(Tool::new(icon, action.label(s), action, lit));
        let folder = if code { "copy" } else { "folder" };
        let tree = Tool::new(folder, &s.tree, Action::Tree, c.show_project_tree);
        let mut top = vec![Some(tree)];
        if code {
            top.push(button("search", Action::Quick, self.finder.is_some()));
        }
        if c.has(Module::Git) {
            let open = self.info == Some(Action::Git);
            top.push(Some(Tool::new("branch", &s.git_title, Action::Git, open)));
        }
        if self.active().kind == BufferKind::Document {
            let tools = [
                ("symbols", keymap::Tool::Symbols),
                ("equation", keymap::Tool::Equation),
                ("table", keymap::Tool::Table),
                ("reference", keymap::Tool::References),
            ];
            let awake = tools
                .into_iter()
                .filter(|(_, tool)| Action::Tool(*tool).is_awake(c.modules));
            let buttons: Vec<_> = awake.map(|(icon, tool)| insert(icon, tool)).collect();
            if !buttons.is_empty() {
                top.push(None);
                top.extend(buttons);
            }
        }
        let mut problems = Tool::new(
            "problems",
            &s.problems,
            Action::Problems,
            c.show_problems_panel,
        );
        problems.alert = if self.issues.iter().any(|d| !d.warning) {
            Some(palette.error)
        } else if !self.issues.is_empty() {
            Some(palette.warning)
        } else {
            None
        };
        let mut bottom = vec![Some(problems)];
        if self.can_save_version() {
            bottom.insert(0, button("history", Action::VersionHistory, false));
        }
        if ui::styles::active(c).blocks() && c.has(Module::Pdf) {
            bottom.push(button("book", Action::TogglePdf, self.show_pdf));
        }
        if code || ui::styles::active(c).blocks() {
            let open = self.settings.is_some();
            bottom.push(button("settings", Action::Settings, open));
        }
        shell::side_bar(ui, c, &top, &bottom, |action, label| {
            self.tip(action, label)
        })
    }

    fn preview_modes(&self, ui: &mut Ui) -> Option<Action> {
        let c = &self.config;
        let format = self.format();
        let modes = [
            ("Source", "The text of the file, with its code"),
            (
                "Fast",
                "The document in blocks, drawn as they print; click one to edit it",
            ),
        ];
        let action = Action::TogglePreview;
        let possible = action.fits(format);
        let picked = ui.add_enabled_ui(possible, |ui| {
            shell::segmented(
                ui,
                c,
                "modes",
                &modes,
                usize::from(self.is_fast()),
                ui::styles::graphic::unit(c, 32.),
            )
        });
        if !possible {
            picked
                .response
                .on_disabled_hover_text(action.misfit(format));
        }
        picked.inner.map(|_| action)
    }

    fn main_toolbar(&mut self, ui: &mut Ui, show_menu: bool) {
        let config = self.config.clone();
        let c = &config;
        let bar = ui.max_rect();
        let blocks = ui::styles::active(c).blocks();
        let code = ui::styles::active(c).code();
        // O que não tem botão move a janela, como faz uma barra de título.
        let drag = ui.interact(bar, "toolbar_drag".into(), egui::Sense::click_and_drag());
        if drag.drag_started_by(PointerButton::Primary) {
            ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
        }
        if drag.double_clicked() {
            let is_maximized = ui.input(|i| i.viewport().maximized.unwrap_or(false));
            ui.ctx()
                .send_viewport_cmd(ViewportCommand::Maximized(!is_maximized));
        }
        let chosen = std::cell::Cell::new(None);
        let mut recipe = None;
        let mut talk = false;
        let format = self.format();
        let is_document = self.active().kind == BufferKind::Document;
        let is_fast = self.is_fast();
        let width = if blocks {
            bar.width() * 13. / c.ui_font_size
        } else {
            bar.width()
        };
        let mut right_edge = bar.right();
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 4.;
            ui.add_space(ui::window_controls::width(c) + 6.);
            let button = |ui: &mut Ui, icon, action: Action, is_open| {
                let tip = self.tip(action, action.label(&self.strings));
                if shell::icon_button(ui, c, icon, &tip, is_open).clicked() {
                    chosen.set(Some(action));
                }
            };
            if code {
                button(ui, "panel_bottom", Action::Problems, c.show_problems_panel);
                button(ui, "panel_left", Action::Tree, c.show_project_tree);
            } else if !blocks {
                button(ui, "settings", Action::Settings, self.settings.is_some());
            }
            if c.has(Module::Pdf) && (!blocks || width >= 800.) {
                button(ui, "panel_right", Action::TogglePdf, self.show_pdf);
            }
            if c.has(Module::Ai) && (!blocks || width >= 1050.) {
                let is_open = self.chat.as_ref().is_some_and(|chat| chat.open);
                button(ui, "ai", Action::Ai, is_open);
            }
            if self.collaboration.running() || self.collaboration.guest() {
                // Não é um comando: a conversa da sessão não tem atalho.
                let is_open = self.session_chat.open;
                let chat = shell::icon_button(ui, c, "chat", tr("Session chat"), is_open);
                if self.collaboration.unread() + self.session_chat.unread_news > 0 {
                    shell::alert_dot(ui, &chat, crate::theme::palette(c).accent, c);
                }
                talk = chat.clicked();
            }
            if code {
                if !c.enable_editor_tabs || !self.sees(Panel::Tabs) {
                    chosen.set(self.code_actions(ui));
                }
                right_edge = ui.min_rect().left();
                return;
            }
            ui.add_space(4.);
            ui.add_enabled_ui(is_document && format.compiles(), |ui| {
                let is_running = self.build.is_some();
                let label = tr(if is_running { "Stop" } else { "Compile" });
                let tip = if is_running {
                    label.to_owned()
                } else {
                    self.tip(Action::Compile, &self.strings.compile)
                };
                if blocks && width < 540. {
                    button(
                        ui,
                        if is_running { "stop" } else { "play" },
                        Action::Compile,
                        is_running,
                    );
                } else if shell::run_button(ui, c, label, &tip, is_running).clicked() {
                    chosen.set(Some(Action::Compile));
                }
                if width > (if blocks { 1320. } else { ROOM_FOR_RECIPE }) {
                    let name = ui::status_bar::way_label(c, format);
                    let names = shell::name_button(ui, c, None, &name, false, 190.)
                        .on_hover_text(&self.strings.run_recipe);
                    let (action, picked, _) =
                        ui::status_bar::recipe_menu(&names, &self.strings, c, false, format);
                    chosen.set(chosen.get().or(action));
                    recipe = picked;
                }
                if width > ROOM_FOR_EXTRAS && !is_fast && !blocks {
                    button(ui, "bolt", Action::CompileOnSave, c.auto_compile_on_save);
                }
            });
            if blocks && is_document && c.has(Module::Fast) {
                let toggle = Action::TogglePreview;
                if width > 825. {
                    chosen.set(chosen.get().or(self.preview_modes(ui)));
                } else {
                    ui.add_enabled_ui(toggle.fits(format), |ui| {
                        button(ui, "bolt", toggle, is_fast)
                    });
                }
            }
            if blocks && width > 1140. {
                right_edge = ui.min_rect().left();
                return;
            }
            if width > ROOM_FOR_SEARCH && !blocks {
                ui.add_space(4.);
                let chord = self.bindings.chord(Action::Quick);
                let chord = chord.split('|').next().unwrap_or_default().trim();
                let tip = tr("Finds any command, file or symbol");
                if shell::search_box(ui, c, 210., chord, tip).clicked() {
                    chosen.set(Some(Action::Quick));
                }
            } else {
                button(ui, "search", Action::Quick, self.finder.is_some());
            }
            right_edge = ui.min_rect().left();
        });
        let mut left_edge = bar.left();
        let room = Rect::from_min_max(bar.min, pos2(right_edge - 8., bar.bottom()));
        let left = egui::UiBuilder::new()
            .max_rect(room)
            .layout(Layout::left_to_right(Align::Center));
        ui.scope_builder(left, |ui| {
            ui.spacing_mut().item_spacing.x = 4.;
            ui.add_space(8.);
            let logo = shell::logo_button(ui, c, tr("Main menu"), self.menu_expanded);
            if logo.clicked() {
                self.menu_expanded = !self.menu_expanded;
                if self.menu_expanded {
                    ui::menu_bar::open_first(ui.ctx());
                }
            }
            if blocks && width < 970. {
                return;
            }
            if show_menu {
                let room = Rect::from_min_max(
                    pos2(ui.cursor().left() + 4., bar.center().y - c.ui_font_size),
                    pos2(ui.max_rect().right(), bar.center().y + c.ui_font_size),
                );
                let end = room.left() + 32. * c.ui_font_size;
                let room = if code || blocks {
                    room.with_max_x(room.right().min(end))
                } else {
                    room
                };
                ui.scope_builder(egui::UiBuilder::new().max_rect(room), |ui| self.menu(ui));
                let is_away = ui.input(|i| i.pointer.any_pressed()) && !logo.hovered();
                if self.menu_expanded && !self.menu_open && is_away {
                    self.menu_expanded = ui.rect_contains_pointer(room);
                }
            } else if !code {
                chosen.set(chosen.get().or(self.project_names(ui, width)));
            }
            left_edge = ui.min_rect().right();
        });
        // No meio da janela, ou do que sobrou entre os dois lados.
        if blocks {
            if width > 1140. {
                let left = left_edge + 8.;
                let available = right_edge - 8. - left;
                let field = available.min(280.);
                if field > 80. {
                    let x = (bar.center().x - field / 2.).clamp(left, left + (available - field));
                    let field_rect =
                        Rect::from_min_size(pos2(x, bar.top()), vec2(field, bar.height()));
                    let chord = self.bindings.chord(Action::Quick);
                    let chord = chord.split('|').next().unwrap_or_default().trim();
                    let search = ui.scope_builder(
                        egui::UiBuilder::new()
                            .max_rect(field_rect)
                            .layout(Layout::left_to_right(Align::Center)),
                        |ui| {
                            shell::search_box(
                                ui,
                                c,
                                field,
                                chord,
                                tr("Finds any command, file or symbol"),
                            )
                        },
                    );
                    if search.inner.clicked() {
                        chosen.set(Some(Action::Quick));
                    }
                }
            }
        } else if code {
            let room = room.with_min_x(left_edge + 8.);
            chosen.set(chosen.get().or(self.command_center(ui, room)));
        } else if !show_menu && is_document && c.has(Module::Fast) && width > ROOM_FOR_MODES {
            let half = 105.;
            let least = left_edge + half + 12.;
            let most = right_edge - half - 12.;
            if least <= most {
                let center = pos2(bar.center().x.clamp(least, most), bar.center().y);
                let place = Rect::from_center_size(center, vec2(2. * half, bar.height()));
                let builder = egui::UiBuilder::new()
                    .max_rect(place)
                    .layout(Layout::left_to_right(Align::Center));
                let picked = ui.scope_builder(builder, |ui| self.preview_modes(ui)).inner;
                chosen.set(chosen.get().or(picked));
            }
        }
        let p = crate::theme::palette(c);
        if !blocks {
            ui.painter()
                .hline(bar.x_range(), bar.bottom() - 0.5, (1., p.border));
        }
        if let Some(action) = chosen.get() {
            self.toolbar_action(action, ui.ctx());
        }
        if talk {
            self.session_chat.open = !self.session_chat.open;
            self.session_chat.focus = self.session_chat.open;
        }
        if let Some(way) = recipe {
            self.build_as(ui.ctx(), way);
        }
    }

    /// O projeto e o ramo dele.
    fn project_names(&self, ui: &mut Ui, width: f32) -> Option<Action> {
        let c = &self.config;
        let s = &self.strings;
        let root = self.project.project_root.as_deref();
        let name = root.and_then(Path::file_name).map(|s| s.to_string_lossy());
        let name = name.as_deref().unwrap_or(tr("No project"));
        let mut chosen = None;
        let button = shell::name_button(ui, c, None, name, true, 220.);
        ui::widgets::dropdown(&button).show(|ui| {
            ui::widgets::dropdown_spacing(ui);
            let actions = [Action::Folder, Action::Open, Action::NewProject];
            let labels = actions.map(|a| (a, a.label(s), self.bindings.chord(a)));
            let widths = labels
                .iter()
                .map(|(_, label, chord)| ui::widgets::row_width(ui, label, chord));
            ui.set_width(widths.fold(0., f32::max));
            for (action, label, chord) in labels {
                if ui::widgets::row(ui, label, chord, None).clicked() {
                    chosen = Some(action);
                    ui.close();
                }
            }
            if let Some(root) = root {
                ui::widgets::divider(ui);
                let text = RichText::new(root.display().to_string()).weak().small();
                ui.add(egui::Label::new(text).truncate());
            }
        });
        if let Some(repo) = self.git.as_ref().and_then(|git| git.repo.as_ref())
            && c.has(Module::Git)
            && width > ROOM_FOR_BRANCH
        {
            let mut text = repo.branch.clone();
            if repo.ahead > 0 {
                text.push_str(&format!("  ↑{}", repo.ahead));
            }
            if repo.count > 0 {
                text.push_str(&format!("  •{}", repo.count));
            }
            let branch = shell::name_button(ui, c, Some("branch"), &text, false, 200.);
            if branch
                .on_hover_text(self.tip(Action::Git, &s.git_title))
                .clicked()
            {
                chosen = Some(Action::Git);
            }
        }
        chosen
    }

    /// Onde está o arquivo aberto, do projeto para baixo.
    fn file_trail(&self) -> Vec<String> {
        let Some(path) = &self.active().path else {
            return vec![self.strings.untitled.clone()];
        };
        let root = self
            .project
            .project_root
            .as_deref()
            .filter(|root| path.starts_with(root));
        let base = match root {
            Some(dir) if ui::styles::active(&self.config).code() => Some(dir),
            _ => root.and_then(Path::parent),
        };
        let file = path.file_name().unwrap_or_default();
        let trail = base
            .and_then(|dir| path.strip_prefix(dir).ok())
            .unwrap_or(Path::new(file));
        trail
            .iter()
            .map(|part| part.to_string_lossy().into())
            .collect()
    }

    /// O que a compilação diz, ou o que há de errado no texto, ou que está tudo
    /// certo: a cor do ponto e a frase.
    fn document_state(&self) -> (egui::Color32, String) {
        let p = crate::theme::palette(&self.config);
        if let Some(status) = &self.build_status {
            let (mark, rest) = status.split_once(' ').unwrap_or(("", status));
            let time = rest.trim_start_matches("err · ");
            let (color, name) = match mark {
                "✓" => (p.success, "Build completed"),
                "✗" => (p.error, "Build failed"),
                "●" => (p.accent, "Build in progress"),
                "■" => return (p.warning, tr("Build canceled").into()),
                _ => return (p.warning, status.clone()),
            };
            // Quantos passos rodaram fica no registro da compilação.
            let time = match mark {
                "✓" => time.rsplit(" · ").next().unwrap_or(time),
                _ => time,
            };
            return (color, format!("{}  ·  {time}", tr(name)));
        }
        let warnings = self.issues.iter().filter(|d| d.warning).count();
        let errors = self.issues.len() - warnings;
        let count = |n: usize, one: &str, many: &str| match n {
            0 => None,
            1 => Some(tr(one).to_owned()),
            _ => Some(message(tr(many), "n", &n.to_string())),
        };
        let parts = [
            count(errors, "1 error", "{n} errors"),
            count(warnings, "1 warning", "{n} warnings"),
        ];
        let color = match (errors, warnings) {
            (1.., _) => p.error,
            (_, 1..) => p.warning,
            _ => return (p.success, tr("No problems").into()),
        };
        let text = parts.into_iter().flatten().collect::<Vec<_>>().join(", ");
        (color, text)
    }

    fn status_bar(&mut self, ui: &mut Ui) {
        let c = &self.config;
        let s = &self.strings;
        let style = ui::styles::active(c);
        let buffer = self.active();
        let is_vim = c.editor_mode == "vim";
        let document = buffer.kind == BufferKind::Document;
        let mut chosen = None;
        let mut show_problems = false;
        let mut recipe = None;
        let mut open_chat = false;
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = style.status_gap();
            ui.add_space(8.);
            let mut item = |ui: &mut Ui, text: &str, action: Option<Action>| {
                if style.badge(ui, c, text).clicked() {
                    chosen = chosen.or(action);
                }
            };
            let line = (buffer.line() + 1).to_string();
            let column = (buffer.column() + 1).to_string();
            let position = message(&s.status_position, "line", &line);
            item(ui, &message(&position, "column", &column), None);
            if ui.available_width() > 420. {
                let ending = if buffer.newline() == "\r\n" {
                    "CRLF"
                } else {
                    "LF"
                };
                item(ui, ending, None);
                item(ui, "UTF-8", None);
            }
            item(ui, &self.mode_name(), Some(Action::SetVim(!is_vim)));
            if document {
                item(ui, tr(self.format().name()), None);
            }
            if c.offline {
                item(ui, tr("Offline"), Some(Action::Settings));
            }
            let news = self.collaboration.unread() + self.session_chat.unread_news;
            open_chat = ui::status_bar::collaborators(ui, self.collaboration.count(), news, c);
            if is_vim && let Some(command) = self.vim.pending_command() {
                ui.label(RichText::new(command).monospace().weak());
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.set_clip_rect(ui.clip_rect().intersect(ui.max_rect()));
                ui.add_space(12.);
                if is_vim && self.vim.mode == VimMode::Command {
                    let prompt = if self.vim.searching {
                        &s.search_prompt
                    } else {
                        &s.command_prompt
                    };
                    let text = format!("{prompt}{}", self.vim.command);
                    ui.add(egui::Label::new(RichText::new(text).monospace()).truncate());
                    return;
                }
                if style.code()
                    && c.has(Module::Git)
                    && let Some(repo) = self.git.as_ref().and_then(|git| git.repo.as_ref())
                    && style.badge(ui, c, &repo.branch).clicked()
                {
                    chosen = Some(Action::Git);
                }
                if document {
                    let (color, text) = self.document_state();
                    let state = if style.code() {
                        style.badge(ui, c, &text).on_hover_text(&s.problems)
                    } else {
                        shell::state_label(ui, c, color, &text, &s.problems)
                    };
                    show_problems = state.clicked();
                    ui.add_space(8.);
                }
                let format = self.format();
                if style.code() && document && format.compiles() && ui.available_width() > 160. {
                    let name = ui::status_bar::way_label(c, format);
                    let button = style.badge(ui, c, &name).on_hover_text(&s.run_recipe);
                    let (action, way, _) = ui::status_bar::recipe_menu(&button, s, c, true, format);
                    chosen = chosen.or(action);
                    recipe = way;
                } else if !style.code() && ui.available_width() > 120. {
                    shell::breadcrumbs(ui, c, &self.file_trail());
                    if buffer.dirty {
                        ui.add_space(4.);
                        ui.colored_label(crate::theme::palette(c).warning, &s.dirty_marker);
                    }
                }
            });
        });
        if let Some(action) = chosen {
            self.toolbar_action(action, ui.ctx());
        }
        if let Some(way) = recipe {
            self.build_as(ui.ctx(), way);
        }
        if show_problems {
            self.show_problems(ui.ctx());
        }
        if open_chat {
            self.session_chat.open = !self.session_chat.open;
            self.session_chat.focus = self.session_chat.open;
        }
    }
}
