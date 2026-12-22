mod bars;
mod build;
mod dialogs;
mod diffs;
mod documents;
mod editor_view;
mod input;
mod jumps;
mod pdf_view;
mod project_actions;
mod session;
mod settings;
#[cfg(test)]
mod tests;
mod window;
#[cfg(windows)]
mod windows;

use crate::snippets::store::SnippetStore as Snippets;
use crate::{
    compiler::runner,
    editor::linter::Diagnostic,
    keybinds::{self, Bindings},
    project::{Operation, Project},
    ui::{
        self,
        project_tree::{Request, Tree},
        split::{Divider, Drag, Pane},
    },
};
use crate::{keybinds::PdfAction, pdf_viewer::PdfView};
use bars::set_status_visibility;
use documents::ensure_file;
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
    revision: Option<crate::compiler::build_state::Revision>,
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
    copilot: Option<crate::integrations::copilot::Copilot>,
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
    theme_watch: Option<FileWatch>,
    key_watch: Option<FileWatch>,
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
    issues_revision: (u64, u64),
    /// Where the compiler part of `issues` begins.
    first_compiler_issue: usize,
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
    collaboration: crate::ui::collaboration::Collaboration,
    settings_tab: usize,
    recipe_watch: Option<FileWatch>,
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
        let recipe_watch = FileWatch::file(&config::recipes_path(), ctx.clone());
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
        let (font, ui_font) = crate::ui::fonts::load(ctx, &config);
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
            issues_revision: Default::default(),
            first_compiler_issue: 0,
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
            collaboration: crate::ui::collaboration::Collaboration::startup(),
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

    fn report(&mut self, template: &str, error: &str) {
        self.notices = Some(message(template, "error", error));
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
        crate::compiler::build_state::shutdown();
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
        self.check_build();
        crate::ui::styles::apply(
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
        self.live.update(
            &ctx,
            self.build_path().as_deref(),
            self.project.project_root.as_deref(),
            &self.buffers,
            self.active,
            &self.strings,
        );
        self.collect_issues();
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
            self.revision = crate::compiler::build_state::Revision::open(&main);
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
