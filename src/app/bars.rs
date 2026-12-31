//! The menu, the status line and the frame of the window in the TUI style.
//!
//! The idea: the same information as the graphical bar (`shell.rs`), in text and in one
//! line. What does not fit disappears by order of importance, and the mode never
//! disappears. In: the state. Out: actions.
use super::*;

impl Texterm {
    /// Whether the menu appears now: always, while open or under the pointer.
    pub(super) fn menu_visible(&mut self, ctx: &Context) -> bool {
        let c = &self.config;
        let style = ui::styles::active(c);
        let mode = ui::styles::menu_mode(c);
        let is_terminal = style.is_terminal();
        let place = &style.skin().look().place;
        let bottom = if !is_terminal && place.menu == ui::styles::Menu::Shown {
            let mut height = ui::shell::toolbar_height(c);
            if self.menu_hover && self.menu_below {
                height += style.row_height(c) + 4.;
            }
            height
        } else if !is_terminal {
            -1.
        } else if self.menu_hover || self.menu_open {
            36. + c.padding
        } else {
            7.
        };
        self.menu_hover =
            mode == "hover" && ctx.input(|i| i.pointer.hover_pos().is_some_and(|p| p.y <= bottom));
        self.menu_open
            || (!is_terminal && self.menu_expanded)
            || mode == "always"
            || self.menu_hover
    }

    /// Says how to bring the hidden menu back.
    pub(super) fn menu_hint(&mut self, ctx: &Context, show_menu: bool) {
        if let Some(end) = self.menu_tip_until {
            let remaining = end - ctx.input(|i| i.time);
            if show_menu || remaining <= 0. {
                self.menu_tip_until = None;
            } else {
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(remaining));
            }
        }
        if !show_menu
            && ui::styles::active(&self.config).is_terminal()
            && !self.home.is_some()
            && (self.config.show_menu_hint || self.menu_tip_until.is_some())
            && ui::menu_bar::hint(
                ctx,
                &self.strings,
                self.bindings.chord(Action::ToggleMenu),
                &self.config,
            )
        {
            self.menu_tip_until = None;
            if self.config.show_menu_hint {
                let mut c = self.config.clone();
                c.show_menu_hint = false;
                self.persist(c, ctx);
            }
        }
    }

    pub(super) fn menu(&mut self, ui: &mut Ui) {
        let access = self.git_access();
        let config = self.shown_config();
        let (open, chosen, session) = ui::menu_bar::show(
            ui,
            &self.strings,
            &config,
            &self.bindings,
            self.git.as_ref().and_then(|git| git.sync_reason(&access)),
            self.build.is_some(),
            self.show_pdf,
            (
                self.buffers[0].path.as_ref().is_some_and(|p| {
                    crate::project::compiles(p)
                        && self
                            .project
                            .project_root
                            .as_ref()
                            .is_some_and(|root| p.starts_with(root))
                }),
                self.project.manual_main_tex.is_some(),
            ),
            &self.collaboration,
            self.format(),
        );
        use ui::menu_bar::ToolAction;
        match session {
            Some(ToolAction::CollaborationSettings) => self.collaboration_settings(),
            Some(ToolAction::Open(dialog)) => self.join_session(dialog),
            Some(ToolAction::Sync) => {
                self.action(Action::Git, ui.ctx());
                if let Some(git) = &mut self.git {
                    git.open(true);
                }
            }
            Some(ToolAction::CopyInvite) => {
                if let Some(link) = self.collaboration.invite() {
                    ui.ctx().copy_text(link.to_owned());
                }
            }
            Some(tool @ (ToolAction::Completion | ToolAction::Context)) => {
                let mut config = self.config.clone();
                if matches!(tool, ToolAction::Completion) {
                    config.ghost_text_enabled = !config.ghost_text_enabled;
                } else {
                    config.ai_include_active_context = !config.ai_include_active_context;
                }
                self.persist(config, ui.ctx());
            }
            Some(ToolAction::Chat) => {
                self.session_chat.open = true;
                self.session_chat.focus = true;
            }
            Some(ToolAction::Recent(folder)) => {
                self.menu_expanded = false;
                self.open_project(folder, ui.ctx());
            }
            Some(ToolAction::Stop) => self.collaboration.request_end(),
            Some(ToolAction::Exit) => self.request(Pending::ExitSession, ui.ctx()),
            None => {}
        }
        self.menu_open = open;
        if let Some(action) = chosen {
            self.menu_expanded = false;
            let dialog = matches!(
                action,
                Action::Save | Action::Compile | Action::DraftRun | Action::CleanAuxRebuild
            ) && self.active().path.is_none();
            self.toolbar_action(action, ui.ctx());
            if dialog
                || self.notices.is_some()
                || self.pending.is_some()
                || self.settings.is_some()
                || self.info.is_some()
            {
                egui::Popup::close_all(ui.ctx());
                self.menu_open = false;
            }
            self.focus_editor = !self.menu_open && action != Action::Ai;
        }
    }

    /// lualine says `NORMAL` and `12:4`; editors with menus say `Vim: Normal` and `Ln 12,
    /// Col 4`.
    pub(super) fn mode_name(&self) -> String {
        let vim = self.config.editor_mode == "vim";
        let terminal = ui::styles::active(&self.config).is_terminal();
        let strings = &self.strings;
        if terminal {
            if vim {
                match self.vim.mode {
                    VimMode::Normal => &strings.mode_normal,
                    VimMode::Insert => &strings.mode_insert,
                    VimMode::Visual => &strings.mode_visual,
                    VimMode::Replace => &strings.mode_replace,
                    VimMode::Command => &strings.mode_command,
                }
            } else if self.standard.overwrite {
                &strings.mode_replace
            } else {
                &strings.mode_standard
            }
            .clone()
        } else if vim {
            let mode = match self.vim.mode {
                VimMode::Normal => &strings.status_normal,
                VimMode::Insert => &strings.status_insert,
                VimMode::Visual => &strings.status_visual,
                VimMode::Replace => &strings.status_replace,
                VimMode::Command => &strings.status_command,
            };
            message(&strings.status_vim, "mode", mode)
        } else if self.standard.overwrite {
            format!(
                "{} \u{2022} {}",
                strings.status_standard, strings.status_replace
            )
        } else {
            strings.status_standard.clone()
        }
    }

    pub(super) fn show_problems(&mut self, ctx: &Context) {
        if self.config.show_problems_panel && self.compiler_tab {
            self.compiler_tab = false;
        } else {
            self.action(Action::Problems, ctx);
        }
    }

    /// One line of words and symbols, as in a terminal: the mode, the two ways of seeing
    /// the text and the file on the left, the state and where the cursor is on the right.
    /// What does not fit leaves in the order of `sizes`, from its end. Says whether the
    /// recipes are open.
    pub(super) fn statusline(&mut self, ui: &mut Ui) -> bool {
        use ui::widgets::{word, word_width};
        let c = &self.config;
        let s = &self.strings;
        let p = crate::theme::palette(c);
        let style = ui::styles::active(c);
        let buffer = self.active();
        let is_vim = c.editor_mode == "vim";
        let is_document = buffer.kind == BufferKind::Document;
        let is_fast = self.is_fast();
        let mode = self.mode_name();
        let format = self.format();
        let cell = c.ui_font_size * 0.62;
        let (mut chosen, mut recipe, mut is_open) = (None, None, false);
        let (mut show_problems, mut open_chat) = (false, false);

        let line = message(&s.position, "line", &(buffer.line() + 1).to_string());
        let position = message(&line, "column", &(buffer.column() + 1).to_string());
        let warnings = self.issues.iter().filter(|issue| issue.warning).count();
        let errors = self.issues.len() - warnings;
        let counts = [(warnings, 'W', p.warning), (errors, 'E', p.error)];
        let counts =
            counts.map(|(count, letter, color)| (format!("{letter}{count}"), count, color));
        let status = self.build_status.as_deref().map(crate::privacy::message);
        let ways = [("Source", false), ("Fast", true)];
        let ways = ways.map(|(name, fast)| (tr(name).to_uppercase(), fast));
        let has_ways = is_document && Action::TogglePreview.fits(format);
        let is_command = is_vim && self.vim.mode == VimMode::Command;
        let badge = self.git.as_ref().and_then(|git| git.badge(s));
        let badge = badge.filter(|_| c.git_mode == config::GitMode::Advanced);

        let wide = |text: &str| word_width(ui, c, text);
        let when = |is_there: bool, width: f32| if is_there { width } else { 0. };
        let run = if is_fast {
            wide("<*>")
        } else {
            wide("|>") + wide("^")
        };
        let sizes = [
            when(is_document, run),
            when(has_ways, ways.iter().map(|(name, _)| wide(name)).sum()),
            wide(&mode) + cell,
            wide(&position),
            when(is_document && !is_fast, wide(">>")),
            when(
                is_document,
                counts
                    .iter()
                    .map(|(text, count, _)| when(*count > 0, wide(text)))
                    .sum(),
            ),
            // What it says may be long, and is cut.
            status
                .as_deref()
                .map_or(0., |text| wide(text).min(24. * cell) + 2. * cell),
            14. * cell,
            when(is_document && !is_fast, wide("[p]")),
            badge.as_deref().map_or(0., wide),
            when(self.collaboration.count().is_some(), 14. * cell),
        ];
        let kept = ui::status_bar::fitting(ui.available_width(), &sizes);
        let [
            has_run,
            has_ways,
            has_mode,
            has_position,
            has_draft,
            has_issues,
            has_log,
        ] = std::array::from_fn(|i| i < kept && sizes[i] > 0.);
        let [has_path, has_pdf, has_badge, has_people] =
            std::array::from_fn(|i| i + 7 < kept && sizes[i + 7] > 0.);

        ui.spacing_mut().item_spacing.x = 0.;
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if has_position {
                word(ui, c, &position, p.fg);
            }
            if has_run {
                let is_running = self.build.is_some();
                let extras = [has_draft, has_pdf];
                let keys = &self.bindings;
                (chosen, recipe, is_open) =
                    ui::status_bar::actions(ui, s, c, keys, is_running, format, extras);
            }
            for (text, _, color) in counts
                .iter()
                .filter(|(_, count, _)| has_issues && *count > 0)
            {
                show_problems |= word(ui, c, text, *color)
                    .on_hover_ui(|ui| {
                        for issue in self.issues.iter().take(8) {
                            let at = format!("{}:{}", issue.line, issue.column);
                            ui.label(format!("{at} {}", crate::i18n::tr_message(&issue.message)));
                        }
                    })
                    .clicked();
            }
            if has_badge
                && let Some(badge) = &badge
                && word(ui, c, badge, p.soft)
                    .on_hover_text(&s.git_title)
                    .clicked()
            {
                chosen = Some(Action::Git);
            }
            if has_people {
                let news = self.collaboration.unread() + self.session_chat.unread_news;
                open_chat = ui::status_bar::collaborators(ui, self.collaboration.count(), news, c);
            }
            if is_vim && let Some(command) = self.vim.pending_command() {
                let color = c.vim_showcmd_color.map_or(p.soft, |[r, g, b, a]| {
                    egui::Color32::from_rgba_unmultiplied(r, g, b, a)
                });
                word(ui, c, command, color);
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                // What is on the left has the room that the right left, and is cut in it.
                ui.set_clip_rect(ui.clip_rect().intersect(ui.max_rect()));
                if has_mode && style.mode_block(ui, c, &mode).clicked() {
                    chosen = Some(Action::SetVim(!is_vim));
                }
                if is_command {
                    let prompt = if self.vim.searching {
                        &s.search_prompt
                    } else {
                        &s.command_prompt
                    };
                    let text = format!(" {prompt}{}", self.vim.command);
                    ui.add(egui::Label::new(RichText::new(text).monospace()).truncate());
                    return;
                }
                for (name, fast) in ways.iter().filter(|_| has_ways) {
                    let is_on = *fast == is_fast;
                    let back = ui.painter().add(egui::Shape::Noop);
                    let button = word(ui, c, name, if is_on { p.accent } else { p.soft });
                    if is_on {
                        let fill = p.accent.gamma_multiply(0.14);
                        let shape = egui::Shape::rect_filled(button.rect, 0., fill);
                        ui.painter().set(back, shape);
                    }
                    let tip = self.tip(Action::TogglePreview, name);
                    if button.on_hover_text(tip).clicked() && !is_on {
                        chosen = Some(Action::TogglePreview);
                    }
                }
                if self.active > 0
                    && !c.enable_editor_tabs
                    && word(ui, c, tr("back"), p.accent)
                        .on_hover_text(&s.back_to_document)
                        .clicked()
                {
                    chosen = Some(Action::BackToTex);
                }
                if has_path {
                    ui.add_space(cell);
                    let mut file = self.file_trail().join("/");
                    if buffer.dirty {
                        file += " [+]";
                    }
                    let file = RichText::new(file).monospace().color(p.fg);
                    let label = egui::Label::new(file).truncate().selectable(false);
                    let room = ui.available_width() - sizes[6];
                    let size = vec2(room.max(0.), ui.available_height());
                    let line = Layout::left_to_right(Align::Center);
                    ui.allocate_ui_with_layout(size, line, |ui| ui.add(label));
                }
                if has_log && let Some(status) = &status {
                    ui.add_space(2. * cell);
                    ui::status_bar::build_label(ui, status);
                }
            });
        });
        self.bar_clicks(ui.ctx(), chosen, recipe, show_problems, open_chat);
        is_open
    }

    /// The menu of the terminal: the symbol of the program, the names and, in the middle,
    /// what the graphical styles have in the bar of icons.
    pub(super) fn terminal_menu(&mut self, ui: &mut Ui) {
        const LOGO: &str = "[∫_]";
        let c = self.config.clone();
        let p = crate::theme::palette(&c);
        let bar = ui.max_rect();
        let end = bar.right() - ui::window_controls::room(&c, "right");
        let menus = ui::menu_bar::width(ui, &self.strings);
        let logo = ui::widgets::word_width(ui, &c, LOGO);
        let has_logo = menus + logo <= end - bar.left();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.;
            if has_logo {
                let button = ui::status_bar::symbol(ui, &c, LOGO, tr("Main menu"), p.accent);
                if button.on_hover_text(tr("Main menu")).clicked() {
                    ui::menu_bar::open_first(ui.ctx());
                }
            }
            self.menu(ui);
        });
        let left = bar.left() + menus + if has_logo { logo } else { 0. } + c.ui_font_size;
        let format = self.format();
        let is_document = self.active().kind == BufferKind::Document;
        let tools = [
            ("[/]", "Search", Action::Quick),
            ("[=]", "Equation", Action::Tool(keymap::Tool::Equation)),
            ("[#]", "Table", Action::Tool(keymap::Tool::Table)),
            ("[@]", "References", Action::Tool(keymap::Tool::References)),
        ];
        let is_there =
            |action: Action| action == Action::Quick || is_document && action.is_awake(c.modules);
        let tools = tools.into_iter().filter(|(.., action)| is_there(*action));
        let short = tools
            .clone()
            .map(|(mark, name, action)| (mark.to_owned(), name, action));
        let long = tools.map(|(mark, name, action)| {
            (format!("{mark} {}", tr(name).to_lowercase()), name, action)
        });
        // With the names, only with the symbols, or nothing.
        for tools in [long.collect::<Vec<_>>(), short.collect()] {
            let widths = tools
                .iter()
                .map(|(text, ..)| ui::widgets::word_width(ui, &c, text));
            let width: f32 = widths.sum();
            if width > end - left {
                continue;
            }
            let x = (bar.center().x - width / 2.).clamp(left, end - width);
            let place = Rect::from_min_size(pos2(x, bar.top()), vec2(width, bar.height()));
            let line = Layout::left_to_right(Align::Center);
            let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(place).layout(line));
            ui.spacing_mut().item_spacing.x = 0.;
            for (text, name, action) in tools {
                let button = ui.add_enabled_ui(action.fits(format), |ui| {
                    ui::status_bar::symbol(ui, &c, &text, tr(name), p.soft)
                });
                let button = button.inner.on_disabled_hover_text(action.misfit(format));
                if button.on_hover_text(self.tip(action, name)).clicked() {
                    self.toolbar_action(action, ui.ctx());
                }
            }
            return;
        }
    }

    /// What the buttons of the bar below do, the same in every style.
    pub(super) fn bar_clicks(
        &mut self,
        ctx: &Context,
        chosen: Option<Action>,
        recipe: Option<ui::status_bar::Way>,
        show_problems: bool,
        open_chat: bool,
    ) {
        if let Some(action) = chosen {
            self.toolbar_action(action, ctx);
        }
        if let Some(way) = recipe {
            self.build_as(ctx, way);
        }
        if show_problems {
            self.show_problems(ctx);
        }
        if open_chat {
            self.session_chat.open = !self.session_chat.open;
            self.session_chat.focus = self.session_chat.open;
        }
    }

    pub(super) fn chrome(&self, ui: &Ui) {
        let ctx = ui.ctx();
        let rect = ctx.viewport_rect();
        ui::window_controls::show(ui, &self.seen_config(), &self.strings);
        let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) else {
            return;
        };
        if let Some((_, icon)) = resize_zone(rect, pos) {
            ctx.set_cursor_icon(icon);
        }
    }
}
