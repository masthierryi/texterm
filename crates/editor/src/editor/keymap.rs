//! The actions of the program and the keys that edit the text.
//!
//! The idea: everything that can be ordered is an `Action`, with a name, a module and the
//! formats it serves; menu, palette, button and shortcut are four ways of saying the same
//! one. The editing keys are the usual ones and stay here; the ones of Vim, in `vim`.
//!
//! In: keys. Out: the text changed, or the action to do.
use egui::{Event, ImeEvent, Key, Modifiers};
use std::ops::Range;

#[cfg(test)]
use super::buffer::BufferKind;
pub use super::vim::{VimKeyHandler, VimMode};
use super::{
    buffer::DocumentBuffer,
    syntax::{Style, escaped},
};
use crate::{
    config::{Config, PageView},
    format::Format,
    i18n::Strings,
    modules::{Module, Modules},
};

/// The windows of the Insert menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Symbols,
    Equation,
    Table,
    References,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Tool(Tool),
    Ai,
    Git,
    InlineTrigger,
    InlineAccept,
    SetMain,
    ClearMain,
    New,
    TempFile,
    ReopenClosed,
    Save,
    Open,
    Compile,
    TogglePdf,
    PdfWindow,
    ChooseTheme,
    ToggleLight,
    LiveStrip,
    /// The text as a page: in the place of the code or beside it.
    Sheet(PageView),
    TogglePreview,
    Snippets,
    Dictionary,
    Themes,
    Recipes,
    AlwaysOnTop,
    Keybinds,
    Settings,
    ToggleMenu,
    Bold,
    Italic,
    TextColor,
    Folder,
    SaveAs,
    SaveVersion,
    VersionHistory,
    CompileOnSave,
    AutoSave,
    Undo,
    Redo,
    PasteImage,
    Comment,
    Wrap,
    Tree,
    /// The titles of the document.
    Outline,
    /// The selection goes to a file of its own.
    Extract,
    DrawOutside,
    Suggest,
    Suggestions,
    ImportDocument,
    ExportDocument,
    Problems,
    SpellCheck,
    GrammarCheck,
    /// F1 to F4: hides what `config.hide_keys` says.
    Hide(u8),
    Guide,
    About,
    PdfRef,
    ToggleRender,
    KeyRef,
    /// How to write what one wants, by the intention.
    WritingHelper,
    DraftRun,
    CleanBuild,
    CleanAuxRebuild,
    SnippetRef,
    Quick,
    Palette,
    ToggleFold,
    FoldAll,
    UnfoldAll,
    Find,
    Replace,
    /// `true` goes backwards.
    FindNext(bool),
    NextProblem(bool),
    /// `true` removes the indentation.
    Indent(bool),
    SelectLine,
    Complete,
    /// 1 and -1 change the size of the text; 0 goes back to the factory one.
    Zoom(i8),
    JumpToPdf,
    ToggleVim,
    MoveUp,
    MoveDown,
    DuplicateLine,
    DeleteLine,
    GoToLine,
    ToggleRelative,
    MenuMode(&'static str),
    SmartIndent,
    CloseBuffer,
    /// `:wq`.
    SaveAndClose,
    BackToTex,
    CycleBuffer(bool),
    Status(Option<bool>),
    Relative(bool),
    ForceQuit,
    Quit,
    LineNumbers,
    SetNumbers(bool),
    SetVim(bool),
    GettingStarted,
    /// The page of templates of the first screen.
    NewProject,
    ToggleTabs,
    Cheatsheets,
}

/// Everything that makes sense to run by name.
pub const COMMANDS: &[Action] = &[
    Action::Compile,
    Action::DraftRun,
    Action::CleanBuild,
    Action::CleanAuxRebuild,
    Action::CompileOnSave,
    Action::SetMain,
    Action::ClearMain,
    Action::JumpToPdf,
    Action::NextProblem(false),
    Action::NextProblem(true),
    Action::New,
    Action::TempFile,
    Action::ReopenClosed,
    Action::Save,
    Action::SaveAs,
    Action::AutoSave,
    Action::SaveVersion,
    Action::VersionHistory,
    Action::Open,
    Action::Folder,
    Action::NewProject,
    Action::Tool(Tool::Symbols),
    Action::Tool(Tool::Equation),
    Action::Tool(Tool::Table),
    Action::Tool(Tool::References),
    Action::WritingHelper,
    Action::Find,
    Action::Replace,
    Action::FindNext(false),
    Action::FindNext(true),
    Action::GoToLine,
    Action::SelectLine,
    Action::Indent(false),
    Action::Indent(true),
    Action::Complete,
    Action::Zoom(1),
    Action::Zoom(-1),
    Action::Zoom(0),
    Action::ToggleVim,
    Action::DuplicateLine,
    Action::DeleteLine,
    Action::Undo,
    Action::Redo,
    Action::Comment,
    Action::SmartIndent,
    Action::PasteImage,
    Action::ToggleFold,
    Action::FoldAll,
    Action::UnfoldAll,
    Action::Tree,
    Action::Outline,
    Action::Extract,
    Action::DrawOutside,
    Action::Suggest,
    Action::Suggestions,
    Action::ImportDocument,
    Action::ExportDocument,
    Action::TogglePdf,
    Action::PdfWindow,
    Action::ChooseTheme,
    Action::ToggleLight,
    Action::Problems,
    Action::TogglePreview,
    Action::ToggleRender,
    Action::LiveStrip,
    Action::Sheet(PageView::Single),
    Action::Sheet(PageView::Beside),
    Action::Status(None),
    Action::Wrap,
    Action::LineNumbers,
    Action::ToggleRelative,
    Action::ToggleTabs,
    Action::ToggleMenu,
    Action::AlwaysOnTop,
    Action::Git,
    Action::Ai,
    Action::Settings,
    Action::Themes,
    Action::Recipes,
    Action::Snippets,
    Action::Dictionary,
    Action::SpellCheck,
    Action::GrammarCheck,
    Action::Hide(0),
    Action::Hide(1),
    Action::Hide(2),
    Action::Hide(3),
    Action::Keybinds,
    Action::KeyRef,
    Action::SnippetRef,
    Action::PdfRef,
    Action::Guide,
    Action::GettingStarted,
    Action::About,
    Action::Quit,
];

impl Action {
    /// The tabs of the quick reference, which share one window.
    pub fn is_cheatsheet(self) -> bool {
        matches!(
            self,
            Self::SnippetRef | Self::KeyRef | Self::PdfRef | Self::WritingHelper
        )
    }

    pub fn label(self, strings: &Strings) -> &str {
        match self {
            Self::Tool(Tool::Symbols) => "Symbols...",
            Self::Tool(Tool::Equation) => "Equation...",
            Self::Tool(Tool::Table) => "Table...",
            Self::Tool(Tool::References) => "Reference...",
            Self::WritingHelper => "Writing helper...",
            Self::NewProject => "New project...",
            Self::Ai => &strings.ai_assistant,
            Self::Git => &strings.git_title,
            Self::InlineTrigger => &strings.ai_trigger,
            Self::InlineAccept => &strings.ai_accept,
            Self::SetMain => &strings.set_main,
            Self::ClearMain => &strings.clear_main,
            Self::New => "New document",
            Self::TempFile => "Create temp file",
            Self::ReopenClosed => "Reopen the closed tab",
            Self::Palette => "Command palette",
            Self::Replace => "Replace...",
            Self::FindNext(false) => "Find next",
            Self::FindNext(true) => "Find previous",
            Self::NextProblem(false) => "Next problem",
            Self::NextProblem(true) => "Previous problem",
            Self::Indent(false) => "Indent the lines",
            Self::Indent(true) => "Unindent the lines",
            Self::SelectLine => "Select the line",
            Self::Complete => "Show suggestions",
            Self::Zoom(1) => "Larger text",
            Self::Zoom(0) => "Default text size",
            Self::Zoom(_) => "Smaller text",
            Self::JumpToPdf => "Show in the PDF",
            Self::ToggleVim => "Vim mode",
            Self::Save => &strings.save,
            Self::Open => &strings.open,
            Self::Compile => &strings.compile,
            Self::TogglePdf => &strings.toggle_pdf,
            Self::PdfWindow => "PDF in its own window",
            Self::ChooseTheme => "Theme...",
            Self::ToggleLight => "Switch between light and dark",
            Self::LiveStrip => "Live preview strip",
            Self::Sheet(PageView::Beside) => "Page beside the code",
            Self::Sheet(_) => "Page view",
            Self::TogglePreview => &strings.toggle_preview,
            Self::Snippets => &strings.edit_snippets,
            Self::Dictionary => "Edit dictionary",
            Self::Recipes => &strings.edit_recipes,
            Self::AlwaysOnTop => &strings.always_on_top,
            Self::Themes => &strings.themes,
            Self::Keybinds => &strings.edit_keys,
            Self::Settings => &strings.open_settings,
            Self::ToggleMenu => &strings.toggle_menu,
            Self::Bold => &strings.bold,
            Self::Italic => &strings.italic,
            Self::TextColor => &strings.textcolor,
            Self::Folder => &strings.folder,
            Self::SaveAs => &strings.save_as,
            Self::SaveVersion => "Save Version...",
            Self::VersionHistory => "Version History...",
            Self::CompileOnSave => &strings.compile_on_save,
            Self::AutoSave => &strings.auto_save,
            Self::Undo => &strings.undo,
            Self::Redo => &strings.redo,
            Self::PasteImage => &strings.image,
            Self::Comment => &strings.comment,
            Self::Wrap => &strings.wrap,
            Self::Tree => &strings.tree,
            Self::Outline => "Outline",
            Self::Extract => "Move selection to a new file...",
            Self::DrawOutside => "Edit drawing in another program",
            Self::Suggest => "Suggest a change...",
            Self::Suggestions => "Suggestions...",
            Self::ImportDocument => "Import from other formats...",
            Self::ExportDocument => "Export to other formats...",
            Self::Problems => &strings.problems,
            Self::SpellCheck => "Spell check",
            Self::GrammarCheck => "Grammar check",
            Self::Hide(0) => "Toggle left side",
            Self::Hide(1) => "Toggle bottom side",
            Self::Hide(2) => "Toggle top side",
            Self::Hide(_) => "Toggle right side",
            Self::Guide => &strings.guide,
            Self::About => &strings.about,
            Self::DraftRun => &strings.draft_run,
            Self::CleanBuild => &strings.clean_build,
            Self::CleanAuxRebuild => "Clean aux rebuild",
            Self::PdfRef => &strings.pdf_ref,
            Self::ToggleRender => &strings.render,
            Self::KeyRef => &strings.key_ref,
            Self::SnippetRef => &strings.snippet_ref,
            Self::Quick => &strings.quick,
            Self::ToggleFold => &strings.fold,
            Self::FoldAll => &strings.fold_all,
            Self::UnfoldAll => &strings.unfold_all,
            Self::Find => &strings.find,
            Self::MoveUp => &strings.move_up,
            Self::MoveDown => &strings.move_down,
            Self::DuplicateLine => "Duplicate line",
            Self::DeleteLine => "Delete line",
            Self::GoToLine => "Go to line...",
            Self::ToggleRelative => &strings.relative,
            Self::MenuMode(_) => &strings.menu_mode,
            Self::SmartIndent => &strings.smart_indent,
            Self::CycleBuffer(back) => {
                if back {
                    &strings.previous_buffer
                } else {
                    &strings.next_buffer
                }
            }
            Self::CloseBuffer | Self::SaveAndClose | Self::BackToTex => &strings.back_to_document,
            Self::Status(_) => &strings.status,
            Self::Relative(_) => &strings.relative,
            Self::ForceQuit | Self::Quit => &strings.quit,
            Self::LineNumbers | Self::SetNumbers(_) => &strings.line_numbers,
            Self::SetVim(true) => &strings.vim_choice,
            Self::SetVim(false) => &strings.normal_choice,
            Self::GettingStarted => &strings.hints_title,
            Self::ToggleTabs => &strings.toggle_tabs,
            Self::Cheatsheets => &strings.cheatsheets,
        }
    }

    /// The module without which the command does not exist. Menus, buttons, command
    /// palette and shortcuts hide what sleeps.
    fn module(self) -> Option<Module> {
        Some(match self {
            Self::Tool(Tool::Symbols) => Module::Symbols,
            Self::Tool(Tool::Equation) => Module::Equations,
            Self::Tool(Tool::Table) => Module::Tables,
            Self::Tool(Tool::References) => Module::References,
            Self::NewProject => Module::Templates,
            Self::Ai | Self::InlineTrigger | Self::InlineAccept => Module::Ai,
            Self::Git => Module::Git,
            Self::Recipes | Self::DraftRun | Self::SmartIndent => Module::Latex,
            Self::TogglePdf | Self::PdfWindow | Self::PdfRef | Self::JumpToPdf => Module::Pdf,
            Self::Complete => Module::Autocomplete,
            Self::Outline => Module::Outline,
            Self::LiveStrip | Self::Sheet(_) | Self::TogglePreview | Self::ToggleRender => {
                Module::Fast
            }
            Self::Snippets | Self::SnippetRef => Module::Snippets,
            Self::SaveVersion | Self::VersionHistory => Module::History,
            Self::DrawOutside => Module::Tikz,
            Self::PasteImage => Module::Images,
            Self::ToggleFold | Self::FoldAll | Self::UnfoldAll => Module::Folding,
            Self::SpellCheck | Self::Dictionary => Module::Spelling,
            Self::GrammarCheck => Module::Grammar,
            _ => return None,
        })
    }

    pub fn is_awake(self, modules: Modules) -> bool {
        self.module().is_none_or(|module| modules.has(module))
    }

    /// Whether it does something in a document of this format. Menus and buttons show the
    /// others faded.
    pub fn fits(self, format: Format) -> bool {
        match self {
            Self::Compile
            | Self::CleanBuild
            | Self::CleanAuxRebuild
            | Self::SetMain
            | Self::ExportDocument
            | Self::ClearMain => format.compiles(),
            Self::DraftRun | Self::SmartIndent => format == Format::Latex,
            Self::TogglePreview | Self::ToggleRender | Self::LiveStrip | Self::Sheet(_) => {
                format.has_fast_mode()
            }
            Self::TextColor | Self::Extract | Self::DrawOutside => {
                matches!(format, Format::Latex | Format::Typst)
            }
            Self::Bold
            | Self::Italic
            | Self::Comment
            | Self::PasteImage
            | Self::WritingHelper
            | Self::Tool(_) => format != Format::Plain,
            _ => true,
        }
    }

    /// Why it is faded.
    pub fn misfit(self, format: Format) -> String {
        use crate::i18n::tr;
        if self == Self::SmartIndent {
            return tr("Smart Indent indents LaTeX environments and formats .bib entries.").into();
        }
        if format == Format::Typst && self == Self::TogglePreview {
            return tr("The Typst PDF serves as the preview. Enable compilation on save.").into();
        }
        tr("Not applicable to {format} files").replace("{format}", tr(format.name()))
    }

    pub fn formatting(self) -> bool {
        matches!(
            self,
            Self::Bold | Self::Italic | Self::TextColor | Self::Comment | Self::SmartIndent
        )
    }
}

pub fn matches_chord(chord: &str, key: Key, modifiers: Modifiers) -> bool {
    let mut parts = chord.rsplit('+').map(str::trim);
    let Some(name) = parts.next() else {
        return false;
    };
    let Some(bound) = Key::from_name(name).or_else(|| Key::from_name(&name.to_ascii_uppercase()))
    else {
        return false;
    };
    key == bound && matches_modifiers(parts, modifiers)
}

pub fn matches_modifiers<'a>(parts: impl Iterator<Item = &'a str>, modifiers: Modifiers) -> bool {
    let mut expected = Modifiers::NONE;
    for part in parts {
        match part.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => expected.ctrl = true,
            "alt" => expected.alt = true,
            "shift" => expected.shift = true,
            "cmd" | "command" => expected.mac_cmd = true,
            _ => return false,
        }
    }
    modifiers.ctrl == expected.ctrl
        && modifiers.alt == expected.alt
        && modifiers.shift == expected.shift
        && modifiers.mac_cmd == expected.mac_cmd
}

pub enum Outcome {
    Ignored,
    Handled,
    VisualRows(isize),
    Action(Action),
    Copy(String),
    UnknownCommand(String),
    SearchMiss(String),
}

pub trait KeyHandler {
    fn inserting(&self) -> bool;
    fn handle(&mut self, event: &Event, buffer: &mut DocumentBuffer, config: &Config) -> Outcome;

    fn allows_formatting(&self) -> bool;
}

#[derive(Default)]
pub struct StandardKeyHandler {
    pub overwrite: bool,
}

impl KeyHandler for StandardKeyHandler {
    fn inserting(&self) -> bool {
        true
    }
    fn handle(&mut self, event: &Event, buffer: &mut DocumentBuffer, config: &Config) -> Outcome {
        match event {
            Event::Key {
                key: Key::Insert,
                pressed: true,
                repeat,
                ..
            } => {
                if !repeat {
                    self.overwrite = !self.overwrite;
                }
                Outcome::Handled
            }
            Event::Text(text) | Event::Ime(ImeEvent::Commit(text)) if self.overwrite => {
                replace_text(buffer, text);
                Outcome::Handled
            }
            _ => insert_input(event, buffer, config),
        }
    }
    fn allows_formatting(&self) -> bool {
        true
    }
}
pub(super) fn replace_text(buffer: &mut DocumentBuffer, text: &str) {
    if !buffer.selected().is_empty() {
        buffer.replace(buffer.selected(), text);
        return;
    }
    let cursor = buffer.cursor;
    let columns = text
        .chars()
        .take_while(|ch| !matches!(ch, '\r' | '\n'))
        .count();
    let end = (cursor + columns).min(buffer.line_end(buffer.line()));
    buffer.replace(cursor..end, text);
}

thread_local! {
    /// The last line copied without a selection.
    static COPIED_LINE: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

pub(super) fn insert_input(event: &Event, buffer: &mut DocumentBuffer, config: &Config) -> Outcome {
    match event {
        Event::Text(text) => buffer.type_text(text, config),
        Event::Paste(text) if COPIED_LINE.with_borrow(|line| line == text) => {
            // A line copied whole enters above this one, and not in the middle of it.
            let (cursor, line) = (buffer.cursor, buffer.line());
            let start = buffer.rope().line_to_char(line);
            buffer.replace(start..start, text);
            buffer.move_to(cursor + text.chars().count(), false);
        }
        Event::Paste(text) | Event::Ime(ImeEvent::Commit(text)) => {
            buffer.insert(text, config.indent_width);
        }
        Event::Copy | Event::Cut => {
            let mut range = buffer.selected();
            let is_line = range.is_empty();
            if is_line {
                range = buffer.line_range(buffer.line());
            }
            if range.is_empty() {
                return Outcome::Handled;
            }
            let copied = buffer.rope().slice(range.clone()).to_string();
            if matches!(event, Event::Cut) {
                buffer.replace(range, "");
            }
            let line = if is_line && copied.ends_with('\n') {
                copied.clone()
            } else {
                String::new()
            };
            COPIED_LINE.set(line);
            return Outcome::Copy(copied);
        }
        Event::Key {
            key,
            pressed: true,
            modifiers,
            ..
        } => {
            let extend = modifiers.shift;
            let control = modifiers.ctrl || modifiers.mac_cmd;
            let range = buffer.selected();
            let cursor = buffer.cursor;
            let before = if control {
                word_backward(buffer, cursor)
            } else {
                adjacent(buffer, cursor, false)
            };
            let after = if control {
                word_forward(buffer, cursor)
            } else {
                adjacent(buffer, cursor, true)
            };
            match key {
                Key::ArrowLeft => buffer.move_to(
                    if !extend && !range.is_empty() {
                        range.start
                    } else {
                        before
                    },
                    extend,
                ),
                Key::ArrowRight => buffer.move_to(
                    if !extend && !range.is_empty() {
                        range.end
                    } else {
                        after
                    },
                    extend,
                ),
                Key::ArrowUp => buffer.vertical(-1, extend),
                Key::ArrowDown => buffer.vertical(1, extend),
                Key::Home if !control => {
                    // First to the text of the line, then to the margin.
                    let line = buffer.line_range(buffer.line());
                    let indent = buffer.rope().slice(line.clone()).chars();
                    let indent = indent.take_while(|c| matches!(c, ' ' | '\t')).count();
                    let text = line.start + indent;
                    let to = if cursor == text { line.start } else { text };
                    buffer.move_to(to, extend);
                }
                Key::Home | Key::End => move_boundary(buffer, *key, control, extend),
                Key::Backspace if buffer.empty_pair() => buffer.replace(cursor - 1..cursor + 1, ""),
                Key::Backspace => buffer.replace(
                    if range.is_empty() {
                        before..cursor
                    } else {
                        range
                    },
                    "",
                ),
                Key::Delete => buffer.replace(
                    if range.is_empty() {
                        cursor..after
                    } else {
                        range
                    },
                    "",
                ),
                Key::Enter if !control && !modifiers.alt => {
                    buffer.enter_line(config.indent_width, !extend)
                }
                Key::Tab if !control && !modifiers.alt => {
                    buffer.indent(config.indent_width, modifiers.shift)
                }
                Key::A if control => {
                    buffer.move_to(0, false);
                    buffer.move_to(buffer.len(), true);
                }
                Key::Z if control && extend => buffer.redo(),
                _ => return Outcome::Ignored,
            }
        }
        _ => return Outcome::Ignored,
    }
    Outcome::Handled
}

pub(super) fn adjacent(buffer: &DocumentBuffer, position: usize, forward: bool) -> usize {
    if forward {
        let size = if buffer.rope().get_char(position) == Some('\r')
            && buffer.rope().get_char(position + 1) == Some('\n')
        {
            2
        } else {
            1
        };
        (position + size).min(buffer.len())
    } else {
        let size = if position >= 2
            && buffer.rope().char(position - 1) == '\n'
            && buffer.rope().char(position - 2) == '\r'
        {
            2
        } else {
            1
        };
        position.saturating_sub(size)
    }
}

pub(super) fn move_boundary(b: &mut DocumentBuffer, key: Key, document: bool, extend: bool) {
    let to = match (key == Key::Home, document) {
        (true, true) => 0,
        (false, true) => b.len(),
        (true, false) => b.rope().line_to_char(b.line()),
        (false, false) => b.line_end(b.line()),
    };
    b.move_to(to, extend);
}

pub(super) fn word_class(character: char) -> u8 {
    if character.is_whitespace() {
        0
    } else if character.is_alphanumeric() || matches!(character, '_' | '\\' | '@') {
        1
    } else {
        2
    }
}

/// The word a double click is on. Between a word and a space, the word.
pub fn word_around(buffer: &DocumentBuffer, position: usize) -> Range<usize> {
    let class = |i: usize| buffer.rope().get_char(i).map_or(0, word_class);
    let mut start = position.min(buffer.len());
    if class(start) != 1 && start > 0 && class(start - 1) > class(start) % 2 {
        start -= 1;
    }
    let is_break = |i: usize| matches!(buffer.rope().get_char(i), None | Some('\n' | '\r'));
    if is_break(start) {
        return start..start;
    }
    let kind = class(start);
    let mut end = start + 1;
    while start > 0 && class(start - 1) == kind && !is_break(start - 1) {
        start -= 1;
    }
    while class(end) == kind && !is_break(end) {
        end += 1;
    }
    start..end
}

pub(super) fn word_forward(buffer: &DocumentBuffer, mut index: usize) -> usize {
    if let Some(character) = buffer.rope().get_char(index) {
        let class = word_class(character);
        while buffer
            .rope()
            .get_char(index)
            .is_some_and(|c| word_class(c) == class)
        {
            index += 1;
        }
        while buffer
            .rope()
            .get_char(index)
            .is_some_and(char::is_whitespace)
        {
            index += 1;
        }
    }
    index
}

pub(super) fn word_backward(buffer: &DocumentBuffer, mut index: usize) -> usize {
    while index > 0 && buffer.rope().char(index - 1).is_whitespace() {
        index -= 1;
    }
    if index > 0 {
        let class = word_class(buffer.rope().char(index - 1));
        while index > 0 && word_class(buffer.rope().char(index - 1)) == class {
            index -= 1;
        }
    }
    index
}

pub fn format(
    buffer: &mut DocumentBuffer,
    action: Action,
    config: &Config,
) -> Option<super::snippets::Tabstops> {
    if action == Action::Comment {
        buffer.comment();
        return None;
    }
    let selected = buffer.selected();
    let is_bibliography = buffer
        .path
        .as_deref()
        .and_then(std::path::Path::extension)
        .is_some_and(|e| e.eq_ignore_ascii_case("bib"));
    if action == Action::SmartIndent && is_bibliography {
        // A `.bib` file is tidied whole: fields aligned and in the usual order.
        let text = buffer.rope().to_string().replace("\r\n", "\n");
        let tidy = crate::bibtex::format(&text);
        if tidy != text {
            let cursor = buffer.cursor;
            let tidy = tidy.replace('\n', buffer.newline());
            buffer.replace(0..buffer.len(), &tidy);
            buffer.move_to(cursor.min(buffer.len()), false);
        }
        return None;
    }
    if action == Action::SmartIndent {
        let range = if selected.is_empty() {
            0..buffer.len()
        } else {
            selected
        };
        buffer.smart_reindent(range, config.indent_width);
        return None;
    }
    let has_selection = !selected.is_empty();
    let range = if !has_selection && action != Action::TextColor {
        word_at_cursor(buffer)
    } else {
        selected
    };
    let is_math = super::syntax::place(buffer, range.start) == super::syntax::Place::Math;
    let style = match action {
        Action::Bold => Style::Bold,
        Action::Italic => Style::Italic,
        Action::TextColor => Style::Color,
        _ => return None,
    };
    if style == Style::Color && is_math && !has_selection {
        return None;
    }
    let format = buffer.format();
    let marks = super::syntax::marks(format, style, is_math)?;
    // Inside a word Typst reads both emphasis marks literally, and Pandoc
    // reads underscores literally. Recognize either spelling on a second press.
    let alternative = match (format, style, is_math) {
        (Format::Typst, Style::Bold, false) => Some(("#strong[", "]")),
        (Format::Typst, Style::Italic, false) => Some(("#emph[", "]")),
        (Format::Markdown, Style::Italic, false) => Some(("*", "*")),
        _ => None,
    };
    if action != Action::TextColor
        && let Some((mut outer, inner)) =
            [Some(marks), alternative]
                .into_iter()
                .flatten()
                .find_map(|(before, after)| {
                    if before == after {
                        super::syntax::between(buffer, &range, before)
                    } else {
                        enclosing(buffer, &range, before, after)
                    }
                })
    {
        if buffer.format_space == Some(outer.start) {
            outer.start -= 1;
        }
        let content = buffer.rope().slice(inner.clone()).to_string();
        let translate =
            |position: usize| position.clamp(inner.start, inner.end) - inner.start + outer.start;
        let cursor = translate(buffer.cursor);
        let anchor = buffer.selection.map(translate);
        buffer.replace(outer, &content);
        buffer.move_to(cursor, false);
        if has_selection {
            buffer.selection = anchor.filter(|&anchor| anchor != cursor);
        }
        return None;
    }
    let content = buffer.rope().slice(range.clone()).to_string();
    let letter = |at| {
        buffer
            .rope()
            .get_char(at)
            .is_some_and(char::is_alphanumeric)
    };
    let left = range.start > 0 && letter(range.start - 1);
    let inside = left && content.starts_with(char::is_alphanumeric)
        || letter(range.end) && content.ends_with(char::is_alphanumeric);
    let (before, after) = alternative.filter(|_| inside).unwrap_or(marks);
    let separate =
        format == Format::Typst && is_math && left && before.starts_with(char::is_alphabetic);
    let space = if separate { " " } else { "" };
    buffer.replace(range.clone(), &format!("{space}{before}{content}{after}"));
    if separate {
        buffer.format_space = Some(range.start + 1);
    }
    if action == Action::TextColor {
        let start = range.start + before.find("red").unwrap();
        let body = range.start + before.chars().count();
        let end = buffer.cursor;
        return Some(super::snippets::Tabstops::start(
            buffer,
            start..start + "red".len(),
            vec![body..end - after.chars().count(), end..end],
        ));
    } else {
        let start = range.start + space.len() + before.chars().count();
        buffer.move_to(start, false);
        buffer.move_to(start + content.chars().count(), !content.is_empty());
    }
    None
}

fn word_at_cursor(buffer: &DocumentBuffer) -> Range<usize> {
    let mut start = buffer.cursor;
    let mut end = start;
    while start > 0 && word_class(buffer.rope().char(start - 1)) == 1 {
        start -= 1;
    }
    while buffer
        .rope()
        .get_char(end)
        .is_some_and(|c| word_class(c) == 1)
    {
        end += 1;
    }
    start..end
}

fn enclosing(
    buffer: &DocumentBuffer,
    range: &Range<usize>,
    before: &str,
    after: &str,
) -> Option<(Range<usize>, Range<usize>)> {
    let text = buffer.rope().to_string();
    let start = buffer.rope().char_to_byte(range.start);
    let end = buffer.rope().char_to_byte(range.end);
    let ranges = |opening: usize, closing: usize| {
        let inner_start = opening + before.len();
        let outer_end = closing + after.len();
        (start >= inner_start && end <= closing || start == opening && end == outer_end).then(
            || {
                (
                    buffer.rope().byte_to_char(opening)..buffer.rope().byte_to_char(outer_end),
                    buffer.rope().byte_to_char(inner_start)..buffer.rope().byte_to_char(closing),
                )
            },
        )
    };
    if before == "$" {
        let mut delimiters = text
            .match_indices('$')
            .map(|(index, _)| index)
            .filter(|&index| {
                !escaped(&text, index)
                    && text.as_bytes().get(index + 1) != Some(&b'$')
                    && (index == 0 || text.as_bytes()[index - 1] != b'$')
            });
        while let (Some(opening), Some(closing)) = (delimiters.next(), delimiters.next()) {
            if opening > start {
                break;
            }
            if let Some(found) = ranges(opening, closing) {
                return Some(found);
            }
        }
        return None;
    }
    for (opening, _) in text
        .rmatch_indices(before)
        .filter(|&(opening, _)| opening <= start)
    {
        if escaped(&text, opening) {
            continue;
        }
        let inner_start = opening + before.len();
        let pair = [('{', '}'), ('(', ')'), ('[', ']')]
            .into_iter()
            .find(|(_, close)| after.starts_with(*close) && after.len() == 1);
        let closing = if let Some((open, close)) = pair {
            let mut depth = 1;
            text[inner_start..]
                .char_indices()
                .find_map(|(offset, character)| {
                    let index = inner_start + offset;
                    if escaped(&text, index) {
                        return None;
                    }
                    if character == open {
                        depth += 1;
                    } else if character == close {
                        depth -= 1;
                    }
                    (depth == 0).then_some(index)
                })
        } else {
            text[inner_start..]
                .match_indices(after)
                .map(|(offset, _)| inner_start + offset)
                .find(|&index| !escaped(&text, index))
        };
        if let Some(found) = closing.and_then(|closing| ranges(opening, closing)) {
            return Some(found);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn double_click_takes_the_whole_word() {
        let b = DocumentBuffer::new(None, BufferKind::Document, "da ação, \\textbf{🙂x}\n");
        let word = |at| b.rope().slice(word_around(&b, at)).to_string();
        for (at, expected) in [
            (0, "da"),
            (2, "da"),
            (3, "ação"),
            (7, "ação"),
            (8, ","),
            (9, "\\textbf"),
            (16, "\\textbf"),
            (18, "x"),
        ] {
            assert_eq!(word(at), expected, "{at}");
        }
        assert_eq!(word(b.len()), "");
    }

    #[test]
    fn home_and_lines_without_a_selection() {
        let config = Config::default();
        let key = |key| Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        let mut handler = StandardKeyHandler::default();
        let mut b = DocumentBuffer::new(None, BufferKind::Document, "um\n  dois ç\ntrês 🙂");
        b.move_to(8, false);
        let home = key(Key::Home);
        handler.handle(&home, &mut b, &config);
        assert_eq!(b.cursor, 5);
        handler.handle(&home, &mut b, &config);
        assert_eq!(b.cursor, 3);
        let Outcome::Copy(line) = handler.handle(&Event::Copy, &mut b, &config) else {
            panic!("the line is copied");
        };
        assert_eq!(line, "  dois ç\n");
        b.move_to(1, false);
        handler.handle(&Event::Paste(line), &mut b, &config);
        assert_eq!(b.rope().to_string(), "  dois ç\num\n  dois ç\ntrês 🙂");
        assert_eq!(b.cursor, 10);
        b.duplicate_lines();
        assert_eq!(b.rope().to_string(), "  dois ç\num\num\n  dois ç\ntrês 🙂");
        assert_eq!(b.line(), 2);
        b.delete_lines();
        b.move_to(b.len(), false);
        b.delete_lines();
        assert_eq!(b.rope().to_string(), "  dois ç\num\n  dois ç");
        b.undo();
        assert!(b.rope().to_string().ends_with("três 🙂"));
    }

    #[test]
    fn vim_mutations_and_non_editing_commands() {
        use crate::editor::buffer::MutationOrigin::*;
        let config = Config::default();
        for (keys, expected) in [
            ("dw", "ã é 🙂\r\nfim"),
            ("vld", "ã é 🙂\r\nfim"),
            ("i🙂", "🙂ç ã é 🙂\r\nfim"),
            ("R🙂", "🙂 ã é 🙂\r\nfim"),
            ("yyP", "ç ã é 🙂\r\nç ã é 🙂\r\nfim"),
        ] {
            let mut b = DocumentBuffer::new(None, BufferKind::Document, "ç ã é 🙂\r\nfim");
            let changes = b.trace_mutations();
            let mut vim = VimKeyHandler::default();
            vim.handle(&Event::Text(keys.into()), &mut b, &config);
            assert_eq!(b.rope().to_string(), expected, "{keys}");
            assert_eq!(changes.try_recv().unwrap().0, LocalUser);
            assert!(changes.try_recv().is_err());
        }
        let mut b = DocumentBuffer::new(None, BufferKind::Document, "ç ã é 🙂");
        let changes = b.trace_mutations();
        let mut vim = VimKeyHandler::default();
        vim.handle(&Event::Text("dw".into()), &mut b, &config);
        assert_eq!(changes.try_recv().unwrap().0, LocalUser);
        // A batched dot repeats once, then the command line takes the rest.
        vim.handle(&Event::Text(".:w".into()), &mut b, &config);
        assert!(matches!(vim.submit(&mut b), Outcome::Action(Action::Save)));
        assert_eq!(changes.try_recv().unwrap().0, LocalUser);
        assert!(changes.try_recv().is_err());
        assert_eq!(b.rope().to_string(), "é 🙂");
    }

    #[test]
    fn paste_ime_cut_and_delete_emit_lf_scalar_ranges() {
        let mut b = DocumentBuffer::new(None, BufferKind::Document, "ç ã é 🙂\r\nfim");
        let mut handler = StandardKeyHandler::default();
        let c = Config::default();
        let changes = b.trace_mutations();
        b.move_to(9, false);
        handler.handle(&Event::Paste("é\n🙂".into()), &mut b, &c);
        let (_, _, range, text) = changes.try_recv().unwrap();
        assert_eq!((range, text), (8..8, "é\n🙂".to_string()));
        handler.handle(&Event::Ime(ImeEvent::Commit("ã".into())), &mut b, &c);
        assert_eq!(changes.try_recv().unwrap().3, "ã");
        b.move_to(9, true);
        handler.handle(&Event::Cut, &mut b, &c);
        assert_eq!(changes.try_recv().unwrap().2, 8..12);
        for key in [Key::Backspace, Key::Delete] {
            handler.handle(
                &Event::Key {
                    key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                },
                &mut b,
                &c,
            );
            assert_eq!(changes.try_recv().unwrap().2, 7..8);
        }
        assert_eq!(b.rope().to_string(), "ç ã é 🙂im");
    }

    #[test]
    fn vim_operators_motions_and_registers() {
        let config = Config::default();
        for (op, cursor, expected) in [
            ("dw", 1, "otwo"),
            ("db", 4, "two"),
            ("de", 1, "o two"),
            ("d$", 2, "on"),
            ("d0", 2, "e two"),
            ("diw", 1, " two"),
            ("daw", 1, "two"),
            ("ciw", 5, "one "),
        ] {
            let mut b = DocumentBuffer::new(None, BufferKind::Document, "one two");
            b.move_to(cursor, false);
            let mut vim = VimKeyHandler::default();
            vim.handle(&Event::Text(op.into()), &mut b, &config);
            assert_eq!(b.rope().to_string(), expected, "{op}");
            assert_eq!(vim.inserting(), op.starts_with('c'));
        }
        for (text, keys, expected) in [
            (r#""one \"two\"""#, "yi\"", r#"one \"two\""#),
            ("'one'", "ya'", "'one'"),
            ("{one}", "yi{", "one"),
            ("[one]", "ya[", "[one]"),
            ("(x(y))", "yi(", "x(y)"),
        ] {
            let mut b = DocumentBuffer::new(None, BufferKind::Document, text);
            b.move_to(1, false);
            let mut vim = VimKeyHandler::default();
            vim.handle(&Event::Text(keys.into()), &mut b, &config);
            assert_eq!(vim.register, expected);
            b.move_to(1, false);
            vim.handle(&Event::Text("P".into()), &mut b, &config);
            assert_eq!(
                b.rope().to_string(),
                format!("{}{expected}{}", &text[..1], &text[1..])
            );
        }
        let mut b = DocumentBuffer::new(None, BufferKind::Document, "one\r\ntwo three");
        let mut vim = VimKeyHandler::default();
        vim.handle(&Event::Text("yyjP".into()), &mut b, &config);
        assert_eq!(b.rope().to_string(), "one\r\none\r\ntwo three");
        b.move_to(b.len(), false);
        vim.handle(&Event::Text("bvb".into()), &mut b, &config);
        assert_eq!(b.rope().slice(b.selected()), "two ");
        assert_eq!(b.cursor, 10);
    }

    #[test]
    fn vim_pending_commands_clear_on_completion_and_escape() {
        let config = Config::default();
        let mut vim = VimKeyHandler::default();
        let mut b = DocumentBuffer::new(None, BufferKind::Document, "one two three");
        let escape = Event::Key {
            key: Key::Escape,
            pressed: true,
            physical_key: None,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        for prefix in ["2", "2d", "ci", "yi", "g", "z", "f", "t", ">", "\"a", "v"] {
            vim.handle(&Event::Text(prefix.into()), &mut b, &config);
            if prefix == "v" {
                vim.handle(&Event::Text("g".into()), &mut b, &config);
                assert_eq!(vim.pending_command(), Some("g"));
            } else {
                assert_eq!(vim.pending_command(), Some(prefix));
            }
            vim.handle(&escape, &mut b, &config);
            assert_eq!(vim.pending_command(), None);
        }
        vim.handle(&Event::Text("2w".into()), &mut b, &config);
        assert_eq!(b.cursor, 8);
        assert_eq!(vim.pending_command(), None);
        vim.handle(&Event::Text("ggft".into()), &mut b, &config);
        assert_eq!(b.cursor, 4);
        assert_eq!(vim.pending_command(), None);
    }

    #[test]
    fn quote_objects_find_next_pair_and_yank_to_clipboard() {
        for quote in ['"', '\''] {
            for op in ['y', 'd', 'c'] {
                for scope in ['i', 'a'] {
                    let mut vim = VimKeyHandler::default();
                    let text = format!(
                        "{quote}first{quote} then {quote}second{quote}\n{quote}third{quote}"
                    );
                    let mut b = DocumentBuffer::new(None, BufferKind::Document, &text);
                    b.move_to(9, false);
                    let outcome = vim.handle(
                        &Event::Text(format!("\"a{op}{scope}{quote}")),
                        &mut b,
                        &Config::default(),
                    );
                    let expected = if scope == 'i' {
                        "second".to_owned()
                    } else {
                        format!("{quote}second{quote}")
                    };
                    assert_eq!(vim.register, expected);
                    assert_eq!(vim.registers[&'a'].0, expected);
                    assert_eq!(vim.pending_command(), None);
                    if op == 'y' {
                        assert!(matches!(outcome, Outcome::Copy(value) if value == expected));
                        assert_eq!(*b.rope(), text.as_str());
                    } else {
                        assert!(!b.rope().to_string().contains("second"));
                        assert_eq!(vim.inserting(), op == 'c');
                    }
                }
            }
        }
    }

    #[test]
    fn shared_list_line_breaks_at_the_caret() {
        for inline_preview in [false, true] {
            for (env, nested, nl) in [("itemize", false, "\n"), ("enumerate", true, "\r\n")] {
                let parent = if nested {
                    "\\begin{itemize}\r\n\\item parent\r\n"
                } else {
                    ""
                };
                let indent = if nested { "\t   " } else { " " };
                let left = format!("{parent}\\begin{{{env}}}{nl}{indent}\\item ç ã é 🙂");
                for tail in ["", "continua"] {
                    let right = format!("{tail}{nl}{indent}\\item next{nl}\\end{{{env}}}");
                    for shift in [false, true] {
                        let mut b = DocumentBuffer::new(
                            None,
                            BufferKind::Document,
                            &format!("{left}{right}"),
                        );
                        b.move_to(left.chars().count(), false);
                        let config = Config {
                            inline_preview,
                            ..Default::default()
                        };
                        insert_input(
                            &Event::Key {
                                key: Key::Enter,
                                physical_key: None,
                                pressed: true,
                                repeat: false,
                                modifiers: Modifiers {
                                    shift,
                                    ..Default::default()
                                },
                            },
                            &mut b,
                            &config,
                        );
                        let prefix =
                            format!("{left}{nl}{indent}{}", if shift { "" } else { r"\item " });
                        assert_eq!(b.cursor, prefix.chars().count());
                        assert_eq!(b.rope().to_string(), format!("{prefix}{right}"));
                    }
                }
            }
        }
    }
    #[test]
    fn repeated_history_shortcuts() {
        let keys = crate::keybinds::Bindings::parse(crate::keybinds::template()).unwrap();
        let mut b = DocumentBuffer::new(None, BufferKind::Document, "");
        for s in ["ç", "ã", "é", "🙂"] {
            b.replace(b.len()..b.len(), s);
        }
        for (key, len) in [(Key::Z, 0), (Key::Y, 4)] {
            for repeat in [false, true, true, true] {
                let event = Event::Key {
                    key,
                    physical_key: None,
                    pressed: true,
                    repeat,
                    modifiers: Modifiers::CTRL,
                };
                match keys.shortcut(&event, false) {
                    Some(Action::Undo) => b.undo(),
                    Some(Action::Redo) => b.redo(),
                    other => panic!("{other:?}"),
                }
            }
            assert_eq!((b.len(), b.cursor), (len, len));
        }
    }
    #[test]
    fn logical_insert_ignores_scancodes_and_repeat() {
        let config = Config::default();
        let key = |physical_key, repeat| Event::Key {
            key: Key::Insert,
            physical_key,
            pressed: true,
            repeat,
            modifiers: Modifiers::NONE,
        };
        let mut vim = VimKeyHandler::default();
        let mut standard = StandardKeyHandler::default();
        let mut b = DocumentBuffer::new(None, BufferKind::Document, "abc");
        vim.handle(&key(None, false), &mut b, &config);
        assert!(vim.inserting());
        for handler in [&mut vim as &mut dyn KeyHandler, &mut standard] {
            b.move_to(0, false);
            handler.handle(&key(Some(Key::B), false), &mut b, &config);
            handler.handle(&key(None, true), &mut b, &config);
            handler.handle(&Event::Text("X".into()), &mut b, &config);
            assert_eq!(*b.rope(), "Xbc");
            handler.handle(&key(None, false), &mut b, &config);
            handler.handle(&Event::Text("Y".into()), &mut b, &config);
            assert_eq!(*b.rope(), "XYbc");
            b.replace(0..b.len(), "abc");
        }
    }

    #[test]
    fn logical_home_end_ignore_physical_keys() {
        let mut standard = StandardKeyHandler::default();
        let key = |key, modifiers| Event::Key {
            key,
            physical_key: Some(Key::B),
            pressed: true,
            repeat: false,
            modifiers,
        };
        for mode in [
            None,
            Some(VimMode::Insert),
            Some(VimMode::Normal),
            Some(VimMode::Visual),
        ] {
            let mut vim = VimKeyHandler::default();
            let handler: &mut dyn KeyHandler = if let Some(mode) = mode {
                vim.mode = mode;
                &mut vim
            } else {
                &mut standard
            };
            let mut b = DocumentBuffer::new(None, BufferKind::Document, "a\r\nword\nc");
            b.move_to(5, false);
            let config = Config::default();
            handler.handle(&key(Key::Home, Modifiers::SHIFT), &mut b, &config);
            assert_eq!(b.selected(), 3..5);
            handler.handle(&key(Key::End, Modifiers::SHIFT), &mut b, &config);
            assert_eq!(b.selected(), 5..7);
            handler.handle(&key(Key::Home, Modifiers::CTRL), &mut b, &config);
            assert_eq!(b.cursor, 0);
            handler.handle(&key(Key::End, Modifiers::CTRL), &mut b, &config);
            assert_eq!(b.cursor, b.len());
        }
    }

    #[test]
    fn math_selection_uses_math_commands() {
        for (action, expected) in [
            (Action::Bold, r"$\mathbf{x}$"),
            (Action::Italic, r"$\mathit{x}$"),
            (Action::TextColor, r"${\color{red}x}$"),
        ] {
            let mut b = DocumentBuffer::new(None, BufferKind::Document, "$x$");
            b.move_to(1, false);
            b.move_to(2, true);
            format(&mut b, action, &Default::default());
            assert_eq!(b.rope().to_string(), expected);
        }
    }
    #[test]
    fn mouse_selection_operators() {
        for op in ["y", "c", "d", ">"] {
            let mut b = DocumentBuffer::new(None, BufferKind::Document, "abc");
            b.move_to(2, true);
            let mut vim = VimKeyHandler::default();
            vim.pointer_selection(&mut b, true);
            vim.handle(&Event::Text(op.into()), &mut b, &Default::default());
            assert_eq!(
                b.rope().to_string(),
                match op {
                    "y" => "abc",
                    ">" => "    abc",
                    _ => "c",
                }
            );
            assert_eq!(
                vim.mode,
                if op == "c" {
                    VimMode::Insert
                } else {
                    VimMode::Normal
                }
            );
        }
    }
    #[test]
    fn visual_tab_obeys_snippet_preference() {
        let mut b = DocumentBuffer::new(None, BufferKind::Document, "alpha\nbeta");
        let mut vim = VimKeyHandler::default();
        let mut config = Config::default();
        let tab = Event::Key {
            key: Key::Tab,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        };
        vim.handle(&Event::Text("V".into()), &mut b, &config);
        vim.handle(&tab, &mut b, &config);
        assert_eq!(b.snippet_session.stashed_visual.as_deref(), Some("alpha"));
        assert_eq!(b.rope().to_string(), "\nbeta");
        b.undo();
        assert_eq!(b.rope().to_string(), "alpha\nbeta");
        config.modules.set(Module::Snippets, false);
        vim.mode = VimMode::Visual;
        vim.handle(&tab, &mut b, &config);
        assert!(b.rope().to_string().starts_with("    alpha"));
        assert!(b.snippet_session.stashed_visual.is_none());
    }
    #[test]
    fn formatting_toggles_with_character_based_selections() {
        let config = Config::default();
        let mut buffer = DocumentBuffer::new(None, BufferKind::Document, "α \\beta");
        buffer.move_to(2, false);
        buffer.move_to(buffer.len(), true);
        format(&mut buffer, Action::Bold, &config);
        assert_eq!(buffer.rope().to_string(), "α \\textbf{\\beta}");
        format(&mut buffer, Action::Bold, &config);
        assert_eq!(buffer.rope().to_string(), "α \\beta");
        assert_eq!(buffer.selected(), 2..7);
        format(&mut buffer, Action::TextColor, &config);
        assert_eq!(buffer.rope().slice(buffer.selected()).to_string(), "red");
    }

    #[test]
    fn vim_commands_dispatch_and_reindent() {
        let config = Config::default();
        let mut vim = VimKeyHandler::default();
        let mut buffer = DocumentBuffer::new(
            None,
            BufferKind::Document,
            "\\begin{align}\nx\n\\end{align}",
        );
        for command in ["g", "g", "=", "G", ":settings"] {
            vim.handle(&Event::Text(command.into()), &mut buffer, &config);
        }
        assert_eq!(
            buffer.rope().to_string(),
            "\\begin{align}\n    x\n\\end{align}"
        );
        let enter = Event::Key {
            key: Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        assert!(matches!(
            vim.handle(&enter, &mut buffer, &config),
            Outcome::Action(Action::Settings)
        ));
    }
}

#[test]
fn smart_indent_tidies_a_bibliography() {
    let text = "@book{a,year=1984,\r\nauthor={Ação}}\r\n";
    let path = Some("refs.bib".into());
    let mut buffer = DocumentBuffer::new(path, BufferKind::Document, text);
    format(&mut buffer, Action::SmartIndent, &Config::default());
    let tidy = "@book{a,\r\n  author = {Ação},\r\n  year   = 1984,\r\n}\r\n";
    assert_eq!(buffer.rope().to_string(), tidy);
}

#[test]
fn bold_and_italic_use_the_marks_of_the_format() {
    let press = |name: &str, text: &str, word: &str, action: Action| {
        let mut b = DocumentBuffer::new(Some(name.into()), BufferKind::Document, text);
        let start = text[..text.find(word).unwrap()].chars().count();
        b.selection = Some(start);
        b.cursor = start + word.chars().count();
        format(&mut b, action, &Config::default());
        let once = b.rope().to_string();
        format(&mut b, action, &Config::default());
        assert_eq!(b.rope().to_string(), text, "{name} {action:?} twice");
        once
    };
    use Action::{Bold, Italic};
    for (name, text, word, action, expected) in [
        ("a.md", "a ação 🙂", "ação", Bold, "a **ação** 🙂"),
        ("a.md", "a **ação** é", "ação", Italic, "a **_ação_** é"),
        ("a.md", "$x é$", "x", Bold, r"$\mathbf{x} é$"),
        ("a.typ", "a ação 🙂", "ação", Bold, "a *ação* 🙂"),
        ("a.typ", "a ação 🙂", "ação", Italic, "a _ação_ 🙂"),
        ("a.typ", "$x é$", "x", Bold, "$bold(x) é$"),
        ("a.typ", "$dsvsdvsd$", "svsdv", Bold, "$d bold(svsdv)sd$"),
        ("a.typ", "$çãéx$", "x", Italic, "$çãé italic(x)$"),
        ("a.typ", "$d x$", "x", Italic, "$d italic(x)$"),
        ("a.typ", "$x_y$", "y", Bold, "$x_bold(y)$"),
        ("a.typ", "dxd", "x", Bold, "d#strong[x]d"),
        ("a.typ", "dxd", "x", Italic, "d#emph[x]d"),
        ("a.md", "dxd", "x", Italic, "d*x*d"),
        ("a.md", "dxd", "x", Bold, "d**x**d"),
        ("a.md", "$dxd$", "x", Italic, r"$d\mathit{x}d$"),
        ("a.tex", "$dxd$", "x", Bold, r"$d\mathbf{x}d$"),
        ("a.tex", "dxd", "x", Italic, r"d\textit{x}d"),
        ("a.tex", "a ação 🙂", "ação", Bold, r"a \textbf{ação} 🙂"),
        ("a.txt", "a ação 🙂", "ação", Bold, "a ação 🙂"),
    ] {
        assert_eq!(press(name, text, word, action), expected);
    }
}

#[test]
fn indent_explains_the_supported_files() {
    assert!(Action::SmartIndent.fits(Format::Latex));
    for format in [Format::Typst, Format::Markdown, Format::Plain] {
        assert!(!Action::SmartIndent.fits(format));
        let tip = Action::SmartIndent.misfit(format);
        assert!(tip.contains("LaTeX") && tip.contains(".bib"), "{tip}");
    }
}

#[test]
fn color_tabstops_survive_adjacent_text() {
    for (file, input, expected) in [
        ("a.typ", "$dxd$", "$d#text(fill: red)[$x$]d$"),
        ("a.typ", "dxd", "d#text(fill: red)[x]d"),
        ("a.tex", "$dxd$", r"$d{\color{red}x}d$"),
        ("a.tex", "dxd", r"d\textcolor{red}{x}d"),
        ("a.md", "$dxd$", r"$d{\color{red}x}d$"),
    ] {
        let mut b = DocumentBuffer::new(Some(file.into()), BufferKind::Document, input);
        b.cursor = input.find('x').unwrap() + 1;
        b.selection = Some(b.cursor - 1);
        format(&mut b, Action::TextColor, &Config::default()).unwrap();
        assert_eq!(b.rope().to_string(), expected);
        assert_eq!(b.rope().slice(b.selected()), "red");
    }
}

/// `docs/en/features.md` has a line for each command, and the Portuguese page the same lines.
#[test]
fn every_command_is_documented() {
    let docs = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs");
    let page = |name: &str| std::fs::read_to_string(format!("{docs}/{name}/features.md")).unwrap();
    let (english, portuguese) = (page("en"), page("pt"));
    let strings = Strings::default();
    let missing: Vec<_> = COMMANDS
        .iter()
        .map(|action| action.label(&strings))
        .filter(|label| !english.contains(&format!("\n| **{label}** |")))
        .collect();
    assert!(missing.is_empty(), "{missing:?}");
    let lines = |page: &str| page.lines().filter(|line| line.starts_with("| **")).count();
    assert_eq!(lines(&english), lines(&portuguese));
}
