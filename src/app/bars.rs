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
        let bottom = if style.blocks() {
            let mut height = ui::shell::toolbar_height(c);
            if self.menu_hover && shell::blocks::is_narrow(ctx.content_rect().width(), c) {
                height += style.row_height(c) + 4.;
            }
            height
        } else if style.has_shell() {
            -1.
        } else if self.menu_hover || self.menu_open {
            36. + c.padding
        } else {
            7.
        };
        self.menu_hover =
            mode == "hover" && ctx.input(|i| i.pointer.hover_pos().is_some_and(|p| p.y <= bottom));
        self.menu_open
            || (style.has_shell() && self.menu_expanded)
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
            && !ui::styles::active(&self.config).has_shell()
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
            Some(ToolAction::Open(dialog)) => {
                self.collaboration
                    .name
                    .clone_from(&self.config.display_name);
                self.invite_visible = false;
                self.collaboration.dialog = Some(dialog);
                self.collaboration.error = None;
            }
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
        let terminal = ui::styles::active(&self.config).terminal_labels();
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

    /// How far down the text the cursor is, as Vim says it.
    fn place(&self) -> String {
        let buffer = self.active();
        let (line, last) = (buffer.line(), buffer.rope().len_lines().saturating_sub(1));
        match line {
            0 => tr("Top").into(),
            _ if line >= last => tr("Bottom").into(),
            _ => format!("{}%", line * 100 / last),
        }
    }

    /// One line of words, as in a terminal: the mode and the file on the left, the state
    /// and where the cursor is on the right. From the right to the left, what does not
    /// fit is left out; the mode and the place always fit. Says whether the recipes are
    /// open.
    pub(super) fn statusline(&mut self, ui: &mut Ui) -> bool {
        use ui::widgets::word;
        let c = &self.config;
        let s = &self.strings;
        let p = crate::theme::palette(c);
        let style = ui::styles::active(c);
        let buffer = self.active();
        let is_vim = c.editor_mode == "vim";
        let is_document = buffer.kind == BufferKind::Document;
        let mode = self.mode_name();
        let (mut chosen, mut recipe, mut is_open) = (None, None, false);
        let (mut show_problems, mut open_chat) = (false, false);
        let cell = c.ui_font_size * 0.62;
        let least = cell * (mode.chars().count() as f32 + 6.);
        let fits = |ui: &Ui, letters: usize| ui.available_width() >= least + cell * letters as f32;
        ui.spacing_mut().item_spacing.x = 0.;
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let line = message(&s.position, "line", &(buffer.line() + 1).to_string());
            let position = message(&line, "column", &(buffer.column() + 1).to_string());
            if fits(ui, 20) {
                word(ui, c, &self.place(), p.soft);
            }
            word(ui, c, &position, p.fg);
            if is_document && fits(ui, 40) {
                let is_running = self.build.is_some();
                let format = self.format();
                (chosen, recipe, is_open) =
                    ui::status_bar::actions(ui, s, c, &self.bindings, is_running, format);
                let work = tr(if self.is_fast() { "fast" } else { "source" });
                let toggle = Action::TogglePreview;
                if toggle.fits(format) && word(ui, c, work, p.soft).clicked() {
                    chosen = Some(toggle);
                }
            }
            if is_document && !self.issues.is_empty() && fits(ui, 30) {
                let warnings = self.issues.iter().filter(|issue| issue.warning).count();
                let errors = self.issues.len() - warnings;
                for (count, letter, color) in [(warnings, 'W', p.warning), (errors, 'E', p.error)] {
                    if count == 0 {
                        continue;
                    }
                    let badge = word(ui, c, &format!("{letter}{count}"), color);
                    show_problems |= badge
                        .on_hover_ui(|ui| {
                            for issue in self.issues.iter().take(8) {
                                let at = format!("{}:{}", issue.line, issue.column);
                                ui.label(format!(
                                    "{at} {}",
                                    crate::i18n::tr_message(&issue.message)
                                ));
                            }
                        })
                        .clicked();
                }
            }
            if c.git_mode == config::GitMode::Advanced
                && let Some(badge) = self.git.as_ref().and_then(|git| git.badge(s))
                && fits(ui, 24 + badge.chars().count())
                && word(ui, c, &badge, p.soft)
                    .on_hover_text(&s.git_title)
                    .clicked()
            {
                chosen = Some(Action::Git);
            }
            let news = self.collaboration.unread() + self.session_chat.unread_news;
            open_chat = ui::status_bar::collaborators(ui, self.collaboration.count(), news, c);
            if is_vim && let Some(command) = self.vim.pending_command() {
                let color = c.vim_showcmd_color.map_or(p.soft, |[r, g, b, a]| {
                    egui::Color32::from_rgba_unmultiplied(r, g, b, a)
                });
                word(ui, c, command, color);
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                // What is on the left has the room that the right left, and is cut in it.
                ui.set_clip_rect(ui.clip_rect().intersect(ui.max_rect()));
                if style.mode_block(ui, c, &mode).clicked() {
                    chosen = Some(Action::SetVim(!is_vim));
                }
                if is_vim && self.vim.mode == VimMode::Command {
                    let prompt = if self.vim.searching {
                        &s.search_prompt
                    } else {
                        &s.command_prompt
                    };
                    let text = format!(" {prompt}{}", self.vim.command);
                    ui.add(egui::Label::new(RichText::new(text).monospace()).truncate());
                    return;
                }
                if self.active > 0
                    && !c.enable_editor_tabs
                    && word(ui, c, tr("back"), p.accent)
                        .on_hover_text(&s.back_to_document)
                        .clicked()
                {
                    chosen = Some(Action::BackToTex);
                }
                ui.add_space(cell);
                let mut file = self.file_trail().join("/");
                if buffer.dirty {
                    file += " [+]";
                }
                let file = RichText::new(file).monospace().color(p.fg);
                ui.add(egui::Label::new(file).truncate().selectable(false));
                if let Some(status) = &self.build_status {
                    ui.add_space(2. * cell);
                    ui::status_bar::build_label(ui, &crate::privacy::message(status));
                }
            });
        });
        self.bar_clicks(ui.ctx(), chosen, recipe, show_problems, open_chat);
        is_open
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
