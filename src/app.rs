//! The program: joins the text, the compilation, the PDF and the windows.
//!
//! The idea: `Texterm` owns all the state, and each frame is the same walk: receive what
//! arrived from the channels, read the keys, draw, fulfill what was asked. No screen
//! changes another; it gives back an action, and who fulfills it is in one of the files
//! of `src/app/`, one for each subject.
mod bars;
mod build;
mod conversion;
mod desktop;
mod dialogs;
mod diffs;
mod documents;
mod drawing;
mod drops;
mod editor_view;
mod ghost;
mod input;
mod jumps;
mod layout;
mod naming;
mod outline;
mod page_view;
mod pdf_view;
mod pdf_window;
mod project_actions;
mod proposals;
mod rows;
mod session;
mod settings;
mod shell;
mod snippet_hint;
mod spelling;
mod suggestions;
mod temporary;
#[cfg(test)]
mod tests;
mod tools;
mod window;
#[cfg(windows)]
mod windows;

use crate::i18n::tr;
use crate::modules::Module;
use crate::snippets::store::SnippetStore as Snippets;
use crate::{
    compiler::runner,
    editor::linter::Diagnostic,
    format::Format,
    keybinds::{self, Bindings},
    project::{Operation, Project},
    ui::{
        self,
        project_tree::{Request, Tree},
        split::{Divider, Drag},
    },
};
use crate::{keybinds::PdfAction, pdf_viewer::PdfView};
use egui::{
    Align, Context, CursorIcon, Event, FontFamily, FontId, Frame as UiFrame, Id, Key, Layout,
    Margin, PointerButton, Pos2, Rect, ResizeDirection, RichText, Ui, ViewportCommand, pos2,
    text::{CCursor, CCursorRange},
    vec2,
};
use project_actions::bibliography;
use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::mpsc::Receiver,
};
use window::{ResizeDrag, WindowResize, apply_window_level, resize_direction, resize_zone};
#[cfg(windows)]
use windows::*;

use crate::{
    config::{self, Config, ConfigWatch},
    editor::{
        buffer::{BufferKind, DocumentBuffer},
        highlight,
        keymap::{self, Action, KeyHandler, Outcome, StandardKeyHandler, VimKeyHandler, VimMode},
        snippets::Tabstops,
    },
    files::watch::FileWatch,
    i18n::{Strings, message},
};

#[derive(Clone, Copy)]
enum Pending {
    Folder,
    Recovered,
    Join,
    ExitSession,
    /// The editor with no file and no folder.
    Blank,
    CloseBuffer,
    CloseTab(usize),
    Quit,
}
struct PendingSave {
    path: PathBuf,
    rope: ropey::Rope,
    since: std::time::Instant,
    result: Receiver<std::io::Result<crate::files::StagedDocument>>,
}
/// A save that stopped because another program changed the file.
struct DiskConflict {
    path: PathBuf,
    overwrite: bool,
}
/// What a document needs and retex may not download without an answer.
struct MissingPackages {
    path: PathBuf,
    mode: runner::BuildMode,
    names: Vec<String>,
    /// How much they weigh, in bytes, when it is known.
    size: Option<u64>,
    is_always: bool,
}
struct Build {
    mode: runner::BuildMode,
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
    pub recovery: Option<crate::recovery::Recovery>,
    strings: Strings,
    watch: Option<ConfigWatch>,
    buffers: Vec<DocumentBuffer>,
    active: usize,
    completion: Option<crate::editor::autocomplete::Completion>,
    analyzer: crate::editor::linter::Analyzer,
    live: crate::compiler::diagnostics::Live,
    find: Option<crate::ui::Find>,
    /// What the last search looked for, for Ctrl+F3.
    last_find: String,
    /// The files of the closed tabs, the last one at the end.
    closed: Vec<PathBuf>,
    standard: StandardKeyHandler,
    vim: VimKeyHandler,
    snippets: Snippets,
    image_conflict: Option<crate::editor::clipboard_image::Conflict>,
    disk_conflict: Option<DiskConflict>,
    /// The text that could not be saved by itself, so as not to insist on it.
    unsaved: Option<(PathBuf, ropey::Rope)>,
    figure: Option<crate::snippets::engine::Figure>,
    tabstops: Option<Tabstops>,
    notices: Option<String>,
    build_status: Option<String>,
    /// What F1 to F4 hide now; it is not written.
    hidden: Vec<crate::panels::Hide>,
    queued_compile: Option<(PathBuf, std::time::Instant)>,
    /// When the last file was saved, for the Typst that stays open.
    queued_since: Option<std::time::Instant>,
    typst: Option<runner::typst_live::Live>,
    build: Option<Build>,
    missing_packages: Option<MissingPackages>,
    /// The next compilation may download: somebody has just agreed.
    may_download: bool,
    revision: Option<crate::compiler::build_state::Revision>,
    jumps: jumps::Jumps,
    sync_index: Option<(PathBuf, crate::compiler::synctex::Index)>,
    /// The map of the last compilation, being read.
    index_loading: Option<(
        PathBuf,
        Receiver<io::Result<crate::compiler::synctex::Index>>,
    )>,
    sync_highlight: Option<(std::ops::Range<usize>, f64)>,
    /// The first screen, when it is over the document.
    home: Option<ui::home::Home>,
    first_launch: bool,
    menu_tip_until: Option<f64>,
    about_logo: egui::TextureHandle,
    help_banner_expanded: bool,
    bindings: Bindings,
    git: Option<crate::integrations::git::Git>,
    copilot: Option<crate::integrations::copilot::Copilot>,
    chat: Option<ui::ai_panel::Panel>,
    split_drag: Option<Drag>,
    pdf_bounds: Rect,
    resize_cache: ui::problems_panel::PaneCache,
    /// What the last whole layout took.
    layout_time: std::time::Duration,
    resize_until: Option<std::time::Instant>,
    last_viewport: egui::Vec2,
    live_strip: crate::preview::strip::Strip,
    fast_preview: Option<crate::preview::renderer::Preview>,
    page: page_view::Page,
    layout_cache: highlight::Viewport,
    caret_steady_until: f64,
    last_backdrop: Option<config::WindowBackdrop>,
    editor_rect: Rect,
    zoom_due: Option<std::time::Instant>,
    theme_watch: Option<FileWatch>,
    key_watch: Option<FileWatch>,
    info: Option<Action>,
    project: Project,
    history: crate::history::Sessions,
    version_label: Option<String>,
    extraction: Option<outline::Extraction>,
    conversion: Option<conversion::Conversion>,
    drawing: Option<drawing::Drawing>,
    naming: Option<naming::Naming>,
    suggesting: Option<suggestions::Writing>,
    /// The suggestion whose comparison is open.
    reviewing: Option<suggestions::Waiting>,
    told: suggestions::Told,
    versions: Option<ui::history_modal::Timeline>,
    diffs: ui::diff_view::Tabs,
    tree: Tree,
    finder: Option<ui::finder::Finder>,
    themes: Option<ui::themes::Selector>,
    tools: tools::Tools,
    session_chat: ui::collaboration::Chat,
    /// Asked for in the settings, which close when the server is ready.
    server_starting: bool,
    rows: Option<rows::Rows>,
    spelling: spelling::Spelling,
    compiler_tab: bool,
    build_log: String,
    build_summary: String,
    compiler_issues: Vec<Diagnostic>,
    issues: Vec<Diagnostic>,
    issues_revision: (u64, u64),
    /// Where the part of the compiler starts in `issues`.
    first_compiler_issue: usize,
    autosave: Option<(ropey::Rope, std::time::Instant)>,
    saving: Vec<PendingSave>,
    focus_away: bool,
    show_pdf: bool,
    viewer: ui::tabs::Viewer,
    /// Keeps `pdf` and `viewer` between two frames of the editor.
    pdf_window: pdf_window::PdfWindow,
    restore_pdf_focus: bool,
    pdf: Option<PdfView>,
    font: FontFamily,
    ui_font: FontFamily,
    next_fonts: Option<(FontFamily, FontFamily)>,
    /// How full the image of the letters was at the end of the last frame.
    letters_filled: f32,
    settings: Option<Config>,
    settings_models: ui::widgets::Models,
    collaboration: crate::ui::collaboration::Collaboration,
    settings_tab: ui::settings_modal::Tab,
    recipe_watch: Option<FileWatch>,
    secondary_resize: Option<ResizeDrag>,
    resize_commit: Option<(egui::Vec2, std::time::Instant)>,
    menu_hover: bool,
    menu_open: bool,
    menu_expanded: bool,
    /// The menu does not fit beside the logo and has a line of its own.
    menu_below: bool,
    pending: Option<Pending>,
    permit_close: bool,
    after_merge: Option<Pending>,
    switch_prompt: Option<Pending>,
    desktop: desktop::Desktop,
    after_sync: Option<Pending>,
    sync_after_copy: Option<PathBuf>,
    deferred_saves: Vec<ropey::Rope>,
    quit_notice: Option<std::time::Instant>,
    discard_on_stop: bool,
    recovered_project: Option<crate::collab::isolation::Recovered>,
    focus_editor: bool,
    last_field: Option<Id>,
    selection_drag: Option<(egui::Id, usize, bool)>,
    /// The word or line where a double or triple click started; `true` for a line.
    drag_unit: Option<(std::ops::Range<usize>, bool)>,
    /// When and where the last click was, and how many in a row.
    clicks: (f64, Pos2, u8),
    reveal_cursor: bool,
    scroll_rows: i32,
    native_gesture: Option<ViewportCommand>,
    suppress_pointer_release: bool,
    cheatsheet: Action,
}

/// What is wrong in the shortcuts file, for who wrote it.
fn shortcut_problems(keys: &Bindings) -> Option<String> {
    let title = tr("Conflicts in keybinds.toml:");
    (!keys.problems.is_empty()).then(|| format!("{title}\n{}", keys.problems.join("\n")))
}

impl Texterm {
    pub fn new(
        context: &eframe::CreationContext<'_>,
        mut config: Config,
        strings: Strings,
        notice: Option<String>,
        first_launch: bool,
    ) -> Self {
        #[cfg(windows)]
        suppress_windows_key_menu(context);
        let ctx = &context.egui_ctx;
        ctx.set_theme(egui::Theme::Dark);
        egui_extras::install_image_loaders(ctx);
        ctx.add_plugin(crate::emoji::Emoji::default());
        let watch = ConfigWatch::new(ctx.clone());
        let notices = notice.or_else(|| {
            watch
                .as_ref()
                .err()
                .map(|error| message(&strings.watch_error, "error", &error.to_string()))
        });
        apply_window_level(ctx, config.always_on_top);
        if !cfg!(test) {
            ui::styles::refresh();
            // The style options stay in styles/<id>.toml; the first time, the values come
            // from the settings.
            ui::styles::load(&mut config, true);
        }
        let notices = notices.or_else(|| ui::styles::problem(&config));
        ui::styles::backdrop::attach(context, &config);
        let recipe_watch = FileWatch::file(&crate::recipes::recipes_path(), ctx.clone());
        let notices = notices.or_else(|| {
            recipe_watch
                .as_ref()
                .err()
                .map(|e| message(&strings.watch_error, "error", &e.to_string()))
        });
        let key_watch = FileWatch::file(&keybinds::path(), ctx.clone());
        let notices = notices.or_else(|| {
            key_watch
                .as_ref()
                .err()
                .map(|e| message(&strings.watch_error, "error", &e.to_string()))
        });
        let theme_watch = FileWatch::file(&crate::theme::path(), ctx.clone());
        let loaded = crate::theme::reload();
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
        let notices = notices.or_else(|| shortcut_problems(&bindings));
        let (font, ui_font) = crate::ui::fonts::load(ctx, &config);
        config.inline_preview &= config.has(Module::Fast);
        let home = config
            .show_hints_on_startup
            .then(|| ui::home::Home::new(ui::home::Page::Start));
        let snippets = if cfg!(test) {
            Ok(Snippets::shipped())
        } else {
            Snippets::open(&crate::snippets::store::path(), ctx.clone())
        };
        let notices = notices.or_else(|| {
            snippets.as_ref().err().map(|err| {
                message(
                    tr("The snippets could not be read. {error}"),
                    "error",
                    &err.to_string(),
                )
            })
        });
        Self {
            git: config.has(Module::Git).then(Default::default),
            chat: config.has(Module::Ai).then(Default::default),
            copilot: config.has(Module::Ai).then(Default::default),
            pdf: config.has(Module::Pdf).then(Default::default),
            recovery: None,
            config,
            strings,
            watch: watch.ok(),
            buffers: vec![DocumentBuffer::new(None, BufferKind::Document, "")],
            active: 0,
            standard: StandardKeyHandler::default(),
            completion: None,
            analyzer: Default::default(),
            live: Default::default(),
            find: None,
            last_find: String::new(),
            closed: vec![],
            vim: VimKeyHandler::default(),
            snippets: snippets.unwrap_or_else(|_| Snippets::shipped()),
            image_conflict: None,
            disk_conflict: None,
            unsaved: None,
            figure: None,
            tabstops: None,
            notices,
            build_status: None,
            hidden: vec![],
            queued_compile: None,
            queued_since: None,
            typst: None,
            build: None,
            missing_packages: None,
            may_download: false,
            revision: None,
            jumps: Default::default(),
            sync_index: None,
            index_loading: None,
            sync_highlight: None,
            focus_editor: home.is_none(),
            home,
            first_launch,
            menu_tip_until: None,
            about_logo: ui::help_modals::load_logo(ctx),
            help_banner_expanded: false,
            bindings,
            split_drag: None,
            pdf_bounds: Rect::NOTHING,
            resize_cache: Default::default(),
            layout_time: Default::default(),
            resize_until: None,
            last_viewport: egui::Vec2::ZERO,
            live_strip: Default::default(),
            fast_preview: Default::default(),
            page: Default::default(),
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
            extraction: None,
            conversion: None,
            drawing: None,
            naming: None,
            suggesting: None,
            reviewing: None,
            told: Default::default(),
            versions: None,
            diffs: Default::default(),
            tree: Default::default(),
            finder: None,
            themes: None,
            tools: Default::default(),
            session_chat: Default::default(),
            server_starting: false,
            rows: None,
            spelling: Default::default(),
            compiler_tab: false,
            build_log: String::new(),
            build_summary: String::new(),
            compiler_issues: vec![],
            issues: vec![],
            issues_revision: Default::default(),
            first_compiler_issue: 0,
            autosave: None,
            saving: vec![],
            focus_away: false,
            show_pdf: false,
            viewer: Default::default(),
            pdf_window: Default::default(),
            restore_pdf_focus: false,
            font,
            ui_font,
            next_fonts: None,
            letters_filled: 0.,
            settings: None,
            settings_models: Default::default(),
            invite_visible: false,
            collaboration: crate::ui::collaboration::Collaboration::startup(),
            settings_tab: Default::default(),
            recipe_watch: recipe_watch.ok(),
            secondary_resize: None,
            resize_commit: None,
            menu_hover: false,
            menu_open: false,
            menu_expanded: false,
            menu_below: false,
            pending: None,
            permit_close: false,
            after_merge: None,
            switch_prompt: None,
            desktop: Default::default(),
            after_sync: None,
            sync_after_copy: None,
            deferred_saves: vec![],
            quit_notice: None,
            discard_on_stop: false,
            recovered_project: None,
            last_field: None,
            selection_drag: None,
            drag_unit: None,
            clicks: (f64::NEG_INFINITY, Pos2::ZERO, 0),
            reveal_cursor: false,
            scroll_rows: 0,
            native_gesture: None,
            suppress_pointer_release: false,
            cheatsheet: Action::KeyRef,
        }
    }

    fn active(&self) -> &DocumentBuffer {
        &self.buffers[self.active]
    }

    // The document is itself a TextEdit with a keyboard of its own. All the others own
    // what is typed in them, including the fields egui creates.
    fn field_focused(&self, ctx: &Context) -> bool {
        !ctx.memory(|m| m.has_focus(self.editor_id())) && ctx.text_edit_focused()
    }

    fn editor_id(&self) -> Id {
        Id::new(("editor", self.active().kind as u8))
    }

    fn report(&mut self, template: &str, error: &str) {
        self.notices = Some(message(template, "error", error));
    }
}

impl eframe::App for Texterm {
    fn on_exit(&mut self) {
        self.save_desktop();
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
        self.pdf_window = Default::default();
        self.revision = None;
        crate::compiler::build_state::shutdown();
        self.history.finish(self.config.history_max_unpinned);
        if let Some(recovery) = &self.recovery {
            recovery.clean_exit();
        }
    }

    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        let active = self.settings.as_ref().unwrap_or(&self.config);
        if active.transparent_surface() {
            [0.0, 0.0, 0.0, 0.0]
        } else {
            ui::styles::backdrop::pane_base(active)
                .to_opaque()
                .to_normalized_gamma_f32()
        }
    }

    fn raw_input_hook(&mut self, ctx: &Context, input: &mut egui::RawInput) {
        input.events.extend(crate::keys::held());
        self.drop_shortcut_letters(&mut input.events);
        if self.pdf_window.input(ctx, input) {
            return;
        }
        #[cfg(windows)]
        window_input(ctx, &self.config);
        let seen = self.seen_config();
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
                if *pressed && modifiers.alt && self.config.alt_mouse_window {
                    self.resize_commit = None;
                    self.resize_until = None;
                    self.secondary_resize = Some(ResizeDrag {
                        geometry: WindowResize {
                            viewport: egui::ViewportId::ROOT,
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
            gesture = if self.window_drag(*pos, *modifiers) {
                Some(ViewportCommand::StartDrag)
            } else if let Some((direction, _)) = resize_zone(rect, *pos) {
                Some(ViewportCommand::BeginResize(direction))
            } else {
                let hit = ui::window_controls::hit(rect, *pos, &seen);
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

    /// All that runs while the window is minimized.
    fn logic(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        if ctx.input(|i| i.viewport().visible()) == Some(false) {
            self.hear_session(ctx);
        }
    }

    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.bring_pdf(&ctx);
        self.frame(ui, &ctx);
        self.leave_pdf(&ctx);
        self.letters_filled = window::letters_filled(&ctx);
    }
}

impl Texterm {
    fn frame(&mut self, ui: &mut Ui, ctx: &Context) {
        let ctx = ctx.clone();
        crate::modules::publish(self.config.modules);
        let c = &self.config;
        crate::network::publish(c.offline, c.offline_blocks_session);
        crate::privacy::publish(c.hide_user);
        self.window_requests(&ctx);
        if self.follow_window_resize(ui, &ctx) || self.follow_divider(ui, &ctx) {
            // The kept picture is only of the panels: what is over them is drawn, or it
            // would vanish and come back.
            self.home_page(&ctx);
            self.dialogs(&ctx);
            return;
        }
        self.poll_files(&ctx);
        let start = std::time::Instant::now();
        self.check_build(&ctx);
        crate::theme::set_system_light(ctx.system_theme() == Some(egui::Theme::Light));
        crate::ui::styles::apply(
            &ctx,
            self.settings.as_ref().unwrap_or(&self.config),
            self.ui_font.clone(),
        );
        // The background of a menu is opaque from the first frame in which it appears.
        let animation_time = ctx.global_style().animation_time;
        ctx.global_style_mut(|style| style.animation_time = 0.);
        ui::widgets::sync_style(&ctx, &self.config);
        *ui.style_mut() = (*ctx.global_style()).clone();
        self.poll_services(&ctx);
        // The editor takes Escape for itself, so the menus are closed before.
        if self.menu_expanded || egui::Popup::is_any_open(&ctx) {
            let is_escape = ctx.input_mut(|i| i.consume_key(Default::default(), Key::Escape));
            if is_escape {
                egui::Popup::close_all(&ctx);
                self.menu_expanded = false;
            }
        }
        self.handle_input(&ctx);
        self.track_edits(&ctx);
        self.analyze(&ctx);
        ui.visuals_mut().override_text_color = Some(crate::theme::palette(&self.config).fg);
        ui.visuals_mut().selection.bg_fill = crate::theme::palette(&self.config).selection;
        self.log_backdrop(ui);
        let show_menu = self.menu_visible(&ctx);
        self.workspace(ui, &ctx, show_menu);
        self.track_desktop(&ctx);
        self.menu_hint(&ctx, show_menu);
        self.watch_suggestions(&ctx);
        self.suggestion_notice(&ctx);
        self.chrome(ui);
        self.capture_resize(ui, &ctx);
        self.layout_time = start.elapsed();
        if !self.can_save_version() {
            self.version_label = None;
            self.versions = None;
        }
        self.poll_session(&ctx);
        self.home_page(&ctx);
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
        crate::keys::TREE_FOCUSED
            .set(self.config.show_project_tree && ctx.memory(|m| m.has_focus(Tree::focus_id())));
        self.poll_compile(&ctx, std::time::Instant::now());
    }
}

impl Texterm {
    /// Receives what other programs changed on the disk.
    fn poll_files(&mut self, ctx: &Context) {
        self.reload(ctx);
        let revision = self.project.revision;
        match self.project.poll(ctx) {
            Ok(changed) if !changed.is_empty() => {
                self.live.rescan();
                self.reload_sources(&changed);
            }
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
    }

    /// Receives what Git, the AI and the comments finished.
    fn poll_services(&mut self, ctx: &Context) {
        if !self.config.show_project_tree {
            self.tree.edit = None;
        }
        if let Err(err) = self.snippets.poll() {
            self.notices = Some(message(&self.strings.open_error, "error", &err.to_string()));
        }
        let main = self.build_path();
        if let Some(git) = &mut self.git {
            git.poll(
                ctx,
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
        self.poll_names();
        self.poll_session_sync();
        if self.sync_after_copy.is_none()
            && self.git.as_ref().is_some_and(|git| git.synced)
            && let Some(action) = self.after_sync.take()
        {
            self.info = None;
            self.finish(action, ctx);
        }
        if let Some(chat) = &mut self.chat {
            chat.poll(&self.strings);
        }
        self.poll_diffs(ctx);
        if let Some(file) = self.collaboration.review_guard(ctx, &self.config)
            && let Some(index) = self
                .buffers
                .iter()
                .position(|b| b.shared_id() == Some(&file))
            && index != self.active
        {
            self.switch(index);
        }
    }

    /// Looks for problems and suggestions after an edit.
    fn analyze(&mut self, ctx: &Context) {
        // Turned off, what was read before does not go either.
        let brief = self.sends_brief().then_some(&self.tools.brief);
        if !self.inline_ready(ctx) {
            if let Some(copilot) = &mut self.copilot {
                copilot.dismiss();
            }
        } else if let Some(copilot) = &mut self.copilot
            && let Some(trouble) = copilot.update(
                ctx,
                &self.config,
                &self.strings,
                &self.buffers[self.active],
                brief,
            )
        {
            if trouble.is_asked {
                self.notices = Some(trouble.text);
            } else {
                self.build_status = Some(trouble.text);
            }
        }
        if self.config.has(Module::Linter) {
            self.analyzer
                .update(ctx, &self.buffers[self.active], &self.strings);
        }
        self.spelling
            .update(ctx, &self.config, &self.buffers[self.active]);
        if self.config.has(Module::Linter) {
            self.live.update(
                ctx,
                self.build_path().as_deref(),
                self.project.project_root.as_deref(),
                &self.buffers,
                self.active,
                &self.strings,
            );
        }
        self.follow_project(ctx);
        self.poll_conversion();
        self.follow_drawing();
        self.collect_issues();
    }

    fn log_backdrop(&mut self, ui: &Ui) {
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
    }
}
