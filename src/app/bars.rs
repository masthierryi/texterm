//! O menu, a linha de estado e a moldura da janela no estilo TUI.
//!
//! Ideia central: a mesma informação da barra gráfica (`shell.rs`), em texto e em uma
//! linha. O que não cabe some pela ordem de importância, e o modo nunca some. Entra: o
//! estado. Sai: ações.
use super::*;

impl Texterm {
    /// Se o menu aparece agora: sempre, enquanto aberto ou sob o ponteiro.
    pub(super) fn menu_visible(&mut self, ctx: &Context) -> bool {
        if ui::styles::active(&self.config).has_shell() {
            let mode = ui::styles::menu_mode(&self.config);
            let style = ui::styles::active(&self.config);
            let height = ui::shell::toolbar_height(&self.config);
            let narrow = ctx.content_rect().width() < ui::styles::graphic::unit(&self.config, 970.);
            let extra = if self.menu_hover && narrow {
                style.row_height(&self.config) + 4.
            } else {
                0.
            };
            self.menu_hover = style.blocks()
                && mode == "hover"
                && ctx.input(|i| i.pointer.hover_pos().is_some_and(|p| p.y <= height + extra));
            return self.menu_open || self.menu_expanded || mode == "always" || self.menu_hover;
        }
        let pointer = ctx.input(|input| input.pointer.hover_pos());
        self.menu_hover = self.config.menu_bar_mode == "hover"
            && pointer.is_some_and(|p| {
                p.y <= if self.menu_hover || self.menu_open {
                    36. + self.config.padding
                } else {
                    7.
                }
            });
        self.menu_open || self.config.menu_bar_mode == "always" || self.menu_hover
    }

    /// Diz como trazer de volta o menu escondido.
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

    /// O lualine diz `NORMAL` e `12:4`; os editores com menus dizem `Vim: Normal` e `Ln
    /// 12, Col 4`.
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

    pub(super) fn statusline(&mut self, ui: &mut Ui) -> bool {
        let mut dropup_open = false;
        let buffer = self.active();
        let vim = self.config.editor_mode == "vim";
        let style = ui::styles::active(&self.config);
        let terminal = style.terminal_labels();
        let modes = self.mode_name();
        let workflow = if self.is_fast() {
            "FAST"
        } else {
            tr("COMPILER")
        };
        let workflow = if terminal {
            format!("[{workflow}]")
        } else {
            workflow.into()
        };
        let palette = crate::theme::palette(&self.config);
        let open_chat = std::cell::Cell::new(false);
        let badges = |ui: &mut Ui| {
            let mut action = None;
            let news = self.collaboration.unread() + self.session_chat.unread_news;
            let people = self.collaboration.count();
            if ui::status_bar::collaborators(ui, people, news, &self.config) {
                open_chat.set(true);
            }
            let measure = |text: &str| {
                ui.painter()
                    .layout_no_wrap(
                        text.to_owned(),
                        FontId::monospace(self.config.ui_font_size),
                        palette.fg,
                    )
                    .size()
                    .x
            };
            let full =
                measure(&modes.to_uppercase()) + measure(&workflow) + 24. + 3. * style.status_gap();
            if !terminal || ui.available_width() >= full {
                if style.mode_block(ui, &self.config, &modes).clicked() {
                    action = Some(Action::SetVim(!vim));
                }
                style.status_divider(ui, palette);
            }
            if style.badge(ui, &self.config, &workflow).clicked() {
                action = Some(Action::TogglePreview);
            }
            style.status_divider(ui, palette);
            action
        };
        let filename = buffer
            .path
            .as_ref()
            .and_then(|path| path.file_name())
            .map(|name| name.to_string_lossy())
            .unwrap_or_else(|| self.strings.untitled.as_str().into());
        let position = message(
            &message(
                if terminal {
                    &self.strings.position
                } else {
                    &self.strings.status_position
                },
                "line",
                &(buffer.line() + 1).to_string(),
            ),
            "column",
            &(buffer.column() + 1).to_string(),
        );
        let mut go_back = false;
        let mut problems = false;
        let mut recipe = None;
        let mut chosen = None;
        ui.spacing_mut().item_spacing.x = style.status_gap();
        let reserve = if terminal {
            let font = FontId::monospace(self.config.ui_font_size);
            ui.painter()
                .layout_no_wrap(format!("{workflow}  {position}"), font, palette.fg)
                .size()
                .x
                + 6. * style.status_gap()
                + 4.
        } else {
            0.
        };
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if self.active > 0 && !self.config.enable_editor_tabs {
                go_back = ui::widgets::tool_text(ui, &self.config, &self.strings.back_to_document)
                    .clicked();
            }
            if self.config.editor_mode == "vim" && self.vim.mode == VimMode::Command {
                let prompt = if self.vim.searching {
                    &self.strings.search_prompt
                } else {
                    &self.strings.command_prompt
                };
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    chosen = badges(ui).or(chosen);
                    ui.add(
                        egui::Label::new(
                            RichText::new(format!("{prompt}{}", self.vim.command)).monospace(),
                        )
                        .truncate(),
                    );
                });
                return;
            }
            if buffer.kind == BufferKind::Document
                && (!terminal || ui.available_width() >= reserve + 9. * self.config.ui_font_size)
            {
                (chosen, recipe, dropup_open) = ui::status_bar::actions(
                    ui,
                    &self.strings,
                    &self.shown_config(),
                    &self.bindings,
                    self.build.is_some(),
                    self.format(),
                );
                let warnings = self.issues.iter().filter(|d| d.warning).count();
                if !terminal || ui.available_width() >= reserve + 8. * self.config.ui_font_size {
                    problems = ui::widgets::diagnostics(
                        ui,
                        &self.config,
                        &self.strings,
                        self.issues.len() - warnings,
                        warnings,
                    )
                    .on_hover_ui(|ui| {
                        ui.label(&self.strings.problems);
                        for issue in self.issues.iter().take(8) {
                            ui.label(format!("{}:{} {}", issue.line, issue.column, issue.message));
                        }
                    })
                    .clicked();
                }
            }
            if buffer.kind == BufferKind::Document {
                style.status_divider(ui, palette);
            }
            if self.config.git_mode == config::GitMode::Advanced
                && let Some(badge) = self.git.as_ref().and_then(|git| git.badge(&self.strings))
                && (!terminal
                    || ui.available_width()
                        >= reserve + ui::widgets::tool_width(ui, &self.config, &badge))
                && style
                    .badge(ui, &self.config, &badge)
                    .on_hover_text(&self.strings.git_title)
                    .clicked()
            {
                chosen = Some(Action::Git);
            }
            style.status_divider(ui, palette);
            if terminal {
                ui.add(
                    egui::Label::new(
                        RichText::new(position).font(FontId::monospace(self.config.ui_font_size)),
                    )
                    .extend(),
                );
                ui.add_space(6.);
            } else {
                ui.label(RichText::new(position));
            }
            if vim && let Some(command) = self.vim.pending_command() {
                let color = self.config.vim_showcmd_color.map_or_else(
                    || crate::theme::palette(&self.config).fg.gamma_multiply(0.55),
                    |[r, g, b, a]| egui::Color32::from_rgba_unmultiplied(r, g, b, a),
                );
                ui.label(
                    RichText::new(command)
                        .font(ui::help_modals::key_font(self.config.ui_font_size))
                        .color(color),
                );
            }
            if buffer.dirty {
                ui.colored_label(
                    crate::theme::palette(&self.config).accent,
                    &self.strings.dirty_marker,
                );
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                // Os itens da esquerda só têm o espaço que os da direita deixaram e são
                // cortados nele, e nunca passam por cima de `Ln X, Col Y`.
                ui.set_clip_rect(ui.clip_rect().intersect(ui.max_rect()));
                chosen = badges(ui).or(chosen);
                if !self.config.enable_editor_tabs {
                    ui.add(egui::Label::new(filename).truncate().selectable(false));
                }
                if let Some(status) = &self.build_status {
                    ui::status_bar::build_label(ui, status);
                }
            });
        });
        if let Some(action) = chosen {
            self.toolbar_action(action, ui.ctx());
        }
        if let Some(way) = recipe {
            self.build_as(ui.ctx(), way);
        }
        if problems {
            self.show_problems(ui.ctx());
        }
        if go_back {
            self.action(Action::BackToTex, ui.ctx());
        }
        if open_chat.get() {
            self.session_chat.open = !self.session_chat.open;
            self.session_chat.focus = self.session_chat.open;
        }
        dropup_open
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
