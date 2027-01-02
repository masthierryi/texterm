//! The keys and what each action does.
//!
//! The idea: the order in which one asks whose key it is: the open window, the field in
//! focus, the completion list, the snippet, Vim and finally the editor. `action` is the
//! only place where an `Action` happens, whether it comes from the keyboard, the menu or
//! the palette. In: events of egui. Out: the state changed.
use super::*;
use crate::{
    config::PageView,
    panels::{Hide, Panel},
};
use std::ops::ControlFlow::{self, Break, Continue};

impl Texterm {
    pub(super) fn cancel_figure(&mut self) {
        self.image_conflict = None;
        if let Some(f) = self.figure.take() {
            f.cancel(&mut self.buffers[self.active]);
        }
    }

    pub(super) fn finish_image(&mut self, rename: Option<&str>, overwrite: bool) {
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

    pub(super) fn figure_event(&mut self, event: &Event, ctx: &Context) -> bool {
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

    pub(super) fn action(&mut self, action: Action, ctx: &Context) {
        if !action.is_awake(self.config.modules) {
            self.notices = Some(self.strings.module_disabled.clone());
            return;
        }
        if !action.fits(self.format()) {
            self.build_status = Some(action.misfit(self.format()));
            return;
        }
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
                        | Action::DuplicateLine
                        | Action::DeleteLine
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
        // Who asks for a panel that F1 to F4 hid wants to see it, not to close it.
        let panel = match action {
            Action::Tree => Some((Panel::Tree, self.config.show_project_tree)),
            Action::Outline => Some((Panel::Outline, self.config.show_outline)),
            Action::Ai => Some((Panel::Chat, self.chat.as_ref().is_some_and(|c| c.open))),
            Action::Problems => Some((Panel::Problems, self.config.show_problems_panel)),
            Action::TogglePdf => Some((Panel::Pdf, self.show_pdf)),
            Action::LiveStrip => Some((Panel::Strip, self.config.live_preview_strip)),
            Action::Status(None) => Some((Panel::Status, self.config.show_status_bar)),
            Action::ToggleTabs => Some((Panel::Tabs, self.config.enable_editor_tabs)),
            _ => None,
        };
        if let Some((panel, is_open)) = panel
            && self.reveal(panel)
            && is_open
        {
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
                | Action::DuplicateLine
                | Action::DeleteLine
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
            Action::Open => {
                if let Some(path) = crate::desktop::file_dialog().and_then(|dialog| {
                    dialog
                        .set_title(&self.strings.open)
                        .add_filter(
                            &self.strings.document_file_type,
                            &["tex", "typ", "md", "markdown", "bib", "sty", "cls"],
                        )
                        .add_filter(tr("All files"), &["*"])
                        .pick_file()
                }) {
                    self.open_project_file(path);
                }
            }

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
                    self.pdf = self.config.has(Module::Pdf).then(PdfView::default);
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
            Action::Dictionary => {
                self.help_banner_expanded = false;
                self.open_auxiliary(BufferKind::Dictionary);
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
            Action::MenuMode(value) => ui::styles::set_menu_mode(&mut config, value),
            Action::Folder => {
                self.request(Pending::Folder, ctx);
                return;
            }
            Action::Quick | Action::GoToLine | Action::Palette => {
                let mut finder = ui::finder::Finder::open(
                    ctx,
                    &self.config,
                    &self.strings,
                    &self.bindings,
                    &self.project,
                    &self.buffers,
                    self.active,
                );
                match action {
                    Action::GoToLine => finder.filter(":"),
                    Action::Palette => finder.filter(">"),
                    _ => {}
                }
                self.finder = Some(finder);
            }
            Action::NewProject => {
                self.home = Some(ui::home::Home::new(ui::home::Page::New));
                return;
            }
            Action::Tool(tool) => {
                self.open_tool(tool, ctx);
                return;
            }
            Action::Tree => config.show_project_tree = !config.show_project_tree,
            Action::Outline => config.show_outline = !config.show_outline,
            Action::Extract => return self.ask_extraction(),
            Action::Suggest => return self.suggest(),
            Action::Suggestions => return self.open_suggestions(),
            Action::DrawOutside => return self.draw_outside(ctx),
            Action::ImportDocument => return self.import_document(ctx),
            Action::ExportDocument => return self.export_document(ctx),
            Action::CompileOnSave => config.auto_compile_on_save = !config.auto_compile_on_save,
            Action::AutoSave => config.auto_save = !config.auto_save,
            Action::SaveAs => {
                self.save_as(self.active, true);
            }
            Action::ToggleRelative => config.relative_line_numbers = !config.relative_line_numbers,
            Action::PdfWindow => {
                config.pdf_window = !config.pdf_window;
                self.show_pdf |= config.pdf_window && self.config.has(Module::Pdf);
            }
            Action::ChooseTheme => {
                egui::Popup::close_all(ctx);
                // A new file in the themes folder is found here.
                let _ = crate::theme::reload();
                self.themes = Some(ui::themes::Selector::open(&config));
                return;
            }
            Action::ToggleLight => crate::theme::toggle_light(&mut config),
            Action::LiveStrip => config.live_preview_strip = !config.live_preview_strip,
            Action::Sheet(view) => {
                // Again, the same choice goes back to common text.
                let is_on = config.inline_preview && config.page_view == view;
                config.page_view = if is_on { PageView::Off } else { view };
                config.inline_preview = true;
                config.fast_render_enabled = true;
            }
            Action::Problems => {
                config.show_problems_panel = !config.show_problems_panel;
                if config.show_problems_panel {
                    self.compiler_tab = false;
                }
            }
            Action::Wrap => config.word_wrap = !config.word_wrap,
            Action::SpellCheck => config.spell_check = !config.spell_check,
            Action::GrammarCheck => config.grammar_check = !config.grammar_check,
            Action::Hide(key) => {
                // A single panel: the key does the same as its shortcut.
                let hide = config.hide_keys[usize::from(key) & 3];
                match hide {
                    Hide::Panel(Panel::Tree) => return self.action(Action::Tree, ctx),
                    Hide::Panel(Panel::Outline) => return self.action(Action::Outline, ctx),
                    Hide::Panel(Panel::Chat) => return self.action(Action::Ai, ctx),
                    Hide::Panel(Panel::Problems) => return self.action(Action::Problems, ctx),
                    Hide::Panel(Panel::Pdf) => return self.action(Action::TogglePdf, ctx),
                    Hide::Panel(Panel::Strip) => return self.action(Action::LiveStrip, ctx),
                    _ => self.toggle_hidden(hide),
                }
            }
            Action::Undo => self.buffers[self.active].undo(),
            Action::Redo => self.buffers[self.active].redo(),
            Action::Comment => self.buffers[self.active].comment(),
            Action::MoveUp | Action::MoveDown => {
                self.buffers[self.active].move_lines(action == Action::MoveDown)
            }
            Action::DuplicateLine => self.buffers[self.active].duplicate_lines(),
            Action::DeleteLine => self.buffers[self.active].delete_lines(),
            Action::Find => {
                self.find = Some(ui::Find::open(&self.buffers[self.active]));
                self.completion = None;
            }
            Action::Replace => {
                self.find = Some(ui::Find::open(&self.buffers[self.active]).replacing());
                self.completion = None;
            }
            Action::FindNext(back) => {
                let buffer = &mut self.buffers[self.active];
                let mut again = ui::Find::again(&self.last_find);
                let exact = ui::matching::Exact::of(&self.config);
                let find = self.find.as_mut().unwrap_or(&mut again);
                if !find.step(buffer, back, exact) {
                    self.find = Some(ui::Find::open(buffer));
                }
            }
            Action::SelectLine => self.buffers[self.active].select_line(),
            Action::Indent(remove) => {
                self.buffers[self.active].indent_lines(config.indent_width, remove)
            }
            Action::Complete => {
                self.focus_editor = true;
                self.read_names(ctx);
                let buffer = &self.buffers[self.active];
                self.completion =
                    crate::editor::autocomplete::Completion::detect(buffer, &self.tools.names);
            }
            Action::Zoom(step) => {
                config.editor_font_size = match step {
                    0 => Config::default().editor_font_size,
                    step => (config.editor_font_size + f32::from(step)).clamp(8., 36.),
                };
            }
            Action::JumpToPdf => {
                let buffer = &self.buffers[self.active];
                if let Some(path) = buffer.path.clone() {
                    self.sync_forward(path, buffer.cursor);
                }
                return;
            }
            Action::NextProblem(back) => {
                self.next_problem(back, ctx);
                return;
            }
            Action::TempFile => {
                self.desktop.temporary = Some(Default::default());
                return;
            }
            Action::New => {
                self.save_before_switch();
                let empty = DocumentBuffer::new(None, BufferKind::Document, "");
                self.buffers.insert(0, empty);
                self.switch(0);
                return;
            }
            Action::ReopenClosed => {
                while let Some(path) = self.closed.pop() {
                    if path.is_file() {
                        self.open_project_file(path);
                        break;
                    }
                }
                return;
            }
            Action::ToggleFold => self.buffers[self.active].toggle_fold(),
            Action::FoldAll => self.buffers[self.active].fold_all(),
            Action::UnfoldAll => self.buffers[self.active].collapsed.clear(),
            Action::PasteImage => {
                let root = crate::editor::clipboard_image::image_root(self.active(), &self.project);
                if let (BufferKind::Document, Some(root)) = (&self.active().kind, root) {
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
            Action::ToggleMenu if ui::styles::is_menu_fixed(&config) => return,
            Action::ToggleMenu => {
                let mode = if ui::styles::menu_mode(&config) == "always" {
                    "hidden"
                } else {
                    "always"
                };
                ui::styles::set_menu_mode(&mut config, mode);
            }
            Action::CloseBuffer => self.request(Pending::CloseBuffer, ctx),
            Action::SaveAndClose => {
                if !self.active().dirty || self.save(self.active) {
                    self.finish(Pending::CloseBuffer, ctx);
                }
                return;
            }
            Action::CycleBuffer(back) => {
                let n = self.buffers.len();
                let index = if back {
                    (self.active + n - 1) % n
                } else {
                    (self.active + 1) % n
                };
                if self.buffers[index].kind == BufferKind::Document {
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
                config.show_status_bar = value.unwrap_or(!config.show_status_bar);
            }
            Action::ForceQuit => self.finish(Pending::Quit, ctx),
            Action::Quit => self.request(Pending::Quit, ctx),
            Action::LineNumbers => config.line_numbers = !config.line_numbers,
            Action::SetNumbers(enabled) => config.line_numbers = enabled,
            Action::ToggleVim => {
                return self.action(Action::SetVim(config.editor_mode != "vim"), ctx);
            }
            Action::SetVim(enabled) => {
                config.editor_mode = if enabled { "vim" } else { "standard" }.into()
            }
            Action::GettingStarted => {
                self.home = Some(ui::home::Home::new(ui::home::Page::Start));
                ctx.request_repaint();
            }
            _ => {}
        }
        if config != self.config {
            self.persist(config, ctx);
        }
    }

    /// Closes the search bar; Ctrl+F3 still searches the same.
    pub(super) fn close_find(&mut self) {
        if let Some(find) = self.find.take() {
            self.last_find = find.query().to_owned();
        }
    }

    /// The next problem, in the order of the list, from the cursor on.
    fn next_problem(&mut self, back: bool, ctx: &Context) {
        let main = self.build_path();
        let buffer = self.active();
        let here = (buffer.line() + 1, buffer.column() + 1);
        let place = |d: &Diagnostic| (d.line, d.column);
        let is_here = |d: &&Diagnostic| {
            d.target(main.as_deref())
                .is_none_or(|path| Some(&path) == buffer.path.as_ref())
        };
        let own = self.issues.iter().filter(is_here);
        let next = if back {
            own.clone()
                .filter(|d| place(d) < here)
                .max_by_key(|d| place(d))
        } else {
            own.clone()
                .filter(|d| place(d) > here)
                .min_by_key(|d| place(d))
        };
        // Without another in this file, goes to the one of another, or goes around.
        let other = self.issues.iter().find(|d| !is_here(d));
        let around = if back {
            own.max_by_key(|d| place(d))
        } else {
            own.min_by_key(|d| place(d))
        };
        match next.or(other).or(around).cloned() {
            Some(problem) => self.go_to_problem(&problem, ctx),
            None => self.build_status = Some(tr("No problems").into()),
        }
    }

    pub(super) fn inline_ready(&self, ctx: &Context) -> bool {
        self.diffs.active.is_none()
            && self.config.has(Module::Ai)
            && self.config.has(Module::Ai)
            && self.config.ghost_text_enabled
            && self.active().kind == BufferKind::Document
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

    /// A field in focus only lets through the shortcut that closes its own panel.
    pub(super) fn global_toggles(&mut self, ctx: &Context, field: bool) -> bool {
        let prompt = self
            .chat
            .as_ref()
            .is_some_and(|chat| chat.prompt_focused(ctx));
        let settings = self.settings.is_some();
        // A window just opened makes egui repeat the frame with the same events; acting
        // again there would close what the first time opened.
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
                        // F1 to F4 write nothing: they are valid in any field.
                        Some(Action::Hide(_)) => !settings,
                        _ => false,
                    };
                    if !close {
                        return true;
                    }
                }
                match action {
                    // The settings edit a draft: the keys wait for them to close.
                    Some(Action::ToggleTabs | Action::Hide(_)) if settings => true,
                    Some(
                        action @ (Action::Ai
                        | Action::Git
                        | Action::Cheatsheets
                        | Action::Hide(_)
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

    /// Whether an action opened something that takes the keyboard.
    fn dialog_opened(&self) -> bool {
        self.desktop.temporary.is_some()
            || self.version_label.is_some()
            || self.versions.is_some()
            || self.settings.is_some()
            || self.info.is_some()
            || self.finder.is_some()
            || self.themes.is_some()
            || self.tools.panel.is_some()
            || self.pending.is_some()
            || self.notices.is_some()
    }

    /// The system sends Alt+T as a key and also as the text "t", which would be written
    /// in the window the shortcut opens. On macOS the Option key really writes (`ã`,
    /// `†`), and there only the shortcuts lose the text.
    pub(super) fn drop_shortcut_letters(&self, events: &mut Vec<Event>) {
        let mut is_shortcut = false;
        events.retain(|event| {
            let is_letter = is_shortcut && matches!(event, Event::Text(_));
            is_shortcut = matches!(event, Event::Key { pressed: true, modifiers, .. }
                if modifiers.alt && !modifiers.ctrl
                    && (!cfg!(target_os = "macos") || self.shortcut(event).is_some()));
            !is_letter
        });
    }

    pub(super) fn window_drag(&self, pos: egui::Pos2, m: egui::Modifiers) -> bool {
        self.config.alt_mouse_window
            && m.alt
            && !m.ctrl
            && (self.config.editor_mode == "vim" || !self.editor_rect.contains(pos))
    }

    /// The command tied to a key. Undo and redo also answer while it is held.
    fn shortcut(&self, event: &Event) -> Option<Action> {
        let vim = self.config.editor_mode == "vim" && self.vim.mode != VimMode::Insert;
        self.bindings
            .mode_shortcut(event, vim, self.is_fast())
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
                        .mode_shortcut(&initial, vim, self.is_fast())
                        .filter(|a| matches!(a, Action::Undo | Action::Redo))
                } else {
                    None
                }
            })
    }

    fn cheatsheet_keys(&mut self, action: Action, ctx: &Context) {
        let next = ctx.input(|i| {
            i.events
                .iter()
                .find_map(|event| match self.bindings.shortcut(event, false) {
                    Some(
                        target @ (Action::SnippetRef
                        | Action::KeyRef
                        | Action::PdfRef
                        | Action::Tool(crate::editor::keymap::Tool::Helper)),
                    ) => Some(target),
                    // The key of the shortcut sheets closes any of them that is open.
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
                if next == Action::Tool(crate::editor::keymap::Tool::Helper) {
                    ui::tools::helper::focus(ctx);
                } else {
                    ui::help_modals::focus_search(ctx);
                }
            }
            self.focus_editor = self.info.is_none() && !self.restore_pdf_focus;
            if self.info.is_none() {
                ui::help_modals::forget_search(ctx);
            }
            ctx.request_repaint();
        }
    }

    fn comparison_keys(&mut self, ctx: &Context) {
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
    }

    /// Decides whose keyboard it is in this frame. True when it belongs neither to the
    /// editor nor to the PDF.
    fn keyboard_is_taken(&mut self, ctx: &Context) -> bool {
        if self.collaboration.confirming_review()
            || self.chat.as_ref().is_some_and(|p| p.confirming_clear())
        {
            return true;
        }
        // Escape may release the focus in the begin_pass of egui, before it is treated.
        if ctx.input(|i| i.key_pressed(Key::Escape))
            && self.last_field.is_some_and(|id| {
                ctx.memory(|m| m.focused().is_none() && m.had_focus_last_frame(id))
            })
        {
            if self.find.is_some() && ui::Find::had_focus(ctx) {
                self.close_find();
                self.focus_editor = true;
            }
            return true;
        }
        // The search field of the sheets lets through the keys that change and close the
        // sheets.
        let is_in_sheet = matches!(
            self.info,
            Some(Action::SnippetRef | Action::KeyRef | Action::PdfRef)
        );
        if self.field_focused(ctx) && !is_in_sheet {
            // egui locks the arrows one frame after receiving the focus. Cancels the
            // focus movement also on that first key.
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
            return true;
        }
        if self.diffs.discard.is_some()
            || self.disk_conflict.is_some()
            || self.collaboration.dialog.is_some()
        {
            return true;
        }
        if self.desktop.temporary.is_some()
            || self.switch_prompt.is_some()
            || self.version_label.is_some()
            || self.versions.is_some()
        {
            return true;
        }
        if self.diffs.active.is_none() {
            self.buffers[self.active].configure_folds(&self.config);
        }
        if self.image_conflict.is_some() || self.recovery.as_ref().is_some_and(|r| r.pending()) {
            return true;
        }
        if self.info.is_none() && std::mem::take(&mut self.restore_pdf_focus) && self.show_pdf {
            ctx.memory_mut(|m| m.request_focus(PdfView::id()));
            self.focus_editor = false;
        }
        if self.pending.is_none() && self.global_toggles(ctx, false) {
            // A window that closes gives the focus back in the next frame.
            return true;
        }
        if let Some(
            action @ (Action::SnippetRef
            | Action::KeyRef
            | Action::PdfRef
            | Action::Tool(crate::editor::keymap::Tool::Helper)),
        ) = self.info
        {
            self.cheatsheet_keys(action, ctx);
            return true;
        }
        if self.settings.is_some()
            || self.info.is_some()
            || self.finder.is_some()
            || self.themes.is_some()
            || self.tools.panel.is_some()
            || self.tree.edit.is_some()
            || self.tree.overwrite.is_some()
        {
            return true;
        }
        if self.diffs.active.is_some() || self.collaboration.merging() {
            self.comparison_keys(ctx);
            return true;
        }
        let id = self.editor_id();
        if (self.focus_editor
            || ctx.memory(|m| m.focused().is_none()) && !self.menu_open && self.find.is_none())
            && self.pending.is_none()
            && !self.home.is_some()
            && self.notices.is_none()
        {
            ctx.memory_mut(|memory| memory.request_focus(id));
            self.focus_editor = false;
        }
        if self.pending.is_some() || self.home.is_some() || self.notices.is_some() {
            return true;
        }
        if self.menu_open {
            return true;
        }
        false
    }

    pub(super) fn handle_input(&mut self, ctx: &Context) {
        crate::keys::VIM_KEYS.set(false);
        if self.keyboard_is_taken(ctx) {
            return;
        }
        let id = self.editor_id();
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
            // Tab belongs to indentation, completion and the snippet stops.
            ctx.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
        }
        self.vim.page_rows =
            (self.editor_rect.height() / self.layout_cache.base_height().max(1.)) as usize;
        let pdf_focused = self.show_pdf && PdfView::focused(ctx);
        let mut consumed = vec![false; events.len()];
        for (index, event) in events.iter().enumerate() {
            let flow = self.handle_event(event, ctx, focused, pdf_focused);
            let (Continue(used) | Break(used)) = flow;
            consumed[index] = used;
            if flow.is_break() {
                break;
            }
        }
        crate::keys::VIM_KEYS.set(
            focused
                && self.config.editor_mode == "vim"
                && matches!(self.vim.mode, VimMode::Normal | VimMode::Visual),
        );
        ctx.input_mut(|input| {
            let mut index = 0;
            input.events.retain(|_| {
                let keep = !consumed.get(index).copied().unwrap_or(false);
                index += 1;
                keep
            });
        });
    }

    /// Treats an event and says whether it was used. `Break` leaves the next ones to the
    /// window this one opened.
    fn handle_event(
        &mut self,
        event: &Event,
        ctx: &Context,
        focused: bool,
        pdf_focused: bool,
    ) -> ControlFlow<bool, bool> {
        let mut consumed = false;
        // The text selected in the log or in a message is copied by egui itself. Typing
        // again forgets that selection.
        let labels = ctx.plugin::<egui::text_selection::LabelSelectionState>();
        let mut labels = labels.lock();
        if labels.has_selection() {
            match event {
                Event::Copy => return Continue(false),
                Event::Key { pressed: true, .. } | Event::Text(_) if focused => {
                    labels.clear_selection();
                }
                _ => {}
            }
        }
        drop(labels);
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
            consumed = true;
            ctx.request_repaint();
            return Continue(consumed);
        }
        let vim = self.config.editor_mode == "vim";
        // With the suggestion menu open, Ctrl+N and Ctrl+P walk in it.
        let is_menu_key = self.completion.is_some()
            && matches!(event, Event::Key { key: Key::N | Key::P, modifiers, .. }
                if modifiers.ctrl && !modifiers.shift && !modifiers.alt);
        let shortcut = self.shortcut(event).filter(|_| !is_menu_key);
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
            return Continue(true);
        }
        if focused
            && let Event::Key {
                key: key @ (Key::Tab | Key::ArrowRight),
                pressed: true,
                modifiers,
                ..
            } = event
            && let Some(copilot) = &mut self.copilot
            && copilot.is_showing(&self.buffers[self.active])
        {
            // As in other editors: Tab accepts everything; Ctrl+Right, one word.
            let buffer = &mut self.buffers[self.active];
            let is_used = match key {
                Key::Tab => modifiers.is_none() && copilot.accept(buffer),
                _ => modifiers.command_only() && copilot.accept_word(buffer),
            };
            if is_used {
                self.reveal_cursor = true;
                return Continue(true);
            }
        }
        // Anything else typed ends it. Leaving the place only hides it.
        let ends = match event {
            Event::Text(text) => !self.copilot.as_ref().is_some_and(|c| c.expects(text)),
            Event::Key { key, pressed, .. } => *key == Key::Escape && *pressed,
            Event::PointerButton { pressed, .. } => *pressed,
            Event::Ime(_) | Event::Paste(_) | Event::Cut => true,
            _ => false,
        };
        if ends && let Some(copilot) = &mut self.copilot {
            copilot.dismiss();
        }
        if let Some(action) = shortcut
            && (!action.formatting() || focused && (!vim || self.vim.allows_formatting())
                // Commenting and indenting are also valid in the Normal mode of Vim.
                || focused && matches!(action, Action::Comment | Action::SmartIndent))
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
                        | Action::DuplicateLine
                        | Action::DeleteLine
                        | Action::SelectLine
                        | Action::Indent(_)
                        | Action::Complete
                        | Action::PasteImage
                ))
        {
            consumed = true;
            self.action(action, ctx);
            if self.dialog_opened() {
                return Break(consumed);
            }
            return Continue(consumed);
        }
        if let Some(pdf) = &mut self.pdf
            && let Some(pdf_action) = self.bindings.pdf_shortcut(
                event,
                pdf_focused,
                &mut pdf.sequence,
                ctx.input(|i| i.time),
            )
        {
            consumed = true;
            if pdf_action == PdfAction::Help {
                self.action(Action::PdfRef, ctx);
                return Break(consumed);
            }
            ctx.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
            self.pdf_action(pdf_action, ctx);
            return Continue(consumed);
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
            self.close_find();
            self.focus_editor = true;
            return Continue(true);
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
            consumed = self.figure_event(event, ctx);
            if self.image_conflict.is_some() {
                return Break(consumed);
            }
            return Continue(consumed);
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
            consumed = true;
            self.reveal_cursor = true;
            return Continue(consumed);
        }
        if self.completion.is_some()
            && let Event::PointerButton { pos, .. } = event
            && ctx.layer_id_at(*pos) == Some(crate::editor::autocomplete::Completion::layer())
        {
            ctx.memory_mut(|m| m.request_focus(self.editor_id()));
            return Continue(consumed);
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
            return Continue(consumed);
        }
        if !vim && let Some(outcome) = self.buffers[self.active].multiple_input(event) {
            if let Outcome::Copy(text) = outcome {
                ctx.copy_text(text);
            }
            self.completion = None;
            self.tabstops = None;
            self.reveal_cursor = true;
            return Continue(true);
        }
        if self.figure_event(event, ctx) {
            return Continue(true);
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
                return Continue(true);
            }
        }
        let inserting = !vim || self.vim.mode == VimMode::Insert;
        if inserting
            && (self.config.has(Module::Snippets) || self.tabstops.is_some())
            && self.active().kind == BufferKind::Document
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
            consumed = true;
            self.reveal_cursor = true;
            return Continue(consumed);
        }
        if self.move_on_screen(event) {
            return Continue(true);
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
                // The text of the system is treated here; the widget only takes care of
                // the selection with the pointer.
                consumed = matches!(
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
                consumed = true;
                self.reveal_cursor = true;
                if inserting
                    && self.config.has(Module::Autocomplete)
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
                    let buffer = &self.buffers[self.active];
                    let needs_names = crate::editor::autocomplete::Completion::wants_names(buffer);
                    self.completion =
                        crate::editor::autocomplete::Completion::detect(buffer, &self.tools.names);
                    if needs_names || self.completion.is_some() {
                        self.read_names(ctx);
                    }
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
                    let buffer = &self.buffers[self.active];
                    let is_next =
                        matches!(event, Event::Text(text) if copilot.follow(buffer, text));
                    if !is_next {
                        copilot.schedule(buffer, false);
                    }
                }
                match outcome {
                    Outcome::VisualRows(offset) => self.vim_rows(offset),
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
                if self.dialog_opened() {
                    return Break(consumed);
                }
            }
        }
        Continue(consumed)
    }

    pub(super) fn snippet_tab(&mut self) -> bool {
        let buffer = &mut self.buffers[self.active];
        if let Some(mut stops) = self.tabstops.take()
            && stops.advance(buffer)
        {
            if !stops.finished() {
                self.tabstops = Some(stops);
            }
            return true;
        }
        if !self.config.has(Module::Snippets) {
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

    pub(super) fn toolbar_action(&mut self, action: Action, ctx: &Context) {
        if action == Action::Compile
            && let Some(build) = &self.build
        {
            if !build.control.cancel() {
                return;
            }
            self.build_summary = build.steps.summary(build.started.elapsed().as_secs_f64());
            // Who receives protects the cleaning. A newer save still owns its deadline.
            self.build_status = Some(format!("■ {}", tr("cancel")));
            self.compiler_issues.clear();
            ctx.request_repaint();
            return;
        }
        self.action(action, ctx);
    }
}
