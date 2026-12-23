//! Applying, saving and reloading settings.
use super::*;

impl Texterm {
    pub(super) fn set_config(&mut self, mut config: Config, ctx: &Context) {
        if config.always_on_top != self.config.always_on_top {
            apply_window_level(ctx, config.always_on_top);
        }
        if (config.window_backdrop, config.window_opacity, &config.theme)
            != (
                self.config.window_backdrop,
                self.config.window_opacity,
                &self.config.theme,
            )
        {
            ui::styles::backdrop::apply(&config);
        }
        if (config.spell_check, &config.spell_languages)
            != (self.config.spell_check, &self.config.spell_languages)
        {
            self.spelling.reload();
        }
        if config.language != self.config.language {
            self.fast_preview = Default::default();
            self.analyzer = Default::default();
            self.live = Default::default();
            self.strings = Strings::load(&config.language);
            self.strings.activate();
            ctx.send_viewport_cmd(ViewportCommand::Title(self.strings.app_title.clone()));
        }
        if config.editor_font_family != self.config.editor_font_family
            || config.interface_font != self.config.interface_font
            || config.ui_style != self.config.ui_style
        {
            self.next_fonts = Some(crate::ui::fonts::load(ctx, &config));
        }
        if config.editor_mode != self.config.editor_mode {
            self.vim.reset();
            self.buffers[self.active].selection = None;
            self.focus_editor = true;
        }
        config.inline_preview &= self.loaded.fast;
        if !config.modules().git && self.info == Some(Action::Git) {
            self.info = None;
        }
        if config.inline_preview && !self.config.inline_preview {
            self.show_pdf = false;
            self.focus_editor = true;
        }
        if config.editor_mode != "vim" {
            config.editor_mode = "standard".into();
        }
        if self.config.editor_mode != config.editor_mode
            || self.config.snippets_enabled && !config.snippets_enabled
        {
            self.completion = None;
            self.tabstops = None;
            self.buffers[self.active].snippet_session = Default::default();
        }
        if config.precompile_preamble != self.config.precompile_preamble {
            runner::clear_rejected();
        }
        if !config.auto_compile_on_save {
            self.queued_compile = None;
        }
        if let Some(copilot) = &mut self.copilot {
            copilot.dismiss();
        }
        if let Some(chat) = &mut self.chat {
            if self.config.ai_base_url != config.ai_base_url
                || self.config.ai_api_key != config.ai_api_key
            {
                chat.models = Default::default();
            }
            if self.config.ai_model != config.ai_model
                || self.config.ai_base_url != config.ai_base_url
            {
                chat.set_model(&config.ai_model, &self.strings);
            }
        }
        self.config = config;
        ctx.request_repaint();
    }

    pub(super) fn persist(&mut self, mut config: Config, ctx: &Context) {
        if let Err(error) = ui::styles::commit(&mut config) {
            self.report(&self.strings.save_error.clone(), &error.to_string());
        }
        let mut global = config.clone();
        if config.remember_project_state {
            self.project.global(&mut global);
        }
        match global.save() {
            Ok(()) => {
                if let Some(watch) = &mut self.watch {
                    watch.acknowledge_save();
                }
                self.set_config(config, ctx);
            }
            Err(error) => self.report(&self.strings.save_error.clone(), &error.to_string()),
        }
    }

    pub(super) fn reload(&mut self, ctx: &Context) {
        if self
            .recipe_watch
            .as_ref()
            .is_some_and(|watch| watch.changed())
        {
            let path = config::recipes_path();
            match fs::read_to_string(&path)
                .and_then(|text| Ok((config::parse_recipes(&text)?, text)))
            {
                Ok((recipes, text)) => {
                    self.config.install_recipes(recipes.clone());
                    if let Some(draft) = &mut self.settings {
                        draft.install_recipes(recipes);
                    }
                    if let Some(buffer) = self
                        .buffers
                        .iter_mut()
                        .find(|b| b.kind == BufferKind::Recipes)
                    {
                        buffer.reload_external(&text);
                    }
                }
                Err(e) => {
                    self.notices = Some(message(
                        &self.strings.recipes_error,
                        "error",
                        &e.to_string(),
                    ))
                }
            }
        }
        if self.theme_watch.as_ref().is_some_and(|w| w.changed()) {
            match crate::theme::reload() {
                Ok(text) => {
                    if let Some(b) = self
                        .buffers
                        .iter_mut()
                        .find(|b| b.kind == BufferKind::Themes)
                    {
                        b.reload_external(&text);
                    }
                }
                Err(e) => {
                    self.notices =
                        Some(message(&self.strings.themes_error, "error", &e.to_string()))
                }
            }
        }
        if let Some(due) = self.zoom_due {
            if std::time::Instant::now() >= due {
                self.zoom_due = None;
                self.persist(self.config.clone(), ctx);
            } else {
                ctx.request_repaint_after(due.saturating_duration_since(std::time::Instant::now()));
            }
        }
        if self.key_watch.as_ref().is_some_and(|w| w.changed())
            && let Ok(text) = fs::read_to_string(keybinds::path())
        {
            match Bindings::parse(&text) {
                Ok(bindings) => {
                    self.bindings = bindings;
                    if let Some(b) = self
                        .buffers
                        .iter_mut()
                        .find(|b| b.kind == BufferKind::Keybinds)
                    {
                        b.reload_external(&text);
                    }
                }
                Err(e) => {
                    self.notices = Some(message(&self.strings.keys_error, "error", &e.to_string()))
                }
            }
        }
        if let Some(change) = self.watch.as_mut().and_then(ConfigWatch::poll) {
            match change {
                Ok(mut config) => {
                    config.install_recipes(self.config.recipes.clone());
                    ui::styles::load(&mut config, true);
                    self.project.reload_defaults(&mut config, &self.config);
                    self.set_config(config, ctx)
                }
                Err(error) => self.report(&self.strings.config_error.clone(), &error),
            }
        }
    }

    pub(super) fn collaboration_settings(&mut self) {
        self.settings_tab = ui::settings_modal::COLLABORATION_TAB;
        self.settings = Some(self.config.clone());
    }
}
