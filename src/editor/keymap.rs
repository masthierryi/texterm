use egui::{Event, ImeEvent, Key, Modifiers};
use std::ops::Range;

use super::buffer::{BufferKind, DocumentBuffer};
use crate::{config::Config, i18n::Strings};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Ai,
    Git,
    InlineTrigger,
    InlineAccept,
    SetMain,
    ClearMain,
    Save,
    Open,
    Compile,
    TogglePdf,
    LiveStrip,
    TogglePreview,
    Snippets,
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
    Problems,
    EnableSnippets,
    Guide,
    About,
    PdfRef,
    ToggleRender,
    KeyRef,
    DraftRun,
    CleanBuild,
    CleanAuxRebuild,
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
    GettingStarted,
    ToggleTabs,
    Cheatsheets,
}

impl Action {
    pub fn label(self, strings: &Strings) -> &str {
        match self {
            Self::Ai => &strings.ai_assistant,
            Self::Git => &strings.git_title,
            Self::InlineTrigger => &strings.ai_trigger,
            Self::InlineAccept => &strings.ai_accept,
            Self::SetMain => &strings.set_main,
            Self::ClearMain => &strings.clear_main,
            Self::Save => &strings.save,
            Self::Open => &strings.open,
            Self::Compile => &strings.compile,
            Self::TogglePdf => &strings.toggle_pdf,
            Self::LiveStrip => "Live preview strip",
            Self::TogglePreview => &strings.toggle_preview,
            Self::Snippets => &strings.edit_snippets,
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
            Self::Problems => &strings.problems,
            Self::EnableSnippets => &strings.enable_snippets,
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
            Self::GettingStarted => &strings.hints_title,
            Self::ToggleTabs => &strings.toggle_tabs,
            Self::Cheatsheets => &strings.cheatsheets,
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
fn replace_text(buffer: &mut DocumentBuffer, text: &str) {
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

fn insert_input(event: &Event, buffer: &mut DocumentBuffer, config: &Config) -> Outcome {
    match event {
        Event::Text(text) => buffer.type_text(text, config),
        Event::Paste(text) | Event::Ime(ImeEvent::Commit(text)) => {
            buffer.insert(text, config.indent_width);
        }
        Event::Copy | Event::Cut => {
            let range = buffer.selected();
            if range.is_empty() {
                return Outcome::Handled;
            }
            let copied = buffer.rope().slice(range.clone()).to_string();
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
    showcmd: String,
    count: usize,
    find: Option<char>,
    named: Option<char>,
    registers: std::collections::HashMap<char, (String, bool)>,
    yank: Option<String>,
    register: String,
    register_linewise: bool,
    pub page_rows: usize,
}

impl VimKeyHandler {
    pub fn pointer_selection(&mut self, b: &mut DocumentBuffer, dragging: bool) {
        b.snippet_session = Default::default();
        self.clear_pending();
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
        self.clear_pending();
    }

    fn submit(&mut self, buffer: &mut DocumentBuffer) -> Outcome {
        self.mode = VimMode::Normal;
        let command = std::mem::take(&mut self.command);
        if self.searching {
            if command.is_empty() {
                return Outcome::Handled;
            }
            let text = buffer.rope().to_string();
            let start = buffer
                .rope()
                .char_to_byte(adjacent(buffer, buffer.cursor, true));
            if let Some(index) = text[start..]
                .find(&command)
                .map(|index| start + index)
                .or_else(|| text.find(&command))
            {
                buffer.move_to(buffer.rope().byte_to_char(index), false);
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
            "ai" => Outcome::Action(Action::Ai),
            "git" => Outcome::Action(Action::Git),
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

    pub fn pending_command(&self) -> Option<&str> {
        (!self.showcmd.is_empty() && matches!(self.mode, VimMode::Normal | VimMode::Visual))
            .then_some(self.showcmd.as_str())
    }

    fn clear_pending(&mut self) {
        self.showcmd.clear();
        self.pending = "";
        self.find = None;
        self.count = 0;
        self.named = None;
    }

    fn save_register(&mut self, yank: bool) {
        if let Some(name) = self.named {
            self.registers
                .insert(name, (self.register.clone(), self.register_linewise));
        }
        if yank {
            self.yank = Some(self.register.clone());
        }
    }

    fn command_character(&mut self, character: char, buffer: &mut DocumentBuffer, config: &Config) {
        self.showcmd.push(character);
        if let Some(motion) = self.find.take() {
            let cursor = buffer.cursor;
            let forward = matches!(motion, 'f' | 't');
            let start = buffer.rope().line_to_char(buffer.line());
            let end = buffer.line_end(buffer.line());
            let mut positions: Box<dyn Iterator<Item = usize>> = if forward {
                Box::new(cursor + 1..end)
            } else {
                Box::new((start..cursor).rev())
            };
            if let Some(at) = positions.find(|&pos| {
                if buffer.rope().char(pos) != character {
                    return false;
                }
                self.count = self.count.saturating_sub(1);
                self.count == 0
            }) {
                let at = match motion {
                    't' => at - 1,
                    'T' => at + 1,
                    _ => at,
                };
                if matches!(self.pending, "c" | "d" | "y") {
                    let range = if forward { cursor..at + 1 } else { at..cursor };
                    self.apply_operator(buffer, self.pending, range);
                } else {
                    buffer.move_to(at, self.mode == VimMode::Visual);
                }
            }
            self.clear_pending();
            return;
        }
        if self.pending == "\"" {
            if character.is_ascii_alphanumeric() || matches!(character, '+' | '*' | '"') {
                self.named = Some(character);
                self.pending = "";
            } else {
                self.clear_pending();
            }
            return;
        }
        if self.pending.is_empty() && character == '"' {
            self.pending = "\"";
            return;
        }
        if matches!(self.pending, "" | "d" | "c" | "y" | ">") {
            if let Some(digit) = character.to_digit(10)
                && (digit != 0 || self.count != 0)
            {
                self.count = (self.count * 10 + digit as usize).min(9999);
                return;
            }
            if matches!(character, 'f' | 't' | 'F' | 'T') {
                self.find = Some(character);
                return;
            }
        }
        if matches!(character, 'p' | 'P')
            && let Some(name) = self.named
        {
            let Some((text, linewise)) = self.registers.get(&name) else {
                self.clear_pending();
                return;
            };
            self.register = text.clone();
            self.register_linewise = *linewise;
        }
        let repeats = if self.pending.is_empty()
            && matches!(character, 'h' | 'j' | 'k' | 'l' | 'w' | 'b' | 'e')
        {
            self.count.max(1)
        } else {
            1
        };
        for _ in 0..repeats {
            self.execute_character(character, buffer, config);
        }
        if self.pending.is_empty() {
            self.clear_pending();
        }
    }

    fn apply_operator(&mut self, buffer: &mut DocumentBuffer, pending: &str, range: Range<usize>) {
        if !range.is_empty() {
            self.register_linewise = false;
            self.register = buffer.rope().slice(range.clone()).to_string();
            self.save_register(pending.starts_with('y'));
            if !pending.starts_with('y') {
                buffer.replace(range.clone(), "");
            }
        }
        buffer.move_to(range.start, false);
        if pending.starts_with('c') {
            self.mode = VimMode::Insert;
        }
    }

    fn execute_character(&mut self, character: char, buffer: &mut DocumentBuffer, config: &Config) {
        let visual = self.mode == VimMode::Visual;
        let cursor = buffer.cursor;
        let pending = std::mem::take(&mut self.pending);
        if (visual && pending == "g" && character == 'c') || (pending == "gc" && character == 'c') {
            buffer.comment();
            self.mode = VimMode::Normal;
            return;
        }
        if pending.is_empty() && character == 'z' {
            self.pending = "z";
            return;
        }
        if pending == "z" {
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
                    let line = self
                        .count
                        .saturating_sub(1)
                        .min(buffer.rope().len_lines() - 1);
                    buffer.move_to(buffer.rope().line_to_char(line), false);
                    return;
                }
                ("=", 'G') => {
                    buffer.smart_reindent(
                        buffer.rope().line_to_char(buffer.line())..buffer.len(),
                        config.indent_width,
                    );
                    return;
                }
                (">", '>') => {
                    let line = buffer.line();
                    let start = buffer.rope().line_to_char(line);
                    buffer.move_to(start, false);
                    buffer.move_to(
                        buffer.line_end(
                            (line + self.count.max(1) - 1).min(buffer.rope().len_lines() - 1),
                        ),
                        true,
                    );
                    buffer.indent(config.indent_width, false);
                    buffer.move_to(start + config.indent_width, false);
                    return;
                }
                ("c", 'c') => {
                    let start = buffer.rope().line_to_char(buffer.line());
                    let end = buffer.line_end(
                        (buffer.line() + self.count.max(1) - 1).min(buffer.rope().len_lines() - 1),
                    );
                    self.apply_operator(buffer, "c", start..end);
                    return;
                }
                ("d", 'd') | ("y", 'y') => {
                    let last =
                        (buffer.line() + self.count.max(1) - 1).min(buffer.rope().len_lines() - 1);
                    let range =
                        buffer.rope().line_to_char(buffer.line())..buffer.line_range(last).end;
                    self.register_linewise = true;
                    self.register = format!(
                        "{}{}",
                        buffer.rope().slice(range.start..buffer.line_end(last)),
                        buffer.newline()
                    );
                    self.save_register(character == 'y');
                    if character == 'd' {
                        let start = if range.end == buffer.len()
                            && buffer.line() > 0
                            && range.end == buffer.line_end(last)
                        {
                            buffer.line_end(buffer.line() - 1)
                        } else {
                            range.start
                        };
                        buffer.replace(start..range.end, "");
                    }
                    return;
                }
                ("d" | "y" | "c", 'i' | 'a') => {
                    self.pending = match (pending, character) {
                        ("d", 'i') => "di",
                        ("d", _) => "da",
                        ("c", 'i') => "ci",
                        ("c", _) => "ca",
                        ("y", 'i') => "yi",
                        _ => "ya",
                    };
                    return;
                }
                ("d" | "y" | "c" | "di" | "da" | "ci" | "ca" | "yi" | "ya", _) => {
                    let range = if pending.len() == 2 {
                        text_object(buffer, character, pending.ends_with('a'))
                    } else {
                        match character {
                            'w' => Some(
                                cursor
                                    ..(0..self.count.max(1))
                                        .fold(cursor, |pos, _| word_forward(buffer, pos)),
                            ),
                            'b' => Some(word_backward(buffer, cursor)..cursor),
                            'e' => Some(cursor..(word_end(buffer, cursor) + 1).min(buffer.len())),
                            '$' => Some(cursor..buffer.line_end(buffer.line())),
                            '0' => Some(buffer.rope().line_to_char(buffer.line())..cursor),
                            _ => None,
                        }
                    };
                    if let Some(range) = range {
                        self.apply_operator(buffer, pending, range);
                    }
                    return;
                }
                _ => {}
            }
        }
        match character {
            'h' => buffer.move_to(
                adjacent(buffer, cursor, false).max(buffer.rope().line_to_char(buffer.line())),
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
            '0' => buffer.move_to(buffer.rope().line_to_char(buffer.line()), visual),
            '$' => buffer.move_to(buffer.line_end(buffer.line()), visual),
            'G' => buffer.move_to(
                buffer.rope().line_to_char(buffer.rope().len_lines() - 1),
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
                buffer.move_to(buffer.rope().line_to_char(line), false);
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
                        let start = buffer.rope().line_to_char(buffer.line());
                        let indent: String = buffer
                            .rope()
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
                    self.register_linewise = self.linewise;
                    self.register = buffer.rope().slice(range.clone()).to_string();
                    if self.linewise && !self.register.ends_with('\n') {
                        self.register.push_str(buffer.newline());
                    }
                    self.save_register(character == 'y');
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
            '>' if !visual => self.pending = ">",
            '=' if !visual => self.pending = "=",
            'c' if !visual => self.pending = "c",
            'd' if !visual => self.pending = "d",
            'y' if !visual => self.pending = "y",
            'p' | 'P' if !visual && !self.register.is_empty() => {
                if !self.register_linewise {
                    let at = if character == 'P' {
                        cursor
                    } else {
                        adjacent(buffer, cursor, true).min(buffer.line_end(buffer.line()))
                    };
                    buffer.replace(at..at, &self.register);
                    buffer.move_to(adjacent(buffer, buffer.cursor, false), false);
                    return;
                }
                if character == 'P' {
                    let at = buffer.rope().line_to_char(buffer.line());
                    buffer.replace(at..at, &self.register);
                    buffer.move_to(at, false);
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
            if *key == Key::Insert && self.mode != VimMode::Command {
                if !matches!(event, Event::Key { repeat: true, .. }) {
                    self.clear_pending();
                    self.mode = if self.mode == VimMode::Insert {
                        VimMode::Replace
                    } else {
                        VimMode::Insert
                    };
                }
                return Outcome::Handled;
            }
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
                self.clear_pending();
                buffer.snippet_session = Default::default();
            }
            if matches!(key, Key::Home | Key::End)
                && matches!(self.mode, VimMode::Normal | VimMode::Visual)
            {
                if modifiers.shift {
                    self.mode = VimMode::Visual;
                }
                move_boundary(
                    buffer,
                    *key,
                    modifiers.ctrl || modifiers.mac_cmd,
                    self.mode == VimMode::Visual,
                );
                return Outcome::Handled;
            }
            if self.mode == VimMode::Normal && modifiers.ctrl && *key == Key::B {
                self.clear_pending();
                buffer.vertical(-(self.page_rows.max(1) as isize), false);
                return Outcome::Handled;
            }
            if *key == Key::Tab
                && !modifiers.ctrl
                && !modifiers.alt
                && matches!(self.mode, VimMode::Visual | VimMode::Normal)
            {
                self.clear_pending();
                if self.mode == VimMode::Visual
                    && config.snippets_enabled
                    && buffer.kind == super::buffer::BufferKind::Tex
                    && !modifiers.shift
                {
                    let mut range = buffer.selected();
                    if self.linewise {
                        range.start = buffer
                            .rope()
                            .line_to_char(buffer.rope().char_to_line(range.start));
                        range.end = buffer.line_end(buffer.rope().char_to_line(range.end));
                    } else if range.is_empty() {
                        range.end = adjacent(buffer, range.start, true);
                    }
                    buffer.snippet_session.stashed_visual =
                        Some(buffer.rope().slice(range.clone()).to_string());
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
                replace_text(buffer, text);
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
                        replace_text(buffer, &character.to_string());
                    } else {
                        self.command_character(character, buffer, config);
                    }
                }
                if let Some(text) = self.yank.take() {
                    return Outcome::Copy(text);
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

fn move_boundary(b: &mut DocumentBuffer, key: Key, document: bool, extend: bool) {
    let to = match (key == Key::Home, document) {
        (true, true) => 0,
        (false, true) => b.len(),
        (true, false) => b.rope().line_to_char(b.line()),
        (false, false) => b.line_end(b.line()),
    };
    b.move_to(to, extend);
}

fn text_object(b: &DocumentBuffer, object: char, around: bool) -> Option<Range<usize>> {
    let cursor = b.cursor;
    let line = b.rope().line_to_char(b.line())..b.line_end(b.line());
    if object == 'w' {
        if line.is_empty() {
            return None;
        }
        let mut start = cursor.min(line.end - 1);
        let mut end = start + 1;
        let class = word_class(b.rope().char(start));
        while start > line.start && word_class(b.rope().char(start - 1)) == class {
            start -= 1;
        }
        while end < line.end && word_class(b.rope().char(end)) == class {
            end += 1;
        }
        if around {
            let old_end = end;
            if class == 0 && end < line.end {
                let next = word_class(b.rope().char(end));
                while end < line.end && word_class(b.rope().char(end)) == next {
                    end += 1;
                }
            } else {
                while end < line.end && b.rope().char(end).is_whitespace() {
                    end += 1;
                }
            }
            if old_end == end {
                while start > line.start && b.rope().char(start - 1).is_whitespace() {
                    start -= 1;
                }
            }
        }
        return Some(start..end);
    }
    let (open, close) = match object {
        '"' | '\'' => (object, object),
        '(' | ')' => ('(', ')'),
        '[' | ']' => ('[', ']'),
        '{' | '}' => ('{', '}'),
        _ => return None,
    };
    let bounds = if open == close { line } else { 0..b.len() };
    let mut stack = Vec::new();
    let mut escaped = false;
    let offset = usize::from(!around);
    for (i, c) in b.rope().slice(bounds.clone()).chars().enumerate() {
        let pos = bounds.start + i;
        if escaped {
            escaped = false;
            continue;
        }
        if c == '\\' {
            escaped = true;
            continue;
        }
        if c == open && (open != close || stack.is_empty()) {
            stack.push(pos);
        } else if c == close
            && let Some(start) = stack.pop()
            && pos >= cursor
            && (start <= cursor || open == close)
        {
            return Some(start + offset..pos + 1 - offset);
        }
    }
    None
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

fn word_backward(buffer: &DocumentBuffer, mut index: usize) -> usize {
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

fn word_end(buffer: &DocumentBuffer, index: usize) -> usize {
    let mut index = (index + 1).min(buffer.len());
    while buffer
        .rope()
        .get_char(index)
        .is_some_and(char::is_whitespace)
    {
        index += 1;
    }
    if let Some(character) = buffer.rope().get_char(index) {
        let class = word_class(character);
        while buffer
            .rope()
            .get_char(index + 1)
            .is_some_and(|c| word_class(c) == class)
        {
            index += 1;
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
    if action == Action::SmartIndent {
        let range = if selected.is_empty() {
            0..buffer.len()
        } else {
            selected
        };
        buffer.smart_reindent(range, config.indent_width);
        return None;
    }
    if buffer.kind != BufferKind::Tex {
        return None;
    }
    let has_selection = !selected.is_empty();
    let range = if !has_selection && action != Action::TextColor {
        word_at_cursor(buffer)
    } else {
        selected
    };
    let math = crate::snippets::context::eval_context(
        "math() and not comment()",
        buffer.rope(),
        range.start,
    );
    let (before, after) = match action {
        Action::Bold if math => (r"\mathbf{", "}"),
        Action::Italic if math => (r"\mathit{", "}"),
        Action::TextColor if math && has_selection => (r"{\color{red}", "}"),
        Action::Bold => (r"\textbf{", "}"),
        Action::Italic => (r"\textit{", "}"),
        Action::TextColor => (r"\textcolor{red}{", "}"),
        _ => return None,
    };
    if action != Action::TextColor
        && let Some((outer, inner)) = enclosing(buffer, &range, before, after)
    {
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
    buffer.replace(range.clone(), &format!("{before}{content}{after}"));
    if action == Action::TextColor {
        let start = range.start + before.find("red").unwrap();
        let body = range.start + before.chars().count();
        let end = buffer.cursor;
        return Some(super::snippets::Tabstops::start(
            buffer,
            start..start + "red".len(),
            vec![body..end - 1, end..end],
        ));
    } else {
        let start = range.start + before.chars().count();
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
    fn vim_mutations_and_non_editing_commands() {
        use crate::editor::buffer::MutationOrigin::*;
        let config = Config::default();
        for (keys, expected) in [
            ("dw", "ã é 🙂\r\nfim"),
            ("vld", " ã é 🙂\r\nfim"),
            ("i🙂", "🙂ç ã é 🙂\r\nfim"),
            ("R🙂", "🙂 ã é 🙂\r\nfim"),
            ("yyP", "ç ã é 🙂\r\nç ã é 🙂\r\nfim"),
        ] {
            let mut b = DocumentBuffer::new(None, BufferKind::Tex, "ç ã é 🙂\r\nfim");
            let changes = b.trace_mutations();
            let mut vim = VimKeyHandler::default();
            vim.handle(&Event::Text(keys.into()), &mut b, &config);
            assert_eq!(b.rope().to_string(), expected, "{keys}");
            assert_eq!(changes.try_recv().unwrap().0, LocalUser);
            assert!(changes.try_recv().is_err());
        }
        let mut b = DocumentBuffer::new(None, BufferKind::Tex, "ç ã é 🙂");
        let changes = b.trace_mutations();
        let mut vim = VimKeyHandler::default();
        vim.handle(&Event::Text("dw".into()), &mut b, &config);
        assert_eq!(changes.try_recv().unwrap().0, LocalUser);
        // This keymap has no dot-repeat binding. Command text is separate.
        vim.handle(&Event::Text(".:w".into()), &mut b, &config);
        assert!(matches!(vim.submit(&mut b), Outcome::Action(Action::Save)));
        assert!(changes.try_recv().is_err());
        assert_eq!(b.rope().to_string(), "ã é 🙂");
    }

    #[test]
    fn paste_ime_cut_and_delete_emit_lf_scalar_ranges() {
        let mut b = DocumentBuffer::new(None, BufferKind::Tex, "ç ã é 🙂\r\nfim");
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
            let mut b = DocumentBuffer::new(None, BufferKind::Tex, "one two");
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
            let mut b = DocumentBuffer::new(None, BufferKind::Tex, text);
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
        let mut b = DocumentBuffer::new(None, BufferKind::Tex, "one\r\ntwo three");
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
        let mut b = DocumentBuffer::new(None, BufferKind::Tex, "one two three");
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
                    let mut b = DocumentBuffer::new(None, BufferKind::Tex, &text);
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
                        let mut b =
                            DocumentBuffer::new(None, BufferKind::Tex, &format!("{left}{right}"));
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
        let keys = crate::keybinds::Bindings::parse(crate::keybinds::TEMPLATE).unwrap();
        let mut b = DocumentBuffer::new(None, BufferKind::Tex, "");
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
        let mut b = DocumentBuffer::new(None, BufferKind::Tex, "abc");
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
            let mut b = DocumentBuffer::new(None, BufferKind::Tex, "a\r\nword\nc");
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
            let mut b = DocumentBuffer::new(None, BufferKind::Tex, "$x$");
            b.move_to(1, false);
            b.move_to(2, true);
            format(&mut b, action, &Default::default());
            assert_eq!(b.rope().to_string(), expected);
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
        assert_eq!(b.rope().to_string(), "\nbeta");
        b.undo();
        assert_eq!(b.rope().to_string(), "alpha\nbeta");
        config.snippets_enabled = false;
        vim.mode = VimMode::Visual;
        vim.handle(&tab, &mut b, &config);
        assert!(b.rope().to_string().starts_with("    alpha"));
        assert!(b.snippet_session.stashed_visual.is_none());
    }
    #[test]
    fn formatting_toggles_with_character_based_selections() {
        let config = Config::default();
        let mut buffer = DocumentBuffer::new(None, BufferKind::Tex, "α \\beta");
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
        let mut buffer =
            DocumentBuffer::new(None, BufferKind::Tex, "\\begin{align}\nx\n\\end{align}");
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
