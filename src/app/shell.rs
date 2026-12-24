//! The main toolbar, the side bars and the status bar of the graphical style.
use super::*;
use crate::panels::Panel;
use ui::shell::{self, Tool};

/// Names the toolbar gives up, last first, when the window gets narrower.
const ROOM_FOR_RECIPE: f32 = 620.;
const ROOM_FOR_BRANCH: f32 = 520.;
const ROOM_FOR_EXTRAS: f32 = 440.;

impl Texterm {
    fn tip(&self, action: Action, label: &str) -> String {
        let label = tr(label).trim_end_matches("...");
        let chord = self.bindings.active_chord(action, self.is_fast());
        match chord.split('|').next().map(str::trim) {
            Some(chord) if !chord.is_empty() => format!("{label}  ({chord})"),
            _ => label.to_owned(),
        }
    }

    /// Lays out everything around the panes.
    pub(super) fn shell(&mut self, ui: &mut Ui, show_menu: bool) {
        let config = self.seen_config();
        let bar = |panel: egui::Panel, size: f32| {
            panel
                .resizable(false)
                .show_separator_line(false)
                .exact_size(size)
                .frame(UiFrame::NONE)
        };
        let height = shell::toolbar_height(&config);
        if self.sees(Panel::Menu) {
            bar(egui::Panel::top("main_toolbar"), height)
                .show(ui, |ui| self.main_toolbar(ui, show_menu));
        }
        let is_typing_command = config.editor_mode == "vim" && self.vim.mode == VimMode::Command;
        if config.show_status_bar || is_typing_command {
            let style = ui::styles::active(&config);
            let fill = style.status_fill(crate::theme::palette(&config));
            bar(
                egui::Panel::bottom("status_bar"),
                style.row_height(&config) + 4.,
            )
            .frame(UiFrame::NONE.fill(fill.unwrap_or(egui::Color32::TRANSPARENT)))
            .show(ui, |ui| self.status_bar(ui));
        }
        let width = shell::side_width(&config);
        let mut action = None;
        if self.sees(Panel::LeftBar) {
            let left = bar(egui::Panel::left("left_bar"), width);
            action = left.show(ui, |ui| self.left_bar(ui)).inner;
        }
        if self.sees(Panel::RightBar) {
            let right = bar(egui::Panel::right("right_bar"), width);
            action = action.or(right.show(ui, |ui| self.right_bar(ui)).inner);
        }
        if let Some(action) = action {
            match action {
                // Not a command: the session chat has no shortcut of its own.
                Action::Cheatsheets => {
                    self.session_chat.open = !self.session_chat.open;
                    self.session_chat.focus = self.session_chat.open;
                }
                action => self.toolbar_action(action, ui.ctx()),
            }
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
        if self.config.has(Module::Git) && c.has(Module::Git) {
            let is_open = self.info == Some(Action::Git);
            top.push(Some(Tool::new(
                "branch",
                &s.git_title,
                Action::Git,
                is_open,
            )));
        }
        if self.active().kind == BufferKind::Document {
            top.extend([
                None,
                insert("symbols", keymap::Tool::Symbols),
                insert("equation", keymap::Tool::Equation),
                insert("table", keymap::Tool::Table),
                insert("reference", keymap::Tool::References),
            ]);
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

    fn right_bar(&self, ui: &mut Ui) -> Option<Action> {
        let c = &self.config;
        let s = &self.strings;
        let mut top = vec![];
        if self.config.has(Module::Pdf) {
            top.push(Some(Tool::new(
                "pdf",
                &s.toggle_pdf,
                Action::TogglePdf,
                self.show_pdf,
            )));
        }
        if self.config.has(Module::Ai) && c.has(Module::Ai) {
            let is_open = self.chat.as_ref().is_some_and(|chat| chat.open);
            top.push(Some(Tool::new("ai", &s.ai_assistant, Action::Ai, is_open)));
        }
        if self.collaboration.running() || self.collaboration.guest() {
            let action = Action::Cheatsheets;
            let mut chat = Tool::new("chat", "Session chat", action, self.session_chat.open);
            if self.collaboration.unread() + self.session_chat.unread_news > 0 {
                chat.alert = Some(crate::theme::palette(c).accent);
            }
            top.push(Some(chat));
        }
        shell::side_bar(ui, c, &top, &[], |action, label| match action {
            Action::Cheatsheets => tr(label).to_owned(),
            action => self.tip(action, label),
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
        let format = self.format();
        let is_document = self.active().kind == BufferKind::Document;
        let is_fast = self.is_fast();
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 3.;
            ui.add_space(ui::window_controls::width(c) + 6.);
            let button = |ui: &mut Ui, icon, action: Action, is_open| {
                let tip = self.tip(action, action.label(&self.strings));
                if shell::icon_button(ui, c, icon, &tip, is_open).clicked() {
                    chosen.set(Some(action));
                }
            };
            button(ui, "settings", Action::Settings, self.settings.is_some());
            if bar.width() > ROOM_FOR_EXTRAS {
                button(ui, "palette", Action::ChooseTheme, false);
            }
            button(ui, "search", Action::Quick, self.finder.is_some());
            if is_document && self.config.has(Module::Fast) && bar.width() > ROOM_FOR_EXTRAS {
                let action = Action::TogglePreview;
                ui.add_enabled_ui(action.fits(format), |ui| {
                    button(ui, "eye", action, is_fast);
                })
                .response
                .on_disabled_hover_text(action.misfit(format));
            }
            ui.add_space(8.);
            ui.add_enabled_ui(is_document && format.compiles(), |ui| {
                let is_running = self.build.is_some();
                if !is_fast && bar.width() > ROOM_FOR_EXTRAS {
                    // It stays while running, so Stop is where Run was.
                    let is_draft = Action::DraftRun.fits(format);
                    let draft = ui.add_enabled_ui(!is_running && is_draft, |ui| {
                        button(ui, "draft", Action::DraftRun, false);
                    });
                    if !is_draft {
                        draft
                            .response
                            .on_disabled_hover_text(Action::DraftRun.misfit(format));
                    }
                }
                let tip = if is_running {
                    "Stop".to_owned()
                } else {
                    self.tip(Action::Compile, &self.strings.compile)
                };
                if shell::run_button(ui, c, &tip, is_running).clicked() {
                    chosen.set(Some(Action::Compile));
                }
                if bar.width() > ROOM_FOR_RECIPE {
                    let name = ui::status_bar::way_label(c, format);
                    let names = shell::name_button(ui, c, None, &name, false, 190.)
                        .on_hover_text(&self.strings.run_recipe);
                    let (action, picked, _) =
                        ui::status_bar::recipe_menu(&names, &self.strings, c, false, format);
                    chosen.set(chosen.get().or(action));
                    recipe = picked;
                }
            });
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.add_space(((shell::side_width(c) - bar.height() * 0.75) / 2.).max(0.));
                let burger = shell::icon_button(ui, c, "menu", tr("Main menu"), self.menu_expanded);
                if burger.clicked() {
                    self.menu_expanded = !self.menu_expanded;
                    if self.menu_expanded {
                        ui::menu_bar::open_first(ui.ctx());
                    }
                }
                ui.add_space(4.);
                if show_menu {
                    let room = Rect::from_min_max(
                        pos2(ui.cursor().left(), bar.center().y - c.ui_font_size),
                        pos2(ui.max_rect().right(), bar.center().y + c.ui_font_size),
                    );
                    ui.scope_builder(egui::UiBuilder::new().max_rect(room), |ui| self.menu(ui));
                    let is_away = ui.input(|i| i.pointer.any_pressed()) && !burger.hovered();
                    if self.menu_expanded && !self.menu_open && is_away {
                        self.menu_expanded = ui.rect_contains_pointer(room);
                    }
                } else {
                    chosen.set(chosen.get().or(self.project_names(ui, bar.width())));
                }
            });
        });
        if let Some(action) = chosen.get() {
            self.toolbar_action(action, ui.ctx());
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
            Some("project"),
            name.as_deref().unwrap_or("texterm"),
            true,
            220.,
        );
        ui::widgets::dropdown(&button).show(|ui| {
            ui::widgets::dropdown_spacing(ui);
            let actions = [
                Action::Folder,
                Action::Open,
                Action::Tool(keymap::Tool::Templates),
            ];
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
    fn file_trail(&self) -> Vec<String> {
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
                let workflow = if self.is_fast() {
                    &s.toggle_preview
                } else {
                    &s.compiler_mode
                };
                let toggle = Action::TogglePreview;
                item(ui, workflow, Some(toggle).filter(|a| a.fits(self.format())));
                item(ui, tr(self.format().name()), None);
                let warnings = self.issues.iter().filter(|d| d.warning).count();
                let errors = self.issues.len() - warnings;
                show_problems = shell::problem_counts(ui, c, errors, warnings)
                    .on_hover_text(&s.problems)
                    .clicked();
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
                shell::breadcrumbs(ui, c, &self.file_trail());
                if buffer.dirty {
                    ui.add_space(4.);
                    ui.colored_label(crate::theme::palette(c).accent, &s.dirty_marker);
                }
                if let Some(status) = &self.build_status {
                    ui.add_space(12.);
                    ui.visuals_mut().override_text_color = Some(crate::theme::palette(c).soft);
                    ui.spacing_mut().item_spacing.x = 5.;
                    ui::status_bar::build_label(ui, status);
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
