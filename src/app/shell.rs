//! The bar on top, the bar of icons and the status line of the graphical interface: what
//! each shows now. The pieces are in `ui::shell`.
//!
//! From left to right: the symbol (menu), the project, the file and Git; in the middle,
//! the working mode; at the right, the search, compiling on save, the recipe, compiling,
//! the panels of the right and the settings. In a narrow window they disappear from the
//! outside in, in the order of the constants. Blocks and Code arrange these things in
//! another way: what is theirs is in the files of the same name.
pub(super) mod blocks;
mod code;
use super::*;
use crate::panels::Panel;
use ui::{
    shell::{self, Tool},
    styles::graphic::{Bar, Brush, unit},
};

/// The width of the window from which each piece fits.
const ROOM_FOR_SEARCH: f32 = 1080.;
const ROOM_FOR_RECIPE: f32 = 980.;
const ROOM_FOR_MODES: f32 = 760.;
const ROOM_FOR_BRANCH: f32 = 700.;
const ROOM_FOR_EXTRAS: f32 = 560.;

/// What was clicked in the bar on top.
#[derive(Default)]
struct Asked {
    action: Option<Action>,
    way: Option<ui::status_bar::Way>,
    talk: bool,
}

fn in_line(ui: &mut Ui, place: Rect, show: impl FnOnce(&mut Ui)) -> Rect {
    let line = egui::UiBuilder::new()
        .max_rect(place)
        .layout(Layout::left_to_right(Align::Center));
    ui.scope_builder(line, show).response.rect
}

/// From the buttons of the window to the left; gives back where it ends.
fn right_side(ui: &mut Ui, c: &Config, show: impl FnOnce(&mut Ui)) -> f32 {
    let line = Layout::right_to_left(Align::Center);
    let side = ui.with_layout(line, |ui| {
        ui.spacing_mut().item_spacing.x = 4.;
        ui.add_space(ui::window_controls::room(c, "right") + 6.);
        show(ui);
        ui.min_rect().left()
    });
    side.inner
}

/// From the left edge of the window, inside `room`; gives back where it ends.
fn left_side(ui: &mut Ui, c: &Config, room: Rect, show: impl FnOnce(&mut Ui)) -> f32 {
    let mut edge = room.left();
    in_line(ui, room, |ui| {
        ui.spacing_mut().item_spacing.x = 4.;
        ui.add_space(ui::window_controls::room(c, "left") + 8.);
        show(ui);
        edge = ui.min_rect().right();
    });
    edge
}

impl Texterm {
    fn tip(&self, action: Action, label: &str) -> String {
        let label = tr(label).trim_end_matches("...");
        let chord = self.bindings.active_chord(action, self.is_fast());
        match chord.split('|').next().map(str::trim) {
            Some(chord) if !chord.is_empty() => format!("{label}  ({chord})"),
            _ => label.to_owned(),
        }
    }

    /// Lays out everything around the panels. In Blocks, gives back where the gauges go,
    /// which are painted over the panels.
    pub(super) fn shell(&mut self, ui: &mut Ui, show_menu: bool) -> Option<Rect> {
        let config = self.seen_config();
        let bar = |panel: egui::Panel, size: f32| {
            panel
                .resizable(false)
                .show_separator_line(false)
                .exact_size(size)
                .frame(UiFrame::NONE)
        };
        let style = ui::styles::active(&config);
        let skin = style.skin();
        let is_stone = style.blocks();
        let p = crate::theme::palette(&config);
        let paint = |ui: &Ui, which: Bar| {
            let painter = ui.painter();
            skin.bar(Brush { painter, p }, ui.max_rect(), which);
        };
        let height = shell::toolbar_height(&config);
        if self.sees(Panel::Menu) {
            // Keep document controls on their own line when the menu would crowd them.
            let is_narrow = blocks::is_narrow(ui.available_width(), &config);
            let separate = !style.code() && skin.look().gap > 0.;
            let extra = match separate && show_menu && is_narrow {
                true => style.row_height(&config) + 4.,
                false => 0.,
            };
            bar(egui::Panel::top("main_toolbar"), height + extra).show(ui, |ui| {
                paint(ui, Bar::Top);
                let (line, menu) = ui
                    .max_rect()
                    .split_top_bottom_at_y(ui.max_rect().top() + height);
                let inside = |rect: Rect| egui::UiBuilder::new().max_rect(rect);
                ui.scope_builder(inside(line), |ui| {
                    self.main_toolbar(ui, show_menu && (is_stone || extra == 0.))
                });
                if extra > 0. {
                    ui.scope_builder(inside(menu), |ui| self.menu(ui));
                    if !self.menu_open
                        && ui.input(|i| i.pointer.any_pressed())
                        && !ui.rect_contains_pointer(menu)
                    {
                        self.menu_expanded = false;
                    }
                }
            });
        }
        let is_typing_command = config.editor_mode == "vim" && self.vim.mode == VimMode::Command;
        if is_stone {
            return self.blocks_room(ui, &config, is_typing_command);
        }
        if config.show_status_bar || is_typing_command {
            let height = unit(&config, skin.look().status);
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
        None
    }

    fn left_bar(&self, ui: &mut Ui) -> Option<Action> {
        let c = &self.config;
        let s = &self.strings;
        let style = ui::styles::active(c);
        let palette = crate::theme::palette(c);
        let format = self.format();
        let insert = |icon, tool: keymap::Tool| {
            let action = Action::Tool(tool);
            let button = Tool::new(icon, action.label(s), action, false);
            Some(button.disabled((!action.fits(format)).then(|| action.misfit(format))))
        };
        let button = |icon, action: Action, is_open| {
            let label = action.label(s);
            Some(Tool::new(icon, label, action, is_open))
        };
        let is_code = style.code();
        let sheets = if is_code { "copy" } else { "folder" };
        let tree = Tool::new(sheets, &s.tree, Action::Tree, c.show_project_tree);
        let mut top = vec![Some(tree)];
        if is_code {
            top.push(button("search", Action::Quick, self.finder.is_some()));
        }
        if c.has(Module::Outline) {
            top.push(button("outline", Action::Outline, c.show_outline));
        }
        if c.has(Module::Git) {
            let is_open = self.info == Some(Action::Git);
            let tool = Tool::new("branch", &s.git_title, Action::Git, is_open);
            top.push(Some(tool));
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
        // These two have the settings here, and not in the bar on top.
        if style.blocks() && c.has(Module::Pdf) {
            bottom.push(button("book", Action::TogglePdf, self.show_pdf));
        }
        if is_code || style.blocks() {
            bottom.push(button(
                "settings",
                Action::Settings,
                self.settings.is_some(),
            ));
        }
        let tip = |action, label: &str| self.tip(action, label);
        if style.blocks() {
            top.append(&mut bottom);
            return shell::inventory(ui, c, &top, tip);
        }
        shell::side_bar(ui, c, &top, &bottom, tip)
    }

    fn main_toolbar(&mut self, ui: &mut Ui, show_menu: bool) {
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
        let style = ui::styles::active(&self.config);
        let mut asked = Asked::default();
        if style.code() {
            self.code_toolbar(ui, show_menu, &mut asked);
        } else if style.blocks() {
            self.blocks_toolbar(ui, show_menu, &mut asked);
        } else {
            self.usual_toolbar(ui, show_menu, &mut asked);
        }
        if let Some(action) = asked.action {
            self.toolbar_action(action, ui.ctx());
        }
        if asked.talk {
            self.session_chat.open = !self.session_chat.open;
            self.session_chat.focus = self.session_chat.open;
        }
        if let Some(way) = asked.way {
            self.build_as(ui.ctx(), way);
        }
    }

    fn usual_toolbar(&mut self, ui: &mut Ui, show_menu: bool, asked: &mut Asked) {
        let bar = ui.max_rect();
        let c = &self.config;
        let simple = ui::styles::active(c).skin().look().gap > 0.;
        let scale = if simple { c.ui_font_size / 13. } else { 1. };
        let width = bar.width() / scale;
        let document = self.active().kind == BufferKind::Document;
        let right_edge = right_side(ui, c, |ui| {
            let panels = !simple || width > ROOM_FOR_MODES;
            if panels {
                let open = self.settings.is_some();
                self.bar_button(ui, "settings", Action::Settings, open, asked);
            }
            self.panel_buttons(ui, panels, panels, asked);
            ui.add_space(4.);
            if !simple || document {
                let threshold = if simple { 1150. } else { ROOM_FOR_RECIPE };
                let named = width > threshold && (!simple || !show_menu);
                let recipe = (width > ROOM_FOR_EXTRAS).then_some(named);
                self.compile_button(ui, simple && width < 480., recipe, asked);
                if simple && Action::DraftRun.fits(self.format()) {
                    ui.add_enabled_ui(self.build.is_none() && self.can_compile(), |ui| {
                        self.bar_button(ui, "draft", Action::DraftRun, false, asked);
                    });
                }
                if recipe.is_some() && (!simple || width > 900.) && !self.is_fast() {
                    self.save_and_compile_button(ui, asked);
                }
            }
            if simple && (show_menu || width <= 660.) {
                return;
            }
            if width > ROOM_FOR_SEARCH {
                ui.add_space(4.);
                self.finder_box(ui, 210., asked);
            } else {
                self.bar_button(ui, "search", Action::Quick, self.finder.is_some(), asked);
            }
        });
        let room = bar.with_max_x(right_edge - 8.);
        let left_edge = left_side(ui, &c.clone(), room, |ui| {
            if self.menu_button(ui, show_menu, f32::INFINITY) {
                return;
            }
            if !simple {
                asked.action = asked.action.or(self.project_names(ui, width));
            } else if document {
                self.mode_switch(ui, asked);
            }
        });
        // In the middle of the window, or of what was left between both sides.
        if simple || show_menu || !document || width <= ROOM_FOR_MODES {
            return;
        }
        // Half of what the two names take, in any language of the program.
        let half = 6. * self.config.ui_font_size;
        let least = left_edge + half + 12.;
        let most = right_edge - half - 12.;
        if least <= most {
            let x = bar.center().x.clamp(least, most);
            let place =
                Rect::from_center_size(pos2(x, bar.center().y), vec2(2. * half, bar.height()));
            in_line(ui, place, |ui| self.mode_switch(ui, asked));
        }
    }

    fn bar_button(
        &self,
        ui: &mut Ui,
        icon: &str,
        action: Action,
        is_open: bool,
        asked: &mut Asked,
    ) {
        let tip = self.tip(action, action.label(&self.strings));
        if shell::icon_button(ui, &self.config, icon, &tip, is_open).clicked() {
            asked.action = Some(action);
        }
    }

    /// The PDF, the assistant and, in a session, the conversation.
    fn panel_buttons(&self, ui: &mut Ui, has_pdf: bool, has_ai: bool, asked: &mut Asked) {
        let c = &self.config;
        if c.has(Module::Pdf) && has_pdf {
            self.bar_button(ui, "panel_right", Action::TogglePdf, self.show_pdf, asked);
        }
        if c.has(Module::Ai) && has_ai {
            let is_open = self.chat.as_ref().is_some_and(|chat| chat.open);
            self.bar_button(ui, "ai", Action::Ai, is_open, asked);
        }
        if self.collaboration.running() || self.collaboration.guest() {
            // It is not a command: the conversation of the session has no shortcut.
            let is_open = self.session_chat.open;
            let chat = shell::icon_button(ui, c, "chat", tr("Session chat"), is_open);
            if self.collaboration.unread() + self.session_chat.unread_news > 0 {
                shell::alert_dot(ui, &chat, crate::theme::palette(c).accent, c);
            }
            asked.talk = chat.clicked();
        }
    }

    fn can_compile(&self) -> bool {
        self.active().kind == BufferKind::Document && self.format().compiles()
    }

    /// `is_small` leaves only the icon.
    fn compile_button(&self, ui: &mut Ui, is_small: bool, recipe: Option<bool>, asked: &mut Asked) {
        let is_running = self.build.is_some();
        let label = tr(if is_running { "Stop" } else { "Compile" });
        let tip = match is_running {
            true => label.to_owned(),
            false => self.tip(Action::Compile, &self.strings.compile),
        };
        let c = &self.config;
        let merge = is_running && recipe == Some(false);
        let button = ui.add_enabled_ui(self.can_compile() || is_running, |ui| match is_small {
            true => {
                let icon = if is_running { "stop" } else { "play" };
                shell::icon_button(ui, c, icon, &tip, is_running)
            }
            false => shell::run_button(ui, c, label, &tip, is_running, merge),
        });
        if button.inner.clicked() {
            asked.action = Some(Action::Compile);
        }
        if let Some(named) = recipe
            && !merge
        {
            self.recipe_button(ui, named, asked);
        }
    }

    /// The recipe in use, or only the arrow that opens the list.
    fn recipe_button(&self, ui: &mut Ui, has_name: bool, asked: &mut Asked) {
        let (c, s, format) = (&self.config, &self.strings, self.format());
        ui.add_enabled_ui(self.can_compile(), |ui| {
            let names = if has_name {
                let name = ui::status_bar::way_label(c, format);
                shell::name_button(ui, c, None, &name, false, 190.).on_hover_text(&s.run_recipe)
            } else {
                shell::icon_button(ui, c, "down", &s.run_recipe, false)
            };
            let (action, way, _) = ui::status_bar::recipe_menu(&names, s, c, false, format);
            asked.action = asked.action.or(action);
            asked.way = way;
        });
    }

    fn save_and_compile_button(&self, ui: &mut Ui, asked: &mut Asked) {
        let is_on = self.config.auto_compile_on_save;
        ui.add_enabled_ui(self.can_compile(), |ui| {
            self.bar_button(ui, "bolt", Action::CompileOnSave, is_on, asked);
        });
    }

    /// What looks like a field and opens the list of everything.
    fn finder_box(&self, ui: &mut Ui, width: f32, asked: &mut Asked) {
        let chord = self.bindings.chord(Action::Quick);
        let chord = chord.split('|').next().unwrap_or_default().trim();
        let tip = tr("Finds any command, file or symbol");
        if shell::search_box(ui, &self.config, width, chord, tip).clicked() {
            asked.action = Some(Action::Quick);
        }
    }

    /// The symbol of the program and, with `show_menu`, the menu beside it, `most` wide.
    /// Says whether the menu is there.
    fn menu_button(&mut self, ui: &mut Ui, show_menu: bool, most: f32) -> bool {
        let logo = shell::logo_button(ui, &self.config, tr("Main menu"), self.menu_expanded);
        if logo.clicked() {
            self.menu_expanded = !self.menu_expanded;
            if self.menu_expanded {
                ui::menu_bar::open_first(ui.ctx());
            }
        }
        if !show_menu {
            return false;
        }
        let left = ui.cursor().left() + 4.;
        let middle = ui.max_rect().center().y;
        let room = Rect::from_min_max(
            pos2(left, middle - self.config.ui_font_size),
            pos2(
                ui.max_rect().right().min(left + most),
                middle + self.config.ui_font_size,
            ),
        );
        ui.scope_builder(egui::UiBuilder::new().max_rect(room), |ui| self.menu(ui));
        let is_away = ui.input(|i| i.pointer.any_pressed()) && !logo.hovered();
        if self.menu_expanded && !self.menu_open && is_away {
            self.menu_expanded = ui.rect_contains_pointer(room);
        }
        true
    }

    /// The code or Fast Mode.
    fn mode_switch(&self, ui: &mut Ui, asked: &mut Asked) {
        let c = &self.config;
        if !c.has(Module::Fast) {
            return;
        }
        let modes = [
            ("Source", "The text of the file, with its code"),
            (
                "Fast",
                "The document in blocks, drawn as they print; click one to edit it",
            ),
        ];
        let action = Action::TogglePreview;
        let is_possible = action.fits(self.format());
        let picked = ui.add_enabled_ui(is_possible, |ui| {
            let now = usize::from(self.is_fast());
            shell::segmented(ui, c, "modes", &modes, now, unit(c, 32.))
        });
        if !is_possible {
            let why = action.misfit(self.format());
            picked.response.on_disabled_hover_text(why);
        } else if picked.inner.is_some() {
            asked.action = Some(action);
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
        let title = name.as_deref().unwrap_or(tr("No project"));
        let button = shell::name_button(ui, c, None, title, true, 220.);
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
            let tip = self.tip(Action::Git, &s.git_title);
            if branch.on_hover_text(tip).clicked() {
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

            let (color, name) = match mark {
                "✓" => (p.success, "Build completed"),
                "✗" => (p.error, "Build failed"),
                "●" => (p.accent, "Build in progress"),
                "■" => return (p.warning, tr("Build canceled").into()),
                _ => return (p.warning, status.clone()),
            };
            // How many steps ran stays in the log of the compilation.
            let time = match mark {
                "✓" | "✗" => rest.rsplit(" · ").next().unwrap_or(rest),
                _ => rest,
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
                // Code has the branch and the recipe here; the path is over the text.
                if style.code()
                    && c.has(Module::Git)
                    && let Some(repo) = self.git.as_ref().and_then(|git| git.repo.as_ref())
                    && style.badge(ui, c, &repo.branch).clicked()
                {
                    chosen = Some(Action::Git);
                }
                if buffer.kind == BufferKind::Document {
                    let (color, text) = self.document_state();
                    let state = shell::state_label(ui, c, color, &text, &s.problems);
                    show_problems = state.clicked();
                    ui.add_space(8.);
                }
                if style.code() {
                    let format = self.format();
                    if self.can_compile() && ui.available_width() > 160. {
                        let name = ui::status_bar::way_label(c, format);
                        let badge = style.badge(ui, c, &name).on_hover_text(&s.run_recipe);
                        let menu = ui::status_bar::recipe_menu(&badge, s, c, true, format);
                        chosen = chosen.or(menu.0);
                        recipe = menu.1;
                    }
                } else if ui.available_width() > 120. {
                    let ink = style.skin().status_ink(crate::theme::palette(c));
                    shell::breadcrumbs(ui, c, &self.file_trail(), ink);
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
