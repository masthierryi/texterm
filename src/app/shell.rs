//! The bar on top, the bar of icons and the status line of the graphical interface: what
//! each shows now. The pieces are in `ui::shell`.
//!
//! From left to right: the symbol (menu), the project, the file and Git; in the middle,
//! the working mode; at the right, the search, compiling on save, the recipe, compiling,
//! the panels of the right and the settings. In a narrow window they disappear from the
//! outside in, in the order of the constants.
use super::*;
use crate::panels::Panel;
use ui::{
    shell::{self, Tool},
    styles::graphic::{Bar, Brush},
};

/// The width of the window from which each piece fits.
const ROOM_FOR_SEARCH: f32 = 1080.;
const ROOM_FOR_RECIPE: f32 = 980.;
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

    /// Lays out everything around the panels.
    pub(super) fn shell(&mut self, ui: &mut Ui, show_menu: bool) {
        let config = self.seen_config();
        let bar = |panel: egui::Panel, size: f32| {
            panel
                .resizable(false)
                .show_separator_line(false)
                .exact_size(size)
                .frame(UiFrame::NONE)
        };
        let skin = ui::styles::active(&config).skin();
        let p = crate::theme::palette(&config);
        let paint = |ui: &Ui, which: Bar| {
            let painter = ui.painter();
            skin.bar(Brush { painter, p }, ui.max_rect(), which);
        };
        let height = shell::toolbar_height(&config);
        if self.sees(Panel::Menu) {
            bar(egui::Panel::top("main_toolbar"), height).show(ui, |ui| {
                paint(ui, Bar::Top);
                self.main_toolbar(ui, show_menu)
            });
        }
        let is_typing_command = config.editor_mode == "vim" && self.vim.mode == VimMode::Command;
        if config.show_status_bar || is_typing_command {
            let height = ui::styles::graphic::unit(&config, 28.);
            bar(egui::Panel::bottom("status_bar"), height).show(ui, |ui| {
                paint(ui, Bar::Status);
                self.status_bar(ui)
            });
        }
        let width = shell::side_width(&config);
        let mut action = None;
        if self.sees(Panel::LeftBar) {
            let left = bar(egui::Panel::left("left_bar"), width);
            let left = left.show(ui, |ui| {
                paint(ui, Bar::Left);
                self.left_bar(ui)
            });
            action = left.inner;
        }
        if let Some(action) = action {
            self.toolbar_action(action, ui.ctx());
        }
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
        let mut top = vec![Some(Tool::new(
            "folder",
            &s.tree,
            Action::Tree,
            c.show_project_tree,
        ))];
        if c.has(Module::Outline) {
            let label = Action::Outline.label(s);
            let tool = Tool::new("outline", label, Action::Outline, c.show_outline);
            top.push(Some(tool));
        }
        if c.has(Module::Git) {
            let is_open = self.info == Some(Action::Git);
            top.push(Some(Tool::new(
                "branch",
                &s.git_title,
                Action::Git,
                is_open,
            )));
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
            let action = Action::VersionHistory;
            bottom.insert(
                0,
                Some(Tool::new("history", action.label(s), action, false)),
            );
        }
        shell::side_bar(ui, c, &top, &bottom, |action, label| {
            self.tip(action, label)
        })
    }

    fn main_toolbar(&mut self, ui: &mut Ui, show_menu: bool) {
        let config = self.config.clone();
        let c = &config;
        let bar = ui.max_rect();
        // What has no button moves the window, as a title bar does.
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
        let width = bar.width();
        let mut right_edge = bar.right();
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 4.;
            ui.add_space(ui::window_controls::room(c, "right") + 6.);
            let button = |ui: &mut Ui, icon, action: Action, is_open| {
                let tip = self.tip(action, action.label(&self.strings));
                if shell::icon_button(ui, c, icon, &tip, is_open).clicked() {
                    chosen.set(Some(action));
                }
            };
            button(ui, "settings", Action::Settings, self.settings.is_some());
            if c.has(Module::Pdf) {
                button(ui, "panel_right", Action::TogglePdf, self.show_pdf);
            }
            if c.has(Module::Ai) {
                let is_open = self.chat.as_ref().is_some_and(|chat| chat.open);
                button(ui, "ai", Action::Ai, is_open);
            }
            if self.collaboration.running() || self.collaboration.guest() {
                // It is not a command: the conversation of the session has no shortcut.
                let is_open = self.session_chat.open;
                let chat = shell::icon_button(ui, c, "chat", tr("Session chat"), is_open);
                if self.collaboration.unread() + self.session_chat.unread_news > 0 {
                    shell::alert_dot(ui, &chat, crate::theme::palette(c).accent, c);
                }
                talk = chat.clicked();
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
                if shell::run_button(ui, c, label, &tip, is_running).clicked() {
                    chosen.set(Some(Action::Compile));
                }
                if width > ROOM_FOR_EXTRAS {
                    let tip = &self.strings.run_recipe;
                    let names = if width > ROOM_FOR_RECIPE {
                        let name = ui::status_bar::way_label(c, format);
                        shell::name_button(ui, c, None, &name, false, 190.).on_hover_text(tip)
                    } else {
                        shell::icon_button(ui, c, "down", tip, false)
                    };
                    let (action, picked, _) =
                        ui::status_bar::recipe_menu(&names, &self.strings, c, false, format);
                    chosen.set(chosen.get().or(action));
                    recipe = picked;
                }
                if width > ROOM_FOR_EXTRAS && !is_fast {
                    button(ui, "bolt", Action::CompileOnSave, c.auto_compile_on_save);
                }
            });
            if width > ROOM_FOR_SEARCH {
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
            ui.add_space(ui::window_controls::room(c, "left") + 8.);
            let logo = shell::logo_button(ui, c, tr("Main menu"), self.menu_expanded);
            if logo.clicked() {
                self.menu_expanded = !self.menu_expanded;
                if self.menu_expanded {
                    ui::menu_bar::open_first(ui.ctx());
                }
            }
            if show_menu {
                let room = Rect::from_min_max(
                    pos2(ui.cursor().left() + 4., bar.center().y - c.ui_font_size),
                    pos2(ui.max_rect().right(), bar.center().y + c.ui_font_size),
                );
                ui.scope_builder(egui::UiBuilder::new().max_rect(room), |ui| self.menu(ui));
                let is_away = ui.input(|i| i.pointer.any_pressed()) && !logo.hovered();
                if self.menu_expanded && !self.menu_open && is_away {
                    self.menu_expanded = ui.rect_contains_pointer(room);
                }
            } else {
                chosen.set(chosen.get().or(self.project_names(ui, width)));
            }
            left_edge = ui.min_rect().right();
        });
        // In the middle of the window, or of what was left between both sides.
        if !show_menu && is_document && c.has(Module::Fast) && width > ROOM_FOR_MODES {
            let modes = [
                ("Source", "The text of the file, with its code"),
                (
                    "Fast",
                    "The document in blocks, drawn as they print; click one to edit it",
                ),
            ];
            // Half of what the two names take, in any language of the program.
            let half = 6. * c.ui_font_size;
            let least = left_edge + half + 12.;
            let most = right_edge - half - 12.;
            if least <= most {
                let center = pos2(bar.center().x.clamp(least, most), bar.center().y);
                let place = Rect::from_center_size(center, vec2(2. * half, bar.height()));
                let builder = egui::UiBuilder::new()
                    .max_rect(place)
                    .layout(Layout::left_to_right(Align::Center));
                let action = Action::TogglePreview;
                let is_possible = action.fits(format);
                let picked = ui
                    .scope_builder(builder, |ui| {
                        ui.add_enabled_ui(is_possible, |ui| {
                            let now = usize::from(is_fast);
                            let height = ui::styles::graphic::unit(c, 32.);
                            shell::segmented(ui, c, "modes", &modes, now, height)
                        })
                    })
                    .inner;
                if !is_possible {
                    picked
                        .response
                        .on_disabled_hover_text(action.misfit(format));
                } else if picked.inner.is_some() {
                    chosen.set(Some(action));
                }
            }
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

    /// The project and its branch.
    fn project_names(&self, ui: &mut Ui, width: f32) -> Option<Action> {
        let c = &self.config;
        let s = &self.strings;
        let root = self.project.project_root.as_deref();
        let name = root
            .and_then(Path::file_name)
            .map(|name| name.to_string_lossy().into_owned());
        let mut chosen = None;
        let button = shell::name_button(
            ui,
            c,
            None,
            name.as_deref().unwrap_or(tr("No project")),
            true,
            220.,
        );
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

    /// Where the open file is, from the project down.
    pub(super) fn file_trail(&self) -> Vec<String> {
        let name = |path: &Path| {
            path.file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into()
        };
        let Some(path) = &self.active().path else {
            return vec![self.strings.untitled.clone()];
        };
        let Some(root) = self.project.project_root.as_deref() else {
            return vec![name(path)];
        };
        match path.strip_prefix(root) {
            Ok(inside) => std::iter::once(name(root))
                .chain(inside.iter().map(|part| part.to_string_lossy().into()))
                .collect(),
            Err(_) => vec![name(path)],
        }
    }

    /// What the compilation says, or what is wrong in the text, or that everything is
    /// right: the color of the dot and the sentence.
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
            // How many steps ran stays in the log of the compilation.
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
        let mut chosen = None;
        let mut show_problems = false;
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
            if buffer.kind == BufferKind::Document {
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
                if buffer.kind == BufferKind::Document {
                    let (color, text) = self.document_state();
                    let state = shell::state_label(ui, c, color, &text, &s.problems);
                    show_problems = state.clicked();
                    ui.add_space(8.);
                }
                if ui.available_width() > 120. {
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
        if show_problems {
            self.show_problems(ui.ctx());
        }
        if open_chat {
            self.session_chat.open = !self.session_chat.open;
            self.session_chat.focus = self.session_chat.open;
        }
    }
}
