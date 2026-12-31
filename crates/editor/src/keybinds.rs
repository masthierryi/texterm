//! The keyboard shortcuts, which live in `keybinds.toml`.
//!
//! The idea: the `KEYS` table is the only list. From it come the factory file (the active
//! shortcuts first and the ones without a key commented below, in each category), the
//! reading of the file and the search for the pressed key.
//!
//! A shortcut is a text such as "Ctrl+Shift+K"; alternatives are separated by `|`. In: an
//! event of egui, in `mode_shortcut` or `pdf_shortcut`; out: the action. `problems`
//! checks what the person wrote: names that do not exist, keys that do not exist and the
//! same key in two commands.
use crate::{
    config::PageView,
    editor::keymap::{Action, Tool, matches_chord},
    files::schema,
};
use std::{io, path::PathBuf, sync::LazyLock};

/// The version of the format of `keybinds.toml`.
pub const SCHEMA: i64 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PdfAction {
    Previous,
    Next,
    ScrollUp,
    ScrollDown,
    First,
    Last,
    ZoomIn,
    ZoomOut,
    Width,
    Page,
    Reset,
    Recolor,
    Invert,
    Shader,
    Mode,
    Help,
    Wheel,
}
impl PdfAction {
    pub fn label(self, s: &crate::i18n::Strings) -> &str {
        match self {
            Self::ScrollUp => &s.pdf_scroll_up,
            Self::ScrollDown => &s.pdf_scroll_down,
            Self::Previous => &s.pdf_previous,
            Self::Next => &s.pdf_next,
            Self::First => &s.pdf_first,
            Self::Last => &s.pdf_last,
            Self::ZoomIn => &s.zoom_in,
            Self::ZoomOut => &s.zoom_out,
            Self::Width => &s.fit_width,
            Self::Page => &s.fit_page,
            Self::Reset => &s.reset_zoom,
            Self::Invert => &s.invert_colors,
            Self::Shader => crate::i18n::tr("Shader"),
            Self::Recolor => &s.recolor,
            Self::Mode => &s.pdf_switch,
            Self::Help => &s.pdf_ref,
            Self::Wheel => &s.pdf_wheel,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Bound {
    App(Action),
    Pdf(PdfAction),
}

/// Category, name in the file, factory keys, explanation and command.
type Key = (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    Bound,
);

const fn app(
    group: &'static str,
    name: &'static str,
    chords: &'static str,
    note: &'static str,
    action: Action,
) -> Key {
    (group, name, chords, note, Bound::App(action))
}
const fn pdf(
    name: &'static str,
    chords: &'static str,
    note: &'static str,
    action: PdfAction,
) -> Key {
    ("pdf_viewer", name, chords, note, Bound::Pdf(action))
}

const NOTES: [(&str, &str); 7] = [
    ("file", "Files and tabs."),
    ("build", "Compiling and the PDF."),
    (
        "view",
        "Panels and bars. F1 to F4 follow h, j, k and l of Vim: left, bottom, top, right.",
    ),
    ("editor", "The text of any file."),
    (
        "format",
        "Only .tex, .typ and .md files. Each one writes its own marks.",
    ),
    ("tools", "Windows that open over the editor."),
    (
        "pdf_viewer",
        "Only while the PDF has the focus, so a letter alone is fine.",
    ),
];

#[rustfmt::skip]
const KEYS: &[Key] = &[
    app("file", "new_file", "Ctrl+N", "", Action::New),
    app("file","temp_file","","",Action::TempFile),
    app("file", "open_file", "Ctrl+O", "", Action::Open),
    app("file", "open_folder", "Ctrl+Alt+O", "the whole project", Action::Folder),
    app("file", "quick_open", "Ctrl+P", "finds files, titles, labels and commands by typing", Action::Quick),
    app("file", "command_palette", "Ctrl+Shift+P", "runs any command by its name", Action::Palette),
    app("file", "save", "Ctrl+S", "", Action::Save),
    app("file", "save_as", "Ctrl+Shift+S", "", Action::SaveAs),
    app("file", "save_version", "Ctrl+Alt+S", "a named copy of the project in the local history", Action::SaveVersion),
    app("file", "version_history", "", "", Action::VersionHistory),
    app("file", "import_document", "", "a file of Word, LibreOffice, HTML and others, with Pandoc", Action::ImportDocument),
    app("file", "export_document", "", "to Word, LibreOffice, HTML and others, with Pandoc", Action::ExportDocument),
    app("file", "close_buffer", "Ctrl+W", "closes the tab", Action::CloseBuffer),
    app("file", "reopen_closed", "Ctrl+Shift+T", "the last tab that was closed", Action::ReopenClosed),
    app("file", "next_buffer", "Ctrl+Tab", "next tab", Action::CycleBuffer(false)),
    app("file", "previous_buffer", "Ctrl+Shift+Tab", "", Action::CycleBuffer(true)),
    app("file", "new_from_template", "", "", Action::NewProject),
    app("file", "toggle_auto_save", "", "", Action::AutoSave),
    app("file", "quit", "Ctrl+Q", "", Action::Quit),

    app("build", "compile", "Ctrl+Enter | F5", "F5 draws or shows the code in Fast Mode", Action::Compile),
    app("build", "draft_run", "F6", "compiles without pictures, for speed", Action::DraftRun),
    app("build", "toggle_problems", "Ctrl+Shift+M | F7", "list of problems and the log", Action::Problems),
    app("build", "next_problem", "Alt+F8", "", Action::NextProblem(false)),
    app("build", "previous_problem", "Shift+Alt+F8", "", Action::NextProblem(true)),
    app("build", "toggle_pdf", "F8", "", Action::TogglePdf),
    app("build", "jump_to_pdf", "Ctrl+Alt+J", "shows in the PDF the word under the cursor", Action::JumpToPdf),
    app("build", "toggle_preview", "Ctrl+Shift+V", "Fast Mode: formulas and tables drawn in the text itself", Action::TogglePreview),
    app("build", "toggle_render", "F5", "only in Fast Mode: shows the code and draws it again", Action::ToggleRender),
    app("build", "clean_build", "", "deletes the build cache of this document", Action::CleanBuild),
    app("build", "clean_rebuild", "", "", Action::CleanAuxRebuild),
    app("build", "compile_on_save", "", "", Action::CompileOnSave),
    app("build", "set_main", "", "always compiles this file", Action::SetMain),
    app("build", "clear_main", "", "", Action::ClearMain),
    app("build", "pdf_window", "", "the PDF in its own window", Action::PdfWindow),

    app("view", "hide_left", "F1", "what each of the four hides is chosen in Settings > Layout", Action::Hide(0)),
    app("view", "hide_bottom", "F2", "", Action::Hide(1)),
    app("view", "hide_top", "F3", "", Action::Hide(2)),
    app("view", "hide_right", "F4", "", Action::Hide(3)),
    app("view", "toggle_project_tree", "Ctrl+Shift+E", "", Action::Tree),
    app("view", "toggle_outline", "Ctrl+Shift+O", "the titles of the document", Action::Outline),
    app("view", "toggle_word_wrap", "Alt+Z", "", Action::Wrap),
    app("view", "zoom_in", "Ctrl+Plus | Ctrl+Equals", "size of the text", Action::Zoom(1)),
    app("view", "zoom_out", "Ctrl+Minus", "", Action::Zoom(-1)),
    app("view", "zoom_reset", "Ctrl+0", "", Action::Zoom(0)),
    app("view", "choose_theme", "Alt+Shift+T", "", Action::ChooseTheme),
    app("view", "toggle_light", "Alt+Shift+L", "between the light and the dark theme", Action::ToggleLight),
    app("view", "toggle_menu", "", "", Action::ToggleMenu),
    app("view", "toggle_status_bar", "", "", Action::Status(None)),
    app("view", "toggle_tabs", "", "", Action::ToggleTabs),
    app("view", "toggle_line_numbers", "", "", Action::LineNumbers),
    app("view", "toggle_relative_numbers", "", "numbers counted from the cursor, for Vim", Action::ToggleRelative),
    app("view", "toggle_live_strip", "", "the formula under the cursor, below the text", Action::LiveStrip),
    app("view", "page_view", "", "Fast Mode on a sheet of paper", Action::Sheet(PageView::Single)),
    app("view", "page_beside", "", "the sheet to the right of the code", Action::Sheet(PageView::Beside)),
    app("view", "always_on_top", "", "", Action::AlwaysOnTop),

    app("editor", "find", "Ctrl+F", "", Action::Find),
    app("editor", "replace", "Ctrl+H", "", Action::Replace),
    app("editor", "find_next", "Ctrl+F3", "without opening the search bar", Action::FindNext(false)),
    app("editor", "find_previous", "Ctrl+Shift+F3", "", Action::FindNext(true)),
    app("editor", "go_to_line", "Ctrl+G", "", Action::GoToLine),
    app("editor", "undo", "Ctrl+Z", "", Action::Undo),
    app("editor", "redo", "Ctrl+Y | Ctrl+Shift+Z", "", Action::Redo),
    app("editor", "select_line", "Ctrl+L", "again takes the next line too", Action::SelectLine),
    app("editor", "move_up", "Alt+Up", "moves the line", Action::MoveUp),
    app("editor", "move_down", "Alt+Down", "", Action::MoveDown),
    app("editor", "duplicate_line", "Shift+Alt+Down", "", Action::DuplicateLine),
    app("editor", "delete_line", "Ctrl+Shift+K", "", Action::DeleteLine),
    app("editor", "indent", "Ctrl+]", "as Tab with lines selected", Action::Indent(false)),
    app("editor", "outdent", "Ctrl+[", "", Action::Indent(true)),
    app("editor", "complete", "Ctrl+Space", "asks for the suggestions of commands, citations and files", Action::Complete),
    app("editor", "suggest", "", "a change to the selection, for someone to accept", Action::Suggest),
    app("editor", "suggestions", "", "the ones that wait in the project", Action::Suggestions),
    app("editor", "draw_outside", "", "the TikZ or CeTZ drawing at the cursor, in a program installed apart", Action::DrawOutside),
    app("editor", "extract_selection", "Ctrl+Shift+X", "moves it to a new file, included in its place", Action::Extract),
    app("editor", "toggle_fold", "Ctrl+Shift+[ | Ctrl+Shift+]", "hides or shows the section or environment", Action::ToggleFold),
    app("editor", "fold_all", "Ctrl+Alt+[", "", Action::FoldAll),
    app("editor", "unfold_all", "Ctrl+Alt+]", "", Action::UnfoldAll),
    app("editor", "inline_trigger", r"Alt+\", "asks the AI for a suggestion now", Action::InlineTrigger),
    app("editor", "inline_accept", "", "takes the AI suggestion, as Tab does", Action::InlineAccept),
    app("editor", "spell_check", "", "", Action::SpellCheck),
    app("editor", "grammar_check", "", "", Action::GrammarCheck),
    app("editor", "toggle_vim", "", "", Action::ToggleVim),

    app("format", "toggle_bold", "Ctrl+B", "", Action::Bold),
    app("format", "toggle_italic", "Ctrl+I", "", Action::Italic),
    app("format", "toggle_line_comment", "Ctrl+/", "", Action::Comment),
    app("format", "apply_text_color", "Ctrl+Shift+C", "not in .md, which has no colors", Action::TextColor),
    app("format", "smart_indent", "Ctrl+Shift+I", "only .tex: indents what is inside each environment", Action::SmartIndent),
    app("format", "insert_symbol", "Alt+S", "", Action::Tool(Tool::Symbols)),
    app("format", "insert_equation", "Alt+E", "", Action::Tool(Tool::Equation)),
    app("format", "insert_table", "Alt+T", "edits the table under the cursor, if there is one", Action::Tool(Tool::Table)),
    app("format", "insert_reference", "Alt+R", "searches the project, Zotero, Mendeley, Crossref and arXiv", Action::Tool(Tool::References)),
    app("format", "writing_helper", "Alt+H", "finds how to write something: equations one below the other, two pictures side by side", Action::Tool(Tool::Helper)),
    app("format", "paste_image", "Ctrl+Alt+V", "saves the picture and writes its figure", Action::PasteImage),

    app("tools", "toggle_ai", "F9 | Ctrl+Shift+A", "", Action::Ai),
    app("tools", "git_source_control", "F10 | Ctrl+Shift+G", "", Action::Git),
    app("tools", "open_cheatsheets", "F11", "every shortcut and snippet", Action::Cheatsheets),
    app("tools", "open_settings", "Ctrl+,", "", Action::Settings),
    app("tools", "open_snippets", "", "the list, not the file", Action::SnippetRef),
    app("tools", "open_keybinds", "", "the list, not the file", Action::KeyRef),
    app("tools", "edit_snippets", "", "opens the file", Action::Snippets),
    app("tools", "edit_dictionary", "", "your own words", Action::Dictionary),
    app("tools", "edit_keybinds", "", "opens this file", Action::Keybinds),
    app("tools", "edit_recipes", "", "", Action::Recipes),
    app("tools", "edit_themes", "", "", Action::Themes),
    app("tools", "getting_started", "", "", Action::GettingStarted),
    app("tools", "guide", "", "", Action::Guide),
    app("tools", "about", "", "", Action::About),

    pdf("previous_page", "Left | PageUp", "", PdfAction::Previous),
    pdf("next_page", "Right | PageDown", "", PdfAction::Next),
    pdf("scroll_up", "Up | K", "", PdfAction::ScrollUp),
    pdf("scroll_down", "Down | J", "", PdfAction::ScrollDown),
    pdf("first_page", "Home | gg", "gg is G twice, as in Vim", PdfAction::First),
    pdf("last_page", "End | Shift+G", "", PdfAction::Last),
    pdf("zoom_in", "Plus | Equals", "", PdfAction::ZoomIn),
    pdf("zoom_out", "Minus", "", PdfAction::ZoomOut),
    pdf("zoom_wheel", "Ctrl+Wheel", "the mouse wheel with this key pressed", PdfAction::Wheel),
    pdf("fit_width", "F", "", PdfAction::Width),
    pdf("fit_page", "H", "", PdfAction::Page),
    pdf("reset_zoom", "R", "", PdfAction::Reset),
    pdf("invert_colors", "I | Ctrl+I", "light on dark", PdfAction::Invert),
    pdf("toggle_recolor", "Shift+I", "paper and ink with the colors of the theme", PdfAction::Recolor),
    pdf("toggle_mode", "M", "one page at a time or all in a column", PdfAction::Mode),
    pdf("cheatsheet", "", "the shortcuts of the PDF", PdfAction::Help),
];

/// The file of the first time.
pub fn template() -> &'static str {
    static TEXT: LazyLock<String> = LazyLock::new(|| {
        let mut text = format!("{} = {SCHEMA}\n{HEADER}", schema::KEY);
        for (group, note) in NOTES {
            text.push_str(&format!("\n# {note}\n[{group}]\n"));
            let own = |on: bool| {
                let keys = KEYS.iter().filter(move |key| key.0 == group);
                keys.filter(move |key| !key.2.is_empty() == on)
            };
            let line = |(_, name, chords, note, bound): &Key| {
                let reserved = chords.split('|').any(|part| {
                    part.trim()
                        .strip_prefix("Ctrl+")
                        .and_then(parse_key)
                        .is_some_and(vim_key)
                });
                let disabled = matches!(bound, Bound::App(Action::TextColor))
                    || reserved && matches!(bound, Bound::App(_));
                let vim = if disabled {
                    " # disabled in Vim mode"
                } else {
                    ""
                };
                let chords = toml_edit::Value::from(*chords);
                let note = if note.is_empty() {
                    String::new()
                } else {
                    format!(" # {note}")
                };
                format!("{name} = {chords}{vim}{note}\n")
            };
            text.extend(own(true).map(line));
            if own(false).next().is_some() {
                text.push_str("# Without a key. Remove the first sign and write one.\n");
            }
            text.extend(own(false).map(|key| format!("# {}", line(key))));
        }
        text
    });
    &TEXT
}

const HEADER: &str = "\
# Join modifiers and a key with plus signs, and separate alternatives with |.
# Save to reload. An empty text takes the key away.
#
# These are fixed, as in any editor: arrows, Home, End, Page Up and Page Down, with Shift to select
# and Ctrl to go by words or to the ends; Ctrl+A, Ctrl+C, Ctrl+X, Ctrl+V; Ctrl+Backspace and
# Ctrl+Delete; Tab and Shift+Tab with lines selected.
#
# In Vim mode, outside Insert, a key alone is always of Vim, and so are Ctrl+R, Ctrl+D,
# Ctrl+U, Ctrl+B, Ctrl+F and Ctrl+V. Disabled bindings remain available in Insert.
";

pub fn path() -> PathBuf {
    crate::files::folders::config_dir().join("keybinds.toml")
}

#[derive(Clone, PartialEq)]
pub struct Bindings {
    entries: Vec<(Action, String)>,
    pdf: Vec<(PdfAction, String)>,
    /// What is not valid in the file, to show to who wrote it.
    pub problems: Vec<String>,
}

/// Plain Ctrl chords reserved outside Insert.
fn vim_key(key: egui::Key) -> bool {
    use egui::Key::*;
    matches!(
        key,
        OpenBracket | CloseBracket | F | V | H | G | Z | Y | L | I | R | D | U | B
    )
}

/// The stable name of a command, which `keybinds.toml` and the styles use.
pub fn name_of(action: Action) -> Option<&'static str> {
    let own = KEYS.iter().find(|key| key.4 == Bound::App(action));
    own.map(|key| key.1)
}

fn parse_key(name: &str) -> Option<egui::Key> {
    let name = name.trim();
    egui::Key::from_name(name).or_else(|| egui::Key::from_name(&name.to_ascii_uppercase()))
}

impl Bindings {
    /// What is missing from the file has the factory keys.
    pub fn parse(text: &str) -> io::Result<Self> {
        let file: toml::Table = toml::from_str(text).map_err(io::Error::other)?;
        let own = |group: &str, name: &str| file.get(group)?.as_table()?.get(name)?.as_str();
        let (mut entries, mut pdf) = (vec![], vec![]);
        for (group, name, chords, _, bound) in KEYS {
            let chords = own(group, name).unwrap_or(chords).to_owned();
            match bound {
                Bound::App(action) => entries.push((*action, chords)),
                Bound::Pdf(action) => pdf.push((*action, chords)),
            }
        }
        let mut keys = Self {
            entries,
            pdf,
            problems: vec![],
        };
        keys.problems = keys.find_problems(&file);
        Ok(keys)
    }

    fn find_problems(&self, file: &toml::Table) -> Vec<String> {
        let mut found = vec![];
        for (group, table) in file.iter().filter(|(key, _)| *key != schema::KEY) {
            for name in table.as_table().into_iter().flat_map(|table| table.keys()) {
                if !KEYS.iter().any(|key| key.0 == group && key.1 == name) {
                    found.push(format!("[{group}] {name}: no such command"));
                }
            }
        }
        // Two actions on the same key: the first counts, and the other never runs.
        let mut taken: Vec<(&str, &str)> = vec![];
        let of_app = KEYS.iter().filter(|key| matches!(key.4, Bound::App(_)));
        for ((_, name, ..), (action, chords)) in of_app.zip(&self.entries) {
            for chord in chords
                .split('|')
                .map(str::trim)
                .filter(|chord| !chord.is_empty())
            {
                let key = chord.rsplit('+').next().unwrap_or_default();
                if parse_key(key).is_none() {
                    found.push(format!("{name}: there is no key {chord:?}"));
                }
                let other = taken
                    .iter()
                    .find(|(own, _)| own.eq_ignore_ascii_case(chord));
                match other {
                    // F5 compiles, or draws in Fast Mode.
                    Some(_) if *action == Action::ToggleRender => {}
                    Some((_, other)) => found.push(format!("{chord}: both {other} and {name}")),
                    None => taken.push((chord, name)),
                }
            }
        }
        found
    }

    /// The commands with a key, by category, for the shortcut sheets.
    pub fn groups(&self, fast: bool) -> Vec<(&'static str, Vec<(Action, String)>)> {
        let names = KEYS
            .iter()
            .filter(|key| matches!(key.4, Bound::App(_)))
            .map(|key| key.0);
        let all = names.zip(&self.entries);
        let with_key = |group| {
            let own = all.clone().filter(move |(name, _)| *name == group);
            let keys = own.map(|(_, (action, _))| (*action, self.active_chord(*action, fast)));
            keys.filter(|(_, chord)| !chord.is_empty())
                .collect::<Vec<_>>()
        };
        let groups = NOTES.iter().map(|(group, _)| (*group, with_key(*group)));
        groups.filter(|(_, keys)| !keys.is_empty()).collect()
    }

    pub fn pdf_chords(&self, action: PdfAction) -> &str {
        self.pdf
            .iter()
            .find(|(own, _)| *own == action)
            .map_or("", |(_, chords)| chords)
    }
    pub fn pdf_shortcut(
        &self,
        event: &egui::Event,
        focused: bool,
        sequence: &mut Option<f64>,
        now: f64,
    ) -> Option<PdfAction> {
        use egui::{Event, Key};
        let Event::Key {
            key,
            modifiers,
            pressed: true,
            repeat,
            ..
        } = event
        else {
            return None;
        };
        let previous = sequence.take();
        for (action, chords) in &self.pdf {
            let action = *action;
            if action == PdfAction::Wheel
                || (*repeat
                    && !matches!(
                        action,
                        PdfAction::ScrollUp
                            | PdfAction::ScrollDown
                            | PdfAction::Next
                            | PdfAction::Previous
                            | PdfAction::ZoomIn
                            | PdfAction::ZoomOut
                    ))
            {
                continue;
            }
            for chord in chords.split('|').map(str::trim) {
                if !focused && (action != PdfAction::Help || chord == "?" || chord == "gg") {
                    continue;
                }
                if chord == "gg" && matches_chord("G", *key, *modifiers) {
                    if previous.is_some_and(|t| now - t < 0.75) {
                        return Some(action);
                    }
                    *sequence = Some(now);
                    return None;
                }
                let symbol = match chord {
                    "?" => {
                        matches!(key, Key::Questionmark) || (*key == Key::Slash && modifiers.shift)
                    }
                    "Plus" | "+" => *key == Key::Plus || (*key == Key::Equals && modifiers.shift),
                    _ => false,
                };
                if matches_chord(chord, *key, *modifiers)
                    || symbol && !modifiers.ctrl && !modifiers.alt && !modifiers.mac_cmd
                {
                    return Some(action);
                }
            }
        }
        None
    }
    pub fn zoom_wheel(&self, modifiers: egui::Modifiers) -> bool {
        self.pdf_chords(PdfAction::Wheel).split('|').any(|chord| {
            let mut parts = chord.rsplit('+').map(str::trim);
            parts
                .next()
                .is_some_and(|name| name.eq_ignore_ascii_case("wheel"))
                && crate::editor::keymap::matches_modifiers(parts, modifiers)
        })
    }
    pub fn chord(&self, action: Action) -> &str {
        if action == Action::PdfRef {
            let chords = self.pdf_chords(PdfAction::Help);
            return chords.split('|').next().unwrap_or("").trim();
        }
        self.entries
            .iter()
            .find(|entry| entry.0 == action)
            .map_or("", |entry| &entry.1)
    }
    fn enabled(action: Action, part: &str, fast: bool) -> bool {
        if fast {
            !matches!(part, "F6" | "F7" | "F8") && (part != "F5" || action == Action::ToggleRender)
        } else {
            action != Action::ToggleRender
        }
    }
    pub fn active_chord(&self, action: Action, fast: bool) -> String {
        self.chord(action)
            .split('|')
            .map(str::trim)
            .filter(|part| Self::enabled(action, part, fast))
            .collect::<Vec<_>>()
            .join(" | ")
    }
    pub fn shortcut(&self, event: &egui::Event, vim_normal: bool) -> Option<Action> {
        self.mode_shortcut(event, vim_normal, false)
    }
    pub fn mode_shortcut(
        &self,
        event: &egui::Event,
        vim_normal: bool,
        fast: bool,
    ) -> Option<Action> {
        let egui::Event::Key {
            key,
            pressed: true,
            modifiers,
            repeat,
            ..
        } = event
        else {
            return None;
        };
        if vim_normal
            && !modifiers.alt
            && (key.symbol_or_name().chars().count() == 1 && !modifiers.ctrl
                || modifiers.ctrl && !modifiers.shift && vim_key(*key))
        {
            return None;
        }
        // With Shift, American keyboards send the other sign of the key.
        let key = match key {
            egui::Key::OpenCurlyBracket => egui::Key::OpenBracket,
            egui::Key::CloseCurlyBracket => egui::Key::CloseBracket,
            _ => *key,
        };
        self.entries.iter().find_map(|(a, chord)| {
            if *repeat && !matches!(a, Action::Undo | Action::Redo) {
                return None;
            }
            if vim_normal && matches!(a, Action::Bold | Action::Italic | Action::TextColor) {
                return None;
            }
            chord
                .split('|')
                .any(|part| {
                    Self::enabled(*a, part.trim(), fast)
                        && matches_chord(part.trim(), key, *modifiers)
                })
                .then_some(*a)
        })
    }
}

/// The file as it is, or the factory one when there is none of this version. Says where
/// the copy of the old one went: the keys changed place, and mixing the two lists would
/// leave two actions on the same key.
pub fn initialize() -> io::Result<Option<PathBuf>> {
    Ok(schema::open(&path(), SCHEMA, |_| template().to_owned())?.backup)
}

#[cfg(test)]
fn press(key: egui::Key, modifiers: egui::Modifiers) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

#[test]
fn the_factory_file_lists_every_command_and_has_no_problem() {
    let keys = Bindings::parse(template()).unwrap();
    assert!(keys.problems.is_empty(), "{:?}", keys.problems);
    assert!(keys == Bindings::parse("").unwrap());
    let file: toml::Table = template().parse().unwrap();
    for (index, (group, name, chords, ..)) in KEYS.iter().enumerate() {
        let written = file[*group]
            .get(*name)
            .and_then(|v| v.as_str())
            .unwrap_or("");
        assert_eq!(written, *chords, "{name}");
        assert!(template().contains(&format!("{name} = ")), "{name}");
        assert!(NOTES.iter().any(|(own, _)| own == group), "{group}");
        let same = |other: &&Key| other.0 == *group && other.1 == *name;
        assert_eq!(
            KEYS.iter().position(|key| same(&key)),
            Some(index),
            "{name}"
        );
    }
    // Each command of the palette has a name in the file.
    for action in crate::editor::keymap::COMMANDS {
        let has_name = KEYS.iter().any(|key| key.4 == Bound::App(*action));
        assert!(has_name || *action == Action::PdfRef, "{action:?}");
    }
}

#[test]
fn problems_name_what_is_wrong() {
    let keys =
        "[file]\nsave = 'Ctrl+Ç'\n'ação' = 'F1'\n[format]\ntoggle_bold = 'Ctrl+O'\n[vew]\nx = ''";
    let found = Bindings::parse(keys).unwrap().problems.join("\n");
    for part in [
        "[file] ação",
        "[vew] x",
        "\"Ctrl+Ç\"",
        "Ctrl+O: both open_file and toggle_bold",
    ] {
        assert!(found.contains(part), "{part}: {found}");
    }
    assert!(Bindings::parse("save = ").is_err());
}

#[test]
fn chords_run_their_commands() {
    use egui::{Key, Modifiers};
    let keys = Bindings::parse(template()).unwrap();
    let (ctrl, alt, shift) = (Modifiers::CTRL, Modifiers::ALT, Modifiers::SHIFT);
    for (key, modifiers, action) in [
        (Key::S, ctrl | alt, Action::SaveVersion),
        (Key::OpenCurlyBracket, ctrl | shift, Action::ToggleFold),
        (Key::P, ctrl, Action::Quick),
        (Key::F1, Modifiers::NONE, Action::Hide(0)),
        (Key::F4, Modifiers::NONE, Action::Hide(3)),
        (Key::F5, Modifiers::NONE, Action::Compile),
        (Key::Enter, ctrl, Action::Compile),
        (Key::F6, Modifiers::NONE, Action::DraftRun),
        (Key::F7, Modifiers::NONE, Action::Problems),
        (Key::F8, Modifiers::NONE, Action::TogglePdf),
        (Key::F9, Modifiers::NONE, Action::Ai),
        (Key::F10, Modifiers::NONE, Action::Git),
        (Key::F11, Modifiers::NONE, Action::Cheatsheets),
        (Key::Backslash, alt, Action::InlineTrigger),
        (Key::Equals, ctrl, Action::Zoom(1)),
        (Key::Space, ctrl, Action::Complete),
    ] {
        assert_eq!(keys.shortcut(&press(key, modifiers), false), Some(action));
    }
    let bold = press(Key::B, ctrl);
    assert_eq!(keys.shortcut(&bold, true), None);
    assert_eq!(keys.shortcut(&bold, false), Some(Action::Bold));
    // In Fast Mode F5 draws, and F6 to F8 have nothing to do.
    let fast = |key| keys.mode_shortcut(&press(key, Modifiers::NONE), false, true);
    assert_eq!(fast(Key::F5), Some(Action::ToggleRender));
    assert_eq!([fast(Key::F6), fast(Key::F7), fast(Key::F8)], [None; 3]);
    assert_eq!(fast(Key::F2), Some(Action::Hide(1)));
    let custom = Bindings::parse("[build]\ncompile='Alt+Enter | F6'\ndraft_run=''").unwrap();
    assert_eq!(
        custom.shortcut(&press(Key::F5, Modifiers::NONE), false),
        None
    );
    assert_eq!(
        custom.shortcut(&press(Key::F6, Modifiers::NONE), false),
        Some(Action::Compile)
    );
}

#[test]
fn vim_keeps_its_own_keys_outside_insert() {
    use egui::{Key, Modifiers};
    let keys = Bindings::parse("[editor]\nfind = 'g | Ctrl+F'").unwrap();
    assert_eq!(keys.shortcut(&press(Key::G, Modifiers::NONE), true), None);
    assert!(template().contains("find = \"Ctrl+F\" # disabled in Vim mode"));
    for key in [Key::F, Key::V, Key::R, Key::D, Key::U, Key::B, Key::I] {
        assert_eq!(
            keys.shortcut(&press(key, Modifiers::CTRL), true),
            None,
            "{key:?}"
        );
    }
    assert_eq!(
        keys.shortcut(&press(Key::S, Modifiers::CTRL), true),
        Some(Action::Save)
    );
    assert_eq!(
        keys.shortcut(&press(Key::Y, Modifiers::CTRL), false),
        Some(Action::Redo)
    );
}

#[test]
fn pdf_shortcuts_are_scoped_and_configurable() {
    use egui::{Event, Key, Modifiers};
    let keys = Bindings::parse("[pdf_viewer]\nfit_width='Alt+W'\nzoom_wheel='Alt+Wheel'").unwrap();
    let mut sequence = None;
    let mut press = |key, modifiers, focused| {
        keys.pdf_shortcut(
            &Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers,
            },
            focused,
            &mut sequence,
            1.,
        )
    };
    assert_eq!(press(Key::I, Modifiers::CTRL, false), None);
    assert_eq!(
        press(Key::I, Modifiers::CTRL, true),
        Some(PdfAction::Invert)
    );
    assert_eq!(
        press(Key::I, Modifiers::NONE, true),
        Some(PdfAction::Invert)
    );
    assert_eq!(
        press(Key::I, Modifiers::SHIFT, true),
        Some(PdfAction::Recolor)
    );
    assert_eq!(press(Key::J, Modifiers::NONE, false), None);
    assert_eq!(press(Key::ArrowUp, Modifiers::NONE, false), None);
    assert_eq!(
        press(Key::ArrowUp, Modifiers::NONE, true),
        Some(PdfAction::ScrollUp)
    );
    assert_eq!(
        press(Key::ArrowDown, Modifiers::NONE, true),
        Some(PdfAction::ScrollDown)
    );
    assert_eq!(
        press(Key::J, Modifiers::NONE, true),
        Some(PdfAction::ScrollDown)
    );
    assert_eq!(press(Key::F, Modifiers::NONE, true), None);
    assert_eq!(press(Key::W, Modifiers::ALT, true), Some(PdfAction::Width));
    assert_eq!(press(Key::G, Modifiers::NONE, true), None);
    assert_eq!(press(Key::G, Modifiers::NONE, true), Some(PdfAction::First));
    assert_eq!(press(Key::G, Modifiers::SHIFT, true), Some(PdfAction::Last));
    assert!(keys.zoom_wheel(Modifiers::ALT));
    assert!(!keys.zoom_wheel(Modifiers::CTRL));
}
