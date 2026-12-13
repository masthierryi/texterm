use crate::snippets::store::SnippetStore as Snippets;
use crate::{
    compiler::runner::{self, Diagnostic},
    keybinds::{self, Bindings},
    project::{Operation, Project},
    ui::{
        self,
        project_tree::{Request, Tree},
    },
};
use crate::{keybinds::PdfAction, pdf_viewer::PdfView};
use egui::{
    Align, Context, CursorIcon, Event, FontFamily, FontId, Frame as UiFrame, Id, Key, Layout,
    Margin, PointerButton, Pos2, Rect, ResizeDirection, RichText, Ui, ViewportCommand, pos2,
    text::{CCursor, CCursorRange},
    vec2,
};
use latex_rust::{Color, EguiOptions, MathFont, render::egui::latex_to_shapes};
use std::{
    fs, io,
    path::{Path, PathBuf},
    process::Command,
    sync::mpsc::Receiver,
};

use crate::{
    config::{self, Config, ConfigWatch},
    editor::{
        buffer::{BufferKind, DocumentBuffer},
        highlight,
        keymap::{self, Action, KeyHandler, NormalKeyHandler, Outcome, VimKeyHandler, VimMode},
        snippets::Tabstops,
    },
    i18n::{Strings, message},
};

#[derive(Clone, Copy)]
enum Pending {
    Open,
    CloseBuffer,
    Quit,
}

struct Build {
    cache: runner::Cache,
    path: PathBuf,
    result: Receiver<runner::Progress>,
}

pub struct Texterm {
    config: Config,
    strings: Strings,
    watch: Option<ConfigWatch>,
    buffers: Vec<DocumentBuffer>,
    active: usize,
    completion: Option<crate::editor::autocomplete::Completion>,
    analyzer: crate::editor::linter::Analyzer,
    find: Option<crate::ui::Find>,
    normal: NormalKeyHandler,
    vim: VimKeyHandler,
    snippets: Snippets,
    image_conflict: Option<crate::editor::clipboard_image::Conflict>,
    figure: Option<crate::snippets::engine::Figure>,
    tabstops: Option<Tabstops>,
    notices: Option<String>,
    build_status: Option<String>,
    queued_compile: Option<PathBuf>,
    build: Option<Build>,
    build_cache: Option<runner::Cache>,
    hints: bool,
    help_banner_expanded: bool,
    bindings: Bindings,
    split_drag: Option<bool>,
    pdf_split_ratio: f32,
    pdf_drag: bool,
    pdf_bounds: Rect,
    pdf_status_height: f32,
    resize_cache: ui::problems_panel::PaneCache,
    resize_bounds: Rect,
    resize_until: Option<std::time::Instant>,
    last_viewport: egui::Vec2,
    fast_preview: crate::preview::renderer::Preview,
    panes: [ui::problems_panel::PaneCache; 4],
    pane_bounds: [Rect; 4],
    layout_cache: highlight::Viewport,
    editor_rect: Rect,
    zoom_due: Option<std::time::Instant>,
    theme_watch: Option<keybinds::Watch>,
    key_watch: Option<keybinds::Watch>,
    info: Option<Action>,
    project: Project,
    tree: Tree,
    compiler_tab: bool,
    build_log: String,
    step_log: String,
    compiler_issues: Vec<Diagnostic>,
    issues: Vec<Diagnostic>,
    autosave: Option<(ropey::Rope, std::time::Instant)>,
    show_pdf: bool,
    restore_pdf_focus: bool,
    pdf: PdfView,
    math_font: Result<MathFont, String>,
    font: FontFamily,
    ui_font: FontFamily,
    next_fonts: Option<(FontFamily, FontFamily)>,
    settings: Option<Config>,
    settings_tab: usize,
    recipe_watch: Option<keybinds::Watch>,
    secondary_resize: Option<WindowResize>,
    menu_hover: bool,
    menu_open: bool,
    pending: Option<Pending>,
    permit_close: bool,
    focus_editor: bool,
    reveal_cursor: bool,
    native_gesture: Option<ViewportCommand>,
    suppress_pointer_release: bool,
}

impl Texterm {
    pub fn new(
        context: &eframe::CreationContext<'_>,
        config: Config,
        strings: Strings,
        config_error: Option<String>,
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
        let hints = config.show_hint_popup;
        let snippets = fs::read_to_string(config::config_dir().join("tex.snippets"))
            .unwrap_or_else(|_| Strings::default().snippet_template);
        Self {
            config,
            strings,
            watch: watch.ok(),
            buffers: vec![DocumentBuffer::new(None, BufferKind::Tex, "")],
            active: 0,
            normal: NormalKeyHandler,
            completion: None,
            analyzer: Default::default(),
            find: None,
            vim: VimKeyHandler::default(),
            snippets: Snippets::parse(&snippets),
            image_conflict: None,
            figure: None,
            tabstops: None,
            notices,
            build_status: None,
            queued_compile: None,
            build: None,
            build_cache: None,
            hints,
            help_banner_expanded: false,
            bindings,
            split_drag: None,
            pdf_split_ratio: 0.5,
            pdf_drag: false,
            pdf_bounds: Rect::NOTHING,
            pdf_status_height: 0.,
            resize_cache: Default::default(),
            resize_bounds: Rect::NOTHING,
            resize_until: None,
            last_viewport: egui::Vec2::ZERO,
            fast_preview: Default::default(),
            panes: Default::default(),
            pane_bounds: [Rect::NOTHING; 4],
            layout_cache: Default::default(),
            editor_rect: Rect::NOTHING,
            zoom_due: None,
            theme_watch,
            key_watch,
            info: None,
            project: Default::default(),
            tree: Default::default(),
            compiler_tab: false,
            build_log: String::new(),
            step_log: String::new(),
            compiler_issues: vec![],
            issues: vec![],
            autosave: None,
            show_pdf: false,
            restore_pdf_focus: false,
            pdf: PdfView::default(),
            math_font: MathFont::stix_two_math().map_err(|error| error.to_string()),
            font,
            ui_font,
            next_fonts: None,
            settings: None,
            settings_tab: 0,
            recipe_watch: recipe_watch.ok(),
            secondary_resize: None,
            menu_hover: false,
            menu_open: false,
            pending: None,
            permit_close: false,
            focus_editor: !hints,
            reveal_cursor: false,
            native_gesture: None,
            suppress_pointer_release: false,
        }
    }

    fn active(&self) -> &DocumentBuffer {
        &self.buffers[self.active]
    }

    fn editor_id(&self) -> Id {
        Id::new(("editor", self.active().kind as u8))
    }

    fn set_config(&mut self, mut config: Config, ctx: &Context) {
        if config.always_on_top != self.config.always_on_top {
            apply_window_level(ctx, config.always_on_top);
        }
        if config.language != self.config.language {
            self.fast_preview = Default::default();
            self.analyzer = Default::default();
            self.strings = Strings::load(&config.language);
            ctx.send_viewport_cmd(ViewportCommand::Title(self.strings.app_title.clone()));
        }
        if config.editor_font_family != self.config.editor_font_family
            || config.ui_font_family != self.config.ui_font_family
        {
            self.next_fonts = Some(crate::fonts::load(ctx, &config));
        }
        if config.editor_mode != self.config.editor_mode {
            self.vim.reset();
            self.buffers[self.active].selection = None;
            self.focus_editor = true;
        }
        if config.inline_preview && !self.config.inline_preview {
            self.show_pdf = false;
            self.focus_editor = true;
        }
        if config.show_hint_popup != self.config.show_hint_popup {
            self.hints = config.show_hint_popup;
        }
        if config.editor_mode != "vim" {
            config.editor_mode = "normal".into();
        }
        if self.config.snippets_enabled && !config.snippets_enabled {
            self.tabstops = None;
        }
        if !config.compile_on_save {
            self.queued_compile = None;
        }
        self.config = config;
        ctx.request_repaint();
    }

    fn persist(&mut self, config: Config, ctx: &Context) {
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
                    if let Some(buffer) = self.buffers.iter_mut().find(|b| {
                        b.kind == BufferKind::Recipes && !b.dirty && b.rope != text.as_str()
                    }) {
                        let cursor = buffer.cursor;
                        *buffer = DocumentBuffer::new(Some(path), BufferKind::Recipes, &text);
                        buffer.move_to(cursor, false);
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
                        .find(|b| b.kind == BufferKind::Themes && !b.dirty)
                        && b.rope != text.as_str()
                    {
                        let cursor = b.cursor;
                        *b = DocumentBuffer::new(
                            Some(crate::theme::path()),
                            BufferKind::Themes,
                            &text,
                        );
                        b.move_to(cursor, false);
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
                        .find(|b| b.kind == BufferKind::Keybinds && !b.dirty)
                        && b.rope != text.as_str()
                    {
                        let cursor = b.cursor;
                        *b = DocumentBuffer::new(
                            Some(keybinds::path()),
                            BufferKind::Keybinds,
                            &text,
                        );
                        b.move_to(cursor, false);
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
        self.cancel_figure();
        self.analyzer = Default::default();
        self.autosave = None;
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
        let english = Strings::default();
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
                config::config_dir().join("tex.snippets"),
                english.snippet_template.as_str(),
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
        if saved
            && self.config.compile_on_save
            && self.buffers[index].kind == BufferKind::Tex
            && self.buffers[index]
                .path
                .as_deref()
                .is_some_and(crate::project::tex)
        {
            self.queued_compile = if index == 0 {
                self.build_path()
            } else {
                self.buffers[index].path.as_deref().map(|p| {
                    crate::project::resolve_main_tex(p, self.project.project_root.as_deref())
                })
            };
        }
        saved
    }
    fn write_buffer(&mut self, index: usize, ask: bool) -> bool {
        if self.figure.is_some() {
            self.notices = Some(self.strings.finish_image.clone());
            return false;
        }
        let buffer = &self.buffers[index];
        let old_path = buffer.path.clone();
        let path = buffer.path.clone().filter(|_| !ask).or_else(|| {
            rfd::FileDialog::new()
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
            match config::parse_recipes(&buffer.rope.to_string()) {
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
            match crate::theme::Catalog::parse(&buffer.rope.to_string()) {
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
            match Bindings::parse(&buffer.rope.to_string()) {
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
            if let Err(e) = config::write_file(&path, |f| buffer.rope.write_to(f)) {
                self.notices = Some(message(&self.strings.save_error, "error", &e.to_string()));
                return false;
            }
            return true;
        }
        if let Err(error) = buffer.save_to(path) {
            self.report(&self.strings.save_error.clone(), &error.to_string());
            return false;
        }
        if old_path != buffer.path {
            let _ = self.project.refresh();
            self.pdf = Default::default();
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
            self.snippets.reload(buffer);
            self.tabstops = None;
        }
        if buffer.kind == BufferKind::Tex {
            self.resolve_document();
        }
        true
    }

    fn dirty_for(&self, pending: Pending) -> Option<usize> {
        match pending {
            Pending::Open => self.buffers[0].dirty.then_some(0),
            Pending::CloseBuffer => self.active().dirty.then_some(self.active),
            Pending::Quit => self.buffers.iter().position(|buffer| buffer.dirty),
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
        match pending {
            Pending::Open => {
                if let Some(path) = rfd::FileDialog::new()
                    .set_title(&self.strings.open)
                    .add_filter(&self.strings.tex_file_type, &["tex"])
                    .pick_file()
                {
                    let outside = self
                        .project
                        .project_root
                        .as_ref()
                        .is_none_or(|root| !path.starts_with(root));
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
                                self.compiler_issues.clear();
                            }
                            self.buffers[0] = buffer;
                            self.pdf = PdfView::default();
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
            Pending::Quit => {
                for index in 0..self.buffers.len() {
                    if !self.discard_images(index) {
                        return;
                    }
                }
                self.permit_close = true;
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
        }
    }

    fn build(&mut self, ctx: &Context, mode: runner::Run) {
        if self.build.is_some() {
            return;
        }
        if (self.buffers[0].dirty || self.build_path().is_none()) && !self.write_buffer(0, false) {
            self.build_status = Some(self.strings.save_cancelled.clone());
            return;
        }
        if let Some(root) = self.project.project_root.clone() {
            for i in 1..self.buffers.len() {
                if self.buffers[i].dirty
                    && self.buffers[i]
                        .path
                        .as_ref()
                        .is_some_and(|p| p.starts_with(&root))
                    && !self.write_buffer(i, false)
                {
                    return;
                }
            }
        }
        self.resolve_document();
        let Some(path) = self.build_path() else {
            return;
        };
        self.queued_compile = None;
        self.run_recipe(ctx, path, mode);
    }
    fn run_recipe(&mut self, ctx: &Context, path: PathBuf, mode: runner::Run) {
        let cache = match runner::Cache::new(path.clone(), mode) {
            Ok(cache) => cache,
            Err(error) => {
                self.report(&self.strings.compiler_error.clone(), &error.to_string());
                return;
            }
        };
        self.compiler_issues.clear();
        self.compiler_tab = true;
        self.build_log.clear();
        self.step_log.clear();
        let selected = self.config.selected_recipe().name.clone();
        let result = runner::run(ctx, &self.config, cache.clone());
        if selected != self.config.last_used_recipe {
            let mut config = self.config.clone();
            if let Some(draft) = &mut self.settings {
                draft.last_used_recipe = selected.clone();
            }
            config.last_used_recipe = selected;
            self.persist(config, ctx);
        }
        self.build_status = Some(self.strings.compiling.clone());
        self.build = Some(Build {
            result,
            path,
            cache,
        });
    }

    fn check_build(&mut self) {
        while let Some(build) = &self.build {
            let path = build.path.clone();
            let Ok(event) = build.result.try_recv() else {
                break;
            };
            if self.build_path().as_ref() != Some(&path) {
                self.build = None;
                self.build_status = None;
                return;
            }
            match event {
                runner::Progress::Line(line) => {
                    for log in [&mut self.step_log, &mut self.build_log] {
                        log.push_str(&line);
                        log.push('\n');
                    }
                }
                runner::Progress::Skipped(i, n, program) => {
                    self.build_log.push_str(&format!(
                        "\n{} {i}/{n}  {program}\n",
                        self.strings.step_skipped
                    ));
                }
                runner::Progress::Step(i, n, program) => {
                    self.compiler_issues
                        .extend(runner::parse(&path, &self.step_log));
                    self.step_log.clear();
                    let status = format!("{} {i}/{n}  {program}", self.strings.step);
                    self.build_log.push_str(&format!("\n{status}\n"));
                    self.build_status = Some(status);
                }
                runner::Progress::Done(result) => {
                    let finished = self.build.take().unwrap();
                    let issues = runner::parse(&path, &self.step_log);
                    let has_error = issues.iter().any(|d| !d.warning);
                    self.compiler_issues.extend(issues);
                    if matches!(result, Ok(true)) {
                        self.build_cache = Some(finished.cache);
                        self.show_pdf = !self.config.inline_preview;
                        self.build_status = Some(self.strings.compiled.clone());
                        self.pdf.reload();
                    } else {
                        self.config.show_problems_panel = true;
                        self.compiler_tab = true;
                        let reason = match result {
                            Err(e) => {
                                message(&self.strings.compiler_error, "error", &e.to_string())
                            }
                            _ => message(
                                &self.strings.compiler_failed,
                                "error",
                                self.build_status.as_deref().unwrap_or_default(),
                            ),
                        };
                        self.build_log.push_str(&reason);
                        self.build_status = Some(self.strings.error.clone());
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
                if let Outcome::Copy(text) = self.normal.handle(event, b, &self.config) {
                    ctx.copy_text(text);
                }
                if !f.sync(b) {
                    *b = before;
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
            let pending = self.figure.is_some();
            self.cancel_figure();
            if pending && action == Action::Undo {
                return;
            }
        }
        if action.formatting() {
            keymap::format(&mut self.buffers[self.active], action, &self.config);
            self.reveal_cursor = true;
            self.focus_editor = true;
            return;
        }
        self.reveal_cursor = true;
        let mut config = self.config.clone();
        match action {
            Action::Open => self.request(Pending::Open, ctx),
            Action::Save => {
                self.save(self.active);
                return;
            }
            Action::Compile => return self.build(ctx, runner::Run::Full),
            Action::DraftRun => return self.build(ctx, runner::Run::Draft),
            Action::CleanBuild => {
                if self.build.is_some() {
                    self.build_status = Some(self.strings.cache_busy.clone());
                } else if let Some(cache) = self.build_cache.take()
                    && let Err(error) = cache.clear()
                {
                    self.report(&self.strings.compiler_error.clone(), &error.to_string());
                } else {
                    self.pdf = PdfView::default();
                    self.build_status = Some(self.strings.cache_cleaned.clone());
                }
            }
            Action::TogglePdf => {
                self.show_pdf = !self.show_pdf;
                if self.show_pdf {
                    self.pdf.reload();
                } else {
                    self.focus_editor = true;
                }
            }
            Action::ToggleRender => config.fast_render_enabled = !config.fast_render_enabled,
            Action::TogglePreview => config.inline_preview = !config.inline_preview,
            Action::Snippets => {
                self.help_banner_expanded = false;
                self.open_auxiliary(BufferKind::Snippets);
            }
            Action::Settings => {
                self.settings_tab = 0;
                self.settings = Some(self.config.clone());
            }
            Action::MenuHint => config.show_menu_hint = !config.show_menu_hint,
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
            | Action::SnippetRef => {
                self.restore_pdf_focus = self.show_pdf && PdfView::focused(ctx);
                self.info = Some(action)
            }
            Action::MenuMode(value) => config.menu_bar_mode = value.into(),
            Action::Folder => {
                self.project_request(Request::Folder);
                return;
            }
            Action::Quick => {
                self.tree.query = Some(String::new());
            }
            Action::Tree => config.show_project_tree = !config.show_project_tree,
            Action::CompileOnSave => config.compile_on_save = !config.compile_on_save,
            Action::AutoSave => config.auto_save = !config.auto_save,
            Action::SaveAs => {
                self.save_as(self.active, true);
            }
            Action::ToggleRelative => config.relative_line_numbers = !config.relative_line_numbers,
            Action::Problems => config.show_problems_panel = !config.show_problems_panel,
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
                let root = self
                    .project
                    .project_root
                    .clone()
                    .or_else(|| self.active().path.as_ref()?.parent().map(Path::to_owned));
                if self.active().kind != BufferKind::Tex || root.is_none() {
                    self.notices = Some(self.strings.need_path.clone())
                } else {
                    match crate::editor::clipboard_image::paste(
                        &mut self.buffers[self.active],
                        &root.unwrap(),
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
            Action::BackToTex => self.switch(0),
            Action::Relative(on) => config.relative_line_numbers = on,
            Action::Status(value) => {
                config.show_status_bar = value.unwrap_or(!config.show_status_bar)
            }
            Action::ForceQuit => self.finish(Pending::Quit, ctx),
            Action::Quit => self.request(Pending::Quit, ctx),
            Action::LineNumbers => config.line_numbers = !config.line_numbers,
            Action::SetNumbers(enabled) => config.line_numbers = enabled,
            Action::SetVim(enabled) => {
                config.editor_mode = if enabled { "vim" } else { "normal" }.into()
            }
            Action::DismissHints => {
                self.hints = false;
                self.focus_editor = true;
                config.show_hint_popup = false;
            }
            _ => {}
        }
        if config != self.config {
            self.persist(config, ctx);
        }
    }

    fn handle_input(&mut self, ctx: &Context) {
        if self.image_conflict.is_some() {
            return;
        }
        if self.info.is_none() && std::mem::take(&mut self.restore_pdf_focus) && self.show_pdf {
            ctx.memory_mut(|m| m.request_focus(PdfView::id()));
            self.focus_editor = false;
        }
        if let Some(action @ (Action::SnippetRef | Action::KeyRef | Action::PdfRef)) = self.info {
            let close = ctx.input(|i| {
                i.events.iter().any(|event| {
                    if action == Action::PdfRef {
                        self.bindings
                            .pdf_shortcut(event, true, &mut self.pdf.sequence, i.time)
                            == Some(PdfAction::Help)
                    } else {
                        self.bindings.shortcut(event, false) == Some(action)
                    }
                })
            });
            if close {
                self.info = None;
                self.focus_editor = !self.restore_pdf_focus;
                ctx.request_repaint();
            }
            return;
        }
        if self.settings.is_some()
            || self.info.is_some()
            || self.tree.query.is_some()
            || self.tree.edit.is_some()
        {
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
        let events = ctx.input(|input| input.events.clone());
        if self.find.is_none()
            && (self.figure.is_some() || self.tabstops.is_some())
            && ctx.input(|i| i.key_pressed(Key::Tab))
        {
            ctx.memory_mut(|m| m.request_focus(id));
        }
        let focused = ctx.memory(|memory| memory.has_focus(id));
        let pdf_focused = self.show_pdf && PdfView::focused(ctx);
        let mut consumed = vec![false; events.len()];
        for (index, event) in events.iter().enumerate() {
            if let Some(pdf_action) = self.bindings.pdf_shortcut(
                event,
                pdf_focused,
                &mut self.pdf.sequence,
                ctx.input(|i| i.time),
            ) {
                consumed[index] = true;
                if pdf_action == PdfAction::Help {
                    self.action(Action::PdfRef, ctx);
                    break;
                }
                ctx.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
                self.pdf_action(pdf_action, ctx);
                continue;
            }
            let vim = self.config.editor_mode == "vim";
            let in_command = vim && self.vim.mode == VimMode::Command;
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
                && let Some(menu) = &mut self.completion
                && let Some(close) = menu.handle(
                    event,
                    &mut self.buffers[self.active],
                    self.config.indent_width,
                )
            {
                if close {
                    self.completion = None;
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
            if let Some(action) = self.bindings.mode_shortcut(
                event,
                vim && self.vim.mode == VimMode::Normal,
                self.config.inline_preview,
            ) && (!action.formatting() || focused && (!vim || self.vim.allows_formatting()))
                && (!in_command || action != Action::Compile)
                && (focused
                    || !matches!(
                        action,
                        Action::Undo
                            | Action::Redo
                            | Action::Comment
                            | Action::MoveUp
                            | Action::MoveDown
                            | Action::PasteImage
                    ))
            {
                consumed[index] = true;
                self.action(action, ctx);
                if self.settings.is_some()
                    || self.tree.query.is_some()
                    || self.pending.is_some()
                    || self.notices.is_some()
                {
                    break;
                }
                continue;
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
                if *key == Key::Tab && modifiers.shift && !modifiers.ctrl {
                    if !self
                        .tabstops
                        .as_mut()
                        .is_some_and(|s| s.navigate(buffer, true))
                    {
                        buffer.indent(self.config.indent_width, true)
                    }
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
                consumed[index] = true;
                self.reveal_cursor = true;
                continue;
            }
            if !in_command
                && !inserting
                && matches!(
                    event,
                    Event::Key {
                        key: Key::Tab,
                        pressed: true,
                        ..
                    }
                )
            {
                self.buffers[self.active].indent(self.config.indent_width, false);
                consumed[index] = true;
                continue;
            }
            if matches!(
                event,
                Event::Key {
                    key: Key::Escape,
                    pressed: true,
                    ..
                }
            ) {
                self.tabstops = None;
            }
            let handler: &mut dyn KeyHandler = if vim { &mut self.vim } else { &mut self.normal };
            match handler.handle(event, &mut self.buffers[self.active], &self.config) {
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
                        && self.tabstops.is_none()
                        && matches!(
                            event,
                            Event::Text(_) | Event::Ime(egui::ImeEvent::Commit(_))
                        )
                    {
                        self.tabstops = self
                            .snippets
                            .expand(&mut self.buffers[self.active], true)
                            .filter(|stops| !stops.finished());
                    }
                    if inserting
                        && matches!(
                            event,
                            Event::Text(_)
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
            self.tabstops = Some(stops);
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

    fn menu(&mut self, ui: &mut Ui) {
        let (open, chosen) = ui::menu_bar::show(
            ui,
            &self.strings,
            &self.config,
            &self.bindings,
            self.show_pdf,
        );
        self.menu_open = open;
        if let Some(action) = chosen {
            let dialog = matches!(action, Action::Save | Action::Compile | Action::DraftRun)
                && self.active().path.is_none();
            self.action(action, ui.ctx());
            if dialog
                || self.notices.is_some()
                || self.pending.is_some()
                || self.settings.is_some()
                || self.info.is_some()
            {
                egui::Popup::close_all(ui.ctx());
                self.menu_open = false;
            }
            self.focus_editor = !self.menu_open;
        }
    }
    fn resolve_document(&mut self) {
        self.project.main_tex = self.buffers[0]
            .path
            .as_deref()
            .filter(|p| crate::project::tex(p))
            .map(|p| crate::project::resolve_main_tex(p, self.project.project_root.as_deref()));
    }
    fn build_path(&self) -> Option<PathBuf> {
        self.project
            .main_tex
            .clone()
            .or_else(|| self.buffers[0].path.clone())
    }
    fn open_project_file(&mut self, path: PathBuf) -> bool {
        if self.config.auto_save
            && self.buffers[0].dirty
            && self.buffers[0].path.is_some()
            && !self.save(0)
        {
            return false;
        }
        if self.buffers[0].path.as_ref() != Some(&path) {
            if let Some(i) = self
                .buffers
                .iter()
                .position(|b| b.kind == BufferKind::Tex && b.path.as_ref() == Some(&path))
            {
                self.buffers.swap(0, i);
            } else {
                match DocumentBuffer::open(path, BufferKind::Tex) {
                    Ok(buffer) => {
                        let previous = std::mem::replace(&mut self.buffers[0], buffer);
                        if previous.dirty
                            || previous.path.is_some()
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
    fn project_request(&mut self, request: Request) {
        if !matches!(request, Request::Reveal(_)) {
            self.cancel_figure();
        }
        match request {
            Request::Folder => {
                if let Some(root) = rfd::FileDialog::new()
                    .set_title(&self.strings.folder)
                    .pick_folder()
                {
                    match Project::open(root) {
                        Ok(project) => {
                            self.tree = Default::default();
                            self.project.global(&mut self.config);
                            self.project = project;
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
                            self.pdf = Default::default();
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
                                if old.dirty
                                    || old.path.is_some()
                                    || !old.session_created_images.is_empty()
                                {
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
            }
            Request::Open(path) => {
                self.open_project_file(path);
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
                if op == Operation::Delete
                    && self
                        .buffers
                        .iter()
                        .any(|b| b.dirty && b.path.as_ref().is_some_and(|p| p.starts_with(&path)))
                {
                    self.notices = Some(self.strings.unsaved.clone());
                    return;
                }
                match self.project.change_into(op, &path, &name, dest.as_deref()) {
                    Ok(target) => {
                        if matches!(op, Operation::Rename | Operation::Delete) {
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
                            self.pdf = Default::default();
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
    fn autosave(&mut self, ctx: &Context) {
        if self.figure.is_some() {
            return;
        }
        let b = &self.buffers[0];
        if !self.config.auto_save || !b.dirty || b.path.is_none() || b.kind != BufferKind::Tex {
            self.autosave = None;
            return;
        }
        if self
            .autosave
            .as_ref()
            .is_none_or(|(rope, _)| !rope.is_instance(&b.rope))
        {
            self.autosave = Some((b.rope.clone(), std::time::Instant::now()));
        }
        let elapsed = self.autosave.as_ref().unwrap().1.elapsed();
        if let Some(wait) = std::time::Duration::from_millis(800).checked_sub(elapsed) {
            ctx.request_repaint_after(wait);
        } else if self.notices.is_none() {
            self.save(0);
            self.autosave = None;
        }
    }
    fn statusline(&mut self, ui: &mut Ui) {
        let buffer = self.active();
        let mode = if self.config.editor_mode != "vim" {
            &self.strings.normal_mode
        } else {
            match self.vim.mode {
                VimMode::Normal => &self.strings.vim_normal,
                VimMode::Insert => &self.strings.vim_insert,
                VimMode::Visual => &self.strings.vim_visual,
                VimMode::Command => &self.strings.vim_command,
            }
        };
        let filename = buffer
            .path
            .as_ref()
            .and_then(|path| path.file_name())
            .map(|name| name.to_string_lossy())
            .unwrap_or_else(|| self.strings.untitled.as_str().into());
        let position = message(
            &message(
                &self.strings.position,
                "line",
                &(buffer.line() + 1).to_string(),
            ),
            "column",
            &(buffer.column() + 1).to_string(),
        );
        let mut go_back = false;
        let mut problems = false;
        let mut chosen = None;
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if self.active > 0 {
                go_back = ui.small_button(&self.strings.back_to_tex).clicked();
            }
            if self.config.editor_mode == "vim" && self.vim.mode == VimMode::Command {
                let prompt = if self.vim.searching {
                    &self.strings.search_prompt
                } else {
                    &self.strings.command_prompt
                };
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.add(
                        egui::Label::new(
                            RichText::new(format!(
                                "{mode} {} {prompt}{}",
                                if self.config.inline_preview {
                                    &self.strings.fast
                                } else {
                                    &self.strings.compile_mode
                                },
                                self.vim.command
                            ))
                            .monospace(),
                        )
                        .truncate(),
                    );
                });
                return;
            }
            if buffer.kind == BufferKind::Tex {
                chosen =
                    ui::menu_bar::status_actions(ui, &self.strings, &self.config, &self.bindings);
                let warnings = self.issues.iter().filter(|d| d.warning).count();
                let label = self
                    .strings
                    .counts
                    .replace("{errors}", &(self.issues.len() - warnings).to_string())
                    .replace("{warnings}", &warnings.to_string());
                problems = ui
                    .small_button(label)
                    .on_hover_ui(|ui| {
                        ui.label(&self.strings.problems);
                        for issue in self.issues.iter().take(8) {
                            ui.label(format!("{}:{} {}", issue.line, issue.column, issue.message));
                        }
                    })
                    .clicked();
            }
            ui.label(RichText::new(position));
            if buffer.dirty {
                ui.label(&self.strings.dirty_marker);
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                let workflow = if self.config.inline_preview {
                    &self.strings.fast
                } else {
                    &self.strings.compile_mode
                };
                ui.label(RichText::new(format!("{mode} {workflow}").trim().to_owned()).strong());
                ui.add(egui::Label::new(filename).truncate().selectable(false));
                if let Some(status) = &self.build_status {
                    ui.add(egui::Label::new(status).truncate());
                }
            });
        });
        if let Some(action) = chosen {
            self.action(action, ui.ctx());
        }
        if problems {
            self.action(Action::Problems, ui.ctx());
        }
        if go_back {
            self.action(Action::BackToTex, ui.ctx());
        }
    }

    fn editor(&mut self, ui: &mut Ui) {
        let id = self.editor_id();
        let buffer = &mut self.buffers[self.active];
        let kind = buffer.kind;
        if let Some(find) = &mut self.find {
            if find.show(ui, buffer, &self.strings, &mut self.reveal_cursor) {
                self.find = None;
                self.focus_editor = true;
            }
        }
        if kind != BufferKind::Tex {
            if ui.small_button(&self.strings.help_button).clicked() {
                self.help_banner_expanded = !self.help_banner_expanded;
                self.focus_editor = true;
            }
            if self.help_banner_expanded {
                ui.label(
                    RichText::new(if kind == BufferKind::Recipes {
                        &self.strings.recipes_help
                    } else if kind == BufferKind::Themes {
                        &self.strings.themes_help
                    } else if kind == BufferKind::Keybinds {
                        &self.strings.keys_help
                    } else {
                        &self.strings.snippets_help
                    })
                    .small(),
                );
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
                    "0".repeat(buffer.rope.len_lines().to_string().len()),
                    font.clone(),
                    foreground,
                )
                .size()
                .x
                .max(self.config.line_number_min_width)
        } else {
            0.
        };
        let gutter = if !show_numbers && !view.folds.is_empty() {
            12.
        } else {
            gutter
        };
        let gutter = if show_numbers { gutter + 6. } else { gutter };
        let width = (ui.available_width()
            - gutter
            - if self.config.scrollbar_mode == "always" {
                self.config.scrollbar_width + 8.
            } else {
                0.
            }
            - 10.)
            .max(50.);
        let style = crate::preview::renderer::Style {
            palette,
            font: font.clone(),
            gui: FontId::new(self.config.ui_font_size, self.ui_font.clone()),
            strings: &self.strings,
            root: self.project.project_root.as_deref(),
            parent: buffer
                .path
                .as_ref()
                .and_then(|p| p.parent())
                .map(Path::to_owned),
        };
        let mut cards = if self.config.inline_preview && self.config.fast_render_enabled {
            self.fast_preview.cards(buffer, &view, &style, width)
        } else {
            vec![]
        };
        view.reserve(
            buffer,
            &cards.iter().map(|c| (c.start, c.end)).collect::<Vec<_>>(),
        );
        let wrap = self.config.word_wrap;
        let cache = &mut self.layout_cache;
        let mut offset = cache.prepare(
            ui,
            buffer,
            &view,
            if wrap { width } else { f32::INFINITY },
            &font,
            palette,
        );
        let show_numbers = self.config.line_numbers;
        let interactive = self.image_conflict.is_none()
            && self.settings.is_none()
            && self.tree.query.is_none()
            && self.tree.edit.is_none()
            && self.info.is_none()
            && self.pending.is_none()
            && self.notices.is_none()
            && !self.hints;
        let reveal_cursor = std::mem::take(&mut self.reveal_cursor);
        let scroll = &mut ui.spacing_mut().scroll;
        let hover_scroll = self.config.scrollbar_mode == "hover";
        scroll.floating = hover_scroll;
        if hover_scroll {
            scroll.floating_allocated_width = 0.;
            scroll.floating_width = self.config.scrollbar_width;
            scroll.dormant_background_opacity = 0.;
            scroll.dormant_handle_opacity = 0.;
            scroll.active_handle_opacity = 0.;
            scroll.active_background_opacity = 0.;
            scroll.interact_handle_opacity = 1.;
        }
        scroll.bar_width = self.config.scrollbar_width;
        if reveal_cursor {
            let cursor_y = cache.top(view.display_line(buffer.line()));
            if cursor_y < cache.scroll || cursor_y >= cache.scroll + self.editor_rect.height() {
                offset = Some((cursor_y - self.editor_rect.height() * 0.4).max(0.));
            }
        }
        let mut scroll_area = egui::ScrollArea::new([!wrap, true])
            .id_salt(id)
            .scroll_bar_visibility(if self.config.scrollbar_mode == "always" {
                egui::scroll_area::ScrollBarVisibility::AlwaysVisible
            } else if hover_scroll {
                egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded
            } else {
                egui::scroll_area::ScrollBarVisibility::AlwaysHidden
            })
            .auto_shrink([false, false]);
        if let Some(y) = offset {
            scroll_area = scroll_area.vertical_scroll_offset(
                y.min((cache.height() - self.editor_rect.height()).max(0.)),
            );
        }
        let scroll_result = scroll_area.show_viewport(ui, |ui, viewport| {
            let range = cache.range(viewport);
            let first = view.source_line(range.start);
            let end = view.source_line(range.end);
            let from = cards.partition_point(|c| c.start < first);
            let to = cards.partition_point(|c| c.start < end);
            let visible_cards = &mut cards[from..to];
            for card in visible_cards.iter_mut() {
                self.fast_preview.measure_card(ui, card, &style, width);
            }
            let anchor = cache.at(viewport.top());
            let anchor_top = cache.top(anchor);
            let old_top = cache.top(range.start);
            let galley = cache.layout(ui, buffer, &view, range.clone(), &font, visible_cards);
            // Correct newly measured rows above the viewport without moving the visible anchor.
            let correction = cache.top(anchor) - anchor_top;
            if correction.abs() > 0.01 {
                ui.scroll_with_delta_animation(
                    vec2(0., -correction),
                    egui::style::ScrollAnimation::none(),
                );
            }
            let mut text = galley.text().to_owned();
            view.window(buffer.rope.line_to_char(first), text.chars().count());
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
                ui.set_min_width(gutter + cache.extent);
            }
            let mut rect = ui.max_rect();
            rect.min.y += old_top - correction;
            rect.max.y = rect.min.y + galley.size().y;
            ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
                let left = ui.cursor().left();
                let line_shape = ui.painter().add(egui::Shape::Noop);
                let output = ui
                    .horizontal_top(|ui| {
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
                if (output.response.clicked()
                    || output.response.dragged()
                    || output.response.is_pointer_button_down_on())
                    && let Some(range) = output.state.cursor.char_range()
                {
                    buffer.cursor = view
                        .source(usize::from(range.primary.index))
                        .min(buffer.len());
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
                for card in visible_cards.iter() {
                    let from = buffer.rope.line_to_char(card.start);
                    let anchor = output
                        .galley
                        .pos_from_cursor(CCursor::new(view.visible(from)));
                    let rect = Rect::from_min_size(
                        output.galley_pos + vec2(0., anchor.top()),
                        vec2(width, card.height),
                    );
                    if ui.is_rect_visible(rect) {
                        self.fast_preview.render(ui, card, &style, rect, false);
                        if interactive
                            && ui.rect_contains_pointer(rect)
                            && ui.input(|i| i.pointer.primary_pressed())
                        {
                            buffer.move_to(from, false);
                            self.focus_editor = true;
                            self.reveal_cursor = true;
                            ui.ctx().request_repaint();
                        }
                    }
                }
                let caret = output
                    .galley
                    .pos_from_cursor(CCursor::new(view.visible(buffer.cursor)))
                    .translate(output.galley_pos.to_vec2());
                let mut row = ui.clip_rect();
                row.min.y = caret.top();
                row.max.y = caret.bottom();
                if view.contains(buffer.cursor) {
                    ui.painter()
                        .set(line_shape, egui::Shape::rect_filled(row, 0., palette.line));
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
                {
                    if let Some(index) = menu.show(ui.ctx(), caret.left_bottom(), palette) {
                        menu.accept(buffer, self.config.indent_width, index);
                        self.completion = None;
                        self.focus_editor = true;
                        self.reveal_cursor = true;
                        ui.ctx().request_repaint();
                    }
                }
                if self.find.is_some()
                    && (view.contains(buffer.cursor)
                        || buffer.selection.is_some_and(|i| view.contains(i)))
                    && !output.response.has_focus()
                    && !buffer.selected().is_empty()
                {
                    let range = buffer.selected();
                    let start = output
                        .galley
                        .pos_from_cursor(CCursor::new(view.visible(range.start)));
                    let end = output
                        .galley
                        .pos_from_cursor(CCursor::new(view.visible(range.end)));
                    ui.painter().rect_filled(
                        start.union(end).translate(output.galley_pos.to_vec2()),
                        1.,
                        palette.accent.gamma_multiply(0.35),
                    );
                }
                if reveal_cursor && view.contains(buffer.cursor) && correction.abs() <= 0.01 {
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
                let hover = ui
                    .input(|i| i.pointer.hover_pos())
                    .is_some_and(|p| p.x <= left + gutter + 6. && clip.contains(p));
                let mut offset = 0;
                let mut first = true;
                for row in &output.galley.rows {
                    if output.galley_pos.y + row.pos.y > clip.bottom() {
                        break;
                    }
                    let source = view.source(offset).min(buffer.len());
                    offset += usize::from(row.char_count_including_newline());
                    let logical_start = first;
                    first = row.ends_with_newline;
                    let y = output.galley_pos.y + row.pos.y;
                    if !logical_start || y + row.size.y < clip.top() || y > clip.bottom() {
                        continue;
                    }
                    let index = buffer.rope.char_to_line(source);
                    if show_numbers
                        && !(view.folds.contains_key(&index)
                            && (hover || buffer.collapsed.contains(&index)))
                    {
                        let number = if self.config.relative_line_numbers && index != buffer.line()
                        {
                            index.abs_diff(buffer.line())
                        } else {
                            index + 1
                        };
                        painter.text(
                            pos2(left + gutter - 6., y),
                            egui::Align2::RIGHT_TOP,
                            number.to_string(),
                            font.clone(),
                            if index == buffer.line() {
                                palette.muted.lerp_to_gamma(palette.fg, 0.32)
                            } else {
                                palette.muted
                            },
                        );
                    }
                    if let Some(end) = view.folds.get(&index) {
                        let collapsed = buffer.collapsed.contains(&index);
                        let hit = Rect::from_min_size(
                            pos2(left + gutter - 12., y),
                            vec2(12., row.size.y),
                        );
                        if hover || collapsed {
                            painter.text(
                                hit.center(),
                                egui::Align2::CENTER_CENTER,
                                if collapsed {
                                    &self.strings.collapsed
                                } else {
                                    &self.strings.expanded
                                },
                                font.clone(),
                                palette.accent,
                            );
                        }
                        if ui
                            .interact(hit, id.with(("fold", index)), egui::Sense::click())
                            .clicked()
                        {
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
                                    self.config.ui_font_size.min(row.size.y * 0.8),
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
                if let Some(line) = toggle {
                    buffer.move_to(buffer.line_end(line), false);
                    buffer.toggle_fold();
                    self.focus_editor = true;
                    ui.ctx().request_repaint();
                }
            });
        });
        cache.scroll = scroll_result.state.offset.y;
    }

    fn preview(&self, ui: &mut Ui, expression: &str, display: bool) {
        let foreground = crate::theme::palette(&self.config).fg.to_array();
        let ppp = ui.ctx().pixels_per_point();
        let options = EguiOptions {
            font_size_pt: latex_rust::Dim::from_ieee32_bits(self.config.editor_font_size.to_bits()),
            color: Color::rgb(foreground[0], foreground[1], foreground[2]),
            display,
            ..Default::default()
        };
        match self
            .math_font
            .as_ref()
            .map_err(Clone::clone)
            .and_then(|font| {
                latex_to_shapes(expression, font, &options, Pos2::ZERO, ppp)
                    .map_err(|error| error.to_string())
            }) {
            Ok((mut shapes, rect)) => {
                // latex-rust emits physical pixels. Convert once to egui points.
                let size = vec2(
                    (rect.width().ceil() / ppp).min(ui.available_width()),
                    rect.height().ceil() / ppp,
                );
                let (target, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                let origin = target.min.to_vec2() * ppp - rect.min.to_vec2();
                let transform = egui::emath::TSTransform {
                    scaling: 1. / ppp,
                    translation: origin.round() / ppp,
                };
                for shape in &mut shapes {
                    shape.transform(transform);
                }
                ui.painter()
                    .with_clip_rect(target.intersect(ui.clip_rect()))
                    .extend(shapes);
            }
            Err(error) => {
                ui.label(message(&self.strings.preview_error, "error", &error));
            }
        }
    }

    fn pdf_action(&mut self, action: PdfAction, ctx: &Context) {
        if matches!(action, PdfAction::Recolor | PdfAction::Mode) {
            let mut config = self.config.clone();
            self.pdf.action(action, &mut config);
            self.persist(config, ctx);
        } else {
            self.pdf.action(action, &mut self.config);
        }
        ctx.request_repaint();
    }
    fn pdf_pane(&mut self, ui: &mut Ui, status_height: f32) {
        let source = self.build_path();
        let path = source
            .as_deref()
            .map(|source| runner::viewer_path(source, self.build_cache.as_ref()));
        let (response, toggle) = self.pdf.show(
            ui,
            source,
            path.as_deref(),
            status_height,
            &self.config,
            &self.strings,
            &self.bindings,
            self.pdf_drag || self.resize_until.is_some(),
        );
        if toggle {
            self.pdf_action(PdfAction::Mode, ui.ctx());
        }
        if let Some(path) = path {
            response.context_menu(|ui| {
                ui::widgets::popup_width(ui, &[&self.strings.zathura, &self.strings.pdf_external]);
                let result = if ui::widgets::item(ui, &self.strings.zathura).clicked() {
                    Command::new("zathura").arg(&path).spawn().map(|_| ())
                } else if ui::widgets::item(ui, &self.strings.pdf_external).clicked() {
                    open_external_pdf(&path)
                } else {
                    return;
                };
                ui.close();
                if let Err(error) = result {
                    self.report(&self.strings.pdf_error.clone(), &error.to_string());
                }
            });
        }
    }

    fn dialogs(&mut self, ctx: &Context) {
        if self.notices.is_none()
            && self.pending.is_none()
            && let Some(conflict) = &mut self.image_conflict
        {
            use crate::editor::clipboard_image::Decision;
            match ui::image_conflict::show(ctx, conflict, &self.strings) {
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
        if self.notices.is_none()
            && self.pending.is_none()
            && let Some(draft) = &mut self.settings
        {
            if let Some(save) =
                crate::ui::settings_modal::show(ctx, draft, &self.strings, &mut self.settings_tab)
            {
                if save {
                    let draft = draft.clone();
                    self.persist(draft, ctx);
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
            if let Some(request) = self.tree.modal(ctx, &self.strings, &self.project) {
                self.project_request(request);
                self.focus_editor = true;
            }
            if tree_modal && self.tree.query.is_none() && self.tree.edit.is_none() {
                self.focus_editor = true;
            }
            if let Some(action) = self.info {
                let modal = egui::Modal::new(Id::new(("help", action.label(&self.strings)))).show(
                    ctx,
                    |ui| {
                        ui.set_width(
                            (ctx.viewport_rect().width() - 70.)
                                .clamp(230., if action == Action::About { 390. } else { 760. }),
                        );
                        if action != Action::About {
                            ui.heading(action.label(&self.strings));
                            ui.separator();
                        }
                        egui::ScrollArea::vertical()
                            .max_height((ctx.viewport_rect().height() - 150.).max(100.))
                            .show(ui, |ui| match action {
                                Action::Guide => ui::help_modals::guide(ui, &self.strings),
                                Action::About => ui::help_modals::about(ui, &self.strings),
                                Action::PdfRef => ui::pdf_cheatsheet_modal::show(
                                    ui,
                                    &self.strings,
                                    &self.bindings,
                                ),
                                Action::KeyRef => ui::keybinds_modal::show(
                                    ui,
                                    &self.strings,
                                    &self.bindings,
                                    self.config.inline_preview,
                                ),
                                _ => ui::snippets_modal::show(ui, &self.strings, &self.snippets),
                            });
                        if matches!(action, Action::Guide | Action::About) {
                            ui.separator();
                            ui.button(&self.strings.close).clicked()
                        } else {
                            false
                        }
                    },
                );
                if modal.inner || modal.should_close() {
                    self.info = None;
                    self.focus_editor = !self.restore_pdf_focus;
                    ctx.request_repaint();
                }
            }
        }
        if let Some(notice) = &self.notices {
            let modal = egui::Modal::new(Id::new("notice")).show(ctx, |ui| {
                ui.heading(&self.strings.error_title);
                egui::ScrollArea::vertical()
                    .max_height(240.0)
                    .show(ui, |ui| {
                        ui.label(notice);
                    });
                ui.button(&self.strings.close).clicked()
            });
            if modal.inner || modal.should_close() {
                self.notices = None;
                self.focus_editor = true;
            }
        } else if let Some(pending) = self.pending {
            let modal = egui::Modal::new(Id::new("unsaved")).show(ctx, |ui| {
                ui.heading(&self.strings.unsaved_title);
                ui.label(&self.strings.unsaved_body);
                ui.horizontal(|ui| {
                    if ui.button(&self.strings.save).clicked() {
                        Some(0)
                    } else if ui.button(&self.strings.discard).clicked() {
                        Some(1)
                    } else if ui.button(&self.strings.cancel).clicked() {
                        Some(2)
                    } else {
                        None
                    }
                })
                .inner
            });
            match modal.inner {
                Some(0) => {
                    for index in 0..self.buffers.len() {
                        let should_save = self.buffers[index].dirty
                            && match pending {
                                Pending::Quit => true,
                                Pending::Open => index == 0,
                                Pending::CloseBuffer => index == self.active,
                            };
                        if should_save && !self.save(index) {
                            return;
                        }
                    }
                    self.finish(pending, ctx);
                }
                Some(1) => self.finish(pending, ctx),
                Some(2) => {
                    self.pending = None;
                    self.focus_editor = true;
                }
                _ if modal.should_close() => {
                    self.pending = None;
                    self.focus_editor = true;
                }
                _ => {}
            }
        } else if self.hints {
            let modal = egui::Modal::new(Id::new("hints")).show(ctx, |ui| {
                ui.heading(&self.strings.hints_title);
                ui.label(&self.strings.hints_body);
                ui.button(&self.strings.close).clicked()
            });
            if modal.inner || modal.should_close() {
                self.action(Action::DismissHints, ctx);
            }
        }
    }

    fn chrome(&self, ui: &Ui) {
        let ctx = ui.ctx();
        let rect = ctx.viewport_rect();
        ui::window_controls::show(ctx, &self.config, &self.strings);
        let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) else {
            return;
        };
        if let Some((_, icon)) = resize_zone(rect, pos) {
            ctx.set_cursor_icon(icon);
        }
    }
}

impl eframe::App for Texterm {
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        [0.0; 4]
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
                if let Some(drag) = &self.secondary_resize {
                    drag.update(ctx, inner.min + pos.to_vec2());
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
                && self.settings.is_none()
                && self.info.is_none()
                && !self.menu_open
                && self.pending.is_none()
                && self.notices.is_none()
                && !self.hints
                && self.tree.query.is_none()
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
                    self.secondary_resize = Some(WindowResize {
                        outer,
                        inner_size: inner.size(),
                        pointer: inner.min + pos.to_vec2(),
                        direction: resize_direction(rect, *pos),
                    });
                    return false;
                }
                if !pressed && let Some(drag) = self.secondary_resize.take() {
                    drag.update(ctx, inner.min + pos.to_vec2());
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
        if gesture.is_some() {
            self.native_gesture = gesture;
        }
    }

    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if ctx.input(|input| !input.focused) {
            self.split_drag = None;
            self.pdf_drag = false;
            self.secondary_resize = None;
            self.suppress_pointer_release = false;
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
            && (self.dirty_for(Pending::Quit).is_some()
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
        }
        let viewport = ctx.viewport_rect().size();
        let changing = self.last_viewport != viewport
            && self.last_viewport.is_finite()
            && self.last_viewport != egui::Vec2::ZERO;
        self.last_viewport = viewport;
        let now = std::time::Instant::now();
        let cached_resize = self.resize_until.is_some();
        if changing && !self.pdf_drag && self.split_drag.is_none() {
            self.resize_until = Some(now + std::time::Duration::from_millis(90));
        }
        if let Some(wait) = self
            .resize_until
            .and_then(|t| t.checked_duration_since(now))
        {
            ctx.request_repaint_after(wait);
            if cached_resize && (changing || ctx.input(|i| i.events.is_empty())) {
                self.resize_cache.paint(ui, ui.max_rect());
                return;
            }
        } else {
            self.resize_until = None;
        }
        let releasing_pdf = self.pdf_drag;
        if self.pdf_drag {
            let bounds = self.pdf_bounds;
            if let Some(pos) = ctx.input(|i| i.pointer.interact_pos()) {
                self.pdf_split_ratio =
                    ((pos.x - bounds.left()) / bounds.width().max(1.)).clamp(0.2, 0.8);
            }
            let x = bounds.left() + bounds.width() * self.pdf_split_ratio;
            let grip = pdf_grip(ui, bounds, x);
            if !grip.drag_stopped() && ctx.input(|i| i.pointer.primary_down()) {
                let palette = crate::theme::palette(&self.config);
                ui.painter().rect_filled(
                    ui.max_rect(),
                    0.,
                    palette.bg.gamma_multiply(self.config.window_opacity),
                );
                let mut clip = self.resize_bounds;
                clip.max.x = clip.right().min(x);
                self.resize_cache.paint(ui, clip);
                let mut page = bounds;
                page.min.x = x;
                ui.scope_builder(egui::UiBuilder::new().max_rect(page), |ui| {
                    ui.set_clip_rect(page);
                    self.pdf_pane(ui, self.pdf_status_height);
                });
                ui.painter()
                    .line_segment([page.left_top(), page.left_bottom()], (1., palette.accent));
                ctx.set_cursor_icon(CursorIcon::ResizeHorizontal);
                ctx.request_repaint();
                return;
            }
            self.pdf_drag = false;
            ctx.request_repaint();
        }
        if let Some(vertical) = self.split_drag {
            if let Some(pos) = ctx.input(|i| i.pointer.interact_pos()) {
                let [tree, body, problems, _] = self.pane_bounds;
                if vertical {
                    self.config.project_tree_width = (pos.x - tree.left()).clamp(160., 560.);
                } else {
                    self.config.problems_panel_height =
                        (problems.bottom() - pos.y).clamp(90., 450.);
                }
                if ctx.input(|i| i.pointer.primary_down()) {
                    let mut bounds = self.pane_bounds;
                    if vertical {
                        let x = tree.left() + self.config.project_tree_width;
                        bounds[0].max.x = x;
                        for r in &mut bounds[1..] {
                            r.min.x += x - body.left();
                        }
                    } else {
                        let y = problems.bottom() - self.config.problems_panel_height;
                        bounds[2].min.y = y;
                        bounds[3].max.y = y;
                    }
                    let palette = crate::theme::palette(&self.config);
                    ui.painter().rect_filled(
                        ui.max_rect(),
                        0.,
                        palette.bg.gamma_multiply(self.config.window_opacity),
                    );
                    for (cache, rect) in self.panes.iter().zip(bounds) {
                        if rect.is_positive() {
                            cache.paint(ui, rect);
                        }
                    }
                    let edge = if vertical {
                        [bounds[0].right_top(), bounds[0].right_bottom()]
                    } else {
                        [bounds[2].left_top(), bounds[2].right_top()]
                    };
                    ui.painter()
                        .line_segment(edge, egui::Stroke::new(1., palette.accent));
                    ctx.set_cursor_icon(if vertical {
                        CursorIcon::ResizeHorizontal
                    } else {
                        CursorIcon::ResizeVertical
                    });
                    ctx.request_repaint();
                    return;
                }
            }
            self.split_drag = None;
            self.focus_editor = true;
            if !self.config.remember_project_state || self.project.project_root.is_none() {
                self.persist(self.config.clone(), &ctx);
            }
        }
        self.reload(&ctx);
        if let Err(e) = self.project.poll(&ctx) {
            self.notices = Some(message(
                &self.strings.project_error,
                "error",
                &e.to_string(),
            ));
        }
        self.check_build();
        crate::theme::style(&ctx, &self.config, self.ui_font.clone());
        *ui.style_mut() = (*ctx.global_style()).clone();
        if !self.config.show_project_tree {
            self.tree.edit = None;
        }
        self.handle_input(&ctx);
        self.autosave(&ctx);
        self.analyzer
            .update(&ctx, &self.buffers[self.active], &self.strings);
        self.issues = self.analyzer.diagnostics(self.active());
        self.issues.extend(self.compiler_issues.iter().cloned());
        ui.visuals_mut().override_text_color = Some(crate::theme::palette(&self.config).fg);
        ui.visuals_mut().selection.bg_fill = crate::theme::palette(&self.config).selection;
        let opacity = self
            .settings
            .as_ref()
            .unwrap_or(&self.config)
            .window_opacity;
        let background = crate::theme::palette(&self.config)
            .bg
            .gamma_multiply(opacity);
        let padding = self.config.padding.round() as i8;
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
        UiFrame::new()
            .stroke(egui::Stroke::new(
                self.config.border_width,
                crate::theme::palette(&self.config).border,
            ))
            .fill(background)
            .inner_margin(Margin::same(padding))
            .show(ui, |ui| {
                let size = ui.available_size();
                ui.set_min_size(size);
                if self.config.show_project_tree {
                    let old = self.config.hide_build_files;
                    let start = ui::problems_panel::PaneCache::start(ui);
                    let area = ui.available_rect_before_wrap();
                    let mut tree = area;
                    tree.max.x = tree.min.x + self.config.project_tree_width;
                    let grip = Rect::from_center_size(tree.right_center(), vec2(8., tree.height()));
                    if ui.rect_contains_pointer(grip) && !self.menu_open {
                        ctx.set_cursor_icon(CursorIcon::ResizeHorizontal);
                        if ctx.input(|i| i.pointer.primary_pressed()) {
                            self.split_drag = Some(true);
                        }
                    }
                    self.pane_bounds[0] = tree;
                    let request = egui::Panel::left("tree")
                        .resizable(false)
                        .exact_size(self.config.project_tree_width)
                        .frame(UiFrame::new())
                        .show(ui, |ui| {
                            self.tree
                                .show(ui, &self.strings, &self.project, &mut self.config)
                        })
                        .inner;
                    if ctx.input(|i| i.pointer.primary_pressed()) {
                        self.panes[0].capture(ui, start, tree);
                    }
                    if old != self.config.hide_build_files
                        && (!self.config.remember_project_state
                            || self.project.project_root.is_none())
                    {
                        self.persist(self.config.clone(), &ctx);
                    }
                    if let Some(request) = request {
                        self.project_request(request);
                    }
                }
                let body = ui.available_rect_before_wrap();
                self.pane_bounds[1] = body;
                let chrome_start = ui::problems_panel::PaneCache::start(ui);
                if show_menu {
                    egui::Panel::top("menu")
                        .resizable(false)
                        .frame(UiFrame::new().inner_margin(Margin::symmetric(12, 0)))
                        .show(ui, |ui| {
                            self.menu(ui);
                        });
                }
                let status_height = ui
                    .spacing()
                    .interact_size
                    .y
                    .max(self.config.ui_font_size + 6.)
                    .max(self.config.ui_font_size * 1.4 + 2.);
                if self.show_pdf {
                    self.pdf_bounds = ui.available_rect_before_wrap();
                    self.pdf_status_height = status_height;
                    let width = self.pdf_bounds.width().max(1.);
                    let x = self.pdf_bounds.left() + width * self.pdf_split_ratio;
                    if !self.menu_open
                        && self.split_drag.is_none()
                        && self.settings.is_none()
                        && self.info.is_none()
                        && ui.rect_contains_pointer(pdf_grip_rect(self.pdf_bounds, x))
                        && ctx.input(|i| i.pointer.primary_pressed())
                    {
                        self.pdf_drag = true;
                    }
                    egui::Panel::right("pdf_dock")
                        .resizable(false)
                        .exact_size(width * (1. - self.pdf_split_ratio))
                        .show_separator_line(false)
                        .frame(UiFrame::new())
                        .show(ui, |ui| self.pdf_pane(ui, status_height));
                }
                if self.config.show_status_bar || self.vim.mode == VimMode::Command {
                    egui::Panel::bottom("statusline")
                        .exact_size(status_height)
                        .resizable(false)
                        .frame(UiFrame::new().inner_margin(Margin::symmetric(12, 0)))
                        .show(ui, |ui| {
                            ui.style_mut().override_font_id =
                                Some(FontId::new(self.config.ui_font_size, self.ui_font.clone()));
                            self.statusline(ui);
                        });
                }
                if let Some((expression, display)) = self.fast_preview.math(
                    &self.buffers[self.active],
                    self.config.inline_preview && self.config.fast_render_enabled,
                ) {
                    egui::Panel::bottom("math_preview")
                        .resizable(false)
                        .frame(UiFrame::new())
                        .show(ui, |ui| {
                            self.preview(ui, &expression, display);
                        });
                }
                if self.config.show_problems_panel {
                    let mut bounds = ui.available_rect_before_wrap();
                    bounds.min.y = bounds.bottom() - self.config.problems_panel_height;
                    self.pane_bounds[2] = bounds;
                    let grip =
                        Rect::from_center_size(bounds.center_top(), vec2(bounds.width(), 8.));
                    if ui.rect_contains_pointer(grip) && !self.menu_open {
                        ctx.set_cursor_icon(CursorIcon::ResizeVertical);
                        if ctx.input(|i| i.pointer.primary_pressed()) {
                            self.split_drag = Some(false);
                        }
                    }
                    let start = ui::problems_panel::PaneCache::start(ui);
                    if self.split_drag.is_some() {
                        self.panes[1].capture(ui, chrome_start, body);
                    }
                    let (close, jump) = egui::Panel::bottom("problems")
                        .resizable(false)
                        .exact_size(self.config.problems_panel_height)
                        .frame(UiFrame::new())
                        .show(ui, |ui| {
                            ui::problems_panel::panel(
                                ui,
                                &self.issues,
                                &self.strings,
                                crate::theme::palette(&self.config),
                                &mut self.compiler_tab,
                                &self.build_log,
                            )
                        })
                        .inner;
                    if self.split_drag.is_some() {
                        self.panes[2].capture(ui, start, bounds);
                    }
                    if close {
                        self.action(Action::Problems, &ctx)
                    }
                    if let Some(d) = jump
                        && (d.path == self.active().path
                            || d.path
                                .clone()
                                .is_some_and(|path| self.open_project_file(path)))
                    {
                        let pos = d.position(self.active());
                        self.buffers[self.active].move_to(pos, false);
                        self.reveal_cursor = true;
                        self.focus_editor = true;
                    }
                }
                if !self.config.show_problems_panel && self.split_drag.is_some() {
                    self.panes[1].capture(ui, chrome_start, body);
                }
                let start = ui::problems_panel::PaneCache::start(ui);
                self.pane_bounds[3] = ui.available_rect_before_wrap();
                egui::CentralPanel::default()
                    .frame(UiFrame::new().inner_margin(Margin::symmetric(12, 0)))
                    .show(ui, |ui| self.editor(ui));
                if self.split_drag.is_some() {
                    self.panes[3].capture(ui, start, self.pane_bounds[3]);
                    ctx.request_repaint();
                }
            });
        if self.show_pdf && self.pdf_bounds.is_positive() && !releasing_pdf {
            let x = self.pdf_bounds.left() + self.pdf_bounds.width() * self.pdf_split_ratio;
            let grip = pdf_grip(ui, self.pdf_bounds, x);
            if grip.hovered() || self.pdf_drag {
                ctx.set_cursor_icon(CursorIcon::ResizeHorizontal);
            }
            if self.pdf_drag {
                self.resize_bounds = ui.max_rect();
                self.resize_bounds.max.x = x;
                self.resize_cache.capture(ui, 0, self.resize_bounds);
                ctx.request_repaint();
            }
        }
        if self.resize_until.is_some() && !self.pdf_drag {
            self.resize_cache.capture(ui, 0, ui.max_rect());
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
        if !show_menu
            && self.config.show_menu_hint
            && ui::menu_bar::hint(&ctx, &self.strings, self.bindings.chord(Action::ToggleMenu))
        {
            let mut c = self.config.clone();
            c.show_menu_hint = false;
            self.persist(c, &ctx);
        }
        self.chrome(ui);
        self.dialogs(&ctx);
        if self.build.is_none()
            && let Some(path) = self.queued_compile.take()
        {
            self.run_recipe(&ctx, path, runner::Run::Full);
        }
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
    Command::new(if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    })
    .arg(path)
    .spawn()?;
    Ok(())
}

fn pdf_grip_rect(bounds: Rect, x: f32) -> Rect {
    Rect::from_center_size(pos2(x, bounds.center().y), vec2(8., bounds.height()))
}
fn pdf_grip(ui: &Ui, bounds: Rect, x: f32) -> egui::Response {
    ui.interact(
        pdf_grip_rect(bounds, x),
        Id::new("pdf_splitter"),
        egui::Sense::drag(),
    )
}
fn apply_window_level(ctx: &Context, pinned: bool) {
    ctx.send_viewport_cmd(ViewportCommand::WindowLevel(if pinned {
        egui::WindowLevel::AlwaysOnTop
    } else {
        egui::WindowLevel::Normal
    }));
}
struct WindowResize {
    outer: Rect,
    inner_size: egui::Vec2,
    pointer: Pos2,
    direction: ResizeDirection,
}
impl WindowResize {
    fn update(&self, ctx: &Context, pointer: Pos2) {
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
        ctx.send_viewport_cmd(ViewportCommand::OuterPosition(origin));
        ctx.send_viewport_cmd(ViewportCommand::InnerSize(size));
        ctx.request_repaint();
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

#[cfg(windows)]
thread_local! {
    static WINDOW_SCALE:std::cell::Cell<f32>=const{std::cell::Cell::new(1.)};
    static CLIPBOARD_KEYS:std::cell::RefCell<Vec<Event>>=const{std::cell::RefCell::new(Vec::new())};
}
#[cfg(windows)]
fn suppress_windows_key_menu(context: &eframe::CreationContext<'_>) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        UI::{
            Input::KeyboardAndMouse::{GetKeyState, VK_C, VK_CONTROL, VK_MENU, VK_SHIFT, VK_V},
            Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
            WindowsAndMessaging::{
                SC_KEYMENU, WM_KEYDOWN, WM_NCDESTROY, WM_SYSCOMMAND, WM_SYSKEYDOWN,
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
        // Begin native move/resize on mouse-down, before waiting for a redraw.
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
        // egui-winit consumes modified clipboard keys before emitting a Key event.
        if matches!(event, WM_KEYDOWN | WM_SYSKEYDOWN) && matches!(wparam as u16, VK_V | VK_C) {
            let down = |key: u16| unsafe { GetKeyState(key as i32) < 0 };
            let alt = down(VK_MENU);
            let shift = down(VK_SHIFT);
            if down(VK_CONTROL)
                && matches!(
                    (wparam as u16, alt, shift),
                    (VK_V, true, false) | (VK_C, false, true)
                )
            {
                let key = if alt { Key::V } else { Key::C };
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
        if event == WM_SYSCOMMAND && wparam & 0xfff0 == SC_KEYMENU as usize {
            return 0;
        }
        // Windows calls this on the window thread with the live window handle.
        unsafe {
            if event == WM_NCDESTROY {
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
            SetWindowSubclass(window.hwnd.get() as HWND, Some(window_proc), 1, 0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::App;
    use egui::Modifiers;

    #[test]
    fn resize_directions_and_pdf_splitter_follow_pointer() {
        use ResizeDirection::*;
        let rect = Rect::from_min_size(Pos2::ZERO, vec2(960., 640.));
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
                show_hint_popup: false,
                show_project_tree: false,
                ..Default::default()
            },
            Strings::default(),
            None,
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
            vec![Event::PointerMoved(start), button(start, true)],
        );
        assert!(app.pdf_drag);
        run(&mut app, vec![Event::PointerMoved(end)]);
        assert!((app.pdf_split_ratio - 0.7).abs() < 0.001);
        run(&mut app, vec![button(end, false)]);
        assert!(!app.pdf_drag);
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
                show_hint_popup: false,
                show_project_tree: false,
                ..Default::default()
            },
            Strings::default(),
            None,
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
\input{child}
\includegraphics[width=2cm]{sample.png}
\newpage
Second page.
\end{document}";
        fs::write(&path, source).unwrap();
        fs::write(root.path().join("child.tex"), "First page.").unwrap();
        image::RgbImage::from_pixel(16, 16, image::Rgb([255, 0, 0]))
            .save(root.path().join("sample.png"))
            .unwrap();
        let mut c = Config::default();
        c.install_recipes(config::parse_recipes(&config::recipe_template(&c.recipes)).unwrap());
        c.active_recipe = c.recipes[1].name.clone();
        for mode in [runner::Run::Draft, runner::Run::Full] {
            let cache = runner::Cache::new(path.clone(), mode).unwrap();
            let rx = runner::run(&Context::default(), &c, cache.clone());
            let mut log = String::new();
            let mut steps = 0;
            loop {
                match rx.recv_timeout(std::time::Duration::from_secs(60)).unwrap() {
                    runner::Progress::Step(..) => steps += 1,
                    runner::Progress::Skipped(..) => {}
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
            assert_eq!(
                path.with_extension("pdf").exists(),
                mode == runner::Run::Full
            );
            let pdf = runner::viewer_path(&path, Some(&cache));
            for (index, recolor) in [(0, false), (1, true), (0, false)] {
                let document = crate::pdf_viewer::load(&pdf).unwrap();
                let count = document.pages().len();
                let image = crate::pdf_viewer::render(
                    &document,
                    index,
                    if recolor { 8000 } else { 1000 },
                    recolor.then_some(([255; 4], [0, 0, 0, 255])),
                )
                .unwrap();
                assert_eq!(count, 2);
                assert!(image.size.iter().all(|&edge| edge <= 2200));
                if index == 0 {
                    assert_eq!(
                        image
                            .pixels
                            .iter()
                            .any(|pixel| pixel.r() > 200 && pixel.g() < 50),
                        mode == runner::Run::Full
                    );
                }
                assert_eq!(
                    image.pixels[0],
                    if recolor {
                        egui::Color32::BLACK
                    } else {
                        egui::Color32::WHITE
                    }
                );
            }
        }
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
        let cache = runner::Cache::new(path.clone(), runner::Run::Full).unwrap();
        let rx = runner::run(&Context::default(), &c, cache);
        let mut log = String::new();
        let mut steps = Vec::new();
        loop {
            match rx.recv_timeout(std::time::Duration::from_secs(90)).unwrap() {
                runner::Progress::Step(n, ..) => steps.push(n),
                runner::Progress::Skipped(..) => {}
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
    }

    #[test]
    fn cheatsheets_toggle_and_restore_pdf_focus() {
        let ctx = Context::default();
        let creation = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = Texterm::new(
            &creation,
            Config {
                show_hint_popup: false,
                show_project_tree: false,
                ..Default::default()
            },
            Strings::default(),
            None,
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
        for (k, action) in [
            (Key::F1, Action::KeyRef),
            (Key::F2, Action::SnippetRef),
            (Key::F3, Action::PdfRef),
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
    fn keyboard_and_pointer_edit_the_same_document() {
        let ctx = Context::default();
        let creation = eframe::CreationContext::_new_kittest(ctx.clone());
        let config = Config {
            show_hint_popup: false,
            ..Config::default()
        };
        let mut app = Texterm::new(&creation, config, Strings::default(), None);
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
        run(
            &mut app,
            vec![
                key(Key::ArrowLeft, Modifiers::SHIFT),
                key(Key::ArrowLeft, Modifiers::SHIFT),
            ],
        );
        assert_eq!(app.active().selected(), 8..10);
        run(&mut app, vec![key(Key::B, Modifiers::CTRL)]);
        assert_eq!(app.active().rope.to_string(), "alpha be\\textbf{ta}");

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
        assert_eq!(app.active().rope.to_string(), "Xalpha be\\textbf{ta}");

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
            app.active().rope.to_string(),
            "\\begin{align*}\n    \n\\end{align*}"
        );
        run(&mut app, vec![key(Key::Tab, Modifiers::SHIFT)]);
        assert_eq!(
            app.active().rope.to_string(),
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
        for (code, action) in [(Key::F1, Action::KeyRef), (Key::F2, Action::SnippetRef)] {
            run(&mut app, vec![key(code, Modifiers::NONE)]);
            assert_eq!(app.info, Some(action));
            run(&mut app, vec![key(Key::Escape, Modifiers::NONE)]);
            assert!(app.info.is_none());
        }

        let root = tempfile::tempdir().unwrap();
        app.config.editor_mode = "normal".into();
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
        assert_eq!(app.active().rope.slice(app.active().selected()), "0.8");
        run(&mut app, vec![key(Key::Tab, Modifiers::NONE)]);
        assert_eq!(app.active().cursor, app.active().len());
        app.config.inline_preview = true;
        app.config.show_problems_panel = false;
        let doc = "edit\n\n\\section*{Preview}\n\\begin{theorem}[Title]\nBody \\cite{x}.\n\\end{theorem}\n\\begin{tabular}{lc}\nA & B \\\\\n\\end{tabular}\n\\begin{lstlisting}[language=Rust]\nlet x = 1;\n\\end{lstlisting}\n\\begin{tikzpicture}\n\\end{tikzpicture}\n";
        app.buffers[0] = DocumentBuffer::new(None, BufferKind::Tex, doc);
        app.focus_editor = true;
        run(&mut app, vec![]);
        assert_eq!(app.active().rope, doc);
        let rect = ctx.read_response(app.editor_id()).unwrap().rect;
        let target = rect.min + vec2(110., 52.);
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
        assert_eq!(app.active().rope, doc);
        let main = root.path().join("main.tex");
        let chapter = root.path().join("chapter.tex");
        fs::write(&main, r"\documentclass{book}\input{chapter}").unwrap();
        app.buffers[0] = DocumentBuffer::new(Some(chapter), BufferKind::Tex, "content");
        assert!(app.save(0));
        assert!(app.queued_compile.is_none());
        app.config.compile_on_save = true;
        assert!(app.save(0));
        assert_eq!(app.queued_compile.take(), Some(main));
        assert!(app.write_buffer(0, false));
        assert!(app.queued_compile.is_none());
        app.config.compile_on_save = false;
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
            app.active().rope.slice(app.active().selected()),
            "images/figure.png"
        );
        run(&mut app, vec![key(Key::Tab, Modifiers::NONE)]);
        run(&mut app, vec![]);
        run(&mut app, vec![Event::Text("revised".into())]);
        run(&mut app, vec![key(Key::Enter, Modifiers::NONE)]);
        assert!(app.image_conflict.is_none());
        assert_eq!(app.active().rope.slice(app.active().selected()), "0.8");
        let renamed = root.path().join("images/revised.png");
        assert!(renamed.exists());
        app.finish(Pending::CloseBuffer, &ctx);
        assert!(!renamed.exists());
        assert!(path.exists());
    }
}
