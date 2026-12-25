//! Vim mode.
//!
//! The idea: a command of Vim is a sentence, `d2w`: verb, count and target. The keys
//! gather until the sentence is complete; the target becomes a range, and the verb acts
//! on it. So a new motion already serves all the verbs. A `:` command gives back an
//! `Action`, the same as the menu.
//!
//! In: keys. Out: the text changed, the cursor and the mode.
use crate::modules::Module;
use egui::{Event, ImeEvent, Key};
use std::ops::Range;

use super::{
    buffer::DocumentBuffer,
    keymap::{
        Action, KeyHandler, Outcome, adjacent, insert_input, move_boundary, replace_text,
        word_backward, word_class, word_end, word_forward,
    },
};
use crate::config::Config;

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
    pub(super) registers: std::collections::HashMap<char, (String, bool)>,
    yank: Option<String>,
    pub(super) register: String,
    register_linewise: bool,
    last_search: String,
    /// The events of the command being typed, and the ones of the last that changed the
    /// text.
    recording: Vec<Event>,
    last_change: Vec<Event>,
    changed: bool,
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

    pub(super) fn submit(&mut self, buffer: &mut DocumentBuffer) -> Outcome {
        self.mode = VimMode::Normal;
        let command = std::mem::take(&mut self.command);
        if self.searching {
            if command.is_empty() {
                return Outcome::Handled;
            }
            self.last_search.clone_from(&command);
            let Some(found) = search(buffer, &command, true) else {
                return Outcome::SearchMiss(command);
            };
            buffer.move_to(found, false);
            return Outcome::Handled;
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
            && matches!(
                character,
                'h' | 'j' | 'k' | 'l' | 'w' | 'b' | 'e' | '{' | '}' | 'n' | 'N'
            ) {
            self.count.max(1)
        } else {
            1
        };
        if self.quick_edit(character, buffer) {
            self.clear_pending();
            return;
        }
        for _ in 0..repeats {
            self.execute_character(character, buffer, config);
        }
        if self.pending.is_empty() {
            self.clear_pending();
        }
    }

    /// Edits of a single key, plus the character `r` waits for.
    fn quick_edit(&mut self, character: char, buffer: &mut DocumentBuffer) -> bool {
        if self.mode == VimMode::Visual {
            return false;
        }
        let cursor = buffer.cursor;
        let line = buffer.line();
        let line_start = buffer.rope().line_to_char(line);
        let line_end = buffer.line_end(line);
        let count = self.count.max(1);
        let ahead = cursor..(cursor + count).min(line_end);
        if self.pending == "r" {
            if ahead.len() == count {
                buffer.replace(ahead, &character.to_string().repeat(count));
                buffer.move_to(cursor + count - 1, false);
            }
            return true;
        }
        if !self.pending.is_empty() {
            return false;
        }
        match character {
            'x' => self.apply_operator(buffer, "d", ahead),
            'X' => {
                let start = cursor.saturating_sub(count).max(line_start);
                self.apply_operator(buffer, "d", start..cursor);
            }
            's' => self.apply_operator(buffer, "c", ahead),
            'D' => self.apply_operator(buffer, "d", cursor..line_end),
            'C' => self.apply_operator(buffer, "c", cursor..line_end),
            'S' => self.apply_operator(buffer, "c", first_text(buffer, line)..line_end),
            'A' | 'I' => {
                let target = if character == 'A' {
                    line_end
                } else {
                    first_text(buffer, line)
                };
                buffer.move_to(target, false);
                self.mode = VimMode::Insert;
            }
            '~' => {
                let toggled: String = buffer
                    .rope()
                    .slice(ahead.clone())
                    .chars()
                    .flat_map(|c| -> Vec<char> {
                        if c.is_lowercase() {
                            c.to_uppercase().collect()
                        } else {
                            c.to_lowercase().collect()
                        }
                    })
                    .collect();
                let end = ahead.start + toggled.chars().count();
                buffer.replace(ahead, &toggled);
                buffer.move_to(end, false);
            }
            'J' => {
                for _ in 0..count.max(2) - 1 {
                    let line = buffer.line();
                    if line + 1 >= buffer.rope().len_lines() {
                        break;
                    }
                    let end = buffer.line_end(line);
                    let next = first_text(buffer, line + 1);
                    let next_is_empty = next == buffer.line_end(line + 1);
                    buffer.replace(end..next, if next_is_empty { "" } else { " " });
                    buffer.move_to(end, false);
                }
            }
            _ => return false,
        }
        true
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
            'G' => {
                let last = buffer.rope().len_lines() - 1;
                let line = self.count.checked_sub(1).unwrap_or(last).min(last);
                buffer.move_to(buffer.rope().line_to_char(line), visual);
            }
            '^' => buffer.move_to(first_text(buffer, buffer.line()), visual),
            '{' | '}' => buffer.move_to(paragraph(buffer, character == '}'), visual),
            '%' => {
                if let Some(target) = matching_bracket(buffer) {
                    buffer.move_to(target, visual);
                }
            }
            'n' | 'N' => {
                if let Some(found) = search(buffer, &self.last_search, character == 'n') {
                    buffer.move_to(found, visual);
                }
            }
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
            'r' if !visual => self.pending = "r",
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

    /// Does the event and keeps it, so that `.` repeats the last change.
    fn handle(&mut self, event: &Event, buffer: &mut DocumentBuffer, config: &Config) -> Outcome {
        let idle = |vim: &Self| vim.mode == VimMode::Normal && vim.showcmd.is_empty();
        let text = match event {
            Event::Text(text) => text.as_str(),
            _ => "",
        };
        let starts_command = idle(self);
        if starts_command && text == "." {
            for past in self.last_change.clone() {
                self.dispatch(&past, buffer, config);
            }
            return Outcome::Handled;
        }
        if starts_command {
            self.recording.clear();
            self.changed = false;
        }
        let before = buffer.rope().clone();
        let outcome = self.dispatch(event, buffer, config);
        self.recording.push(event.clone());
        let redo = matches!(event, Event::Key { key: Key::R, modifiers, .. } if modifiers.ctrl);
        self.changed |=
            !buffer.same_revision(&before) && !(starts_command && (text == "u" || redo));
        if idle(self) && self.changed {
            self.last_change = std::mem::take(&mut self.recording);
            self.changed = false;
        }
        outcome
    }

    fn allows_formatting(&self) -> bool {
        matches!(self.mode, VimMode::Insert | VimMode::Visual)
    }
}

impl VimKeyHandler {
    fn dispatch(&mut self, event: &Event, buffer: &mut DocumentBuffer, config: &Config) -> Outcome {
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
            let is_moving = matches!(self.mode, VimMode::Normal | VimMode::Visual);
            if is_moving && modifiers.ctrl && matches!(key, Key::B | Key::D | Key::U) {
                self.clear_pending();
                let page = self.page_rows.max(2) as isize;
                let rows = match key {
                    Key::B => -page,
                    Key::D => page / 2,
                    _ => -page / 2,
                };
                buffer.vertical(rows, self.mode == VimMode::Visual);
                return Outcome::Handled;
            }
            if *key == Key::Tab
                && !modifiers.ctrl
                && !modifiers.alt
                && matches!(self.mode, VimMode::Visual | VimMode::Normal)
            {
                self.clear_pending();
                if self.mode == VimMode::Visual
                    && config.has(Module::Snippets)
                    && buffer.kind == super::buffer::BufferKind::Document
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
}

/// The first character of a line that is not indentation.
fn first_text(buffer: &DocumentBuffer, line: usize) -> usize {
    let start = buffer.rope().line_to_char(line);
    let end = buffer.line_end(line);
    (start..end)
        .find(|&at| !buffer.rope().char(at).is_whitespace())
        .unwrap_or(end)
}

/// The next occurrence from the cursor on, going around the document.
fn search(buffer: &DocumentBuffer, query: &str, forward: bool) -> Option<usize> {
    if query.is_empty() {
        return None;
    }
    let text = buffer.rope().to_string();
    let found = if forward {
        let start = buffer
            .rope()
            .char_to_byte(adjacent(buffer, buffer.cursor, true));
        text[start..]
            .find(query)
            .map(|index| start + index)
            .or_else(|| text.find(query))
    } else {
        let end = buffer.rope().char_to_byte(buffer.cursor);
        text[..end].rfind(query).or_else(|| text.rfind(query))
    };
    found.map(|index| buffer.rope().byte_to_char(index))
}

/// The blank line that ends the paragraph in the given direction.
fn paragraph(buffer: &DocumentBuffer, forward: bool) -> usize {
    let blank = |line: &usize| first_text(buffer, *line) == buffer.line_end(*line);
    let line = buffer.line();
    let last = buffer.rope().len_lines() - 1;
    let target = if forward {
        (line..=last).skip_while(blank).find(blank)
    } else {
        (0..=line).rev().skip_while(blank).find(blank)
    };
    match target {
        Some(line) => buffer.rope().line_to_char(line),
        None if forward => buffer.len(),
        None => 0,
    }
}

/// The pair of the first bracket from the cursor on in this line.
fn matching_bracket(buffer: &DocumentBuffer) -> Option<usize> {
    const PAIRS: [(char, char); 3] = [('(', ')'), ('[', ']'), ('{', '}')];
    let rope = buffer.rope();
    let start = (buffer.cursor..buffer.line_end(buffer.line())).find(|&at| {
        let c = rope.char(at);
        PAIRS.iter().any(|&(open, close)| c == open || c == close)
    })?;
    let bracket = rope.char(start);
    let (open, close) = *PAIRS
        .iter()
        .find(|&&(open, close)| bracket == open || bracket == close)?;
    let mut depth = 0;
    let mut closes = |at: &usize| {
        let c = rope.char(*at);
        if c == bracket {
            depth += 1;
        } else if c == open || c == close {
            depth -= 1;
        }
        depth == 0
    };
    if bracket == open {
        (start..buffer.len()).find(|at| closes(at))
    } else {
        (0..=start).rev().find(|at| closes(at))
    }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::buffer::BufferKind;

    /// Types `keys`, in which `<` stands for Escape, and marks the cursor with `|`.
    fn after(text: &str, keys: &str) -> String {
        let config = Config::default();
        let mut buffer = DocumentBuffer::new(None, BufferKind::Document, text);
        let mut vim = VimKeyHandler::default();
        for key in keys.chars() {
            let event = match key {
                '<' => Event::Key {
                    key: Key::Escape,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Default::default(),
                },
                _ => Event::Text(key.to_string()),
            };
            vim.handle(&event, &mut buffer, &config);
        }
        let mut result = buffer.rope().to_string();
        result.insert(buffer.rope().char_to_byte(buffer.cursor), '|');
        result
    }

    #[test]
    fn one_key_edits() {
        for (text, keys, expected) in [
            ("ação", "lx", "a|ão"),
            ("ação", "3x", "|o"),
            ("ação", "$2X", "aç|"),
            ("um dois", "wD", "um |"),
            ("um dois", "wCtrês<", "um três|"),
            ("  um", "Ie <", "  e |um"),
            ("um", "A!<", "um!|"),
            ("  um dois", "Sx<", "  x|"),
            ("ção", "~", "Ç|ão"),
            ("casa", "2rê", "ê|êsa"),
            ("casa", "9rê", "|casa"),
            ("um\r\n  dois\r\ntrês", "3J", "um dois| três"),
        ] {
            assert_eq!(after(text, keys), expected, "{keys}");
        }
    }

    #[test]
    fn motions_and_search() {
        for (text, keys, expected) in [
            ("a\nb\nc\nd", "3G", "a\nb\n|c\nd"),
            ("a\nb\nc", "9G", "a\nb\n|c"),
            ("  ç", "$^", "  |ç"),
            ("a\n\nb", "}", "a\n|\nb"),
            ("a\n\nb", "G{", "a\n|\nb"),
            (r"\f{a{b}}", "%", r"\f{a{b}|}"),
            (r"\f{a{b}}", "%%", r"\f|{a{b}}"),
        ] {
            assert_eq!(after(text, keys), expected, "{keys}");
        }
    }

    #[test]
    fn dot_repeats_the_last_change() {
        for (text, keys, expected) in [
            ("abcdef", "2x.", "|ef"),
            ("um dois três", "cwx <.", "x x |três"),
            ("a\nb", "A;<j.", "a;\nb;|"),
            ("abc", "xu.", "|bc"),
        ] {
            assert_eq!(after(text, keys), expected, "{keys}");
        }
    }
}
