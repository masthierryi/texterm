mod diffs;
mod jumps;
use crate::snippets::store::SnippetStore as Snippets;
use crate::{
    compiler::runner::{self, Diagnostic},
    keybinds::{self, Bindings},
    project::{Operation, Project},
    ui::{
        self,
        project_tree::{Request, Tree},
        split::{Divider, Drag, Pane},
    },
};
use crate::{keybinds::PdfAction, pdf_viewer::PdfView};
use egui::{
    Align, Context, CursorIcon, Event, FontFamily, FontId, Frame as UiFrame, Id, Key, Layout,
    Margin, PointerButton, Pos2, Rect, ResizeDirection, RichText, Ui, ViewportCommand, pos2,
    text::{CCursor, CCursorRange},
    vec2,
};
use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::mpsc::Receiver,
};

use crate::{
    config::{self, Config, ConfigWatch},
    editor::{
        buffer::{BufferKind, DocumentBuffer},
        highlight,
        keymap::{self, Action, KeyHandler, Outcome, StandardKeyHandler, VimKeyHandler, VimMode},
        snippets::Tabstops,
    },
    i18n::{Strings, message},
};

#[derive(Clone, Copy)]
enum Pending {
    Folder,
    Recovered,
    Join,
    ExitSession,
    Open,
    CloseBuffer,
    Quit,
    Restart,
}
struct PendingSave {
    path: PathBuf,
    rope: ropey::Rope,
    result: Receiver<std::io::Result<crate::files::StagedDocument>>,
}
/// A save stopped because another program changed the file.
struct DiskConflict {
    path: PathBuf,
    overwrite: bool,
}
struct Build {
    steps: ui::status_bar::Steps,
    started: std::time::Instant,
    control: runner::Control,
    automatic: bool,
    path: PathBuf,
    result: Receiver<runner::Progress>,
}

pub struct Texterm {
    invite_visible: bool,
    config: Config,
    loaded: config::Modules,
    pub recovery: Option<crate::recovery::Recovery>,
    strings: Strings,
    watch: Option<ConfigWatch>,
    buffers: Vec<DocumentBuffer>,
    active: usize,
    completion: Option<crate::editor::autocomplete::Completion>,
    analyzer: crate::editor::linter::Analyzer,
    live: crate::compiler::diagnostics::Live,
    find: Option<crate::ui::Find>,
    standard: StandardKeyHandler,
    vim: VimKeyHandler,
    snippets: Snippets,
    image_conflict: Option<crate::editor::clipboard_image::Conflict>,
    disk_conflict: Option<DiskConflict>,
    figure: Option<crate::snippets::engine::Figure>,
    tabstops: Option<Tabstops>,
    notices: Option<String>,
    build_status: Option<String>,
    problems_before_status_hide: Option<bool>,
    queued_compile: Option<(PathBuf, std::time::Instant)>,
    build: Option<Build>,
    revision: Option<crate::sync::build_state::Revision>,
    jumps: jumps::Jumps,
    sync_index: Option<(PathBuf, crate::compiler::synctex::Index)>,
    sync_highlight: Option<(std::ops::Range<usize>, f64)>,
    hints: bool,
    first_launch: bool,
    menu_tip_until: Option<f64>,
    about_logo: egui::TextureHandle,
    help_banner_expanded: bool,
    bindings: Bindings,
    git: Option<crate::integrations::git::Git>,
    copilot: Option<crate::editor::copilot::Copilot>,
    chat: Option<ui::ai_panel::Panel>,
    split_drag: Option<Drag>,
    pdf_bounds: Rect,
    resize_cache: ui::problems_panel::PaneCache,
    resize_until: Option<std::time::Instant>,
    last_viewport: egui::Vec2,
    live_strip: crate::preview::strip::Strip,
    fast_preview: Option<crate::preview::renderer::Preview>,
    layout_cache: highlight::Viewport,
    caret_steady_until: f64,
    last_backdrop: Option<config::WindowBackdrop>,
    editor_rect: Rect,
    zoom_due: Option<std::time::Instant>,
    theme_watch: Option<keybinds::Watch>,
    key_watch: Option<keybinds::Watch>,
    info: Option<Action>,
    project: Project,
    history: crate::history::Sessions,
    version_label: Option<String>,
    versions: Option<ui::history_modal::Timeline>,
    diffs: ui::diff_view::Tabs,
    tree: Tree,
    compiler_tab: bool,
    build_log: String,
    build_summary: String,
    compiler_issues: Vec<Diagnostic>,
    issues: Vec<Diagnostic>,
    autosave: Option<(ropey::Rope, std::time::Instant)>,
    saving: Vec<PendingSave>,
    focus_away: bool,
    show_pdf: bool,
    viewer: ui::tabs::Viewer,
    restore_pdf_focus: bool,
    pdf: Option<PdfView>,
    font: FontFamily,
    ui_font: FontFamily,
    next_fonts: Option<(FontFamily, FontFamily)>,
    settings: Option<Config>,
    settings_models: ui::widgets::Models,
    collaboration: crate::collab::gui::Collaboration,
    settings_tab: usize,
    recipe_watch: Option<keybinds::Watch>,
    secondary_resize: Option<ResizeDrag>,
    resize_commit: Option<(egui::Vec2, std::time::Instant)>,
    menu_hover: bool,
    menu_open: bool,
    pending: Option<Pending>,
    permit_close: bool,
    after_merge: Option<Pending>,
    switch_prompt: Option<Pending>,
    switch_file: Option<PathBuf>,
    after_sync: Option<Pending>,
    sync_after_copy: Option<PathBuf>,
    deferred_saves: Vec<ropey::Rope>,
    quit_notice: Option<std::time::Instant>,
    discard_on_stop: bool,
    recovered_project: Option<crate::collab::isolation::Recovered>,
    focus_editor: bool,
    last_field: Option<Id>,
    selection_drag: Option<(egui::Id, usize, bool)>,
    reveal_cursor: bool,
    scroll_rows: i32,
    native_gesture: Option<ViewportCommand>,
    suppress_pointer_release: bool,
    cheatsheet: Action,
}

impl Texterm {
    pub fn new(
        context: &eframe::CreationContext<'_>,
        mut config: Config,
        strings: Strings,
        config_error: Option<String>,
        first_launch: bool,
    ) -> Self {
        #[cfg(windows)]
        suppress_windows_key_menu(context);
        let ctx = &context.egui_ctx;
        ctx.set_theme(egui::Theme::Dark);
        egui_extras::install_image_loaders(ctx);
        let watch = ConfigWatch::new(ctx.clone());
        let notices = config_error
            .map(|error| message(&strings.config_error, "error", &error))
            .or_else(|| {
                watch
                    .as_ref()
                    .err()
                    .map(|error| message(&strings.watch_error, "error", &error.to_string()))
            });
        apply_window_level(ctx, config.always_on_top);
        if !cfg!(test) {
            ui::styles::refresh();
            // Style options live in styles/<id>.toml; the first start migrates config values.
            ui::styles::load(&mut config, true);
        }
        ui::styles::backdrop::preload(ctx);
        ui::styles::backdrop::attach(context, &config);
        let recipe_watch = keybinds::Watch::file(ctx.clone(), config::recipes_path());
        let notices = notices.or_else(|| {
            recipe_watch
                .as_ref()
                .err()
                .map(|e| message(&strings.watch_error, "error", &e.to_string()))
        });
        let key_watch = keybinds::Watch::new(ctx.clone());
        let notices = notices.or_else(|| {
            key_watch
                .as_ref()
                .err()
                .map(|e| message(&strings.watch_error, "error", &e.to_string()))
        });
        let theme_watch = keybinds::Watch::file(ctx.clone(), crate::theme::path());
        let loaded = ensure_file(&crate::theme::path(), &crate::theme::template())
            .and_then(|_| crate::theme::reload());
        let notices = notices
            .or_else(|| {
                loaded
                    .err()
                    .map(|e| message(&strings.themes_error, "error", &e.to_string()))
            })
            .or_else(|| {
                theme_watch
                    .as_ref()
                    .err()
                    .map(|e| message(&strings.watch_error, "error", &e.to_string()))
            });
        let theme_watch = theme_watch.ok();
        let key_watch = key_watch.ok();
        let keys = fs::read_to_string(keybinds::path()).and_then(|text| Bindings::parse(&text));
        let notices = notices.or_else(|| {
            keys.as_ref()
                .err()
                .map(|e| message(&strings.keys_error, "error", &e.to_string()))
        });
        let bindings = keys.unwrap_or_else(|_| Bindings::parse("").unwrap());
        let (font, ui_font) = crate::fonts::load(ctx, &config);
        config.inline_preview &= config.fast_mode_enabled;
        let hints = config.show_hints_on_startup;
        if hints && !first_launch {
            ui::welcome::set_compact(ctx, true);
        }
        let snippets = if cfg!(test) {
            Ok(Snippets::parse(crate::snippets::store::DEFAULT))
        } else {
            Snippets::open(
                &crate::files::folders::config_dir().join("snippets"),
                ctx.clone(),
            )
        };
        let notices = notices.or_else(|| {
            snippets
                .as_ref()
                .err()
                .map(|err| message(&strings.watch_error, "error", &err.to_string()))
        });
        Self {
            loaded: config.modules(),
            git: config.modules().git.then(Default::default),
            chat: config.ai_enabled.then(Default::default),
            copilot: config.ai_enabled.then(Default::default),
            pdf: config.pdf_viewer_enabled.then(Default::default),
            recovery: None,
            config,
            strings,
            watch: watch.ok(),
            buffers: vec![DocumentBuffer::new(None, BufferKind::Tex, "")],
            active: 0,
            standard: StandardKeyHandler::default(),
            completion: None,
            analyzer: Default::default(),
            live: Default::default(),
            find: None,
            vim: VimKeyHandler::default(),
            snippets: snippets.unwrap_or_else(|_| Snippets::parse(crate::snippets::store::DEFAULT)),
            image_conflict: None,
            disk_conflict: None,
            figure: None,
            tabstops: None,
            notices,
            build_status: None,
            problems_before_status_hide: None,
            queued_compile: None,
            build: None,
            revision: None,
            jumps: Default::default(),
            sync_index: None,
            sync_highlight: None,
            hints,
            first_launch,
            menu_tip_until: None,
            about_logo: ui::help_modals::load_logo(ctx),
            help_banner_expanded: false,
            bindings,
            split_drag: None,
            pdf_bounds: Rect::NOTHING,
            resize_cache: Default::default(),
            resize_until: None,
            last_viewport: egui::Vec2::ZERO,
            live_strip: Default::default(),
            fast_preview: Default::default(),
            layout_cache: Default::default(),
            caret_steady_until: 0.,
            last_backdrop: None,
            editor_rect: Rect::NOTHING,
            zoom_due: None,
            theme_watch,
            key_watch,
            info: None,
            project: Default::default(),
            history: Default::default(),
            version_label: None,
            versions: None,
            diffs: Default::default(),
            tree: Default::default(),
            compiler_tab: false,
            build_log: String::new(),
            build_summary: String::new(),
            compiler_issues: vec![],
            issues: vec![],
            autosave: None,
            saving: vec![],
            focus_away: false,
            show_pdf: false,
            viewer: Default::default(),
            restore_pdf_focus: false,
            font,
            ui_font,
            next_fonts: None,
            settings: None,
            settings_models: Default::default(),
            invite_visible: false,
            collaboration: crate::collab::gui::Collaboration::startup(),
            settings_tab: 0,
            recipe_watch: recipe_watch.ok(),
            secondary_resize: None,
            resize_commit: None,
            menu_hover: false,
            menu_open: false,
            pending: None,
            permit_close: false,
            after_merge: None,
            switch_prompt: None,
            switch_file: None,
            after_sync: None,
            sync_after_copy: None,
            deferred_saves: vec![],
            quit_notice: None,
            discard_on_stop: false,
            recovered_project: None,
            focus_editor: !hints,
            last_field: None,
            selection_drag: None,
            reveal_cursor: false,
            scroll_rows: 0,
            native_gesture: None,
            suppress_pointer_release: false,
            cheatsheet: Action::KeyRef,
        }
    }

    fn restore_buffers(&mut self, buffers: Vec<DocumentBuffer>) {
        // Restored input is untrusted. Never enter either preview renderer
        // before the user has had a chance to inspect and save the source.
        self.config.inline_preview = false;
        self.config.live_preview_strip = false;
        self.fast_preview = None;
        self.layout_cache = Default::default();
        self.buffers = buffers;
        self.hints = false;
        self.switch(0);
    }

    pub fn recovery_error(&mut self, error: io::Error) {
        self.notices = Some(message(
            &self.strings.recovery_error,
            "error",
            &error.to_string(),
        ));
    }

    fn track_edits(&mut self, ctx: &Context) {
        if let Some(recovery) = &mut self.recovery {
            match recovery.update(&self.buffers, false) {
                Ok(Some(wait)) => ctx.request_repaint_after(wait),
                Ok(None) => {}
                Err(error) => self.recovery_error(error),
            }
        }
    }

    fn active(&self) -> &DocumentBuffer {
        &self.buffers[self.active]
    }

    // The document is itself a TextEdit with a custom keymap. All other
    // TextEdits own their input, including fields created by egui controls.
    fn field_focused(&self, ctx: &Context) -> bool {
        !ctx.memory(|m| m.has_focus(self.editor_id())) && ctx.text_edit_focused()
    }

    fn editor_id(&self) -> Id {
        Id::new(("editor", self.active().kind as u8))
    }

    fn set_config(&mut self, mut config: Config, ctx: &Context) {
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
        if config.language != self.config.language {
            self.fast_preview = Default::default();
            self.analyzer = Default::default();
            self.live = Default::default();
            self.strings = Strings::load(&config.language);
            ctx.send_viewport_cmd(ViewportCommand::Title(self.strings.app_title.clone()));
        }
        if config.editor_font_family != self.config.editor_font_family
            || config.interface_font != self.config.interface_font
            || config.ui_style != self.config.ui_style
        {
            self.next_fonts = Some(crate::fonts::load(ctx, &config));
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

    fn persist(&mut self, mut config: Config, ctx: &Context) {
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

    fn reload_sources(&mut self, changed: &std::collections::HashSet<PathBuf>) {
        if !changed.is_empty() {
            self.diffs.recheck();
        }
        for (index, b) in self.buffers.iter_mut().enumerate() {
            if b.kind != BufferKind::Tex || b.shared_id().is_some() {
                continue;
            }
            let Some(path) = b.path.as_ref().filter(|path| changed.contains(*path)) else {
                continue;
            };
            if b.dirty {
                if b.changed_on_disk() {
                    self.build_status = Some(self.strings.disk_changed.clone());
                }
                continue;
            }
            match fs::read_to_string(path) {
                Ok(text) => {
                    if b.reload_external(&text) && index == self.active {
                        self.tabstops = None;
                        self.completion = None;
                        self.reveal_cursor = true;
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => {
                    self.notices = Some(message(
                        &self.strings.project_error,
                        "error",
                        &e.to_string(),
                    ))
                }
            }
        }
    }

    fn reload(&mut self, ctx: &Context) {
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

    fn report(&mut self, template: &str, error: &str) {
        self.notices = Some(message(template, "error", error));
    }

    fn switch(&mut self, index: usize) {
        self.diffs.active = None;
        if self.active != index && self.active == 0 {
            self.save_before_switch();
        }
        self.sync_highlight = None;
        self.jumps.focus = None;
        self.cancel_figure();
        self.analyzer = Default::default();
        self.autosave = None;
        if let Some(old) = self.buffers.get_mut(self.active) {
            old.snippet_session = Default::default();
        }
        self.active = index;
        if index == 0 {
            self.resolve_document();
        }
        self.completion = None;
        self.find = None;
        self.vim.reset();
        self.tabstops = None;
        self.focus_editor = true;
        self.reveal_cursor = true;
    }

    fn open_auxiliary(&mut self, kind: BufferKind) {
        if let Some(index) = self.buffers.iter().position(|buffer| buffer.kind == kind) {
            self.switch(index);
            return;
        }
        let themes;
        let recipes;
        let (path, template) = if kind == BufferKind::Recipes {
            recipes = config::recipe_template(&self.config.recipes);
            (config::recipes_path(), recipes.as_str())
        } else if kind == BufferKind::Themes {
            themes = crate::theme::template();
            (crate::theme::path(), themes.as_str())
        } else if kind == BufferKind::Keybinds {
            (keybinds::path(), keybinds::TEMPLATE)
        } else {
            (
                crate::snippets::store::path(),
                crate::snippets::store::DEFAULT,
            )
        };
        let result = ensure_file(&path, template).and_then(|()| DocumentBuffer::open(path, kind));
        match result {
            Ok(buffer) => {
                self.buffers.push(buffer);
                self.switch(self.buffers.len() - 1);
            }
            Err(error) => self.report(&self.strings.open_error.clone(), &error.to_string()),
        }
    }

    fn save(&mut self, index: usize) -> bool {
        self.save_as(index, false)
    }
    fn save_as(&mut self, index: usize, ask: bool) -> bool {
        let saved = self.write_buffer(index, ask);
        if saved {
            self.after_save(index);
        }
        saved
    }
    fn after_save(&mut self, index: usize) {
        self.diffs.recheck();
        if let Some(git) = &mut self.git {
            git.refresh = true;
        }
        if self.config.auto_compile_on_save
            && !self.collaboration.guest()
            && let Some(path) = self.buffers[index].path.as_deref()
            && (crate::project::tex(path) || bibliography(path))
        {
            let main = if index == 0 {
                self.build_path().unwrap_or_else(|| path.to_owned())
            } else {
                crate::project::resolve_main_tex(
                    path,
                    self.project.project_root.as_deref(),
                    self.project.manual_main_tex.as_deref(),
                )
            };
            if crate::project::tex(&main) {
                // Only completed writes reach this point. A later save
                // replaces the one pending deadline, even during cleanup.
                if let Some(build) = &self.build
                    && build.automatic
                {
                    build.control.cancel();
                }
                self.queued_compile = Some((
                    main,
                    std::time::Instant::now() + std::time::Duration::from_millis(800),
                ));
            }
        }
    }
    fn write_buffer(&mut self, index: usize, ask: bool) -> bool {
        if self.figure.is_some() {
            self.notices = Some(self.strings.finish_image.clone());
            return false;
        }
        let buffer = &self.buffers[index];
        let old_path = buffer.path.clone();
        let path = buffer.path.clone().filter(|_| !ask).or_else(|| {
            file_dialog()
                .set_title(if ask {
                    &self.strings.save_as
                } else {
                    &self.strings.save
                })
                .add_filter(&self.strings.tex_file_type, &["tex"])
                .set_file_name(&self.strings.untitled)
                .save_file()
                .map(|path| {
                    if path.extension().is_none() {
                        path.with_extension("tex")
                    } else {
                        path
                    }
                })
        });
        let Some(path) = path else { return false };
        if self
            .buffers
            .iter()
            .enumerate()
            .any(|(i, b)| i != index && b.path.as_ref() == Some(&path))
        {
            self.notices = Some(self.strings.duplicate_file.clone());
            return false;
        }
        let buffer = &mut self.buffers[index];
        let recipes = if buffer.kind == BufferKind::Recipes {
            match config::parse_recipes(&buffer.rope().to_string()) {
                Ok(recipes) => Some(recipes),
                Err(e) => {
                    self.notices = Some(message(
                        &self.strings.recipes_error,
                        "error",
                        &e.to_string(),
                    ));
                    return false;
                }
            }
        } else {
            None
        };
        let catalog = if buffer.kind == BufferKind::Themes {
            match crate::theme::Catalog::parse(&buffer.rope().to_string()) {
                Ok(t) => Some(t),
                Err(e) => {
                    self.notices =
                        Some(message(&self.strings.themes_error, "error", &e.to_string()));
                    return false;
                }
            }
        } else {
            None
        };
        let parsed = if buffer.kind == BufferKind::Keybinds {
            match Bindings::parse(&buffer.rope().to_string()) {
                Ok(keys) => Some(keys),
                Err(e) => {
                    self.notices = Some(message(&self.strings.keys_error, "error", &e.to_string()));
                    return false;
                }
            }
        } else {
            None
        };
        if ask && buffer.kind != BufferKind::Tex {
            if let Err(e) = crate::files::writer_lock::ProjectWriter::local(&path)
                .and_then(|_writer| crate::files::write_file(&path, |f| buffer.rope().write_to(f)))
            {
                self.notices = Some(message(&self.strings.save_error, "error", &e.to_string()));
                return false;
            }
            return true;
        }
        let owned_by_session = self.collaboration.owns(&path);
        let overwrite = self
            .disk_conflict
            .take()
            .is_some_and(|conflict| conflict.overwrite && conflict.path == path);
        if !ask && !overwrite && !owned_by_session && buffer.changed_on_disk() {
            self.disk_conflict = Some(DiskConflict {
                path,
                overwrite: false,
            });
            return false;
        }
        let saved = if owned_by_session {
            self.collaboration
                .save_buffer(&path, buffer)
                .and_then(|()| buffer.finish_save(path))
        } else {
            buffer.save_to(path)
        };
        if let Err(error) = saved {
            self.report(&self.strings.save_error.clone(), &error.to_string());
            return false;
        }
        if let Some(recovery) = &mut self.recovery
            && let Err(error) = recovery.update(&self.buffers, true)
        {
            self.recovery_error(error);
        }
        let buffer = &self.buffers[index];
        if old_path != buffer.path {
            let _ = self.project.refresh();
            self.pdf = self.loaded.pdf.then(PdfView::default);
        }
        if let Some(recipes) = recipes {
            self.config.install_recipes(recipes);
        }
        if let Some(themes) = catalog {
            themes.install();
        }
        if let Some(keys) = parsed {
            self.bindings = keys;
        }
        if buffer.kind == BufferKind::Snippets {
            if let Err(err) = self.snippets.reload() {
                self.notices = Some(message(&self.strings.open_error, "error", &err.to_string()));
            }
            self.tabstops = None;
        }
        if buffer.kind == BufferKind::Tex {
            self.resolve_document();
        }
        true
    }

    fn dirty_for(&self, pending: Pending) -> Option<usize> {
        match pending {
            Pending::Open => {
                (!self.config.enable_editor_tabs && self.buffers[0].dirty).then_some(0)
            }
            Pending::CloseBuffer => self.active().dirty.then_some(self.active),
            Pending::Folder
            | Pending::Recovered
            | Pending::Join
            | Pending::ExitSession
            | Pending::Quit
            | Pending::Restart => self.buffers.iter().position(|buffer| buffer.dirty),
        }
    }

    fn request(&mut self, pending: Pending, ctx: &Context) {
        if self.dirty_for(pending).is_some() {
            self.pending = Some(pending);
        } else {
            self.finish(pending, ctx);
        }
    }

    fn discard_images(&mut self, index: usize) -> bool {
        match self.buffers[index].discard_images() {
            Ok(()) => true,
            Err(e) => {
                self.notices = Some(message(
                    &self.strings.image_cleanup_error,
                    "error",
                    &e.to_string(),
                ));
                false
            }
        }
    }
    fn finish(&mut self, pending: Pending, ctx: &Context) {
        self.pending = None;
        if !self.collaboration.isolated() && self.collaboration.copy_busy() {
            return;
        }
        if matches!(
            pending,
            Pending::Folder | Pending::Join | Pending::Recovered
        ) && self.session_git_root().is_some()
        {
            self.switch_prompt = Some(pending);
            return;
        }
        if matches!(pending, Pending::Quit) && self.session_git_root().is_some() {
            self.quit_notice = Some(std::time::Instant::now());
            if !self.collaboration.isolated()
                && let Err(e) = self.collaboration.stop_host()
            {
                self.notices = Some(e.to_string());
                self.quit_notice = None;
                return;
            }
        }
        if self.collaboration.isolated() && !matches!(pending, Pending::CloseBuffer | Pending::Open)
        {
            self.after_merge = Some(pending);
            self.collaboration.stop();
            return;
        }
        match pending {
            Pending::Folder => self.choose_folder(),
            Pending::Recovered => {
                if let Some(recovered) = self.recovered_project.take() {
                    self.open_folder(recovered.root.clone(), false);
                    self.open_recovered_sources(recovered);
                }
            }
            Pending::ExitSession => {
                self.buffers.retain(|b| {
                    !b.path
                        .as_deref()
                        .is_some_and(|p| self.collaboration.owns(p))
                });
                if self.buffers.is_empty() {
                    self.buffers
                        .push(DocumentBuffer::new(None, BufferKind::Tex, ""));
                }
                self.project.global(&mut self.config);
                self.project = Project::default();
                self.tree = Default::default();
                self.viewer = Default::default();
                self.pdf = self.loaded.pdf.then(PdfView::default);
                self.show_pdf = false;
                self.revision = None;
                self.sync_index = None;
                self.queued_compile = None;
                self.history.reset_project();
                self.collaboration.exit_guest();
                self.switch(0);
            }
            Pending::Join => {
                if let Some(root) = self.collaboration.prepared_root() {
                    self.open_folder(root, true);
                }
            }
            Pending::Open => {
                if let Some(path) = self.switch_file.take().or_else(|| {
                    file_dialog()
                        .set_title(&self.strings.open)
                        .add_filter(&self.strings.tex_file_type, &["tex"])
                        .pick_file()
                }) {
                    let outside = self
                        .project
                        .project_root
                        .as_ref()
                        .is_none_or(|root| !path.starts_with(root));
                    if outside && self.session_git_root().is_some() {
                        self.switch_file = Some(path);
                        self.switch_prompt = Some(Pending::Open);
                        return;
                    }
                    if self.collaboration.isolated() && outside {
                        self.switch_file = Some(path);
                        self.after_merge = Some(Pending::Open);
                        self.collaboration.stop();
                        return;
                    }
                    if self.config.enable_editor_tabs {
                        if self.open_project_file(path)
                            && outside
                            && self.project.project_root.is_some()
                        {
                            self.project.global(&mut self.config);
                            self.project = Project::default();
                            self.tree = Tree::default();
                            self.viewer = Default::default();
                            self.compiler_issues.clear();
                            self.resolve_document();
                        }
                        return;
                    }
                    let result =
                        if let Some(index) = self.buffers.iter().position(|b| {
                            b.kind == BufferKind::Tex && b.path.as_ref() == Some(&path)
                        }) && index > 0
                        {
                            Ok(self.buffers.remove(index))
                        } else {
                            DocumentBuffer::open(path, BufferKind::Tex)
                        };
                    match result {
                        Ok(buffer) => {
                            if !self.discard_images(0) {
                                self.buffers.push(buffer);
                                return;
                            }
                            if outside {
                                self.project.global(&mut self.config);
                                if self.config.inline_preview {
                                    self.show_pdf = false;
                                }
                                self.project = Project::default();
                                self.viewer = Default::default();
                                self.compiler_issues.clear();
                            }
                            self.buffers[0] = buffer;
                            self.pdf = self.loaded.pdf.then(PdfView::default);
                            self.switch(0);
                        }
                        Err(error) => {
                            self.report(&self.strings.open_error.clone(), &error.to_string())
                        }
                    }
                }
            }
            Pending::CloseBuffer => {
                if !self.discard_images(self.active) {
                    return;
                }
                if self.active > 0 {
                    self.buffers.remove(self.active);
                } else if let Some(index) =
                    (1..self.buffers.len()).find(|&i| self.buffers[i].kind == BufferKind::Tex)
                {
                    self.buffers.swap_remove(0);
                    if index < self.buffers.len() {
                        self.buffers.swap(0, index);
                    }
                } else {
                    self.buffers[0] = DocumentBuffer::new(None, BufferKind::Tex, "");
                }
                self.switch(0);
            }
            Pending::Quit | Pending::Restart => {
                for index in 0..self.buffers.len() {
                    if !self.discard_images(index) {
                        return;
                    }
                }
                if matches!(pending, Pending::Restart)
                    && let Err(error) = std::env::current_exe()
                        .and_then(|exe| std::process::Command::new(exe).spawn())
                {
                    self.report(&self.strings.restart_error.clone(), &error.to_string());
                    return;
                }
                self.permit_close = true;
                if self.quit_notice.is_some() {
                    self.quit_notice =
                        Some(std::time::Instant::now() + std::time::Duration::from_millis(1400));
                    ctx.request_repaint();
                } else {
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
            }
        }
    }

    fn build(&mut self, ctx: &Context, mode: runner::BuildMode, recipe: Option<String>) {
        if self.build.is_some() || self.collaboration.copy_busy() {
            return;
        }
        if self.collaboration.uses_host_compile() {
            self.collaboration
                .sync_buffers(&mut self.buffers, self.active, &mut self.tabstops);
            if self.collaboration.request_compile() {
                self.show_pdf = self.loaded.pdf;
                return;
            }
        }
        // Named buffers are compiled from disk. Only an untitled document
        // requires an explicit Save As dialog before it can be built.
        if self.buffers[0].path.is_none() && !self.write_buffer(0, true) {
            self.build_status = Some(self.strings.save_cancelled.clone());
            return;
        }
        self.resolve_document();
        let Some(path) = self.build_path() else {
            return;
        };
        self.queued_compile = None;
        self.run_recipe(ctx, path, mode, recipe, false);
    }

    fn poll_compile(&mut self, ctx: &Context, now: std::time::Instant) {
        if !self.config.auto_compile_on_save || self.collaboration.guest() {
            self.queued_compile = None;
            return;
        }
        if self.build.is_some() || self.collaboration.copy_busy() {
            return;
        }
        if let Some((_, due)) = &self.queued_compile {
            let remaining = due.saturating_duration_since(now);
            if remaining.is_zero() {
                let (path, _) = self.queued_compile.take().unwrap();
                self.run_recipe(ctx, path, runner::BuildMode::Full, None, true);
            } else {
                ctx.request_repaint_after(remaining);
            }
        }
    }

    fn build_error(&mut self, path: PathBuf, reason: String, automatic: bool) {
        if automatic {
            self.build_status = Some(reason.clone());
            self.compiler_issues = vec![Diagnostic {
                path: Some(path),
                line: 1,
                column: 1,
                length: 1,
                warning: false,
                compiler: true,
                message: reason,
            }];
        } else {
            self.notices = Some(reason);
        }
    }
    fn run_recipe(
        &mut self,
        ctx: &Context,
        path: PathBuf,
        mode: runner::BuildMode,
        recipe: Option<String>,
        automatic: bool,
    ) {
        if self.build.is_some() || automatic && self.collaboration.guest() {
            return;
        }
        if self
            .git
            .as_ref()
            .is_some_and(|g| self.config.modules().git && g.blocks_build())
        {
            self.build_error(
                path,
                "Wait for Git or resolve conflicts in Git source control before compiling.".into(),
                automatic,
            );
            return;
        }
        if self.collaboration.copy_busy()
            || self.collaboration.isolated()
                && !path.canonicalize().is_ok_and(|p| {
                    self.project
                        .project_root
                        .as_ref()
                        .and_then(|root| root.canonicalize().ok())
                        .is_some_and(|root| p.starts_with(root))
                })
        {
            return;
        }
        let mut cache = match runner::Cache::new(path.clone(), mode) {
            Ok(cache) => cache,
            Err(error) => {
                self.build_error(
                    path,
                    message(&self.strings.compiler_error, "error", &error.to_string()),
                    automatic,
                );
                return;
            }
        };
        self.compiler_issues.clear();
        if !automatic {
            self.compiler_tab = true;
        }
        self.build_log.clear();
        if self.buffers.iter().any(|b| b.dirty) {
            self.build_log
                .push_str("Compiling saved files. Unsaved edits are excluded.\n");
        }
        self.build_summary.clear();
        let mut job = self.config.clone();
        let one_shot = recipe.is_some();
        if let Some(name) = recipe {
            job.active_recipe = name;
        }
        let selected = job.selected_recipe().name.clone();
        cache.root = self.project.project_root.clone();
        if automatic && self.collaboration.running() {
            cache.restrict_host();
        }
        let control = runner::Control::default();
        let started = std::time::Instant::now();
        let result = runner::start(ctx, &job, cache, control.clone(), automatic);
        if !automatic && !one_shot && selected != self.config.last_used_recipe {
            let mut config = self.config.clone();
            if let Some(draft) = &mut self.settings {
                draft.last_used_recipe = selected.clone();
            }
            config.last_used_recipe = selected;
            self.persist(config, ctx);
        }
        self.build_status = Some(format!("● 0/{}", job.selected_recipe().steps.len()));
        self.build = Some(Build {
            steps: Default::default(),
            started,
            control,
            result,
            path,
            automatic,
        });
    }

    fn check_build(&mut self) {
        while let Some(build) = &self.build {
            let path = build.path.clone();
            let event = match build.result.try_recv() {
                Ok(event) => event,
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(_) => runner::Progress::Done(Err(io::Error::other("Build worker stopped"))),
            };
            if build.control.cancelled() {
                match event {
                    runner::Progress::Done(_) => {
                        self.build = None;
                        self.build_status = Some("■ cancelled".into());
                        self.compiler_issues.clear();
                        return;
                    }
                    runner::Progress::Line(line) => {
                        self.build_log.push_str(&line);
                        self.build_log.push('\n');
                    }
                    _ => {}
                }
                continue;
            }
            if self.build_path().as_ref() != Some(&path) {
                if matches!(event, runner::Progress::Done(_)) {
                    self.build = None;
                    self.build_status = None;
                    return;
                }
                continue;
            }
            match event {
                runner::Progress::Diagnostics(items) => self.compiler_issues = items,
                runner::Progress::Line(line) => {
                    self.build_log.push_str(&line);
                    self.build_log.push('\n');
                }
                runner::Progress::Skipped(i, n, program) => {
                    self.build_log.push_str(&format!(
                        "\n{} [{i}/{n}]  {program}\n",
                        self.strings.step_skipped
                    ));
                    self.build.as_mut().unwrap().steps.skipped.push(program);
                }
                runner::Progress::Step(i, n, program) => {
                    let status = format!("{} [{i}/{n}]  {program}", self.strings.step);
                    self.build_log.push_str(&format!("\n{status}\n"));
                    self.build.as_mut().unwrap().steps.ran.push(program);
                    self.build_status = Some(format!("● {i}/{n}"));
                }
                runner::Progress::Done(result) => {
                    let finished = self.build.take().unwrap();
                    self.jumps.failed =
                        (!matches!(result, Ok(true))).then(|| finished.path.clone());
                    let seconds = finished.started.elapsed().as_secs_f64();
                    self.build_summary = finished.steps.summary(seconds);
                    self.build_status =
                        Some(finished.steps.finished(seconds, matches!(result, Ok(true))));
                    let has_error = self.compiler_issues.iter().any(|d| !d.warning);
                    if matches!(result, Ok(true)) {
                        let viewing_build = self.viewer.selected.is_none() || !finished.automatic;
                        if viewing_build {
                            self.viewer.selected = None;
                            if let Some(pdf) = &mut self.pdf {
                                pdf.reload();
                            }
                        }
                        self.revision = crate::sync::build_state::Revision::open(&path);
                        if finished.automatic
                            && let Some(rev) = &self.revision
                        {
                            self.collaboration.publish_saved(rev);
                        }
                        self.sync_index = None;
                        if !finished.automatic {
                            self.show_pdf = self.loaded.pdf
                                && (!self.config.inline_preview
                                    || (!self.config.enable_viewer_tabs && self.show_pdf));
                        }
                    } else {
                        if !finished.automatic {
                            self.problems_before_status_hide = None;
                            self.config.show_problems_panel = true;
                            self.compiler_tab = true;
                        }
                        let reason = match result {
                            Err(e) => {
                                message(&self.strings.compiler_error, "error", &e.to_string())
                            }
                            _ => message(
                                &self.strings.compiler_failed,
                                "error",
                                finished
                                    .steps
                                    .ran
                                    .last()
                                    .map(String::as_str)
                                    .unwrap_or_default(),
                            ),
                        };
                        self.build_log.push_str(&reason);
                        if !has_error {
                            self.compiler_issues.push(Diagnostic {
                                path: Some(path),
                                line: 1,
                                column: 1,
                                length: 1,
                                warning: false,
                                compiler: true,
                                message: reason,
                            });
                        }
                    }
                }
            }
        }
    }
    fn cancel_figure(&mut self) {
        self.image_conflict = None;
        if let Some(f) = self.figure.take() {
            f.cancel(&mut self.buffers[self.active]);
        }
    }
    fn finish_image(&mut self, rename: Option<&str>, overwrite: bool) {
        let Some(mut figure) = self.figure.take() else {
            return;
        };
        let b = &mut self.buffers[self.active];
        let result = if rename.is_none() && !overwrite {
            figure.commit(b)
        } else {
            figure.resolve(b, rename, overwrite)
        };
        match result {
            Ok(stops) => {
                self.image_conflict = None;
                self.tabstops = Some(stops);
                self.fast_preview = Default::default();
                self.focus_editor = true;
                self.reveal_cursor = true;
                let _ = self.project.refresh();
            }
            Err(error) => {
                let mut failure = Some(error);
                if failure
                    .as_ref()
                    .is_some_and(|e| e.kind() == io::ErrorKind::AlreadyExists)
                {
                    match figure.conflict(b) {
                        Ok(conflict) => {
                            self.image_conflict = Some(conflict);
                            failure = None;
                        }
                        Err(e) => failure = Some(e),
                    }
                }
                if let Some(e) = failure {
                    self.notices = Some(message(&self.strings.no_image, "error", &e.to_string()));
                    if let Some(c) = &mut self.image_conflict {
                        c.focus = true;
                    }
                }
                figure.select(b);
                self.figure = Some(figure);
            }
        }
    }
    fn figure_event(&mut self, event: &Event, ctx: &Context) -> bool {
        let Some(mut f) = self.figure.take() else {
            return false;
        };
        let b = &mut self.buffers[self.active];
        match event {
            Event::Key {
                key: Key::Escape,
                pressed: true,
                ..
            } => {
                f.cancel(b);
                return true;
            }
            Event::Key {
                key: Key::Tab,
                pressed: true,
                modifiers,
                ..
            } => {
                if modifiers.shift {
                    f.select(b);
                } else {
                    self.figure = Some(f);
                    self.finish_image(None, false);
                    return true;
                }
            }
            Event::Key {
                key: Key::Enter,
                pressed: true,
                ..
            } => {}
            Event::Text(_)
            | Event::Paste(_)
            | Event::Cut
            | Event::Copy
            | Event::Ime(_)
            | Event::Key { pressed: true, .. } => {
                if !f.contains(b) {
                    f.select(b);
                }
                let before = b.clone();
                if let Outcome::Copy(text) = self.standard.handle(event, b, &self.config) {
                    ctx.copy_text(text);
                }
                if !f.sync(b) {
                    b.rollback(before);
                }
            }
            _ => {
                self.figure = Some(f);
                return false;
            }
        }
        self.figure = Some(f);
        true
    }
    fn action(&mut self, action: Action, ctx: &Context) {
        if let Some(i) = self.diffs.active {
            if action == Action::CloseBuffer {
                self.close_diff(i);
                return;
            }
            if action == Action::BackToTex {
                self.diffs.active = None;
                self.focus_editor = true;
                return;
            }
            if action.formatting()
                || matches!(
                    action,
                    Action::Save
                        | Action::SaveAs
                        | Action::Undo
                        | Action::Redo
                        | Action::PasteImage
                        | Action::Comment
                        | Action::MoveUp
                        | Action::MoveDown
                        | Action::Find
                        | Action::ToggleFold
                        | Action::FoldAll
                        | Action::UnfoldAll
                        | Action::InlineAccept
                        | Action::InlineTrigger
                )
            {
                return;
            }
        }
        if action == Action::ToggleTabs
            && !self.config.enable_editor_tabs
            && !self.config.enable_viewer_tabs
        {
            use crate::config::F4Action;
            // With tabs disabled the user may repurpose F4 from Settings.
            let fallback = match self.config.f4_action {
                F4Action::Default => None,
                F4Action::None => return,
                F4Action::ToggleProblems => Some(Action::Problems),
                F4Action::ToggleProjectTree => Some(Action::Tree),
                F4Action::CompileDraft => Some(Action::DraftRun),
                F4Action::OpenGit => Some(Action::Git),
                F4Action::OpenAi => Some(Action::Ai),
            };
            if let Some(fallback) = fallback {
                return self.action(fallback, ctx);
            }
        }
        let disabled = match action {
            Action::Ai => !self.loaded.ai,
            Action::Git => !self.loaded.git || !self.config.modules().git,
            Action::TogglePdf => !self.loaded.pdf,
            Action::TogglePreview | Action::ToggleRender => !self.loaded.fast,
            _ => false,
        };
        if disabled {
            self.notices = Some(self.strings.module_disabled.clone());
            return;
        }
        if matches!(
            action,
            Action::Undo
                | Action::Redo
                | Action::PasteImage
                | Action::Open
                | Action::Folder
                | Action::Snippets
                | Action::Themes
                | Action::Keybinds
                | Action::CloseBuffer
                | Action::BackToTex
                | Action::Find
                | Action::Comment
                | Action::MoveUp
                | Action::MoveDown
                | Action::ForceQuit
                | Action::Quit
        ) || action.formatting()
        {
            self.tabstops = None;
            let pending = self.figure.is_some();
            self.cancel_figure();
            if pending && action == Action::Undo {
                return;
            }
        }
        if action.formatting() {
            self.tabstops = keymap::format(&mut self.buffers[self.active], action, &self.config);
            if self.tabstops.is_some() {
                self.completion = None;
                if self.config.editor_mode == "vim" {
                    self.vim.mode = VimMode::Insert;
                }
            }
            self.reveal_cursor = true;
            self.focus_editor = true;
            return;
        }
        self.reveal_cursor = true;
        let mut config = self.config.clone();
        match action {
            Action::Open => self.request(Pending::Open, ctx),
            Action::SaveVersion | Action::VersionHistory => {
                if !self.can_save_version() {
                    self.notices =
                        Some("Open a project folder and enable local history first.".into());
                } else if action == Action::SaveVersion {
                    self.version_label = Some(String::new());
                    ctx.memory_mut(|m| m.request_focus(Id::new("version_label")));
                } else if let Some(root) = self.project.project_root.as_deref() {
                    match ui::history_modal::Timeline::open(root) {
                        Ok(timeline) => self.versions = Some(timeline),
                        Err(error) => self.notices = Some(error.to_string()),
                    }
                }
                return;
            }
            Action::Save => {
                self.save(self.active);
                return;
            }
            Action::Compile => return self.build(ctx, runner::BuildMode::Full, None),
            Action::DraftRun => return self.build(ctx, runner::BuildMode::Draft, None),
            Action::CleanAuxRebuild => return self.build(ctx, runner::BuildMode::CleanAux, None),
            Action::CleanBuild => {
                if self.build.is_some() {
                    self.build_status = Some(self.strings.cache_busy.clone());
                } else if let Err(error) = self.clean_build() {
                    self.report(&self.strings.compiler_error.clone(), &error.to_string());
                } else {
                    self.pdf = self.loaded.pdf.then(PdfView::default);
                    self.build_status = Some(self.strings.cache_cleaned.clone());
                    self.sync_index = None;
                }
            }
            Action::Git => {
                self.info = Some(Action::Git);
                if let Some(git) = &mut self.git {
                    git.open(false);
                }
                self.completion = None;
                ctx.request_repaint();
            }
            Action::Ai => {
                let Some(chat) = &mut self.chat else { return };
                if chat.prompt_focused(ctx) {
                    ctx.memory_mut(|m| m.stop_text_input());
                }
                chat.open = !chat.open;
                chat.models = Default::default();
                chat.focus = chat.open;
                self.focus_editor = !chat.open;
                self.completion = None;
                ctx.request_repaint();
            }
            Action::TogglePdf => {
                self.show_pdf = (!self.config.enable_viewer_tabs
                    && self.viewer.selected.take().is_some())
                    || !self.show_pdf;
                if self.show_pdf {
                    self.sync_index = None;
                    if let Some(pdf) = &mut self.pdf {
                        pdf.reload();
                    }
                } else {
                    self.focus_editor = true;
                }
            }
            Action::SetMain => self.project_request(Request::Main(self.buffers[0].path.clone())),
            Action::ClearMain => self.project_request(Request::Main(None)),
            Action::ToggleRender => config.fast_render_enabled = !config.fast_render_enabled,
            Action::TogglePreview => config.inline_preview = !config.inline_preview,
            Action::Snippets => {
                self.help_banner_expanded = false;
                self.open_auxiliary(BufferKind::Snippets);
            }
            Action::Settings => {
                self.settings = Some(self.config.clone());
            }
            Action::AlwaysOnTop => config.always_on_top = !config.always_on_top,
            Action::Recipes => {
                self.help_banner_expanded = false;
                self.open_auxiliary(BufferKind::Recipes);
            }
            Action::Themes => {
                self.help_banner_expanded = false;
                self.open_auxiliary(BufferKind::Themes);
            }
            Action::Keybinds => {
                self.help_banner_expanded = false;
                self.open_auxiliary(BufferKind::Keybinds);
            }
            Action::PdfRef
            | Action::KeyRef
            | Action::Guide
            | Action::About
            | Action::SnippetRef
            | Action::Cheatsheets => {
                self.restore_pdf_focus = self.show_pdf && PdfView::focused(ctx);
                let action = if action == Action::Cheatsheets {
                    self.cheatsheet
                } else {
                    action
                };
                if matches!(action, Action::SnippetRef | Action::KeyRef | Action::PdfRef) {
                    self.cheatsheet = action;
                }
                self.info = Some(action);
                ctx.request_repaint();
            }
            Action::ToggleTabs => {
                let on = !(config.enable_editor_tabs || config.enable_viewer_tabs);
                config.enable_editor_tabs = on;
                config.enable_viewer_tabs = on;
            }
            Action::MenuMode(value) => config.menu_bar_mode = value.into(),
            Action::Folder => {
                self.request(Pending::Folder, ctx);
                return;
            }
            Action::Quick => {
                self.tree.query = Some(String::new());
                ctx.memory_mut(|m| m.request_focus(Id::new("quick_query")));
            }
            Action::Tree => config.show_project_tree = !config.show_project_tree,
            Action::CompileOnSave => config.auto_compile_on_save = !config.auto_compile_on_save,
            Action::AutoSave => config.auto_save = !config.auto_save,
            Action::SaveAs => {
                self.save_as(self.active, true);
            }
            Action::ToggleRelative => config.relative_line_numbers = !config.relative_line_numbers,
            Action::LiveStrip => config.live_preview_strip = !config.live_preview_strip,
            Action::Problems => {
                self.problems_before_status_hide = None;
                config.show_problems_panel = !config.show_problems_panel;
                if config.show_problems_panel {
                    self.compiler_tab = false;
                }
            }
            Action::Wrap => config.word_wrap = !config.word_wrap,
            Action::EnableSnippets => config.snippets_enabled = !config.snippets_enabled,
            Action::Undo => self.buffers[self.active].undo(),
            Action::Redo => self.buffers[self.active].redo(),
            Action::Comment => self.buffers[self.active].comment(),
            Action::MoveUp | Action::MoveDown => {
                self.buffers[self.active].move_lines(action == Action::MoveDown)
            }
            Action::Find => {
                self.find = Some(Default::default());
                self.completion = None;
            }
            Action::ToggleFold => self.buffers[self.active].toggle_fold(),
            Action::FoldAll => self.buffers[self.active].fold_all(),
            Action::UnfoldAll => self.buffers[self.active].collapsed.clear(),
            Action::PasteImage => {
                let root = crate::editor::clipboard_image::image_root(self.active(), &self.project);
                if let (BufferKind::Tex, Some(root)) = (&self.active().kind, root) {
                    match crate::editor::clipboard_image::paste(
                        &mut self.buffers[self.active],
                        &root,
                        &config,
                        &self.strings,
                    ) {
                        Ok(figure) => {
                            self.figure = Some(figure);
                            self.tabstops = None;
                            self.completion = None;
                            self.focus_editor = true;
                            if config.editor_mode == "vim" {
                                self.vim.mode = VimMode::Insert;
                            }
                        }
                        Err(error) => {
                            self.notices =
                                Some(message(&self.strings.no_image, "error", &error.to_string()))
                        }
                    }
                } else {
                    self.notices = Some(self.strings.need_path.clone());
                }
            }
            Action::ToggleMenu => {
                config.menu_bar_mode = if config.menu_bar_mode == "always" {
                    "hidden"
                } else {
                    "always"
                }
                .into();
            }
            Action::CloseBuffer => self.request(Pending::CloseBuffer, ctx),
            Action::CycleBuffer(back) => {
                let n = self.buffers.len();
                let index = if back {
                    (self.active + n - 1) % n
                } else {
                    (self.active + 1) % n
                };
                if self.buffers[index].kind == BufferKind::Tex {
                    if index != 0 {
                        self.save_before_switch();
                        let b = self.buffers.remove(index);
                        if back {
                            self.buffers.insert(0, b);
                        } else {
                            let previous = std::mem::replace(&mut self.buffers[0], b);
                            self.buffers.push(previous);
                        }
                    }
                    self.switch(0);
                } else {
                    self.switch(index);
                }
            }
            Action::BackToTex => self.switch(0),
            Action::Relative(on) => config.relative_line_numbers = on,
            Action::Status(value) => {
                set_status_visibility(&mut config, &mut self.problems_before_status_hide, value)
            }
            Action::ForceQuit => self.finish(Pending::Quit, ctx),
            Action::Quit => self.request(Pending::Quit, ctx),
            Action::LineNumbers => config.line_numbers = !config.line_numbers,
            Action::SetNumbers(enabled) => config.line_numbers = enabled,
            Action::SetVim(enabled) => {
                config.editor_mode = if enabled { "vim" } else { "standard" }.into()
            }
            Action::GettingStarted => {
                ui::welcome::set_compact(ctx, false);
                self.hints = true;
                ctx.request_repaint();
            }
            _ => {}
        }
        if config != self.config {
            self.persist(config, ctx);
        }
    }

    fn inline_ready(&self, ctx: &Context) -> bool {
        self.diffs.active.is_none()
            && self.loaded.ai
            && self.config.ai_enabled
            && self.config.ghost_text_enabled
            && self.active().kind == BufferKind::Tex
            && (if self.config.editor_mode == "vim" {
                self.vim.mode == VimMode::Insert
            } else {
                !self.standard.overwrite
            })
            && self.active().selected().is_empty()
            && self.completion.is_none()
            && self.tabstops.is_none()
            && self.figure.is_none()
            && !self.menu_open
            && !self.modal_open()
            && ctx.input(|i| i.focused)
            && ctx.memory(|m| m.has_focus(self.editor_id()))
    }

    /// Focused fields only allow the explicit close shortcut of their own panel.
    fn global_toggles(&mut self, ctx: &Context, field: bool) -> bool {
        let prompt = self
            .chat
            .as_ref()
            .is_some_and(|chat| chat.prompt_focused(ctx));
        let settings = self.settings.is_some();
        // A newly opened modal makes egui rerun the pass with the same input;
        // acting again there would close what the first pass opened.
        let first_pass = ctx.current_pass_index() == 0;
        let mut hits = Vec::new();
        ctx.input_mut(|input| {
            input.events.retain(|event| {
                let action = self.bindings.shortcut(event, false);
                if field {
                    let Event::Key { key, modifiers, .. } = event else {
                        return true;
                    };
                    let chord = modifiers.ctrl && modifiers.shift;
                    let close = match action {
                        Some(Action::Ai) if prompt => *key == Key::F9 || chord && *key == Key::A,
                        Some(Action::Git) if self.info == Some(Action::Git) => {
                            *key == Key::F10 || chord && *key == Key::G
                        }
                        _ => false,
                    };
                    if !close {
                        return true;
                    }
                }
                match action {
                    // Settings edits a draft of the config, so F4 waits until it closes.
                    Some(Action::ToggleTabs) if settings => true,
                    Some(
                        action @ (Action::Ai
                        | Action::Git
                        | Action::Cheatsheets
                        | Action::ToggleTabs),
                    ) => {
                        if first_pass {
                            hits.push(action);
                        }
                        false
                    }
                    _ => true,
                }
            })
        });
        let mut closed = false;
        for action in hits {
            match action {
                Action::Git if self.info == Some(Action::Git) => {
                    if self.git.as_ref().is_some_and(|git| git.writing) {
                        continue;
                    }
                    if let Some(git) = &mut self.git {
                        git.close_panel();
                    }
                    self.cancel_sync_switch();
                    self.info = None;
                    self.focus_editor = true;
                    closed = true;
                }
                Action::Cheatsheets
                    if matches!(
                        self.info,
                        Some(Action::SnippetRef | Action::KeyRef | Action::PdfRef)
                    ) =>
                {
                    self.info = None;
                    self.focus_editor = !self.restore_pdf_focus;
                    closed = true;
                }
                _ => self.action(action, ctx),
            }
            ctx.request_repaint();
        }
        closed
    }

    fn handle_input(&mut self, ctx: &Context) {
        if self.collaboration.confirming_review()
            || self.chat.as_ref().is_some_and(|p| p.confirming_clear())
        {
            return;
        }
        // Escape can surrender focus in egui's begin_pass, before dispatch.
        if ctx.input(|i| i.key_pressed(Key::Escape))
            && self.last_field.is_some_and(|id| {
                ctx.memory(|m| m.focused().is_none() && m.had_focus_last_frame(id))
            })
        {
            if self.find.is_some() && ui::Find::had_focus(ctx) {
                self.find = None;
                self.focus_editor = true;
            }
            return;
        }
        if self.field_focused(ctx) {
            // egui installs the arrow lock one pass after focus is acquired.
            // Cancel spatial focus movement on that first keystroke as well.
            if ctx.input(|i| {
                [
                    Key::ArrowLeft,
                    Key::ArrowRight,
                    Key::ArrowUp,
                    Key::ArrowDown,
                ]
                .iter()
                .any(|&k| i.key_pressed(k))
            }) {
                ctx.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
            }
            self.focus_editor = false;
            self.restore_pdf_focus = false;
            if self.pending.is_none() {
                self.global_toggles(ctx, true);
            }
            return;
        }
        if self.diffs.discard.is_some()
            || self.disk_conflict.is_some()
            || self.collaboration.dialog.is_some()
        {
            return;
        }
        if self.switch_prompt.is_some() || self.version_label.is_some() || self.versions.is_some() {
            return;
        }
        if self.diffs.active.is_none() {
            self.buffers[self.active].configure_folds(&self.config);
        }
        if self.image_conflict.is_some() || self.recovery.as_ref().is_some_and(|r| r.pending()) {
            return;
        }
        if self.info.is_none() && std::mem::take(&mut self.restore_pdf_focus) && self.show_pdf {
            ctx.memory_mut(|m| m.request_focus(PdfView::id()));
            self.focus_editor = false;
        }
        if self.pending.is_none() && self.global_toggles(ctx, false) {
            // A closed modal hands focus back on the next frame.
            return;
        }
        if let Some(action @ (Action::SnippetRef | Action::KeyRef | Action::PdfRef)) = self.info {
            let next = ctx.input(|i| {
                i.events
                    .iter()
                    .find_map(|event| match self.bindings.shortcut(event, false) {
                        Some(target @ (Action::SnippetRef | Action::KeyRef)) => Some(target),
                        // The unified cheatsheet key closes whichever tab is open.
                        Some(Action::Cheatsheets) => Some(action),
                        _ => (self.bindings.pdf_shortcut(
                            event,
                            true,
                            &mut self.pdf.as_mut()?.sequence,
                            i.time,
                        ) == Some(PdfAction::Help))
                        .then_some(Action::PdfRef),
                    })
            });
            if let Some(next) = next {
                self.info = (next != action).then_some(next);
                if next != action {
                    self.cheatsheet = next;
                }
                self.focus_editor = self.info.is_none() && !self.restore_pdf_focus;
                ctx.request_repaint();
            }
            return;
        }
        if self.settings.is_some()
            || self.info.is_some()
            || self.tree.query.is_some()
            || self.tree.edit.is_some()
            || self.tree.overwrite.is_some()
        {
            return;
        }
        if self.diffs.active.is_some() || self.collaboration.merging() {
            if ctx.current_pass_index() == 0
                && let Some(action) = ctx.input(|input| {
                    input
                        .events
                        .iter()
                        .filter_map(|e| self.bindings.shortcut(e, false))
                        .find(|a| {
                            matches!(
                                a,
                                Action::CloseBuffer
                                    | Action::BackToTex
                                    | Action::VersionHistory
                                    | Action::Quit
                            )
                        })
                })
            {
                self.action(action, ctx);
            }
            return;
        }
        let id = self.editor_id();
        if (self.focus_editor
            || ctx.memory(|m| m.focused().is_none()) && !self.menu_open && self.find.is_none())
            && self.pending.is_none()
            && !self.hints
            && self.notices.is_none()
        {
            ctx.memory_mut(|memory| memory.request_focus(id));
            self.focus_editor = false;
        }
        if self.pending.is_some() || self.hints || self.notices.is_some() {
            return;
        }
        if self.menu_open {
            return;
        }
        if self.config.show_project_tree
            && let Some(request) = self.tree.shortcut(ctx, &self.project)
        {
            self.project_request(request);
        }
        let events = ctx.input(|input| input.events.clone());
        if self.find.is_none()
            && (self.figure.is_some() || self.tabstops.is_some())
            && ctx.input(|i| i.key_pressed(Key::Tab))
        {
            ctx.memory_mut(|m| m.request_focus(id));
        }
        let focused = ctx.memory(|memory| memory.has_focus(id));
        if focused {
            ctx.memory_mut(|m| {
                m.set_focus_lock_filter(
                    id,
                    egui::EventFilter {
                        tab: true,
                        horizontal_arrows: true,
                        vertical_arrows: true,
                        escape: true,
                    },
                )
            });
        }
        if focused && ctx.input(|i| i.key_pressed(Key::Tab)) {
            // Tab belongs to editor indentation, completions, and snippet fields.
            ctx.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
        }
        self.vim.page_rows =
            (self.editor_rect.height() / self.layout_cache.base_height().max(1.)) as usize;
        let pdf_focused = self.show_pdf && PdfView::focused(ctx);
        let mut consumed = vec![false; events.len()];
        let wrap_key = focused
            && events.iter().any(|event| {
                self.bindings
                    .mode_shortcut(event, false, self.config.inline_preview)
                    == Some(Action::Wrap)
            });
        for (index, event) in events.iter().enumerate() {
            if wrap_key && matches!(event, Event::Text(text) if text.eq_ignore_ascii_case("z")) {
                consumed[index] = true;
                continue;
            }
            if focused
                && let Event::Key {
                    key: Key::ArrowUp | Key::ArrowDown,
                    modifiers,
                    pressed: true,
                    ..
                } = event
                && modifiers.ctrl
                && !modifiers.alt
                && !modifiers.shift
            {
                let direction = if matches!(
                    event,
                    Event::Key {
                        key: Key::ArrowUp,
                        ..
                    }
                ) {
                    -1
                } else {
                    1
                };
                self.reveal_cursor = false;
                self.scroll_rows += direction;
                consumed[index] = true;
                ctx.request_repaint();
                continue;
            }
            let vim = self.config.editor_mode == "vim";
            let shortcut = self
                .bindings
                .mode_shortcut(
                    event,
                    vim && !self.vim.allows_formatting(),
                    self.config.inline_preview,
                )
                .or_else(|| {
                    if let Event::Key {
                        repeat: true,
                        pressed: true,
                        key: Key::Z | Key::Y,
                        ..
                    } = event
                    {
                        let mut initial = event.clone();
                        if let Event::Key { repeat, .. } = &mut initial {
                            *repeat = false;
                        }
                        self.bindings
                            .mode_shortcut(
                                &initial,
                                vim && !self.vim.allows_formatting(),
                                self.config.inline_preview,
                            )
                            .filter(|a| matches!(a, Action::Undo | Action::Redo))
                    } else {
                        None
                    }
                });
            if focused && matches!(shortcut, Some(Action::InlineTrigger | Action::InlineAccept)) {
                if self.inline_ready(ctx)
                    && let Some(copilot) = &mut self.copilot
                {
                    if shortcut == Some(Action::InlineTrigger) {
                        copilot.schedule(&self.buffers[self.active], true);
                    } else if copilot.accept(&mut self.buffers[self.active]) {
                        self.reveal_cursor = true;
                    }
                }
                consumed[index] = true;
                continue;
            }
            if matches!(
                event,
                Event::Key { pressed: true, .. }
                    | Event::Text(_)
                    | Event::Ime(_)
                    | Event::Paste(_)
                    | Event::Cut
                    | Event::PointerButton { pressed: true, .. }
            ) && let Some(copilot) = &mut self.copilot
            {
                copilot.dismiss();
            }
            if let Some(action) = shortcut
                && (!action.formatting() || focused && (!vim || self.vim.allows_formatting()))
                && (focused
                    || !matches!(
                        action,
                        Action::InlineTrigger
                            | Action::InlineAccept
                            | Action::Undo
                            | Action::Redo
                            | Action::Comment
                            | Action::MoveUp
                            | Action::MoveDown
                            | Action::PasteImage
                    ))
            {
                consumed[index] = true;
                self.action(action, ctx);
                if self.version_label.is_some()
                    || self.versions.is_some()
                    || self.settings.is_some()
                    || self.info.is_some()
                    || self.tree.query.is_some()
                    || self.pending.is_some()
                    || self.notices.is_some()
                {
                    break;
                }
                continue;
            }
            if let Some(pdf) = &mut self.pdf
                && let Some(pdf_action) = self.bindings.pdf_shortcut(
                    event,
                    pdf_focused,
                    &mut pdf.sequence,
                    ctx.input(|i| i.time),
                )
            {
                consumed[index] = true;
                if pdf_action == PdfAction::Help {
                    self.action(Action::PdfRef, ctx);
                    break;
                }
                ctx.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
                self.pdf_action(pdf_action, ctx);
                continue;
            }
            if self.find.is_some()
                && matches!(
                    event,
                    Event::Key {
                        key: Key::Escape,
                        pressed: true,
                        ..
                    }
                )
            {
                self.find = None;
                self.focus_editor = true;
                consumed[index] = true;
                continue;
            }
            if focused
                && self.figure.is_some()
                && matches!(
                    event,
                    Event::Key {
                        key: Key::Escape | Key::Tab,
                        pressed: true,
                        ..
                    }
                )
            {
                consumed[index] = self.figure_event(event, ctx);
                if self.image_conflict.is_some() {
                    break;
                }
                continue;
            }
            if focused
                && matches!(
                    event,
                    Event::Key {
                        key: Key::Escape,
                        pressed: true,
                        ..
                    }
                )
            {
                self.tabstops = None;
                self.completion = None;
            }
            if focused
                && (self.tabstops.is_none() || !matches!(event, Event::Key { key: Key::Tab, .. }))
                && let Some(menu) = &mut self.completion
                && let Some(close) = menu.handle(
                    event,
                    &mut self.buffers[self.active],
                    self.config.indent_width,
                    &mut self.tabstops,
                )
            {
                if close {
                    self.completion = crate::editor::autocomplete::Completion::after_accept(
                        &self.buffers[self.active],
                        event,
                    );
                }
                consumed[index] = true;
                self.reveal_cursor = true;
                continue;
            }
            if self.completion.is_some()
                && let Event::PointerButton { pos, .. } = event
                && ctx.layer_id_at(*pos) == Some(crate::editor::autocomplete::Completion::layer())
            {
                ctx.memory_mut(|m| m.request_focus(id));
                continue;
            }
            if matches!(
                event,
                Event::Key { pressed: true, .. }
                    | Event::PointerButton { pressed: true, .. }
                    | Event::Paste(_)
            ) {
                self.completion = None;
            }
            if !focused {
                continue;
            }
            if self.figure_event(event, ctx) {
                consumed[index] = true;
                continue;
            }
            if let Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } = event
            {
                let buffer = &mut self.buffers[self.active];
                if *key == Key::Tab
                    && modifiers.shift
                    && !modifiers.ctrl
                    && (!vim || self.vim.mode == VimMode::Insert)
                    && self
                        .tabstops
                        .as_mut()
                        .is_some_and(|s| s.navigate(buffer, true))
                {
                    consumed[index] = true;
                    continue;
                }
            }
            let inserting = !vim || self.vim.mode == VimMode::Insert;
            if inserting
                && (self.config.snippets_enabled || self.tabstops.is_some())
                && self.active().kind == BufferKind::Tex
                && let Event::Key {
                    key: Key::Tab,
                    pressed: true,
                    modifiers,
                    ..
                } = event
                && modifiers.is_none()
                && self.snippet_tab()
            {
                self.focus_editor = true;
                if vim {
                    self.vim.mode = VimMode::Insert;
                }
                consumed[index] = true;
                self.reveal_cursor = true;
                continue;
            }
            let handler: &mut dyn KeyHandler = if vim {
                &mut self.vim
            } else {
                &mut self.standard
            };
            match crate::editor::snippets::handle(
                handler,
                event,
                &mut self.buffers[self.active],
                &self.config,
                &self.snippets,
                &mut self.tabstops,
            ) {
                Outcome::Ignored => {
                    // Native text input is handled here so the widget only manages pointer selection.
                    consumed[index] = matches!(
                        event,
                        Event::Key { .. }
                            | Event::Text(_)
                            | Event::Paste(_)
                            | Event::Copy
                            | Event::Cut
                            | Event::Ime(_)
                    );
                }
                outcome => {
                    consumed[index] = true;
                    self.reveal_cursor = true;
                    if inserting
                        && self.config.snippets_enabled
                        && matches!(
                            event,
                            Event::Text(_)
                                | Event::Paste(_)
                                | Event::Ime(egui::ImeEvent::Commit(_))
                                | Event::Key {
                                    key: Key::Backspace,
                                    ..
                                }
                        )
                    {
                        self.completion = crate::editor::autocomplete::Completion::detect(
                            &self.buffers[self.active],
                        );
                    }
                    if inserting
                        && self.config.ai_include_active_context
                        && matches!(
                            event,
                            Event::Text(_)
                                | Event::Ime(egui::ImeEvent::Commit(_))
                                | Event::Key {
                                    pressed: true,
                                    key: Key::Backspace | Key::Enter,
                                    ..
                                }
                        )
                        && self.inline_ready(ctx)
                        && let Some(copilot) = &mut self.copilot
                    {
                        copilot.schedule(&self.buffers[self.active], false);
                    }
                    match outcome {
                        Outcome::Action(action) => self.action(action, ctx),
                        Outcome::Copy(text) => ctx.copy_text(text),
                        Outcome::UnknownCommand(command) => {
                            self.notices =
                                Some(message(&self.strings.unknown_command, "command", &command))
                        }
                        Outcome::SearchMiss(query) => {
                            self.notices = Some(message(&self.strings.search_miss, "query", &query))
                        }
                        _ => {}
                    }
                    if self.settings.is_some()
                        || self.info.is_some()
                        || self.tree.query.is_some()
                        || self.pending.is_some()
                        || self.notices.is_some()
                    {
                        break;
                    }
                }
            }
        }
        ctx.input_mut(|input| {
            let mut index = 0;
            input.events.retain(|_| {
                let keep = !consumed.get(index).copied().unwrap_or(false);
                index += 1;
                keep
            });
        });
    }

    fn snippet_tab(&mut self) -> bool {
        let buffer = &mut self.buffers[self.active];
        if let Some(mut stops) = self.tabstops.take()
            && stops.advance(buffer)
        {
            if !stops.finished() {
                self.tabstops = Some(stops);
            }
            return true;
        }
        if !self.config.snippets_enabled {
            return false;
        }
        let Some(stops) = self.snippets.expand(buffer, false) else {
            return false;
        };
        if !stops.finished() {
            self.tabstops = Some(stops);
        }
        true
    }

    fn toolbar_action(&mut self, action: Action, ctx: &Context) {
        if action == Action::Compile
            && let Some(build) = &self.build
        {
            if !build.control.cancel() {
                return;
            }
            self.build_summary = build.steps.summary(build.started.elapsed().as_secs_f64());
            // The receiver fences cleanup. A newer save still owns its deadline.
            self.build_status = Some("■ cancel".into());
            self.compiler_issues.clear();
            ctx.request_repaint();
            return;
        }
        self.action(action, ctx);
    }
    fn git_access(&self) -> crate::integrations::git::Access {
        crate::integrations::git::Access {
            guest: self.collaboration.guest(),
            hosting: self.collaboration.running() || self.collaboration.copy_busy(),
            dirty: self.buffers.iter().any(|b| b.dirty) || !self.saving.is_empty(),
            main: self.build_path(),
        }
    }
    fn menu(&mut self, ui: &mut Ui) {
        let access = self.git_access();
        let (open, chosen, session) = ui::menu_bar::show(
            ui,
            &self.strings,
            &self.config,
            &self.bindings,
            self.loaded,
            self.git.as_ref().and_then(|git| git.sync_reason(&access)),
            self.build.is_some(),
            self.show_pdf,
            (
                self.buffers[0].path.as_ref().is_some_and(|p| {
                    crate::project::tex(p)
                        && self
                            .project
                            .project_root
                            .as_ref()
                            .is_some_and(|root| p.starts_with(root))
                }),
                self.project.manual_main_tex.is_some(),
            ),
            &self.collaboration,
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
            Some(ToolAction::Stop) => self.collaboration.request_end(),
            Some(ToolAction::Exit) => self.request(Pending::ExitSession, ui.ctx()),
            None => {}
        }
        self.menu_open = open;
        if let Some(action) = chosen {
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
    fn resolve_document(&mut self) {
        let document = &self.buffers[0];
        self.project.main_tex = document
            .path
            .as_deref()
            .filter(|p| crate::project::tex(p) || bibliography(p))
            .map(|p| {
                crate::project::resolve_source(
                    p,
                    self.project.project_root.as_deref(),
                    self.project.manual_main_tex.as_deref(),
                    (!bibliography(p))
                        .then(|| document.rope().to_string())
                        .as_deref(),
                )
            });
    }
    fn build_path(&self) -> Option<PathBuf> {
        self.project
            .main_tex
            .clone()
            .or_else(|| self.buffers[0].path.clone())
    }
    fn tex_buffer_index(&self, path: &Path) -> Option<usize> {
        self.buffers.iter().position(|b| {
            b.kind == BufferKind::Tex
                && b.path
                    .as_deref()
                    .is_some_and(|p| crate::files::paths::same_source(p, path))
        })
    }
    fn open_project_file(&mut self, path: PathBuf) -> bool {
        let existing = self.tex_buffer_index(&path);
        if existing != Some(0) {
            self.save_before_switch();
            if let Some(i) = existing {
                self.buffers.swap(0, i);
            } else {
                match DocumentBuffer::open(path, BufferKind::Tex) {
                    Ok(buffer) => {
                        let previous = std::mem::replace(&mut self.buffers[0], buffer);
                        if previous.dirty
                            || self.config.enable_editor_tabs && previous.path.is_some()
                            || !previous.session_created_images.is_empty()
                        {
                            self.buffers.push(previous);
                        }
                    }
                    Err(e) => {
                        self.notices =
                            Some(message(&self.strings.open_error, "error", &e.to_string()));
                        return false;
                    }
                }
            }
        }
        self.switch(0);
        true
    }
    fn choose_folder(&mut self) {
        if let Some(root) = file_dialog().set_title(&self.strings.folder).pick_folder() {
            self.open_folder(root, false);
        }
    }
    fn session_git_root(&self) -> Option<PathBuf> {
        if !self.config.git_sync_on_session_end
            || self.config.git_mode() == config::GitMode::Disabled
            || self.git.is_none()
        {
            return None;
        }
        let root = self.collaboration.host_root()?;
        crate::integrations::git::is_worktree(root, &self.strings).then(|| root.to_owned())
    }

    fn review_session_sync(&mut self, root: &Path, ctx: &Context) {
        if self.project.project_root.as_deref() != Some(root)
            || self.collaboration.running()
            || self.collaboration.copy_busy()
        {
            self.cancel_sync_switch();
            self.notices = Some("Git Sync skipped. Reopen the original project first.".into());
            return;
        }
        if let Some(git) = &mut self.git {
            git.open_session_sync(root);
            self.deferred_saves = self
                .buffers
                .iter()
                .filter(|b| b.dirty)
                .map(|b| b.rope().clone())
                .collect();
            self.saving.retain(|job| {
                !self
                    .deferred_saves
                    .iter()
                    .any(|rope| rope.is_instance(&job.rope))
            });
            self.collaboration.dialog = None;
            ctx.request_repaint();
        }
    }

    fn session_files(&self) -> Vec<String> {
        let root = self
            .git
            .as_ref()
            .and_then(|g| g.repo.as_ref())
            .and_then(|r| r.root.canonicalize().ok());
        self.buffers
            .iter()
            .filter(|b| b.dirty)
            .map(|b| {
                let Some(path) = &b.path else {
                    return self.strings.untitled.clone();
                };
                let path = path.canonicalize().unwrap_or_else(|_| path.clone());
                root.as_ref()
                    .and_then(|root| path.strip_prefix(root).ok())
                    .unwrap_or(&path)
                    .to_string_lossy()
                    .replace('\\', "/")
            })
            .collect()
    }

    fn poll_session_sync(&mut self) {
        if !self.git.as_ref().is_some_and(|g| g.session_ready()) {
            return;
        }
        let files = self.session_files();
        if self.git.as_mut().unwrap().show_session_review(files) {
            self.info = Some(Action::Git);
        } else if self.buffers.iter().any(|b| b.dirty) {
            self.cancel_sync_switch();
        }
    }

    fn save_session_files(&mut self) -> io::Result<()> {
        use crate::files::{paths::confined_path, publish_checked, sha256_hex};
        let git = self.git.as_ref().ok_or(io::ErrorKind::NotConnected)?;
        let repo = git.repo.as_ref().ok_or(io::ErrorKind::NotConnected)?;
        if !self.saving.is_empty() || self.session_files() != git.session_files {
            return Err(io::Error::other(
                "Edited tabs changed. Review the files again.",
            ));
        }
        let root = self
            .project
            .project_root
            .as_deref()
            .ok_or(io::ErrorKind::NotFound)?;
        let _lease = self.git_access().lease(root).map_err(io::Error::other)?;
        let project = root.canonicalize()?;
        let mut staged = Vec::new();
        for ((i, b), name) in self
            .buffers
            .iter()
            .enumerate()
            .filter(|(_, b)| b.dirty)
            .zip(&git.session_files)
        {
            let path = confined_path(&repo.root, Path::new(name))?;
            if b.kind != BufferKind::Tex
                || b.review_snapshot
                || !path.starts_with(&project)
                || b.path
                    .as_ref()
                    .is_none_or(|p| p.canonicalize().ok().as_ref() != Some(&path))
                || b.saved_text() != fs::read_to_string(&path)?.as_str()
            {
                return Err(io::Error::other(format!(
                    "Cannot safely save {name}. Review this tab before syncing."
                )));
            }
            let temp = crate::files::stage_file(&path, |f| b.rope().write_to(f))?;
            staged.push((
                i,
                path,
                temp,
                sha256_hex(b.saved_text().to_string().as_bytes()),
            ));
        }
        for (i, path, temp, expected) in staged {
            publish_checked(&path, Some(temp), Some(&expected))?;
            let original = self.buffers[i].path.clone().unwrap();
            self.buffers[i].finish_save(original)?;
        }
        if let Some(recovery) = &mut self.recovery {
            recovery.update(&self.buffers, true)?;
        }
        self.diffs.recheck();
        Ok(())
    }

    fn cancel_sync_switch(&mut self) {
        if let Some(action) = self.after_sync.take() {
            if matches!(action, Pending::Join) {
                self.collaboration.cancel_join();
            }
            self.switch_file = None;
        }
    }
    fn end_host(&mut self, sync: bool, ctx: &Context) {
        if self.collaboration.host_root().is_none() {
            return;
        }
        let root = if sync { self.session_git_root() } else { None };
        if self.collaboration.isolated() {
            self.sync_after_copy = root;
            self.collaboration.stop();
            return;
        }
        self.collaboration
            .sync_buffers(&mut self.buffers, self.active, &mut self.tabstops);
        if !std::mem::take(&mut self.discard_on_stop) {
            for i in 0..self.buffers.len() {
                if self.buffers[i].shared_id().is_some() && !self.write_buffer(i, false) {
                    self.cancel_sync_switch();
                    self.after_merge = None;
                    return;
                }
            }
        }
        if let Err(error) = self.collaboration.stop_host() {
            self.cancel_sync_switch();
            self.after_merge = None;
            self.notices = Some(format!("Server shutdown failed. Git Sync skipped. {error}"));
            return;
        }
        if let Some(root) = root {
            self.review_session_sync(&root, ctx);
        } else if let Some(action) = self.after_merge.take() {
            self.finish(action, ctx);
        } else {
            self.cancel_sync_switch();
        }
    }

    fn poll_session_copy(&mut self, ctx: &Context) {
        if let Some(recovered) = self.collaboration.take_recovered() {
            self.recovered(recovered, ctx);
            return;
        }
        if let Some(original) = self.collaboration.take_reopen() {
            // Only shared documents belong to the server flush. Carry other drafts
            // across the copy-to-original project switch without writing them.
            let mut drafts = Vec::new();
            if self.sync_after_copy.is_some() {
                for b in &mut self.buffers {
                    if b.dirty {
                        let mut draft =
                            std::mem::replace(b, DocumentBuffer::new(None, BufferKind::Tex, ""));
                        if let Some(root) = &self.project.project_root
                            && let Some(relative) =
                                draft.path.as_ref().and_then(|p| p.strip_prefix(root).ok())
                        {
                            draft.path = Some(original.join(relative));
                        }
                        drafts.push(draft);
                    }
                }
            }
            self.open_folder(original, false);
            for draft in drafts {
                if let Some(b) = self
                    .buffers
                    .iter_mut()
                    .find(|b| b.path == draft.path && draft.path.is_some())
                {
                    *b = draft;
                } else {
                    self.buffers.push(draft);
                }
            }
            if let Some(root) = self.sync_after_copy.take() {
                if self.collaboration.clean_writeback() {
                    self.review_session_sync(&root, ctx);
                } else {
                    self.cancel_sync_switch();
                    self.build_status = Some(
                        "Git Sync skipped due to write-back conflicts or incomplete recovery."
                            .into(),
                    );
                }
            }
            if let Some(action) = self.after_merge.take() {
                self.finish(action, ctx);
            }
            return;
        }
        let root = self.project.project_root.as_deref();
        if self.collaboration.stop_requested {
            if let Some(build) = &self.build {
                build.control.cancel();
                return;
            }
            let entered = root.is_some_and(|p| self.collaboration.is_copy(p));
            if entered && !std::mem::take(&mut self.discard_on_stop) {
                // Drain queued Yrs state first. Wait for a SAVE acknowledgement
                // for each open replica before shutting down its transport.
                self.collaboration
                    .sync_buffers(&mut self.buffers, self.active, &mut self.tabstops);
                for index in 0..self.buffers.len() {
                    let b = &self.buffers[index];
                    let shared = b.shared_id().is_some()
                        && b.path
                            .as_deref()
                            .is_some_and(|p| self.collaboration.owns(p));
                    if (shared || b.dirty && self.sync_after_copy.is_none())
                        && !self.write_buffer(index, false)
                    {
                        self.collaboration.stop_requested = false;
                        self.after_merge = None;
                        self.sync_after_copy = None;
                        self.cancel_sync_switch();
                        return;
                    }
                }
            }
            self.queued_compile = None;
            self.collaboration.finish_copy(entered);
            if !entered {
                self.sync_after_copy = None;
                self.cancel_sync_switch();
            }
            if !entered && let Some(action) = self.after_merge.take() {
                self.finish(action, ctx);
            }
        } else if let Some(copy) = self.collaboration.copy_to_open(root) {
            if self
                .buffers
                .iter()
                .any(|b| b.dirty || !b.session_created_images.is_empty())
            {
                self.collaboration.finish_copy(false);
                self.notices = Some("Save edits before switching to the session copy.".into());
            } else {
                self.collaboration.git_available = self
                    .collaboration
                    .host_root()
                    .is_some_and(|p| crate::integrations::git::is_worktree(p, &self.strings));
                self.open_folder(copy, false);
            }
        }
    }
    fn open_recovered_sources(&mut self, recovered: crate::collab::isolation::Recovered) {
        let Some(root) = self
            .project
            .project_root
            .clone()
            .filter(|p| crate::files::paths::same_source(p, &recovered.root))
        else {
            return;
        };
        self.hints = false;
        let count = recovered.written;
        let plural = if count == 1 { "" } else { "s" };
        self.build_status = Some(format!(
            "Recovered {count} file{plural} from the isolated session"
        ));
        for relative in recovered.sources {
            // Revalidate after any unsaved-buffer prompt. Never follow a replacement link.
            if let Ok(path) = crate::files::paths::confined_path(&root, &relative)
                && path.is_file()
                && self.tex_buffer_index(&path).is_none()
            {
                self.open_project_file(root.join(relative));
                if !self.config.enable_editor_tabs {
                    break;
                }
            }
        }
        if let Some(git) = &mut self.git {
            git.refresh = true;
        }
    }
    fn recovered(&mut self, recovered: crate::collab::isolation::Recovered, ctx: &Context) {
        if let Some(current) = self.project.project_root.as_ref()
            && crate::files::paths::same_source(current, &recovered.root)
        {
            let paths = self
                .buffers
                .iter()
                .filter_map(|b| b.path.clone())
                .filter(|p| p.starts_with(current))
                .collect();
            self.reload_sources(&paths);
            if let Err(e) = self.project.refresh() {
                self.notices = Some(e.to_string());
            }
            self.resolve_document();
            self.open_recovered_sources(recovered);
        } else {
            self.recovered_project = Some(recovered);
            self.request(Pending::Recovered, ctx);
        }
        ctx.request_repaint();
    }
    fn open_folder(&mut self, root: PathBuf, guest: bool) {
        let isolated = self.collaboration.is_copy(&root);
        match Project::open(root) {
            Ok(project) => {
                for i in 0..self.buffers.len() {
                    if !self.discard_images(i) {
                        return;
                    }
                }
                if guest || isolated {
                    if guest {
                        self.collaboration.activate_guest();
                    }
                    self.revision = None;
                    self.sync_index = None;
                    self.queued_compile = None;
                } else {
                    self.collaboration.stop();
                }
                self.buffers = vec![DocumentBuffer::new(None, BufferKind::Tex, "")];
                self.switch(0);
                self.tree = Default::default();
                self.viewer = Default::default();
                self.project.global(&mut self.config);
                self.project = project;
                if guest || isolated {
                    self.config.collab_enabled = true;
                }
                self.history.reset_project();
                self.version_label = None;
                self.versions = None;
                self.diffs = Default::default();
                if let Err(e) = self.project.restore(&mut self.config) {
                    self.notices = Some(message(
                        &self.strings.project_error,
                        "error",
                        &e.to_string(),
                    ));
                }
                if self.config.inline_preview {
                    self.show_pdf = false;
                }
                self.pdf = self.loaded.pdf.then(PdfView::default);
                self.compiler_issues.clear();
                if let Some(main) = self.project.main_tex.clone().or_else(|| {
                    self.project
                        .entries
                        .iter()
                        .find(|p| crate::project::tex(p))
                        .cloned()
                }) {
                    self.open_project_file(main);
                } else {
                    let old = std::mem::replace(
                        &mut self.buffers[0],
                        DocumentBuffer::new(None, BufferKind::Tex, ""),
                    );
                    if old.dirty || old.path.is_some() || !old.session_created_images.is_empty() {
                        self.buffers.push(old)
                    }
                    self.switch(0);
                }
            }
            Err(e) => {
                self.notices = Some(message(
                    &self.strings.project_error,
                    "error",
                    &e.to_string(),
                ))
            }
        }
    }
    fn unsaved_under(&self, path: &Path) -> bool {
        self.buffers
            .iter()
            .any(|b| b.dirty && b.path.as_ref().is_some_and(|p| p.starts_with(path)))
    }
    fn project_request(&mut self, request: Request) {
        if !matches!(
            request,
            Request::Reveal(_) | Request::Main(_) | Request::CopyInto(..)
        ) {
            self.cancel_figure();
        }
        if self.collaboration.running() {
            match &request {
                Request::CopyInto(..) => return,
                Request::Edit(op, path, name, dest) => {
                    if *op == Operation::Delete && self.unsaved_under(path) {
                        self.notices = Some(self.strings.unsaved.clone());
                        return;
                    }
                    if let Err(e) =
                        self.collaboration
                            .edit_tree(*op, path, name, dest.as_deref(), false)
                    {
                        if e.kind() == io::ErrorKind::AlreadyExists
                            && *op == Operation::File
                            && let Ok(conflict) = crate::editor::clipboard_image::Conflict::suggest(
                                path,
                                name.clone(),
                                false,
                            )
                        {
                            self.tree.overwrite = Some((*op, path.clone(), conflict));
                        } else {
                            self.report(&self.strings.project_error.clone(), &e.to_string());
                        }
                    }
                    return;
                }
                Request::Overwrite(op, base, name) => {
                    if self.unsaved_under(&base.join(name)) {
                        self.notices = Some(self.strings.unsaved.clone());
                    } else if let Err(e) = self.collaboration.edit_tree(*op, base, name, None, true)
                    {
                        self.report(&self.strings.project_error.clone(), &e.to_string());
                    }
                    return;
                }
                _ => {}
            }
        }
        match request {
            Request::Initialize => {
                self.collaboration_settings();
            }
            Request::Main(path) => {
                self.project.manual_main_tex = path;
                self.resolve_document();
                if let Err(e) = self.project.remember(&self.config) {
                    self.notices = Some(message(
                        &self.strings.project_error,
                        "error",
                        &e.to_string(),
                    ));
                }
            }
            Request::Folder => {
                if self.dirty_for(Pending::Folder).is_some() {
                    self.pending = Some(Pending::Folder);
                } else if self.session_git_root().is_some() {
                    self.switch_prompt = Some(Pending::Folder);
                } else if self.collaboration.isolated() {
                    self.after_merge = Some(Pending::Folder);
                    self.collaboration.stop();
                } else {
                    self.choose_folder();
                }
            }
            Request::Open(path) => {
                self.collaboration.request_asset(&path);
                if ui::tabs::supported(&path) && !self.loaded.pdf {
                    self.notices = Some(self.strings.module_disabled.clone());
                } else if ui::tabs::supported(&path) {
                    let compiled = self.compiled_tab();
                    self.viewer
                        .open(path, self.config.enable_viewer_tabs, compiled.as_deref());
                    self.show_pdf = true;
                    if let Some(pdf) = &mut self.pdf {
                        pdf.reload();
                    }
                } else {
                    self.open_project_file(path);
                }
            }
            Request::CopyInto(source, directory) => {
                if let Err(error) = self
                    .project
                    .copy_into(&source, &directory)
                    .and_then(|_| self.project.refresh())
                {
                    self.report(&self.strings.project_error.clone(), &error.to_string());
                }
            }
            Request::Overwrite(op, base, name) => {
                let path = base.join(&name);
                if self.unsaved_under(&path) {
                    self.notices = Some(self.strings.unsaved.clone());
                    return;
                }
                if !self.project.entries.contains(&path)
                    && let Err(error) = self.project.refresh()
                {
                    self.report(&self.strings.project_error.clone(), &error.to_string());
                    return;
                }
                if let Err(error) = self.project.overwrite(op, &base, &name) {
                    self.report(&self.strings.project_error.clone(), &error.to_string());
                    return;
                }
                self.viewer.change(&path, None);
                self.buffers
                    .retain(|b| !b.path.as_ref().is_some_and(|p| p.starts_with(&path)));
                if let Some(i) = self.buffers.iter().position(|b| b.kind == BufferKind::Tex) {
                    self.buffers.swap(0, i);
                } else {
                    self.buffers
                        .insert(0, DocumentBuffer::new(None, BufferKind::Tex, ""));
                }
                self.switch(0);
                if let Err(error) = self.project.refresh() {
                    self.report(&self.strings.project_error.clone(), &error.to_string());
                }
                if op == Operation::File && !ui::tabs::supported(&path) {
                    self.open_project_file(path);
                }
            }
            Request::Reveal(path) => {
                if let Err(e) = std::process::Command::new("explorer.exe")
                    .arg("/select,")
                    .arg(path)
                    .spawn()
                {
                    self.notices = Some(message(
                        &self.strings.project_error,
                        "error",
                        &e.to_string(),
                    ));
                }
            }
            Request::Edit(op, path, name, dest) => {
                if op == Operation::Delete && self.unsaved_under(&path) {
                    self.notices = Some(self.strings.unsaved.clone());
                    return;
                }
                match self.project.change_into(op, &path, &name, dest.as_deref()) {
                    Ok(target) => {
                        if matches!(op, Operation::Rename | Operation::Delete) {
                            self.viewer.change(
                                &path,
                                (op == Operation::Rename).then_some(target.as_path()),
                            );
                            for b in &mut self.buffers {
                                if let Some(relative) =
                                    b.path.as_ref().and_then(|p| p.strip_prefix(&path).ok())
                                {
                                    if op == Operation::Delete {
                                        *b = DocumentBuffer::new(None, BufferKind::Tex, "")
                                    } else {
                                        b.path = Some(if relative.as_os_str().is_empty() {
                                            target.clone()
                                        } else {
                                            target.join(relative)
                                        });
                                    }
                                }
                            }
                            self.compiler_issues.clear();
                            self.pdf = self.loaded.pdf.then(PdfView::default);
                            self.switch(0);
                        }
                        if let Err(e) = self.project.refresh() {
                            self.notices = Some(message(
                                &self.strings.project_error,
                                "error",
                                &e.to_string(),
                            ))
                        }
                        if op == Operation::File {
                            self.open_project_file(target);
                        }
                    }
                    Err(e)
                        if matches!(op, Operation::File | Operation::Folder)
                            && e.kind() == io::ErrorKind::AlreadyExists =>
                    {
                        match crate::editor::clipboard_image::Conflict::suggest(
                            &path,
                            name,
                            op == Operation::Folder,
                        ) {
                            Ok(conflict) => self.tree.overwrite = Some((op, path, conflict)),
                            Err(error) => {
                                self.report(&self.strings.project_error.clone(), &error.to_string())
                            }
                        }
                    }
                    Err(e) => {
                        self.notices = Some(message(
                            &self.strings.project_error,
                            "error",
                            &e.to_string(),
                        ))
                    }
                }
            }
        }
    }
    fn can_save_version(&self) -> bool {
        self.config.history_enabled
            && self.project.project_root.is_some()
            && !self.collaboration.running()
    }

    fn sync_history(&mut self, ctx: &Context) {
        if self.collaboration.running() {
            self.history.reset_project();
            return;
        }
        self.history
            .poll(ctx, self.project.project_root.as_deref(), &self.config);
        if self.notices.is_none() {
            self.notices = self.history.take_error();
        }
    }

    fn save_before_switch(&mut self) {
        if self.config.auto_save_on_switch && self.active == 0 {
            self.queue_autosave();
        }
    }
    fn queue_autosave(&mut self) {
        if self.collaboration.copy_busy() {
            return;
        }
        let b = &self.buffers[0];
        let Some(path) = b.path.clone() else { return };
        if self.collaboration.guest()
            || self
                .deferred_saves
                .iter()
                .any(|rope| rope.is_instance(b.rope()))
            || !self.config.auto_save
            || self.figure.is_some()
            || !b.dirty
            || b.review_snapshot
            || b.kind != BufferKind::Tex
        {
            return;
        }
        if self.collaboration.owns(&path) {
            // The host is the sole project writer. Wait for its SAVE ack
            // before marking the buffer clean and queuing a build.
            if b.shared_id().is_some() {
                self.save(0);
            }
            return;
        }
        if b.changed_on_disk() {
            self.build_status = Some(self.strings.disk_changed.clone());
            return;
        }
        let rope = b.rope().clone();
        if self
            .saving
            .iter()
            .any(|job| job.path == path && job.rope.is_instance(&rope))
        {
            return;
        }
        let (tx, result) = std::sync::mpsc::channel();
        let job = PendingSave {
            path: path.clone(),
            rope: rope.clone(),
            result,
        };
        std::thread::spawn(move || {
            let staged =
                crate::files::writer_lock::ProjectWriter::local(&path).and_then(|_writer| {
                    crate::files::stage_document(&path, |file| {
                        let mut writer = std::io::BufWriter::new(file);
                        rope.write_to(&mut writer)?;
                        std::io::Write::flush(&mut writer)
                    })
                });
            let _ = tx.send(staged);
        });
        self.saving.push(job);
    }
    fn poll_saves(&mut self, ctx: &Context) {
        for i in (0..self.saving.len()).rev() {
            let staged = match self.saving[i].result.try_recv() {
                Ok(result) => result,
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(30));
                    continue;
                }
                Err(_) => Err(std::io::Error::other("Auto-save worker stopped")),
            };
            let job = self.saving.swap_remove(i);
            if self.collaboration.owns(&job.path) {
                continue;
            }
            // Only publish if the same revision is still dirty, even after tab reordering.
            let Some(index) = self.buffers.iter().position(|b| {
                b.dirty
                    && !b.review_snapshot
                    && b.path.as_ref() == Some(&job.path)
                    && b.rope().is_instance(&job.rope)
            }) else {
                continue;
            };
            if self.buffers[index].changed_on_disk() {
                self.build_status = Some(self.strings.disk_changed.clone());
                continue;
            }
            let result = staged
                .and_then(|file| {
                    let _writer = crate::files::writer_lock::ProjectWriter::local(&job.path)?;
                    file.publish()
                })
                .and_then(|_| self.buffers[index].finish_save(job.path));
            match result {
                Ok(()) => {
                    if index == 0 {
                        self.resolve_document();
                    }
                    self.after_save(index);
                    if let Some(recovery) = &mut self.recovery
                        && let Err(e) = recovery.update(&self.buffers, true)
                    {
                        self.recovery_error(e);
                    }
                }
                Err(e) => self.report(&self.strings.save_error.clone(), &e.to_string()),
            }
        }
    }
    fn autosave(&mut self, ctx: &Context) {
        self.deferred_saves.retain(|rope| {
            self.buffers
                .iter()
                .any(|b| b.dirty && rope.is_instance(b.rope()))
        });
        if self.collaboration.copy_busy() {
            return;
        }
        if self.figure.is_none() {
            self.collaboration
                .sync_buffers(&mut self.buffers, self.active, &mut self.tabstops);
        }
        let away = !ctx.input(|i| i.focused) || self.show_pdf && PdfView::focused(ctx);
        if away && !self.focus_away && self.config.auto_save_on_focus_lost && self.active == 0 {
            self.queue_autosave();
        }
        self.focus_away = away;
        let b = &self.buffers[0];
        if self.figure.is_some()
            || self.collaboration.guest()
            || !self.config.auto_save
            || !self.config.auto_save_on_pause
            || b.review_snapshot
            || !b.dirty
            || b.path.is_none()
            || b.kind != BufferKind::Tex
        {
            self.autosave = None;
            return;
        }
        if self
            .autosave
            .as_ref()
            .is_none_or(|(rope, _)| !rope.is_instance(b.rope()))
        {
            self.autosave = Some((b.rope().clone(), std::time::Instant::now()));
        }
        let elapsed = self.autosave.as_ref().unwrap().1.elapsed();
        if let Some(wait) =
            std::time::Duration::from_millis(self.config.auto_save_delay_ms).checked_sub(elapsed)
        {
            ctx.request_repaint_after(wait);
        } else if self.notices.is_none() {
            self.queue_autosave();
            self.autosave = None;
        }
    }
    fn statusline(&mut self, ui: &mut Ui) -> bool {
        let mut dropup_open = false;
        let buffer = self.active();
        let vim = self.config.editor_mode == "vim";
        let style = ui::styles::active(&self.config);
        let terminal = style.terminal_labels();
        let strings = &self.strings;
        // lualine speaks `NORMAL` / `[COMPILER]` / `12:4`; VS Code speaks
        // `Vim: Normal` / `LuaLaTeX` / `Ln 12, Col 4`.
        let modes = if terminal {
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
        };
        let workflow = if self.config.inline_preview {
            "FAST"
        } else {
            "COMPILER"
        };
        let workflow = if terminal {
            format!("[{workflow}]")
        } else {
            workflow.into()
        };
        let palette = crate::theme::palette(&self.config);
        let badges = |ui: &mut Ui| {
            let mut action = None;
            ui::status_bar::collaborators(ui, self.collaboration.count(), &self.config);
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
                go_back =
                    ui::widgets::tool_text(ui, &self.config, &self.strings.back_to_tex).clicked();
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
            if buffer.kind == BufferKind::Tex
                && (!terminal || ui.available_width() >= reserve + 9. * self.config.ui_font_size)
            {
                (chosen, recipe, dropup_open) = ui::status_bar::actions(
                    ui,
                    &self.strings,
                    &self.config,
                    &self.bindings,
                    self.build.is_some(),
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
            if buffer.kind == BufferKind::Tex {
                style.status_divider(ui, palette);
            }
            if self.config.git_mode() == config::GitMode::Advanced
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
                // Left items get only the room the right items left over and
                // are clipped there, so they never draw over `Ln X, Col Y`.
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
        if recipe.is_some() {
            self.build(ui.ctx(), runner::BuildMode::Full, recipe);
        }
        if problems {
            if self.config.show_problems_panel && self.compiler_tab {
                self.compiler_tab = false;
            } else {
                self.action(Action::Problems, ui.ctx());
            }
        }
        if go_back {
            self.action(Action::BackToTex, ui.ctx());
        }
        dropup_open
    }

    fn editor(&mut self, ui: &mut Ui) {
        let interactive = !self.collaboration.merging() && !self.modal_open();
        let id = self.editor_id();
        let mut sync_click = None;
        let buffer = &mut self.buffers[self.active];
        let kind = buffer.kind;
        if let Some(find) = &mut self.find
            && find.show(
                ui,
                buffer,
                &self.strings,
                &mut self.reveal_cursor,
                &self.config,
            )
        {
            self.find = None;
            self.focus_editor = true;
        }
        if kind != BufferKind::Tex {
            let help = if kind == BufferKind::Recipes {
                &self.strings.recipes_help
            } else if kind == BufferKind::Themes {
                &self.strings.themes_help
            } else if kind == BufferKind::Keybinds {
                &self.strings.keys_help
            } else {
                &self.strings.snippets_help
            };
            self.help_banner_expanded =
                ui::widgets::info_badge(ui, &self.config, &self.strings.help_button, help);
            if self.help_banner_expanded {
                ui.label(RichText::new(help).small());
            }
        }
        self.editor_rect = ui.available_rect_before_wrap();
        let palette = crate::theme::palette(&self.config);
        let foreground = crate::theme::palette(&self.config).fg;
        let font = FontId::new(self.config.editor_font_size, self.font.clone());
        let mut view = crate::editor::folding::Projection::new(buffer);
        let show_numbers = self.config.line_numbers;
        let gutter = if show_numbers {
            ui.painter()
                .layout_no_wrap(
                    "0".repeat(buffer.rope().len_lines().to_string().len().max(3)),
                    font.clone(),
                    foreground,
                )
                .size()
                .x
                .max(self.config.line_number_min_width)
        } else {
            0.
        };
        let number_width = if show_numbers { gutter + 6. } else { 0. };
        // Keep the text column fixed when the first fold becomes available.
        let review_width = if buffer.shared_id().is_some() {
            17.
        } else {
            0.
        };
        let gutter = number_width + review_width + if kind == BufferKind::Tex { 13. } else { 0. };
        // Hover scrollbars cover content when expanded. Reserve their full
        // width too, and leave room for the snapped right-hand stroke.
        let bar = if matches!(self.config.scrollbar_mode.as_str(), "always" | "hover") {
            self.config.scrollbar_width + 8.
        } else {
            0.
        };
        let pixel = 1. / ui.ctx().pixels_per_point();
        let content = self.editor_rect.intersect(ui.clip_rect());
        let width = ((content.width() - gutter - bar - 10. - pixel) / pixel)
            .floor()
            .max(1.)
            * pixel;
        let style = crate::preview::renderer::Style {
            left: [
                &self.config.equation_alignment,
                &self.config.title_alignment,
                &self.config.author_alignment,
                &self.config.date_alignment,
                &self.config.caption_alignment,
            ]
            .map(|a| a == "left"),
            comment_opacity: self.config.fast_comment_opacity,
            project_revision: self.project.revision,
            files: &self.project.entries,
            palette,
            font: font.clone(),
            wrap: self.config.word_wrap,
            strings: &self.strings,
            root: self
                .project
                .main_tex
                .as_deref()
                .and_then(Path::parent)
                .or(self.project.project_root.as_deref()),
            parent: buffer
                .path
                .as_ref()
                .and_then(|p| p.parent())
                .map(Path::to_owned),
        };
        let cards =
            if self.loaded.fast && self.config.inline_preview && self.config.fast_render_enabled {
                self.fast_preview.get_or_insert_default().project_cards(
                    buffer,
                    &mut view,
                    self.project.revision,
                )
            } else {
                Default::default()
            };
        let wrap = self.config.word_wrap;
        let cache = &mut self.layout_cache;
        cache.comment_opacity = Some(self.config.fast_comment_opacity);
        let mut offset = cache.prepare(
            ui,
            buffer,
            &view,
            if wrap { width } else { f32::INFINITY },
            &font,
            palette,
        );
        let show_numbers = self.config.line_numbers;
        let reveal_cursor = std::mem::take(&mut self.reveal_cursor);
        // ScrollArea owns the offset. Apply key repeats once, after prepare has
        // restored the HeightMap anchor and before selecting the visible rows.
        let rows = std::mem::take(&mut self.scroll_rows);
        if rows != 0 && !reveal_cursor {
            offset = Some(scroll_editor_viewport(
                offset.unwrap_or(cache.scroll),
                rows as f32 * cache.base_height(),
                cache.height(),
                content.height(),
            ));
        }
        let now = ui.input(|i| i.time);
        if reveal_cursor {
            self.caret_steady_until = now + 0.55;
        }
        let hover_scroll = self.config.scrollbar_mode == "hover";
        if hover_scroll {
            ui::widgets::hover_scrollbar(ui, self.config.scrollbar_width);
        } else {
            ui.spacing_mut().scroll.floating = false;
            ui.spacing_mut().scroll.bar_width = self.config.scrollbar_width;
        }
        if reveal_cursor {
            let cursor_line = view.display_line(buffer.line());
            let cursor_y = cache.top(cursor_line);
            let bottom = cache.top(cursor_line + 1);
            let height = content.height();
            if bottom <= cache.scroll || cursor_y >= cache.scroll + height {
                offset = Some(
                    if cursor_y >= cache.scroll + height
                        && cursor_y <= cache.scroll + height + cache.base_height()
                    {
                        (bottom - height).max(0.)
                    } else {
                        (cursor_y - height * 0.4).max(0.)
                    },
                );
            } else if bottom - cursor_y <= cache.base_height() + pixel
                && bottom > cache.scroll + height
            {
                offset = Some((bottom - height).max(0.));
            }
        }
        let mut scroll_area = egui::ScrollArea::new([!wrap, true])
            .id_salt(id)
            .animated(false)
            .wheel_scroll_multiplier(vec2(1., 1.75))
            .scroll_bar_visibility(if self.config.scrollbar_mode == "always" {
                egui::scroll_area::ScrollBarVisibility::AlwaysVisible
            } else if hover_scroll {
                egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded
            } else {
                egui::scroll_area::ScrollBarVisibility::AlwaysHidden
            })
            .auto_shrink([false, false]);
        if reveal_cursor && self.sync_highlight.is_some() {
            let line = view.display_line(buffer.line());
            offset = Some(
                ((cache.top(line) + cache.top(line + 1) - self.editor_rect.height()) * 0.5).max(0.),
            );
        }
        if let Some(y) = offset {
            scroll_area = scroll_area.vertical_scroll_offset(
                y.min((cache.height() - self.editor_rect.height()).max(0.)),
            );
        }
        let scroll_result = scroll_area.show_viewport(ui, |ui, viewport| {
            let origin = ui.max_rect().min;
            let clip = ui
                .clip_rect()
                .intersect(viewport.translate(origin.to_vec2()))
                .intersect(content);
            // The scroll area's content can be wider than the pane. Measure
            // bounded blocks against the visible column even with wrap off.
            let width = width.min(
                ((clip.right() - origin.x - gutter - 10. - pixel) / pixel)
                    .floor()
                    .max(1.)
                    * pixel,
            );
            let range = cache.range(viewport);
            let first = view.source_line(range.start);
            let end = view.source_line(range.end);
            let from = cards.partition_point(|c| c.end < first);
            let to = cards.partition_point(|c| c.start < end);
            let mut visible_cards = cards[from..to].to_vec();
            if !visible_cards.is_empty()
                && let Some(preview) = &mut self.fast_preview
            {
                preview.measure(ui, &mut visible_cards, &style, width, cache.base_height());
            }
            let anchor = cache.at(viewport.top());
            let anchor_top = cache.top(anchor);
            let galley = cache.layout(ui, buffer, &view, range.clone(), &font, &visible_cards);
            // Correct newly measured rows above the viewport without moving the visible anchor.
            let correction = cache.top(anchor) - anchor_top;
            if correction.abs() > 0.01 {
                ui.scroll_with_delta_animation(
                    vec2(0., -correction),
                    egui::style::ScrollAnimation::none(),
                );
            }
            let mut text = std::borrow::Cow::Borrowed(galley.text());
            view.window(buffer.rope().line_to_char(first), text.chars().count());
            let selection = CCursorRange {
                primary: CCursor::new(view.visible(buffer.cursor)),
                secondary: CCursor::new(view.visible(buffer.selection.unwrap_or(buffer.cursor))),
                h_pos: None,
            };
            let mut state = egui::TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
            state.cursor.set_char_range(Some(selection));
            egui::TextEdit::store_state(ui.ctx(), id, state);
            let mut layouter = |_: &Ui, _: &dyn egui::TextBuffer, _: f32| galley.clone();
            ui.set_height(cache.height());
            if !wrap {
                ui.set_min_width(gutter + cache.extent + self.config.cursor_width.max(pixel) + 4.);
            }
            let mut rect = ui.max_rect();
            rect.min.y = origin.y + cache.top(range.start) - correction;
            rect.max.y = rect.min.y + galley.size().y;
            ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
                ui.set_clip_rect(clip);
                let left = ui.cursor().left();
                let line_shape = ui.painter().add(egui::Shape::Noop);
                let guide = self
                    .config
                    .show_column_guide
                    .then(|| ui.painter().add(egui::Shape::Noop));
                let output = ui
                    .horizontal_top(|ui| {
                        ui.visuals_mut().text_cursor.stroke = egui::Stroke::NONE;
                        ui.visuals_mut().text_cursor.blink = false;
                        ui.add_space(gutter);
                        let width = ui.available_width();
                        egui::TextEdit::multiline(&mut text)
                            .id(id)
                            .font(font.clone())
                            .frame(UiFrame::new())
                            .interactive(interactive)
                            .event_filter(egui::EventFilter {
                                tab: true,
                                horizontal_arrows: true,
                                vertical_arrows: true,
                                escape: true,
                            })
                            .margin(Margin::ZERO)
                            .desired_width(width)
                            .desired_rows(1)
                            .layouter(&mut layouter)
                            .show(ui)
                    })
                    .inner;
                if let Some(guide) = guide {
                    let cell = ui.fonts_mut(|fonts| fonts.glyph_width(&font, '0'));
                    let x = output.galley_pos.x + self.config.column_guide_position as f32 * cell;
                    ui.painter().set(
                        guide,
                        egui::Shape::line_segment(
                            [pos2(x, clip.top()), pos2(x, clip.bottom())],
                            (self.config.column_guide_width, palette.border),
                        ),
                    );
                }
                let mut blank = clip;
                blank.min.y = blank
                    .top()
                    .max(output.galley_pos.y + output.galley.size().y);
                let (pressed, down, released, pointer, moving) = ui.input(|i| {
                    (
                        i.pointer.primary_pressed(),
                        i.pointer.primary_down(),
                        i.pointer.primary_released(),
                        i.pointer.interact_pos(),
                        i.pointer.is_decidedly_dragging(),
                    )
                });
                if pressed || !interactive || !(down || released) {
                    self.selection_drag = None;
                }
                let canvas_top = output.galley_pos.y - cache.top(range.start);
                let card_at = |point: Pos2| {
                    let line = view.source_line(cache.at(point.y - canvas_top));
                    let card = visible_cards
                        .get(visible_cards.partition_point(|c| c.end < line))
                        .filter(|c| c.start <= line)?;
                    let top = cache.top(view.display_line(card.start));
                    let height = cache.top(view.display_line(card.end) + 1) - top;
                    Some((
                        card,
                        point - pos2(output.galley_pos.x, canvas_top + top),
                        height,
                    ))
                };
                if let Some((owner, anchor, captured)) = self.selection_drag
                    && owner == id
                    && (captured || moving)
                    && let Some(pos) = pointer
                    && clip.is_positive()
                {
                    self.selection_drag = Some((id, anchor, true));
                    let (point, speed) = crate::editor::buffer::drag_target(clip, pos);
                    let cursor = output.galley.cursor_from_pos(point - output.galley_pos);
                    let position = card_at(point)
                        .and_then(|(card, local, height)| card.accent_target(buffer, local, height))
                        .unwrap_or_else(|| view.source(usize::from(cursor.index)));
                    buffer.drag_to(anchor, position);
                    if speed != 0. && down {
                        ui.scroll_with_delta_animation(
                            vec2(
                                0.,
                                speed * ui.input(|i| (i.stable_dt * 60.).clamp(0.25, 2.)),
                            ),
                            egui::style::ScrollAnimation::none(),
                        );
                        ui.ctx().request_repaint();
                    }
                } else if interactive
                    && end == buffer.rope().len_lines()
                    && blank.is_positive()
                    && ui
                        .interact(blank, id.with("after_text"), egui::Sense::click())
                        .clicked()
                {
                    buffer.move_to(buffer.line_end(end - 1), false);
                    output.response.request_focus();
                    self.reveal_cursor = true;
                    ui.ctx().request_repaint();
                } else if (output.response.dragged()
                    || output.response.is_pointer_button_down_on()
                    || (output.response.clicked()
                        && (!view.preview || ui.input(|i| i.pointer.primary_pressed()))))
                    && let Some(range) = output.state.cursor.char_range()
                {
                    buffer.cursor = view
                        .source(usize::from(range.primary.index))
                        .min(buffer.len());
                    buffer.cursor = buffer.cursor.min(buffer.line_end(buffer.line()));
                    buffer.selection = (!range.is_empty()).then_some(
                        buffer
                            .selection
                            .filter(|i| !view.contains(*i) && output.response.dragged())
                            .unwrap_or_else(|| {
                                view.source(usize::from(range.secondary.index))
                                    .min(buffer.len())
                            }),
                    );
                }
                if pressed && interactive && output.response.is_pointer_button_down_on() {
                    self.selection_drag =
                        Some((id, buffer.selection.unwrap_or(buffer.cursor), false));
                    output.response.request_focus();
                }
                if released {
                    self.selection_drag = None;
                }
                if interactive
                    && kind == BufferKind::Tex
                    && (output.response.double_clicked()
                        || output.response.clicked() && ui.input(|i| i.modifiers.ctrl))
                    && let Some(pos) = output.response.interact_pointer_pos()
                {
                    let cursor = output.galley.cursor_from_pos(pos - output.galley_pos);
                    let index = card_at(pos)
                        .and_then(|(card, local, height)| card.accent_target(buffer, local, height))
                        .unwrap_or_else(|| view.source(usize::from(cursor.index)))
                        .min(buffer.len());
                    if let Some(path) = buffer.path.clone() {
                        sync_click = Some((path, index));
                    }
                }
                if let Some((span, time)) = &self.sync_highlight {
                    let alpha = (1. - (now - *time) / 1.4) as f32;
                    if alpha <= 0. || span.end > buffer.len() {
                        self.sync_highlight = None;
                    } else if view.contains(span.start) {
                        let fill = palette.accent.gamma_multiply(0.42 * alpha);
                        let start = view.visible(span.start);
                        if span.is_empty() {
                            let caret = output.galley.pos_from_cursor(CCursor::new(start));
                            ui.painter().rect_filled(
                                caret.translate(output.galley_pos.to_vec2()).expand(1.),
                                2.,
                                fill,
                            );
                        } else {
                            paint_editor_span(
                                ui.painter(),
                                &output,
                                start..view.visible(span.end),
                                2,
                                fill,
                            );
                        }
                        ui.ctx().request_repaint();
                    }
                }
                for card in &visible_cards {
                    let top = canvas_top + cache.top(view.display_line(card.start));
                    let bottom = canvas_top + cache.top(view.display_line(card.end) + 1);
                    let rect = Rect::from_min_size(
                        pos2(output.galley_pos.x, top),
                        vec2(
                            if card.bounded() {
                                width
                            } else {
                                width.max(card.width())
                            },
                            bottom - top,
                        ),
                    );
                    card.paint(ui, rect, &self.config);
                }
                if interactive
                    && let Some(pointer) = ui.input(|i| i.pointer.interact_pos())
                    && ui.rect_contains_pointer(clip)
                    && pointer.x >= output.galley_pos.x
                    && pointer.y >= canvas_top
                    && pointer.y < canvas_top + cache.height()
                    && pressed
                    && let Some((card, local, height)) = card_at(pointer)
                {
                    let jump = card.source_target(local.y, height);
                    let target = jump.unwrap_or(card.start);
                    let cell = ui
                        .painter()
                        .layout_no_wrap("0".into(), font.clone(), palette.fg)
                        .size()
                        .x
                        .max(1.);
                    let column = ((pointer.x - output.galley_pos.x) / cell).floor() as usize;
                    let column = if jump.is_some() { 0 } else { column };
                    let target = target.min(buffer.rope().len_lines() - 1);
                    let position = card
                        .accent_target(buffer, local, height)
                        .unwrap_or_else(|| {
                            (buffer.rope().line_to_char(target) + column)
                                .min(buffer.line_end(target))
                        });
                    if ui.input(|i| i.modifiers.ctrl)
                        && let Some(path) = buffer.path.clone()
                    {
                        sync_click = Some((path, position));
                    }
                    buffer.move_to(position, ui.input(|i| i.modifiers.shift));
                    self.selection_drag =
                        Some((id, buffer.selection.unwrap_or(buffer.cursor), false));
                    self.focus_editor = true;
                    self.reveal_cursor = true;
                    ui.ctx().request_repaint();
                }
                if interactive && self.config.editor_mode == "vim" {
                    let dragging = output.response.dragged_by(egui::PointerButton::Primary)
                        || output
                            .response
                            .drag_stopped_by(egui::PointerButton::Primary);
                    let click = ui.input(|i| {
                        i.pointer.primary_pressed()
                            && !i.modifiers.shift
                            && i.pointer
                                .interact_pos()
                                .is_some_and(|p| clip.contains(p) && p.x >= output.galley_pos.x)
                    }) && ui.rect_contains_pointer(clip);
                    if dragging || click {
                        self.vim.pointer_selection(buffer, dragging);
                        self.tabstops = None;
                    }
                }
                let caret = output
                    .galley
                    .pos_from_cursor(CCursor::new(view.visible(buffer.cursor)))
                    .translate(output.galley_pos.to_vec2());
                let mut row = ui.clip_rect();
                let mut caret_paint = None;
                row.min.y = caret.top();
                row.max.y = caret.bottom();
                if view.contains(buffer.cursor) {
                    ui.painter()
                        .set(line_shape, egui::Shape::rect_filled(row, 0., palette.line));
                    // Use the same focus owner as handle_input. Response::has_focus
                    // also requires native window activation, which can lag egui focus.
                    if interactive && ui.memory(|m| m.has_focus(id)) && !view.hidden(buffer.cursor)
                    {
                        if output.response.gained_focus() || pressed || output.response.dragged() {
                            self.caret_steady_until = now + 0.55;
                        }
                        if buffer.selected().is_empty()
                            && let Some(copilot) = &self.copilot
                        {
                            copilot.paint(ui, buffer, caret, &font, palette);
                        }
                        let phase = (now - self.caret_steady_until).max(0.) % 1.;
                        let blink = self.config.cursor_blink && ui.input(|i| i.focused);
                        if blink {
                            let delay = (self.caret_steady_until - now).max(0.)
                                + if phase < 0.5 { 0.5 - phase } else { 1. - phase };
                            ui.ctx()
                                .request_repaint_after(std::time::Duration::from_secs_f64(delay));
                        }
                        if !blink || phase < 0.5 {
                            let cell = ui.fonts_mut(|fonts| fonts.glyph_width(&font, '0'));
                            let pixel = 1. / ui.ctx().pixels_per_point();
                            let mode = if self.config.editor_mode == "vim" {
                                self.vim.mode
                            } else if self.standard.overwrite {
                                VimMode::Replace
                            } else {
                                VimMode::Insert
                            };
                            let block = matches!(mode, VimMode::Normal | VimMode::Visual);
                            let underline = mode == VimMode::Replace;
                            let next = output
                                .galley
                                .pos_from_cursor(CCursor::new(view.visible(buffer.cursor) + 1))
                                .translate(output.galley_pos.to_vec2());
                            let glyph_width = next.left() - caret.left();
                            let cell = if next.top() == caret.top() && glyph_width > 0. {
                                glyph_width
                            } else {
                                cell
                            };
                            let width = if block || underline {
                                cell
                            } else {
                                (self.config.cursor_width / pixel).round().max(1.) * pixel
                            };
                            let color = self
                                .config
                                .cursor_color
                                .map(|[r, g, b, a]| {
                                    egui::Color32::from_rgba_unmultiplied(r, g, b, a)
                                })
                                .filter(|c| c.a() > 0)
                                .unwrap_or(palette.cursor);
                            let color = if color.a() == 0
                                || color.to_opaque() == palette.line.to_opaque()
                                || color.to_opaque() == palette.bg.to_opaque()
                            {
                                palette.fg.to_opaque()
                            } else {
                                color.to_opaque()
                            };
                            let height = if underline {
                                2. * pixel
                            } else {
                                caret.height().max(pixel)
                            };
                            let top = if underline {
                                caret.bottom() - height
                            } else {
                                caret.top()
                            };
                            let rect = Rect::from_min_size(
                                pos2(
                                    if caret.left() <= clip.right() {
                                        ((caret.left() / pixel).round() * pixel)
                                            .min(clip.right() - width)
                                    } else {
                                        caret.left()
                                    },
                                    top,
                                ),
                                vec2(width, height),
                            );
                            caret_paint = Some((
                                rect,
                                color,
                                block && glyph_width > 0. && next.top() == caret.top(),
                            ));
                        }
                    }
                }
                self.analyzer
                    .paint(ui, &output, buffer.cursor, &view, palette);
                ui::problems_panel::paint(
                    ui,
                    &output,
                    &view,
                    buffer,
                    &self.issues,
                    &self.strings,
                    palette,
                );
                if let Some(menu) = &self.completion
                    && view.contains(buffer.cursor)
                    && interactive
                    && output.response.has_focus()
                    && let Some(index) = menu.show(ui.ctx(), caret.left_bottom(), palette)
                {
                    menu.accept(buffer, self.config.indent_width, index, &mut self.tabstops);
                    self.completion = crate::editor::autocomplete::Completion::environment(buffer);
                    self.focus_editor = true;
                    self.reveal_cursor = true;
                    ui.ctx().request_repaint();
                }
                if self.find.is_some()
                    && (view.contains(buffer.cursor)
                        || buffer.selection.is_some_and(|i| view.contains(i)))
                    && !output.response.has_focus()
                    && !buffer.selected().is_empty()
                {
                    let range = buffer.selected();
                    paint_editor_span(
                        ui.painter(),
                        &output,
                        view.visible(range.start)..view.visible(range.end),
                        1,
                        palette.accent.gamma_multiply(0.35),
                    );
                }
                let painter = ui.painter().with_clip_rect(clip);
                for peer in self.collaboration.cursors(buffer) {
                    let [r, g, b] = peer.accent;
                    let color = egui::Color32::from_rgb(r, g, b);
                    if let Some(anchor) = peer.selection {
                        let range = view.visible(anchor.min(peer.cursor))
                            ..view.visible(anchor.max(peer.cursor));
                        paint_editor_span(&painter, &output, range, 1, color.gamma_multiply(0.24));
                    }
                    if !view.contains(peer.cursor) || view.hidden(peer.cursor) {
                        continue;
                    }
                    let caret = output
                        .galley
                        .pos_from_cursor(CCursor::new(view.visible(peer.cursor)))
                        .translate(output.galley_pos.to_vec2());
                    if !clip.intersects(caret.expand(1.)) {
                        continue;
                    }
                    painter.line_segment([caret.left_top(), caret.left_bottom()], (2., color));
                    let ink = if u32::from(r) * 3 + u32::from(g) * 6 + u32::from(b) > 1400 {
                        egui::Color32::BLACK
                    } else {
                        egui::Color32::WHITE
                    };
                    let name =
                        painter.layout_no_wrap(peer.display_name, FontId::proportional(10.), ink);
                    let size = name.size() + vec2(6., 2.);
                    if size.x > clip.width() || size.y > clip.height() {
                        continue;
                    }
                    let end = buffer.line_end(buffer.rope().char_to_line(peer.cursor));
                    let line_end = output
                        .galley
                        .pos_from_cursor(CCursor::new(view.visible(end)))
                        .translate(output.galley_pos.to_vec2());
                    let after = line_end.right().max(caret.right()) + 6.;
                    let pos = if after + size.x <= clip.right()
                        && (line_end.top() - caret.top()).abs() < 1.
                    {
                        pos2(after, caret.center().y - size.y / 2.)
                    } else {
                        pos2(
                            caret.left(),
                            if caret.top() - size.y >= clip.top() {
                                caret.top() - size.y
                            } else {
                                caret.bottom()
                            },
                        )
                    };
                    let pos = pos.clamp(clip.min, clip.max - size);
                    painter.rect_filled(Rect::from_min_size(pos, size), 2., color);
                    painter.galley(pos + vec2(3., 1.), name, ink);
                }
                if reveal_cursor
                    && view.contains(buffer.cursor)
                    && correction.abs() <= 0.01
                    && !clip.contains_rect(caret.expand2(vec2(pixel, 0.)))
                {
                    ui.scroll_to_rect_animation(
                        caret.expand(3.0),
                        None,
                        egui::style::ScrollAnimation::none(),
                    );
                }
                if reveal_cursor && correction.abs() > 0.01 {
                    self.reveal_cursor = true;
                    ui.ctx().request_repaint();
                }
                let mut toggle = None;
                let painter = ui.painter();
                let clip = painter.clip_rect();
                let cursor_line = buffer.line();
                let mut marks = std::collections::BTreeMap::new();
                let writable = self.collaboration.review_writable(buffer);
                for thread in buffer.reviews() {
                    let line = thread
                        .span
                        .as_ref()
                        .map_or(0, |span| buffer.rope().char_to_line(span.start));
                    let row = view.display_line(line);
                    let mark = marks.entry(row).or_insert(0_u8);
                    *mark = (*mark).max(if thread.span.is_none() {
                        3
                    } else if thread.resolved {
                        1
                    } else {
                        2
                    });
                    if let Some(span) = thread.span
                        && !thread.resolved
                        && !view.hidden(span.start)
                    {
                        paint_editor_span(
                            painter,
                            &output,
                            view.visible(span.start)..view.visible(span.end),
                            1,
                            palette.fg.gamma_multiply(0.13),
                        );
                    }
                }
                let mut preview_review = None;
                let review_style = ui::styles::active(&self.config);
                for displayed in range.clone() {
                    let index = view.source_line(displayed);
                    let y = canvas_top + cache.top(displayed);
                    if y > clip.bottom() {
                        break;
                    }
                    if y + cache.base_height() < clip.top() {
                        continue;
                    }
                    if show_numbers {
                        let number = if self.config.relative_line_numbers && index != cursor_line {
                            index.abs_diff(cursor_line)
                        } else {
                            index + 1
                        };
                        painter.text(
                            pos2(left + number_width - 6., y),
                            egui::Align2::RIGHT_TOP,
                            number.to_string(),
                            font.clone(),
                            if index == cursor_line {
                                palette.muted.lerp_to_gamma(palette.fg, 0.32)
                            } else {
                                palette.muted
                            },
                        );
                    }
                    if let Some(file) = buffer.shared_id()
                        && (writable || marks.contains_key(&displayed))
                    {
                        let hit = Rect::from_min_size(
                            pos2(left + number_width + 13., y),
                            vec2(review_width, cache.base_height()),
                        );
                        let response =
                            ui.interact(hit, id.with(("review", index)), egui::Sense::click());
                        let glyph = match marks.get(&displayed) {
                            Some(3) => "!",
                            Some(2) => review_style.symbol("●", "*"),
                            Some(1) => review_style.symbol("○", "o"),
                            _ if response.hovered() || index == cursor_line => "+",
                            _ => "",
                        };
                        painter.text(
                            hit.center(),
                            egui::Align2::CENTER_CENTER,
                            glyph,
                            font.clone(),
                            palette.fg,
                        );
                        if response.clicked() {
                            self.collaboration.open_review(file, index, hit.right_top());
                        } else if response.hovered() && marks.contains_key(&displayed) {
                            preview_review = Some((index, hit.right_top()));
                        } else if !marks.contains_key(&displayed) {
                            response.on_hover_text("Review selection or line");
                        }
                    }
                    if let Some(end) = view.folds.get(&index) {
                        let collapsed = buffer.collapsed.contains(&index);
                        let hit = Rect::from_min_size(
                            pos2(left + number_width, y),
                            vec2(13., cache.base_height()),
                        );
                        let control = ui
                            .interact(hit, id.with(("fold", index)), egui::Sense::click())
                            .on_hover_cursor(CursorIcon::PointingHand);
                        let marker = Rect::from_center_size(hit.center(), egui::Vec2::splat(11.));
                        if control.hovered() && !collapsed {
                            let bottom = canvas_top + cache.top(view.display_line(*end) + 1);
                            painter.vline(
                                marker.center().x,
                                marker.bottom()..=bottom.min(clip.bottom()),
                                (1., palette.accent.gamma_multiply(0.55)),
                            );
                        }
                        use ui::widgets::Marker;
                        ui::widgets::marker(
                            painter,
                            &control,
                            &self.config,
                            if collapsed {
                                Marker::Plus
                            } else {
                                Marker::Minus
                            },
                        );
                        if control.clicked() {
                            toggle = Some(index)
                        }
                        if collapsed {
                            let label = self
                                .strings
                                .folded
                                .replace("{count}", &(end - index).to_string());
                            let galley = painter.layout_no_wrap(
                                label,
                                FontId::proportional(
                                    self.config.ui_font_size.min(cache.base_height() * 0.8),
                                ),
                                palette.accent,
                            );
                            let anchor = output
                                .galley
                                .pos_from_cursor(CCursor::new(view.visible(buffer.line_end(index))))
                                .translate(output.galley_pos.to_vec2());
                            let pos = pos2(
                                (anchor.right() + 10.).min(clip.right() - galley.size().x - 5.),
                                anchor.top(),
                            );
                            let pill =
                                Rect::from_min_size(pos, galley.size()).expand2(vec2(4., 1.));
                            painter.rect_filled(pill, 4., palette.surface);
                            painter.galley(pos, galley, palette.accent);
                            if ui
                                .interact(pill, id.with(("pill", index)), egui::Sense::click())
                                .clicked()
                            {
                                toggle = Some(index)
                            }
                        }
                    }
                }
                self.collaboration.review_overlay(
                    ui.ctx(),
                    &self.config,
                    buffer,
                    preview_review,
                    |line| view.display_line(line),
                );
                // A right-aligned fold label and diagnostic overlays can cover
                // the insertion point. Keep it last on the editor layer.
                if let Some((rect, color, redraw_glyph)) = caret_paint {
                    painter.rect_filled(rect, 0., color);
                    if redraw_glyph {
                        let foreground = if egui::Rgba::from(color).intensity() > 0.18 {
                            egui::Color32::BLACK
                        } else {
                            egui::Color32::WHITE
                        };
                        painter
                            .with_clip_rect(rect)
                            .galley_with_override_text_color(
                                output.galley_pos,
                                output.galley.clone(),
                                foreground,
                            );
                    }
                }
                if let Some(line) = toggle {
                    buffer.move_to(buffer.line_end(line), false);
                    buffer.toggle_fold();
                    self.focus_editor = true;
                    ui.ctx().request_repaint();
                }
            });
        });
        cache.scroll = scroll_result.state.offset.y;
        // The editor is drawn after the PDF. egui can surrender focus
        // during TextEdit::show because the click was outside its rect.
        if let Some(target) = self.jumps.focus.take() {
            ui.memory_mut(|m| m.request_focus(target));
        }
        if self.loaded.pdf
            && let Some((path, index)) = sync_click
        {
            self.sync_forward(path, index);
            ui.ctx().request_repaint();
        }
    }

    fn viewed_revision(&self, main: &Path) -> Option<&crate::sync::build_state::Revision> {
        self.revision.as_ref().filter(|rev| rev.main == main)
    }

    fn sync_index(&mut self, pdf: Option<&Path>) -> Option<&crate::compiler::synctex::Index> {
        let main = pdf
            .map(|path| path.with_extension("tex"))
            .or_else(|| self.build_path())?;
        if self.sync_index.as_ref().is_none_or(|(p, _)| p != &main) {
            use crate::compiler::synctex::Index;
            let root = self.project.project_root.as_deref();
            let index = if let Some(revision) = self.viewed_revision(&main) {
                Index::load_revision(revision, root)
            } else {
                Index::load(&main, None, root)
            }
            .ok()?;
            self.sync_index = Some((main, index));
        }
        self.sync_index.as_ref().map(|(_, index)| index)
    }
    fn pdf_action(&mut self, action: PdfAction, ctx: &Context) {
        let Some(pdf) = &mut self.pdf else { return };
        if matches!(
            action,
            PdfAction::Recolor | PdfAction::Invert | PdfAction::Mode
        ) {
            let mut config = self.config.clone();
            pdf.action(action, &mut config);
            self.persist(config, ctx);
        } else {
            pdf.action(action, &mut self.config);
        }
        ctx.request_repaint();
    }
    fn editor_tabs(&mut self, ui: &mut Ui) {
        use ui::tabs::{Action, Tab};
        let mut tabs: Vec<_> = self
            .buffers
            .iter()
            .enumerate()
            .map(|(index, b)| Tab {
                index,
                path: b.path.as_deref(),
                caption: None,
                dirty: b.dirty,
                closable: true,
            })
            .collect();
        tabs.sort_by_key(|tab| tab.path);
        let base = self.buffers.len();
        tabs.extend(self.diffs.views.iter().enumerate().map(|(i, v)| Tab {
            index: base + i,
            path: Some(Path::new(&v.document.relative_path)),
            caption: Some(v.caption()),
            dirty: false,
            closable: true,
        }));
        let Some(action) = ui::tabs::strip(
            ui,
            "editor_tabs",
            &tabs,
            self.project.project_root.as_deref(),
            self.diffs.active.map_or(self.active, |i| base + i),
            &self.config,
            &self.strings,
        ) else {
            return;
        };
        let (index, close) = match action {
            Action::Select(i) => (i, false),
            Action::Close(i) => (i, true),
        };
        if index >= base {
            if close {
                self.close_diff(index - base);
            } else {
                self.diffs.active = Some(index - base);
            }
            return;
        }
        self.diffs.active = None;
        self.focus_editor = true;
        if index != self.active {
            self.cancel_figure();
            if self.buffers[index].kind == BufferKind::Tex {
                self.save_before_switch();
                self.buffers.swap(0, index);
                self.switch(0);
            } else {
                self.switch(index);
            }
        }
        if close {
            self.request(Pending::CloseBuffer, ui.ctx());
        }
    }
    fn clean_build(&mut self) -> io::Result<()> {
        self.sync_index = None;
        self.revision = None;
        self.queued_compile = None;
        if let Some(main) = self.build_path().filter(|p| crate::project::tex(p)) {
            runner::clean_build(&main, self.project.project_root.as_deref())?;
        }
        Ok(())
    }

    fn reset_viewer(&mut self) {
        self.show_pdf = self.loaded.pdf;
        self.viewer.selected = None;
        self.pdf = self.loaded.pdf.then(PdfView::default);
        self.sync_index = None;
    }

    fn compiled_tab(&self) -> Option<PathBuf> {
        self.build_path()
            .filter(|p| crate::project::tex(p))
            .map(|p| p.with_extension("pdf"))
    }
    fn pdf_pane(&mut self, ui: &mut Ui, status_height: f32) -> Rect {
        let resizing = self.split_drag.is_some()
            || self.resize_until.is_some()
            || self.secondary_resize.is_some();
        if self.config.enable_viewer_tabs
            && !self.viewer.tabs(
                ui,
                self.compiled_tab().as_deref(),
                &self.config,
                &self.strings,
            )
        {
            self.show_pdf = false;
            return Rect::NOTHING;
        }
        let source = self.viewer.selected.clone().or_else(|| self.build_path());
        let path = self.viewer.selected.clone().or_else(|| {
            source.as_deref().map(|source| {
                self.viewed_revision(source)
                    .map(|rev| rev.pdf())
                    .unwrap_or_else(|| source.with_extension("pdf"))
            })
        });
        let Some(pdf) = &mut self.pdf else {
            return Rect::NOTHING;
        };
        pdf.host_status = if self.viewer.selected.is_none() {
            self.collaboration.overlay(&self.buffers).map(str::to_owned)
        } else {
            None
        };
        let (canvas, toggle) = pdf.show(
            ui,
            source,
            path.as_deref(),
            self.project.project_root.as_deref(),
            status_height,
            self.settings.as_ref().unwrap_or(&self.config),
            &self.strings,
            &self.bindings,
            resizing,
        );
        use crate::pdf_viewer::ViewerEvent;
        if let Some(event) = toggle {
            match event {
                ViewerEvent::Action(action) => self.pdf_action(action, ui.ctx()),
                ViewerEvent::Reload => self.reset_viewer(),
                ViewerEvent::Inverse(target) => self.sync_inverse(target, ui.ctx()),
                ViewerEvent::External => {
                    if let Some(path) = path.filter(|path| path.is_file()) {
                        let result = open_external_pdf(&path);
                        if let Err(error) = result {
                            self.report(&self.strings.pdf_error.clone(), &error.to_string());
                        }
                    }
                }
            }
        }
        canvas
    }

    fn dialogs(&mut self, ctx: &Context) {
        if self.diffs.discard.is_some() {
            self.confirm_discard(ctx);
            return;
        }
        use ui::dialogs::*;
        if let Some(conflict) = &self.disk_conflict {
            let path = conflict.path.clone();
            self.disk_conflict_dialog(ctx, path);
            return;
        }
        if let Some(action) = self.switch_prompt {
            let modal = modal_shell(
                ctx,
                &self.config,
                "switch-host-project",
                "Stop hosting before switching projects?",
                |ui| {
                    modal_callout(ui, &self.config, true, |ui| {
                        ui.label("Stop & Switch keeps your edits saved locally on disk. It only skips the Git commit and push.");
                    });
                    Footer {
                        danger: "Stop & Switch",
                        cancel: "Cancel",
                        primary: "Stop, Sync & Switch",
                        esc: true,
                        ..Default::default()
                    }
                    .modal_footer(ui, &self.config)
                    .map(|v| match v {
                        Choice::Danger => 1,
                        Choice::Primary => 0,
                        Choice::Cancel => 2,
                    })
                },
            );
            if let Some(choice) = modal.inner.or_else(|| modal.should_close().then_some(2)) {
                self.switch_prompt = None;
                if choice == 2 {
                    self.discard_on_stop = false;
                    self.switch_file = None;
                    if matches!(action, Pending::Join) {
                        self.collaboration.cancel_join();
                    }
                } else {
                    if choice == 0 {
                        if let Some(git) = &mut self.git {
                            git.synced = false;
                        }
                        self.after_sync = Some(action);
                    } else {
                        self.after_merge = Some(action);
                    }
                    self.end_host(choice == 0, ctx);
                }
            }
            return;
        }
        if self.pending.is_none() && self.collaboration.copy_dialog(ctx, &self.config) {
            return;
        }
        let clean = self.build.is_none()
            && self.saving.is_empty()
            && self
                .buffers
                .iter()
                .all(|b| !b.dirty && b.session_created_images.is_empty());

        if self.collaboration.pending().is_some() {
            let modal = modal_shell(
                ctx,
                &self.config,
                "approve-compile",
                "Host compile approval",
                |ui| {
                    modal_callout(ui, &self.config, true, |ui| {
                        ui.label(HOST_WARNING);
                        if self.collaboration.approving_rc() {
                            ui.colored_label(ui.visuals().warn_fg_color,"The project latexmkrc can execute arbitrary Perl on this computer. Approve these contents only if you trust them.");
                        }
                    });
                    Footer {
                        cancel: "Deny",
                        primary: "Allow",
                        esc: true,
                        ..Default::default()
                    }
                    .modal_footer(ui, &self.config)
                    .map(|v| v == Choice::Primary)
                },
            );
            if let Some(allow) = modal.inner {
                self.collaboration.confirm(allow)
            } else if modal.should_close() {
                self.collaboration.confirm(false)
            }
            return;
        }
        if self.collaboration.dialog.is_some() && self.pending.is_none() && self.notices.is_none() {
            let c = &mut self.collaboration;
            let modal = modal_shell(
                ctx,
                &self.config,
                "session-dialog",
                "Join Hosted Project",
                |ui| {
                    if let Some(error) = c.error {
                        ui.colored_label(ui.visuals().warn_fg_color, error);
                    }
                    if c.joining() {
                        ui.label("Connecting and downloading project…");
                    } else {
                        ui.label(format!("Display name · {}", c.name));
                        modal_callout(ui, &self.config, true, |ui| {
                            ui.label("Paste a private texterm:// invite. Use a trusted network.");
                            ui.label("Files download to a temporary folder on disk. Your project stays separate. Unsaved changes you discard won’t be merged.");
                        });
                        ui::dialogs::invite_field(
                            ui,
                            &self.config,
                            &mut c.invite_input,
                            &mut self.invite_visible,
                        );
                    }
                    let choice = Footer {
                        cancel: "Close",
                        esc: true,
                        primary: if c.joining() {
                            ""
                        } else {
                            "Join in temporary folder"
                        },
                        ..Default::default()
                    }
                    .modal_footer(ui, &self.config);
                    if choice == Some(Choice::Primary) && c.begin_join().is_err() {
                        c.error = Some("Invalid collaboration invite.");
                    }
                    choice == Some(Choice::Cancel)
                },
            );
            if modal.inner || modal.should_close() {
                c.dialog = None;
                c.cancel_join();
            }
            return;
        }
        if self.notices.is_none()
            && self.pending.is_none()
            && let Some(recovery) = &mut self.recovery
            && recovery.pending()
        {
            let decision = modal_shell(
                ctx,
                &self.config,
                "recovery",
                &self.strings.recovery_title,
                |ui| {
                    Footer {
                        danger: &self.strings.discard_recovery,
                        primary: &self.strings.restore_unsaved,
                        ..Default::default()
                    }
                    .modal_footer(ui, &self.config)
                    .map(|v| v == Choice::Primary)
                },
            )
            .inner;
            if let Some(restore) = decision {
                // Resolve into a staging copy so even a partially decoded
                // recovery cannot replace the current editor on failure.
                let mut buffers = self.buffers.clone();
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    recovery.resolve(&mut buffers, restore)
                }))
                .unwrap_or_else(|_| Err(io::Error::other("Could not restore the crash buffer")));
                match result {
                    Err(error) => self.recovery_error(error),
                    Ok(_) if restore && !buffers.is_empty() => self.restore_buffers(buffers),
                    Ok(_) => {}
                }
                ctx.request_repaint();
            }
            return;
        }
        if self.notices.is_none()
            && self.pending.is_none()
            && let Some(conflict) = &mut self.image_conflict
        {
            use crate::editor::clipboard_image::Decision;
            match ui::image_conflict::show(
                ctx,
                conflict,
                &self.strings,
                &self.strings.image_exists,
                &self.config,
            ) {
                Some(Decision::Cancel) => {
                    self.image_conflict = None;
                    self.focus_editor = true;
                    self.reveal_cursor = true;
                    if let Some(f) = &self.figure {
                        f.select(&mut self.buffers[self.active]);
                    }
                }
                Some(Decision::Rename(name)) => self.finish_image(Some(&name), false),
                Some(Decision::Overwrite) => self.finish_image(None, true),
                None => {}
            }
            return;
        }
        if !self.collaboration.isolated() {
            self.collaboration.git_available = self.git.as_ref().is_some_and(|g| g.repo.is_some());
        }
        if self.notices.is_none()
            && self.pending.is_none()
            && let Some(draft) = &mut self.settings
            && self.info != Some(Action::Git)
        {
            use crate::ui::settings_modal::{self, SettingsAction};
            let previous = (draft.window_backdrop, draft.needs_alpha());
            let action = settings_modal::show(
                ctx,
                draft,
                &self.strings,
                &mut self.settings_tab,
                self.loaded,
                &mut self.settings_models,
                &mut self.collaboration,
            );
            if draft.collab_enabled && draft.collab_host_compile {
                egui::Area::new(Id::new("host-compile-warning"))
                    .order(egui::Order::Foreground)
                    .anchor(egui::Align2::CENTER_TOP, vec2(0., 6.))
                    .show(ctx, |ui| {
                        egui::Frame::popup(ui.style()).show(ui, |ui| {
                            ui.colored_label(ui.visuals().warn_fg_color, HOST_WARNING);
                        });
                    });
            }
            if previous != (draft.window_backdrop, draft.needs_alpha()) {
                ui::styles::backdrop::apply(draft);
            }
            if let Some(action) = action {
                match action {
                    SettingsAction::StartServer => {
                        let draft = draft.clone();
                        if draft.display_name != self.config.display_name {
                            let mut config = self.config.clone();
                            config.display_name.clone_from(&draft.display_name);
                            self.persist(config, ctx);
                            if self.notices.is_some() {
                                return;
                            }
                        }
                        self.collaboration.start(
                            self.project.project_root.as_deref(),
                            &draft,
                            clean,
                        );

                        if self.collaboration.running() {
                            self.config.collab_enabled = true;
                        }
                        ctx.request_repaint();
                        return;
                    }
                    SettingsAction::ClearProject => {
                        self.action(Action::CleanBuild, ctx);
                        ctx.request_repaint();
                        return;
                    }
                    SettingsAction::ClearState(all) => {
                        if let Err(error) = self.project.clear_states(all, &self.config) {
                            self.notices = Some(message(
                                &self.strings.project_error,
                                "error",
                                &error.to_string(),
                            ));
                        } else {
                            self.build_status = Some(self.strings.state_cleared.clone());
                        }
                        ctx.request_repaint();
                        return;
                    }
                    SettingsAction::Notice(text) => {
                        self.notices = Some(text);
                        ctx.request_repaint();
                        return;
                    }
                    SettingsAction::Save | SettingsAction::Restart => {
                        let draft = draft.clone();
                        self.persist(draft, ctx);
                        if self.notices.is_none() && matches!(action, SettingsAction::Restart) {
                            self.request(Pending::Restart, ctx);
                        }
                    }
                    SettingsAction::Cancel => ui::styles::backdrop::apply(&self.config),
                }
                if self.notices.is_none() {
                    self.settings = None;
                    self.focus_editor = true;
                }
            }
            return;
        }
        if self.notices.is_none() && self.pending.is_none() {
            let tree_modal = self.tree.query.is_some() || self.tree.edit.is_some();
            if let Some(request) = self
                .tree
                .modal(ctx, &self.strings, &self.project, &self.config)
            {
                self.project_request(request);
                self.focus_editor = true;
            }
            if tree_modal && self.tree.query.is_none() && self.tree.edit.is_none() {
                self.focus_editor = true;
            }
            if self.info == Some(Action::Git) {
                let access = self.git_access();
                let Some(git) = self.git.as_mut() else { return };
                let (close, restore, confirmed) =
                    ui::git_modal::show(ctx, git, &self.config, &self.strings, access, &self.diffs);
                if let Some(job) = confirmed {
                    let saved = self.save_session_files();
                    let access = self.git_access();
                    let git = self.git.as_mut().unwrap();
                    git.session_files.clear();
                    git.confirmation_after_session = false;
                    match saved {
                        Ok(()) => git.start(ctx, &self.strings, job, access),
                        Err(e) => git.last = Some(Err(e.to_string())),
                    }
                }
                let git = self.git.as_ref().unwrap();
                if self.after_sync.is_some()
                    && (close
                        || (!git.sync_requested
                            && git.confirmation.is_none()
                            && !git.writing
                            && !git.synced))
                {
                    self.cancel_sync_switch();
                }
                if let Some(text) = restore {
                    self.cancel_figure();
                    self.tabstops = None;
                    self.completion = None;
                    self.buffers[self.active].restore_snapshot(&text);
                    self.reveal_cursor = true;
                }
                if close {
                    self.info = None;
                    self.focus_editor = true;
                    ctx.request_repaint();
                }
                return;
            }
            if let Some(action) = self.info {
                if matches!(action, Action::About | Action::Guide) {
                    let modal = modal_shell(
                        ctx,
                        &self.config,
                        "help-guide",
                        action.label(&self.strings),
                        |ui| {
                            egui::ScrollArea::vertical()
                                .max_height((ctx.content_rect().height() - 150.).max(100.))
                                .show(ui, |ui| {
                                    if action == Action::About {
                                        ui::help_modals::about(
                                            ui,
                                            &self.strings,
                                            &self.about_logo,
                                            &self.config,
                                        );
                                    } else {
                                        ui::help_modals::guide(ui, &self.strings);
                                    }
                                });
                            Footer {
                                cancel: &self.strings.close,
                                esc: true,
                                ..Default::default()
                            }
                            .modal_footer(ui, &self.config)
                            .is_some()
                        },
                    );
                    if modal.inner || modal.should_close() {
                        self.info = None;
                        self.focus_editor = !self.restore_pdf_focus;
                        ctx.request_repaint();
                    }
                    return;
                }
                let id = Id::new("cheatsheets");
                let mut switch = None;
                let mut dismiss = false;
                let modal = ui::help_modals::modal(id)
                    .frame(
                        ui::styles::active(&self.config)
                            .modal_frame(&ctx.global_style(), crate::theme::palette(&self.config)),
                    )
                    .show(ctx, |ui| {
                        ui.set_width((ctx.viewport_rect().width() - 70.).clamp(230., 760.));
                        {
                            let palette = crate::theme::palette(&self.config);
                            ui.horizontal(|ui| {
                                ui.heading(&self.strings.cheatsheets);
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    let (_, close) = ui
                                        .allocate_exact_size(vec2(17., 17.), egui::Sense::click());
                                    ui::widgets::marker(
                                        ui.painter(),
                                        &close,
                                        &self.config,
                                        ui::widgets::Marker::Close,
                                    );
                                    dismiss = close.on_hover_text(&self.strings.close).clicked();
                                });
                            });
                            ui::widgets::tab_bar(ui, palette, |ui| {
                                for (tab, label) in [
                                    (Action::SnippetRef, &self.strings.snippets_tab),
                                    (Action::KeyRef, &self.strings.keybindings_tab),
                                    (Action::PdfRef, &self.strings.interface_pdf_tab),
                                ] {
                                    if ui::widgets::tab(ui, palette, label, action == tab).clicked()
                                    {
                                        switch = Some(tab);
                                    }
                                }
                            });
                            ui.add_space(4.);
                        }
                        egui::ScrollArea::vertical()
                            .max_height((ctx.viewport_rect().height() - 150.).max(100.))
                            .show(ui, |ui| match action {
                                Action::PdfRef => ui::pdf_cheatsheet_modal::show(
                                    ui,
                                    &self.strings,
                                    &self.bindings,
                                    false,
                                ),
                                Action::KeyRef => ui::keybinds_modal::show(
                                    ui,
                                    &self.strings,
                                    &self.bindings,
                                    self.config.inline_preview,
                                    self.loaded.git && self.config.modules().git,
                                ),
                                _ => ui::snippets_modal::show(ui, &self.strings, &self.snippets),
                            });
                    });
                if let Some(tab) = switch {
                    self.info = Some(tab);
                    self.cheatsheet = tab;
                } else if dismiss || modal.should_close() {
                    self.info = None;
                    self.focus_editor = !self.restore_pdf_focus;
                    ctx.request_repaint();
                }
            }
        }
        if let Some(notice) = &self.notices {
            let modal = modal_shell(
                ctx,
                &self.config,
                "notice",
                &self.strings.error_title,
                |ui| {
                    modal_callout(ui, &self.config, true, |ui| {
                        egui::ScrollArea::vertical()
                            .max_height(240.0)
                            .show(ui, |ui| {
                                ui.label(notice);
                            });
                    });
                    Footer {
                        cancel: &self.strings.close,
                        esc: true,
                        ..Default::default()
                    }
                    .modal_footer(ui, &self.config)
                    .is_some()
                },
            );
            if modal.inner || modal.should_close() {
                self.notices = None;
                self.focus_editor = true;
            }
        } else if let Some(pending) = self.pending {
            let modal = modal_shell(
                ctx,
                &self.config,
                "unsaved",
                &self.strings.unsaved_title,
                |ui| {
                    modal_callout(ui, &self.config, true, |ui| {
                        ui.label(&self.strings.unsaved_body);
                    });
                    egui::ScrollArea::vertical()
                        .max_height(ctx.content_rect().height() * 0.4)
                        .show(ui, |ui| {
                            let mut images = 0;
                            for (_, b) in
                                self.buffers
                                    .iter()
                                    .enumerate()
                                    .filter(|(i, _)| match pending {
                                        Pending::Folder
                                        | Pending::Recovered
                                        | Pending::Join
                                        | Pending::ExitSession
                                        | Pending::Quit
                                        | Pending::Restart => true,
                                        Pending::Open => *i == 0,
                                        Pending::CloseBuffer => *i == self.active,
                                    })
                            {
                                images += b.session_created_images.len();
                                if b.dirty {
                                    ui.monospace(
                                        b.path
                                            .as_ref()
                                            .and_then(|p| p.file_name())
                                            .and_then(|n| n.to_str())
                                            .unwrap_or(&self.strings.untitled),
                                    );
                                }
                            }
                            if images > 0 {
                                ui.colored_label(
                                    ui.visuals().warn_fg_color,
                                    self.strings
                                        .delete_images
                                        .replace("{count}", &images.to_string()),
                                );
                            }
                        });
                    Footer {
                        danger: &self.strings.discard,
                        cancel: &self.strings.cancel,
                        primary: &self.strings.save,
                        esc: true,
                        ..Default::default()
                    }
                    .modal_footer(ui, &self.config)
                    .map(|v| match v {
                        Choice::Danger => 1,
                        Choice::Primary => 0,
                        Choice::Cancel => 2,
                    })
                },
            );
            match modal.inner {
                Some(0) => {
                    for index in 0..self.buffers.len() {
                        let should_save = self.buffers[index].dirty
                            && match pending {
                                Pending::Folder
                                | Pending::Recovered
                                | Pending::Join
                                | Pending::ExitSession
                                | Pending::Quit
                                | Pending::Restart => true,
                                Pending::Open => index == 0,
                                Pending::CloseBuffer => index == self.active,
                            };
                        if should_save && !self.save(index) {
                            return;
                        }
                    }
                    self.finish(pending, ctx);
                }
                Some(1) => {
                    self.discard_on_stop =
                        self.collaboration.running() && !matches!(pending, Pending::CloseBuffer);
                    self.finish(pending, ctx);
                }
                Some(2) => {
                    if matches!(pending, Pending::Join) {
                        self.collaboration.cancel_join();
                    }
                    self.pending = None;
                    self.focus_editor = true;
                }
                _ if modal.should_close() => {
                    if matches!(pending, Pending::Join) {
                        self.collaboration.cancel_join();
                    }
                    self.pending = None;
                    self.focus_editor = true;
                }
                _ => {}
            }
        } else if let Some(timeline) = &mut self.versions {
            let result = timeline.show(ctx, &self.config, &mut self.buffers);
            if timeline.changed {
                timeline.changed = false;
                let _ = self.project.refresh();
                self.tabstops = None;
                self.completion = None;
                self.reveal_cursor = true;
            }
            if let Some(outcome) = result {
                self.versions = None;
                self.focus_editor = true;
                match outcome {
                    ui::history_modal::Outcome::Compare(plan) => {
                        let (doc, review) = *plan;
                        self.diffs
                            .open(doc, ui::diff_view::Source::History(Box::new(review)));
                    }
                    ui::history_modal::Outcome::Close => {}
                }
            }
        } else if let Some(label) = &mut self.version_label {
            let modal = modal_shell(ctx, &self.config, "save_version", "Save Version", |ui| {
                modal_callout(ui, &self.config, false, |ui| {
                    ui.label("Pin a checkpoint of the project files saved on disk.");
                });
                let input = ui.add(
                    egui::TextEdit::singleline(label)
                        .id(Id::new("version_label"))
                        .hint_text("Optional label"),
                );
                let enter = input.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                Footer {
                    cancel: &self.strings.cancel,
                    primary: &self.strings.save,
                    enter: true,
                    esc: true,
                    ..Default::default()
                }
                .modal_footer(ui, &self.config)
                .map(|v| v == Choice::Primary)
                .or(enter.then_some(true))
            });
            if modal.inner.is_some() || modal.should_close() {
                if let Some(label) = self.version_label.take()
                    && modal.inner == Some(true)
                {
                    self.history
                        .checkpoint(label, self.config.history_max_unpinned);
                }
                self.focus_editor = true;
            }
        } else if self.hints {
            let mut next = self.config.clone();
            let (close, settings) = ui::welcome::show(
                ctx,
                &mut next,
                &self.strings,
                &self.bindings,
                &self.about_logo,
            );
            if next != self.config {
                self.persist(next, ctx);
            }
            if close || settings {
                self.hints = false;
                self.focus_editor = !settings;
                if settings {
                    self.action(Action::Settings, ctx);
                }
                if std::mem::take(&mut self.first_launch) {
                    self.menu_tip_until = Some(ctx.input(|i| i.time) + 6.);
                }
                ctx.request_repaint();
            }
        }
    }

    fn disk_conflict_dialog(&mut self, ctx: &Context, path: PathBuf) {
        use ui::dialogs::{Choice, Footer, modal_callout, modal_shell};
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let modal = modal_shell(
            ctx,
            &self.config,
            "disk-conflict",
            &self.strings.disk_conflict_title,
            |ui| {
                modal_callout(ui, &self.config, true, |ui| {
                    ui.label(message(&self.strings.disk_conflict_body, "file", &name));
                });
                Footer {
                    danger: &self.strings.disk_overwrite,
                    cancel: &self.strings.cancel,
                    primary: &self.strings.disk_use_file,
                    esc: true,
                    ..Default::default()
                }
                .modal_footer(ui, &self.config)
            },
        );
        let dismissed = modal.should_close().then_some(Choice::Cancel);
        let Some(choice) = modal.inner.or(dismissed) else {
            return;
        };
        self.disk_conflict = None;
        self.focus_editor = true;
        ctx.request_repaint();
        let Some(index) = self
            .buffers
            .iter()
            .position(|b| b.path.as_ref() == Some(&path))
        else {
            return;
        };
        match choice {
            Choice::Cancel => {}
            Choice::Danger => {
                self.disk_conflict = Some(DiskConflict {
                    path,
                    overwrite: true,
                });
                self.save(index);
            }
            Choice::Primary => {
                if let Err(error) = self.buffers[index].use_disk_version() {
                    self.report(&self.strings.open_error.clone(), &error.to_string());
                }
                self.tabstops = None;
                self.completion = None;
                self.reveal_cursor = true;
            }
        }
    }

    /// Any window that must keep typing and scrolling away from the editor.
    fn modal_open(&self) -> bool {
        self.settings.is_some()
            || self.info.is_some()
            || self.pending.is_some()
            || self.notices.is_some()
            || self.hints
            || self.image_conflict.is_some()
            || self.disk_conflict.is_some()
            || self.switch_prompt.is_some()
            || self.version_label.is_some()
            || self.versions.is_some()
            || self.diffs.discard.is_some()
            || self.collaboration.dialog.is_some()
            || self.tree.query.is_some()
            || self.tree.edit.is_some()
            || self.tree.overwrite.is_some()
    }

    fn collaboration_settings(&mut self) {
        self.settings_tab = ui::settings_modal::COLLABORATION_TAB;
        self.settings = Some(self.config.clone());
    }
    fn chrome(&self, ui: &Ui) {
        let ctx = ui.ctx();
        let rect = ctx.viewport_rect();
        ui::window_controls::show(ui, &self.config, &self.strings);
        let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) else {
            return;
        };
        if let Some((_, icon)) = resize_zone(rect, pos) {
            ctx.set_cursor_icon(icon);
        }
    }
}

impl eframe::App for Texterm {
    fn on_exit(&mut self) {
        self.collaboration.stop();
        if let Some(build) = self.build.take() {
            build.control.cancel();
            while let Ok(event) = build.result.recv() {
                if matches!(event, runner::Progress::Done(_)) {
                    break;
                }
            }
        }
        self.pdf = None;
        self.revision = None;
        crate::sync::build_state::shutdown();
        self.history.finish(self.config.history_max_unpinned);
        if let Some(recovery) = &self.recovery {
            recovery.clean_exit();
        }
    }

    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        let active = self.settings.as_ref().unwrap_or(&self.config);
        if active.needs_alpha() {
            [0.0, 0.0, 0.0, 0.0]
        } else {
            crate::theme::palette(active)
                .bg
                .to_opaque()
                .to_normalized_gamma_f32()
        }
    }

    fn raw_input_hook(&mut self, ctx: &Context, input: &mut egui::RawInput) {
        #[cfg(windows)]
        {
            WINDOW_SCALE.set(ctx.pixels_per_point());
            CLIPBOARD_KEYS.with_borrow_mut(|events| input.events.append(events));
        }
        let rect = input.screen_rect.unwrap_or_else(|| ctx.viewport_rect());
        let viewport = input.viewport();
        let outer = viewport.outer_rect.or(viewport.inner_rect).unwrap_or(rect);
        let inner = viewport.inner_rect.unwrap_or(outer);
        let mut suppress_release = self.suppress_pointer_release;
        let mut gesture = None;
        let mut pointer = ctx.input(|i| i.pointer.hover_pos());
        input.events.retain(|event| {
            if let Event::PointerMoved(pos) = event {
                pointer = Some(*pos);
                if let Some(drag) = &mut self.secondary_resize {
                    drag.pending = Some(inner.min + pos.to_vec2());
                    return false;
                }
            }
            if let Event::MouseWheel {
                unit,
                delta,
                modifiers,
                ..
            } = event
                && modifiers.ctrl
                && pointer.is_some_and(|p| self.editor_rect.contains(p))
                && !self.menu_open
                && !self.modal_open()
            {
                let amount = match unit {
                    egui::MouseWheelUnit::Point => delta.y / 45.,
                    egui::MouseWheelUnit::Line => delta.y,
                    egui::MouseWheelUnit::Page => delta.y * 3.,
                };
                self.config.editor_font_size =
                    (self.config.editor_font_size + amount).clamp(8., 36.);
                self.zoom_due =
                    Some(std::time::Instant::now() + std::time::Duration::from_millis(200));
                ctx.request_repaint();
                return false;
            }
            if let Event::PointerButton {
                pos,
                button: PointerButton::Secondary,
                pressed,
                modifiers,
            } = event
            {
                if *pressed && modifiers.alt {
                    self.resize_commit = None;
                    self.resize_until = None;
                    self.secondary_resize = Some(ResizeDrag {
                        geometry: WindowResize {
                            outer,
                            inner_size: inner.size(),
                            pointer: inner.min + pos.to_vec2(),
                            direction: resize_direction(rect, *pos),
                        },
                        pending: None,
                        last_sent: None,
                        captured: false,
                    });
                    return false;
                }
                if !pressed && let Some(drag) = self.secondary_resize.take() {
                    let target = drag.geometry.update(ctx, inner.min + pos.to_vec2());
                    if drag.captured {
                        self.resize_commit = Some((
                            target.size(),
                            std::time::Instant::now() + std::time::Duration::from_millis(90),
                        ));
                    }
                    return false;
                }
            }
            let Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers,
            } = event
            else {
                return true;
            };
            if !pressed && suppress_release {
                suppress_release = false;
                return false;
            }
            if !pressed {
                return true;
            }
            suppress_release = false;
            gesture = if modifiers.alt && !modifiers.ctrl {
                Some(ViewportCommand::StartDrag)
            } else if let Some((direction, _)) = resize_zone(rect, *pos) {
                Some(ViewportCommand::BeginResize(direction))
            } else {
                let hit = ui::window_controls::hit(rect, *pos);
                if let Some(index) = hit
                    && !ui::window_controls::click_ready(ctx, index)
                {
                    suppress_release = true;
                    return false;
                }
                if hit == Some(0) {
                    self.action(Action::AlwaysOnTop, ctx);
                    suppress_release = true;
                    return false;
                }
                hit.map(|index| match index {
                    1 => ViewportCommand::Minimized(true),
                    2 => ViewportCommand::Maximized(
                        !ctx.input(|i| i.viewport().maximized.unwrap_or(false)),
                    ),
                    _ => ViewportCommand::Close,
                })
            };
            suppress_release = gesture.is_some();
            gesture.is_none()
        });
        self.suppress_pointer_release = suppress_release;
        if let Some(drag) = &mut self.secondary_resize {
            drag.flush(ctx, std::time::Instant::now());
        }
        if gesture.is_some() {
            self.native_gesture = gesture;
        }
    }

    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if ctx.input(|input| !input.focused) {
            self.split_drag = None;
            self.secondary_resize = None;
            self.suppress_pointer_release = false;
        }
        if self.permit_close
            && let Some(deadline) = self.quit_notice
        {
            let remaining = deadline.saturating_duration_since(std::time::Instant::now());
            if remaining.is_zero() {
                ctx.send_viewport_cmd(ViewportCommand::Close);
            } else {
                egui::Area::new(Id::new("session-sync-notice")).order(egui::Order::Tooltip).anchor(egui::Align2::CENTER_TOP,vec2(0.,12.)).show(&ctx,|ui|{
egui::Frame::popup(ui.style()).show(ui,|ui|ui.label("Server stopped. Git Sync pending. Reopen the project to review changes."));
});
                ctx.request_repaint_after(remaining);
            }
        }
        if let Some(command) = self.native_gesture.take() {
            if command == ViewportCommand::Close {
                self.request(Pending::Quit, &ctx)
            } else {
                ctx.send_viewport_cmd(command);
            }
        }
        if ctx.input(|input| input.viewport().close_requested())
            && !self.permit_close
            && (self.collaboration.running()
                || self.collaboration.copy_busy()
                || self.dirty_for(Pending::Quit).is_some()
                || self
                    .buffers
                    .iter()
                    .any(|b| !b.session_created_images.is_empty()))
        {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.cancel_figure();
            self.request(Pending::Quit, &ctx);
        }
        if let Some((editor, gui)) = self.next_fonts.take() {
            self.font = editor;
            self.ui_font = gui;
            self.layout_cache.fonts_reloaded();
        }
        let viewport = ctx.viewport_rect().size();
        let changing = self.last_viewport != viewport
            && self.last_viewport.is_finite()
            && self.last_viewport != egui::Vec2::ZERO;
        self.last_viewport = viewport;
        let now = std::time::Instant::now();
        if self
            .secondary_resize
            .as_ref()
            .is_some_and(|drag| drag.captured)
        {
            self.resize_cache.paint(ui, ui.max_rect());
            return;
        }
        // Wait for the native viewport to acknowledge the final command.
        // A constrained window manager may choose a different size.
        let committing = self.resize_commit.is_some();
        if let Some((size, deadline)) = self.resize_commit {
            if (viewport - size).abs().max_elem() > 1. && now < deadline {
                ctx.request_repaint_after(deadline - now);
                self.resize_cache.paint(ui, ui.max_rect());
                return;
            }
            self.resize_commit = None;
        }
        let cached_resize = self.resize_until.is_some();
        if changing && !committing && self.secondary_resize.is_none() && self.split_drag.is_none() {
            self.resize_until = Some(now + std::time::Duration::from_millis(90));
        }
        if let Some(wait) = self
            .resize_until
            .and_then(|t| t.checked_duration_since(now))
        {
            ctx.request_repaint_after(wait);
            if cached_resize
                && (changing
                    || ctx.input(|i| {
                        i.events.iter().all(|event| {
                            matches!(
                                event,
                                Event::PointerMoved(_) | Event::MouseMoved(_) | Event::PointerGone
                            )
                        })
                    }))
            {
                self.resize_cache.paint(ui, ui.max_rect());
                return;
            }
        } else {
            self.resize_until = None;
        }
        if let Some(drag) = self.split_drag {
            let (pointer, down, released) = ctx.input(|i| {
                (
                    i.pointer.interact_pos(),
                    i.pointer.primary_down(),
                    i.pointer.primary_released(),
                )
            });
            if down {
                // Replay the press frame while dragging. Only the guide moves;
                // the editor, PDF and other panes lay out again on release.
                self.resize_cache.paint(ui, ui.max_rect());
                if let Some(pos) = pointer {
                    drag.preview(ui, pos, crate::theme::palette(&self.config));
                }
                return;
            }
            self.split_drag = None;
            if released
                && let Some(pos) = pointer
                && drag.finish(pos, &mut self.project.splits)
            {
                if let Some(root) = &self.project.project_root {
                    if self.config.remember_project_state
                        && let Err(e) = self.project.splits.save(root)
                    {
                        self.notices = Some(message(
                            &self.strings.project_error,
                            "error",
                            &e.to_string(),
                        ));
                    }
                } else {
                    // Preserve the defaults for standalone documents.
                    let mut c = self.config.clone();
                    match drag.initial.pane {
                        Pane::Tree => {
                            c.project_tree_width = self.project.splits.tree_width.take().unwrap()
                        }
                        Pane::Problems => {
                            c.problems_panel_height =
                                self.project.splits.problems_height.take().unwrap()
                        }
                        _ => {}
                    }
                    if c != self.config {
                        self.persist(c, &ctx);
                    }
                }
            }
            ctx.request_repaint();
        }
        self.reload(&ctx);
        let revision = self.project.revision;
        match self.project.poll(&ctx) {
            Ok(changed) if !changed.is_empty() => self.reload_sources(&changed),
            Ok(_) => {}
            Err(e) => {
                self.notices = Some(message(
                    &self.strings.project_error,
                    "error",
                    &e.to_string(),
                ))
            }
        }
        if revision != self.project.revision {
            self.resolve_document();
        }
        self.check_build();
        crate::theme::style(
            &ctx,
            self.settings.as_ref().unwrap_or(&self.config),
            self.ui_font.clone(),
        );
        // Keep popup backgrounds opaque throughout the first visible frame.
        let animation_time = ctx.global_style().animation_time;
        ctx.global_style_mut(|style| style.animation_time = 0.);
        ui::widgets::sync_style(&ctx, &self.config);
        *ui.style_mut() = (*ctx.global_style()).clone();
        if !self.config.show_project_tree {
            self.tree.edit = None;
        }
        if let Err(err) = self.snippets.poll() {
            self.notices = Some(message(&self.strings.open_error, "error", &err.to_string()));
        }
        let main = self.build_path();
        if let Some(git) = &mut self.git
            && self.config.modules().git
        {
            git.poll(
                &ctx,
                &self.strings,
                self.project.project_root.as_deref(),
                main.as_deref(),
                self.collaboration.running() || self.collaboration.copy_busy(),
            );
            if std::mem::take(&mut git.reload) {
                let paths = self.buffers.iter().filter_map(|b| b.path.clone()).collect();
                self.reload_sources(&paths);
                self.resolve_document();
            }
        }
        self.poll_session_sync();
        if self.sync_after_copy.is_none()
            && self.git.as_ref().is_some_and(|git| git.synced)
            && let Some(action) = self.after_sync.take()
        {
            self.info = None;
            self.finish(action, &ctx);
        }
        if let Some(chat) = &mut self.chat {
            chat.poll(&self.strings);
        }
        self.poll_diffs(&ctx);
        if let Some(file) = self.collaboration.review_guard(&ctx, &self.config)
            && let Some(index) = self
                .buffers
                .iter()
                .position(|b| b.shared_id() == Some(&file))
            && index != self.active
        {
            self.switch(index);
        }
        self.handle_input(&ctx);
        self.track_edits(&ctx);
        if !self.inline_ready(&ctx) {
            if let Some(copilot) = &mut self.copilot {
                copilot.dismiss();
            }
        } else if let Some(copilot) = &mut self.copilot
            && let Some(error) = copilot.update(
                &ctx,
                &self.config,
                &self.strings,
                &self.buffers[self.active],
            )
        {
            self.notices = Some(error);
        }
        self.analyzer
            .update(&ctx, &self.buffers[self.active], &self.strings);
        self.issues = self.analyzer.diagnostics(self.active());
        self.live.extend(
            &ctx,
            self.build_path().as_deref(),
            &self.buffers,
            self.active,
            &self.strings,
            &mut self.issues,
        );
        self.issues.extend(self.compiler_issues.iter().cloned());
        ui.visuals_mut().override_text_color = Some(crate::theme::palette(&self.config).fg);
        ui.visuals_mut().selection.bg_fill = crate::theme::palette(&self.config).selection;
        let active = self.settings.as_ref().unwrap_or(&self.config);
        let background = ui::styles::backdrop::pane_base(active);
        if cfg!(debug_assertions) && self.last_backdrop != Some(active.window_backdrop) {
            self.last_backdrop = Some(active.window_backdrop);
            eprintln!(
                "backdrop={:?} with_transparent={} clear_color={:?} root_fill_alpha={}",
                active.window_backdrop,
                crate::TRANSPARENT_VIEWPORT,
                <Self as eframe::App>::clear_color(self, ui.visuals()),
                background.a()
            );
        }
        let style = ui::styles::active(&self.config);
        let cards = style.layout() == ui::styles::PanelLayout::FloatingCards;
        // Thick borders must never overlap content, so they widen the inset.
        let padding = (self.config.padding
            + self.config.border_width
            + if cards { style.geometry().card_gap } else { 0. })
        .round()
        .clamp(0., 127.) as i8;
        let pointer = ctx.input(|input| input.pointer.hover_pos());
        self.menu_hover = self.config.menu_bar_mode == "hover"
            && pointer.is_some_and(|p| {
                p.y <= if self.menu_hover || self.menu_open {
                    36. + self.config.padding
                } else {
                    7.
                }
            });
        let show_menu = self.menu_open || self.config.menu_bar_mode == "always" || self.menu_hover;
        let backdrop = ui.painter().add(egui::Shape::Noop);
        let raised = ui.painter().add(egui::Shape::Noop);
        let grain = ui.painter().add(egui::Shape::Noop);
        let mut raised_rects = Vec::new();
        let mut canvas = Rect::NOTHING;
        let sizes = self.project.splits;
        let mut dividers = Vec::with_capacity(4);
        // Modern GUI frames each pane; `h` is half the gap between panes.
        let pane = style.pane_frame(
            &self.config,
            crate::theme::palette(&self.config),
            background,
        );
        let h = pane.map_or(0, |f| (f.gap / 2.).round() as i8);
        let hf = f32::from(h);
        let around = Margin {
            left: h,
            right: h,
            top: h,
            bottom: 0,
        };
        // A panel rect minus its outer margin and a bottom row of `bottom`.
        let inset = |r: Rect, bottom: f32| {
            Rect::from_min_max(r.min + vec2(hf, hf), r.max - vec2(hf, bottom))
        };
        let row = style.row_height(&self.config);
        let mut panes = Vec::new();
        let frame = UiFrame::new()
            .stroke(egui::Stroke::new(
                self.config.border_width,
                crate::theme::palette(&self.config).border,
            ))
            .inner_margin(Margin::same(padding))
            .show(ui, |ui| {
                let size = ui.available_size();
                ui.set_min_size(size);
                if self.config.show_project_tree {
                    let old = self.config.hide_build_files;
                    let area = ui.available_rect_before_wrap();
                    let split = Divider::tree(
                        area,
                        &self.config,
                        sizes,
                        self.show_pdf,
                        self.chat.as_ref().is_some_and(|chat| chat.open),
                    );
                    dividers.push(split);
                    let panel = match self.config.project_tree_side {
                        config::PaneSide::Left => egui::Panel::left("tree"),
                        config::PaneSide::Right => egui::Panel::right("tree"),
                    };
                    let tree_panel = panel
                        .resizable(false)
                        .show_separator_line(false)
                        .exact_size(split.size)
                        .frame(UiFrame::new().outer_margin(around))
                        .show(ui, |ui| {
                            self.tree.show(
                                ui,
                                &self.strings,
                                &self.project,
                                &mut self.config,
                                self.git.as_ref().and_then(|g| g.repo.as_ref()),
                            )
                        });
                    if pane.is_some() {
                        // The tree toolbar stays outside, level with the status bar.
                        let tools = if self.project.project_root.is_some() {
                            row
                        } else {
                            0.
                        };
                        let rect = inset(tree_panel.response.rect, tools);
                        panes.push(rect);
                        raised_rects.push(rect);
                    } else {
                        raised_rects.push(tree_panel.response.rect);
                    }
                    let request = tree_panel.inner;
                    if old != self.config.hide_build_files
                        && (!self.config.remember_project_state
                            || self.project.project_root.is_none())
                    {
                        self.persist(self.config.clone(), &ctx);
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
                if show_menu {
                    egui::Panel::top("menu")
                        .resizable(false)
                        .frame(UiFrame::new().inner_margin(Margin::symmetric(12, 0)))
                        .show(ui, |ui| {
                            self.menu(ui);
                        });
                }
                let status_height = style.row_height(&self.config);
                if let Some(chat) = &mut self.chat
                    && chat.open
                {
                    let bounds = ui.available_rect_before_wrap();
                    let split = Divider::chat(bounds, sizes, self.show_pdf);
                    dividers.push(split);
                    let panel = egui::Panel::right("ai_dock")
                        .resizable(false)
                        .exact_size(split.size)
                        .show_separator_line(false)
                        .frame(
                            UiFrame::new()
                                .inner_margin(Margin::symmetric(7, 4))
                                .outer_margin(around),
                        )
                        .show(ui, |ui| {
                            if self.config.show_status_bar {
                                ui.set_max_height((ui.available_height() - status_height).max(0.));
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
                    if pane.is_some() {
                        let status = if self.config.show_status_bar {
                            status_height
                        } else {
                            0.
                        };
                        panes.push(inset(panel.response.rect, status));
                    }
                    if let Some(config) = chat.config_change(&self.config) {
                        self.persist(config, &ctx);
                    }
                    if let Some(edit) = panel.inner {
                        self.cancel_figure();
                        self.completion = None;
                        self.tabstops = None;
                        edit.apply(&mut self.buffers[self.active]);
                        self.focus_editor = true;
                        self.reveal_cursor = true;
                    }
                }
                if self.show_pdf {
                    self.pdf_bounds = ui.available_rect_before_wrap();
                    let split = Divider::pdf(self.pdf_bounds, &self.config, sizes);
                    dividers.push(split);
                    let panel = match self.config.pdf_viewer_side {
                        config::PaneSide::Right => egui::Panel::right("pdf_dock"),
                        config::PaneSide::Left => egui::Panel::left("pdf_dock"),
                    };
                    let panel = panel
                        .resizable(false)
                        .exact_size(split.size)
                        .show_separator_line(false)
                        .frame(UiFrame::new().outer_margin(around))
                        .show(ui, |ui| self.pdf_pane(ui, status_height));
                    canvas = panel.inner;
                    let pdf_rect = panel.response.rect;
                    if pane.is_some() {
                        // The viewer's own bottom row lines up with the status bar.
                        let status = if self.config.show_status_bar {
                            status_height
                        } else {
                            0.
                        };
                        panes.push(inset(pdf_rect, status));
                    }
                }
                let topbar = !self.diffs.views.is_empty()
                    || self.config.enable_editor_tabs
                    || self.buffers.iter().any(|b| b.review_snapshot);
                let mut editor_pane = Rect::NOTHING;
                if topbar {
                    let bar = egui::Panel::top("editor_topbar")
                        .resizable(false)
                        .show_separator_line(!cards)
                        .frame(UiFrame::new().outer_margin(around))
                        .show(ui, |ui| self.editor_tabs(ui));
                    editor_pane = inset(bar.response.rect, 0.);
                }
                let mut dropup_open = false;
                if self.config.show_status_bar || self.vim.mode == VimMode::Command {
                    egui::Panel::bottom("statusline")
                        .show_separator_line(!cards)
                        .exact_size(status_height)
                        .resizable(false)
                        .frame(UiFrame::new().inner_margin(Margin::symmetric(12, 0)))
                        .show(ui, |ui| {
                            ui.style_mut().override_font_id =
                                Some(FontId::new(self.config.ui_font_size, self.ui_font.clone()));
                            dropup_open = self.statusline(ui);
                        });
                }
                if self.config.live_preview_strip
                    && self.diffs.active.is_none()
                    && !dropup_open
                    && self.buffers[self.active].kind == BufferKind::Tex
                {
                    self.live_strip.show(
                        ui,
                        &self.buffers[self.active],
                        &self.config,
                        &self.strings,
                    );
                }
                if self.config.show_problems_panel && self.problems_before_status_hide.is_none() {
                    let mut bounds = ui.available_rect_before_wrap();
                    if canvas.is_positive() {
                        match self.config.pdf_viewer_side {
                            config::PaneSide::Right => {
                                bounds.max.x = bounds.max.x.min(canvas.left())
                            }
                            config::PaneSide::Left => {
                                bounds.min.x = bounds.min.x.max(canvas.right())
                            }
                        }
                    }
                    let split = Divider::problems(bounds, &self.config, sizes);
                    dividers.push(split);
                    let main = self.build_path();
                    let panel = egui::Panel::bottom("problems")
                        .resizable(false)
                        .show_separator_line(false)
                        .exact_size(split.size)
                        .frame(
                            UiFrame::new()
                                .inner_margin(Margin {
                                    top: 4,
                                    ..Default::default()
                                })
                                .outer_margin(around),
                        )
                        .show(ui, |ui| {
                            ui.set_clip_rect(ui.clip_rect().intersect(bounds));
                            ui::problems_panel::panel(
                                ui,
                                &self.issues,
                                &self.strings,
                                &self.config,
                                &mut self.compiler_tab,
                                (&self.build_log, &self.build_summary),
                                main.as_deref().and_then(Path::parent),
                            )
                        });
                    if pane.is_some() {
                        panes.push(inset(panel.response.rect, 0.));
                    }
                    let (close, jump) = panel.inner;
                    if close {
                        self.action(Action::Problems, &ctx)
                    }
                    if let Some(d) = jump
                        && d.target(main.as_deref()).is_none_or(|path| {
                            Some(&path) == self.active().path.as_ref()
                                || self.open_project_file(path)
                        })
                    {
                        if let Some(main) = main {
                            self.project.main_tex = Some(main);
                        }
                        let pos = d.position(self.active());
                        self.buffers[self.active].reveal_position(pos);
                        self.reveal_cursor = true;
                        self.focus_editor = true;
                        self.selection_drag = None;
                        ctx.memory_mut(|m| m.request_focus(self.editor_id()));
                        ctx.request_repaint();
                    }
                }
                let central = egui::CentralPanel::default()
                    .frame(
                        UiFrame::new()
                            .inner_margin(Margin::symmetric(12, 0))
                            .outer_margin(Margin {
                                left: h,
                                right: h,
                                // The tab bar above already holds the top gap.
                                top: if topbar { 0 } else { h },
                                bottom: if self.config.show_problems_panel
                                    && self.problems_before_status_hide.is_none()
                                {
                                    h
                                } else {
                                    0
                                },
                            }),
                    )
                    .show(ui, |ui| {
                        if self.diffs.active.is_some() {
                            self.diff_pane(ui);
                        } else {
                            self.conflict_banner(ui);
                            self.editor(ui);
                        }
                    });
                if pane.is_some() {
                    let r = central.response.rect;
                    let top = if topbar { 0. } else { hf };
                    let bottom = if self.config.show_problems_panel
                        && self.problems_before_status_hide.is_none()
                    {
                        hf
                    } else {
                        0.
                    };
                    let body = Rect::from_min_max(r.min + vec2(hf, top), r.max - vec2(hf, bottom));
                    panes.push(editor_pane.union(body));
                }
            });
        ui.painter().set(
            backdrop,
            ui::widgets::background_around(frame.response.rect, [canvas], background),
        );
        let mut lifted = Vec::new();
        let radius = pane.map_or(0., |f| f.radius);
        if let Some(f) = pane {
            for rect in &panes {
                lifted.push(if rect.intersects(canvas) {
                    // Only the tab row remains above the viewer's own fill.
                    let mut tabs = *rect;
                    tabs.max.y = canvas.top();
                    if !tabs.is_positive() {
                        continue;
                    }
                    egui::Shape::rect_filled(
                        tabs,
                        egui::CornerRadius {
                            nw: radius as u8,
                            ne: radius as u8,
                            ..Default::default()
                        },
                        f.fill,
                    )
                } else {
                    egui::Shape::rect_filled(*rect, radius, f.fill)
                });
            }
        }
        if let Some(fill) = style.raised_fill(&self.config, background) {
            lifted.extend(raised_rects.into_iter().map(|rect| {
                let r = if panes.contains(&rect) { radius } else { 0. };
                egui::Shape::rect_filled(rect, r, fill)
            }));
        }
        ui.painter().set(raised, egui::Shape::Vec(lifted));
        ui.painter().set(
            grain,
            ui::styles::backdrop::grain_around(
                &ctx,
                frame.response.rect,
                canvas,
                self.settings.as_ref().unwrap_or(&self.config),
            ),
        );
        let palette = crate::theme::palette(&self.config);
        if self.config.padding > 0. && self.config.padding_border {
            let inner = frame
                .response
                .rect
                .shrink(f32::from(padding) + self.config.border_width);
            ui.painter().rect_stroke(
                inner.expand(0.5),
                if cards {
                    style.button_radius(&self.config)
                } else {
                    0
                },
                (self.config.border_width, palette.border),
                egui::StrokeKind::Outside,
            );
        }
        if let Some(f) = pane {
            // Each surface rounds its own fill. A second translucent mask
            // over the workbench would darken all four corners.
            for rect in &panes {
                ui.painter()
                    .rect_stroke(*rect, f.radius, f.stroke, egui::StrokeKind::Inside);
            }
        }
        let enabled = !self.menu_open
            && self.settings.is_none()
            && self.info.is_none()
            && !ctx.memory(|m| m.top_modal_layer().is_some());
        for divider in dividers {
            if let Some(drag) = divider.show(ui, palette, enabled && self.split_drag.is_none()) {
                self.split_drag = Some(drag);
            }
        }
        if !ctx.input(|i| i.pointer.any_down())
            && let Err(e) = self.project.remember(&self.config)
        {
            self.notices = Some(message(
                &self.strings.project_error,
                "error",
                &e.to_string(),
            ));
        }
        if let Some(end) = self.menu_tip_until {
            let remaining = end - ctx.input(|i| i.time);
            if show_menu || remaining <= 0. {
                self.menu_tip_until = None;
            } else {
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(remaining));
            }
        }
        if !show_menu
            && !self.hints
            && (self.config.show_menu_hint || self.menu_tip_until.is_some())
            && ui::menu_bar::hint(
                &ctx,
                &self.strings,
                self.bindings.chord(Action::ToggleMenu),
                &self.config,
            )
        {
            self.menu_tip_until = None;
            if self.config.show_menu_hint {
                let mut c = self.config.clone();
                c.show_menu_hint = false;
                self.persist(c, &ctx);
            }
        }
        self.chrome(ui);
        if self.split_drag.is_some()
            || self.resize_until.is_some()
            || self.secondary_resize.is_some()
        {
            self.resize_cache.capture(ui);
            // Keep the moving line out of the cached pane contents.
            if let Some(drag) = self.split_drag
                && let Some(pos) = ctx.input(|i| i.pointer.interact_pos())
            {
                drag.preview(ui, pos, palette);
            }
            if let Some(drag) = &mut self.secondary_resize {
                drag.captured = true;
            }
        }
        if !self.can_save_version() {
            self.version_label = None;
            self.versions = None;
        }
        if !self.config.collab_enabled {
            self.collaboration.stop();
        }
        if std::mem::take(&mut self.collaboration.end_requested) {
            self.end_host(true, &ctx);
        }
        let previous_error = self.collaboration.error;
        self.collaboration
            .poll(&ctx, self.project.project_root.as_deref());
        self.poll_session_copy(&ctx);
        if let Some(error) = self.collaboration.error
            && previous_error != Some(error)
        {
            self.notices = Some(error.to_owned());
        }
        self.tree.collaboration(
            self.collaboration.running(),
            self.collaboration.tree_online(),
        );
        if let Some(changes) = self.collaboration.take_changes() {
            for change in changes {
                self.viewer.change(&change.old, change.new.as_deref());
                if self.project.manual_main_tex.as_ref() == Some(&change.old) {
                    self.project.manual_main_tex = change.new.clone();
                }
                for b in &mut self.buffers {
                    if b.path.as_ref() == Some(&change.old) {
                        b.path = change.new.clone();
                        if b.path.is_none() {
                            b.detach_shared_text();
                            b.dirty = true;
                        }
                    }
                }
            }
            if let Err(e) = self.project.refresh() {
                self.report(&self.strings.project_error.clone(), &e.to_string());
            }
            self.resolve_document();
        }
        if let Some(main) = self.collaboration.take_pdf() {
            if let Some(warning) = self.collaboration.sync_warning.take() {
                self.notices = Some(warning);
            }
            self.project.main_tex = Some(main.clone());
            self.revision = crate::sync::build_state::Revision::open(&main);
            self.sync_index = None;
            self.viewer.selected = None;
            self.show_pdf = self.loaded.pdf;
            if let Some(pdf) = &mut self.pdf {
                pdf.reload();
            }
        }
        if std::mem::take(&mut self.collaboration.asset_reload)
            && let Some(pdf) = &mut self.pdf
        {
            pdf.reload();
        }
        if self.collaboration.join_ready(&ctx) {
            self.request(Pending::Join, &ctx);
        }
        self.dialogs(&ctx);
        self.last_field = ctx
            .memory(|m| m.focused())
            .filter(|_| self.field_focused(&ctx));
        ctx.global_style_mut(|style| style.animation_time = animation_time);
        self.poll_saves(&ctx);
        self.autosave(&ctx);
        if !self.saving.is_empty() {
            ctx.request_repaint_after(std::time::Duration::from_millis(30));
        }
        self.sync_history(&ctx);
        self.track_edits(&ctx);
        #[cfg(windows)]
        TREE_FOCUSED
            .set(self.config.show_project_tree && ctx.memory(|m| m.has_focus(Tree::focus_id())));
        self.poll_compile(&ctx, std::time::Instant::now());
    }
}

fn bibliography(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("bib"))
}

// A soft wrap has two caret positions at one character index. Intersect
// the projected half-open span with each row before converting to pixels.
fn paint_editor_span(
    painter: &egui::Painter,
    output: &egui::text_edit::TextEditOutput,
    span: std::ops::Range<usize>,
    radius: u8,
    fill: egui::Color32,
) {
    let mut base = 0;
    for row in &output.galley.rows {
        if base >= span.end {
            break;
        }
        let start = span.start.saturating_sub(base);
        let end = (span.end - base).min(row.glyphs.len());
        if start < end {
            let mut rect = row.rect().translate(output.galley_pos.to_vec2());
            rect.max.x = rect.min.x + row.x_offset(end.into());
            rect.min.x += row.x_offset(start.into());
            painter.rect_filled(rect, radius, fill);
        }
        base += usize::from(row.char_count_including_newline());
    }
}

fn ensure_file(path: &Path, text: &str) -> io::Result<()> {
    use std::io::Write;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    match fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
    {
        Ok(mut file) => file.write_all(text.as_bytes()),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Ok(()),
        Err(error) => Err(error),
    }
}

fn open_external_pdf(path: &Path) -> io::Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::{
            UI::Shell::ShellExecuteW, UI::WindowsAndMessaging::SW_SHOWNORMAL,
        };
        let path: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        // The filename buffer is null-terminated and lives through the shell call.
        let result = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                std::ptr::null(),
                path.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            )
        };
        if result as isize <= 32 {
            return Err(io::Error::from_raw_os_error(result as i32));
        }
    }
    #[cfg(not(windows))]
    std::process::Command::new(if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    })
    .arg(path)
    .spawn()?;
    Ok(())
}

fn scroll_editor_viewport(scroll: f32, delta: f32, height: f32, viewport: f32) -> f32 {
    (scroll + delta).clamp(0., (height - viewport).max(0.))
}

#[test]
fn editor_scroll_clamps_without_cursor_input() {
    assert_eq!(scroll_editor_viewport(0., -20., 200., 100.), 0.);
    assert_eq!(scroll_editor_viewport(0., 20., 200., 100.), 20.);
    assert_eq!(scroll_editor_viewport(100., 20., 200., 100.), 100.);
}

fn set_status_visibility(
    config: &mut Config,
    saved_problems: &mut Option<bool>,
    value: Option<bool>,
) {
    let show = value.unwrap_or(!config.show_status_bar);
    if show != config.show_status_bar {
        if show {
            if let Some(open) = saved_problems.take() {
                config.show_problems_panel = open;
            }
        } else {
            *saved_problems = Some(config.show_problems_panel);
            config.show_problems_panel = false;
        }
        config.show_status_bar = show;
    }
}

fn apply_window_level(ctx: &Context, pinned: bool) {
    ctx.send_viewport_cmd(ViewportCommand::WindowLevel(if pinned {
        egui::WindowLevel::AlwaysOnTop
    } else {
        egui::WindowLevel::Normal
    }));
}
struct ResizeDrag {
    geometry: WindowResize,
    pending: Option<Pos2>,
    last_sent: Option<std::time::Instant>,
    captured: bool,
}
impl ResizeDrag {
    fn flush(&mut self, ctx: &Context, now: std::time::Instant) {
        const INTERVAL: std::time::Duration = std::time::Duration::from_millis(16);
        let Some(pointer) = self.pending else { return };
        if let Some(last) = self.last_sent
            && let Some(wait) = (last + INTERVAL).checked_duration_since(now)
            && !wait.is_zero()
        {
            ctx.request_repaint_after(wait);
            return;
        }
        self.geometry.update(ctx, pointer);
        self.pending = None;
        self.last_sent = Some(now);
    }
}
struct WindowResize {
    outer: Rect,
    inner_size: egui::Vec2,
    pointer: Pos2,
    direction: ResizeDirection,
}
impl WindowResize {
    fn target(&self, pointer: Pos2) -> Rect {
        use ResizeDirection::*;
        let delta = pointer - self.pointer;
        let mut origin = self.outer.min;
        let mut size = self.inner_size;
        match self.direction {
            West | NorthWest | SouthWest => {
                size.x = (size.x - delta.x).max(360.);
                origin.x += self.inner_size.x - size.x;
            }
            East | NorthEast | SouthEast => size.x = (size.x + delta.x).max(360.),
            _ => {}
        }
        match self.direction {
            North | NorthWest | NorthEast => {
                size.y = (size.y - delta.y).max(240.);
                origin.y += self.inner_size.y - size.y;
            }
            South | SouthEast | SouthWest => size.y = (size.y + delta.y).max(240.),
            _ => {}
        }
        Rect::from_min_size(origin, size)
    }
    fn update(&self, ctx: &Context, pointer: Pos2) -> Rect {
        let target = self.target(pointer);
        ctx.send_viewport_cmd(ViewportCommand::OuterPosition(target.min));
        ctx.send_viewport_cmd(ViewportCommand::InnerSize(target.size()));
        ctx.request_repaint();
        target
    }
}
fn resize_direction(rect: Rect, pos: Pos2) -> ResizeDirection {
    use ResizeDirection::*;
    let nx = ((pos.x - rect.left()) / rect.width().max(1.)).clamp(0., 1.);
    let ny = ((pos.y - rect.top()) / rect.height().max(1.)).clamp(0., 1.);
    let third = |n: f32| {
        if n < 1. / 3. {
            0
        } else if n > 2. / 3. {
            2
        } else {
            1
        }
    };
    match (third(nx), third(ny)) {
        (0, 0) => NorthWest,
        (1, 0) => North,
        (2, 0) => NorthEast,
        (0, 1) => West,
        (2, 1) => East,
        (0, 2) => SouthWest,
        (1, 2) => South,
        (2, 2) => SouthEast,
        _ if (nx - 0.5).abs() > (ny - 0.5).abs() => {
            if nx < 0.5 {
                West
            } else {
                East
            }
        }
        _ => {
            if ny < 0.5 {
                North
            } else {
                South
            }
        }
    }
}
fn resize_zone(rect: Rect, position: Pos2) -> Option<(ResizeDirection, CursorIcon)> {
    if !rect.contains(position) {
        return None;
    }
    let left = position.x < rect.left() + 4.0;
    let right = position.x > rect.right() - 4.0;
    let top = position.y < rect.top() + 4.0;
    let bottom = position.y > rect.bottom() - 4.0;
    let zone = match (left, right, top, bottom) {
        (true, _, true, _) => (ResizeDirection::NorthWest, CursorIcon::ResizeNorthWest),
        (_, true, true, _) => (ResizeDirection::NorthEast, CursorIcon::ResizeNorthEast),
        (true, _, _, true) => (ResizeDirection::SouthWest, CursorIcon::ResizeSouthWest),
        (_, true, _, true) => (ResizeDirection::SouthEast, CursorIcon::ResizeSouthEast),
        (true, _, _, _) => (ResizeDirection::West, CursorIcon::ResizeWest),
        (_, true, _, _) => (ResizeDirection::East, CursorIcon::ResizeEast),
        (_, _, true, _) => (ResizeDirection::North, CursorIcon::ResizeNorth),
        (_, _, _, true) => (ResizeDirection::South, CursorIcon::ResizeSouth),
        _ => return None,
    };
    Some(zone)
}

pub(crate) fn file_dialog() -> rfd::FileDialog {
    let dialog = rfd::FileDialog::new();
    #[cfg(windows)]
    if let Some(owner) = DIALOG_OWNER.get() {
        return dialog.set_parent(&owner);
    }
    dialog
}

#[cfg(windows)]
#[derive(Clone, Copy)]
struct DialogOwner(raw_window_handle::Win32WindowHandle);
#[cfg(windows)]
impl raw_window_handle::HasDisplayHandle for DialogOwner {
    fn display_handle(
        &self,
    ) -> Result<raw_window_handle::DisplayHandle<'_>, raw_window_handle::HandleError> {
        Ok(raw_window_handle::DisplayHandle::windows())
    }
}
#[cfg(windows)]
impl raw_window_handle::HasWindowHandle for DialogOwner {
    fn window_handle(
        &self,
    ) -> Result<raw_window_handle::WindowHandle<'_>, raw_window_handle::HandleError> {
        // Only used on the window thread, between subclass installation and WM_NCDESTROY.
        Ok(unsafe {
            raw_window_handle::WindowHandle::borrow_raw(raw_window_handle::RawWindowHandle::Win32(
                self.0,
            ))
        })
    }
}

#[cfg(windows)]
thread_local! {
    static DIALOG_OWNER: std::cell::Cell<Option<DialogOwner>> = const { std::cell::Cell::new(None) };
    static WINDOW_SCALE:std::cell::Cell<f32>=const{std::cell::Cell::new(1.)};
    static TREE_FOCUSED: std::cell::Cell<bool> = const {std::cell::Cell::new(false)};
    static CLIPBOARD_KEYS:std::cell::RefCell<Vec<Event>>=const{std::cell::RefCell::new(Vec::new())};
}
#[cfg(windows)]
mod resize_outline;

#[cfg(windows)]
fn suppress_windows_key_menu(context: &eframe::CreationContext<'_>) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        UI::{
            Input::KeyboardAndMouse::{GetKeyState, VK_C, VK_CONTROL, VK_MENU, VK_SHIFT, VK_V},
            Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
            WindowsAndMessaging::{
                GWL_STYLE, SC_KEYMENU, STYLESTRUCT, WM_KEYDOWN, WM_NCDESTROY, WM_STYLECHANGING,
                WM_SYSCOMMAND, WM_SYSKEYDOWN, WS_CAPTION, WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_POPUP,
                WS_SYSMENU, WS_THICKFRAME,
            },
        },
    };

    unsafe extern "system" fn window_proc(
        window: HWND,
        event: u32,
        wparam: WPARAM,
        lparam: LPARAM,
        id: usize,
        _: usize,
    ) -> LRESULT {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            IsZoomed, WM_NCACTIVATE, WM_NCCALCSIZE, WM_NCPAINT,
        };
        match event {
            // winit needs activation AND keyboard focus to emit Focused.
            // -1 suppresses native frame painting without swallowing activation.
            WM_NCACTIVATE => return unsafe { DefSubclassProc(window, event, wparam, -1) },
            WM_NCPAINT => return 0,
            windows_sys::Win32::UI::WindowsAndMessaging::WM_GETMINMAXINFO if lparam != 0 => {
                use windows_sys::Win32::{
                    Graphics::Gdi::{
                        GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
                    },
                    UI::WindowsAndMessaging::MINMAXINFO,
                };
                // Keep winit's tracking limits, but constrain the outer frame too.
                let result = unsafe { DefSubclassProc(window, event, wparam, lparam) };
                let monitor = unsafe { MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST) };
                let mut info = MONITORINFO {
                    cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                    ..Default::default()
                };
                if unsafe { GetMonitorInfoW(monitor, &mut info) } != 0 {
                    let limits = unsafe { &mut *(lparam as *mut MINMAXINFO) };
                    let work = info.rcWork;
                    limits.ptMaxPosition.x = work.left - info.rcMonitor.left;
                    limits.ptMaxPosition.y = work.top - info.rcMonitor.top;
                    limits.ptMaxSize.x = work.right - work.left;
                    limits.ptMaxSize.y = work.bottom - work.top;
                }
                return result;
            }
            WM_NCCALCSIZE => {
                // The first RECT has the same address in both forms of WM_NCCALCSIZE.
                // A maximized thick frame extends beyond the monitor's work area.
                if lparam != 0 && unsafe { IsZoomed(window) } != 0 {
                    use windows_sys::Win32::Graphics::Gdi::{
                        GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromRect,
                    };
                    let bounds =
                        unsafe { &mut *(lparam as *mut windows_sys::Win32::Foundation::RECT) };
                    let mut info = MONITORINFO {
                        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                        ..Default::default()
                    };
                    let monitor = unsafe { MonitorFromRect(bounds, MONITOR_DEFAULTTONEAREST) };
                    if unsafe { GetMonitorInfoW(monitor, &mut info) } != 0 {
                        *bounds = info.rcWork;
                    }
                }
                return 0;
            }
            _ => {}
        }
        if resize_outline::handle(window, event, wparam, lparam) {
            return 0;
        }
        // Retain native moving and fall back to native resizing if the outline fails.
        if event == windows_sys::Win32::UI::WindowsAndMessaging::WM_LBUTTONDOWN {
            use windows_sys::Win32::{
                Foundation::{POINT, RECT},
                Graphics::Gdi::ClientToScreen,
                UI::WindowsAndMessaging::*,
            };
            let mut client = RECT::default();
            let mut point = POINT {
                x: lparam as i16 as i32,
                y: (lparam >> 16) as i16 as i32,
            };
            let scale = WINDOW_SCALE.get();
            if unsafe { GetClientRect(window, &mut client) } != 0 {
                let bounds = Rect::from_min_size(
                    Pos2::ZERO,
                    vec2(client.right as f32, client.bottom as f32) / scale,
                );
                let pos = pos2(point.x as f32 / scale, point.y as f32 / scale);
                let alt_drag = unsafe {
                    GetKeyState(VK_MENU as i32) < 0 && GetKeyState(VK_CONTROL as i32) >= 0
                };
                let hit = if alt_drag {
                    Some(HTCAPTION)
                } else if let Some((edge, _)) =
                    resize_zone(bounds, pos).filter(|_| unsafe { IsZoomed(window) == 0 })
                {
                    Some(match edge {
                        ResizeDirection::North => HTTOP,
                        ResizeDirection::South => HTBOTTOM,
                        ResizeDirection::East => HTRIGHT,
                        ResizeDirection::West => HTLEFT,
                        ResizeDirection::NorthEast => HTTOPRIGHT,
                        ResizeDirection::NorthWest => HTTOPLEFT,
                        ResizeDirection::SouthEast => HTBOTTOMRIGHT,
                        ResizeDirection::SouthWest => HTBOTTOMLEFT,
                    })
                } else {
                    None
                };
                if let Some(hit) = hit
                    && unsafe { ClientToScreen(window, &mut point) } != 0
                {
                    let screen = (point.x as u16 as usize) | ((point.y as u16 as usize) << 16);
                    return unsafe {
                        DefWindowProcW(window, WM_NCLBUTTONDOWN, hit as usize, screen as isize)
                    };
                }
            }
        }
        // egui-winit consumes modified clipboard shortcuts and drops paste when
        // the OS clipboard has no text. The tree uses its own file clipboard.
        if matches!(event, WM_KEYDOWN | WM_SYSKEYDOWN) && matches!(wparam as u16, VK_V | VK_C) {
            let down = |key: u16| unsafe { GetKeyState(key as i32) < 0 };
            let alt = down(VK_MENU);
            let shift = down(VK_SHIFT);
            if down(VK_CONTROL)
                && (matches!(
                    (wparam as u16, alt, shift),
                    (VK_V, true, false) | (VK_C, false, true)
                ) || TREE_FOCUSED.get() && wparam as u16 == VK_V && !alt && !shift)
            {
                let key = if wparam as u16 == VK_V {
                    Key::V
                } else {
                    Key::C
                };
                let modifiers = egui::Modifiers {
                    ctrl: true,
                    command: true,
                    alt,
                    shift,
                    ..Default::default()
                };
                if lparam & (1 << 30) == 0 {
                    CLIPBOARD_KEYS.with_borrow_mut(|events| {
                        events.push(Event::Key {
                            key,
                            physical_key: Some(key),
                            modifiers,
                            pressed: true,
                            repeat: false,
                        })
                    });
                    unsafe {
                        windows_sys::Win32::Graphics::Gdi::InvalidateRect(
                            window,
                            std::ptr::null(),
                            0,
                        );
                    }
                }
                return 0;
            }
        }
        if event == WM_STYLECHANGING && wparam as i32 == GWL_STYLE {
            // Keep winit's style updates from restoring WS_CAPTION / WS_SYSMENU.
            let styles = unsafe { &mut *(lparam as *mut STYLESTRUCT) };
            styles.styleNew = (styles.styleNew & !(WS_POPUP | WS_CAPTION | WS_SYSMENU))
                | WS_THICKFRAME
                | WS_MINIMIZEBOX
                | WS_MAXIMIZEBOX;
            return 0;
        }
        if event == WM_SYSCOMMAND && wparam & 0xfff0 == SC_KEYMENU as usize {
            return 0;
        }
        // Windows calls this on the window thread with the live window handle.
        unsafe {
            if event == WM_NCDESTROY {
                DIALOG_OWNER.set(None);
                RemoveWindowSubclass(window, Some(window_proc), id);
            }
            DefSubclassProc(window, event, wparam, lparam)
        }
    }

    if let Ok(window) = context.window_handle()
        && let RawWindowHandle::Win32(window) = window.as_raw()
    {
        // eframe creates the HWND on this thread before constructing the app.
        unsafe {
            if SetWindowSubclass(window.hwnd.get() as HWND, Some(window_proc), 1, 0) != 0 {
                DIALOG_OWNER.set(Some(DialogOwner(window)));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::App;
    use egui::Modifiers;

    fn pressed(key: Key, modifiers: Modifiers) -> Event {
        Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }
    }

    #[test]
    fn ctrl_arrows_scroll_real_viewport_until_cursor_moves() {
        for fast in [false, true] {
            let ctx = Context::default();
            let mut app = Texterm::new(
                &eframe::CreationContext::_new_kittest(ctx.clone()),
                Config {
                    show_hints_on_startup: false,
                    inline_preview: fast,
                    fast_render_enabled: true,
                    ..Default::default()
                },
                Strings::default(),
                None,
                false,
            );
            app.notices = None;
            app.buffers[0] =
                DocumentBuffer::new(None, BufferKind::Tex, &"ç ã é 🙂\r\n".repeat(200));
            app.buffers[0].move_to(1, false);
            app.buffers[0].move_to(4, true);
            let mut frame = eframe::Frame::_new_kittest();
            let mut run = |app: &mut Texterm, events| {
                ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800., 600.))),
                        events,
                        ..Default::default()
                    },
                    |ui| app.ui(ui, &mut frame),
                )
                .textures_delta
                .clear();
                app.layout_cache.scroll
            };
            run(&mut app, vec![]);
            run(&mut app, vec![]);
            let ctrl = Modifiers::CTRL | Modifiers::COMMAND;
            let down = run(&mut app, vec![pressed(Key::ArrowDown, ctrl); 40]);
            assert!(down > app.editor_rect.height());
            assert_eq!(run(&mut app, vec![]), down);
            let up = run(&mut app, vec![pressed(Key::ArrowUp, ctrl)]);
            assert!(up > 0. && up < down);
            assert_eq!(run(&mut app, vec![]), up);
            assert_eq!((app.active().cursor, app.active().selection), (4, Some(1)));
            run(&mut app, vec![pressed(Key::ArrowLeft, Modifiers::NONE)]);
            assert_eq!(run(&mut app, vec![]), 0.);
        }
    }

    fn text_edit_command(os: egui::os::OperatingSystem) -> Modifiers {
        // On macOS Ctrl is reserved for Emacs-style cursor movement.
        let mac = os == egui::os::OperatingSystem::Mac;
        Modifiers {
            command: true,
            mac_cmd: mac,
            ctrl: !mac,
            ..Modifiers::NONE
        }
    }

    #[test]
    fn settings_search_paints_caret_and_owns_editing_in_vim() {
        use egui::os::OperatingSystem;
        for (style, os) in ["tui", "modern_gui"].into_iter().flat_map(|style| {
            [OperatingSystem::Mac, OperatingSystem::Windows].map(|os| (style, os))
        }) {
            let ctx = Context::default();
            ctx.set_os(os);
            let mut app = Texterm::new(
                &eframe::CreationContext::_new_kittest(ctx.clone()),
                Config {
                    ui_style: style.into(),
                    editor_mode: "vim".into(),
                    show_hints_on_startup: false,
                    ..Default::default()
                },
                Strings::default(),
                None,
                false,
            );
            app.notices = None;
            app.action(Action::Settings, &ctx);
            let mut frame = eframe::Frame::_new_kittest();
            let mut run = |events| {
                let mut out = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800., 600.))),
                        events,
                        ..Default::default()
                    },
                    |ui| app.ui(ui, &mut frame),
                );
                out.textures_delta.clear();
                out
            };
            run(vec![]);
            run(vec![]);
            let modal = ctx.memory(|m| m.area_rect("settings")).unwrap();
            let pos = modal.center_top() + vec2(0., 21.);
            let click = |pressed| Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            };
            run(vec![Event::PointerMoved(pos), click(true)]);
            run(vec![click(false)]);
            let id = ctx.memory(|m| m.focused()).unwrap();
            let text = "ç ã é 🙂";
            let out = run(vec![Event::Paste(text.into())]);
            let v = &ctx.global_style().visuals;
            let stroke = v.text_cursor.stroke;
            assert!(stroke.width >= 1. && stroke.color.a() == 255);
            let light = |c: egui::Color32| {
                let rgb = egui::Rgba::from(c.to_opaque());
                0.2126 * rgb.r() + 0.7152 * rgb.g() + 0.0722 * rgb.b() + 0.05
            };
            let (a, b) = (light(stroke.color), light(v.extreme_bg_color));
            assert!(a.max(b) / a.min(b) >= 3.);
            let field = ctx.read_response(id).unwrap().rect;
            assert!(out.shapes.iter().any(|s| {
                let egui::Shape::LineSegment {
                    points,
                    stroke: line,
                } = &s.shape
                else {
                    return false;
                };
                let visible = field
                    .intersect(s.clip_rect)
                    .intersect(Rect::from_two_pos(points[0], points[1]).expand(1.));
                *line == stroke
                    && points[0].x == points[1].x
                    && visible.width() >= 1.
                    && visible.height() >= field.height() * 0.5
            }));
            let command = text_edit_command(os);
            let word = if os == OperatingSystem::Mac {
                Modifiers::ALT
            } else {
                command
            };
            let range = || {
                assert_eq!(ctx.memory(|m| m.focused()), Some(id));
                egui::TextEdit::load_state(&ctx, id)
                    .unwrap()
                    .cursor
                    .char_range()
                    .unwrap()
            };
            let value = || {
                ctx.data(|d| d.get_temp::<String>(Id::new("settings_search_text")))
                    .unwrap()
            };
            assert_eq!(value(), text);
            for (key, index) in [
                (Key::Home, 0),
                (Key::ArrowRight, 1),
                (Key::End, 7),
                (Key::ArrowLeft, 6),
            ] {
                run(vec![pressed(key, Modifiers::NONE)]);
                assert_eq!(usize::from(range().primary.index), index);
            }
            run(vec![pressed(Key::ArrowLeft, word)]);
            let left = usize::from(range().primary.index);
            assert!(left < 6);
            run(vec![pressed(Key::ArrowRight, word)]);
            assert!(usize::from(range().primary.index) > left);
            run(vec![pressed(Key::A, command)]);
            let selected = range().as_sorted_char_range();
            assert_eq!(usize::from(selected.start)..usize::from(selected.end), 0..7);
            let copy = run(vec![Event::Copy]);
            assert!(
                copy.platform_output
                    .commands
                    .iter()
                    .any(|c| matches!(c, egui::OutputCommand::CopyText(s) if s == text))
            );
            run(vec![Event::Cut]);
            assert_eq!(value(), "");
            run(vec![Event::Paste(text.into())]);
            assert_eq!(value(), text);
            assert_eq!(usize::from(range().primary.index), 7);
        }
    }

    #[test]
    fn status_toggle_restores_only_previously_open_problems() {
        for style in ["tui", "modern_gui"] {
            for open in [false, true] {
                let mut config = Config {
                    ui_style: style.into(),
                    show_status_bar: true,
                    show_problems_panel: open,
                    ..Default::default()
                };
                let mut saved = None;
                set_status_visibility(&mut config, &mut saved, None);
                assert!(!config.show_status_bar && !config.show_problems_panel);
                assert_eq!(saved, Some(open));
                set_status_visibility(&mut config, &mut saved, Some(false));
                assert_eq!(saved, Some(open));
                set_status_visibility(&mut config, &mut saved, None);
                assert!(config.show_status_bar);
                assert_eq!(config.show_problems_panel, open);
                assert_eq!(saved, None);
            }
        }
    }

    #[test]
    fn narrow_tui_status_keeps_workflow_clear_of_position() {
        for size in [vec2(800., 600.), vec2(1280., 720.)] {
            let ctx = Context::default();
            let mut app = Texterm::new(
                &eframe::CreationContext::_new_kittest(ctx.clone()),
                Config {
                    ui_style: "tui".into(),
                    show_hints_on_startup: false,
                    show_status_bar: true,
                    enable_viewer_tabs: false,
                    ..Default::default()
                },
                Strings::default(),
                None,
                false,
            );
            app.notices = None;
            app.show_pdf = true;
            app.buffers[0] = DocumentBuffer::new(
                None,
                BufferKind::Tex,
                &format!("{}{}", "\r\n".repeat(84), "é".repeat(307)),
            );
            let end = app.active().len();
            app.buffers[0].move_to(end, false);
            app.reveal_cursor = true;
            app.config.cursor_blink = false;
            let mut frame = eframe::Frame::_new_kittest();
            let input = || egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                ..Default::default()
            };
            ctx.run_ui(input(), |ui| app.ui(ui, &mut frame))
                .textures_delta
                .clear();
            let mut out = ctx.run_ui(input(), |ui| app.ui(ui, &mut frame));
            out.textures_delta.clear();
            let label = |name: &str| {
                out.shapes
                    .iter()
                    .find_map(|s| match &s.shape {
                        egui::Shape::Text(t) if t.galley.text() == name => {
                            let rect = Rect::from_min_size(t.pos, t.galley.size());
                            assert!(
                                s.clip_rect.expand(1.).contains_rect(rect),
                                "{name} {rect:?} {:?}",
                                s.clip_rect
                            );
                            Some(rect)
                        }
                        _ => None,
                    })
                    .unwrap_or_else(|| panic!("missing {name}"))
            };
            assert!(label("[COMPILER]").right() + 6. <= label("85:308").left());
            assert!(
                out.shapes
                    .iter()
                    .any(|s| matches!(&s.shape, egui::Shape::Rect(r)
                if r.fill.a()>0 && r.rect.width() == app.config.cursor_width
                && r.rect.height() >= app.layout_cache.base_height()-1.
                && r.rect.intersect(s.clip_rect).intersect(app.editor_rect).width()>=1.
                && app.editor_rect.contains(r.rect.center()))),
                "caret missing at 85:308"
            );
        }
    }

    #[test]
    fn status_modes_use_names_and_omit_history_in_both_styles() {
        for style in ["tui", "modern_gui"] {
            let ctx = Context::default();
            let creation = eframe::CreationContext::_new_kittest(ctx.clone());
            let mut app = Texterm::new(
                &creation,
                Config {
                    ui_style: style.into(),
                    ..Default::default()
                },
                Strings::default(),
                None,
                false,
            );
            app.buffers[0] = DocumentBuffer::new(
                Some(PathBuf::from("status.tex")),
                BufferKind::Tex,
                "ç ã é 🙂",
            );
            app.config.history_enabled = true;
            app.project.project_root = Some(PathBuf::from("."));
            assert!(app.can_save_version());
            for fast in [false, true] {
                app.config.inline_preview = fast;
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1400., 40.))),
                        ..Default::default()
                    },
                    |ui| {
                        app.statusline(ui);
                    },
                );
                output.textures_delta.clear();
                let labels: Vec<_> = output
                    .shapes
                    .iter()
                    .filter_map(|shape| match &shape.shape {
                        egui::Shape::Text(text) => Some(text.galley.text().to_owned()),
                        _ => None,
                    })
                    .collect();
                let mode = if fast { "FAST" } else { "COMPILER" };
                let expected = if style == "tui" {
                    format!("[{mode}]")
                } else {
                    mode.into()
                };
                assert!(labels.contains(&expected), "{style}: {labels:?}");
                assert!(
                    !labels
                        .iter()
                        .any(|label| label.contains("History") || label.contains("Save Version")),
                    "{labels:?}"
                );
            }
        }
    }

    #[test]
    fn notify_reload_only_updates_clean_changed_sources() {
        let ctx = Context::default();
        let creation = eframe::CreationContext::_new_kittest(ctx);
        let mut app = Texterm::new(
            &creation,
            Config::default(),
            Strings::default(),
            None,
            false,
        );
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("ação.tex");
        fs::write(&path, "original").unwrap();
        app.buffers[0] = DocumentBuffer::open(path.clone(), BufferKind::Tex).unwrap();
        app.buffers[0].move_to(8, false);
        let changes = app.buffers[0].trace_mutations();
        fs::write(&path, "ç ã é 🙂\r\nfim").unwrap();
        let paths = std::collections::HashSet::from([path.clone()]);
        app.reload_sources(&paths);
        assert_eq!(
            changes.try_recv().unwrap(),
            (
                crate::editor::buffer::MutationOrigin::ExternalReload,
                1,
                0..8,
                "ç ã é 🙂\nfim".into()
            )
        );
        assert!(!app.active().dirty);
        assert_eq!(app.active().newline(), "\r\n");
        app.reload_sources(&paths);
        assert!(changes.try_recv().is_err());
        app.buffers[0].move_to(0, false);
        app.buffers[0].insert("🙂\n", 2);
        fs::write(&path, "external").unwrap();
        app.reload_sources(&paths);
        assert_eq!(app.active().rope().to_string(), "🙂\r\nç ã é 🙂\r\nfim");
        assert!(app.active().dirty);
        app.buffers[0].undo();
        assert!(!app.active().dirty);
    }

    #[test]
    fn save_never_overwrites_an_external_change_silently() {
        let ctx = Context::default();
        let mut app = Texterm::new(
            &eframe::CreationContext::_new_kittest(ctx),
            Config::default(),
            Strings::default(),
            None,
            false,
        );
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("ação.tex");
        fs::write(&path, "original").unwrap();
        app.buffers[0] = DocumentBuffer::open(path.clone(), BufferKind::Tex).unwrap();
        app.buffers[0].insert("meu ", 4);
        fs::write(&path, "de outro programa").unwrap();
        assert!(!app.save(0));
        assert!(app.modal_open() && app.active().dirty);
        assert_eq!(fs::read_to_string(&path).unwrap(), "de outro programa");
        app.buffers[0].use_disk_version().unwrap();
        assert_eq!(app.active().rope().to_string(), "de outro programa");
        app.buffers[0].undo();
        assert_eq!(app.active().rope().to_string(), "meu original");
        app.disk_conflict = Some(DiskConflict {
            path: path.clone(),
            overwrite: true,
        });
        assert!(app.save(0));
        assert_eq!(fs::read_to_string(&path).unwrap(), "meu original");
    }

    #[test]
    fn saved_builds_coalesce_wait_for_stop_and_block_guests() {
        let ctx = Context::default();
        let dir = tempfile::tempdir().unwrap();
        let main = dir.path().join("ç ã é 🙂.tex");
        let mut app = Texterm::new(
            &eframe::CreationContext::_new_kittest(ctx.clone()),
            Config {
                auto_compile_on_save: true,
                auto_save: false,
                ..Default::default()
            },
            Strings::default(),
            None,
            false,
        );
        app.buffers[0] = DocumentBuffer::new(Some(main.clone()), BufferKind::Tex, "ç ã é 🙂");
        app.buffers[0].dirty = true;
        app.poll_compile(&ctx, std::time::Instant::now());
        assert!(app.queued_compile.is_none() && app.build.is_none() && !main.exists());
        for _ in 0..5 {
            assert!(app.save(0));
        }
        let deadline = app.queued_compile.as_ref().unwrap().1;
        app.poll_compile(&ctx, deadline - std::time::Duration::from_millis(1));
        assert!(app.build.is_none());
        let (tx, result) = std::sync::mpsc::channel();
        let control = runner::Control::default();
        app.build = Some(Build {
            automatic: true,
            started: std::time::Instant::now(),
            steps: Default::default(),
            path: main.clone(),
            result,
            control: control.clone(),
        });
        app.queued_compile = None;
        for _ in 0..5 {
            assert!(app.save(0));
        }
        assert!(control.cancelled());
        let due = app.queued_compile.as_ref().unwrap().1;
        app.poll_compile(&ctx, due);
        assert!(app.build.is_some() && app.queued_compile.is_some());
        tx.send(runner::Progress::Done(Ok(false))).unwrap();
        app.check_build();
        assert!(app.build.is_none());
        app.config.recipes[0].steps[0].program = "texterm-missing-test-program".into();
        app.config.active_recipe = app.config.recipes[0].name.clone();
        app.buffers[0].insert("unsaved", 4);
        app.poll_compile(&ctx, due);
        assert!(app.queued_compile.is_none() && app.build.as_ref().unwrap().automatic);
        let started = std::time::Instant::now();
        while app.build.is_some() {
            app.check_build();
            assert!(started.elapsed().as_secs() < 10);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(fs::read_to_string(&main).unwrap(), "ç ã é 🙂");
        assert!(app.buffers[0].dirty);
        assert!(app.build_log.contains("trigger=auto outcome=failed"));
        assert_eq!(app.build_log.matches("trigger=auto").count(), 1);
        assert!(app.build_log.contains("texterm-missing-test-program"));
        let (_tx, result) = std::sync::mpsc::channel();
        app.build = Some(Build {
            automatic: true,
            started: std::time::Instant::now(),
            steps: Default::default(),
            path: main.clone(),
            result,
            control: Default::default(),
        });
        app.toolbar_action(Action::Compile, &ctx);
        assert!(app.config.auto_compile_on_save && app.build.as_ref().unwrap().control.cancelled());
        app.build = None;
        assert!(app.save(0));
        assert!(app.queued_compile.is_some());
        app.collaboration.test_guest(dir.path());
        app.poll_compile(&ctx, due);
        app.after_save(0);
        assert!(app.queued_compile.is_none() && app.build.is_none());
        runner::clean_build(&main, None).unwrap();
    }

    #[test]
    fn auto_build_failure_leaves_focus_and_dialogs_alone() {
        let ctx = Context::default();
        let mut app = Texterm::new(
            &eframe::CreationContext::_new_kittest(ctx.clone()),
            Config::default(),
            Strings::default(),
            None,
            false,
        );
        use crate::sync::build_state::{self, Publication, Revision, Sources};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("main.tex");
        fs::write(&path, "saved").unwrap();
        let root = runner::build_directory(&path).unwrap();
        fs::create_dir_all(&root).unwrap();
        let output = root.join("main.tex");
        build_state::tests::pair(&output, "saved").unwrap();
        Publication::prepare(&output, &path, &Sources::default(), false, false)
            .unwrap()
            .unwrap()
            .commit()
            .unwrap();
        app.revision = Revision::open(&path);
        let good = app.revision.as_ref().unwrap().pdf();
        app.buffers[0].path = Some(path.clone());
        app.project.main_tex = Some(path.clone());
        app.config.show_problems_panel = false;
        app.compiler_tab = false;
        app.notices = None;
        app.focus_editor = false;
        ctx.memory_mut(|m| m.request_focus(app.editor_id()));
        for automatic in [true, false] {
            app.build_error(path.clone(), "blocked".into(), automatic);
            assert_eq!(app.notices.is_some(), !automatic);
            app.notices = None;
            app.compiler_issues.clear();
            let (tx, result) = std::sync::mpsc::channel();
            app.build = Some(Build {
                automatic,
                started: std::time::Instant::now(),
                steps: Default::default(),
                path: path.clone(),
                result,
                control: Default::default(),
            });
            tx.send(runner::Progress::Done(Err(io::Error::other(
                "missing engine",
            ))))
            .unwrap();
            app.check_build();
            assert!(app.build_status.is_some() && !app.compiler_issues.is_empty());
            assert_eq!(app.config.show_problems_panel, !automatic);
            assert_eq!(app.compiler_tab, !automatic);
            assert!(app.notices.is_none() && !app.focus_editor);
            assert!(ctx.memory(|m| m.has_focus(app.editor_id())));
            assert_eq!(app.revision.as_ref().unwrap().pdf(), good);
        }
        app.revision = None;
        runner::clean_build(&path, None).unwrap();
    }

    #[test]
    fn host_autosave_survives_guest_round_trip() -> io::Result<()> {
        use crate::collab::gui::Collaboration;
        use std::time::{Duration, Instant};
        let ctx = Context::default();
        let root = tempfile::tempdir()?;
        let root_path = root.path().canonicalize()?;
        let path = root_path.join("main.tex");
        fs::write(&path, "ç ã é 🙂")?;
        let mut app = Texterm::new(
            &eframe::CreationContext::_new_kittest(ctx.clone()),
            Config {
                auto_save: true,
                auto_save_on_pause: true,
                auto_save_on_focus_lost: false,
                auto_compile_on_save: true,
                auto_save_delay_ms: 100,
                ..Default::default()
            },
            Strings::default(),
            None,
            false,
        );
        app.buffers[0] = DocumentBuffer::open(path.clone(), BufferKind::Tex)?;
        app.collaboration = Collaboration::test_host(&root_path)?;
        let mut guest = Collaboration::default();
        let mirror = tempfile::tempdir()?;
        let mirror_root = mirror.path().canonicalize()?;
        let mut remote = vec![DocumentBuffer::new(None, BufferKind::Tex, "")];
        for (phase, count) in [1, 2, 1].into_iter().enumerate() {
            let until = Instant::now() + Duration::from_secs(12);
            loop {
                app.collaboration.poll(&ctx, Some(&root_path));
                app.collaboration
                    .sync_buffers(&mut app.buffers, 0, &mut None);
                if guest.running() {
                    guest.poll(&ctx, Some(&mirror_root));
                    if remote[0].path.is_none() && guest.tree_online() {
                        remote[0] =
                            DocumentBuffer::open(mirror_root.join("main.tex"), BufferKind::Tex)?;
                    }
                    guest.sync_buffers(&mut remote, 0, &mut None);
                }
                if app.collaboration.count() == Some(count) && app.buffers[0].shared_id().is_some()
                {
                    break;
                }
                assert!(Instant::now() < until, "waiting for {count} peers");
                std::thread::sleep(Duration::from_millis(10));
            }
            if count == 2 {
                assert!(
                    guest
                        .save_buffer(&mirror_root.join("main.tex"), &remote[0])
                        .is_err()
                );
                guest.stop();
                continue;
            }
            app.notices = None;
            app.buffers[0].insert("é", 0);
            app.autosave = Some((
                app.buffers[0].rope().clone(),
                Instant::now() - Duration::from_secs(1),
            ));
            app.autosave(&ctx);
            assert!(!app.buffers[0].dirty, "{:?}", app.notices);
            assert_eq!(
                fs::read_to_string(&path)?,
                app.buffers[0].rope().to_string()
            );
            let (main, due) = app.queued_compile.take().unwrap();
            assert_eq!(main, path);
            assert!(due > Instant::now() && app.build.is_none());
            if phase == 0 {
                guest.connect_guest(mirror.path(), app.collaboration.invite().unwrap())?;
            }
        }
        app.collaboration.stop();
        Ok(())
    }

    #[test]
    fn autosave_only_commits_current_named_revision() {
        let ctx = Context::default();
        let creation = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = Texterm::new(
            &creation,
            Config {
                auto_save: true,
                auto_compile_on_save: true,
                ..Default::default()
            },
            Strings::default(),
            None,
            false,
        );
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("test.tex");
        let poll = |app: &mut Texterm| {
            let start = std::time::Instant::now();
            while !app.saving.is_empty() {
                assert!(start.elapsed().as_secs() < 5);
                app.poll_saves(&ctx);
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        };
        app.buffers[0] = DocumentBuffer::new(None, BufferKind::Tex, "ç ã é 🦀\r\n");
        app.buffers[0].dirty = true;
        app.queue_autosave();
        assert!(app.saving.is_empty());
        app.buffers[0].path = Some(path.clone());
        app.save_before_switch();
        app.buffers[0].insert("new", 4);
        poll(&mut app);
        assert!(app.buffers[0].dirty && !path.exists() && app.queued_compile.is_none());
        app.save_before_switch();
        poll(&mut app);
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            app.buffers[0].rope().to_string()
        );
        assert!(!app.buffers[0].dirty);
        assert_eq!(app.queued_compile.take().unwrap().0, path);
        app.buffers[0].path = Some(root.path().join("missing/test.tex"));
        app.buffers[0].dirty = true;
        app.queue_autosave();
        poll(&mut app);
        assert!(app.buffers[0].dirty);
    }
    #[test]
    fn disabled_modules_stay_unloaded_until_restart() {
        let ctx = Context::default();
        let creation = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = Texterm::new(
            &creation,
            Config {
                git_enabled: false,
                ai_enabled: false,
                pdf_viewer_enabled: false,
                fast_mode_enabled: false,
                inline_preview: true,
                ..Default::default()
            },
            Strings::default(),
            None,
            false,
        );
        assert!(!app.config.inline_preview);
        let previous_notice = app.notices.clone();
        app.sync_forward("main.tex".into(), 0);
        app.sync_inverse(
            crate::compiler::synctex::Destination {
                page: 0,
                point: Pos2::ZERO,
                word: "test".into(),
                neighbors: Default::default(),
            },
            &ctx,
        );
        assert!(app.pdf.is_none() && app.sync_highlight.is_none());
        assert_eq!(app.notices, previous_notice);
        app.settings_tab = 3;
        app.action(Action::Settings, &ctx);
        assert_eq!(app.settings_tab, 3);
        app.settings = None;
        app.action(Action::Ai, &ctx);
        assert!(app.chat.is_none() && app.copilot.is_none());
        app.set_config(
            Config {
                ai_enabled: true,
                ..Default::default()
            },
            &ctx,
        );
        for action in [
            Action::Git,
            Action::Ai,
            Action::TogglePdf,
            Action::TogglePreview,
        ] {
            app.action(action, &ctx);
        }
        assert!(app.git.is_none() && app.chat.is_none() && app.copilot.is_none());
        assert!(app.pdf.is_none() && app.fast_preview.is_none());
        assert!(!app.show_pdf && !app.config.inline_preview);
    }

    #[test]
    fn recovered_source_starts_without_preview() {
        let ctx = Context::default();
        let mut app = Texterm::new(
            &eframe::CreationContext::_new_kittest(ctx),
            Config::default(),
            Strings::default(),
            None,
            false,
        );
        app.config.inline_preview = true;
        app.config.live_preview_strip = true;
        let source = "\\begin{itemize}\r\n\\item ç ã é 🙂\r\ntext \\item x\r\n\\end{itemize}";
        app.restore_buffers(vec![DocumentBuffer::new(None, BufferKind::Tex, source)]);
        assert_eq!(*app.active().rope(), source);
        assert!(
            !app.config.inline_preview
                && !app.config.live_preview_strip
                && app.fast_preview.is_none()
        );
    }

    #[test]
    fn live_style_switch_preserves_visible_text() {
        let ctx = Context::default();
        let config = Config {
            ui_style: "modern_gui".into(),
            show_hints_on_startup: false,
            inline_preview: false,
            word_wrap: false,
            ..Default::default()
        };
        let mut app = Texterm::new(
            &eframe::CreationContext::_new_kittest(ctx.clone()),
            config,
            Strings::default(),
            None,
            false,
        );
        app.notices = None;
        let source = "anchor ç ã é 😀";
        app.buffers[0] = DocumentBuffer::new(None, BufferKind::Tex, source);
        let mut frame = eframe::Frame::_new_kittest();
        let mut prior = None;
        for style in ["modern_gui", "tui", "modern_gui", "tui", "modern_gui"] {
            if style != app.config.ui_style {
                let mut draft = app.config.clone();
                draft.ui_style = style.into();
                ui::styles::switch(&mut draft, &app.config.ui_style);
                app.set_config(draft, &ctx);
            }
            let input = || egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(900., 600.))),
                ..Default::default()
            };
            ctx.run_ui(input(), |ui| app.ui(ui, &mut frame))
                .textures_delta
                .clear();
            let mut out = ctx.run_ui(input(), |ui| app.ui(ui, &mut frame));
            out.textures_delta.clear();
            assert_eq!(app.buffers[0].rope().to_string(), source);
            let p = crate::theme::palette(&app.config);
            let v = &ctx.global_style().visuals;
            for (fg, bg) in [(p.fg, p.bg), (v.text_color(), v.window_fill)] {
                assert!(fg.a() > 0 && fg != bg);
            }
            let cache = &app.layout_cache;
            assert!(cache.base_height() > 0. && cache.height().is_finite());
            assert!((0.0..=cache.height()).contains(&cache.scroll));
            let text = out
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    egui::Shape::Text(t) if t.galley.text().contains(source) => {
                        let rect = Rect::from_min_size(t.pos, t.galley.size());
                        assert!(
                            rect.intersect(s.clip_rect)
                                .intersect(app.editor_rect)
                                .is_positive()
                        );
                        Some(t.galley.clone())
                    }
                    _ => None,
                })
                .expect("editor text");
            if let Some(old) = prior {
                assert!(!std::sync::Arc::ptr_eq(&old, &text));
            }
            prior = Some(text);
        }
    }

    #[test]
    fn list_edits_keep_scroll_origin_and_paint_the_caret_in_full_frames() {
        for style in ["tui", "modern_gui"] {
            for fast in [false, true] {
                let ctx = Context::default();
                let config = Config {
                    ui_style: style.into(),
                    show_hints_on_startup: false,
                    inline_preview: fast,
                    fast_render_enabled: true,
                    word_wrap: true,
                    relative_line_numbers: false,
                    line_numbers: true,
                    cursor_color: Some([17, 231, 129, 255]),
                    cursor_width: 2.,
                    ..Default::default()
                };
                let mut app = Texterm::new(
                    &eframe::CreationContext::_new_kittest(ctx.clone()),
                    config,
                    Strings::default(),
                    None,
                    false,
                );
                app.notices = None;
                app.bindings = Bindings::parse(keybinds::TEMPLATE).unwrap();
                let env = if fast { "enumerate" } else { "itemize" };
                let prefix = format!(
                    "{}\r\n{}\\begin{{{env}}}\r\n  \\item ç ã é 🙂",
                    "wrap ".repeat(120),
                    "anchor\r\n".repeat(60)
                );
                let source = format!("{prefix}\r\n\\end{{{env}}}\r\n{}", "tail\r\n".repeat(50));
                app.buffers[0] = DocumentBuffer::new(None, BufferKind::Tex, &source);
                let mut frame = eframe::Frame::_new_kittest();
                let mut run = |app: &mut Texterm, events, focused| {
                    ctx.run_ui(
                        egui::RawInput {
                            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800., 600.))),
                            time: Some(2.0),
                            focused,
                            events,
                            ..Default::default()
                        },
                        |ui| app.ui(ui, &mut frame),
                    )
                };
                run(&mut app, vec![], true).textures_delta.clear();
                app.buffers[0].move_to(prefix.chars().count(), false);
                app.reveal_cursor = true;
                run(&mut app, vec![], true).textures_delta.clear();
                let mut baseline = None;
                for (step, input) in [
                    (0, None),
                    (1, Some((Key::Enter, Modifiers::NONE))),
                    (2, Some((Key::Enter, Modifiers::SHIFT))),
                    (3, Some((Key::Enter, Modifiers::NONE))),
                    (4, Some((Key::Enter, Modifiers::SHIFT))),
                    (3, Some((Key::Z, Modifiers::CTRL))),
                    (2, Some((Key::Z, Modifiers::CTRL))),
                    (1, Some((Key::Z, Modifiers::CTRL))),
                    (0, Some((Key::Z, Modifiers::CTRL))),
                    (1, Some((Key::Y, Modifiers::CTRL))),
                    (0, Some((Key::Z, Modifiers::CTRL))),
                ] {
                    for pass in 0..3 {
                        let events = input
                            .filter(|_| pass == 0)
                            .map(|(key, modifiers)| Event::Key {
                                key,
                                physical_key: None,
                                pressed: true,
                                repeat: false,
                                modifiers,
                            })
                            .into_iter()
                            .collect();
                        let mut full_output = run(&mut app, events, step != 4 || pass != 2);
                        full_output.textures_delta.clear();
                        if step == 4 && pass == 2 {
                            assert!(ctx.memory(|m| m.has_focus(app.editor_id())));
                            assert!(!ctx.read_response(app.editor_id()).unwrap().has_focus());
                        }
                        assert_eq!(app.active().line(), 62 + step);
                        if step == 0 {
                            assert_eq!(*app.active().rope(), source.as_str());
                        }
                        let mut origin = None;
                        let mut cursor = None;
                        for clipped in &full_output.shapes {
                            match &clipped.shape {
                                egui::Shape::Text(t) if t.galley.text() == "61" => {
                                    origin = Some(t.pos)
                                }
                                egui::Shape::Rect(r)
                                    if r.fill == egui::Color32::from_rgb(17, 231, 129) =>
                                {
                                    let visible = r
                                        .rect
                                        .intersect(clipped.clip_rect)
                                        .intersect(app.editor_rect);
                                    assert!(
                                        visible.width() * ctx.pixels_per_point() >= 1.
                                            && visible.height() >= 2.
                                            && r.fill.a() > 0
                                    );
                                    cursor = Some(visible.center());
                                }
                                egui::Shape::Rect(r) if r.fill.a() == 255 => {
                                    assert!(!cursor.is_some_and(|p| {
                                        r.rect.intersect(clipped.clip_rect).contains(p)
                                    }));
                                }
                                _ => {}
                            }
                        }
                        assert!(
                            cursor.is_some(),
                            "{style} fast={fast} step={step} pass={pass} focus={:?}",
                            ctx.memory(|m| m.focused())
                        );
                        let measured = (
                            app.layout_cache.scroll,
                            origin.expect("visible gutter anchor"),
                        );
                        assert!(measured.0 > 0.);
                        assert_eq!(
                            *baseline.get_or_insert(measured),
                            measured,
                            "{style} fast={fast} step={step} pass={pass}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn preview_frames_fit_docked_editor_and_preserve_accent_clicks() {
        for style in ["tui", "modern_gui"] {
            for size in [vec2(800., 600.), vec2(1280., 720.)] {
                let ctx = Context::default();
                let config = Config {
                    ui_style: style.into(),
                    show_hints_on_startup: false,
                    inline_preview: true,
                    fast_render_enabled: true,
                    enable_viewer_tabs: false,
                    scrollbar_mode: "always".into(),
                    ..Default::default()
                };
                let mut app = Texterm::new(
                    &eframe::CreationContext::_new_kittest(ctx.clone()),
                    config,
                    Strings::default(),
                    None,
                    false,
                );
                app.notices = None;
                app.show_pdf = true;
                let source = r"edit
\begin{lstlisting}[language=Rust]
let x = 1;
\end{lstlisting}
\begin{tikzpicture}
a
b
c
d
e
f
g
\caption{Mec\^anica}
\end{tikzpicture}
\section{Implementa\c{c}\~ao}
\begin{itemize}
\item quadril\'ateros
\end{itemize}
tr\^es"
                    .replace('\n', "\r\n");
                app.buffers[0] = DocumentBuffer::new(None, BufferKind::Tex, &source);
                let mut frame = eframe::Frame::_new_kittest();
                let mut run = |app: &mut Texterm, events| {
                    ctx.run_ui(
                        egui::RawInput {
                            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                            events,
                            ..Default::default()
                        },
                        |ui| app.ui(ui, &mut frame),
                    )
                };
                run(&mut app, vec![]).textures_delta.clear();
                let mut out = run(&mut app, vec![]);
                out.textures_delta.clear();
                let label = |name: &str| {
                    out.shapes
                        .iter()
                        .find_map(|s| match &s.shape {
                            egui::Shape::Text(t) if t.galley.text() == name => {
                                let r = Rect::from_min_size(t.pos, t.galley.size());
                                assert!(
                                    s.clip_rect.expand(0.5).contains_rect(r),
                                    "{name} {r:?} {:?}",
                                    s.clip_rect
                                );
                                Some(r)
                            }
                            _ => None,
                        })
                        .unwrap_or_else(|| panic!("missing {name} {style} {size:?}"))
                };
                let text_column = ctx.read_response(app.editor_id()).unwrap().rect;
                let mut content_rect = app.editor_rect;
                content_rect.min.x = text_column.left();
                content_rect.max.x -= app.config.scrollbar_width + 4.;
                let caption = label("Mecânica");
                for name in ["Rust", "TikZ"] {
                    let badge = label(name);
                    let border = out
                        .shapes
                        .iter()
                        .find_map(|s| match &s.shape {
                            egui::Shape::Rect(r)
                                if r.stroke.width > 0.
                                    && r.rect.width() > 100.
                                    && r.rect.contains_rect(badge)
                                    && r.rect.left() >= text_column.left() - 1. =>
                            {
                                assert!(s.clip_rect.expand(0.5).contains_rect(r.rect));
                                Some(r.rect)
                            }
                            _ => None,
                        })
                        .expect("card border");
                    assert!(
                        border.right() <= content_rect.right(),
                        "{border:?} {content_rect:?}"
                    );
                    assert!(badge.center().x > border.center().x);
                    if name == "TikZ" {
                        assert!(
                            (border.height() - 10. * app.layout_cache.base_height()).abs() <= 1.
                        );
                        assert!(border.center().distance(caption.center()) <= 1.);
                    }
                }
                for name in ["Implementação", "quadriláteros", "três"] {
                    label(name);
                }
                let pos = caption.right_center() - vec2(1., 0.);
                run(
                    &mut app,
                    vec![
                        Event::PointerMoved(pos),
                        Event::PointerButton {
                            pos,
                            button: PointerButton::Primary,
                            pressed: true,
                            modifiers: Modifiers::NONE,
                        },
                    ],
                )
                .textures_delta
                .clear();
                let expected = source.split_once("nica}").unwrap().0.chars().count() + 4;
                assert_eq!(app.active().cursor, expected);
                run(&mut app, vec![]).textures_delta.clear();
                assert_eq!(*app.active().rope(), source.as_str());
                assert_eq!(app.active().line(), 12);
            }
        }
    }

    #[test]
    fn sync_highlight_paints_only_selected_glyphs_across_wraps() {
        let source = "ç ã é 🙂\r\nantes descaracterização incompreensibilidade fim";
        for style in ["tui", "modern_gui"] {
            let ctx = Context::default();
            let mut app = Texterm::new(
                &eframe::CreationContext::_new_kittest(ctx.clone()),
                Config {
                    ui_style: style.into(),
                    show_hints_on_startup: false,
                    word_wrap: true,
                    inline_preview: false,
                    ..Default::default()
                },
                Strings::default(),
                None,
                false,
            );
            app.notices = None;
            app.buffers[0] = DocumentBuffer::new(None, BufferKind::Tex, source);
            let fill = crate::theme::palette(&app.config)
                .accent
                .gamma_multiply(0.42);
            for (prefix, word, width) in [
                ("antes descaracterização ", "incompreensibilidade", 300.),
                ("antes ", "descaracterização", 300.),
                ("antes descaracterização ", "incompreensibilidade", 170.),
            ] {
                let start = app.buffers[0].rope().line_to_char(1) + prefix.chars().count();
                let span = start..start + word.chars().count();
                crate::compiler::synctex::apply_jump(&mut app.buffers[0], span.clone(), true);
                let mut full_output = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 480.))),
                        focused: true,
                        ..Default::default()
                    },
                    |ui| {
                        app.sync_highlight = Some((span.clone(), ui.input(|i| i.time)));
                        ui.memory_mut(|m| m.request_focus(app.editor_id()));
                        app.editor(ui);
                    },
                );
                full_output.textures_delta.clear();
                let selected = app.buffers[0].selected();
                assert_eq!(app.buffers[0].rope().slice(selected.clone()), word);
                let mut painted = Vec::new();
                let mut expected = Vec::new();
                for shape in &full_output.shapes {
                    match &shape.shape {
                        egui::Shape::Rect(r) if r.fill == fill => {
                            painted.push(r.rect.intersect(shape.clip_rect));
                        }
                        egui::Shape::Text(t) if t.galley.text() == source => {
                            // Build an independent oracle from the rendered glyph cells.
                            let mut index = 0;
                            for row in &t.galley.rows {
                                let mut cells = Rect::NOTHING;
                                for glyph in &row.glyphs {
                                    if selected.contains(&index) {
                                        cells = cells.union(glyph.logical_rect());
                                    }
                                    index += 1;
                                }
                                index += usize::from(row.ends_with_newline);
                                if cells.is_positive() {
                                    let mut rect = row.rect().translate(t.pos.to_vec2());
                                    rect.min.x += cells.left();
                                    rect.max.x = t.pos.x + row.pos.x + cells.right();
                                    expected.push(rect);
                                }
                            }
                        }
                        _ => {}
                    }
                }
                assert!(!expected.is_empty());
                if width == 170. {
                    assert!(expected.len() > 1);
                }
                assert_eq!(
                    painted.len(),
                    expected.len(),
                    "{style} {word} width={width}"
                );
                for (actual, target) in painted.iter().zip(&expected) {
                    for (a, b) in [
                        (actual.left(), target.left()),
                        (actual.right(), target.right()),
                        (actual.top(), target.top()),
                        (actual.bottom(), target.bottom()),
                    ] {
                        assert!(
                            (a - b).abs() <= 0.5,
                            "{style} {word} width={width}: {actual:?} != {target:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn focused_editor_paints_visible_caret_after_selection() {
        for style in ["tui", "modern_gui"] {
            let ctx = Context::default();
            let config = Config {
                ui_style: style.into(),
                show_hints_on_startup: false,
                cursor_blink: true,
                cursor_color: Some([17, 231, 129, 255]),
                ..Default::default()
            };
            let mut app = Texterm::new(
                &eframe::CreationContext::_new_kittest(ctx.clone()),
                config,
                Strings::default(),
                None,
                false,
            );
            app.notices = None;
            for fast in [false, true] {
                app.config.inline_preview = fast;
                app.buffers[0] = DocumentBuffer::new(None, BufferKind::Tex, "ç ã é 🙂\r\nnext");
                for span in [0..0, 2..5] {
                    crate::compiler::synctex::apply_jump(&mut app.buffers[0], span, true);
                    app.reveal_cursor = true;
                    let mut output = ctx.run_ui(
                        egui::RawInput {
                            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(640., 480.))),
                            focused: true,
                            ..Default::default()
                        },
                        |ui| {
                            ui.memory_mut(|m| m.request_focus(app.editor_id()));
                            app.editor(ui);
                        },
                    );
                    output.textures_delta.clear();
                    assert!(
                        output
                            .shapes
                            .iter()
                            .any(|s| matches!(&s.shape, egui::Shape::Rect(r)
                        if r.fill == egui::Color32::from_rgb(17, 231, 129) && r.fill.a() > 0
                        && r.rect.intersect(s.clip_rect).is_positive())),
                        "{style} fast={fast}"
                    );
                }
            }
        }
    }

    #[test]
    fn fast_preview_needs_both_flags_and_clicking_a_tall_block_reveals_source() {
        let ctx = Context::default();
        let creation = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = Texterm::new(
            &creation,
            Config {
                show_hints_on_startup: false,
                ..Default::default()
            },
            Strings::default(),
            None,
            false,
        );
        app.notices = None;
        let source = "edit\n\\begin{figure}\n\\includegraphics{missing.png}\n\\caption{Example}\n\\end{figure}\nnext";
        app.buffers[0] = DocumentBuffer::new(None, BufferKind::Tex, source);
        let run = |app: &mut Texterm, events| {
            ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(640., 480.))),
                    events,
                    ..Default::default()
                },
                |ui| app.editor(ui),
            )
            .textures_delta
            .clear();
        };
        for (preview, render) in [
            (false, true),
            (true, true),
            (true, false),
            (false, false),
            (true, true),
        ] {
            app.config.inline_preview = preview;
            app.config.fast_render_enabled = render;
            run(&mut app, vec![]);
            let base = app.layout_cache.base_height();
            assert_eq!(app.layout_cache.top(4), 4. * base);
            assert_eq!(app.layout_cache.top(5) > 5. * base, preview && render);
        }
        let rect = ctx.read_response(app.editor_id()).unwrap().rect;
        let pos = rect.min + vec2(34., app.layout_cache.top(5) - 4.);
        let button = |pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        run(&mut app, vec![Event::PointerMoved(pos), button(true)]);
        assert_eq!(app.active().line(), 1);
        assert!(app.active().column() > 0);
        run(&mut app, vec![button(false)]);
        assert_eq!(app.active().line(), 1);
        assert_eq!(app.layout_cache.top(5), 5. * app.layout_cache.base_height());
        assert_eq!(*app.active().rope(), source);

        let source = format!(
            "first\n\\begin{{lstlisting}}\n{}\\end{{lstlisting}}\nlast",
            "let n = 0;\n".repeat(120)
        );
        app.buffers[0] = DocumentBuffer::new(None, BufferKind::Tex, &source);
        app.buffers[0].move_to(source.len(), false);
        app.reveal_cursor = true;
        run(&mut app, vec![]);
        run(&mut app, vec![]);
        assert!(app.layout_cache.scroll > app.layout_cache.top(50));
        let pos = app.editor_rect.center();
        run(
            &mut app,
            vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: true,
                    modifiers: Modifiers::NONE,
                },
            ],
        );
        assert_eq!(app.active().line(), 1);
        run(
            &mut app,
            vec![Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::NONE,
            }],
        );
        assert_eq!(app.active().line(), 1);
        assert!(app.layout_cache.scroll < app.layout_cache.top(2));
    }

    #[test]
    fn separator_and_blank_line_keep_distinct_fold_controls() {
        let ctx = Context::default();
        let creation = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = Texterm::new(
            &creation,
            Config {
                show_hints_on_startup: false,
                ..Default::default()
            },
            Strings::default(),
            None,
            false,
        );
        app.notices = None;
        let mut frame = eframe::Frame::_new_kittest();
        for nl in ["\n", "\r\n"] {
            for preview in [false, true] {
                app.config.inline_preview = preview;
                app.config.word_wrap = true;
                let text = [r"\section{A}", "body", "%=====", "", r"\section{B}", "next"].join(nl);
                app.buffers[0] = DocumentBuffer::new(None, BufferKind::Tex, &text);
                app.buffers[0].fold_all();
                let mut run = |app: &mut Texterm, events| {
                    let mut output = ctx.run_ui(
                        egui::RawInput {
                            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(640., 480.))),
                            events,
                            ..Default::default()
                        },
                        |ui| app.ui(ui, &mut frame),
                    );
                    output.textures_delta.clear();
                    for shape in output.shapes {
                        if let egui::Shape::Text(text) = shape.shape {
                            assert!(
                                !text.galley.text().contains("use of widget"),
                                "{}",
                                text.galley.text()
                            );
                        }
                    }
                };
                run(&mut app, vec![]);
                let fold = |line: usize| {
                    ctx.read_response(app.editor_id().with(("fold", line)))
                        .unwrap()
                        .rect
                };
                let first = fold(0);
                let second = fold(4);
                assert!(second.top() > first.bottom() + first.height());
                let pos = second.center();
                let button = |pressed| Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                };
                run(&mut app, vec![Event::PointerMoved(pos), button(true)]);
                run(&mut app, vec![button(false)]);
                assert_eq!(
                    app.active().collapsed.iter().copied().collect::<Vec<_>>(),
                    [0]
                );
                run(&mut app, vec![]);
            }
        }
    }

    #[test]
    fn resize_coalesces_moves_and_commits_the_release_position() {
        let ctx = Context::default();
        let rect = Rect::from_min_size(Pos2::ZERO, vec2(900., 600.));
        let mut drag = ResizeDrag {
            geometry: WindowResize {
                outer: rect,
                inner_size: rect.size(),
                pointer: Pos2::ZERO,
                direction: ResizeDirection::SouthEast,
            },
            pending: None,
            last_sent: None,
            captured: true,
        };
        let start = std::time::Instant::now();
        for (ms, expected) in [(0, true), (8, false), (15, false), (16, true), (17, false)] {
            let pos = pos2(ms as f32, ms as f32);
            drag.pending = Some(pos);
            drag.flush(&ctx, start + std::time::Duration::from_millis(ms));
            let mut output = ctx.run_ui(Default::default(), |_| {});
            let commands = &output.viewport_output[&egui::ViewportId::ROOT].commands;
            assert_eq!(
                commands.contains(&ViewportCommand::InnerSize(rect.size() + pos.to_vec2())),
                expected
            );
            assert_eq!(
                commands.contains(&ViewportCommand::OuterPosition(Pos2::ZERO)),
                expected
            );
            output.textures_delta.clear();
        }
        let target = drag.geometry.update(&ctx, pos2(19., 19.));
        assert_eq!(target.size(), vec2(919., 619.));
    }

    #[test]
    fn alt_resize_keeps_editor_frozen_until_final_size_arrives() {
        let ctx = Context::default();
        let creation = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = Texterm::new(
            &creation,
            Config {
                word_wrap: true,
                show_hints_on_startup: false,
                ..Default::default()
            },
            Strings::default(),
            None,
            false,
        );
        app.notices = None;
        app.buffers[0] = DocumentBuffer::new(None, BufferKind::Tex, &"word ".repeat(120));
        let mut frame = eframe::Frame::_new_kittest();
        let mut draw = |app: &mut Texterm, width, events| {
            let rect = Rect::from_min_size(Pos2::ZERO, vec2(width, 600.));
            let mut input = egui::RawInput {
                screen_rect: Some(rect),
                events,
                ..Default::default()
            };
            app.raw_input_hook(&ctx, &mut input);
            ctx.run_ui(input, |ui| app.ui(ui, &mut frame))
                .textures_delta
                .clear();
        };
        let button = |x, pressed| Event::PointerButton {
            pos: pos2(x, 300.),
            button: PointerButton::Secondary,
            pressed,
            modifiers: Modifiers::ALT,
        };
        draw(&mut app, 900., vec![]);
        let before = app.editor_rect;
        draw(&mut app, 900., vec![button(800., true)]);
        draw(&mut app, 900., vec![Event::PointerMoved(pos2(720., 300.))]);
        draw(&mut app, 820., vec![Event::PointerMoved(pos2(700., 300.))]);
        assert_eq!(app.editor_rect, before);
        draw(&mut app, 820., vec![button(680., false)]);
        assert_eq!(app.editor_rect, before);
        draw(&mut app, 780., vec![]);
        assert!((app.editor_rect.width() - (before.width() - 120.)).abs() < 1.);
        assert!(
            app.secondary_resize.is_none()
                && app.resize_commit.is_none()
                && app.resize_until.is_none()
        );
    }

    #[test]
    fn problems_splitter_stays_above_live_strip_and_status() {
        for style in ["tui", "modern_gui"] {
            let ctx = Context::default();
            let creation = eframe::CreationContext::_new_kittest(ctx.clone());
            let mut app = Texterm::new(
                &creation,
                Config {
                    ui_style: style.into(),
                    show_hints_on_startup: false,
                    show_problems_panel: true,
                    show_status_bar: true,
                    ..Default::default()
                },
                Strings::default(),
                None,
                false,
            );
            app.notices = None;
            app.buffers[0] = DocumentBuffer::new(None, BufferKind::Tex, "$x$");
            app.buffers[0].move_to(2, false);
            let mut frame = eframe::Frame::_new_kittest();
            let mut run = |app: &mut Texterm| {
                ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(960., 640.))),
                        ..Default::default()
                    },
                    |ui| app.ui(ui, &mut frame),
                )
                .textures_delta
                .clear();
            };
            let panel = |id: &str| {
                egui::containers::PanelState::load(&ctx, Id::new(id))
                    .unwrap()
                    .outer_rect
            };
            run(&mut app);
            std::thread::sleep(std::time::Duration::from_millis(110));
            run(&mut app);
            let strip = panel("live_preview_strip");
            let problems = panel("problems");
            assert!(strip.height() > 20.);
            assert!(app.editor_rect.bottom() <= problems.top() + 1.);
            assert!(problems.bottom() <= strip.top() + 1.);
            assert!(strip.bottom() <= panel("statusline").top() + 1.);
            app.buffers[0].move_to(3, false);
            run(&mut app);
            assert!(panel("problems").bottom() > strip.top() + 10.);
        }
    }

    #[test]
    fn warning_click_opens_nested_source_and_focuses_editor() {
        let dir = tempfile::tempdir().unwrap();
        let main = dir.path().join("main.tex");
        let child = dir.path().join("chapters/one.tex");
        std::fs::create_dir(child.parent().unwrap()).unwrap();
        std::fs::write(&main, r"\documentclass{article}\input{chapters/one}").unwrap();
        std::fs::write(&child, format!("{}ç ã é 🙂", "line\r\n".repeat(120))).unwrap();
        let ctx = Context::default();
        let creation = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = Texterm::new(
            &creation,
            Config {
                show_hints_on_startup: false,
                show_project_tree: false,
                show_problems_panel: true,
                remember_project_state: false,
                ..Default::default()
            },
            Strings::default(),
            None,
            false,
        );
        app.notices = None;
        app.show_pdf = false;
        app.buffers[0] = DocumentBuffer::open(main.clone(), BufferKind::Tex).unwrap();
        app.project.main_tex = Some(main.clone());
        app.compiler_tab = false;
        app.compiler_issues.push(Diagnostic {
            path: Some("chapters/one.tex".into()),
            line: 121,
            column: 7,
            length: 1,
            warning: true,
            compiler: true,
            message: "nested warning".into(),
        });
        let mut frame = eframe::Frame::_new_kittest();
        let mut run = |app: &mut Texterm, events| {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(960., 640.))),
                    events,
                    ..Default::default()
                },
                |ui| app.ui(ui, &mut frame),
            );
            out.textures_delta.clear();
            out.shapes.iter().find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == "nested warning" => {
                    Some(t.pos + t.galley.size() * 0.5)
                }
                _ => None,
            })
        };
        run(&mut app, vec![]);
        let pos = run(&mut app, vec![]).unwrap();
        let button = |pressed| Event::PointerButton {
            pos,
            pressed,
            button: PointerButton::Primary,
            modifiers: Modifiers::NONE,
        };
        run(&mut app, vec![Event::PointerMoved(pos), button(true)]);
        run(&mut app, vec![button(false)]);
        run(&mut app, vec![]);
        assert_eq!(app.active().path.as_ref(), Some(&child));
        assert_eq!(app.project.main_tex, Some(main));
        assert_eq!(app.active().rope().char(app.active().cursor), '🙂');
        assert!(app.layout_cache.scroll > 0.);
        assert!(ctx.memory(|m| m.has_focus(app.editor_id())));
    }
    #[test]
    fn all_dividers_commit_on_release_at_800x600() {
        for style in ["tui", "modern_gui"] {
            let root = tempfile::tempdir().unwrap();
            let ctx = Context::default();
            let creation = eframe::CreationContext::_new_kittest(ctx.clone());
            let mut app = Texterm::new(
                &creation,
                Config {
                    ui_style: style.into(),
                    show_hints_on_startup: false,
                    show_project_tree: true,
                    show_problems_panel: true,
                    ai_enabled: true,
                    ai_include_active_context: false,
                    ..Default::default()
                },
                Strings::default(),
                None,
                false,
            );
            app.notices = None;
            app.project = Project::open(root.path().to_owned()).unwrap();
            app.project.restore(&mut app.config).unwrap();
            app.show_pdf = true;
            app.chat.as_mut().unwrap().open = true;
            let mut frame = eframe::Frame::_new_kittest();
            let mut run = |app: &mut Texterm, events| {
                let mut out = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800., 600.))),
                        events,
                        ..Default::default()
                    },
                    |ui| app.ui(ui, &mut frame),
                );
                out.textures_delta.clear();
                let guide = app.split_drag.map(|_| {
                    let accent = crate::theme::palette(&app.config).accent;
                    out.shapes
                        .iter()
                        .rev()
                        .find_map(|s| match &s.shape {
                            egui::Shape::LineSegment { points, stroke }
                                if stroke.color == accent =>
                            {
                                Some(Rect::from_two_pos(points[0], points[1]).center())
                            }
                            _ => None,
                        })
                        .expect("drag guide")
                });
                (out.platform_output.cursor_icon, guide)
            };
            let button = |pos, pressed| Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            };
            run(&mut app, vec![]);
            run(&mut app, vec![]);
            for (pane, delta) in [
                (Pane::Tree, vec2(-100., 0.)),
                (Pane::Chat, vec2(100., 0.)),
                (Pane::Pdf, vec2(60., 0.)),
                (Pane::Problems, vec2(0., -400.)),
            ] {
                let grip = ctx.read_response(Id::new(("divider", pane))).unwrap().rect;
                let vertical = pane == Pane::Problems;
                assert_eq!(
                    if vertical {
                        grip.height()
                    } else {
                        grip.width()
                    },
                    8.
                );
                let start = grip.center();
                let end = start + delta;
                let before = app.project.splits;
                let cursor = run(&mut app, vec![Event::PointerMoved(start)]).0;
                assert_eq!(
                    cursor,
                    if vertical {
                        CursorIcon::ResizeVertical
                    } else {
                        CursorIcon::ResizeHorizontal
                    }
                );
                run(&mut app, vec![button(start, true)]);
                assert_eq!(app.split_drag.unwrap().initial.pane, pane);
                let layout = (app.editor_rect, app.pdf_bounds);
                let mut guide = |pos| {
                    let line = run(&mut app, vec![Event::PointerMoved(pos)]).1.unwrap();
                    assert_eq!((app.editor_rect, app.pdf_bounds), layout);
                    assert_eq!(app.project.splits, before);
                    line
                };
                let moved = guide(end);
                assert!((moved - start).dot(delta) > 0., "{style} {pane:?}");
                assert_eq!(guide(start), start);
                assert_eq!(guide(end), moved);
                assert_eq!(config::SplitSizes::load(root.path()).unwrap(), before);
                run(&mut app, vec![button(end, false)]);
                run(&mut app, vec![]);
                let committed = ctx.read_response(Id::new(("divider", pane))).unwrap().rect;
                assert!((committed.center() - moved).length() < 1.);
                assert_ne!(app.project.splits, before, "{style} {pane:?}");
                assert_eq!(
                    config::SplitSizes::load(root.path()).unwrap(),
                    app.project.splits
                );
                assert!(
                    app.editor_rect.width() >= 150. && app.editor_rect.height() >= 130.,
                    "{style} {pane:?} {:?}",
                    app.editor_rect
                );
                assert!(ctx.read_response(PdfView::id()).unwrap().rect.width() > 100.);
            }
            let mut reopened = Project::open(root.path().to_owned()).unwrap();
            reopened.restore(&mut Config::default()).unwrap();
            assert_eq!(reopened.splits, app.project.splits);
        }
    }

    #[test]
    fn problems_splitter_stays_inside_the_editor_column() {
        let ctx = Context::default();
        let creation = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = Texterm::new(
            &creation,
            Config {
                show_hints_on_startup: false,
                show_project_tree: false,
                show_problems_panel: true,
                show_status_bar: false,
                problems_panel_height: 150.,
                ..Default::default()
            },
            Strings::default(),
            None,
            false,
        );
        app.notices = None;
        app.show_pdf = true;
        let mut frame = eframe::Frame::_new_kittest();
        let mut run = |app: &mut Texterm, events| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(960., 640.))),
                    events,
                    ..Default::default()
                },
                |ui| app.ui(ui, &mut frame),
            );
            let palette = crate::theme::palette(&app.config);
            let highlighted = app.split_drag.is_some()
                || output.platform_output.cursor_icon == CursorIcon::ResizeVertical;
            let border = egui::Stroke::new(
                1.,
                if highlighted {
                    palette.accent
                } else {
                    palette.border
                },
            );
            let separators = output.shapes.iter().filter(|item| {
                matches!(&item.shape, egui::Shape::LineSegment { points, stroke }
                    if *stroke == border && points[0].y == points[1].y
                    && (points[0].y - app.editor_rect.bottom()).abs() < 1.
                    && points[0].x <= app.editor_rect.left()
                    && points[1].x >= app.editor_rect.right()
                    && points[1].x <= app.pdf_bounds.center().x + 1.)
            });
            assert_eq!(separators.count(), 1);
            output.textures_delta.clear();
            output.platform_output.cursor_icon
        };
        run(&mut app, vec![]);
        run(&mut app, vec![]);
        let pdf = ctx.read_response(PdfView::id()).unwrap().rect;
        let top = app.editor_rect.bottom();
        let grip = pos2(app.editor_rect.center().x, top);
        let outside = pos2(pdf.center().x, top);
        assert_ne!(
            run(&mut app, vec![Event::PointerMoved(outside)]),
            CursorIcon::ResizeVertical
        );
        assert_eq!(
            run(&mut app, vec![Event::PointerMoved(grip)]),
            CursorIcon::ResizeVertical
        );
        run(
            &mut app,
            vec![Event::PointerButton {
                pos: grip,
                button: PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            }],
        );
        let divider = app.split_drag.unwrap().initial;
        assert_eq!(divider.pane, Pane::Problems);
        assert!(divider.bounds.right() <= pdf.left());
        assert_eq!(
            run(&mut app, vec![Event::PointerMoved(outside)]),
            CursorIcon::ResizeVertical
        );
    }

    #[test]
    fn resize_directions_and_pdf_splitter_follow_pointer() {
        use ResizeDirection::*;
        let rect = Rect::from_min_size(Pos2::ZERO, vec2(960., 640.));
        let drag = WindowResize {
            outer: rect,
            inner_size: rect.size(),
            pointer: Pos2::ZERO,
            direction: NorthWest,
        };
        let target = drag.target(pos2(850., 530.));
        assert_eq!(target.right_bottom(), rect.right_bottom());
        assert_eq!(target.size(), vec2(360., 240.));
        for (row, directions) in [
            [NorthWest, North, NorthEast],
            [West, South, East],
            [SouthWest, South, SouthEast],
        ]
        .into_iter()
        .enumerate()
        {
            for (col, dir) in directions.into_iter().enumerate() {
                let pos = pos2([80., 480., 880.][col], [60., 320., 580.][row]);
                assert_eq!(resize_direction(rect, pos), dir);
            }
        }
        let ctx = Context::default();
        let creation = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = Texterm::new(
            &creation,
            Config {
                show_hints_on_startup: false,
                show_project_tree: false,
                ..Default::default()
            },
            Strings::default(),
            None,
            false,
        );
        app.notices = None;
        app.show_pdf = true;
        let mut frame = eframe::Frame::_new_kittest();
        let mut run = |app: &mut Texterm, events| {
            ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(rect),
                    events,
                    ..Default::default()
                },
                |ui| app.ui(ui, &mut frame),
            )
            .textures_delta
            .clear();
        };
        run(&mut app, vec![]);
        let bounds = app.pdf_bounds;
        let start = bounds.center();
        let end = pos2(bounds.left() + bounds.width() * 0.7, start.y);
        let button = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        run(
            &mut app,
            vec![
                Event::PointerMoved(start),
                button(start, true),
                Event::PointerMoved(start + vec2(16., 0.)),
            ],
        );
        assert_eq!(app.split_drag.unwrap().initial.pane, Pane::Pdf);
        let original_editor = app.editor_rect;
        run(&mut app, vec![Event::PointerMoved(end)]);
        assert_eq!(app.editor_rect, original_editor);
        assert_eq!(app.project.splits.editor_ratio, 0.5);
        run(&mut app, vec![button(end, false)]);
        assert!((app.project.splits.editor_ratio - 0.7).abs() < 0.001);
        assert!(app.split_drag.is_none());
        assert!((ctx.read_response(PdfView::id()).unwrap().rect.left() - end.x).abs() < 2.);
        let mut input = egui::RawInput {
            screen_rect: Some(rect),
            events: [true, false]
                .map(|pressed| Event::PointerButton {
                    pos: if pressed { end } else { end + vec2(50., 0.) },
                    button: PointerButton::Secondary,
                    pressed,
                    modifiers: Modifiers::ALT,
                })
                .into(),
            ..Default::default()
        };
        app.raw_input_hook(&ctx, &mut input);
        assert!(input.events.is_empty());
        let mut out = ctx.run_ui(input, |ui| app.ui(ui, &mut frame));
        let commands = &out.viewport_output[&egui::ViewportId::ROOT].commands;
        assert!(app.secondary_resize.is_none());
        assert!(
            !commands
                .iter()
                .any(|cmd| matches!(cmd, ViewportCommand::BeginResize(_)))
        );
        assert!(commands.contains(&ViewportCommand::InnerSize(vec2(1010., 640.))));
        out.textures_delta.clear();
    }

    #[test]
    fn pdf_dock_reserves_editor_space_and_recovers_when_closed() {
        let ctx = Context::default();
        let creation = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = Texterm::new(
            &creation,
            Config {
                show_hints_on_startup: false,
                show_project_tree: false,
                ..Default::default()
            },
            Strings::default(),
            None,
            false,
        );
        app.notices = None;
        let mut frame = eframe::Frame::_new_kittest();
        let mut render = |app: &mut Texterm| {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(960., 640.))),
                ..Default::default()
            };
            ctx.run_ui(input, |ui| app.ui(ui, &mut frame))
                .textures_delta
                .clear();
            app.editor_rect.width()
        };
        let full = render(&mut app);
        app.action(Action::TogglePdf, &ctx);
        let split = render(&mut app);
        assert!(
            split > full * 0.35 && split < full * 0.65,
            "{split} of {full}"
        );
        app.action(Action::TogglePdf, &ctx);
        assert_eq!(render(&mut app), full);
    }

    #[test]
    #[ignore = "Requires LuaLaTeX, graphicx and Pdfium"]
    fn local_tex_and_pdfium_integration() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("example doc.tex");
        let source = r"\documentclass{article}
\usepackage{graphicx}
\begin{document}
\input{sections/child}
\includegraphics[width=2cm]{sample.png}
\newpage
Second page.
\end{document}";
        fs::write(&path, source).unwrap();
        fs::create_dir(root.path().join("sections")).unwrap();
        let child = root.path().join("sections/child.tex");
        fs::write(&child, "First page.").unwrap();
        image::RgbImage::from_pixel(16, 16, image::Rgb([255, 0, 0]))
            .save(root.path().join("sample.png"))
            .unwrap();
        let mut c = Config::default();
        c.install_recipes(config::parse_recipes(&config::recipe_template(&c.recipes)).unwrap());
        c.active_recipe = c.recipes[1].name.clone();
        for mode in [runner::BuildMode::Draft, runner::BuildMode::Full] {
            let cache = runner::Cache::new(path.clone(), mode).unwrap();
            let rx = runner::run(&Context::default(), &c, cache.clone());
            let mut log = String::new();
            let mut steps = 0;
            loop {
                match rx.recv_timeout(std::time::Duration::from_secs(60)).unwrap() {
                    runner::Progress::Step(..) => steps += 1,
                    runner::Progress::Diagnostics(_) | runner::Progress::Skipped(..) => {}
                    runner::Progress::Line(line) => {
                        log.push_str(&line);
                        log.push('\n');
                    }
                    runner::Progress::Done(result) => {
                        assert!(result.unwrap(), "{log}");
                        break;
                    }
                }
            }
            assert_eq!(steps, 1, "{log}");
            assert_eq!(fs::read_to_string(&path).unwrap(), source);
            assert!(path.with_extension("pdf").exists());
            let pdf = path.with_extension("pdf");
            let sync =
                crate::compiler::synctex::Index::load(&path, Some(&cache), Some(root.path()))
                    .unwrap();
            let dest = sync.forward(&path, 6, 0, 12, "Second".into()).unwrap();
            let child_dest = sync.forward(&child, 0, 0, 11, "First".into()).unwrap();
            assert_eq!(child_dest.page, 0);
            assert_eq!(dest.page, 1);
            let (source_path, line, _) = sync.inverse(&dest).unwrap();
            assert_eq!(source_path, path);
            assert!(line.abs_diff(6) <= 2);
            for (index, recolor) in [(0, false), (1, true), (0, false)] {
                let document = crate::pdf_viewer::load(&pdf).unwrap();
                crate::pdf_viewer::verify_text(&document, &dest, &sync, &path);
                crate::pdf_viewer::verify_text(&document, &child_dest, &sync, &child);
                let count = document.pages().len();
                let image = crate::pdf_viewer::render(
                    &document,
                    index,
                    if recolor { 8000 } else { 1000 },
                    recolor.then_some(([255; 4], [0, 0, 0, 255])),
                )
                .unwrap();
                assert_eq!(count, 2);
                assert!(image.size.iter().all(|&edge| edge <= 4096));
                if index == 0 {
                    assert_eq!(
                        image
                            .pixels
                            .iter()
                            .any(|pixel| pixel.r() > 200 && pixel.g() < 50),
                        mode == runner::BuildMode::Full
                    );
                }
                assert_eq!(image.pixels[0], egui::Color32::TRANSPARENT);
                assert!(image.pixels.iter().any(|pixel| pixel.a() == 255));
            }
        }
        runner::clean_build(&path, None).unwrap();
    }

    #[test]
    #[ignore = "Requires LuaLaTeX, biblatex and Biber"]
    fn references_recipe_resolves_local_bibliography_in_isolated_build() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("main.tex");
        fs::write(
            &path,
            r"\documentclass{article}
\usepackage[backend=biber]{biblatex}
\addbibresource{refs.bib}
\begin{document}
\cite{test}
\printbibliography
\end{document}",
        )
        .unwrap();
        fs::write(
            root.path().join("refs.bib"),
            "@book{test,title={Test},author={Author, A},year={2025}}",
        )
        .unwrap();
        let mut c = Config::default();
        c.install_recipes(config::parse_recipes(&config::recipe_template(&c.recipes)).unwrap());
        c.active_recipe = c.recipes[1].name.clone();
        let cache = runner::Cache::new(path.clone(), runner::BuildMode::Full).unwrap();
        let rx = runner::run(&Context::default(), &c, cache);
        let mut log = String::new();
        let mut steps = Vec::new();
        loop {
            match rx.recv_timeout(std::time::Duration::from_secs(90)).unwrap() {
                runner::Progress::Step(n, ..) => steps.push(n),
                runner::Progress::Diagnostics(_) | runner::Progress::Skipped(..) => {}
                runner::Progress::Line(line) => {
                    log.push_str(&line);
                    log.push('\n');
                }
                runner::Progress::Done(result) => {
                    assert!(result.unwrap(), "{log}");
                    break;
                }
            }
        }
        assert!(steps.starts_with(&[1, 2, 3]), "{log}");
        assert!(path.with_extension("pdf").exists());
        assert!(!path.with_extension("bcf").exists());
        assert!(log.contains("Writing") && log.contains("main.bbl"), "{log}");
        c.recipes[1].steps.truncate(3);
        let cache = runner::Cache::new(path.clone(), runner::BuildMode::Full).unwrap();
        let rx = runner::run(&Context::default(), &c, cache);
        let mut skipped = Vec::new();
        loop {
            match rx.recv_timeout(std::time::Duration::from_secs(90)).unwrap() {
                runner::Progress::Skipped(i, n, _) => skipped.push((i, n)),
                runner::Progress::Done(result) => {
                    assert!(result.unwrap());
                    assert_eq!(skipped, [(2, 3), (3, 3)]);
                    break;
                }
                _ => {}
            }
        }
        let cache = runner::Cache::new(path.clone(), runner::BuildMode::Draft).unwrap();
        let rx = runner::run(&Context::default(), &c, cache);
        let mut passes = vec![];
        loop {
            match rx.recv_timeout(std::time::Duration::from_secs(90)).unwrap() {
                runner::Progress::Step(2, ..) => panic!("Unchanged bibliography was rebuilt"),
                runner::Progress::Step(i, n, _) => passes.push((i, n)),
                runner::Progress::Done(result) => {
                    assert!(result.unwrap());
                    assert_eq!(passes, [(1, 1)]);
                    break;
                }
                _ => {}
            }
        }
        runner::clean_build(&path, None).unwrap();
    }

    #[test]
    fn cheatsheets_toggle_and_restore_pdf_focus() {
        let ctx = Context::default();
        let creation = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = Texterm::new(
            &creation,
            Config {
                show_hints_on_startup: false,
                show_project_tree: false,
                ..Default::default()
            },
            Strings::default(),
            None,
            false,
        );
        app.notices = None;
        app.bindings = Bindings::parse(keybinds::TEMPLATE).unwrap();
        app.show_pdf = true;
        let mut frame = eframe::Frame::_new_kittest();
        let mut run = |app: &mut Texterm, events| {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(960., 640.))),
                events,
                ..Default::default()
            };
            ctx.run_ui(input, |ui| app.ui(ui, &mut frame))
                .textures_delta
                .clear();
        };
        let key = |key| Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        run(&mut app, vec![]);
        let pos = pos2(740., 300.);
        let button = |pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        run(
            &mut app,
            vec![Event::PointerMoved(pos), button(true), button(false)],
        );
        assert!(PdfView::focused(&ctx));
        for (k, expected) in [
            (Key::F11, Some(Action::KeyRef)),
            (Key::Questionmark, Some(Action::PdfRef)),
            (Key::F11, None),
            (Key::F11, Some(Action::PdfRef)),
            (Key::F11, None),
        ] {
            let mut release = key(k);
            if let Event::Key { pressed, .. } = &mut release {
                *pressed = false;
            }
            run(&mut app, vec![key(k), release]);
            assert_eq!(app.info, expected);
        }
        run(&mut app, vec![]);
        assert!(PdfView::focused(&ctx));
        for (k, action) in [
            (Key::F11, Action::PdfRef),
            (Key::Questionmark, Action::PdfRef),
        ] {
            let mut release = key(k);
            if let Event::Key { pressed, .. } = &mut release {
                *pressed = false;
            }
            run(&mut app, vec![key(k), release.clone()]);
            assert_eq!(app.info, Some(action));
            run(&mut app, vec![key(k), release]);
            assert_eq!(app.info, None);
            run(&mut app, vec![]);
            assert!(PdfView::focused(&ctx), "{k:?}");
        }
        run(
            &mut app,
            vec![key(Key::ArrowLeft), key(Key::J), Event::Text("j".into())],
        );
        assert!(PdfView::focused(&ctx));
        assert_eq!(app.active().len(), 0);
        let mut c = app.config.clone();
        c.inline_preview = true;
        app.set_config(c, &ctx);
        assert!(!app.show_pdf);
    }

    #[test]
    fn alt_z_consumes_matching_text_without_inserting() {
        let ctx = Context::default();
        let creation = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = Texterm::new(
            &creation,
            Config {
                show_hints_on_startup: false,
                ..Default::default()
            },
            Strings::default(),
            None,
            false,
        );
        app.notices = None;
        app.buffers[0] = DocumentBuffer::new(None, BufferKind::Tex, "ç ã é 🙂");
        let before = app.active().rope().to_string();
        let key = Event::Key {
            key: Key::Z,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::ALT,
        };
        ctx.run_ui(
            egui::RawInput {
                events: vec![Event::Text("z".into()), key],
                ..Default::default()
            },
            |ui| {
                ui.memory_mut(|m| m.request_focus(app.editor_id()));
                app.handle_input(ui.ctx());
            },
        )
        .textures_delta
        .clear();
        assert!(app.config.word_wrap);
        assert_eq!(app.active().rope().to_string(), before);
    }

    #[test]
    fn clearing_pin_restores_the_active_document_and_nearest_main() {
        let root = tempfile::tempdir().unwrap();
        let a = root.path().join("main.tex");
        let b = root.path().join("main2.tex");
        let child = root.path().join("folder/any.tex");
        std::fs::create_dir(child.parent().unwrap()).unwrap();
        for path in [&a, &b] {
            std::fs::write(path, r"\documentclass{article}").unwrap();
        }
        std::fs::write(&child, "body").unwrap();
        let creation = eframe::CreationContext::_new_kittest(Context::default());
        let mut app = Texterm::new(
            &creation,
            Config {
                remember_project_state: false,
                ..Default::default()
            },
            Strings::default(),
            None,
            false,
        );
        app.project = Project::open(root.path().to_owned()).unwrap();
        for pinned in [false, true, false] {
            app.project_request(Request::Main(pinned.then(|| b.clone())));
            for (file, automatic) in [(&a, &a), (&b, &b), (&child, &a), (&b, &b)] {
                assert!(app.open_project_file(file.clone()));
                assert_eq!(
                    app.project.main_tex.as_ref(),
                    Some(if pinned { &b } else { automatic })
                );
            }
        }
    }
    #[test]
    fn project_file_routes_and_overwrite_confirmation() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("book");
        fs::create_dir_all(dir.join("chapters")).unwrap();
        let main = dir.join("main.tex");
        let child = dir.join("chapters/start.tex");
        fs::write(&main, r"\documentclass{article}\input{chapters/start}").unwrap();
        fs::write(&child, "% !TeX root = ../main.tex\nfirst").unwrap();
        let ctx = Context::default();
        let creation = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = Texterm::new(
            &creation,
            Config {
                enable_editor_tabs: false,
                enable_viewer_tabs: false,
                show_hints_on_startup: false,
                ..Default::default()
            },
            Strings::default(),
            None,
            false,
        );
        app.notices = None;
        app.project = Project::open(root.path().to_owned()).unwrap();
        app.project_request(Request::Open(main.clone()));
        app.project_request(Request::Open(child.clone()));
        assert_eq!(app.buffers.len(), 1);
        assert_eq!(
            crate::editor::clipboard_image::image_root(app.active(), &app.project),
            Some(dir.clone())
        );
        for name in [
            "notes.pdf",
            "photo.JPG",
            "test.webp",
            "photo.jpeg",
            "photo.png",
        ] {
            app.project_request(Request::Open(dir.join(name)));
            assert_eq!(app.active().path.as_ref(), Some(&child));
            assert_eq!(app.viewer.selected, Some(dir.join(name)));
            assert!(app.show_pdf);
        }
        app.action(Action::TogglePdf, &ctx);
        assert!(app.viewer.selected.is_none() && app.show_pdf);
        app.project_request(Request::Open(dir.join("photo.png")));
        app.project_request(Request::Open(dir.join("main.pdf")));
        assert!(app.viewer.selected.is_none());
        app.config.enable_editor_tabs = true;
        app.project_request(Request::Open(main.clone()));
        assert_eq!(app.buffers.len(), 2);
        for (op, name) in [
            (Operation::File, "main.tex"),
            (Operation::Folder, "chapters"),
        ] {
            app.project_request(Request::Edit(op, dir.clone(), name.into(), None));
            let (operation, base, conflict) = app.tree.overwrite.take().unwrap();
            assert_eq!(
                conflict.filename,
                if op == Operation::File {
                    "main_1.tex"
                } else {
                    "chapters_1"
                }
            );
            let filename = conflict.relative;
            assert!(dir.join(name).exists());
            assert!(fs::metadata(&child).unwrap().len() > 0);
            app.project_request(Request::Overwrite(operation, base, filename));
            assert!(app.notices.is_none(), "{:?}", app.notices);
            if op == Operation::File {
                assert_eq!(fs::read_to_string(&main).unwrap(), "");
            } else {
                assert!(dir.join(name).is_dir() && !child.exists());
            }
        }
    }
    #[test]
    fn join_waits_for_all_unsaved_buffers() {
        let ctx = Context::default();
        let mut app = Texterm::new(
            &eframe::CreationContext::_new_kittest(ctx.clone()),
            Config::default(),
            Strings::default(),
            None,
            false,
        );
        let mut second = DocumentBuffer::new(None, BufferKind::Tex, "");
        second.insert("ç ã é 🙂", 4);
        app.buffers.push(second);
        app.request(Pending::Join, &ctx);
        assert!(matches!(app.pending, Some(Pending::Join)));
        assert_eq!(app.buffers[1].rope().to_string(), "ç ã é 🙂");
    }
    #[test]
    fn folder_change_waits_for_unsaved_buffers() {
        let creation = eframe::CreationContext::_new_kittest(Context::default());
        let mut app = Texterm::new(
            &creation,
            Config {
                show_hints_on_startup: false,
                ..Default::default()
            },
            Strings::default(),
            None,
            false,
        );
        app.buffers[0].insert("unsaved", 4);
        app.project_request(Request::Folder);
        assert!(matches!(app.pending, Some(Pending::Folder)));
        assert_eq!(app.buffers[0].rope().to_string(), "unsaved");
    }
    fn init_session_git(root: &Path) {
        assert!(
            std::process::Command::new("git")
                .args(["init", "-q", "-b", "main"])
                .env("GIT_TERMINAL_PROMPT", "0")
                .current_dir(root)
                .status()
                .unwrap()
                .success()
        );
    }
    #[test]
    fn session_sync_requires_host_and_released_writer() -> io::Result<()> {
        use crate::{collab::gui::Collaboration, files::writer_lock::ProjectWriter};
        let ctx = Context::default();
        let creation = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = Texterm::new(
            &creation,
            Config {
                collab_enabled: true,
                ..Default::default()
            },
            Strings::default(),
            None,
            false,
        );
        let dir = tempfile::tempdir()?;
        let root = dir.path().canonicalize()?;
        let file = root.join("main.tex");
        fs::write(
            &file,
            "ç ã é 😀
",
        )?;
        app.open_folder(root.clone(), false);
        app.collaboration = Collaboration::test_host(&root)?;
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
        while !app.collaboration.tree_online() {
            app.collaboration.poll(&ctx, Some(&root));
            assert!(std::time::Instant::now() < deadline && app.collaboration.running());
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(app.session_git_root().is_none());
        init_session_git(&root);
        app.config.git_sync_on_session_end = false;
        assert!(app.session_git_root().is_none());
        app.config.git_sync_on_session_end = true;
        app.config.git_mode = config::GitMode::Disabled;
        assert!(app.session_git_root().is_none());
        app.config.git_mode = config::GitMode::Simple;
        assert_eq!(app.session_git_root(), Some(root.clone()));
        app.collaboration.rotate();
        assert!(!app.collaboration.end_requested);
        assert!(!app.git.as_ref().unwrap().sync_requested);
        assert!(ProjectWriter::local(&file).is_err());
        app.finish(Pending::Folder, &ctx);
        assert!(matches!(app.switch_prompt.take(), Some(Pending::Folder)));
        let extra = root.join("ç ã é 🦀.bib");
        fs::write(&extra, "before\r\n")?;
        let mut draft = DocumentBuffer::open(extra.clone(), BufferKind::Tex)?;
        draft.edit(0..0, "draft\n");
        app.buffers.push(draft);
        app.end_host(true, &ctx);
        assert!(!app.collaboration.running(), "{:?}", app.notices);
        drop(ProjectWriter::local(&file)?);
        assert!(app.info != Some(Action::Git));
        let git = app.git.as_mut().unwrap();
        assert!(git.sync_requested);
        git.refresh = false;
        git.repo = Some(crate::integrations::git::Repository {
            root: root.clone(),
            count: 1,
            ..Default::default()
        });
        app.poll_session_sync();
        assert!(app.info == Some(Action::Git));
        let access = app.git_access();
        assert!(access.dirty);
        let git = app.git.as_mut().unwrap();
        assert_eq!(git.session_files, ["ç ã é 🦀.bib"]);
        assert!(git.request_sync(&access).is_none() && git.confirmation.is_some());
        assert!(git.confirmation_after_session);
        let mut listed = false;
        for _ in 0..3 {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800., 600.))),
                    ..Default::default()
                },
                |_| {
                    let access = crate::integrations::git::Access {
                        dirty: true,
                        ..Default::default()
                    };
                    ui::git_modal::show(&ctx, git, &app.config, &app.strings, access, &app.diffs);
                },
            );
            output.textures_delta.clear();
            listed |= output.shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.text().contains("Will save before committing: ç ã é 🦀.bib")));
        }
        assert!(listed);
        assert!(git.confirm_sync(&access, false).is_none());
        assert!(app.buffers.last().unwrap().dirty);
        assert_eq!(fs::read_to_string(&extra)?, "before\r\n");
        assert!(!app.collaboration.running());
        git.repo.as_mut().unwrap().preflight = Some("Missing upstream".into());
        assert!(
            git.request_sync(&access).is_none()
                && matches!(git.last, Some(Ok("Sync cancelled (changes not committed)")))
        );
        assert!(!app.collaboration.running());
        app.info = None;
        app.review_session_sync(&root, &ctx);
        let git = app.git.as_mut().unwrap();
        git.refresh = false;
        git.repo = Some(crate::integrations::git::Repository {
            root: root.clone(),
            ..Default::default()
        });
        app.poll_session_sync();
        assert!(app.info.is_none());
        assert!(matches!(
            app.git.as_ref().unwrap().last,
            Some(Ok("Up to date"))
        ));
        assert!(app.buffers.last().unwrap().dirty);
        app.review_session_sync(&root, &ctx);
        let git = app.git.as_mut().unwrap();
        git.refresh = false;
        git.repo.as_mut().unwrap().ahead = 1;
        app.poll_session_sync();
        let git = app.git.as_mut().unwrap();
        assert!(git.request_sync(&access).is_none());
        assert!(git.confirm_sync(&access, true).is_some());
        fs::write(&extra, "external\r\n")?;
        assert!(app.save_session_files().is_err());
        assert_eq!(fs::read_to_string(&extra)?, "external\r\n");
        fs::write(&extra, "before\r\n")?;
        app.save_session_files()?;
        assert_eq!(fs::read_to_string(&extra)?, "draft\r\nbefore\r\n");
        assert!(!app.buffers.last().unwrap().dirty);
        Ok(())
    }

    #[test]
    fn git_diff_steps_preserve_drafts_and_apply_advances_to_last_conflict() -> io::Result<()> {
        use crate::diff::Resolution;
        use crate::integrations::git::{Comparison, Job, Visit};
        let dir = tempfile::tempdir()?;
        let root = dir.path().canonicalize()?;
        init_session_git(&root);
        let run = |args: &[&str]| {
            std::process::Command::new("git")
                .args([
                    "-c",
                    "user.name=Test",
                    "-c",
                    "user.email=test@example.org",
                    "-c",
                    "commit.gpgsign=false",
                    "-c",
                    "core.autocrlf=false",
                ])
                .args(args)
                .current_dir(&root)
                .output()
                .unwrap()
                .status
                .success()
        };
        let paths = ["a.tex", "ç ã é 🦀.tex"];
        let commit = |text: &str| -> io::Result<()> {
            for name in paths {
                fs::write(root.join(name), text)?;
            }
            assert!(run(&["add", "."]) && run(&["commit", "-m", "file"]));
            Ok(())
        };
        commit("ancestor\n")?;
        assert!(run(&["checkout", "-b", "incoming"]));
        commit("remote\n")?;
        assert!(run(&["checkout", "main"]));
        commit("local\n")?;
        assert!(!run(&[
            "-c",
            "merge.conflictStyle=diff3",
            "merge",
            "incoming"
        ]));
        let ctx = Context::default();
        let creation = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = Texterm::new(
            &creation,
            Config::default(),
            Strings::default(),
            None,
            false,
        );
        app.open_folder(root.clone(), false);
        let wait = |app: &mut Texterm| {
            let start = std::time::Instant::now();
            loop {
                app.git
                    .as_mut()
                    .unwrap()
                    .poll(&ctx, &app.strings, Some(&root), None, false);
                app.poll_diffs(&ctx);
                let git = app.git.as_ref().unwrap();
                if !git.busy() && app.diffs.queued.is_none() {
                    assert!(
                        git.error.is_none() && !matches!(git.last, Some(Err(_))),
                        "{:?} {:?}",
                        git.error,
                        git.last
                    );
                    break;
                }
                assert!(start.elapsed().as_secs() < 30);
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        };
        wait(&mut app);
        app.git.as_mut().unwrap().start(
            &ctx,
            &app.strings,
            Job::Compare(paths[0].into(), Visit::Focus),
            Default::default(),
        );
        wait(&mut app);
        let file = root.join(paths[0]);
        let external = fs::read_to_string(&file)?.replace("ancestor\n", "changed base\n");
        fs::write(&file, &external)?;
        app.git.as_mut().unwrap().refresh = true;
        wait(&mut app);
        assert!(app.diffs.views[0].stale);
        app.diffs.queued = Some((paths[0].into(), Visit::Reload));
        wait(&mut app);
        assert!(!app.diffs.views[0].stale);
        assert_eq!(
            app.diffs.views[0].document.hunks[0].base.as_deref(),
            Some("changed base\n")
        );
        app.diffs.views[0]
            .document
            .select_all(Resolution::KeepLocal);
        app.step_diff(0, true);
        wait(&mut app);
        assert_eq!(app.diffs.active, Some(1));
        app.diffs.views[1]
            .document
            .select_all(Resolution::Custom("ç ã é 🦀\n".into()));
        app.step_diff(1, false);
        assert_eq!(app.diffs.active, Some(0));
        for (name, expected) in paths.into_iter().zip(["local\n", "ç ã é 🦀\n"]) {
            let view = &app.diffs.views[app.diffs.active.unwrap()];
            assert_eq!(view.document.relative_path, name);
            assert_eq!(view.document.resolve().unwrap(), expected);
            let ui::diff_view::Source::Git(rev) = &view.source else {
                panic!()
            };
            let job = Job::Resolve(Box::new(Comparison {
                document: view.document.clone(),
                revision: *rev.clone(),
            }));
            app.git
                .as_mut()
                .unwrap()
                .start(&ctx, &app.strings, job, Default::default());
            wait(&mut app);
            assert_eq!(fs::read_to_string(root.join(name))?, expected);
        }
        assert!(app.diffs.views.is_empty() && app.diffs.active.is_none());
        assert!(matches!(
            app.git.as_ref().unwrap().last,
            Some(Ok("All conflicts resolved"))
        ));
        Ok(())
    }

    #[test]
    fn isolated_main_conflict_preserves_both_revisions() -> io::Result<()> {
        use std::time::{Duration, Instant};
        for (save, large, transition) in [
            (true, true, true),
            (true, false, false),
            (false, false, false),
            (true, true, false),
            (false, false, true),
        ] {
            let dir = tempfile::tempdir()?;
            let root = dir.path().canonicalize()?;
            let main = root.join("main.tex");
            let seed = format!(
                "\\documentclass{{article}}\n\\input{{sec_crlf}}\n{}\\end{{document}}\n",
                if large {
                    "% long line\n".repeat(1500)
                } else {
                    String::new()
                }
            );
            fs::write(&main, &seed)?;
            fs::write(root.join("sec_crlf.tex"), "section\r\n")?;
            let ctx = Context::default();
            let creation = eframe::CreationContext::_new_kittest(ctx.clone());
            let mut app = Texterm::new(
                &creation,
                Config {
                    collab_enabled: true,
                    ui_style: if save { "tui" } else { "modern_gui" }.into(),
                    enable_editor_tabs: true,
                    show_hints_on_startup: false,
                    ..Default::default()
                },
                Strings::default(),
                None,
                false,
            );
            let clean = large && transition;
            if !transition || clean {
                init_session_git(&root);
            }
            app.open_folder(root.clone(), false);
            app.collaboration = crate::collab::gui::Collaboration::test_host_mode(&root, true)?;
            let deadline = Instant::now() + Duration::from_secs(15);
            while app.buffers.len() != 2 || app.buffers.iter().any(|b| b.shared_id().is_none()) {
                app.collaboration
                    .poll(&ctx, app.project.project_root.as_deref());
                app.collaboration.confirm_test_copy();
                app.poll_session_copy(&ctx);
                if app.collaboration.tree_online() && app.buffers.len() == 1 {
                    let copy = app.project.project_root.clone().unwrap();
                    assert!(app.open_project_file(copy.join("sec_crlf.tex")));
                    assert!(app.open_project_file(copy.join("main.tex")));
                }
                app.collaboration
                    .sync_buffers(&mut app.buffers, 0, &mut app.tabstops);
                assert!(
                    Instant::now() < deadline && app.collaboration.running(),
                    "{:?}",
                    app.collaboration.error
                );
                std::thread::sleep(Duration::from_millis(5));
            }
            app.buffers[1].edit(0..0, "secondary edit\n");
            assert!(app.save(1));
            let end = app.buffers[0].len();
            app.buffers[0].edit(end..end, "SESSION ç ã é 😀\n");
            if save {
                assert!(app.save(0));
            }
            if !clean {
                fs::write(&main, format!("EXTERNAL ç ã é 😀\n{seed}"))?;
            }
            if transition && !clean {
                app.finish(Pending::Folder, &ctx);
            } else {
                app.end_host(true, &ctx);
            }
            app.poll_session_copy(&ctx);
            assert!(!app.git.as_ref().unwrap().sync_requested);
            if clean {
                let until = Instant::now() + Duration::from_secs(15);
                while app.collaboration.copy_busy() {
                    ctx.run_ui(Default::default(), |_| {
                        app.collaboration.copy_dialog(&ctx, &app.config);
                    })
                    .textures_delta
                    .clear();
                    app.poll_session_copy(&ctx);
                    assert!(Instant::now() < until);
                    std::thread::sleep(Duration::from_millis(5));
                }
                assert!(app.git.as_ref().unwrap().sync_requested);
                assert_eq!(app.project.project_root.as_ref(), Some(&root));
                assert_eq!(
                    fs::read_to_string(&main)?,
                    format!("{seed}SESSION ç ã é 😀\n")
                );
                drop(crate::files::writer_lock::ProjectWriter::local(&main)?);
                continue;
            }
            let (session, external) = app.collaboration.test_view()?;
            assert_eq!(session, format!("{seed}SESSION ç ã é 😀\n"));
            assert_eq!(external, format!("EXTERNAL ç ã é 😀\n{seed}"));
            assert_eq!(fs::read_to_string(&main)?, external);
            assert_eq!(
                fs::read_to_string(root.join("sec_crlf.tex"))?,
                "secondary edit\r\nsection\r\n"
            );
            app.poll_diffs(&ctx);
            assert!(app.diffs.active.is_some());
            // Exercise the actual editor pane at the minimum window size.
            let mut render = |events| {
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        events,
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(800., 600.),
                        )),
                        ..Default::default()
                    },
                    |ui| {
                        ui::widgets::sync_style(ui.ctx(), &app.config);
                        app.diff_pane(ui);
                    },
                );
                output.textures_delta.clear();
                output
                    .shapes
                    .iter()
                    .filter_map(|item| match &item.shape {
                        egui::Shape::Text(t)
                            if item.clip_rect.contains(t.pos + egui::vec2(4., 4.)) =>
                        {
                            Some((t.galley.text().to_owned(), t.pos + egui::vec2(4., 4.)))
                        }
                        _ => None,
                    })
                    .collect::<Vec<_>>()
            };
            let click = |pos| {
                let button = |pressed| egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                };
                vec![egui::Event::PointerMoved(pos), button(true), button(false)]
            };
            let visible = render(vec![]);
            for expected in [
                "Session Conflict",
                "Original",
                "Session",
                "EXTERNAL ç ã é 😀",
            ] {
                assert!(
                    visible.iter().any(|(text, _)| text.contains(expected)),
                    "{expected} missing from {visible:?}"
                );
            }
            let remote = visible
                .iter()
                .find(|(text, _)| text.contains("Accept All Remote"))
                .unwrap()
                .1;
            render(click(remote));
            let ready = render(vec![]);
            let finalize = ready
                .iter()
                .find(|(text, _)| text.contains("Apply & Mark Resolved"))
                .unwrap()
                .1;
            assert_eq!(fs::read_to_string(&main)?, external);
            render(click(finalize));
            assert!(!app.collaboration.merging());
            let deadline = Instant::now() + Duration::from_secs(10);
            while app.collaboration.copy_busy() {
                ctx.run_ui(Default::default(), |_| {
                    app.collaboration.copy_dialog(&ctx, &app.config);
                })
                .textures_delta
                .clear();
                if !transition {
                    app.poll_session_copy(&ctx);
                } else {
                    app.collaboration.take_reopen();
                }
                assert!(Instant::now() < deadline);
                std::thread::sleep(Duration::from_millis(5));
            }
            assert!(!app.git.as_ref().unwrap().sync_requested);
            assert_eq!(
                fs::read_to_string(&main)?,
                format!("{external}SESSION ç ã é 😀\n")
            );
        }
        Ok(())
    }
    #[test]
    fn recovered_session_opens_refreshes_and_guards_unsaved_tabs() -> io::Result<()> {
        let ctx = Context::default();
        let creation = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = Texterm::new(
            &creation,
            Config::default(),
            Strings::default(),
            None,
            false,
        );
        let dir = tempfile::tempdir()?;
        let root = dir.path().canonicalize()?;
        let main = root.join("main.tex");
        fs::write(&main, "original")?;
        use crate::collab::isolation::Recovered;
        app.config.enable_editor_tabs = true;
        fs::create_dir(root.join(".git"))?;
        let section = root.join("ç ã é 😀.tex");
        fs::write(&section, "recovered\r\n")?;
        app.recovered(
            Recovered {
                root: root.clone(),
                written: 1,
                sources: vec!["ç ã é 😀.tex".into()],
            },
            &ctx,
        );
        assert!(app.project.entries.contains(&main));
        assert_eq!(app.buffers[0].path.as_ref(), Some(&section));
        assert_eq!(app.buffers[0].rope().to_string(), "recovered\r\n");
        app.open_project_file(main.clone());
        assert_eq!(app.project.project_root.as_ref(), Some(&root));
        assert!(
            app.build_status
                .as_deref()
                .unwrap()
                .starts_with("Recovered 1 file ")
        );
        fs::write(&main, "ç ã é 😀\r\n")?;
        app.recovered(
            Recovered {
                root,
                written: 2,
                ..Default::default()
            },
            &ctx,
        );
        assert_eq!(app.buffers[0].rope().to_string(), "ç ã é 😀\r\n");
        app.buffers[0].edit(0..0, "unsaved");
        let another = tempfile::tempdir()?;
        app.recovered(
            Recovered {
                root: another.path().to_owned(),
                written: 1,
                ..Default::default()
            },
            &ctx,
        );
        assert!(matches!(app.pending, Some(Pending::Recovered)));
        assert!(app.buffers[0].rope().to_string().starts_with("unsaved"));
        Ok(())
    }
    #[test]
    fn typed_completions_in_local_and_hosted_files() -> std::io::Result<()> {
        use std::time::{Duration, Instant};
        const SOURCE: &str = "ç ã é 😀\r\n";
        for (shared, style) in [(false, "tui"), (true, "modern_gui")] {
            let dir = tempfile::tempdir()?;
            let root = dir.path().canonicalize()?;
            let path = root.join("main.tex");
            fs::write(&path, SOURCE)?;
            let ctx = Context::default();
            let config = Config {
                show_hints_on_startup: false,
                ui_style: style.into(),
                collab_enabled: shared,
                ..Default::default()
            };
            let creation = eframe::CreationContext::_new_kittest(ctx.clone());
            let mut app = Texterm::new(&creation, config, Strings::default(), None, false);
            app.notices = None;
            app.bindings = Bindings::parse(keybinds::TEMPLATE).unwrap();
            app.project = Project::open(root.clone())?;
            assert!(app.open_project_file(path));
            let mut frame = eframe::Frame::_new_kittest();
            let mut run = |app: &mut Texterm, events| {
                let input = egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800., 600.))),
                    events,
                    ..Default::default()
                };
                let mut output = ctx.run_ui(input, |ui| app.ui(ui, &mut frame));
                output.textures_delta.clear();
                output.shapes
            };
            if shared {
                app.collaboration = crate::collab::gui::Collaboration::test_host(&root)?;
                let deadline = Instant::now() + Duration::from_secs(10);
                while app.active().shared_id().is_none() {
                    run(&mut app, vec![]);
                    assert!(
                        Instant::now() < deadline,
                        "host did not bind: {:?}",
                        app.collaboration.error
                    );
                    std::thread::sleep(Duration::from_millis(10));
                }
            }
            let key = |key| Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            };
            let typing = |text: &str| {
                text.chars()
                    .map(|ch| Event::Text(ch.to_string()))
                    .collect::<Vec<_>>()
            };
            for mode in ["standard", "vim"] {
                let mut config = app.config.clone();
                config.editor_mode = mode.into();
                config.snippets_enabled = true;
                app.set_config(config, &ctx);
                if mode == "vim" {
                    run(&mut app, vec![Event::Text("i".into())]);
                    assert_eq!(app.vim.mode, VimMode::Insert);
                }
                for (input, label) in [
                    (r"\begin{doc}", "document"),
                    (r"\begin{ali", "align"),
                    ("begdoc", "document"),
                    (r"\sec", r"\section{}"),
                ] {
                    let b = &mut app.buffers[0];
                    b.replace(SOURCE.chars().count()..b.len(), "");
                    b.move_to(b.len(), false);
                    // Exercise the paired brace across frames. Batch the other
                    // keystrokes to stay within the host's frame rate limit.
                    if input == r"\begin{doc}" {
                        for event in typing(input) {
                            run(&mut app, vec![event]);
                        }
                    } else {
                        run(&mut app, typing(input));
                    }
                    let shapes = run(&mut app, vec![]);
                    assert_eq!(app.active().shared_id().is_some(), shared);
                    assert!(app.notices.is_none(), "{:?}", app.notices);
                    assert!(
                        app.completion.is_some(),
                        "{style} {mode} {input}: {}",
                        app.active().rope()
                    );
                    let visible = shapes.iter().any(|s| {
                        matches!(&s.shape, egui::Shape::Text(t)
                            if t.galley.text() == label && s.clip_rect.intersects(Rect::from_min_size(t.pos, t.galley.size())))
                    });
                    assert!(visible, "{style} {mode} {input}: missing visible {label}");
                    if input == r"\sec" {
                        continue;
                    }
                    run(
                        &mut app,
                        vec![key(if input == "begdoc" {
                            Key::Enter
                        } else {
                            Key::Tab
                        })],
                    );
                    let text = app.active().rope().to_string();
                    assert!(
                        text.starts_with(&format!("{SOURCE}\\begin{{{label}}}\r\n")),
                        "{text}"
                    );
                    assert!(text.ends_with(&format!("\r\n\\end{{{label}}}")), "{text}");
                    assert_eq!(text.matches(r"\end{").count(), 1);
                    assert!(app.completion.is_none());
                    if input == "begdoc" {
                        run(&mut app, vec![key(Key::Tab)]);
                        assert!(app.tabstops.is_none());
                    }
                }
                // Disabling snippets also dismisses an already visible command menu.
                let mut config = app.config.clone();
                config.snippets_enabled = false;
                app.set_config(config, &ctx);
                assert!(app.completion.is_none());
                for part in [r"\beg", "in{", "doc", "}"] {
                    run(&mut app, typing(part));
                    assert!(app.completion.is_none());
                }
                assert!(app.active().rope().to_string().ends_with(r"\begin{doc}"));
                assert_eq!(app.collaboration.tree_online(), shared);
            }
            app.collaboration.stop();
        }
        Ok(())
    }

    #[test]
    fn snippet_keys_share_editor_focus_and_terminate_at_zero() {
        let ctx = Context::default();
        let creation = eframe::CreationContext::_new_kittest(ctx.clone());
        let config = Config {
            show_hints_on_startup: false,
            ..Default::default()
        };
        let mut app = Texterm::new(&creation, config, Strings::default(), None, false);
        app.notices = None;
        app.bindings = Bindings::parse(keybinds::TEMPLATE).unwrap();
        let mut frame = eframe::Frame::_new_kittest();
        let mut run = |app: &mut Texterm, events| {
            ctx.run_ui(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ui| app.ui(ui, &mut frame),
            )
            .textures_delta
            .clear();
        };
        let key = |key, modifiers| Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        };
        let tab = || key(Key::Tab, Modifiers::NONE);
        run(
            &mut app,
            vec![key(Key::C, Modifiers::CTRL | Modifiers::SHIFT)],
        );
        assert_eq!(app.active().rope().slice(app.active().selected()), "red");
        run(
            &mut app,
            vec![
                Event::Text("blue".into()),
                tab(),
                Event::Text("XYZ".into()),
                tab(),
            ],
        );
        assert_eq!(app.active().rope().to_string(), r"\textcolor{blue}{XYZ}");
        assert_eq!(app.active().cursor, app.active().len());
        assert!(app.tabstops.is_none());
        app.buffers[0] = DocumentBuffer::new(None, BufferKind::Tex, "$");
        app.buffers[0].move_to(1, false);
        run(&mut app, vec![Event::Text("a_".into()), tab()]);
        assert_eq!(app.active().rope().to_string(), "$a_{}");
        assert_eq!(app.active().cursor, 5);
        app.buffers[0] = DocumentBuffer::new(None, BufferKind::Tex, "");
        run(
            &mut app,
            vec![
                Event::Text("mk//xsr".into()),
                tab(),
                Event::Text("y".into()),
            ],
        );
        assert_eq!(app.active().rope().to_string(), r"$\frac{x^2}{y}$");
        run(&mut app, vec![key(Key::Tab, Modifiers::SHIFT)]);
        assert_eq!(app.active().rope().slice(app.active().selected()), "x^2");
        run(&mut app, vec![tab(), tab(), tab()]);
        assert!(app.tabstops.is_none());
        assert_eq!(app.active().cursor, app.active().len());
        run(&mut app, vec![Event::Text(" mk".into())]);
        assert_eq!(app.active().rope().to_string(), r"$\frac{x^2}{y}$ $$");
        run(&mut app, vec![key(Key::Z, Modifiers::CTRL)]);
        assert_eq!(app.active().rope().to_string(), r"$\frac{x^2}{y}$ mk");
        assert!(app.tabstops.is_none());
        app.config.editor_mode = "vim".into();
        app.buffers[0] = DocumentBuffer::new(None, BufferKind::Tex, "$words$");
        app.buffers[0].move_to(1, false);
        app.buffers[0].move_to(6, true);
        app.vim.mode = VimMode::Visual;
        run(&mut app, vec![tab()]);
        assert_eq!(app.active().rope().to_string(), "$$");
        run(&mut app, vec![Event::Text("sq".into()), tab()]);
        assert_eq!(app.active().rope().to_string(), r"$\sqrt{words}$");
        assert_eq!(app.active().rope().slice(app.active().selected()), "words");
        assert_eq!(app.vim.mode, VimMode::Insert);
        run(&mut app, vec![key(Key::Escape, Modifiers::NONE)]);
        assert_eq!(app.vim.mode, VimMode::Normal);
        assert!(app.tabstops.is_none());
        for mode in [VimMode::Normal, VimMode::Insert] {
            app.buffers[0] = DocumentBuffer::new(None, BufferKind::Tex, "words");
            app.vim.mode = mode;
            run(&mut app, vec![]);
            let start = ctx.read_response(app.editor_id()).unwrap().rect.min + vec2(1., 6.);
            let end = start + vec2(64., 0.);
            let pointer = |pos, pressed| Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            };
            run(
                &mut app,
                vec![Event::PointerMoved(start), pointer(start, true)],
            );
            assert_eq!(app.vim.mode, mode);
            run(&mut app, vec![Event::PointerMoved(end)]);
            run(&mut app, vec![pointer(end, false)]);
            assert_eq!(app.vim.mode, VimMode::Visual);
            assert_eq!(app.active().rope().slice(app.active().selected()), "words");
            run(&mut app, vec![tab(), Event::Text("s".into())]);
            assert_eq!(
                app.active().snippet_session.stashed_visual.as_deref(),
                Some("words")
            );
            run(&mut app, vec![Event::Text("q".into()), tab()]);
            assert_eq!(app.active().rope().to_string(), r"\sqrt{words}");
            assert_eq!(app.active().rope().slice(app.active().selected()), "words");
            run(&mut app, vec![key(Key::Escape, Modifiers::NONE)]);
        }
    }
    #[test]
    fn text_fields_own_navigation_clipboard_and_submit_even_with_vim() {
        use egui::os::OperatingSystem;
        for (multiline, os) in [false, true].into_iter().flat_map(|multi| {
            [OperatingSystem::Mac, OperatingSystem::Windows].map(|os| (multi, os))
        }) {
            let ctx = Context::default();
            ctx.set_os(os);
            let creation = eframe::CreationContext::_new_kittest(ctx.clone());
            let mut app = Texterm::new(
                &creation,
                Config {
                    editor_mode: "vim".into(),
                    show_hints_on_startup: false,
                    ..Default::default()
                },
                Strings::default(),
                None,
                false,
            );
            app.notices = None;
            app.bindings = Bindings::parse(
                &keybinds::TEMPLATE
                    .replace("toggle_tabs = \"F4\"", "toggle_tabs = \"Left\"")
                    .replace("toggle_pdf = \"F8\"", "toggle_pdf = \"Home\""),
            )
            .unwrap();
            let tabs = app.config.enable_editor_tabs;
            let pdf = app.show_pdf;
            let id = Id::new("test_field");
            let mut value = "ç ã é 🙂".to_owned();
            let mut frame = |app: &mut Texterm, focus, events| {
                let mut submitted = false;
                ctx.run_ui(
                    egui::RawInput {
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        if focus {
                            ui.memory_mut(|m| m.request_focus(id));
                        } else {
                            assert!(app.field_focused(&ctx));
                            app.handle_input(&ctx);
                        }
                        let edit = if multiline {
                            egui::TextEdit::multiline(&mut value)
                        } else {
                            egui::TextEdit::singleline(&mut value)
                        };
                        let response = ui.add(edit.id(id));
                        submitted =
                            response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                    },
                )
                .textures_delta
                .clear();
                (value.clone(), submitted)
            };
            let key = |key, modifiers| Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers,
            };
            let command = text_edit_command(os);
            frame(&mut app, true, vec![]);
            app.focus_editor = true;
            let (text, _) = frame(
                &mut app,
                false,
                vec![
                    key(Key::Home, Modifiers::NONE),
                    key(Key::ArrowRight, command),
                    key(Key::End, command),
                    key(Key::ArrowLeft, Modifiers::SHIFT),
                    Event::Copy,
                    Event::Cut,
                    Event::Paste("🌍".into()),
                ],
            );
            assert_eq!(text, "ç ã é 🌍");
            let (text, _) = frame(
                &mut app,
                false,
                vec![
                    key(Key::Home, command),
                    key(Key::A, command),
                    Event::Text("iç ã é 🙂".into()),
                ],
            );
            assert_eq!(text, "iç ã é 🙂");
            let (text, submit) = frame(&mut app, false, vec![key(Key::Enter, Modifiers::NONE)]);
            assert_eq!(submit, !multiline);
            assert_eq!(text.ends_with('\n'), multiline);
            assert_eq!(app.config.enable_editor_tabs, tabs);
            assert_eq!(app.show_pdf, pdf);
            assert_eq!(app.active().len(), 0);
            assert_eq!(app.vim.mode, VimMode::Normal);
        }
    }

    #[test]
    fn find_escape_closes_only_the_field_then_global_keys_resume() {
        let ctx = Context::default();
        let creation = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = Texterm::new(
            &creation,
            Config {
                show_hints_on_startup: false,
                ..Default::default()
            },
            Strings::default(),
            None,
            false,
        );
        app.notices = None;
        app.bindings = Bindings::parse(keybinds::TEMPLATE).unwrap();
        let mut frame = eframe::Frame::_new_kittest();
        let mut run = |app: &mut Texterm, events| {
            ctx.run_ui(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ui| app.ui(ui, &mut frame),
            )
            .textures_delta
            .clear();
        };
        let key = |key| Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        run(&mut app, vec![]);
        app.action(Action::Find, &ctx);
        run(&mut app, vec![]);
        assert!(app.field_focused(&ctx));
        let pdf = app.show_pdf;
        run(&mut app, vec![key(Key::F8), Event::Text("ç ã é 🙂".into())]);
        assert_eq!(app.show_pdf, pdf);
        run(&mut app, vec![key(Key::Escape)]);
        assert!(app.find.is_none());
        let mut release = key(Key::F8);
        if let Event::Key { pressed, .. } = &mut release {
            *pressed = false;
        }
        run(&mut app, vec![release, key(Key::F8)]);
        assert_ne!(app.show_pdf, pdf);
    }

    #[test]
    fn chat_dock_focus_and_git_modal_lifecycle() {
        let ctx = Context::default();
        let creation = eframe::CreationContext::_new_kittest(ctx.clone());
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let config = Config {
            show_hints_on_startup: false,
            show_project_tree: true,
            ai_enabled: true,
            ai_base_url: format!("http://{}/v1", listener.local_addr().unwrap()),
            ai_include_active_context: false,
            ..Config::default()
        };
        let mut app = Texterm::new(&creation, config, Strings::default(), None, false);
        app.notices = None;
        app.show_pdf = true;
        app.bindings = Bindings::parse(keybinds::TEMPLATE).unwrap();
        let mut frame = eframe::Frame::_new_kittest();
        let mut render = |app: &mut Texterm, events| {
            ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1360., 780.))),
                    events,
                    ..Default::default()
                },
                |ui| app.ui(ui, &mut frame),
            )
            .textures_delta
            .clear();
        };
        let key = |key, modifiers| Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        };
        render(&mut app, vec![]);
        let root = tempfile::tempdir().unwrap();
        let main = root.path().join("main.tex");
        fs::write(&main, "").unwrap();
        app.project = Project::open(root.path().to_owned()).unwrap();
        app.project.restore(&mut app.config).unwrap();
        assert!(app.open_project_file(main));
        render(&mut app, vec![]);
        render(&mut app, vec![key(Key::F9, Modifiers::NONE)]);
        render(
            &mut app,
            vec![
                Event::Text("draft".into()),
                key(Key::Enter, Modifiers::SHIFT),
                Event::Text("two".into()),
            ],
        );
        assert!(app.chat.as_ref().unwrap().open);
        assert_eq!(app.chat.as_ref().unwrap().draft(), "draft\ntwo");
        assert_eq!(app.active().len(), 0);
        assert!(app.pdf_bounds.right() <= 1360. - 300.);
        assert!(app.editor_rect.width() > 260.);
        render(
            &mut app,
            vec![key(Key::A, Modifiers::CTRL | Modifiers::SHIFT)],
        );
        assert!(!app.chat.as_ref().unwrap().open);
        render(
            &mut app,
            vec![key(Key::G, Modifiers::CTRL | Modifiers::SHIFT)],
        );
        assert_eq!(
            listener.accept().unwrap_err().kind(),
            std::io::ErrorKind::WouldBlock
        );
        assert_eq!(app.info, Some(Action::Git));
        app.git.as_mut().unwrap().repo = Some(Default::default());
        render(&mut app, vec![]);
        render(&mut app, vec![key(Key::Escape, Modifiers::NONE)]);
        assert!(app.info.is_none());
        // A second press of F10 or F9 closes what the first one opened, even
        // while the modal or the chat prompt holds the keyboard.
        let tap = |k| {
            let mut release = key(k, Modifiers::NONE);
            if let Event::Key { pressed, .. } = &mut release {
                *pressed = false;
            }
            // Release first: the earlier presses above were never released.
            vec![release.clone(), key(k, Modifiers::NONE), release]
        };
        render(&mut app, tap(Key::F10));
        assert_eq!(app.info, Some(Action::Git));
        render(&mut app, vec![]);
        render(&mut app, tap(Key::F10));
        assert!(app.info.is_none());
        render(&mut app, tap(Key::F9));
        render(&mut app, vec![]);
        assert!(app.chat.as_ref().unwrap().open);
        render(&mut app, tap(Key::F9));
        assert!(!app.chat.as_ref().unwrap().open);
        render(&mut app, vec![Event::Text("editor".into())]);
        assert_eq!(*app.active().rope(), "editor");
    }

    #[test]
    fn keyboard_and_pointer_edit_the_same_document() {
        let ctx = Context::default();
        let creation = eframe::CreationContext::_new_kittest(ctx.clone());
        let config = Config {
            show_hints_on_startup: false,
            ..Config::default()
        };
        let mut app = Texterm::new(&creation, config, Strings::default(), None, false);
        app.notices = None;
        app.bindings = Bindings::parse(keybinds::TEMPLATE).unwrap();
        let mut frame = eframe::Frame::_new_kittest();
        let mut run = |app: &mut Texterm, events| {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(640.0, 480.0))),
                events,
                ..Default::default()
            };
            ctx.run_ui(input, |ui| app.ui(ui, &mut frame))
                .textures_delta
                .clear();
        };
        let key = |key, modifiers| Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        };
        run(&mut app, vec![Event::Text("alpha beta".into())]);
        run(&mut app, vec![Event::Text("🙂".into())]);
        for (k, steps) in [(Key::Z, [10, 6, 5, 0]), (Key::Y, [5, 6, 10, 11])] {
            for (index, len) in steps.into_iter().enumerate() {
                let repeat = index > 0;
                run(
                    &mut app,
                    vec![Event::Key {
                        key: k,
                        physical_key: None,
                        pressed: true,
                        repeat,
                        modifiers: Modifiers::CTRL,
                    }],
                );
                assert_eq!((app.active().len(), app.active().cursor), (len, len));
            }
        }
        run(&mut app, vec![key(Key::Z, Modifiers::CTRL)]);
        run(
            &mut app,
            vec![
                key(Key::ArrowLeft, Modifiers::SHIFT),
                key(Key::ArrowLeft, Modifiers::SHIFT),
            ],
        );
        assert_eq!(app.active().selected(), 8..10);
        run(&mut app, vec![key(Key::B, Modifiers::CTRL)]);
        assert_eq!(app.active().rope().to_string(), "alpha be\\textbf{ta}");

        let rect = ctx.read_response(app.editor_id()).unwrap().rect;
        let pos = rect.min + vec2(1.0, 6.0);
        let pointer = |pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        run(&mut app, vec![Event::PointerMoved(pos), pointer(true)]);
        run(&mut app, vec![pointer(false)]);
        run(&mut app, vec![Event::Text("X".into())]);
        assert_eq!(app.active().rope().to_string(), "Xalpha be\\textbf{ta}");
        app.buffers[0] = DocumentBuffer::new(None, BufferKind::Tex, "a\r\nβcd");
        app.buffers[0].move_to(5, false);
        run(&mut app, vec![Event::Text("X".into())]);
        assert_eq!(app.active().rope().to_string(), "a\r\nβcXd");
        run(&mut app, vec![key(Key::Backspace, Modifiers::NONE)]);
        assert_eq!(app.active().rope().to_string(), "a\r\nβcd");
        assert_eq!(app.active().cursor, 5);
        let rect = ctx.read_response(app.editor_id()).unwrap().rect;
        let font = FontId::new(app.config.editor_font_size, app.font.clone());
        let size = ctx.fonts_mut(|fonts| {
            fonts
                .layout_no_wrap("βc".into(), font, egui::Color32::WHITE)
                .size()
        });
        let middle = rect.min + vec2(size.x, size.y * 1.5);
        let press = |pressed| Event::PointerButton {
            pos: middle,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        app.buffers[0].move_to(3, false);
        run(&mut app, vec![Event::PointerMoved(middle), press(true)]);
        run(&mut app, vec![press(false)]);
        assert_eq!(app.active().cursor, 5);
        run(&mut app, vec![key(Key::Backspace, Modifiers::NONE)]);
        assert_eq!(app.active().rope().to_string(), "a\r\nβd");
        app.buffers[0] = DocumentBuffer::new(
            None,
            BufferKind::Tex,
            &format!("çãé🙂\r\n\r\n{}", "word ".repeat(55)),
        );
        run(&mut app, vec![]);
        let start = ctx.read_response(app.editor_id()).unwrap().rect.min + vec2(1., 5.);
        let end = app.editor_rect.max + vec2(15., 15.);
        let button = |pos, pressed| Event::PointerButton {
            pos,
            pressed,
            button: PointerButton::Primary,
            modifiers: Modifiers::NONE,
        };
        run(
            &mut app,
            vec![Event::PointerMoved(start), button(start, true)],
        );
        run(&mut app, vec![Event::PointerMoved(end)]);
        let anchor = app.active().selection.unwrap();
        assert!(app.active().cursor >= 8);
        run(
            &mut app,
            vec![Event::PointerMoved(start + vec2(0., size.y))],
        );
        assert_eq!(app.active().selection, Some(anchor));
        run(&mut app, vec![Event::PointerMoved(end), button(end, false)]);
        assert!(app.selection_drag.is_none());
        app.buffers[0] = DocumentBuffer::new(None, BufferKind::Tex, "");
        run(
            &mut app,
            vec![
                Event::Text(r"\begin".into()),
                Event::Text("{".into()),
                Event::Text("al".into()),
            ],
        );
        assert!(app.completion.is_some());
        run(
            &mut app,
            vec![key(Key::N, Modifiers::CTRL), key(Key::Tab, Modifiers::NONE)],
        );
        assert_eq!(
            app.active().rope().to_string(),
            "\\begin{align*}\n    \n\\end{align*}"
        );
        run(&mut app, vec![key(Key::Tab, Modifiers::SHIFT)]);
        assert_eq!(
            app.active().rope().to_string(),
            "\\begin{align*}\n\n\\end{align*}"
        );
        run(&mut app, vec![key(Key::Comma, Modifiers::CTRL)]);
        assert!(app.settings.is_some());
        assert_eq!(app.buffers.len(), 1);

        app.settings = None;
        app.focus_editor = true;
        app.config.word_wrap = true;
        app.config.show_problems_panel = true;
        app.buffers[0] = DocumentBuffer::new(
            None,
            BufferKind::Tex,
            &format!(
                "\\section{{Title}}\n{}\n\\section{{Next}}\nbody",
                "word ".repeat(80)
            ),
        );
        run(
            &mut app,
            vec![key(Key::OpenBracket, Modifiers::CTRL | Modifiers::SHIFT)],
        );
        assert_eq!(app.active().collapsed.len(), 2);
        run(
            &mut app,
            vec![key(Key::CloseBracket, Modifiers::CTRL | Modifiers::SHIFT)],
        );
        assert!(app.active().collapsed.is_empty());
        app.config.editor_mode = "vim".into();
        run(&mut app, vec![Event::Text("za".into())]);
        assert!(app.active().collapsed.contains(&0));
        run(&mut app, vec![Event::Text("j".into())]);
        assert_eq!(app.active().line(), 2);
        {
            let (code, action) = (Key::F11, Action::KeyRef);
            run(&mut app, vec![key(code, Modifiers::NONE)]);
            assert_eq!(app.info, Some(action));
            run(&mut app, vec![key(Key::Escape, Modifiers::NONE)]);
            assert!(app.info.is_none());
        }

        let root = tempfile::tempdir().unwrap();
        app.config.editor_mode = "standard".into();
        app.config.snippets_enabled = false;
        app.config.image_include_caption = false;
        app.config.image_include_label = false;
        app.buffers[0] = DocumentBuffer::new(None, BufferKind::Tex, "");
        app.figure = Some(crate::snippets::engine::Figure::insert(
            &mut app.buffers[0],
            root.path(),
            &app.config,
            &app.strings,
            arboard::ImageData {
                width: 1,
                height: 1,
                bytes: vec![12, 20, 30, 255].into(),
            },
        ));
        run(&mut app, vec![Event::Text("figure".into())]);
        let path = root.path().join("images/figure.png");
        assert!(!path.exists());
        run(&mut app, vec![key(Key::Tab, Modifiers::NONE)]);
        assert!(path.exists());
        assert_eq!(app.active().rope().slice(app.active().selected()), "0.5");
        run(&mut app, vec![key(Key::Tab, Modifiers::NONE)]);
        assert_eq!(app.active().cursor, app.active().len());
        app.config.inline_preview = true;
        app.config.show_problems_panel = false;
        let doc = "edit\n\n\\section*{Preview}\n\\begin{theorem}[Title]\nBody \\cite{x}.\n\\end{theorem}\n\\begin{tabular}{lc}\nA & B \\\\\n\\end{tabular}\n\\begin{lstlisting}[language=Rust]\nlet x = 1;\n\\end{lstlisting}\n\\begin{tikzpicture}\n\\end{tikzpicture}\n";
        app.buffers[0] = DocumentBuffer::new(None, BufferKind::Tex, doc);
        app.focus_editor = true;
        run(&mut app, vec![]);
        assert_eq!(*app.active().rope(), doc);
        let rect = ctx.read_response(app.editor_id()).unwrap().rect;
        let target = rect.min
            + vec2(
                110.,
                app.layout_cache.top(2) + app.layout_cache.base_height() * 0.5,
            );
        let press = |pressed| Event::PointerButton {
            pos: target,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        run(&mut app, vec![Event::PointerMoved(target), press(true)]);
        run(&mut app, vec![press(false)]);
        assert_eq!(app.active().line(), 2);
        app.buffers[0].move_to(12, false);
        run(&mut app, vec![]);
        assert_eq!(app.active().cursor, 12);
        assert_eq!(*app.active().rope(), doc);
        let main = root.path().join("main.tex");
        let chapter = root.path().join("chapter.tex");
        fs::write(&main, r"\documentclass{book}\input{chapter}").unwrap();
        app.buffers[0] = DocumentBuffer::new(Some(chapter), BufferKind::Tex, "content");
        assert!(app.save(0));
        assert!(app.queued_compile.is_none());
        app.config.auto_compile_on_save = true;
        assert!(app.save(0));
        let (queued, due) = app.queued_compile.take().unwrap();
        assert_eq!(queued, main);
        assert!(due > std::time::Instant::now());
        assert!(app.write_buffer(0, false));
        assert!(app.queued_compile.is_none());
        let bib = root.path().join("refs.bib");
        app.buffers.push(DocumentBuffer::new(
            Some(bib),
            BufferKind::Tex,
            "@book{example}",
        ));
        assert!(app.save(app.buffers.len() - 1));
        assert_eq!(app.queued_compile.take().unwrap().0, main);
        app.buffers.pop();
        app.config.auto_compile_on_save = false;
        app.config.inline_preview = false;
        app.config.image_include_label = true;
        app.focus_editor = true;
        app.figure = Some(crate::snippets::engine::Figure::insert(
            &mut app.buffers[0],
            root.path(),
            &app.config,
            &app.strings,
            arboard::ImageData {
                width: 1,
                height: 1,
                bytes: vec![0, 1, 2, 255].into(),
            },
        ));
        run(&mut app, vec![Event::Text("figure".into())]);
        run(&mut app, vec![key(Key::Tab, Modifiers::NONE)]);
        assert_eq!(
            app.image_conflict.as_ref().unwrap().filename,
            "figure_1.png"
        );
        run(&mut app, vec![key(Key::Escape, Modifiers::NONE)]);
        assert!(app.image_conflict.is_none());
        assert_eq!(
            app.active().rope().slice(app.active().selected()),
            "images/figure.png"
        );
        run(&mut app, vec![key(Key::Tab, Modifiers::NONE)]);
        run(&mut app, vec![]);
        run(&mut app, vec![Event::Text("revised".into())]);
        run(&mut app, vec![key(Key::Enter, Modifiers::NONE)]);
        assert!(app.image_conflict.is_none());
        assert_eq!(app.active().rope().slice(app.active().selected()), "0.5");
        let renamed = root.path().join("images/revised.png");
        assert!(renamed.exists());
        app.finish(Pending::CloseBuffer, &ctx);
        assert!(!renamed.exists());
        assert!(path.exists());
    }

    #[test]
    fn missing_index_finds_macro_argument_and_selects_it() {
        let ctx = Context::default();
        let creation = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = Texterm::new(
            &creation,
            Config::default(),
            Strings::default(),
            None,
            false,
        );
        app.buffers[0] =
            DocumentBuffer::new(None, BufferKind::Tex, "ç 🙂\r\nantes~\\emph{ação} depois");
        app.sync_inverse(
            crate::compiler::synctex::Destination {
                page: 0,
                point: Pos2::ZERO,
                word: "ação".into(),
                neighbors: ["antes".into(), "depois".into()],
            },
            &ctx,
        );
        assert_eq!(app.active().rope().slice(app.active().selected()), "ação");
        assert!(ctx.memory(|m| m.has_focus(app.editor_id())));
    }

    #[test]
    fn plain_alpha_editor_has_no_opaque_backing_panel() {
        fn check(shape: &egui::Shape, point: Pos2, fills: &mut Vec<u8>) {
            match shape {
                egui::Shape::Vec(items) => {
                    for item in items {
                        check(item, point, fills);
                    }
                }
                egui::Shape::Rect(r) if r.rect.contains(point) => fills.push(r.fill.a()),
                _ => {}
            }
        }
        for style in ["tui", "modern_gui"] {
            let ctx = Context::default();
            let config = Config {
                ui_style: style.into(),
                show_hints_on_startup: false,
                window_backdrop: config::WindowBackdrop::PlainAlpha,
                window_opacity: 0.35,
                show_status_bar: true,
                enable_viewer_tabs: true,
                pdf_match_interface_opacity: true,
                pdf_canvas_match_theme: true,
                ..Default::default()
            };
            let mut app = Texterm::new(
                &eframe::CreationContext::_new_kittest(ctx.clone()),
                config,
                Strings::default(),
                None,
                false,
            );
            app.notices = None;
            let mut frame = eframe::Frame::_new_kittest();
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000., 700.))),
                    ..Default::default()
                },
                |ui| app.ui(ui, &mut frame),
            );
            output.textures_delta.clear();
            let sample = |output: &egui::FullOutput, point: Pos2| {
                let mut fills = vec![];
                for shape in &output.shapes {
                    if shape.clip_rect.contains(point) {
                        check(&shape.shape, point, &mut fills);
                    }
                }
                fills.retain(|&a| a > 0);
                fills
            };
            let fills = sample(&output, app.editor_rect.center());
            assert!(
                fills.contains(&89) && !fills.contains(&255),
                "{style}: {fills:?}"
            );
            app.show_pdf = true;
            app.viewer.open(PathBuf::from("main.pdf"), true, None);
            app.config.window_backdrop = config::WindowBackdrop::Acrylic;
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000., 700.))),
                    ..Default::default()
                },
                |ui| app.ui(ui, &mut frame),
            );
            output.textures_delta.clear();
            let canvas = ctx.read_response(PdfView::id()).unwrap().rect;
            assert!(
                output
                    .shapes
                    .iter()
                    .any(|s| matches!(&s.shape, egui::Shape::Text(t)
                if t.galley.text() == "main.pdf" && t.pos.y < canvas.top()))
            );
            // Compare pixels below the active tab and the recessed track.
            // Neither the canvas nor the status strip should inherit its veil.
            for y in [canvas.top() + 10., canvas.center().y, canvas.bottom() + 8.] {
                let left = sample(&output, pos2(canvas.left() + 12., y));
                let right = sample(&output, pos2(canvas.right() - 12., y));
                assert_eq!(left, right, "{style} at y={y}");
            }
            assert_eq!(
                sample(&output, canvas.center()),
                sample(&output, app.editor_rect.center())
            );
            let strip = sample(&output, canvas.center_bottom() + vec2(0., 8.));
            assert_eq!(strip, vec![89], "{style} PDF status strip");
            let status = pos2(app.editor_rect.center().x, canvas.bottom() + 8.);
            assert_eq!(
                sample(&output, status),
                vec![89],
                "{style} editor status strip"
            );
        }
    }

    #[test]
    fn native_viewport_uses_default_transparent_window_setup() {
        let options = crate::window_options();
        assert_eq!(options.viewport.transparent, Some(true));
        assert_eq!(options.viewport.decorations, Some(false));
        let eframe::egui_wgpu::WgpuSetup::CreateNew(setup) = options.wgpu_options.wgpu_setup else {
            panic!("expected default eframe device creation");
        };
        assert!(setup.native_adapter_selector.is_none());
    }

    #[test]
    fn clear_color_is_transparent_when_translucent_or_backdrop_active() {
        let ctx = Context::default();
        let creation = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = Texterm::new(
            &creation,
            Config::default(),
            Strings::default(),
            None,
            false,
        );
        let visuals = egui::Visuals::dark();

        app.config.window_backdrop = config::WindowBackdrop::Solid;
        app.config.window_opacity = 1.0;
        for (backdrop, opacity, alpha) in [
            (config::WindowBackdrop::Solid, 0.6, 0.),
            (config::WindowBackdrop::PlainAlpha, 0.35, 0.),
            (config::WindowBackdrop::PlainAlpha, 0., 0.),
            (config::WindowBackdrop::Mica, 1., 0.),
            (config::WindowBackdrop::Acrylic, 1., 0.),
            (config::WindowBackdrop::Solid, 1., 1.),
        ] {
            app.config.window_backdrop = backdrop;
            app.config.window_opacity = opacity;
            assert_eq!(app.clear_color(&visuals)[3], alpha);
            assert_eq!(
                ui::styles::backdrop::pane_base(&app.config).a(),
                (opacity * 255.).round() as u8
            );
        }
        assert_eq!(app.clear_color(&visuals)[3], 1.0);

        app.config.window_opacity = 0.7;
        assert_eq!(app.clear_color(&visuals), [0.0, 0.0, 0.0, 0.0]);

        app.config.window_backdrop = config::WindowBackdrop::Acrylic;
        app.config.window_opacity = 1.0;
        assert_eq!(app.clear_color(&visuals), [0.0, 0.0, 0.0, 0.0]);

        app.config.window_opacity = 0.7;
        assert_eq!(app.clear_color(&visuals), [0.0, 0.0, 0.0, 0.0]);

        app.config.window_backdrop = config::WindowBackdrop::Mica;
        assert_eq!(app.clear_color(&visuals), [0.0, 0.0, 0.0, 0.0]);
    }

    #[test]
    fn swapped_tree_and_pdf_same_side_keep_editor_at_narrow_width() {
        for style in ["tui", "modern_gui"] {
            for side in [config::PaneSide::Left, config::PaneSide::Right] {
                let ctx = Context::default();
                let creation = eframe::CreationContext::_new_kittest(ctx.clone());
                let mut app = Texterm::new(
                    &creation,
                    Config {
                        ui_style: style.into(),
                        show_hints_on_startup: false,
                        show_project_tree: true,
                        project_tree_side: side,
                        pdf_viewer_side: side,
                        project_tree_width: 560.,
                        ..Default::default()
                    },
                    Strings::default(),
                    None,
                    false,
                );
                app.notices = None;
                app.show_pdf = true;
                let mut frame = eframe::Frame::_new_kittest();
                ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(640., 480.))),
                        ..Default::default()
                    },
                    |ui| app.ui(ui, &mut frame),
                )
                .textures_delta
                .clear();
                let pdf = ctx.read_response(PdfView::id()).unwrap().rect;
                assert!(app.editor_rect.width() > 100. && pdf.width() > 100.);
                match side {
                    config::PaneSide::Left => assert!(
                        app.pdf_bounds.left() > 280.
                            && pdf.left() >= app.pdf_bounds.left() - 1.
                            && pdf.right() <= app.editor_rect.left() + 1.,
                        "{style} {pdf:?} {:?} {:?}",
                        app.editor_rect,
                        app.pdf_bounds
                    ),
                    config::PaneSide::Right => assert!(
                        app.pdf_bounds.right() < 360.
                            && pdf.right() <= app.pdf_bounds.right() + 1.
                            && pdf.left() >= app.editor_rect.right() - 1.,
                        "{style} {pdf:?} {:?} {:?}",
                        app.editor_rect,
                        app.pdf_bounds
                    ),
                }
                assert_eq!(app.config.project_tree_width, 560.);
            }
        }
    }

    #[test]
    fn swapped_tree_and_pdf_sides_invert_splitters_and_keep_problems_in_editor_column() {
        let ctx = Context::default();
        let creation = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = Texterm::new(
            &creation,
            Config {
                show_hints_on_startup: false,
                show_project_tree: true,
                show_problems_panel: true,
                show_status_bar: false,
                project_tree_side: config::PaneSide::Right,
                pdf_viewer_side: config::PaneSide::Left,
                project_tree_width: 200.,
                ..Default::default()
            },
            Strings::default(),
            None,
            false,
        );
        app.notices = None;
        app.show_pdf = true;
        let rect = Rect::from_min_size(Pos2::ZERO, vec2(1000., 640.));
        let mut frame = eframe::Frame::_new_kittest();
        let mut run = |app: &mut Texterm, events| {
            ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(rect),
                    events,
                    ..Default::default()
                },
                |ui| app.ui(ui, &mut frame),
            )
            .textures_delta
            .clear();
        };
        run(&mut app, vec![]);
        let pdf = ctx.read_response(PdfView::id()).unwrap().rect;
        // PDF is on the left, Editor in the middle, Project Tree on the right.
        assert!(pdf.right() <= app.editor_rect.left() + 1.0);
        assert!(app.editor_rect.right() < rect.right() - 180.0);

        let start = pos2(pdf.right(), app.pdf_bounds.center().y);
        let end = pos2(
            app.pdf_bounds.left() + app.pdf_bounds.width() * 0.3,
            start.y,
        );
        let button = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        run(
            &mut app,
            vec![Event::PointerMoved(start), button(start, true)],
        );
        assert_eq!(app.split_drag.unwrap().initial.pane, Pane::Pdf);
        run(&mut app, vec![Event::PointerMoved(end)]);
        assert_eq!(app.project.splits.editor_ratio, 0.5);
        run(&mut app, vec![button(end, false)]);
        assert!((app.project.splits.editor_ratio - 0.7).abs() < 0.01);
        assert!(app.split_drag.is_none());
    }
}
