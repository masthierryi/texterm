use egui::{Event, ImeEvent, Key, Modifiers};
use std::ops::Range;

use super::buffer::{BufferKind, DocumentBuffer};
use crate::{config::Config, i18n::Strings};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    SetMain,
    ClearMain,
    Save,
    Open,
    Compile,
    TogglePdf,
    TogglePreview,
    Snippets,
    Themes,
    Recipes,
    AlwaysOnTop,
    MenuHint,
    Keybinds,
    Settings,
    ToggleMenu,
    Bold,
    Italic,
    TextColor,
    Folder,
    SaveAs,
    CompileOnSave,
    AutoSave,
    Undo,
    Redo,
    PasteImage,
    Comment,
    Wrap,
    Tree,
    Problems,
    EnableSnippets,
    Guide,
    About,
    PdfRef,
    ToggleRender,
    KeyRef,
    DraftRun,
    CleanBuild,
    SnippetRef,
    Quick,
    ToggleFold,
    FoldAll,
    UnfoldAll,
    Find,
    MoveUp,
    MoveDown,
    ToggleRelative,
    MenuMode(&'static str),
    SmartIndent,
    CloseBuffer,
    BackToTex,
    CycleBuffer(bool),
    Status(Option<bool>),
    Relative(bool),
    ForceQuit,
    Quit,
    LineNumbers,
    SetNumbers(bool),
    SetVim(bool),
    DismissHints,
}

impl Action {
    pub fn label(self, strings: &Strings) -> &str {
        match self {
            Self::SetMain => &strings.set_main,
            Self::ClearMain => &strings.clear_main,
            Self::Save => &strings.save,
            Self::Open => &strings.open,
            Self::Compile => &strings.compile,
            Self::TogglePdf => &strings.toggle_pdf,
            Self::TogglePreview => &strings.toggle_preview,
            Self::Snippets => &strings.edit_snippets,
            Self::Recipes => &strings.edit_recipes,
            Self::AlwaysOnTop => &strings.always_on_top,
            Self::MenuHint => &strings.menu_hint,
            Self::Themes => &strings.themes,
            Self::Keybinds => &strings.edit_keys,
            Self::Settings => &strings.open_settings,
            Self::ToggleMenu => &strings.toggle_menu,
            Self::Bold => &strings.bold,
            Self::Italic => &strings.italic,
            Self::TextColor => &strings.textcolor,
            Self::Folder => &strings.folder,
            Self::SaveAs => &strings.save_as,
            Self::CompileOnSave => &strings.compile_on_save,
            Self::AutoSave => &strings.auto_save,
            Self::Undo => &strings.undo,
            Self::Redo => &strings.redo,
            Self::PasteImage => &strings.image,
            Self::Comment => &strings.comment,
            Self::Wrap => &strings.wrap,
            Self::Tree => &strings.tree,
            Self::Problems => &strings.problems,
            Self::EnableSnippets => &strings.enable_snippets,
            Self::Guide => &strings.guide,
            Self::About => &strings.about,
            Self::DraftRun => &strings.draft_run,
            Self::CleanBuild => &strings.clean_build,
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
            Self::CloseBuffer | Self::BackToTex => &strings.back_to_tex,
            Self::Status(_) => &strings.status,
            Self::Relative(_) => &strings.relative,
            Self::ForceQuit | Self::Quit => &strings.quit,
            Self::LineNumbers | Self::SetNumbers(_) => &strings.line_numbers,
            Self::SetVim(true) => &strings.vim_choice,
            Self::SetVim(false) => &strings.normal_choice,
            Self::DismissHints => &strings.close,
        }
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
pub struct StandardKeyHandler;

impl KeyHandler for StandardKeyHandler {
    fn inserting(&self) -> bool {
        true
    }
    fn handle(&mut self, event: &Event, buffer: &mut DocumentBuffer, config: &Config) -> Outcome {
        insert_input(event, buffer, config)
    }
    fn allows_formatting(&self) -> bool {
        true
    }
}
fn insert_input(event: &Event, buffer: &mut DocumentBuffer, config: &Config) -> Outcome {
    match event {
        Event::Text(text) => buffer.type_text(text, config.indent_width),
        Event::Paste(text) | Event::Ime(ImeEvent::Commit(text)) => {
            buffer.insert(text, config.indent_width);
        }
        Event::Copy | Event::Cut => {
            let range = buffer.selected();
            if range.is_empty() {
                return Outcome::Handled;
            }
            let copied = buffer.rope.slice(range.clone()).to_string();
            if matches!(event, Event::Cut) {
                buffer.replace(range, "");
            }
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
                Key::Home => buffer.move_to(
                    if control {
                        0
                    } else {
                        buffer.rope.line_to_char(buffer.line())
                    },
                    extend,
                ),
                Key::End => buffer.move_to(
                    if control {
                        buffer.len()
                    } else {
                        buffer.line_end(buffer.line())
                    },
                    extend,
                ),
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
                Key::Enter if !control && !modifiers.alt => buffer.enter(config.indent_width),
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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VimMode {
    #[default]
    Normal,
    Insert,
    Replace,
    Visual,
    Command,
}

#[derive(Default)]
pub struct VimKeyHandler {
    pub mode: VimMode,
    linewise: bool,
    pub command: String,
    pub searching: bool,
    pending: &'static str,
    register: String,
    pub page_rows: usize,
}

impl VimKeyHandler {
    pub fn pointer_selection(&mut self, b: &mut DocumentBuffer, dragging: bool) {
        b.snippet_session = Default::default();
        self.pending = "";
        self.linewise = false;
        if dragging && !b.selected().is_empty() {
            self.mode = VimMode::Visual;
        } else if !dragging {
            b.selection = None;
            if self.mode != VimMode::Insert {
                self.reset();
            }
        }
    }
    pub fn reset(&mut self) {
        self.mode = VimMode::Normal;
        self.linewise = false;
        self.command.clear();
        self.pending = "";
    }

    fn replace_text(&self, buffer: &mut DocumentBuffer, text: &str) {
        let cursor = buffer.cursor;
        let columns = text
            .chars()
            .take_while(|ch| !matches!(ch, '\r' | '\n'))
            .count();
        let end = (cursor + columns).min(buffer.line_end(buffer.line()));
        buffer.replace(cursor..end, text);
    }

    fn submit(&mut self, buffer: &mut DocumentBuffer) -> Outcome {
        self.mode = VimMode::Normal;
        let command = std::mem::take(&mut self.command);
        if self.searching {
            if command.is_empty() {
                return Outcome::Handled;
            }
            let text = buffer.rope.to_string();
            let start = buffer
                .rope
                .char_to_byte(adjacent(buffer, buffer.cursor, true));
            if let Some(index) = text[start..]
                .find(&command)
                .map(|index| start + index)
                .or_else(|| text.find(&command))
            {
                buffer.move_to(buffer.rope.byte_to_char(index), false);
                return Outcome::Handled;
            }
            return Outcome::SearchMiss(command);
        }
        match command.trim() {
            "" => Outcome::Handled,
            "w" => Outcome::Action(Action::Save),
            "q!" => Outcome::Action(Action::ForceQuit),
            "q" => Outcome::Action(Action::Quit),
            "bd" => Outcome::Action(Action::CloseBuffer),
            "set rnu" => Outcome::Action(Action::Relative(true)),
            "set nornu" => Outcome::Action(Action::Relative(false)),
            "set laststatus=0" => Outcome::Action(Action::Status(Some(false))),
            "set laststatus=2" => Outcome::Action(Action::Status(Some(true))),
            "set nu" => Outcome::Action(Action::SetNumbers(true)),
            "set nonu" => Outcome::Action(Action::SetNumbers(false)),
            "mode standard" => Outcome::Action(Action::SetVim(false)),
            "mode vim" => Outcome::Action(Action::SetVim(true)),
            "compile" => Outcome::Action(Action::Compile),
            "pdf" => Outcome::Action(Action::TogglePdf),
            "snippets" => Outcome::Action(Action::Snippets),
            "problems" => Outcome::Action(Action::Problems),
            "recipes" => Outcome::Action(Action::Recipes),
            "themes" => Outcome::Action(Action::Themes),
            "keys" => Outcome::Action(Action::KeyRef),
            "settings" => Outcome::Action(Action::Settings),
            _ => Outcome::UnknownCommand(command),
        }
    }

    fn command_character(&mut self, character: char, buffer: &mut DocumentBuffer, config: &Config) {
        let visual = self.mode == VimMode::Visual;
        let cursor = buffer.cursor;
        let pending = std::mem::take(&mut self.pending);
        if (visual && pending == "g" && character == 'c') || (pending == "gc" && character == 'c') {
            buffer.comment();
            self.mode = VimMode::Normal;
            return;
        }
        if !visual && character == 'z' {
            self.pending = "z";
            return;
        }
        if !visual && pending == "z" {
            match character {
                'a' => buffer.toggle_fold(),
                'M' => buffer.fold_all(),
                'R' => buffer.collapsed.clear(),
                _ => {}
            }
            return;
        }
        if !visual {
            match (pending, character) {
                ("g", 'c') => {
                    self.pending = "gc";
                    return;
                }
                ("g", 'g') => {
                    buffer.move_to(0, false);
                    self.pending = "gg";
                    return;
                }
                ("gg", '=') => {
                    self.pending = "gg=";
                    return;
                }
                ("gg=", 'G') => {
                    buffer.smart_reindent(0..buffer.len(), config.indent_width);
                    return;
                }
                ("d", 'd') | ("y", 'y') => {
                    let range = buffer.line_range(buffer.line());
                    self.register = format!(
                        "{}{}",
                        buffer
                            .rope
                            .slice(range.start..buffer.line_end(buffer.line())),
                        buffer.newline()
                    );
                    if character == 'd' {
                        let start = if range.end == buffer.len()
                            && buffer.line() > 0
                            && range.end == buffer.line_end(buffer.line())
                        {
                            buffer.line_end(buffer.line() - 1)
                        } else {
                            range.start
                        };
                        buffer.replace(start..range.end, "");
                    }
                    return;
                }
                _ => {}
            }
        }
        match character {
            'h' => buffer.move_to(
                adjacent(buffer, cursor, false).max(buffer.rope.line_to_char(buffer.line())),
                visual,
            ),
            'l' => buffer.move_to(
                adjacent(buffer, cursor, true).min(buffer.line_end(buffer.line())),
                visual,
            ),
            'j' => buffer.vertical(1, visual),
            'k' => buffer.vertical(-1, visual),
            'w' => buffer.move_to(word_forward(buffer, cursor), visual),
            'b' => buffer.move_to(word_backward(buffer, cursor), visual),
            'e' => buffer.move_to(word_end(buffer, cursor), visual),
            '0' => buffer.move_to(buffer.rope.line_to_char(buffer.line()), visual),
            '$' => buffer.move_to(buffer.line_end(buffer.line()), visual),
            'G' => buffer.move_to(
                buffer.rope.line_to_char(buffer.rope.len_lines() - 1),
                visual,
            ),
            'g' if visual && pending == "g" => buffer.move_to(0, true),
            'g' => self.pending = "g",
            '=' if visual => {
                buffer.smart_reindent(buffer.selected(), config.indent_width);
                buffer.selection = None;
                self.mode = VimMode::Normal;
            }
            'V' => {
                self.mode = VimMode::Visual;
                self.linewise = true;
                let line = buffer.line();
                buffer.move_to(buffer.rope.line_to_char(line), false);
                buffer.move_to(buffer.line_end(line), true);
            }
            'v' => {
                self.linewise = false;
                self.mode = if visual {
                    VimMode::Normal
                } else {
                    VimMode::Visual
                };
                buffer.move_to(cursor, !visual);
            }
            ':' | '/' => {
                self.mode = VimMode::Command;
                self.command.clear();
                self.searching = character == '/';
            }
            'R' if !visual => self.mode = VimMode::Replace,
            'i' | 'a' | 'o' | 'O' if !visual => {
                self.mode = VimMode::Insert;
                match character {
                    'a' => buffer.move_to(
                        adjacent(buffer, cursor, true).min(buffer.line_end(buffer.line())),
                        false,
                    ),
                    'o' => {
                        buffer.move_to(buffer.line_end(buffer.line()), false);
                        buffer.enter(config.indent_width);
                    }
                    'O' => {
                        let start = buffer.rope.line_to_char(buffer.line());
                        let indent: String = buffer
                            .rope
                            .line(buffer.line())
                            .chars()
                            .take_while(|c| matches!(c, ' ' | '\t'))
                            .collect();
                        buffer.replace(start..start, &format!("{indent}{}", buffer.newline()));
                        buffer.move_to(start + indent.chars().count(), false);
                    }
                    _ => {}
                }
            }
            'y' | 'd' | 'c' | '>' if visual => {
                let range = buffer.selected();
                if character == '>' {
                    buffer.indent(config.indent_width, false);
                } else {
                    self.register = buffer.rope.slice(range.clone()).to_string();
                    if character != 'y' {
                        buffer.replace(range.clone(), "");
                    }
                    buffer.move_to(range.start, false);
                }
                buffer.selection = None;
                self.reset();
                if character == 'c' {
                    self.mode = VimMode::Insert;
                }
            }
            'd' if !visual => self.pending = "d",
            'y' if !visual => self.pending = "y",
            'p' if !visual && !self.register.is_empty() => {
                if !self.register.ends_with('\n') {
                    let at = (buffer.cursor + 1).min(buffer.line_end(buffer.line()));
                    buffer.replace(at..at, &self.register);
                    return;
                }
                let end = buffer.line_range(buffer.line()).end;
                if end == buffer.len() && end == buffer.line_end(buffer.line()) {
                    let paste = format!(
                        "{}{}",
                        buffer.newline(),
                        self.register.trim_end_matches(['\r', '\n'])
                    );
                    buffer.replace(end..end, &paste);
                    buffer.move_to(end + buffer.newline().len(), false);
                } else {
                    buffer.replace(end..end, &self.register);
                    buffer.move_to(end, false);
                }
            }
            'u' if !visual => buffer.undo(),
            _ => {}
        }
    }
}

impl KeyHandler for VimKeyHandler {
    fn inserting(&self) -> bool {
        self.mode == VimMode::Insert
    }
    fn handle(&mut self, event: &Event, buffer: &mut DocumentBuffer, config: &Config) -> Outcome {
        if let Event::Key {
            key: Key::Escape,
            pressed: true,
            ..
        } = event
        {
            self.reset();
            buffer.snippet_session = Default::default();
            buffer.selection = None;
            return Outcome::Handled;
        }
        if let Event::Key {
            key,
            pressed: true,
            modifiers,
            ..
        } = event
        {
            if matches!(
                key,
                Key::ArrowLeft
                    | Key::ArrowRight
                    | Key::ArrowUp
                    | Key::ArrowDown
                    | Key::Home
                    | Key::End
                    | Key::PageUp
                    | Key::PageDown
            ) {
                buffer.snippet_session = Default::default();
            }
            if self.mode == VimMode::Normal && modifiers.ctrl && *key == Key::B {
                buffer.vertical(-(self.page_rows.max(1) as isize), false);
                return Outcome::Handled;
            }
            if *key == Key::Tab
                && !modifiers.ctrl
                && !modifiers.alt
                && matches!(self.mode, VimMode::Visual | VimMode::Normal)
            {
                if self.mode == VimMode::Visual
                    && config.snippets_enabled
                    && buffer.kind == super::buffer::BufferKind::Tex
                    && !modifiers.shift
                {
                    let mut range = buffer.selected();
                    if self.linewise {
                        range.start = buffer
                            .rope
                            .line_to_char(buffer.rope.char_to_line(range.start));
                        range.end = buffer.line_end(buffer.rope.char_to_line(range.end));
                    } else if range.is_empty() {
                        range.end = adjacent(buffer, range.start, true);
                    }
                    buffer.snippet_session.stashed_visual =
                        Some(buffer.rope.slice(range.clone()).to_string());
                    buffer.replace(range, "");
                    self.mode = VimMode::Insert;
                    self.linewise = false;
                } else {
                    buffer.indent(config.indent_width, modifiers.shift);
                }
                return Outcome::Handled;
            }
        }
        if self.mode == VimMode::Insert {
            return insert_input(event, buffer, config);
        }
        if self.mode == VimMode::Replace {
            if let Event::Text(text) | Event::Paste(text) | Event::Ime(ImeEvent::Commit(text)) =
                event
            {
                self.replace_text(buffer, text);
                return Outcome::Handled;
            }
            return insert_input(event, buffer, config);
        }
        if self.mode == VimMode::Command {
            match event {
                Event::Text(text) | Event::Paste(text) | Event::Ime(ImeEvent::Commit(text)) => {
                    self.command.push_str(text)
                }
                Event::Key {
                    key: Key::Backspace,
                    pressed: true,
                    ..
                } => {
                    self.command.pop();
                }
                Event::Key {
                    key: Key::Enter,
                    pressed: true,
                    ..
                } => return self.submit(buffer),
                _ => return Outcome::Ignored,
            }
            return Outcome::Handled;
        }
        match event {
            Event::Text(text) => {
                for character in text.chars() {
                    if self.mode == VimMode::Command {
                        self.command.push(character);
                    } else if self.mode == VimMode::Insert {
                        buffer.insert(&character.to_string(), config.indent_width);
                    } else if self.mode == VimMode::Replace {
                        self.replace_text(buffer, &character.to_string());
                    } else {
                        self.command_character(character, buffer, config);
                    }
                }
            }
            Event::Key {
                key: Key::R,
                modifiers,
                pressed: true,
                ..
            } if modifiers.ctrl => buffer.redo(),
            Event::Key {
                key: Key::ArrowLeft | Key::ArrowRight | Key::ArrowUp | Key::ArrowDown,
                pressed: true,
                ..
            } => {
                let Event::Key { key, .. } = event else {
                    unreachable!()
                };
                let visual = self.mode == VimMode::Visual;
                match key {
                    Key::ArrowLeft => {
                        buffer.move_to(adjacent(buffer, buffer.cursor, false), visual)
                    }
                    Key::ArrowRight => {
                        buffer.move_to(adjacent(buffer, buffer.cursor, true), visual)
                    }
                    Key::ArrowUp => buffer.vertical(-1, visual),
                    Key::ArrowDown => buffer.vertical(1, visual),
                    _ => unreachable!(),
                }
            }
            _ => return Outcome::Ignored,
        }
        Outcome::Handled
    }

    fn allows_formatting(&self) -> bool {
        matches!(self.mode, VimMode::Insert | VimMode::Visual)
    }
}

fn adjacent(buffer: &DocumentBuffer, position: usize, forward: bool) -> usize {
    if forward {
        let size = if buffer.rope.get_char(position) == Some('\r')
            && buffer.rope.get_char(position + 1) == Some('\n')
        {
            2
        } else {
            1
        };
        (position + size).min(buffer.len())
    } else {
        let size = if position >= 2
            && buffer.rope.char(position - 1) == '\n'
            && buffer.rope.char(position - 2) == '\r'
        {
            2
        } else {
            1
        };
        position.saturating_sub(size)
    }
}

fn word_class(character: char) -> u8 {
    if character.is_whitespace() {
        0
    } else if character.is_alphanumeric() || matches!(character, '_' | '\\' | '@') {
        1
    } else {
        2
    }
}

fn word_forward(buffer: &DocumentBuffer, mut index: usize) -> usize {
    if let Some(character) = buffer.rope.get_char(index) {
        let class = word_class(character);
        while buffer
            .rope
            .get_char(index)
            .is_some_and(|c| word_class(c) == class)
        {
            index += 1;
        }
        while buffer.rope.get_char(index).is_some_and(char::is_whitespace) {
            index += 1;
        }
    }
    index
}

fn word_backward(buffer: &DocumentBuffer, mut index: usize) -> usize {
    while index > 0 && buffer.rope.char(index - 1).is_whitespace() {
        index -= 1;
    }
    if index > 0 {
        let class = word_class(buffer.rope.char(index - 1));
        while index > 0 && word_class(buffer.rope.char(index - 1)) == class {
            index -= 1;
        }
    }
    index
}

fn word_end(buffer: &DocumentBuffer, index: usize) -> usize {
    let mut index = (index + 1).min(buffer.len());
    while buffer.rope.get_char(index).is_some_and(char::is_whitespace) {
        index += 1;
    }
    if let Some(character) = buffer.rope.get_char(index) {
        let class = word_class(character);
        while buffer
            .rope
            .get_char(index + 1)
            .is_some_and(|c| word_class(c) == class)
        {
            index += 1;
        }
    }
    index
}

pub fn format(buffer: &mut DocumentBuffer, action: Action, config: &Config) {
    if action == Action::Comment {
        buffer.comment();
        return;
    }
    let selected = buffer.selected();
    if action == Action::SmartIndent {
        let range = if selected.is_empty() {
            0..buffer.len()
        } else {
            selected
        };
        buffer.smart_reindent(range, config.indent_width);
        return;
    }
    if buffer.kind != BufferKind::Tex {
        return;
    }
    if action == Action::TextColor && selected.is_empty() {
        return;
    }
    let has_selection = !selected.is_empty();
    let range = if !has_selection {
        word_at_cursor(buffer)
    } else {
        selected
    };
    let math = crate::snippets::context::eval_context(
        "math() and not comment()",
        &buffer.rope,
        range.start,
    );
    let (before, after) = match action {
        Action::Bold if math => (r"\mathbf{", "}"),
        Action::Italic if math => (r"\mathit{", "}"),
        Action::TextColor if math => (r"{\color{red}", "}"),
        Action::Bold => (r"\textbf{", "}"),
        Action::Italic => (r"\textit{", "}"),
        Action::TextColor => (r"\textcolor{red}{", "}"),
        _ => return,
    };
    if action != Action::TextColor
        && let Some((outer, inner)) = enclosing(buffer, &range, before, after)
    {
        let content = buffer.rope.slice(inner.clone()).to_string();
        let translate =
            |position: usize| position.clamp(inner.start, inner.end) - inner.start + outer.start;
        let cursor = translate(buffer.cursor);
        let anchor = buffer.selection.map(translate);
        buffer.replace(outer, &content);
        buffer.move_to(cursor, false);
        if has_selection {
            buffer.selection = anchor.filter(|&anchor| anchor != cursor);
        }
        return;
    }
    let content = buffer.rope.slice(range.clone()).to_string();
    buffer.replace(range.clone(), &format!("{before}{content}{after}"));
    if action == Action::TextColor {
        let start = range.start + before.find("red").unwrap();
        buffer.move_to(start, false);
        buffer.move_to(start + "red".len(), true);
    } else {
        let start = range.start + before.chars().count();
        buffer.move_to(start, false);
        buffer.move_to(start + content.chars().count(), !content.is_empty());
    }
}

fn word_at_cursor(buffer: &DocumentBuffer) -> Range<usize> {
    let mut start = buffer.cursor;
    let mut end = start;
    while start > 0 && word_class(buffer.rope.char(start - 1)) == 1 {
        start -= 1;
    }
    while buffer
        .rope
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
    let text = buffer.rope.to_string();
    let start = buffer.rope.char_to_byte(range.start);
    let end = buffer.rope.char_to_byte(range.end);
    let ranges = |opening: usize, closing: usize| {
        let inner_start = opening + before.len();
        let outer_end = closing + after.len();
        (start >= inner_start && end <= closing || start == opening && end == outer_end).then(
            || {
                (
                    buffer.rope.byte_to_char(opening)..buffer.rope.byte_to_char(outer_end),
                    buffer.rope.byte_to_char(inner_start)..buffer.rope.byte_to_char(closing),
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
        let closing = if after == "}" {
            let mut depth = 1;
            text[inner_start..]
                .char_indices()
                .find_map(|(offset, character)| {
                    let index = inner_start + offset;
                    if escaped(&text, index) {
                        return None;
                    }
                    match character {
                        '{' => depth += 1,
                        '}' => depth -= 1,
                        _ => {}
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

fn escaped(text: &str, byte: usize) -> bool {
    text.as_bytes()[..byte]
        .iter()
        .rev()
        .take_while(|&&value| value == b'\\')
        .count()
        % 2
        != 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn math_selection_uses_math_commands() {
        for (action, expected) in [
            (Action::Bold, r"$\mathbf{x}$"),
            (Action::Italic, r"$\mathit{x}$"),
            (Action::TextColor, r"${\color{red}x}$"),
        ] {
            let mut b = DocumentBuffer::new(None, BufferKind::Tex, "$x$");
            b.move_to(1, false);
            b.move_to(2, true);
            format(&mut b, action, &Default::default());
            assert_eq!(b.rope.to_string(), expected);
        }
    }
    #[test]
    fn mouse_selection_operators() {
        for op in ["y", "c", "d", ">"] {
            let mut b = DocumentBuffer::new(None, BufferKind::Tex, "abc");
            b.move_to(2, true);
            let mut vim = VimKeyHandler::default();
            vim.pointer_selection(&mut b, true);
            vim.handle(&Event::Text(op.into()), &mut b, &Default::default());
            assert_eq!(
                b.rope.to_string(),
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
        let mut b = DocumentBuffer::new(None, BufferKind::Tex, "alpha\nbeta");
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
        assert_eq!(b.rope.to_string(), "\nbeta");
        b.undo();
        assert_eq!(b.rope.to_string(), "alpha\nbeta");
        config.snippets_enabled = false;
        vim.mode = VimMode::Visual;
        vim.handle(&tab, &mut b, &config);
        assert!(b.rope.to_string().starts_with("    alpha"));
        assert!(b.snippet_session.stashed_visual.is_none());
    }
    #[test]
    fn formatting_toggles_with_character_based_selections() {
        let config = Config::default();
        let mut buffer = DocumentBuffer::new(None, BufferKind::Tex, "α \\beta");
        buffer.move_to(2, false);
        buffer.move_to(buffer.len(), true);
        format(&mut buffer, Action::Bold, &config);
        assert_eq!(buffer.rope.to_string(), "α \\textbf{\\beta}");
        format(&mut buffer, Action::Bold, &config);
        assert_eq!(buffer.rope.to_string(), "α \\beta");
        assert_eq!(buffer.selected(), 2..7);
        format(&mut buffer, Action::TextColor, &config);
        assert_eq!(buffer.rope.slice(buffer.selected()).to_string(), "red");
    }

    #[test]
    fn vim_commands_dispatch_and_reindent() {
        let config = Config::default();
        let mut vim = VimKeyHandler::default();
        let mut buffer =
            DocumentBuffer::new(None, BufferKind::Tex, "\\begin{align}\nx\n\\end{align}");
        for command in ["g", "g", "=", "G", ":settings"] {
            vim.handle(&Event::Text(command.into()), &mut buffer, &config);
        }
        assert_eq!(
            buffer.rope.to_string(),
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
