use crate::{
    config,
    editor::keymap::{Action, Tool, matches_chord},
};
use std::{collections::HashMap, fs, io, path::PathBuf};
pub const TEMPLATE: &str = r#"# Join modifiers and a key with plus signs. Save to reload shortcuts.
# Use an empty string to disable a shortcut.

[global]
# F5 switches actions in Fast Mode.
toggle_tabs = "F4"
toggle_ai = "F9 | Ctrl+Shift+A"
git_source_control = "F10 | Ctrl+Shift+G"
open_cheatsheets = "F11"
toggle_menu = "F2"
toggle_status_bar = "F3"
toggle_word_wrap = "Alt+Z"
open_snippets = ""
open_keybinds = ""
open_settings = "Ctrl+,"
choose_theme = "Ctrl+Alt+T"
toggle_light = "Ctrl+Alt+L"
toggle_pdf = "F8"
toggle_problems = "Ctrl+Shift+M | F7"
toggle_project_tree = "Ctrl+Shift+E | F1"
quick_open = "Ctrl+P"
compile = "Ctrl+Enter | F5"
draft_run = "F6"
toggle_render = "F5"
save = "Ctrl+S"
save_as = "Ctrl+Shift+S"
save_version = "Ctrl+Alt+S"
open_file = "Ctrl+O"
open_folder = "Ctrl+Alt+O"
toggle_preview = "Ctrl+Shift+P"
close_buffer = "Ctrl+W"

quit = "Ctrl+Q"
next_buffer = "Ctrl+Tab"
previous_buffer = "Ctrl+Shift+Tab"
paste_image = "Ctrl+Alt+V"

[format]
# In .tex, .typ and .md files, each one with its own marks.
insert_symbol = "Alt+S"
insert_equation = "Alt+E"
insert_table = "Alt+T"
insert_reference = "Alt+R"
toggle_bold = "Ctrl+B"
toggle_italic = "Ctrl+I"
apply_text_color = "Ctrl+Shift+C"
toggle_line_comment = "Ctrl+/"
[editor]
inline_trigger = 'Alt+\'
inline_accept = "Alt+L"
smart_indent = "Ctrl+Shift+I"
toggle_fold = "Ctrl+Alt+["
fold_all = "Ctrl+Shift+["
unfold_all = "Ctrl+Shift+]"
find = "Ctrl+F"
undo = "Ctrl+Z"
redo = "Ctrl+Y"
move_up = "Alt+Up"
move_down = "Alt+Down"
duplicate_line = "Shift+Alt+Down"
delete_line = "Ctrl+Shift+K"
go_to_line = "Ctrl+G"

[pdf_viewer]
previous_page = "Left | PageUp"
scroll_up = "K"
next_page = "Right | PageDown"
scroll_down = "J"
first_page = "Home | gg"
last_page = "End | Shift+G"
zoom_in = "Plus | Equals"
zoom_out = "Minus"
fit_width = "F"
fit_page = "H"
reset_zoom = "R"
toggle_recolor = "Shift+I"
invert_colors = "I | Ctrl+I"
toggle_mode = "M"
cheatsheet = ""
zoom_wheel = "Ctrl+Wheel"
"#;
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
            Self::Recolor => &s.recolor,
            Self::Mode => &s.pdf_switch,
            Self::Help => &s.pdf_ref,
            Self::Wheel => &s.pdf_wheel,
        }
    }
}
const PDF_ACTIONS: &[(PdfAction, &str)] = &[
    (PdfAction::ScrollUp, "scroll_up"),
    (PdfAction::ScrollDown, "scroll_down"),
    (PdfAction::Previous, "previous_page"),
    (PdfAction::Next, "next_page"),
    (PdfAction::First, "first_page"),
    (PdfAction::Last, "last_page"),
    (PdfAction::ZoomIn, "zoom_in"),
    (PdfAction::ZoomOut, "zoom_out"),
    (PdfAction::Width, "fit_width"),
    (PdfAction::Page, "fit_page"),
    (PdfAction::Reset, "reset_zoom"),
    (PdfAction::Invert, "invert_colors"),
    (PdfAction::Recolor, "toggle_recolor"),
    (PdfAction::Mode, "toggle_mode"),
    (PdfAction::Help, "cheatsheet"),
    (PdfAction::Wheel, "zoom_wheel"),
];

const ACTIONS: &[(&str, &str, Action)] = &[
    ("global", "toggle_tabs", Action::ToggleTabs),
    ("global", "toggle_ai", Action::Ai),
    ("global", "git_source_control", Action::Git),
    ("global", "open_cheatsheets", Action::Cheatsheets),
    ("editor", "inline_trigger", Action::InlineTrigger),
    ("editor", "inline_accept", Action::InlineAccept),
    ("global", "toggle_menu", Action::ToggleMenu),
    ("global", "toggle_status_bar", Action::Status(None)),
    ("global", "toggle_word_wrap", Action::Wrap),
    ("global", "open_snippets", Action::SnippetRef),
    ("global", "open_keybinds", Action::KeyRef),
    ("global", "open_settings", Action::Settings),
    ("global", "choose_theme", Action::ChooseTheme),
    ("global", "toggle_light", Action::ToggleLight),
    ("global", "toggle_pdf", Action::TogglePdf),
    ("global", "toggle_problems", Action::Problems),
    ("global", "toggle_project_tree", Action::Tree),
    ("global", "quick_open", Action::Quick),
    ("global", "compile", Action::Compile),
    ("global", "draft_run", Action::DraftRun),
    ("global", "toggle_render", Action::ToggleRender),
    ("global", "save", Action::Save),
    ("global", "save_as", Action::SaveAs),
    ("global", "save_version", Action::SaveVersion),
    ("global", "open_file", Action::Open),
    ("global", "open_folder", Action::Folder),
    ("global", "toggle_preview", Action::TogglePreview),
    ("global", "close_buffer", Action::CloseBuffer),
    ("global", "quit", Action::Quit),
    ("global", "next_buffer", Action::CycleBuffer(false)),
    ("global", "previous_buffer", Action::CycleBuffer(true)),
    ("global", "paste_image", Action::PasteImage),
    ("format", "insert_symbol", Action::Tool(Tool::Symbols)),
    ("format", "insert_equation", Action::Tool(Tool::Equation)),
    ("format", "insert_table", Action::Tool(Tool::Table)),
    ("format", "insert_reference", Action::Tool(Tool::References)),
    ("format", "toggle_bold", Action::Bold),
    ("format", "toggle_italic", Action::Italic),
    ("format", "apply_text_color", Action::TextColor),
    ("format", "toggle_line_comment", Action::Comment),
    ("editor", "smart_indent", Action::SmartIndent),
    ("editor", "toggle_fold", Action::ToggleFold),
    ("editor", "fold_all", Action::FoldAll),
    ("editor", "unfold_all", Action::UnfoldAll),
    ("editor", "find", Action::Find),
    ("editor", "undo", Action::Undo),
    ("editor", "redo", Action::Redo),
    ("editor", "move_up", Action::MoveUp),
    ("editor", "move_down", Action::MoveDown),
    ("editor", "duplicate_line", Action::DuplicateLine),
    ("editor", "delete_line", Action::DeleteLine),
    ("editor", "go_to_line", Action::GoToLine),
];
pub fn path() -> PathBuf {
    crate::files::folders::config_dir().join("keybinds.toml")
}
#[derive(serde::Deserialize, Default)]
#[serde(default)]
struct Tables {
    global: HashMap<String, String>,
    format: HashMap<String, String>,
    /// The name of `format` before Typst and Markdown.
    latex: HashMap<String, String>,
    ui: HashMap<String, String>,
    editor: HashMap<String, String>,
    pdf_viewer: HashMap<String, String>,
}
#[derive(Clone, PartialEq)]
pub struct Bindings {
    pdf: HashMap<String, String>,
    entries: Vec<(Action, String)>,
}
impl Bindings {
    pub fn parse(text: &str) -> io::Result<Self> {
        let custom: Tables = toml::from_str(text).map_err(io::Error::other)?;
        let mut defaults: Tables = toml::from_str(TEMPLATE).unwrap();
        defaults.global.extend(custom.ui);
        for (old, new) in [
            ("bold", "toggle_bold"),
            ("italic", "toggle_italic"),
            ("textcolor", "apply_text_color"),
            ("toggle_comment", "toggle_line_comment"),
        ] {
            if let Some(v) = custom.editor.get(old) {
                defaults.format.insert(new.into(), v.clone());
            }
        }
        if let Some(v) = custom.editor.get("paste_image") {
            defaults.global.insert("paste_image".into(), v.clone());
        }
        defaults.global.extend(custom.global);
        defaults.format.extend(custom.latex);
        defaults.format.extend(custom.format);
        defaults.editor.extend(custom.editor);
        defaults.pdf_viewer.extend(custom.pdf_viewer);
        Ok(Self {
            pdf: defaults.pdf_viewer,
            entries: ACTIONS
                .iter()
                .map(|&(group, key, action)| {
                    let table = if group == "global" {
                        &defaults.global
                    } else if group == "format" {
                        &defaults.format
                    } else {
                        &defaults.editor
                    };
                    (action, table[key].clone())
                })
                .collect(),
        })
    }
    pub fn pdf_chords(&self, action: PdfAction) -> &str {
        PDF_ACTIONS
            .iter()
            .find(|(a, _)| *a == action)
            .map_or("", |(_, key)| self.pdf[*key].as_str())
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
        for &(action, name) in PDF_ACTIONS {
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
            for chord in self.pdf[name].split('|').map(str::trim) {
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
            return self
                .pdf_chords(PdfAction::Help)
                .split('|')
                .next()
                .unwrap_or("")
                .trim();
        }
        self.entries
            .iter()
            .find(|e| e.0 == action)
            .map_or("", |e| &e.1)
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
            && !modifiers.ctrl
            && !modifiers.alt
            && key.symbol_or_name().chars().count() == 1
        {
            return None;
        }
        let key = match key {
            egui::Key::OpenCurlyBracket => egui::Key::OpenBracket,
            egui::Key::CloseCurlyBracket => egui::Key::CloseBracket,
            _ => *key,
        };
        self.entries.iter().find_map(|(a, chord)| {
            if *repeat && !matches!(a, Action::Undo | Action::Redo) {
                return None;
            }
            if vim_normal
                && matches!(
                    a,
                    Action::Bold | Action::Italic | Action::Comment | Action::TextColor
                )
            {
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
fn upgrade(existing: &str) -> io::Result<String> {
    let mut doc = existing
        .parse::<toml_edit::DocumentMut>()
        .map_err(io::Error::other)?;
    let defaults = TEMPLATE.parse::<toml_edit::DocumentMut>().unwrap();
    if !doc.contains_key("global")
        && let Some(old) = doc.remove("ui")
    {
        doc["global"] = old;
    }
    // The table had the name of LaTeX before the other formats.
    if !doc.contains_key("format")
        && let Some(old) = doc.remove("latex")
    {
        doc["format"] = old;
    }
    if !doc.contains_key("format") {
        doc["format"] = defaults["format"].clone();
        if let Some(editor) = doc.get("editor").cloned() {
            for (old, new) in [
                ("bold", "toggle_bold"),
                ("italic", "toggle_italic"),
                ("textcolor", "apply_text_color"),
                ("toggle_comment", "toggle_line_comment"),
            ] {
                if let Some(value) = editor.get(old).cloned() {
                    doc["format"][new] = value;
                }
            }
        }
    }
    let remap = doc
        .get("global")
        .is_none_or(|ui| ui.get("toggle_status_bar").is_none());
    if !doc.contains_key("pdf_viewer") {
        doc["pdf_viewer"] = defaults["pdf_viewer"].clone();
    }
    if let Some(table) = doc["pdf_viewer"].as_table_like_mut() {
        if !table.contains_key("invert_colors") {
            if table.get("toggle_recolor").and_then(|v| v.as_str()) == Some("I") {
                table.insert(
                    "toggle_recolor",
                    defaults["pdf_viewer"]["toggle_recolor"].clone(),
                );
            }
            table.insert(
                "invert_colors",
                defaults["pdf_viewer"]["invert_colors"].clone(),
            );
        }
        // F11 already opens the cheatsheets from anywhere.
        // `gg` alone is how the first page was reached before this change.
        let is_old = table.get("first_page").and_then(|v| v.as_str()) == Some("gg");
        if is_old {
            for key in ["first_page", "last_page"] {
                table.insert(key, defaults["pdf_viewer"][key].clone());
            }
        }
        let help = table.get("cheatsheet").and_then(|v| v.as_str());
        if is_old && help == Some("?") || remap && help == Some("F3 | ?") {
            table.insert("cheatsheet", defaults["pdf_viewer"]["cheatsheet"].clone());
        }
        for (page, scroll, key) in [
            ("previous_page", "scroll_up", "K"),
            ("next_page", "scroll_down", "J"),
        ] {
            if !table.contains_key(scroll) {
                let default = defaults["pdf_viewer"][page].as_str().unwrap();
                let old = format!("{default} | {key}");
                let existing = table.get(page).and_then(|v| v.as_str());
                let migrate = existing == Some(old.as_str());
                let enabled = migrate || existing.is_none();
                if migrate {
                    table.insert(page, toml_edit::value(default));
                }
                table.insert(scroll, toml_edit::value(if enabled { key } else { "" }));
            }
        }
    }
    if !doc.contains_key("global") {
        doc["global"] = defaults["global"].clone();
    }
    if let Some(table) = doc["global"].as_table_like_mut() {
        if remap {
            for (key, old) in [
                ("toggle_menu", "F10"),
                ("open_snippets", "F2"),
                ("open_keybinds", "F1"),
                ("toggle_project_tree", "Ctrl+Shift+E | F9"),
            ] {
                if !table.contains_key(key) || table.get(key).and_then(|v| v.as_str()) == Some(old)
                {
                    table.insert(key, defaults["global"][key].clone());
                }
            }
            table.insert(
                "toggle_status_bar",
                defaults["global"]["toggle_status_bar"].clone(),
            );
        }
        let migrate = !table.contains_key("draft_run") && !table.contains_key("toggle_render");
        for key in [
            "toggle_ai",
            "git_source_control",
            "toggle_pdf",
            "compile",
            "draft_run",
            "toggle_preview",
            "toggle_render",
            "toggle_project_tree",
            "toggle_problems",
            "toggle_word_wrap",
        ] {
            let default = defaults["global"][key].as_str().unwrap();
            let old = default.split_once(" | ").map(|(first, _)| first);
            let previous = match key {
                "toggle_pdf" => r"Ctrl+\ | F4",
                "toggle_problems" => "Ctrl+Shift+M | F11",
                "toggle_preview" => "Ctrl+Shift+P | F7",
                "toggle_render" => "F8",
                _ => default,
            };
            if !table.contains_key(key)
                || key == "toggle_pdf"
                    && matches!(
                        table.get(key).and_then(|v| v.as_str()),
                        Some(r"Ctrl+\ | F8" | r"Ctrl+\")
                    )
                || previous != default && table.get(key).and_then(|v| v.as_str()) == Some(previous)
                || migrate && old.is_some() && table.get(key).and_then(|v| v.as_str()) == old
            {
                table.insert(key, toml_edit::value(default));
            }
        }
    }
    reassign_function_keys(&mut doc, &defaults);
    for key in ["inline_trigger", "inline_accept"] {
        if doc.get("editor").and_then(|t| t.get(key)).is_none() {
            doc["editor"][key] = defaults["editor"][key].clone();
        }
    }
    let updated = doc.to_string();
    Ok(updated)
}
/// Moves untouched pre-redesign defaults to the F4/F9/F10/F11 layout.
fn reassign_function_keys(doc: &mut toml_edit::DocumentMut, defaults: &toml_edit::DocumentMut) {
    if let Some(table) = doc["global"].as_table_like_mut() {
        let fresh = !table.contains_key("toggle_tabs");
        for (key, old) in [
            ("toggle_ai", "F4 | Ctrl+Shift+A"),
            ("git_source_control", "Ctrl+Shift+G"),
            ("open_snippets", "F9"),
            ("open_keybinds", "F10"),
        ] {
            if fresh && table.get(key).and_then(|v| v.as_str()) == Some(old) {
                table.insert(key, defaults["global"][key].clone());
            }
        }
        for key in ["toggle_tabs", "open_cheatsheets"] {
            if !table.contains_key(key) {
                table.insert(key, defaults["global"][key].clone());
            }
        }
    }
    if let Some(table) = doc["pdf_viewer"].as_table_like_mut()
        && table.get("cheatsheet").and_then(|v| v.as_str()) == Some("F11 | ?")
    {
        table.insert("cheatsheet", defaults["pdf_viewer"]["cheatsheet"].clone());
    }
}
pub fn initialize() -> io::Result<()> {
    if path().exists() {
        let existing = fs::read_to_string(path())?;
        let updated = upgrade(&existing)?;
        if updated != existing {
            crate::files::write_data_file(&path(), |file| {
                std::io::Write::write_all(file, updated.as_bytes())
            })?;
        }
        return Ok(());
    }
    let mut template = TEMPLATE.to_string();
    if let Ok(text) = fs::read_to_string(config::config_path())
        && let Ok(table) = text.parse::<toml::Table>()
        && let Some(old) = table.get("keybinds").and_then(|v| v.as_table())
    {
        let mut doc = template.parse::<toml_edit::DocumentMut>().unwrap();
        for &(group, key, _) in ACTIONS {
            let legacy = if key == "open_file" { "open" } else { key };
            if let Some(value) = old.get(legacy).and_then(|v| v.as_str()) {
                if matches!(
                    (key, value),
                    ("toggle_pdf", "Ctrl+P")
                        | ("toggle_menu", "Ctrl+Shift+M")
                        | ("open_snippets", "Ctrl+Shift+S")
                        | ("open_keybinds", "Ctrl+K")
                ) {
                    continue;
                }
                doc[group][key] = toml_edit::value(value);
            }
        }
        template = doc.to_string();
    }
    crate::files::write_data_file(&path(), |f| {
        std::io::Write::write_all(f, template.as_bytes())
    })
}
#[test]
fn default_chords_and_custom_overrides() {
    use egui::{Event, Key, Modifiers};
    let keys = Bindings::parse(TEMPLATE).unwrap();
    let event = |key, modifiers| Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    };
    assert_eq!(
        keys.shortcut(&event(Key::S, Modifiers::CTRL | Modifiers::ALT), false),
        Some(Action::SaveVersion)
    );
    let bold = event(Key::B, Modifiers::CTRL);
    assert_eq!(keys.shortcut(&bold, true), None);
    assert_eq!(keys.shortcut(&bold, false), Some(Action::Bold));
    let custom = Bindings::parse("[global]\nsave='Ctrl+B'\n[latex]\ntoggle_bold='Ctrl+B'").unwrap();
    assert_eq!(custom.shortcut(&bold, false), Some(Action::Save));
    assert_eq!(custom.shortcut(&bold, true), Some(Action::Save));
    for (key, modifiers, action) in [
        (Key::V, Modifiers::CTRL | Modifiers::ALT, Action::PasteImage),
        (
            Key::C,
            Modifiers::CTRL | Modifiers::SHIFT,
            Action::TextColor,
        ),
        (
            Key::OpenBracket,
            Modifiers::CTRL | Modifiers::SHIFT,
            Action::FoldAll,
        ),
        (Key::F8, Modifiers::NONE, Action::TogglePdf),
        (Key::F11, Modifiers::NONE, Action::Cheatsheets),
        (Key::P, Modifiers::CTRL, Action::Quick),
    ] {
        assert_eq!(keys.shortcut(&event(key, modifiers), false), Some(action));
    }
    let keys = Bindings::parse("[ui]\nsave='Alt+S'\n[editor]\nfind='g'").unwrap();
    assert_eq!(
        keys.shortcut(&event(Key::S, Modifiers::ALT), false),
        Some(Action::Save)
    );
    assert_eq!(keys.shortcut(&event(Key::G, Modifiers::NONE), true), None);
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

#[test]
fn function_keys_and_alternatives_are_editable() {
    use Action::*;
    use egui::{Event, Key, Modifiers};
    let bindings = Bindings::parse("").unwrap();
    let press = |key, modifiers| Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    };
    for (key, a) in [
        (Key::F4, ToggleTabs),
        (Key::F9, Ai),
        (Key::F10, Git),
        (Key::F11, Cheatsheets),
        (Key::F5, Compile),
        (Key::F6, DraftRun),
        (Key::F7, Problems),
        (Key::F8, TogglePdf),
        (Key::F1, Tree),
        (Key::F2, ToggleMenu),
        (Key::F3, Status(None)),
    ] {
        assert_eq!(
            bindings.shortcut(&press(key, Modifiers::NONE), false),
            Some(a)
        );
    }
    assert_eq!(
        bindings.pdf_shortcut(&press(Key::F11, Modifiers::NONE), true, &mut None, 0.),
        None
    );
    assert_eq!(
        bindings.shortcut(&press(Key::Enter, Modifiers::CTRL), false),
        Some(Compile)
    );
    assert_eq!(
        bindings.shortcut(&press(Key::F12, Modifiers::NONE), false),
        None
    );
    for (key, modifiers, action) in [
        (Key::F4, Modifiers::NONE, ToggleTabs),
        (Key::F9, Modifiers::NONE, Ai),
        (Key::A, Modifiers::CTRL | Modifiers::SHIFT, Ai),
        (Key::G, Modifiers::CTRL | Modifiers::SHIFT, Git),
        (Key::Backslash, Modifiers::ALT, InlineTrigger),
        (Key::L, Modifiers::ALT, InlineAccept),
    ] {
        assert_eq!(
            bindings.mode_shortcut(&press(key, modifiers), false, true),
            Some(action)
        );
    }
    for key in [Key::F6, Key::F7, Key::F8, Key::F12] {
        assert_eq!(
            bindings.mode_shortcut(&press(key, Modifiers::NONE), false, true),
            None
        );
    }
    assert_eq!(
        bindings.mode_shortcut(&press(Key::F5, Modifiers::NONE), false, true),
        Some(ToggleRender)
    );
    let custom = Bindings::parse("[ui]\ncompile='Alt+Enter | F6'\ndraft_run=''").unwrap();
    assert_eq!(
        custom.shortcut(&press(Key::F5, Modifiers::NONE), false),
        None
    );
    assert_eq!(
        custom.shortcut(&press(Key::F6, Modifiers::NONE), false),
        Some(Compile)
    );
}

#[test]
fn upgrades_old_defaults_without_overwriting_custom_shortcuts() {
    let old = "[ui]\ncompile='Ctrl+Enter'\ntoggle_pdf='Alt+Q'\ntoggle_project_tree=''\n[pdf_viewer]\nnext_page='Right | PageDown | J'\n";
    let upgraded = upgrade(old).unwrap();
    let bindings = Bindings::parse(&upgraded).unwrap();
    assert_eq!(bindings.chord(Action::Compile), "Ctrl+Enter | F5");
    assert_eq!(bindings.chord(Action::TogglePdf), "Alt+Q");
    assert_eq!(bindings.chord(Action::Tree), "");
    assert_eq!(bindings.pdf_chords(PdfAction::Next), "Right | PageDown");
    let customized = upgraded.replace("Ctrl+Enter | F5", "Ctrl+Enter");
    assert_eq!(upgrade(&customized).unwrap(), customized);
}

#[test]
fn function_key_layout_migrates_untouched_defaults_only() {
    let old = "[global]\ntoggle_ai='F4 | Ctrl+Shift+A'\ngit_source_control='Ctrl+Shift+G'\nopen_snippets='F9'\nopen_keybinds='Alt+K'\ntoggle_status_bar='F3'\n[pdf_viewer]\ncheatsheet='F11 | ?'\n";
    let upgraded = upgrade(old).unwrap();
    let keys = Bindings::parse(&upgraded).unwrap();
    assert_eq!(keys.chord(Action::ToggleTabs), "F4");
    assert_eq!(keys.chord(Action::Ai), "F9 | Ctrl+Shift+A");
    assert_eq!(keys.chord(Action::Git), "F10 | Ctrl+Shift+G");
    assert_eq!(keys.chord(Action::Cheatsheets), "F11");
    assert_eq!(keys.chord(Action::SnippetRef), "");
    assert_eq!(keys.chord(Action::KeyRef), "Alt+K");
    assert_eq!(keys.pdf_chords(PdfAction::Help), "");
    assert_eq!(upgrade(&upgraded).unwrap(), upgraded);
    // The key that opened the cheatsheets from the PDF is gone, unless asked for.
    let old = "[global]\ntoggle_status_bar='F3'\n[pdf_viewer]\nfirst_page='gg'\nlast_page='Shift+G'\ncheatsheet='?'\n";
    let upgraded = upgrade(old).unwrap();
    let keys = Bindings::parse(&upgraded).unwrap();
    assert_eq!(keys.pdf_chords(PdfAction::Help), "");
    assert_eq!(keys.pdf_chords(PdfAction::Last), "End | Shift+G");
    let chosen = upgraded.replace("cheatsheet = \"\"", "cheatsheet = \"?\"");
    assert_ne!(chosen, upgraded);
    assert_eq!(upgrade(&chosen).unwrap(), chosen);
}

#[test]
fn word_wrap_alt_z_is_unique_and_editable_round_trip() {
    use egui::{Event, Key, Modifiers};
    let keys = Bindings::parse(TEMPLATE).unwrap();
    let upgraded = upgrade("[global]\ntoggle_status_bar='F3'\n").unwrap();
    assert!(upgraded.contains("toggle_word_wrap = \"Alt+Z\""));
    assert_eq!(keys.chord(Action::Wrap), "Alt+Z");
    assert_eq!(
        keys.entries
            .iter()
            .filter(|(_, chord)| chord.split('|').any(|part| part.trim() == "Alt+Z"))
            .count(),
        1
    );
    let event = Event::Key {
        key: Key::Z,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::ALT,
    };
    for vim in [false, true] {
        assert_eq!(keys.shortcut(&event, vim), Some(Action::Wrap));
    }
    let mut doc = TEMPLATE.parse::<toml_edit::DocumentMut>().unwrap();
    doc["global"]["toggle_word_wrap"] = toml_edit::value("Alt+W");
    let custom = Bindings::parse(&doc.to_string()).unwrap();
    assert_eq!(custom.chord(Action::Wrap), "Alt+W");
    assert_eq!(
        Bindings::parse(&upgrade(&doc.to_string()).unwrap())
            .unwrap()
            .chord(Action::Wrap),
        "Alt+W"
    );
    assert_eq!(custom.shortcut(&event, false), None);
    doc["global"]["toggle_word_wrap"] = toml_edit::value("");
    assert_eq!(
        Bindings::parse(&doc.to_string())
            .unwrap()
            .chord(Action::Wrap),
        ""
    );
}

#[test]
fn default_shortcuts_do_not_share_keys() {
    let keys = Bindings::parse(TEMPLATE).unwrap();
    let mut chords: Vec<_> = keys
        .entries
        .iter()
        // F5 compiles or renders, depending on the mode.
        .filter(|(action, _)| *action != Action::ToggleRender)
        .flat_map(|(_, chords)| chords.split('|').map(str::trim))
        .filter(|chord| !chord.is_empty())
        .collect();
    chords.sort_unstable();
    let shared: Vec<_> = chords
        .windows(2)
        .filter(|pair| pair[0] == pair[1])
        .collect();
    assert!(shared.is_empty(), "{shared:?}");
}
