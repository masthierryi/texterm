//! The bar on top, the bar of icons and the status line of the graphical interface: what
//! each shows now. The pieces are in `ui::shell`.
//!
//! What is in the bar on top, in which order and from which width, says the `Places` of the
//! style; `piece` draws each one. The tools go at the left or, in `below.rs`, under the
//! panes, and the problems in a panel or, in `log.rs`, over the panes. `file.rs` has what
//! goes with the tabs, and `lines.rs` counts the project.
mod below;
mod file;
mod lines;
mod log;
use super::*;
use crate::panels::Panel;
use ui::{
    shell::{self, Tool},
    styles::graphic::{Bar, Brush, Item, Piece, Slots, unit},
};

/// What was clicked in the bar on top.
#[derive(Default)]
struct Asked {
    action: Option<Action>,
    way: Option<ui::status_bar::Way>,
    talk: bool,
}

/// The branch, what is ahead of the remote and how many files changed.
fn branch_label(repo: &crate::integrations::git::Repository) -> String {
    let mut text = repo.branch.clone();
    if repo.ahead > 0 {
        text += &format!("  ↑{}", repo.ahead);
    }
    if repo.count > 0 {
        text += &format!("  •{}", repo.count);
    }
    text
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
    pub(super) fn tip(&self, action: Action, label: &str) -> String {
        let label = tr(label).trim_end_matches("...");
        let chord = self.bindings.active_chord(action, self.is_fast());
        match chord.split('|').next().map(str::trim) {
            Some(chord) if !chord.is_empty() => format!("{label}  ({chord})"),
            _ => label.to_owned(),
        }
    }

    /// Lays out everything around the panels. With the tools below, gives back
    /// where the gauges go, which are painted over the panels.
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
        let place = &skin.look().place;
        let p = crate::theme::palette(&config);
        let paint = |ui: &Ui, which: Bar| {
            let painter = ui.painter();
            let p = match which {
                Bar::Status => ui::styles::status_palette(&config),
                _ => p,
            };
            skin.bar(Brush { painter, p }, ui.max_rect(), which);
        };
        let height = shell::toolbar_height(&config);
        if self.sees(Panel::Menu) {
            // Keep document controls on their own line when the menu would crowd them.
            self.menu_below &= place.can_menu_go_below;
            let extra = match show_menu && self.menu_below {
                true => style.row_height(&config) + 4.,
                false => 0.,
            };
            bar(egui::Panel::top("main_toolbar"), height + extra).show(ui, |ui| {
                paint(ui, Bar::Top);
                let (line, menu) = ui
                    .max_rect()
                    .split_top_bottom_at_y(ui.max_rect().top() + height);
                let inside = |rect: Rect| egui::UiBuilder::new().max_rect(rect);
                ui.scope_builder(inside(line), |ui| self.main_toolbar(ui, show_menu));
                if extra > 0. && self.menu_below {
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
        if place.are_tools_below {
            return self.tools_below(ui, &config, is_typing_command);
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
        let place = &style.skin().look().place;
        // Beside a search, the tree is one more way to a file.
        let sheets = match place.is_search_a_tool {
            true => "copy",
            false => "folder",
        };
        let tree = Tool::new(sheets, &s.tree, Action::Tree, c.show_project_tree);
        let mut top = vec![Some(tree)];
        if place.is_search_a_tool {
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
        if c.has(Module::Pdf) {
            bottom.push(button("book", Action::TogglePdf, self.show_pdf));
        }
        if c.has(Module::Ai) {
            bottom.push(button(
                "ai",
                Action::Ai,
                self.chat.as_ref().is_some_and(|chat| chat.open),
            ));
        }
        bottom.push(button(
            "settings",
            Action::Settings,
            self.settings.is_some(),
        ));
        let tip = |action, label: &str| self.tip(action, label);
        if place.are_tools_below {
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
        let mut asked = Asked::default();
        self.arrange(ui, show_menu, &mut asked);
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

    /// Whether the command of a piece is awake and makes sense for the open file.
    fn has_piece(&self, piece: Piece) -> bool {
        let c = &self.config;
        let is_document = self.active().kind == BufferKind::Document;
        let compiles = (is_document || self.build.is_some()) && self.shows_compile();
        let tools_hidden = !self.sees(Panel::LeftBar);
        match piece {
            Piece::CompileOnSave | Piece::Recipe | Piece::RecipeArrow => compiles,
            Piece::Compile | Piece::CompileIcon => compiles,
            Piece::Draft => compiles && Action::DraftRun.fits(self.format()),
            Piece::Modes | Piece::FastIcon => is_document && c.has(Module::Fast),
            Piece::Ai => tools_hidden && c.has(Module::Ai),
            Piece::Pdf => tools_hidden && c.has(Module::Pdf),
            Piece::Settings => tools_hidden,
            Piece::Chat => self.collaboration.running() || self.collaboration.guest(),
            Piece::FileActions => !c.enable_editor_tabs || !self.sees(Panel::Tabs),
            _ => true,
        }
    }

    /// Shows the items of the bar: the ones at the right first, then the menu and what is
    /// at the left, and in the middle what still fits.
    fn arrange(&mut self, ui: &mut Ui, show_menu: bool, asked: &mut Asked) {
        let bar = ui.max_rect();
        let c = self.config.clone();
        let place = &ui::styles::active(&c).skin().look().place;
        let scale = 13. / c.ui_font_size;
        let width = bar.width() * scale;
        // What yields has to fit beside the names of the menus.
        let beside = match show_menu {
            true => width - ui::menu_bar::width(ui, &self.strings) * scale,
            false => width,
        };
        let fitting = |slots: Slots| -> Vec<Item> {
            let fits = |item: &&Item| {
                let width = if item.yields { beside } else { width };
                width > item.from || item.from == 0.
            };
            let chosen = slots.iter().filter_map(|slot| slot.iter().find(fits));
            chosen.copied().collect()
        };
        let end = fitting(place.end);
        // Stop covers the arrow of the recipe.
        let merges = self.build.is_some() && end.iter().any(|i| i.piece == Piece::RecipeArrow);
        let right_edge = right_side(ui, &c, |ui| {
            for item in end.iter().rev() {
                self.piece(ui, item, merges, asked);
            }
        });
        let room = bar.with_max_x(right_edge - 8.);
        let left_edge = left_side(ui, &c, room, |ui| {
            for item in fitting(place.start) {
                if item.piece == Piece::Menu {
                    let most = match item.width {
                        0. => f32::INFINITY,
                        width => width * c.ui_font_size / 13.,
                    };
                    self.menu_button(ui, show_menu, place.can_menu_go_below, most);
                } else {
                    self.piece(ui, &item, merges, asked);
                }
            }
        });
        let free = Rect::from_x_y_ranges(left_edge + 8.0..=right_edge - 8., bar.y_range());
        for item in fitting(place.center) {
            if item.piece == Piece::ProjectSearch {
                self.project_search(ui, free, item.width, asked);
                continue;
            }
            let field = free.width().min(item.width);
            if field > 80. {
                let x = (bar.center().x - field / 2.).clamp(free.left(), free.right() - field);
                let place = Rect::from_min_size(pos2(x, bar.top()), vec2(field, bar.height()));
                let item = item.wide(field);
                in_line(ui, place, |ui| self.piece(ui, &item, merges, asked));
            }
        }
    }

    fn piece(&self, ui: &mut Ui, item: &Item, merges: bool, asked: &mut Asked) {
        if !self.has_piece(item.piece) {
            return;
        }
        let c = &self.config;
        let icon = |usual| {
            if item.icon.is_empty() {
                usual
            } else {
                item.icon
            }
        };
        let mut open = |ui: &mut Ui, usual, action: Action, is_open| {
            self.bar_button(ui, icon(usual), action, is_open, asked);
        };
        match item.piece {
            // They have places of their own.
            Piece::Menu | Piece::ProjectSearch => {}
            Piece::Gap => ui.add_space(4.),
            Piece::Project => asked.action = asked.action.or(self.project_name(ui)),
            Piece::Search => open(ui, "search", Action::Quick, self.finder.is_some()),
            Piece::SearchBox => self.finder_box(ui, item.width, asked),
            Piece::CompileOnSave => {
                let is_on = c.auto_compile_on_save;
                ui.add_enabled_ui(self.can_compile(), |ui| {
                    open(ui, "bolt", Action::CompileOnSave, is_on);
                });
            }
            Piece::RecipeArrow if merges => {}
            Piece::Recipe | Piece::RecipeArrow => {
                self.recipe_button(ui, item.piece == Piece::Recipe, asked);
            }
            Piece::Compile => self.compile_button(ui, false, merges, asked),
            Piece::CompileIcon => self.compile_button(ui, true, false, asked),
            Piece::Draft => {
                ui.add_enabled_ui(self.build.is_none() && self.can_compile(), |ui| {
                    open(ui, "draft", Action::DraftRun, false);
                });
            }
            Piece::Modes => self.mode_switch(ui, unit(c, 32.), asked),
            Piece::FastIcon => {
                let action = Action::TogglePreview;
                ui.add_enabled_ui(action.fits(self.format()), |ui| {
                    open(ui, "eye", action, self.is_fast());
                });
            }
            Piece::Chat => {
                // It is not a command: the conversation of the session has no shortcut.
                let is_open = self.session_chat.open;
                let chat = shell::icon_button(ui, c, icon("chat"), tr("Session chat"), is_open);
                if self.collaboration.unread() + self.session_chat.unread_news > 0 {
                    shell::alert_dot(ui, &chat, crate::theme::palette(c).accent, c);
                }
                asked.talk = chat.clicked();
            }
            Piece::Ai => {
                let is_open = self.chat.as_ref().is_some_and(|chat| chat.open);
                open(ui, "ai", Action::Ai, is_open);
            }
            Piece::Pdf => open(ui, "panel_right", Action::TogglePdf, self.show_pdf),
            Piece::Settings => open(ui, "settings", Action::Settings, self.settings.is_some()),
            Piece::Tree => open(ui, "panel_left", Action::Tree, c.show_project_tree),
            Piece::Problems => {
                open(ui, "panel_bottom", Action::Problems, c.show_problems_panel);
            }
            Piece::FileActions => self.file_actions(ui, asked),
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

    fn can_compile(&self) -> bool {
        self.active().kind == BufferKind::Document && self.format().compiles()
    }

    /// In Fast Mode the text is already drawn: the buttons of the compilation leave, and the
    /// one that stops it stays while one runs.
    fn shows_compile(&self) -> bool {
        !self.is_fast() || self.build.is_some()
    }

    /// `is_small` leaves only the icon, and `merges` covers the arrow of the recipe.
    fn compile_button(&self, ui: &mut Ui, is_small: bool, merges: bool, asked: &mut Asked) {
        let is_running = self.build.is_some();
        let label = tr(if is_running { "Stop" } else { "Compile" });
        let tip = match is_running {
            true => label.to_owned(),
            false => self.tip(Action::Compile, &self.strings.compile),
        };
        let c = &self.config;
        let button = ui.add_enabled_ui(self.can_compile() || is_running, |ui| match is_small {
            true => {
                let icon = if is_running { "stop" } else { "play" };
                shell::icon_button(ui, c, icon, &tip, is_running)
            }
            false => shell::run_button(ui, c, label, &tip, is_running, merges),
        });
        if button.inner.clicked() {
            asked.action = Some(Action::Compile);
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

    /// What looks like a field and opens the list of everything.
    fn finder_box(&self, ui: &mut Ui, width: f32, asked: &mut Asked) {
        let chord = self.bindings.chord(Action::Quick);
        let chord = chord.split('|').next().unwrap_or_default().trim();
        let tip = tr("Finds any command, file, section or text");
        if shell::search_box(ui, &self.config, width, chord, tip).clicked() {
            asked.action = Some(Action::Quick);
        }
    }

    /// The symbol of the program and, with `show_menu`, the menu beside it, `most` wide.
    /// Where it does not fit and `separate` allows, it goes to a line of its own. Says
    /// whether the menu is beside.
    fn menu_button(&mut self, ui: &mut Ui, show_menu: bool, separate: bool, most: f32) -> bool {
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
        if separate {
            let end = left + ui::menu_bar::width(ui, &self.strings);
            let below = end > ui.max_rect().right();
            if below != self.menu_below {
                self.menu_below = below;
                // The bar has another height: this frame is laid out again.
                ui.ctx().request_discard("the menu changed its line");
                return !below;
            }
            if below {
                return false;
            }
        }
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
    fn mode_switch(&self, ui: &mut Ui, height: f32, asked: &mut Asked) {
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
            shell::segmented(ui, c, "modes", &modes, now, height)
        });
        if !is_possible {
            let why = action.misfit(self.format());
            picked.response.on_disabled_hover_text(why);
        } else if picked.inner.is_some() {
            asked.action = Some(action);
        }
    }

    /// The project, which the head of the tree already says while the tree is in sight.
    fn project_name(&self, ui: &mut Ui) -> Option<Action> {
        let c = &self.config;
        let s = &self.strings;
        let is_in_tree = c.show_project_tree && self.sees(Panel::Tree);
        if is_in_tree || ui.available_width() < unit(c, 90.) {
            return None;
        }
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
                let text = RichText::new(crate::privacy::shown(root)).weak().small();
                ui.add(egui::Label::new(text).truncate());
            }
        });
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

    /// What the compilation says: the color of the dot and the sentence.
    fn build_state(&self) -> Option<(egui::Color32, String)> {
        let p = crate::theme::palette(&self.config);
        let status = self.build_status.as_ref()?;
        let (mark, rest) = status.split_once(' ').unwrap_or(("", status));
        let (color, name) = match mark {
            "✓" => (p.success, "Compilation completed"),
            "✗" => (p.error, "Compilation failed"),
            "●" => (p.accent, "Compilation in progress"),
            "■" => return Some((p.warning, tr("Compilation canceled").into())),
            _ => return Some((p.warning, crate::privacy::message(status))),
        };
        // How many steps ran stays in the log of the compilation.
        let time = match mark {
            "✓" | "✗" => rest.rsplit(" · ").next().unwrap_or(rest),
            _ => rest,
        };
        Some((color, format!("{}  ·  {time}", tr(name))))
    }

    /// What the compilation says or, without one, what is wrong in the text.
    fn document_state(&self) -> String {
        let warnings = self.issues.iter().filter(|d| d.warning).count();
        let words = || Self::issues_in_words(self.issues.len() - warnings, warnings);
        self.build_state().map_or_else(words, |(_, text)| text)
    }

    /// The errors and the warnings of the text, in a sentence.
    fn issues_in_words(errors: usize, warnings: usize) -> String {
        let count = |n: usize, one: &str, many: &str| match n {
            0 => None,
            1 => Some(tr(one).to_owned()),
            _ => Some(message(tr(many), "n", &n.to_string())),
        };
        let parts = [
            count(errors, "1 error", "{n} errors"),
            count(warnings, "1 warning", "{n} warnings"),
        ];
        match errors + warnings {
            0 => tr("No problems").into(),
            _ => parts.into_iter().flatten().collect::<Vec<_>>().join(", "),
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
                // These two only say how the file is written: they are words, not buttons.
                let ink = style.skin().status_ink(ui::styles::status_palette(c));
                for (text, tip) in [
                    (ending, "Line ending of the file"),
                    ("UTF-8", "Encoding of every file"),
                ] {
                    let text = RichText::new(text).small().color(ink);
                    let word = ui.add(egui::Label::new(text).selectable(false));
                    word.on_hover_text(tr(tip));
                    ui.add_space(10.);
                }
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
                if c.has(Module::Git)
                    && let Some(repo) = self.git.as_ref().and_then(|git| git.repo.as_ref())
                    && style
                        .badge(ui, c, &branch_label(repo))
                        .on_hover_text(self.tip(Action::Git, &s.git_title))
                        .clicked()
                {
                    chosen = Some(Action::Git);
                }
                if buffer.kind == BufferKind::Document {
                    let warnings = self.issues.iter().filter(|d| d.warning).count();
                    let errors = self.issues.len() - warnings;
                    let words = Self::issues_in_words(errors, warnings);
                    let counts = shell::issue_counts(ui, c, errors, warnings);
                    counts.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &words)
                    });
                    let tip = self.tip(Action::Problems, &s.problems);
                    show_problems = counts.on_hover_text(format!("{words}\n{tip}")).clicked();
                    if let Some((color, text)) = self.build_state() {
                        let state = shell::state_label(ui, c, color, &text, &s.problems);
                        show_problems |= state.clicked();
                    }
                    ui.add_space(8.);
                }
                // With the path over the text, the recipe is here.
                if style.skin().look().place.is_file_with_tabs {
                    let format = self.format();
                    let compiles = self.can_compile() && self.shows_compile();
                    if compiles && ui.available_width() > 160. {
                        let name = ui::status_bar::way_label(c, format);
                        let badge = style.badge(ui, c, &name).on_hover_text(&s.run_recipe);
                        let menu = ui::status_bar::recipe_menu(&badge, s, c, true, format);
                        chosen = chosen.or(menu.0);
                        recipe = menu.1;
                    }
                } else if ui.available_width() > 120. {
                    let ink = style.skin().status_ink(ui::styles::status_palette(c));
                    shell::breadcrumbs(ui, c, &self.file_trail(), ink);
                    if buffer.dirty {
                        ui.add_space(4.);
                        ui.colored_label(crate::theme::palette(c).warning, &s.dirty_marker);
                    }
                }
            });
        });
        self.bar_clicks(ui.ctx(), chosen, recipe, show_problems, open_chat);
    }
}
