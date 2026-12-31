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
    keymap::{Action, KeyHandler, Outcome, adjacent, insert_input, move_boundary, replace_text},
};
use crate::config::Config;
mod motion;
mod pattern;
mod visual;
use motion::{word_backward, word_class, word_end, word_forward};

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
    block: bool,
    pointer: bool,
    column: Option<usize>,
    ignorecase: bool,
    smartcase: bool,
    pub command: String,
    pub searching: bool,
    /// The last search went up, with `?` or `#`, and `n` goes on that way.
    backward: bool,
    pending: &'static str,
    showcmd: String,
    count: usize,
    find: Option<char>,
    /// The last `f`, `t`, `F` or `T` and its character, for `;` and `,`.
    last_find: Option<(char, char)>,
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
        self.block = false;
        self.pointer = false;
        self.column = None;
        if dragging && !b.selected().is_empty() {
            self.pointer = true;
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
        self.block = false;
        self.pointer = false;
        self.column = None;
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
            let Some(found) = self.search(buffer, &command, !self.backward) else {
                return Outcome::SearchMiss(command);
            };
            buffer.move_to(found, false);
            return Outcome::Handled;
        }
        if let Some(line) = pattern::address(buffer, &command) {
            buffer.move_to(first_text(buffer, line), false);
            return Outcome::Handled;
        }
        if let Some(outcome) = self.substitute(buffer, command.trim_start()) {
            return outcome;
        }
        match command.trim() {
            "" => Outcome::Handled,
            "wq" | "x" => Outcome::Action(Action::SaveAndClose),
            "w" => Outcome::Action(Action::Save),
            "q!" => Outcome::Action(Action::ForceQuit),
            "q" => Outcome::Action(Action::CloseBuffer),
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
            s if s.starts_with("set ") => {
                let (mut ic, mut scs) = (self.ignorecase, self.smartcase);
                for option in s.split_whitespace().skip(1) {
                    match option {
                        "ignorecase" | "ic" => ic = true,
                        "noignorecase" | "noic" => ic = false,
                        "smartcase" | "scs" => scs = true,
                        "nosmartcase" | "noscs" => scs = false,
                        _ => return Outcome::UnknownCommand(command),
                    }
                }
                (self.ignorecase, self.smartcase) = (ic, scs);
                Outcome::Handled
            }
            _ => Outcome::UnknownCommand(command),
        }
    }

    /// What comes before the command being typed.
    pub fn prompt(&self) -> char {
        match (self.searching, self.backward) {
            (false, _) => ':',
            (true, false) => '/',
            (true, true) => '?',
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

    pub fn start_navigation(&mut self, buffer: &mut DocumentBuffer, shift: bool) {
        self.clear_pending();
        buffer.snippet_session = Default::default();
        if shift && self.mode == VimMode::Normal {
            self.mode = VimMode::Visual;
        }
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
        if !matches!(character, 'j' | 'k' | '0'..='9') {
            self.column = None;
        }
        self.showcmd.push(character);
        if let Some(motion) = self.find.take() {
            self.last_find = Some((motion, character));
            self.find_character(buffer, motion, character, false);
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
        if matches!(self.pending, "" | "d" | "c" | "y" | ">" | "<") {
            if matches!(character, ';' | ',') {
                if let Some((motion, target)) = self.last_find {
                    let motion = match (character, motion.is_lowercase()) {
                        (';', _) => motion,
                        (_, true) => motion.to_ascii_uppercase(),
                        (_, false) => motion.to_ascii_lowercase(),
                    };
                    self.find_character(buffer, motion, target, true);
                }
                self.clear_pending();
                return;
            }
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
        let repeat = self.pending.is_empty() && "hjklwbe{}nN*#".contains(character);
        let repeats = if repeat { self.count.max(1) } else { 1 };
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

    /// `f`, `t`, `F` and `T`. Again, `t` skips the character it already stopped before.
    fn find_character(&mut self, b: &mut DocumentBuffer, motion: char, target: char, again: bool) {
        let cursor = b.cursor;
        let forward = matches!(motion, 'f' | 't');
        let skipped = usize::from(again && matches!(motion, 't' | 'T'));
        let start = b.rope().line_to_char(b.line());
        let mut positions: Box<dyn Iterator<Item = usize>> = if forward {
            Box::new(cursor + 1 + skipped..b.line_end(b.line()))
        } else {
            Box::new((start..cursor.saturating_sub(skipped)).rev())
        };
        let mut left = self.count.max(1);
        let Some(at) = positions.find(|&pos| {
            left -= usize::from(b.rope().char(pos) == target);
            left == 0
        }) else {
            return;
        };
        let at = match motion {
            't' => at - 1,
            'T' => at + 1,
            _ => at,
        };
        if matches!(self.pending, "c" | "d" | "y") {
            let range = if forward { cursor..at + 1 } else { at..cursor };
            self.apply_operator(b, self.pending, range);
        } else {
            b.move_to(at, self.mode == VimMode::Visual);
        }
    }

    /// `dd`, `dj`, `dG`: whole lines, with both ends.
    fn apply_to_lines(&mut self, b: &mut DocumentBuffer, verb: &str, [first, last]: [usize; 2]) {
        let range = b.line_range(first).start..b.line_range(last).end;
        self.register_linewise = true;
        self.register = format!(
            "{}{}",
            b.rope().slice(range.start..b.line_end(last)),
            b.newline()
        );
        self.save_register(verb == "y");
        match verb {
            "c" => {
                b.replace(range.start..b.line_end(last), "");
                self.mode = VimMode::Insert;
            }
            "d" => {
                let is_end = range.end == b.len() && range.end == b.line_end(last);
                let start = match first > 0 && is_end {
                    true => b.line_end(first - 1),
                    false => range.start,
                };
                b.replace(start..range.end, "");
            }
            _ => b.move_to(b.cursor.min(range.end), false),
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
                let toggled = visual::toggle(buffer, ahead.clone());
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
            let line = buffer.line();
            let count = self.count.max(1);
            let last = (line + count - 1).min(buffer.rope().len_lines() - 1);
            let start = buffer.line_range(line).start;
            let end = pattern::last_line(buffer).max(line);
            let lines = match character {
                'j' => (line + count <= end).then_some([line, line + count]),
                'k' => line.checked_sub(count).map(|first| [first, line]),
                'G' => {
                    let target = self.count.checked_sub(1).unwrap_or(end).min(end);
                    Some([line.min(target), line.max(target)])
                }
                _ if pending.starts_with(character) => Some([line, last]),
                _ => None,
            };
            match (pending, character) {
                (">" | "<", _) => {
                    if let Some([first, last]) = lines {
                        buffer.move_to(buffer.rope().line_to_char(first), false);
                        buffer.move_to(buffer.line_end(last), true);
                        buffer.indent_lines(config.indent_width, pending == "<");
                        buffer.move_to(first_text(buffer, first), false);
                    }
                    return;
                }
                ("g", 'c') => {
                    self.pending = "gc";
                    return;
                }
                ("g", 'g') => {
                    let line = (count - 1).min(buffer.rope().len_lines() - 1);
                    buffer.move_to(buffer.rope().line_to_char(line), false);
                    return;
                }
                ("=", 'G') => {
                    buffer.smart_reindent(start..buffer.len(), config.indent_width);
                    return;
                }
                ("c", 'c') => {
                    self.apply_operator(buffer, "c", start..buffer.line_end(last));
                    return;
                }
                ("d" | "y", 'd' | 'y' | 'j' | 'k' | 'G') | ("c", 'j' | 'k' | 'G') => {
                    if let Some(lines) = lines {
                        self.apply_to_lines(buffer, pending, lines);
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
                            '{' | '}' => Some(paragraphs(buffer, count, character == '}')),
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
            'l' => buffer.move_to((cursor + 1).min(motion::last(buffer)), visual),
            'j' | 'k' => {
                let col = *self.column.get_or_insert_with(|| buffer.column());
                buffer.vertical(if character == 'j' { 1 } else { -1 }, visual);
                let start = buffer.line_range(buffer.line()).start;
                buffer.move_to(start.saturating_add(col).min(motion::last(buffer)), visual);
            }
            'w' | 'e' => {
                let at = if character == 'w' {
                    word_forward(buffer, cursor)
                } else {
                    word_end(buffer, cursor)
                };
                buffer.move_to(at, visual);
                buffer.move_to(buffer.cursor.min(motion::last(buffer)), visual);
            }
            'b' => buffer.move_to(word_backward(buffer, cursor), visual),
            '0' => buffer.move_to(buffer.rope().line_to_char(buffer.line()), visual),
            '$' => buffer.move_to(buffer.line_end(buffer.line()), visual),
            'G' => {
                let last = buffer.rope().len_lines() - 1;
                let line = self.count.checked_sub(1).unwrap_or(last).min(last);
                buffer.move_to(buffer.rope().line_to_char(line), visual);
            }
            '^' => buffer.move_to(first_text(buffer, buffer.line()), visual),
            '{' | '}' => buffer.move_to(paragraph(buffer, buffer.line(), character == '}'), visual),
            '%' => {
                if let Some(target) = matching_bracket(buffer) {
                    buffer.move_to(target, visual);
                }
            }
            'n' | 'N' => {
                let forward = (character == 'n') != self.backward;
                if let Some(found) = self.search(buffer, &self.last_search, forward) {
                    buffer.move_to(found, visual);
                }
            }
            '*' | '#' if self.take_word(buffer, visual) => {
                self.backward = character == '#';
                if let Some(found) = self.search(buffer, &self.last_search, !self.backward) {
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
                self.block = false;
                self.mode = VimMode::Visual;
                self.linewise = true;
                let line = buffer.line();
                buffer.move_to(buffer.rope().line_to_char(line), false);
                buffer.move_to(buffer.line_end(line), true);
            }
            'v' => {
                self.block = false;
                self.linewise = false;
                self.mode = if visual {
                    VimMode::Normal
                } else {
                    VimMode::Visual
                };
                buffer.move_to(cursor, !visual);
            }
            ':' | '/' | '?' => {
                self.mode = VimMode::Command;
                self.command.clear();
                self.searching = character != ':';
                if self.searching {
                    self.backward = character == '?';
                }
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
            'y' | 'd' | 'c' | '>' | '<' | '~' | 'x' if visual => {
                self.visual_edit(buffer, character, config.indent_width)
            }
            '>' if !visual => self.pending = ">",
            '<' if !visual => self.pending = "<",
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
        // A platform can deliver several commands in one commit. Record only the change.
        if let Event::Text(s) | Event::Ime(ImeEvent::Commit(s)) = event
            && matches!(self.mode, VimMode::Normal | VimMode::Visual)
            && s.chars().nth(1).is_some()
        {
            let mut result = Outcome::Handled;
            for c in s.chars() {
                let out = self.handle(&Event::Text(c.to_string()), buffer, config);
                if !matches!(out, Outcome::Handled) {
                    result = out;
                }
            }
            return result;
        }
        let idle = |vim: &Self| vim.mode == VimMode::Normal && vim.showcmd.is_empty();
        let text = match event {
            Event::Text(text) | Event::Ime(ImeEvent::Commit(text)) => text.as_str(),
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
        // As in Vim, `.` does not repeat a `:s`.
        let is_command = self.mode == VimMode::Command;
        let before = buffer.rope().clone();
        let outcome = self.dispatch(event, buffer, config);
        self.recording.push(event.clone());
        let redo = matches!(event, Event::Key { key: Key::R, modifiers, .. } if modifiers.ctrl);
        self.changed |= !buffer.same_revision(&before)
            && !is_command
            && !(starts_command && (text == "u" || redo));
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
        let visual = self.mode == VimMode::Visual;
        let moving = visual || self.mode == VimMode::Normal;
        if let Event::Key {
            key,
            pressed: true,
            modifiers,
            ..
        } = event
        {
            let ctrl = modifiers.ctrl && !modifiers.alt && !modifiers.shift;
            if *key == Key::Escape || ctrl && *key == Key::OpenBracket {
                self.reset();
                buffer.snippet_session = Default::default();
                buffer.selection = None;
                return Outcome::Handled;
            }
            if self.mode == VimMode::Command {
                match key {
                    Key::Enter => return self.submit(buffer),
                    Key::Backspace => {
                        self.command.pop();
                    }
                    _ => return Outcome::Ignored,
                }
                return Outcome::Handled;
            }
            if *key == Key::Insert {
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
            let boundary = matches!(key, Key::Home | Key::End);
            let arrow = matches!(
                key,
                Key::ArrowUp | Key::ArrowDown | Key::ArrowLeft | Key::ArrowRight
            );
            if boundary || arrow || matches!(key, Key::PageUp | Key::PageDown) {
                self.start_navigation(buffer, modifiers.shift && boundary);
            }
            if moving && boundary {
                move_boundary(
                    buffer,
                    *key,
                    modifiers.ctrl || modifiers.mac_cmd,
                    self.mode == VimMode::Visual,
                );
                return Outcome::Handled;
            }
            if moving && arrow {
                let forward = *key == Key::ArrowRight;
                match key {
                    Key::ArrowUp => buffer.vertical(-1, visual),
                    Key::ArrowDown => buffer.vertical(1, visual),
                    _ => buffer.move_to(adjacent(buffer, buffer.cursor, forward), visual),
                }
                return Outcome::Handled;
            }
            if moving && ctrl && *key == Key::R {
                buffer.redo();
                return Outcome::Handled;
            }
            if moving && ctrl && *key == Key::V {
                if self.block {
                    self.reset();
                    buffer.selection = None;
                } else {
                    self.clear_pending();
                    self.mode = VimMode::Visual;
                    self.linewise = false;
                    self.block = true;
                    buffer.move_to(buffer.cursor, true);
                }
                return Outcome::Handled;
            }
            if moving && ctrl && matches!(key, Key::B | Key::D | Key::U | Key::F) {
                self.clear_pending();
                let page = self.page_rows.max(2) as isize;
                let rows = match key {
                    Key::B => -page,
                    Key::F => page,
                    Key::D => page / 2,
                    _ => -page / 2,
                };
                buffer.vertical(rows, self.mode == VimMode::Visual);
                return Outcome::Handled;
            }
            if moving && *key == Key::Tab && !modifiers.ctrl && !modifiers.alt {
                self.clear_pending();
                if visual
                    && !self.block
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
        let text = match event {
            Event::Text(s) | Event::Ime(ImeEvent::Commit(s)) => Some(s),
            Event::Paste(s) if !moving => Some(s),
            _ => None,
        };
        match (self.mode, text) {
            (VimMode::Replace, Some(s)) => replace_text(buffer, s),
            (VimMode::Insert | VimMode::Replace, _) => return insert_input(event, buffer, config),
            (VimMode::Command, Some(s)) => self.command.push_str(s),
            (_, Some(s)) => {
                for c in s.chars() {
                    if self.pending == "g" && matches!(c, 'j' | 'k') {
                        let count = self.count.max(1) as isize;
                        self.clear_pending();
                        return Outcome::VisualRows(if c == 'j' { count } else { -count });
                    }
                    self.command_character(c, buffer, config);
                }
                return self.yank.take().map_or(Outcome::Handled, Outcome::Copy);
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

/// The blank line that ends the paragraph in the given direction.
fn paragraph(buffer: &DocumentBuffer, line: usize, forward: bool) -> usize {
    let blank = |line: &usize| first_text(buffer, *line) == buffer.line_end(*line);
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

/// From the cursor to the blank line `count` paragraphs away. From the middle of a line, the
/// break before the blank line stays.
fn paragraphs(buffer: &DocumentBuffer, count: usize, forward: bool) -> Range<usize> {
    let cursor = buffer.cursor;
    let line_of = |at| buffer.rope().char_to_line(at);
    let target = (0..count).fold(cursor, |at, _| paragraph(buffer, line_of(at), forward));
    if !forward {
        return target.min(cursor)..cursor;
    }
    let line = line_of(target);
    let is_inside = cursor > first_text(buffer, buffer.line());
    if is_inside && line > buffer.line() && target == buffer.rope().line_to_char(line) {
        return cursor..buffer.line_end(line - 1);
    }
    cursor..target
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
        '"' | '\'' | '`' => (object, object),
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
    fn logical_motion_and_case() {
        for (text, keys, result) in [
            ("çãé 🙂", "9l", "çãé |🙂"),
            ("çãé 🙂", "weh", "çãé| 🙂"),
            ("çãé\nx\nabc", "2ljj", "çãé\nx\nab|c"),
            ("abc\n\nxyz", "w", "abc\n|\nxyz"),
            ("çãé 🙂", "vl~", "|ÇÃé 🙂"),
            ("é@abc", "w", "é|@abc"),
            ("abc", "ewe", "ab|c"),
            ("ç ã é 🙂", "3wb", "ç ã |é 🙂"),
        ] {
            assert_eq!(after(text, keys), result, "{keys}");
        }
    }

    #[test]
    fn insert_clipboard_and_pending_quotes() {
        let mut b = DocumentBuffer::new(None, BufferKind::Document, "\"ç ã é 🙂\"");
        let mut vim = VimKeyHandler::default();
        let mut send = |e| vim.handle(&e, &mut b, &Config::default());
        assert!(matches!(send(Event::Text("\"\"yi\"".into())),Outcome::Copy(s) if s=="ç ã é 🙂"));
        send(Event::Text("i".into()));
        assert!(matches!(send(Event::Copy), Outcome::Copy(_)));
        assert!(matches!(send(Event::Cut), Outcome::Copy(_)));
        send(Event::Paste("é 🙂".into()));
        assert_eq!(b.rope().to_string(), "é 🙂");
    }

    #[test]
    fn composed_objects_and_dot() {
        let mut b = DocumentBuffer::new(None, BufferKind::Document, "\"ç ã é 🙂\"\n\"two\"");
        let mut vim = VimKeyHandler::default();
        let mut send = |event| vim.handle(&event, &mut b, &Config::default());
        for key in ["y", "i"] {
            assert!(!matches!(send(Event::Text(key.into())), Outcome::Copy(_)));
        }
        assert!(
            matches!(send(Event::Ime(ImeEvent::Commit("\"".into()))),Outcome::Copy(s) if s=="ç ã é 🙂")
        );
        send(Event::Text("ci".into()));
        send(Event::Ime(ImeEvent::Commit("\"".into())));
        send(Event::Text("é".into()));
        send(Event::Key {
            key: Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        });
        send(Event::Text("j".into()));
        send(Event::Text(".".into()));
        assert_eq!(b.rope().to_string(), "\"é\"\n\"é\"");
        assert_eq!(after("\"one\"", "di\""), "\"|\"");
    }

    #[test]
    fn visual_edits_search_and_quit() {
        let mut b = DocumentBuffer::new(None, BufferKind::Document, "    a\n    b\nÉ é É");
        let mut vim = VimKeyHandler::default();
        vim.handle(&Event::Text("Vj<".into()), &mut b, &Config::default());
        assert_eq!(b.rope().to_string(), "a\nb\nÉ é É");
        for (cmd, at) in [
            ("/é\\c", 4),
            ("n", 6),
            ("N", 4),
            ("/é\\C", 6),
            (":set ignorecase smartcase", 6),
            ("/é", 8),
            ("/É", 4),
        ] {
            vim.handle(&Event::Text(cmd.into()), &mut b, &Config::default());
            if vim.mode == VimMode::Command {
                vim.submit(&mut b);
            }
            assert_eq!(b.cursor, at, "{cmd}");
        }
        vim.handle(&Event::Text(":q".into()), &mut b, &Config::default());
        assert!(matches!(
            vim.submit(&mut b),
            Outcome::Action(Action::CloseBuffer)
        ));
    }

    #[test]
    fn block_and_forward_page() {
        let mut b = DocumentBuffer::new(None, BufferKind::Document, "çãé\r\n🙂ab\r\n123");
        let mut vim = VimKeyHandler {
            page_rows: 2,
            ..Default::default()
        };
        let ctrl = |key| Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::CTRL,
        };
        vim.handle(&ctrl(Key::V), &mut b, &Config::default());
        vim.handle(&Event::Text("jld".into()), &mut b, &Config::default());
        assert_eq!(b.rope().to_string(), "é\r\nb\r\n123");
        b.undo();
        assert_eq!(b.rope().to_string(), "çãé\r\n🙂ab\r\n123");
        b.move_to(0, false);
        vim.handle(&ctrl(Key::F), &mut b, &Config::default());
        assert_eq!(b.line(), 2);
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

    /// The text after `keys`, in which `\n` stands for Enter.
    fn run(text: &str, keys: &str) -> (String, Outcome) {
        let mut b = DocumentBuffer::new(None, BufferKind::Document, text);
        let mut vim = VimKeyHandler::default();
        let mut last = Outcome::Handled;
        for key in keys.chars() {
            let event = Event::Text(key.to_string());
            last = match key {
                '\n' => vim.submit(&mut b),
                _ => vim.handle(&event, &mut b, &Config::default()),
            };
        }
        let mut text = b.rope().to_string();
        text.insert(b.rope().char_to_byte(b.cursor), '|');
        (text, last)
    }

    #[test]
    fn operators_over_lines_and_paragraphs() {
        for (text, keys, expected) in [
            ("a\nb\nc\nd", "jdj", "a\n|d"),
            ("a\nb\nc\nd", "d2j", "|d"),
            ("a\nb", "jdj", "a\n|b"),
            ("a\nb\nc", "jdk", "|c"),
            ("a\nb\nc", "jdG", "a|"),
            ("a\r\nç\r\nc\r\n", "jdG", "a\r\n|"),
            ("a\nb\nc\nd", "jd3G", "a\n|d"),
            ("a\nb\nc", "yjGp", "a\nb\nc\n|a\nb"),
            ("a\nb\nc", "cjx", "x|\nc"),
            ("a\nb\n\nc", "d}", "|\nc"),
            ("ação um\nb\n\nc", "wd}", "ação |\n\nc"),
            ("a\n\nb\n\nc", "d2}", "|\nc"),
            ("a\n\nb\nc", "Gd{", "a\n|c"),
            ("        a", "<<", "    |a"),
            ("    a\n  b\nc", "<j", "|a\nb\nc"),
            ("a\nb\nc", ">j", "    |a\n    b\nc"),
            ("a\nb", ">>.", "        |a\nb"),
        ] {
            assert_eq!(run(text, keys).0, expected, "{keys}");
        }
    }

    #[test]
    fn repeated_finds_and_searches() {
        for (text, keys, expected) in [
            ("a,b,c,d", "f,;", "a,b|,c,d"),
            ("a,b,c,d", "f,;;,", "a,b|,c,d"),
            ("a,b,c,d", "t,;", "a,|b,c,d"),
            ("a,b,c,d", "$F,;", "a,b|,c,d"),
            ("ç,b,c,d", "f,d;", "ç|c,d"),
            ("ab a abc a", "*", "|ab a abc a"),
            ("ab a abc a", "w*", "ab a abc |a"),
            ("um ação um ação", "$#", "um |ação um ação"),
            ("a b a b a", "*n#", "a b |a b a"),
            ("x1 x2 x3", "$?x\\d\nn", "x1 |x2 x3"),
            ("x1 x2 x3", "/x\\d\nN", "|x1 x2 x3"),
        ] {
            assert_eq!(run(text, keys).0, expected, "{keys}");
        }
    }

    #[test]
    fn lines_and_substitutions() {
        for (text, keys, expected) in [
            ("a\nb\nc", ":3\n", "a\nb\n|c"),
            ("a\nb\nc\n", ":42\n", "a\nb\n|c\n"),
            ("a a\na", ":s/a/é/\n", "|é a\na"),
            ("a a\na", ":s/a/é/g\n", "|é é\na"),
            ("a a\r\na 🙂 a", ":%s/a/é\n", "é a\r\n|é 🙂 a"),
            ("a\nb a\n  a\na", ":2,3s/a/x/\n", "a\nb x\n  |x\na"),
            ("a\na\na", "jVj:s/a/x/\n", "a\nx\n|x"),
            (
                "um dois",
                ":s/\\(um\\) \\(dois\\)/\\2 \\1 &/\n",
                "|dois um um dois",
            ),
            ("a/b", ":s/\\//\\\\/\n", "|a\\b"),
            ("a/b", ":s#/#-#\n", "|a-b"),
            ("a b\nc", ":s/ /\\r/\n", "a\n|b\nc"),
            ("a\nb", ":%s/$/;/\n", "a;\n|b;"),
            ("A a", ":s/a/x/gi\n", "|x x"),
            ("\\alpha", ":s/alpha/\\beta/\n", "|\\\\beta"),
            ("a a", "/a\n:s//x/g\n", "|x x"),
            // One step to undo, and `.` repeats what came before.
            ("a a\na a", ":%s/a/x/g\nu", "|a a\na a"),
            ("abc a", "x:s/a/z/\n.", "|c z"),
        ] {
            assert_eq!(run(text, keys).0, expected, "{keys}");
        }
        assert!(matches!(run("a", ":s/z/x/\n").1, Outcome::SearchMiss(z) if z == "z"));
        for unknown in [":s\n", ":s/a/b/c\n", ":9z\n"] {
            assert!(matches!(run("a", unknown).1, Outcome::UnknownCommand(_)));
        }
        for close in [":wq\n", ":x\n"] {
            let close = run("a", close).1;
            assert!(matches!(close, Outcome::Action(Action::SaveAndClose)));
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
